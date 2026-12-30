//! **Most pre nové rozhranie** (produkt 2, Tauri a Svelte): rovnaké riadenie ako okno PC, len namiesto kreslenia
//! odpovedá údajmi JSON. Rozhranie posiela príkazy (`{"prikaz": "program", …}`) a po zmene dostane udalosť; celá
//! práca so serverom, históriou, radom a nastaveniami ostáva tu – raz napísaná a raz vyskúšaná.
//!
//! Do rozhrania **nikdy** nejde heslo, meno účtu, kľúč ani adresa s nimi; kľúče idú len smerom dnu.

use super::pc::KAT_VSETKO;
use super::pc::kreslenie::program::{StavBunky, televizny_den};
use super::udaje::Volba;
use super::{Obrazovka, Riadenie, ZiadostOkna};
use crate::nastavenia::{cislo_nazvoslovia, jazyky_z_textu};
use crate::pracovnik::{KlucObrazka, Poziadavka, ZiadostObrazka};
use crate::rad::{StavUlohy, Uloha};
use crate::rozpracovane::Zdroj;
use crate::stav_relacii::StavRelacie;
use crate::ucet::Ucet;
use lyra_stiahnutie::Nazvoslovie;
use orchidea_media::json::{self, Json};
use orchidea_tv::iptv::AkciaStahovania;
use orchidea_tv::tvprogram::{DruhStopyNavrhu, PrikazStop, RiadokStopy, StavSondy};
use orchidea_tvprogram::krajiny::nazov_krajiny;
use orchidea_tvprogram::temy::je_umelecka_stanica;
use orchidea_tvprogram::{Odhad, forma, odhad_reklam, temy_relacie};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

pub(super) fn obj(v: Vec<(&str, Json)>) -> Json {
    Json::Objekt(v.into_iter().map(|(k, h)| (k.to_string(), h)).collect())
}

pub(super) fn volitelny(t: Option<&str>) -> Json {
    t.map_or(Json::Null, Json::from)
}

pub(super) fn desatinne(v: f32) -> Json {
    Json::Cislo(format!("{:.4}", if v.is_finite() { v } else { 0.0 }))
}

fn stopy_json(v: &[RiadokStopy], vynechavanie: impl Fn(u64) -> Option<&'static str>) -> Json {
    let v = v.iter().map(|x| {
        let druh = match x.druh {
            DruhStopyNavrhu::Obraz => "obraz",
            DruhStopyNavrhu::Zvuk => "zvuk",
            DruhStopyNavrhu::Titulky => "titulky",
            DruhStopyNavrhu::Ine => "ine",
        };
        obj(vec![
            ("id", x.id.into()),
            ("druh", druh.into()),
            ("meno", x.meno.as_str().into()),
            ("podrobnosti", x.podrobnosti.as_str().into()),
            ("zapisatelna", x.zapisatelna.into()),
            ("dovod", volitelny(x.dovod.as_deref())),
            ("oznacena", x.oznacena.into()),
            ("vynechat", volitelny(vynechavanie(x.id))),
        ])
    });
    Json::Pole(v.collect())
}

pub(super) fn slovo_kinovny(d: orchidea_tvprogram::DruhTitulu) -> &'static str {
    match d {
        orchidea_tvprogram::DruhTitulu::Film => "film",
        orchidea_tvprogram::DruhTitulu::Serial => "serial",
    }
}

/// Meno pre človeka: relácia bez stanice a času, film bez predpony poskytovateľa a bez roka.
pub(super) fn nazov_zaznamu(z: &Zdroj, nazov: &str) -> String {
    match z {
        Zdroj::Archiv { nazov, .. } => nazov.clone(),
        Zdroj::Film { meno, rok, .. } => super::filmy::nazov_titulu(meno, *rok).0,
        Zdroj::Diel { .. } => nazov.into(),
    }
}

/// Chyba príkazu – text pre človeka.
type Vysledok = Result<Json, String>;

/// Skupiny staníc podľa krajiny, keď divák nemá IPTV.
const KRAJINY: [(&str, &str); 6] = [
    ("SK", "Slovenské stanice"),
    ("CZ", "České stanice"),
    ("PL", "Poľské stanice"),
    ("HU", "Maďarské stanice"),
    ("AT", "Rakúske stanice"),
    ("DE", "Nemecké stanice"),
];

impl Riadenie {
    /// Vybaví príkaz rozhrania; odpoveď `{"ok": …}` alebo `{"chyba": "…"}`, vždy s poľom `oznam`, keď má program čo
    /// povedať.
    pub fn most(&mut self, text: &str) -> String {
        let r = json::rozober(text.as_bytes())
            .map_err(|_| "neplatný príkaz".to_string())
            .and_then(|j| self.smie_prikaz(&j).and_then(|()| self.most_prikaz(&j)));
        let mut v = match r {
            Ok(j) => vec![("ok", j)],
            Err(e) => vec![("chyba", Json::from(e))],
        };
        if let Some(t) = self.hlasenie.take() {
            v.push(("oznam", t.into()));
        }
        obj(v).zapis()
    }

    /// Zmenilo sa niečo od posledného opýtania (rozhranie si údaje vypýta znova)? Druhá hodnota = udalosť nesie
    /// hlásenie pre človeka.
    pub fn most_udalost(&mut self) -> Option<(String, bool)> {
        let zmena = self.spracuj() || self.hlasenie.is_some();
        self.zmena = false;
        zmena.then(|| {
            let oznam = self.hlasenie.take();
            (obj(vec![("oznam", volitelny(oznam.as_deref()))]).zapis(), oznam.is_some())
        })
    }

    fn smie_prikaz(&self, j: &Json) -> Result<(), String> {
        let text = |k: &str| j.kluc(k).and_then(Json::text).unwrap_or_default();
        if self.testovaci { crate::testovaci::smie(&text("prikaz"), &text("kluc")) } else { Ok(()) }
    }

    fn most_prikaz(&mut self, j: &Json) -> Vysledok {
        let text = |k: &str| j.kluc(k).and_then(Json::text).unwrap_or_default();
        let cislo = |k: &str| j.kluc(k).and_then(Json::cele_so_znamienkom);
        match text("prikaz").as_str() {
            "stav" => Ok(self.most_stav()),
            "stanice" => Ok(self.most_stanice()),
            "program" => {
                let kluce: Vec<String> = j
                    .kluc("stanice")
                    .map(|p| p.prvky().into_iter().filter_map(Json::text).collect())
                    .unwrap_or_default();
                Ok(self.most_program(&kluce, cislo("den").unwrap_or(0)))
            }
            "relacia" => {
                let st = self.most_stanica(&text("stanica"))?;
                let od = cislo("od").ok_or("chýba začiatok relácie")?;
                // relácia z Na zhliadnutie sa dá stiahnuť, aj keď program jej stanice teraz načítaný nie je
                let r = self
                    .pc_relacia_tv(st, od)
                    .or_else(|| self.zhliadnuta_relacia(&text("stanica"), od))
                    .ok_or("relácia už v programe nie je")?;
                match text("urob").as_str() {
                    "klik" => {
                        let pred = self.navrh.len();
                        self.pc_klik_relacie(st, &r);
                        if self.navrh.len() != pred {
                            // front je vedľa programu – zmenu je vidieť, hlásenie by len prekážalo
                            self.hlasenie = None;
                        }
                    }
                    "stiahnut" => self.pc_stiahni_relaciu_tv(st, &r),
                    _ => return Err("neznámy úkon".into()),
                }
                Ok(Json::Null)
            }
            "zhliadnut" => {
                let od = cislo("od").ok_or("chýba začiatok relácie")?;
                let ano = j.kluc("ano").and_then(Json::logicka).unwrap_or(true);
                self.most_zhliadnut(&text("stanica"), od, ano)
            }
            "na_zhliadnutie" => Ok(self.most_na_zhliadnutie()),
            // stanice; filmy a seriály sú vo `vod_zoznam` s `moje: "historia"`
            "historia" => {
                if text("urob") == "vymazat" {
                    self.vymaz_historiu();
                }
                let ma = |k: &String| self.most_stanica(k).is_ok();
                Ok(Json::Pole(self.historia('x').into_iter().filter(ma).map(Json::from).collect()))
            }
            "loga" => Ok(self.most_loga(j)),
            "prave_bezi" => {
                let k = j.kluc("stanice").map(Json::prvky).unwrap_or_default();
                let k: Vec<String> = k.into_iter().filter_map(Json::text).take(200).collect();
                Ok(self.most_prave_bezi(&k))
            }
            p @ ("vod_kategorie" | "vod_zoznam" | "plagaty" | "vod_detail" | "vod_pozadie" | "vod_oznac"
            | "vod_stiahni") => self.prikaz_filmov(p, j),
            "odporucania" => Ok(self.most_odporucania()),
            // čitatelia verejných stránok bežia v rozhraní: povedia, čo vedia, a dostanú, čo je stiahnuté
            "stranky" => {
                let rozsah = |x: &&Json| {
                    Some(crate::verejny_program::Rozsah {
                        id: x.kluc("id")?.text()?,
                        vpred: x.kluc("vpred")?.cele_so_znamienkom()?.clamp(0, 14),
                        vcera: x.kluc("vcera")?.logicka()?,
                    })
                };
                if let Some(z) = j.kluc("zdroje") {
                    self.verejne_stranky.nastav_rozsahy(z.prvky().iter().filter_map(rozsah).collect());
                }
                let v = self.verejne_stranky.cakaju().into_iter();
                Ok(Json::Pole(v.map(|(id, d)| obj(vec![("id", id.into()), ("den", d.into())])).collect()))
            }
            "stranka" => Ok(volitelny(self.verejne_stranky.stranka(&text("id"), &text("den")).as_deref())),
            "stranka_precitana" => {
                let dni = j.kluc("dni").unwrap_or(&Json::Null);
                self.verejne_stranky.precitane(&text("id"), &text("den"), dni).map(|()| Json::Null)
            }
            "stranky_riadky" => {
                Ok(self.verejne_stranky.riadky(televizny_den(self.teraz() + 5 * 3600, self.pasmo_min)).into())
            }
            "stranky_program" => {
                let p = text("program");
                let c = self.priecinok.join("pamat").join(super::ucty::SUBOR_VEREJNEHO);
                std::fs::write(&c, p).map_err(|e| format!("Program sa nepodarilo uložiť ({e})."))?;
                self.program_verejny.skontroluj(&c, &self.zobud);
                Ok(Json::Null)
            }
            "stahovanie" => Ok(self.most_stahovanie()),
            "karty_obrazky" => {
                let kluce = j.kluc("kluce").map(Json::prvky).unwrap_or_default();
                Ok(self.obrazky_kariet(&kluce.into_iter().filter_map(Json::text).collect::<Vec<_>>()))
            }
            "stiahnute" => Ok(self.most_stiahnute()),
            "strih" => {
                let id = j.kluc("id").and_then(Json::cele).ok_or("chýba číslo súboru")?;
                self.prikaz_strihu(
                    &text("urob"),
                    id,
                    cislo("od_ms").unwrap_or(0),
                    cislo("do_ms").unwrap_or(0),
                )
            }
            "uloha" => {
                let id = cislo("id").and_then(|x| u64::try_from(x).ok()).ok_or("chýba číslo úlohy")?;
                let i = self.rad.snimka().iter().position(|u| u.id == id).ok_or("úloha už nie je")?;
                let a = match text("urob").as_str() {
                    "pozastavit" => AkciaStahovania::Pozastavit,
                    "pokracovat" => AkciaStahovania::Pokracovat,
                    "zrusit" => AkciaStahovania::Zrusit,
                    "odobrat" => AkciaStahovania::Odobrat,
                    "priecinok" => AkciaStahovania::OtvoritPriecinok,
                    _ => return Err("neznámy úkon".into()),
                };
                self.akcia_stahovania(i, a);
                Ok(Json::Null)
            }
            "navrh" => self.most_navrh(&text("urob"), &text("kluc"), j).map(|()| Json::Null),
            "oblubena" => {
                let st = self.most_stanica(&text("stanica"))?;
                let id = self.stanice[st].id;
                let ano = !self.oblubene.stanice.contains(&id);
                self.oblubene.stanica(id, ano);
                self.oblubene
                    .uloz(&self.priecinok)
                    .map_err(|e| format!("Obľúbené sa nepodarilo uložiť ({e})."))?;
                // Večernica sa to dozvie hneď, nie až pri ďalšej pravidelnej kontrole priečinka
                self.vecernica_kedy = None;
                Ok(ano.into())
            }
            // Môj program naraz a v poradí, v akom ho človek zostavil
            "moj_program" => {
                let kluce = j.kluc("stanice").map(Json::prvky).ok_or("chýbajú stanice")?;
                let mut v: Vec<u64> = Vec::new();
                for k in kluce.into_iter().filter_map(Json::text) {
                    let id = self.stanice[self.most_stanica(&k)?].id;
                    if !v.contains(&id) {
                        v.push(id);
                    }
                }
                self.oblubene.stanice = v;
                self.oblubene
                    .uloz(&self.priecinok)
                    .map_err(|e| format!("Môj program sa nepodarilo uložiť ({e})."))?;
                self.vecernica_kedy = None;
                Ok(Json::Null)
            }
            "prihlas" => self.most_prihlas(&text("server"), &text("meno"), &text("heslo")),
            "zmen_ucet" => {
                self.zmen_ucet();
                Ok(Json::Null)
            }
            "zrus_prihlasenie" => {
                if self.ucet.is_some() && matches!(self.obrazovka, Obrazovka::Pridanie(..)) {
                    self.overovany = false;
                    self.spat_obrazovka();
                }
                Ok(Json::Null)
            }
            "otvor_priecinok" => {
                self.ziadost = Some(ZiadostOkna::UkazSubor(self.nastavenia.priecinok.clone()));
                Ok(Json::Null)
            }
            "vyber_priecinok" => {
                self.ziadost = Some(ZiadostOkna::VyberPriecinok(self.nastavenia.priecinok.clone()));
                Ok(Json::Null)
            }
            "oprav_subory" => {
                self.pracovnik.poziadaj(Poziadavka::OpravSubory(self.nastavenia.priecinok.clone()));
                Ok(Json::Null)
            }
            "kinovna_sparuj" => self.kinovna.sparuj(&text("adresa")).map(|()| Json::Null),
            "kinovna_zrus" => {
                self.kinovna.zrus_parovanie();
                Ok(Json::Null)
            }
            "kinovna_odhlas" => {
                self.kinovna.odhlas();
                Ok(Json::Null)
            }
            "vymena" => self.prikaz_vymeny(&text("urob"), &text("a"), &text("b")),
            "nastavenia" => Ok(self.most_nastavenia()),
            "vynechana_zrus" => {
                let i = j.kluc("i").and_then(Json::cele).and_then(|i| usize::try_from(i).ok());
                let x =
                    i.and_then(|i| self.vynechane.vsetky().get(i)).cloned().ok_or("v zozname už nie je")?;
                self.zmen_vynechanu(x, false).map(|()| self.most_nastavenia())
            }
            "nastav" => self.most_nastav(&text("kluc"), &text("hodnota")).map(|()| self.most_nastavenia()),
            "obnov" => {
                self.pracovnik.poziadaj(Poziadavka::ObnovVsetko);
                self.pracovnik.poziadaj(Poziadavka::Stanice);
                self.filmy = super::filmy::Filmy::default();
                self.prave_bezi.zabudni();
                self.vod_udaje = None;
                self.program_tv.clear();
                self.program_sluzby.clear();
                self.program_tv_znova.clear();
                Ok(Json::Null)
            }
            _ => Err("neznámy príkaz".into()),
        }
    }

    /// Stanica z kľúča `x<číslo>`.
    pub(super) fn most_stanica(&self, kluc: &str) -> Result<usize, String> {
        kluc.strip_prefix('x')
            .and_then(|x| x.parse::<u64>().ok())
            .and_then(|id| self.stanice.iter().position(|s| s.id == id))
            .ok_or_else(|| "stanica v zozname nie je".into())
    }

    fn most_stav(&self) -> Json {
        let teraz = self.teraz();
        let caka = |u: &Uloha| !matches!(u.stav, StavUlohy::Hotova);
        let bez_iptv = self.program_bez_iptv();
        let nacitane = bez_iptv.is_some() || self.pc().is_some_and(super::pc::Pc::ma_stanice);
        obj(vec![
            ("teraz", teraz.into()),
            ("pasmo_min", i64::from(self.pasmo_min).into()),
            ("ucet", self.ucet.is_some().into()),
            ("server", self.menovka.as_str().into()),
            ("prihlasit", matches!(self.obrazovka, Obrazovka::Pridanie(..)).into()),
            ("overuje", self.overovany.into()),
            ("stanice", nacitane.into()),
            ("bez_spojenia", self.spojenie.zle().into()),
            ("v_rade", (self.rad.snimka().iter().filter(|u| caka(u)).count() as u64).into()),
            ("navrh", (self.navrh.len() as u64).into()),
            ("zhliadnutie", (self.zhliadnutie.len() as u64).into()),
            ("verzia", env!("CARGO_PKG_VERSION").into()),
            // verejné stránky staníc, ktoré čakajú na čitateľa; „nejdu“ = zatiaľ sa nenačítala ani jedna
            ("stranky", (self.verejne_stranky.cakaju().len() as u64).into()),
            ("stranky_nejdu", self.verejne_stranky.nejde().into()),
            ("stlmit_pozrete", self.nastavenia.stlmit_pozrete.into()),
            ("dalsi_sam", self.nastavenia.dalsi_sam.into()),
            ("titulky_velkost", self.nastavenia.titulky_velkost.into()),
            ("vod", (self.ucet.is_some() && self.ma_vod()).into()),
            ("testovaci", self.testovaci.into()),
            // zoznam z Večernice sa zmenil: rozhranie si stanice načíta znova
            (
                "moje_stanice",
                match bez_iptv {
                    Some(o) => o.stanice().map(|s| s.id.as_str()).collect::<Vec<_>>().join(",").into(),
                    None => {
                        self.oblubene.stanice.iter().map(u64::to_string).collect::<Vec<_>>().join(",").into()
                    }
                },
            ),
        ])
    }

    /// Program staníc pre diváka bez IPTV: čo má Večernica, inak z verejných stránok.
    pub(super) fn program_bez_iptv(&self) -> Option<&crate::program_vecernice::Obsah> {
        let zdroje = [&self.program_vecernice, &self.program_verejny];
        let cerstvy = zdroje.iter().find(|p| p.cerstvy() && p.obsah().is_some());
        let p = cerstvy.or_else(|| zdroje.iter().rev().find(|p| p.obsah().is_some()))?;
        p.obsah().filter(|o| self.ucet.is_none() && o.stanic() > 0)
    }

    fn most_stanice(&self) -> Json {
        if let Some(o) = self.program_bez_iptv() {
            let v = o.stanice().enumerate().map(|(i, s)| {
                obj(vec![
                    ("kluc", format!("v{}", s.id).into()),
                    ("meno", s.nazov.as_str().into()),
                    ("cislo", (i as u64 + 1).into()),
                    ("archiv", 0u64.into()),
                    ("kategoria", volitelny(s.krajina.as_deref())),
                    ("logo", false.into()),
                    ("oblubena", false.into()),
                    ("poradie", Json::Null),
                ])
            });
            let je = |k: &str| o.stanice().any(|s| s.krajina.as_deref() == Some(k));
            let krajiny = KRAJINY
                .iter()
                .filter(|(k, _)| je(k))
                .map(|(k, m)| obj(vec![("id", (*k).into()), ("meno", (*m).into())]));
            return obj(vec![
                ("kategorie", Json::Pole(krajiny.collect())),
                ("stanice", Json::Pole(v.collect())),
            ]);
        }
        let poradie = |id: u64| self.oblubene.stanice.iter().position(|x| *x == id);
        let kategorie = self
            .pc_kategorie(super::pc::SekciaPc::TvProgram)
            .into_iter()
            .filter(|(_, k)| k != KAT_VSETKO && k != super::pc::KAT_OBLUBENE)
            .map(|(meno, id)| obj(vec![("id", id.into()), ("meno", meno.into())]))
            .collect();
        let stanice = self
            .stanice
            .iter()
            .enumerate()
            .map(|(i, s)| {
                obj(vec![
                    ("kluc", format!("x{}", s.id).into()),
                    ("meno", s.meno.as_str().into()),
                    ("cislo", s.cislo.unwrap_or(i as u32 + 1).into()),
                    ("archiv", s.archiv_dni.into()),
                    ("kategoria", volitelny(s.kategorie.first().map(String::as_str))),
                    ("logo", s.logo.is_some().into()),
                    ("oblubena", poradie(s.id).is_some().into()),
                    ("poradie", poradie(s.id).map_or(Json::Null, |i| (i as u64).into())),
                ])
            })
            .collect();
        obj(vec![("kategorie", Json::Pole(kategorie)), ("stanice", Json::Pole(stanice))])
    }

    /// Program viditeľných staníc na televízny deň; čo chýba, si pracovník vypýta zo servera (šetrne, po jednej).
    fn most_program(&mut self, kluce: &[String], den: i64) -> Json {
        let teraz = self.teraz();
        let dnes = televizny_den(teraz, self.pasmo_min);
        let den = den.clamp(-super::pc::kreslenie::program::DNI_DOZADU, 14) + dnes;
        let mut chybaju = Vec::new();
        for k in kluce {
            let ma = match self.program_tv_znova.get(k) {
                Some(kedy) => *kedy > teraz,
                None => self.program_tv.contains_key(k),
            };
            if !ma && let Ok(i) = self.most_stanica(k) {
                chybaju.push((k.clone(), self.stanice[i].id));
            }
        }
        if self.ucet.is_none() {
            return self.most_program_bez_iptv(kluce, dnes, den, teraz);
        }
        self.pracovnik.nastav_program_tv(chybaju);
        let zapnute = self.nastavenia.kinovna();
        self.v_kinovni.obnov(&self.kinovna.stav());
        let v_kinovni: HashMap<(&str, i64), &str> = kluce
            .iter()
            .filter_map(|k| Some((k, self.program_tv.get(k)?)))
            .flat_map(|(k, v)| v.iter().map(move |r| (k.as_str(), r)))
            .filter(|(_, r)| televizny_den(r.od, self.pasmo_min) == den)
            .filter_map(|(k, r)| Some(((k, r.od), slovo_kinovny(self.v_kinovni.najdi(r, zapnute)?))))
            .collect();
        let ulohy = self.stavy_stahovania();
        let oznacene: HashSet<(&str, i64)> =
            self.oznacene.relacie().iter().map(|r| (r.stanica.as_str(), r.od)).collect();
        let stanice = kluce
            .iter()
            .filter_map(|k| {
                let st = self.most_stanica(k).ok()?;
                let relacie = self.program_tv.get(k).map(|v| {
                    let v = v.iter().filter(|r| televizny_den(r.od, self.pasmo_min) == den).map(|r| {
                        let stav = Some((st, self.stav_bunky(st, r, teraz, &ulohy, &oznacene)));
                        self.relacia_json(k, r, stav, v_kinovni.get(&(k.as_str(), r.od)).copied())
                    });
                    Json::Pole(v.collect())
                });
                Some(obj(vec![
                    ("kluc", k.as_str().into()),
                    ("chyba", self.program_tv_znova.contains_key(k).into()),
                    ("relacie", relacie.unwrap_or(Json::Null)),
                ]))
            })
            .collect();
        obj(vec![
            ("dnes", dnes.into()),
            ("den", den.into()),
            ("teraz", teraz.into()),
            ("stanice", Json::Pole(stanice)),
        ])
    }

    /// Program bez IPTV: relácie sa dajú len pozrieť v programe, nie stiahnuť.
    fn most_program_bez_iptv(&mut self, kluce: &[String], dnes: i64, den: i64, teraz: i64) -> Json {
        let mut hladac = std::mem::take(&mut self.v_kinovni);
        hladac.obnov(&self.kinovna.stav());
        let zapnute = self.nastavenia.kinovna();
        let stanice = kluce
            .iter()
            .map(|k| {
                let r = self.program_bez_iptv().and_then(|o| o.relacie(k.strip_prefix('v')?));
                let v = r.unwrap_or_default().iter().filter(|r| televizny_den(r.od, self.pasmo_min) == den);
                let v = v.map(|r| self.relacia_json(k, r, None, hladac.najdi(r, zapnute).map(slovo_kinovny)));
                obj(vec![
                    ("kluc", k.as_str().into()),
                    ("chyba", false.into()),
                    ("relacie", Json::Pole(v.collect())),
                ])
            })
            .collect();
        self.v_kinovni = hladac;
        obj(vec![
            ("dnes", dnes.into()),
            ("den", den.into()),
            ("teraz", teraz.into()),
            ("stanice", Json::Pole(stanice)),
        ])
    }

    /// Relácia pre rozhranie. `stav` = stanica zo zoznamu IPTV a čo sa s reláciou dá robiť; bez neho sa dá len
    /// pozrieť v programe.
    pub(super) fn relacia_json(
        &self,
        kluc: &str,
        r: &orchidea_tvprogram::Relacia,
        stav: Option<(usize, StavBunky)>,
        kinovna: Option<&str>,
    ) -> Json {
        let znama = stav.as_ref().is_some_and(|(st, _)| {
            self.tituly_stav.stiahnuta(&format!("archiv:{}:{}", self.stanice[*st].id, r.od))
        });
        let umelecka = stav.as_ref().is_some_and(|(st, _)| je_umelecka_stanica(&self.stanice[*st].meno));
        let krajiny = r.krajiny.iter().flatten();
        let reklamy = match odhad_reklam(r) {
            Some(Odhad::Reklamy { minuty }) => minuty.into(),
            _ => Json::Null,
        };
        let (stav, popis, podiel) = match stav.map(|x| x.1) {
            Some(StavBunky::Stiahnut) => ("stiahnut", None, None),
            Some(StavBunky::Uloha(t, p)) => ("uloha", Some(t), p),
            Some(StavBunky::Oznacena) => ("oznacena", None, None),
            Some(StavBunky::Neodvysielana) => ("buduca", None, None),
            Some(StavBunky::Nedostupna(d)) => ("nedostupna", Some(d), None),
            None => ("program", None, None),
        };
        let t = self.tituly_stav.stav(r);
        obj(vec![
            ("od", r.od.into()),
            ("do", r.do_.into()),
            ("nazov", r.nazov.as_str().into()),
            ("podnazov", volitelny(r.podnazov.as_deref())),
            ("opis", volitelny(r.opis.as_deref())),
            ("rok", r.rok.map_or(Json::Null, |x| i64::from(x).into())),
            ("druh", volitelny(super::pc::kreslenie::program::slovo_druhu(r))),
            ("stav", stav.into()),
            ("popis", volitelny(popis.as_deref())),
            ("podiel", podiel.map_or(Json::Null, desatinne)),
            ("kinovna", volitelny(kinovna)),
            ("stiahnute", (znama || t.stiahnute).into()),
            ("stiahnute_inde", (!znama && t.stiahnute_inde).into()),
            ("pozrete", t.pozrete.into()),
            ("chcem", t.chcem.into()),
            ("zhliadnut", self.zhliadnutie.je_oznacena(kluc, r.od).into()),
            ("rozpozerane", t.rozpozerane.map_or(Json::Null, |p| desatinne(p as f32))),
            ("temy", Json::Pole(temy_relacie(r, umelecka).into_iter().map(|t| t.nazov().into()).collect())),
            ("forma", forma(r).id().into()),
            ("krajiny", Json::Pole(krajiny.map(|k| nazov_krajiny(k).into()).collect())),
            ("hodnotenie", r.hodnotenie.map_or(Json::Null, |h| desatinne(h as f32))),
            ("reklamy", reklamy),
        ])
    }

    /// Logá staníc ako `data:` adresy; chýbajúce si pracovník stiahne (pamäť na disku) a pošle udalosť.
    fn most_loga(&mut self, j: &Json) -> Json {
        let kluce: Vec<String> = j
            .kluc("stanice")
            .map(|p| p.prvky().into_iter().filter_map(Json::text).collect())
            .unwrap_or_default();
        let mut hotove = Vec::new();
        let mut chybaju = Vec::new();
        for k in kluce {
            let Ok(i) = self.most_stanica(&k) else { continue };
            let Some(adresa) = self.stanice[i].logo.clone() else { continue };
            let z = ZiadostObrazka { kluc: KlucObrazka::Logo(i), adresa, sirka: 0 };
            match self.obrazok_z_disku(&z) {
                Ok(Some(d)) => hotove.push((k, Json::from(d))),
                Ok(None) => {}
                Err(()) => chybaju.push(z),
            }
        }
        self.pracovnik.nastav_obrazky(chybaju);
        Json::Objekt(hotove)
    }

    /// Front „Na stiahnutie“: výber stôp, spustenie jednej alebo všetkých, odobratie.
    fn most_navrh(&mut self, urob: &str, kluc: &str, j: &Json) -> Result<(), String> {
        let i = self.navrh.iter().position(|p| p.zaznam.kluc() == kluc);
        match (urob, i) {
            // relácia z Večernice, ktorá sa nedá stiahnuť – človek dôvod videl
            ("skryt", _) => {
                return self
                    .skry_nedostupnu(kluc)
                    .then_some(())
                    .ok_or_else(|| "relácia v zozname už nie je".into());
            }
            // ešte sa nevysielala, vo fronte teda nie je – zruší sa jej označenie
            ("odobrat", None) if self.cakaju_na_odvysielanie().any(|(k, _)| k == kluc) => {
                self.odznac_kluc(kluc);
                self.obnov_stav_vecernice();
                self.zmena = true;
            }
            ("vsetko", _) | ("stiahnut", Some(_)) => {
                let (pred, v_rade) = (self.navrh.len(), self.rad.snimka().len());
                match i {
                    Some(i) if urob == "stiahnut" => self.akcia_navrhu(i + 1, AkciaStahovania::Stiahnut),
                    _ => self.akcia_navrhu(0, AkciaStahovania::StiahnutVsetko),
                }
                if self.rad.snimka().len() + self.navrh.len() == pred + v_rade {
                    // všetko prešlo do sťahovania – vidno to vedľa programu
                    self.hlasenie = None;
                }
            }
            ("odobrat", Some(i)) => self.akcia_navrhu(i + 1, AkciaStahovania::Odobrat),
            ("stopa", Some(_)) => {
                let id = j.kluc("id").and_then(Json::cele).ok_or("chýba číslo stopy")?;
                let ano = j.kluc("ano").and_then(Json::logicka).unwrap_or(true);
                self.prikaz_stop(PrikazStop::Prepni(id, ano), kluc);
            }
            // stopa sa na tejto stanici už nikdy neoznačí sama (alebo opäť áno)
            ("vynechat", Some(_)) => {
                let id = j.kluc("id").and_then(Json::cele).ok_or("chýba číslo stopy")?;
                let ano = j.kluc("ano").and_then(Json::logicka).unwrap_or(true);
                self.vynechaj_vzdy(kluc, id, ano)?;
            }
            ("znova", Some(_)) => {
                self.chyby_sond.remove(kluc);
                self.dopln_sondy();
            }
            (_, None) => return Err("položka vo fronte už nie je".into()),
            _ => return Err("neznámy úkon".into()),
        }
        Ok(())
    }

    /// Čo je na riadku frontu a sťahovania: názov, pri relácii z archívu aj stanica, začiatok a dĺžka.
    fn most_polozka(&self, z: &Zdroj, nazov: &str, dlzka_s: Option<i64>) -> Json {
        let (od, dlzka_s, stanica) = match z {
            Zdroj::Archiv { zaciatok, koniec, stream_id, .. } => (
                Some(*zaciatok),
                Some(koniec - zaciatok),
                self.stanice.iter().find(|s| s.id == *stream_id).map(|s| s.meno.as_str()),
            ),
            _ => (None, dlzka_s, None),
        };
        obj(vec![
            ("nazov", nazov_zaznamu(z, nazov).into()),
            ("stanica", volitelny(stanica)),
            ("od", od.map_or(Json::Null, Json::from)),
            ("dlzka_s", dlzka_s.map_or(Json::Null, Json::from)),
        ])
    }

    /// Položky frontu s dĺžkou a stopami.
    fn most_front(&mut self) -> Json {
        let zapnute = self.nastavenia.kinovna();
        self.v_kinovni.obnov(&self.kinovna.stav());
        let karty: Vec<_> = self.navrh.iter().map(|p| self.karta_polozky(&p.zaznam)).collect();
        let relacie: Vec<_> = (self.navrh.iter().zip(&karty))
            .map(|(p, k)| {
                let program = self.relacia_polozky(&p.zaznam.zdroj).cloned();
                program.into_iter().chain(crate::tituly::ako_relacia(&k.titul)).collect::<Vec<_>>()
            })
            .collect();
        let v_kinovni: Vec<Option<&str>> = (relacie.iter())
            .map(|v| v.iter().find_map(|r| self.v_kinovni.najdi(r, zapnute)).map(slovo_kinovny))
            .collect();
        let v = self.navrh.iter().enumerate().map(|(i, p)| {
            let kluc = p.zaznam.kluc();
            let k = kluc.clone();
            let ms = self.sondy.get(&kluc).and_then(|s| s.trvanie_ms);
            let u = self.udaje_stop(i);
            let (stav, sprava) = match u.as_ref().map(|u| &u.stav) {
                Some(StavSondy::Hotovo) => ("hotovo", None),
                Some(StavSondy::Chyba(e)) => ("chyba", Some(e.as_str())),
                Some(StavSondy::Odlozena(t)) => ("odlozene", Some(t.as_str())),
                _ => ("zistuje", None),
            };
            obj(vec![
                ("kluc", kluc.into()),
                ("polozka", self.most_polozka(&p.zaznam.zdroj, &p.nazov, ms.map(|x| x / 1000))),
                ("stav", stav.into()),
                ("sprava", volitelny(sprava)),
                (
                    "stopy",
                    u.as_ref().map_or(Json::Pole(Vec::new()), |u| {
                        stopy_json(&u.stopy, |id| self.vynechavanie(&k, id))
                    }),
                ),
                ("kinovna", volitelny(v_kinovni[i])),
                ("karta", karty[i].json()),
            ])
        });
        Json::Pole(v.collect())
    }

    fn most_stahovanie(&mut self) -> Json {
        let ulohy = self
            .rad
            .snimka()
            .iter()
            .map(|u| {
                let (stav, chyba) = match &u.stav {
                    StavUlohy::Caka => ("caka", None),
                    StavUlohy::Bezi => ("bezi", None),
                    StavUlohy::Pozastavena => ("pozastavena", None),
                    StavUlohy::Hotova => ("hotova", None),
                    StavUlohy::Chyba(e) => ("chyba", Some(e.as_str())),
                };
                let h = u.hotovy.as_ref();
                let texty = |v: &[String]| Json::Pole(v.iter().map(|x| x.as_str().into()).collect());
                obj(vec![
                    ("id", u.id.into()),
                    ("polozka", self.most_polozka(&u.zaznam.zdroj, &u.nazov, None)),
                    ("stav", stav.into()),
                    ("chyba", volitelny(chyba.or(u.dovod.as_deref()))),
                    ("podiel", u.pokrok.podiel().map_or(Json::Null, desatinne)),
                    ("bajtov", u.pokrok.bajtov.into()),
                    ("bajtov_s", (u.pokrok.rychlost_bps / 8).into()),
                    ("subor", h.map_or(Json::Null, |x| x.subor.display().to_string().into())),
                    ("trvanie_s", h.map_or(Json::Null, |x| x.trvanie_s.into())),
                    ("zvuk", h.map_or(Json::Null, |x| texty(&x.zvuk))),
                    ("titulky", h.map_or(Json::Null, |x| texty(&x.titulky))),
                    ("stopy", stopy_json(&u.stopy, |_| None)),
                ])
            })
            .collect();
        let cakajuce = self
            .cakaju_na_odvysielanie()
            .map(|(kluc, o)| {
                obj(vec![
                    ("kluc", kluc.into()),
                    ("nazov", o.nazov.as_str().into()),
                    ("stanica", volitelny(o.nazov_stanice.as_deref())),
                    ("od", o.od.into()),
                    ("dlzka_s", (o.do_ - o.od).into()),
                ])
            })
            .collect();
        let nedostupne = self
            .nedostupne_z_vecernice()
            .map(|r| {
                let dovod = if let StavRelacie::Nejde(d) = &r.stav { d.as_str() } else { "" };
                obj(vec![
                    ("kluc", r.kluc().into()),
                    ("nazov", r.nazov.as_str().into()),
                    ("stanica", volitelny(r.nazov_stanice.as_deref())),
                    ("od", r.od.into()),
                    ("dovod", dovod.into()),
                ])
            })
            .collect();
        obj(vec![
            ("ulohy", Json::Pole(ulohy)),
            ("navrh", self.most_front()),
            ("cakajuce", Json::Pole(cakajuce)),
            ("nedostupne", Json::Pole(nedostupne)),
            ("priecinok", self.nastavenia.priecinok.display().to_string().into()),
            // sťahovanie stojí, lebo sa z toho istého účtu práve pozerá
            ("caka_na_prehravac", self.rad.caka_na_prehravac().into()),
        ])
    }

    fn most_prihlas(&mut self, server: &str, meno: &str, heslo: &str) -> Vysledok {
        // celá adresa zoznamu (get.php?username=…&password=…) v poli servera stačí
        let z_adresy = lyra_iptv::Zdroj::xtream_z_adresy(server).and_then(|x| x.prihlasenie());
        let u = match &z_adresy {
            Some(p) if meno.is_empty() => Ucet::novy(&p.server, &p.meno, &p.heslo),
            _ => Ucet::novy(server, meno, heslo),
        }
        .map_err(|_| "Skontroluj adresu servera, meno a heslo.".to_string())?;
        if !matches!(self.obrazovka, Obrazovka::Pridanie(..)) {
            self.zmen_ucet();
        }
        self.overovany = true;
        self.pracovnik.poziadaj(Poziadavka::Over(u));
        Ok(Json::Null)
    }

    fn most_nastavenia(&self) -> Json {
        let n = &self.nastavenia;
        let histra = match &self.sluzba_overena {
            Some(Ok(())) => "overený",
            Some(Err(e)) => e.as_str(),
            None => "",
        };
        obj(vec![
            ("priecinok", n.priecinok.display().to_string().into()),
            ("predstih_min", n.predstih_min.into()),
            ("presah_min", n.presah_min.into()),
            ("jazyky", n.jazyky.join(", ").into()),
            ("len_moje_zvuk", n.len_moje_zvuk.into()),
            ("len_moje_titulky", n.len_moje_titulky.into()),
            ("zvukovy_opis", n.zvukovy_opis.into()),
            (
                "vynechane",
                Json::Pole(
                    self.vynechane
                        .vsetky()
                        .iter()
                        .map(|x| {
                            obj(vec![
                                ("stanica", x.nazov_stanice.as_str().into()),
                                ("stopa", x.meno.as_str().into()),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("tempo", n.tempo.into()),
            ("kapitoly", n.kapitoly.into()),
            ("nazvoslovie", u32::from(cislo_nazvoslovia(n.nazvoslovie)).into()),
            ("tmdb", self.token_tmdb.is_some().into()),
            ("histra", self.token_sluzby.is_some().into()),
            ("histra_stav", histra.into()),
            ("kinovna", self.most_kinovna()),
            ("kinovna_filmy", n.kinovna_filmy.into()),
            ("kinovna_serialy", n.kinovna_serialy.into()),
            ("odporucania", n.odporucania.into()),
            ("stlmit_pozrete", n.stlmit_pozrete.into()),
            ("dalsi_sam", n.dalsi_sam.into()),
            ("titulky_velkost", n.titulky_velkost.into()),
            ("titulky_kedy", n.titulky_kedy.slovo().into()),
            ("hdr_obrazovka", n.hdr_obrazovka.into()),
            ("vymena", self.most_vymena()),
        ])
    }

    fn most_kinovna(&self) -> Json {
        let k = self.kinovna.stav();
        obj(vec![
            ("server", volitelny(k.server.as_deref())),
            ("sparovana", k.sparovana.into()),
            ("kod", volitelny(k.kod.as_deref())),
            ("sprava", volitelny(k.sprava.as_deref())),
            ("nacitava", k.nacitava.into()),
            ("filmov", (k.filmov as u64).into()),
            ("serialov", (k.serialov as u64).into()),
        ])
    }

    fn most_nastav(&mut self, kluc: &str, hodnota: &str) -> Result<(), String> {
        let h = hodnota.trim();
        let minuty = |najviac: u32| {
            h.parse::<u32>()
                .ok()
                .filter(|m| *m <= najviac)
                .ok_or_else(|| format!("Zadaj počet minút od 0 do {najviac}."))
        };
        match kluc {
            "tmdb" | "histra" => {
                let v = if kluc == "tmdb" { Volba::TmdbToken } else { Volba::SluzbaToken };
                self.uloz_token(v, h);
                if v == Volba::SluzbaToken {
                    self.over_sluzbu();
                }
                return Ok(());
            }
            "priecinok" => {
                if h.is_empty() {
                    return Err("Vyber priečinok.".into());
                }
                std::fs::create_dir_all(h).map_err(|e| format!("Priečinok sa nedá použiť ({e})."))?;
                self.nastavenia.priecinok = PathBuf::from(h);
            }
            "predstih_min" => self.nastavenia.predstih_min = minuty(120)?,
            "presah_min" => self.nastavenia.presah_min = minuty(240)?,
            "jazyky" => {
                let v = jazyky_z_textu(h);
                if v.is_empty() {
                    return Err("Zadaj aspoň jeden jazyk, napríklad slk, ces.".into());
                }
                self.nastavenia.jazyky = v;
                if self.nastavenia.len_moje_zvuk || self.nastavenia.len_moje_titulky {
                    self.predvyber_stop();
                }
            }
            "len_moje_zvuk" => {
                self.nastavenia.len_moje_zvuk = h == "true";
                self.predvyber_stop();
            }
            "len_moje_titulky" => {
                self.nastavenia.len_moje_titulky = h == "true";
                self.predvyber_stop();
            }
            "zvukovy_opis" => {
                self.nastavenia.zvukovy_opis = h == "true";
                self.predvyber_stop();
            }
            "kinovna_filmy" | "kinovna_serialy" => {
                let ano = h == "true";
                if kluc == "kinovna_filmy" {
                    self.nastavenia.kinovna_filmy = ano;
                } else {
                    self.nastavenia.kinovna_serialy = ano;
                }
                self.kinovna.nastav(self.nastavenia.kinovna());
            }
            "odporucania" => self.nastavenia.odporucania = h == "true",
            "stlmit_pozrete" => self.nastavenia.stlmit_pozrete = h == "true",
            "dalsi_sam" => self.nastavenia.dalsi_sam = h == "true",
            "hdr_obrazovka" => self.nastavenia.hdr_obrazovka = h == "true",
            "titulky_kedy" => {
                self.nastavenia.titulky_kedy = crate::prehravanie::KedyTitulky::zo_slova(h)
                    .ok_or("Titulky môžu byť auto, vzdy alebo nikdy.")?;
            }
            "titulky_velkost" => {
                let v = h.parse().ok().filter(|p| crate::nastavenia::VELKOST_TITULKOV.contains(p));
                self.nastavenia.titulky_velkost = v.ok_or("Veľkosť titulkov je od 70 do 160 %.")?;
            }
            "tempo" => {
                self.nastavenia.tempo = h.parse().ok().filter(|t| *t <= 16).ok_or("Také tempo nie je.")?
            }
            "kapitoly" => self.nastavenia.kapitoly = h == "true",
            "nazvoslovie" => {
                self.nastavenia.nazvoslovie =
                    if h == "1" { Nazvoslovie::Klasicke } else { Nazvoslovie::Bodky }
            }
            _ => return Err("neznáme nastavenie".into()),
        }
        self.uloz_nastavenia();
        Ok(())
    }
}

/// Obrázok ako `data:` adresa podľa jeho začiatku (PNG, JPEG, WebP, GIF); iný obsah nie.
pub(super) fn adresa_obrazka(b: &[u8]) -> Option<String> {
    let typ = match b {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xFF, 0xD8, 0xFF, ..] => "jpeg",
        [b'G', b'I', b'F', b'8', ..] => "gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
        _ => return None,
    };
    Some(format!("data:image/{typ};base64,{}", orchidea_pomocky::base64::zakoduj(b)))
}

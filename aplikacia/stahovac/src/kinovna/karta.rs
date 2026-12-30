//! **Čo program o Kinovni vie** práve teraz. Mení to vlákno Kinovny, číta riadenie; server sa kvôli čítaniu nepýta.

use super::vlakno::UpravaZoznamu;
use crate::prehravanie::podnazov_dielu;
use lyra_s3::tituly::bez_podpisu;
use lyra_s3::{
    DetailPolozky, DruhPolozky, Obrazky, SuhrnPolozky, TitulServera, UdajePouzivatela, ZoznamServera,
};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;

/// Najviac podrobností (a zvlášť zoznamov dielov) v pamäti; staršie sú na disku.
const NAJVIAC: usize = 120;
/// Tá istá otázka znova najskôr po tomto čase, aj keď odpoveď neprišla.
const ZNOVA_PO_S: i64 = 10;
/// Pri toľkých sériách, dieloch a tituloch mimo zoznamu odídu tie, ktoré už nič neukazuje.
const NAJVIAC_POLOZIEK: usize = 3_000;
/// Keď človek titul otvorí, čo je pozreté a kde skončil, smie byť najviac takto staré: medzitým mohol pozerať inde.
pub const CERSTVE_S: i64 = 15 * 60;

/// Od takého podielu je film alebo diel pozretý a medzi rozpozeranými už nie je; rovnako to ráta karta IPTV.
pub const POZRETE_OD: f64 = 0.9;

/// Odpoveď servera, ktorá sa pýta až na požiadanie.
#[derive(Debug, Clone)]
pub struct Udaj<T> {
    pub hodnota: Option<T>,
    /// kedy ju server dal (UTC s)
    pub kedy: i64,
    pub nacitava: bool,
    /// prečo a kedy sa posledný pokus nepodaril; stará hodnota ostáva
    pub chyba: Option<String>,
    pub neuspech: i64,
}

impl<T> Default for Udaj<T> {
    fn default() -> Self {
        Udaj { hodnota: None, kedy: 0, nacitava: false, chyba: None, neuspech: 0 }
    }
}

impl<T> Udaj<T> {
    pub fn prisla(&mut self, hodnota: T, kedy: i64) {
        *self = Udaj { hodnota: Some(hodnota), kedy, ..Udaj::default() };
    }

    /// Uložená odpoveď, ktorá už neplatí: ukáže sa, ale na novú sa ešte čaká.
    pub fn stara(&mut self, hodnota: T, kedy: i64) {
        *self = Udaj { hodnota: Some(hodnota), kedy, nacitava: true, ..Udaj::default() };
    }

    pub fn neprisla(&mut self, chyba: String, teraz: i64) {
        (self.nacitava, self.chyba, self.neuspech) = (false, Some(chyba), teraz);
    }

    /// Treba sa pýtať? Po chybe sa server znova pýta, až keď to človek chce; kým je čo ukázať, chybu nevidí, preto to
    /// program neskôr skúsi sám.
    pub fn treba(&self, teraz: i64, plati_s: i64, znova: bool) -> bool {
        // dvojklik na Skúsiť znova nie sú dve otázky, ani keď server odpovedá chybou
        let prave = |kedy| (0..ZNOVA_PO_S).contains(&(teraz - kedy));
        let nedavno =
            self.hodnota.is_some() && prave(self.kedy) || self.chyba.is_some() && prave(self.neuspech);
        let platne = self.hodnota.is_some() && (0..plati_s).contains(&(teraz - self.kedy));
        let po_chybe = self.hodnota.is_some() && !(0..CERSTVE_S).contains(&(teraz - self.neuspech));
        !self.nacitava && if znova { !nedavno } else { !platne && (self.chyba.is_none() || po_chybe) }
    }
}

/// O čo sa dá server požiadať.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Co {
    /// rozpozerané a ďalšie diely
    Prehlad,
    Podrobnosti(String),
    /// série seriálu alebo diely série
    Deti(String),
    /// zoznamy diváka
    Zoznamy,
    /// tituly jedného zoznamu
    Obsah(String),
}

impl Co {
    /// Ako dlho odpoveď platí. Titul s novým súborom alebo dielom sa vypýta skôr (pozná sa podľa novo pridaných).
    pub fn plati_s(&self) -> i64 {
        match self {
            Co::Prehlad | Co::Zoznamy => 15 * 60,
            Co::Podrobnosti(_) => 30 * 86_400,
            Co::Deti(_) => 12 * 3600,
            // rozhoduje čas zmeny, ktorý je v zozname zoznamov
            Co::Obsah(_) => 86_400,
        }
    }
}

/// Čo si divák pri titule označí.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Znacka {
    Pozrete,
    Oblubene,
    Chcem,
}

#[derive(Debug, Default)]
pub struct Karta {
    /// filmy a seriály servera od naposledy pridaného
    pub tituly: [Arc<Vec<TitulServera>>; 2],
    /// kde v `tituly` titul je
    pub index: HashMap<String, (usize, usize)>,
    /// zvyšuje sa so zmenou `tituly`
    pub verzia: u64,
    /// série, diely a tituly, ktoré prišli inak než v zozname; obrázky bez podpisu
    pub polozky: HashMap<String, SuhrnPolozky>,
    /// najnovšie, čo sa o divákovi a titule vie; má prednosť pred `tituly` a `polozky`
    pub udaje: HashMap<String, UdajePouzivatela>,
    /// filmy a diely prehľadu v poradí servera
    pub prehlad: Udaj<Vec<String>>,
    /// čo sa hralo na tomto počítači, od posledného; server to v prehľade ukáže až nabudúce
    pub hrane: Vec<String>,
    pub podrobnosti: HashMap<String, Udaj<Arc<DetailPolozky>>>,
    pub deti: HashMap<String, Udaj<Vec<String>>>,
    pub zoznamy: Udaj<Vec<ZoznamServera>>,
    pub obsah: HashMap<String, Udaj<Vec<String>>>,
    /// veta pre človeka, ktorú treba raz ukázať
    pub oznam: Option<String>,
}

/// Je film alebo diel rozpozeraný? Či je pozretý, povie server; podiel len dopĺňa, čo ešte nestihol.
pub fn rozpozerany(u: &UdajePouzivatela) -> bool {
    !u.pozrete && u.priebeh.is_some_and(|p| p > 0.0 && p < POZRETE_OD)
}

fn obmedz<K: Clone + Eq + Hash, T>(m: &mut HashMap<K, Udaj<T>>) {
    while m.len() > NAJVIAC {
        let stary = m.iter().filter(|(_, u)| !u.nacitava).min_by_key(|(_, u)| u.kedy).map(|(k, _)| k.clone());
        let Some(k) = stary else { return };
        m.remove(&k);
    }
}

/// Séria, číslo a názov dielu.
pub fn podnazov(p: &SuhrnPolozky) -> Option<String> {
    match p.cislo_sezony {
        Some(s) => podnazov_dielu(s, p.cislo_dielu, &p.nazov),
        None => Some(p.nazov.trim().to_string()).filter(|n| !n.is_empty()),
    }
}

/// Názov, pri diele názov seriálu a pod ním diel.
pub fn nazvy_polozky(p: &SuhrnPolozky) -> (String, Option<String>) {
    match (&p.druh, &p.serial_nazov) {
        (DruhPolozky::Diel, Some(serial)) => (serial.clone(), podnazov(p)),
        _ => (p.nazov.clone(), None),
    }
}

impl Karta {
    /// Názov a podnázov pre prehrávač; `None` = titul program nepozná.
    pub fn nazvy(&self, id: &str) -> Option<(String, Option<String>)> {
        if let Some(t) = self.titul(id) {
            return Some((t.nazov.clone(), t.rok.map(|r| r.to_string())));
        }
        let p = self.polozky.get(id)?;
        // diel zo série názov seriálu mať nemusí
        let serial = p.serial_id.as_deref().and_then(|s| self.titul(s)).map(|t| t.nazov.clone());
        Some(match nazvy_polozky(p) {
            (nazov, None) if p.druh == DruhPolozky::Diel => (serial.unwrap_or(nazov), podnazov(p)),
            (nazov, None) => (nazov, p.rok.map(|r| r.to_string())),
            x => x,
        })
    }

    /// Položky zo servera: zapamätá si ich a vráti ich čísla v tom istom poradí.
    pub fn pridaj(&mut self, v: Vec<SuhrnPolozky>) -> Vec<String> {
        let cista = |a: Option<String>| a.as_deref().and_then(bez_podpisu);
        let mut ids = Vec::with_capacity(v.len());
        for mut p in v {
            let o = std::mem::take(&mut p.obrazky);
            p.obrazky = Obrazky {
                plagat: cista(o.plagat),
                pozadie: cista(o.pozadie),
                logo: None,
                zaber: cista(o.zaber),
            };
            ids.push(p.id.clone());
            self.udaje.insert(p.id.clone(), p.pouzivatel.clone());
            self.polozky.insert(p.id.clone(), p);
        }
        ids
    }

    /// Nový zoznam titulov; údaje diváka, ktoré v ňom už sú, sa zvlášť nedržia.
    pub fn nastav_tituly(&mut self, tituly: [Arc<Vec<TitulServera>>; 2]) {
        self.index.clear();
        for (d, v) in tituly.iter().enumerate() {
            self.index.extend(v.iter().enumerate().map(|(i, t)| (t.id.clone(), (d, i))));
        }
        self.udaje.retain(|id, _| !self.index.contains_key(id));
        self.tituly = tituly;
        self.verzia += 1;
    }

    pub fn titul(&self, id: &str) -> Option<&TitulServera> {
        let (d, i) = self.index.get(id)?;
        self.tituly[*d].get(*i)
    }

    pub fn udaje(&self, id: &str) -> Option<&UdajePouzivatela> {
        let polozka = || self.polozky.get(id).map(|p| &p.pouzivatel);
        self.udaje.get(id).or_else(|| self.titul(id).map(|t| &t.pouzivatel)).or_else(polozka)
    }

    pub fn udaje_mut(&mut self, id: &str) -> &mut UdajePouzivatela {
        let doteraz = self.udaje(id).cloned().unwrap_or_default();
        self.udaje.entry(id.into()).or_insert(doteraz)
    }

    pub fn udaje_titulu<'a>(&'a self, t: &'a TitulServera) -> &'a UdajePouzivatela {
        self.udaje.get(&t.id).unwrap_or(&t.pouzivatel)
    }

    fn rozpozerane(&self, id: &str) -> bool {
        let celok = |p: &SuhrnPolozky| !matches!(p.druh, DruhPolozky::Film | DruhPolozky::Diel);
        // čo v `polozky` nie je, je film zo zoznamu titulov
        self.udaje(id).is_some_and(rozpozerany) && !self.polozky.get(id).is_some_and(celok)
    }

    /// Rozpozerané filmy a diely: najprv, čo sa hralo tu, potom v poradí servera.
    pub fn pokracovat(&self) -> Vec<String> {
        let mut boli = HashSet::new();
        let vsetky = self.hrane.iter().chain(self.prehlad.hodnota.iter().flatten());
        vsetky.filter(|id| boli.insert(id.as_str()) && self.rozpozerane(id)).cloned().collect()
    }

    /// Diely, ktorými sa v seriáli pokračuje: ešte nezačaté. Z jedného seriálu len jeden.
    pub fn dalsie(&self) -> Vec<String> {
        let mut serialy: HashSet<&str> =
            HashSet::from_iter(self.hrane.iter().filter_map(|id| self.polozky.get(id)?.serial_id.as_deref()));
        let vsetky = self.prehlad.hodnota.iter().flatten();
        vsetky
            .filter(|id| {
                let Some(p) = self.polozky.get(*id).filter(|p| p.druh == DruhPolozky::Diel) else {
                    return false;
                };
                let nezacaty = self.udaje(id).is_none_or(|u| !u.pozrete && u.priebeh.unwrap_or(0.0) == 0.0);
                nezacaty && p.serial_id.as_deref().is_none_or(|s| serialy.insert(s))
            })
            .cloned()
            .collect()
    }

    /// Diel alebo film sa začal hrať tu.
    pub fn hra_sa(&mut self, id: &str) {
        self.hrane.retain(|x| x != id);
        self.hrane.insert(0, id.into());
        self.hrane.truncate(20);
    }

    /// Čo sa zmenilo pri titule, platí aj pre jeho série a diely, ktoré program pozná.
    pub fn oznac(&mut self, id: &str, co: Znacka, ano: bool) {
        let (mut caka, mut boli) = (vec![id.to_string()], HashSet::new());
        while let Some(id) = caka.pop() {
            // pokazený server môže poslať sériu, ktorá je sama v sebe
            if !boli.insert(id.clone()) {
                continue;
            }
            let mut u = self.udaje(&id).cloned().unwrap_or_default();
            match co {
                Znacka::Oblubene => u.oblubene = ano,
                Znacka::Chcem => u.na_neskor = ano,
                Znacka::Pozrete => {
                    (u.pozrete, u.zacate, u.priebeh, u.pozicia_ms) = (ano, ano, None, None);
                    let deti = self.deti.get(&id).and_then(|d| d.hodnota.clone()).unwrap_or_default();
                    if u.nepozretych.is_some() || !deti.is_empty() {
                        let pocet = u32::try_from(deti.len()).ok().filter(|n| *n > 0);
                        u.nepozretych = if ano { Some(0) } else { pocet.or(u.nepozretych) };
                    }
                    caka.extend(deti);
                }
            }
            self.udaje.insert(id, u);
        }
    }

    /// Má karta odpoveď, hoci aj starú?
    pub fn ma(&self, co: &Co) -> bool {
        match co {
            Co::Prehlad => self.prehlad.hodnota.is_some(),
            Co::Podrobnosti(id) => self.podrobnosti.get(id).is_some_and(|u| u.hodnota.is_some()),
            Co::Deti(id) => self.deti.get(id).is_some_and(|u| u.hodnota.is_some()),
            Co::Zoznamy => self.zoznamy.hodnota.is_some(),
            Co::Obsah(id) => self.obsah.get(id).is_some_and(|u| u.hodnota.is_some()),
        }
    }

    /// Treba sa servera pýtať? Ak áno, od tejto chvíle sa načítava. `p` = ako dlho odpoveď platí ([`Co::plati_s`]).
    pub fn ziada(&mut self, co: &Co, teraz: i64, p: i64, znova: bool) -> bool {
        fn ziada<T>(u: &mut Udaj<T>, teraz: i64, plati_s: i64, znova: bool) -> bool {
            let treba = u.treba(teraz, plati_s, znova);
            if treba {
                (u.nacitava, u.chyba) = (true, None);
            }
            treba
        }
        match co {
            Co::Prehlad => ziada(&mut self.prehlad, teraz, p, znova),
            Co::Podrobnosti(id) => ziada(self.podrobnosti.entry(id.clone()).or_default(), teraz, p, znova),
            Co::Deti(id) => ziada(self.deti.entry(id.clone()).or_default(), teraz, p, znova),
            Co::Zoznamy => ziada(&mut self.zoznamy, teraz, p, znova),
            Co::Obsah(id) => ziada(self.obsah.entry(id.clone()).or_default(), teraz, p, znova),
        }
    }

    pub fn neprisla(&mut self, co: &Co, chyba: String, teraz: i64) {
        match co {
            Co::Prehlad => self.prehlad.neprisla(chyba, teraz),
            Co::Podrobnosti(id) => self.podrobnosti.entry(id.clone()).or_default().neprisla(chyba, teraz),
            Co::Deti(id) => self.deti.entry(id.clone()).or_default().neprisla(chyba, teraz),
            Co::Zoznamy => self.zoznamy.neprisla(chyba, teraz),
            Co::Obsah(id) => self.obsah.entry(id.clone()).or_default().neprisla(chyba, teraz),
        }
    }

    /// Server povedal, že sa prehľad od minula nezmenil.
    pub fn prehlad_plati(&mut self, teraz: i64) {
        (self.prehlad.kedy, self.prehlad.nacitava) = (teraz, false);
    }

    /// Titul pribudol do zoznamu alebo z neho odišiel (server to už vie).
    pub fn v_zozname(&mut self, zoznam: &str, titul: &str, ano: bool) {
        let mut bol = None;
        if let Some(v) = self.obsah.get_mut(zoznam).and_then(|o| o.hodnota.as_mut()) {
            bol = Some(v.iter().any(|t| t == titul));
            v.retain(|t| t != titul);
            if ano {
                v.push(titul.into());
            }
        }
        let z = self.zoznamy.hodnota.iter_mut().flatten().find(|z| z.id == zoznam);
        if let Some(n) = z.and_then(|z| z.pocet.as_mut()).filter(|_| bol != Some(ano)) {
            *n = if ano { *n + 1 } else { n.saturating_sub(1) };
        }
    }

    /// Server zmenu zoznamu prijal; zapíše sa aj tu, aby sa naň nebolo treba pýtať znova.
    pub fn zoznam_zmeneny(&mut self, u: UpravaZoznamu, novy: Option<ZoznamServera>) {
        let najdi =
            |v: &mut Option<Vec<ZoznamServera>>, id: &str| v.iter_mut().flatten().position(|z| z.id == id);
        match u {
            UpravaZoznamu::Novy(_) => self.zoznamy.hodnota.get_or_insert_default().extend(novy),
            UpravaZoznamu::Premenuj(id, meno) => {
                if let Some(i) = najdi(&mut self.zoznamy.hodnota, &id) {
                    self.zoznamy.hodnota.iter_mut().for_each(|v| v[i].meno = Some(meno.clone()));
                }
            }
            UpravaZoznamu::Zmaz(id) => {
                self.zoznamy.hodnota.iter_mut().for_each(|v| v.retain(|z| z.id != id));
                self.obsah.remove(&id);
                self.udaje.values_mut().for_each(|u| u.zoznamy.retain(|z| *z != id));
            }
            UpravaZoznamu::Titul(z, t, ano) => {
                self.v_zozname(&z, &t, ano);
                let v = &mut self.udaje_mut(&t).zoznamy;
                v.retain(|x| *x != z);
                if ano {
                    v.push(z);
                }
            }
            UpravaZoznamu::Poradie(z, v) => {
                if let Some(o) = self.obsah.get_mut(&z).and_then(|o| o.hodnota.as_mut()) {
                    *o = v;
                }
            }
        }
    }

    /// Najstaršie podrobnosti preč; na disku ostávajú.
    pub fn uprac(&mut self) {
        obmedz(&mut self.podrobnosti);
        obmedz(&mut self.deti);
        obmedz(&mut self.obsah);
        if self.polozky.len().max(self.udaje.len()) <= NAJVIAC_POLOZIEK {
            return;
        }
        let zoznamy = self.deti.values().chain(self.obsah.values()).chain([&self.prehlad]);
        let mut treba: HashSet<String> =
            zoznamy.filter_map(|u| u.hodnota.as_ref()).flatten().cloned().collect();
        treba.extend(self.podrobnosti.keys().chain(self.deti.keys()).chain(&self.hrane).cloned());
        self.polozky.retain(|id, _| treba.contains(id));
        self.udaje.retain(|id, _| treba.contains(id) || self.index.contains_key(id));
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use lyra_s3::typy::{rozober_json, rozober_suhrn};

    fn polozka(t: &str) -> SuhrnPolozky {
        rozober_suhrn(&rozober_json(t.as_bytes()).unwrap()).unwrap()
    }

    fn diel(id: &str, serial: &str, udaje: &str) -> SuhrnPolozky {
        polozka(&format!(
            r#"{{"id":"{id}","kind":"episode","title":"Diel {id}","series_id":"{serial}","user_data":{{{udaje}}}}}"#
        ))
    }

    #[test]
    fn riadky_prehladu() {
        let mut k = Karta::default();
        let film = polozka(
            r#"{"id":"f","kind":"movie","title":"Lipa","images":{"poster":"/i/1?uid=u&sig=x"},"user_data":{"progress":0.4}}"#,
        );
        let ids = k.pridaj(vec![
            film,
            diel("a1", "a", r#""progress":0.2"#),
            diel("b2", "b", ""),
            diel("b3", "b", ""),
            diel("c1", "c", r#""watched":true"#),
        ]);
        assert_eq!(k.polozky["f"].obrazky.plagat.as_deref(), Some("/i/1"), "bez podpisu");
        k.prehlad.prisla(ids, 1);
        assert_eq!(k.pokracovat(), ["f", "a1"]);
        assert_eq!(k.dalsie(), ["b2"], "zo seriálu len jeden diel");
        // diel pustený tu ide dopredu, dopozeraný z riadka zmizne
        k.udaje.insert("b2".into(), UdajePouzivatela { priebeh: Some(0.1), ..Default::default() });
        k.hra_sa("b2");
        assert_eq!((k.pokracovat(), k.dalsie()), (vec!["b2".into(), "f".into(), "a1".into()], vec![]));
        k.oznac("b2", Znacka::Pozrete, true);
        assert_eq!(k.pokracovat(), ["f", "a1"]);
    }

    #[test]
    fn pozrety_serial_aj_s_dielmi() {
        let mut k = Karta::default();
        let d = k.pridaj(vec![diel("1", "s", ""), diel("2", "s", "")]);
        k.deti.entry("r".into()).or_default().prisla(d, 1);
        k.deti.entry("s".into()).or_default().prisla(vec!["r".into()], 1);
        k.oznac("s", Znacka::Pozrete, true);
        assert!(k.udaje("2").unwrap().pozrete && k.udaje("r").unwrap().nepozretych == Some(0));
        k.oznac("r", Znacka::Pozrete, false);
        assert!(!k.udaje("1").unwrap().pozrete && k.udaje("r").unwrap().nepozretych == Some(2));
        // séria r vraj obsahuje aj svoj seriál
        k.deti.entry("r".into()).or_default().prisla(vec!["2".into(), "s".into()], 1);
        k.oznac("s", Znacka::Pozrete, true);
        assert!(k.udaje("2").unwrap().pozrete && k.udaje("s").unwrap().pozrete);
    }

    #[test]
    fn pamat_ma_strop() {
        let mut k = Karta::default();
        for s in 0..400 {
            let diely = (0..20).map(|d| diel(&format!("{s}-{d}"), "s", "")).collect();
            let ids = k.pridaj(diely);
            k.deti.entry(s.to_string()).or_default().prisla(ids, s);
            k.uprac();
        }
        assert!(k.polozky.len() <= NAJVIAC_POLOZIEK && k.udaje.len() <= NAJVIAC_POLOZIEK);
        let posledne = k.deti["399"].hodnota.clone().unwrap();
        assert!(posledne.iter().all(|id| k.polozky.contains_key(id)), "čo je na obrazovke, ostáva");
    }

    #[test]
    fn kedy_sa_pytat() {
        let mut u = Udaj::default();
        assert!(u.treba(100, 60, false));
        u.nacitava = true;
        assert!(!u.treba(100, 60, true), "už sa načítava");
        u.neprisla("nejde".into(), 100);
        assert!(!u.treba(500, 60, false) && u.treba(110, 60, true), "po chybe až na želanie");
        assert!(!u.treba(109, 60, true), "Skúsiť znova dookola nie je otázka dookola");
        u.prisla(1, 100);
        assert!(!u.treba(105, 60, true) && u.treba(120, 60, true) && !u.treba(159, 60, false));
        assert!(u.treba(160, 60, false));
        u.neprisla("nejde".into(), 160);
        assert!(
            !u.treba(200, 60, false) && u.treba(160 + CERSTVE_S, 60, false),
            "stará hodnota sa raz obnoví"
        );
        u.prisla(1, 100);
        assert!(u.treba(40, 60, false), "hodiny počítača išli dozadu");
    }
}

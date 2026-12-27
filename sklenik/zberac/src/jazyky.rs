//! **H428 (vlákno A, 25. 12. 2026) – jazyk originálu a anglický názov titulov: strana zberača** (protokol a pamäť
//! v [`sklenik_korene::jazyky`]). Rovnaké pravidlá ako krajiny pôvodu ([`crate::krajiny`], súhlas vlastníka
//! 11. 12.): von smú ísť **len čísla titulov** a **len zo servera zberača**; Wikidata, potom TMDB s tokenom vlastníka.
//!
//! - **Krabička → zberač:** tá istá žiadosť `ziadost=krajiny` (pole [`jz::POLE_ZIADOSTI`]) – zberač odpovie
//!   krajinami aj jazykmi z pamäte `MERANIA\_krajiny\JAZYKY.TXT`; čo nevie, dá server do **vlastnej fronty** a odpovie
//!   „?“. Fronta jazykov je oddelená od krajín (titul so známou krajinou môže jazyk ešte nemať) – **nové dotazy len
//!   pre tituly bez údaja o jazyku**.
//! - **Pamäť len pridávaním riadkov** – píše len server, PC ju dostane synchronizáciou a odpovedá z nej.
//! - **Hľadanie** ([`crate::krajiny::Hladanie::krok_jazykov`]) – to isté vlákno, to isté tempo a ten istý odklad po
//!   chybe ako krajiny ([`crate::krajiny::TEMPO_WIKIDATA`], [`crate::krajiny::TEMPO_TMDB`], dávka
//!   [`crate::krajiny::DAVKA`]); krajiny majú prednosť – jazyky sa hľadajú, až keď je fronta krajín prázdna.
//!   1. Wikidata podľa IMDb (P345), 2. podľa TMDB (P4947, P4983): jazyk originálu **P364 → ISO 639-1 (P218)**
//!      a anglický názov **`rdfs:label` @en**; 3. API TMDB v3 (`?language=en-US`): `original_language` a `title`
//!      (seriál `name`). Anglický názov z Wikidata sa podrží aj vtedy, keď jazyk dodá až TMDB.
//! - **Chladný systém** ako krajiny (pokoj krabičiek, teplota servera) – to isté vlákno.
//! - **Token nikdy do denníka ani súboru** – len v poli `Authorization: Bearer`.

use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use orchidea_media::json::Json;
use sklenik_korene::jazyky::{self as jz, PamatJazykov, VysledokJazyka, ZaznamJazyka};
use sklenik_korene::krajiny::{self as kk, Druh, Titul};
use sklenik_korene::sledovanie::Tajne;

use crate::krajiny::{
    DAVKA, Faza, Hladanie, Krok, NAJVIAC_VO_FRONTE, Nastavenie, Siet, TEMPO_TMDB, TEMPO_WIKIDATA, WIKIDATA,
    dalsia_faza, do_adresy, user_agent, vlastnost,
};

/// Počty odpovede krabičke o jazykoch (do denníka len čísla).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PoctyJazykov {
    pub s_jazykom: usize,
    pub nenajdenych: usize,
    pub nezistenych: usize,
}

/// Pamäť jazykov zberača (`koren/_krajiny/JAZYKY.TXT`) a fronta hľadania.
#[derive(Debug)]
pub struct Jazyky {
    pub(crate) koren: PathBuf,
    pamat: PamatJazykov,
    precitane: u64,
    pub(crate) fronta: BTreeMap<Titul, Faza>,
    /// anglický názov z Wikidata pre tituly, ktorým jazyk hľadá ďalšia fáza (TMDB)
    ciastocne: HashMap<Titul, String>,
}

impl Jazyky {
    pub fn novy(koren: &Path) -> Jazyky {
        let mut j = Jazyky {
            koren: koren.to_path_buf(),
            pamat: PamatJazykov::default(),
            precitane: 0,
            fronta: BTreeMap::new(),
            ciastocne: HashMap::new(),
        };
        j.obnov();
        j
    }

    fn subor(&self) -> PathBuf {
        self.koren.join(kk::PRIECINOK).join(jz::SUBOR)
    }

    /// Dočíta pridané riadky (synchronizácia na PC); kratší súbor → celý znova.
    pub fn obnov(&mut self) {
        let Ok(mut f) = std::fs::File::open(self.subor()) else { return };
        let Ok(dlzka) = f.metadata().map(|m| m.len()) else { return };
        if dlzka < self.precitane {
            self.pamat = PamatJazykov::default();
            self.precitane = 0;
        }
        if dlzka == self.precitane || f.seek(std::io::SeekFrom::Start(self.precitane)).is_err() {
            return;
        }
        let mut d = Vec::new();
        if f.take(dlzka - self.precitane).read_to_end(&mut d).is_err() {
            return;
        }
        let Some(koniec) = d.iter().rposition(|&b| b == b'\n') else { return };
        for z in String::from_utf8_lossy(&d[..=koniec]).lines().filter_map(ZaznamJazyka::z_riadku) {
            self.pamat.pridaj(z);
        }
        self.precitane += koniec as u64 + 1;
    }

    /// **Odpoveď krabičke:** jazyky z pamäte; neznáme (alebo bez jazyka pred 30 dňami) → pri `hladat` do fronty, „?“.
    pub fn odpovedz(
        &mut self,
        tituly: &[Titul],
        dnes: u32,
        hladat: bool,
    ) -> (Vec<VysledokJazyka>, PoctyJazykov) {
        self.obnov();
        let mut p = PoctyJazykov::default();
        let mut v = Vec::with_capacity(tituly.len());
        for t in tituly {
            let r = match self.pamat.vysledok(t, dnes) {
                Some(r) => r,
                None => {
                    if hladat && self.fronta.len() < NAJVIAC_VO_FRONTE {
                        let f = if t.imdb.is_some() { Faza::Imdb } else { Faza::TmdbWikidata };
                        self.fronta.entry(t.clone()).or_insert(f);
                    }
                    VysledokJazyka::Nezistene
                }
            };
            match &r {
                VysledokJazyka::Zistene { jazyky, .. } if !jazyky.is_empty() => p.s_jazykom += 1,
                VysledokJazyka::Zistene { .. } => p.nenajdenych += 1,
                VysledokJazyka::Nezistene => p.nezistenych += 1,
            }
            v.push(r);
        }
        (v, p)
    }

    /// Titulov vo fronte hľadania.
    #[cfg(test)]
    pub fn vo_fronte(&self) -> usize {
        self.fronta.len()
    }

    /// Pridá záznamy na koniec súboru (CRLF, `fsync`) a do pamäte. Nič iné v súbore sa nemení.
    pub fn zapis(&mut self, z: &[ZaznamJazyka]) -> std::io::Result<()> {
        if z.is_empty() {
            return Ok(());
        }
        self.obnov();
        std::fs::create_dir_all(self.koren.join(kk::PRIECINOK))?;
        let mut t = String::new();
        for x in z {
            t += &x.riadok();
            t += "\r\n";
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(self.subor())?;
        f.write_all(t.as_bytes())?;
        f.sync_all()?;
        let dlzka = f.metadata()?.len();
        for x in z {
            self.pamat.pridaj(x.clone());
        }
        if dlzka == self.precitane + t.len() as u64 {
            self.precitane = dlzka;
        }
        Ok(())
    }

    /// Titul z fronty preč (aj podržaný anglický názov).
    fn von(&mut self, t: &Titul) -> Option<String> {
        self.fronta.remove(t);
        self.ciastocne.remove(t)
    }
}

// ----------------------------------------------------------------------------------------- dotazy a rozbor

/// **Dotaz SPARQL:** tituly s číslom `id` vo vlastnosti `vlastnost` → jazyk originálu (P364) → kód ISO 639-1
/// (P218) a anglický názov (`rdfs:label` @en). Obe časti nepovinné – titul s riadkom bez nich = nič nové.
pub fn dotaz(vlastnost: &str, cisla: &[String]) -> String {
    let hodnoty: Vec<String> = cisla
        .iter()
        .filter(|c| c.bytes().all(|b| b.is_ascii_alphanumeric()))
        .map(|c| format!("\"{c}\""))
        .collect();
    format!(
        "SELECT ?id ?jazyk ?en WHERE {{ VALUES ?id {{ {} }} ?titul wdt:{vlastnost} ?id . \
         OPTIONAL {{ ?titul wdt:P364 ?j . ?j wdt:P218 ?jazyk }} \
         OPTIONAL {{ ?titul rdfs:label ?en . FILTER(LANG(?en) = \"en\") }} }}",
        hodnoty.join(" ")
    )
}

/// Adresa dotazu Wikidata (GET, výsledok JSON).
pub fn adresa_wikidata(vlastnost: &str, cisla: &[String]) -> String {
    format!("{WIKIDATA}?query={}&format=json", do_adresy(&dotaz(vlastnost, cisla)))
}

/// **Rozbor odpovede SPARQL JSON** → číslo titulu → (jazyky – platné, bez opakovania, zoradené, najviac 4; anglický
/// názov – prvý). Telo, ktoré nie je JSON výsledkov SPARQL → chyba.
#[allow(clippy::type_complexity)]
pub fn rozober_sparql(telo: &[u8]) -> Result<BTreeMap<String, (Vec<String>, Option<String>)>, String> {
    let j = orchidea_media::json::rozober(telo).map_err(|_| "odpoveď Wikidata nie je JSON".to_string())?;
    let b = j
        .kluc("results")
        .and_then(|r| r.kluc("bindings"))
        .ok_or_else(|| "odpoveď Wikidata bez results.bindings".to_string())?;
    let hodnota = |x: &Json, k: &str| x.kluc(k).and_then(|v| v.kluc("value")).and_then(Json::neprazdny_text);
    let mut v: BTreeMap<String, (Vec<String>, Option<String>)> = BTreeMap::new();
    for x in b.prvky() {
        let Some(id) = hodnota(x, "id") else { continue };
        let e = v.entry(id.trim().to_string()).or_default();
        if let Some(k) = hodnota(x, "jazyk").map(|k| k.trim().to_ascii_lowercase())
            && jz::platny_jazyk(&k)
            && !e.0.contains(&k)
            && e.0.len() < jz::NAJVIAC_JAZYKOV
        {
            e.0.push(k);
            // poradie riadkov SPARQL nie je isté – zoradené, aby prvý jazyk bol vždy ten istý
            e.0.sort();
        }
        if e.1.is_none() {
            e.1 = hodnota(x, "en").as_deref().and_then(jz::uprav_nazov);
        }
    }
    Ok(v)
}

/// Adresa API TMDB v3 pre titul v angličtine (bez kľúča – token ide v poli `Authorization`).
pub fn adresa_tmdb(druh: Druh, id: u64) -> String {
    format!("{}?language=en-US", crate::krajiny::adresa_tmdb(druh, id))
}

/// **Rozbor odpovede API TMDB:** `original_language` (TMDB `xx` = bez jazyka → nič, `cn` = kantončina → `zh`)
/// a anglický názov – film `title`, seriál `name`.
pub fn rozober_tmdb(telo: &[u8], druh: Druh) -> Result<(Vec<String>, Option<String>), String> {
    let j = orchidea_media::json::rozober(telo).map_err(|_| "odpoveď TMDB nie je JSON".to_string())?;
    let jazyk = j
        .kluc("original_language")
        .and_then(Json::neprazdny_text)
        .map(|k| k.trim().to_ascii_lowercase())
        .map(|k| if k == "cn" { "zh".to_string() } else { k })
        .filter(|k| jz::platny_jazyk(k) && k != "xx");
    let pole = match druh {
        Druh::Film => "title",
        Druh::Serial => "name",
    };
    let nazov = j.kluc(pole).and_then(Json::neprazdny_text).as_deref().and_then(jz::uprav_nazov);
    Ok((jazyk.into_iter().collect(), nazov))
}

fn zaznam(t: &Titul, jazyky: Vec<String>, anglicky: Option<String>, dnes: u32, zdroj: &str) -> ZaznamJazyka {
    ZaznamJazyka { titul: t.clone(), jazyky, anglicky, den: dnes, zdroj: zdroj.into() }
}

fn zdroj(wikidata: bool, tmdb: bool) -> &'static str {
    match (wikidata, tmdb) {
        (true, true) => "wikidata+tmdb",
        (true, false) => "wikidata",
        (false, true) => "tmdb",
        (false, false) => "",
    }
}

// ------------------------------------------------------------------------------------------------ hľadanie

impl Hladanie {
    /// **Jeden krok jazykov** (H428): najviac jeden dotaz (dávka Wikidata alebo jeden titul TMDB) s tempom a odkladom
    /// spoločným s krajinami. Výsledky len pridaním riadkov do `JAZYKY.TXT`.
    pub fn krok_jazykov(
        &mut self,
        j: &mut Jazyky,
        siet: &mut dyn Siet,
        n: &Nastavenie,
        teraz: Instant,
        dnes: u32,
    ) -> Krok {
        if j.fronta.is_empty() {
            return Krok::Nic;
        }
        if let Some(t) = self.odklad_do.filter(|&t| teraz < t) {
            return Krok::Cakaj(t - teraz);
        }
        let odtlacok = n.odtlacok();
        if self.odmietnuty.as_ref().is_some_and(|o| *o != odtlacok) {
            self.tmdb_odmietnute = false;
            self.odmietnuty = None;
        }
        let tmdb = n.tmdb.is_some() && !self.tmdb_odmietnute;
        // fázy, ktoré sa pri tomto nastavení nedajú – ako pri krajinách
        let mut hotove = Vec::new();
        let tituly: Vec<(Titul, Faza)> = j.fronta.iter().map(|(t, f)| (t.clone(), *f)).collect();
        for (t, f) in tituly {
            let nova = match f {
                Faza::Imdb | Faza::TmdbWikidata if !n.wikidata => {
                    Some(dalsia_faza(&t, Faza::TmdbWikidata, tmdb))
                }
                Faza::TmdbApi if !tmdb => Some(None),
                _ => None,
            };
            match nova {
                Some(Some(nf)) => {
                    j.fronta.insert(t, nf);
                }
                Some(None) => {
                    let en = j.von(&t);
                    if n.wikidata {
                        hotove.push(zaznam(&t, Vec::new(), en, dnes, "wikidata"));
                    }
                }
                None => {}
            }
        }
        let mut riadky = Vec::new();
        riadky.extend(zapis_jazyky(j, &hotove, "nenájdené bez ďalšieho zdroja"));
        let davka = |faza: Faza| -> Vec<Titul> {
            let mut druh = None;
            j.fronta
                .iter()
                .filter(|(_, f)| **f == faza)
                .filter(|(t, _)| faza == Faza::Imdb || *druh.get_or_insert(t.druh) == t.druh)
                .map(|(t, _)| t.clone())
                .take(DAVKA)
                .collect()
        };
        let (imdb, tmdbw) = (davka(Faza::Imdb), davka(Faza::TmdbWikidata));
        if n.wikidata && (!imdb.is_empty() || !tmdbw.is_empty()) {
            if let Some(t) = self.wikidata_po.filter(|&t| teraz < t) {
                return if riadky.is_empty() { Krok::Cakaj(t - teraz) } else { Krok::Hotovo(riadky) };
            }
            self.wikidata_po = Some(teraz + TEMPO_WIKIDATA);
            let (faza, d) = if imdb.is_empty() { (Faza::TmdbWikidata, tmdbw) } else { (Faza::Imdb, imdb) };
            riadky.extend(self.wikidata_jazyky(j, siet, faza, &d, teraz, dnes, tmdb));
            return Krok::Hotovo(riadky);
        }
        if let Some(t) = j.fronta.iter().find(|(_, f)| **f == Faza::TmdbApi).map(|(t, _)| t.clone()) {
            if let Some(p) = self.tmdb_po.filter(|&p| teraz < p) {
                return if riadky.is_empty() { Krok::Cakaj(p - teraz) } else { Krok::Hotovo(riadky) };
            }
            self.tmdb_po = Some(teraz + TEMPO_TMDB);
            if let Some(token) = n.tmdb.as_ref() {
                riadky.extend(self.tmdb_jazyk(j, siet, &t, token, &odtlacok, teraz, dnes, n.wikidata));
            }
            return Krok::Hotovo(riadky);
        }
        if riadky.is_empty() { Krok::Nic } else { Krok::Hotovo(riadky) }
    }

    #[allow(clippy::too_many_arguments)]
    fn wikidata_jazyky(
        &mut self,
        j: &mut Jazyky,
        siet: &mut dyn Siet,
        faza: Faza,
        d: &[Titul],
        teraz: Instant,
        dnes: u32,
        tmdb: bool,
    ) -> Vec<String> {
        let Some(druh) = d.first().map(|t| t.druh) else { return Vec::new() };
        let cislo = |t: &Titul| match faza {
            Faza::Imdb => t.imdb.clone(),
            _ => t.tmdb.map(|x| x.to_string()),
        };
        let cisla: Vec<String> = d.iter().filter_map(cislo).collect();
        let ua = user_agent();
        let polia = [("User-Agent", ua.as_str()), ("Accept", "application/sparql-results+json")];
        let o = match siet.ziadaj(&adresa_wikidata(vlastnost(faza, druh), &cisla), &polia) {
            Ok(o) => o,
            Err(e) => {
                let po = self.odklad(teraz, None, TEMPO_WIKIDATA);
                return vec![format!("jazyky: Wikidata – {e}, ďalší pokus o {} s", po.as_secs())];
            }
        };
        let najdene = match o.stav {
            200 => match rozober_sparql(&o.telo) {
                Ok(m) => m,
                Err(e) => {
                    let po = self.odklad(teraz, None, TEMPO_WIKIDATA);
                    return vec![format!("jazyky: {e}, ďalší pokus o {} s", po.as_secs())];
                }
            },
            429 | 500..=599 => {
                let po = self.odklad(teraz, o.retry_after.as_deref(), TEMPO_WIKIDATA);
                return vec![format!("jazyky: Wikidata odpovedala {}, čakám {} s", o.stav, po.as_secs())];
            }
            // iná odpoveď (napr. 400): dávka sa v tejto fáze nenašla (inak by sa opakovala stále)
            _ => BTreeMap::new(),
        };
        self.chyb = 0;
        let mut z = Vec::new();
        for t in d {
            let (jazyky, en) = cislo(t).and_then(|c| najdene.get(&c)).cloned().unwrap_or_default();
            let en = en.or_else(|| j.ciastocne.get(t).cloned());
            if !jazyky.is_empty() {
                j.von(t);
                z.push(zaznam(t, jazyky, en, dnes, "wikidata"));
                continue;
            }
            match dalsia_faza(t, faza, tmdb) {
                Some(nf) => {
                    j.fronta.insert(t.clone(), nf);
                    if let Some(en) = en {
                        j.ciastocne.insert(t.clone(), en);
                    }
                }
                None => {
                    j.von(t);
                    z.push(zaznam(t, Vec::new(), en, dnes, "wikidata"));
                }
            }
        }
        let co = format!(
            "Wikidata podľa {} – dávka {}{}",
            if faza == Faza::Imdb { "IMDb" } else { "TMDB" },
            d.len(),
            if o.stav == 200 { String::new() } else { format!(" (odpoveď {})", o.stav) }
        );
        if z.is_empty() {
            return vec![format!("jazyky: {co}, nič nové, vo fronte {}", j.fronta.len())];
        }
        zapis_jazyky(j, &z, &co).into_iter().collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn tmdb_jazyk(
        &mut self,
        j: &mut Jazyky,
        siet: &mut dyn Siet,
        t: &Titul,
        token: &Tajne,
        odtlacok: &str,
        teraz: Instant,
        dnes: u32,
        wikidata: bool,
    ) -> Vec<String> {
        let Some(id) = t.tmdb else {
            let en = j.von(t);
            return zapis_jazyky(j, &[zaznam(t, Vec::new(), en, dnes, zdroj(wikidata, false))], "TMDB")
                .into_iter()
                .collect();
        };
        let auth = format!("Bearer {}", token.odhal());
        let polia = [("Authorization", auth.as_str()), ("Accept", "application/json")];
        let o = match siet.ziadaj(&adresa_tmdb(t.druh, id), &polia) {
            Ok(o) => o,
            Err(e) => {
                let po = self.odklad(teraz, None, TEMPO_TMDB);
                return vec![format!("jazyky: TMDB – {e}, ďalší pokus o {} s", po.as_secs())];
            }
        };
        let (jazyky, nazov) = match o.stav {
            200 => match rozober_tmdb(&o.telo, t.druh) {
                Ok(v) => v,
                Err(e) => {
                    let po = self.odklad(teraz, None, TEMPO_TMDB);
                    return vec![format!("jazyky: {e}, ďalší pokus o {} s", po.as_secs())];
                }
            },
            401 => {
                self.tmdb_odmietnute = true;
                self.odmietnuty = Some(odtlacok.to_string());
                return vec![
                    "jazyky: TMDB token odmietlo (401) – TMDB sa nepoužije, kým nepríde iný token".into(),
                ];
            }
            429 | 500..=599 => {
                let po = self.odklad(teraz, o.retry_after.as_deref(), TEMPO_TMDB);
                return vec![format!("jazyky: TMDB odpovedalo {}, čakám {} s", o.stav, po.as_secs())];
            }
            _ => (Vec::new(), None),
        };
        self.chyb = 0;
        // anglický názov z Wikidata má prednosť (verejný zdroj), inak z TMDB
        let en_wikidata = j.von(t);
        let z_wikidata = en_wikidata.is_some();
        let en = en_wikidata.or(nazov);
        let zdroj = if jazyky.is_empty() || !z_wikidata { zdroj(wikidata, true) } else { "wikidata+tmdb" };
        zapis_jazyky(j, &[zaznam(t, jazyky, en, dnes, zdroj)], "TMDB – 1 titul").into_iter().collect()
    }
}

fn zapis_jazyky(j: &mut Jazyky, z: &[ZaznamJazyka], co: &str) -> Option<String> {
    if z.is_empty() {
        return None;
    }
    let najdenych = z.iter().filter(|x| !x.jazyky.is_empty()).count();
    match j.zapis(z) {
        Ok(()) => Some(format!(
            "jazyky: {co} – zapísaných {} (s jazykom {najdenych}, nenájdených {}), vo fronte {}",
            z.len(),
            z.len() - najdenych,
            j.fronta.len()
        )),
        Err(e) => Some(format!("jazyky: pamäť _krajiny\\JAZYKY.TXT sa nedá zapísať ({:?})", e.kind())),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::krajiny::OdpovedSiete;
    use std::collections::VecDeque;
    use std::time::Duration;

    const TOKEN: &str =
        "eyJhbGciOiJIUzI1NiJ9.vymysleny-skusobny-token-ktory-nie-je-skutocny-xxxxxxxxxxxx.podpis_x";

    fn docasny(meno: &str) -> PathBuf {
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = std::env::temp_dir().join(format!("orchidea-zberac-jazyky-{meno}-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn t(d: Druh, i: Option<&str>, n: Option<u64>) -> Titul {
        Titul::novy(d, i, n).unwrap()
    }

    /// Vymyslená odpoveď SPARQL (čísla a názvy nie sú z knižnice vlastníka): (id, jazyk, anglický názov).
    fn sparql(riadky: &[(&str, Option<&str>, Option<&str>)]) -> Vec<u8> {
        let b: Vec<String> = riadky
            .iter()
            .map(|(id, j, en)| {
                let mut s = format!(r#"{{"id":{{"type":"literal","value":"{id}"}}"#);
                if let Some(j) = j {
                    s += &format!(r#","jazyk":{{"type":"literal","value":"{j}"}}"#);
                }
                if let Some(en) = en {
                    s += &format!(r#","en":{{"xml:lang":"en","type":"literal","value":"{en}"}}"#);
                }
                s + "}"
            })
            .collect();
        format!(r#"{{"head":{{"vars":["id","jazyk","en"]}},"results":{{"bindings":[{}]}}}}"#, b.join(","))
            .into_bytes()
    }

    #[derive(Default)]
    struct Skusobna {
        odpovede: VecDeque<Result<OdpovedSiete, String>>,
        ziadosti: Vec<(String, Vec<(String, String)>)>,
    }

    impl Siet for Skusobna {
        fn ziadaj(&mut self, adresa: &str, polia: &[(&str, &str)]) -> Result<OdpovedSiete, String> {
            self.ziadosti
                .push((adresa.into(), polia.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()));
            self.odpovede.pop_front().expect("skúška nečakala ďalšiu žiadosť")
        }
    }

    fn ok(telo: Vec<u8>) -> Result<OdpovedSiete, String> {
        Ok(OdpovedSiete { stav: 200, retry_after: None, telo })
    }

    fn s_tokenom() -> Nastavenie {
        Nastavenie {
            wikidata: true,
            tmdb: Nastavenie::z_textu(&format!("tmdb_token={TOKEN}")).0.tmdb,
            pozadia_gb: None,
        }
    }

    #[test]
    fn h428_dotaz_a_rozbor_sparql() {
        let d = dotaz("P345", &["tt0000001".into(), "x\" } DROP".into()]);
        assert!(d.contains(r#"VALUES ?id { "tt0000001" }"#), "{d}");
        assert!(
            d.contains("wdt:P364 ?j") && d.contains("wdt:P218 ?jazyk") && d.contains("LANG(?en) = \"en\"")
        );
        assert!(!d.contains("DROP"));
        let a = adresa_wikidata("P4947", &["11".into()]);
        assert!(
            a.starts_with("https://query.wikidata.org/sparql?query=SELECT%20%3Fid")
                && a.ends_with("&format=json")
        );
        assert!(!a.contains(' ') && !a.contains('"'));
        let m = rozober_sparql(&sparql(&[
            ("tt0000001", Some("ko"), Some("Invented Title")),
            ("tt0000001", Some("KO"), Some("Other Label")),
            ("tt0000002", Some("fr"), None),
            ("tt0000002", Some("en"), None),
            ("tt0000003", None, Some("Only Label")),
            ("tt0000004", Some("eng"), None),
            ("tt0000005", None, None),
        ]))
        .unwrap();
        assert_eq!(m["tt0000001"], (vec!["ko".to_string()], Some("Invented Title".to_string())));
        assert_eq!(m["tt0000002"].0, ["en", "fr"], "zoradené – prvý vždy ten istý");
        assert_eq!(m["tt0000003"], (vec![], Some("Only Label".to_string())));
        assert_eq!(m["tt0000004"], (vec![], None), "neplatný kód preč");
        assert_eq!(m["tt0000005"], (vec![], None));
        assert!(rozober_sparql(b"<html>").is_err());
        assert!(rozober_sparql(br#"{"head":{}}"#).is_err());
    }

    #[test]
    fn h428_rozbor_tmdb() {
        assert_eq!(adresa_tmdb(Druh::Film, 11), "https://api.themoviedb.org/3/movie/11?language=en-US");
        assert_eq!(adresa_tmdb(Druh::Serial, 7), "https://api.themoviedb.org/3/tv/7?language=en-US");
        let f = br#"{"original_language":"ko","title":"Invented Title","original_title":"x"}"#;
        assert_eq!(rozober_tmdb(f, Druh::Film).unwrap(), (vec!["ko".into()], Some("Invented Title".into())));
        let s = br#"{"original_language":"EN","name":"Invented Series","title":"zle"}"#;
        assert_eq!(
            rozober_tmdb(s, Druh::Serial).unwrap(),
            (vec!["en".into()], Some("Invented Series".into()))
        );
        assert_eq!(rozober_tmdb(br#"{"original_language":"xx"}"#, Druh::Film).unwrap(), (vec![], None));
        assert_eq!(rozober_tmdb(br#"{"original_language":"cn"}"#, Druh::Film).unwrap().0, ["zh"]);
        assert!(rozober_tmdb(b"nie", Druh::Film).is_err());
    }

    /// Fronta len pre tituly bez údaja, dávka Wikidata (spoločné tempo s krajinami), anglický názov z Wikidata
    /// podržaný do TMDB, token len v poli Authorization, pamäť len pridávaním; PC odpovedá z toho istého súboru.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI v CI nemá dočasný priečinok (temp_dir)")]
    fn h428_hladanie_a_pamat_len_pridavanim() {
        let k0 = docasny("hladanie");
        let d = kk::den_z_datumu("2026-12-25").unwrap();
        let mut j = Jazyky::novy(&k0);
        let a = t(Druh::Film, Some("tt0000001"), Some(11));
        let b = t(Druh::Film, Some("tt0000002"), Some(12));
        let c = t(Druh::Serial, None, Some(7));
        let tituly = [a.clone(), b.clone(), c.clone()];
        let (v, p) = j.odpovedz(&tituly, d, true);
        assert!(v.iter().all(|r| *r == VysledokJazyka::Nezistene));
        assert_eq!(p, PoctyJazykov { s_jazykom: 0, nenajdenych: 0, nezistenych: 3 });
        assert_eq!(j.vo_fronte(), 3);
        let n = s_tokenom();
        let mut h = Hladanie::default();
        let mut s = Skusobna::default();
        let t0 = Instant::now();
        // 1. Wikidata podľa IMDb: a → ko + názov; b → len anglický názov (jazyk hľadá ďalšia fáza)
        s.odpovede.push_back(ok(sparql(&[
            ("tt0000001", Some("ko"), Some("Invented Title")),
            ("tt0000002", None, Some("Second Invented")),
        ])));
        assert!(matches!(h.krok_jazykov(&mut j, &mut s, &n, t0, d), Krok::Hotovo(_)));
        assert!(s.ziadosti[0].0.contains("P345") && s.ziadosti[0].0.contains("P364"));
        assert!(!s.ziadosti[0].1.iter().any(|(k, _)| k == "Authorization"), "Wikidata bez tokenu");
        // spoločné tempo: hneď ďalší krok čaká
        assert_eq!(
            h.krok_jazykov(&mut j, &mut s, &n, t0 + Duration::from_secs(1), d),
            Krok::Cakaj(Duration::from_secs(4))
        );
        // 2. Wikidata podľa TMDB – filmy (b): nič; 3. seriály (c): nič
        s.odpovede.push_back(ok(sparql(&[])));
        h.krok_jazykov(&mut j, &mut s, &n, t0 + Duration::from_secs(5), d);
        assert!(s.ziadosti[1].0.contains("P4947") && s.ziadosti[1].0.contains("%2212%22"));
        s.odpovede.push_back(ok(sparql(&[])));
        h.krok_jazykov(&mut j, &mut s, &n, t0 + Duration::from_secs(10), d);
        assert!(s.ziadosti[2].0.contains("P4983"));
        // 4. TMDB – b (film 12): jazyk z TMDB, názov z Wikidata ostane
        s.odpovede.push_back(ok(br#"{"original_language":"ja","title":"TMDB Title"}"#.to_vec()));
        h.krok_jazykov(&mut j, &mut s, &n, t0 + Duration::from_secs(11), d);
        let (adr, polia) = &s.ziadosti[3];
        assert_eq!(adr, "https://api.themoviedb.org/3/movie/12?language=en-US");
        assert!(polia.iter().any(|(k, v)| k == "Authorization" && *v == format!("Bearer {TOKEN}")));
        // 5. TMDB – c (seriál 7): 404 → nenájdené
        s.odpovede.push_back(Ok(OdpovedSiete { stav: 404, retry_after: None, telo: vec![] }));
        h.krok_jazykov(&mut j, &mut s, &n, t0 + Duration::from_secs(14), d);
        assert_eq!(h.krok_jazykov(&mut j, &mut s, &n, t0 + Duration::from_secs(30), d), Krok::Nic);
        let text = std::fs::read_to_string(k0.join("_krajiny/JAZYKY.TXT")).unwrap();
        assert_eq!(
            text,
            "tt0000001|11-film|ko|Invented Title|2026-12-25|wikidata\r\n\
             tt0000002|12-film|ja|Second Invented|2026-12-25|wikidata+tmdb\r\n\
             -|7-serial|-|-|2026-12-25|wikidata+tmdb\r\n"
        );
        assert!(!text.contains("eyJ"), "token nikdy do pamäte");
        // odpoveď z pamäte – aj PC (nový zberač z toho istého súboru), bez fronty
        let mut pc = Jazyky::novy(&k0);
        let (v, p) = pc.odpovedz(&tituly, d + 1, false);
        assert_eq!(
            v[0],
            VysledokJazyka::Zistene { jazyky: vec!["ko".into()], anglicky: Some("Invented Title".into()) }
        );
        assert_eq!(p, PoctyJazykov { s_jazykom: 2, nenajdenych: 1, nezistenych: 0 });
        assert_eq!(pc.vo_fronte(), 0);
        // nenájdené po 30 dňoch znova do fronty – nový riadok sa pridá, starý ostane
        let (v, _) = j.odpovedz(std::slice::from_ref(&c), d + 30, true);
        assert_eq!((v[0].clone(), j.vo_fronte()), (VysledokJazyka::Nezistene, 1));
        s.odpovede.push_back(ok(sparql(&[("7", Some("de"), None)])));
        h.krok_jazykov(&mut j, &mut s, &n, t0 + Duration::from_secs(60), d + 30);
        let text2 = std::fs::read_to_string(k0.join("_krajiny/JAZYKY.TXT")).unwrap();
        assert!(text2.starts_with(&text) && text2.ends_with("-|7-serial|de|-|2027-01-24|wikidata\r\n"));
        let _ = std::fs::remove_dir_all(&k0);
    }

    /// **Odpoveď krabičke** z pamätí na disku (PC – bez hľadania): s poľom `jazyky=1` šesť polí, bez neho po starom
    /// (starší KLÍČ); počty do okna bez čísel a názvov.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI v CI nemá dočasný priečinok (temp_dir)")]
    fn h428_odpoved_krabicke_s_jazykmi_aj_po_starom() {
        let k0 = docasny("odpoved");
        std::fs::create_dir_all(k0.join("_krajiny")).unwrap();
        std::fs::write(k0.join("_krajiny/KRAJINY.TXT"), "tt0000001|11-film|KR|2026-12-25|wikidata\r\n")
            .unwrap();
        std::fs::write(
            k0.join("_krajiny/JAZYKY.TXT"),
            "tt0000001|11-film|ko|Invented Title|2026-12-25|wikidata\r\n",
        )
        .unwrap();
        let z = b"film|tt0000001|11\nserial|-|7\n";
        let (o, p) = crate::krajiny::odpoved_krabicke(&k0, z, false, None, true).unwrap();
        assert_eq!(
            String::from_utf8(o).unwrap(),
            "film|tt0000001|11|KR|ko|Invented Title\nserial|-|7|?|?|-\n"
        );
        assert_eq!(p.jazyky, Some(PoctyJazykov { s_jazykom: 1, nenajdenych: 0, nezistenych: 1 }));
        let popis = p.popis();
        assert!(
            popis.ends_with("; jazyk originálu: s jazykom 1, nenájdených 0, zatiaľ nezistených 1"),
            "{popis}"
        );
        assert!(!popis.contains("Invented") && !popis.contains("0000001"));
        let (o, p) = crate::krajiny::odpoved_krabicke(&k0, z, false, None, false).unwrap();
        assert_eq!(String::from_utf8(o).unwrap(), "film|tt0000001|11|KR\nserial|-|7|?\n");
        assert_eq!(p.jazyky, None);
        let _ = std::fs::remove_dir_all(&k0);
    }

    /// 429: čakanie podľa Retry-After (odklad spoločný s krajinami); 401: TMDB sa nepoužije; bez Wikidata a tokenu
    /// sa nič nehľadá.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI v CI nemá dočasný priečinok (temp_dir)")]
    fn h428_retry_after_401_a_vypnute() {
        let k0 = docasny("chyby");
        let d = kk::den_z_datumu("2026-12-25").unwrap();
        let mut j = Jazyky::novy(&k0);
        let a = t(Druh::Film, Some("tt0000001"), Some(11));
        j.odpovedz(std::slice::from_ref(&a), d, true);
        let n = s_tokenom();
        let mut h = Hladanie::default();
        let mut s = Skusobna::default();
        let t0 = Instant::now();
        s.odpovede.push_back(Ok(OdpovedSiete { stav: 429, retry_after: Some("30".into()), telo: vec![] }));
        let r = h.krok_jazykov(&mut j, &mut s, &n, t0, d);
        assert!(matches!(&r, Krok::Hotovo(x) if x[0].contains("429") && x[0].contains("30 s")), "{r:?}");
        assert_eq!(
            h.krok_jazykov(&mut j, &mut s, &n, t0 + Duration::from_secs(10), d),
            Krok::Cakaj(Duration::from_secs(20))
        );
        s.odpovede.push_back(ok(sparql(&[])));
        h.krok_jazykov(&mut j, &mut s, &n, t0 + Duration::from_secs(30), d);
        s.odpovede.push_back(ok(sparql(&[])));
        h.krok_jazykov(&mut j, &mut s, &n, t0 + Duration::from_secs(40), d);
        s.odpovede.push_back(Ok(OdpovedSiete { stav: 401, retry_after: None, telo: vec![] }));
        let r = h.krok_jazykov(&mut j, &mut s, &n, t0 + Duration::from_secs(50), d);
        assert!(matches!(&r, Krok::Hotovo(x) if x[0].contains("401") && !x[0].contains("eyJ")), "{r:?}");
        let pocet = s.ziadosti.len();
        h.krok_jazykov(&mut j, &mut s, &n, t0 + Duration::from_secs(60), d);
        assert_eq!((s.ziadosti.len(), j.vo_fronte()), (pocet, 0));
        let text = std::fs::read_to_string(k0.join("_krajiny/JAZYKY.TXT")).unwrap();
        assert_eq!(text, "tt0000001|11-film|-|-|2026-12-25|wikidata\r\n");
        // bez hľadania (PC, alebo vypnuté zdroje): odpoveď „?“, fronta prázdna
        let mut j2 = Jazyky::novy(&docasny("vypnute"));
        let (v, _) = j2.odpovedz(std::slice::from_ref(&a), d, false);
        assert_eq!((v[0].clone(), j2.vo_fronte()), (VysledokJazyka::Nezistene, 0));
        let _ = std::fs::remove_dir_all(&k0);
    }
}

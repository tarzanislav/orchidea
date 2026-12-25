//! **Zdroje IPTV a ich uloženie** – zoznam M3U (adresa a voliteľný program XMLTV) alebo služba Xtream (server,
//! meno, heslo); obľúbené stanice a posledná stanica.
//!
//! Na karte sú dva záznamy ([`Zaznam`]): **zdroje** (s heslami – menia sa zriedka) a **stav** (obľúbené, posledná
//! stanica – menia sa často). KLÍČ uloží každý do vlastného slotu na karte rovnako ako S3 (R429: dva sloty
//! s poradovým číslom a CRC-32, oddiel pripojený len na čas zápisu); tu je rozhranie [`UlozenieZdrojov`], pamäť
//! [`PametZdrojov`] a **stály textový formát s verziou** (JSON podľa RFC 8259, [`ZoznamZdrojov::zapis`],
//! [`StavIptv::zapis`]). Šifrovanie nie – kľúč z verejného kódu by bol len zdanie (ako R429).
//!
//! **Súkromie:** `Debug` zdroja skryje heslo aj meno účtu a prihlasovacie údaje v adresách
//! ([`orchidea_media::odkaz::bez_hesla`]); do záznamu krabičky a do zberača meraní nejde ani jedno.
//!
//! Vlastník: IPTV a Xtream v LÝRE, 4. 12. 2026 (úloha I1).

use std::collections::HashMap;
use std::io;
use std::sync::{Arc, Mutex};

use orchidea_media::json::{self, Json};
use orchidea_media::odkaz::bez_hesla;
use orchidea_media::xtream::PrihlasenieXtream;
use orchidea_siet::http::Url;

use crate::chyba::Chyba;
use crate::model::KlucStanice;

/// Meno formátu zoznamu zdrojov (prvé pole JSON).
pub const FORMAT_ZDROJOV: &str = "orchidea-iptv-zdroje";
/// Meno formátu stavu (obľúbené, posledná stanica).
pub const FORMAT_STAVU: &str = "orchidea-iptv-stav";
/// Verzia formátov, ktorú táto knižnica zapisuje a číta. Nové polia sa pridávajú bez zmeny verzie (neznáme polia
/// sa ignorujú); nová verzia = nezlučiteľná zmena – staršia knižnica ju odmietne, nikdy ju neprepíše potichu.
pub const VERZIA_FORMATU: u64 = 1;
/// Najväčší záznam na karte – pod 64 KiB slotu KLÍČA (R429).
pub const NAJVIAC_BAJTOV_ZAZNAMU: usize = 60 * 1024;
/// Najviac zdrojov.
pub const NAJVIAC_ZDROJOV: usize = 32;
/// Najviac obľúbených staníc (aj s dlhými kľúčmi M3U sa zmestia do jedného záznamu).
pub const NAJVIAC_OBLUBENYCH: usize = 400;
/// Najdlhšia adresa zdroja (zoznamy M3U s tokenmi v otázke).
pub const NAJDLHSIA_ADRESA: usize = 2048;
/// Najdlhšia menovka zdroja, meno účtu a heslo.
pub const NAJDLHSI_TEXT: usize = 256;
/// Najdlhší kľúč stanice ([`KlucStanice::stanica`]).
pub const NAJDLHSI_KLUC: usize = 128;

/// Zdroj IPTV.
#[derive(Clone, PartialEq, Eq)]
pub enum Zdroj {
    /// Zoznam staníc M3U (rozšírené M3U); `epg` = adresa programu XMLTV, ak ju vlastník zadal (nahradí `url-tvg`
    /// z hlavičky zoznamu).
    M3u { adresa: String, epg: Option<String> },
    /// Služba Xtream – `server` je základ adresy (`http://iptv.example:8080`, bez `player_api.php`).
    Xtream { server: String, meno: String, heslo: String },
}

impl std::fmt::Debug for Zdroj {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Zdroj::M3u { adresa, epg } => {
                write!(f, "M3u({}", bez_hesla(adresa))?;
                if let Some(e) = epg {
                    write!(f, ", program {}", bez_hesla(e))?;
                }
                write!(f, ")")
            }
            Zdroj::Xtream { server, .. } => write!(f, "Xtream({}, meno …, heslo …)", bez_hesla(server)),
        }
    }
}

/// Text bez riadiacich znakov, neprázdny, najviac `najviac` bajtov.
fn platny_text(t: &str, co: &str, najviac: usize) -> Result<(), Chyba> {
    if t.is_empty() {
        return Err(Chyba::Nastavenia(format!("{co} je prázdne")));
    }
    if t.len() > najviac {
        return Err(Chyba::Nastavenia(format!("{co} je dlhšie ako {najviac} B")));
    }
    if t.chars().any(char::is_control) {
        return Err(Chyba::Nastavenia(format!("{co} obsahuje riadiace znaky")));
    }
    Ok(())
}

/// Adresa `http://` alebo `https://` (bez schémy → `http://`), ktorú vie otvoriť sieť ORCHIDEE.
fn platna_adresa(a: &str, co: &str) -> Result<String, Chyba> {
    let a = a.trim();
    platny_text(a, co, NAJDLHSIA_ADRESA)?;
    let a = if a.contains("://") { a.to_string() } else { format!("http://{a}") };
    Url::rozober(&a).map_err(|_| Chyba::Nastavenia(format!("{co}: neplatná adresa „{}“", bez_hesla(&a))))?;
    Ok(a)
}

/// Odkóduje `%XX` (RFC 3986, 2.1) a `+` v otázke formulára; neplatné UTF-8 → `None`.
fn odkoduj(t: &str) -> Option<String> {
    let b = t.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' => {
                let h = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
                v.push(u8::from_str_radix(h, 16).ok()?);
                i += 3;
            }
            b'+' => {
                v.push(b' ');
                i += 1;
            }
            c => {
                v.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(v).ok()
}

impl Zdroj {
    /// Zoznam M3U; adresa bez schémy dostane `http://`. Chyba = neplatná adresa (text bez hesla).
    pub fn m3u(adresa: &str, epg: Option<&str>) -> Result<Zdroj, Chyba> {
        let adresa = platna_adresa(adresa, "adresa zoznamu")?;
        let epg = match epg.map(str::trim).filter(|e| !e.is_empty()) {
            Some(e) => Some(platna_adresa(e, "adresa programu")?),
            None => None,
        };
        Ok(Zdroj::M3u { adresa, epg })
    }

    /// Služba Xtream; zo servera sa odstráni `player_api.php` či `get.php` a lomka na konci, bez schémy `http://`
    /// ([`PrihlasenieXtream::nove`]).
    pub fn xtream(server: &str, meno: &str, heslo: &str) -> Result<Zdroj, Chyba> {
        platny_text(server.trim(), "adresa servera", NAJDLHSIA_ADRESA)?;
        platny_text(meno, "meno účtu", NAJDLHSI_TEXT)?;
        platny_text(heslo, "heslo", NAJDLHSI_TEXT)?;
        let p = PrihlasenieXtream::nove(server, meno, heslo);
        let u = Url::rozober(&p.server)
            .map_err(|_| Chyba::Nastavenia(format!("neplatná adresa servera „{}“", bez_hesla(&p.server))))?;
        if u.cesta.contains('?') {
            return Err(Chyba::Nastavenia("adresa servera Xtream nesmie mať otázku (?)".into()));
        }
        Ok(Zdroj::Xtream { server: p.server, meno: p.meno, heslo: p.heslo })
    }

    /// Adresa zoznamu Xtream (`…/get.php?username=…&password=…`, aj `player_api.php`) → zdroj Xtream (vlastník
    /// často dostane od poskytovateľa len túto adresu); iná adresa → `None`.
    pub fn xtream_z_adresy(adresa: &str) -> Option<Zdroj> {
        let a = adresa.trim();
        let (zaklad, otazka) = a.split_once('?')?;
        let server = zaklad.strip_suffix("/get.php").or_else(|| zaklad.strip_suffix("/player_api.php"))?;
        let mut meno = None;
        let mut heslo = None;
        for c in otazka.split('&') {
            match c.split_once('=') {
                Some(("username", v)) => meno = odkoduj(v),
                Some(("password", v)) => heslo = odkoduj(v),
                _ => {}
            }
        }
        Zdroj::xtream(server, &meno?, &heslo?).ok()
    }

    /// Znova overí zdroj (napr. po načítaní z karty).
    pub fn over(&self) -> Result<(), Chyba> {
        let novy = match self {
            Zdroj::M3u { adresa, epg } => Zdroj::m3u(adresa, epg.as_deref())?,
            Zdroj::Xtream { server, meno, heslo } => Zdroj::xtream(server, meno, heslo)?,
        };
        if &novy == self { Ok(()) } else { Err(Chyba::Nastavenia("zdroj nie je v ustálenom tvare".into())) }
    }

    /// Prihlásenie Xtream (len zdroj Xtream).
    pub fn prihlasenie(&self) -> Option<PrihlasenieXtream> {
        match self {
            Zdroj::Xtream { server, meno, heslo } => {
                Some(PrihlasenieXtream { server: server.clone(), meno: meno.clone(), heslo: heslo.clone() })
            }
            Zdroj::M3u { .. } => None,
        }
    }

    /// Popis na obrazovku a do záznamu – adresa bez prihlasovacích údajov, meno účtu ani heslo nie.
    pub fn na_zobrazenie(&self) -> String {
        match self {
            Zdroj::M3u { adresa, .. } => format!("M3U {}", bez_hesla(adresa)),
            Zdroj::Xtream { server, .. } => format!("Xtream {}", bez_hesla(server)),
        }
    }
}

/// Zdroj, ako ho vlastník pridal: stály identifikátor (kľúč obľúbených), menovka na obrazovku a zdroj.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZdrojIptv {
    /// `z1`, `z2` … – pridelí [`ZoznamZdrojov::pridaj`], nikdy sa nepoužije znova
    pub id: String,
    pub menovka: String,
    pub zdroj: Zdroj,
}

/// Zdroje vlastníka v poradí pridania.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoznamZdrojov {
    pub zdroje: Vec<ZdrojIptv>,
    /// číslo ďalšieho identifikátora (identifikátor odobratého zdroja sa už nepoužije – staré obľúbené sa
    /// nepripíšu novému zdroju)
    dalsie: u64,
}

impl Default for ZoznamZdrojov {
    fn default() -> Self {
        ZoznamZdrojov { zdroje: Vec::new(), dalsie: 1 }
    }
}

impl ZoznamZdrojov {
    /// Pridá zdroj s menovkou (neprázdna, najviac 256 B). Vráti nový zdroj.
    pub fn pridaj(&mut self, menovka: &str, zdroj: Zdroj) -> Result<&ZdrojIptv, Chyba> {
        let menovka = menovka.trim();
        platny_text(menovka, "menovka zdroja", NAJDLHSI_TEXT)?;
        zdroj.over()?;
        if self.zdroje.len() >= NAJVIAC_ZDROJOV {
            return Err(Chyba::Limit(format!("najviac {NAJVIAC_ZDROJOV} zdrojov")));
        }
        let id = format!("z{}", self.dalsie);
        self.dalsie += 1;
        self.zdroje.push(ZdrojIptv { id, menovka: menovka.to_string(), zdroj });
        Ok(&self.zdroje[self.zdroje.len() - 1])
    }

    /// Odoberie zdroj (obľúbené z neho odoberie [`StavIptv::odober_zdroj`]).
    pub fn odober(&mut self, id: &str) -> Option<ZdrojIptv> {
        let i = self.zdroje.iter().position(|z| z.id == id)?;
        Some(self.zdroje.remove(i))
    }

    pub fn zdroj(&self, id: &str) -> Option<&ZdrojIptv> {
        self.zdroje.iter().find(|z| z.id == id)
    }

    /// Text na kartu (JSON, verzia [`VERZIA_FORMATU`]):
    /// `{"format":"orchidea-iptv-zdroje","verzia":1,"dalsie":3,"zdroje":[{"id":"z1","menovka":"…","druh":"m3u",
    /// "adresa":"…","epg":"…"},{"id":"z2","menovka":"…","druh":"xtream","server":"…","meno":"…","heslo":"…"}]}`.
    pub fn zapis(&self) -> String {
        let t = |s: &str| Json::Text(s.to_string());
        let zdroje = self
            .zdroje
            .iter()
            .map(|z| {
                let mut o = vec![("id".to_string(), t(&z.id)), ("menovka".to_string(), t(&z.menovka))];
                match &z.zdroj {
                    Zdroj::M3u { adresa, epg } => {
                        o.push(("druh".into(), t("m3u")));
                        o.push(("adresa".into(), t(adresa)));
                        if let Some(e) = epg {
                            o.push(("epg".into(), t(e)));
                        }
                    }
                    Zdroj::Xtream { server, meno, heslo } => {
                        o.push(("druh".into(), t("xtream")));
                        o.push(("server".into(), t(server)));
                        o.push(("meno".into(), t(meno)));
                        o.push(("heslo".into(), t(heslo)));
                    }
                }
                Json::Objekt(o)
            })
            .collect();
        Json::Objekt(vec![
            ("format".into(), t(FORMAT_ZDROJOV)),
            ("verzia".into(), Json::Cislo(VERZIA_FORMATU.to_string())),
            ("dalsie".into(), Json::Cislo(self.dalsie.to_string())),
            ("zdroje".into(), Json::Pole(zdroje)),
        ])
        .zapis()
    }

    /// Rozbor textu z karty ([`ZoznamZdrojov::zapis`]). Neznáma verzia alebo zlý zdroj je chyba (nikdy sa
    /// potichu nezahodí); neznáme polia sa ignorujú.
    pub fn rozober(b: &[u8]) -> Result<ZoznamZdrojov, Chyba> {
        let j = hlavicka(b, FORMAT_ZDROJOV)?;
        let mut z = ZoznamZdrojov::default();
        let text = |o: &Json, k: &str| o.kluc(k).and_then(Json::text);
        for o in j.kluc("zdroje").map(Json::prvky).unwrap_or_default() {
            let chyba = |co: &str| Chyba::Nastavenia(format!("zdroj bez poľa {co}"));
            let id = text(o, "id").filter(|i| !i.is_empty()).ok_or_else(|| chyba("id"))?;
            let menovka = text(o, "menovka").ok_or_else(|| chyba("menovka"))?;
            let zdroj = match text(o, "druh").as_deref() {
                Some("m3u") => Zdroj::M3u {
                    adresa: text(o, "adresa").ok_or_else(|| chyba("adresa"))?,
                    epg: text(o, "epg"),
                },
                Some("xtream") => Zdroj::Xtream {
                    server: text(o, "server").ok_or_else(|| chyba("server"))?,
                    meno: text(o, "meno").ok_or_else(|| chyba("meno"))?,
                    heslo: text(o, "heslo").ok_or_else(|| chyba("heslo"))?,
                },
                _ => return Err(Chyba::Nastavenia("neznámy druh zdroja".into())),
            };
            zdroj.over()?;
            platny_text(&menovka, "menovka zdroja", NAJDLHSI_TEXT)?;
            if id.len() > 16 || z.zdroj(&id).is_some() {
                return Err(Chyba::Nastavenia("zlý alebo opakovaný identifikátor zdroja".into()));
            }
            if z.zdroje.len() >= NAJVIAC_ZDROJOV {
                return Err(Chyba::Limit(format!("najviac {NAJVIAC_ZDROJOV} zdrojov")));
            }
            if let Some(n) = id.strip_prefix('z').and_then(|n| n.parse::<u64>().ok()) {
                z.dalsie = z.dalsie.max(n + 1);
            }
            z.zdroje.push(ZdrojIptv { id, menovka, zdroj });
        }
        if let Some(d) = j.kluc("dalsie").and_then(Json::cele) {
            z.dalsie = z.dalsie.max(d);
        }
        Ok(z)
    }
}

/// Spoločná hlavička záznamu: formát a verzia.
fn hlavicka(b: &[u8], format: &str) -> Result<Json, Chyba> {
    if b.len() > NAJVIAC_BAJTOV_ZAZNAMU {
        return Err(Chyba::Limit(format!("záznam má viac ako {NAJVIAC_BAJTOV_ZAZNAMU} B")));
    }
    let j = json::rozober(b).map_err(|_| Chyba::Nastavenia("záznam nie je JSON".into()))?;
    if j.kluc("format").and_then(Json::text).as_deref() != Some(format) {
        return Err(Chyba::Nastavenia(format!("záznam nie je {format}")));
    }
    match j.kluc("verzia").and_then(Json::cele) {
        Some(VERZIA_FORMATU) => Ok(j),
        Some(v) => Err(Chyba::Nastavenia(format!("verzia {v} – táto LÝRA vie len verziu {VERZIA_FORMATU}"))),
        None => Err(Chyba::Nastavenia("záznam bez verzie".into())),
    }
}

/// Obľúbené stanice a posledná stanica – záznam [`Zaznam::Stav`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StavIptv {
    /// v poradí pridania
    pub oblubene: Vec<KlucStanice>,
    pub posledna: Option<KlucStanice>,
}

fn platny_kluc(k: &KlucStanice) -> Result<(), Chyba> {
    platny_text(&k.zdroj, "zdroj stanice", 16)?;
    platny_text(&k.stanica, "kľúč stanice", NAJDLHSI_KLUC)
}

impl StavIptv {
    pub fn je_oblubena(&self, k: &KlucStanice) -> bool {
        self.oblubene.contains(k)
    }

    /// Pridá stanicu medzi obľúbené alebo ju odoberie; vráti nový stav (`true` = obľúbená).
    pub fn prepni_oblubenu(&mut self, k: &KlucStanice) -> Result<bool, Chyba> {
        if let Some(i) = self.oblubene.iter().position(|x| x == k) {
            self.oblubene.remove(i);
            return Ok(false);
        }
        platny_kluc(k)?;
        if self.oblubene.len() >= NAJVIAC_OBLUBENYCH {
            return Err(Chyba::Limit(format!("najviac {NAJVIAC_OBLUBENYCH} obľúbených staníc")));
        }
        self.oblubene.push(k.clone());
        if self.zapis().len() > NAJVIAC_BAJTOV_ZAZNAMU {
            self.oblubene.pop();
            return Err(Chyba::Limit(format!("obľúbené sa nezmestia do {NAJVIAC_BAJTOV_ZAZNAMU} B")));
        }
        Ok(true)
    }

    /// Zapamätá poslednú stanicu (KLÍČ ju uloží až pri odchode z IPTV alebo zastavení – karta sa nezapisuje pri
    /// každom prepnutí).
    pub fn nastav_poslednu(&mut self, k: &KlucStanice) -> Result<(), Chyba> {
        platny_kluc(k)?;
        self.posledna = Some(k.clone());
        Ok(())
    }

    /// Odoberie obľúbené a poslednú stanicu odobratého zdroja.
    pub fn odober_zdroj(&mut self, zdroj: &str) {
        self.oblubene.retain(|k| k.zdroj != zdroj);
        if self.posledna.as_ref().is_some_and(|k| k.zdroj == zdroj) {
            self.posledna = None;
        }
    }

    /// Text na kartu (JSON, verzia [`VERZIA_FORMATU`]): `{"format":"orchidea-iptv-stav","verzia":1,
    /// "oblubene":[["z1","x101"],["z2","n:Jednotka"]],"posledna":["z1","x101"]}`.
    pub fn zapis(&self) -> String {
        let par =
            |k: &KlucStanice| Json::Pole(vec![Json::Text(k.zdroj.clone()), Json::Text(k.stanica.clone())]);
        let mut o = vec![
            ("format".to_string(), Json::Text(FORMAT_STAVU.into())),
            ("verzia".to_string(), Json::Cislo(VERZIA_FORMATU.to_string())),
            ("oblubene".to_string(), Json::Pole(self.oblubene.iter().map(par).collect())),
        ];
        if let Some(k) = &self.posledna {
            o.push(("posledna".into(), par(k)));
        }
        Json::Objekt(o).zapis()
    }

    /// Rozbor textu z karty ([`StavIptv::zapis`]); neplatné kľúče sa vynechajú (stav nie je dôležitý ako zdroje).
    pub fn rozober(b: &[u8]) -> Result<StavIptv, Chyba> {
        let j = hlavicka(b, FORMAT_STAVU)?;
        let kluc = |p: &Json| {
            let v = p.prvky();
            let k = KlucStanice { zdroj: v.first()?.text()?, stanica: v.get(1)?.text()? };
            platny_kluc(&k).ok().map(|_| k)
        };
        let mut s = StavIptv::default();
        for p in j.kluc("oblubene").map(Json::prvky).unwrap_or_default() {
            if let Some(k) = kluc(p)
                && !s.oblubene.contains(&k)
                && s.oblubene.len() < NAJVIAC_OBLUBENYCH
            {
                s.oblubene.push(k);
            }
        }
        s.posledna = j.kluc("posledna").and_then(kluc);
        Ok(s)
    }
}

/// Záznam v úložisku – KLÍČ každý uloží do vlastného slotu (meno [`Zaznam::meno`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Zaznam {
    /// zdroje s heslami ([`ZoznamZdrojov`])
    Zdroje,
    /// obľúbené a posledná stanica ([`StavIptv`])
    Stav,
    /// posledné pozerané stanice (História Živej TV – KLÍČ, vlákno F)
    Historia,
    /// H80: zapamätaný jazyk zvuku staníc (KLÍČ – voľba vlastníka na živej stanici)
    JazykyZvuku,
    /// H79/H83: skryté skupiny (mená po riadkoch – zadanie z telefónu alebo PC); zoznam kategórií ich neukáže
    SkryteSkupiny,
    /// H202: obľúbené filmy a seriály (VOD) – KLÍČ, zvlášť od obľúbených staníc
    OblubeneVod,
    /// **H441:** pamäť polohy filmov a dielov VOD (KLÍČ – vlastná pamäť IPTV, nie Pokračovať servera médií)
    PolohyVod,
    /// **H441:** voľba „Pamätať polohu IPTV“ (`ano` / `nie`; bez záznamu zapnuté) – Nastavenia na TV aj KLÍČ
    PamatatPolohu,
}

impl Zaznam {
    /// Meno slotu na karte.
    pub fn meno(self) -> &'static str {
        match self {
            Zaznam::Zdroje => "zdroje",
            Zaznam::Stav => "stav",
            Zaznam::Historia => "historia",
            Zaznam::JazykyZvuku => "jazyky_zvuku",
            Zaznam::SkryteSkupiny => "skryte",
            Zaznam::OblubeneVod => "oblubene_vod",
            Zaznam::PolohyVod => "polohy_vod",
            Zaznam::PamatatPolohu => "pamatat_polohu",
        }
    }
}

/// Kam sa ukladajú nastavenia IPTV. Implementuje KLÍČ (karta, R429) a [`PametZdrojov`] (skúšky, počítač).
pub trait UlozenieZdrojov {
    /// Obsah záznamu; `None` = ešte nič uložené (alebo zmazané).
    fn citaj(&mut self, z: Zaznam) -> io::Result<Option<Vec<u8>>>;
    /// Uloží záznam **atomicky** – po výpadku ostane buď starý, alebo nový obsah, nikdy polovica.
    fn zapis(&mut self, z: Zaznam, udaje: &[u8]) -> io::Result<()>;
    /// Zmaže záznam; neexistujúci nie je chyba.
    fn zmaz(&mut self, z: Zaznam) -> io::Result<()>;
}

impl ZoznamZdrojov {
    /// Zdroje z úložiska (nič uložené = prázdny zoznam).
    pub fn nacitaj(u: &mut dyn UlozenieZdrojov) -> Result<ZoznamZdrojov, Chyba> {
        match u.citaj(Zaznam::Zdroje).map_err(Chyba::Ulozenie)? {
            Some(b) => ZoznamZdrojov::rozober(&b),
            None => Ok(ZoznamZdrojov::default()),
        }
    }

    /// Uloží zdroje (najviac [`NAJVIAC_BAJTOV_ZAZNAMU`]).
    pub fn uloz(&self, u: &mut dyn UlozenieZdrojov) -> Result<(), Chyba> {
        uloz_zaznam(u, Zaznam::Zdroje, self.zapis())
    }
}

impl StavIptv {
    /// Stav z úložiska (nič uložené = prázdny).
    pub fn nacitaj(u: &mut dyn UlozenieZdrojov) -> Result<StavIptv, Chyba> {
        match u.citaj(Zaznam::Stav).map_err(Chyba::Ulozenie)? {
            Some(b) => StavIptv::rozober(&b),
            None => Ok(StavIptv::default()),
        }
    }

    /// Uloží stav (najviac [`NAJVIAC_BAJTOV_ZAZNAMU`]).
    pub fn uloz(&self, u: &mut dyn UlozenieZdrojov) -> Result<(), Chyba> {
        uloz_zaznam(u, Zaznam::Stav, self.zapis())
    }
}

fn uloz_zaznam(u: &mut dyn UlozenieZdrojov, z: Zaznam, text: String) -> Result<(), Chyba> {
    if text.len() > NAJVIAC_BAJTOV_ZAZNAMU {
        return Err(Chyba::Limit(format!("záznam {} má viac ako {NAJVIAC_BAJTOV_ZAZNAMU} B", z.meno())));
    }
    u.zapis(z, text.as_bytes()).map_err(Chyba::Ulozenie)
}

/// Záznamy v pamäti a počet zápisov.
type ObsahPamate = (HashMap<Zaznam, Vec<u8>>, usize);

/// Nastavenia len v pamäti (skúšky, počítač bez karty). Kópie zdieľajú ten istý obsah; `Debug` obsah nevypíše
/// (sú v ňom heslá).
#[derive(Clone, Default)]
pub struct PametZdrojov {
    obsah: Arc<Mutex<ObsahPamate>>,
}

impl std::fmt::Debug for PametZdrojov {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "PametZdrojov({} záznamov, {} zápisov)",
            self.obsah.lock().map_or(0, |o| o.0.len()),
            self.zapisov()
        )
    }
}

impl PametZdrojov {
    /// Počet zápisov od vzniku.
    pub fn zapisov(&self) -> usize {
        self.obsah.lock().map_or(0, |o| o.1)
    }
}

impl UlozenieZdrojov for PametZdrojov {
    fn citaj(&mut self, z: Zaznam) -> io::Result<Option<Vec<u8>>> {
        let o = self.obsah.lock().map_err(|_| io::Error::other("pamäť nastavení je otrávená"))?;
        Ok(o.0.get(&z).cloned())
    }

    fn zapis(&mut self, z: Zaznam, udaje: &[u8]) -> io::Result<()> {
        let mut o = self.obsah.lock().map_err(|_| io::Error::other("pamäť nastavení je otrávená"))?;
        o.0.insert(z, udaje.to_vec());
        o.1 += 1;
        Ok(())
    }

    fn zmaz(&mut self, z: Zaznam) -> io::Result<()> {
        let mut o = self.obsah.lock().map_err(|_| io::Error::other("pamäť nastavení je otrávená"))?;
        o.0.remove(&z);
        Ok(())
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const HESLO: &str = "Tajne+Heslo/9";

    fn zoznam() -> ZoznamZdrojov {
        let mut z = ZoznamZdrojov::default();
        z.pridaj(
            "Domáci zoznam",
            Zdroj::m3u("iptv.example/zoznam.m3u?token=abc", Some("https://epg.iptv.example/a.xml.gz"))
                .unwrap(),
        )
        .unwrap();
        z.pridaj("Služba", Zdroj::xtream("iptv.example:8080/player_api.php", "ján", HESLO).unwrap()).unwrap();
        z
    }

    #[test]
    fn zdroje_tam_a_spat_a_bez_hesla() {
        let z = zoznam();
        assert_eq!(z.zdroje[0].id, "z1");
        assert_eq!(
            z.zdroje[0].zdroj,
            Zdroj::M3u {
                adresa: "http://iptv.example/zoznam.m3u?token=abc".into(),
                epg: Some("https://epg.iptv.example/a.xml.gz".into())
            }
        );
        assert_eq!(
            z.zdroje[1].zdroj,
            Zdroj::Xtream {
                server: "http://iptv.example:8080".into(),
                meno: "ján".into(),
                heslo: HESLO.into()
            }
        );
        let text = z.zapis();
        assert!(text.starts_with(r#"{"format":"orchidea-iptv-zdroje","verzia":1,"dalsie":3,"#), "{text}");
        let spat = ZoznamZdrojov::rozober(text.as_bytes()).unwrap();
        assert_eq!(spat, z);
        let d = format!("{z:?} {spat:?}");
        assert!(!d.contains(HESLO) && !d.contains("ján") && !d.contains("abc"), "{d}");
        assert_eq!(z.zdroje[1].zdroj.na_zobrazenie(), "Xtream http://iptv.example:8080");
        // identifikátor odobratého zdroja sa nepoužije znova – ani po načítaní z karty
        let mut z2 = spat.clone();
        z2.odober("z2").unwrap();
        let mut z3 = ZoznamZdrojov::rozober(z2.zapis().as_bytes()).unwrap();
        assert_eq!(
            z3.pridaj("Nový", Zdroj::m3u("http://iptv.example/b.m3u", None).unwrap()).unwrap().id,
            "z3"
        );
    }

    #[test]
    fn verzia_a_zle_zaznamy() {
        let zle: [&[u8]; 7] = [
            b"",
            b"{}",
            br#"{"format":"orchidea-iptv-zdroje"}"#,
            br#"{"format":"orchidea-iptv-zdroje","verzia":2,"zdroje":[]}"#,
            br#"{"format":"orchidea-iptv-stav","verzia":1}"#,
            br#"{"format":"orchidea-iptv-zdroje","verzia":1,"zdroje":[{"id":"z1","menovka":"a","druh":"iny"}]}"#,
            br#"{"format":"orchidea-iptv-zdroje","verzia":1,"zdroje":[{"id":"z1","menovka":"a","druh":"m3u","adresa":"ftp://x"}]}"#,
        ];
        for b in zle {
            assert!(ZoznamZdrojov::rozober(b).is_err(), "{}", String::from_utf8_lossy(b));
        }
        let e = ZoznamZdrojov::rozober(br#"{"format":"orchidea-iptv-zdroje","verzia":2}"#).unwrap_err();
        assert!(e.to_string().contains("verzia 2"), "{e}");
        // neznáme polia nevadia (dopredu zlučiteľné)
        let z = ZoznamZdrojov::rozober(
            br#"{"format":"orchidea-iptv-zdroje","verzia":1,"nove":true,"zdroje":[{"id":"z7","menovka":"a","druh":"m3u","adresa":"http://iptv.example/a.m3u","farba":"modra"}]}"#,
        )
        .unwrap();
        assert_eq!((z.zdroje.len(), z.dalsie), (1, 8));
    }

    #[test]
    fn overenie_zdrojov() {
        assert!(Zdroj::m3u("", None).is_err());
        assert!(Zdroj::m3u("ftp://iptv.example/a", None).is_err());
        assert!(Zdroj::m3u("http://iptv.example/a\n", None).is_ok(), "biele znaky na okrajoch sa orežú");
        assert!(
            Zdroj::m3u("http://ja:heslo@iptv.example/a", None).is_err(),
            "sieť neposiela meno v autorite"
        );
        assert!(Zdroj::xtream("iptv.example", "", "h").is_err());
        assert!(Zdroj::xtream("iptv.example", "m", "h\u{7}").is_err());
        assert!(Zdroj::xtream("iptv.example/?a=1", "m", "h").is_err());
        let e =
            Zdroj::m3u("http://iptv.example:99999/get.php?username=jan&password=Tajne1", None).unwrap_err();
        assert!(!e.to_string().contains("Tajne1"), "{e}");
        let x = Zdroj::xtream_z_adresy(
            "http://iptv.example:8080/get.php?username=j%C3%A1n&password=a%2Bb&type=m3u_plus&output=ts",
        )
        .unwrap();
        assert_eq!(
            x,
            Zdroj::Xtream {
                server: "http://iptv.example:8080".into(),
                meno: "ján".into(),
                heslo: "a+b".into()
            }
        );
        assert!(Zdroj::xtream_z_adresy("http://iptv.example/zoznam.m3u").is_none());
        assert!(Zdroj::xtream_z_adresy("http://iptv.example/get.php?username=a").is_none());
    }

    #[test]
    fn oblubene_posledna_a_ulozenie() {
        let k = |z: &str, s: &str| KlucStanice { zdroj: z.into(), stanica: s.into() };
        let mut s = StavIptv::default();
        assert!(s.prepni_oblubenu(&k("z1", "x101")).unwrap());
        assert!(s.prepni_oblubenu(&k("z2", "n:Jednotka")).unwrap());
        assert!(!s.prepni_oblubenu(&k("z1", "x101")).unwrap());
        assert!(s.prepni_oblubenu(&k("z1", "x101")).unwrap());
        assert!(s.prepni_oblubenu(&k("z1", &"x".repeat(NAJDLHSI_KLUC + 1))).is_err());
        s.nastav_poslednu(&k("z2", "n:Jednotka")).unwrap();
        let mut u = PametZdrojov::default();
        let mut pohlad = u.clone();
        s.uloz(&mut u).unwrap();
        zoznam().uloz(&mut u).unwrap();
        assert_eq!(StavIptv::nacitaj(&mut pohlad).unwrap(), s);
        assert_eq!(ZoznamZdrojov::nacitaj(&mut pohlad).unwrap(), zoznam());
        assert_eq!(pohlad.zapisov(), 2);
        assert!(!format!("{u:?}").contains(HESLO));
        s.odober_zdroj("z2");
        assert_eq!((s.oblubene.len(), s.posledna.clone()), (1, None));
        u.zmaz(Zaznam::Stav).unwrap();
        assert_eq!(StavIptv::nacitaj(&mut u).unwrap(), StavIptv::default());
        // plný počet obľúbených s najdlhšími kľúčmi sa zmestí do jedného záznamu
        let mut s = StavIptv::default();
        for i in 0..NAJVIAC_OBLUBENYCH {
            let mut kluc = format!("n:{i}-");
            kluc.push_str(&"ž".repeat((NAJDLHSI_KLUC - kluc.len()) / 2));
            s.prepni_oblubenu(&k("z32", &kluc)).unwrap();
        }
        assert!(s.prepni_oblubenu(&k("z1", "x1")).is_err());
        assert!(s.zapis().len() <= NAJVIAC_BAJTOV_ZAZNAMU, "{} B", s.zapis().len());
        assert_eq!(StavIptv::rozober(s.zapis().as_bytes()).unwrap(), s);
    }
}

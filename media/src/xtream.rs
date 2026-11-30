//! **Xtream** – rozhranie poskytovateľov IPTV, ktoré používa väčšina predplatených služieb (D5): prihlásenie,
//! kategórie a živé stanice (`player_api.php`, odpovede JSON – [`crate::json`], RFC 8259) a adresy prúdov.
//!
//! **Zdroj:** rozhranie **nemá normu ani verejnú špecifikáciu** – vzniklo v serverovom programe „Xtream Codes“
//! a dnes ho napodobňujú iné servery. Tvar adries a mená polí sú zaužívaná prax (opisy v dokumentácii
//! prehrávačov a poskytovateľov; kód iných klientov sa nečítal). Preto je rozbor tolerantný: čísla ako číslo
//! aj ako text, prázdne zoznamy ako `[]` aj `{}`, chýbajúce polia nie sú chyba; čo LÝRA nepotrebuje, sa
//! ignoruje.
//!
//! **Súkromie:** heslo je v adrese (tak to služba vyžaduje) – do záznamu a na obrazovku len cez
//! [`odkaz::bez_hesla`]. Sťahovanie robí ORCHIDEA OS (R7), odporúčane cez `https://`, ak ho služba vie.

use crate::json::{self, Json};
use crate::m3u::{Archiv, Stanica};
use crate::odkaz;
use orchidea_jadro::{Chyba, Vysledok};

/// Prihlasovacie údaje k službe.
#[derive(Clone, PartialEq, Eq)]
pub struct PrihlasenieXtream {
    /// Základ adresy servera, napr. `http://iptv.priklad.sk:8080` (bez lomky na konci).
    pub server: String,
    pub meno: String,
    pub heslo: String,
}

impl std::fmt::Debug for PrihlasenieXtream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PrihlasenieXtream({}, meno …, heslo …)", self.server)
    }
}

impl PrihlasenieXtream {
    /// Nové prihlásenie; zo servera sa odstráni lomka na konci a prípadné `player_api.php` či `get.php`, ak ich
    /// používateľ vložil s adresou.
    pub fn nove(server: &str, meno: &str, heslo: &str) -> PrihlasenieXtream {
        let mut s = server.trim();
        if let Some(i) = s.find("/player_api.php").or_else(|| s.find("/get.php")) {
            s = &s[..i];
        }
        let s = s.trim_end_matches('/');
        let server = if s.contains("://") { s.to_string() } else { format!("http://{s}") };
        PrihlasenieXtream { server, meno: meno.to_string(), heslo: heslo.to_string() }
    }

    fn otazka(&self) -> String {
        format!("username={}&password={}", odkaz::zakoduj(&self.meno), odkaz::zakoduj(&self.heslo))
    }

    /// `player_api.php` s akciou a ďalšími parametrami.
    pub fn adresa_api(&self, akcia: Option<&str>, parametre: &[(&str, &str)]) -> String {
        let mut a = format!("{}/player_api.php?{}", self.server, self.otazka());
        if let Some(akcia) = akcia {
            a.push_str("&action=");
            a.push_str(&odkaz::zakoduj(akcia));
        }
        for (k, v) in parametre {
            a.push('&');
            a.push_str(&odkaz::zakoduj(k));
            a.push('=');
            a.push_str(&odkaz::zakoduj(v));
        }
        a
    }

    /// Prihlásenie – údaje o účte a serveri ([`rozober_ucet`]).
    pub fn adresa_prihlasenia(&self) -> String {
        self.adresa_api(None, &[])
    }

    /// Kategórie živých staníc ([`rozober_kategorie`]).
    pub fn adresa_kategorii(&self) -> String {
        self.adresa_api(Some("get_live_categories"), &[])
    }

    /// Živé stanice, voliteľne len jednej kategórie ([`rozober_stanice`]).
    pub fn adresa_stanic(&self, kategoria: Option<&str>) -> String {
        match kategoria {
            Some(k) => self.adresa_api(Some("get_live_streams"), &[("category_id", k)]),
            None => self.adresa_api(Some("get_live_streams"), &[]),
        }
    }

    /// Zoznam M3U celej služby (`get.php`, `type=m3u_plus`) – náhrada, ak `player_api.php` nejde
    /// ([`crate::m3u::rozober_stanice`]).
    pub fn adresa_zoznamu_m3u(&self, pripona: &str) -> String {
        format!("{}/get.php?{}&type=m3u_plus&output={}", self.server, self.otazka(), odkaz::zakoduj(pripona))
    }

    /// Adresa živého prúdu: `{server}/live/{meno}/{heslo}/{id}.{prípona}` (prípona `ts` alebo `m3u8`).
    pub fn adresa_prudu(&self, id: u64, pripona: &str) -> String {
        format!(
            "{}/live/{}/{}/{id}.{}",
            self.server,
            odkaz::zakoduj(&self.meno),
            odkaz::zakoduj(&self.heslo),
            odkaz::zakoduj(pripona)
        )
    }
}

/// Server podľa odpovede (`server_info`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ServerXtream {
    pub url: Option<String>,
    pub port: Option<u16>,
    pub port_https: Option<u16>,
    /// `http` alebo `https`.
    pub protokol: Option<String>,
    pub casove_pasmo: Option<String>,
}

/// Účet podľa odpovede na prihlásenie (`user_info`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UcetXtream {
    /// `auth` = 1 – prihlásenie platí.
    pub prihlaseny: bool,
    /// `status` – napr. `Active`, `Expired`, `Banned`, `Disabled`.
    pub stav: Option<String>,
    /// `exp_date` – koniec predplatného (sekundy od 1. 1. 1970, UTC); `None` = neobmedzene alebo neuvedené.
    pub plati_do: Option<i64>,
    pub najviac_spojeni: Option<u32>,
    pub aktivnych_spojeni: Option<u32>,
    pub skusobny: bool,
    /// `allowed_output_formats` – napr. `["m3u8", "ts"]`.
    pub formaty: Vec<String>,
    /// `message` – správa poskytovateľa.
    pub sprava: Option<String>,
    pub server: Option<ServerXtream>,
}

impl UcetXtream {
    /// Prípona prúdu: `ts`, ak ho služba dovolí (súvislý MPEG-TS – jedno spojenie, najmenej práce a budení,
    /// chladne), inak `m3u8` (HLS); služba bez zoznamu formátov → `ts`.
    pub fn pripona(&self) -> &'static str {
        let ma = |f: &str| self.formaty.iter().any(|x| x.eq_ignore_ascii_case(f));
        if self.formaty.is_empty() || ma("ts") {
            "ts"
        } else if ma("m3u8") {
            "m3u8"
        } else {
            "ts"
        }
    }
}

fn u16_z(j: Option<&Json>) -> Option<u16> {
    j.and_then(Json::cele).and_then(|v| u16::try_from(v).ok())
}

fn u32_z(j: Option<&Json>) -> Option<u32> {
    j.and_then(Json::cele).and_then(|v| u32::try_from(v).ok())
}

/// Rozloží odpoveď na prihlásenie (`player_api.php` bez akcie).
pub fn rozober_ucet(odpoved: &[u8]) -> Vysledok<UcetXtream> {
    let j = json::rozober(odpoved)?;
    let Some(u) = j.kluc("user_info") else {
        return Err(Chyba::PoskodeneData("Xtream: odpoveď bez user_info (nesprávna adresa servera?)".into()));
    };
    let server = j.kluc("server_info").filter(|s| matches!(s, Json::Objekt(_))).map(|s| ServerXtream {
        url: s.kluc("url").and_then(Json::neprazdny_text),
        port: u16_z(s.kluc("port")),
        port_https: u16_z(s.kluc("https_port")),
        protokol: s.kluc("server_protocol").and_then(Json::neprazdny_text),
        casove_pasmo: s.kluc("timezone").and_then(Json::neprazdny_text),
    });
    Ok(UcetXtream {
        prihlaseny: u.kluc("auth").and_then(Json::logicka).unwrap_or(false),
        stav: u.kluc("status").and_then(Json::neprazdny_text),
        plati_do: u.kluc("exp_date").and_then(Json::cele_so_znamienkom).filter(|&t| t > 0),
        najviac_spojeni: u32_z(u.kluc("max_connections")),
        aktivnych_spojeni: u32_z(u.kluc("active_cons")),
        skusobny: u.kluc("is_trial").and_then(Json::logicka).unwrap_or(false),
        formaty: u
            .kluc("allowed_output_formats")
            .map(|f| f.prvky().into_iter().filter_map(Json::neprazdny_text).collect())
            .unwrap_or_default(),
        sprava: u.kluc("message").and_then(Json::neprazdny_text),
        server,
    })
}

/// Kategória.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KategoriaXtream {
    pub id: String,
    pub meno: String,
    pub rodic: Option<String>,
}

/// Rozloží zoznam kategórií (`get_live_categories`).
pub fn rozober_kategorie(odpoved: &[u8]) -> Vysledok<Vec<KategoriaXtream>> {
    let j = json::rozober(odpoved)?;
    Ok(j.prvky()
        .into_iter()
        .filter_map(|k| {
            Some(KategoriaXtream {
                id: k.kluc("category_id").and_then(Json::neprazdny_text)?,
                meno: k.kluc("category_name").and_then(Json::neprazdny_text).unwrap_or_default(),
                rodic: k.kluc("parent_id").and_then(Json::neprazdny_text).filter(|r| r != "0"),
            })
        })
        .collect())
}

/// Živá stanica služby.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StanicaXtream {
    /// `stream_id` – číslo prúdu v adrese.
    pub id: u64,
    /// `num` – poradové číslo stanice.
    pub cislo: Option<u32>,
    pub meno: String,
    /// `stream_icon`.
    pub logo: Option<String>,
    /// `epg_channel_id` – identifikátor v programe (XMLTV).
    pub epg_id: Option<String>,
    /// `category_id`, prípadne viac z `category_ids`.
    pub kategorie: Vec<String>,
    /// `tv_archive` = 1 a `tv_archive_duration` (dni).
    pub archiv_dni: Option<u32>,
    /// `direct_source` – priama adresa zdroja, ak ju služba uvádza.
    pub priamy_zdroj: Option<String>,
}

impl StanicaXtream {
    /// Stanica v spoločnom tvare LÝRY (rovnako ako zo zoznamu M3U).
    pub fn do_stanice(&self, p: &PrihlasenieXtream, pripona: &str, kategorie: &[KategoriaXtream]) -> Stanica {
        let skupina = self
            .kategorie
            .first()
            .map(|k| kategorie.iter().find(|x| &x.id == k).map_or_else(|| k.clone(), |x| x.meno.clone()));
        Stanica {
            meno: self.meno.clone(),
            adresa: p.adresa_prudu(self.id, pripona),
            skupina,
            logo: self.logo.clone(),
            tvg_id: self.epg_id.clone(),
            tvg_meno: None,
            cislo: self.cislo,
            trvanie_s: None,
            archiv: self.archiv_dni.map(|d| Archiv { sposob: Some("xc".into()), dni: Some(d), zdroj: None }),
            user_agent: None,
            referer: None,
            atributy: vec![("stream_id".into(), self.id.to_string())],
        }
    }
}

/// Rozloží zoznam živých staníc (`get_live_streams`). Položky bez `stream_id` sa vynechajú.
pub fn rozober_stanice(odpoved: &[u8]) -> Vysledok<Vec<StanicaXtream>> {
    let j = json::rozober(odpoved)?;
    let mut v = Vec::new();
    for s in j.prvky() {
        let Some(id) = s.kluc("stream_id").and_then(Json::cele) else { continue };
        let mut kategorie: Vec<String> = Vec::new();
        if let Some(k) = s.kluc("category_id").and_then(Json::neprazdny_text) {
            kategorie.push(k);
        }
        if let Some(ks) = s.kluc("category_ids") {
            for k in ks.prvky().into_iter().filter_map(Json::neprazdny_text) {
                if !kategorie.contains(&k) {
                    kategorie.push(k);
                }
            }
        }
        let archiv = s.kluc("tv_archive").and_then(Json::logicka).unwrap_or(false);
        v.push(StanicaXtream {
            id,
            cislo: u32_z(s.kluc("num")),
            meno: s.kluc("name").and_then(Json::neprazdny_text).unwrap_or_else(|| format!("Stanica {id}")),
            logo: s.kluc("stream_icon").and_then(Json::neprazdny_text),
            epg_id: s.kluc("epg_channel_id").and_then(Json::neprazdny_text),
            kategorie,
            archiv_dni: if archiv { Some(u32_z(s.kluc("tv_archive_duration")).unwrap_or(0)) } else { None },
            priamy_zdroj: s.kluc("direct_source").and_then(Json::neprazdny_text),
        });
    }
    Ok(v)
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn p() -> PrihlasenieXtream {
        PrihlasenieXtream::nove("iptv.priklad.sk:8080/player_api.php?x", "ján", "h@slo&1")
    }

    #[test]
    fn adresy() {
        let p = p();
        assert_eq!(p.server, "http://iptv.priklad.sk:8080");
        assert_eq!(
            p.adresa_prihlasenia(),
            "http://iptv.priklad.sk:8080/player_api.php?username=j%C3%A1n&password=h%40slo%261"
        );
        assert_eq!(
            p.adresa_stanic(Some("12")),
            "http://iptv.priklad.sk:8080/player_api.php?username=j%C3%A1n&password=h%40slo%261&action=get_live_streams&category_id=12"
        );
        assert_eq!(p.adresa_prudu(345, "ts"), "http://iptv.priklad.sk:8080/live/j%C3%A1n/h%40slo%261/345.ts");
        assert_eq!(
            odkaz::bez_hesla(&p.adresa_prudu(345, "ts")),
            "http://iptv.priklad.sk:8080/live/…/…/345.ts"
        );
        assert_eq!(
            odkaz::bez_hesla(&p.adresa_zoznamu_m3u("ts")),
            "http://iptv.priklad.sk:8080/get.php?username=…&password=…&type=m3u_plus&output=ts"
        );
        assert!(!format!("{p:?}").contains("h@slo"), "heslo sa nevypíše");
        assert_eq!(PrihlasenieXtream::nove("https://a.sk/", "m", "h").server, "https://a.sk");
    }

    #[test]
    fn ucet() {
        let u = rozober_ucet(
            br#"{"user_info":{"username":"x","password":"y","message":"Vitajte","auth":1,"status":"Active",
            "exp_date":"1798761600","is_trial":"0","active_cons":"0","created_at":"1700000000","max_connections":"2",
            "allowed_output_formats":["m3u8","ts","rtmp"]},"server_info":{"url":"iptv.priklad.sk","port":"8080",
            "https_port":"8443","server_protocol":"http","rtmp_port":"8880","timezone":"Europe/Bratislava",
            "timestamp_now":1764500000,"time_now":"2026-11-30 12:00:00"}}"#,
        )
        .unwrap();
        assert!(u.prihlaseny && !u.skusobny);
        assert_eq!(u.stav.as_deref(), Some("Active"));
        assert_eq!(u.plati_do, Some(1_798_761_600));
        assert_eq!((u.najviac_spojeni, u.aktivnych_spojeni), (Some(2), Some(0)));
        assert_eq!(u.formaty, ["m3u8", "ts", "rtmp"]);
        assert_eq!(u.pripona(), "ts");
        let s = u.server.unwrap();
        assert_eq!(
            (s.port, s.port_https, s.casove_pasmo.as_deref()),
            (Some(8080), Some(8443), Some("Europe/Bratislava"))
        );
        // zlé údaje, neobmedzené predplatné, len HLS
        let u = rozober_ucet(
            br#"{"user_info":{"auth":0,"exp_date":null,"allowed_output_formats":["m3u8"]},"server_info":[]}"#,
        )
        .unwrap();
        assert!(!u.prihlaseny);
        assert_eq!((u.plati_do, u.pripona(), u.server), (None, "m3u8", None));
        assert!(rozober_ucet(b"[]").is_err());
        assert!(rozober_ucet(b"<html>").is_err());
    }

    #[test]
    fn kategorie_a_stanice() {
        let k = rozober_kategorie(
            r#"[{"category_id":"1","category_name":"Správy","parent_id":0},{"category_id":2,"category_name":"Šport","parent_id":"1"},{"category_name":"bez id"}]"#
                .as_bytes(),
        )
        .unwrap();
        assert_eq!(k.len(), 2);
        assert_eq!(k[1], KategoriaXtream { id: "2".into(), meno: "Šport".into(), rodic: Some("1".into()) });
        assert!(rozober_kategorie(b"{}").unwrap().is_empty());
        let s = rozober_stanice(
            br#"[{"num":1,"name":"Jednotka HD","stream_type":"live","stream_id":101,"stream_icon":"http://logo/j.png",
            "epg_channel_id":"jednotka.sk","added":"1700000000","category_id":"1","category_ids":[1,2],"custom_sid":"",
            "tv_archive":1,"direct_source":"","tv_archive_duration":"7"},
            {"num":"2","name":"Dvojka","stream_id":"102","stream_icon":"","epg_channel_id":null,"category_id":"9","tv_archive":0},
            {"name":"bez id"}]"#,
        )
        .unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].kategorie, ["1", "2"]);
        assert_eq!((s[0].archiv_dni, s[1].archiv_dni), (Some(7), None));
        assert_eq!((s[1].id, s[1].cislo, s[1].logo.clone(), s[1].epg_id.clone()), (102, Some(2), None, None));
        let p = p();
        let j = s[0].do_stanice(&p, "ts", &k);
        assert_eq!(j.skupina.as_deref(), Some("Správy"));
        assert_eq!(j.adresa, p.adresa_prudu(101, "ts"));
        assert_eq!(j.archiv.and_then(|a| a.dni), Some(7));
        assert_eq!(
            s[1].do_stanice(&p, "m3u8", &k).skupina.as_deref(),
            Some("9"),
            "neznáma kategória → jej číslo"
        );
    }
}

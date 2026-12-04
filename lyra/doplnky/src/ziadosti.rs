//! Požiadavky na zdroje doplnku – **čisté**: z údajov vznikne len cesta, nič sa neposiela.
//!
//! Tvar cesty podľa popisu protokolu (`docs/protocol.md`): `/{zdroj}/{typ}/{id}.json`, s doplnkovými
//! parametrami `/{zdroj}/{typ}/{id}/{parametre}.json`, kde `parametre` sú dvojice `meno=hodnota` spojené „&“
//! (príklad popisu: `search=game%20of%20thrones&skip=100`). Typ a identifikátor sa kódujú ako úsek cesty
//! ([`crate::adresa::usek`] – „:“ ostáva, `tt0898266:9:17`), mená a hodnoty parametrov úplne
//! ([`crate::adresa::hodnota`] – medzera `%20`, „&“ a „=“ v hodnote zakódované).
//!
//! Katalóg prijme len parametre, ktoré má v manifeste (`extra`), a bez povinných sa nedá vyžiadať
//! ([`ZiadostKatalogu::ziadost`]).

use crate::adresa::{hodnota, usek};
use crate::chyba::Chyba;
use crate::manifest::{DATUM, DefiniciaKatalogu, DruhZdroja, HLADANIE, PRESKOC, ZANER};
use crate::typy::{Prud, StranaKatalogu, VELKOST_STRANY};

/// Jedna požiadavka na zdroj doplnku.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ziadost {
    pub druh: DruhZdroja,
    pub typ: String,
    pub id: String,
    /// doplnkové parametre (meno, hodnota) v poradí, v akom idú do cesty
    pub parametre: Vec<(String, String)>,
}

impl Ziadost {
    fn nova(druh: DruhZdroja, typ: &str, id: &str) -> Ziadost {
        Ziadost { druh, typ: typ.to_string(), id: id.to_string(), parametre: Vec::new() }
    }

    /// Cesta za základom doplnku: `/{zdroj}/{typ}/{id}.json` alebo `/{zdroj}/{typ}/{id}/{parametre}.json`.
    pub fn cesta(&self) -> String {
        let mut c = format!("/{}/{}/{}", self.druh.meno(), usek(&self.typ), usek(&self.id));
        if !self.parametre.is_empty() {
            let p: Vec<String> =
                self.parametre.iter().map(|(k, v)| format!("{}={}", hodnota(k), hodnota(v))).collect();
            c.push('/');
            c.push_str(&p.join("&"));
        }
        c.push_str(".json");
        c
    }
}

/// Typ a identifikátor nesmú byť prázdne.
fn neprazdne(typ: &str, id: &str) -> Result<(), Chyba> {
    if typ.trim().is_empty() || id.trim().is_empty() {
        return Err(Chyba::Nepodporovane("prázdny typ alebo identifikátor".into()));
    }
    Ok(())
}

/// `GET /meta/{typ}/{id}.json` – podrobnosti položky.
pub fn meta(typ: &str, id: &str) -> Result<Ziadost, Chyba> {
    neprazdne(typ, id)?;
    Ok(Ziadost::nova(DruhZdroja::Meta, typ, id))
}

/// `GET /stream/{typ}/{id_videa}.json` – prúdy dielu (film: identifikátor položky; živé vysielanie: kanál).
pub fn prudy(typ: &str, id_videa: &str) -> Result<Ziadost, Chyba> {
    neprazdne(typ, id_videa)?;
    Ok(Ziadost::nova(DruhZdroja::Prudy, typ, id_videa))
}

/// Doplnkové parametre titulkov (`docs/api/requests/defineSubtitlesHandler.md`) – posielajú sa len známe.
/// **Súkromie:** meno súboru a odtlačok prezradia doplnku titulkov, čo sa pozerá – volajúci ich dá len so
/// súhlasom (nastavenie LÝRY).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParametreTitulkov {
    /// `videoHash` – odtlačok OpenSubtitles
    pub odtlacok: Option<String>,
    /// `videoSize` – veľkosť v bajtoch
    pub velkost: Option<u64>,
    /// `filename`
    pub meno_suboru: Option<String>,
}

impl ParametreTitulkov {
    /// Parametre z nápovied prúdu (`behaviorHints.videoHash`, `videoSize`, `filename`).
    pub fn z_prudu(p: &Prud) -> ParametreTitulkov {
        ParametreTitulkov {
            odtlacok: p.napovedy.odtlacok.clone(),
            velkost: p.napovedy.velkost,
            meno_suboru: p.napovedy.meno_suboru.clone(),
        }
    }
}

/// `GET /subtitles/{typ}/{id_videa}.json` alebo s parametrami `videoHash`, `videoSize`, `filename` (v tomto
/// poradí **\[H\]**).
pub fn titulky(typ: &str, id_videa: &str, p: &ParametreTitulkov) -> Result<Ziadost, Chyba> {
    neprazdne(typ, id_videa)?;
    let mut z = Ziadost::nova(DruhZdroja::Titulky, typ, id_videa);
    if let Some(h) = p.odtlacok.as_deref().filter(|h| !h.is_empty()) {
        z.parametre.push(("videoHash".into(), h.into()));
    }
    if let Some(v) = p.velkost {
        z.parametre.push(("videoSize".into(), v.to_string()));
    }
    if let Some(m) = p.meno_suboru.as_deref().filter(|m| !m.is_empty()) {
        z.parametre.push(("filename".into(), m.into()));
    }
    Ok(z)
}

/// Požiadavka na katalóg: prehľad, hľadanie, žáner, strana (`skip`), deň programu TV (`date`) a iné parametre
/// z manifestu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ZiadostKatalogu {
    pub typ: String,
    pub id: String,
    /// `search`
    pub hladanie: Option<String>,
    /// `genre` – najviac `optionsLimit` hodnôt
    pub zanre: Vec<String>,
    /// `skip` – počet preskočených položiek
    pub preskoc: Option<u64>,
    /// `date` – deň programu TV v UTC (`RRRR-MM-DD`)
    pub datum: Option<String>,
    /// ďalšie parametre z manifestu (meno, hodnota)
    pub ine: Vec<(String, String)>,
}

impl ZiadostKatalogu {
    /// Prvá strana katalógu bez parametrov (prehľad).
    pub fn prehlad(k: &DefiniciaKatalogu) -> ZiadostKatalogu {
        ZiadostKatalogu { typ: k.typ.clone(), id: k.id.clone(), ..Default::default() }
    }

    /// Hľadanie textu v katalógu.
    pub fn hladanie(k: &DefiniciaKatalogu, text: &str) -> ZiadostKatalogu {
        ZiadostKatalogu { hladanie: Some(text.to_string()), ..ZiadostKatalogu::prehlad(k) }
    }

    /// Všetky parametre (meno, hodnota) v poradí, v akom ich zadal volajúci.
    fn parametre(&self) -> Vec<(String, String)> {
        let mut p = Vec::new();
        if let Some(h) = &self.hladanie {
            p.push((HLADANIE.to_string(), h.clone()));
        }
        p.extend(self.zanre.iter().map(|z| (ZANER.to_string(), z.clone())));
        if let Some(s) = self.preskoc {
            p.push((PRESKOC.to_string(), s.to_string()));
        }
        if let Some(d) = &self.datum {
            p.push((DATUM.to_string(), d.clone()));
        }
        p.extend(self.ine.iter().cloned());
        p
    }

    /// Požiadavka podľa definície katalógu `k` z manifestu. Chyba, ak katalóg parameter nepozná, chýba povinný
    /// parameter, hodnota nie je medzi `options` (okrem `search` a `skip` **\[H\]**), je jej viac ako
    /// `optionsLimit`, alebo je prázdna. `skip` = 0 sa nepošle (prvá strana). Parametre idú do cesty v poradí
    /// manifestu **\[H\]**; viac hodnôt toho istého parametra ako opakované `meno=…` **\[H\]**.
    pub fn ziadost(&self, k: &DefiniciaKatalogu) -> Result<Ziadost, Chyba> {
        if self.typ != k.typ || self.id != k.id {
            return Err(Chyba::Nepodporovane("požiadavka nepatrí k tomuto katalógu".into()));
        }
        neprazdne(&self.typ, &self.id)?;
        let mut parametre = self.parametre();
        parametre.retain(|(m, v)| !(m == PRESKOC && v == "0"));
        for (m, v) in &parametre {
            let Some(e) = k.extra(m) else {
                return Err(Chyba::Nepodporovane(format!("katalóg nepozná parameter „{m}“")));
            };
            if v.trim().is_empty() {
                return Err(Chyba::Nepodporovane(format!("prázdna hodnota parametra „{m}“")));
            }
            if !e.moznosti.is_empty() && m != HLADANIE && m != PRESKOC && !e.moznosti.contains(v) {
                return Err(Chyba::Nepodporovane(format!("hodnota parametra „{m}“ nie je medzi možnosťami")));
            }
        }
        let mut zoradene = Vec::with_capacity(parametre.len());
        for e in &k.extra {
            let hodnoty: Vec<&(String, String)> = parametre.iter().filter(|(m, _)| *m == e.meno).collect();
            if e.povinny && hodnoty.is_empty() {
                return Err(Chyba::Nepodporovane(format!("chýba povinný parameter „{}“", e.meno)));
            }
            if hodnoty.len() > e.najviac_hodnot as usize {
                return Err(Chyba::Nepodporovane(format!("priveľa hodnôt parametra „{}“", e.meno)));
            }
            zoradene.extend(hodnoty.into_iter().cloned());
        }
        Ok(Ziadost {
            druh: DruhZdroja::Katalog,
            typ: self.typ.clone(),
            id: self.id.clone(),
            parametre: zoradene,
        })
    }

    /// Ďalšia strana po strane `s`, ak katalóg stránkuje (`skip`): náhľady – strana mala aspoň
    /// [`VELKOST_STRANY`] položiek (kratšia je posledná); program TV (`metasDetailed`) – kým strana nie je prázdna
    /// (popis programového sprievodcu).
    pub fn dalsia(&self, k: &DefiniciaKatalogu, s: &StranaKatalogu) -> Option<ZiadostKatalogu> {
        if !k.strankovany() || s.pocet() == 0 {
            return None;
        }
        let program = s.polozky.is_empty() && !s.podrobne.is_empty();
        if !program && s.pocet() < VELKOST_STRANY {
            return None;
        }
        let preskoc = self.preskoc.unwrap_or(0).checked_add(s.pocet() as u64)?;
        Some(ZiadostKatalogu { preskoc: Some(preskoc), ..self.clone() })
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::manifest::Manifest;
    use crate::typy::rozober_katalog;

    fn katalogy() -> Manifest {
        Manifest::z_bajtov(
            r#"{"id":"a","version":"1.0.0","name":"A","description":"d","resources":["catalog"],"types":["movie","tv"],
            "catalogs":[
              {"type":"movie","id":"top","name":"Top","extra":[{"name":"search"},{"name":"genre","options":["Dráma","Sci-Fi & Fantasy"],"optionsLimit":2},{"name":"skip","options":["0","100"]}]},
              {"type":"movie","id":"len_hladanie","name":"H","extra":[{"name":"search","isRequired":true}]},
              {"type":"tv","id":"kanaly","name":"K","extra":[{"name":"skip"},{"name":"date"}]}
            ]}"#.as_bytes(),
        )
        .unwrap()
    }

    #[test]
    fn cesty_zdrojov() {
        assert_eq!(meta("movie", "tt1254207").unwrap().cesta(), "/meta/movie/tt1254207.json");
        assert_eq!(prudy("series", "tt0898266:9:17").unwrap().cesta(), "/stream/series/tt0898266:9:17.json");
        assert_eq!(prudy("tv", "kanal/1 2").unwrap().cesta(), "/stream/tv/kanal%2F1%202.json");
        assert_eq!(meta("movie", "..").unwrap().cesta(), "/meta/movie/%2E%2E.json");
        assert!(meta("movie", " ").is_err());
        assert!(prudy("", "x").is_err());
    }

    #[test]
    fn titulky_s_parametrami() {
        let p = ParametreTitulkov {
            odtlacok: Some("8e245d9679d31e12".into()),
            velkost: Some(1_234_567),
            meno_suboru: Some("Film (2008) 1080p.mkv".into()),
        };
        assert_eq!(
            titulky("movie", "tt1", &p).unwrap().cesta(),
            "/subtitles/movie/tt1/videoHash=8e245d9679d31e12&videoSize=1234567&filename=Film%20%282008%29%201080p.mkv.json"
        );
        assert_eq!(
            titulky("movie", "tt1", &ParametreTitulkov::default()).unwrap().cesta(),
            "/subtitles/movie/tt1.json"
        );
    }

    #[test]
    fn katalog_hladanie_zanre_a_strany() {
        let m = katalogy();
        let top = m.katalog("movie", "top").unwrap();
        assert_eq!(ZiadostKatalogu::prehlad(top).ziadost(top).unwrap().cesta(), "/catalog/movie/top.json");
        let h = ZiadostKatalogu::hladanie(top, "game of thrones");
        assert_eq!(h.ziadost(top).unwrap().cesta(), "/catalog/movie/top/search=game%20of%20thrones.json");
        // poradie podľa manifestu (search, genre, skip), nie podľa volajúceho
        let z = ZiadostKatalogu {
            preskoc: Some(100),
            zanre: vec!["Sci-Fi & Fantasy".into()],
            hladanie: Some("a&b=c".into()),
            ..ZiadostKatalogu::prehlad(top)
        };
        assert_eq!(
            z.ziadost(top).unwrap().cesta(),
            "/catalog/movie/top/search=a%26b%3Dc&genre=Sci-Fi%20%26%20Fantasy&skip=100.json"
        );
        // skip 0 = prvá strana bez parametra
        let z0 = ZiadostKatalogu { preskoc: Some(0), ..ZiadostKatalogu::prehlad(top) };
        assert_eq!(z0.ziadost(top).unwrap().cesta(), "/catalog/movie/top.json");
        // dve hodnoty žánru (optionsLimit 2), tri už nie
        let dva = ZiadostKatalogu {
            zanre: vec!["Dráma".into(), "Sci-Fi & Fantasy".into()],
            ..ZiadostKatalogu::prehlad(top)
        };
        assert_eq!(
            dva.ziadost(top).unwrap().cesta(),
            "/catalog/movie/top/genre=Dr%C3%A1ma&genre=Sci-Fi%20%26%20Fantasy.json"
        );
        let tri = ZiadostKatalogu { zanre: vec!["Dráma".into(); 3], ..ZiadostKatalogu::prehlad(top) };
        assert!(tri.ziadost(top).is_err());
        // žáner mimo možností, neznámy parameter, prázdne hľadanie, cudzí katalóg
        let zly = ZiadostKatalogu { zanre: vec!["Horor".into()], ..ZiadostKatalogu::prehlad(top) };
        assert!(zly.ziadost(top).is_err());
        let datum = ZiadostKatalogu { datum: Some("2026-12-04".into()), ..ZiadostKatalogu::prehlad(top) };
        assert!(matches!(datum.ziadost(top), Err(Chyba::Nepodporovane(_))));
        assert!(ZiadostKatalogu::hladanie(top, "  ").ziadost(top).is_err());
        let h2 = m.katalog("movie", "len_hladanie").unwrap();
        assert!(ZiadostKatalogu::prehlad(h2).ziadost(h2).is_err());
        assert!(ZiadostKatalogu::prehlad(top).ziadost(h2).is_err());
        assert_eq!(
            ZiadostKatalogu::hladanie(h2, "čaj").ziadost(h2).unwrap().cesta(),
            "/catalog/movie/len_hladanie/search=%C4%8Daj.json"
        );
        // program TV na deň
        let k = m.katalog("tv", "kanaly").unwrap();
        let d = ZiadostKatalogu { datum: Some("2026-12-04".into()), ..ZiadostKatalogu::prehlad(k) };
        assert_eq!(d.ziadost(k).unwrap().cesta(), "/catalog/tv/kanaly/date=2026-12-04.json");
    }

    #[test]
    fn dalsia_strana() {
        let m = katalogy();
        let top = m.katalog("movie", "top").unwrap();
        let plna: String = (0..100)
            .map(|i| format!(r#"{{"id":"tt{i}","type":"movie","name":"F{i}"}}"#))
            .collect::<Vec<_>>()
            .join(",");
        let s = rozober_katalog(format!(r#"{{"metas":[{plna}]}}"#).as_bytes()).unwrap();
        let z = ZiadostKatalogu::prehlad(top);
        let d = z.dalsia(top, &s).unwrap();
        assert_eq!(d.preskoc, Some(100));
        assert_eq!(d.ziadost(top).unwrap().cesta(), "/catalog/movie/top/skip=100.json");
        assert_eq!(d.dalsia(top, &s).unwrap().preskoc, Some(200));
        let kratka = rozober_katalog(br#"{"metas":[{"id":"a","type":"movie","name":"A"}]}"#).unwrap();
        assert_eq!(z.dalsia(top, &kratka), None);
        assert_eq!(z.dalsia(top, &StranaKatalogu::default()), None);
        // bez `skip` v manifeste sa nestránkuje
        let h2 = m.katalog("movie", "len_hladanie").unwrap();
        assert_eq!(ZiadostKatalogu::hladanie(h2, "a").dalsia(h2, &s), None);
        // program TV: pokračuje, kým strana nie je prázdna
        let k = m.katalog("tv", "kanaly").unwrap();
        let p = rozober_katalog(br#"{"metasDetailed":[{"id":"k1","type":"tv","name":"K1","videos":[]}]}"#)
            .unwrap();
        let d = ZiadostKatalogu { datum: Some("2026-12-04".into()), ..ZiadostKatalogu::prehlad(k) };
        assert_eq!(
            d.dalsia(k, &p).unwrap().ziadost(k).unwrap().cesta(),
            "/catalog/tv/kanaly/skip=1&date=2026-12-04.json"
        );
    }
}

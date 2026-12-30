// SPDX-License-Identifier: Apache-2.0
//! Príkazy stránky `{"prikaz":"prehravac","urob":"…"}`; opis je v `pc/prehravanie/ROZHRANIE.md`, časť 2.

use orchidea_media::json::Json;
use orchidea_prehravanie::umiestnenie::{Obdlznik, Tvar};
use std::time::Duration;

/// Kde v okne je obraz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kde {
    /// celé okno, aj keď sa zmení jeho veľkosť
    #[default]
    Okno,
    Miesto(Obdlznik),
    Skryty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    Zvuk,
    Titulky,
}

/// Kedy sa má prehrávanie samo vypnúť.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Casovac {
    Za(Duration),
    /// po tomto diele; ďalší sa sám nepustí
    PoDieli,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Prikaz {
    Stav,
    /// počty snímok a príčiny pre okno Údaje
    Udaje,
    Prehrat {
        co: Json,
        od_ms: Option<u64>,
        /// `od_ms` sa počíta od začiatku relácie, nie záznamu: ten má pred ňou kúsok vysielania navyše
        v_relacii: bool,
    },
    Pozastav(bool),
    Zastavit,
    Dalsi,
    Predosly,
    VypnutO(Option<Casovac>),
    PosunNa(i64),
    PosunO(i64),
    /// o toľko snímok; pozastaví
    Krok(i32),
    /// zahrať od–do a pozastaviť
    Usek(i64, i64),
    Nazivo,
    Stopa(Druh, Option<usize>),
    PosunStopy(Druh, i64),
    Hlasitost(f64),
    Stlmit(bool),
    Plocha {
        kde: Kde,
        za_ms: u32,
    },
    CelaObrazovka(bool),
    Pomer(Pomer),
    /// tiché dialógy hlasnejšie, výbuchy tichšie
    Vyrovnanie(bool),
    /// orezať čierne pruhy, ktoré sú súčasťou obrazu
    Orezanie(bool),
    /// kam ide zvuk; `None` = predvolený výstup systému
    Vystup(Option<String>),
    /// ktoré výstupy zvuku počítač má
    Vystupy,
}

/// Tvar obrazu so slovom, ktorým ho volá stránka.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pomer {
    #[default]
    Povodny,
    Vyplnit,
    Siroky,
    Stary,
}

impl Pomer {
    const VSETKY: [Self; 4] = [Self::Povodny, Self::Vyplnit, Self::Siroky, Self::Stary];

    pub fn slovo(self) -> &'static str {
        match self {
            Self::Povodny => "povodny",
            Self::Vyplnit => "vyplnit",
            Self::Siroky => "16:9",
            Self::Stary => "4:3",
        }
    }

    pub fn tvar(self) -> Tvar {
        match self {
            Self::Povodny => Tvar::Povodny,
            Self::Vyplnit => Tvar::Vyplnit,
            Self::Siroky => Tvar::Pomer(16, 9),
            Self::Stary => Tvar::Pomer(4, 3),
        }
    }
}

/// Jeden deň.
const NAJDLHSI_CASOVAC_MIN: f64 = 1_440.0;
const NAJVIAC_SNIMOK: f64 = 250.0;
/// Nad 100 sa zvuk zosilňuje.
pub const NAJVIAC_HLASITOST: f64 = 200.0;

fn kde(j: &Json) -> Option<Kde> {
    match j {
        Json::Null => Some(Kde::Skryty),
        Json::Text(t) if t == "okno" => Some(Kde::Okno),
        Json::Objekt(_) => {
            // stránka násobí mierkou obrazovky, výsledok nemusí byť celé číslo
            let c = |k: &str| j.kluc(k).and_then(Json::desatinne).map(f64::round);
            let (sirka, vyska) = (c("sirka")?, c("vyska")?);
            if sirka < 1.0 || vyska < 1.0 {
                return Some(Kde::Skryty);
            }
            let (x, y) = (c("x")? as i32, c("y")? as i32);
            Some(Kde::Miesto(Obdlznik { x, y, sirka: sirka as u32, vyska: vyska as u32 }))
        }
        _ => None,
    }
}

impl Prikaz {
    /// Chyba je text pre človeka, ktorý píše stránku.
    pub fn citaj(j: &Json) -> Result<Self, String> {
        let text = |k: &str| j.kluc(k).and_then(Json::text).unwrap_or_default();
        let cislo = |k: &str| j.kluc(k).and_then(Json::desatinne);
        let ms = |k: &str| cislo(k).map(|c| c.round() as i64);
        let ano = || j.kluc("ano").and_then(Json::logicka).unwrap_or(true);
        let druh = || match text("druh").as_str() {
            "zvuk" => Ok(Druh::Zvuk),
            "titulky" => Ok(Druh::Titulky),
            _ => Err("druh stopy je zvuk alebo titulky"),
        };
        Ok(match text("urob").as_str() {
            "" => Self::Stav,
            "udaje" => Self::Udaje,
            "prehrat" => {
                let co = j.kluc("co").filter(|c| matches!(c, Json::Objekt(_))).ok_or("chýba, čo prehrať")?;
                let v_relacii = ms("od_relacie_ms");
                let od_ms = v_relacii.or_else(|| ms("od_ms")).and_then(|m| u64::try_from(m).ok());
                Self::Prehrat { co: co.clone(), od_ms, v_relacii: v_relacii.is_some() }
            }
            "pozastavit" => Self::Pozastav(true),
            "pokracovat" => Self::Pozastav(false),
            "zastavit" => Self::Zastavit,
            "dalsi" => Self::Dalsi,
            "predosly" => Self::Predosly,
            "vypnut_o" => match (j.kluc("po_dieli").and_then(Json::logicka), j.kluc("min")) {
                (Some(true), _) => Self::VypnutO(Some(Casovac::PoDieli)),
                (_, Some(Json::Null)) | (Some(false), None) => Self::VypnutO(None),
                _ => {
                    let min = cislo("min").filter(|m| (1.0..=NAJDLHSI_CASOVAC_MIN).contains(m));
                    let min = min.ok_or("vypnut_o chce min od 1 do 1440, null alebo po_dieli")?;
                    Self::VypnutO(Some(Casovac::Za(Duration::from_secs_f64(min * 60.0))))
                }
            },
            "posun" => match (ms("na_ms"), ms("o_ms")) {
                (Some(na), _) => Self::PosunNa(na.max(0)),
                (None, Some(o)) => Self::PosunO(o),
                _ => return Err("chýba na_ms alebo o_ms".into()),
            },
            "krok" => {
                let o = cislo("o").map(|o| o.round()).filter(|o| *o != 0.0 && o.abs() <= NAJVIAC_SNIMOK);
                Self::Krok(o.ok_or("krok chce o: počet snímok od -250 do 250 okrem 0")? as i32)
            }
            "usek" => match (ms("od_ms"), ms("do_ms")) {
                (Some(od), Some(po)) if (0..po).contains(&od) => Self::Usek(od, po),
                _ => return Err("usek chce od_ms a väčšie do_ms".into()),
            },
            "nazivo" => Self::Nazivo,
            "stopa" => {
                let id = match j.kluc("id") {
                    None | Some(Json::Null) => None,
                    Some(i) => Some(i.cele().and_then(|i| usize::try_from(i).ok()).ok_or("neznáma stopa")?),
                };
                match (druh()?, id) {
                    (Druh::Zvuk, None) => return Err("zvuk sa vypína stlmením".into()),
                    (d, id) => Self::Stopa(d, id),
                }
            }
            "posun_stopy" => Self::PosunStopy(druh()?, ms("o_ms").ok_or("chýba o_ms")?),
            "hlasitost" => {
                Self::Hlasitost(cislo("hodnota").ok_or("chýba hodnota")?.clamp(0.0, NAJVIAC_HLASITOST))
            }
            "stlmit" => Self::Stlmit(ano()),
            "plocha" => Self::Plocha {
                kde: j.kluc("kde").and_then(kde).ok_or("neznáme miesto obrazu")?,
                za_ms: ms("za_ms").map_or(0, |m| m.clamp(0, 2_000) as u32),
            },
            "cela_obrazovka" => Self::CelaObrazovka(ano()),
            "pomer" => {
                let h = text("hodnota");
                let p = Pomer::VSETKY.into_iter().find(|p| p.slovo() == h);
                Self::Pomer(p.ok_or("neznámy pomer strán")?)
            }
            "vyrovnanie" => Self::Vyrovnanie(ano()),
            "orezanie" => Self::Orezanie(ano()),
            "vystup" => match j.kluc("id") {
                None | Some(Json::Null) => Self::Vystup(None),
                Some(Json::Text(id)) if !id.is_empty() && !id.contains(char::is_control) => {
                    Self::Vystup(Some(id.clone()))
                }
                _ => return Err("neznámy výstup zvuku".into()),
            },
            "vystupy" => Self::Vystupy,
            u => return Err(format!("prehrávač nevie: {u}")),
        })
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_media::json::rozober;

    fn p(t: &str) -> Result<Prikaz, String> {
        let t = format!(r#"{{"prikaz":"prehravac",{t}}}"#);
        Prikaz::citaj(&rozober(t.as_bytes()).map_err(|e| e.to_string())?)
    }

    #[test]
    fn prikazy_stranky() {
        let ma = |t: &str, c: Prikaz| assert_eq!(p(t), Ok(c), "{t}");
        ma(r#""x":0"#, Prikaz::Stav);
        ma(r#""urob":"pokracovat""#, Prikaz::Pozastav(false));
        ma(r#""urob":"posun","na_ms":1500.4"#, Prikaz::PosunNa(1500));
        let za = |s| Prikaz::VypnutO(Some(Casovac::Za(Duration::from_secs(s))));
        ma(r#""urob":"vypnut_o","min":30"#, za(1_800));
        ma(r#""urob":"vypnut_o","min":null"#, Prikaz::VypnutO(None));
        ma(r#""urob":"vypnut_o","po_dieli":true"#, Prikaz::VypnutO(Some(Casovac::PoDieli)));
        ma(r#""urob":"vypnut_o","po_dieli":false"#, Prikaz::VypnutO(None));
        ma(r#""urob":"posun","o_ms":-10000"#, Prikaz::PosunO(-10_000));
        ma(r#""urob":"krok","o":-1"#, Prikaz::Krok(-1));
        ma(r#""urob":"usek","od_ms":1200,"do_ms":3400.4"#, Prikaz::Usek(1_200, 3_400));
        ma(r#""urob":"stopa","druh":"titulky","id":null"#, Prikaz::Stopa(Druh::Titulky, None));
        ma(r#""urob":"stopa","druh":"zvuk","id":2"#, Prikaz::Stopa(Druh::Zvuk, Some(2)));
        ma(r#""urob":"hlasitost","hodnota":140"#, Prikaz::Hlasitost(140.0));
        ma(r#""urob":"hlasitost","hodnota":900"#, Prikaz::Hlasitost(200.0));
        ma(r#""urob":"vyrovnanie""#, Prikaz::Vyrovnanie(true));
        ma(r#""urob":"orezanie","ano":false"#, Prikaz::Orezanie(false));
        ma(r#""urob":"vystup","id":"{0.0}.{a}""#, Prikaz::Vystup(Some("{0.0}.{a}".into())));
        ma(r#""urob":"vystup","id":null"#, Prikaz::Vystup(None));
        assert!(
            p(r#""urob":"vystup","id":"a
b""#)
            .is_err(),
            "nesmie pridať riadok do súboru s nastavením"
        );
        assert!(p(r#""urob":"vystup","id":5"#).is_err());
        ma(r#""urob":"pomer","hodnota":"16:9""#, Prikaz::Pomer(Pomer::Siroky));
        ma(r#""urob":"cela_obrazovka","ano":false"#, Prikaz::CelaObrazovka(false));
        ma(r#""urob":"plocha","kde":"okno","za_ms":220"#, Prikaz::Plocha { kde: Kde::Okno, za_ms: 220 });
        ma(r#""urob":"plocha","kde":null"#, Prikaz::Plocha { kde: Kde::Skryty, za_ms: 0 });
        let o = Obdlznik { x: -3, y: 21, sirka: 1280, vyska: 720 };
        ma(
            r#""urob":"plocha","kde":{"x":-3.2,"y":20.5,"sirka":1280.4,"vyska":720}"#,
            Prikaz::Plocha { kde: Kde::Miesto(o), za_ms: 0 },
        );
        let Ok(Prikaz::Prehrat { co, od_ms, v_relacii: false }) =
            p(r#""urob":"prehrat","co":{"druh":"film","kluc":"f1"},"od_ms":0"#)
        else {
            unreachable!()
        };
        assert_eq!((co.zapis().as_str(), od_ms), (r#"{"druh":"film","kluc":"f1"}"#, Some(0)));
    }

    #[test]
    fn nezmysly_maju_vetu() {
        for t in [
            r#""urob":"tancuj""#,
            r#""urob":"prehrat""#,
            r#""urob":"posun""#,
            r#""urob":"krok""#,
            r#""urob":"krok","o":0"#,
            r#""urob":"krok","o":1000"#,
            r#""urob":"usek","od_ms":5"#,
            r#""urob":"usek","od_ms":5,"do_ms":5"#,
            r#""urob":"stopa","druh":"zvuk","id":null"#,
            r#""urob":"stopa","druh":"obraz","id":1"#,
            r#""urob":"plocha","kde":{"x":1}"#,
            r#""urob":"pomer","hodnota":"21:9""#,
            r#""urob":"vypnut_o""#,
            r#""urob":"vypnut_o","min":0"#,
            r#""urob":"vypnut_o","min":"veľa""#,
        ] {
            assert!(p(t).is_err_and(|e| !e.is_empty()), "{t}");
        }
    }
}

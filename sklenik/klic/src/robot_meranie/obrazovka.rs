//! **H462 – stav obrazovky Kinovne, ako ho robot číta** (zapisuje proces TV – `s3/robot_obrazovka.rs`, súbor
//! [`SUBOR`] v RAM). Robot podľa neho volí cestu (položka menu a rad domova menom, výsledky hľadania, panel
//! filtrov, dĺžka titulu) a overuje, kde je; keď stav nesedí, krok vynechá.

/// Súbor stavu (ten istý ako zapisovač procesu TV).
pub const SUBOR: &str = "/run/sklenik/s3-obrazovka.txt";
const ZNACKA: &str = "s3-obrazovka-1";

/// Stav obrazovky.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Obrazovka {
    /// `domov`, `kniznica`, `nahodny`, `detail`, `zoznamy`, `zatvorene`, `ine`
    pub obrazovka: String,
    /// záložka knižnice (`Filmy`, `Serialy`, `Hladat`)
    pub zalozka: String,
    pub menu: bool,
    /// položky ľavého menu (`Filmy`, `Tematicky:rozpravkycspohadky`, …)
    pub menu_polozky: Vec<String>,
    pub menu_zamerana: Option<usize>,
    /// id radov domova Kinovne
    pub rady: Vec<String>,
    pub rad: Option<usize>,
    pub stlpec: Option<usize>,
    pub v_rade: usize,
    pub viditelnych: usize,
    /// `hlavicka:i`, `klavesnica:r:s`, `mriezka:i`
    pub zona: String,
    pub poloziek: usize,
    pub stlpcov: usize,
    pub radov: usize,
    pub klavesnica: bool,
    /// (druh, zameraný riadok, riadkov)
    pub panel: Option<(String, usize, usize)>,
    pub detail_min: Option<u32>,
    pub zostava_min: Option<u32>,
}

impl Obrazovka {
    pub fn z_textu(t: &str) -> Option<Obrazovka> {
        let mut r = t.lines();
        if r.next()? != ZNACKA {
            return None;
        }
        let mut o = Obrazovka::default();
        let cislo = |v: &str| v.parse::<usize>().ok();
        for l in r {
            let Some((k, v)) = l.split_once('=') else { continue };
            match k {
                "obrazovka" => o.obrazovka = v.into(),
                "zalozka" => o.zalozka = v.into(),
                "menu" => o.menu = v == "1",
                "menu_polozky" => o.menu_polozky = v.split(',').map(String::from).collect(),
                "menu_zamerana" => o.menu_zamerana = cislo(v),
                "rady" => o.rady = v.split(',').filter(|s| !s.is_empty()).map(String::from).collect(),
                "rad" => o.rad = cislo(v),
                "stlpec" => o.stlpec = cislo(v),
                "v_rade" => o.v_rade = cislo(v).unwrap_or(0),
                "viditelnych" => o.viditelnych = cislo(v).unwrap_or(0),
                "zona" => o.zona = v.into(),
                "poloziek" => o.poloziek = cislo(v).unwrap_or(0),
                "stlpcov" => o.stlpcov = cislo(v).unwrap_or(0),
                "radov" => o.radov = cislo(v).unwrap_or(0),
                "klavesnica" => o.klavesnica = v == "1",
                "panel" => {
                    let mut c = v.rsplitn(3, ':');
                    o.panel = match (c.next().and_then(cislo), c.next().and_then(cislo), c.next()) {
                        (Some(n), Some(z), Some(d)) => Some((d.to_string(), z, n)),
                        _ => None,
                    }
                }
                "detail_min" => o.detail_min = v.parse().ok(),
                "zostava_min" => o.zostava_min = v.parse().ok(),
                _ => {}
            }
        }
        Some(o)
    }

    /// Index zameranej karty mriežky (`zona=mriezka:i`).
    pub fn mriezka(&self) -> Option<usize> {
        self.zona.strip_prefix("mriezka:")?.parse().ok()
    }

    /// Index položky menu podľa mena (`Filmy`) alebo časti mena tematického zoznamu (`Tematicky:rozpravky`).
    pub fn polozka_menu(&self, hladane: &[&str]) -> Option<usize> {
        self.menu_polozky.iter().position(|p| {
            hladane.iter().any(|h| match h.strip_prefix("Tematicky:") {
                Some(meno) => p.strip_prefix("Tematicky:").is_some_and(|x| x.contains(meno)),
                None => p == h,
            })
        })
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn rozbor_stavu() {
        let o = Obrazovka::z_textu(
            "s3-obrazovka-1\nmenu=1\nmenu_polozky=Domov,Filmy,Tematicky:zlatyfondczsk,Tematicky:rozpravkycspohadky,\
             Nastavenia\nmenu_zamerana=1\nobrazovka=nahodny\nzona=mriezka:7\npanel=moznosti_nahodne:Zaner:3:12\n\
             detail_min=95\n",
        )
        .expect("stav");
        assert!(o.menu && o.menu_zamerana == Some(1) && o.obrazovka == "nahodny");
        assert_eq!(o.mriezka(), Some(7));
        assert_eq!(o.panel, Some(("moznosti_nahodne:Zaner".into(), 3, 12)));
        assert_eq!(o.polozka_menu(&["Tematicky:rozpravky", "Tematicky:pohadky"]), Some(3));
        assert_eq!(o.polozka_menu(&["Tematicky:zlatyfond"]), Some(2));
        assert_eq!(o.polozka_menu(&["Filmy"]), Some(1));
        assert_eq!(o.detail_min, Some(95));
        assert!(Obrazovka::z_textu("iné\n").is_none());
    }
}

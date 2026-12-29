// SPDX-License-Identifier: Apache-2.0
//! Vyhodnotenie skúšky: podmienky z konceptu, text pre človeka a súbor s podrobnosťami.

use orchidea_prehravanie::meranie::{Rozdelenie, Rytmus, Straty};

/// Podmienky (koncept produktu 2, časť 7).
pub const NAJVIAC_STRATENYCH: f64 = 0.1;
pub const NAJVIAC_KLIK_MS: f64 = 50.0;
pub const NAJVIAC_POKOJ: f64 = 1.0;

/// Namerané pri jednom spôsobe uloženia obrazu.
#[derive(Debug, Clone, Default)]
pub struct Beh {
    pub sposob: &'static str,
    /// plochu sa nepodarilo vytvoriť alebo premietanie zlyhalo
    pub chyba: Option<String>,
    pub klik_motor_ms: Vec<f64>,
    pub klik_obraz_ms: Vec<f64>,
    /// ten istý klik podľa hodín systému (presnosť asi 16 ms), na porovnanie
    pub klik_system_ms: Vec<f64>,
    /// odpoveď človeka: obraz pri zmene okna neblikol; `None` = neodpovedal
    pub plynule: Option<bool>,
    pub okno: Option<Film>,
    pub film: Option<Film>,
}

/// Namerané počas prehrávania.
#[derive(Debug, Clone)]
pub struct Film {
    pub trvanie_s: f64,
    /// podľa systému
    pub straty: Straty,
    /// podľa hodín
    pub rytmus: Rytmus,
    pub cesty: [u64; 4],
    pub odhad: bool,
    pub procesor: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct Vysledok {
    pub hlavicka: Vec<String>,
    pub behy: Vec<Beh>,
    /// záťaž v pokoji: bez obrazu, s pozastaveným obrazom (percentá celého procesora)
    pub pokoj: Option<f64>,
    pub pozastavene: Option<f64>,
    pub procesov: u32,
    pub vlakien: u32,
}

/// Jeden riadok súhrnu.
#[derive(Debug, Clone, PartialEq)]
pub struct Riadok {
    pub nazov: String,
    pub hodnota: String,
    /// `None` = nezmerané
    pub presiel: Option<bool>,
}

/// Číslo po slovensky, s desatinnou čiarkou.
pub fn cislo(x: f64, miest: usize) -> String {
    format!("{x:.miest$}").replace('.', ",")
}

impl Beh {
    pub fn riadky(&self) -> Vec<Riadok> {
        if let Some(e) = &self.chyba {
            return vec![Riadok {
                nazov: "Obraz".into(),
                hodnota: format!("nefunguje: {e}"),
                presiel: Some(false),
            }];
        }
        let klik = Rozdelenie::z(&self.klik_motor_ms);
        let straty = self.film.as_ref().map(Film::horsie);
        vec![
            Riadok {
                nazov: "Stratené snímky".into(),
                hodnota: straty.map_or("nezmerané".into(), |s| {
                    format!(
                        "{} z {} ({} %)",
                        s.stratenych(),
                        s.zobrazenych() + s.stratenych(),
                        cislo(s.percent(), 3)
                    )
                }),
                presiel: straty.filter(|s| s.zobrazenych() > 0).map(|s| s.percent() <= NAJVIAC_STRATENYCH),
            },
            Riadok {
                nazov: "Zmena veľkosti a celá obrazovka".into(),
                hodnota: match self.plynule {
                    Some(true) => "bez bliknutia".into(),
                    Some(false) => "obraz blikol".into(),
                    None => "bez odpovede".into(),
                },
                presiel: self.plynule,
            },
            Riadok {
                nazov: "Čas od kliknutia".into(),
                hodnota: klik.map_or("nezmerané".into(), |k| {
                    format!("obvykle {} ms, najviac {} ms", cislo(k.median, 0), cislo(k.najviac, 0))
                }),
                presiel: klik.map(|k| k.p90 <= NAJVIAC_KLIK_MS),
            },
        ]
    }

    /// Všetko zmerané a v poriadku.
    pub fn presiel(&self) -> bool {
        self.chyba.is_none() && self.riadky().iter().all(|r| r.presiel == Some(true))
    }
}

impl Film {
    /// Z dvoch nezávislých počítaní platí to horšie.
    pub fn horsie(&self) -> &Straty {
        let r = self.rytmus.straty();
        if self.straty.zobrazenych() == 0 || r.percent() > self.straty.percent() { r } else { &self.straty }
    }

    fn text(&self) -> String {
        let (s, r) = (&self.straty, self.rytmus.straty());
        let mut t = format!(
            "{} s, {} snímok za sekundu\r\n    podľa systému: zobrazených {}, stratených {} ({} %), prerušení {}{}\r\n    \
             podľa hodín: snímok {}, stratených {} ({} %)",
            cislo(self.trvanie_s, 1),
            cislo(r.zobrazenych() as f64 / self.trvanie_s.max(0.1), 3),
            s.zobrazenych(),
            s.stratenych(),
            cislo(s.percent(), 3),
            s.prerusenia(),
            if self.odhad { " (systém ich nehlási)" } else { "" },
            r.zobrazenych(),
            r.stratenych(),
            cislo(r.percent(), 3),
        );
        let [skladane, prekrytie, ine, zlyhali] = self.cesty;
        t.push_str(&format!(
            "\r\n    cesta: skladanie {skladane}, priamo kartou {prekrytie}, iné {ine}, zlyhanie {zlyhali}"
        ));
        if let Some(p) = self.procesor {
            t.push_str(&format!("\r\n    procesor pri prehrávaní: {} %", cislo(p, 2)));
        }
        if !self.horsie().zoznam().is_empty() {
            let z: Vec<String> = self
                .horsie()
                .zoznam()
                .iter()
                .map(|x| format!("{} s: {}", cislo(x.sekunda, 1), x.obnov))
                .collect();
            t.push_str(&format!("\r\n    kedy a o koľko obnov: {}", z.join(" · ")));
        }
        t
    }
}

fn hodnoty(nazov: &str, h: &[f64]) -> String {
    let vsetky: Vec<String> = h.iter().map(|x| cislo(*x, 1)).collect();
    match Rozdelenie::z(h) {
        Some(r) => format!(
            "  {nazov}: medián {} ms, p90 {} ms, najviac {} ms (všetky: {})\r\n",
            cislo(r.median, 1),
            cislo(r.p90, 1),
            cislo(r.najviac, 1),
            vsetky.join(" · ")
        ),
        None => format!("  {nazov}: nezmerané\r\n"),
    }
}

impl Vysledok {
    pub fn riadok_pokoja(&self) -> Riadok {
        Riadok {
            nazov: "Procesor v pokoji".into(),
            hodnota: self.pokoj.map_or("nezmerané".into(), |p| format!("{} %", cislo(p, 2))),
            presiel: self.pokoj.map(|p| p < NAJVIAC_POKOJ),
        }
    }

    /// Údaje záverečnej obrazovky ako výraz JavaScriptu.
    pub fn pre_stranku(&self, subor: Option<&str>) -> String {
        let riadok = |r: &Riadok| {
            let p = r.presiel.map_or("null".into(), |p| p.to_string());
            format!("{{nazov:{},hodnota:{},presiel:{p}}}", json(&r.nazov), json(&r.hodnota))
        };
        let behy: Vec<String> = self
            .behy
            .iter()
            .map(|b| {
                let r: Vec<String> = b.riadky().iter().map(riadok).collect();
                format!("{{nazov:{},riadky:[{}]}}", json(b.sposob), r.join(","))
            })
            .collect();
        format!(
            "{{pokoj:{},behy:[{}],text:{},subor:{}}}",
            riadok(&self.riadok_pokoja()),
            behy.join(","),
            json(&self.text()),
            subor.map_or("null".into(), json)
        )
    }

    pub fn text(&self) -> String {
        let mut t = String::from("ORCHIDEA – skúška obrazu pod rozhraním\r\n");
        for h in &self.hlavicka {
            t.push_str(&format!("{h}\r\n"));
        }
        let p = self.riadok_pokoja();
        t.push_str(&format!(
            "\r\n{}: {} [{}]\r\n  s pozastaveným obrazom: {}\r\n  procesov programu {}, vlákien procesora {}\r\n",
            p.nazov,
            p.hodnota,
            znak(p.presiel),
            self.pozastavene.map_or("nezmerané".into(), |p| format!("{} %", cislo(p, 2))),
            self.procesov,
            self.vlakien
        ));
        for b in &self.behy {
            let stav = if b.presiel() { "PREŠIEL" } else { "NEPREŠIEL" };
            t.push_str(&format!("\r\nSpôsob {}: {stav}\r\n", b.sposob));
            for r in b.riadky() {
                t.push_str(&format!("  {}: {} [{}]\r\n", r.nazov, r.hodnota, znak(r.presiel)));
            }
            t.push_str(&hodnoty("klik → motor", &b.klik_motor_ms));
            t.push_str(&hodnoty("klik → obraz na obrazovke", &b.klik_obraz_ms));
            t.push_str(&hodnoty("klik → motor podľa hodín systému", &b.klik_system_ms));
            if let Some(f) = &b.okno {
                t.push_str(&format!("  počas zmien okna: {}\r\n", f.text()));
            }
            if let Some(f) = &b.film {
                t.push_str(&format!("  prehrávanie: {}\r\n", f.text()));
            }
        }
        t
    }
}

fn znak(p: Option<bool>) -> &'static str {
    match p {
        Some(true) => "v poriadku",
        Some(false) => "NEVYHOVUJE",
        None => "nezmerané",
    }
}

/// Text do JSON aj do JavaScriptu.
pub fn json(t: &str) -> String {
    let mut o = String::with_capacity(t.len() + 2);
    o.push('"');
    for z in t.chars() {
        match z {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => {}
            z if z < ' ' || matches!(z, '\u{2028}' | '\u{2029}' | '<') => {
                o.push_str(&format!("\\u{:04x}", z as u32));
            }
            z => o.push(z),
        }
    }
    o.push('"');
    o
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_prehravanie::meranie::Vzorka;

    fn film(snimok: u32, navyse: u32) -> Film {
        let mut s = Straty::nove(1);
        s.vzorka(Vzorka { snimka: 1, obnova: 1 }, 0.0);
        s.vzorka(Vzorka { snimka: 1 + snimok, obnova: 1 + snimok + navyse }, 600.0);
        Film {
            trvanie_s: 600.0,
            straty: s,
            rytmus: Rytmus::novy(1.0 / 60.0),
            cesty: [1, 2, 0, 0],
            odhad: false,
            procesor: Some(2.5),
        }
    }

    #[test]
    fn plati_horsie_pocitanie() {
        let mut f = film(1000, 1);
        for i in 0..100 {
            // každá desiata medzera je dvojnásobná
            let t = f64::from(i + i / 10) / 60.0;
            f.rytmus.ziadost(t, t);
        }
        assert_eq!(f.horsie().stratenych(), 9);
        assert!(!Beh { film: Some(f), ..beh(0) }.presiel());
    }

    fn beh(navyse: u32) -> Beh {
        Beh {
            sposob: "A",
            klik_motor_ms: vec![12.0; 10],
            plynule: Some(true),
            film: Some(film(36_000, navyse)),
            ..Beh::default()
        }
    }

    #[test]
    fn hranica_stratenych_snimok() {
        assert!(beh(0).presiel());
        assert!(beh(36).presiel(), "36 z 36 036 je pod 0,1 %");
        assert!(!beh(37).presiel());
    }

    #[test]
    fn bez_odpovede_ani_bez_filmu_neprejde() {
        assert!(!Beh { plynule: None, ..beh(0) }.presiel());
        assert!(!Beh { film: None, ..beh(0) }.presiel());
        assert!(!Beh { chyba: Some("x".into()), ..beh(0) }.presiel());
        assert!(!Beh { klik_motor_ms: vec![10.0, 60.0], ..beh(0) }.presiel());
        assert!(!Beh { klik_motor_ms: vec![], ..beh(0) }.presiel());
    }

    /// S premennou `ORCHIDEA_UKAZ` vypíše údaje záverečnej obrazovky, aby sa dala pozrieť v prehliadači.
    #[test]
    fn udaje_pre_stranku() {
        let v = Vysledok {
            behy: vec![beh(5), Beh { chyba: Some("\"zle\"\n</script>".into()), ..beh(0) }],
            pokoj: Some(0.25),
            ..Vysledok::default()
        };
        let t = v.pre_stranku(Some(r"C:\Skúška\vysledok.txt"));
        assert!(t.contains(r#"subor:"C:\\Skúška\\vysledok.txt""#), "{t}");
        assert!(!t.contains("</") && !t.contains('\n'));
        if std::env::var_os("ORCHIDEA_UKAZ").is_some() {
            println!("UDAJE {t}");
        }
    }

    #[test]
    fn text_je_po_slovensky() {
        let v = Vysledok {
            hlavicka: vec!["verzia x".into()],
            behy: vec![beh(5)],
            pokoj: Some(0.25),
            vlakien: 8,
            ..Vysledok::default()
        };
        let t = v.text();
        assert!(t.contains("Procesor v pokoji: 0,25 % [v poriadku]"), "{t}");
        assert!(t.contains("Spôsob A: PREŠIEL"), "{t}");
        assert!(t.contains("Stratené snímky: 5 z 36005 (0,014 %)"), "{t}");
        assert_eq!(json("a\"b\\\r\n<"), "\"a\\\"b\\\\\\n\\u003c\"");
    }
}

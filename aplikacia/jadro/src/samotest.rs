//! **Samotest okna v CI** (ako Pohľad): `orchidea --samotest <výstup.png> [kroky …]` – okno vykoná kroky (každý až
//! keď pracovník dokončil všetky úlohy), uloží snímku a zavrie sa. Kód: 0 v poriadku, 2 snímka sa neuložila,
//! 3 kontrola kroku nesedí. Logika je tu (skúša sa v Linuxe), okno len podáva vstupy.
//!
//! Kroky: `hore` `dole` `vlavo` `vpravo` `ok` `spat` `zmaz` `domov`, `pis:<text>`, `klik:<x>,<y>` (body 1920 × 1080),
//! `velkost:<š>x<v>` (obrazové body), kontroly `cast:<domov|s3|iptv|nastavenia>`, `menu` / `obsah` (kde je
//! zameranie), `pise` (píše sa do poľa).

use crate::aplikacia::{Aplikacia, MysOkna, Vstup};
use crate::obrazovky::Cast;
use crate::plocha::Plocha;
use orchidea_pismo::Platno;
use orchidea_tv::udalosti::Kluc;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};

/// Krok samotestu.
#[derive(Debug, Clone, PartialEq)]
pub enum Krok {
    Vstup(VstupKroku),
    Cast(Cast),
    VMenu(bool),
    Pise,
}

/// Vstup kroku (porovnateľný – skúšky argumentov).
#[derive(Debug, Clone, PartialEq)]
pub enum VstupKroku {
    Kluc(Kluc),
    Pis(String),
    Klik(f32, f32),
    Velkost(usize, usize),
}

/// Čo má okno urobiť po kroku.
#[derive(Debug, Clone)]
pub enum Dalej {
    /// pracovník ešte pracuje – ďalší krok po výsledku
    Cakaj,
    /// podať vstupy a hneď pokračovať
    Vstupy(Vec<Vstup>),
    /// hotovo – uložiť snímku a zavrieť
    Koniec,
}

#[derive(Debug, Clone)]
pub struct Samotest {
    kroky: VecDeque<Krok>,
    pub vystup: PathBuf,
    /// prvá kontrola, ktorá nesedela (do výpisu)
    pub chyba: Option<String>,
    pub kod: i32,
}

/// Argumenty programu: `--samotest <výstup.png> [kroky …]`; iné argumenty = bez samotestu. Neznámy krok = chyba.
pub fn argumenty(a: &[String]) -> Result<Option<Samotest>, String> {
    match a.first().map(String::as_str) {
        Some("--samotest") => {
            let vystup = a.get(1).ok_or("--samotest <výstup.png> [kroky …]")?;
            let kroky = a[2..]
                .iter()
                .map(|k| krok(k).ok_or(format!("neznámy krok samotestu „{k}“")))
                .collect::<Result<_, _>>()?;
            Ok(Some(Samotest { kroky, vystup: PathBuf::from(vystup), chyba: None, kod: 1 }))
        }
        _ => Ok(None),
    }
}

fn krok(k: &str) -> Option<Krok> {
    let kl = |k| Some(Krok::Vstup(VstupKroku::Kluc(k)));
    match k {
        "hore" => kl(Kluc::Hore),
        "dole" => kl(Kluc::Dole),
        "vlavo" => kl(Kluc::Vlavo),
        "vpravo" => kl(Kluc::Vpravo),
        "ok" => kl(Kluc::Ok),
        "spat" => kl(Kluc::Spat),
        "zmaz" => kl(Kluc::Zmaz),
        "domov" => kl(Kluc::Domov),
        "menu" => Some(Krok::VMenu(true)),
        "obsah" => Some(Krok::VMenu(false)),
        "pise" => Some(Krok::Pise),
        t if t.starts_with("pis:") => Some(Krok::Vstup(VstupKroku::Pis(t[4..].to_string()))),
        t if t.starts_with("klik:") => {
            let (x, y) = t[5..].split_once(',')?;
            Some(Krok::Vstup(VstupKroku::Klik(x.trim().parse().ok()?, y.trim().parse().ok()?)))
        }
        t if t.starts_with("velkost:") => {
            let (w, h) = t[8..].split_once('x')?;
            Some(Krok::Vstup(VstupKroku::Velkost(w.parse().ok()?, h.parse().ok()?)))
        }
        t if t.starts_with("cast:") => Some(Krok::Cast(match &t[5..] {
            "domov" => Cast::Domov,
            "s3" => Cast::S3,
            "iptv" => Cast::Iptv,
            "nastavenia" => Cast::Nastavenia,
            _ => return None,
        })),
        _ => None,
    }
}

impl Samotest {
    /// Ďalší krok (pracovník musí byť nečinný).
    pub fn krok(&mut self, app: &Aplikacia, plocha: Plocha) -> Dalej {
        if app.beziace() > 0 {
            return Dalej::Cakaj;
        }
        let Some(k) = self.kroky.pop_front() else { return Dalej::Koniec };
        let mut over = |ok: bool, co: String| {
            if !ok && self.chyba.is_none() {
                self.chyba = Some(co);
            }
            Dalej::Vstupy(Vec::new())
        };
        match k {
            Krok::Cast(c) => over(app.cast() == c, format!("časť {:?}, čakaná {c:?}", app.cast())),
            Krok::VMenu(m) => {
                over(app.v_menu() == m, format!("zameranie v menu {}, čakané {m}", app.v_menu()))
            }
            Krok::Pise => over(app.pise(), "nepíše sa do poľa".into()),
            Krok::Vstup(VstupKroku::Kluc(k)) => Dalej::Vstupy(vec![Vstup::Kluc(k)]),
            Krok::Vstup(VstupKroku::Pis(t)) => Dalej::Vstupy(t.chars().map(Vstup::Znak).collect()),
            Krok::Vstup(VstupKroku::Velkost(sirka, vyska)) => {
                Dalej::Vstupy(vec![Vstup::Velkost { sirka, vyska }])
            }
            Krok::Vstup(VstupKroku::Klik(x, y)) => {
                // body obrazovky → obrazové body okna
                let (ox, oy) = plocha.posun();
                let m = plocha.mierka();
                let (x, y) = (ox as f32 + x * m, oy as f32 + y * m);
                Dalej::Vstupy(vec![
                    Vstup::Mys(MysOkna::Pohyb { x, y }),
                    Vstup::Mys(MysOkna::Stlacenie { x, y }),
                    Vstup::Mys(MysOkna::Pustenie { x, y }),
                ])
            }
        }
    }

    /// Po poslednom kroku: nakreslí, uloží snímku a vráti kód (0 = v poriadku).
    pub fn dokonci(&mut self, app: &mut Aplikacia, platno: &mut Platno) -> i32 {
        app.vykresli(platno);
        let ok = uloz_png(platno, &self.vystup);
        self.kod = if self.chyba.is_some() {
            3
        } else if ok {
            0
        } else {
            2
        };
        self.kod
    }
}

/// Plátno ako PNG (vlastný zápis z balíka `formaty`).
pub fn uloz_png(p: &Platno, cesta: &Path) -> bool {
    let body: Vec<u8> = p.body.iter().flat_map(|&f| [(f >> 16) as u8, (f >> 8) as u8, f as u8]).collect();
    orchidea_formaty::Obraz::novy(
        p.sirka,
        p.vyska,
        orchidea_formaty::obraz::Model::Rgb,
        false,
        orchidea_formaty::obraz::Vzorky::U8(body),
    )
    .and_then(|o| orchidea_formaty::zapis(&o, orchidea_formaty::Format::Png))
    .map(|d| std::fs::write(cesta, d).is_ok())
    .unwrap_or(false)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn argumenty_samotestu() {
        let a: Vec<String> = [
            "--samotest",
            "s.png",
            "dole",
            "ok",
            "pis:ab",
            "klik:10,20",
            "velkost:1280x720",
            "cast:s3",
            "menu",
            "pise",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let t = argumenty(&a).unwrap().unwrap();
        assert_eq!(t.vystup, PathBuf::from("s.png"));
        assert_eq!(
            Vec::from(t.kroky),
            vec![
                Krok::Vstup(VstupKroku::Kluc(Kluc::Dole)),
                Krok::Vstup(VstupKroku::Kluc(Kluc::Ok)),
                Krok::Vstup(VstupKroku::Pis("ab".into())),
                Krok::Vstup(VstupKroku::Klik(10.0, 20.0)),
                Krok::Vstup(VstupKroku::Velkost(1280, 720)),
                Krok::Cast(Cast::S3),
                Krok::VMenu(true),
                Krok::Pise,
            ]
        );
        assert!(argumenty(&["--samotest".into(), "x.png".into(), "nic".into()]).is_err());
        assert!(argumenty(&[]).unwrap().is_none());
    }
}

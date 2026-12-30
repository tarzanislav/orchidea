//! **Strážca požiadaviek na server Kinovny.** Cez [`PrenosSoStrazcom`] ide každá požiadavka programu okrem samotného
//! filmu, takže žiadna časť programu ho neobíde:
//!
//! - počíta požiadavky podľa druhu ([`Druh`]) a každý druh má denný strop; počty dňa sú na disku, reštart programu ich
//!   nevynuluje;
//! - nad strop a v odstupe po odmietnutí (429, 503) sa **nič nepošle**, volajúci dostane [`Chyba::Odlozene`];
//! - prihlásenie a obnova tokenu sa nikdy nezastavia (stratený token = nové párovanie) a prehrávanie, ktoré si človek
//!   práve pustil, tiež nie.

use lyra_s3::klient::{Odpoved, Prenos};
use lyra_s3::{Chyba, PREDPONA, typy::rozober_retry_after};
use orchidea_media::json::Json;
use orchidea_siet::http::{Metoda, Url};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub const SUBOR: &str = "kinovna-poziadavky.txt";
const DEN_S: i64 = 86_400;
/// Odstup po odmietnutí: prvý a najdlhší.
const PRVY_ODSTUP_S: i64 = 60;
const NAJDLHSI_ODSTUP_S: i64 = 6 * 3600;
/// Počty sa na disk píšu najviac tak často.
const ZAPIS_PO: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    /// strana zoznamu titulov
    Zoznam,
    /// podrobnosti titulu, série a diely
    Podrobnosti,
    Obrazky,
    /// plán prehrávania, titulky, hlásenie miesta
    Prehravanie,
    /// prihlásenie, prehľad, zoznamy, označenia
    Ostatne,
}

const DRUHOV: usize = 5;
/// Meno v zápise a v odpovedi mosta, najviac za deň.
const DRUHY: [(Druh, &str, u32); DRUHOV] = [
    (Druh::Zoznam, "zoznam", 200),
    (Druh::Podrobnosti, "podrobnosti", 300),
    (Druh::Obrazky, "obrazky", 3_000),
    (Druh::Prehravanie, "prehravanie", u32::MAX),
    (Druh::Ostatne, "ostatne", 400),
];

/// Druh podľa cesty; `true` = nikdy nezastaviť.
fn druh(cesta: &str) -> (Druh, bool) {
    let c = cesta.split_once(PREDPONA).map_or(cesta, |(_, c)| c);
    let c = c.split('?').next().unwrap_or(c);
    let useky: Vec<&str> = c.split('/').filter(|u| !u.is_empty()).collect();
    match useky.as_slice() {
        ["auth", ..] => (Druh::Ostatne, true),
        ["items"] => (Druh::Zoznam, false),
        ["items", _] | ["items", _, "children"] => (Druh::Podrobnosti, false),
        ["images", ..] => (Druh::Obrazky, false),
        ["playback" | "hls" | "stream" | "subtitles", ..] => (Druh::Prehravanie, true),
        _ => (Druh::Ostatne, false),
    }
}

#[derive(Debug, Default)]
struct Stav {
    den: i64,
    pocty: [u32; DRUHOV],
    odmietnute: u32,
    /// odstup po odmietnutí (UTC s) a koľko ich bolo za sebou
    odstup_do: i64,
    za_sebou: u32,
    zmena: bool,
    zapisane: Option<Instant>,
}

impl Stav {
    fn dnes(&mut self, teraz: i64) {
        let den = teraz.div_euclid(DEN_S);
        if self.den != den {
            (self.den, self.pocty, self.odmietnute) = (den, [0; DRUHOV], 0);
        }
    }

    /// `Err` = o koľko to má zmysel skúsiť znova.
    fn pusti(&mut self, d: Druh, vzdy: bool, teraz: i64) -> Result<(), Duration> {
        self.dnes(teraz);
        let i = d as usize;
        let za = |s: i64| Duration::from_secs(s.max(1).unsigned_abs());
        if !vzdy && teraz < self.odstup_do {
            return Err(za(self.odstup_do - teraz));
        }
        if !vzdy && self.pocty[i] >= DRUHY[i].2 {
            return Err(za((self.den + 1) * DEN_S - teraz));
        }
        self.pocty[i] += 1;
        self.zmena = true;
        Ok(())
    }

    fn odpoved(&mut self, stav: u16, retry_after: Option<u64>, teraz: i64) {
        self.dnes(teraz);
        if !matches!(stav, 429 | 503) {
            if (200..400).contains(&stav) {
                self.za_sebou = 0;
            }
            return;
        }
        let odstup = PRVY_ODSTUP_S << self.za_sebou.min(9);
        let server = retry_after.and_then(|s| i64::try_from(s).ok()).unwrap_or(0);
        self.za_sebou += 1;
        self.odmietnute += 1;
        self.odstup_do = self.odstup_do.max(teraz + odstup.max(server).min(NAJDLHSI_ODSTUP_S));
        self.zmena = true;
    }

    fn text(&self) -> String {
        let pocty = DRUHY.iter().map(|(d, meno, _)| format!("{meno}={}\n", self.pocty[*d as usize]));
        format!(
            "den={}\nodmietnute={}\nodstup_do={}\nza_sebou={}\n{}",
            self.den,
            self.odmietnute,
            self.odstup_do,
            self.za_sebou,
            pocty.collect::<String>()
        )
    }

    fn z_textu(t: &str) -> Stav {
        let mut s = Stav::default();
        for (k, h) in t.lines().filter_map(|r| r.split_once('=')) {
            let cislo = h.parse::<i64>().unwrap_or(0);
            let male = u32::try_from(cislo).unwrap_or(0);
            match k {
                "den" => s.den = cislo,
                "odmietnute" => s.odmietnute = male,
                "odstup_do" => s.odstup_do = cislo,
                "za_sebou" => s.za_sebou = male,
                k => {
                    if let Some(i) = DRUHY.iter().position(|d| d.1 == k) {
                        s.pocty[i] = male;
                    }
                }
            }
        }
        s
    }
}

pub struct Strazca {
    subor: PathBuf,
    stav: Mutex<Stav>,
}

impl std::fmt::Debug for Strazca {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Strazca({:?})", self.zamok().pocty)
    }
}

impl Strazca {
    /// `subor` = počty dňa na disku.
    pub fn novy(subor: PathBuf) -> Arc<Strazca> {
        let stav = Stav::z_textu(&std::fs::read_to_string(&subor).unwrap_or_default());
        Arc::new(Strazca { subor, stav: Mutex::new(stav) })
    }

    fn zamok(&self) -> MutexGuard<'_, Stav> {
        self.stav.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Počty dneška pre Nastavenia: koľko sa poslalo, podľa druhu, a koľkokrát server odmietol.
    pub fn json(&self) -> Json {
        let mut s = self.zamok();
        s.dnes(crate::system::teraz());
        let mut v: Vec<(String, Json)> =
            DRUHY.iter().map(|(d, meno, _)| (meno.to_string(), s.pocty[*d as usize].into())).collect();
        v.push(("odmietnute".into(), s.odmietnute.into()));
        Json::Objekt(v)
    }

    /// Zapíše počty na disk, ak sa zmenili; `hned` = nečakať na odstup zápisov.
    pub fn uloz(&self, hned: bool) {
        let text = {
            let mut s = self.zamok();
            if !s.zmena || !hned && s.zapisane.is_some_and(|z| z.elapsed() < ZAPIS_PO) {
                return;
            }
            (s.zmena, s.zapisane) = (false, Some(Instant::now()));
            s.text()
        };
        let _ = self.subor.parent().map(std::fs::create_dir_all);
        let _ = crate::pamat::vymen(&self.subor, &text);
    }
}

/// Prenos, ktorý sa pred každou požiadavkou opýta strážcu.
pub struct PrenosSoStrazcom {
    pub vnutro: Box<dyn Prenos + Send>,
    pub strazca: Arc<Strazca>,
}

impl Prenos for PrenosSoStrazcom {
    fn posli(
        &mut self,
        metoda: Metoda,
        url: &Url,
        polia: &[(&str, &str)],
        telo: Option<&[u8]>,
    ) -> Result<Odpoved, Chyba> {
        let (d, vzdy) = druh(&url.cesta);
        let pustene = self.strazca.zamok().pusti(d, vzdy, crate::system::teraz());
        pustene.map_err(Chyba::Odlozene)?;
        // počet je na disku skôr než odpoveď: pád programu ho nesmie vynulovať
        self.strazca.uloz(false);
        let r = self.vnutro.posli(metoda, url, polia, telo);
        if let Ok(o) = &r {
            let retry_after = o.hlavicka.pole("retry-after").and_then(rozober_retry_after);
            self.strazca.zamok().odpoved(o.stav(), retry_after, crate::system::teraz());
        }
        r
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const T: i64 = 1_798_300_000;

    #[test]
    fn druhy_podla_cesty() {
        for (c, d, vzdy) in [
            ("/api/v1/items?kind=movie&cursor=a%2Fb", Druh::Zoznam, false),
            ("/kino/api/v1/items/a%2Fb", Druh::Podrobnosti, false),
            ("/api/v1/items/7/children", Druh::Podrobnosti, false),
            ("/api/v1/items/7/watched", Druh::Ostatne, false),
            ("/api/v1/images/p1?w=320", Druh::Obrazky, false),
            ("/api/v1/playback/progress", Druh::Prehravanie, true),
            ("/api/v1/auth/refresh", Druh::Ostatne, true),
            ("/api/v1/home", Druh::Ostatne, false),
            ("/health", Druh::Ostatne, false),
        ] {
            assert_eq!(druh(c), (d, vzdy), "{c}");
        }
        assert!(DRUHY.iter().enumerate().all(|(i, d)| d.0 as usize == i));
    }

    #[test]
    fn strop_dna_prezije_restart() {
        let mut s = Stav::default();
        for _ in 0..300 {
            s.pusti(Druh::Podrobnosti, false, T).unwrap();
        }
        let mut s = Stav::z_textu(&s.text());
        let zajtra = s.pusti(Druh::Podrobnosti, false, T).unwrap_err().as_secs() as i64;
        assert_eq!((T + zajtra) % DEN_S, 0);
        assert!(s.pusti(Druh::Obrazky, false, T).is_ok(), "každý druh má svoj strop");
        assert!(s.pusti(Druh::Podrobnosti, false, T + zajtra).is_ok());
        assert_eq!(s.pocty, [0, 1, 0, 0, 0], "nový deň");
    }

    #[test]
    fn po_odmietnuti_odstup() {
        let mut s = Stav::default();
        s.odpoved(429, None, T);
        assert_eq!(s.pusti(Druh::Ostatne, false, T + 1), Err(Duration::from_secs(59)));
        assert!(s.pusti(Druh::Ostatne, true, T + 1).is_ok(), "token sa obnoviť musí");
        assert!(s.pusti(Druh::Prehravanie, true, T + 1).is_ok());
        // ďalšie odmietnutie po odstupe ho zdvojnásobí, dlhší čas od servera platí, úspech ho zruší
        s.odpoved(503, None, T + 60);
        assert_eq!(s.odstup_do, T + 60 + 120);
        s.odpoved(429, Some(900), T + 180);
        assert_eq!(s.odstup_do, T + 180 + 900);
        s.odpoved(500, None, T + 1080);
        assert_eq!((s.za_sebou, s.odmietnute), (3, 3), "chyba servera nie je odmietnutie");
        s.odpoved(200, None, T + 1080);
        s.odpoved(429, None, T + 2000);
        assert_eq!(s.odstup_do, T + 2060);
        let s2 = Stav::z_textu(&s.text());
        assert_eq!((s2.odstup_do, s2.za_sebou), (s.odstup_do, 1));
    }
}

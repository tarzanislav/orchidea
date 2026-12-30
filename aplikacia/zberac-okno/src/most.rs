//! **Most pre stránku zberača**: príkazy a odpovede JSON (`{"ok": …}` alebo `{"chyba": "…"}`), rovnako ako most
//! programu (`aplikacia/stahovac/src/riadenie/most.rs`). Do stránky nikdy nejde token ani kľúč, len to, či sú uložené.
//!
//! Dialógy, sieť a export bežia bez zámku motora, aby okno medzitým nestálo.

use crate::json::{obj, pole, vol};
use crate::motor::{Hodiny, Motor};
use crate::slova::{cislo, hodiny, na_cas, velkost, z_casu};
use crate::stranky::{Co, Vyber, odpoved};
use crate::system::{self, System};
use crate::udalosti::Druh;
use orchidea_media::json::{self, Json};
use sklenik_merania::obrazy::priecinok_obrazov;
use sklenik_merania::pocasie;
use sklenik_merania::prehlad::{self, cas_z_textu};
use sklenik_merania::sledovanie::{self, Overenie};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Formáty zostavy, ktoré vie zberač: prípona a popis do dialógu.
const FORMATY: [(&str, &str); 5] =
    [("xlsx", "Excel"), ("docx", "Word"), ("pdf", "PDF"), ("html", "Webová stránka"), ("csv", "CSV")];
/// Koľko riadkov zápisníka limitu ukázať.
const LIMITOV: usize = 5;

type Vysledok = Result<Json, String>;

/// Okno zberača: motor a systém.
pub struct Most {
    motor: Mutex<Motor>,
    system: Arc<dyn System + Sync>,
    nastavenia: PathBuf,
}

impl std::fmt::Debug for Most {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Most").field("motor", &self.motor).finish_non_exhaustive()
    }
}

impl Most {
    pub fn novy(nastavenia: PathBuf, hodiny: Hodiny, system: Arc<dyn System + Sync>) -> Most {
        Most { motor: Mutex::new(Motor::novy(nastavenia.clone(), hodiny)), system, nastavenia }
    }

    /// Vybaví príkaz stránky. Smie chvíľu trvať (dialóg, sieť), volaj mimo vlákna okna.
    pub fn prikaz(&self, text: &str) -> String {
        let r = json::rozober(text.as_bytes())
            .map_err(|_| "neplatný príkaz".to_string())
            .and_then(|j| self.vybav(&j));
        let (k, v) = r.map_or_else(|e| ("chyba", Json::from(e)), |v| ("ok", v));
        obj(vec![(k, v)]).zapis()
    }

    fn motor(&self) -> MutexGuard<'_, Motor> {
        self.motor.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn koren(&self) -> Result<PathBuf, String> {
        let mut m = self.motor();
        m.obnov();
        m.o.as_ref().map(|o| o.koren.clone()).ok_or_else(|| "Priečinok meraní nie je nastavený.".into())
    }

    fn vybav(&self, j: &Json) -> Vysledok {
        let text = |k: &str| j.kluc(k).and_then(Json::text).unwrap_or_default();
        let c = || {
            j.kluc("c").and_then(Json::cele).and_then(|c| u32::try_from(c).ok()).ok_or("chýba číslo krabičky")
        };
        match text("prikaz").as_str() {
            "obnov" => self.obnov(j),
            "nepouzivam" => {
                let ano = j.kluc("ano").and_then(Json::logicka).unwrap_or(true);
                self.motor().oznac_nepouzivanu(c()?, ano).map(|()| Json::Null)
            }
            "instaluj" => {
                if !self.system.zberac().nainstaluj() {
                    return Err(
                        "Zberač na tomto počítači nebeží, novú verziu si nainštaluje pri spustení.".into()
                    );
                }
                let mut m = self.motor();
                m.instaluje_sa = Some(m.teraz());
                Ok("Zberač sa o chvíľu aktualizuje a znova sa spustí.".into())
            }
            "spusti" => {
                let p = system::program(&*self.system.zberac()).ok_or("Program zberača sa nenašiel.")?;
                system::spusti(&p, None).map(|()| "Zberač sa spúšťa.".into())
            }
            "ukonci" => {
                if self.system.zberac().ukonci() {
                    Ok(Json::Null)
                } else {
                    Err("Zberač nebeží.".into())
                }
            }
            "limit" => {
                let n = prehlad::precitaj_spotrebu(&text("n")).map_err(|_| "Napíš číslo od 0 do 100.")?;
                let teraz = na_cas(self.motor().teraz());
                prehlad::uloz_spotrebu(&self.koren()?, teraz, n)
                    .map_err(|e| format!("Nepodarilo sa uložiť ({}).", e.kind()))?;
                Ok(limity(&self.koren()?))
            }
            "nastavenia" => self.nastavenia(),
            "velkost" => Ok(velkost(velkost_priecinka(&self.koren()?)).into()),
            "sledovanie" => self.uloz_sledovanie(&text("adresa"), &text("token"), &text("tmdb")),
            "sledovanie_odober" => {
                sledovanie::odober(&self.subor_sledovania())?;
                self.nastavenia()
            }
            "export" => self.export(&text("format")),
            "otvor" => self.otvor(&text("co"), c().ok()),
            "priecinok" => self.zmen_priecinok(),
            _ => Err("neznámy príkaz".into()),
        }
    }

    // ------------------------------------------------------------ stránky

    /// Stav a stránka; `null`, keď sa od `znacka` nič nezmenilo.
    fn obnov(&self, j: &Json) -> Vysledok {
        let text = |k: &str| j.kluc(k).and_then(Json::text).unwrap_or_default();
        let c = |k: &str| j.kluc(k).and_then(Json::cele).and_then(|c| u32::try_from(c).ok());
        let co = match text("co").as_str() {
            "merania" => Co::Merania,
            "grafy" => Co::Grafy,
            "aktualizacie" => Co::Aktualizacie,
            "dennik" => Co::Dennik(Vyber {
                druh: match text("druh").as_str() {
                    "dolezite" => Some(Druh::Dolezite),
                    "aktualizacie" => Some(Druh::Aktualizacia),
                    "merania" => Some(Druh::Meranie),
                    "vyvoj" => Some(Druh::Vyvoj),
                    _ => None,
                },
                krabicka: c("krabicka"),
                hladaj: text("hladaj"),
            }),
            "krabicka" => Co::Krabicka(c("c").ok_or("chýba číslo krabičky")?),
            "nastavenia" => Co::Nastavenia,
            _ => Co::Prehlad,
        };
        let z = self.system.zberac();
        let bezi = z.bezi();
        let da_sa_spustit = !bezi && system::program(&*z).is_some();
        let mut m = self.motor();
        let znacka = format!("{}-{}", m.obnov(), u8::from(bezi));
        if text("znacka") == znacka {
            return Ok(Json::Null);
        }
        let o = m.obraz(bezi, da_sa_spustit);
        let v = odpoved(&mut m, &o, &co);
        Ok(match v {
            Json::Objekt(mut v) => {
                v.push(("znacka".into(), znacka.into()));
                Json::Objekt(v)
            }
            v => v,
        })
    }

    fn subor_sledovania(&self) -> PathBuf {
        self.nastavenia.join(sledovanie::SUBOR)
    }

    fn nastavenia(&self) -> Vysledok {
        let koren = self.koren()?;
        let n = sledovanie::nacitaj(&self.subor_sledovania()).ok().flatten();
        let adresa = n.as_ref().and_then(|n| n.sluzba()).map(|s| s.0.to_string());
        let z = self.system.zberac();
        let obec = pocasie::poloha(&std::fs::read_to_string(koren.join(pocasie::POLOHA)).unwrap_or_default());
        Ok(obj(vec![
            (
                "sledovanie",
                obj(vec![
                    ("adresa", vol(adresa.as_deref())),
                    ("nastavena", adresa.is_some().into()),
                    ("tmdb", n.is_some_and(|n| n.tmdb.is_some()).into()),
                ]),
            ),
            ("priecinok", koren.display().to_string().into()),
            ("volne", vol(self.system.volne_miesto(&koren).map(velkost))),
            ("obec", vol(obec.map(|p| p.obec))),
            ("limity", limity(&koren)),
            ("zberac", obj(vec![("bezi", z.bezi().into()), ("rozumie", z.rozumie().into())])),
        ]))
    }

    // ------------------------------------------------------------ úkony

    /// Overí službu a uloží nastavenie. Prázdny kľúč ponechá uložený.
    fn uloz_sledovanie(&self, adresa: &str, token: &str, tmdb: &str) -> Vysledok {
        let p = self.subor_sledovania();
        if !adresa.trim().is_empty() || !token.trim().is_empty() {
            match sledovanie::over(Some(&p), adresa, token) {
                Overenie::Platny => {}
                Overenie::Neplatny => {
                    return Err("Služba tento kľúč nepozná. Vytvor si na jej stránke nový.".into());
                }
                Overenie::Siet => {
                    return Err("Služba teraz neodpovedá, nič sa nezmenilo. Skús to neskôr.".into());
                }
                Overenie::ZlyVstup => {
                    return Err("Skontroluj adresu a kľúč, niektorý z nich nemá správny tvar.".into());
                }
            }
        }
        sledovanie::uloz_platne(&p, adresa, token, tmdb)
            .map_err(|e| e.replace("Zadajte", "Zadaj").replace("vytvorte", "vytvor"))?;
        self.nastavenia()
    }

    fn export(&self, format: &str) -> Vysledok {
        let (pripona, druh) = FORMATY.into_iter().find(|f| f.0 == format).ok_or("neznámy formát")?;
        let koren = self.koren()?;
        let program = system::program(&*self.system.zberac())
            .ok_or("Export robí program zberača a ten sa na tomto počítači nenašiel.")?;
        let c = na_cas(self.motor().teraz());
        let meno = format!("ORCHIDEA merania {}-{:02}-{:02}.{pripona}", c.0, c.1, c.2);
        let Some(mut ciel) = self.system.uloz_ako(&meno, druh, pripona) else { return Ok(Json::Null) };
        if ciel.extension().is_none() {
            ciel.set_extension(pripona);
        }
        system::export(&program, format, &ciel, &koren)?;
        self.system.ukaz(&ciel);
        Ok(format!("Uložené: {}", ciel.file_name().unwrap_or_default().to_string_lossy()).into())
    }

    fn otvor(&self, co: &str, c: Option<u32>) -> Vysledok {
        let koren = self.koren()?;
        match co {
            "merania" => self.system.ukaz(&koren),
            "obrazy" => self.system.ukaz(&priecinok_obrazov(&koren)),
            "meranie" | "zaznam" => {
                let m = {
                    let mut m = self.motor();
                    let o = m.o.as_mut().ok_or("Priečinok meraní nie je nastavený.")?;
                    let zar = o.zbierka.zoznam.iter().find(|z| Some(z.cislo) == c).cloned();
                    let zar = zar.ok_or("Táto krabička v zozname nie je.")?;
                    o.merania.krabicky(&o.koren, &zar).into_iter().rfind(|m| m.hotove.is_some())
                }
                .ok_or("Krabička zatiaľ nemá dokončené meranie.")?;
                match (co, &m.zaznam) {
                    ("zaznam", Some(z)) => self.system.poznamky(z),
                    _ => self.system.ukaz(&m.priecinok),
                }
            }
            _ => return Err("neznáme miesto".into()),
        }
        Ok(Json::Null)
    }

    /// Iný priečinok meraní: zberač sa ukončí a spustí s ním znova. Doterajší priečinok ostáva, ako je.
    fn zmen_priecinok(&self) -> Vysledok {
        let koren = self.koren()?;
        let Some(novy) = self.system.vyber_priecinok(&koren).filter(|p| *p != koren) else {
            return Ok(Json::Null);
        };
        let z = self.system.zberac();
        let program = system::program(&*z).ok_or("Program zberača sa na tomto počítači nenašiel.")?;
        if z.bezi() {
            if !z.rozumie() {
                return Err("Zberač je staršej verzie. Najprv ho aktualizuj, potom priečinok zmeň.".into());
            }
            if !z.ukonci_hned() {
                return Err("Zberač sa nepodarilo ukončiť, priečinok ostal bez zmeny.".into());
            }
        }
        system::spusti(&program, Some(&novy))?;
        Ok("Zberač sa spúšťa s novým priečinkom. Doterajší ostal bez zmeny.".into())
    }
}

/// Zápisník týždenného limitu, najnovšie hore: „30. 12. 9:10 · 41 %“.
fn limity(koren: &Path) -> Json {
    pole(prehlad::posledne_spotreby(koren, LIMITOV).iter().rev().filter_map(|r| {
        let t = z_casu(cas_z_textu(r.get(..16)?)?);
        let n: f64 = r.split_whitespace().rev().nth(1)?.parse().ok()?;
        Some(format!("{} {} · {} %", crate::slova::datum(t), hodiny(t), cislo(n, 0)).into())
    }))
}

fn velkost_priecinka(p: &Path) -> u64 {
    std::fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.metadata().ok()?, e.path())))
        .map(|(m, p)| if m.is_dir() { velkost_priecinka(&p) } else { m.len() })
        .sum()
}

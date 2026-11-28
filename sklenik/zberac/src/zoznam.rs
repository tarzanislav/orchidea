//! Zoznam zariadení (HERBÁR, R254) – stále číslo a názov každej krabičky podľa MAC adresy siete LAN.
//!
//! Súbor `_zariadenia.txt` v koreni priečinka MERANIA (riadok `číslo | MAC adresa | názov`). Pri prvom spustení
//! ho zberač vytvorí (od 28. 11. prázdny – adresy krabičiek do repozitára nepatria); nové zariadenie pridá
//! sám s ďalším číslom a názvom podľa modelu – názov potom môže vlastník v súbore prepísať (číta sa pri každej
//! správe, zberač netreba reštartovať).

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Súbor zoznamu v koreni priečinka MERANIA.
pub const SUBOR: &str = "_zariadenia.txt";

/// Základ nového zoznamu. Skutočné adresy krabičiek vlastníka sú **len** v `_zariadenia.txt` na jeho počítači
/// (pokyny projektu: podrobnosti prostredia nepatria do repozitára) – `sklenik/zariadenia.txt` má len hlavičku.
#[cfg(not(test))]
const ZAKLAD: &str = include_str!("../../zariadenia.txt");
/// Skúšobný základ s vymyslenými adresami (tvar ako skutočný zoznam: RPi 3 B+ MAC = b8:27:eb + koniec sériového čísla).
#[cfg(test)]
const ZAKLAD: &str = "1 | 00:1e:06:00:00:01 | ODROID C4\n2 | 46:00:00:00:00:02 | X96 Max Plus\n\
3 | b8:27:eb:00:00:03 | RPi 3 B+ kovový chladič | 00000000d7000003\n\
4 | b8:27:eb:00:00:04 | RPi 3 B+ plastová krabička | 0000000029000004\n\
5 | e4:5f:01:00:00:05 | RPi 400 | 1000000000000005\n6 | 2c:cf:67:00:00:06 | RPi 5 | 1661000000000006\n";

const HLAVICKA: &str = "# Zoznam zariadení (HERBÁR) – číslo | MAC adresa siete LAN | názov.\r\n\
# Nové zariadenie pridá zberač sám s ďalším číslom. Názov môžete prepísať (číslo a MAC nechajte).\r\n";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zariadenie {
    pub cislo: u32,
    /// Malé písmená, dvojbodky (`00:1e:06:00:00:01`).
    pub mac: String,
    pub nazov: String,
    /// R258: sériové číslo dosky (RPi), ak ho má – druhý spôsob, ako krabičku spoznať.
    pub seriove: Option<String>,
}

impl Zariadenie {
    /// Meno priečinka zariadenia: `01 ODROID C4 (00-1e-06-00-00-01)` (dvojbodku Windows v mene nedovolí).
    pub fn priecinok(&self) -> String {
        crate::sklad::bezpecne_meno(&format!(
            "{:02} {} ({})",
            self.cislo,
            self.nazov,
            self.mac.replace(':', "-")
        ))
    }
}

/// MAC adresa v ľubovoľnom zápise (`:`, `-`, `_` alebo bez oddeľovačov) → `aa:bb:cc:dd:ee:ff`; nuly a iné texty
/// (sériové číslo, meno) vrátia `None`.
pub fn mac(t: &str) -> Option<String> {
    let hex: String = t.trim().chars().filter(|c| !matches!(c, ':' | '-' | '_')).collect();
    if hex.len() != 12 || !hex.chars().all(|c| c.is_ascii_hexdigit()) || hex.chars().all(|c| c == '0') {
        return None;
    }
    let h = hex.to_ascii_lowercase();
    Some((0..6).map(|i| &h[i * 2..i * 2 + 2]).collect::<Vec<_>>().join(":"))
}

/// Riadky zoznamu (komentáre `#` a prázdne riadky sa preskočia, chybné tiež).
pub fn citaj(text: &str) -> Vec<Zariadenie> {
    text.lines()
        .filter_map(|r| {
            let r = r.trim();
            if r.is_empty() || r.starts_with('#') {
                return None;
            }
            let mut c = r.splitn(4, '|').map(str::trim);
            let cislo = c.next()?.parse().ok()?;
            let mac = mac(c.next()?)?;
            let nazov = c.next().unwrap_or("").to_string();
            let seriove = c.next().map(|x| x.to_ascii_lowercase()).filter(|x| !x.is_empty());
            Some(Zariadenie {
                cislo,
                mac,
                nazov: if nazov.is_empty() { format!("zariadenie {cislo}") } else { nazov },
                seriove,
            })
        })
        .collect()
}

fn riadok(z: &Zariadenie) -> String {
    match &z.seriove {
        Some(s) => format!("{} | {} | {} | {s}\r\n", z.cislo, z.mac, z.nazov),
        None => format!("{} | {} | {}\r\n", z.cislo, z.mac, z.nazov),
    }
}

/// R258: sériové číslo zo správy (pole `id`, keď nie je MAC adresou) – malé písmená.
pub fn seriove(t: &str) -> Option<String> {
    let t = t.trim();
    (t.len() >= 8 && t.chars().all(|c| c.is_ascii_hexdigit()) && mac(t).is_none())
        .then(|| t.to_ascii_lowercase())
}

#[derive(Debug)]
pub struct Zoznam {
    cesta: PathBuf,
    zapis: Mutex<()>,
}

impl Zoznam {
    /// Otvorí zoznam v priečinku MERANIA; chýbajúci vytvorí zo základu, známe zariadenia, ktoré v ňom chýbajú,
    /// doplní (číslo zo základu, ak je voľné, inak ďalšie).
    pub fn otvor(koren: &Path) -> io::Result<Zoznam> {
        let z = Zoznam { cesta: koren.join(SUBOR), zapis: Mutex::new(()) };
        let _g = z.zapis.lock();
        let mut text = fs::read_to_string(&z.cesta).unwrap_or_default();
        if text.trim().is_empty() {
            text = HLAVICKA.to_string();
        }
        let zaklad = citaj(ZAKLAD);
        // R258: riadkom bez sériového čísla ho doplní zo základu (názov a číslo nemení, ostatné riadky nechá)
        let mut zmena = false;
        let doplnene: Vec<String> = text
            .lines()
            .map(|r| {
                let jeden = citaj(r);
                let seriove_zakladu = jeden
                    .first()
                    .filter(|_| r.matches('|').count() == 2)
                    .and_then(|p| zaklad.iter().find(|b| b.mac == p.mac))
                    .and_then(|b| b.seriove.clone());
                match seriove_zakladu {
                    Some(s) => {
                        zmena = true;
                        format!("{} | {s}", r.trim_end())
                    }
                    None => r.trim_end_matches('\r').to_string(),
                }
            })
            .collect();
        if zmena {
            text = doplnene.join("\r\n") + "\r\n";
        }
        let mut polozky = citaj(&text);
        let mut doplnok = String::new();
        for zaklad in zaklad {
            if polozky.iter().any(|p| p.mac == zaklad.mac) {
                continue;
            }
            let cislo = if polozky.iter().any(|p| p.cislo == zaklad.cislo) {
                polozky.iter().map(|p| p.cislo).max().unwrap_or(0) + 1
            } else {
                zaklad.cislo
            };
            let nove = Zariadenie { cislo, ..zaklad };
            doplnok += &riadok(&nove);
            polozky.push(nove);
        }
        if zmena || !doplnok.is_empty() || !z.cesta.exists() {
            if !text.ends_with('\n') {
                text += "\r\n";
            }
            fs::write(&z.cesta, text + &doplnok)?;
        }
        drop(_g);
        Ok(z)
    }

    /// A11: zlúči zoznam z druhého zberača (server ↔ PC) – doplní zariadenia s neznámou MAC adresou (číslo
    /// ponechá, ak je voľné, inak ďalšie); existujúce riadky (aj názvy, ktoré prepísal vlastník) nemení. Vráti počet
    /// doplnených.
    pub fn zluc(&self, text: &str) -> io::Result<usize> {
        let _g = self.zapis.lock();
        let mut polozky = self.polozky();
        let mut doplnok = String::new();
        for z in citaj(text) {
            if polozky.iter().any(|p| p.mac == z.mac) {
                continue;
            }
            let cislo = if polozky.iter().any(|p| p.cislo == z.cislo) {
                polozky.iter().map(|p| p.cislo).max().unwrap_or(0) + 1
            } else {
                z.cislo
            };
            let nove = Zariadenie { cislo, ..z };
            doplnok += &riadok(&nove);
            polozky.push(nove);
        }
        if !doplnok.is_empty() {
            let mut text = fs::read_to_string(&self.cesta).unwrap_or_default();
            if text.trim().is_empty() {
                text = HLAVICKA.to_string();
            }
            if !text.ends_with('\n') {
                text += "\r\n";
            }
            fs::write(&self.cesta, text + &doplnok)?;
        }
        Ok(doplnok.lines().count())
    }

    /// A11 (len server): prevezme zoznam zo záložného zberača na PC – **čísla a názvy z PC platia** (vlastník ich
    /// upravuje na PC). Zariadenie, ktoré server pridal sám skôr, než dostal zoznam z PC, dostane číslo a názov z PC;
    /// zariadenie, ktoré PC nepozná, ostane (pri zhodnom čísle dostane ďalšie voľné). Vráti počet zmenených riadkov.
    /// (28. 11. 2026: server s novou kartou očísloval krabičky sám – X96 ako 01 namiesto 02.)
    pub fn prevezmi(&self, text: &str) -> io::Result<usize> {
        let _g = self.zapis.lock();
        let pc = citaj(text);
        if pc.is_empty() {
            return Ok(0);
        }
        let stare = self.polozky();
        let mut nove = pc.clone();
        let mut zmien = pc.iter().filter(|p| !stare.contains(p)).count();
        for z in &stare {
            if nove.iter().any(|p| p.mac == z.mac) {
                continue;
            }
            let cislo = if nove.iter().any(|p| p.cislo == z.cislo) {
                zmien += 1;
                nove.iter().map(|p| p.cislo).max().unwrap_or(0) + 1
            } else {
                z.cislo
            };
            nove.push(Zariadenie { cislo, ..z.clone() });
        }
        if zmien > 0 {
            nove.sort_by_key(|z| z.cislo);
            fs::write(&self.cesta, nove.iter().fold(HLAVICKA.to_string(), |t, z| t + &riadok(z)))?;
        }
        Ok(zmien)
    }

    pub fn polozky(&self) -> Vec<Zariadenie> {
        citaj(&fs::read_to_string(&self.cesta).unwrap_or_default())
    }

    /// Zariadenie s touto MAC adresou; neznáme pridá s ďalším číslom a názvom `model`. Vráti (zariadenie, nové?).
    pub fn najdi_alebo_pridaj(&self, mac: &str, model: &str) -> io::Result<(Zariadenie, bool)> {
        let _g = self.zapis.lock();
        let polozky = self.polozky();
        if let Some(z) = polozky.iter().find(|z| z.mac == mac) {
            return Ok((z.clone(), false));
        }
        let nove = Zariadenie {
            cislo: polozky.iter().map(|p| p.cislo).max().unwrap_or(0) + 1,
            mac: mac.to_string(),
            nazov: if model.trim().is_empty() { "zariadenie".into() } else { model.trim().to_string() },
            seriove: None,
        };
        let mut f = fs::OpenOptions::new().create(true).append(true).open(&self.cesta)?;
        if fs::metadata(&self.cesta).map(|m| m.len()).unwrap_or(0) == 0 {
            f.write_all(HLAVICKA.as_bytes())?;
        }
        f.write_all(riadok(&nove).as_bytes())?;
        Ok((nove, true))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn server_prevezme_cisla_z_pc() {
        // vo WebAssembly (WASI) v pracovnom priečinku – temp_dir tam nie je
        let zaklad = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = zaklad.join(format!("orchidea-zoznam-prevezmi-{n}"));
        fs::create_dir_all(&d).unwrap();
        // server s novou kartou: X96 prišla prvá (01), potom server sám (02)
        fs::write(
            d.join(SUBOR),
            format!(
                "{HLAVICKA}1 | 46:00:00:00:00:02 | Amediatech X96\r\n2 | b8:27:eb:00:00:07 | RPi server\r\n"
            ),
        )
        .unwrap();
        let z = Zoznam { cesta: d.join(SUBOR), zapis: Mutex::new(()) };
        let pc = "1 | 00:1e:06:00:00:01 | ODROID C4\n2 | 46:00:00:00:00:02 | X96 Max Plus\n";
        assert!(z.prevezmi(pc).unwrap() > 0);
        let p = z.polozky();
        assert_eq!(
            p.iter().find(|x| x.mac == "46:00:00:00:00:02").map(|x| (x.cislo, x.nazov.as_str())),
            Some((2, "X96 Max Plus"))
        );
        assert_eq!(
            p.iter().find(|x| x.mac == "b8:27:eb:00:00:07").map(|x| x.cislo),
            Some(3),
            "server dostal voľné číslo"
        );
        assert_eq!(z.prevezmi(pc).unwrap(), 0, "druhýkrát nič");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn mac_v_roznych_zapisoch() {
        assert_eq!(mac("00:1E:06:00:00:01").as_deref(), Some("00:1e:06:00:00:01"));
        assert_eq!(mac("00_1e_06_00_00_01").as_deref(), Some("00:1e:06:00:00:01"));
        assert_eq!(mac("00-1e-06-00-00-01").as_deref(), Some("00:1e:06:00:00:01"));
        assert_eq!(mac("00:00:00:00:00:00"), None);
        assert_eq!(mac("odroid-tv"), None);
        assert_eq!(mac("100000001234abcd"), None, "sériové číslo RPi nie je MAC");
    }

    #[test]
    fn zaklad_vlastnika() {
        let z = citaj(ZAKLAD);
        assert_eq!(z.len(), 6);
        assert_eq!(
            z[0],
            Zariadenie {
                cislo: 1,
                mac: "00:1e:06:00:00:01".into(),
                nazov: "ODROID C4".into(),
                seriove: None
            }
        );
        assert_eq!(z[0].priecinok(), "01 ODROID C4 (00-1e-06-00-00-01)");
        assert_eq!(z[2].nazov, "RPi 3 B+ kovový chladič");
        // R258: RPi 3 B+ – MAC je b8:27:eb + posledných 6 číslic sériového čísla
        for i in [2, 3] {
            let s = z[i].seriove.as_deref().unwrap();
            assert_eq!(z[i].mac.replace(':', "")[6..], s[s.len() - 6..], "č. {}", z[i].cislo);
        }
        assert_eq!(z[5].seriove.as_deref(), Some("1661000000000006"));
        assert_eq!(seriove("00000000D7000003").as_deref(), Some("00000000d7000003"));
        assert_eq!(seriove("00:1e:06:00:00:01"), None);
        assert_eq!(seriove("odroid-tv"), None);
        let mut macy: Vec<&str> = z.iter().map(|x| x.mac.as_str()).collect();
        macy.sort();
        macy.dedup();
        assert_eq!(macy.len(), 6, "MAC adresy sa neopakujú");
    }
}

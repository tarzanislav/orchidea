//! **Účty na sťahovanie** (H476) – zoznam 0 … N ďalších účtov Xtream Codes **len na sťahovanie**. Účet IPTV
//! dovolí väčšinou len jedno spojenie naraz – sťahovanie iným účtom neruší pozeranie prvým (na krabičke alebo inde).
//!
//! - **prázdny zoznam** = sťahuje sa účtom na pozeranie (prvý účet aplikácie, [`crate::ucet`]),
//! - inak sa položka sťahuje **prvým účtom zo zoznamu, na ktorom sa nájde** (rad – [`crate::rad`], prevod položky –
//!   [`crate::prevod`]); pri viacerých účtoch smie bežať súbežne najviac toľko sťahovaní, koľko je účtov (každé iným
//!   účtom, strop v nastaveniach),
//! - **súbory:** každý účet zvlášť zašifrovaný cez DPAPI v `ucty-stahovanie\<číslo>.bin` (rovnako ako prvý účet);
//!   poradie, mená, ktoré si vlastník zvolí („Účet B“), a výsledok posledného overenia („aktívny do …“) sú
//!   v textovom súbore `ucty-stahovanie.txt` – **bez servera, mena a hesla**. Mimo Windows sa heslo nikdy neukladá
//!   (skúšky dajú vlastné úložisko v pamäti).

use crate::pamat::{riadok_textom, riadok_z_textu};
use crate::ucet::Ucet;
use std::io;
use std::path::{Path, PathBuf};

/// Priečinok zašifrovaných účtov v priečinku aplikácie.
pub const PRIECINOK: &str = "ucty-stahovanie";
/// Textový súbor s poradím a menami (bez prihlasovacích údajov).
pub const SUBOR_ZOZNAMU: &str = "ucty-stahovanie.txt";
/// Najviac účtov na sťahovanie.
pub const NAJVIAC_UCTOV: usize = 9;
/// Najvyšší strop súbežných sťahovaní.
pub const NAJVIAC_SUBEZNE: u32 = 5;

/// Výsledok posledného overenia účtu (`player_api.php`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StavOverenia {
    Neovereny,
    /// účet platí (do kedy – sekundy od 1970, ak to služba uvádza)
    Aktivny(Option<i64>),
    /// text chyby bez adresy a hesla
    Chyba(String),
}

impl StavOverenia {
    fn do_textu(&self) -> String {
        match self {
            StavOverenia::Neovereny => "-".into(),
            StavOverenia::Aktivny(d) => format!("aktivny:{}", d.map_or("-".to_string(), |d| d.to_string())),
            StavOverenia::Chyba(e) => format!("chyba:{e}"),
        }
    }

    fn z_textu(t: &str) -> StavOverenia {
        match t.split_once(':') {
            Some(("aktivny", d)) => StavOverenia::Aktivny(d.parse().ok()),
            Some(("chyba", e)) => StavOverenia::Chyba(e.to_string()),
            _ => StavOverenia::Neovereny,
        }
    }
}

/// Jeden účet na sťahovanie.
#[derive(Debug, Clone)]
pub struct UcetStahovania {
    /// stále číslo (meno súboru `<id>.bin`; nepoužije sa znova)
    pub id: u32,
    /// meno od vlastníka („Účet B“) – nikdy meno poskytovateľa ani server
    pub meno: String,
    pub ucet: Ucet,
    pub stav: StavOverenia,
}

/// Úložisko zašifrovaných účtov (Windows: DPAPI; skúšky: v pamäti).
#[derive(Clone, Copy)]
pub struct UloziskoUctov {
    pub uloz: fn(&Path, &Ucet) -> io::Result<()>,
    pub nacitaj: fn(&Path) -> io::Result<Option<Ucet>>,
    pub zmaz: fn(&Path) -> io::Result<()>,
}

impl std::fmt::Debug for UloziskoUctov {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "UloziskoUctov")
    }
}

fn uloz_dpapi(c: &Path, u: &Ucet) -> io::Result<()> {
    u.uloz(c)
}

fn nacitaj_dpapi(c: &Path) -> io::Result<Option<Ucet>> {
    Ucet::nacitaj(c)
}

fn zmaz_subor(c: &Path) -> io::Result<()> {
    match std::fs::remove_file(c) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Úložisko Windows (DPAPI ako prvý účet; mimo Windows sa heslo neuloží – chyba `Unsupported`).
pub const DPAPI: UloziskoUctov = UloziskoUctov { uloz: uloz_dpapi, nacitaj: nacitaj_dpapi, zmaz: zmaz_subor };

/// Cesta k zašifrovanému súboru účtu.
pub fn subor_uctu(priecinok_aplikacie: &Path, id: u32) -> PathBuf {
    priecinok_aplikacie.join(PRIECINOK).join(format!("{id}.bin"))
}

/// Zoznam účtov na sťahovanie v poradí.
#[derive(Debug, Clone, Default)]
pub struct UctyStahovania {
    pub ucty: Vec<UcetStahovania>,
    /// číslo pre ďalší účet (čísla sa nepoužijú znova – rozpracované sťahovanie si pamätá číslo účtu)
    pub dalsie_id: u32,
}

impl UctyStahovania {
    /// Načíta zoznam: poradie a mená z textu, účty z úložiska. Vráti aj počet účtov, ktoré sa nedali načítať
    /// (chýba súbor alebo ho DPAPI nevie rozšifrovať – iný používateľ alebo počítač).
    pub fn nacitaj(priecinok_aplikacie: &Path, ul: &UloziskoUctov) -> (UctyStahovania, usize) {
        let mut u = UctyStahovania { ucty: Vec::new(), dalsie_id: 1 };
        let mut chybnych = 0;
        let Ok(t) = std::fs::read_to_string(priecinok_aplikacie.join(SUBOR_ZOZNAMU)) else { return (u, 0) };
        for r in t.lines().filter(|r| !r.starts_with('#')) {
            let p = riadok_z_textu(r);
            match p.first().map(String::as_str) {
                Some("dalsie") => {
                    if let Some(n) = p.get(1).and_then(|n| n.parse::<u32>().ok()) {
                        u.dalsie_id = u.dalsie_id.max(n);
                    }
                }
                Some("ucet") => {
                    let Some(id) = p.get(1).and_then(|n| n.parse::<u32>().ok()).filter(|&n| n > 0) else {
                        continue;
                    };
                    u.dalsie_id = u.dalsie_id.max(id + 1);
                    match (ul.nacitaj)(&subor_uctu(priecinok_aplikacie, id)) {
                        Ok(Some(ucet)) if u.ucty.len() < NAJVIAC_UCTOV => u.ucty.push(UcetStahovania {
                            id,
                            meno: p
                                .get(2)
                                .cloned()
                                .filter(|m| !m.trim().is_empty())
                                .unwrap_or_else(|| format!("Účet {id}")),
                            ucet,
                            stav: StavOverenia::z_textu(p.get(3).map_or("", String::as_str)),
                        }),
                        _ => chybnych += 1,
                    }
                }
                _ => {}
            }
        }
        (u, chybnych)
    }

    /// Text zoznamu (bez servera, mena a hesla).
    pub fn text(&self) -> String {
        let mut t = String::from(
            "# ORCHIDEA: účty na sťahovanie – poradie a mená (prihlasovacie údaje sú zašifrované v ucty-stahovanie)\n",
        );
        t.push_str(&riadok_textom(&["dalsie".into(), self.dalsie_id.to_string()]));
        t.push('\n');
        for u in &self.ucty {
            t.push_str(&riadok_textom(&["ucet".into(), u.id.to_string(), u.meno.clone(), u.stav.do_textu()]));
            t.push('\n');
        }
        t
    }

    /// Uloží textový zoznam (dočasný súbor a premenovanie).
    pub fn uloz(&self, priecinok_aplikacie: &Path) -> io::Result<()> {
        std::fs::create_dir_all(priecinok_aplikacie)?;
        let c = priecinok_aplikacie.join(SUBOR_ZOZNAMU);
        let d = c.with_extension("txt.novy");
        std::fs::write(&d, self.text())?;
        std::fs::rename(&d, &c)
    }

    /// Meno pre nový účet: „Účet A“, „Účet B“, … (prvé voľné).
    pub fn dalsie_meno(&self) -> String {
        ('A'..='Z')
            .map(|c| format!("Účet {c}"))
            .find(|m| !self.ucty.iter().any(|u| &u.meno == m))
            .unwrap_or_else(|| format!("Účet {}", self.dalsie_id))
    }

    /// Je už v zozname rovnaký účet (rovnaký server a meno), okrem indexu `okrem`?
    pub fn obsahuje(&self, odtlacok: u64, okrem: Option<usize>) -> bool {
        self.ucty.iter().enumerate().any(|(i, u)| Some(i) != okrem && u.ucet.odtlacok() == odtlacok)
    }

    /// Pridá overený účet na koniec (`kam = None`) alebo nahradí údaje účtu `kam` (číslo a meno ostanú).
    /// Najprv uloží zašifrovaný súbor, potom zoznam. Vráti index účtu.
    pub fn uloz_ucet(
        &mut self,
        priecinok_aplikacie: &Path,
        ul: &UloziskoUctov,
        kam: Option<usize>,
        ucet: Ucet,
        stav: StavOverenia,
    ) -> io::Result<usize> {
        let i = match kam.filter(|&i| i < self.ucty.len()) {
            Some(i) => {
                (ul.uloz)(&subor_uctu(priecinok_aplikacie, self.ucty[i].id), &ucet)?;
                self.ucty[i].ucet = ucet;
                self.ucty[i].stav = stav;
                i
            }
            None => {
                if self.ucty.len() >= NAJVIAC_UCTOV {
                    return Err(io::Error::other(format!("najviac {NAJVIAC_UCTOV} účtov na sťahovanie")));
                }
                let id = self.dalsie_id.max(1);
                (ul.uloz)(&subor_uctu(priecinok_aplikacie, id), &ucet)?;
                self.dalsie_id = id + 1;
                let meno = self.dalsie_meno();
                self.ucty.push(UcetStahovania { id, meno, ucet, stav });
                self.ucty.len() - 1
            }
        };
        self.uloz(priecinok_aplikacie)?;
        Ok(i)
    }

    /// Odstráni účet (zašifrovaný súbor aj riadok zoznamu).
    pub fn odstran(&mut self, priecinok_aplikacie: &Path, ul: &UloziskoUctov, i: usize) -> io::Result<()> {
        if i >= self.ucty.len() {
            return Ok(());
        }
        let u = self.ucty.remove(i);
        let r = (ul.zmaz)(&subor_uctu(priecinok_aplikacie, u.id));
        self.uloz(priecinok_aplikacie)?;
        r
    }

    /// Posunie účet vyššie (`hore`) alebo nižšie v poradí; vráti nový index.
    pub fn posun(&mut self, i: usize, hore: bool) -> usize {
        let j = match (hore, i) {
            (true, 0) => return 0,
            (true, i) => i - 1,
            (false, i) if i + 1 >= self.ucty.len() => return i,
            (false, i) => i + 1,
        };
        self.ucty.swap(i, j);
        j
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::sync::Mutex;

    static PAMAT: Mutex<Vec<(PathBuf, Ucet)>> = Mutex::new(Vec::new());

    fn uloz(c: &Path, u: &Ucet) -> io::Result<()> {
        let mut p = PAMAT.lock().unwrap();
        p.retain(|x| x.0 != c);
        p.push((c.to_path_buf(), u.clone()));
        Ok(())
    }
    fn nacitaj(c: &Path) -> io::Result<Option<Ucet>> {
        Ok(PAMAT.lock().unwrap().iter().find(|x| x.0 == c).map(|x| x.1.clone()))
    }
    fn zmaz(c: &Path) -> io::Result<()> {
        PAMAT.lock().unwrap().retain(|x| x.0 != c);
        Ok(())
    }

    #[test]
    fn zoznam_tam_a_spat_bez_hesla() {
        let ul = UloziskoUctov { uloz, nacitaj, zmaz };
        let d = std::env::temp_dir().join(format!("orchidea-ucty-stah-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut z = UctyStahovania::default();
        let a = Ucet::novy("127.0.0.1:1", "javor", "TajneHeslo9").unwrap();
        let b = Ucet::novy("127.0.0.1:2", "lipka", "IneHeslo7").unwrap();
        z.uloz_ucet(&d, &ul, None, a.clone(), StavOverenia::Aktivny(Some(1_830_211_200))).unwrap();
        z.uloz_ucet(&d, &ul, None, b.clone(), StavOverenia::Chyba("server neodpovedá".into())).unwrap();
        assert_eq!(z.ucty[0].meno, "Účet A");
        assert_eq!(z.ucty[1].meno, "Účet B");
        assert!(z.obsahuje(a.odtlacok(), None) && !z.obsahuje(a.odtlacok(), Some(0)));
        assert_eq!(z.posun(1, true), 0);
        z.uloz(&d).unwrap();
        let t = std::fs::read_to_string(d.join(SUBOR_ZOZNAMU)).unwrap();
        for tajne in ["TajneHeslo9", "IneHeslo7", "javor", "lipka", "127.0.0.1"] {
            assert!(!t.contains(tajne), "{tajne} v zozname");
        }
        let (n, chybnych) = UctyStahovania::nacitaj(&d, &ul);
        assert_eq!(chybnych, 0);
        assert_eq!(n.ucty.iter().map(|u| u.meno.as_str()).collect::<Vec<_>>(), ["Účet B", "Účet A"]);
        assert_eq!(n.ucty[1].stav, StavOverenia::Aktivny(Some(1_830_211_200)));
        assert_eq!(n.ucty[0].ucet, b);
        let mut n = n;
        n.odstran(&d, &ul, 0).unwrap();
        // číslo odstráneného sa nepoužije znova
        let c = Ucet::novy("127.0.0.1:3", "brest", "x").unwrap();
        let i = n.uloz_ucet(&d, &ul, None, c, StavOverenia::Neovereny).unwrap();
        assert_eq!(n.ucty[i].id, 3);
        assert_eq!(n.ucty[i].meno, "Účet B");
        let (n2, _) = UctyStahovania::nacitaj(&d, &ul);
        assert_eq!(n2.ucty.len(), 2);
        assert_eq!(n2.dalsie_id, 4);
        let _ = std::fs::remove_dir_all(&d);
    }
}

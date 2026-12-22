//! Kam aplikácia ukladá: **úložisko** (malé súbory v priečinku aplikácie – vo Windows `%APPDATA%\Orchidea`) a
//! **trezor** hostiteľa, ktorý zašifruje tajomstvá (vo Windows DPAPI pre účet používateľa, `orchidea-windows`).
//!
//! | súbor | obsah | šifrovanie |
//! |---|---|---|
//! | `aplikacia.txt` | jazyk, názvy v menu | nie (nič tajné) |
//! | `s3-adresa.bin` | adresa servera médií | trezor |
//! | `s3-tokeny.bin` | tokeny zariadenia S3 (JSON ako odpoveď servera) | trezor |
//! | `iptv-zdroje.bin` | zdroje IPTV (server, meno, heslo – zápis `lyra_iptv::ZoznamZdrojov`) | trezor |
//!
//! Zápis je **atomický** ([`UloziskoPriecinka`]: nový súbor vedľa, `fsync`, premenovanie) – obnovovací token S3 sa
//! mení pri každom použití a polovičný zápis by odhlásil zariadenie. Adresa, mená, heslá ani tokeny nikdy nejdú do
//! záznamu (`Debug` ich nevypíše).

use lyra_s3::typy::{Tokeny, rozober_json, tokeny_json, tokeny_z_json};
use lyra_s3::{UlozenieTokenov, ZamokTokenov};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Súbor nastavení (bez tajomstiev).
pub const SUBOR_NASTAVENI: &str = "aplikacia.txt";
/// Adresa servera médií (v trezore).
pub const SUBOR_ADRESY_S3: &str = "s3-adresa.bin";
/// Tokeny zariadenia S3 (v trezore).
pub const SUBOR_TOKENOV_S3: &str = "s3-tokeny.bin";
/// Zdroje IPTV s heslami (v trezore).
pub const SUBOR_ZDROJOV_IPTV: &str = "iptv-zdroje.bin";

/// Malé súbory aplikácie podľa mena.
pub trait Ulozisko: Send + Sync {
    /// Obsah súboru; `None` = neexistuje.
    fn citaj(&self, meno: &str) -> io::Result<Option<Vec<u8>>>;
    /// Zapíše súbor **atomicky a trvalo** (po `Ok` prežije pád programu aj výpadok prúdu, nikdy nie polovica).
    fn zapis(&self, meno: &str, data: &[u8]) -> io::Result<()>;
    /// Zmaže súbor; neexistujúci nie je chyba.
    fn zmaz(&self, meno: &str) -> io::Result<()>;
}

/// Šifrovanie tajomstiev hostiteľom (Windows: DPAPI – kľúč patrí účtu používateľa, iný účet ani počítač súbor
/// neprečíta).
pub trait Trezor: Send + Sync {
    fn zamkni(&self, data: &[u8]) -> io::Result<Vec<u8>>;
    fn odomkni(&self, data: &[u8]) -> io::Result<Vec<u8>>;
}

/// **Bez šifrovania** – len pre skúšky a systémy, kde hostiteľ trezor ešte nemá (aplikácia vo Windows ho vždy má).
#[derive(Debug, Clone, Copy, Default)]
pub struct BezTrezora;

impl Trezor for BezTrezora {
    fn zamkni(&self, data: &[u8]) -> io::Result<Vec<u8>> {
        Ok(data.to_vec())
    }
    fn odomkni(&self, data: &[u8]) -> io::Result<Vec<u8>> {
        Ok(data.to_vec())
    }
}

/// Súbory v priečinku: zápis do nového súboru vedľa (`meno.novy`), `fsync`, premenovanie na pôvodné meno (Windows:
/// `MoveFileExW` s nahradením – `std::fs::rename`; POSIX `rename`). Priečinok sa vytvorí pri prvom zápise.
#[derive(Debug, Clone)]
pub struct UloziskoPriecinka {
    priecinok: PathBuf,
}

impl UloziskoPriecinka {
    pub fn novy(priecinok: impl Into<PathBuf>) -> UloziskoPriecinka {
        UloziskoPriecinka { priecinok: priecinok.into() }
    }

    pub fn priecinok(&self) -> &Path {
        &self.priecinok
    }

    fn cesta(&self, meno: &str) -> io::Result<PathBuf> {
        // len jednoduché meno súboru – nič mimo priečinka aplikácie
        if meno.is_empty() || meno.contains(['/', '\\', ':']) || meno.starts_with('.') {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "neplatné meno súboru"));
        }
        Ok(self.priecinok.join(meno))
    }
}

impl Ulozisko for UloziskoPriecinka {
    fn citaj(&self, meno: &str) -> io::Result<Option<Vec<u8>>> {
        match std::fs::read(self.cesta(meno)?) {
            Ok(d) => Ok(Some(d)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn zapis(&self, meno: &str, data: &[u8]) -> io::Result<()> {
        use std::io::Write;
        let ciel = self.cesta(meno)?;
        std::fs::create_dir_all(&self.priecinok)?;
        let novy = self.priecinok.join(format!("{meno}.novy"));
        {
            let mut f = std::fs::File::create(&novy)?;
            f.write_all(data)?;
            f.sync_all()?;
        }
        std::fs::rename(&novy, &ciel)?;
        // POSIX: zmena mena prežije výpadok až po fsync priečinka (Windows priečinok takto otvoriť nevie – netreba)
        #[cfg(unix)]
        if let Ok(p) = std::fs::File::open(&self.priecinok) {
            let _ = p.sync_all();
        }
        Ok(())
    }

    fn zmaz(&self, meno: &str) -> io::Result<()> {
        match std::fs::remove_file(self.cesta(meno)?) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// Úložisko v pamäti (skúšky).
#[derive(Debug, Default)]
pub struct UloziskoPamate {
    subory: Mutex<BTreeMap<String, Vec<u8>>>,
}

impl UloziskoPamate {
    /// Mená uložených súborov (skúšky).
    pub fn mena(&self) -> Vec<String> {
        self.subory.lock().unwrap_or_else(|e| e.into_inner()).keys().cloned().collect()
    }
}

impl Ulozisko for UloziskoPamate {
    fn citaj(&self, meno: &str) -> io::Result<Option<Vec<u8>>> {
        Ok(self.subory.lock().unwrap_or_else(|e| e.into_inner()).get(meno).cloned())
    }
    fn zapis(&self, meno: &str, data: &[u8]) -> io::Result<()> {
        self.subory.lock().unwrap_or_else(|e| e.into_inner()).insert(meno.to_string(), data.to_vec());
        Ok(())
    }
    fn zmaz(&self, meno: &str) -> io::Result<()> {
        self.subory.lock().unwrap_or_else(|e| e.into_inner()).remove(meno);
        Ok(())
    }
}

/// Úložisko a trezor spolu – tajomstvo sa číta a píše len cez trezor.
#[derive(Clone)]
pub struct Tajomstva {
    pub ulozisko: Arc<dyn Ulozisko>,
    pub trezor: Arc<dyn Trezor>,
}

impl std::fmt::Debug for Tajomstva {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Tajomstva(…)")
    }
}

impl Tajomstva {
    pub fn nove(ulozisko: Arc<dyn Ulozisko>, trezor: Arc<dyn Trezor>) -> Tajomstva {
        Tajomstva { ulozisko, trezor }
    }

    /// Odomknuté tajomstvo `meno`; `None` = nie je.
    pub fn citaj(&self, meno: &str) -> io::Result<Option<Vec<u8>>> {
        match self.ulozisko.citaj(meno)? {
            Some(z) => self.trezor.odomkni(&z).map(Some),
            None => Ok(None),
        }
    }

    /// Zamkne a uloží tajomstvo `meno`.
    pub fn zapis(&self, meno: &str, data: &[u8]) -> io::Result<()> {
        let z = self.trezor.zamkni(data)?;
        self.ulozisko.zapis(meno, &z)
    }

    pub fn zmaz(&self, meno: &str) -> io::Result<()> {
        self.ulozisko.zmaz(meno)
    }

    /// Tajomstvo ako text UTF-8 (neplatné UTF-8 = chyba).
    pub fn citaj_text(&self, meno: &str) -> io::Result<Option<String>> {
        self.citaj(meno)?
            .map(|b| {
                String::from_utf8(b).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "nie je UTF-8"))
            })
            .transpose()
    }
}

/// Tokeny zariadenia S3 v trezore (súbor [`SUBOR_TOKENOV_S3`]). Aplikácia má jedného klienta S3 (vlákno S3
/// pracovníka) – zámok úložiska netreba ([`UlozenieTokenov::zamkni`] predvolene bez zámku).
#[derive(Debug, Clone)]
pub struct TokenyVTrezore {
    tajomstva: Tajomstva,
}

impl TokenyVTrezore {
    pub fn nove(tajomstva: Tajomstva) -> TokenyVTrezore {
        TokenyVTrezore { tajomstva }
    }
}

impl UlozenieTokenov for TokenyVTrezore {
    fn nacitaj(&mut self) -> io::Result<Option<Tokeny>> {
        let Some(b) = self.tajomstva.citaj(SUBOR_TOKENOV_S3)? else { return Ok(None) };
        let j = rozober_json(&b).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
        tokeny_z_json(&j)
            .map(Some)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "súbor tokenov bez tokenov"))
    }

    fn uloz(&mut self, t: &Tokeny) -> io::Result<()> {
        self.tajomstva.zapis(SUBOR_TOKENOV_S3, tokeny_json(t).zapis().as_bytes())
    }

    fn zmaz(&mut self) -> io::Result<()> {
        self.tajomstva.zmaz(SUBOR_TOKENOV_S3)
    }

    fn zamkni(&mut self) -> io::Result<ZamokTokenov> {
        Ok(ZamokTokenov::ziadny())
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Skúšobný trezor: obráti bajty a pridá značku – zapísané sa nesmie dať prečítať ako pôvodný text.
    struct Obracac;
    impl Trezor for Obracac {
        fn zamkni(&self, d: &[u8]) -> io::Result<Vec<u8>> {
            Ok(b"Z1".iter().copied().chain(d.iter().rev().copied()).collect())
        }
        fn odomkni(&self, d: &[u8]) -> io::Result<Vec<u8>> {
            d.strip_prefix(b"Z1")
                .map(|d| d.iter().rev().copied().collect())
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "nie je zamknuté"))
        }
    }

    #[test]
    fn tokeny_cez_trezor_a_priecinok() {
        let dir = std::env::temp_dir().join(format!("orchidea-aplikacia-ulozisko-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let u: Arc<dyn Ulozisko> = Arc::new(UloziskoPriecinka::novy(&dir));
        let mut t = TokenyVTrezore::nove(Tajomstva::nove(u.clone(), Arc::new(Obracac)));
        assert!(t.nacitaj().unwrap().is_none());
        let tok = Tokeny {
            pristupovy: "pristup-123".into(),
            obnovovaci: "obnova-456".into(),
            plati_s: Some(900),
            zariadenie: Some("z1".into()),
            druh: Some("Bearer".into()),
            obnova_odoslana: false,
            generacia: 3,
        };
        t.uloz(&tok).unwrap();
        let surove = std::fs::read(dir.join(SUBOR_TOKENOV_S3)).unwrap();
        assert!(!String::from_utf8_lossy(&surove).contains("pristup-123"), "token v súbore nezašifrovaný");
        assert!(!dir.join(format!("{SUBOR_TOKENOV_S3}.novy")).exists(), "dočasný súbor ostal");
        assert_eq!(t.nacitaj().unwrap(), Some(tok));
        t.zmaz().unwrap();
        assert!(t.nacitaj().unwrap().is_none());
        t.zmaz().unwrap();
        assert!(u.zapis("../von", b"x").is_err() && u.zapis("a\\b", b"x").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

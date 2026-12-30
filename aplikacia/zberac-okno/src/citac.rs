//! Prírastkové čítanie denníkov: súbor má milióny znakov a stále len pribúda, preto sa po prvom otvorení číta len jeho
//! nový koniec. Nič sa nezapisuje ani nemaže.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Najviac z konca súboru pri prvom čítaní (denník sa odkladá pri 4 MB).
const NAJVIAC_PRVY_RAZ: u64 = 8 << 20;

/// Súbor, do ktorého sa len pripisuje.
#[derive(Debug)]
pub struct Pripis {
    cesta: PathBuf,
    precitane: u64,
    znamka: Option<(u64, SystemTime)>,
}

/// Veľkosť a čas zmeny; `None`, keď súbor nie je.
pub fn znamka(p: &Path) -> Option<(u64, SystemTime)> {
    let m = fs::metadata(p).ok()?;
    Some((m.len(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH)))
}

impl Pripis {
    pub fn novy(cesta: PathBuf) -> Pripis {
        Pripis { cesta, precitane: 0, znamka: None }
    }

    /// Celé riadky, ktoré od posledného čítania pribudli. Kratší súbor je nový (starý zberač odložil), číta sa od
    /// začiatku; rozpísaný posledný riadok počká na ďalšie čítanie.
    pub fn nove(&mut self) -> String {
        let z = znamka(&self.cesta);
        if z == self.znamka {
            return String::new();
        }
        self.znamka = z;
        let dlzka = z.map_or(0, |z| z.0);
        if dlzka < self.precitane {
            self.precitane = 0;
        }
        let prvy = self.precitane == 0 && dlzka > NAJVIAC_PRVY_RAZ;
        if prvy {
            self.precitane = dlzka - NAJVIAC_PRVY_RAZ;
        }
        let Ok(d) = self.od(self.precitane) else { return String::new() };
        let zaciatok = if prvy { d.iter().position(|&b| b == b'\n').map_or(d.len(), |i| i + 1) } else { 0 };
        let koniec = d.iter().rposition(|&b| b == b'\n').map_or(zaciatok, |i| i + 1).max(zaciatok);
        self.precitane += koniec as u64;
        String::from_utf8_lossy(&d[zaciatok..koniec]).into_owned()
    }

    fn od(&self, od: u64) -> std::io::Result<Vec<u8>> {
        let mut f = fs::File::open(&self.cesta)?;
        f.seek(SeekFrom::Start(od))?;
        let mut d = Vec::new();
        f.take(NAJVIAC_PRVY_RAZ * 2).read_to_end(&mut d)?;
        Ok(d)
    }
}

/// Posledný odložený denník (`<predpona>…`, podľa času zmeny) – po odložení je v novom denníku len pár riadkov a okno
/// by o vypnutých krabičkách nevedelo nič.
pub fn odlozeny(koren: &Path, predpona: &str, okrem: &str) -> Option<PathBuf> {
    fs::read_dir(koren)
        .ok()?
        .flatten()
        .filter(|e| {
            let m = e.file_name().to_string_lossy().into_owned();
            m != okrem && m.starts_with(predpona) && !m.ends_with(".z-pc")
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .max()
        .map(|x| x.1)
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::io::Write;

    #[test]
    fn cita_len_nove_cele_riadky() {
        let d = std::env::temp_dir().join(format!("orchidea-pripis-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let p = d.join("_dennik.txt");
        let mut c = Pripis::novy(p.clone());
        assert_eq!(c.nove(), "", "súbor ešte nie je");
        fs::write(&p, "prvý\r\ndruhý\r\ntre").unwrap();
        assert_eq!(c.nove(), "prvý\r\ndruhý\r\n");
        assert_eq!(c.nove(), "");
        let mut f = fs::OpenOptions::new().append(true).open(&p).unwrap();
        f.write_all("tí\nštvrtý\n".as_bytes()).unwrap();
        drop(f);
        assert_eq!(c.nove(), "tretí\nštvrtý\n");
        // zberač denník odložil a začal nový
        fs::rename(&p, d.join("_dennik-2026.txt")).unwrap();
        fs::write(&p, "nový\n").unwrap();
        assert_eq!(c.nove(), "nový\n");
        assert_eq!(odlozeny(&d, "_dennik-", "_dennik.txt"), Some(d.join("_dennik-2026.txt")));
        assert_eq!(odlozeny(&d, "_iny-", "x"), None);
        let _ = fs::remove_dir_all(&d);
    }
}

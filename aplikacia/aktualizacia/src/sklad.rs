// SPDX-License-Identifier: Apache-2.0
//! **Súbory aktualizácie.** Všetko je v priečinku používateľa, nič v spoločnom dočasnom priečinku.
//!
//! Inštalátor leží v priečinku sám: program, ktorý sa odtiaľ spustí, nenájde vedľa seba žiadnu cudziu knižnicu. Kým sa
//! overuje a beží, drží ho [`Zamknuty`] – vo Windows ho medzitým nikto neprepíše, nepremenuje ani nezmaže.

use orchidea_jadro::odtlacok::{Hasovac, Odtlacok};
use sklenik_korene::vydanie_windows::Vydanie;
use std::fs::{self, File, TryLockError};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const INSTALATOR: &str = "ORCHIDEA-instalator.exe";

/// Priečinok aktualizácií.
#[derive(Debug, Clone)]
pub struct Sklad {
    pub koren: PathBuf,
}

/// Zapíše súbor cez premenovanie.
pub fn zapis(cesta: &Path, obsah: &[u8]) -> io::Result<()> {
    let mut novy = cesta.as_os_str().to_owned();
    novy.push(".novy");
    let mut f = File::create(&novy)?;
    f.write_all(obsah)?;
    f.sync_all()?;
    drop(f);
    premenuj(Path::new(&novy), cesta)
}

/// Premenuje aj cez existujúci súbor. Antivírus nový súbor chvíľu drží, preto niekoľko pokusov.
pub fn premenuj(z: &Path, na: &Path) -> io::Result<()> {
    let od = Instant::now();
    loop {
        match fs::rename(z, na) {
            Err(e)
                if cfg!(windows)
                    && e.kind() == io::ErrorKind::PermissionDenied
                    && od.elapsed() < Duration::from_secs(5) =>
            {
                std::thread::sleep(Duration::from_millis(200));
            }
            v => return v,
        }
    }
}

/// Zmaže, ak je čo.
pub fn zmaz(cesta: &Path) {
    let _ = fs::remove_file(cesta);
}

/// Otvorený súbor, ktorý nikto iný nesmie zmeniť, premenovať ani zmazať.
#[derive(Debug)]
pub struct Zamknuty(File);

impl Zamknuty {
    pub fn otvor(cesta: &Path) -> io::Result<Zamknuty> {
        let mut m = fs::OpenOptions::new();
        m.read(true);
        // FILE_SHARE_READ: ostatní smú len čítať a spúšťať
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut m, 1);
        m.open(cesta).map(Zamknuty)
    }

    /// Veľkosť a odtlačok celého obsahu.
    pub fn odtlacok(&mut self) -> io::Result<(u64, Odtlacok)> {
        self.0.seek(SeekFrom::Start(0))?;
        let (mut h, mut n, mut b) = (Hasovac::novy(), 0u64, vec![0u8; 256 << 10]);
        loop {
            match self.0.read(&mut b) {
                Ok(0) => return Ok((n, h.dokonci())),
                Ok(k) => {
                    h.pridaj(&b[..k]);
                    n += k as u64;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }

    /// Je to presne inštalátor podpísaného vydania?
    pub fn over(&mut self, v: &Vydanie) -> Result<(), String> {
        let (n, o) = self.odtlacok().map_err(|e| format!("inštalátor sa nedá prečítať ({})", e.kind()))?;
        if v.sedi(n, &o.0) { Ok(()) } else { Err("inštalátor nesedí s podpísaným vydaním".into()) }
    }
}

/// Zámok bežiaceho strážcu; uvoľní ho aj pád alebo výpadok.
#[derive(Debug)]
pub struct ZamokStrazcu(#[allow(dead_code)] File);

impl Sklad {
    pub fn novy(koren: PathBuf) -> Sklad {
        Sklad { koren }
    }

    /// Založí priečinok. Odkaz na iné miesto namiesto priečinka neprijme.
    pub fn zaloz(&self) -> io::Result<()> {
        fs::create_dir_all(&self.koren)?;
        if fs::symlink_metadata(&self.koren)?.file_type().is_symlink() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "priečinok aktualizácií je odkaz"));
        }
        Ok(())
    }

    fn subor(&self, meno: &str) -> PathBuf {
        self.koren.join(meno)
    }

    /// Podpísané vydanie (stav aj podpis), ktorému patrí inštalátor.
    pub fn vydanie(&self) -> PathBuf {
        self.subor("vydanie.txt")
    }

    /// Nedokončené stiahnutie.
    pub fn stahovane(&self) -> PathBuf {
        self.subor("stahovane.cast")
    }

    fn priecinok_instalatora(&self) -> PathBuf {
        self.subor("instalator")
    }

    pub fn instalator(&self) -> PathBuf {
        self.priecinok_instalatora().join(INSTALATOR)
    }

    /// Nová verzia sem zapíše svoj čas zostavenia, keď naozaj beží.
    pub fn zije(&self) -> PathBuf {
        self.subor("zije.txt")
    }

    /// Človek otvoril program počas inštalácie; strážca ho otvorí po nej.
    pub fn ziadost(&self) -> PathBuf {
        self.subor("otvorit.txt")
    }

    /// Nastavenia spred novej verzie.
    pub fn nastavenia(&self) -> PathBuf {
        self.subor("nastavenia-predosle")
    }

    /// Nastavenia, ako ich nechala verzia, z ktorej sa vracalo.
    pub fn nastavenia_novsie(&self) -> PathBuf {
        self.subor("nastavenia-novsie")
    }

    /// Čistý profil pre skúšku bez okna; skutočné nastavenia sa pri nej neotvoria.
    pub fn skuska(&self) -> PathBuf {
        self.subor("skuska")
    }

    /// Stiahnutý súbor dá na miesto inštalátora.
    pub fn prijmi_stiahnute(&self) -> io::Result<()> {
        let d = self.priecinok_instalatora();
        match fs::remove_dir_all(&d) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        fs::create_dir(&d)?;
        // mimo Windows len pre skúšky so skutočnými procesmi
        #[cfg(unix)]
        fs::set_permissions(self.stahovane(), std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
        premenuj(&self.stahovane(), &self.instalator())
    }

    /// Zabudne stiahnuté vydanie.
    pub fn zahod(&self) {
        zmaz(&self.stahovane());
        zmaz(&self.vydanie());
        let _ = fs::remove_dir_all(self.priecinok_instalatora());
    }

    /// Zamkne inštalátor a overí, že je presne z vydania `v` a v priečinku je sám.
    pub fn over_instalator(&self, v: &Vydanie) -> Result<Zamknuty, String> {
        let mut z = Zamknuty::otvor(&self.instalator())
            .map_err(|e| format!("inštalátor sa nedá otvoriť ({})", e.kind()))?;
        z.over(v)?;
        let sam = fs::read_dir(self.priecinok_instalatora())
            .is_ok_and(|d| d.flatten().all(|p| p.file_name() == INSTALATOR));
        if sam { Ok(z) } else { Err("v priečinku inštalátora je cudzí súbor".into()) }
    }

    /// Zámok strážcu; chvíľu počká, lebo spúšťaný program sa naň mohol práve pozrieť.
    pub fn zamkni(&self) -> io::Result<Option<ZamokStrazcu>> {
        let f = self.otvor_zamok()?;
        for _ in 0..50 {
            match f.try_lock() {
                Ok(()) => return Ok(Some(ZamokStrazcu(f))),
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(50)),
                Err(TryLockError::Error(e)) => return Err(e),
            }
        }
        Ok(None)
    }

    /// Beží práve strážca?
    pub fn prebieha(&self) -> bool {
        self.koren.is_dir()
            && self.otvor_zamok().is_ok_and(|f| matches!(f.try_lock(), Err(TryLockError::WouldBlock)))
    }

    fn otvor_zamok(&self) -> io::Result<File> {
        fs::OpenOptions::new().write(true).create(true).truncate(false).open(self.subor("zamok"))
    }
}

/// Skopíruje program vedľa neho. Vráti odtlačok kópie.
pub fn kopia_programu(z: &Path, na: &Path) -> io::Result<Odtlacok> {
    let mut docasny = na.as_os_str().to_owned();
    docasny.push(".novy");
    let docasny = PathBuf::from(docasny);
    let v = fs::copy(z, &docasny)
        .and_then(|_| Ok((Zamknuty::otvor(z)?.odtlacok()?, Zamknuty::otvor(&docasny)?.odtlacok()?)))
        .and_then(|(a, b)| if a == b { Ok(b.1) } else { Err(io::Error::other("kópia programu nesedí")) })
        .and_then(|o| premenuj(&docasny, na).map(|()| o));
    if v.is_err() {
        zmaz(&docasny);
    }
    v
}

#[cfg(test)]
pub(crate) mod skusky {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// Vlastný priečinok každej skúšky, po nej sa zmaže.
    pub struct Docasny(pub PathBuf);

    impl Docasny {
        pub fn novy() -> Docasny {
            static N: AtomicU32 = AtomicU32::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            let d = std::env::temp_dir().join(format!("orchidea-h507-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&d);
            fs::create_dir_all(&d).unwrap();
            Docasny(d)
        }
    }

    impl Drop for Docasny {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub fn vydanie(cas: u64, data: &[u8]) -> Vydanie {
        Vydanie::nove(false, "abc1234", cas, 0, data).unwrap()
    }

    fn pripraveny(d: &Docasny, data: &[u8]) -> Sklad {
        let s = Sklad::novy(d.0.join("a"));
        s.zaloz().unwrap();
        fs::write(s.stahovane(), data).unwrap();
        s.prijmi_stiahnute().unwrap();
        s
    }

    #[test]
    fn overenie_instalatora() {
        let d = Docasny::novy();
        let s = pripraveny(&d, b"dobry");
        let v = vydanie(2000, b"dobry");
        assert!(!s.stahovane().exists());
        s.over_instalator(&v).unwrap();
        // zmenený, dlhší, kratší, chýbajúci
        for zly in [&b"zmeny"[..], b"dobry!", b"dobr", b""] {
            fs::write(s.instalator(), zly).unwrap();
            assert!(s.over_instalator(&v).unwrap_err().contains("nesedí"));
        }
        fs::write(s.instalator(), b"dobry").unwrap();
        // knižnica podstrčená vedľa
        let cudzi = s.instalator().with_file_name("version.dll");
        fs::write(&cudzi, b"x").unwrap();
        assert!(s.over_instalator(&v).unwrap_err().contains("cudzí"));
        // nové stiahnutie začína v prázdnom priečinku
        fs::write(s.stahovane(), b"dobry").unwrap();
        s.prijmi_stiahnute().unwrap();
        assert!(!cudzi.exists());
        s.zahod();
        assert!(s.over_instalator(&v).unwrap_err().contains("otvoriť"));
    }

    /// Kým je inštalátor zamknutý, nedá sa prepísať, zmazať ani vymeniť – ani jeho priečinok.
    #[test]
    #[cfg(windows)]
    fn zamena_suboru() {
        let d = Docasny::novy();
        let s = pripraveny(&d, b"dobry");
        let v = vydanie(2000, b"dobry");
        let mut z = s.over_instalator(&v).unwrap();
        let p = s.instalator();
        let zly = s.koren.join("zly.exe");
        fs::write(&zly, b"zly").unwrap();
        assert!(fs::write(&p, b"zly").is_err());
        assert!(fs::rename(&zly, &p).is_err());
        assert!(fs::rename(&p, s.koren.join("x.exe")).is_err());
        assert!(fs::remove_file(&p).is_err());
        // Wine priečinok s otvoreným súborom premenovať dovolí, Windows nie
        if std::env::var_os("WINEPREFIX").is_none() {
            assert!(fs::rename(p.parent().unwrap(), s.koren.join("iny")).is_err());
        }
        z.over(&v).unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"dobry", "čítať a spustiť sa dá");
        drop(z);
        fs::write(&p, b"zly").unwrap();
    }

    #[test]
    fn zamok_strazcu() {
        let d = Docasny::novy();
        let s = Sklad::novy(d.0.join("a"));
        assert!(!s.prebieha() && !s.koren.exists(), "pozretie nič nezakladá");
        s.zaloz().unwrap();
        let z = s.zamkni().unwrap().unwrap();
        assert!(s.prebieha() && s.zamkni().unwrap().is_none());
        drop(z);
        assert!(!s.prebieha());
    }

    #[test]
    fn kopia() {
        let d = Docasny::novy();
        let (a, b) = (d.0.join("a.exe"), d.0.join("b.exe"));
        fs::write(&a, b"program").unwrap();
        fs::write(&b, b"stara kopia").unwrap();
        assert_eq!(kopia_programu(&a, &b).unwrap(), Odtlacok::z(b"program"));
        assert_eq!(fs::read(&b).unwrap(), b"program");
        assert!(kopia_programu(&d.0.join("nie je"), &b).is_err());
        assert_eq!(fs::read(&b).unwrap(), b"program", "nevydarená kópia starú nezmaže");
    }

    #[cfg(unix)]
    #[test]
    fn odkaz_namiesto_priecinka() {
        let d = Docasny::novy();
        fs::create_dir(d.0.join("inde")).unwrap();
        std::os::unix::fs::symlink(d.0.join("inde"), d.0.join("a")).unwrap();
        assert!(Sklad::novy(d.0.join("a")).zaloz().is_err());
    }
}

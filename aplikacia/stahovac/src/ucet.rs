//! **Účet Xtream** – adresa servera, meno a heslo, ktoré vlastník zadá sám do aplikácie.
//!
//! - **Windows:** uložené v `%APPDATA%\ORCHIDEA\STAHOVAC\ucet.bin` zašifrované cez **DPAPI**
//!   (`CryptProtectData`/`CryptUnprotectData` z crypt32) – rozšifrovať ich vie len ten istý používateľ Windows na
//!   tom istom počítači; pridaná entropia aplikácie, bez okien (`CRYPTPROTECT_UI_FORBIDDEN`).
//! - **Linux** (vývoj, skúšky): heslo sa **nikdy neukladá do súboru** – údaje len z premenných prostredia
//!   [`PREMENNA_SERVER`], [`PREMENNA_MENO`], [`PREMENNA_HESLO`].
//!
//! `Debug` účtu heslo ani meno neukáže; text na šifrovanie sa po použití prepíše nulami (najlepšia snaha).

use lyra_iptv::PrihlasenieXtream;
use std::io;
use std::path::Path;

pub const PREMENNA_SERVER: &str = "ORCHIDEA_STAHOVAC_SERVER";
pub const PREMENNA_MENO: &str = "ORCHIDEA_STAHOVAC_MENO";
pub const PREMENNA_HESLO: &str = "ORCHIDEA_STAHOVAC_HESLO";

/// Meno súboru účtu v priečinku aplikácie.
pub const SUBOR_UCTU: &str = "ucet.bin";

/// Prvý riadok textu účtu (pred šifrovaním).
const VERZIA: &str = "ORCHIDEA-STAHOVAC-UCET 1";

/// Prihlasovacie údaje.
#[derive(Clone, PartialEq, Eq)]
pub struct Ucet {
    pub server: String,
    pub meno: String,
    heslo: String,
}

impl std::fmt::Debug for Ucet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Ucet(server …, meno …, heslo …)")
    }
}

impl Drop for Ucet {
    fn drop(&mut self) {
        prepis(std::mem::take(&mut self.heslo).into_bytes());
    }
}

/// Prepíše bajty nulami (najlepšia snaha – `black_box` bráni vynechaniu zápisu prekladačom).
pub(crate) fn prepis(mut b: Vec<u8>) {
    b.fill(0);
    std::hint::black_box(&b);
}

/// Prečo sa údaje nedajú prijať.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChybaUdajov {
    PrazdnyServer,
    PrazdneMeno,
    PrazdneHeslo,
    /// znak konca riadka alebo riadiaci znak
    ZlyZnak,
}

impl std::fmt::Display for ChybaUdajov {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ChybaUdajov::PrazdnyServer => "adresa servera je prázdna",
            ChybaUdajov::PrazdneMeno => "meno je prázdne",
            ChybaUdajov::PrazdneHeslo => "heslo je prázdne",
            ChybaUdajov::ZlyZnak => "údaj obsahuje nepovolený znak",
        })
    }
}

impl Ucet {
    /// Nový účet; adresa servera bez `http://` dostane `http://` (ako `PrihlasenieXtream::nove`).
    pub fn novy(server: &str, meno: &str, heslo: &str) -> Result<Ucet, ChybaUdajov> {
        let zly = |t: &str| t.chars().any(char::is_control);
        if zly(server) || zly(meno) || zly(heslo) {
            return Err(ChybaUdajov::ZlyZnak);
        }
        let (server, meno) = (server.trim(), meno.trim());
        if server.is_empty() {
            return Err(ChybaUdajov::PrazdnyServer);
        }
        if meno.is_empty() {
            return Err(ChybaUdajov::PrazdneMeno);
        }
        if heslo.is_empty() {
            return Err(ChybaUdajov::PrazdneHeslo);
        }
        let p = PrihlasenieXtream::nove(server, meno, heslo);
        Ok(Ucet { server: p.server.clone(), meno: meno.to_string(), heslo: heslo.to_string() })
    }

    /// Prihlásenie pre klienta Xtream.
    pub fn prihlasenie(&self) -> PrihlasenieXtream {
        PrihlasenieXtream { server: self.server.clone(), meno: self.meno.clone(), heslo: self.heslo.clone() }
    }

    /// Odtlačok účtu bez hesla (FNV-1a zo servera a mena) – zhoda vyrovnávacej pamäte s účtom.
    pub fn odtlacok(&self) -> u64 {
        lyra_stiahnutie::plan::fnv1a(format!("{}\n{}", self.server, self.meno).as_bytes())
    }

    /// Text na šifrovanie.
    fn do_textu(&self) -> Vec<u8> {
        format!("{VERZIA}\nserver={}\nmeno={}\nheslo={}\n", self.server, self.meno, self.heslo).into_bytes()
    }

    fn z_textu(b: &[u8]) -> Option<Ucet> {
        let t = std::str::from_utf8(b).ok()?;
        let mut riadky = t.lines();
        if riadky.next()? != VERZIA {
            return None;
        }
        let (mut s, mut m, mut h) = (None, None, None);
        for r in riadky {
            match r.split_once('=') {
                Some(("server", v)) => s = Some(v),
                Some(("meno", v)) => m = Some(v),
                Some(("heslo", v)) => h = Some(v),
                _ => {}
            }
        }
        Ucet::novy(s?, m?, h?).ok()
    }

    /// Účet z premenných prostredia (Linux, skúšky); `None`, ak niektorá chýba.
    pub fn z_prostredia() -> Option<Ucet> {
        let v = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        Ucet::novy(&v(PREMENNA_SERVER)?, &v(PREMENNA_MENO)?, &v(PREMENNA_HESLO)?).ok()
    }

    /// Uloží účet zašifrovaný (Windows DPAPI). Mimo Windows sa heslo neukladá – chyba `Unsupported`.
    pub fn uloz(&self, cesta: &Path) -> io::Result<()> {
        let text = self.do_textu();
        let sifra = sifruj(&text);
        prepis(text);
        let sifra = sifra?;
        if let Some(p) = cesta.parent() {
            std::fs::create_dir_all(p)?;
        }
        let docasny = cesta.with_extension("bin.novy");
        std::fs::write(&docasny, &sifra)?;
        std::fs::rename(&docasny, cesta)
    }

    /// Načíta uložený účet (Windows); súbor chýba → `Ok(None)`. Mimo Windows vždy `Ok(None)` – účet je len
    /// v premenných prostredia ([`Ucet::z_prostredia`]).
    pub fn nacitaj(cesta: &Path) -> io::Result<Option<Ucet>> {
        if !cfg!(windows) {
            return Ok(None);
        }
        let sifra = match std::fs::read(cesta) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let text = rozsifruj(&sifra)?;
        let u = Ucet::z_textu(&text);
        prepis(text);
        u.map(Some).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "súbor účtu má neznámy tvar"))
    }
}

#[cfg(windows)]
mod dpapi {
    use std::ffi::c_void;

    #[repr(C)]
    pub struct DataBlob {
        pub dlzka: u32,
        pub data: *mut u8,
    }

    pub const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[link(name = "crypt32")]
    unsafe extern "system" {
        pub fn CryptProtectData(
            vstup: *const DataBlob,
            popis: *const u16,
            entropia: *const DataBlob,
            rezerva: *mut c_void,
            vyzva: *mut c_void,
            priznaky: u32,
            vystup: *mut DataBlob,
        ) -> i32;
        pub fn CryptUnprotectData(
            vstup: *const DataBlob,
            popis: *mut *mut u16,
            entropia: *const DataBlob,
            rezerva: *mut c_void,
            vyzva: *mut c_void,
            priznaky: u32,
            vystup: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn LocalFree(pamat: *mut c_void) -> *mut c_void;
    }
}

/// Entropia aplikácie pre DPAPI (iná aplikácia toho istého používateľa ju musí poznať).
#[cfg(windows)]
const ENTROPIA: &[u8] = b"ORCHIDEA-STAHOVAC-H468";

/// Spoločná časť CryptProtectData / CryptUnprotectData.
#[cfg(windows)]
fn dpapi_volanie(vstup: &[u8], sifrovat: bool) -> io::Result<Vec<u8>> {
    use dpapi::*;
    let dlzka = u32::try_from(vstup.len()).map_err(|_| io::Error::other("priveľa údajov"))?;
    let vstup_b = DataBlob { dlzka, data: vstup.as_ptr() as *mut u8 };
    let entropia = DataBlob { dlzka: ENTROPIA.len() as u32, data: ENTROPIA.as_ptr() as *mut u8 };
    let mut vystup = DataBlob { dlzka: 0, data: std::ptr::null_mut() };
    let null = std::ptr::null_mut();
    // SAFETY: vstupné bloky ukazujú na platné pole s uvedenou dĺžkou (funkcie ich len čítajú); výstup alokuje
    // systém (LocalAlloc) – po skopírovaní sa uvoľní cez LocalFree.
    let ok = unsafe {
        if sifrovat {
            CryptProtectData(
                &vstup_b,
                std::ptr::null(),
                &entropia,
                null,
                null,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut vystup,
            )
        } else {
            CryptUnprotectData(
                &vstup_b,
                std::ptr::null_mut(),
                &entropia,
                null,
                null,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut vystup,
            )
        }
    };
    if ok == 0 || vystup.data.is_null() {
        return Err(io::Error::other(if sifrovat {
            "šifrovanie DPAPI zlyhalo"
        } else {
            "rozšifrovanie DPAPI zlyhalo (iný používateľ alebo počítač?)"
        }));
    }
    // SAFETY: systém vrátil blok s dĺžkou `dlzka`; skopíruje sa, prepíše nulami a uvoľní.
    unsafe {
        let s = std::slice::from_raw_parts_mut(vystup.data, vystup.dlzka as usize);
        let v = s.to_vec();
        s.fill(0);
        LocalFree(vystup.data.cast());
        Ok(v)
    }
}

#[cfg(windows)]
pub(crate) fn sifruj(text: &[u8]) -> io::Result<Vec<u8>> {
    dpapi_volanie(text, true)
}

#[cfg(windows)]
pub(crate) fn rozsifruj(sifra: &[u8]) -> io::Result<Vec<u8>> {
    dpapi_volanie(sifra, false)
}

#[cfg(not(windows))]
pub(crate) fn sifruj(_text: &[u8]) -> io::Result<Vec<u8>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "heslo sa mimo Windows neukladá (len premenná prostredia)",
    ))
}

#[cfg(not(windows))]
pub(crate) fn rozsifruj(_sifra: &[u8]) -> io::Result<Vec<u8>> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "mimo Windows sa účet nečíta zo súboru"))
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn text_a_debug_bez_hesla() {
        let u = Ucet::novy(" 127.0.0.1:8080/ ", "skusobny", "TajneHeslo9").unwrap();
        assert_eq!(u.server, "http://127.0.0.1:8080");
        assert!(!format!("{u:?}").contains("TajneHeslo9"));
        assert!(!format!("{u:?}").contains("skusobny"));
        assert_eq!(Ucet::z_textu(&u.do_textu()), Some(u.clone()));
        assert_eq!(Ucet::novy("x", "m", ""), Err(ChybaUdajov::PrazdneHeslo));
        assert_eq!(Ucet::novy("x", "m", "a\nb"), Err(ChybaUdajov::ZlyZnak));
        assert_ne!(u.odtlacok(), Ucet::novy("127.0.0.1:8080", "iny", "TajneHeslo9").unwrap().odtlacok());
        assert_eq!(u.odtlacok(), Ucet::novy("127.0.0.1:8080", "skusobny", "ine").unwrap().odtlacok());
    }

    #[cfg(not(windows))]
    #[test]
    fn mimo_windows_sa_heslo_neuklada() {
        let d = std::env::temp_dir().join(format!("orchidea-stahovac-ucet-{}", std::process::id()));
        let c = d.join(SUBOR_UCTU);
        let u = Ucet::novy("127.0.0.1", "m", "TajneHeslo9").unwrap();
        assert_eq!(u.uloz(&c).unwrap_err().kind(), io::ErrorKind::Unsupported);
        assert!(!c.exists(), "žiadny súbor s heslom");
        assert!(Ucet::nacitaj(&c).unwrap().is_none());
    }

    /// DPAPI – beží len vo Windows (CI: Skúšky – Windows x86-64).
    #[cfg(windows)]
    #[test]
    fn dpapi_tam_a_spat() {
        let d = std::env::temp_dir().join(format!("orchidea-stahovac-dpapi-{}", std::process::id()));
        let c = d.join(SUBOR_UCTU);
        let u = Ucet::novy("http://127.0.0.1:8080", "skusobny", "TajneHeslo9").unwrap();
        u.uloz(&c).unwrap();
        let b = std::fs::read(&c).unwrap();
        assert!(!b.windows(11).any(|w| w == b"TajneHeslo9"), "heslo v súbore nie je čitateľné");
        assert!(!b.windows(8).any(|w| w == b"skusobny"));
        assert_eq!(Ucet::nacitaj(&c).unwrap(), Some(u));
        // poškodený súbor → chyba, nie pád
        std::fs::write(&c, b"nezmysel").unwrap();
        assert!(Ucet::nacitaj(&c).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}

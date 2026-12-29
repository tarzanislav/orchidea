//! **Spoločná pozvánka na tomto počítači** – položka v Správcovi poverení Windows, cez ktorú si ORCHIDEA a Večernica
//! toho istého používateľa odovzdajú synchronizáciu bez opisovania kódu (dohoda V4 z 28. 12. 2026).
//!
//! - názov [`NAZOV`], druh všeobecné poverenie, ostáva na tomto počítači; obsah je pozvánka v UTF-8,
//! - zapíše ju program, ktorého domácnosť služba prijala; pri spustení sa nikdy neobnovuje,
//! - mimo Windows sa nič neukladá.

use std::io;

pub const NAZOV: &str = "vymena/v1/domacnost";
/// Pozvánka programov v testovacom režime.
pub const NAZOV_TESTU: &str = "vymena/v1/domacnost-skuska";

/// Kde pozvánka je (Windows: Správca poverení; skúšky: v pamäti).
#[derive(Debug, Clone, Copy)]
pub struct Spolocna {
    pub uloz: fn(&str) -> io::Result<()>,
    pub nacitaj: fn() -> Option<String>,
    pub zmaz: fn() -> io::Result<()>,
}

pub const WINDOWS: Spolocna =
    Spolocna { uloz: |t| uloz(NAZOV, t), nacitaj: || nacitaj(NAZOV), zmaz: || zmaz(NAZOV) };
pub const TESTOVACIA: Spolocna =
    Spolocna { uloz: |t| uloz(NAZOV_TESTU, t), nacitaj: || nacitaj(NAZOV_TESTU), zmaz: || zmaz(NAZOV_TESTU) };

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    /// `CREDENTIALW`
    #[repr(C)]
    pub struct Poverenie {
        pub priznaky: u32,
        pub druh: u32,
        pub nazov: *mut u16,
        pub poznamka: *mut u16,
        pub zapisane: [u32; 2],
        pub dlzka: u32,
        pub obsah: *mut u8,
        pub trvanie: u32,
        pub vlastnosti: u32,
        pub vlastnosti_kde: *mut c_void,
        pub iny_nazov: *mut u16,
        pub pouzivatel: *mut u16,
    }

    pub const VSEOBECNE: u32 = 1;
    pub const TENTO_POCITAC: u32 = 2;
    pub const NENASLO_SA: i32 = 1168;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        pub fn CredWriteW(p: *const Poverenie, priznaky: u32) -> i32;
        pub fn CredReadW(nazov: *const u16, druh: u32, priznaky: u32, p: *mut *mut Poverenie) -> i32;
        pub fn CredDeleteW(nazov: *const u16, druh: u32, priznaky: u32) -> i32;
        pub fn CredFree(p: *const c_void);
    }

    pub fn siroky(t: &str) -> Vec<u16> {
        t.encode_utf16().chain(std::iter::once(0)).collect()
    }
}

#[cfg(windows)]
fn uloz(nazov: &str, text: &str) -> io::Result<()> {
    let mut nazov = win::siroky(nazov);
    let mut obsah = text.as_bytes().to_vec();
    let null = std::ptr::null_mut();
    let p = win::Poverenie {
        priznaky: 0,
        druh: win::VSEOBECNE,
        nazov: nazov.as_mut_ptr(),
        poznamka: null,
        zapisane: [0; 2],
        dlzka: u32::try_from(obsah.len()).map_err(|_| io::Error::other("priveľa údajov"))?,
        obsah: obsah.as_mut_ptr(),
        trvanie: win::TENTO_POCITAC,
        vlastnosti: 0,
        vlastnosti_kde: std::ptr::null_mut(),
        iny_nazov: null,
        pouzivatel: null,
    };
    // SAFETY: všetky ukazovatele sú platné do konca volania, funkcia ich len číta.
    let ok = unsafe { win::CredWriteW(&p, 0) } != 0;
    let vysledok = if ok { Ok(()) } else { Err(io::Error::last_os_error()) };
    crate::ucet::prepis(obsah);
    vysledok
}

#[cfg(windows)]
fn nacitaj(nazov: &str) -> Option<String> {
    let nazov = win::siroky(nazov);
    let mut p = std::ptr::null_mut();
    // SAFETY: názov je ukončený nulou; systém pridelí štruktúru, ktorá platí až do CredFree.
    unsafe {
        if win::CredReadW(nazov.as_ptr(), win::VSEOBECNE, 0, &mut p) == 0 || p.is_null() {
            return None;
        }
        let (dlzka, obsah) = ((*p).dlzka as usize, (*p).obsah);
        let b = if obsah.is_null() { Vec::new() } else { std::slice::from_raw_parts(obsah, dlzka).to_vec() };
        win::CredFree(p.cast());
        String::from_utf8(b).ok().filter(|t| !t.is_empty())
    }
}

#[cfg(windows)]
fn zmaz(nazov: &str) -> io::Result<()> {
    let nazov = win::siroky(nazov);
    // SAFETY: názov je ukončený nulou.
    if unsafe { win::CredDeleteW(nazov.as_ptr(), win::VSEOBECNE, 0) } != 0 {
        return Ok(());
    }
    match io::Error::last_os_error() {
        e if e.raw_os_error() == Some(win::NENASLO_SA) => Ok(()),
        e => Err(e),
    }
}

#[cfg(not(windows))]
fn uloz(_: &str, _: &str) -> io::Result<()> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

#[cfg(not(windows))]
fn nacitaj(_: &str) -> Option<String> {
    None
}

#[cfg(not(windows))]
fn zmaz(_: &str) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn polozka_sa_zapise_precita_a_zmaze() {
        let nazov = format!("vymena/skuska/{}", std::process::id());
        assert_eq!(nacitaj(&nazov), None);
        assert!(zmaz(&nazov).is_ok(), "chýbajúca nie je chyba");
        let zapis = uloz(&nazov, "https://vymena.priklad.test Ľaliový kód");
        if cfg!(windows) {
            zapis.unwrap();
            assert_eq!(nacitaj(&nazov).as_deref(), Some("https://vymena.priklad.test Ľaliový kód"));
            uloz(&nazov, "druhý").unwrap();
            assert_eq!(nacitaj(&nazov).as_deref(), Some("druhý"));
            zmaz(&nazov).unwrap();
            assert_eq!(nacitaj(&nazov), None);
        } else {
            assert!(zapis.is_err());
        }
    }
}

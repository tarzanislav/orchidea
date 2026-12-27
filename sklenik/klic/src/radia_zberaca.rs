//! **H430 (25. 12. 2026, vlákno D) – týždenný zoznam rádií LÝRY zo zberača: strana krabičky** (krok R6; protokol
//! [`sklenik_korene::radia`]). Rozhodnutie vlastníka: zoznam staníc raz týždenne, len v domácej sieti.
//!
//! - **Proces 1** ([`opytaj_sa`]): v tom istom vlákne a spojení ako ostatné otázky zberača
//!   ([`crate::domov_zberaca::po_odpovedi_zberaca`]), najviac raz za [`OTAZKA_KAZDYCH`], len TV krabička. Nový zoznam
//!   dá do [`PRIJATE`] (`balik`, `odtlacok`; priečinok 0700, súbory 0600 – rovnako ako balík Domova).
//! - **LÝRA** ho prečíta pri otvorení (`tv_obrazovka/lyra_media/radia.rs`), overí balíkom `lyra-radia` a uloží na
//!   kartu (`LYRA/stanice-1|2`); bez neho platí posledný z karty, inak zabudovaný.
//! - **Do záznamu** len veľkosť a odtlačok.

use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sklenik_korene::radia as kr;
use sklenik_korene::zber::Sprava;

use crate::domov_zberaca::{self as dz, Otazka};

/// Zoznam prijatý od zberača – proces 1 ho zapíše, LÝRA prečíta.
pub const PRIJATE: &str = "/run/sklenik/radia";
/// Súbor so zápisom zoznamu v [`PRIJATE`] (rovnaké meno ako balík Domova – [`dz::zapis_prijate`]).
pub const SUBOR_ZAPISU: &str = "balik";
/// Zoznam sa mení raz týždenne – stačí sa pýtať takto zriedka (prvá otázka hneď po štarte).
pub const OTAZKA_KAZDYCH: Duration = Duration::from_secs(6 * 3600);
const OTAZKA_PO_CHYBE: Duration = Duration::from_secs(30 * 60);

/// Čas ďalšej otázky procesu 1 (`None` = hneď).
pub static DALSIA: Mutex<Option<Instant>> = Mutex::new(None);
/// Posledný riadok záznamu (opakovaný sa nezapisuje).
pub static POSLEDNY_RIADOK: Mutex<String> = Mutex::new(String::new());

/// **Proces 1:** jedna otázka zberača na týždenný zoznam (`ziadost=radia`, vlastný odtlačok); nový do `prijate`.
/// Starý zberač (odpoveď bez značky) → ďalšia otázka o [`dz::OTAZKA_STARY_ZBERAC`], bez riadku.
pub fn opytaj_sa(
    poziadaj: &mut dyn FnMut(Sprava) -> Result<Vec<u8>, String>,
    identita: Sprava,
    prijate: &Path,
) -> Otazka {
    let ma = dz::mam(prijate);
    let r = poziadaj(
        identita.s("ziadost", kr::ZIADOST).s(kr::POLE_ODTLACKU, if ma.is_empty() { "-" } else { &ma }),
    );
    let (dalej, riadok) = match r {
        Ok(b) => match kr::rozober_odpoved(&b) {
            Ok(kr::Odpoved::BezZmeny) => (OTAZKA_KAZDYCH, None),
            Ok(kr::Odpoved::Novy(text, zapis)) => {
                let o = kr::odtlacok(&zapis);
                if o == ma {
                    (OTAZKA_KAZDYCH, None)
                } else {
                    match dz::zapis_prijate(prijate, &zapis) {
                        Ok(()) => (
                            OTAZKA_KAZDYCH,
                            Some(format!(
                                "rádiá: týždenný zoznam zo zberača – {} B · odtlačok {}",
                                text.len(),
                                sklenik_korene::domov::kratky(&o)
                            )),
                        ),
                        Err(e) => (
                            OTAZKA_PO_CHYBE,
                            Some(format!("rádiá: zoznam zo zberača sa nedá odovzdať ({:?})", e.kind())),
                        ),
                    }
                }
            }
            Err(e) => (OTAZKA_PO_CHYBE, Some(format!("rádiá: zoznam zo zberača odmietnutý – {e}"))),
        },
        Err(e) if e.contains(sklenik_korene::zber::BEZ_ZNACKY) => (dz::OTAZKA_STARY_ZBERAC, None),
        Err(_) => (OTAZKA_PO_CHYBE, None),
    };
    Otazka { dalej, riadok, novy: false }
}

/// Text zoznamu prijatého od zberača (overená značka, limit, UTF-8); nič alebo poškodené = `None`.
pub fn prijaty_text(prijate: &Path) -> Option<String> {
    use std::io::Read;
    let mut b = Vec::new();
    std::fs::File::open(prijate.join(SUBOR_ZAPISU))
        .ok()?
        .take(kr::NAJVIAC as u64 + 8)
        .read_to_end(&mut b)
        .ok()?;
    kr::z_bajtov(&b).ok()
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn docasny(meno: &str) -> std::path::PathBuf {
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = std::env::temp_dir().join(format!("orchidea-radia-zberaca-{meno}-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn h430_otazka_novy_bez_zmeny_stary_zberac() {
        let d = docasny("otazka");
        let text = "a-b|A|SK|sk||mp3|128|0|https://a.example/s\n";
        let zapis = kr::do_bajtov(text);
        let mut poslane = Vec::new();
        let o = opytaj_sa(
            &mut |s| {
                poslane.push((
                    s.pole("ziadost").map(str::to_string),
                    s.pole(kr::POLE_ODTLACKU).map(str::to_string),
                ));
                Ok(zapis.clone())
            },
            Sprava::nova(),
            &d,
        );
        assert_eq!(poslane, [(Some("radia".to_string()), Some("-".to_string()))]);
        assert_eq!(o.dalej, OTAZKA_KAZDYCH);
        assert!(o.riadok.as_deref().unwrap().starts_with("rádiá: týždenný zoznam zo zberača – "));
        assert!(!o.riadok.unwrap().contains("https"));
        assert_eq!(prijaty_text(&d).as_deref(), Some(text));
        assert_eq!(dz::mam(&d), kr::odtlacok(&zapis));
        // druhá otázka nesie odtlačok; prázdna odpoveď = bez zmeny
        let mut pole = None;
        let o = opytaj_sa(
            &mut |s| {
                pole = s.pole(kr::POLE_ODTLACKU).map(str::to_string);
                Ok(Vec::new())
            },
            Sprava::nova(),
            &d,
        );
        assert_eq!(pole, Some(kr::odtlacok(&zapis)));
        assert_eq!((o.dalej, o.riadok), (OTAZKA_KAZDYCH, None));
        // zlá odpoveď a starý zberač
        let o = opytaj_sa(&mut |_| Ok(b"XXXX".to_vec()), Sprava::nova(), &d);
        assert_eq!(o.dalej, OTAZKA_PO_CHYBE);
        let o =
            opytaj_sa(&mut |_| Err(format!("x {}", sklenik_korene::zber::BEZ_ZNACKY)), Sprava::nova(), &d);
        assert_eq!((o.dalej, o.riadok), (dz::OTAZKA_STARY_ZBERAC, None));
        assert_eq!(prijaty_text(&d).as_deref(), Some(text), "zlá odpoveď nezmaže prijatý zoznam");
        let _ = std::fs::remove_dir_all(&d);
    }
}

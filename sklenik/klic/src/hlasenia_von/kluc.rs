//! **H499 – kľúč hlásení na krabičke:** `ORCHIDEA/HLASENIA/KLUC.TXT` na 2. oddiele a číslo poslednej správy v
//! `POCITADLO.TXT` vedľa neho.
//!
//! - Kľúč zapíše Zapisovač pri zápise karty; keď na karte nie je a človek hlásenia zapol, krabička si vytvorí vlastný
//!   (nový kľúč aj nový pseudonym). Bez súhlasu sa tento modul nevolá – nič nevznikne. **Poškodený súbor je chyba**:
//!   nič sa neposiela a súbor ostane, aký je.
//! - Číslo správy sa uloží na kartu **skôr**, než správa odíde. Opakované odoslanie je presne ten istý riadok –
//!   ten drží fronta, znova sa nezostavuje.

use orchidea_siet::http::nahoda_jadra;
use sklenik_korene::hlasenia::KlucKrabicky;
use sklenik_korene::hlasenia::kluc::{NAHODA_B, SUBOR_KLUCA, vymaz_text};
use sklenik_korene::hlasenia::oh2::{self, dalsie_pocitadlo};
#[cfg(target_pointer_width = "64")]
use std::io;
use std::path::Path;
use std::sync::Mutex;

/// Číslo poslednej správy (vedľa kľúča).
const SUBOR_POCITADLA: &str = "POCITADLO.TXT";

/// Náhodné bajty z jadra.
fn nahoda<const N: usize>() -> Option<[u8; N]> {
    nahoda_jadra(N).ok()?.try_into().ok()
}

/// Kľúč krabičky a číslo poslednej správy.
#[derive(Debug)]
pub struct Odosielac {
    kluc: KlucKrabicky,
    pocitadlo: u64,
}

/// Prečo sa správa nezostavila.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChybaSpravy {
    /// karta alebo náhoda – skúsi sa znova
    Znova(String),
    /// text sa poslať nedá (prázdny, pridlhý) – správa sa vynechá
    Vynechat,
}

impl Odosielac {
    /// Kľúč z priečinka hlásení na karte; keď tam nie je, vytvorí nový, zapíše ho a prečíta späť. Druhá hodnota:
    /// kľúč je nový.
    pub fn z_priecinka(priecinok: &Path) -> Result<(Odosielac, bool), String> {
        let cesta = priecinok.join(SUBOR_KLUCA);
        let (kluc, novy) = match KlucKrabicky::zo_suboru(&cesta)? {
            Some(k) => (k, false),
            None => {
                let mut n = nahoda::<NAHODA_B>().ok_or("jadro nedalo náhodné bajty")?;
                let k = KlucKrabicky::novy(&n).map_err(|e| e.to_string());
                vymaz_text(&mut n);
                let k = k?;
                let mut t = k.do_textu();
                let r = crate::nastavenia_oddiel::zapis_atomicky(priecinok, SUBOR_KLUCA, &t);
                vymaz_text(&mut t);
                r.map_err(|e| format!("zápis {SUBOR_KLUCA}: {e}"))?;
                if !KlucKrabicky::zo_suboru(&cesta)?.is_some_and(|z| z.rovnaky(&k)) {
                    return Err(format!("{SUBOR_KLUCA} sa po zápise neprečítal rovnako"));
                }
                (k, true)
            }
        };
        // poškodené alebo chýbajúce číslo nevadí – ďalšie je najmenej terajší čas
        let pocitadlo = std::fs::read_to_string(priecinok.join(SUBOR_POCITADLA))
            .ok()
            .and_then(|t| t.trim().strip_prefix("pocitadlo=")?.parse().ok())
            .unwrap_or(0);
        Ok((Odosielac { kluc, pocitadlo }, novy))
    }

    pub fn pseudonym(&self) -> &str {
        self.kluc.pseudonym()
    }

    /// Riadok OH2 s ďalším číslom. Číslo je najprv na karte, až potom správa vznikne.
    pub fn zostav(&mut self, priecinok: &Path, text: &str, cas_utc: u64) -> Result<String, ChybaSpravy> {
        if text.is_empty() || text.len() > oh2::NAJVIAC_TEXT_B {
            return Err(ChybaSpravy::Vynechat);
        }
        let s = nahoda().ok_or_else(|| ChybaSpravy::Znova("jadro nedalo náhodné bajty".into()))?;
        let cislo = dalsie_pocitadlo(self.pocitadlo, cas_utc);
        let t = format!("pocitadlo={cislo}\n");
        crate::nastavenia_oddiel::zapis_atomicky(priecinok, SUBOR_POCITADLA, t.as_bytes())
            .map_err(|e| ChybaSpravy::Znova(format!("zápis {SUBOR_POCITADLA}: {e}")))?;
        self.pocitadlo = cislo;
        self.kluc.zasifruj(&s, cislo, text).map_err(|_| ChybaSpravy::Vynechat)
    }
}

/// Kľúč krabičky v pamäti (po prvom použití). Zámok drží aj čítanie a zápis karty – dve vlákna nevytvoria dva kľúče.
static ODOSIELAC: Mutex<Option<Odosielac>> = Mutex::new(None);

/// Zavolá `f` s kľúčom a priečinkom hlásení na 2. oddiele spúšťacej karty (kľúč prípadne načíta alebo vytvorí).
#[cfg(target_pointer_width = "64")]
fn s_kartou<R>(
    disk: Option<&str>,
    f: impl FnOnce(&mut Odosielac, &Path) -> Result<R, ChybaSpravy>,
) -> Result<R, ChybaSpravy> {
    let znova = |e: io::Error| ChybaSpravy::Znova(e.to_string());
    let mut g = ODOSIELAC.lock().unwrap_or_else(|e| e.into_inner());
    let disk = disk.ok_or_else(|| ChybaSpravy::Znova("spúšťacia karta nie je známa".into()))?;
    let karta = crate::s3::OddielKarty::spustacieho_disku(disk).map_err(znova)?;
    if !karta.ma_datovy() {
        return Err(ChybaSpravy::Znova("karta nemá 2. oddiel".into()));
    }
    let o = karta.otvor_na_datovom(super::PRIECINOK).map_err(znova)?;
    if g.is_none() {
        let (k, novy) = Odosielac::z_priecinka(o.priecinok()).map_err(ChybaSpravy::Znova)?;
        if novy {
            crate::linux::hlas(&format!(
                "hlásenia (H360): nový kľúč hlásení krabičky {} je na karte – vlastník ho z karty prevezme do počítača",
                k.pseudonym()
            ));
        }
        *g = Some(k);
    }
    match g.as_mut() {
        Some(k) => f(k, o.priecinok()),
        None => Err(ChybaSpravy::Znova("bez kľúča".into())),
    }
}

/// 32-bitové dosky nemajú voľbu hlásení na krabičke – nikdy neposielajú, kľúč nevzniká.
#[cfg(not(target_pointer_width = "64"))]
fn s_kartou<R>(
    _disk: Option<&str>,
    _f: impl FnOnce(&mut Odosielac, &Path) -> Result<R, ChybaSpravy>,
) -> Result<R, ChybaSpravy> {
    Err(ChybaSpravy::Znova("len 64-bitové dosky".into()))
}

/// Pseudonym krabičky; kľúč prípadne načíta z karty alebo vytvorí. **Volať len so súhlasom človeka.**
pub fn pseudonym(disk: Option<&str>) -> Result<String, String> {
    if let Some(k) = ODOSIELAC.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return Ok(k.pseudonym().to_string());
    }
    s_kartou(disk, |k, _| Ok(k.pseudonym().to_string())).map_err(|e| match e {
        ChybaSpravy::Znova(e) => e,
        ChybaSpravy::Vynechat => String::new(),
    })
}

/// Zostaví riadok správy s ďalším číslom (číslo je už na karte). **Volať len so súhlasom človeka.**
pub fn zostav(disk: Option<&str>, text: &str, cas_utc: u64) -> Result<String, ChybaSpravy> {
    s_kartou(disk, |k, p| k.zostav(p, text, cas_utc))
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn docasny(meno: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("orchidea-h499-klic-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// **H499:** kľúč vznikne raz a ostáva; číslo správy je na karte skôr ako správa a po reštarte pokračuje aj
    /// s hodinami posunutými dozadu; bez zápisu na kartu správa nevznikne; poškodený kľúč je chyba a neprepíše sa.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI – súbory v dočasnom priečinku")]
    fn h499_kluc_a_cislo_na_karte() {
        let d = docasny("kluc");
        let (mut a, novy) = Odosielac::z_priecinka(&d).unwrap();
        assert!(novy);
        let na_karte = || std::fs::read_to_string(d.join(SUBOR_POCITADLA)).unwrap();
        let r1 = a.zostav(&d, "hlasenie=1\n", 1_798_800_000).unwrap();
        assert_eq!(na_karte(), "pocitadlo=1798800000\n");
        let r2 = a.zostav(&d, "hlasenie=1\n", 1_798_800_000).unwrap();
        assert_eq!(na_karte(), "pocitadlo=1798800001\n");
        assert_ne!(r1, r2);
        // reštart – ten istý kľúč, číslo pokračuje, aj keď hodiny idú pozadu
        let (mut b, novy) = Odosielac::z_priecinka(&d).unwrap();
        assert!(!novy && b.pseudonym() == a.pseudonym());
        let r3 = b.zostav(&d, "x", 1_000).unwrap();
        let s = a.kluc.desifruj(&r3).unwrap();
        assert_eq!((s.pocitadlo, s.text.as_str()), (1_798_800_002, "x"));
        // poškodené číslo nevadí – pokračuje sa od času
        std::fs::write(d.join(SUBOR_POCITADLA), [0u8; 64]).unwrap();
        let (mut c, _) = Odosielac::z_priecinka(&d).unwrap();
        let r = c.zostav(&d, "x", 1_798_900_000).unwrap();
        assert_eq!(a.kluc.desifruj(&r).unwrap().pocitadlo, 1_798_900_000);
        // text, ktorý sa poslať nedá, číslo neminie
        assert_eq!(c.zostav(&d, "", 1_798_900_000), Err(ChybaSpravy::Vynechat));
        let dlhy = "x".repeat(oh2::NAJVIAC_TEXT_B + 1);
        assert_eq!(c.zostav(&d, &dlhy, 1_798_900_000), Err(ChybaSpravy::Vynechat));
        assert_eq!(na_karte(), "pocitadlo=1798900000\n");
        // karta sa nedá zapísať – správa nevznikne
        assert!(matches!(c.zostav(&d.join("nie-je"), "x", 1_798_900_001), Err(ChybaSpravy::Znova(_))));
        // poškodený kľúč – chyba, súbor ostane
        let mut t = std::fs::read(d.join(SUBOR_KLUCA)).unwrap();
        let n = t.len();
        t[n - 40] ^= 1;
        std::fs::write(d.join(SUBOR_KLUCA), &t).unwrap();
        assert!(Odosielac::z_priecinka(&d).is_err());
        assert_eq!(std::fs::read(d.join(SUBOR_KLUCA)).unwrap(), t);
        let _ = std::fs::remove_dir_all(&d);
    }
}

//! **H460 2. fáza – uložená knižnica titulov S3 cez zberač: proces 1** (protokol [`sklenik_korene::kniznica_s3`]).
//! Proces TV (vlákno S3) a proces 1 si podávajú súbory v RAM ([`PRIECINOK_RUN`], 0700/0600 ako krajiny pôvodu):
//!
//! - `ziadost` (TV → proces 1): kľúč servera a účtu – proces 1 ho osolí kľúčom domácnosti, stiahne od zberača knižnicu
//!   po častiach a zapíše `prijate` (čas a obsah, alebo `nic` – zberač ju nemá, je starý alebo neodpovedá);
//! - `na-poslanie` (TV → proces 1): kľúč, čas knižnice a obsah – proces 1 ho nahrá zberaču po častiach a súbor zmaže.
//!
//! Do denníka len veľkosť – nikdy kľúč ani obsah.

use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sklenik_korene::kniznica_s3 as kk;
use sklenik_korene::zber::Sprava;

/// Priečinok výmeny s vláknom S3 (RAM).
pub const PRIECINOK_RUN: &str = "/run/sklenik/kniznica-s3";
pub const SUBOR_ZIADOSTI: &str = "ziadost";
pub const SUBOR_PRIJATE: &str = "prijate";
pub const SUBOR_NA_POSLANIE: &str = "na-poslanie";
/// Odpoveď „zberač knižnicu nedal“ v [`SUBOR_PRIJATE`].
pub const NIC: &[u8] = b"nic\n";
/// Rytmus otázok procesu 1 (len keď vlákno S3 niečo chce) a po chybe.
pub const KAZDYCH: Duration = Duration::from_secs(5);
const PO_CHYBE: Duration = Duration::from_secs(5 * 60);
const STARY_ZBERAC: Duration = Duration::from_secs(3600);

/// Čas ďalšej otázky procesu 1 a posledný riadok záznamu.
pub static DALSIA: Mutex<Option<Instant>> = Mutex::new(None);
pub static POSLEDNY_RIADOK: Mutex<String> = Mutex::new(String::new());

/// Chce vlákno S3 niečo od zberača? (jeden `stat` v pamäti)
pub fn treba(priecinok: &Path) -> bool {
    priecinok.join(SUBOR_ZIADOSTI).exists() || priecinok.join(SUBOR_NA_POSLANIE).exists()
}

/// Žiadosť vlákna S3 o stiahnutie: `kluc=<kľúč>`.
pub fn ziadost_text(kluc: &str) -> String {
    format!("kluc={kluc}\n")
}

/// Hlavička nahrávania: `kluc=`, `cas=` a za ňou obsah.
pub fn na_poslanie(kluc: &str, cas: u64, obsah: &[u8]) -> Vec<u8> {
    let mut v = format!("kluc={kluc}\ncas={cas}\n").into_bytes();
    v.extend_from_slice(obsah);
    v
}

fn pole<'a>(t: &'a [u8], k: &str) -> Option<&'a str> {
    t.split(|&b| b == b'\n').filter_map(|r| std::str::from_utf8(r).ok()).find_map(|r| r.strip_prefix(k))
}

fn stary(e: &str) -> bool {
    e.contains(sklenik_korene::zber::BEZ_ZNACKY) || e.contains("neznáma žiadosť")
}

/// Výsledok otázky procesu 1: čas do ďalšej a riadok záznamu.
#[derive(Debug, PartialEq, Eq)]
pub struct Vysledok {
    pub dalej: Duration,
    pub riadok: Option<String>,
}

/// **Proces 1:** vybaví žiadosť a nahrávanie vlákna S3 (`sol` = kľúč domácnosti; bez neho nič – o chvíľu znova).
pub fn vybav(
    poziadaj: &mut dyn FnMut(Sprava) -> Result<Vec<u8>, String>,
    identita: Sprava,
    sol: Option<[u8; 32]>,
    priecinok: &Path,
) -> Vysledok {
    let otazka = |dalej, riadok: Option<String>| Vysledok { dalej, riadok };
    let Some(sol) = sol else { return otazka(KAZDYCH, None) };
    let mut riadky = Vec::new();
    let mut dalej = KAZDYCH;
    // stiahnutie
    let ziadost = priecinok.join(SUBOR_ZIADOSTI);
    if let Ok(t) = std::fs::read(&ziadost) {
        let kluc = pole(&t, "kluc=").filter(|k| kk::platny_kluc(k)).map(|k| kk::osolene(&sol, k));
        let mut obsah = Vec::new();
        let mut vysledok: Option<u64> = None;
        if let Some(kluc) = kluc {
            let mut od = 0u64;
            loop {
                let z = kk::Ziadost { kluc: kluc.clone(), od, ..Default::default() };
                let r =
                    poziadaj(identita.clone().s("ziadost", kk::ZIADOST).s_obsahom(kk::ziadost_do_bajtov(&z)));
                match r.map(|b| kk::odpoved_z_bajtov(&b).map_err(str::to_string)).and_then(|x| x) {
                    Ok(kk::Odpoved::Cast { cas, celkom, dalej: d, data })
                        if d == od + data.len() as u64 && vysledok.is_none_or(|c| c == cas) =>
                    {
                        obsah.extend(data);
                        vysledok = Some(cas);
                        od = d;
                        if d >= celkom {
                            break;
                        }
                    }
                    Err(e) if stary(&e) => {
                        dalej = STARY_ZBERAC;
                        vysledok = None;
                        break;
                    }
                    Err(_) => {
                        dalej = PO_CHYBE;
                        vysledok = None;
                        break;
                    }
                    _ => {
                        vysledok = None;
                        break;
                    }
                }
            }
        }
        let zapis = match vysledok {
            Some(cas) => {
                riadky.push(format!("knižnica S3 zo zberača: {} B", obsah.len()));
                kk::subor_do_bajtov(cas, &obsah)
            }
            None => NIC.to_vec(),
        };
        if crate::s3_krajiny::zapis_run(priecinok, SUBOR_PRIJATE, &zapis).is_ok() {
            let _ = std::fs::remove_file(&ziadost);
        }
    }
    // nahrávanie
    let subor = priecinok.join(SUBOR_NA_POSLANIE);
    if let Ok(t) = std::fs::read(&subor) {
        let kluc = pole(&t, "kluc=").filter(|k| kk::platny_kluc(k)).map(|k| kk::osolene(&sol, k));
        let cas = pole(&t, "cas=").and_then(|c| c.parse::<u64>().ok());
        let obsah = t.splitn(3, |&b| b == b'\n').nth(2).unwrap_or_default();
        let (Some(kluc), Some(cas)) = (kluc, cas) else {
            let _ = std::fs::remove_file(&subor);
            return otazka(dalej, riadky.pop());
        };
        let celkom = obsah.len() as u64;
        let mut od = 0usize;
        let mut ok = celkom > 0 && obsah.len() <= kk::NAJVIAC;
        while ok && od < obsah.len() {
            let po = (od + kk::CAST).min(obsah.len());
            let z = kk::Ziadost {
                kluc: kluc.clone(),
                od: od as u64,
                nahraj: Some((cas, celkom)),
                data: obsah[od..po].to_vec(),
            };
            match poziadaj(identita.clone().s("ziadost", kk::ZIADOST).s_obsahom(kk::ziadost_do_bajtov(&z))) {
                Ok(b) if kk::odpoved_z_bajtov(&b) == Ok(kk::Odpoved::Prijate) => od = po,
                Err(e) if stary(&e) => {
                    dalej = STARY_ZBERAC;
                    ok = false;
                }
                _ => {
                    dalej = PO_CHYBE;
                    ok = false;
                }
            }
        }
        if ok {
            riadky.push(format!("knižnica S3 zberaču: {celkom} B"));
        }
        // nahrané alebo starý zberač – žiadosť preč; inak znova po odklade
        if ok || dalej == STARY_ZBERAC || celkom == 0 {
            let _ = std::fs::remove_file(&subor);
        }
    }
    otazka(dalej, (!riadky.is_empty()).then(|| riadky.join(" · ")))
}

#[cfg(test)]
pub mod skusky {
    use super::*;

    /// Simulovaný zberač v pamäti (rovnaká logika ako `sklenik/zberac` – časti, len novšia prepíše): (kľúč → (čas,
    /// obsah)), dočasné skladanie, počet požiadaviek.
    #[derive(Default)]
    pub struct Zberac {
        pub ulozene: std::collections::HashMap<String, (u64, Vec<u8>)>,
        skladane: std::collections::HashMap<String, Vec<u8>>,
        pub poziadaviek: usize,
    }

    impl Zberac {
        pub fn poziadaj(&mut self, s: Sprava) -> Result<Vec<u8>, String> {
            self.poziadaviek += 1;
            let z = kk::ziadost_z_bajtov(&s.obsah).map_err(str::to_string)?;
            let o = match z.nahraj {
                None => {
                    let subor = self.ulozene.get(&z.kluc).map(|(c, o)| kk::subor_do_bajtov(*c, o));
                    kk::odpoved_zo_suboru(subor.as_deref(), &z)
                }
                Some((cas, celkom)) => {
                    let v = self.skladane.entry(z.kluc.clone()).or_default();
                    if z.od == 0 {
                        v.clear();
                    }
                    if v.len() as u64 != z.od {
                        return Err("zlý posun".into());
                    }
                    v.extend(&z.data);
                    if v.len() as u64 == celkom && self.ulozene.get(&z.kluc).is_none_or(|(c, _)| *c < cas) {
                        let o = v.clone();
                        self.ulozene.insert(z.kluc.clone(), (cas, o));
                    }
                    kk::Odpoved::Prijate
                }
            };
            Ok(kk::odpoved_do_bajtov(&o))
        }
    }

    #[test]
    fn h460_nahraj_a_stiahni_cez_proces_1() {
        let d = std::env::temp_dir().join(format!("kniznica-zberaca-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut zb = Zberac::default();
        let sol = Some([3u8; 32]);
        let kluc = kk::kluc("0123456789abcdef", "ucet");
        // bez knižnice na zberači: „nic“
        crate::s3_krajiny::zapis_run(&d, SUBOR_ZIADOSTI, ziadost_text(&kluc).as_bytes()).unwrap();
        vybav(&mut |s| zb.poziadaj(s), Sprava::nova(), sol, &d);
        assert_eq!(std::fs::read(d.join(SUBOR_PRIJATE)).unwrap(), NIC);
        assert!(!treba(&d));
        // nahrávanie po častiach
        let obsah = vec![b'k'; kk::CAST * 2 + 7];
        crate::s3_krajiny::zapis_run(&d, SUBOR_NA_POSLANIE, &na_poslanie(&kluc, 500, &obsah)).unwrap();
        let o = vybav(&mut |s| zb.poziadaj(s), Sprava::nova(), sol, &d);
        assert!(o.riadok.unwrap().contains("zberaču"));
        assert!(!d.join(SUBOR_NA_POSLANIE).exists());
        assert_eq!(zb.ulozene.len(), 1);
        assert!(!zb.ulozene.contains_key(&kluc), "kľúč na zberači je osolený");
        // stiahnutie
        crate::s3_krajiny::zapis_run(&d, SUBOR_ZIADOSTI, ziadost_text(&kluc).as_bytes()).unwrap();
        vybav(&mut |s| zb.poziadaj(s), Sprava::nova(), sol, &d);
        let b = std::fs::read(d.join(SUBOR_PRIJATE)).unwrap();
        assert_eq!(kk::subor_z_bajtov(&b), Some((500, &obsah[..])));
        // zberač neodpovedá → „nic“ a odklad
        crate::s3_krajiny::zapis_run(&d, SUBOR_ZIADOSTI, ziadost_text(&kluc).as_bytes()).unwrap();
        let o = vybav(&mut |_| Err("sieť".into()), Sprava::nova(), sol, &d);
        assert_eq!(o.dalej, PO_CHYBE);
        assert_eq!(std::fs::read(d.join(SUBOR_PRIJATE)).unwrap(), NIC);
        let _ = std::fs::remove_dir_all(&d);
    }
}

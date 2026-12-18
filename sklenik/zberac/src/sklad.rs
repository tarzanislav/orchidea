//! Sklad meraní – priečinok MERANIA na počítači vlastníka (R247).
//!
//! ```text
//! MERANIA\
//!   _prehlad.txt                          ← riadok na každý začiatok a koniec merania
//!   _zariadenia.txt                       ← zoznam zariadení (HERBÁR, R254): číslo | MAC | názov
//!   01 ODROID C4 (00-1e-06-00-00-01)\     ← zariadenie podľa MAC adresy siete LAN (R254)
//!     2026-11-27 17-06 f5cd597\           ← jedno meranie = jeden štart krabičky (+ „ – meno“ zo Zapisovača)
//!       01-Hardkernel-ODROID-C4-SD.txt    ← záznamy presne ako na karte (pripájajú sa)
//!       HOTOVE.txt                        ← meranie dobehlo (HOTOVÉ na krabičke)
//!       .beh, .prijate                    ← identita štartu a prijaté záznamy (opakovaný prenos sa nezdvojí)
//! ```
//!
//! Krabička bez MAC adresy (bez siete LAN) dostane priečinok podľa modelu a mena alebo sériového čísla.

use sklenik_korene::zber::Sprava;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Súbor prehľadu v koreni priečinka MERANIA.
pub const PREHLAD: &str = "_prehlad.txt";
/// Spotreba limitu (zapisuje ju vlastník v okne zberača pre vlákno A) – v koreni MERANIA, **len na tomto PC**:
/// synchronizácia ju neprenáša na server ani späť.
pub const SPOTREBA_LIMITU: &str = "_spotreba-limitu.txt";

/// Čas pre mená priečinkov a prehľad (rok, mesiac, deň, hodina, minúta, sekunda).
pub type Cas = (i32, u32, u32, u32, u32, u32);

#[derive(Debug)]
pub struct Sklad {
    pub koren: PathBuf,
    /// R254: zoznam zariadení (HERBÁR) – stále čísla a názvy podľa MAC adresy.
    pub zoznam: crate::zoznam::Zoznam,
    /// **H327:** sklad servera zberača (`--server`) – len on smie pri zlučovaní zdvojených priečinkov odstrániť
    /// rovnaké kópie (rozhodnutie vlastníka 29. 11. 2026); na PC sa v priečinku meraní nemaže nič.
    server: bool,
}

/// Malé písmená, číslice a pomlčky (model „Hardkernel ODROID-C4“ → `hardkernel-odroid-c4`).
pub fn slug(t: &str) -> String {
    let mut v = String::new();
    for c in t.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            v.push(c);
        } else if !v.ends_with('-') && !v.is_empty() {
            v.push('-');
        }
    }
    while v.ends_with('-') {
        v.pop();
    }
    if v.is_empty() { "zariadenie".into() } else { v.chars().take(48).collect() }
}

/// Meno súboru alebo priečinka bezpečné vo Windows (bez ciest, rezervovaných znakov a koncových bodiek).
pub fn bezpecne_meno(t: &str) -> String {
    let posledne = t.rsplit(['/', '\\']).next().unwrap_or("");
    let mut v: String = posledne
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| if "<>:\"|?*".contains(c) { '_' } else { c })
        .take(100)
        .collect();
    while v.ends_with(['.', ' ']) {
        v.pop();
    }
    while v.starts_with('.') {
        v.remove(0);
    }
    if v.is_empty() { "subor.txt".into() } else { v }
}

pub fn cas_text(c: Cas) -> String {
    format!("{:04}-{:02}-{:02} {:02}:{:02}", c.0, c.1, c.2, c.3, c.4)
}

impl Sklad {
    /// Sklad zberača na PC – v priečinku meraní sa nič nemaže (skúšky; zberač volá [`Sklad::pre`]).
    #[cfg(test)]
    pub fn novy(koren: impl Into<PathBuf>) -> io::Result<Sklad> {
        Sklad::pre(koren, false)
    }

    /// Sklad pre PC (`server` = `false`) alebo pre server zberača (`true` – smie zlúčiť zdvojené priečinky aj
    /// s odstránením rovnakých kópií).
    pub fn pre(koren: impl Into<PathBuf>, server: bool) -> io::Result<Sklad> {
        let koren = koren.into();
        fs::create_dir_all(&koren)?;
        let zoznam = crate::zoznam::Zoznam::otvor(&koren)?;
        let sklad = Sklad { koren, zoznam, server };
        sklad.premenuj_podla_zoznamu();
        Ok(sklad)
    }

    /// R254: staré priečinky zariadení `model (aa_bb_cc_dd_ee_ff)` (R247) premenuje na `01 názov (aa-bb-…)`.
    /// Vráti počet premenovaných.
    pub fn premenuj_podla_zoznamu(&self) -> usize {
        premenuj(&self.koren, &self.zoznam.polozky(), self.server)
    }

    /// MAC adresa krabičky zo správy: pole `mac` (R254), staršie karty ju posielali ako `id` (bez sériového čísla).
    fn mac_spravy(s: &Sprava) -> Option<String> {
        s.pole("mac").and_then(crate::zoznam::mac).or_else(|| s.pole("id").and_then(crate::zoznam::mac))
    }

    /// Priečinok zariadenia podľa správy (R254: podľa zoznamu zariadení, nové zariadenie sa doň pridá).
    /// Vráti (cesta, nové zariadenie v zozname?).
    pub fn priecinok_zariadenia(
        &self,
        s: &Sprava,
    ) -> io::Result<(PathBuf, Option<crate::zoznam::Zariadenie>)> {
        let model = s.pole("zariadenie").unwrap_or("zariadenie");
        if let Some(mac) = Self::mac_spravy(s) {
            let (zar, nove) = self.zoznam.najdi_alebo_pridaj(&mac, model)?;
            let cesta = self.koren.join(zar.priecinok());
            if !cesta.exists() {
                self.premenuj_podla_zoznamu();
            }
            return Ok((cesta, nove.then_some(zar)));
        }
        // R258: bez MAC – podľa sériového čísla v zozname
        if let Some(ser) = s.pole("id").and_then(crate::zoznam::seriove)
            && let Some(zar) =
                self.zoznam.polozky().into_iter().find(|p| p.seriove.as_deref() == Some(ser.as_str()))
        {
            let cesta = self.koren.join(zar.priecinok());
            if !cesta.exists() {
                self.premenuj_podla_zoznamu();
            }
            return Ok((cesta, None));
        }
        let kto =
            s.pole("meno").filter(|m| !m.is_empty() && *m != "–").or(s.pole("id")).unwrap_or("bez mena");
        Ok((self.koren.join(bezpecne_meno(&format!("{} ({kto})", slug(model)))), None))
    }

    /// Priečinok merania (jeden štart krabičky) – existujúci podľa `.beh`, inak nový. Vráti (cesta, nový?).
    fn priecinok_merania(
        &self,
        s: &Sprava,
        teraz: Cas,
    ) -> io::Result<(PathBuf, bool, Option<crate::zoznam::Zariadenie>)> {
        let (zar, nove_zariadenie) = self.priecinok_zariadenia(s)?;
        fs::create_dir_all(&zar)?;
        let beh = s.pole("beh").unwrap_or("").trim().to_string();
        if !beh.is_empty() {
            for z in fs::read_dir(&zar)?.flatten() {
                if fs::read_to_string(z.path().join(".beh")).is_ok_and(|t| t.trim() == beh) {
                    return Ok((z.path(), false, nove_zariadenie));
                }
            }
        }
        let verzia = bezpecne_meno(s.pole("verzia").unwrap_or("?"));
        // R254: meno zo Zapisovača = poznámka k meraniu (napr. „ventilátor“) – zariadenie určuje MAC adresa
        let poznamka = s
            .pole("meno")
            .map(str::trim)
            .filter(|m| !m.is_empty() && *m != "–")
            .map(|m| format!(" – {}", bezpecne_meno(m)))
            .unwrap_or_default();
        let zaklad = format!(
            "{:04}-{:02}-{:02} {:02}-{:02} {verzia}{poznamka}",
            teraz.0, teraz.1, teraz.2, teraz.3, teraz.4
        );
        let mut cesta = zar.join(&zaklad);
        let mut i = 2;
        while cesta.exists() {
            cesta = zar.join(format!("{zaklad} ({i})"));
            i += 1;
        }
        fs::create_dir_all(&cesta)?;
        fs::write(cesta.join(".beh"), format!("{beh}\n"))?;
        Ok((cesta, true, nove_zariadenie))
    }

    /// R264: kto poslal správu – meno priečinka zariadenia (napr. „02 X96 Max Plus (46-00-00-00-00-02)“).
    pub fn kto(&self, s: &Sprava) -> String {
        self.priecinok_zariadenia(s)
            .ok()
            .and_then(|(p, _)| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_else(|| s.pole("zariadenie").unwrap_or("krabička").to_string())
    }

    /// R264: riadok do prehľadu (`_prehlad.txt`) – udalosti aktualizácie.
    pub fn zapis_do_prehladu(&self, riadok: &str) -> io::Result<()> {
        self.do_prehladu(riadok)
    }

    fn do_prehladu(&self, riadok: &str) -> io::Result<()> {
        let mut f = fs::OpenOptions::new().create(true).append(true).open(self.koren.join(PREHLAD))?;
        f.write_all(riadok.as_bytes())?;
        f.write_all(b"\r\n")
    }

    /// Prijme správu krabičky: pripojí záznam do súboru merania (raz – opakovaný prenos sa nezdvojí) a pri
    /// konci merania zapíše HOTOVE.txt a riadok do prehľadu. Vráti cestu priečinka merania a popis pre okno.
    pub fn prijmi(&self, s: &Sprava, teraz: Cas) -> io::Result<(PathBuf, String)> {
        let (meranie, nove, nove_zariadenie) = self.priecinok_merania(s, teraz)?;
        if let Some(z) = &nove_zariadenie {
            self.do_prehladu(&format!(
                "{} · nové zariadenie č. {} · {} · MAC {} (zoznam {})",
                cas_text(teraz),
                z.cislo,
                z.nazov,
                z.mac,
                crate::zoznam::SUBOR
            ))?;
        }
        let zar = meranie
            .parent()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let relativna = meranie.strip_prefix(&self.koren).unwrap_or(&meranie).display().to_string();
        let verzia = s.pole("verzia").unwrap_or("?");
        if nove {
            self.do_prehladu(&format!("{} · {zar} · {verzia} · začiatok · {relativna}", cas_text(teraz)))?;
        }
        let kluc = s.pole("zaznam").unwrap_or("").to_string();
        let prijate_cesta = meranie.join(".prijate");
        let prijate = fs::read_to_string(&prijate_cesta).unwrap_or_default();
        let uz_bolo = !kluc.is_empty() && prijate.lines().any(|r| r == kluc);
        let mut popis = String::new();
        if !uz_bolo {
            if !s.obsah.is_empty() {
                let subor = bezpecne_meno(s.pole("subor").unwrap_or("zaznamy.txt"));
                let mut f = fs::OpenOptions::new().create(true).append(true).open(meranie.join(&subor))?;
                f.write_all(&s.obsah)?;
                f.sync_all()?;
                popis = format!("{} kB do {subor}", s.obsah.len().div_ceil(1024));
            }
            if !kluc.is_empty() {
                let mut f = fs::OpenOptions::new().create(true).append(true).open(&prijate_cesta)?;
                writeln!(f, "{kluc}")?;
            }
        } else {
            popis = "už prijaté".into();
        }
        if s.pole("stav") == Some("hotove") && !meranie.join("HOTOVE.txt").exists() {
            fs::write(
                meranie.join("HOTOVE.txt"),
                format!("meranie dobehlo (HOTOVÉ) {}\r\n", cas_text(teraz)),
            )?;
            self.do_prehladu(&format!("{} · {zar} · {verzia} · HOTOVÉ · {relativna}", cas_text(teraz)))?;
            popis = if popis.is_empty() { "HOTOVÉ".into() } else { format!("{popis} · HOTOVÉ") };
        }
        if let Some(z) = &nove_zariadenie {
            popis = format!(
                "nové zariadenie č. {} – pridané do zoznamu {} · {popis}",
                z.cislo,
                crate::zoznam::SUBOR
            );
        }
        Ok((meranie, format!("{zar} · {} · {popis}", s.pole("zaznam").unwrap_or("správa"))))
    }
}

/// Presunie obsah zdvojeného priečinka `z` do správneho `ciel` bez prepisovania: čo v cieli chýba, presunie; zhodné
/// priečinky zlúči. Súbor s iným obsahom ostane na mieste.
///
/// **Rozhodnutie vlastníka 29. 11. 2026, 10:23 („nech zdvojené adresáre zmaže server“) – jediná výnimka z pravidla
/// „v ZBER_MERANI sa nič nemaže“, a platí len pre server (`smie_mazat`):** súbor, ktorý je v cieli bajt po bajte
/// rovnaký, sa zo zdvojeného priečinka odstráni (dáta ostávajú v správnom priečinku) a prázdny zdvojený priečinok
/// zmizne. **H327:** na PC (`smie_mazat` = `false`) sa nič neodstráni – rovnaká kópia aj prázdny priečinok ostanú
/// (predtým mazal aj zberač na PC, hoci výnimku dostal len server). Platí len pre zdvojené priečinky známych
/// krabičiek ([`premenuj`]), nič iné.
fn zluc_priecinok(z: &Path, ciel: &Path, smie_mazat: bool) -> bool {
    let mut presunute = false;
    for e in fs::read_dir(z).into_iter().flatten().flatten() {
        let (zdroj, kam) = (e.path(), ciel.join(e.file_name()));
        if !kam.exists() {
            presunute |= fs::rename(&zdroj, &kam).is_ok();
        } else if zdroj.is_dir() && kam.is_dir() {
            presunute |= zluc_priecinok(&zdroj, &kam, smie_mazat);
        } else if smie_mazat && zdroj.is_file() && kam.is_file() && rovnaky_obsah(&zdroj, &kam) {
            presunute |= fs::remove_file(&zdroj).is_ok();
        }
    }
    if smie_mazat {
        // len prázdny priečinok (remove_dir neprázdny neodstráni)
        let _ = fs::remove_dir(z);
    }
    presunute
}

/// Majú dva súbory rovnaký obsah (dĺžka, potom bajt po bajte)?
fn rovnaky_obsah(a: &Path, b: &Path) -> bool {
    let (Ok(ma), Ok(mb)) = (fs::metadata(a), fs::metadata(b)) else { return false };
    ma.len() == mb.len() && matches!((fs::read(a), fs::read(b)), (Ok(x), Ok(y)) if x == y)
}

/// Zariadenie zo zoznamu, ktorému patrí priečinok s menom `… (adresa)` – podľa MAC (R254) alebo sériového čísla (R258).
fn zariadenie_priecinka<'a>(
    meno: &str,
    polozky: &'a [crate::zoznam::Zariadenie],
) -> Option<&'a crate::zoznam::Zariadenie> {
    let vnutri = meno.strip_suffix(')').and_then(|m| m.rsplit_once('(')).map(|(_, v)| v)?;
    match (crate::zoznam::mac(vnutri), crate::zoznam::seriove(vnutri)) {
        (Some(mac), _) => polozky.iter().find(|p| p.mac == mac),
        (None, Some(s)) => polozky.iter().find(|p| p.seriove.as_deref() == Some(s.as_str())),
        _ => None,
    }
}

/// Je cesta (oddeľovač `/`) v **zdvojenom priečinku** krabičky – priečinok známej krabičky s iným číslom alebo
/// názvom, než má zoznam zariadení (29. 11. 2026: server v noci očísloval krabičky sám)? Synchronizácia taký
/// priečinok neprenáša ani jedným smerom – po zmazaní vlastníkom sa už nevráti a nič sa nemaže.
pub fn zdvojeny(cesta: &str, polozky: &[crate::zoznam::Zariadenie]) -> bool {
    let Some((prvy, _)) = cesta.split_once('/') else { return false };
    zariadenie_priecinka(prvy, polozky).is_some_and(|z| z.priecinok() != prvy)
}

/// R254: priečinky zariadení podľa zoznamu – starý tvar (R247), iné číslo alebo názov (A11: server očísloval krabičky
/// skôr, než dostal zoznam z PC) sa premenuje na `01 názov (aa-bb-…)`; ak cieľ už je, obsah sa zlúči.
/// `smie_mazat` = beží server zberača ([`zluc_priecinok`], H327); premenovanie a presun nič nemažú.
pub fn premenuj(koren: &Path, polozky: &[crate::zoznam::Zariadenie], smie_mazat: bool) -> usize {
    let mut n = 0;
    for z in fs::read_dir(koren).into_iter().flatten().flatten() {
        let meno = z.file_name().to_string_lossy().to_string();
        let Some(zar) = zariadenie_priecinka(&meno, polozky) else { continue };
        let nove = koren.join(zar.priecinok());
        if !z.path().is_dir() || z.path() == nove {
            continue;
        }
        if !nove.exists() {
            n += usize::from(fs::rename(z.path(), &nove).is_ok());
        } else if zluc_priecinok(&z.path(), &nove, smie_mazat) {
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Dočasný priečinok skúšky – vo WebAssembly (WASI) v pracovnom priečinku (temp_dir a process::id tam nie sú).
    fn docasny(meno: &str) -> std::path::PathBuf {
        let zaklad =
            if cfg!(target_family = "wasm") { std::path::PathBuf::from(".") } else { std::env::temp_dir() };
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let d = zaklad.join(format!("orchidea-{meno}-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn sprava(zaznam: &str, obsah: &str) -> Sprava {
        Sprava::nova()
            .s("zariadenie", "Hardkernel ODROID-C4")
            .s("meno", "odroid-tv")
            .s("id", "00:1e:06:00:00:01")
            .s("verzia", "f5cd597")
            .s("beh", "b0a1-77")
            .s("subor", "01-Hardkernel-ODROID-C4-SD.txt")
            .s("zaznam", zaznam)
            .s_obsahom(obsah.as_bytes().to_vec())
    }

    #[test]
    fn priecinok_s_inym_cislom_sa_zluci_podla_zoznamu() {
        let d = docasny("zluc");
        let zle = d.join("01 Amediatech X96 Max Plus (46-00-00-00-00-02)");
        let dobre = d.join("02 X96 Max Plus (46-00-00-00-00-02)");
        fs::create_dir_all(zle.join("2026-11-29 00-05 63feb51")).unwrap();
        fs::create_dir_all(zle.join("2026-11-28 12-00 a5036cc")).unwrap();
        fs::create_dir_all(dobre.join("2026-11-28 12-00 a5036cc")).unwrap();
        fs::write(zle.join("2026-11-29 00-05 63feb51/12.txt"), "nove").unwrap();
        fs::write(zle.join("2026-11-28 12-00 a5036cc/a.txt"), "server").unwrap();
        fs::write(zle.join("2026-11-28 12-00 a5036cc/b.txt"), "len server").unwrap();
        fs::write(dobre.join("2026-11-28 12-00 a5036cc/a.txt"), "pc").unwrap();
        let zoznam = crate::zoznam::citaj("2 | 46:00:00:00:00:02 | X96 Max Plus\n");
        assert_eq!(premenuj(&d, &zoznam, true), 1);
        assert_eq!(fs::read_to_string(dobre.join("2026-11-29 00-05 63feb51/12.txt")).unwrap(), "nove");
        assert_eq!(fs::read_to_string(dobre.join("2026-11-28 12-00 a5036cc/b.txt")).unwrap(), "len server");
        assert_eq!(
            fs::read_to_string(dobre.join("2026-11-28 12-00 a5036cc/a.txt")).unwrap(),
            "pc",
            "neprepísané"
        );
        assert_eq!(
            fs::read_to_string(zle.join("2026-11-28 12-00 a5036cc/a.txt")).unwrap(),
            "server",
            "iný obsah ostal"
        );
        // synchronizácia zdvojený priečinok obchádza
        assert!(zdvojeny(
            "01 Amediatech X96 Max Plus (46-00-00-00-00-02)/2026-11-28 12-00 a5036cc/a.txt",
            &zoznam
        ));
        // rozhodnutie vlastníka 29. 11. 10:23: rovnaká kópia zo zdvojeného priečinka zmizne, potom aj priečinok;
        // dáta ostanú v správnom priečinku
        fs::write(zle.join("2026-11-28 12-00 a5036cc/a.txt"), "pc").unwrap();
        // H327: zberač na PC nič nemaže – rovnaká kópia aj zdvojený priečinok ostanú
        premenuj(&d, &zoznam, false);
        assert_eq!(
            fs::read_to_string(zle.join("2026-11-28 12-00 a5036cc/a.txt")).unwrap(),
            "pc",
            "PC rovnakú kópiu nezmazalo"
        );
        // server (výnimka vlastníka) áno
        premenuj(&d, &zoznam, true);
        assert!(!zle.exists(), "zdvojený priečinok s rovnakými kópiami zmizol");
        assert_eq!(fs::read_to_string(dobre.join("2026-11-28 12-00 a5036cc/a.txt")).unwrap(), "pc");
        assert!(!zdvojeny("02 X96 Max Plus (46-00-00-00-00-02)/2026-11-28 12-00 a5036cc/a.txt", &zoznam));
        assert!(
            !zdvojeny("09 Neznáma krabička (46-00-00-00-00-09)/x.txt", &zoznam),
            "neznáma krabička sa prenáša"
        );
        assert!(!zdvojeny("_dennik-zberaca.txt", &zoznam));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn mena_su_bezpecne() {
        assert_eq!(slug("Hardkernel ODROID-C4"), "hardkernel-odroid-c4");
        assert_eq!(slug("Raspberry Pi 3 Model B Plus Rev 1.3"), "raspberry-pi-3-model-b-plus-rev-1-3");
        assert_eq!(bezpecne_meno("../../Windows/system32"), "system32");
        assert_eq!(bezpecne_meno("a:b*c?.txt. "), "a_b_c_.txt");
        assert_eq!(bezpecne_meno(".."), "subor.txt");
    }

    #[test]
    fn zaznamy_jedneho_merania_v_jednom_priecinku_bez_zdvojenia() {
        let d = docasny("zaznamy");
        let sk = Sklad::novy(&d).unwrap();
        let t = (2026, 11, 27, 17, 6, 0);
        let (m1, _) = sk.prijmi(&sprava("0", "záznam 0\n"), t).unwrap();
        let (m2, _) = sk.prijmi(&sprava("3", "záznam 3\n"), (2026, 11, 27, 17, 9, 0)).unwrap();
        let (m3, popis) = sk.prijmi(&sprava("3", "záznam 3\n"), t).unwrap();
        assert_eq!(m1, m2);
        assert_eq!(m1, m3);
        assert!(popis.contains("už prijaté"));
        assert!(
            m1.ends_with("01 ODROID C4 (00-1e-06-00-00-01)/2026-11-27 17-06 f5cd597 – odroid-tv"),
            "{}",
            m1.display()
        );
        let text = fs::read_to_string(m1.join("01-Hardkernel-ODROID-C4-SD.txt")).unwrap();
        assert_eq!(text, "záznam 0\nzáznam 3\n");
        // koniec merania
        let (_, popis) = sk.prijmi(&sprava("hotove", "").s("stav", "hotove"), t).unwrap();
        assert!(popis.contains("HOTOVÉ"));
        assert!(m1.join("HOTOVE.txt").exists());
        let prehlad = fs::read_to_string(d.join(PREHLAD)).unwrap();
        assert_eq!(prehlad.lines().count(), 2, "{prehlad}");
        assert!(prehlad.contains("· začiatok ·") && prehlad.contains("· HOTOVÉ ·"));
        // nový štart = nové meranie
        let mut s = sprava("0", "druhý štart\n");
        s.polia.retain(|(k, _)| k != "beh");
        let s = s.s("beh", "c2-88");
        let (m4, _) = sk.prijmi(&s, t).unwrap();
        assert_ne!(m4, m1);
        assert!(m4.to_string_lossy().ends_with("f5cd597 – odroid-tv (2)"), "{}", m4.display());
        let _ = fs::remove_dir_all(&d);
    }

    /// R254: zoznam zariadení – starý priečinok (R247) sa premenuje, nové zariadenie dostane ďalšie číslo,
    /// prepísaný názov v zozname platí hneď, krabička bez MAC adresy ostane pri mene modelu.
    #[test]
    fn r254_zoznam_zariadeni() {
        let d = docasny("herbar");
        fs::create_dir_all(
            d.join("amediatech-x96-max-plus (46_00_00_00_00_02)").join("2026-11-27 18-33 680ce01"),
        )
        .unwrap();
        let sk = Sklad::novy(&d).unwrap();
        assert!(d.join("02 X96 Max Plus (46-00-00-00-00-02)").join("2026-11-27 18-33 680ce01").is_dir());
        assert!(!d.join("amediatech-x96-max-plus (46_00_00_00_00_02)").exists());
        assert_eq!(sk.zoznam.polozky().len(), 6);
        let t = (2026, 11, 27, 19, 0, 0);
        // RPi 3 B+ s kovovým chladičem – nová karta posiela pole mac, id je sériové číslo
        let rpi = |zaznam: &str| {
            Sprava::nova()
                .s("zariadenie", "Raspberry Pi 3 Model B Plus Rev 1.4")
                .s("meno", "ventilátor")
                .s("id", "0000000000000300")
                .s("mac", "b8:27:eb:00:00:03")
                .s("verzia", "7d426ee")
                .s("beh", "rpi-1")
                .s("zaznam", zaznam)
                .s_obsahom(b"z\n".to_vec())
        };
        let (m, popis) = sk.prijmi(&rpi("0"), t).unwrap();
        assert!(m.ends_with(
            "03 RPi 3 B+ kovový chladič (b8-27-eb-00-00-03)/2026-11-27 19-00 7d426ee – ventilátor"
        ));
        assert!(!popis.contains("nové zariadenie"), "{popis}");
        // neznáme zariadenie → č. 7, názov podľa modelu, riadok v prehľade
        let nove = Sprava::nova()
            .s("zariadenie", "Raspberry Pi 4 Model B Rev 1.5")
            .s("mac", "DC:A6:32:01:02:03")
            .s("verzia", "7d426ee")
            .s("beh", "rpi4-1")
            .s("zaznam", "0")
            .s_obsahom(b"z\n".to_vec());
        let (m7, popis) = sk.prijmi(&nove, t).unwrap();
        assert!(popis.contains("nové zariadenie č. 7"), "{popis}");
        assert!(m7.parent().unwrap().ends_with("07 Raspberry Pi 4 Model B Rev 1.5 (dc-a6-32-01-02-03)"));
        assert!(fs::read_to_string(d.join(PREHLAD)).unwrap().contains("nové zariadenie č. 7"));
        // vlastník prepíše názov v zozname – priečinok zariadenia sa pri ďalšej správe premenuje
        let zoznam = fs::read_to_string(d.join(crate::zoznam::SUBOR)).unwrap();
        fs::write(
            d.join(crate::zoznam::SUBOR),
            zoznam.replace("Raspberry Pi 4 Model B Rev 1.5", "RPi 4 v kuchyni"),
        )
        .unwrap();
        let (m7b, _) = sk.prijmi(&nove.clone().s("beh", "rpi4-2"), t).unwrap();
        assert!(
            m7b.parent().unwrap().ends_with("07 RPi 4 v kuchyni (dc-a6-32-01-02-03)"),
            "{}",
            m7b.display()
        );
        // bez MAC adresy (len Wi-Fi) – meno modelu a sériové číslo
        let bez = Sprava::nova()
            .s("zariadenie", "Raspberry Pi Zero 2 W Rev 1.0")
            .s("id", "00000000abcdef01")
            .s("verzia", "7d426ee")
            .s("beh", "zero-1")
            .s("zaznam", "0")
            .s_obsahom(b"z\n".to_vec());
        let (mz, _) = sk.prijmi(&bez, t).unwrap();
        assert!(mz.parent().unwrap().ends_with("raspberry-pi-zero-2-w-rev-1-0 (00000000abcdef01)"));
        let _ = fs::remove_dir_all(&d);
    }

    /// R258: zoznam zo zberača R254 (bez sériových čísel) dostane sériové čísla zo základu bez zmeny názvov;
    /// priečinok RPi podľa sériového čísla (beh 27. 11., správy bez MAC) sa premenuje na zariadenie zo zoznamu
    /// a nová správa bez MAC ide tiež doň.
    #[test]
    fn r258_seriove_cisla() {
        let d = docasny("seriove");
        fs::create_dir_all(&d).unwrap();
        fs::write(
            d.join(crate::zoznam::SUBOR),
            "# môj zoznam\r\n1 | 00:1e:06:00:00:01 | ODROID C4\r\n3 | b8:27:eb:00:00:03 | RPi 3 B+ kovový chladič\r\n\
             4 | b8:27:eb:00:00:04 | Moja plastová\r\n",
        )
        .unwrap();
        let stary =
            d.join("raspberry-pi-3-model-b-plus-rev-1-4 (00000000d7000003)").join("2026-11-27 20-52 85092ea");
        fs::create_dir_all(&stary).unwrap();
        let sk = Sklad::novy(&d).unwrap();
        let text = fs::read_to_string(d.join(crate::zoznam::SUBOR)).unwrap();
        assert!(text.starts_with("# môj zoznam"), "{text}");
        assert!(
            text.contains("3 | b8:27:eb:00:00:03 | RPi 3 B+ kovový chladič | 00000000d7000003"),
            "{text}"
        );
        assert!(
            text.contains("4 | b8:27:eb:00:00:04 | Moja plastová | 0000000029000004"),
            "vlastný názov: {text}"
        );
        assert!(text.contains("6 | 2c:cf:67:00:00:06 | RPi 5 | 1661000000000006"), "{text}");
        assert!(
            d.join("03 RPi 3 B+ kovový chladič (b8-27-eb-00-00-03)")
                .join("2026-11-27 20-52 85092ea")
                .is_dir()
        );
        // druhé otvorenie nič nemení (sériové čísla už sú)
        let _ = Sklad::novy(&d).unwrap();
        assert_eq!(fs::read_to_string(d.join(crate::zoznam::SUBOR)).unwrap(), text);
        // správa bez MAC (karta 85092ea) – podľa sériového čísla
        let bez_mac = Sprava::nova()
            .s("zariadenie", "Raspberry Pi 3 Model B Plus Rev 1.3")
            .s("id", "0000000029000004")
            .s("mac", "")
            .s("verzia", "85092ea")
            .s("beh", "rpi3p-1")
            .s("zaznam", "0")
            .s_obsahom(b"z\n".to_vec());
        let (m, _) = sk.prijmi(&bez_mac, (2026, 11, 27, 20, 56, 0)).unwrap();
        assert!(m.parent().unwrap().ends_with("04 Moja plastová (b8-27-eb-00-00-04)"), "{}", m.display());
        let _ = fs::remove_dir_all(&d);
    }

    /// R253: záverečný záznam nesie aj koniec merania – jeden prenos zapíše text aj HOTOVE.txt; opakovaný
    /// prenos tej istej správy (krabička nedostala potvrdenie) nič nezdvojí.
    #[test]
    fn r253_posledny_zaznam_s_koncom() {
        let d = docasny("koniec");
        let sk = Sklad::novy(&d).unwrap();
        let t = (2026, 11, 27, 18, 33, 0);
        let (m, _) = sk.prijmi(&sprava("0", "z0\n"), t).unwrap();
        let (_, popis) = sk.prijmi(&sprava("3", "z3\n").s("stav", "hotove"), t).unwrap();
        assert!(popis.contains("kB do") && popis.contains("HOTOVÉ"), "{popis}");
        assert!(m.join("HOTOVE.txt").exists());
        let (_, popis) = sk.prijmi(&sprava("3", "z3\n").s("stav", "hotove"), t).unwrap();
        assert!(popis.contains("už prijaté"), "{popis}");
        assert_eq!(fs::read_to_string(m.join("01-Hardkernel-ODROID-C4-SD.txt")).unwrap(), "z0\nz3\n");
        let prehlad = fs::read_to_string(d.join(PREHLAD)).unwrap();
        assert_eq!(prehlad.matches("· HOTOVÉ ·").count(), 1, "{prehlad}");
        let _ = fs::remove_dir_all(&d);
    }
}

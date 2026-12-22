//! **H362 – obsah Domova z podpísaného kanála** (obraz u používateľa, krabičky mimo LAN). Formát, podpis, biely
//! zoznam a atomické prepnutie sú v KORENIACH ([`sklenik_korene::obsah`]); tu je klient (vlákno kanála H350 v
//! procese 1) a prevzatie Domovom (proces TV).
//!
//! ```text
//! vlákno kanála (proces 1): stav + podpis (už stiahnuté kolom H350) ─▶ [`kolo`]: posudok, súbory, BLAKE3
//!      │ [`uloz_na_kartu`]: ORCHIDEA/OBSAH/<verzia>/ na 2. oddiele, ukazovateľ aktualny-1|2 – bez reštartu
//!      ▼ riadok DOMOV_ZBERAC (ten istý ako balík zo zberača H162)
//! Domov (proces TV): [`pre_domov`] ─▶ [`zdroj_domova`]: zberač > kanál > zabudovaný ─▶ dlaždice S2/S3, tematické
//! ```
//!
//! - Sťahuje sa len mimo filmu a pod prahom tepla (ten istý `pokracuj` ako verzia KLÍČA); zápis ide na 2. oddiel,
//!   nie na zavádzací – okno zápisu H356 netreba.
//! - **Údaje používateľa sa nikdy neprepíšu:** obsah má vlastný priečinok; Domov z neho berie len meno a ikonu
//!   dlaždíc a pravidlá tematických zoznamov. Karta `S3/…`, párovanie S3, IPTV, obec (počasie) ani voľby
//!   v Nastaveniach sa nemenia.
//! - Šetriče (`SETRICE/BALIKY.TXT`, `SETRICE/PRAVIDLA.TXT`) sa prijmú, overia a uložia; služba šetričov ich zatiaľ
//!   nečíta (zabudovaný zoznam a stratégia platia ďalej – zapojenie je samostatná úloha).

use crate::aktualizacia_pouzivatel::Zdroj;
use sklenik_korene::obsah::{self as ob, Obsah, Posudok};

/// Výsledok jednej kontroly obsahu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vysledok {
    /// Stav obsah nenesie alebo nie je novší – nič.
    Nic(String),
    /// Podpis, biely zoznam, BLAKE3 alebo obsah súboru nesedí – **nič sa nezapíše**.
    Odmietnute(String),
    /// Nový obsah je na karte (popis bez obsahu).
    Novy(String),
    /// Chyba siete alebo karty – skúsi sa pri ďalšej kontrole.
    Chyba(String),
    /// Prerušené (film, teplo).
    Prerusene,
}

/// Zápis overeného obsahu na kartu: (obsah, bajty súborov v poradí `obsah.subory`).
pub type Uloz<'a> = dyn FnMut(&Obsah, &[Vec<u8>]) -> Result<(), String> + 'a;

/// **Jedna kontrola obsahu** (čistá logika) nad stavom kanála `stav` a podpisom `podpis`, ktoré kolo H350 už
/// stiahlo: posudok ([`ob::posud`] – podpis kľúčom `kluc`, len novší ako `ulozeny`), súbory zo `zdroj` (veľkosť,
/// BLAKE3, biely zoznam a obsah), potom `uloz`.
pub fn kolo(
    zdroj: &mut dyn Zdroj,
    stav: &[u8],
    podpis: Option<&str>,
    kluc: &str,
    ulozeny: Option<(&str, u64)>,
    pokracuj: &mut dyn FnMut() -> bool,
    uloz: &mut Uloz<'_>,
) -> Vysledok {
    let o = match ob::posud(stav, podpis, kluc, ulozeny) {
        Posudok::Novy(o) => o,
        Posudok::Nic(r) => return Vysledok::Nic(r),
        Posudok::Odmietnuty(r) => return Vysledok::Odmietnute(r),
    };
    let mut siet: Option<String> = None;
    let mut ziskaj = |m: &str, n: usize| match zdroj.ziskaj(m, n) {
        Ok(Some(d)) => Ok(d),
        Ok(None) => Err(format!("{m}: vo vydaní chýba (404)")),
        Err(e) => {
            siet = Some(format!("{m}: {e}"));
            Err(format!("{m}: {e}"))
        }
    };
    let data = match ob::stiahni(&o, &mut ziskaj, pokracuj) {
        Ok(d) => d,
        Err(e) if e.starts_with("prerušené") => return Vysledok::Prerusene,
        Err(e) => {
            return match siet {
                Some(s) => Vysledok::Chyba(s),
                None => Vysledok::Odmietnute(format!("obsah {}: {e}; nič sa nezapíše", o.verzia)),
            };
        }
    };
    match uloz(&o, &data) {
        Ok(()) => {
            let cesty: Vec<&str> = o.subory.iter().map(|s| s.cesta.as_str()).collect();
            Vysledok::Novy(format!("obsah {} ({}) na karte", o.verzia, cesty.join(", ")))
        }
        Err(e) => Vysledok::Chyba(format!("obsah {}: karta – {e}", o.verzia)),
    }
}

/// Odkiaľ berie Domov meno a ikonu dlaždíc (a pravidlá tematických zoznamov).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZdrojDomova {
    /// balík zo zberača (krabička so zberačom v LAN), u používateľa záloha zapísaná Zapisovačom na kartu
    Zberac,
    /// obsah z podpísaného kanála (H362)
    Kanal,
    /// nič – karta `S3/…`, balík .deb, katalóg Domova
    Zabudovany,
}

/// **Poradie zdrojov:** obsah zo zberača (ak je) > obsah z kanála > zabudovaný. „Zo zberača“ je balík od živého
/// zberača – krabička vlastníka (`pouzivatel` = nie). V obraze u používateľa zberač nie je; balík na karte tam
/// zapísal Zapisovač pri výrobe obrazu (starší stav toho istého priečinka `_domov`), preto novší obsah z kanála má
/// prednosť a balík karty platí len bez neho.
pub fn zdroj_domova(pouzivatel: bool, zberac: bool, kanal: bool) -> ZdrojDomova {
    if zberac && !pouzivatel {
        ZdrojDomova::Zberac
    } else if kanal {
        ZdrojDomova::Kanal
    } else if zberac {
        ZdrojDomova::Zberac
    } else {
        ZdrojDomova::Zabudovany
    }
}

/// **Proces 1:** (verzia, čas) obsahu na karte – len krabička s 2. oddielom.
#[cfg(target_pointer_width = "64")]
pub fn ulozeny() -> Option<(String, u64)> {
    let disk = crate::aktualizacia::spustaci_disk()?;
    let k = crate::s3::OddielKarty::spustacieho_disku(&disk).ok().filter(|k| k.ma_datovy())?;
    let o = k.otvor_na_datovom_citanie(ob::PRIECINOK_KARTY).ok()?;
    ob::aktualny(o.priecinok()).map(|n| (n.obsah.verzia, n.obsah.cas))
}

#[cfg(not(target_pointer_width = "64"))]
pub fn ulozeny() -> Option<(String, u64)> {
    None
}

/// **Proces 1:** uloží overený obsah na 2. oddiel spúšťacieho disku ([`ob::nainstaluj`] – atomicky, bez reštartu)
/// a ohlási ho Domovu (riadok `DOMOV_ZBERAC` – Domov si obsah prevezme bez reštartu).
#[cfg(target_pointer_width = "64")]
pub fn uloz_na_kartu(o: &Obsah, data: &[Vec<u8>]) -> Result<(), String> {
    let disk = crate::aktualizacia::spustaci_disk().ok_or("spúšťací disk nie je známy")?;
    let k = crate::s3::OddielKarty::spustacieho_disku(&disk).map_err(|e| e.to_string())?;
    if !k.ma_datovy() {
        return Err("karta nemá 2. oddiel – obsah sa neukladá".into());
    }
    let p = k.otvor_na_datovom(ob::PRIECINOK_KARTY).map_err(|e| format!("2. oddiel: {e}"))?;
    ob::nainstaluj(p.priecinok(), o, data).map_err(|e| e.to_string())?;
    drop(p);
    crate::domov_zberaca::ohlas_novy_obsah();
    Ok(())
}

#[cfg(not(target_pointer_width = "64"))]
pub fn uloz_na_kartu(_o: &Obsah, _data: &[Vec<u8>]) -> Result<(), String> {
    Err("len 64-bitové dosky".into())
}

/// **Domov (proces TV):** aktuálny obsah z kanála na karte (overený BLAKE3); nič → `None`.
#[cfg(target_pointer_width = "64")]
pub fn pre_domov(k: &crate::s3::OddielKarty) -> Option<ob::Nacitany> {
    if !k.ma_datovy() {
        return None;
    }
    let o = k.otvor_na_datovom_citanie(ob::PRIECINOK_KARTY).ok()?;
    ob::aktualny(o.priecinok())
}

#[cfg(test)]
mod skusky {
    use super::*;
    use sklenik_korene::kanal;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Vydanie {
        subory: HashMap<String, Vec<u8>>,
        ziadosti: Vec<String>,
        chyba_siete: bool,
    }

    impl Zdroj for Vydanie {
        fn ziskaj(&mut self, subor: &str, najviac: usize) -> Result<Option<Vec<u8>>, String> {
            self.ziadosti.push(subor.to_string());
            if self.chyba_siete {
                return Err("spojenie".into());
            }
            Ok(self.subory.get(subor).cloned().filter(|d| d.len() <= najviac))
        }
    }

    fn png() -> Vec<u8> {
        let mut d = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
        d.extend_from_slice(b"IHDR");
        d.extend_from_slice(&64u32.to_be_bytes());
        d.extend_from_slice(&64u32.to_be_bytes());
        d.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        d
    }

    /// Podpísané vydanie s obsahom (S3 meno a ikona).
    fn vydanie(podpisat: bool) -> (Vydanie, String, Obsah) {
        let (t, v) = kanal::par_klucov(&[5; 40]);
        let s =
            vec![("S3/APLIKACIA.TXT".to_string(), b"meno=Kino\n".to_vec()), ("S3/IKONA.PNG".into(), png())];
        let o = Obsah::zo_suborov("2026-12-27-1830", 1_798_000_000, &s).unwrap();
        let stav = ob::stav_s_obsahom(None, &o);
        let mut z = Vydanie::default();
        if podpisat {
            z.subory.insert(kanal::PODPIS.into(), kanal::podpis(&t, stav.as_bytes()).unwrap().into_bytes());
        }
        z.subory.insert(kanal::STAV.into(), stav.into_bytes());
        for (c, d) in s {
            z.subory.insert(ob::subor_vydania(&c), d);
        }
        (z, v, o)
    }

    fn kolo_s(
        z: &mut Vydanie,
        kluc: &str,
        ulozeny: Option<(&str, u64)>,
        ulozene: &mut Vec<String>,
    ) -> Vysledok {
        let stav = z.subory[kanal::STAV].clone();
        let podpis = z.subory.get(kanal::PODPIS).map(|p| String::from_utf8_lossy(p).into_owned());
        kolo(z, &stav, podpis.as_deref(), kluc, ulozeny, &mut || true, &mut |o, d| {
            assert_eq!(d.len(), o.subory.len());
            ulozene.push(o.verzia.clone());
            Ok(())
        })
    }

    /// **H362:** obsah prijatý (súbory stiahnuté a overené, uložené); zlý podpis, bez podpisu, zlý BLAKE3 → nič sa
    /// nezapíše; rovnaký obsah → nič a nič sa nesťahuje; chyba siete → chyba (skúsi sa znova).
    #[test]
    fn h362_obsah_prijaty_a_odmietnuty() {
        let mut u = Vec::new();
        let (mut z, k, o) = vydanie(true);
        assert!(matches!(kolo_s(&mut z, &k, None, &mut u), Vysledok::Novy(p) if p.contains("S3/IKONA.PNG")));
        assert_eq!(u, std::slice::from_ref(&o.verzia));
        assert!(z.ziadosti.contains(&"obsah--S3--IKONA.PNG".to_string()));
        // už je na karte → nič, súbory sa nesťahujú
        let (mut z, k, _) = vydanie(true);
        assert!(matches!(kolo_s(&mut z, &k, Some((&o.verzia, o.cas)), &mut u), Vysledok::Nic(_)));
        assert!(z.ziadosti.is_empty());
        // bez podpisu, zlý podpis
        let (mut z, k, _) = vydanie(false);
        assert!(matches!(kolo_s(&mut z, &k, None, &mut u), Vysledok::Odmietnute(_)));
        let (mut z, k, _) = vydanie(true);
        let zmeneny = String::from_utf8(z.subory[kanal::STAV].clone()).unwrap().replace("1830", "1831");
        z.subory.insert(kanal::STAV.into(), zmeneny.into_bytes());
        assert!(matches!(kolo_s(&mut z, &k, None, &mut u), Vysledok::Odmietnute(e) if e.contains("✗")));
        // zlý BLAKE3 súboru
        let (mut z, k, _) = vydanie(true);
        z.subory.insert("obsah--S3--APLIKACIA.TXT".into(), b"meno=Kinx\n".to_vec());
        assert!(matches!(kolo_s(&mut z, &k, None, &mut u), Vysledok::Odmietnute(e) if e.contains("BLAKE3")));
        // súbor chýba
        let (mut z, k, _) = vydanie(true);
        z.subory.remove("obsah--S3--IKONA.PNG");
        assert!(matches!(kolo_s(&mut z, &k, None, &mut u), Vysledok::Odmietnute(e) if e.contains("404")));
        assert_eq!(u.len(), 1, "nič ďalšie sa nezapísalo");
        // chyba siete pri súbore
        let (mut z, k, _) = vydanie(true);
        let stav = z.subory[kanal::STAV].clone();
        let p = String::from_utf8(z.subory[kanal::PODPIS].clone()).unwrap();
        z.chyba_siete = true;
        let r = kolo(&mut z, &stav, Some(&p), &k, None, &mut || true, &mut |_, _| panic!("nič"));
        assert!(matches!(r, Vysledok::Chyba(_)));
        // film – prerušené, nič sa nezapíše
        let (mut z, k, _) = vydanie(true);
        let stav = z.subory[kanal::STAV].clone();
        let r = kolo(&mut z, &stav, Some(&p), &k, None, &mut || false, &mut |_, _| panic!("nič"));
        assert_eq!(r, Vysledok::Prerusene);
        // chyba karty
        let (mut z, k, _) = vydanie(true);
        let stav = z.subory[kanal::STAV].clone();
        let r = kolo(&mut z, &stav, Some(&p), &k, None, &mut || true, &mut |_, _| Err("plná".into()));
        assert!(matches!(r, Vysledok::Chyba(e) if e.contains("karta")));
    }

    /// **H362:** poradie zdrojov – zberač (živý, krabička vlastníka) > kanál > balík karty (Zapisovač) > zabudovaný.
    #[test]
    fn h362_poradie_zdrojov() {
        use ZdrojDomova::*;
        // krabička vlastníka so zberačom: zberač vždy
        assert_eq!(zdroj_domova(false, true, true), Zberac);
        assert_eq!(zdroj_domova(false, true, false), Zberac);
        // bez zberača: kanál, potom zabudovaný
        assert_eq!(zdroj_domova(false, false, true), Kanal);
        assert_eq!(zdroj_domova(false, false, false), Zabudovany);
        // obraz u používateľa: kanál pred balíkom karty zo Zapisovača; bez kanála balík karty; nič → zabudovaný
        assert_eq!(zdroj_domova(true, true, true), Kanal);
        assert_eq!(zdroj_domova(true, true, false), Zberac);
        assert_eq!(zdroj_domova(true, false, false), Zabudovany);
    }
}

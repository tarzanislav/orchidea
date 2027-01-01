//! **H505 – podpis balíkov pre domáce krabičky, server zberača a PC** (len na počítači vlastníka; volá ho
//! `PODPISAT-DOMACE.bat`).
//!
//! - `--domace-podpis <priečinok KLUCE> <commit> <priečinok s balíkmi> <výstup>` podpíše popis každého balíka, ktorý
//!   v priečinku je (`klic-aarch64`, `zavadzanie-aarch64`, `zberac-windows-x86_64` – tak ich dáva beh CI). Podpíše len
//!   balík zadaného commitu, v ktorom každý súbor sedí s popisom a nič nie je navyše. Podpisy zapíše ako súbory vydania
//!   do `<výstup>/<značka vydania>/`, až keď prešli **všetky** balíky.
//! - `--domace-over <priečinok>` skontroluje súbory stiahnuté z vydania na GitHube (`.tar.gz` a `.podpis`) presne tou
//!   istou funkciou ako server ([`stahovanie::over_archiv`]).
//!
//! Podpis sa vždy hneď overí verejnými kľúčmi zostavenými v programe: iný tajný kľúč = chyba a nič sa nezapíše. Tak sa
//! ešte pred nasadením zistí, že krabičky podpisy vlastníka prijmú.

use crate::stahovanie::{self, KLIC, Vydanie, ZAVADZANIE, ZBERAC_WINDOWS};
use crate::{kluce, unix_s};
use orchidea_kryptografia::dvojpodpis::{TajneKluce, VerejneKluce};
use sklenik_korene::aktualizacia::{Balik, POPIS};
use sklenik_korene::podpis_balika;
use std::path::Path;

/// Balíky, ktoré server sťahuje z GitHubu a vlastník ich podpisuje.
const BALIKY: [Vydanie; 3] = [KLIC, ZAVADZANIE, ZBERAC_WINDOWS];

pub fn prikaz(prikaz: &str, arg: &[String]) -> Result<(), String> {
    prikaz_s(prikaz, arg, sklenik_korene::kanal::VEREJNY_KLUC, &kluce::SYSTEM)
}

/// [`prikaz`] s kľúčmi a ochranou tajného súboru od volajúceho (skúšky dávajú skúšobný pár).
fn prikaz_s(
    prikaz: &str,
    arg: &[String],
    verejne: &VerejneKluce<'_>,
    ochrana: &kluce::Ochrana,
) -> Result<(), String> {
    if !verejne.nastavene() {
        return Err(kluce::PROGRAM_BEZ_KLUCOV.into());
    }
    let riadky = match (prikaz, arg) {
        ("--domace-podpis", [tajne, commit, baliky, von]) => {
            let tajne = kluce::nacitaj(Path::new(tajne), ochrana)?;
            podpis(&tajne, commit, Path::new(baliky), Path::new(von), verejne)?
        }
        ("--domace-over", [priecinok]) => over(Path::new(priecinok), verejne)?,
        ("--domace-podpis", _) => {
            return Err(
                "použitie: orchidea-zberac --domace-podpis <priečinok KLUCE> <commit> <priečinok s balíkmi> \
                        <výstup>"
                    .into(),
            );
        }
        _ => return Err("použitie: orchidea-zberac --domace-over <priečinok so súbormi vydania>".into()),
    };
    for r in riadky {
        println!("{r}");
    }
    Ok(())
}

/// Súbory priečinka balíka ako položky archívu (`<priečinok>/<cesta>`).
fn subory_balika(koren: &Path, priecinok: &str) -> std::io::Result<Vec<(String, Vec<u8>)>> {
    fn prejdi(d: &Path, predpona: &str, von: &mut Vec<(String, Vec<u8>)>) -> std::io::Result<()> {
        for z in std::fs::read_dir(d)? {
            let z = z?;
            let c = format!("{predpona}/{}", z.file_name().to_string_lossy());
            if z.file_type()?.is_dir() {
                prejdi(&z.path(), &c, von)?;
            } else {
                von.push((c, std::fs::read(z.path())?));
            }
        }
        Ok(())
    }
    let mut von = Vec::new();
    prejdi(&koren.join(priecinok), priecinok, &mut von)?;
    Ok(von)
}

/// Presne to, čo urobí server, keď je podpis povinný: podpis, druh, každý súbor, nič navyše.
fn over_ako_server(
    subory: &[(String, Vec<u8>)],
    v: &Vydanie,
    podpis: &[u8],
    verejne: &VerejneKluce<'_>,
) -> Result<Balik, String> {
    let mut povinny = podpis_balika::Stav::default();
    povinny.povinny = true;
    stahovanie::over_archiv(subory, v, Some(podpis), verejne, &povinny).map(|(p, _)| p.balik)
}

fn veta(v: &Vydanie, b: &Balik) -> String {
    format!("{} {} ({} súborov, čas zostavenia {})", v.priecinok, b.verzia, b.subory.len(), b.cas)
}

/// Podpíše balíky commitu `commit` v priečinku `baliky`; vráti riadky pre človeka.
fn podpis(
    tajne: &TajneKluce,
    commit: &str,
    baliky: &Path,
    von: &Path,
    verejne: &VerejneKluce<'_>,
) -> Result<Vec<String>, String> {
    if commit.len() != 40 || !commit.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err(format!("commit „{commit}“: má byť celý odtlačok (40 malých šestnástkových znakov)"));
    }
    if kluce::v_repozitari(von) {
        return Err(format!("{} je v repozitári git – výstup patrí mimo neho", von.display()));
    }
    let mut hotove = Vec::new();
    for v in BALIKY {
        if !baliky.join(v.priecinok).join(POPIS).is_file() {
            continue;
        }
        let chyba = |e: String| format!("{}: {e} – nepodpisujem nič", v.priecinok);
        let subory = subory_balika(baliky, v.priecinok).map_err(|e| chyba(e.to_string()))?;
        let meno = format!("{}/{POPIS}", v.priecinok);
        let popis = subory.iter().find(|(c, _)| *c == meno).map(|(_, d)| d).ok_or("balík bez popisu")?;
        let text = std::str::from_utf8(popis).map_err(|_| chyba("popis nie je text".into()))?;
        let b = Balik::z_textu(text).map_err(chyba)?;
        if b.verzia != commit[..7] {
            return Err(chyba(format!("balík je z commitu {}, nie {}", b.verzia, &commit[..7])));
        }
        // zariadenia si najvyšší prijatý čas pamätajú – balík z budúcnosti by zablokoval ďalšie
        if b.cas > unix_s() + 3600 {
            return Err(chyba(format!("čas zostavenia {} je v budúcnosti", b.cas)));
        }
        let t =
            tajne.podpis(podpis_balika::KONTEXT, popis, &kluce::nahoda()?).ok_or("podpis sa nepodaril")?;
        podpis_balika::over(popis, t.as_bytes(), verejne).map_err(|e| {
            chyba(format!("podpis nesedí s verejným kľúčom v programe ({e}) – iný tajný kľúč?"))
        })?;
        let b = over_ako_server(&subory, &v, t.as_bytes(), verejne).map_err(chyba)?;
        hotove.push((v, b, t));
    }
    if hotove.is_empty() {
        return Err(format!("v {} nie je žiadny balík na podpis", baliky.display()));
    }
    let mut riadky = Vec::new();
    for (v, b, t) in &hotove {
        let d = von.join(v.znacka);
        std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
        std::fs::write(d.join(v.podpis), t).map_err(|e| format!("{}: {e}", v.podpis))?;
        riadky.push(format!("podpísané: {}", veta(v, b)));
    }
    if hotove.iter().any(|(v, ..)| *v == KLIC) && !hotove.iter().any(|(v, ..)| *v == ZAVADZANIE) {
        riadky.push("POZOR: balík krabičiek je bez zavádzacích súborov (jadier) – tie ostanú staré".into());
    }
    Ok(riadky)
}

/// Skontroluje súbory vydania v priečinku `d` ako server; aspoň jeden balík tam musí byť a každý musí mať podpis.
fn over(d: &Path, verejne: &VerejneKluce<'_>) -> Result<Vec<String>, String> {
    let mut riadky = Vec::new();
    for v in BALIKY {
        let Ok(tar) = std::fs::read(d.join(v.subor)) else { continue };
        let chyba = |e: String| format!("{}: {e}", v.subor);
        let podpis = std::fs::read(d.join(v.podpis)).map_err(|e| format!("{}: {e}", v.podpis))?;
        let subory = stahovanie::rozbal_gzip(&tar).and_then(|t| stahovanie::rozbal_tar(&t)).map_err(chyba)?;
        let b = over_ako_server(&subory, &v, &podpis, verejne).map_err(chyba)?;
        riadky.push(format!("vydanie je v poriadku, server ho prijme: {}", veta(&v, &b)));
    }
    if riadky.is_empty() {
        return Err(format!("v {} nie je žiadny balík vydania", d.display()));
    }
    Ok(riadky)
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::stahovanie::skusky::{docasny, gzip, tar};
    use orchidea_kryptografia::dvojpodpis::{NAHODA_KLUCOV_B, SKUSOBNE_KLUCE, SKUSOBNE_SEMENO};
    use sklenik_korene::aktualizacia::zbal_priecinok;

    const COMMIT: &str = "abc1234000000000000000000000000000000000";

    fn balik(baliky: &Path, v: &Vydanie, verzia: &str, cas: u64) {
        let d = baliky.join(v.priecinok);
        std::fs::create_dir_all(d.join("usr")).unwrap();
        std::fs::write(d.join("init"), b"PROGRAM").unwrap();
        std::fs::write(d.join("usr").join("x"), b"X").unwrap();
        let (druh, arch) = v.druh_a_arch();
        zbal_priecinok(&d, druh, arch, verzia, cas).unwrap();
    }

    /// Podpis všetkých troch balíkov, zabalenie ako v CI a kontrola stiahnutého vydania.
    #[test]
    fn h505_podpis_a_kontrola_vydania() {
        let d = docasny("domace");
        let (baliky, von) = (d.join("baliky"), d.join("von"));
        let tajne = TajneKluce::z_nahody(&SKUSOBNE_SEMENO);
        for v in BALIKY {
            balik(&baliky, &v, "abc1234", 1000);
        }
        let r = podpis(&tajne, COMMIT, &baliky, &von, &SKUSOBNE_KLUCE).unwrap();
        assert_eq!(r.len(), 3, "{r:?}");
        // vydanie na GitHube: balík (tar.gz z CI) a podpis ako samostatný súbor
        let vydanie = d.join("vydanie");
        std::fs::create_dir_all(&vydanie).unwrap();
        assert!(over(&vydanie, &SKUSOBNE_KLUCE).is_err(), "prázdne");
        for v in BALIKY {
            let s = subory_balika(&baliky, v.priecinok).unwrap();
            let s: Vec<(&str, &[u8])> = s.iter().map(|(c, d)| (c.as_str(), d.as_slice())).collect();
            std::fs::write(vydanie.join(v.subor), gzip(&tar(&s))).unwrap();
            assert!(over(&vydanie, &SKUSOBNE_KLUCE).is_err(), "{}: ešte bez podpisu", v.podpis);
            std::fs::copy(von.join(v.znacka).join(v.podpis), vydanie.join(v.podpis)).unwrap();
        }
        assert_eq!(over(&vydanie, &SKUSOBNE_KLUCE).unwrap().len(), 3);
        // podpisy dvoch balíkov prehodené
        std::fs::copy(vydanie.join(KLIC.podpis), vydanie.join(ZAVADZANIE.podpis)).unwrap();
        assert!(over(&vydanie, &SKUSOBNE_KLUCE).unwrap_err().contains("neplatí"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Čo sa nepodpíše – a že pri chybe jedného balíka nevznikne ani jeden podpis.
    #[test]
    fn h505_co_sa_nepodpise() {
        let d = docasny("domace-nie");
        let (baliky, von) = (d.join("baliky"), d.join("von"));
        let tajne = TajneKluce::z_nahody(&SKUSOBNE_SEMENO);
        let skus = |commit: &str, k: &VerejneKluce<'_>, cast: &str| {
            let e = podpis(&tajne, commit, &baliky, &von, k).unwrap_err();
            assert!(e.contains(cast), "{cast}: {e}");
            assert!(!von.exists(), "{cast}: nič sa nezapísalo");
        };
        skus(COMMIT, &SKUSOBNE_KLUCE, "žiadny balík");
        balik(&baliky, &KLIC, "abc1234", 1000);
        skus("abc1234", &SKUSOBNE_KLUCE, "celý odtlačok");
        skus(&COMMIT.replace("abc", "abd"), &SKUSOBNE_KLUCE, "z commitu abc1234");
        let (p, s) = TajneKluce::z_nahody(&[3; NAHODA_KLUCOV_B]).verejne();
        skus(COMMIT, &VerejneKluce { p384: &p, slhdsa: &s }, "iný tajný kľúč");
        // druhý balík: z iného commitu, z budúcnosti, súbor navyše, zmenený súbor
        balik(&baliky, &ZBERAC_WINDOWS, "fff1234", 1000);
        skus(COMMIT, &SKUSOBNE_KLUCE, "z commitu fff1234");
        balik(&baliky, &ZBERAC_WINDOWS, "abc1234", unix_s() + 10 * 86_400);
        skus(COMMIT, &SKUSOBNE_KLUCE, "v budúcnosti");
        balik(&baliky, &ZBERAC_WINDOWS, "abc1234", 1000);
        let navyse = baliky.join(ZBERAC_WINDOWS.priecinok).join("navyse.dll");
        std::fs::write(&navyse, b"X").unwrap();
        skus(COMMIT, &SKUSOBNE_KLUCE, "nie je v popise");
        std::fs::remove_file(&navyse).unwrap();
        std::fs::write(baliky.join(KLIC.priecinok).join("init"), b"PROGRAN").unwrap();
        skus(COMMIT, &SKUSOBNE_KLUCE, "init nesedí");
        let _ = std::fs::remove_dir_all(&d);
    }
}

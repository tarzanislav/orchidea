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
//! **H508:** rovnako sa podpisuje obraz karty – `popis-obrazu.txt` v priečinku s balíkmi (artefakt behu CI), podpis je
//! `popis-obrazu.podpis` vo vydaní `obraz-skusobny`. Pri kontrole vydania sa overí aj veľkosť a SHA-256 zipu.
//!
//! - `--podpis-vzorky <priečinok KLUCE> <výstup>` podpíše pevný text ([`VZORKA`]), ktorý nie je balíkom, a zapíše `popis.txt`
//!   a `popis.podpis` – vzorka skutočného podpisu do skúšok (`korene/tests/vzory/podpis-vydavatela/`).
//!
//! Podpis sa vždy hneď overí verejnými kľúčmi zostavenými v programe: iný tajný kľúč = chyba a nič sa nezapíše. Tak sa
//! ešte pred nasadením zistí, že krabičky podpisy vlastníka prijmú.

use crate::stahovanie::{self, KLIC, Vydanie, ZAVADZANIE, ZBERAC_WINDOWS};
use crate::{kluce, unix_s};
use orchidea_kryptografia::dvojpodpis::{TajneKluce, VerejneKluce};
use sklenik_korene::aktualizacia::{Balik, POPIS};
use sklenik_korene::{podpis_balika, podpis_obrazu};
use std::path::Path;

/// Balíky, ktoré server sťahuje z GitHubu a vlastník ich podpisuje.
const BALIKY: [Vydanie; 3] = [KLIC, ZAVADZANIE, ZBERAC_WINDOWS];

/// Text vzorky podpisu: nemá súbory ani procesor, ako balík ho nikto neprijme.
const VZORKA: &str = "# ORCHIDEA – vzorka podpisu vydavateľa (H505), nie je to balík\ndruh=vzorka\n";

/// Značka vydania obrazu karty, ktorú vlastník podpisuje.
const OBRAZ: &str = "obraz-skusobny";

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
        ("--podpis-vzorky", [tajne, von]) => {
            let t = kluce::nacitaj(Path::new(tajne), ochrana)?
                .podpis(podpis_balika::KONTEXT, VZORKA.as_bytes(), &kluce::nahoda()?)
                .ok_or("podpis sa nepodaril")?;
            podpis_balika::over(VZORKA.as_bytes(), t.as_bytes(), verejne)
                .map_err(|e| format!("podpis nesedí s verejným kľúčom v programe ({e}) – iný tajný kľúč?"))?;
            let von = Path::new(von);
            std::fs::create_dir_all(von)
                .and_then(|()| std::fs::write(von.join(POPIS), VZORKA))
                .and_then(|()| std::fs::write(von.join(podpis_balika::SUBOR), t))
                .map_err(|e| format!("{}: {e}", von.display()))?;
            vec![format!("vzorka podpisu je v {}", von.display())]
        }
        ("--podpis-vzorky", _) => {
            return Err("použitie: orchidea-zberac --podpis-vzorky <priečinok KLUCE> <výstup>".into());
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

/// Podpíše popis obrazu karty v priečinku `baliky` (`None` = nie je tam); vráti podpis a riadok pre človeka.
fn podpis_popisu_obrazu(
    tajne: &TajneKluce,
    commit: &str,
    baliky: &Path,
    verejne: &VerejneKluce<'_>,
) -> Result<Option<(String, String)>, String> {
    let cesta = baliky.join(podpis_obrazu::VO_VYDANI[0]);
    if !cesta.is_file() {
        return Ok(None);
    }
    let chyba = |e: String| format!("obraz karty: {e} – nepodpisujem nič");
    let popis = std::fs::read_to_string(&cesta).map_err(|e| chyba(e.to_string()))?;
    let o = podpis_obrazu::rozober(&popis).map_err(chyba)?;
    if o.commit != commit || o.verzia != commit[..7] {
        return Err(chyba(format!("popis je z commitu {}, nie {}", o.verzia, &commit[..7])));
    }
    match sklenik_merania::obrazy::rozober_popis(&popis) {
        Some(p) if p.cas_s <= unix_s() + 3600 => {}
        Some(_) => return Err(chyba("čas commitu je v budúcnosti".into())),
        None => return Err(chyba("popis sa nedá prečítať".into())),
    }
    let text = podpis_obrazu::podpisany_text(&popis).map_err(chyba)?;
    let t = tajne
        .podpis(podpis_obrazu::KONTEXT, text.as_bytes(), &kluce::nahoda()?)
        .ok_or("podpis sa nepodaril")?;
    podpis_obrazu::over(popis.as_bytes(), t.as_bytes(), verejne)
        .map_err(|e| chyba(format!("podpis nesedí s verejným kľúčom v programe ({e}) – iný tajný kľúč?")))?;
    Ok(Some((t, format!("podpísané: obraz karty {} ({} B)", o.verzia, o.subor.velkost))))
}

/// Skontroluje obraz karty z vydania v priečinku `d` ako zberač na PC (`None` = vydanie obraz nemá).
fn over_obraz(d: &Path, verejne: &VerejneKluce<'_>) -> Result<Option<String>, String> {
    let [popis, podpis] = podpis_obrazu::VO_VYDANI;
    let Ok(text) = std::fs::read(d.join(popis)) else { return Ok(None) };
    let podpis = std::fs::read(d.join(podpis)).map_err(|e| format!("{podpis}: {e}"))?;
    let o = podpis_obrazu::over(&text, &podpis, verejne).map_err(|e| format!("{popis}: {e}"))?;
    if o.subor.meno.contains(['/', '\\', ':']) {
        return Err(format!("{popis}: zlé meno súboru"));
    }
    let zip = std::fs::read(d.join(&o.subor.meno)).map_err(|e| format!("{}: {e}", o.subor.meno))?;
    if zip.len() as u64 != o.subor.velkost || crate::obrazy::sha256_hex(&zip) != o.subor.sha256 {
        return Err(format!("{} nesedí s popisom", o.subor.meno));
    }
    Ok(Some(format!("vydanie je v poriadku, zberač ho prijme: obraz karty {}", o.verzia)))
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
    let obraz = podpis_popisu_obrazu(tajne, commit, baliky, verejne)?;
    if hotove.is_empty() && obraz.is_none() {
        return Err(format!("v {} nie je žiadny balík na podpis", baliky.display()));
    }
    let mut riadky = Vec::new();
    for (v, b, t) in &hotove {
        let d = von.join(v.znacka);
        std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
        std::fs::write(d.join(v.podpis), t).map_err(|e| format!("{}: {e}", v.podpis))?;
        riadky.push(format!("podpísané: {}", veta(v, b)));
    }
    if let Some((t, riadok)) = obraz {
        let d = von.join(OBRAZ);
        let subor = d.join(podpis_obrazu::VO_VYDANI[1]);
        std::fs::create_dir_all(&d)
            .and_then(|()| std::fs::write(&subor, t))
            .map_err(|e| format!("{}: {e}", subor.display()))?;
        riadky.push(riadok);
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
    riadky.extend(over_obraz(d, verejne)?);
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
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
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

    /// K6: vzorka sa overí kľúčmi programu a ako balík ju nikto neprijme; cudzím kľúčom nevznikne.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h508_vzorka_podpisu() {
        let d = docasny("domace-vzorka");
        let tajne = TajneKluce::z_nahody(&SKUSOBNE_SEMENO);
        std::fs::create_dir_all(d.join("KLUCE")).unwrap();
        kluce::uloz(&d.join("KLUCE"), &tajne, &kluce::skusky::SKUSKA).unwrap();
        let von = d.join("vzorka");
        let arg = [d.join("KLUCE").display().to_string(), von.display().to_string()];
        let cudzie = sklenik_korene::kanal::VEREJNY_KLUC;
        assert!(prikaz_s("--podpis-vzorky", &arg, cudzie, &kluce::skusky::SKUSKA).is_err());
        assert!(!von.exists());
        prikaz_s("--podpis-vzorky", &arg, &SKUSOBNE_KLUCE, &kluce::skusky::SKUSKA).unwrap();
        let (popis, podpis) =
            (std::fs::read(von.join(POPIS)).unwrap(), std::fs::read(von.join(podpis_balika::SUBOR)).unwrap());
        assert_eq!(podpis_balika::over(&popis, &podpis, &SKUSOBNE_KLUCE), Ok(()));
        assert!(Balik::z_textu(std::str::from_utf8(&popis).unwrap()).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// H508: obraz karty – podpis popisu z behu CI a kontrola zipu z vydania; cudzí commit a zmenený zip nie.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h508_podpis_obrazu_karty() {
        let d = docasny("domace-obraz");
        let (baliky, von) = (d.join("baliky"), d.join("von"));
        std::fs::create_dir_all(&baliky).unwrap();
        let tajne = TajneKluce::z_nahody(&SKUSOBNE_SEMENO);
        let zip = b"PK obraz";
        let popis = |commit: &str, cas: &str| {
            format!(
                "druh=A-OFICIALNY-S3\nkanal=skusobny\nverzia={}\ncommit={commit}\ncas_commitu={cas}\n\
                 subor=sklenik-rpi.zip {} sha256:{}\nobraz=obraz/sklenik-rpi.img 9 sha256:{}\n",
                &commit[..7],
                zip.len(),
                crate::obrazy::sha256_hex(zip),
                "0".repeat(64)
            )
        };
        let daj = |t: &str| std::fs::write(baliky.join("popis-obrazu.txt"), t).unwrap();
        let podpis = || podpis(&tajne, COMMIT, &baliky, &von, &SKUSOBNE_KLUCE);
        daj(&popis(&COMMIT.replace("abc", "abd"), "2026-12-16T06:00:00Z"));
        assert!(podpis().unwrap_err().contains("nie abc1234"));
        daj(&popis(COMMIT, "2126-12-16T06:00:00Z"));
        assert!(podpis().unwrap_err().contains("v budúcnosti"));
        assert!(!von.exists());
        let t = popis(COMMIT, "2026-12-16T06:00:00Z");
        daj(&t);
        assert_eq!(podpis().unwrap().len(), 1);
        let vydanie = von.join(OBRAZ);
        std::fs::write(vydanie.join("popis-obrazu.txt"), &t).unwrap();
        std::fs::write(vydanie.join("sklenik-rpi.zip"), b"PK obrax").unwrap();
        assert!(over(&vydanie, &SKUSOBNE_KLUCE).unwrap_err().contains("nesedí s popisom"));
        std::fs::write(vydanie.join("sklenik-rpi.zip"), zip).unwrap();
        assert_eq!(over(&vydanie, &SKUSOBNE_KLUCE).unwrap().len(), 1);
        std::fs::remove_file(vydanie.join("popis-obrazu.podpis")).unwrap();
        assert!(over(&vydanie, &SKUSOBNE_KLUCE).is_err(), "bez podpisu");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Čo sa nepodpíše – a že pri chybe jedného balíka nevznikne ani jeden podpis.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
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

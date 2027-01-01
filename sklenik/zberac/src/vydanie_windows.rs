//! **H507 – podpis vydania programu ORCHIDEA pre Windows** (len počítač vlastníka, volá ho `PODPISAT-WINDOWS.bat`):
//!
//! - `--windows-vydanie <priečinok KLUCE> <commit> <priečinok z behu CI> <výstup> <skuska|stabilne>` – v priečinku z behu CI je
//!   [`INSTALATOR`] a [`POPIS`]. Popis musí byť presne z commitu, ktorý zadal vlastník. Vo výstupe je inštalátor pod menom
//!   vydania a podpísaný súbor vydania (`sklenik_korene::vydanie_windows`);
//! - `--windows-over <priečinok> <skuska|stabilne>` – posúdi súbory vydania (výstup alebo stiahnuté z GitHubu) tak ako program u používateľa.
//!
//! Nepodpíše: iný commit, čas v budúcnosti, súbor, ktorý nie je program pre Windows, zostavu so skúšobnými kľúčmi, ani
//! nič, čo by program s verejnými kľúčmi v tomto zberači neprijal.

use crate::kluce;
use sklenik_korene::kanal::{self, VerejneKluce};
use sklenik_korene::vydanie_windows::{self as vydanie, Vydanie, ZNAK_SKUSOBNEJ_ZOSTAVY};
use std::fs;
use std::path::Path;

const INSTALATOR: &str = "ORCHIDEA-instalator.exe";
/// `commit=<40 číslic>`, `cas=<sekundy>` a nepovinné `najstarsi=<sekundy>`.
const POPIS: &str = "vydanie.txt";
/// Dĺžka začiatku commitu vo verzii.
const VERZIA_ZNAKOV: usize = 12;

/// Na začiatku `main`: je to príkaz vydania pre Windows? Vybaví ho a skončí.
pub fn pripadne(arg: &[String]) {
    let Some(prikaz) = arg.first().filter(|p| p.starts_with("--windows-")) else { return };
    #[cfg(windows)]
    crate::okno::pripoj_konzolu();
    let v = prikaz_s(prikaz, &arg[1..], kanal::VEREJNY_KLUC, &kluce::SYSTEM, crate::unix_s());
    std::process::exit(match v {
        Ok(t) => {
            println!("{t}");
            0
        }
        Err(e) => {
            eprintln!("CHYBA: {e}");
            1
        }
    });
}

fn prikaz_s(
    prikaz: &str,
    arg: &[String],
    verejne: &VerejneKluce<'_>,
    ochrana: &kluce::Ochrana,
    teraz: u64,
) -> Result<String, String> {
    if !verejne.nastavene() {
        return Err(kluce::PROGRAM_BEZ_KLUCOV.into());
    }
    match (prikaz, arg) {
        ("--windows-vydanie", [k, commit, ci, von, kanal]) => {
            let skuska = kanal_z(kanal)?;
            let (v, data) = z_behu(skuska, commit, Path::new(ci), teraz)?;
            let tajne = kluce::nacitaj(Path::new(k), ochrana)?;
            let subor = vydanie::podpis(&tajne, &v, &kluce::nahoda()?).ok_or("podpis sa nepodaril")?;
            // ešte pred zápisom: iný tajný kľúč, než ktorého verejná časť je v programe
            vydanie::over(subor.as_bytes(), verejne)
                .map_err(|e| format!("iný tajný kľúč ako v programe? {e}"))?;
            let von = Path::new(von);
            if von.exists() {
                return Err(format!("{} už je, nič neprepisujem", von.display()));
            }
            let chyba = |e: std::io::Error| format!("{}: {e}", von.display());
            fs::create_dir_all(von).map_err(chyba)?;
            if kluce::v_repozitari(von) {
                return Err(format!("{} je v repozitári git – výstup patrí mimo neho", von.display()));
            }
            fs::write(von.join(vydanie::instalator(&v.verzia)), data).map_err(chyba)?;
            fs::write(von.join(vydanie::SUBOR), subor).map_err(chyba)?;
            over(von, skuska, verejne)
        }
        ("--windows-over", [d, kanal]) => over(Path::new(d), kanal_z(kanal)?, verejne),
        _ => Err(
            "použitie: orchidea-zberac --windows-vydanie <priečinok KLUCE> <commit> <priečinok z behu CI> \
                  <výstup> <skuska|stabilne> | --windows-over <priečinok vydania> <skuska|stabilne>"
                .into(),
        ),
    }
}

fn kanal_z(t: &str) -> Result<bool, String> {
    vydanie::je_skuska(t).ok_or_else(|| format!("kanál „{t}“: má byť skuska alebo stabilne"))
}

/// Vydanie z toho, čo zostavil beh CI; nič mimo zadaného commitu.
fn z_behu(skuska: bool, commit: &str, ci: &Path, teraz: u64) -> Result<(Vydanie, Vec<u8>), String> {
    if commit.len() != 40 || !vydanie::platna_verzia(commit) {
        return Err("commit má byť celý odtlačok, 40 malých šestnástkových číslic".into());
    }
    let popis = fs::read_to_string(ci.join(POPIS)).map_err(|e| format!("{POPIS}: {e}"))?;
    let pole = |k: &str| popis.lines().find_map(|r| r.trim_end().strip_prefix(k)?.strip_prefix('='));
    if pole("commit") != Some(commit) {
        return Err("inštalátor nie je z tohto commitu".into());
    }
    let cas = pole("cas").and_then(|c| c.parse().ok()).ok_or("v popise chýba čas zostavenia")?;
    // programy si najvyšší prijatý čas pamätajú – vydanie z budúcnosti by zablokovalo ďalšie
    if cas > teraz + 24 * 3600 {
        return Err("čas zostavenia je v budúcnosti".into());
    }
    let najstarsi = pole("najstarsi").map_or(Some(0), |c| c.parse().ok()).ok_or("neplatné najstarsi")?;
    let data = fs::read(ci.join(INSTALATOR)).map_err(|e| format!("{INSTALATOR}: {e}"))?;
    let ma = |t: &[u8]| data.windows(t.len()).any(|w| w == t);
    if !data.starts_with(b"MZ") {
        return Err("inštalátor nie je program pre Windows".into());
    }
    if ma(ZNAK_SKUSOBNEJ_ZOSTAVY.as_bytes()) {
        return Err("toto je skúšobná zostava so skúšobnými kľúčmi – tá sa nesmie vydať".into());
    }
    // znak skúšobnej zostavy sa dá nájsť len v inštalátore bez kompresie; čitateľnosť dokazuje text, ktorý má každý program
    if !ma(vydanie::ZNACKA.as_bytes()) {
        return Err("do inštalátora sa nedá nazrieť (kompresia?) – nedá sa vylúčiť skúšobná zostava".into());
    }
    Ok((Vydanie::nove(skuska, &commit[..VERZIA_ZNAKOV], cas, najstarsi, &data)?, data))
}

fn over(d: &Path, skuska: bool, verejne: &VerejneKluce<'_>) -> Result<String, String> {
    let subor = fs::read(d.join(vydanie::SUBOR)).map_err(|e| format!("{}: {e}", vydanie::SUBOR))?;
    let v = vydanie::over(&subor, verejne)?;
    if v.skuska != skuska {
        return Err(format!("vydanie je podpísané pre iný kanál ({})", vydanie::kanal(v.skuska)));
    }
    let meno = vydanie::instalator(&v.verzia);
    let data = fs::read(d.join(&meno)).map_err(|e| format!("{meno}: {e}"))?;
    if !v.sedi(data.len() as u64, &sklenik_korene::aktualizacia::odtlacok(&data)) {
        return Err(format!("{meno} nesedí s podpísaným vydaním"));
    }
    Ok(format!(
        "v poriadku: {meno} ({} B), kanál {}, čas zostavenia {}, oba podpisy platia",
        v.velkost,
        vydanie::kanal(skuska),
        v.cas
    ))
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_kryptografia::dvojpodpis::{SKUSOBNE_KLUCE, SKUSOBNE_SEMENO, TajneKluce};

    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
    /// Náhrada DPAPI: súbor bez ochrany, len v skúške.
    const OCHRANA: kluce::Ochrana = kluce::Ochrana { chran: |b| Ok(b.to_vec()), otvor: |b| Ok(b.to_vec()) };

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h507_vydanie_pre_windows() {
        let d = std::env::temp_dir().join(format!("orchidea-h507-vydanie-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let (k, ci) = (d.join("KLUCE"), d.join("ci"));
        fs::create_dir_all(&k).unwrap();
        fs::create_dir_all(&ci).unwrap();
        kluce::uloz(&k, &TajneKluce::z_nahody(&SKUSOBNE_SEMENO), &OCHRANA).unwrap();
        let popis = |c: &str, cas: u64| {
            fs::write(ci.join(POPIS), format!("commit={c}\r\ncas={cas}\r\n")).unwrap();
        };
        let text = |p: &Path| p.display().to_string();
        let vydaj = |von: &str, verejne: &VerejneKluce<'_>| {
            let a = [text(&k), COMMIT.into(), text(&ci), text(&d.join(von)), "skuska".into()];
            prikaz_s("--windows-vydanie", &a, verejne, &OCHRANA, 10_000)
        };
        let odmietne = |preco: &str| {
            let e = vydaj("zle", &SKUSOBNE_KLUCE).unwrap_err();
            assert!(e.contains(preco), "{e}");
            assert!(!d.join("zle").exists(), "{preco}");
        };
        let program =
            |t: &[u8]| fs::write(ci.join(INSTALATOR), [b"MZ program windows-stabilne ", t].concat()).unwrap();

        program(b"1");
        popis(COMMIT, 5_000);
        let t = vydaj("von", &SKUSOBNE_KLUCE).unwrap();
        assert!(
            t.contains("ORCHIDEA-instalator-0123456789ab.exe") && t.contains("oba podpisy platia"),
            "{t}"
        );
        assert!(vydaj("von", &SKUSOBNE_KLUCE).unwrap_err().contains("neprepisujem"));
        let over_k = |v: &str, kanal: &str| {
            prikaz_s("--windows-over", &[text(&d.join(v)), kanal.into()], &SKUSOBNE_KLUCE, &OCHRANA, 0)
        };
        let over = |v: &str| over_k(v, "skuska");
        over("von").unwrap();
        assert!(over_k("von", "stabilne").unwrap_err().contains("iný kanál"));
        assert!(over_k("von", "ine").unwrap_err().contains("má byť"));
        fs::write(d.join("von").join(vydanie::instalator("0123456789ab")), b"MZ program 2").unwrap();
        assert!(over("von").unwrap_err().contains("nesedí"));

        // kľúče, ktoré nie sú v programe; program bez kľúčov
        assert!(vydaj("zle", kanal::VEREJNY_KLUC).unwrap_err().contains("iný tajný kľúč"));
        assert!(vydaj("zle", &VerejneKluce { p384: "", slhdsa: "" }).is_err());
        popis(&COMMIT.replace('0', "1"), 5_000);
        odmietne("nie je z tohto commitu");
        popis(COMMIT, 10_000 + 25 * 3600);
        odmietne("v budúcnosti");
        popis(COMMIT, 0);
        odmietne("neplatný čas");
        popis(COMMIT, 5_000);
        program(ZNAK_SKUSOBNEJ_ZOSTAVY.as_bytes());
        odmietne("skúšobná zostava");
        fs::write(ci.join(INSTALATOR), b"MZ zbalene").unwrap();
        odmietne("nedá nazrieť");
        fs::write(ci.join(INSTALATOR), b"PK").unwrap();
        odmietne("nie je program");
        fs::remove_file(ci.join(INSTALATOR)).unwrap();
        odmietne(INSTALATOR);
        let _ = fs::remove_dir_all(&d);
    }
}

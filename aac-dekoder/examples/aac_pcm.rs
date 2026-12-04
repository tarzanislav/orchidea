//! `aac_pcm` – dekóduje AAC do surového f32 pre rozhodcu P1 (`aac-dekoder/nastroje/over_aac.py`, zmluva v jeho
//! hlavičke):
//!
//! ```text
//! aac_pcm <vstup.aac> <výstup.f32>                     ADTS
//! aac_pcm --loas <vstup.latm> <výstup.f32>             LOAS/LATM – zatiaľ kód 3 (LATM číta `media`)
//! aac_pcm --asc <hex> --aul <vstup.aul> <výstup.f32>   AU s AudioSpecificConfig; AUL = [u32 BE dĺžka][AU]…
//! ```
//!
//! Výstup: prekladané f32 LE, kanály v poradí prvkov `raw_data_block`, každá AU celá (bez orezania oneskorenia).
//! Návratový kód: 0 hotovo (chybné AU v `chyb=`, za ne ticho), 2 zlé argumenty, 3 nepodporované, 1 zlyhanie.

use std::io::Write;
use std::process::ExitCode;

use orchidea_aac_dekoder::dekoder::{DekoderAac, Pocty, ramce_adts};
use orchidea_aac_dekoder::konfiguracia::KonfiguraciaAac;
use orchidea_jadro::{Chyba, Vysledok};

enum Vstup {
    Adts(String),
    Aul(Vec<u8>, String),
    Loas,
}

fn hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

fn argumenty(a: &[String]) -> Option<(Vstup, String)> {
    match a {
        [v, z] if !v.starts_with("--") => Some((Vstup::Adts(v.clone()), z.clone())),
        [p, _, z] if p == "--loas" => Some((Vstup::Loas, z.clone())),
        [p, h, q, v, z] if p == "--asc" && q == "--aul" => Some((Vstup::Aul(hex(h)?, v.clone()), z.clone())),
        _ => None,
    }
}

/// Prístupové jednotky súboru AUL.
fn jednotky_aul(d: &[u8]) -> Vysledok<Vec<&[u8]>> {
    let mut v = Vec::new();
    let mut p = 0usize;
    while p < d.len() {
        let n = d
            .get(p..p + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or_else(|| Chyba::PoskodeneData("AUL: orezaná dĺžka".into()))?;
        v.push(d.get(p + 4..p + 4 + n).ok_or_else(|| Chyba::PoskodeneData("AUL: orezaná AU".into()))?);
        p += 4 + n;
    }
    Ok(v)
}

struct Vysledky {
    aot: u8,
    kanalov: usize,
    frekvencia: u32,
    ramcov: u64,
    chyb: u64,
    vzoriek: u64,
    pocty: Pocty,
}

fn dekoduj(konf: KonfiguraciaAac, jednotky: &[&[u8]], vystup: &mut dyn Write) -> Vysledok<Vysledky> {
    let mut d = DekoderAac::novy(konf.clone())?;
    let kanalov = konf.kanalov().map(usize::from).unwrap_or(0);
    let vzoriek = konf.vzoriek_ramca();
    let mut planar: Vec<Vec<f32>> = Vec::new();
    let mut r = Vysledky {
        aot: konf.typ_objektu,
        kanalov,
        frekvencia: konf.frekvencia,
        ramcov: 0,
        chyb: 0,
        vzoriek: 0,
        pocty: Pocty::default(),
    };
    let mut bajty = Vec::new();
    for au in jednotky {
        r.ramcov += 1;
        bajty.clear();
        match d.dekoduj(au, &mut planar) {
            Ok(()) => {
                r.kanalov = planar.len();
                let n = planar.first().map_or(0, Vec::len);
                for i in 0..n {
                    for k in &planar {
                        bajty.extend_from_slice(&k[i].to_le_bytes());
                    }
                }
                r.vzoriek += n as u64;
            }
            Err(e @ Chyba::MimoRozsahu(_)) => return Err(e),
            Err(_) => {
                // chybná AU: ticho rovnakej dĺžky, aby sa zvyšok nezosunul
                r.chyb += 1;
                bajty.resize(vzoriek * r.kanalov * 4, 0);
                r.vzoriek += vzoriek as u64;
            }
        }
        vystup.write_all(&bajty).map_err(|e| Chyba::VstupVystup(e.to_string()))?;
    }
    r.pocty = d.pocty();
    Ok(r)
}

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let Some((vstup, ciel)) = argumenty(&a) else {
        eprintln!(
            "použitie: aac_pcm <vstup.aac> <výstup.f32> | --loas <vstup> <výstup> | --asc <hex> --aul <vstup> <výstup>"
        );
        return ExitCode::from(2);
    };
    let citaj = |cesta: &str| std::fs::read(cesta).map_err(|e| Chyba::VstupVystup(format!("{cesta}: {e}")));
    let vysledok = (|| -> Vysledok<Vysledky> {
        let (konf, data, adts) = match vstup {
            Vstup::Loas => return Err(Chyba::MimoRozsahu("LOAS/LATM číta `media`, nie aac_pcm".into())),
            Vstup::Aul(asc, cesta) => (KonfiguraciaAac::z_asc(&asc)?, citaj(&cesta)?, false),
            Vstup::Adts(cesta) => {
                let d = citaj(&cesta)?;
                let prvy = ramce_adts(&d)
                    .next()
                    .ok_or_else(|| Chyba::PoskodeneData("ADTS: prázdny súbor".into()))??;
                (prvy.0.konfiguracia, d, true)
            }
        };
        let jednotky: Vec<&[u8]> = if adts {
            let mut v = Vec::new();
            for r in ramce_adts(&data) {
                let (h, telo) = r?;
                if h.blokov != 1 {
                    return Err(Chyba::MimoRozsahu("ADTS: viac raw_data_block v rámci zatiaľ nie".into()));
                }
                v.push(telo);
            }
            v
        } else {
            jednotky_aul(&data)?
        };
        let mut z = std::io::BufWriter::new(
            std::fs::File::create(&ciel).map_err(|e| Chyba::VstupVystup(format!("{ciel}: {e}")))?,
        );
        let r = dekoduj(konf, &jednotky, &mut z)?;
        z.flush().map_err(|e| Chyba::VstupVystup(e.to_string()))?;
        Ok(r)
    })();
    match vysledok {
        Ok(r) => {
            let pocty: Vec<String> = r.pocty.polozky().iter().map(|(m, n)| format!("{m}={n}")).collect();
            println!("AAC aot={} ramcov={} {}", r.aot, r.ramcov, pocty.join(" "));
            println!("ZVUK kanalov={} frekvencia={} vzoriek={}", r.kanalov, r.frekvencia, r.vzoriek);
            println!("VYSLEDOK ramcov={} chyb={}", r.ramcov, r.chyb);
            ExitCode::SUCCESS
        }
        Err(e @ Chyba::MimoRozsahu(_)) => {
            eprintln!("nepodporované: {e}");
            ExitCode::from(3)
        }
        Err(e) => {
            eprintln!("chyba: {e}");
            ExitCode::FAILURE
        }
    }
}

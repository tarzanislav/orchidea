//! `aac_pcm` – dekóduje AAC do surového f32 pre rozhodcu P1 (`aac-dekoder/nastroje/over_aac.py`, zmluva v jeho
//! hlavičke):
//!
//! ```text
//! aac_pcm <vstup.aac> <výstup.f32>                     ADTS
//! aac_pcm --loas <vstup.latm> <výstup.f32>             LOAS/LATM (StreamMuxConfig v toku)
//! aac_pcm --asc <hex> --aul <vstup.aul> <výstup.f32>   AU s AudioSpecificConfig; AUL = [u32 BE dĺžka][AU]…
//! ```
//!
//! Výstup: prekladané f32 LE, kanály v poradí prvkov `raw_data_block`, každá AU celá (bez orezania oneskorenia).
//! Návratový kód: 0 hotovo (chybné AU v `chyb=`, za ne ticho), 2 zlé argumenty, 3 nepodporované, 1 zlyhanie.

use std::io::Write;
use std::process::ExitCode;

use orchidea_aac_dekoder::dekoder::{DekoderAac, Pocty, ramce_adts};
use orchidea_aac_dekoder::konfiguracia::KonfiguraciaAac;
use orchidea_aac_dekoder::latm::{Latm, dlzka_loas};
use orchidea_jadro::{Chyba, Vysledok};

enum Vstup {
    Adts(String),
    Aul(Vec<u8>, String),
    Loas(String),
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
        [p, v, z] if p == "--loas" => Some((Vstup::Loas(v.clone()), z.clone())),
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
    /// rôzne hlavičky SBR (stručne)
    hlavicky: Vec<String>,
}

fn dekoduj(konf: KonfiguraciaAac, jednotky: &[&[u8]], vystup: &mut dyn Write) -> Vysledok<Vysledky> {
    let mut d = DekoderAac::novy_vratane_sbr(konf.clone())?;
    // HE-AAC bez signalizácie (implicitné SBR): rozhodne prvá jednotka
    if let Some(prva) = jednotky.first() {
        d.zisti_implicitne_sbr(prva);
    }
    let konf = d.konfiguracia().clone();
    let kanalov = konf.kanalov().map(|k| usize::from(k) * if konf.ps { 2 } else { 1 }).unwrap_or(0);
    let vzoriek = konf.vzoriek_vystupu();
    let mut planar: Vec<Vec<f32>> = Vec::new();
    let mut r = Vysledky {
        aot: konf.typ_objektu,
        kanalov,
        frekvencia: konf.vystupna_frekvencia(),
        ramcov: 0,
        chyb: 0,
        vzoriek: 0,
        pocty: Pocty::default(),
        hlavicky: Vec::new(),
    };
    let mut bajty = Vec::new();
    // rozbor po rámcoch (rozhodca): AAC_SBR_RAMCE=1 → riadok SBR_RAMEC za každý prvok SBR
    let ramce = std::env::var("AAC_SBR_RAMCE").is_ok_and(|v| v == "1");
    for au in jednotky {
        r.ramcov += 1;
        bajty.clear();
        let vysledok = d.dekoduj(au, &mut planar);
        if ramce {
            for v in d.sbr_ramce() {
                println!(
                    "SBR_RAMEC n={} reset={} xover={} kx={} trieda={} obalok={} la={}",
                    r.ramcov - 1,
                    u8::from(v.reset),
                    v.xover,
                    v.kx,
                    v.trieda,
                    v.obalok,
                    v.l_a
                );
            }
        }
        match vysledok {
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
    r.hlavicky = d.sbr_opis_hlaviciek();
    Ok(r)
}

fn main() -> ExitCode {
    // variant SBR na rozhodnutie rozhodcom (orchidea_aac_dekoder::sbr::varianty)
    if let Some(v) = std::env::var("AAC_SBR_VARIANT").ok().and_then(|v| v.parse().ok()) {
        orchidea_aac_dekoder::sbr::varianty::nastav(v);
    }
    let a: Vec<String> = std::env::args().skip(1).collect();
    let Some((vstup, ciel)) = argumenty(&a) else {
        eprintln!(
            "použitie: aac_pcm <vstup.aac> <výstup.f32> | --loas <vstup> <výstup> | --asc <hex> --aul <vstup> <výstup>"
        );
        return ExitCode::from(2);
    };
    let citaj = |cesta: &str| std::fs::read(cesta).map_err(|e| Chyba::VstupVystup(format!("{cesta}: {e}")));
    let vysledok = (|| -> Vysledok<Vysledky> {
        // LOAS: prístupové jednotky sa skopírujú (nie sú zarovnané na bajty)
        let mut loas_au: Vec<Vec<u8>> = Vec::new();
        let (konf, data, adts) = match vstup {
            Vstup::Loas(cesta) => {
                let d = citaj(&cesta)?;
                let mut l = Latm::nove();
                let mut p = 0usize;
                let mut v = Vec::new();
                while p < d.len() {
                    let n = dlzka_loas(&d[p..])
                        .ok_or_else(|| Chyba::PoskodeneData(format!("LOAS: na {p} chýba synchronizácia")))?;
                    let ramec =
                        d.get(p..p + n).ok_or_else(|| Chyba::PoskodeneData("LOAS: orezaný rámec".into()))?;
                    // rámce pred prvou StreamMuxConfig sa nedajú rozložiť – preskočia sa
                    match l.rozober_loas(ramec, &mut v) {
                        Ok(_) => loas_au.append(&mut v),
                        Err(Chyba::Chybajuce(_)) => {}
                        Err(e) => return Err(e),
                    }
                    p += n;
                }
                let k = l
                    .konfiguracia()
                    .ok_or_else(|| Chyba::Chybajuce("LOAS: žiadna StreamMuxConfig".into()))?;
                (k.asc.clone(), Vec::new(), false)
            }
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
        } else if !loas_au.is_empty() {
            loas_au.iter().map(Vec::as_slice).collect()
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
            if !r.hlavicky.is_empty() {
                println!("SBR hlavicky={}", r.hlavicky.join(","));
            }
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

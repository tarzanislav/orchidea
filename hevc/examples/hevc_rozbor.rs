//! Rozbor tokov HEVC (Annex B): jednotky NAL, parametrické sady, obrazy, odtlačky SEI, hlavičky rezov
//! a príprava parametrov pre hardvérové dekodéry V4L2 *stateless* (krok H1: POC, sady referencií, zoznamy,
//! poradie výstupu). V CI prejde skúšobné toky normy (ITU-T, JCT-VC) – každá parametrická sada a každá
//! hlavička rezu sa musí prečítať bez chyby a každý dekódovaný obraz sa musí vydať. Navyše identifikátory R1 pri
//! `nal_s_id` (obraz = `id` paketu s prvým rezom, `dpb`, výstup a uvoľnenie len pre známe obrazy, rovnaký prúd
//! udalostí ako pri `nal`) aj pri posune – rozbor od druhého obrazu IRAP (RASL sa preskočia).
//!
//! Spustenie: `cargo run --release -p orchidea-hevc --example hevc_rozbor -- <súbor alebo priečinok>…`
//! (s premennou ORCHIDEA_HEVC_PODROBNE vypíše celé SPS)

use orchidea_hevc::nal::typ;
use orchidea_hevc::sei::{self, OdtlacokObrazu};
use orchidea_hevc::v4l2::{UdalostV4l2, VYTVORENY};
use orchidea_hevc::{HlavickaNal, Pps, PripravaV4l2, Sps, Vps, jednotky_annex_b, rbsp};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Druh udalosti (na porovnanie prúdov `nal` a `nal_s_id`).
fn druh(u: &UdalostV4l2) -> char {
    match u {
        UdalostV4l2::Dekoduj(_) => 'D',
        UdalostV4l2::Vytvor { .. } => 'C',
        UdalostV4l2::Vystup(_) => 'O',
        UdalostV4l2::Uvolni(_) => 'U',
    }
}

/// Kontrola identifikátorov R1 pri `nal_s_id`.
#[derive(Default)]
struct KontrolaId {
    /// `id` paketov, v ktorých začal obraz
    zaciatky: HashSet<u64>,
    /// dekódované alebo vytvorené a ešte neuvoľnené obrazy
    zname: HashSet<u64>,
    vydane: HashSet<u64>,
    posledny: u64,
    druhy: String,
    chyby: Vec<String>,
}

impl KontrolaId {
    fn udalosti(&mut self, udalosti: &[UdalostV4l2]) {
        for u in udalosti {
            self.druhy.push(druh(u));
            match u {
                UdalostV4l2::Dekoduj(o) => {
                    if !self.zaciatky.contains(&o.id) || o.id <= self.posledny {
                        self.chyby.push(format!("R1: obraz s id {} nie je paket jeho prvého rezu", o.id));
                    }
                    self.posledny = o.id;
                    let d = &o.parametre.dekodovanie;
                    for e in &d.dpb[..usize::from(d.num_active_dpb_entries)] {
                        if !self.zname.contains(&e.timestamp) {
                            self.chyby.push(format!("R1: dpb obrazu {} s neznámym id {}", o.id, e.timestamp));
                        }
                    }
                    self.zname.insert(o.id);
                }
                UdalostV4l2::Vytvor { id, .. } => {
                    if id & VYTVORENY == 0 {
                        self.chyby.push(format!("R1: vytvorený obraz bez značky VYTVORENY ({id})"));
                    }
                    self.zname.insert(*id);
                }
                UdalostV4l2::Vystup(id) => {
                    if !self.zname.contains(id) || !self.vydane.insert(*id) {
                        self.chyby.push(format!("R1: výstup neznámeho alebo už vydaného obrazu {id}"));
                    }
                }
                UdalostV4l2::Uvolni(id) => {
                    if !self.zname.remove(id) {
                        self.chyby.push(format!("R1: uvoľnenie neznámeho obrazu {id}"));
                    }
                    self.vydane.remove(id);
                }
            }
        }
    }
}

/// Celý tok (alebo od jednotky `od`, pred ňou len parametrické sady) cez `nal_s_id`; `id` paketu = poradie
/// prístupovej jednotky od 1. Vráti kontrolu a reťazec druhov udalostí.
fn rozbor_s_id(jednotky: &[&[u8]], od: usize) -> KontrolaId {
    let mut p = PripravaV4l2::nova();
    let mut k = KontrolaId::default();
    let mut id = 0u64;
    for (i, j) in jednotky.iter().enumerate() {
        let Ok(h) = HlavickaNal::citaj(j) else { continue };
        if i < od && !matches!(h.typ, typ::VPS | typ::SPS | typ::PPS) {
            continue;
        }
        if h.typ < 32 && j.get(2).is_some_and(|b| b & 0x80 != 0) {
            id += 1;
            k.zaciatky.insert(id);
        }
        match p.nal_s_id(j, id) {
            Ok(u) => k.udalosti(&u),
            Err(e) => k.chyby.push(format!("R1 (od jednotky {od}): {e}")),
        }
    }
    let u = p.koniec();
    k.udalosti(&u);
    if !k.zname.is_empty() {
        k.chyby.push(format!("R1: po konci toku neuvoľnených {} obrazov", k.zname.len()));
    }
    k
}

fn subory(cesta: &Path, v: &mut Vec<PathBuf>) {
    if cesta.is_dir() {
        let mut polozky: Vec<_> =
            std::fs::read_dir(cesta).into_iter().flatten().flatten().map(|e| e.path()).collect();
        polozky.sort();
        for p in polozky {
            subory(&p, v);
        }
    } else if let Some(p) = cesta.extension().and_then(|e| e.to_str())
        && matches!(p.to_ascii_lowercase().as_str(), "bit" | "bin" | "hevc" | "h265" | "265")
    {
        v.push(cesta.to_path_buf());
    }
}

fn main() {
    let mut zoznam = Vec::new();
    for a in std::env::args().skip(1) {
        subory(Path::new(&a), &mut zoznam);
    }
    if zoznam.is_empty() {
        println!("Žiadne toky HEVC na rozbor.");
        return;
    }
    println!("| Tok | NAL | obrazov | SPS | PPS | MD5 SEI | rezov (H1) | dekódovať / vydať (H1) | chyby |");
    println!("|---|---|---|---|---|---|---|---|---|");
    let mut chyb_spolu = 0;
    for cesta in &zoznam {
        let Ok(data) = std::fs::read(cesta) else { continue };
        let (mut nal, mut obrazov, mut pps, mut md5) = (0usize, 0usize, 0usize, 0usize);
        let mut chyby = Vec::new();
        let mut popis_sps = String::from("–");
        let mut zloziek = 3;
        let mut priprava = PripravaV4l2::nova();
        let (mut rezov, mut dekodovat, mut vydat) = (0usize, 0usize, 0usize);
        let mut druhy = String::new();
        let mut spocitaj =
            |udalosti: Vec<UdalostV4l2>, dekodovat: &mut usize, vydat: &mut usize, rezov: &mut usize| {
                druhy.extend(udalosti.iter().map(druh));
                for u in udalosti {
                    match u {
                        UdalostV4l2::Dekoduj(o) => {
                            *dekodovat += 1;
                            *rezov += o.parametre.rezy.len();
                        }
                        UdalostV4l2::Vystup(_) => *vydat += 1,
                        _ => {}
                    }
                }
            };
        for j in jednotky_annex_b(&data) {
            nal += 1;
            match priprava.nal(j) {
                Ok(u) => spocitaj(u, &mut dekodovat, &mut vydat, &mut rezov),
                Err(e) => chyby.push(format!("H1: {e}")),
            }
            let h = match HlavickaNal::citaj(j) {
                Ok(h) => h,
                Err(e) => {
                    chyby.push(e.to_string());
                    continue;
                }
            };
            let r = rbsp(&j[2..]);
            match h.typ {
                typ::VPS => {
                    if let Err(e) = Vps::citaj(&r) {
                        chyby.push(format!("VPS: {e}"));
                    }
                }
                typ::SPS => match Sps::citaj(&r) {
                    Ok(s) => {
                        if std::env::var_os("ORCHIDEA_HEVC_PODROBNE").is_some() {
                            eprintln!("{s:#?}");
                        }
                        zloziek = if s.chroma_format_idc == 0 { 1 } else { 3 };
                        let (w, h) = s.zobrazene_rozmery();
                        popis_sps =
                            format!("{w}×{h} {} b {} CTB {}", s.bity_jasu, s.profil.meno(), 1 << s.log2_ctb);
                    }
                    Err(e) => chyby.push(format!("SPS: {e}")),
                },
                typ::PPS => match Pps::citaj(&r) {
                    Ok(_) => pps += 1,
                    Err(e) => chyby.push(format!("PPS: {e}")),
                },
                typ::PREFIX_SEI | typ::SUFFIX_SEI => match sei::spravy(&r) {
                    Ok(spravy) => {
                        for (t, obsah) in spravy {
                            if t == sei::ODTLACOK_OBRAZU {
                                match OdtlacokObrazu::citaj(obsah, zloziek) {
                                    Ok(OdtlacokObrazu::Md5(_)) => md5 += 1,
                                    Ok(_) => {}
                                    Err(e) => chyby.push(format!("SEI: {e}")),
                                }
                            }
                        }
                    }
                    Err(e) => chyby.push(format!("SEI: {e}")),
                },
                t if t < 32 && r.first().is_some_and(|b| b & 0x80 != 0) => obrazov += 1,
                _ => {}
            }
        }
        spocitaj(priprava.koniec(), &mut dekodovat, &mut vydat, &mut rezov);
        // R1: identifikátory pri nal_s_id – celý tok (rovnaký prúd udalostí ako pri nal) a od druhého IRAP (posun)
        let jednotky = jednotky_annex_b(&data);
        let k = rozbor_s_id(&jednotky, 0);
        if k.chyby.is_empty() && k.druhy != druhy {
            chyby.push("R1: nal_s_id dáva iný prúd udalostí ako nal".into());
        }
        chyby.extend(k.chyby);
        let irap: Vec<usize> = jednotky
            .iter()
            .enumerate()
            .filter(|(_, j)| {
                HlavickaNal::citaj(j)
                    .is_ok_and(|h| (16..=21).contains(&h.typ) && j.get(2).is_some_and(|b| b & 0x80 != 0))
            })
            .map(|(i, _)| i)
            .collect();
        if let Some(&od) = irap.get(1) {
            chyby.extend(rozbor_s_id(&jednotky, od).chyby);
        }
        let meno = cesta.file_name().map_or_else(String::new, |m| m.to_string_lossy().into_owned());
        if vydat > dekodovat {
            chyby.push(format!("H1: vydaných {vydat} obrazov z {dekodovat}"));
        }
        chyby.truncate(5);
        chyb_spolu += chyby.len();
        println!(
            "| {meno} | {nal} | {obrazov} | {popis_sps} | {pps} | {md5} | {rezov} | {dekodovat} / {vydat} | {} |",
            if chyby.is_empty() { "–".to_string() } else { chyby.join("; ") }
        );
    }
    println!();
    println!("**Tokov: {}, chýb rozboru: {chyb_spolu}**", zoznam.len());
    if chyb_spolu > 0 {
        std::process::exit(1);
    }
}

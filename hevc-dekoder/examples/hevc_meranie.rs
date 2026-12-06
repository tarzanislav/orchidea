//! Meranie vlastného dekodéra HEVC pre iný program (rozhranie R4 v `ORCHIDEA/rozhrania.md`): jeden súbor .hevc
//! (Annex B) → na štandardný výstup riadky v pevnom tvare, ktoré sa dajú rozobrať bez knižníc.
//!
//! Použitie: `hevc_meranie [--vlakna N] [--rychlost] [--etapy] [--profil] [--citace] [--pamat] [--preskakuj] [--variant V] [--varianty V,V… [--opakovani K]]
//! <súbor.hevc>`
//! - `--vlakna N` – počet vlákien dekódovania (predvolene počet jadier, najviac 8),
//! - `--rychlost` – bez MD5 obrazov a bez overovania SEI (čisté dekódovanie ako pri prehrávaní),
//! - `--etapy` – rozpis času po etapách (riadky `CAS`); meranie samo stojí niekoľko % času,
//! - `--profil` – profil po funkciách hlavného vlákna (riadky `PROFIL`, Linux aarch64 a x86-64; s `--vlakna 1`),
//! - `--varianty V,V…` – porovnanie A/B pokusných variantov dekodéra (`orchidea_hevc_dekoder::pokus`) na doske:
//!   K-krát (`--opakovani`, predvolene 3) za sebou každý variant v režime `rychlost`, pred každým behom chlad pod
//!   60 °C (najviac 120 s čakania); riadky `VARIANT` a na konci `VARIANT_SPOLU` (medián) – iné riadky nie sú;
//!   varianty od `pokus::POCET` vyššie sa preskočia,
//! - `--citace` – hardvérové počítadlá procesora za celé dekódovanie, všetky vlákna (riadky `CITAC`; takty,
//!   inštrukcie, L1D, L2, zbernica – modul `citace`),
//! - `--pamat` – priepustnosť pamäte dosky v 1 a N vláknach (riadky `PAMAT`, modul `pamat`); bez súboru len to,
//! - `--preskakuj` – obrazy bez odkazov (typ `*_N` v najvyššej podvrstve) sa nedekódujú ani nevydajú – výkon
//!   prehrávača, ktorý nestíha (`Dekoder::preskakuj_nereferencne`); `obrazov` vo `VYSLEDOK` je počet vydaných,
//! - `--variant V` – bežné meranie (aj `--etapy`, `--profil`) s pokusným variantom V (výstup bez zmeny; V od
//!   `pokus::POCET` vyššie = variant 0).
//!
//! Výstup (každý riadok začína kľúčovým slovom, polia `meno=hodnota` oddelené medzerou):
//! ```text
//! HEVC_MERANIE verzia=1 subor=<meno> vlakna=<n> rezim=md5|rychlost
//! OBRAZ poradie=<i> poc=<POC> sirka=<w> vyska=<h> md5=<32 hex>       (len v režime md5, v poradí výstupu)
//! VYSLEDOK obrazov=<n> cas_ms=<ms> obr_s=<x.y> sei_zhoda=<n> sei_nezhoda=<n> sei_bez=<n> chyby=<n> stav=<stav>
//! CHYBA <text>                                                         (0 až 5 riadkov)
//! CAS etapa=<meno> ms=<x.y> podiel=<x.y>                               (len s --etapy, 16 riadkov)
//! CAS_SPOLU stena_ms=<x> praca_ms=<x> vlakna=<n> vyuzitie=<x.y>        (len s --etapy)
//! PROFIL_SPOLU vzoriek=<n> stratene=<n> frekvencia=<Hz>                 (len s --profil)
//! PROFIL vzoriek=<n> podiel=<x.y> symbol=<meno>                        (najviac 40 riadkov, od najväčšieho)
//! PROFIL_NEDOSTUPNY dovod=<text>                                       (profil sa nedal spustiť)
//! CITAC udalost=<meno> pocet=<n> na_obraz=<x> beh=<x.y>                (len s --citace; beh = % času merania)
//! CITAC_NEDOSTUPNY udalost=<meno> dovod=<text>                         (len s --citace)
//! PAMAT vlakna=<n> citanie_mb_s=<x> zapis_mb_s=<x> kopia_mb_s=<x>      (len s --pamat, pred meraním toku)
//! VARIANT v=<v> opakovanie=<k> obrazov=<n> obr_s=<x.y> teplota_start=<x.y|?> chyby=<n>   (len s --varianty)
//! VARIANT_SPOLU v=<v> median_obr_s=<x.y> min_obr_s=<x.y> max_obr_s=<x.y> behov=<k>       (len s --varianty)
//! ```
//! `symbol` je zakódované meno funkcie (Rust v0, `_R…`; čitateľné cez `c++filt`); adresy mimo funkcií programu
//! nesú meno mapovania s `?` (napr. `?libc.so.6` – memset, memcpy); vzorkuje sa len používateľský priestor.
//! Etapy (vlastný čas, súčet cez všetky vlákna): `rozbor` (hlavné vlákno: NAL, hlavičky, správa obrazov),
//! `cabac` (CABAC a syntax CTU okrem koeficientov), `koeficienty` (CABAC koeficientov, residual_coding),
//! `pohyb` (kandidáti zlúčenia a AMVP vrátane TMVP), `intra`, `inter` (interpolácia a váženie jasu),
//! `transformacia` (dekvantizácia, spätná transformácia, rezíduum), `odblokovanie`, `sao`, `zverejnenie`
//! (kopírovanie hotových riadkov a pohybu), `odtlacok` (overenie SEI), `ostatne`, a čakania: `cakanie_ref`
//! (na riadky referencie z iného vlákna), `cakanie_hlavne` (hlavné vlákno na rad úloh či koniec),
//! `necinnost` (pracovné vlákno bez úlohy), `inter_farba` (medzisnímková predikcia farby; od 27. 11. je `inter`
//! len jas). `podiel` = % z `praca_ms` (súčet etáp okrem čakaní); `vyuzitie` =
//! praca_ms / (stena_ms × vlákna) v %.
//! `md5` je MD5 orezaného obrazu YUV 4:2:0 (rovina Y, U, V za sebou; Main 10 po 2 bajtoch, malý koniec –
//! ako `ffmpeg -pix_fmt yuv420p10le -f framemd5`). `stav`: `ok` (bez chyby a bez nezhody so
//! SEI), `nezhoda` (odtlačok SEI nesedí), `chyba` (chyba dekódovania alebo mimo profilu). Návratový kód: 0 = ok,
//! 1 = nezhoda alebo chyba, 2 = zlé argumenty alebo súbor sa nedá prečítať.

use orchidea_hevc::jednotky_annex_b;
use orchidea_hevc::odtlacok::{Md5, hex};
use orchidea_hevc_dekoder::{Dekoder, Vystup};
use std::time::Instant;

#[path = "spolocne/citace.rs"]
mod citace;
#[path = "spolocne/pamat.rs"]
mod pamat;
#[path = "spolocne/profil.rs"]
mod profil;

fn pouzitie() -> ! {
    eprintln!(
        "použitie: hevc_meranie [--vlakna N] [--rychlost] [--etapy] [--profil] [--citace] [--pamat] [--preskakuj] [--variant V] [--varianty V,V… [--opakovani K]] \
         <súbor.hevc>"
    );
    std::process::exit(2);
}

/// Teplota čipu v °C (Linux, prvá tepelná zóna), ak sa dá prečítať.
fn teplota() -> Option<f64> {
    let t = std::fs::read_to_string("/sys/class/thermal/thermal_zone0/temp").ok()?;
    t.trim().parse::<f64>().ok().map(|m| m / 1000.0)
}

/// Porovnanie A/B variantov (`--varianty`): striedavo K behov každého variantu, chlad pod 60 °C pred behom.
fn porovnaj_varianty(data: &[u8], n_vlakien: usize, varianty: &[u8], opakovani: usize) -> ! {
    // varianty mimo súčasného pokusu sa preskočia (rovnaké ako 0 – zbytočné behy by len hriali dosku)
    let varianty: Vec<u8> =
        varianty.iter().copied().filter(|&v| v < orchidea_hevc_dekoder::pokus::POCET).collect();
    let varianty = &varianty[..];
    let mut vysledky: Vec<Vec<f64>> = vec![Vec::new(); varianty.len()];
    let mut chyba = false;
    for k in 0..opakovani {
        for (i, &v) in varianty.iter().enumerate() {
            // chladný systém: doska vychladne pod 60 °C (najviac 120 s)
            for _ in 0..120 {
                if teplota().is_none_or(|t| t < 60.0) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
            let t0 = teplota().map_or("?".to_string(), |t| format!("{t:.1}"));
            orchidea_hevc_dekoder::pokus::nastav(v);
            let mut d = Dekoder::na_prehravanie().s_vlaknami(n_vlakien);
            let start = Instant::now();
            let mut obrazov = 0usize;
            for j in jednotky_annex_b(data) {
                obrazov += d.nal(j).len();
            }
            obrazov += d.koniec().len();
            let cas = start.elapsed().as_secs_f64();
            let obr_s = obrazov as f64 / cas.max(1e-9);
            let chyby = d.statistika.chyby.len();
            chyba |= chyby > 0;
            println!(
                "VARIANT v={v} opakovanie={k} obrazov={obrazov} obr_s={obr_s:.1} teplota_start={t0} chyby={chyby}"
            );
            vysledky[i].push(obr_s);
        }
    }
    orchidea_hevc_dekoder::pokus::nastav(0);
    for (&v, r) in varianty.iter().zip(&mut vysledky) {
        r.sort_by(f64::total_cmp);
        let (min, max) = (r.first().copied().unwrap_or(0.0), r.last().copied().unwrap_or(0.0));
        println!(
            "VARIANT_SPOLU v={v} median_obr_s={:.1} min_obr_s={min:.1} max_obr_s={max:.1} behov={}",
            r.get(r.len() / 2).copied().unwrap_or(0.0),
            r.len()
        );
    }
    std::process::exit(i32::from(chyba));
}

fn main() {
    let (mut vlakna, mut rychlost, mut etapy, mut profiluj, mut subor) = (None, false, false, false, None);
    let (mut citace, mut pamat, mut preskakuj) = (false, false, false);
    let (mut varianty, mut opakovani): (Option<Vec<u8>>, usize) = (None, 3);
    let mut variant = 0u8;
    let mut argumenty = std::env::args().skip(1);
    while let Some(a) = argumenty.next() {
        match a.as_str() {
            "--vlakna" => {
                let n = argumenty.next().and_then(|v| v.parse::<usize>().ok()).filter(|&n| n > 0);
                vlakna = Some(n.unwrap_or_else(|| pouzitie()));
            }
            "--rychlost" => rychlost = true,
            "--etapy" => etapy = true,
            "--profil" => profiluj = true,
            "--citace" => citace = true,
            "--pamat" => pamat = true,
            "--preskakuj" => preskakuj = true,
            "--varianty" => {
                let v: Option<Vec<u8>> = argumenty
                    .next()
                    .and_then(|v| v.split(',').map(|x| x.trim().parse::<u8>().ok()).collect());
                varianty = Some(v.filter(|v| !v.is_empty()).unwrap_or_else(|| pouzitie()));
            }
            "--variant" => {
                variant = argumenty.next().and_then(|v| v.parse::<u8>().ok()).unwrap_or_else(|| pouzitie());
            }
            "--opakovani" => {
                let n = argumenty.next().and_then(|v| v.parse::<usize>().ok()).filter(|&n| n > 0);
                opakovani = n.unwrap_or_else(|| pouzitie());
            }
            _ if subor.is_none() && !a.starts_with("--") => subor = Some(a),
            _ => pouzitie(),
        }
    }
    if pamat {
        let n = vlakna.unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()).min(8));
        for v in if n > 1 { vec![1, n] } else { vec![1] } {
            let p = pamat::zmeraj(v);
            println!(
                "PAMAT vlakna={} citanie_mb_s={:.0} zapis_mb_s={:.0} kopia_mb_s={:.0}",
                p.vlakna, p.citanie, p.zapis, p.kopia
            );
        }
        if subor.is_none() {
            return;
        }
    }
    let Some(subor) = subor else { pouzitie() };
    let data = match std::fs::read(&subor) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("súbor {subor} sa nedá prečítať: {e}");
            std::process::exit(2);
        }
    };
    let meno =
        std::path::Path::new(&subor).file_name().map_or(subor.clone(), |m| m.to_string_lossy().into_owned());

    // R4: bez --vlakna počet jadier (najviac 8) – výslovne, dekodér má inak vlastný predvolený počet
    let n_vlakien =
        vlakna.unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()).min(8));
    if let Some(v) = varianty {
        println!("HEVC_MERANIE verzia=1 subor={} vlakna={n_vlakien} rezim=varianty", meno.replace(' ', "_"));
        porovnaj_varianty(&data, n_vlakien, &v, opakovani);
    }
    orchidea_hevc_dekoder::pokus::nastav(if variant < orchidea_hevc_dekoder::pokus::POCET {
        variant
    } else {
        0
    });
    // počítadlá pred vytvorením vlákien dekodéra (dedia sa na vlákna vytvorené potom)
    let citace = citace.then(citace::Citace::spusti);
    let d = if rychlost { Dekoder::na_prehravanie() } else { Dekoder::novy() };
    let mut d = d.s_vlaknami(n_vlakien);
    d.preskakuj_nereferencne(preskakuj);
    println!(
        "HEVC_MERANIE verzia=1 subor={} vlakna={n_vlakien} rezim={}",
        meno.replace(' ', "_"),
        if rychlost { "rychlost" } else { "md5" }
    );

    orchidea_hevc_dekoder::etapy::zapni(etapy);
    let _ = orchidea_hevc_dekoder::etapy::vezmi();
    let profil = if profiluj { Some(profil::Profil::spusti()) } else { None };
    let start = Instant::now();
    let (mut poradie, mut yuv) = (0usize, Vec::new());
    let mut vypis = |obrazy: Vec<Vystup>| {
        for o in obrazy {
            if !rychlost {
                yuv.clear();
                o.zapis_yuv(&mut yuv);
                let mut m = Md5::novy();
                m.pridaj(&yuv);
                let [l, p, h, dl] = o.okno();
                println!(
                    "OBRAZ poradie={poradie} poc={} sirka={} vyska={} md5={}",
                    o.poc(),
                    o.sirka() - l - p,
                    o.vyska() - h - dl,
                    hex(&m.vysledok())
                );
            }
            poradie += 1;
        }
    };
    for j in jednotky_annex_b(&data) {
        vypis(d.nal(j));
    }
    vypis(d.koniec());
    let cas = start.elapsed().as_secs_f64();
    let profil = profil.map(|p| p.map(profil::Profil::zastav));

    let s = &d.statistika;
    let stav = if !s.chyby.is_empty() {
        "chyba"
    } else if !s.nezhoda.is_empty() {
        "nezhoda"
    } else {
        "ok"
    };
    println!(
        "VYSLEDOK obrazov={poradie} cas_ms={:.0} obr_s={:.1} sei_zhoda={} sei_nezhoda={} sei_bez={} chyby={} stav={stav}",
        cas * 1000.0,
        poradie as f64 / cas.max(1e-9),
        s.zhoda,
        s.nezhoda.len(),
        s.bez_odtlacku,
        s.chyby.len()
    );
    for c in s.chyby.iter().take(5) {
        println!("CHYBA {}", c.replace('\n', " "));
    }
    match profil {
        Some(Ok(v)) => {
            println!("PROFIL_SPOLU vzoriek={} stratene={} frekvencia=1000", v.vzoriek, v.stratenych);
            for (symbol, n) in v.po_symboloch.iter().take(40) {
                println!(
                    "PROFIL vzoriek={n} podiel={:.1} symbol={symbol}",
                    100.0 * *n as f64 / v.vzoriek.max(1) as f64
                );
            }
        }
        Some(Err(dovod)) => println!("PROFIL_NEDOSTUPNY dovod={dovod}"),
        None => {}
    }
    if let Some(c) = citace {
        // vlákna dekodéra skončia – až potom sú ich počty v udalostiach
        drop(d);
        for h in c.zastav() {
            match h.vysledok {
                Ok((n, beh)) => println!(
                    "CITAC udalost={} pocet={n} na_obraz={:.0} beh={beh:.1}",
                    h.meno,
                    n as f64 / poradie.max(1) as f64
                ),
                Err(dovod) => println!("CITAC_NEDOSTUPNY udalost={} dovod={dovod}", h.meno),
            }
        }
    }
    if etapy {
        use orchidea_hevc_dekoder::etapy::{VSETKY, vezmi};
        let ns = vezmi();
        let praca: u64 = VSETKY.iter().filter(|e| e.je_praca()).map(|&e| ns[e as usize]).sum();
        for e in VSETKY {
            let v = ns[e as usize];
            println!(
                "CAS etapa={} ms={:.1} podiel={:.1}",
                e.meno(),
                v as f64 / 1e6,
                100.0 * v as f64 / praca.max(1) as f64
            );
        }
        println!(
            "CAS_SPOLU stena_ms={:.0} praca_ms={:.0} vlakna={n_vlakien} vyuzitie={:.1}",
            cas * 1000.0,
            praca as f64 / 1e6,
            100.0 * praca as f64 / 1e9 / (cas * n_vlakien as f64).max(1e-9)
        );
    }
    std::process::exit(if stav == "ok" { 0 } else { 1 });
}

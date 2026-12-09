//! H146 (A, 9. 12. 2026): **AAC 5.1 → stereo pred bankou filtrov** (voľba `VolbyZvuku::aac_pred_bankou`, len X96)
//! – meracia skúška (`#[ignore]`), ručne na PC alebo na krabičke:
//!
//! `ORCHIDEA_ZVUK=<priečinok so súbormi AAC> cargo test --release -p orchidea-media --test aac_pred_bankou --
//!  --ignored --nocapture --test-threads=1`
//!
//! Pre každý súbor v priečinku, ktorého prvá zvuková stopa je AAC s viac ako 2 kanálmi (MKV, MP4, ADTS …):
//! - **odchýlka** – referencia = dekódovanie všetkých kanálov (bez voľby, ako dnes) a zmiešanie po banke v `f64`
//!   koeficientmi `hdmi::zmiesanie_stereo` (H118); s voľbou dekodér zmieša spektrá pred IMDCT. Najväčšia a RMS
//!   odchýlka v LSB 16 bitov a SNR; potom celá cesta prehrávača [`vystup_zvuku`] (prevod HDMI S32 24 bitov ako
//!   02 X96 a S16): rozdielne vzorky a najväčší rozdiel v LSB výstupu,
//! - **rýchlosť** – čas procesora (µs na 1 s obsahu, najlepší zo 7 behov) bez voľby a s ňou: samotný dekodér a celá
//!   cesta prehrávača (dekodér + prevod HDMI S32: zmiešanie, obmedzovač, zaokrúhlenie); IMDCT na blok,
//! - **okná** – sekvencie (dlhé, START, krátke, STOP) a KBD z dekodéra (prepínanie okien uprostred toku),
//! - `ODTLACOK` výstupu HDMI bez voľby (BLAKE3) – musí byť ten istý ako pred zmenou (bitová zhoda; `cena_cpu`).
//!
//! Riadky `H146_ODCHYLKA`, `H146_HDMI`, `H146_RYCHLOST`, `H146_OKNA`, `ODTLACOK`.

use orchidea_aac_dekoder::dekoder::{DekoderAac, hlavicka_adts, poradie_kanalov};
use orchidea_aac_dekoder::konfiguracia::{AOT_LC, FREKVENCIE, KonfiguraciaAac};
use orchidea_jadro::odtlacok::Hasovac;
use orchidea_media::hdmi::{VolbyZvuku, zmiesanie_stereo};
use orchidea_media::prehravanie::vystup_zvuku;
use orchidea_media::r5::{FormatVzoriekHdmi, SchopnostiHdmi};
use orchidea_media::stopa::{Kodek, Stopa};
use orchidea_media::zdroj::SuborovyZdroj;
use orchidea_media::zvuk::BlokZvuku;
use orchidea_media::{Limity, Paket, kontajner};
use std::time::Instant;

/// Behov merania rýchlosti (najlepší sa berie – iné procesy na stroji ho len zhoršia).
const OPAKOVANI: usize = 7;

fn nacitaj(cesta: &str) -> Option<(Stopa, Vec<Paket>)> {
    let mut k = kontajner::otvor(SuborovyZdroj::otvor(cesta).ok()?, Limity::default()).ok()?;
    let (index, stopa) =
        k.stopy().iter().enumerate().find(|(_, s)| s.zvuk.is_some()).map(|(i, s)| (i, s.clone()))?;
    let mut pakety = Vec::new();
    while let Some(p) = k.dalsi_paket().ok()? {
        if p.stopa == index {
            pakety.push(p);
        }
    }
    Some((stopa, pakety))
}

/// TV ako 02 X96 (stereo, S32 24 bitov 48 kHz) alebo len S16.
fn tv(formaty: Vec<FormatVzoriekHdmi>) -> SchopnostiHdmi {
    SchopnostiHdmi {
        formaty,
        max_kanalov: 2,
        frekvencie: vec![],
        max_bitov: 24,
        priechod_ac3: false,
        priechod_eac3: false,
        oneskorenie_tv_ns: None,
    }
}

/// Čas procesora vlákna (s) zo `schedstat`, inak nástenné hodiny.
fn cpu_vlakna() -> f64 {
    static ZACIATOK: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    std::fs::read_to_string("/proc/thread-self/schedstat")
        .ok()
        .and_then(|s| s.split_whitespace().next()?.parse::<u64>().ok())
        .map_or_else(|| ZACIATOK.get_or_init(Instant::now).elapsed().as_secs_f64(), |ns| ns as f64 * 1e-9)
}

/// Dekodér AAC stopy priamo (ako `media::aac`, bez implicitného SBR – len AAC-LC nad 24 kHz) a či sú pakety ADTS.
fn dekoder(stopa: &Stopa) -> Option<(DekoderAac, bool)> {
    let p = stopa.zvuk?;
    if stopa.konfiguracia.is_empty() {
        let k = KonfiguraciaAac {
            typ_objektu: AOT_LC,
            index_frekvencie: FREKVENCIE.iter().position(|&f| f == p.frekvencia)? as u8,
            frekvencia: p.frekvencia,
            konfiguracia_kanalov: p.kanalov,
            ramec_960: false,
            sbr: None,
            ps: false,
            pce: Vec::new(),
        };
        Some((DekoderAac::novy(k).ok()?, true))
    } else {
        Some((DekoderAac::novy(KonfiguraciaAac::z_asc(&stopa.konfiguracia).ok()?).ok()?, false))
    }
}

fn jednotka(p: &Paket, adts: bool) -> &[u8] {
    if !adts {
        return &p.data;
    }
    match hlavicka_adts(&p.data) {
        Ok(h) => p.data.get(h.dlzka_hlavicky..h.dlzka_ramca).unwrap_or(&[]),
        Err(_) => &[],
    }
}

/// Koeficienty (ľavý, pravý) v poradí kanálov dekodéra (prvky) z koeficientov rozloženia stopy (poradie WAVE).
fn koeficienty_dekodera(stopa: &Stopa, konfiguracia_kanalov: u8) -> Vec<[f64; 2]> {
    let k = zmiesanie_stereo(stopa.zvuk.unwrap().rozlozenie);
    let poradie = poradie_kanalov(konfiguracia_kanalov).filter(|p| p.len() == k.len());
    let mut v = vec![[0.0; 2]; k.len()];
    for (i, x) in k.iter().enumerate() {
        v[poradie.map_or(i, |p| p[i])] = *x;
    }
    v
}

/// Celá cesta prehrávača: bajty HDMI a počet rámcov.
fn hdmi(stopa: &Stopa, pakety: &[Paket], sch: &SchopnostiHdmi, pred_bankou: bool) -> (Vec<u8>, bool) {
    let volby = VolbyZvuku { aac_pred_bankou: pred_bankou, ..VolbyZvuku::default() };
    let (mut p, d) = vystup_zvuku(stopa, sch, volby, None).expect("výstup zvuku");
    let mut d = d.expect("dekodér");
    let par = *d.parametre();
    let mut blok = BlokZvuku::f32(par.frekvencia, par.rozlozenie);
    let (mut data, mut von) = (Vec::new(), Vec::new());
    for paket in pakety {
        if d.dekoduj(paket, &mut blok).is_err() || blok.ramcov == 0 {
            continue;
        }
        p.pcm_do(&blok, &mut data).expect("prevod HDMI");
        von.extend_from_slice(&data);
    }
    (von, p.zmiesava_dekoder())
}

#[test]
#[ignore]
fn aac_pred_bankou_odchylka_a_rychlost() {
    let Ok(priecinok) = std::env::var("ORCHIDEA_ZVUK") else {
        println!("ORCHIDEA_ZVUK nie je nastavená – nemeria sa");
        return;
    };
    let mut subory: Vec<_> = std::fs::read_dir(&priecinok)
        .expect("priečinok")
        .filter_map(|e| Some(e.ok()?.path().to_string_lossy().into_owned()))
        .collect();
    subory.sort();
    for cesta in subory {
        let meno = cesta.rsplit('/').next().unwrap_or_default().to_string();
        let Some((stopa, pakety)) = nacitaj(&cesta) else { continue };
        let Some(par) = stopa.zvuk.filter(|p| p.kanalov > 2 && matches!(stopa.kodek, Kodek::Aac)) else {
            continue;
        };
        let Some((mut ref_d, adts)) = dekoder(&stopa) else {
            println!("{meno}: dekodér AAC sa nedá vytvoriť – vynechané");
            continue;
        };
        let (mut zm_d, _) = dekoder(&stopa).unwrap();
        let konf = ref_d.konfiguracia().konfiguracia_kanalov;
        let koef = koeficienty_dekodera(&stopa, konf);
        let koef32: Vec<[f32; 2]> = koef.iter().map(|k| [k[0] as f32, k[1] as f32]).collect();
        assert!(zm_d.zmiesavaj_na_stereo_pred_bankou(&koef32), "{meno}: voľba sa nezapla");
        // odchýlka po blokoch (f32 pred prevodom HDMI)
        let (mut a, mut b) = (Vec::new(), Vec::new());
        let (mut najviac, mut e2, mut s2, mut vzoriek, mut blokov) = (0f64, 0f64, 0f64, 0usize, 0u64);
        for paket in &pakety {
            let au = jednotka(paket, adts);
            let (ra, rb) = (ref_d.dekoduj(au, &mut a), zm_d.dekoduj(au, &mut b));
            assert_eq!(ra.is_ok(), rb.is_ok(), "{meno}: chyba len v jednej ceste");
            if ra.is_err() {
                continue;
            }
            blokov += 1;
            for (o, vy) in b.iter().enumerate() {
                for (i, &y) in vy.iter().enumerate() {
                    let r: f64 = a.iter().zip(&koef).map(|(kan, k)| k[o] * f64::from(kan[i])).sum();
                    let e = (f64::from(y) - r) * 32768.0;
                    najviac = najviac.max(e.abs());
                    e2 += e * e;
                    s2 += r * r * 32768.0 * 32768.0;
                    vzoriek += 1;
                }
            }
        }
        let snr = 10.0 * (s2 / e2.max(1e-30)).log10();
        println!(
            "H146_ODCHYLKA {meno} kanalov={} frekvencia={} blokov={blokov} najviac_lsb16={najviac:.5} \
             rms_lsb16={:.6} snr_db={snr:.1}",
            par.kanalov,
            par.frekvencia,
            (e2 / vzoriek.max(1) as f64).sqrt()
        );
        let p = ref_d.pocty();
        let (imdct, bl) = zm_d.transformacii_pred_bankou().unwrap();
        println!(
            "H146_OKNA {meno} dlhe={} start={} kratke={} stop={} kbd={} tns={} imdct_na_blok={:.2} (bez voľby {})",
            p.dlhe,
            p.start,
            p.kratke,
            p.stop,
            p.kbd,
            p.tns,
            imdct as f64 / bl.max(1) as f64,
            a.len()
        );
        // celá cesta prehrávača: bajty HDMI bez voľby a s ňou
        for (formaty, bajtov) in
            [(vec![FormatVzoriekHdmi::S32Le], 4usize), (vec![FormatVzoriekHdmi::S16Le], 2)]
        {
            let sch = tv(formaty);
            let (x, v1) = hdmi(&stopa, &pakety, &sch, false);
            let (y, v2) = hdmi(&stopa, &pakety, &sch, true);
            assert!(!v1 && v2, "{meno}: zmiešanie v dekodéri len s voľbou");
            assert_eq!(x.len(), y.len(), "{meno}");
            let vzorka = |z: &[u8]| -> i64 {
                if bajtov == 2 {
                    i16::from_le_bytes([z[0], z[1]]) as i64
                } else {
                    (i32::from_le_bytes([z[0], z[1], z[2], z[3]]) >> 8) as i64
                }
            };
            let (mut max, mut rozne) = (0i64, 0usize);
            for (u, w) in x.chunks_exact(bajtov).zip(y.chunks_exact(bajtov)) {
                let d = (vzorka(u) - vzorka(w)).abs();
                max = max.max(d);
                rozne += usize::from(d != 0);
            }
            let bitov = if bajtov == 2 { 16 } else { 24 };
            println!(
                "H146_HDMI {meno} S{bitov} vzoriek={} roznych={rozne} najviac_lsb{bitov}={max}",
                x.len() / bajtov
            );
            if bajtov == 4 {
                let mut h = Hasovac::novy();
                h.pridaj(&x);
                println!("ODTLACOK {meno} bez_volby {}", h.dokonci().sestnastkovo());
            }
        }
        // rýchlosť dekodéra (najlepší z 3 behov), µs procesora na 1 s obsahu
        let sekund = blokov as f64 * ref_d.konfiguracia().vzoriek_ramca() as f64 / par.frekvencia as f64;
        let beh = |pred_bankou: bool| -> f64 {
            let (mut d, _) = dekoder(&stopa).unwrap();
            if pred_bankou {
                assert!(d.zmiesavaj_na_stereo_pred_bankou(&koef32));
            }
            let mut v = Vec::new();
            let t = cpu_vlakna();
            for paket in &pakety {
                let _ = d.dekoduj(jednotka(paket, adts), &mut v);
            }
            cpu_vlakna() - t
        };
        let najlepsi = |pred: bool| (0..OPAKOVANI).map(|_| beh(pred)).fold(f64::MAX, f64::min) * 1e6 / sekund;
        let (po, pred) = (najlepsi(false), najlepsi(true));
        // celá cesta prehrávača (dekodér + prevod HDMI S32: zmiešanie po banke, obmedzovač, zaokrúhlenie)
        let sch = tv(vec![FormatVzoriekHdmi::S32Le]);
        let cesta = |pred_bankou: bool| -> f64 {
            let volby = VolbyZvuku { aac_pred_bankou: pred_bankou, ..VolbyZvuku::default() };
            let (mut p, d) = vystup_zvuku(&stopa, &sch, volby, None).expect("výstup zvuku");
            let mut d = d.expect("dekodér");
            let par = *d.parametre();
            let mut blok = BlokZvuku::f32(par.frekvencia, par.rozlozenie);
            let mut data = Vec::new();
            let t = cpu_vlakna();
            for paket in &pakety {
                if d.dekoduj(paket, &mut blok).is_ok() && blok.ramcov > 0 {
                    p.pcm_do(&blok, &mut data).expect("prevod HDMI");
                }
            }
            cpu_vlakna() - t
        };
        let najlepsia =
            |pred: bool| (0..OPAKOVANI).map(|_| cesta(pred)).fold(f64::MAX, f64::min) * 1e6 / sekund;
        let (cesta_po, cesta_pred) = (najlepsia(false), najlepsia(true));
        println!(
            "H146_RYCHLOST {meno} dekoder_po_banke_us_s={po:.0} dekoder_pred_bankou_us_s={pred:.0} uspora_pct={:.1} \
             cesta_po_banke_us_s={cesta_po:.0} cesta_pred_bankou_us_s={cesta_pred:.0} uspora_cesty_pct={:.1} \
             ({sekund:.1} s)",
            100.0 * (1.0 - pred / po),
            100.0 * (1.0 - cesta_pred / cesta_po)
        );
    }
}

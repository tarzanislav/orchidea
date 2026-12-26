//! **Sonda rádií vlastnou cestou krabičky** (oprava 26. 12., skúška vlastníka na 02: STVR nehrajú, Expres šum
//! ~1 s, ČRo štart ~10 s). Spustí sa v CI (prostredie vlákien k staniciam nemá prístup). Pre každú stanicu
//! (`id=adresa` v argumentoch) otvorí prúd **tým istým klientom HTTP a tou istou cestou ako prehrávač**
//! (`ZivyPrud` s `Icy-MetaData: 1`, `kontajner::otvor_zivy`) a vypíše len čísla a slová – **adresu nie**:
//!
//! `SONDA id=<id> otvorene=ano|nie cas_otvorenia_ms=<ms> kodek=<…> zvuk=<Hz_kanálov> ramcov=<n> chyb_dekodera=<n>
//!  najvacsia=<0–1> rms_prva_s=<0–1> rms_dalej=<0–1> chyba=<text bez adresy>` + hlavička samostatného spojenia
//!  (`stav= content_type= icy_br= icy_metaint= transfer_encoding= prvych_bajtov= id3= zaciatok_zvuku=<B>_<formát>`)
//!
//! - `zaciatok_zvuku` – na ktorom bajte od začiatku tela odpovede je prvý overený rámec (Icecast posiela od
//!   ľubovoľného bajtu; 0 = zarovnané).
//! - `rms_prva_s` / `rms_dalej` – efektívna hodnota dekódovaného zvuku v prvej sekunde a potom (MP3 vlastným
//!   dekodérom): šum na začiatku = prvá sekunda oveľa hlasnejšia.
//!
//! Použitie: `radio_sonda [--sekund N] id=adresa …`

use std::sync::Arc;
use std::time::{Duration, Instant};

use lyra_prud::http::KlientHttp;
use lyra_prud::zivy::{VolbyZiveho, ZivyPrud};
use orchidea_media::kontajner;
use orchidea_media::mpa::DekoderMpa;
use orchidea_media::stopa::Kodek;
use orchidea_siet::x509::Overenie;

fn teraz_s() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Text chyby bez adresy (obrana: všetko od „://“ po medzeru preč).
fn bez_adresy(t: &str) -> String {
    t.split_whitespace()
        .map(|w| if w.contains("://") || (w.contains('/') && w.contains('.')) { "‹adresa›" } else { w })
        .collect::<Vec<_>>()
        .join("_")
}

fn sonda(id: &str, adresa: &str, sekund: u64) -> String {
    let overenie: Arc<dyn orchidea_siet::tls::Overovac + Send + Sync> =
        Arc::new(Overenie::mozilla(teraz_s()).0);
    // rovnaké pole ako stanica rádia v krabičke (uloha_stanice: User-Agent zo zoznamu – tu predvolený klienta)
    let klient = KlientHttp::novy(Some(overenie));
    let volby = VolbyZiveho { pokusov: 2, ..VolbyZiveho::default() };
    let zaciatok = Instant::now();
    let prud = match ZivyPrud::spusti(Arc::new(klient), adresa, &volby) {
        Ok(p) => p,
        Err(e) => return format!("SONDA id={id} otvorene=nie chyba={}", bez_adresy(&e.to_string())),
    };
    let mut m = match prud.otvor_kontajner(&volby) {
        Ok(m) => m,
        Err(e) => {
            prud.zastav();
            return format!(
                "SONDA id={id} otvorene=nie cas_otvorenia_ms={} chyba={}",
                zaciatok.elapsed().as_millis(),
                bez_adresy(&e.to_string())
            );
        }
    };
    let cas_otvorenia = zaciatok.elapsed().as_millis();
    let (format, kodek) = m
        .stopy()
        .first()
        .map(|s| {
            (
                format!("{:?}", s.kodek).replace(' ', ""),
                s.zvuk.as_ref().map(|z| format!("{}Hz_{}k", z.frekvencia, z.kanalov)),
            )
        })
        .unwrap_or_default();
    // dekóduje sa len prvá stopa (rádio má jednu)
    let mpa = m.stopy().first().is_some_and(|s| matches!(s.kodek, Kodek::MpegAudio { .. }));
    let frekvencia =
        m.stopy().first().and_then(|s| s.zvuk.as_ref()).map_or(44_100, |z| z.frekvencia) as usize;
    let mut d = DekoderMpa::novy();
    let (mut ramcov, mut chyb, mut najvacsia) = (0usize, 0usize, 0f32);
    let (mut sum1, mut n1, mut sum2, mut n2) = (0f64, 0usize, 0f64, 0usize);
    let koniec = Instant::now() + Duration::from_secs(sekund);
    while Instant::now() < koniec {
        match m.dalsi_paket() {
            Ok(Some(p)) => {
                if p.stopa != 0 {
                    continue;
                }
                ramcov += 1;
                if !mpa {
                    continue;
                }
                match d.dekoduj_ramec(&p.data) {
                    Ok(kanaly) => {
                        for k in &kanaly {
                            for &v in k {
                                najvacsia = najvacsia.max(v.abs());
                                if n1 < frekvencia * kanaly.len() {
                                    sum1 += f64::from(v * v);
                                    n1 += 1;
                                } else {
                                    sum2 += f64::from(v * v);
                                    n2 += 1;
                                }
                            }
                        }
                    }
                    Err(_) => chyb += 1,
                }
            }
            Ok(None) => {
                if m.caka_na_udaje() {
                    std::thread::sleep(Duration::from_millis(20));
                } else {
                    break;
                }
            }
            Err(_) => {
                chyb += 1;
                break;
            }
        }
    }
    prud.zastav();
    let rms =
        |s: f64, n: usize| if n == 0 { "-".to_string() } else { format!("{:.4}", (s / n as f64).sqrt()) };
    format!(
        "SONDA id={id} otvorene=ano cas_otvorenia_ms={cas_otvorenia} kodek={format} zvuk={} ramcov={ramcov} \
         chyb_dekodera={chyb} najvacsia={najvacsia:.3} rms_prva_s={} rms_dalej={}",
        kodek.unwrap_or_else(|| "-".into()),
        rms(sum1, n1),
        rms(sum2, n2),
    )
}

/// Hlavička a prvé bajty tela odpovede (zarovnanie začiatku): samostatné spojenie s `Icy-MetaData: 1` ako krabička.
fn zaciatok_tela(adresa: &str) -> String {
    let overenie: Arc<dyn orchidea_siet::tls::Overovac + Send + Sync> =
        Arc::new(Overenie::mozilla(teraz_s()).0);
    let klient = KlientHttp::novy(Some(overenie));
    match klient.otvor_prud(adresa, &[("Icy-MetaData", "1")]) {
        Ok((h, mut telo)) => {
            let mut d = vec![0u8; 64 << 10];
            let mut n = 0;
            let do_kedy = Instant::now() + Duration::from_secs(8);
            while n < d.len() && Instant::now() < do_kedy {
                match std::io::Read::read(&mut telo, &mut d[n..]) {
                    Ok(0) | Err(_) => break,
                    Ok(k) => n += k,
                }
            }
            d.truncate(n);
            let z = kontajner::zaciatok_zvuku(&d)
                .map_or("-".to_string(), |(p, f)| format!("{p}_{f:?}").replace(' ', ""));
            let pole = |k: &str| h.pole(k).map_or("-".to_string(), |v| bez_adresy(v.trim()));
            format!(
                "stav={} content_type={} icy_br={} icy_metaint={} transfer_encoding={} prvych_bajtov={n} id3={} zaciatok_zvuku={z}",
                h.stav,
                pole("content-type"),
                pole("icy-br"),
                pole("icy-metaint"),
                pole("transfer-encoding"),
                if d.starts_with(b"ID3") { "ano" } else { "nie" },
            )
        }
        Err(e) => format!("chyba_hlavicky={}", bez_adresy(&e.to_string())),
    }
}

fn main() {
    let arg: Vec<String> = std::env::args().skip(1).collect();
    let mut sekund = 6;
    let mut i = 0;
    while i < arg.len() {
        if arg[i] == "--sekund" {
            sekund = arg.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(6);
            i += 2;
            continue;
        }
        if let Some((id, adresa)) = arg[i].split_once('=') {
            println!("{} {}", sonda(id, adresa, sekund), zaciatok_tela(adresa));
        }
        i += 1;
    }
}

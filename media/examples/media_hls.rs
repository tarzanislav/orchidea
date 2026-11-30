//! Rozbor zoznamu HLS a prehranie jeho segmentov MPEG-TS cez živý zdroj – pre nezávislého rozhodcu v CI
//! (`media/nastroje/over_hls.py`, D5). Segmenty sú miestne súbory (adresy relatívne k ceste zoznamu, RFC 3986);
//! posielajú sa po náhodných kúskoch (1 B … 64 KiB, pevné semienko) do [`ZivyZdroj`] s oknom 1 MiB, ako by
//! prichádzali zo siete, a čítačka z nich číta pakety.
//!
//! Použitie: `media_hls <zoznam.m3u8> [--obrazovka ŠxV]` – na stdout:
//! ```text
//! ZOZNAM druh=hlavny variantov=<n> vydani=<n>
//! VARIANT index=<i> sirka=<b/s> rozlisenie=<ŠxV|-> kodeky=<a,b|-> len_kluce=<0|1> adresa=<cesta>
//! VYBER index=<i|->                                (pri hlavnom zozname; obrazovka a kodeky krabičky)
//! ZOZNAM druh=medialny verzia=<n> ciel=<s> prve=<n> koniec=<0|1> segmentov=<n> trvanie_ns=<n>
//! SEGMENT cislo=<n> trvanie_ns=<n> rozsah=<n@o|-> mapa=<cesta|-> nespojitost=<0|1> adresa=<cesta>
//! STOPA … / PAKET …                                (ako media_pakety; len segmenty MPEG-TS)
//! VYSLEDOK paketov=<n> segmentov=<n> najviac_v_okne=<B> cakani=<n>
//! ```
//! Návratový kód 0 ok, 1 chyba, 2 zlé argumenty.

use orchidea_hevc::odtlacok::Md5;
use orchidea_media::hls::{self, Hls, MoznostiPrehravania};
use orchidea_media::zivy::ZivyZdroj;
use orchidea_media::{Kodek, Limity, kontajner, m3u};

fn chyba(t: impl std::fmt::Display) -> ! {
    println!("CHYBA {t}");
    std::process::exit(1);
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let Some(cesta) = a.get(1) else {
        eprintln!("použitie: media_hls <zoznam.m3u8> [--obrazovka ŠxV]");
        std::process::exit(2);
    };
    let obrazovka = a.iter().position(|x| x == "--obrazovka").and_then(|i| a.get(i + 1)).and_then(|r| {
        let (s, v) = r.split_once('x')?;
        Some((s.parse().ok()?, v.parse().ok()?))
    });
    let cesta = std::fs::canonicalize(cesta).unwrap_or_else(|e| chyba(e)).to_string_lossy().into_owned();
    let bajty = std::fs::read(&cesta).unwrap_or_else(|e| chyba(e));
    let text = m3u::dekoduj(&bajty).unwrap_or_else(|e| chyba(e)).text;
    match hls::rozober(&text, &cesta).unwrap_or_else(|e| chyba(e)) {
        Hls::Hlavny(h) => {
            println!("ZOZNAM druh=hlavny variantov={} vydani={}", h.varianty.len(), h.vydania.len());
            for (i, v) in h.varianty.iter().enumerate() {
                println!(
                    "VARIANT index={i} sirka={} rozlisenie={} kodeky={} len_kluce={} adresa={}",
                    v.sirka_pasma,
                    v.rozlisenie.map_or("-".into(), |(s, w)| format!("{s}x{w}")),
                    if v.kodeky.is_empty() { "-".into() } else { v.kodeky.join(",") },
                    v.len_kluce as u8,
                    v.adresa
                );
            }
            let m = MoznostiPrehravania {
                najvacsie_rozlisenie: obrazovka,
                najvacsia_sirka_pasma: None,
                kodeky: vec![
                    Kodek::H264,
                    Kodek::Hevc,
                    Kodek::Aac,
                    Kodek::Ac3,
                    Kodek::MpegAudio { vrstva: 3 },
                ],
            };
            println!("VYBER index={}", hls::vyber_variant(&h, &m).map_or("-".into(), |i| i.to_string()));
        }
        Hls::Medialny(m) => {
            println!(
                "ZOZNAM druh=medialny verzia={} ciel={} prve={} koniec={} segmentov={} trvanie_ns={}",
                m.verzia,
                m.cielove_trvanie_s,
                m.prve_cislo,
                m.koniec as u8,
                m.segmenty.len(),
                m.trvanie_ns()
            );
            for s in &m.segmenty {
                println!(
                    "SEGMENT cislo={} trvanie_ns={} rozsah={} mapa={} nespojitost={} adresa={}",
                    s.cislo,
                    s.trvanie_ns,
                    s.rozsah.map_or("-".into(), |(n, o)| format!("{n}@{o}")),
                    s.inicializacia.as_ref().map_or("-", |i| i.adresa.as_str()),
                    s.nespojitost as u8,
                    s.adresa
                );
            }
            prehraj(&m);
        }
    }
}

/// Segmenty za sebou do živého zdroja po náhodných kúskoch; pakety ako `media_pakety`. Pred segmentom
/// s `EXT-X-DISCONTINUITY` sa ohlási nespojitosť ([`ZivyZdroj::nespojitost`]) – kúsky ju nikdy neprekročia.
fn prehraj(m: &hls::MedialnyZoznam) {
    let mut prud = Vec::new();
    let mut hranice = Vec::new();
    let mut mapa: Option<&hls::Inicializacia> = None;
    for s in &m.segmenty {
        if s.nespojitost && !prud.is_empty() {
            hranice.push(prud.len());
        }
        // fMP4 (EXT-X-MAP): inicializácia raz pred prvým segmentom; iná inicializácia = nový prúd (KLÍČ otvorí znova)
        if let Some(i) = &s.inicializacia {
            match mapa {
                None => {
                    let d = std::fs::read(&i.adresa).unwrap_or_else(|e| chyba(format!("{}: {e}", i.adresa)));
                    let d = match i.rozsah {
                        Some((n, o)) => d
                            .get(o as usize..(o + n) as usize)
                            .unwrap_or_else(|| chyba("rozsah mapy mimo súboru"))
                            .to_vec(),
                        None => d,
                    };
                    prud.extend(d);
                    mapa = Some(i);
                }
                Some(a) if a == i => {}
                Some(_) => chyba("zmena EXT-X-MAP uprostred zoznamu – v tejto skúške nie"),
            }
        }
        let d = std::fs::read(&s.adresa).unwrap_or_else(|e| chyba(format!("{}: {e}", s.adresa)));
        let d = match s.rozsah {
            Some((n, o)) => {
                d.get(o as usize..(o + n) as usize).unwrap_or_else(|| chyba("rozsah mimo súboru")).to_vec()
            }
            None => d,
        };
        prud.extend(d);
    }
    let z = ZivyZdroj::novy(1 << 20);
    let mut lcg = 0x5eed_u64;
    let mut kus = || {
        lcg = lcg.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        1 + ((lcg >> 33) % 65536) as usize
    };
    let mut odoslane = 0;
    let mut h = 0;
    // najviac `d` bajtov, nie cez najbližšiu hranicu nespojitosti (na nej ju ohlási)
    let mut posli = |z: &ZivyZdroj, odoslane: &mut usize, d: usize| {
        while h < hranice.len() && hranice[h] == *odoslane {
            z.nespojitost();
            h += 1;
        }
        let po = hranice.get(h).copied().unwrap_or(prud.len());
        let d = d.min(po - *odoslane).min(z.volne());
        *odoslane += z.pridaj(&prud[*odoslane..*odoslane + d]);
        d
    };
    while odoslane < prud.len() && z.v_okne() < 1 << 20 {
        let k = kus();
        if posli(&z, &mut odoslane, k) == 0 && z.volne() == 0 {
            break;
        }
    }
    if odoslane == prud.len() {
        z.ukonci();
    }
    let mut k = kontajner::otvor_zivy(z.clone(), Limity::default()).unwrap_or_else(|e| chyba(e));
    for (i, s) in k.stopy().iter().enumerate() {
        println!(
            "STOPA index={i} cislo={} druh={:?} kodek={}",
            s.cislo,
            s.druh,
            s.kodek.meno().replace(' ', "_")
        );
    }
    let cas = |t: Option<i64>| t.map_or("-".to_string(), |t| t.to_string());
    let (mut n, mut najviac, mut cakani) = (0u64, 0usize, 0u64);
    loop {
        match k.dalsi_paket() {
            Ok(Some(p)) => {
                n += 1;
                let mut h = Md5::novy();
                h.pridaj(&p.data);
                let md5: String = h.vysledok().iter().map(|b| format!("{b:02x}")).collect();
                println!(
                    "PAKET stopa={} pts={} dts={} trvanie={} kluc={} velkost={} md5={md5}",
                    p.stopa,
                    cas(p.pts),
                    cas(p.dts),
                    cas(p.trvanie),
                    p.klucovy as u8,
                    p.data.len()
                );
            }
            Ok(None) if k.caka_na_udaje() => {
                cakani += 1;
                if odoslane == prud.len() {
                    z.ukonci();
                    continue;
                }
                if z.volne() == 0 {
                    chyba("okno plné, hoci čítačka čaká");
                }
                let k = kus();
                posli(&z, &mut odoslane, k);
                najviac = najviac.max(z.v_okne());
            }
            Ok(None) => break,
            Err(e) => chyba(e),
        }
    }
    println!("VYSLEDOK paketov={n} segmentov={} najviac_v_okne={najviac} cakani={cakani}", m.segmenty.len());
}

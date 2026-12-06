//! HLS na požiadanie (S3 `remux`): fMP4 z malého zapisovača MP4 balíka `orchidea-media` rozdelený na `init.mp4`
//! a segmenty po 1 s, server v pamäti. Pakety sa musia zhodovať so súborom, posun ide na segment s cieľom,
//! rastúci zoznam (EVENT) a posun za vygenerovaný úsek (S3 `seek`).

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lyra_prud::{KontajnerHls, Otvaranie, Stahovac, VolbyHls, VolbyVlakna, hls};
use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::kontajner::{self, Kontajner, Posun};
use orchidea_media::{Limity, Paket, PametovyZdroj};

#[path = "../../../media/tests/spolocne/mp4.rs"]
mod mp4;

const ZAKLAD: &str = "https://s3.test/hls/7/";
const SEGMENTOV: usize = 8;

/// fMP4: 40 fragmentov po 5 vzoriek (0,2 s); segment = 5 fragmentov = 1 s. Vráti (celý súbor, init, segmenty).
fn fmp4() -> (Vec<u8>, Vec<u8>, Vec<Vec<u8>>) {
    let d = mp4::fragmentovany_s(40, 300);
    let mut krabice = Vec::new();
    let mut i = 0;
    while i + 8 <= d.len() {
        let n = u32::from_be_bytes(d[i..i + 4].try_into().unwrap()) as usize;
        krabice.push((d[i + 4..i + 8].to_vec(), i..i + n));
        i += n;
    }
    assert_eq!(i, d.len());
    assert_eq!(&krabice[0].0, b"ftyp");
    assert_eq!(&krabice[1].0, b"moov");
    let init = d[..krabice[1].1.end].to_vec();
    let fragmenty: Vec<&[u8]> = krabice[2..].chunks(2).map(|p| &d[p[0].1.start..p[1].1.end]).collect();
    assert_eq!(fragmenty.len(), 40);
    let segmenty = fragmenty.chunks(5).map(|f| f.concat()).collect();
    (d, init, segmenty)
}

/// Mediálny zoznam s prvými `n` segmentmi.
fn index(n: usize, koniec: bool, typ: &str) -> String {
    let mut t = format!("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:1\n#EXT-X-PLAYLIST-TYPE:{typ}\n");
    t.push_str("#EXT-X-MAP:URI=\"init.mp4\"\n");
    for k in 0..n {
        t.push_str(&format!("#EXTINF:1.000,\nseg_{k:05}.m4s\n"));
    }
    if koniec {
        t.push_str("#EXT-X-ENDLIST\n");
    }
    t
}

/// Server v pamäti: súbory podľa adresy bez otázky; voliteľne vyžaduje podpis v otázke.
struct Server {
    subory: Mutex<HashMap<String, Vec<u8>>>,
    poziadavky: Mutex<Vec<String>>,
    podpis: Option<String>,
}

impl Server {
    fn novy(podpis: Option<&str>, n: usize, koniec: bool, typ: &str) -> Arc<Server> {
        let (_, init, segmenty) = fmp4();
        let mut m = HashMap::new();
        m.insert(format!("{ZAKLAD}master.m3u8"), {
            b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000,CODECS=\"avc1.640028\",RESOLUTION=320x240\nindex.m3u8\n"
                .to_vec()
        });
        m.insert(format!("{ZAKLAD}index.m3u8"), index(n, koniec, typ).into_bytes());
        m.insert(format!("{ZAKLAD}init.mp4"), init);
        for (k, s) in segmenty.into_iter().enumerate() {
            m.insert(format!("{ZAKLAD}seg_{k:05}.m4s"), s);
        }
        Arc::new(Server {
            subory: Mutex::new(m),
            poziadavky: Mutex::new(Vec::new()),
            podpis: podpis.map(Into::into),
        })
    }

    fn zoznam(&self, n: usize, koniec: bool) {
        self.subory
            .lock()
            .unwrap()
            .insert(format!("{ZAKLAD}index.m3u8"), index(n, koniec, "EVENT").into_bytes());
    }

    fn pocet(&self, co: &str) -> usize {
        self.poziadavky.lock().unwrap().iter().filter(|p| p.contains(co)).count()
    }
}

impl Stahovac for Server {
    fn stiahni(&self, adresa: &str, rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        self.poziadavky.lock().unwrap().push(adresa.to_string());
        let (cesta, otazka) = adresa.split_once('?').map_or((adresa, None), |(c, q)| (c, Some(q)));
        if let Some(p) = &self.podpis
            && otazka != Some(p.as_str())
        {
            return Err(Chyba::VstupVystup("sieť: server adresu odmietol (403)".into()));
        }
        let d = self.subory.lock().unwrap().get(cesta).cloned();
        let d = d.ok_or_else(|| Chyba::VstupVystup("sieť: server odpovedal 404".into()))?;
        let d = match rozsah {
            Some((n, od)) => d[od as usize..(od + n) as usize].to_vec(),
            None => d,
        };
        Ok(Box::new(Cursor::new(d)))
    }
}

fn zo_suboru() -> Vec<Paket> {
    let (d, _, _) = fmp4();
    let mut k = kontajner::otvor(PametovyZdroj::novy(d), Limity::default()).unwrap();
    std::iter::from_fn(|| k.dalsi_paket().unwrap()).collect()
}

/// Pakety do konca; pri čakaní (rastúci zoznam) krátko spí.
fn vsetky(k: &mut dyn Kontajner) -> Vec<Paket> {
    let mut v = Vec::new();
    let zaciatok = Instant::now();
    loop {
        match k.dalsi_paket().unwrap() {
            Some(p) => v.push(p),
            None if k.caka_na_udaje() => {
                assert!(zaciatok.elapsed() < Duration::from_secs(60), "zaseklo sa");
                std::thread::sleep(Duration::from_millis(5));
            }
            None => return v,
        }
    }
}

/// Čas zobrazenia, čas dekódovania, kľúčový, dĺžka a prvý bajt paketu.
type Obsah = (Option<i64>, Option<i64>, bool, usize, u8);

/// Obsah paketu bez polohy v prúde a príznaku prerušenia (po posune iné).
fn obsah(v: &[Paket]) -> Vec<Obsah> {
    v.iter().map(|p| (p.pts, p.dts, p.klucovy, p.data.len(), p.data[0])).collect()
}

fn otvor(s: &Arc<Server>, adresa: &str, volby: VolbyHls) -> KontajnerHls {
    hls::otvor(s.clone(), adresa, volby).unwrap()
}

#[test]
fn vod_cez_hlavny_zoznam_ako_subor() {
    let s = Server::novy(None, SEGMENTOV, true, "VOD");
    let mut k = otvor(&s, &format!("{ZAKLAD}master.m3u8"), VolbyHls::default());
    let ocakavane = zo_suboru();
    assert_eq!(ocakavane.len(), 200);
    assert_eq!(k.stopy().len(), 1);
    assert_eq!(k.trvanie_ns(), Some(8_000_000_000));
    let v = vsetky(&mut k);
    // init + segmenty za sebou = ten istý súbor: pakety zhodné aj s polohou
    assert_eq!(v, ocakavane);
    assert_eq!(s.pocet("init.mp4"), 1);
    assert_eq!(s.pocet(".m4s"), SEGMENTOV);
}

#[test]
fn posun_zacne_segmentom_s_cielom() {
    let s = Server::novy(None, SEGMENTOV, true, "VOD");
    let mut k = otvor(&s, &format!("{ZAKLAD}index.m3u8"), VolbyHls::default());
    let subor = zo_suboru();
    for (ciel, segment) in [(5_300_000_000i64, 5usize), (0, 0), (7_999_000_000, 7), (2_000_000_000, 2)] {
        let t = k.posun(ciel, Posun::Presny).unwrap();
        assert_eq!(t, segment as i64 * 1_000_000_000, "posun na {ciel}");
        let v = vsetky(&mut k);
        assert_eq!(obsah(&v), obsah(&subor[segment * 25..]), "pakety po posune na {ciel}");
        assert!(v[0].klucovy && v[0].prerusenie);
    }
}

#[test]
#[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
fn rastuci_zoznam_vo_vlakne() {
    let s = Server::novy(None, 2, false, "EVENT");
    let rast = {
        let s = s.clone();
        std::thread::spawn(move || {
            for n in 3..=SEGMENTOV {
                std::thread::sleep(Duration::from_millis(150));
                s.zoznam(n, n == SEGMENTOV);
            }
        })
    };
    let (st, a) = (s.clone(), format!("{ZAKLAD}index.m3u8"));
    let mut k = Otvaranie::spusti(
        move || Ok(Box::new(hls::otvor(st, &a, VolbyHls::default())?) as Box<dyn Kontajner>),
        VolbyVlakna::default(),
    )
    .unwrap()
    .cakaj(Duration::from_secs(30))
    .unwrap();
    // trvanie rastúceho zoznamu nevedno, kým nemá koniec
    assert_eq!(k.trvanie_ns(), None);
    let v = vsetky(&mut k);
    rast.join().unwrap();
    assert_eq!(v, zo_suboru());
    assert!(s.pocet("index.m3u8") >= 3, "zoznam sa načítaval znova");
}

#[test]
fn posun_za_vygenerovany_usek() {
    let s = Server::novy(None, 2, false, "EVENT");
    let ziadane = Arc::new(AtomicUsize::new(0));
    let (s2, z2) = (s.clone(), ziadane.clone());
    let volby = VolbyHls {
        posun_mimo: Some(Arc::new(move |ms: i64| {
            z2.store(ms as usize, Ordering::Release);
            s2.zoznam(SEGMENTOV, true);
            Ok(())
        })),
        trvanie_ns: Some(8_000_000_000),
        ..VolbyHls::default()
    };
    let mut k = otvor(&s, &format!("{ZAKLAD}index.m3u8"), volby);
    assert_eq!(k.trvanie_ns(), Some(8_000_000_000), "trvanie z plánu");
    assert_eq!(k.posun(6_500_000_000, Posun::Presny).unwrap(), 6_000_000_000);
    assert_eq!(ziadane.load(Ordering::Acquire), 6500);
    let v = vsetky(&mut k);
    assert_eq!(obsah(&v), obsah(&zo_suboru()[150..]));
}

#[test]
fn podpis_sa_doplni_adresam_bez_otazky() {
    let s = Server::novy(Some("sig=abc&exp=9"), SEGMENTOV, true, "VOD");
    let a = format!("{ZAKLAD}master.m3u8?sig=abc&exp=9");
    // bez doplnenia server odmietne už mediálny zoznam
    assert!(hls::otvor(s.clone(), &a, VolbyHls::default()).is_err());
    let mut k = otvor(&s, &a, VolbyHls { doplnit_otazku: true, ..VolbyHls::default() });
    assert_eq!(vsetky(&mut k).len(), 200);
}

/// AES-128-CBC s výplňou PKCS #7 (na skúšku – dešifrovanie je v `lyra_prud`).
fn zasifruj(kluc: &[u8; 16], iv: [u8; 16], d: &[u8]) -> Vec<u8> {
    let aes = orchidea_kryptografia::aes::Aes::novy(kluc).unwrap();
    let n = 16 - d.len() % 16;
    let mut v = d.to_vec();
    v.extend(std::iter::repeat_n(n as u8, n));
    let mut predosly = iv;
    for kus in v.chunks_exact_mut(16) {
        let mut b: [u8; 16] = std::array::from_fn(|i| kus[i] ^ predosly[i]);
        aes.blok(&mut b);
        kus.copy_from_slice(&b);
        predosly = b;
    }
    v
}

#[test]
fn aes_128_segmenty_ako_subor() {
    // segmenty 0–3 kľúčom A bez IV (IV = číslo segmentu), 4–7 kľúčom B s IV; init nešifrovaný
    let s = Server::novy(None, SEGMENTOV, true, "VOD");
    let (ka, kb) = ([0x11u8; 16], *b"0123456789abcdef");
    let iv_b = [0xA5u8; 16];
    let mut t = index(SEGMENTOV, true, "VOD");
    t = t.replace(
        "#EXT-X-MAP:URI=\"init.mp4\"\n",
        "#EXT-X-MAP:URI=\"init.mp4\"\n#EXT-X-KEY:METHOD=AES-128,URI=\"kluc/a\"\n",
    );
    t = t.replace(
        "#EXTINF:1.000,\nseg_00004.m4s",
        "#EXT-X-KEY:METHOD=AES-128,URI=\"kluc/b\",IV=0xA5A5A5A5A5A5A5A5A5A5A5A5A5A5A5A5\n#EXTINF:1.000,\nseg_00004.m4s",
    );
    {
        let mut m = s.subory.lock().unwrap();
        m.insert(format!("{ZAKLAD}index.m3u8"), t.into_bytes());
        m.insert(format!("{ZAKLAD}kluc/a"), ka.to_vec());
        m.insert(format!("{ZAKLAD}kluc/b"), kb.to_vec());
        for k in 0..SEGMENTOV {
            let a = format!("{ZAKLAD}seg_{k:05}.m4s");
            let d = m[&a].clone();
            let z =
                if k < 4 { zasifruj(&ka, (k as u128).to_be_bytes(), &d) } else { zasifruj(&kb, iv_b, &d) };
            m.insert(a, z);
        }
    }
    let mut k = otvor(&s, &format!("{ZAKLAD}index.m3u8"), VolbyHls::default());
    assert_eq!(vsetky(&mut k), zo_suboru(), "dešifrované segmenty = pôvodný súbor");
    assert_eq!((s.pocet("kluc/a"), s.pocet("kluc/b")), (1, 1), "kľúč sa stiahne raz");
    assert!(!format!("{k:?}").contains("kluc"), "adresa kľúča nie je vo výpise");
    // zlý kľúč → výplň nesedí → chyba, nie ticho zlé prehrávanie
    s.subory.lock().unwrap().insert(format!("{ZAKLAD}kluc/a"), vec![0x22; 16]);
    let r = hls::otvor(s.clone(), &format!("{ZAKLAD}index.m3u8"), VolbyHls::default())
        .and_then(|mut k| std::iter::from_fn(|| k.dalsi_paket().transpose()).collect::<Vysledok<Vec<_>>>());
    assert!(r.is_err(), "zlý kľúč musí byť chyba");
}

#[test]
fn sample_aes_je_chyba() {
    let s = Server::novy(None, SEGMENTOV, true, "VOD");
    let t = index(SEGMENTOV, true, "VOD")
        .replace("#EXT-X-MAP", "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"kluc\"\n#EXT-X-MAP");
    s.subory.lock().unwrap().insert(format!("{ZAKLAD}index.m3u8"), t.into_bytes());
    let e = hls::otvor(s.clone(), &format!("{ZAKLAD}index.m3u8"), VolbyHls::default()).unwrap_err();
    assert!(e.to_string().contains("SAMPLE-AES"), "{e}");
}

#[test]
fn ziadna_adresa_vo_vypise() {
    let s = Server::novy(Some("sig=tajny"), SEGMENTOV, true, "VOD");
    let k = otvor(
        &s,
        &format!("{ZAKLAD}index.m3u8?sig=tajny"),
        VolbyHls { doplnit_otazku: true, ..VolbyHls::default() },
    );
    let t = format!("{k:?}");
    assert!(!t.contains("s3.test") && !t.contains("tajny") && !t.contains("seg_"), "{t}");
}

/// Živý zoznam (IPTV) s posuvným oknom: `okno` segmentov od čísla `od`, bez `EXT-X-PLAYLIST-TYPE` a bez konca –
/// počet segmentov sa nemení, mení sa `EXT-X-MEDIA-SEQUENCE`.
fn zivy_zoznam(od: usize, okno: usize, celkom: usize, koniec: bool) -> String {
    let mut t = format!(
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:{od}\n\
         #EXT-X-MAP:URI=\"init.mp4\"\n"
    );
    for k in od..(od + okno).min(celkom) {
        t.push_str(&format!("#EXTINF:1.000,\nseg_{k:05}.m4s\n"));
    }
    if koniec {
        t.push_str("#EXT-X-ENDLIST\n");
    }
    t
}

/// H47 (A, 6. 12. 2026): pakety živého zoznamu; keď čítačka čaká a od posledného posunu okna si zoznam znova
/// načítala, okno sa posunie (`dalsie` vráti nový začiatok okna, `None` = už nie).
fn zivy_prud(
    s: &Arc<Server>,
    k: &mut dyn Kontajner,
    celkom: usize,
    mut dalsie: impl FnMut(usize) -> Option<usize>,
) -> Vec<Paket> {
    let mut v = Vec::new();
    let zaciatok = Instant::now();
    let mut od = 0usize;
    let mut nacitani = s.pocet("index.m3u8");
    loop {
        match k.dalsi_paket().unwrap() {
            Some(p) => v.push(p),
            None if k.caka_na_udaje() => {
                assert!(
                    zaciatok.elapsed() < Duration::from_secs(20),
                    "živý prúd stojí po {} paketoch (zoznam sa posunul, čítačka to nevidí)",
                    v.len()
                );
                let n = s.pocet("index.m3u8");
                if n > nacitani {
                    nacitani = n;
                    if let Some(novy) = dalsie(od) {
                        od = novy;
                        let koniec = od + 3 >= celkom;
                        s.subory.lock().unwrap().insert(
                            format!("{ZAKLAD}index.m3u8"),
                            zivy_zoznam(od, 3, celkom, koniec).into_bytes(),
                        );
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            None => return v,
        }
    }
}

#[test]
fn zivy_zoznam_s_posuvnym_oknom() {
    // H47: do 6. 12. sa zoznam s rovnakým počtom segmentov považoval za nezmenený – prúd stál po prvých troch
    // segmentoch (na krabiciach vždy 749 paketov); teraz dôjdu všetky
    let s = Server::novy(None, SEGMENTOV, false, "EVENT");
    s.subory
        .lock()
        .unwrap()
        .insert(format!("{ZAKLAD}index.m3u8"), zivy_zoznam(0, 3, SEGMENTOV, false).into_bytes());
    let mut k = otvor(&s, &format!("{ZAKLAD}index.m3u8"), VolbyHls::default());
    let v = zivy_prud(&s, &mut k, SEGMENTOV, |od| (od + 3 < SEGMENTOV).then_some(od + 1));
    assert_eq!(v.len(), 200, "všetkých 8 segmentov, nie len prvé 3 (75 paketov)");
    assert_eq!(obsah(&v), obsah(&zo_suboru()));
    assert!(s.pocet("index.m3u8") >= 6, "zoznam sa načítaval znova");
}

#[test]
fn zivy_zoznam_ktory_usiel() {
    // H47: okno sa posunulo za segmenty, ktoré sme ešte nestiahli (3 a 4 zmizli) → pokračuje sa najstarším
    // v okne ako nespojitosťou, prúd nestojí
    let s = Server::novy(None, SEGMENTOV, false, "EVENT");
    s.subory
        .lock()
        .unwrap()
        .insert(format!("{ZAKLAD}index.m3u8"), zivy_zoznam(0, 3, SEGMENTOV, false).into_bytes());
    let mut k = otvor(&s, &format!("{ZAKLAD}index.m3u8"), VolbyHls::default());
    let v = zivy_prud(&s, &mut k, SEGMENTOV, |od| (od == 0).then_some(5));
    let subor = zo_suboru();
    let cakane: Vec<Obsah> = obsah(&subor[..75]).into_iter().chain(obsah(&subor[125..])).collect();
    // (nespojitosť živého zdroja uplatní čítačka MPEG-TS; fMP4 má časy z `tfdt`)
    assert_eq!(obsah(&v), cakane);
}

#[test]
fn zivy_zoznam_viac_ako_2000_paketov() {
    // H47: dlhý živý prúd – 12 segmentov po 200 paketoch (každý segment = všetkých 40 fragmentov), okno 3, posun
    // o 2 pri každom načítaní; na krabiciach sa prúd zastavil po 749 paketoch, tu musí dôjsť všetkých 2400
    let s = Server::novy(None, SEGMENTOV, false, "EVENT");
    let (_, init, segmenty) = fmp4();
    let telo = segmenty.concat();
    const CELKOM: usize = 12;
    {
        let mut m = s.subory.lock().unwrap();
        m.insert(format!("{ZAKLAD}init.mp4"), init);
        for k in 0..CELKOM {
            m.insert(format!("{ZAKLAD}seg_{k:05}.m4s"), telo.clone());
        }
        m.insert(format!("{ZAKLAD}index.m3u8"), zivy_zoznam(0, 3, CELKOM, false).into_bytes());
    }
    let mut k = otvor(&s, &format!("{ZAKLAD}index.m3u8"), VolbyHls::default());
    let v = zivy_prud(&s, &mut k, CELKOM, |od| (od + 3 < CELKOM).then_some((od + 2).min(CELKOM - 3)));
    assert_eq!(v.len(), CELKOM * 200);
    assert_eq!(s.pocet(".m4s"), CELKOM, "každý segment raz");
}

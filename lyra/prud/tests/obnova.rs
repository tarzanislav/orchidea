//! H75 – **živá stanica HLS nikdy neskončí sama**: zoznam bez `EXT-X-ENDLIST` po výpadku siete skúša znova
//! donekonečna (odstupy 1×, 2×, 4×, potom stále 8× prvého), pri každom pokuse najprv znova stiahne mediálny
//! zoznam; segment, ktorý z okna vypadol (alebo 404), → skok na živý okraj (RFC 8216 §6.3.3). VOD
//! (`EXT-X-ENDLIST`) po minutí pokusov skončí chybou ako doteraz. Zastavenie zvonka (zahodenie kontajnera)
//! ukončí aj vlákno, ktoré práve čaká na obnovu.
//!
//! Skúšobný server v pamäti (žiadna skutočná sieť), odstupy v ms namiesto s (2 ms ≙ 0,5 s).

use std::io::{Cursor, Read};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lyra_prud::{Obnova, Otvaranie, Stahovac, VolbyHls, VolbyVlakna, hls};
use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::kontajner::{self, Kontajner};
use orchidea_media::{Limity, Paket, PametovyZdroj};

#[path = "../../../media/tests/spolocne/mp4.rs"]
mod mp4;

const ZAKLAD: &str = "http://iptv.test/live/1/";
const SEGMENTOV: u64 = 8;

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
    let init = d[..krabice[1].1.end].to_vec();
    let fragmenty: Vec<&[u8]> = krabice[2..].chunks(2).map(|p| &d[p[0].1.start..p[1].1.end]).collect();
    let segmenty: Vec<Vec<u8>> = fragmenty.chunks(5).map(|f| f.concat()).collect();
    assert_eq!(segmenty.len() as u64, SEGMENTOV);
    (d, init, segmenty)
}

/// Stav skúšobnej živej stanice.
#[derive(Default)]
struct Stav {
    /// `EXT-X-MEDIA-SEQUENCE` – prvý segment v okne
    od: u64,
    /// segmentov v okne
    v_okne: u64,
    /// zoznam s `EXT-X-ENDLIST` (VOD)
    koniec: bool,
    /// prvá požiadavka na túto cestu spustí výpadok: (koniec cesty, zlyhaní, nové `od`)
    spustac: Option<(String, usize, Option<u64>)>,
    /// zostávajúce zlyhania (výpadok siete) – každá požiadavka jedno
    zlyhat: usize,
    /// segment, ktorý server nemá (404), hoci ho zoznam uvádza
    chybajuci: Option<u64>,
}

struct Stanica {
    init: Vec<u8>,
    segmenty: Vec<Vec<u8>>,
    stav: Mutex<Stav>,
    poziadavky: Mutex<Vec<String>>,
}

impl Stanica {
    fn nova(od: u64, v_okne: u64, koniec: bool) -> Arc<Stanica> {
        let (_, init, segmenty) = fmp4();
        Arc::new(Stanica {
            init,
            segmenty,
            stav: Mutex::new(Stav { od, v_okne, koniec, ..Stav::default() }),
            poziadavky: Mutex::new(Vec::new()),
        })
    }

    fn zoznam(s: &Stav) -> String {
        let mut t = format!(
            "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:{}\n\
             #EXT-X-MAP:URI=\"init.mp4\"\n",
            s.od
        );
        for k in s.od..(s.od + s.v_okne).min(SEGMENTOV) {
            t += &format!("#EXTINF:1.000,\nseg_{k:05}.m4s\n");
        }
        if s.koniec {
            t += "#EXT-X-ENDLIST\n";
        }
        t
    }

    fn pocet(&self) -> usize {
        self.poziadavky.lock().unwrap().len()
    }
}

impl Stahovac for Stanica {
    fn stiahni(&self, adresa: &str, _rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        self.poziadavky.lock().unwrap().push(adresa.to_string());
        let mut s = self.stav.lock().unwrap();
        if let Some((cesta, n, od)) = s.spustac.clone()
            && adresa.ends_with(&cesta)
        {
            s.spustac = None;
            s.zlyhat = n;
            if let Some(od) = od {
                s.od = od;
            }
        }
        if s.zlyhat > 0 {
            s.zlyhat -= 1;
            return Err(Chyba::VstupVystup("sieť: preklad mena servera zlyhal".into()));
        }
        let cesta = adresa.strip_prefix(ZAKLAD).unwrap_or(adresa);
        let d = match cesta {
            "index.m3u8" => Stanica::zoznam(&s).into_bytes(),
            "init.mp4" => self.init.clone(),
            c => {
                let k: u64 = c.trim_start_matches("seg_").trim_end_matches(".m4s").parse().unwrap();
                // segment mimo okna (alebo „chýbajúci“) server už nemá
                if k < s.od || k >= s.od + s.v_okne || s.chybajuci == Some(k) {
                    return Err(Chyba::VstupVystup("sieť: server adresu odmietol (404)".into()));
                }
                self.segmenty[k as usize].clone()
            }
        };
        Ok(Box::new(Cursor::new(d)))
    }
}

/// Pakety súboru po segmentoch (25 na segment).
fn pakety_segmentov() -> Vec<Vec<Paket>> {
    let (d, _, _) = fmp4();
    let mut k = kontajner::otvor(PametovyZdroj::novy(d), Limity::default()).unwrap();
    let v: Vec<Paket> = std::iter::from_fn(|| k.dalsi_paket().unwrap()).collect();
    assert_eq!(v.len() % SEGMENTOV as usize, 0);
    v.chunks(v.len() / SEGMENTOV as usize).map(<[Paket]>::to_vec).collect()
}

type Obsah = (Option<i64>, bool, usize, u8);

fn obsah(v: &[Paket]) -> Vec<Obsah> {
    v.iter().map(|p| (p.pts, p.klucovy, p.data.len(), p.data[0])).collect()
}

/// Voľby s rýchlym opakovaním (2, 4, 8, 16, 16 … ms) a zbieraním hlásení obnovy.
fn volby() -> (VolbyHls, Arc<Mutex<Vec<Obnova>>>) {
    let h = Arc::new(Mutex::new(Vec::new()));
    let h2 = h.clone();
    let v = VolbyHls {
        prvy_odstup: Duration::from_millis(2),
        hlasenie_obnovy: Some(Arc::new(move |o: &Obnova| h2.lock().unwrap().push(*o))),
        ..VolbyHls::default()
    };
    (v, h)
}

/// Číta, kým nemá `n` paketov (živý zoznam nikdy neskončí); chyba alebo koniec = zlyhanie skúšky.
fn citaj(k: &mut dyn Kontajner, n: usize) -> Vec<Paket> {
    let mut v = Vec::new();
    let zaciatok = Instant::now();
    while v.len() < n {
        match k.dalsi_paket() {
            Ok(Some(p)) => v.push(p),
            Ok(None) if k.caka_na_udaje() => {
                assert!(zaciatok.elapsed() < Duration::from_secs(30), "zaseklo sa ({} paketov)", v.len());
                std::thread::sleep(Duration::from_millis(1));
            }
            Ok(None) => panic!("živý prúd skončil sám po {} paketoch", v.len()),
            Err(e) => panic!("živý prúd skončil chybou po {} paketoch: {e}", v.len()),
        }
    }
    v
}

#[test]
fn vypadok_20_s_zivy_prud_pokracuje_bez_straty() {
    // okno so všetkými 8 segmentmi, bez ENDLIST: začiatok 3 cieľové trvania od konca = segment 5
    let s = Stanica::nova(0, SEGMENTOV, false);
    // výpadok pri segmente 6: 9 zlyhaní ≙ 0,5 + 1 + 2 + 4 × 6 s = 27,5 s (viac ako 20 s)
    s.stav.lock().unwrap().spustac = Some(("seg_00006.m4s".into(), 9, None));
    let (v, hlasenia) = volby();
    let mut k = hls::otvor(s.clone(), &format!("{ZAKLAD}index.m3u8"), v).unwrap();
    let seg = pakety_segmentov();
    let ocak: Vec<Paket> = seg[5..].concat();
    let p = citaj(&mut k, ocak.len());
    assert_eq!(obsah(&p), obsah(&ocak), "po výpadku pokračuje tým istým segmentom – bez straty");
    let h = hlasenia.lock().unwrap();
    assert_eq!(h.len(), 9, "{h:?}");
    let cakania: Vec<u64> = h.iter().map(|o| o.cakanie_ms).collect();
    assert_eq!(cakania, [2, 4, 8, 16, 16, 16, 16, 16, 16], "0,5 → 1 → 2 → 4 s, potom stále 4 s");
    assert!(h.iter().enumerate().all(|(i, o)| o.pokus == i as u32 + 1 && !o.skok_na_okraj), "{h:?}");
    assert_eq!(h[0].riadok(), "FILM_OBNOVA pokus=1 cakanie_ms=2 skok_na_okraj=nie prud=obraz");
}

#[test]
fn segment_mimo_okna_skok_na_zivy_okraj() {
    // okno 3 segmenty od 0 (začiatok = segment 0); počas výpadku pri segmente 1 sa okno posunie na 4..6
    let s = Stanica::nova(0, 3, false);
    s.stav.lock().unwrap().spustac = Some(("seg_00001.m4s".into(), 3, Some(4)));
    let (v, hlasenia) = volby();
    let mut k = hls::otvor(s.clone(), &format!("{ZAKLAD}index.m3u8"), v).unwrap();
    let seg = pakety_segmentov();
    let ocak: Vec<Paket> = [&seg[0][..], &seg[4][..], &seg[5][..], &seg[6][..]].concat();
    let p = citaj(&mut k, ocak.len());
    assert_eq!(obsah(&p), obsah(&ocak), "segment 0, potom živý okraj 4, 5, 6 (1 – 3 vypadli z okna)");
    let h = hlasenia.lock().unwrap();
    assert!(h.last().is_some_and(|o| o.skok_na_okraj), "{h:?}");
    assert_eq!(h.iter().filter(|o| o.skok_na_okraj).count(), 1, "{h:?}");
    assert_eq!(
        h.last().unwrap().riadok(),
        format!("FILM_OBNOVA pokus={} cakanie_ms=8 skok_na_okraj=ano prud=obraz", h.len())
    );
    let p = s.poziadavky.lock().unwrap();
    assert!(!p.iter().any(|a| a.ends_with("seg_00002.m4s") || a.ends_with("seg_00003.m4s")), "{p:?}");
}

#[test]
fn segment_404_v_okne_preskoci_dalej() {
    // okno 0..7 (začiatok segment 5); server segment 6 nemá (404), hoci ho zoznam uvádza → ďalší, 7
    let s = Stanica::nova(0, SEGMENTOV, false);
    s.stav.lock().unwrap().chybajuci = Some(6);
    let (v, hlasenia) = volby();
    let mut k = hls::otvor(s.clone(), &format!("{ZAKLAD}index.m3u8"), v).unwrap();
    let seg = pakety_segmentov();
    let ocak: Vec<Paket> = [&seg[5][..], &seg[7][..]].concat();
    let p = citaj(&mut k, ocak.len());
    assert_eq!(obsah(&p), obsah(&ocak));
    let h = hlasenia.lock().unwrap();
    assert_eq!(*h, [Obnova { pokus: 1, cakanie_ms: 2, skok_na_okraj: true, zvuk: false }]);
}

#[test]
fn vod_po_chybe_skonci_ako_doteraz() {
    // ten istý výpadok, ale zoznam s EXT-X-ENDLIST: chyba ukončí prehrávanie (opakovania sú v klientovi HTTP)
    let s = Stanica::nova(0, SEGMENTOV, true);
    s.stav.lock().unwrap().spustac = Some(("seg_00001.m4s".into(), 1000, None));
    let (v, hlasenia) = volby();
    let mut k = hls::otvor(s.clone(), &format!("{ZAKLAD}index.m3u8"), v).unwrap();
    let zaciatok = Instant::now();
    let chyba = loop {
        assert!(zaciatok.elapsed() < Duration::from_secs(30), "VOD sa zasekol");
        match k.dalsi_paket() {
            Ok(Some(_)) => {}
            Ok(None) if k.caka_na_udaje() => std::thread::sleep(Duration::from_millis(1)),
            Ok(None) => panic!("VOD skončil bez chyby"),
            Err(e) => break e,
        }
    };
    assert!(chyba.to_string().contains("preklad"), "{chyba}");
    assert!(hlasenia.lock().unwrap().is_empty(), "VOD sa neobnovuje");
    assert_eq!(s.pocet(), 4, "zoznam, init, segment 0 a jedna požiadavka na segment 1");
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá vlákna")]
fn trvaly_vypadok_konci_len_zvonka() {
    // vo vlákne (ako v prehrávači): trvalý výpadok – prúd čaká a skúša; zahodenie kontajnera (Stop) vlákno ukončí
    let s = Stanica::nova(0, SEGMENTOV, false);
    s.stav.lock().unwrap().spustac = Some(("seg_00006.m4s".into(), usize::MAX, None));
    let (v, hlasenia) = volby();
    let st: Arc<dyn Stahovac> = s.clone();
    let a = format!("{ZAKLAD}index.m3u8");
    let o = Otvaranie::spusti(
        move || Ok(Box::new(hls::otvor(st, &a, v)?) as Box<dyn Kontajner>),
        VolbyVlakna::default(),
    )
    .unwrap();
    let mut k = o.cakaj(Duration::from_secs(10)).unwrap();
    let zaciatok = Instant::now();
    let mut paketov = 0;
    // H88: aspoň 600 ms a aspoň 5 pokusov – čaká sa na pokusy (udalosť), nie pevný čas (CI macOS 8. 12.: za 600 ms
    // len 4 pokusy na pomalom behúni)
    while zaciatok.elapsed() < Duration::from_millis(600) || hlasenia.lock().unwrap().len() < 5 {
        let pokusov = hlasenia.lock().unwrap().len();
        assert!(zaciatok.elapsed() < Duration::from_secs(30), "neskúša ďalej ({pokusov})");
        match k.dalsi_paket() {
            Ok(Some(_)) => paketov += 1,
            Ok(None) => {
                assert!(k.caka_na_udaje(), "živý prúd skončil sám");
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => panic!("živý prúd skončil chybou: {e}"),
        }
    }
    let trvanie = zaciatok.elapsed();
    assert_eq!(paketov, 25, "segment 5 dohraný, potom čaká");
    let pokusov = hlasenia.lock().unwrap().len();
    assert!(pokusov >= 5, "skúša ďalej ({pokusov})");
    // chladne: odstup stále 16 ms (≙ 4 s) – najviac ~1 pokus za 15 ms (za 600 ms 45), nie slučka naprázdno
    let najviac = 5 + trvanie.as_millis() as usize / 15;
    assert!(pokusov <= najviac, "{pokusov} za {trvanie:?}");
    drop(k);
    std::thread::sleep(Duration::from_millis(400));
    let po_zastaveni = s.pocet();
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(s.pocet(), po_zastaveni, "po zastavení vlákno už nič nesťahuje");
}

#[test]
fn hlasenie_len_pocty() {
    let o = Obnova { pokus: 3, cakanie_ms: 4000, skok_na_okraj: true, zvuk: false };
    assert_eq!(o.riadok(), "FILM_OBNOVA pokus=3 cakanie_ms=4000 skok_na_okraj=ano prud=obraz");
    // H114: samostatný zvuk
    let o = Obnova { zvuk: true, skok_na_okraj: false, ..o };
    assert_eq!(o.riadok(), "FILM_OBNOVA pokus=3 cakanie_ms=4000 skok_na_okraj=nie prud=zvuk");
}

/// H103 nález 8: riadky `FILM_OBNOVA` pri trvalom výpadku – 1., 2., 5., 10. pokus, potom raz za minútu (predtým
/// každý pokus, každé 4 s: ~900 riadkov za hodinu).
#[test]
fn h104_riedenie_riadkov_obnovy() {
    let r = lyra_prud::RiedenieObnovy::default();
    let t0 = Instant::now();
    // odstupy 0,5 s, 1 s, 2 s, 4 s a potom stále 4 s – jedna hodina
    let mut t = Duration::ZERO;
    let mut zapisane = Vec::new();
    for pokus in 1u32.. {
        t += Duration::from_millis(500) * (1 << (pokus - 1).min(3));
        if t > Duration::from_secs(3600) {
            break;
        }
        let o = Obnova { pokus, cakanie_ms: 4000, skok_na_okraj: false, zvuk: false };
        if r.zapisat_v(&o, t0 + t) {
            zapisane.push(pokus);
        }
    }
    assert_eq!(zapisane[..7], [1, 2, 5, 10, 25, 40, 55], "potom každých 15 pokusov (60 s)");
    assert!(zapisane.len() <= 64, "{} riadkov za hodinu", zapisane.len());
    // nový výpadok začína odznova
    let o = Obnova { pokus: 1, cakanie_ms: 500, skok_na_okraj: false, zvuk: false };
    assert!(r.zapisat_v(&o, t0 + t));
    let o = Obnova { pokus: 3, cakanie_ms: 2000, skok_na_okraj: false, zvuk: false };
    assert!(!r.zapisat_v(&o, t0 + t + Duration::from_secs(120)), "3. pokus nie");
}

/// H108 nález 4: pokus so skokom na živý okraj sa zapíše vždy – aj keď ho riedenie inak vynechá (zberač z týchto
/// riadkov počíta skoky; predtým 3. pokus so skokom chýbal).
#[test]
fn h106_skok_na_okraj_sa_zapise_vzdy() {
    let r = lyra_prud::RiedenieObnovy::default();
    let t0 = Instant::now();
    let o = |pokus, skok_na_okraj| Obnova { pokus, cakanie_ms: 2000, skok_na_okraj, zvuk: false };
    assert!(r.zapisat_v(&o(1, false), t0));
    assert!(r.zapisat_v(&o(2, false), t0));
    assert!(!r.zapisat_v(&o(3, false), t0), "3. pokus bez skoku nie");
    assert!(r.zapisat_v(&o(3, true), t0), "3. pokus so skokom áno");
    assert!(r.zapisat_v(&o(40, true), t0 + Duration::from_secs(1)), "aj po 10. pokuse do minúty");
    assert!(!r.zapisat_v(&o(41, false), t0 + Duration::from_secs(2)));
}

/// **H114 (H112 nález 2):** obraz aj samostatný zvuk v tom istom výpadku – každý prúd sa riedi sám: 11. pokus zvuku
/// sa zapíše, hoci obraz zapísal svoj 10. pred sekundou (predtým spoločné riedenie riadok zvuku zahodilo a zberač
/// nevidel, že zvuk skúša ďalej); 11. pokus obrazu do minúty nie.
#[test]
fn h114_riedenie_obrazu_a_zvuku_zvlast() {
    let r = lyra_prud::RiedenieObnovy::default();
    let t0 = Instant::now();
    let o = |pokus, zvuk| Obnova { pokus, cakanie_ms: 4000, skok_na_okraj: false, zvuk };
    assert!(r.zapisat_v(&o(10, false), t0));
    assert!(r.zapisat_v(&o(11, true), t0 + Duration::from_secs(1)), "zvuk má vlastné riedenie");
    assert!(!r.zapisat_v(&o(11, false), t0 + Duration::from_secs(2)), "obraz do minúty nie");
    assert!(!r.zapisat_v(&o(12, true), t0 + Duration::from_secs(3)), "zvuk do minúty nie");
    assert!(r.zapisat_v(&o(26, false), t0 + Duration::from_secs(61)));
    assert!(r.zapisat_v(&o(26, true), t0 + Duration::from_secs(61)));
}

/// Kontajner, ktorý počíta volania `dalsi_paket` (budenie vlákna).
#[derive(Debug)]
struct Pocitadlo(Box<dyn Kontajner>, Arc<std::sync::atomic::AtomicUsize>);

impl Kontajner for Pocitadlo {
    fn format(&self) -> orchidea_media::kontajner::FormatKontajnera {
        self.0.format()
    }
    fn stopy(&self) -> &[orchidea_media::Stopa] {
        self.0.stopy()
    }
    fn trvanie_ns(&self) -> Option<i64> {
        self.0.trvanie_ns()
    }
    fn zaciatok_ns(&self) -> Option<i64> {
        self.0.zaciatok_ns()
    }
    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
        self.1.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.0.dalsi_paket()
    }
    fn caka_na_udaje(&self) -> bool {
        self.0.caka_na_udaje()
    }
    fn posun(&mut self, ciel_ns: i64, sposob: orchidea_media::kontajner::Posun) -> Vysledok<i64> {
        self.0.posun(ciel_ns, sposob)
    }
}

/// H103 nález 8: živý HLS na okraji – vlákno spí do ďalšieho načítania zoznamu (cieľové trvanie 1 s: bez zmeny
/// o 0,5 s), nie po 20 ms (predtým ~50 zobudení za sekundu); po výpadku do času pokusu obnovy.
#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá vlákna")]
fn h104_zivy_okraj_vlakno_spi_do_nacitania() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    for vypadok in [false, true] {
        let s = Stanica::nova(0, SEGMENTOV, false);
        if vypadok {
            // po segmente 5 trvalý výpadok: obnova 2, 4, 8, 16 … ms → tu 50 ms ≙ odstup 4 s
            s.stav.lock().unwrap().spustac = Some(("seg_00006.m4s".into(), usize::MAX, None));
        }
        let volby = VolbyHls { prvy_odstup: Duration::from_millis(50), ..VolbyHls::default() };
        let st: Arc<dyn Stahovac> = s.clone();
        let a = format!("{ZAKLAD}index.m3u8");
        let volani = Arc::new(AtomicUsize::new(0));
        let v = volani.clone();
        let mut k = Otvaranie::spusti(
            move || Ok(Box::new(Pocitadlo(Box::new(hls::otvor(st, &a, volby)?), v)) as Box<dyn Kontajner>),
            VolbyVlakna::default(),
        )
        .unwrap()
        .cakaj(Duration::from_secs(10))
        .unwrap();
        // segment 5 (a pri živom okraji aj 6, 7) celý, potom okraj alebo výpadok
        let n = if vypadok { 25 } else { 74 };
        let p = citaj(&mut k, n);
        assert_eq!(p.len(), n);
        std::thread::sleep(Duration::from_millis(300));
        let od = volani.load(Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(1500));
        let za = volani.load(Ordering::Relaxed) - od;
        // okraj: načítanie zoznamu každých 0,5 s (≈ 3 kolá); výpadok: pokus každých 400 ms (≈ 4 kolá) –
        // predtým po 20 ms ≈ 75 kôl
        assert!(za <= 12, "výpadok {vypadok}: {za} zobudení vlákna za 1,5 s");
        assert!(za >= 1, "výpadok {vypadok}: vlákno sa vôbec nezobudilo");
    }
}

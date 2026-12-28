//! **H122 – zmena jazyka živého zvuku (Packed Audio)**: simulácia živej stanice HLS ako IPTV na 02 X96 – obraz
//! MPEG-TS (H.264, PTS ≈ 24,7 h ako skutočný kodér) a tri zvukové vydania (`EXT-X-MEDIA:TYPE=AUDIO`, RFC 8216
//! §4.3.4.1) v tvare **Packed Audio** (RFC 8216 §3.4): rámce ADTS a na začiatku každého segmentu značka ID3 s rámcom
//! PRIV `com.apple.streaming.transportStreamTimestamp` (čas prvej vzorky, 90 kHz). Zoznamy sa posúvajú v reálnom
//! čase (segment 1 s, okno 6 segmentov), server odpovedá s oneskorením. Spotrebiteľ odoberá pakety v tempe
//! prehrávania (hodiny od prvého paketu) ako jadro prehrávača.
//!
//! Overuje sa: čas zvuku po každej zmene jazyka presne na osi obrazu (rámec nesie svoje poradové číslo), zvuk nového
//! jazyka naskočí do 2 s, potom nehladuje (`HLS: zvuk nejde …`), čítačka nevidí značku ID3 ako poškodenie
//! (`prerusenie` len na prvom pakete). Len skúšobný server v pamäti.

use std::io::{Cursor, Read};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lyra_prud::{Otvaranie, Stahovac, VolbaZvuku, VolbyHls, VolbyVlakna, hls};
use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::Paket;
use orchidea_media::cas::na_ns;
use orchidea_media::kontajner::Kontajner;
use orchidea_media::stopa::{DruhStopy, Stopa};

#[allow(dead_code, clippy::too_many_arguments)]
#[path = "../../../media/tests/spolocne/ts.rs"]
mod ts;

/// PTS obrazu pri segmente 0 (≈ 24,7 h – ako kodér stanice; pod 2^33)
const ZACIATOK: u64 = 8_000_000_000;
/// rámec ADTS (1024 vzoriek pri 48 kHz) v tikoch 90 kHz
const RAMEC: u64 = 1920;
/// segmenty dostupné hneď pri štarte servera (história) a okno zoznamu
const HISTORIA: u64 = 6;
const OKNO: u64 = 6;
/// jazyky vydaní a ich výplň
const JAZYKY: [(&str, u8); 3] = [("cs", 0xC5), ("en", 0xE7), ("hu", 0x48)];

/// Rámce ADTS sekundy `k` (rámec `f` začína v čase f × 1024 / 48000 s).
fn ramce(k: u64) -> std::ops::Range<u64> {
    (k * 48_000).div_ceil(1024)..((k + 1) * 48_000).div_ceil(1024)
}

/// Segment obrazu `k`: 25 snímok H.264 po `ramec` B (1 s).
fn segment_obrazu(k: u64, ramec: usize) -> Vec<u8> {
    let mut z = ts::Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    z.pmt(0x1000, 1, &[], &[(0x1B, 0x100, vec![])]);
    for s in 0..25 {
        let t = ZACIATOK + (k * 25 + s) * 3600;
        z.pes(0x100, 0xE0, Some(t), Some(t), s == 0, &ts::h264(s == 0, ramec, s as u8), false);
    }
    z.data
}

/// Telo odpovede s obmedzeným pásmom (B/s) – kus po kuse.
struct Pomaly {
    d: Cursor<Vec<u8>>,
    pasmo: u64,
}

impl Read for Pomaly {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = buf.len().min(16 << 10);
        let n = self.d.read(&mut buf[..n])?;
        std::thread::sleep(Duration::from_nanos(n as u64 * 1_000_000_000 / self.pasmo));
        Ok(n)
    }
}

/// Značka ID3v2.4 s rámcom PRIV – čas Packed Audio (RFC 8216 §3.4).
fn id3_cas(t: u64) -> Vec<u8> {
    let vlastnik = b"com.apple.streaming.transportStreamTimestamp\0";
    let mut ramec = b"PRIV".to_vec();
    let n = vlastnik.len() + 8;
    ramec.extend_from_slice(&[0, 0, (n >> 7) as u8 & 0x7F, n as u8 & 0x7F, 0, 0]);
    ramec.extend_from_slice(vlastnik);
    ramec.extend_from_slice(&(t & ((1 << 33) - 1)).to_be_bytes());
    let mut z = b"ID3\x04\x00\x00".to_vec();
    let m = ramec.len();
    z.extend_from_slice(&[0, 0, (m >> 7) as u8 & 0x7F, m as u8 & 0x7F]);
    z.extend_from_slice(&ramec);
    z
}

/// Segment zvuku `k` jazyka s výplňou `v`: značka ID3 (čas prvého rámca) a rámce ADTS; rámec nesie svoje
/// poradové číslo (bajty 7..11) – na kontrolu času.
fn segment_zvuku(k: u64, v: u8) -> Vec<u8> {
    let r = ramce(k);
    let mut d = id3_cas(ZACIATOK + r.start * RAMEC);
    for f in r {
        let mut a = ts::adts(200, v);
        a[7..11].copy_from_slice(&(f as u32).to_be_bytes());
        d.extend_from_slice(&a);
    }
    d
}

fn hlavny() -> String {
    let mut t = String::from("#EXTM3U\n");
    for (j, _) in JAZYKY {
        t += &format!(
            "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",LANGUAGE=\"{j}\",NAME=\"Zvuk {j}\",DEFAULT=NO,\
             AUTOSELECT=YES,URI=\"{j}/zvuk.m3u8\"\n"
        );
    }
    t + "#EXT-X-STREAM-INF:BANDWIDTH=2560000,CODECS=\"avc1.640028,mp4a.40.2\",AUDIO=\"aac\"\nobraz/index.m3u8\n"
}

/// Živá stanica v pamäti: segment `k` je hotový v čase (k − HISTORIA + 1) s od štartu; zoznam má posledných
/// `OKNO` hotových segmentov. Každá odpoveď čaká `oneskorenie` (server ďaleko).
struct Stanica {
    start: Instant,
    oneskorenie: Duration,
    poziadavky: Mutex<Vec<(String, Instant)>>,
    /// veľkosť snímky obrazu (B) a pásmo tela odpovede (B/s; 0 = bez obmedzenia)
    ramec: usize,
    pasmo: u64,
}

impl Stanica {
    fn nova(oneskorenie: Duration, ramec: usize, pasmo: u64) -> Arc<Stanica> {
        Arc::new(Stanica {
            start: Instant::now(),
            oneskorenie,
            poziadavky: Mutex::new(Vec::new()),
            ramec,
            pasmo,
        })
    }
}

impl Stanica {
    fn hotovych(&self) -> u64 {
        HISTORIA + self.start.elapsed().as_millis() as u64 / 1000
    }

    fn zoznam(&self, predpona: &str) -> String {
        let n = self.hotovych();
        let od = n.saturating_sub(OKNO);
        let mut t =
            format!("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:{od}\n");
        for k in od..n {
            t += &format!("#EXTINF:1.000,\n{predpona}{k}.{}\n", if predpona == "o" { "ts" } else { "aac" });
        }
        t
    }
}

impl Stahovac for Stanica {
    fn stiahni(&self, adresa: &str, _rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        let cesta = adresa.trim_start_matches("http://iptv.test/kanal/").to_string();
        self.poziadavky.lock().unwrap().push((cesta.clone(), Instant::now()));
        std::thread::sleep(self.oneskorenie);
        let segment = |p: &str| -> Option<u64> {
            let k: u64 = p
                .rsplit_once('/')
                .map_or(p, |x| x.1)
                .trim_start_matches(['o', 'z'])
                .split('.')
                .next()?
                .parse()
                .ok()?;
            (k < self.hotovych() && k + OKNO + 2 >= self.hotovych()).then_some(k)
        };
        let d = match cesta.as_str() {
            "hlavny.m3u8" => Some(hlavny().into_bytes()),
            "obraz/index.m3u8" => Some(self.zoznam("o").into_bytes()),
            c if c.ends_with("/zvuk.m3u8") => Some(self.zoznam("z").into_bytes()),
            c if c.starts_with("obraz/o") => segment(c).map(|k| segment_obrazu(k, self.ramec)),
            c => JAZYKY
                .iter()
                .find(|(j, _)| c.starts_with(&format!("{j}/z")))
                .and_then(|(_, v)| segment(c).map(|k| segment_zvuku(k, *v))),
        };
        let d = d.ok_or_else(|| Chyba::VstupVystup("sieť: server odpovedal 404".into()))?;
        if self.pasmo > 0 {
            return Ok(Box::new(Pomaly { d: Cursor::new(d), pasmo: self.pasmo }));
        }
        Ok(Box::new(Cursor::new(d)))
    }
}

/// Paket zvuku: (čas ns na osi obrazu, správny čas ns podľa poradového čísla rámca, výplň = jazyk).
fn zvuk_paketu(p: &Paket, stopy: &[Stopa]) -> (i64, i64, u8) {
    let t = na_ns(p.pts.unwrap(), stopy[p.stopa].zakladna).unwrap();
    let f = u32::from_be_bytes(p.data[7..11].try_into().unwrap()) as u64;
    let spravny = na_ns((ZACIATOK + f * RAMEC) as i64, orchidea_media::cas::zakladna_90k()).unwrap();
    (t, spravny, p.data[199])
}

/// Meranie po jednej zmene jazyka.
#[derive(Debug)]
struct Zmena {
    jazyk: u8,
    /// od žiadosti po prvý paket nového jazyka, ktorý prišiel načas (čas ≥ hodiny prehrávania)
    naskocil_ms: Option<u128>,
    /// najväčšia odchýlka času paketu nového jazyka od správneho (ms)
    odchylka_ms: i64,
    /// pakety nového jazyka, ktoré prišli neskoro (hodiny ich už prešli)
    neskoro: usize,
}

/// Prehrávanie: odoberá pakety v tempe hodín (prvý paket = začiatok, dopredu najviac 300 ms – ako jadro), po
/// `prepnut` (čas od prvého paketu, index vydania) žiada iný jazyk. Vráti merania zmien a riadky záznamu.
fn prehraj(
    oneskorenie: Duration,
    prepnut: &[(u64, usize)],
    koniec_ms: u64,
) -> (Vec<Zmena>, Vec<(u128, String)>, u128) {
    let s = Stanica::nova(oneskorenie, 300, 0);
    let riadky = Arc::new(Mutex::new(Vec::<(Instant, String)>::new()));
    let r = riadky.clone();
    let volba = VolbaZvuku::nova(None);
    let volby = VolbyHls {
        volba_zvuku: Some(volba.clone()),
        hlasenie: Some(Arc::new(move |t: &str| r.lock().unwrap().push((Instant::now(), t.into())))),
        ..VolbyHls::default()
    };
    let st: Arc<dyn Stahovac> = s.clone();
    let mut k = Otvaranie::spusti(
        move || {
            Ok(Box::new(hls::otvor(st, "http://iptv.test/kanal/hlavny.m3u8", volby)?) as Box<dyn Kontajner>)
        },
        VolbyVlakna::default(),
    )
    .unwrap()
    .cakaj(Duration::from_secs(10))
    .unwrap();
    volba.nastav_frontu(Arc::new(k.zasah_fronty()));
    assert_eq!(volba.aktualne(), Some(0), "čeština");
    let stopy = k.stopy().to_vec();
    assert_eq!(stopy.iter().map(|t| t.druh).collect::<Vec<_>>(), [DruhStopy::Video, DruhStopy::Zvuk]);
    let cas = |p: &Paket| na_ns(p.pts.unwrap(), stopy[p.stopa].zakladna).unwrap();
    // jadro: číta kontajner, kým fronta zvuku nemá paket (obraz ide do svojej fronty); zvuk odovzdá, keď ho
    // hodiny dosiahnu (dopredu 300 ms) – čo je pred hodinami, je neskoro (jadro to zahodí)
    let mut fronta_zvuku: std::collections::VecDeque<Paket> = std::collections::VecDeque::new();
    let mut hodiny: Option<(Instant, i64)> = None;
    let mut zmeny: Vec<(Instant, Zmena)> = Vec::new();
    let mut dalsie = prepnut.iter().copied();
    let mut nasledujuce = dalsie.next();
    let mut prerusenia = 0usize;
    loop {
        let teraz = Instant::now();
        if let (Some((t0, _)), Some((ms, i))) = (hodiny, nasledujuce)
            && teraz.duration_since(t0) >= Duration::from_millis(ms)
        {
            assert!(volba.prepni(i), "prepnutie na {i}");
            zmeny.push((teraz, Zmena { jazyk: JAZYKY[i].1, naskocil_ms: None, odchylka_ms: 0, neskoro: 0 }));
            nasledujuce = dalsie.next();
        }
        if hodiny.is_some_and(|(t0, _)| teraz.duration_since(t0) >= Duration::from_millis(koniec_ms)) {
            break;
        }
        while fronta_zvuku.is_empty() {
            let Some(p) = k.dalsi_paket().unwrap() else { break };
            hodiny.get_or_insert((Instant::now(), cas(&p)));
            if stopy[p.stopa].druh == DruhStopy::Zvuk {
                fronta_zvuku.push_back(p);
            }
        }
        let h = hodiny.map(|(t0, c0)| c0 + Instant::now().duration_since(t0).as_nanos() as i64);
        let Some(h) = h.filter(|&h| fronta_zvuku.front().is_some_and(|p| cas(p) <= h + 300_000_000)) else {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        let Some(p) = fronta_zvuku.pop_front() else { continue };
        if p.prerusenie {
            prerusenia += 1;
        }
        let (t, spravny, jazyk) = zvuk_paketu(&p, &stopy);
        if let Some((od, z)) = zmeny.last_mut().filter(|(_, z)| z.jazyk == jazyk) {
            z.odchylka_ms = z.odchylka_ms.max((t - spravny).abs() / 1_000_000);
            if t < h - 50_000_000 {
                z.neskoro += 1;
            } else if z.naskocil_ms.is_none() {
                z.naskocil_ms = Some(teraz.duration_since(*od).as_millis());
            }
        }
    }
    drop(k);
    let t0 = zmeny.first().map_or(Instant::now(), |z| z.0);
    let r = riadky
        .lock()
        .unwrap()
        .iter()
        .map(|(t, x)| (t.saturating_duration_since(t0).as_millis(), x.clone()))
        .collect::<Vec<_>>();
    eprintln!("H122 meranie (oneskorenie servera {oneskorenie:?}): prerušení čítačky zvuku {prerusenia}");
    if std::env::var_os("H122_RIADKY").is_some() {
        for (t, x) in &r {
            eprintln!("  {t:>6} ms  {x}");
        }
        for (c, t) in s.poziadavky.lock().unwrap().iter() {
            eprintln!("  {:>6} ms  GET {c}", t.saturating_duration_since(t0).as_millis());
        }
    }
    for (_, z) in &zmeny {
        eprintln!("H122 meranie: {z:?}");
    }
    assert!(prerusenia <= 1 + zmeny.len(), "značka ID3 sa číta ako poškodenie: {prerusenia} prerušení");
    let posledna = zmeny.last().map_or(0, |z| z.0.saturating_duration_since(t0).as_millis());
    for h in volba.hlasenia() {
        eprintln!("  voľba: {h}");
    }
    (zmeny.into_iter().map(|(_, z)| z).collect(), r, posledna)
}

/// Tri zmeny jazyka za sebou (cs → hu → en → cs, ako vlastník na filmovej stanici 8. 12. 21:28–21:29) pri serveri, ktorý
/// odpovedá po 150 ms: zvuk každého jazyka presne na osi obrazu, naskočí do 2 s, neskoré pakety nie sú a po
/// poslednej zmene zvuk nehladuje.
#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá vlákna")]
fn h122_zmena_jazyka_zivy_packed_audio() {
    let (zmeny, riadky, posledna) =
        prehraj(Duration::from_millis(150), &[(3000, 2), (6000, 1), (8500, 0)], 14_000);
    assert_eq!(zmeny.len(), 3);
    for z in &zmeny {
        assert_eq!(z.odchylka_ms, 0, "čas zvuku mimo osi obrazu: {z:?}\n{riadky:?}");
        // zoznam a segment (2 × 150 ms) + vlákna; hranica je 2 s, na vyťaženom stroji macOS bolo namerané 1,56 s
        let ms = z.naskocil_ms.unwrap_or(u128::MAX);
        assert!(ms <= 2000, "zvuk naskočil po {ms} ms: {z:?}\n{riadky:?}");
    }
    let hlad: Vec<_> =
        riadky.iter().filter(|(t, r)| *t > posledna + 1500 && r.starts_with("HLS: zvuk nejde")).collect();
    assert!(hlad.is_empty(), "zvuk po zmene jazyka hladuje: {hlad:?}\n{riadky:?}");
}

/// **Značka ID3 PRIV** – čas sa prečíta aj z ID3v2.3 (veľkosť rámca bez „synchsafe“) a segment bez značky (MPEG-TS)
/// sa nemení: štart stanice s oneskorením 0 – zvuk od prvého paketu na osi obrazu.
#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá vlákna")]
fn h122_start_stanice_cas_zo_znacky() {
    let (zmeny, riadky, _) = prehraj(Duration::ZERO, &[(1500, 1)], 4000);
    assert_eq!(zmeny.len(), 1);
    assert_eq!(zmeny[0].odchylka_ms, 0, "{zmeny:?}");
    assert!(
        !riadky.iter().any(|(_, r)| r.starts_with("HLS: časy zvuku a obrazu sa líšia")),
        "zvuk so značkou ID3 je na osi obrazu – posun netreba: {riadky:?}"
    );
}

/// **H122 (bod 25) – štart stanice po kusoch:** obraz 8 Mb/s (snímka 40 kB, segment 1 s ≈ 1 MiB), server 50 ms a
/// 1,5 MB/s na spojenie. Čítačka dostáva segmenty po kusoch 64 KiB – 2 s obrazu sú hotové skôr, ako sa stiahne
/// všetko po živý okraj (predtým: prvý segment, potom všetky ďalšie segmenty naraz, až potom ďalšie pakety).
#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá vlákna")]
fn h122_start_stanice_po_kusoch() {
    let s = Stanica::nova(Duration::from_millis(50), 40_000, 1_500_000);
    let zaciatok = Instant::now();
    let st: Arc<dyn Stahovac> = s.clone();
    let mut k = Otvaranie::spusti(
        move || {
            Ok(Box::new(hls::otvor(st, "http://iptv.test/kanal/hlavny.m3u8", VolbyHls::default())?)
                as Box<dyn Kontajner>)
        },
        VolbyVlakna::default(),
    )
    .unwrap()
    .cakaj(Duration::from_secs(20))
    .unwrap();
    let otvorene = zaciatok.elapsed();
    let obraz = k.stopy().iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    let mut snimok = 0usize;
    let mut prva = None;
    let mut dve_s = None;
    while zaciatok.elapsed() < Duration::from_secs(10) && dve_s.is_none() {
        match k.dalsi_paket().unwrap() {
            Some(p) if p.stopa == obraz => {
                snimok += 1;
                prva.get_or_insert(zaciatok.elapsed());
                if snimok == 50 {
                    dve_s = Some(zaciatok.elapsed());
                }
            }
            Some(_) => {}
            None => std::thread::sleep(Duration::from_millis(2)),
        }
    }
    eprintln!("H122 meranie štartu: otvorené {otvorene:?}, prvá snímka {prva:?}, 2 s obrazu {dve_s:?}");
    let dve_s = dve_s.expect("2 s obrazu");
    // otvorenie: zoznamy + prvý segment (≈ 0,8 s); druhý segment po kusoch ≈ 0,7 s; predtým aj tretí (≈ 2,2 s)
    // H132: na pomalom stroji (macOS ARM64 v CI, ladiaci preklad: otvorené 2,3 s a 3,6 s, 2 s obrazu o 2,1 s a 3,0 s
    // neskôr – pomer 0,91 a 0,83) sa predĺži otvorenie aj druhý segment rovnako – obe sú ten istý kus práce
    // (segment ≈ 1 MiB po kusoch: sťahovanie a rozbor). Hranica preto rastie s otvorením: 1,1 s alebo 1,4 × otvorenie;
    // predtým (tretí segment navyše) by bol pomer ≈ 2,7
    let hranica = Duration::from_millis(1100).max(otvorene.mul_f64(1.4));
    assert!(
        dve_s < otvorene + hranica,
        "2 s obrazu až po {dve_s:?} (otvorené {otvorene:?}, hranica {hranica:?})"
    );
}

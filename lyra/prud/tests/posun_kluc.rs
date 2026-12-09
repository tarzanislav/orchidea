//! **H148 – posun HLS od kľúčovej snímky pred cieľom** (bod 9 skúšky 8. 12.: „po posune niekedy čierna
//! obrazovka“). fMP4 (ISO/IEC 14496-12) z malého zapisovača MP4 balíka `orchidea-media`: 40 fragmentov po 5 vzoriek
//! (0,2 s), segment HLS = 5 fragmentov = 1 s. Kľúčová (sync) vzorka – príznak `sample_is_non_sync_sample` 0 v `trun`
//! (`first_sample_flags`, §8.8.3.1) – len **v strede každého párneho segmentu** (0,4 s, 2,4 s, 4,4 s, 6,4 s):
//! segmenty nezačínajú kľúčom (zoznam bez `EXT-X-INDEPENDENT-SEGMENTS`). Posun musí začať pri kľúči pred cieľom
//! (snímky po cieľ dekodér dekóduje a nezobrazí – prvá zobrazená snímka je cieľ), nie čakať na kľúč za cieľom
//! (až 2 s).

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lyra_prud::{KontajnerHls, Stahovac, VolbyHls, hls};
use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::Paket;
use orchidea_media::cas::na_ns;
use orchidea_media::kontajner::{Kontajner, Posun};

#[path = "../../../media/tests/spolocne/mp4.rs"]
mod mp4;

const ZAKLAD: &str = "https://s3.test/hls/148/";
const SEGMENTOV: usize = 8;
const SEK: i64 = 1_000_000_000;

/// fMP4 rozdelené na init a segmenty po 1 s; `kluc(f)` = prvá vzorka fragmentu `f` je kľúčová (ostatné nikdy).
fn fmp4(kluc: impl Fn(usize) -> bool) -> (Vec<u8>, Vec<Vec<u8>>) {
    let mut d = mp4::fragmentovany_s(40, 300);
    // first_sample_flags každého `trun` (za veľkosťou, typom, verziou a príznakmi, počtom vzoriek, data_offset)
    let mut f = 0;
    let mut i = 0;
    while let Some(k) = d[i..].windows(4).position(|w| w == b"trun") {
        let pole = i + k + 16;
        let priznaky: u32 = if kluc(f) { 0 } else { 0x0001_0000 };
        d[pole..pole + 4].copy_from_slice(&priznaky.to_be_bytes());
        f += 1;
        i = pole;
    }
    assert_eq!(f, 40);
    let mut krabice = Vec::new();
    let mut i = 0;
    while i + 8 <= d.len() {
        let n = u32::from_be_bytes(d[i..i + 4].try_into().unwrap()) as usize;
        krabice.push(i..i + n);
        i += n;
    }
    let init = d[..krabice[1].end].to_vec();
    let fragmenty: Vec<&[u8]> = krabice[2..].chunks(2).map(|p| &d[p[0].start..p[1].end]).collect();
    (init, fragmenty.chunks(5).map(|f| f.concat()).collect())
}

struct Server {
    subory: HashMap<String, Vec<u8>>,
    poziadavky: Mutex<Vec<String>>,
}

impl Stahovac for Server {
    fn stiahni(&self, adresa: &str, rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        self.poziadavky.lock().unwrap().push(adresa.to_string());
        let d = self.subory.get(adresa).cloned();
        let d = d.ok_or_else(|| Chyba::VstupVystup("sieť: server odpovedal 404".into()))?;
        let d = match rozsah {
            Some((n, od)) => d[od as usize..(od + n) as usize].to_vec(),
            None => d,
        };
        Ok(Box::new(Cursor::new(d)))
    }
}

impl Server {
    fn pocet(&self, co: &str) -> usize {
        self.poziadavky.lock().unwrap().iter().filter(|p| p.contains(co)).count()
    }
}

fn server(kluc: impl Fn(usize) -> bool) -> Arc<Server> {
    let (init, segmenty) = fmp4(kluc);
    let mut zoznam =
        String::from("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:1\n#EXT-X-PLAYLIST-TYPE:VOD\n");
    zoznam.push_str("#EXT-X-MAP:URI=\"init.mp4\"\n");
    for k in 0..SEGMENTOV {
        zoznam.push_str(&format!("#EXTINF:1.000,\nseg_{k:05}.m4s\n"));
    }
    zoznam.push_str("#EXT-X-ENDLIST\n");
    let mut m = HashMap::from([
        (format!("{ZAKLAD}index.m3u8"), zoznam.into_bytes()),
        (format!("{ZAKLAD}init.mp4"), init),
    ]);
    for (k, s) in segmenty.into_iter().enumerate() {
        m.insert(format!("{ZAKLAD}seg_{k:05}.m4s"), s);
    }
    Arc::new(Server { subory: m, poziadavky: Mutex::new(Vec::new()) })
}

fn vsetky(k: &mut dyn Kontajner) -> Vec<Paket> {
    let mut v = Vec::new();
    let zaciatok = Instant::now();
    loop {
        match k.dalsi_paket().unwrap() {
            Some(p) => v.push(p),
            None if k.caka_na_udaje() => {
                assert!(zaciatok.elapsed() < Duration::from_secs(60), "zaseklo sa");
                std::thread::sleep(Duration::from_millis(2));
            }
            None => return v,
        }
    }
}

fn otvor(s: &Arc<Server>) -> KontajnerHls {
    hls::otvor(s.clone(), &format!("{ZAKLAD}index.m3u8"), VolbyHls::default()).unwrap()
}

/// Čas paketu v ns (os prúdu – `tfdt`).
fn cas(k: &KontajnerHls, p: &Paket) -> i64 {
    na_ns(p.pts.unwrap(), k.stopy()[p.stopa].zakladna).unwrap()
}

#[test]
fn h148_posun_od_kluca_pred_cielom_aj_ked_segment_nezacina_klucom() {
    // kľúč v 3. fragmente každého párneho segmentu: 0,4 s, 2,4 s, 4,4 s, 6,4 s
    let s = server(|f| f % 10 == 2);
    let mut k = otvor(&s);
    // (cieľ, očakávaný začiatok čítania, prvý kľúč)
    for (ciel, od, kluc) in [
        (3 * SEK, 2 * SEK, 2_400_000_000),
        (2_600_000_000, 2 * SEK, 2_400_000_000),
        // kľúč segmentu 2 je až za cieľom, segment 1 kľúč nemá → segment 0
        (2_200_000_000, 0, 400_000_000),
        (7_900_000_000, 6 * SEK, 6_400_000_000),
        (5 * SEK, 4 * SEK, 4_400_000_000),
    ] {
        let t = k.posun(ciel, Posun::Presny).unwrap();
        assert_eq!(t, od, "posun na {ciel}: od začiatku segmentu s kľúčom pred cieľom");
        let v = vsetky(&mut k);
        assert_eq!(cas(&k, &v[0]), od, "posun na {ciel}: prvý paket = začiatok segmentu (nie stred)");
        assert!(v[0].prerusenie);
        let prvy_kluc = v.iter().find(|p| p.klucovy).map(|p| cas(&k, p)).unwrap();
        assert_eq!(prvy_kluc, kluc, "posun na {ciel}");
        // prvá zobrazená snímka = cieľ (presný posun dekóduje od kľúča): kľúč nie je za cieľom
        assert!(prvy_kluc <= ciel, "posun na {ciel}: kľúč {prvy_kluc} za cieľom");
        // a všetky pakety od začiatku čítania do konca, nič nechýba
        assert_eq!(v.len() as i64, (8 * SEK - od) / 40_000_000, "posun na {ciel}");
    }
}

#[test]
fn h148_segmenty_s_klucom_na_zaciatku_bez_stahovania_navyse() {
    // bežný prípad (S3, kopírovaný obraz): každý segment začína kľúčom – posun stiahne len segment s cieľom
    let s = server(|f| f.is_multiple_of(5));
    let mut k = otvor(&s);
    let pred = s.pocet(".m4s");
    let t = k.posun(5_300_000_000, Posun::Presny).unwrap();
    assert_eq!(t, 5 * SEK);
    let v = vsetky(&mut k);
    assert!(v[0].klucovy && v[0].prerusenie);
    assert_eq!(cas(&k, &v[0]), 5 * SEK);
    assert_eq!(v.len(), 75);
    // segmenty 5, 6, 7 – každý raz (prvý paket z hľadania kľúča sa nestratil ani nestiahol znova)
    assert_eq!(s.pocet(".m4s") - pred, 3);
}

/// **H152 (nález H150 D1):** segmenty bez rozpoznaného kľúča (napr. MPEG-TS s H.264 s obrazmi I bez IDR a bez SEI –
/// `ts.rs` `klucova_jednotka` = false) – posun stiahne najviac 3 segmenty (s cieľom, jeden pred ním, znova s
/// cieľom), nie 10 ako po H148; po dvoch takých posunoch sa v prúde už nehľadá (1 segment). Pakety od cieľového
/// segmentu nechýbajú.
#[test]
fn h152_posun_bez_kluca_najviac_tri_segmenty() {
    let s = server(|_| false);
    let mut k = otvor(&s);
    for (n, (ciel, najviac)) in
        [(7_500_000_000i64, 3usize), (5_500_000_000, 3), (3_500_000_000, 1), (6_200_000_000, 1)]
            .into_iter()
            .enumerate()
    {
        let pred = s.pocet(".m4s");
        let t = k.posun(ciel, Posun::Presny).unwrap();
        let pri_posune = s.pocet(".m4s") - pred;
        assert_eq!(t, ciel / SEK * SEK, "posun {n}: od segmentu s cieľom");
        assert!(
            pri_posune <= najviac,
            "posun {n} na {ciel}: stiahnutých segmentov {pri_posune} (najviac {najviac})"
        );
        let v = vsetky(&mut k);
        assert_eq!(cas(&k, &v[0]), t, "posun {n}");
        assert!(v[0].prerusenie, "posun {n}");
        assert_eq!(v.len() as i64, (8 * SEK - t) / 40_000_000, "posun {n}");
    }
}

/// **H152 (nález H150 D1):** koniec segmentu bez kľúča zistí čítačka – pri hľadaní sa ďalší segment nesťahuje
/// (po H148 sa kvôli prvému paketu stiahol aj segment za ním).
#[test]
fn h152_koniec_segmentu_z_citacky_bez_stahovania_dalsieho() {
    // kľúč len na začiatku segmentu 4 (4,0 s); cieľ 5,5 s v segmente 5 bez kľúča
    let s = server(|f| f == 20);
    let mut k = otvor(&s);
    let pred = s.pocet(".m4s");
    let t = k.posun(5_500_000_000, Posun::Presny).unwrap();
    assert_eq!(t, 4 * SEK);
    assert_eq!(s.pocet(".m4s") - pred, 2, "segment 5 (bez kľúča – koniec z čítačky, segment 6 nie) a 4");
    let v = vsetky(&mut k);
    assert_eq!((cas(&k, &v[0]), v.len()), (4 * SEK, 100));
    assert!(v[0].klucovy && v[0].prerusenie);
}

/// Nález H150 K1 (oprava cbbf167, skúška H150): segment pred cieľom nejde (404 – starý segment živého okna), segment
/// s cieľom ide, ale kľúč nemá – posun pokračuje od segmentu s cieľom, nie chyba (prehrávač by film ukončil).
#[test]
fn h150_segment_pred_cielom_404() {
    let mut s = Arc::try_unwrap(server(|f| f == 30)).ok().unwrap();
    s.subory.remove(&format!("{ZAKLAD}seg_00006.m4s"));
    let s = Arc::new(s);
    let mut k = otvor(&s);
    let r = k.posun(7_500_000_000, Posun::Presny);
    assert!(r.is_ok(), "posun zlyhal – prehrávač by film ukončil");
    assert_eq!(r.unwrap(), 7 * SEK);
    let v = vsetky(&mut k);
    assert_eq!((v.len(), cas(&k, &v[0]), v[0].prerusenie), (25, 7 * SEK, true));
}

/// **H158 (nález H157 d2):** prúd s dlhou GOP (kľúč len v 0 s a 4,4 s, segmenty 1 s) – dva posuny, ktoré v okne
/// hľadania (2 segmenty) kľúč nenašli, hľadanie vypnú; kľúčový paket pri prehrávaní ho zapne znova. Tretí posun
/// na 5,5 s potom začne pri kľúči 4,4 s (segment 4), nie od 5 s bez kľúča (brána by čakala do poistky).
#[test]
fn h158_kluc_pri_prehravani_obnovi_hladanie() {
    let s = server(|f| f == 0 || f == 22);
    let mut k = otvor(&s);
    for (ciel, od) in [(3_500_000_000i64, 3 * SEK), (2_500_000_000, 2 * SEK)] {
        assert_eq!(k.posun(ciel, Posun::Presny).unwrap(), od, "posun na {ciel}: bez kľúča v okne");
        // chvíľu sa hrá – kľúč ešte neprišiel
        for _ in 0..5 {
            let p = k.dalsi_paket().unwrap().unwrap();
            assert!(!p.klucovy);
        }
    }
    // hrá sa ďalej cez kľúč 4,4 s
    let v = vsetky(&mut k);
    assert!(v.iter().any(|p| p.klucovy && cas(&k, p) == 4_400_000_000));
    let t = k.posun(5_500_000_000, Posun::Presny).unwrap();
    assert_eq!(t, 4 * SEK, "hľadanie znova zapnuté – od segmentu s kľúčom 4,4 s (pred H158 od 5 s)");
    let v = vsetky(&mut k);
    assert_eq!(v.iter().find(|p| p.klucovy).map(|p| cas(&k, p)), Some(4_400_000_000));
}

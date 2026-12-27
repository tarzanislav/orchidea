//! H80 – **prepnutie jazyka zvuku na živej stanici za behu**: HLS s tromi zvukovými vydaniami
//! (`EXT-X-MEDIA:TYPE=AUDIO` s `URI`, RFC 8216 §4.3.4.1) a MPEG-TS s dvoma zvukovými PID (deskriptor jazyka
//! ISO 639, ISO/IEC 13818-1 §2.6.18). Overuje sa: zoznam vydaní pre prehrávač, prepnutie za behu, obraz bez
//! medzery, časy zvuku nadväzujú (bez medzery a bez prekrytia), zvuk po prepnutí je nový jazyk a zapamätaný jazyk
//! stanice pri otvorení. Skúšobný server v pamäti (žiadna sieť).

use std::collections::HashMap;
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

const ZAKLAD: &str = "http://iptv.test/kanal/";
const SEGMENTOV: u64 = 6;
/// rámcov ADTS (1024 vzoriek pri 48 kHz) v `SEGMENTOV` sekundách
const RAMCOV: u64 = (SEGMENTOV * 48_000).div_ceil(1024);
const ZACIATOK: u64 = 900_000; // 10 s
/// rámec ADTS v tikoch 90 kHz
const RAMEC: i64 = 1920;
/// jazyky vydaní a ich výplň v rámcoch ADTS
const JAZYKY: [(&str, u8); 3] = [("en", 0xE7), ("cs", 0xC5), ("de", 0xDE)];

fn segment_obrazu(k: u64) -> Vec<u8> {
    let mut z = ts::Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    z.pmt(0x1000, 1, &[], &[(0x1B, 0x100, vec![])]);
    for s in 0..25 {
        let t = ZACIATOK + (k * 25 + s) * 3600;
        z.pes(0x100, 0xE0, Some(t), Some(t), s == 0, &ts::h264(s == 0, 300, s as u8), false);
    }
    z.data
}

/// Rámce ADTS sekundy `k` (každý vo vlastnom PES).
fn ramce(k: u64) -> std::ops::Range<u64> {
    (k * 48_000).div_ceil(1024)..((k + 1) * 48_000).div_ceil(1024).min(RAMCOV)
}

fn segment_zvuku(k: u64, v: u8) -> Vec<u8> {
    let mut z = ts::Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    z.pmt(0x1000, 1, &[], &[(0x0F, 0x100, vec![])]);
    for f in ramce(k) {
        z.pes(0x100, 0xC0, Some(ZACIATOK + f * RAMEC as u64), None, true, &ts::adts(200, v), true);
    }
    z.data
}

fn medialny(predpona: &str, koniec: bool) -> String {
    let mut t = String::from("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:0\n");
    for k in 0..SEGMENTOV {
        t += &format!("#EXTINF:1.000,\n{predpona}{k}.ts\n");
    }
    if koniec {
        t += "#EXT-X-ENDLIST\n";
    }
    t
}

fn hlavny() -> String {
    let mut t = String::from("#EXTM3U\n");
    for (j, _) in JAZYKY {
        t += &format!(
            "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aac\",LANGUAGE=\"{j}\",NAME=\"Zvuk {j}\",DEFAULT={},\
             AUTOSELECT=YES,CHANNELS=\"2\",URI=\"{j}/zvuk.m3u8\"\n",
            if j == "en" { "YES" } else { "NO" }
        );
    }
    t + "#EXT-X-STREAM-INF:BANDWIDTH=2560000,CODECS=\"avc1.640028,mp4a.40.2\",AUDIO=\"aac\"\nobraz/index.m3u8\n"
}

struct Server {
    subory: HashMap<String, Vec<u8>>,
    poziadavky: Mutex<Vec<String>>,
}

impl Stahovac for Server {
    fn stiahni(&self, adresa: &str, _rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        self.poziadavky.lock().unwrap().push(adresa.to_string());
        let d = self.subory.get(adresa).cloned();
        let d = d.ok_or_else(|| Chyba::VstupVystup("sieť: server odpovedal 404".into()))?;
        Ok(Box::new(Cursor::new(d)))
    }
}

fn server(koniec: bool) -> Arc<Server> {
    let mut m = HashMap::from([
        (format!("{ZAKLAD}hlavny.m3u8"), hlavny().into_bytes()),
        (format!("{ZAKLAD}obraz/index.m3u8"), medialny("o", koniec).into_bytes()),
    ]);
    for (j, v) in JAZYKY {
        m.insert(format!("{ZAKLAD}{j}/zvuk.m3u8"), medialny("z", koniec).into_bytes());
        for k in 0..SEGMENTOV {
            m.insert(format!("{ZAKLAD}{j}/z{k}.ts"), segment_zvuku(k, v));
        }
    }
    for k in 0..SEGMENTOV {
        m.insert(format!("{ZAKLAD}obraz/o{k}.ts"), segment_obrazu(k));
    }
    Arc::new(Server { subory: m, poziadavky: Mutex::new(Vec::new()) })
}

/// Pakety, kým nie je `n` paketov obrazu (alebo koniec).
fn citaj(k: &mut dyn Kontajner, obraz: usize, n: usize, v: &mut Vec<Paket>) {
    let zaciatok = Instant::now();
    while v.iter().filter(|p| p.stopa == obraz).count() < n {
        match k.dalsi_paket().unwrap() {
            Some(p) => v.push(p),
            None if k.caka_na_udaje() => {
                assert!(zaciatok.elapsed() < Duration::from_secs(30), "zaseklo sa");
                std::thread::sleep(Duration::from_millis(1));
            }
            None => break,
        }
    }
}

/// Spoločné kontroly po prepnutí: celý obraz bez medzery, zvuk nadväzuje rámec za rámcom, pred prepnutím
/// `pred`, po ňom `po` (výplň jazyka), pakety v poradí času (`poradie` – spojenie podľa času; čítačka TS odovzdá
/// snímku obrazu až so začiatkom ďalšej, teda za zvukom).
fn over(stopy: &[Stopa], p: &[Paket], prepnute_po: usize, pred: u8, po: u8, poradie: bool) {
    let obraz = stopy.iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    let zvuk = stopy.iter().position(|t| t.druh == DruhStopy::Zvuk).unwrap();
    let obrazu: Vec<i64> = p.iter().filter(|x| x.stopa == obraz).map(|x| x.pts.unwrap()).collect();
    assert_eq!(obrazu.len() as u64, 25 * SEGMENTOV, "všetok obraz");
    assert!(obrazu.windows(2).all(|w| w[1] - w[0] == 3600), "obraz bez medzery");
    let zvuku: Vec<&Paket> = p.iter().filter(|x| x.stopa == zvuk).collect();
    let casy: Vec<i64> = zvuku.iter().map(|x| x.pts.unwrap()).collect();
    for w in casy.windows(2) {
        assert_eq!(w[1] - w[0], RAMEC, "zvuk nadväzuje bez medzery a prekrytia: {} → {}", w[0], w[1]);
    }
    assert_eq!(casy[0], ZACIATOK as i64, "zvuk od začiatku");
    assert_eq!(zvuku.len() as u64, RAMCOV, "všetok zvuk – každý rámec raz");
    // jazyk: do prepnutia `pred`, potom `po` (jedna zmena)
    let jazyky: Vec<u8> = zvuku.iter().map(|x| x.data[199]).collect();
    let zmena = jazyky.iter().position(|&v| v != pred).expect("zvuk sa prepol");
    assert!(jazyky[zmena..].iter().all(|&v| v == po), "po prepnutí len nový jazyk");
    assert!(zmena >= prepnute_po, "pred prepnutím starý jazyk");
    let t: Vec<i64> = p.iter().map(|x| na_ns(x.pts.unwrap(), stopy[x.stopa].zakladna).unwrap()).collect();
    assert!(!poradie || t.windows(2).all(|w| w[0] <= w[1]), "pakety podľa času");
}

#[test]
fn tri_vydania_prepnutie_za_behu_bez_medzery() {
    let s = server(true);
    let volba = VolbaZvuku::nova(None);
    let volby = VolbyHls { volba_zvuku: Some(volba.clone()), ..VolbyHls::default() };
    let mut k = hls::otvor(s.clone(), &format!("{ZAKLAD}hlavny.m3u8"), volby).unwrap();
    let stopy = k.stopy().to_vec();
    let obraz = stopy.iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    // zoznam pre prehrávač: tri jazyky, vybratá čeština (cs → sk → en, nie predvolená angličtina)
    let v = volba.vydania();
    let jazyky: Vec<_> = v.iter().map(|x| x.jazyk.clone().unwrap()).collect();
    assert_eq!(jazyky, ["en", "cs", "de"]);
    assert_eq!(v[2].meno.as_deref(), Some("Zvuk de"));
    assert_eq!(v[2].kanalov, Some(2));
    assert!(v[0].predvolene);
    assert_eq!(volba.aktualne(), Some(1));
    let mut p = Vec::new();
    citaj(&mut k, obraz, 60, &mut p);
    let prepnute_po = p.iter().filter(|x| x.stopa != obraz).count();
    // ▶ – ďalší jazyk: nemčina
    assert_eq!(volba.dalsie(1), Some(2));
    citaj(&mut k, obraz, usize::MAX, &mut p);
    over(&stopy, &p, prepnute_po, 0xC5, 0xDE, true);
    assert_eq!(volba.aktualne(), Some(2));
    let h = volba.hlasenia();
    assert!(h.len() == 1 && h[0].starts_with("HLS: zvuk prepnutý na de (3/3), segment 2,"), "{h:?}");
    // nový zoznam od segmentu s polohou prehrávania (2,4 s → segment 2), nie od začiatku
    let poz = s.poziadavky.lock().unwrap();
    assert!(!poz.iter().any(|a| a.ends_with("de/z0.ts") || a.ends_with("de/z1.ts")), "{poz:?}");
    assert!(poz.iter().any(|a| a.ends_with("de/z2.ts")));
    // angličtina sa nikdy nesťahovala
    assert!(!poz.iter().any(|a| a.contains("/en/")));
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá vlákna")]
fn prepnutie_vo_vlakne_zahodi_stary_zvuk_z_fronty() {
    let s = server(true);
    let volba = VolbaZvuku::nova(None);
    let volby = VolbyHls { volba_zvuku: Some(volba.clone()), ..VolbyHls::default() };
    let a = format!("{ZAKLAD}hlavny.m3u8");
    let st: Arc<dyn Stahovac> = s.clone();
    // malá fronta: vlákno číta dopredu ~1 s, prepnutie musí zahodiť pakety starého zvuku, ktoré už v nej sú
    let vlakno = VolbyVlakna { najviac_bajtov: 24_000, ..VolbyVlakna::default() };
    let mut k =
        Otvaranie::spusti(move || Ok(Box::new(hls::otvor(st, &a, volby)?) as Box<dyn Kontajner>), vlakno)
            .unwrap()
            .cakaj(Duration::from_secs(10))
            .unwrap();
    volba.nastav_frontu(Arc::new(k.zasah_fronty()));
    let stopy = k.stopy().to_vec();
    let obraz = stopy.iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    let mut p = Vec::new();
    citaj(&mut k, obraz, 50, &mut p);
    let prepnute_po = p.iter().filter(|x| x.stopa != obraz).count();
    // fronta má zvuk dopredu – po prepnutí ho už jadro nedostane. H88: vlákno frontu dopĺňa samo – čaká sa, kým
    // v nej niečo je (čítanie práve mohlo frontu vyprázdniť; Linux 1 z 20 behov: prázdna)
    let zaciatok = Instant::now();
    while k.stav_fronty().paketov == 0 {
        assert!(zaciatok.elapsed() < Duration::from_secs(10), "vlákno frontu nedoplnilo");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(volba.prepni(0), "angličtina");
    // H478 (CI raz zlyhala na „pakety podľa času“): skúška čítala frontu bez pauzy súbežne s prepínaním – keď
    // plánovač vlákno „lyra-prud“ hneď po zahodení starého zvuku (`vymen_stopy`) na chvíľu zastavil, čítanie
    // vybralo obraz fronty skôr, ako doň vlákno vložilo nový zvuk, a ten prišiel za ním (čas späť). Prehrávač na
    // krabičke vyberá frontu tempom prehrávania (fronta má sekundy dopredu), takže nový zvuk je vložený dávno
    // predtým. Skúška preto počká, kým je prepnutie hotové a nový zvuk dobehol koniec fronty (fronta znova nasýtená
    // – kým zvuk dobieha, nasýtená nie je, H456), a až potom číta ďalej – výsledok nezávisí od plánovača.
    let zasah = k.zasah_fronty();
    let zaciatok = Instant::now();
    while volba.aktualne() != Some(0) || !lyra_prud::FrontaZvuku::ma_zasobu(&zasah, i64::MAX) {
        assert!(zaciatok.elapsed() < Duration::from_secs(10), "prepnutie nedobehlo");
        std::thread::sleep(Duration::from_millis(1));
    }
    citaj(&mut k, obraz, usize::MAX, &mut p);
    // každý rámec raz: český do polohy prehrávania, potom anglický – starý zvuk z fronty sa zahodil, nový sa
    // vložil podľa času medzi obraz vo fronte
    over(&stopy, &p, prepnute_po, 0xC5, 0xE7, true);
    assert_eq!(volba.aktualne(), Some(0));
}

#[test]
fn zapamatany_jazyk_pri_otvoreni() {
    let s = server(false);
    let volba = VolbaZvuku::nova(Some("deu"));
    let volby = VolbyHls { volba_zvuku: Some(volba.clone()), ..VolbyHls::default() };
    let mut k = hls::otvor(s, &format!("{ZAKLAD}hlavny.m3u8"), volby).unwrap();
    assert_eq!(volba.aktualne(), Some(2), "zapamätaná nemčina pred češtinou");
    let zvuk = k.stopy().iter().position(|t| t.druh == DruhStopy::Zvuk).unwrap();
    let mut p = Vec::new();
    citaj(&mut k, 0, 30, &mut p);
    assert!(p.iter().filter(|x| x.stopa == zvuk).all(|x| x.data[199] == 0xDE));
    // bez zapamätaného: cs → sk → en
    assert_eq!(lyra_prud::poradie_jazyka(&volba.vydania(), None), Some(1));
    assert_eq!(lyra_prud::poradie_jazyka(&volba.vydania(), Some("en-GB")), Some(0));
}

/// MPEG-TS so zvukom v dvoch PID (čeština 0x101, angličtina 0x102 – deskriptor jazyka ISO 639).
fn ts_dva_jazyky() -> Vec<u8> {
    let jazyk = |j: &[u8; 3]| vec![0x0A, 4, j[0], j[1], j[2], 0];
    let mut z = ts::Zapisovac::novy(188);
    z.pat(&[(1, 0x1000)]);
    z.pmt(
        0x1000,
        1,
        &[],
        &[(0x1B, 0x100, vec![]), (0x0F, 0x101, jazyk(b"ces")), (0x0F, 0x102, jazyk(b"eng"))],
    );
    for k in 0..SEGMENTOV {
        for s in 0..25u64 {
            let t = ZACIATOK + (k * 25 + s) * 3600;
            z.pes(0x100, 0xE0, Some(t), Some(t), s == 0, &ts::h264(s == 0, 300, s as u8), false);
            // zvuk k snímke: rámce, ktoré začínajú do konca snímky
            for f in ramce(k) {
                let tf = ZACIATOK + f * RAMEC as u64;
                if tf >= t && tf < t + 3600 {
                    z.pes(0x101, 0xC0, Some(tf), None, true, &ts::adts(200, 0xC5), true);
                    z.pes(0x102, 0xC1, Some(tf), None, true, &ts::adts(200, 0xE7), true);
                }
            }
        }
    }
    z.data
}

#[test]
fn ts_dva_pid_prepnutie_z_rezervy() {
    let zdroj = orchidea_media::zivy::ZivyZdroj::novy(16 << 20);
    zdroj.pridaj(&ts_dva_jazyky());
    zdroj.ukonci();
    let k = orchidea_media::kontajner::otvor_zivy(zdroj, orchidea_media::Limity::default()).unwrap();
    assert_eq!(k.stopy().iter().filter(|t| t.druh == DruhStopy::Zvuk).count(), 2);
    let volba = VolbaZvuku::nova(None);
    let mut k = lyra_prud::volba_zvuku::obal(k, &volba);
    let stopy = k.stopy().to_vec();
    assert_eq!(stopy.len(), 2, "jadro vidí jednu zvukovú stopu");
    let jazyky: Vec<_> = volba.vydania().iter().map(|x| x.jazyk.clone().unwrap()).collect();
    assert_eq!(jazyky, ["cs", "en"]);
    assert_eq!(volba.aktualne(), Some(0));
    let obraz = stopy.iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    let mut p = Vec::new();
    citaj(&mut *k, obraz, 70, &mut p);
    let prepnute_po = p.iter().filter(|x| x.stopa != obraz).count();
    assert_eq!(volba.dalsie(-1), Some(1));
    citaj(&mut *k, obraz, usize::MAX, &mut p);
    // čítačka TS odovzdá poslednú snímku až s koncom prúdu – obraz celý
    over(&stopy, &p, prepnute_po, 0xC5, 0xE7, false);
    assert_eq!(volba.aktualne(), Some(1));
    assert!(volba.hlasenia()[0].starts_with("TS: zvuk prepnutý na en (2/2)"));
}

#[test]
fn uloha_nesie_jazyk_zvuku() {
    let mut u = lyra_prud::UlohaPrudu::nova("http://iptv.test/kanal/hlavny.m3u8", Vec::new());
    u.jazyk_zvuku = Some("ces".into());
    let mut w = Vec::new();
    u.zapis(&mut w).unwrap();
    let t = String::from_utf8(w).unwrap();
    assert!(t.contains("PRUD_JAZYK_ZVUKU jazyk=cs\n"));
    let n = lyra_prud::UlohaPrudu::citaj(&mut t.as_bytes()).unwrap();
    assert_eq!(n.jazyk_zvuku.as_deref(), Some("cs"));
    assert_eq!(n, lyra_prud::UlohaPrudu { jazyk_zvuku: Some("cs".into()), ..u });
}

#[test]
fn riadky_hostitel_prehravac() {
    use lyra_prud::volba_zvuku::{riadok_volby, riadok_ziadosti, volba_z_riadku, ziadost_z_riadku};
    assert_eq!(riadok_ziadosti(1), "PRUD_ZVUK dalsi");
    assert_eq!(riadok_ziadosti(-1), "PRUD_ZVUK predosly");
    assert_eq!(ziadost_z_riadku(&riadok_ziadosti(1)), Some(1));
    assert_eq!(ziadost_z_riadku(&riadok_ziadosti(-1)), Some(-1));
    assert_eq!(ziadost_z_riadku("PRUD_ZVUK_VOLBA jazyk=cs"), None);
    assert_eq!(ziadost_z_riadku("PRUD_ZVUK nic"), None);
    assert_eq!(riadok_volby("ces"), "PRUD_ZVUK_VOLBA jazyk=cs");
    assert_eq!(volba_z_riadku("PRUD_ZVUK_VOLBA jazyk=en"), Some("en".into()));
    assert_eq!(volba_z_riadku("PRUD_ZVUK_VOLBA jazyk=;/"), None, "len písmená");
    assert_eq!(volba_z_riadku("PRUD_ZVUK dalsi"), None);
}

/// Živý zoznam (bez `EXT-X-ENDLIST`, IPTV) vo vlákne: čítačka stojí na živom okraji (vlákno sa pýta každých
/// 20 ms) – prepnutie prebehne aj tak, zvuk nadviaže rámec za rámcom a obraz nečaká.
#[test]
#[cfg_attr(target_os = "wasi", ignore = "WASI nemá vlákna")]
fn zivy_zoznam_vo_vlakne_prepnutie() {
    let s = server(false);
    let volba = VolbaZvuku::nova(None);
    let volby = VolbyHls { volba_zvuku: Some(volba.clone()), ..VolbyHls::default() };
    let a = format!("{ZAKLAD}hlavny.m3u8");
    let st: Arc<dyn Stahovac> = s.clone();
    let mut k = Otvaranie::spusti(
        move || Ok(Box::new(hls::otvor(st, &a, volby)?) as Box<dyn Kontajner>),
        VolbyVlakna::default(),
    )
    .unwrap()
    .cakaj(Duration::from_secs(10))
    .unwrap();
    volba.nastav_frontu(Arc::new(k.zasah_fronty()));
    let stopy = k.stopy().to_vec();
    let obraz = stopy.iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    let zvuk = stopy.iter().position(|t| t.druh == DruhStopy::Zvuk).unwrap();
    let mut p = Vec::new();
    citaj(&mut k, obraz, 30, &mut p);
    // živý okraj: 3 cieľové trvania od konca = segment 3; vlákno už prečítalo všetko, čo zoznam má
    assert_eq!(p[0].pts, Some((ZACIATOK + 3 * 25 * 3600) as i64));
    assert_eq!(volba.dalsie(1), Some(2), "nemčina");
    // posledná snímka čaká na ďalší segment (čítačka TS) – 74 snímok
    citaj(&mut k, obraz, 74, &mut p);
    let zaciatok = Instant::now();
    while volba.aktualne() != Some(2) {
        assert!(zaciatok.elapsed() < Duration::from_secs(10), "prepnutie neprebehlo");
        std::thread::sleep(Duration::from_millis(5));
    }
    // zvyšok zvuku, ktorý vlákno ešte podáva
    std::thread::sleep(Duration::from_millis(100));
    while let Some(x) = k.dalsi_paket().unwrap() {
        p.push(x);
    }
    let obrazu: Vec<i64> = p.iter().filter(|x| x.stopa == obraz).map(|x| x.pts.unwrap()).collect();
    assert_eq!(obrazu.len(), 74);
    assert!(obrazu.windows(2).all(|w| w[1] - w[0] == 3600), "obraz bez medzery");
    let zvuku: Vec<&Paket> = p.iter().filter(|x| x.stopa == zvuk).collect();
    for w in zvuku.windows(2) {
        assert_eq!(w[1].pts.unwrap() - w[0].pts.unwrap(), RAMEC, "zvuk bez medzery a prekrytia");
    }
    let jazyky: Vec<u8> = zvuku.iter().map(|x| x.data[199]).collect();
    let zmena = jazyky.iter().position(|&v| v != 0xC5).expect("prepnuté");
    assert!(jazyky[zmena..].iter().all(|&v| v == 0xDE));
    // zvuk do konca zoznamu (rámce sekúnd 3 až 5)
    assert_eq!(zvuku.last().unwrap().pts, Some((ZACIATOK + (RAMCOV - 1) * RAMEC as u64) as i64));
    assert!(volba.hlasenia()[0].starts_with("HLS: zvuk prepnutý na de (3/3), segment "));
}

/// Živé vydania s iným číslovaním segmentov (`EXT-X-MEDIA-SEQUENCE` nemčiny od 100): segment sa nájde podľa
/// vzdialenosti od konca zoznamu – zvuk nadviaže bez medzery.
#[test]
fn zivy_iny_cislovanie_podla_konca_zoznamu() {
    let mut s = Arc::into_inner(server(false)).unwrap();
    let t = medialny("z", false).replace("MEDIA-SEQUENCE:0", "MEDIA-SEQUENCE:100");
    s.subory.insert(format!("{ZAKLAD}de/zvuk.m3u8"), t.into_bytes());
    let s = Arc::new(s);
    let volba = VolbaZvuku::nova(None);
    let volby = VolbyHls { volba_zvuku: Some(volba.clone()), ..VolbyHls::default() };
    let mut k = hls::otvor(s.clone(), &format!("{ZAKLAD}hlavny.m3u8"), volby).unwrap();
    let stopy = k.stopy().to_vec();
    let (obraz, zvuk) = (0, 1);
    assert_eq!(stopy[zvuk].druh, DruhStopy::Zvuk);
    let mut p = Vec::new();
    citaj(&mut k, obraz, 40, &mut p);
    // H132: živý zvuk je vo vlákne (H106) a obraz ho smie predbehnúť o 2 s (PREDSTIH_NS, H75); bez fronty prehrávača
    // je poloha prepnutia posledný odovzdaný zvuk. Na vyťaženom stroji zvuk ešte zaostával (CI Windows, Linux ARM64,
    // macOS, Android; lokálne 1 z 10 behov na jednom jadre s 8 vláknami skúšok: „segment 103, od 264 ms“) – prepnutie
    // bolo správne od skutočnej polohy zvuku, no skúška predpokladala zvuk pri obraze. Pred prepnutím zvuk dočítať po
    // obraz: kým vlákno nič nepodalo, čakať (inak by spájanie pustilo ďalší obraz), potom po pakete (menší čas prvý)
    let posledny = |p: &[Paket], s: usize| p.iter().rev().find(|x| x.stopa == s).and_then(|x| x.pts);
    let od = Instant::now();
    while posledny(&p, zvuk).unwrap_or(0) + RAMEC <= posledny(&p, obraz).unwrap() {
        assert!(od.elapsed() < Duration::from_secs(10), "zvuk nedobehol obraz");
        if k.naplnenie_zvuku().is_some_and(|(_, n)| n == 0) {
            std::thread::sleep(Duration::from_millis(1));
        } else if let Some(x) = k.dalsi_paket().unwrap() {
            p.push(x);
        }
    }
    assert_eq!(p.iter().filter(|x| x.stopa == obraz).count(), 40, "obraz počas dočítania zvuku nešiel ďalej");
    assert_eq!(volba.dalsie(1), Some(2));
    citaj(&mut k, obraz, 74, &mut p);
    let zvuku: Vec<&Paket> = p.iter().filter(|x| x.stopa == zvuk).collect();
    for w in zvuku.windows(2) {
        assert_eq!(w[1].pts.unwrap() - w[0].pts.unwrap(), RAMEC, "zvuk bez medzery a prekrytia");
    }
    assert!(zvuku.iter().any(|x| x.data[199] == 0xDE), "prepnuté");
    // poloha 4,6 s = segment 4 starého zvuku = 2 segmenty od konca → nemecký segment 104 (súbor z4.ts)
    assert!(volba.hlasenia()[0].starts_with("HLS: zvuk prepnutý na de (3/3), segment 104,"));
    let poz = s.poziadavky.lock().unwrap();
    assert!(!poz.iter().any(|a| a.ends_with("de/z3.ts")), "{poz:?}");
}

/// H103 nález 6: prepnutie na vydanie, ktorého zoznam sa neotvorí – voľba to ohlási ([`VolbaZvuku::neuspech`];
/// prehrávač vráti správu na obrazovke na skutočný jazyk), hrá doterajší zvuk.
#[test]
fn h104_neuspesne_prepnutie_ohlasi_volbe() {
    let mut s = Arc::into_inner(server(true)).unwrap();
    s.subory.remove(&format!("{ZAKLAD}de/zvuk.m3u8"));
    let volba = VolbaZvuku::nova(None);
    let volby = VolbyHls { volba_zvuku: Some(volba.clone()), ..VolbyHls::default() };
    let mut k = hls::otvor(Arc::new(s), &format!("{ZAKLAD}hlavny.m3u8"), volby).unwrap();
    let stopy = k.stopy().to_vec();
    let obraz = stopy.iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    let zvuk = stopy.iter().position(|t| t.druh == DruhStopy::Zvuk).unwrap();
    let mut p = Vec::new();
    citaj(&mut k, obraz, 30, &mut p);
    assert_eq!(volba.neuspech(), None);
    // ▶ – nemčina, ktorej zoznam server nemá
    assert_eq!(volba.dalsie(1), Some(2));
    citaj(&mut k, obraz, usize::MAX, &mut p);
    assert_eq!(volba.neuspech(), Some(2));
    assert_eq!(volba.neuspech(), None, "ohlási sa raz");
    assert_eq!(volba.aktualne(), Some(1), "hrá čeština");
    // H451: s dôvodom (bez adries) – do denníka a čiernej skrinky
    let h = volba.hlasenia();
    assert_eq!(h.len(), 1, "{h:?}");
    assert!(
        h[0].starts_with("HLS: zvuk de (3/3) sa neotvoril (") && h[0].ends_with(") – hrá doterajší"),
        "{h:?}"
    );
    assert!(!h[0].contains("http"), "{h:?}");
    assert!(p.iter().filter(|x| x.stopa == zvuk).all(|x| x.data[199] == 0xC5));
    assert_eq!(p.iter().filter(|x| x.stopa == zvuk).count() as u64, RAMCOV, "zvuk bez prerušenia");
}

/// **H168 (vlastník 9. 12., bod 13 – zmena zvuku filmu S3 nič neurobila):** priamy prúd začne zvukovou stopou,
/// ktorú vybral plán servera alebo OSD (index prúdu servera = poradie stopy v súbore; pri nezhode jazyka jediná
/// stopa toho jazyka) – predtým jadro vždy vzalo predvolenú stopu súboru. Voľba pozná stopy kontajnera pre
/// prepínanie za behu.
#[test]
fn h168_priamy_prud_zacne_zvolenou_stopou() {
    let otvor = || {
        let zdroj = orchidea_media::zivy::ZivyZdroj::novy(16 << 20);
        zdroj.pridaj(&ts_dva_jazyky());
        zdroj.ukonci();
        orchidea_media::kontajner::otvor_zivy(zdroj, orchidea_media::Limity::default()).unwrap()
    };
    let k = otvor();
    let zvukove: Vec<usize> =
        (0..k.stopy().len()).filter(|&i| k.stopy()[i].druh == DruhStopy::Zvuk).collect();
    let en = zvukove.iter().copied().find(|&i| k.stopy()[i].jazyk.as_deref() == Some("eng")).unwrap();
    let cs = zvukove.iter().copied().find(|&i| k.stopy()[i].jazyk.as_deref() == Some("ces")).unwrap();
    // index servera = index stopy; jazyk 639-1 aj 639-2 sedí
    assert_eq!(lyra_prud::s3::index_zvuku_ulohy(k.stopy(), en as u32, Some("en")), Some(en));
    assert_eq!(lyra_prud::s3::index_zvuku_ulohy(k.stopy(), en as u32, None), Some(en));
    // index nesedí s jazykom → jediná stopa toho jazyka
    assert_eq!(lyra_prud::s3::index_zvuku_ulohy(k.stopy(), cs as u32, Some("eng")), Some(en));
    assert_eq!(lyra_prud::s3::index_zvuku_ulohy(k.stopy(), 9, Some("cze")), Some(cs));
    // nič nesedí → nič (ostane doterajšia stopa)
    assert_eq!(lyra_prud::s3::index_zvuku_ulohy(k.stopy(), 9, None), None);
    assert_eq!(lyra_prud::s3::index_zvuku_ulohy(k.stopy(), 9, Some("fre")), None);
    // obal so stopou en (cs je v súbore prvá a poradie cs → sk → en by vybralo cs)
    let volba = VolbaZvuku::nova(None);
    let mut k = lyra_prud::volba_zvuku::obal_so_stopou(k, &volba, Some(en));
    assert_eq!(volba.aktualne(), Some(1), "en je druhé vydanie");
    let st = volba.stopy_kontajnera();
    assert_eq!(st.iter().map(|x| x.0).collect::<Vec<_>>(), [cs, en]);
    let stopy = k.stopy().to_vec();
    let obraz = stopy.iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    let mut p = Vec::new();
    citaj(&mut *k, obraz, usize::MAX, &mut p);
    // celý zvuk je anglický (výplň 0xE7), každý rámec raz
    let zvuk = stopy.iter().position(|t| t.druh == DruhStopy::Zvuk).unwrap();
    let zvuku: Vec<&Paket> = p.iter().filter(|x| x.stopa == zvuk).collect();
    assert_eq!(zvuku.len() as u64, RAMCOV);
    assert!(zvuku.iter().all(|x| x.data[199] == 0xE7), "len anglický zvuk");
    // bez zvolenej stopy (alebo stopa nie je zvuková) – poradie jazykov ako stanica (cs)
    let volba = VolbaZvuku::nova(None);
    let _k = lyra_prud::volba_zvuku::obal_so_stopou(otvor(), &volba, Some(obraz));
    assert_eq!(volba.aktualne(), Some(0));
}

/// Fronta na skúšku: poloha prehrávania sa nastavuje zvonka (`i64::MIN` = ešte nič).
struct FrontaSkusky(std::sync::atomic::AtomicI64);

impl lyra_prud::FrontaZvuku for FrontaSkusky {
    fn vymen_stopy(&self, stopy: &[usize]) -> Option<i64> {
        self.poloha(stopy)
    }

    fn poloha(&self, _stopy: &[usize]) -> Option<i64> {
        let t = self.0.load(std::sync::atomic::Ordering::Relaxed);
        (t != i64::MIN).then_some(t)
    }
}

/// **A Fable D zvuk (posudok aktualizácie D):** zoznamy ostatných zvukových vydaní filmu vopred (H451) sťahuje to
/// isté vlákno, ktoré číta obraz a zvuk – kým sťahuje, do fronty nič nepribúda. Predtým všetky vydania za sebou hneď
/// po 8 s prečítaného obrazu (film s 12 vydaniami = 22 požiadaviek pri štarte, s takmer prázdnou frontou). Teraz len
/// so zásobou 30 s pred polohou prehrávania a najviac jedno vydanie za 2 s; bez fronty (nástroje) ako doteraz.
#[test]
fn fable_d_zvuk_vopred_len_so_zasobou_a_s_odstupom() {
    const N: u64 = 12;
    let film = || {
        let zoznam = |p: &str| {
            let mut t =
                String::from("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:0\n");
            for k in 0..N {
                t += &format!("#EXTINF:1.000,\n{p}{k}.ts\n");
            }
            t + "#EXT-X-ENDLIST\n"
        };
        let mut m = HashMap::from([
            (format!("{ZAKLAD}hlavny.m3u8"), hlavny().into_bytes()),
            (format!("{ZAKLAD}obraz/index.m3u8"), zoznam("o").into_bytes()),
        ]);
        for (j, v) in JAZYKY {
            m.insert(format!("{ZAKLAD}{j}/zvuk.m3u8"), zoznam("z").into_bytes());
            for k in 0..N {
                let mut z = ts::Zapisovac::novy(188);
                z.pat(&[(1, 0x1000)]);
                z.pmt(0x1000, 1, &[], &[(0x0F, 0x100, vec![])]);
                for f in (k * 48_000).div_ceil(1024)..((k + 1) * 48_000).div_ceil(1024) {
                    z.pes(
                        0x100,
                        0xC0,
                        Some(ZACIATOK + f * RAMEC as u64),
                        None,
                        true,
                        &ts::adts(200, v),
                        true,
                    );
                }
                m.insert(format!("{ZAKLAD}{j}/z{k}.ts"), z.data);
            }
        }
        for k in 0..N {
            m.insert(format!("{ZAKLAD}obraz/o{k}.ts"), segment_obrazu(k));
        }
        Arc::new(Server { subory: m, poziadavky: Mutex::new(Vec::new()) })
    };
    let hranice = orchidea_media::hls::HraniceFilmu {
        obraz: vec![orchidea_media::hls::HranicaObrazu {
            kodek: orchidea_media::stopa::Kodek::H264,
            sirka: 1920,
            vyska: 1080,
            bitov: 8,
        }],
        zvuk: vec![orchidea_media::stopa::Kodek::Aac],
        strop: (1920, 1080),
    };
    // zoznamy zvukových vydaní, ktoré si kontajner vypýtal (hrajúce vydanie pri otvorení = 1)
    let zoznamov =
        |s: &Server| s.poziadavky.lock().unwrap().iter().filter(|a| a.ends_with("/zvuk.m3u8")).count();
    let otvor = |s: &Arc<Server>, volba: &Arc<VolbaZvuku>| {
        let volby = VolbyHls {
            volba_zvuku: Some(volba.clone()),
            film: Some(hranice.clone()),
            zivy_bez_konca: false,
            ..VolbyHls::default()
        };
        let st: Arc<dyn Stahovac> = s.clone();
        hls::otvor(st, &format!("{ZAKLAD}hlavny.m3u8"), volby).unwrap()
    };

    // s frontou: poloha tesne za čítaním (zásoba 0) – ani po 9 s obrazu sa vopred nič nesťahuje
    let s = film();
    let volba = VolbaZvuku::nova(None);
    let fronta = Arc::new(FrontaSkusky(std::sync::atomic::AtomicI64::new(i64::MAX / 2)));
    volba.nastav_frontu(fronta.clone());
    let mut k = otvor(&s, &volba);
    let obraz = k.stopy().iter().position(|t| t.druh == DruhStopy::Video).unwrap();
    let mut p = Vec::new();
    citaj(&mut k, obraz, 9 * 25, &mut p);
    assert_eq!(zoznamov(&s), 1, "bez zásoby vo fronte sa vopred nesťahuje");
    // zásoba 40 s – jedno vydanie, ďalšie až po odstupe (nie hneď za sebou)
    fronta.0.store(-40_000_000_000, std::sync::atomic::Ordering::Relaxed);
    citaj(&mut k, obraz, 9 * 25 + 1, &mut p);
    assert_eq!(zoznamov(&s), 2, "so zásobou jedno vydanie vopred");
    citaj(&mut k, obraz, 9 * 25 + 20, &mut p);
    assert_eq!(zoznamov(&s), 2, "druhé vydanie nie hneď za prvým");
    // film dohrá celý, zvuk aj obraz
    citaj(&mut k, obraz, usize::MAX, &mut p);
    assert_eq!(p.iter().filter(|x| x.stopa == obraz).count() as u64, N * 25);

    // bez fronty (kontajner bez vlákna – nástroje a skúšky) ako doteraz: po 8 s obrazu všetky vydania
    let s = film();
    let mut k = otvor(&s, &VolbaZvuku::nova(None));
    let mut p = Vec::new();
    citaj(&mut k, obraz, 9 * 25, &mut p);
    assert_eq!(zoznamov(&s), JAZYKY.len(), "bez fronty všetky vydania vopred");
}

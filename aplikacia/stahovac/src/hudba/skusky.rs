//! Celá knižnica nad skutočnými súbormi v dočasnom priečinku. Zvuk je umelý, mená sú vymyslené.

use super::kniznica::{Radenie, RadenieAlbumov};
use super::*;
use std::collections::BTreeMap;

const VZOR_FLAC: &[u8] = include_bytes!("../../../../media/tests/data/stereo16_lpc.flac");

/// Súbor FLAC s vlastnými značkami a obrázkom; zvuk je zo skúšobného súboru.
pub(crate) fn flac(znacky: &[(&str, &str)], obrazok: Option<&[u8]>) -> Vec<u8> {
    let blok = |druh: u8, telo: &[u8]| {
        let mut v = (telo.len() as u32).to_be_bytes().to_vec();
        v[0] = druh;
        v.extend_from_slice(telo);
        v
    };
    // ktorá časť vzoru je zvuk
    let mut p = 4;
    loop {
        let n = u32::from_be_bytes([0, VZOR_FLAC[p + 1], VZOR_FLAC[p + 2], VZOR_FLAC[p + 3]]) as usize;
        let posledny = VZOR_FLAC[p] & 0x80 != 0;
        p += 4 + n;
        if posledny {
            break;
        }
    }
    let mut v = b"fLaC".to_vec();
    v.extend(blok(0, &VZOR_FLAC[8..42]));
    if let Some(o) = obrazok {
        let mut t = 3u32.to_be_bytes().to_vec();
        for x in [&b"image/jpeg"[..], b""] {
            t.extend((x.len() as u32).to_be_bytes());
            t.extend(x);
        }
        t.extend([0; 16]);
        t.extend((o.len() as u32).to_be_bytes());
        t.extend(o);
        v.extend(blok(6, &t));
    }
    let mut t = 0u32.to_le_bytes().to_vec();
    t.extend((znacky.len() as u32).to_le_bytes());
    for (k, h) in znacky {
        let z = format!("{k}={h}");
        t.extend((z.len() as u32).to_le_bytes());
        t.extend(z.as_bytes());
    }
    v.extend(blok(4 | 0x80, &t));
    v.extend(&VZOR_FLAC[p..]);
    v
}

/// MP3 so stálym tokom 128 kb/s a značkou ID3v2.3 s textami v Latin-1.
pub(crate) fn mp3(texty: &[(&[u8; 4], &[u8])], ramcov: usize) -> Vec<u8> {
    let mut telo = Vec::new();
    for (id, t) in texty {
        telo.extend(*id);
        telo.extend((t.len() as u32 + 1).to_be_bytes());
        telo.extend([0, 0, 0]);
        telo.extend(*t);
    }
    let n = telo.len() as u32;
    let mut v = b"ID3\x03\0\0".to_vec();
    v.extend([(n >> 21) as u8 & 0x7F, (n >> 14) as u8 & 0x7F, (n >> 7) as u8 & 0x7F, n as u8 & 0x7F]);
    v.extend(telo);
    for _ in 0..ramcov {
        let mut r = vec![0u8; 417];
        r[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0]);
        v.extend(r);
    }
    v
}

fn jpeg(strana: usize) -> Vec<u8> {
    use orchidea_formaty::{Model, Obraz, Vzorky, jpeg};
    let d =
        (0..strana * strana).flat_map(|i| [(i * 31) as u8, (i / strana) as u8, (i * i / 7) as u8]).collect();
    let o = Obraz::novy(strana, strana, Model::Rgb, false, Vzorky::U8(d)).unwrap();
    jpeg::zapis(&o, &jpeg::NastavenieJpeg { kvalita: 95, ..Default::default() }).unwrap()
}

struct Skuska {
    d: PathBuf,
}

impl Skuska {
    fn nova(meno: &str) -> Skuska {
        let d = std::env::temp_dir().join(format!("orchidea-hudba-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("Hudba")).unwrap();
        Skuska { d }
    }
    fn zapis(&self, cesta: &str, b: &[u8]) {
        let c = self.d.join("Hudba").join(cesta);
        std::fs::create_dir_all(c.parent().unwrap()).unwrap();
        std::fs::write(c, b).unwrap();
    }
    fn hudba(&self) -> Hudba {
        Hudba::nova(&self.d.join("pamat"), vec![self.d.join("Hudba")], Arc::new(|| {}))
    }
}

impl Drop for Skuska {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.d);
    }
}

fn cakaj(h: &Hudba) -> Arc<Kniznica> {
    let od = Instant::now();
    while h.stav().cita {
        assert!(od.elapsed() < Duration::from_secs(60), "čítanie sa neskončilo");
        std::thread::sleep(Duration::from_millis(5));
    }
    h.kniznica().0
}

fn znova(h: &mut Hudba) -> Arc<Kniznica> {
    // povel sa vybaví až po tomto; čakanie na zmenu nestačí, lebo nezmenený priečinok nič nehlási
    h.skontroluj();
    std::thread::sleep(Duration::from_millis(150));
    cakaj(h)
}

/// názov skladby → jej číslo
fn cisla(k: &Kniznica) -> BTreeMap<String, u64> {
    k.skladby.iter().map(|s| (s.udaje().nazov.clone(), s.id())).collect()
}

fn skladba(nazov: &str, cislo: &str) -> Vec<u8> {
    let z = [
        ("TITLE", nazov),
        ("ARTIST", "Trio Lampáš"),
        ("ALBUM", "Rieka"),
        ("TRACKNUMBER", cislo),
        ("DATE", "2023"),
    ];
    flac(&z, None)
}

#[test]
fn prve_citanie_a_obaly() {
    let s = Skuska::nova("prve");
    s.zapis("Rieka/1.flac", &skladba("Hmla", "1"));
    s.zapis("Rieka/2.flac", &skladba("Dve okná", "2"));
    s.zapis("Rieka/cover.jpg", &jpeg(640));
    let texty: [(&[u8; 4], &[u8]); 3] =
        [(b"TIT2", b"\x8A\x9Dastie"), (b"TPE1", b"Hana Brezov\xE1"), (b"TALB", b"Po\xBEana")];
    s.zapis("mp3/a.mp3", &mp3(&texty, 400));
    s.zapis("mp3/bez.mp3", &mp3(&[], 400));
    s.zapis("mp3/zly.mp3", b"toto nie je hudba");
    s.zapis("mp3/prazdny.flac", b"");
    let obal = jpeg(700);
    s.zapis(
        "Zima/1.flac",
        &flac(&[("TITLE", "Sneh"), ("ARTIST", "Severák"), ("ALBUM", "Zima")], Some(&obal)),
    );
    let casy = || {
        let mut v = Vec::new();
        let mut caka = vec![s.d.join("Hudba")];
        while let Some(p) = caka.pop() {
            for e in std::fs::read_dir(p).unwrap().flatten() {
                let m = e.metadata().unwrap();
                if m.is_dir() {
                    caka.push(e.path())
                } else {
                    v.push((e.path(), m.len(), m.modified().unwrap()))
                }
            }
        }
        v.sort();
        v
    };
    let predtym = casy();
    let mut h = s.hudba();
    assert!(h.posli.is_none() && h.kniznica().0.skladby.is_empty(), "bez otvorenia karty nič nebeží");
    h.otvorena();
    assert!(h.stav().cita);
    let k = cakaj(&h);
    let v: Vec<_> = k
        .skladby
        .iter()
        .map(|s| (s.udaje().nazov.as_str(), k.interpret_textom(s), k.albumy[s.album].nazov.as_str(), s.cislo))
        .collect();
    assert_eq!(
        v,
        [
            ("Šťastie", "Hana Brezová", "Poľana", 0),
            ("bez", "Neznámy interpret", "mp3", 0),
            ("Sneh", "Severák", "Zima", 0),
            ("Hmla", "Trio Lampáš", "Rieka", 1),
            ("Dve okná", "Trio Lampáš", "Rieka", 2),
        ]
    );
    let hmla = &k.skladby[3];
    assert!(hmla.udaje().kvalita.starts_with("FLAC 16/"), "{}", hmla.udaje().kvalita);
    assert_eq!(k.skladby[0].udaje().kvalita, "MP3 128");
    let trvanie = k.skladby[0].udaje().trvanie_ms;
    assert!((10_300..10_600).contains(&trvanie), "400 rámcov po 26 ms: {trvanie}");
    assert_eq!((h.stav().preskocenych, k.albumy[3].rok), (2, 2023));
    // obal z priečinka aj zo skladby
    let ziadost = || vec![("rieka".to_string(), 3), ("zima".into(), 2), ("bez".into(), 1)];
    assert!(h.obaly(ziadost(), Tvar::Obal).is_empty());
    let od = Instant::now();
    let obaly = loop {
        let o = h.obaly(ziadost(), Tvar::Obal);
        if o.len() == 2 {
            break o;
        }
        assert!(od.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(obaly.iter().all(|(_, b)| b.starts_with(&[0xFF, 0xD8, 0xFF])));
    h.ukonci(Duration::from_secs(5));
    assert_eq!(casy(), predtym, "súbory človeka sa nezmenili a nič k nim nepribudlo");
}

#[test]
fn dalsie_spustenie_cita_len_zmeny() {
    let s = Skuska::nova("zmeny");
    for (c, n) in [("a.flac", "Alfa"), ("b.flac", "Beta"), ("c.flac", "Gama"), ("d.flac", "Delta")] {
        s.zapis(c, &skladba(n, "1"));
    }
    let mut h = s.hudba();
    h.otvorena();
    let prve = cisla(&cakaj(&h));
    assert_eq!(prve.len(), 4);
    h.ukonci(Duration::from_secs(5));

    // nič sa nezmenilo: knižnica je z uloženého súboru a číta sa nula súborov
    let mut h = s.hudba();
    h.otvorena();
    assert_eq!(cisla(&cakaj(&h)), prve);
    assert_eq!((h.stav().hotovo, h.stav().celkom), (0, None));

    // zmenené značky, presunutý, zmazaný a nový súbor
    s.zapis("a.flac", &skladba("Alfa po novom", "1"));
    let koren = s.d.join("Hudba");
    std::fs::create_dir_all(koren.join("ine")).unwrap();
    std::fs::rename(koren.join("b.flac"), koren.join("ine/beta.flac")).unwrap();
    let zaloha = std::fs::read(koren.join("c.flac")).unwrap();
    let cas = std::fs::metadata(koren.join("c.flac")).unwrap().modified().unwrap();
    std::fs::remove_file(koren.join("c.flac")).unwrap();
    s.zapis("e.flac", &skladba("Epsilon", "5"));
    let druhe = cisla(&znova(&mut h));
    assert_eq!(h.stav().celkom, Some(2), "čítal sa len zmenený a nový súbor");
    assert_eq!(druhe.keys().collect::<Vec<_>>(), ["Alfa po novom", "Beta", "Delta", "Epsilon"]);
    assert_eq!(
        (druhe["Alfa po novom"], druhe["Beta"], druhe["Delta"]),
        (prve["Alfa"], prve["Beta"], prve["Delta"])
    );
    h.ukonci(Duration::from_secs(5));

    // zmazaný súbor sa po čase vráti a dostane svoje číslo
    s.zapis("c.flac", &zaloha);
    std::fs::File::options().write(true).open(koren.join("c.flac")).unwrap().set_modified(cas).unwrap();
    let mut h = s.hudba();
    h.otvorena();
    assert_eq!(cisla(&cakaj(&h))["Gama"], prve["Gama"]);

    // odpojený disk: skladby sa neukazujú, ale nič sa nezabudne
    std::fs::rename(&koren, s.d.join("odpojene")).unwrap();
    assert!(znova(&mut h).skladby.is_empty());
    assert_eq!(h.stav().priecinky, [StavPriecinka { cita: false, nedostupny: true }]);
    std::fs::rename(s.d.join("odpojene"), &koren).unwrap();
    assert_eq!(cisla(&znova(&mut h)).len(), 5);
}

#[test]
fn vyber_priecinkov() {
    let s = Skuska::nova("vyber");
    s.zapis("Rock/a.flac", &skladba("Alfa", "1"));
    s.zapis("b.flac", &skladba("Beta", "2"));
    let koren = s.d.join("Hudba");
    let mut h = Hudba::nova(&s.d.join("pamat"), Vec::new(), Arc::new(|| {}));
    h.otvorena();
    assert!(h.posli.is_none(), "bez priečinka nie je čo čítať");
    h.pridaj_priecinok(koren.join("Rock")).unwrap();
    let prve = cisla(&cakaj(&h));
    assert_eq!(prve.len(), 1);
    // nadradený priečinok nahradí vnorený a skladba si nechá číslo
    h.pridaj_priecinok(koren.clone()).unwrap();
    let druhe = cisla(&cakaj(&h));
    assert_eq!((h.korene(), druhe.len()), (&[koren.clone()][..], 2));
    assert_eq!(druhe["Alfa"], prve["Alfa"]);
    assert!(h.pridaj_priecinok(koren.join("Rock")).is_err(), "už v knižnici je");
    assert!(h.pridaj_priecinok(koren.join("nie je")).unwrap_err().ends_with("otvoriť."));
    h.odober_priecinok(0);
    std::thread::sleep(Duration::from_millis(100));
    assert!(cakaj(&h).skladby.is_empty());
}

/// Nič, čo ide do hlásení a výpisov, nesmie obsahovať názvy ani cesty.
#[test]
fn vypisy_su_bez_nazvov() {
    let s = Skuska::nova("sukromie");
    s.zapis("Tajny priecinok/a.flac", &skladba("Tajna skladba", "1"));
    let mut h = s.hudba();
    h.otvorena();
    let k = cakaj(&h);
    let t = format!("{h:?} {k:?} {:?} {:?}", h.stav(), h.pridaj_priecinok(s.d.join("Tajny iny")));
    assert!(!t.contains("Tajn") && !t.contains("Hudba/"), "{t}");
}

/// Meranie pri 20 000 skladbách: `cargo test --release -- --ignored --nocapture velka_kniznica`.
#[test]
#[ignore = "meranie, vyrobí 20 000 súborov"]
fn velka_kniznica() {
    let s = Skuska::nova("velka");
    let slova =
        ["Most", "Hmla", "Rieka", "Čaj", "Lampáš", "Šepot", "Vlak", "Žaba", "Dážď", "Okno", "Ľad", "Chata"];
    let nazov = |n: usize| format!("{} {} {}", slova[n % 12], slova[n / 12 % 12], n % 97);
    let obal = jpeg(260);
    println!("obrázok {} kB", obal.len() / 1000);
    let od = Instant::now();
    for a in 0..1600 {
        for t in 0..13 {
            let i = a * 13 + t;
            if i >= 20_000 {
                break;
            }
            let interpret = format!("Kapela {}", nazov(a % 300));
            let (album, cislo) = (format!("Album {}", nazov(a * 7)), (t + 1).to_string());
            let z = [
                ("TITLE", &*nazov(i * 5)),
                ("ARTIST", &interpret),
                ("ALBUM", &album),
                ("TRACKNUMBER", &cislo),
                ("DATE", "2020"),
                ("GENRE", slova[a % 9]),
            ];
            s.zapis(&format!("{interpret}/{album}/{cislo}.flac"), &flac(&z, Some(&obal)));
        }
    }
    println!("výroba súborov {:?}", od.elapsed());
    // na Linuxe s právami správcu sa číta naozaj z disku, inak z pamäte systému
    let z_disku = std::process::Command::new("sync").status().is_ok()
        && std::fs::write("/proc/sys/vm/drop_caches", "3").is_ok();
    println!("číta sa {}", if z_disku { "z disku" } else { "z pamäte systému" });
    let od = Instant::now();
    let mut h = s.hudba();
    h.otvorena();
    let mut prva = None;
    while h.stav().cita {
        if prva.is_none() && !h.kniznica().0.skladby.is_empty() {
            prva = Some(od.elapsed());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    println!("prvé čítanie {:?}, prvé skladby na obrazovke po {prva:?}", od.elapsed());
    let k = cakaj(&h);
    println!("{} skladieb, {} albumov, {} interpretov", k.skladby.len(), k.albumy.len(), k.interpreti.len());
    h.ukonci(Duration::from_secs(5));
    let subor = std::fs::metadata(s.d.join("pamat").join(index::SUBOR)).unwrap().len();
    println!("uložená knižnica {} kB", subor / 1000);

    let od = Instant::now();
    let mut h = s.hudba();
    h.otvorena();
    while h.kniznica().0.skladby.is_empty() {
        std::thread::sleep(Duration::from_millis(1));
    }
    println!("ďalšie spustenie: knižnica po {:?}", od.elapsed());
    while h.stav().cita {
        std::thread::sleep(Duration::from_millis(1));
    }
    println!(
        "ďalšie spustenie: priečinky skontrolované po {:?}, čítalo sa {:?}",
        od.elapsed(),
        h.stav().celkom
    );
    let k = cakaj(&h);
    let meraj = |co: &str, f: &dyn Fn() -> usize| {
        let od = Instant::now();
        let n = (0..20).map(|_| f()).max().unwrap();
        println!("{co}: {:?} ({n})", od.elapsed() / 20);
    };
    meraj("hľadanie skladieb „hmla cha“", &|| k.hladaj_skladby("hmla cha").len());
    meraj("hľadanie skladieb jedno písmeno", &|| k.hladaj_skladby("a").len());
    meraj("hľadanie albumov a interpretov", &|| {
        k.vyber_albumy(&[], "caj", RadenieAlbumov::Nazov, false).len() + k.vyber_interpretov("caj").len()
    });
    for (meno, r) in
        [("názvu", Radenie::Nazov), ("interpreta", Radenie::Interpret), ("dĺžky", Radenie::Dlzka)]
    {
        meraj(&format!("radenie všetkých podľa {meno}"), &|| {
            let mut v: Vec<usize> = (0..k.skladby.len()).collect();
            k.zorad(&mut v, r, false);
            k.pismena_skladieb(&v, r).map_or(0, |p| p.len())
        });
    }
    let mut korene = index::nacitaj(&s.d.join("pamat"));
    meraj("zostavenie knižnice", &|| Kniznica::zostav(&korene).skladby.len());
    meraj("zápis na disk", &|| index::uloz(&s.d.join("pamat"), &korene).map_or(0, |()| 1));
    korene.clear();
    let od = Instant::now();
    let o = h.obaly((0..24).map(|i| (i.to_string(), i * 10)).collect(), Tvar::Obal);
    assert!(o.is_empty());
    while h.obaly((0..24).map(|i| (i.to_string(), i * 10)).collect(), Tvar::Obal).len() < 24 {
        std::thread::sleep(Duration::from_millis(5));
        assert!(od.elapsed() < Duration::from_secs(60));
    }
    println!("24 nových obalov po {:?}", od.elapsed());
}

//! Skúšky H483 – len vymyslené tituly a falošný server (žiadne skutočné mená filmov, žiadna sieť).

use super::*;
use crate::plagaty::CasySiete;

/// Dočasný priečinok skúšky.
fn priecinok(meno: &str) -> PathBuf {
    let z = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
    let d = z.join(format!("h483-{meno}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// JPEG `w × h` vlastným kodérom.
fn jpeg(w: usize, h: usize) -> Vec<u8> {
    use orchidea_formaty::obraz::{Model, Obraz, Vzorky};
    let v: Vec<u8> = (0..w * h).flat_map(|i| [(i % 251) as u8, 40, 90]).collect();
    let o = Obraz::novy(w, h, Model::Rgb, false, Vzorky::U8(v)).unwrap();
    orchidea_formaty::jpeg::zapis(
        &o,
        &orchidea_formaty::jpeg::NastavenieJpeg { kvalita: 70, ..Default::default() },
    )
    .unwrap()
}

fn titul(id: &str, nazov: &str, serial: bool, rok: Option<u32>, tmdb: Option<u64>) -> Titul {
    Titul { id: id.into(), serial, nazov: nazov.into(), povodny: None, rok, tmdb }
}

/// Odpoveď falošného servera: stav, telo, `Retry-After`.
type Odpoved = (u16, Vec<u8>, Option<Duration>);
/// Pozadie v odpovedi `/images`: cesta, jazyk, šírka, výška, hodnotenie, hlasy.
type PozadieJson<'a> = (&'a str, Option<&'a str>, u64, u64, f64, u64);

/// Falošný server: odpoveď podľa adresy (stav, telo, Retry-After); zapamätá všetky adresy a polia.
struct Falosny {
    odpoved: Box<dyn FnMut(&str) -> Odpoved>,
    adresy: Vec<String>,
    polia: Vec<Vec<(String, String)>>,
    casy: CasySiete,
}

impl Falosny {
    fn novy(odpoved: impl FnMut(&str) -> Odpoved + 'static) -> Falosny {
        Falosny {
            odpoved: Box::new(odpoved),
            adresy: Vec::new(),
            polia: Vec::new(),
            casy: CasySiete::default(),
        }
    }
    fn odpovedz(&mut self, a: &str) -> Result<Vec<u8>, &'static str> {
        self.adresy.push(a.to_string());
        let (stav, telo, ra) = (self.odpoved)(a);
        self.casy = CasySiete { stav, opakovat_po: ra, ..Default::default() };
        if stav / 100 == 2 { Ok(telo) } else { Err("HTTP") }
    }
}

impl Stahovac for Falosny {
    fn stiahni(
        &mut self,
        a: &str,
        _n: usize,
        povolena: Option<fn(&str) -> bool>,
    ) -> Result<Vec<u8>, &'static str> {
        assert!(povolena.is_some_and(|f| f(a)), "sťahovač musí pustiť len TMDB");
        self.polia.push(Vec::new());
        self.odpovedz(a)
    }
    fn ziadaj_api(&mut self, a: &str, polia: &[(&str, &str)], _n: usize) -> Result<Vec<u8>, &'static str> {
        self.polia.push(polia.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect());
        self.odpovedz(a)
    }
    fn casy(&mut self) -> CasySiete {
        std::mem::take(&mut self.casy)
    }
}

const KLUC: &str = "0123456789abcdef0123456789abcdef";

/// Odpoveď `/images` s pozadiami: (cesta, jazyk, šírka, výška, hodnotenie, hlasy).
fn obrazky_json(p: &[PozadieJson]) -> Vec<u8> {
    let v: Vec<String> = p
        .iter()
        .map(|(c, j, w, h, a, n)| {
            let j = j.map_or("null".to_string(), |j| format!("\"{j}\""));
            format!(
                r#"{{"file_path":"{c}","iso_639_1":{j},"width":{w},"height":{h},"vote_average":{a},"vote_count":{n}}}"#
            )
        })
        .collect();
    format!(r#"{{"id":1,"backdrops":[{}]}}"#, v.join(",")).into_bytes()
}

/// Server: hľadanie, obrázky a obrázok – vždy úspech.
fn dobry_server(obrazok: Vec<u8>) -> Falosny {
    Falosny::novy(move |a| {
        if a.contains("/search/") {
            (200, r#"{"results":[{"id":77,"title":"Vymyslený film"}]}"#.as_bytes().to_vec(), None)
        } else if a.contains("/images") {
            let id = a.split('/').rev().nth(1).unwrap_or("0").to_string();
            let c1 = format!("/p{id}a.jpg");
            let c2 = format!("/p{id}b.jpg");
            (200, obrazky_json(&[(&c1, None, 1920, 1080, 6.0, 10), (&c2, None, 1280, 720, 5.0, 3)]), None)
        } else {
            (200, obrazok.clone(), None)
        }
    })
}

fn otvor_v(d: &Path) -> impl FnMut() -> Option<Box<dyn Priecinok>> + use<> {
    let d = d.to_path_buf();
    move || Some(Box::new(d.clone()) as Box<dyn Priecinok>)
}

fn zberac(volne: u64) -> Zberac {
    Zberac::novy(7, Box::new(move |_| Some(volne)))
}

/// **Tempo:** najviac jeden titul za 90 s, najviac 100 obrázkov za deň (nový deň od nuly); všetky požiadavky len
/// na TMDB (API a obrázkový server) – **na Kinovňu nič**; `User-Agent` ORCHIDEA a kľúč len v otázke API.
#[cfg_attr(target_family = "wasm", ignore = "WASI – súbory v dočasnom priečinku")]
#[test]
fn h483_tempo_a_len_tmdb() {
    let dir = priecinok("tempo");
    let katalog: Vec<Titul> = (0..300)
        .map(|i| titul(&format!("s3-{i}"), &format!("Titul {i}"), i % 2 == 0, Some(2000), Some(i + 1)))
        .collect();
    let mut st = dobry_server(jpeg(64, 36));
    let mut z = zberac(100 << 30);
    let mut otvor = otvor_v(&dir);
    let t0 = Instant::now();
    assert_eq!(z.krok(t0, 20_000, &katalog, KLUC, &mut otvor, &mut st), PoKroku::Hotovo);
    // hneď znova – čakať zvyšok 90 s, žiadna požiadavka
    let n = st.adresy.len();
    match z.krok(t0 + Duration::from_secs(30), 20_000, &katalog, KLUC, &mut otvor, &mut st) {
        PoKroku::Cakaj(d) => assert_eq!(d, Duration::from_secs(60)),
        x => panic!("{x:?}"),
    }
    assert_eq!(st.adresy.len(), n);
    // deň: 100 obrázkov, potom nič až do nového dňa
    let mut t = t0;
    let mut hotovo = 1;
    for _ in 0..150 {
        t += KROK_KAZDYCH;
        if z.krok(t, 20_000, &katalog, KLUC, &mut otvor, &mut st) == PoKroku::Hotovo {
            hotovo += 1;
        }
    }
    assert_eq!(hotovo, NAJVIAC_ZA_DEN as usize);
    assert_eq!(z.stav.dnes, NAJVIAC_ZA_DEN);
    assert!(st.adresy.iter().filter(|a| a.starts_with(OBRAZKY)).count() == NAJVIAC_ZA_DEN as usize);
    t += KROK_KAZDYCH;
    assert_eq!(z.krok(t, 20_001, &katalog, KLUC, &mut otvor, &mut st), PoKroku::Hotovo, "nový deň");
    assert_eq!(z.stav.dnes, 1);
    // na Kinovňu nič – len API a obrázky TMDB
    assert!(st.adresy.iter().all(|a| je_adresa_tmdb(a)), "{:?}", &st.adresy[..3]);
    assert!(
        !je_adresa_tmdb("https://kinovna.example/api/v1/images/x")
            && !je_adresa_tmdb("https://api.example/3/")
    );
    for (a, p) in st.adresy.iter().zip(&st.polia) {
        if a.starts_with(API) {
            assert!(p.iter().any(|(k, v)| k == "User-Agent" && v.starts_with("ORCHIDEA/")), "{p:?}");
            assert!(a.contains(&format!("api_key={KLUC}")));
        } else {
            assert!(!a.contains(KLUC), "kľúč nikdy do adresy obrázka");
        }
    }
    // obrázky uložené bez prekódovania, mená zdieľateľného tvaru
    let s = obrazky_v(&dir);
    assert_eq!(s.len(), 101);
    assert!(s.iter().all(|(m, _, _)| m.starts_with("tmdb-f-") || m.starts_with("tmdb-s-")), "{:?}", s[0]);
    assert_eq!(std::fs::read(dir.join(&s[0].0)).unwrap(), jpeg(64, 36));
    let _ = std::fs::remove_dir_all(&dir);
}

/// **Bez kľúča nič, 401 → stop až do iného kľúča, pauza pri prehrávaní, klávese a teple (smie = false) aj pri
/// predchladení.**
#[cfg_attr(target_family = "wasm", ignore = "WASI – súbory v dočasnom priečinku")]
#[test]
fn h483_brana_kluc_prehravanie_teplo() {
    assert!(brana(None, None, true, false).is_err(), "bez kľúča nič");
    assert_eq!(brana(Some(KLUC), None, true, false), Ok(()));
    assert!(brana(Some(KLUC), None, false, false).is_err(), "film, IPTV, LÝRA, kláves alebo teplo – pauza");
    assert!(brana(Some(KLUC), None, true, true).is_err(), "predchladenie – pauza");
    let o = odtlacok(KLUC);
    assert!(brana(Some(KLUC), Some(o), true, false).is_err(), "odmietnutý kľúč – stop");
    assert_eq!(
        brana(Some("iny-kluc-0123456789abcdef01234567"), Some(o), true, false),
        Ok(()),
        "iný kľúč – znova"
    );
    // bez kľúča (skúšky nemajú kartu ani zberač) sa vlákno nespustí
    if crate::pozrete::kluc_tmdb().is_none() {
        assert!(!zapni(Vec::new, || true));
        assert!(!SPUSTENY.load(std::sync::atomic::Ordering::SeqCst));
    }
    // 401 z API → kľúč odmietnutý, nič sa nezapíše
    let dir = priecinok("401");
    let mut st = Falosny::novy(|_| (401, Vec::new(), None));
    let k = vec![titul("s3-a", "Vymyslený", false, Some(2001), Some(5))];
    let mut z = zberac(100 << 30);
    assert_eq!(
        z.krok(Instant::now(), 20_000, &k, KLUC, &mut otvor_v(&dir), &mut st),
        PoKroku::KlucOdmietnuty
    );
    assert!(obrazky_v(&dir).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// **Výber pozadia:** len bez textu (jazyk `null`), 16 : 9 pred iným pomerom, hodnotenie; malé nie; veľkosť
/// `original` do šírky 1920, inak `w1280`; ďalšie pozadie titulu iné ako stiahnuté.
#[test]
fn h483_vyber_bez_textu_a_velkost() {
    let j = orchidea_media::json::rozober(&obrazky_json(&[
        ("/text.jpg", Some("en"), 3840, 2160, 9.9, 99),
        ("/uzke.jpg", None, 1920, 800, 9.0, 50),
        ("/dobre.jpg", None, 3840, 2160, 6.0, 10),
        ("/fullhd.jpg", None, 1920, 1080, 5.5, 4),
        ("/male.jpg", None, 780, 439, 10.0, 100),
        ("/zly cesta.jpg", None, 1920, 1080, 10.0, 100),
    ]))
    .unwrap();
    let p = pozadia_z_json(&j);
    assert_eq!(p.len(), 5, "neplatná cesta preč");
    let v = vyber_pozadia(&p, &[]).unwrap();
    assert_eq!(v.cesta, "/dobre.jpg", "bez textu, 16:9, najlepšie hodnotené");
    assert_eq!(adresa_obrazka(v), format!("{OBRAZKY}w1280/dobre.jpg"), "4K nie – w1280");
    let v2 = vyber_pozadia(&p, &["/dobre.jpg".into()]).unwrap();
    assert_eq!(v2.cesta, "/fullhd.jpg");
    assert_eq!(adresa_obrazka(v2), format!("{OBRAZKY}original/fullhd.jpg"));
    let v3 = vyber_pozadia(&p, &["/dobre.jpg".into(), "/fullhd.jpg".into()]).unwrap();
    assert_eq!(v3.cesta, "/uzke.jpg", "iný pomer až po 16:9");
    assert!(vyber_pozadia(&p, &["/dobre.jpg".into(), "/fullhd.jpg".into(), "/uzke.jpg".into()]).is_none());
    assert!(adresa_obrazkov(true, 42).ends_with("/3/tv/42/images?include_image_language=null"));
    assert_eq!(meno_suboru(false, 603, "/abc.jpg").as_deref(), Some("tmdb-f-603-abc.jpg"));
    assert_eq!(meno_suboru(true, 7, "/x_Y-1.jpg").as_deref(), Some("tmdb-s-7-x_Y-1.jpg"));
    assert!(meno_suboru(true, 1, "/../x.jpg").is_none() && meno_suboru(true, 1, "/x.png").is_none());
    assert!(je_meno_pozadia("tmdb-s-7-x_Y-1.jpg") && !je_meno_pozadia("tmdb-../x.jpg"));
    assert!(
        !je_meno_pozadia("tmdb-x-1-a.jpg")
            && !je_meno_pozadia("tmdb-f--a.jpg")
            && !je_meno_pozadia("stav.txt")
    );
}

/// **Hľadanie:** bez TMDB id jedno hľadanie podľa názvu a roka; výsledok sa zapamätá (prežije reštart – súbor
/// priebehu); „nenašlo sa“ sa nehľadá znova skôr ako o 30 dní.
#[cfg_attr(target_family = "wasm", ignore = "WASI – súbory v dočasnom priečinku")]
#[test]
fn h483_hladanie_raz_a_zapamatat() {
    let dir = priecinok("hladanie");
    let k = vec![titul("s3-x", "Vymyslený príbeh", false, Some(1999), None)];
    let a = adresa_hladania(&k[0]);
    assert!(
        a.contains("/search/movie?query=Vymyslen%C3%BD%20pr%C3%ADbeh") && a.contains("&year=1999"),
        "{a}"
    );
    let mut st = Falosny::novy(|a| {
        if a.contains("/search/") { (200, br#"{"results":[]}"#.to_vec(), None) } else { panic!("{a}") }
    });
    let mut z = zberac(100 << 30);
    let t0 = Instant::now();
    assert_eq!(z.krok(t0, 20_000, &k, KLUC, &mut otvor_v(&dir), &mut st), PoKroku::Hotovo);
    assert_eq!(st.adresy.len(), 1);
    // reštart: priebeh z karty – do 30 dní nič
    let mut z = zberac(100 << 30);
    let t = t0 + Duration::from_secs(1000);
    assert_eq!(z.krok(t, 20_029, &k, KLUC, &mut otvor_v(&dir), &mut st), PoKroku::NicNaPraci);
    assert_eq!(st.adresy.len(), 1);
    // po 30 dňoch znova jedno hľadanie – nájde sa; id sa zapamätá, potom obrázky
    let mut st = dobry_server(jpeg(32, 18));
    assert_eq!(z.krok(t + KROK_KAZDYCH, 20_030, &k, KLUC, &mut otvor_v(&dir), &mut st), PoKroku::Hotovo);
    assert_eq!(z.stav.tituly["s3-x"].tmdb, Some(77));
    assert_eq!(st.adresy.len(), 3, "hľadanie, obrázky, obrázok");
    let s = Stav::z_textu(&std::fs::read_to_string(dir.join(SUBOR_STAVU)).unwrap());
    assert_eq!(s, z.stav, "priebeh na karte");
    let _ = std::fs::remove_dir_all(&dir);
}

/// **429:** `Retry-After` (inak 15 min); 3× za hodinu → pauza 6 h; chyba siete 5 min → 1 h; po ústupe bez
/// požiadavky.
#[cfg_attr(target_family = "wasm", ignore = "WASI – súbory v dočasnom priečinku")]
#[test]
fn h483_ustup_pri_429_a_chybe() {
    let dir = priecinok("429");
    let k: Vec<Titul> =
        (0..5).map(|i| titul(&format!("s3-{i}"), "Vymyslený", false, None, Some(i + 1))).collect();
    let ra = std::rc::Rc::new(std::cell::Cell::new(Some(Duration::from_secs(1200))));
    let r2 = ra.clone();
    let mut st = Falosny::novy(move |_| (429, Vec::new(), r2.get()));
    let mut z = zberac(100 << 30);
    let mut t = Instant::now();
    assert_eq!(
        z.krok(t, 20_000, &k, KLUC, &mut otvor_v(&dir), &mut st),
        PoKroku::Chyba(Duration::from_secs(1200))
    );
    let n = st.adresy.len();
    assert!(matches!(
        z.krok(t + Duration::from_secs(600), 20_000, &k, KLUC, &mut otvor_v(&dir), &mut st),
        PoKroku::Cakaj(_)
    ));
    assert_eq!(st.adresy.len(), n, "počas ústupu nič");
    ra.set(None);
    t += Duration::from_secs(1200);
    assert_eq!(z.krok(t, 20_000, &k, KLUC, &mut otvor_v(&dir), &mut st), PoKroku::Chyba(USTUP_429));
    t += USTUP_429;
    assert_eq!(
        z.krok(t, 20_000, &k, KLUC, &mut otvor_v(&dir), &mut st),
        PoKroku::Chyba(PAUZA_PO_429),
        "3× za hodinu"
    );
    assert_eq!(z.stat.odstupy, 3);
    // sieť: 5 min, 10, 20, 40, 60, 60
    let mut tm = Tempo::default();
    let d: Vec<u64> = (0..6).map(|_| tm.chyba(t, None).as_secs() / 60).collect();
    assert_eq!(d, [5, 10, 20, 40, 60, 60]);
    tm.uspech();
    assert_eq!(tm.chyba(t, None), PRVY_USTUP);
    let _ = std::fs::remove_dir_all(&dir);
}

/// **Úložisko:** obrázok starší ako 120 dní (podmienky TMDB) preč a titul znova na rad; súbor bez záznamu preč;
/// málo voľného miesta (menej ako 2 GB) – najstaršie preč, titul odložený (nie sťahovanie dookola); plné = nič nové.
#[cfg_attr(target_family = "wasm", ignore = "WASI – súbory v dočasnom priečinku")]
#[test]
fn h483_limit_miesta_a_120_dni() {
    let dir = priecinok("miesto");
    let mut z = zberac(100 << 30);
    z.stav.den = 20_000;
    for (i, den) in [(1, 19_870u32), (2, 19_990)] {
        let m = meno_suboru(false, i, &format!("/o{i}.jpg")).unwrap();
        std::fs::write(dir.join(&m), jpeg(16, 9)).unwrap();
        z.stav.tituly.insert(
            format!("s3-{i}"),
            ZaznamTitulu { tmdb: Some(i), obrazky: vec![(m, den)], odlozene: den, ..Default::default() },
        );
    }
    // pribalený (nie vlastný) – nikdy sa nemaže
    std::fs::write(dir.join("tmdb-f-9-pribaleny.jpg"), b"x").unwrap();
    assert!(!z.udrzba(&dir, 20_000), "miesta dosť");
    assert_eq!(obrazky_v(&dir).len(), 2, "120 dní preč, pribalený ostáva");
    assert!(!dir.join(meno_suboru(false, 1, "/o1.jpg").unwrap()).exists());
    assert!(z.stav.tituly["s3-1"].obrazky.is_empty());
    let k =
        vec![titul("s3-1", "Vymyslený", false, None, Some(1)), titul("s3-2", "Iný", false, None, Some(2))];
    assert_eq!(vyber_titul(&k, &z.stav, 20_000, false, 3).map(|x| x.0.id.as_str()), Some("s3-1"));
    // málo miesta: voľných 2 GB – najstarší preč, titul odložený o 30 dní, plné
    let mut z2 = Zberac::novy(1, Box::new(|_| Some(NECHAT_VOLNE)));
    z2.stav = z.stav.clone();
    z2.nacitany = true;
    assert!(z2.udrzba(&dir, 20_000));
    let s = obrazky_v(&dir);
    assert_eq!(s.len(), 1, "vlastný najstarší preč");
    assert_eq!(s[0].0, "tmdb-f-9-pribaleny.jpg", "pribalený sa nemaže");
    assert_eq!(z2.stav.tituly["s3-2"].odlozene, 20_000);
    assert!(vyber_titul(&k, &z2.stav, 20_000, true, 1).is_none(), "plné = nič nové");
    let mut st = dobry_server(jpeg(16, 9));
    assert_eq!(z2.krok(Instant::now(), 20_000, &k, KLUC, &mut otvor_v(&dir), &mut st), PoKroku::NicNaPraci);
    assert!(st.adresy.is_empty());
    // limit počtu súborov
    const { assert!(NAJVIAC_SUBOROV == 2000 && NAJVIAC_BAJTOV == 1 << 30 && NECHAT_VOLNE == 2 << 30) };
    let _ = std::fs::remove_dir_all(&dir);
}

/// **Vrecko:** každý obrázok raz pred opakovaním (aj keď medzitým pribudnú nové – idú do nezobrazenej časti),
/// nové zamiešanie nezačne posledným; ukazovateľ a poradie prežijú reštart (text na karte).
#[test]
fn h483_vrecko_bez_opakovania() {
    let mena: Vec<String> = (0..50).map(|i| format!("{i:016x}")).collect();
    let mut v = Vrecko::nove(42);
    assert!(v.zosulad(&mena));
    let mut videne = HashSet::new();
    for _ in 0..20 {
        assert!(videne.insert(v.dalsie().unwrap()));
    }
    // pribudnú nové, zmizne jeden už zobrazený
    let mut mena2: Vec<String> = mena[1..].to_vec();
    mena2.extend((0..10).map(|i| format!("tmdb-f-{i}-x.jpg")));
    assert!(v.zosulad(&mena2));
    // reštart: z textu
    let mut v = Vrecko::z_textu(&v.na_text(), Some(&v.ukazovatel_text()), 9);
    let zvysok = mena2.iter().filter(|m| !videne.contains(*m)).count();
    for _ in 0..zvysok {
        let m = v.dalsie().unwrap();
        assert!(videne.insert(m.clone()), "opakovanie pred koncom kola: {m}");
    }
    assert!(mena2.iter().all(|m| videne.contains(m)), "každý raz");
    let posledny = v.poradie.last().cloned();
    let prvy_noveho = v.dalsie();
    assert_ne!(prvy_noveho, posledny, "nové kolo nezačne posledným");
    // iný odtlačok poradia – ukazovateľ od začiatku
    let w = Vrecko::z_textu(&v.na_text(), Some("5\t0000000000000000"), 1);
    assert_eq!(w.ukazovatel, 0);
    assert!(Vrecko::nove(1).dalsie().is_none());
}

/// **Riadok čiernej skrinky** len čísla – nikdy názov titulu, id, adresa ani kľúč.
#[cfg_attr(target_family = "wasm", ignore = "WASI – súbory v dočasnom priečinku")]
#[test]
fn h483_riadok_bez_mien() {
    let dir = priecinok("riadok");
    let k = vec![titul("s3-tajne-id", "Vymyslený Názov", true, Some(2010), Some(4242))];
    let mut st = dobry_server(jpeg(16, 9));
    let mut z = zberac(100 << 30);
    assert_eq!(z.krok(Instant::now(), 20_000, &k, KLUC, &mut otvor_v(&dir), &mut st), PoKroku::Hotovo);
    let r = z.stat.riadok();
    assert!(r.starts_with("SETRIC_POZADIA_TMDB stiahnute=1 na_karte=1 mb=0 chyby=0"), "{r}");
    for zakazane in ["tajne", "Vymysl", "4242", "tmdb.org", KLUC, "http"] {
        assert!(!r.contains(zakazane), "{r}");
    }
    assert!(!format!("{:?}", k[0]).contains("Vymysl") && !format!("{:?}", k[0]).contains("tajne"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// **Šetrič:** pozadia z TMDB (len tituly z katalógu – OK otvorí detail podľa id Kinovne), poradie z vrecka – každý
/// raz, kým neprejdú všetky; vrecko na karte; zberač prijme pozadie zo zberača (H484) cez [`prijmi`].
#[cfg_attr(target_family = "wasm", ignore = "WASI – súbory v dočasnom priečinku")]
#[test]
fn h483_setric_berie_pozadia_tmdb_vreckom() {
    use crate::setric_album::ZdrojAlbumu;
    let dir = priecinok("setric");
    let katalog: Vec<Titul> = (0..12)
        .map(|i| titul(&format!("s3-{i}"), &format!("Vymyslený {i}"), false, Some(2000), Some(i + 1)))
        .collect();
    let mut st = dobry_server(jpeg(32, 18));
    let mut z = zberac(100 << 30);
    let mut t = Instant::now();
    for _ in 0..12 {
        assert_eq!(z.krok(t, 20_000, &katalog, KLUC, &mut otvor_v(&dir), &mut st), PoKroku::Hotovo);
        t += KROK_KAZDYCH;
    }
    // titul s3-11 už v katalógu nie je – jeho obrázok šetrič neukáže
    let mut kat2 = katalog.clone();
    kat2.pop();
    let zdroj = crate::setric_filmy::ZdrojFilmov::novy(
        Box::new(Vec::new),
        Box::new(|z| vec![false; z.len()]),
        Box::new(|_| None),
        Box::new(|_| {}),
    )
    .s_tmdb(PozadiaPreSetric::v_priecinku(dir.clone(), kat2));
    let zoz = zdroj.zoznam().unwrap();
    assert_eq!(zoz.fotky.len(), 11);
    let mut videne = HashSet::new();
    for _ in 0..11 {
        let i = zdroj.dalsi_index(11).unwrap();
        assert!(videne.insert(i), "bez opakovania");
        let f = &zoz.fotky[i];
        assert_eq!(zdroj.citaj(f).unwrap(), jpeg(32, 18));
        let n = zdroj.film(f).unwrap();
        assert!(n.id.as_deref().is_some_and(|id| id.starts_with("s3-")), "OK → detail titulu Kinovne");
    }
    zdroj.koniec();
    assert!(dir.join(SUBOR_VRECKA).exists() && dir.join(SUBOR_UKAZOVATELA).exists());
    // H484: prijaté pozadie – zapíše ho vlákno zberača pri kroku
    assert!(!prijmi(PrijatePozadie {
        id_s3: "s3-0".into(),
        serial: false,
        tmdb: 1,
        meno: "../x.jpg".into(),
        data: jpeg(8, 8)
    }));
    assert!(prijmi(PrijatePozadie {
        id_s3: "s3-0".into(),
        serial: false,
        tmdb: 1,
        meno: "tmdb-f-1-zberac.jpg".into(),
        data: jpeg(8, 8),
    }));
    let _ = z.krok(t, 20_000, &katalog, KLUC, &mut otvor_v(&dir), &mut st);
    assert!(dir.join("tmdb-f-1-zberac.jpg").exists());
    assert!(z.stav.tituly["s3-0"].obrazky.iter().any(|(m, _)| m == "tmdb-f-1-zberac.jpg"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// **Zdroje (rozhodnutie vlastníka 27. 12. 17:50):** pribalené, zberač, TMDB len pri `setric_pozadia_sama=ano`
/// (predvolene nie); Kinovňa medzi zdrojmi šetriča nie je.
#[test]
fn h483_zdroje_predvolene_nic_samo() {
    assert_eq!(PORADIE_ZDROJOV, [ZdrojPozadia::Pribalene, ZdrojPozadia::Zberac, ZdrojPozadia::Tmdb]);
    assert!(!ZdrojPozadia::Tmdb.povoleny(false), "predvolene krabička z TMDB nič");
    assert!(ZdrojPozadia::Tmdb.povoleny(true));
    assert!(ZdrojPozadia::Pribalene.povoleny(false) && ZdrojPozadia::Zberac.povoleny(false));
    assert_eq!(ZdrojPozadia::Tmdb.denny_limit(), Some(100));
    assert_eq!(ZdrojPozadia::Tmdb.odstup(), Duration::from_secs(90));
    assert_eq!(ZdrojPozadia::Pribalene.denny_limit(), None);
    let n = sklenik_karta::NastavenieZariadenia::z_textu("").0;
    assert_eq!(n.setric_pozadia_sama, None, "predvolené nie");
}

/// **Pribalené pozadia** (`ZOZNAM.TXT` vo formáte zberača H484): šetrič ich ukáže **všetky, každé raz** pred
/// opakovaním, bez jedinej požiadavky na sieť (Kinovňa ani TMDB – obrázky len z karty); OK otvorí detail, ak je id
/// položky známe; titul z katalógu má prednosť (názov servera), inak z riadku; obrázok starší ako 120 dní sa neukáže;
/// súbor, ktorý na karte nie je, a neplatný riadok sa vynechajú.
#[cfg_attr(target_family = "wasm", ignore = "WASI – súbory v dočasnom priečinku")]
#[test]
fn h483_pribalene_vsetky_bez_opakovania() {
    use crate::setric_album::ZdrojAlbumu;
    assert_eq!(den_z_datumu("1970-01-01"), Some(0));
    assert_eq!(den_z_datumu("2000-01-01"), Some(10_957));
    assert_eq!(den_z_datumu("2000-03-01"), Some(11_017));
    assert!(den_z_datumu("2000-13-01").is_none() && den_z_datumu("x").is_none());
    let dir = priecinok("pribalene");
    let mut zoznam = String::from("# poznámka\r\n");
    for i in 0..30u64 {
        let m = format!("tmdb-f-{}-p{i}.jpg", 100 + i);
        std::fs::write(dir.join(&m), jpeg(16, 9)).unwrap();
        let id = if i == 0 { String::new() } else { format!("s3-p{i}") };
        zoznam += &format!(
            "{m}|film|{}|{id}|2001|Vymyslený {i}||2026-12-01|{}|/p{i}.jpg|123|k\r\n",
            100 + i,
            "0".repeat(64)
        );
    }
    // starý (TMDB 6 mesiacov), chýbajúci súbor, neplatné meno
    std::fs::write(dir.join("tmdb-s-5-stary.jpg"), jpeg(16, 9)).unwrap();
    zoznam += "tmdb-s-5-stary.jpg|serial|5|s3-st|2001|Starý||2026-01-01|x|/stary.jpg|1|k\r\n";
    zoznam += "tmdb-f-6-nie.jpg|film|6|s3-n|2001|Nie je||2026-12-01|x|/nie.jpg|1|k\r\n";
    zoznam += "../zly.jpg|film|7|s3-z|2001|Zlý||2026-12-01|x|/z.jpg|1|k\r\n";
    std::fs::write(dir.join(ZOZNAM), &zoznam).unwrap();
    assert_eq!(zoznam_pribalenych(&zoznam).len(), 32, "neplatné meno preč");
    // katalóg pozná s3-p1 pod iným (serverovým) názvom
    let katalog = vec![titul("s3-p1", "Názov servera", false, Some(2001), Some(101))];
    let dnes = den_z_datumu("2026-12-27");
    let v = zoznam_v(&dir, &katalog, dnes);
    assert_eq!(v.len(), 30, "starý a chýbajúci nie");
    assert!(v.iter().any(|(_, t)| t.nazov == "Názov servera"), "titul z katalógu");
    assert_eq!(zoznam_v(&dir, &katalog, None).len(), 31, "bez času zo siete sa vek neposudzuje");
    // šetrič: žiadne obrázky Kinovne (na_karte nič, čítanie z pamäte plagátov nikdy), každý raz
    let zdroj = crate::setric_filmy::ZdrojFilmov::novy(
        Box::new(Vec::new),
        Box::new(|z| vec![false; z.len()]),
        Box::new(|_| panic!("šetrič nesmie čítať plagáty Kinovne")),
        Box::new(|_| {}),
    )
    .s_tmdb(PozadiaPreSetric::v_priecinku(dir.clone(), katalog));
    let zoz = zdroj.zoznam().unwrap();
    assert_eq!(zoz.fotky.len(), 31);
    let mut videne = HashSet::new();
    let mut bez_id = 0;
    for _ in 0..31 {
        let i = zdroj.dalsi_index(31).unwrap();
        assert!(videne.insert(i), "bez opakovania");
        assert_eq!(zdroj.citaj(&zoz.fotky[i]).unwrap(), jpeg(16, 9));
        if zdroj.film(&zoz.fotky[i]).unwrap().id.is_none() {
            bez_id += 1;
        }
    }
    assert_eq!(bez_id, 1, "OK otvorí detail len so známym id");
    // ďalšie kolo – znova všetky
    let mut kolo2 = HashSet::new();
    for _ in 0..31 {
        assert!(kolo2.insert(zdroj.dalsi_index(31).unwrap()));
    }
    // reštart: ukazovateľ z karty – pokračuje bez opakovania (zapísaný na konci šetriča)
    zdroj.dalsi_index(31).unwrap();
    zdroj.koniec();
    let u = std::fs::read_to_string(dir.join(SUBOR_UKAZOVATELA)).unwrap();
    assert!(u.starts_with("1\t"), "{u}");
    let _ = std::fs::remove_dir_all(&dir);
}

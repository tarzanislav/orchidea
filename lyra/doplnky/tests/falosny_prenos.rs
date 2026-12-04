//! Klient doplnkov proti **falošnému prenosu** – pevné odpovede JSON napísané podľa popisu protokolu doplnkov
//! (manifest s krátkym aj dlhým zápisom zdrojov, katalógy s hľadaním a stránkami, podrobnosti seriálu s dielmi,
//! prúdy každého druhu – prehrá sa len HTTP(S), titulky), presmerovania, odpovede 404 a 500, strop veľkosti,
//! poškodený JSON a skúška náhodnými odpoveďami. Bez siete a bez vlákien – beží aj vo WebAssembly. Skutočný
//! doplnok sa v CI nikdy nevolá; adresy sú len na `doplnok.example`.

use std::io::Cursor;
use std::sync::{Arc, Mutex};

use lyra_doplnky::typy::{rozober_katalog, rozober_meta, rozober_prudy, rozober_zoznam_titulkov};
use lyra_doplnky::{
    AdresaDoplnku, Chyba, DruhPrudu, DruhZdroja, Klient, Manifest, Nepodporovane, Odpoved, PametDoplnkov,
    ParametreTitulkov, Podpora, Prenos, Zbierka, ZiadostKatalogu,
};
use orchidea_siet::http::{self, Hlavicka, Url};

// ------------------------------------------------------------------------------------------ falošný prenos

/// Pevná odpoveď: stav, polia hlavičky (mená malými písmenami), telo; alebo chyba siete.
#[derive(Clone)]
enum Pevna {
    Odpoved(u16, Vec<(String, String)>, Vec<u8>),
    ChybaSiete,
}

#[derive(Default)]
struct Stav {
    odpovede: Vec<(String, Pevna)>,
    /// (adresa, pole `Accept`) v poradí požiadaviek
    ziadosti: Vec<(String, String)>,
}

/// Falošný prenos – klon zdieľa stav (klient ho dostane v `Box`, skúška ho číta).
#[derive(Clone, Default)]
struct Falosny(Arc<Mutex<Stav>>);

impl Falosny {
    fn odpovedz(&self, url: &str, stav: u16, telo: impl Into<Vec<u8>>) {
        self.0.lock().unwrap().odpovede.push((url.into(), Pevna::Odpoved(stav, Vec::new(), telo.into())));
    }

    fn presmeruj(&self, url: &str, stav: u16, kam: &str) {
        let p = Pevna::Odpoved(stav, vec![("location".into(), kam.into())], Vec::new());
        self.0.lock().unwrap().odpovede.push((url.into(), p));
    }

    fn zlyhaj(&self, url: &str) {
        self.0.lock().unwrap().odpovede.push((url.into(), Pevna::ChybaSiete));
    }

    fn ziadosti(&self) -> Vec<String> {
        self.0.lock().unwrap().ziadosti.iter().map(|(u, _)| u.clone()).collect()
    }

    fn vycisti(&self) {
        self.0.lock().unwrap().ziadosti.clear();
    }
}

impl Prenos for Falosny {
    fn posli(&mut self, url: &Url, polia: &[(&str, &str)]) -> Result<Odpoved, Chyba> {
        let u = url.to_string();
        let mut s = self.0.lock().unwrap();
        let prijima = polia.iter().find(|(k, _)| k.eq_ignore_ascii_case("accept")).map(|(_, v)| *v);
        s.ziadosti.push((u.clone(), prijima.unwrap_or_default().to_string()));
        let pevna = s.odpovede.iter().rev().find(|(a, _)| *a == u).map(|(_, p)| p.clone());
        match pevna {
            Some(Pevna::Odpoved(stav, polia, telo)) => Ok(Odpoved {
                hlavicka: Hlavicka { stav, dovod: String::new(), polia },
                telo: Box::new(Cursor::new(telo)),
            }),
            Some(Pevna::ChybaSiete) => Err(Chyba::Siet {
                chyba: http::Chyba::Spojenie(std::io::Error::new(
                    std::io::ErrorKind::ConnectionReset,
                    "reset",
                )),
                odoslane: true,
            }),
            None => Ok(Odpoved {
                hlavicka: Hlavicka { stav: 404, dovod: String::new(), polia: Vec::new() },
                telo: Box::new(Cursor::new(Vec::new())),
            }),
        }
    }
}

// ------------------------------------------------------------------------------------------ pevné odpovede

const FILMY: &str = "https://doplnok.example/token-a1b2c3/manifest.json";
const FILMY_ZAKLAD: &str = "https://doplnok.example/token-a1b2c3";
const TITULKY: &str = "https://titulky.doplnok.example/manifest.json";
const P2P: &str = "https://p2p.doplnok.example/manifest.json";

/// Filmy a seriály: krátke zdroje `catalog`, `meta` (predpony manifestu `dp:`), dlhý `stream` (`tt`, `dp:`).
const MANIFEST_FILMY: &str = r#"{
  "id": "example.doplnok.filmy", "version": "1.4.0", "name": "Skúšobné filmy",
  "description": "Skúšobný doplnok podľa popisu protokolu",
  "resources": ["catalog", "meta", {"name": "stream", "types": ["movie", "series"], "idPrefixes": ["tt", "dp:"]}],
  "types": ["movie", "series"],
  "idPrefixes": ["dp:"],
  "catalogs": [
    {"type": "movie", "id": "najnovsie", "name": "Najnovšie",
     "extra": [{"name": "skip"}, {"name": "genre", "options": ["Dráma", "Komédia"], "isRequired": false}]},
    {"type": "series", "id": "serialy", "name": "Seriály", "extra": [{"name": "search"}, {"name": "skip"}]},
    {"type": "movie", "id": "hladaj", "name": "Hľadanie filmov", "extra": [{"name": "search", "isRequired": true}]}
  ],
  "behaviorHints": {"configurable": true, "configurationRequired": false},
  "config": [{"key": "token", "type": "password", "required": true}],
  "neznamePole": {"a": [1, 2, 3]}
}"#;

const MANIFEST_TITULKY: &str = r#"{"id":"example.doplnok.titulky","version":"0.3.1","name":"Titulky",
  "description":"titulky","resources":["subtitles"],"types":["movie","series"],"catalogs":[]}"#;

const MANIFEST_P2P: &str = r#"{"id":"example.doplnok.p2p","version":"2.0.0","name":"P2P","description":"torrenty",
  "resources":[{"name":"stream","types":["movie","series"],"idPrefixes":["tt"]}],"types":["movie","series"],
  "catalogs":[],"behaviorHints":{"p2p":true}}"#;

fn strana(od: usize, pocet: usize) -> String {
    let m: Vec<String> = (od..od + pocet)
        .map(|i| {
            format!(
                r#"{{"id":"dp:film{i}","type":"movie","name":"Film {i}","poster":"https://obrazky.doplnok.example/{i}.jpg","releaseInfo":"20{:02}"}}"#,
                i % 30
            )
        })
        .collect();
    format!(r#"{{"metas":[{}],"cacheMaxAge":600}}"#, m.join(","))
}

const META_SERIAL: &str = r#"{"meta":{
  "id": "dp:serial1", "type": "series", "name": "Skúšobný seriál", "releaseInfo": "2020-",
  "poster": "https://obrazky.doplnok.example/s.jpg", "background": "https://obrazky.doplnok.example/s-pozadie.jpg",
  "genres": ["Dráma"], "cast": ["A. B."], "director": ["C. D."], "runtime": "45m", "imdbRating": "7.9",
  "videos": [
    {"id": "dp:serial1:2:1", "title": "Druhá séria", "season": 2, "episode": 1, "released": "2021-03-01T20:00:00.000Z"},
    {"id": "dp:serial1:1:2", "title": "Druhý diel", "season": 1, "episode": 2, "released": "2020-01-08T20:00:00.000Z",
     "overview": "Pokračovanie.", "thumbnail": "https://obrazky.doplnok.example/1-2.jpg"},
    {"id": "dp:serial1:1:1", "title": "Prvý diel", "season": 1, "episode": 1, "released": "2020-01-01T20:00:00.000Z"},
    {"id": "dp:serial1:2:2", "title": "Ešte bez dátumu", "season": "2", "episode": "2"},
    {"title": "bez id"}
  ],
  "behaviorHints": {"defaultVideoId": null}
}}"#;

const PRUDY_FILMY: &str = r#"{"streams":[
  {"name":"1080p","description":"Film 1080p (MKV)","url":"https://cdn.doplnok.example/f/tt1254207.mkv?podpis=tajne123",
   "behaviorHints":{"notWebReady":true,"bingeGroup":"filmy-1080p","filename":"Film.2008.1080p.mkv","videoSize":2147483648,
     "videoHash":"8e245d9679d31e12","proxyHeaders":{"request":{"User-Agent":"LYRA","Authorization":"Bearer tajne456"}}},
   "subtitles":[{"id":"v1","url":"https://cdn.doplnok.example/f/tt1254207.slo.srt","lang":"slo"}]},
  {"name":"720p","url":"http://192.168.1.20:8080/f/tt1254207.mp4"},
  {"name":"Torrent","infoHash":"0123456789abcdef0123456789abcdef01234567","fileIdx":1},
  {"name":"Trailer","ytId":"aqz-KE-bpKQ"},
  {"name":"Inde","externalUrl":"https://stranka.doplnok.example/film/tt1254207"}
]}"#;

const PRUDY_P2P: &str = r#"{"streams":[
  {"name":"P2P 4K","infoHash":"fedcba9876543210fedcba9876543210fedcba98","fileIdx":0,"sources":["dht:fedcba"]},
  {"name":"Prúd na toto zariadenie","url":"http://127.0.0.1:8080/prud/0"}
]}"#;

const TITULKY_FILM: &str = r#"{"subtitles":[
  {"id":"t1","url":"https://titulky.doplnok.example/t/1.srt","lang":"slo","label":"Slovensky"},
  {"id":"t2","url":"https://titulky.doplnok.example/t/2.vtt","lang":"cze"},
  {"id":"t3","lang":"eng"}
],"cacheMaxAge":86400}"#;

fn pripravene() -> (Falosny, Klient, Zbierka) {
    let f = Falosny::default();
    f.odpovedz(FILMY, 200, MANIFEST_FILMY);
    f.odpovedz(TITULKY, 200, MANIFEST_TITULKY);
    f.odpovedz(P2P, 200, MANIFEST_P2P);
    let mut k = Klient::novy(Box::new(f.clone()));
    let mut z = Zbierka::nova();
    assert_eq!(k.pridaj(&mut z, FILMY).unwrap(), 0);
    assert_eq!(k.pridaj(&mut z, TITULKY).unwrap(), 1);
    assert_eq!(k.pridaj(&mut z, P2P).unwrap(), 2);
    f.vycisti();
    (f, k, z)
}

// ---------------------------------------------------------------------------------------------- skúšky

#[test]
fn pridanie_doplnkov_a_ulozenie_zbierky() {
    let (f, mut k, mut z) = pripravene();
    let m = &z.doplnok(0).unwrap().manifest;
    assert_eq!(m.id, "example.doplnok.filmy");
    assert_eq!(m.katalogy.len(), 3);
    assert!(m.napovedy.nastavitelny);
    assert!(m.upozornenia.is_empty(), "{:?}", m.upozornenia);
    assert!(z.doplnok(2).unwrap().manifest.napovedy.p2p);
    // tá istá adresa sa znova nesťahuje
    assert!(matches!(k.pridaj(&mut z, FILMY), Err(Chyba::Zbierka(_))));
    assert!(f.ziadosti().is_empty());
    // uloženie a načítanie – výber doplnkov ostane
    let mut u = PametDoplnkov::nova();
    z.uloz(&mut u).unwrap();
    let n = Zbierka::nacitaj(&mut u).unwrap();
    assert_eq!(n.len(), 3);
    for (druh, typ, id) in [
        (DruhZdroja::Meta, "series", "dp:serial1"),
        (DruhZdroja::Prudy, "movie", "tt1254207"),
        (DruhZdroja::Titulky, "movie", "tt1254207"),
    ] {
        assert_eq!(n.pre_ziadost(druh, typ, id), z.pre_ziadost(druh, typ, id));
    }
    // Debug a súhrn bez tokenu v ceste
    let d = format!("{z:?} {n:?} {k:?} {}", z.suhrn());
    assert!(!d.contains("token-a1b2c3") && !d.contains("Skúšobné filmy"), "{d}");
    assert!(d.contains("doplnok.example #"), "{d}");
}

#[test]
fn neplatne_manifesty_sa_do_zbierky_nedostanu() {
    let f = Falosny::default();
    let mut k = Klient::novy(Box::new(f.clone()));
    let mut z = Zbierka::nova();
    f.odpovedz("https://doplnok.example/zly1/manifest.json", 200, r#"{"id":"x","name":"X"}"#);
    f.odpovedz("https://doplnok.example/zly2/manifest.json", 200, r#"{"id":"x","name":"#);
    f.odpovedz("https://doplnok.example/zly3/manifest.json", 200, "[1,2,3]");
    f.odpovedz("https://doplnok.example/zly4/manifest.json", 500, "chyba");
    assert!(matches!(
        k.pridaj(&mut z, "https://doplnok.example/zly1/manifest.json"),
        Err(Chyba::Manifest(_))
    ));
    assert!(matches!(k.pridaj(&mut z, "https://doplnok.example/zly2/manifest.json"), Err(Chyba::Odpoved(_))));
    assert!(matches!(
        k.pridaj(&mut z, "https://doplnok.example/zly3/manifest.json"),
        Err(Chyba::Manifest(_))
    ));
    assert!(matches!(k.pridaj(&mut z, "https://doplnok.example/zly4/manifest.json"), Err(Chyba::Stav(500))));
    assert!(matches!(
        k.pridaj(&mut z, "https://doplnok.example/nie/je/manifest.json"),
        Err(Chyba::Stav(404))
    ));
    assert!(matches!(k.pridaj(&mut z, "ipfs://bafy/manifest.json"), Err(Chyba::Adresa(_))));
    assert!(matches!(k.pridaj(&mut z, "https://doplnok.example/v1"), Err(Chyba::Adresa(_))));
    assert!(z.is_empty());
    // na neplatnú adresu nejde žiadna požiadavka
    assert_eq!(f.ziadosti().len(), 5);
}

#[test]
fn katalog_prehlad_zaner_a_strany() {
    let (f, mut k, z) = pripravene();
    f.odpovedz(&format!("{FILMY_ZAKLAD}/catalog/movie/najnovsie.json"), 200, strana(0, 100));
    f.odpovedz(&format!("{FILMY_ZAKLAD}/catalog/movie/najnovsie/skip=100.json"), 200, strana(100, 3));
    f.odpovedz(&format!("{FILMY_ZAKLAD}/catalog/movie/najnovsie/genre=Kom%C3%A9dia.json"), 200, strana(7, 2));
    let prehlad: Vec<(usize, String)> =
        z.katalogy_prehladu(Some("movie")).iter().map(|(i, k)| (*i, k.id.clone())).collect();
    assert_eq!(prehlad, [(0, "najnovsie".to_string())]);
    let d = z.doplnok(0).unwrap();
    let def = d.manifest.katalog("movie", "najnovsie").unwrap();
    let mut ziadost = ZiadostKatalogu::prehlad(def);
    let mut vsetky = Vec::new();
    loop {
        let s = k.katalog(d, &ziadost).unwrap();
        assert_eq!(s.uchovat_s, Some(600));
        vsetky.extend(s.polozky.iter().map(|p| p.id.clone()));
        match ziadost.dalsia(def, &s) {
            Some(dalsia) => ziadost = dalsia,
            None => break,
        }
    }
    assert_eq!(vsetky.len(), 103);
    assert_eq!(vsetky[102], "dp:film102");
    let zaner = ZiadostKatalogu { zanre: vec!["Komédia".into()], ..ZiadostKatalogu::prehlad(def) };
    assert_eq!(k.katalog(d, &zaner).unwrap().polozky[0].nazov, "Film 7");
    // žáner mimo možností a neznámy katalóg – bez siete
    f.vycisti();
    let zly = ZiadostKatalogu { zanre: vec!["Horor".into()], ..ZiadostKatalogu::prehlad(def) };
    assert!(matches!(k.katalog(d, &zly), Err(Chyba::Nepodporovane(_))));
    let iny = ZiadostKatalogu { id: "neexistuje".into(), ..ZiadostKatalogu::prehlad(def) };
    assert!(matches!(k.katalog(d, &iny), Err(Chyba::Nepodporovane(_))));
    assert!(f.ziadosti().is_empty());
}

#[test]
fn hladanie_vo_vsetkych_katalogoch() {
    let (f, mut k, z) = pripravene();
    f.odpovedz(
        &format!("{FILMY_ZAKLAD}/catalog/series/serialy/search=hra%20o%20tr%C3%B3ny%20%26%20sp.json"),
        200,
        r#"{"metas":[{"id":"dp:serial1","type":"series","name":"Skúšobný seriál","poster":"https://obrazky.doplnok.example/s.jpg"}]}"#,
    );
    f.odpovedz(
        &format!("{FILMY_ZAKLAD}/catalog/movie/hladaj/search=hra%20o%20tr%C3%B3ny%20%26%20sp.json"),
        503,
        "",
    );
    let v = k.hladaj(&z, "hra o tróny & sp", None);
    assert_eq!(v.polozky.len(), 1);
    assert_eq!(v.polozky[0].0, 0);
    assert_eq!(v.polozky[0].1.id_katalogu, "serialy");
    assert_eq!(v.polozky[0].1.strana.polozky[0].id, "dp:serial1");
    assert_eq!(v.chyby.len(), 1);
    assert!(v.chyby[0].1.docasna());
    assert_eq!(f.ziadosti().len(), 2);
    // len filmy
    f.vycisti();
    let v = k.hladaj(&z, "x", Some("movie"));
    assert_eq!(f.ziadosti(), [format!("{FILMY_ZAKLAD}/catalog/movie/hladaj/search=x.json")]);
    assert_eq!(v.polozky.len(), 1);
    assert!(v.polozky[0].1.strana.polozky.is_empty());
}

#[test]
fn serial_s_dielmi_a_prudy_dielu() {
    let (f, mut k, z) = pripravene();
    f.odpovedz(&format!("{FILMY_ZAKLAD}/meta/series/dp:serial1.json"), 200, META_SERIAL);
    let v = k.meta_zo_zbierky(&z, "series", "dp:serial1");
    assert!(v.chyby.is_empty());
    let (i, m) = &v.polozky[0];
    assert_eq!(*i, 0);
    assert_eq!(m.nazov, "Skúšobný seriál");
    assert_eq!(m.videa.len(), 4);
    assert_eq!(m.serie(), [1, 2]);
    let s1: Vec<&str> = m.diely(1).iter().map(|v| v.nazov.as_str()).collect();
    assert_eq!(s1, ["Prvý diel", "Druhý diel"]);
    let s2 = m.diely(2);
    assert_eq!(s2[1].epizoda, Some(2));
    assert_eq!(s2[1].vydane, None);
    assert_eq!(m.diely(1)[1].prehlad.as_deref(), Some("Pokračovanie."));
    assert_eq!(m.id_prudov(), None, "seriál – treba vybrať diel");
    assert_eq!((m.reziseri.as_slice(), m.dlzka.as_deref()), (&["C. D.".to_string()][..], Some("45m")));
    // prúdy dielu: len doplnok filmov (P2P má len predponu tt)
    f.odpovedz(&format!("{FILMY_ZAKLAD}/stream/series/dp:serial1:1:2.json"), 200, PRUDY_FILMY);
    f.vycisti();
    let p = k.prudy_zo_zbierky(&z, "series", &m.diely(1)[1].id);
    assert_eq!(f.ziadosti(), [format!("{FILMY_ZAKLAD}/stream/series/dp:serial1:1:2.json")]);
    assert_eq!(p.polozky.len(), 5);
    assert!(p.chyby.is_empty());
    // podrobnosti, ktoré doplnok nepozná (404 aj prázdny objekt)
    f.odpovedz(&format!("{FILMY_ZAKLAD}/meta/series/dp:nic.json"), 200, r#"{"meta":{}}"#);
    let v = k.meta_zo_zbierky(&z, "series", "dp:nic");
    assert!(v.polozky.is_empty() && v.chyby.is_empty());
    let v = k.meta_zo_zbierky(&z, "series", "dp:404");
    assert!(v.polozky.is_empty() && v.chyby.is_empty());
    // identifikátor bez predpony dp: – doplnok sa ani neopýta
    f.vycisti();
    assert!(k.meta_zo_zbierky(&z, "series", "tt0944947").polozky.is_empty());
    assert!(f.ziadosti().is_empty());
    assert!(matches!(k.meta(z.doplnok(0).unwrap(), "series", "tt0944947"), Err(Chyba::Nepodporovane(_))));
}

#[test]
fn prudy_filmu_len_http_a_titulky() {
    let (f, mut k, z) = pripravene();
    f.odpovedz(&format!("{FILMY_ZAKLAD}/stream/movie/tt1254207.json"), 200, PRUDY_FILMY);
    f.odpovedz("https://p2p.doplnok.example/stream/movie/tt1254207.json", 200, PRUDY_P2P);
    let v = k.prudy_zo_zbierky(&z, "movie", "tt1254207");
    assert!(v.chyby.is_empty());
    assert_eq!(v.polozky.len(), 7);
    let prehratelne: Vec<(usize, &str)> = v
        .polozky
        .iter()
        .filter(|(_, p)| p.prehratelny())
        .map(|(i, p)| (*i, p.nazov.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(prehratelne, [(0, "1080p"), (0, "720p")]);
    for (_, p) in &v.polozky {
        assert_eq!(p.prehratelny(), p.adresa().is_some());
        if p.druh == DruhPrudu::Torrent {
            assert_eq!(p.podpora, Podpora::Nepodporovany(Nepodporovane::Torrent));
        }
    }
    // P2P: torrent aj prúd na toto zariadenie – nič na prehratie
    assert!(v.polozky.iter().filter(|(i, _)| *i == 2).all(|(_, p)| !p.prehratelny()));
    let miestny = &v.polozky[6].1;
    assert_eq!(miestny.podpora, Podpora::Nepodporovany(Nepodporovane::MiestnaAdresa));
    let (_, najlepsi) = &v.polozky[0];
    let adresa = najlepsi.adresa().unwrap();
    assert_eq!(adresa.hostitel, "cdn.doplnok.example");
    assert!(adresa.cesta.ends_with("?podpis=tajne123"));
    assert_eq!(
        najlepsi.napovedy.hlavicky.polia(),
        [("User-Agent", "LYRA"), ("Authorization", "Bearer tajne456")]
    );
    assert!(najlepsi.napovedy.nie_pre_web);
    assert_eq!(najlepsi.titulky.len(), 1);
    assert!(najlepsi.titulky[0].adresa().is_some());
    assert_eq!(v.polozky[4].1.externa_adresa(), Some("https://stranka.doplnok.example/film/tt1254207"));
    let d = format!("{v:?}");
    for tajne in ["tajne123", "tajne456", "LYRA", "0123456789abcdef", "stranka.doplnok"] {
        assert!(!d.contains(tajne), "{tajne}: {d}");
    }
    // titulky s parametrami z prúdu (len so súhlasom – tu skúška tvaru)
    let p = ParametreTitulkov::z_prudu(najlepsi);
    let cesta = "https://titulky.doplnok.example/subtitles/movie/tt1254207/videoHash=8e245d9679d31e12&videoSize=2147483648&filename=Film.2008.1080p.mkv.json";
    f.odpovedz(cesta, 200, TITULKY_FILM);
    f.vycisti();
    let t = k.titulky_zo_zbierky(&z, "movie", "tt1254207", &p);
    assert_eq!(f.ziadosti(), [cesta]);
    let jazyky: Vec<&str> = t.polozky.iter().map(|(_, t)| t.jazyk.as_str()).collect();
    assert_eq!(jazyky, ["slo", "cze"]);
    assert_eq!(t.polozky[0].1.popis.as_deref(), Some("Slovensky"));
    // bez parametrov
    f.odpovedz("https://titulky.doplnok.example/subtitles/movie/tt1254207.json", 200, TITULKY_FILM);
    let t = k.titulky_zo_zbierky(&z, "movie", "tt1254207", &ParametreTitulkov::default());
    assert_eq!(t.polozky.len(), 2);
    // každá požiadavka chce JSON
    assert!(f.0.lock().unwrap().ziadosti.iter().all(|(_, a)| a == "application/json"));
}

#[test]
fn chyby_jedneho_doplnku_nezastavia_ostatne() {
    let (f, mut k, mut z) = pripravene();
    f.odpovedz(&format!("{FILMY_ZAKLAD}/stream/movie/tt1.json"), 500, "{}");
    f.odpovedz("https://p2p.doplnok.example/stream/movie/tt1.json", 200, PRUDY_P2P);
    let v = k.prudy_zo_zbierky(&z, "movie", "tt1");
    assert_eq!(v.polozky.len(), 2);
    assert_eq!(v.chyby.len(), 1);
    assert_eq!(v.chyby[0].0, 0);
    assert_eq!(v.chyby[0].1.stav(), Some(500));
    // chyba siete bez adresy
    f.zlyhaj(&format!("{FILMY_ZAKLAD}/stream/movie/tt2.json"));
    let v = k.prudy_zo_zbierky(&z, "movie", "tt2");
    let e = &v.chyby[0].1;
    assert!(e.docasna());
    assert!(!e.to_string().contains("token") && !format!("{e:?}").contains("token"), "{e}");
    // 404 = žiadne prúdy; poškodený JSON a nie pole = chyba, nikdy pád
    f.odpovedz(&format!("{FILMY_ZAKLAD}/stream/movie/tt3.json"), 200, "{\"streams\":[");
    f.odpovedz("https://p2p.doplnok.example/stream/movie/tt3.json", 200, r#"{"streams":{"a":1}}"#);
    let v = k.prudy_zo_zbierky(&z, "movie", "tt3");
    assert!(v.polozky.is_empty());
    assert!(v.chyby.iter().all(|(_, e)| matches!(e, Chyba::Odpoved(_))), "{:?}", v.chyby);
    let v = k.prudy_zo_zbierky(&z, "movie", "tt404");
    assert!(v.polozky.is_empty() && v.chyby.is_empty());
    // vypnutý doplnok sa nepýta
    z.zapni(2, false);
    f.vycisti();
    k.prudy_zo_zbierky(&z, "movie", "tt1");
    assert_eq!(f.ziadosti(), [format!("{FILMY_ZAKLAD}/stream/movie/tt1.json")]);
}

#[test]
fn strop_velkosti_odpovede() {
    let (f, mut k, z) = pripravene();
    k.limity.prudy = 200;
    f.odpovedz(&format!("{FILMY_ZAKLAD}/stream/movie/tt1254207.json"), 200, PRUDY_FILMY);
    let e = k.prudy(z.doplnok(0).unwrap(), "movie", "tt1254207").unwrap_err();
    assert!(matches!(e, Chyba::Odpoved(_)), "{e}");
    k.limity.manifest = 100;
    let mut z2 = Zbierka::nova();
    assert!(matches!(k.pridaj(&mut z2, FILMY), Err(Chyba::Odpoved(_))));
}

#[test]
fn presmerovania() {
    let f = Falosny::default();
    let mut k = Klient::novy(Box::new(f.clone()));
    let mut z = Zbierka::nova();
    // statický doplnok za presmerovaním na iného hostiteľa
    f.presmeruj(
        "https://doplnok.example/presun/manifest.json",
        301,
        "https://cdn.doplnok.example/d/manifest.json",
    );
    f.odpovedz("https://cdn.doplnok.example/d/manifest.json", 200, MANIFEST_TITULKY);
    k.pridaj(&mut z, "https://doplnok.example/presun/manifest.json").unwrap();
    // relatívne presmerovanie zdroja
    f.presmeruj("https://doplnok.example/presun/subtitles/movie/tt1.json", 302, "/staticke/tt1.json");
    f.odpovedz("https://doplnok.example/staticke/tt1.json", 200, TITULKY_FILM);
    let t = k.titulky(z.doplnok(0).unwrap(), "movie", "tt1", &ParametreTitulkov::default()).unwrap();
    assert_eq!(t.polozky.len(), 2);
    // z HTTPS na HTTP nie, na toto zariadenie nie, bez Location nie, slučka nie
    f.presmeruj("https://doplnok.example/a/manifest.json", 302, "http://doplnok.example/a/manifest.json");
    f.presmeruj("https://doplnok.example/b/manifest.json", 307, "https://127.0.0.1:8080/manifest.json");
    f.presmeruj("https://doplnok.example/c/manifest.json", 308, "https://[::1]/manifest.json");
    f.odpovedz("https://doplnok.example/d/manifest.json", 302, "");
    f.presmeruj("https://doplnok.example/e/manifest.json", 302, "https://doplnok.example/e/manifest.json");
    for (c, ocakavane) in [("a", "HTTPS"), ("b", "zariadenie"), ("c", "zariadenie")] {
        let e = k.pridaj(&mut z, &format!("https://doplnok.example/{c}/manifest.json")).unwrap_err();
        assert!(matches!(e, Chyba::Adresa(_)) && e.to_string().contains(ocakavane), "{c}: {e}");
    }
    assert!(matches!(k.pridaj(&mut z, "https://doplnok.example/d/manifest.json"), Err(Chyba::Stav(302))));
    let e = k.pridaj(&mut z, "https://doplnok.example/e/manifest.json").unwrap_err();
    assert!(matches!(e, Chyba::Siet { chyba: http::Chyba::PrilisVelaPresmerovani, .. }), "{e}");
    assert_eq!(z.len(), 1);
    // doplnok na tomto zariadení smie presmerovať na seba
    f.presmeruj("http://127.0.0.1:7000/manifest.json", 302, "/v2/manifest.json");
    f.odpovedz("http://127.0.0.1:7000/v2/manifest.json", 200, MANIFEST_P2P);
    k.pridaj(&mut z, "http://127.0.0.1:7000/manifest.json").unwrap();
    assert!(z.doplnok(1).unwrap().adresa().miestna());
}

#[test]
fn obnova_manifestu() {
    let (f, mut k, mut z) = pripravene();
    f.odpovedz(TITULKY, 200, MANIFEST_TITULKY.replace("0.3.1", "0.4.0"));
    k.obnov(&mut z, 1).unwrap();
    assert_eq!(z.doplnok(1).unwrap().manifest.verzia, "0.4.0");
    f.odpovedz(TITULKY, 200, "{}");
    assert!(k.obnov(&mut z, 1).is_err());
    assert_eq!(z.doplnok(1).unwrap().manifest.verzia, "0.4.0", "pri chybe ostane starý manifest");
    assert!(matches!(k.obnov(&mut z, 9), Err(Chyba::Zbierka(_))));
}

// ------------------------------------------------------------------------------- skúška náhodnými dátami

/// Generátor xorshift64* (Vigna 2016) – opakovateľný, bez cudzej knižnice.
struct Nahoda(u64);

impl Nahoda {
    fn dalsie(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn pod(&mut self, n: usize) -> usize {
        (self.dalsie() % n.max(1) as u64) as usize
    }
}

/// Pokazí text: prepíše, vloží, vymaže bajty, skráti, zopakuje úsek, vloží kúsok JSON.
fn pokaz(r: &mut Nahoda, vzor: &[u8]) -> Vec<u8> {
    const KUSKY: [&[u8]; 12] = [
        b"{",
        b"}",
        b"[",
        b"]",
        b"\"",
        b",",
        b":",
        b"null",
        b"-1e999",
        b"\\u0000",
        b"\xC3",
        b"\"url\":\"x\"",
    ];
    let mut v = vzor.to_vec();
    for _ in 0..1 + r.pod(6) {
        let i = r.pod(v.len() + 1);
        match r.pod(6) {
            0 if i < v.len() => v[i] = r.dalsie() as u8,
            1 => v.splice(i..i, KUSKY[r.pod(KUSKY.len())].iter().copied()).for_each(drop),
            2 if i < v.len() => {
                v.remove(i);
            }
            3 => v.truncate(i),
            4 if i < v.len() => {
                let k = (i + r.pod(64)).min(v.len());
                let usek = v[i..k].to_vec();
                v.splice(i..i, usek).for_each(drop);
            }
            _ => v.push(r.dalsie() as u8),
        }
    }
    v
}

#[test]
fn nahodne_odpovede_nikdy_nesposobia_pad() {
    let kolo: usize = std::env::var("ORCHIDEA_FUZZER").ok().and_then(|n| n.parse().ok()).unwrap_or(1500);
    let semienko: u64 =
        std::env::var("ORCHIDEA_FUZZER_SEMIENKO").ok().and_then(|n| n.parse().ok()).unwrap_or(7);
    let mut r = Nahoda(semienko | 1);
    let mut z = Zbierka::nova();
    let a = AdresaDoplnku::rozober(FILMY).unwrap();
    z.pridaj(lyra_doplnky::Doplnok::novy(a, Manifest::z_bajtov(MANIFEST_FILMY.as_bytes()).unwrap())).unwrap();
    let zapis = z.zapis();
    let katalog = strana(0, 5);
    let vzory: [&[u8]; 7] = [
        MANIFEST_FILMY.as_bytes(),
        META_SERIAL.as_bytes(),
        PRUDY_FILMY.as_bytes(),
        PRUDY_P2P.as_bytes(),
        TITULKY_FILM.as_bytes(),
        katalog.as_bytes(),
        zapis.as_bytes(),
    ];
    let f = Falosny::default();
    let mut k = Klient::novy(Box::new(f.clone()));
    let mut prijate = 0usize;
    for n in 0..kolo {
        let vzor = vzory[n % vzory.len()];
        let b = pokaz(&mut r, vzor);
        // čisté rozbory
        prijate += Manifest::z_bajtov(&b).is_ok() as usize;
        prijate += rozober_katalog(&b).is_ok() as usize;
        prijate += rozober_meta(&b).is_ok() as usize;
        prijate += rozober_prudy(&b).is_ok() as usize;
        prijate += rozober_zoznam_titulkov(&b).is_ok() as usize;
        if let Ok(t) = std::str::from_utf8(&b) {
            prijate += Zbierka::z_textu(t).is_ok() as usize;
        }
        // celý klient cez falošný prenos
        f.odpovedz(&format!("{FILMY_ZAKLAD}/stream/movie/tt1.json"), 200, b.clone());
        f.odpovedz(&format!("{FILMY_ZAKLAD}/meta/movie/dp:1.json"), 200, b.clone());
        let d = z.doplnok(0).unwrap();
        let _ = k.prudy(d, "movie", "tt1");
        let _ = k.meta(d, "movie", "dp:1");
        // náhodné adresy a parametre katalógu – cesta nikdy nemá surový oddeľovač ani riadiaci znak
        let text: String = (0..r.pod(24))
            .map(|_| ['a', ' ', '/', '?', '#', '%', '&', '=', ':', '.', 'č', '\u{7f}', '\n', '+'][r.pod(14)])
            .collect();
        let _ = AdresaDoplnku::rozober(&format!("https://doplnok.example/{text}/manifest.json"));
        let def = d.manifest.katalog("series", "serialy").unwrap();
        if let Ok(ziadost) = ZiadostKatalogu::hladanie(def, &text).ziadost(def) {
            let c = ziadost.cesta();
            assert!(c.bytes().all(|b| b.is_ascii_graphic()), "{c:?}");
            assert!(!c.contains(['?', '#', ' ']) && c.matches('/').count() == 4, "{c:?}");
        }
        if let Ok(ziadost) = lyra_doplnky::ziadosti::prudy("movie", &text) {
            let c = ziadost.cesta();
            assert!(c.bytes().all(|b| b.is_ascii_graphic()) && c.matches('/').count() == 3, "{c:?}");
        }
        f.vycisti();
    }
    // niečo z pokazených odpovedí prejde (pokaz občas nič podstatné nezmení) – rozbor nie je len „všetko zlé“
    assert!(prijate > 0);
}

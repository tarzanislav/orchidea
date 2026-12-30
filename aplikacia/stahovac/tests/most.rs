//! **Most nového rozhrania** proti skúšobnému serveru na 127.0.0.1: prihlásenie (zlé aj dobré heslo), stanice,
//! program, klik = položka frontu „Na stiahnutie“ (nie sťahovanie), nastavenia, kľúče. Heslo, meno účtu ani kľúč sa
//! nikdy nevrátia v odpovedi ani v udalosti.

#![cfg(not(target_family = "wasm"))]

mod skusobny;

use orchidea_media::json::{self, Json};
use orchidea_stahovac::hostitel::Hostitel;
use orchidea_stahovac::rad::stahovac_siete;
use orchidea_stahovac::riadenie::{Prostredie, ZiadostOkna};
use orchidea_stahovac::tajne::UloziskoTajnych;
use skusobny::{HESLO, MENO, Server, T, sluzba};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const KLUC: &str = "TajnyKlucTmdb";

struct Skuska {
    h: Hostitel,
    vypis: Arc<Mutex<String>>,
    ziadosti: Arc<Mutex<Vec<ZiadostOkna>>>,
    /// spoločný priečinok s Večernicou
    vymena: std::path::PathBuf,
}

impl Skuska {
    /// Príkaz; odpoveď musí byť bez hesla, mena a kľúča.
    fn prikaz(&self, t: &str) -> Json {
        let o = self.h.prikaz(t.into());
        for x in [HESLO, MENO, KLUC] {
            assert!(!o.contains(x), "tajný údaj v odpovedi na {t}: {o}");
        }
        json::rozober(o.as_bytes()).unwrap()
    }

    fn ok(&self, t: &str) -> Json {
        let o = self.prikaz(t);
        assert!(o.kluc("chyba").is_none(), "{t}: {}", o.zapis());
        o.kluc("ok").cloned().unwrap()
    }

    fn cakaj(&self, t: &str, f: impl Fn(&Json) -> bool) -> Json {
        let od = Instant::now();
        loop {
            let o = self.ok(t);
            if f(&o) {
                return o;
            }
            assert!(od.elapsed() < Duration::from_secs(20), "{t}: {}", o.zapis());
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

fn ano(j: &Json, k: &str) -> bool {
    j.kluc(k).and_then(Json::logicka).unwrap_or(false)
}

fn spusti(meno: &str, verejne: orchidea_stahovac::verejny_program::Stiahni) -> (Skuska, Server) {
    let d = std::env::temp_dir().join(format!("orchidea-most-{meno}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let vymena = d.join("vymena");
    let nastavenia = format!("priecinok={}\nna_stiahnutie={}\n", d.join("videa").display(), vymena.display());
    std::fs::write(d.join("nastavenia.txt"), nastavenia).unwrap();
    let p = Prostredie {
        priecinok: d,
        ucet: None,
        hodiny: || T,
        pasmo_min: 60,
        uloz_ucet: |_, _| Ok(()),
        stahovac: stahovac_siete(),
        vyber_priecinka: false,
        tajne: UloziskoTajnych { uloz: |_, _, _| Ok(()), nacitaj: |_, _| None, zmaz: |_, _| Ok(()) },
        ucty: skusobny::ulozisko_uctov(),
        verejne,
        testovaci: false,
    };
    let (vypis, ziadosti) = (Arc::new(Mutex::new(String::new())), Arc::new(Mutex::new(Vec::new())));
    let (v, z) = (vypis.clone(), ziadosti.clone());
    let h = Hostitel::spusti(
        p,
        skusobny::bez_prepnutia(),
        None,
        move |t| v.lock().unwrap().push_str(&t),
        move |x| z.lock().unwrap().push(x),
    )
    .unwrap();
    (Skuska { h, vypis, ziadosti, vymena }, Server::spusti(sluzba))
}

#[test]
fn cele_rozhranie() {
    let (s, server) = spusti("cele", skusobny::bez_stranok());
    let prihlas = |heslo: &str| {
        format!(r#"{{"prikaz":"prihlas","server":"{}","meno":"{MENO}","heslo":"{heslo}"}}"#, server.adresa())
    };
    assert!(ano(&s.ok(r#"{"prikaz":"stav"}"#), "prihlasit"));
    assert!(s.prikaz(r#"{"prikaz":"prihlas","server":"","meno":"","heslo":""}"#).kluc("chyba").is_some());
    s.ok(&prihlas("zle"));
    s.cakaj(r#"{"prikaz":"stav"}"#, |o| !ano(o, "overuje"));
    assert!(ano(&s.ok(r#"{"prikaz":"stav"}"#), "prihlasit"), "zlé heslo neprejde");
    // celá adresa zoznamu v poli servera: meno a heslo sa z nej vezmú
    let zoznam = format!(
        r#"{{"prikaz":"prihlas","server":"{}/get.php?username={MENO}&password={HESLO}&type=m3u_plus","meno":"","heslo":""}}"#,
        server.adresa()
    );
    s.ok(&zoznam);
    s.cakaj(r#"{"prikaz":"stav"}"#, |o| ano(o, "stanice") && !ano(o, "prihlasit"));

    let st = s.ok(r#"{"prikaz":"stanice"}"#);
    let mena: Vec<String> =
        st.kluc("stanice").unwrap().prvky().iter().filter_map(|x| x.kluc("meno")?.text()).collect();
    assert_eq!(mena, ["Stanica s archívom", "Bez archívu"]);

    // Môj program naraz: poradie platí, opakovaná stanica je raz, neznáma sa odmietne a nič nezmení
    let moje = |s: &Skuska| -> Vec<String> {
        let o = s.ok(r#"{"prikaz":"stanice"}"#);
        let v = o.kluc("stanice").unwrap().prvky().into_iter().filter(|x| ano(x, "oblubena"));
        let mut v: Vec<_> = v
            .map(|x| (x.kluc("poradie").and_then(Json::cele), x.kluc("kluc").and_then(Json::text).unwrap()))
            .collect();
        v.sort();
        v.into_iter().map(|x| x.1).collect()
    };
    s.ok(r#"{"prikaz":"moj_program","stanice":["x43","x42","x43"]}"#);
    assert_eq!(moje(&s), ["x43", "x42"]);
    assert!(s.prikaz(r#"{"prikaz":"moj_program","stanice":["x42","x999"]}"#).kluc("chyba").is_some());
    assert_eq!(moje(&s), ["x43", "x42"]);
    s.ok(r#"{"prikaz":"moj_program","stanice":[]}"#);
    assert!(moje(&s).is_empty());

    // program včerajšieho dňa sa doplní na pozadí
    let program = r#"{"prikaz":"program","stanice":["x42","x43"],"den":-1}"#;
    let relacie = |o: &Json| -> Vec<Json> {
        o.kluc("stanice").unwrap().prvky()[0]
            .kluc("relacie")
            .map(|r| r.prvky().into_iter().cloned().collect())
            .unwrap_or_default()
    };
    let o = s.cakaj(program, |o| relacie(o).len() == 2);
    let r = relacie(&o)[0].clone();
    assert_eq!(r.kluc("stav").and_then(Json::text).as_deref(), Some("stiahnut"));
    assert!(!r.kluc("temy").unwrap().prvky().is_empty(), "každá relácia má aspoň jednu tému");
    assert!(["film", "serial", "ine"].contains(&r.kluc("forma").and_then(Json::text).unwrap().as_str()));
    let od = r.kluc("od").and_then(Json::cele).unwrap();
    let klik = format!(r#"{{"prikaz":"relacia","stanica":"x42","od":{od},"urob":"klik"}}"#);

    // klik nesťahuje, len pridá do frontu; druhý klik odoberie
    let stahovanie = r#"{"prikaz":"stahovanie"}"#;
    let dlzky = |o: &Json| (o.kluc("navrh").unwrap().prvky().len(), o.kluc("ulohy").unwrap().prvky().len());
    // z Na zhliadnutie sa dá pridať, aj keď program stanice načítaný nie je; inak sa relácia nenájde
    let zhliadnut = |ano| format!(r#"{{"prikaz":"zhliadnut","stanica":"x42","od":{od},"ano":{ano}}}"#);
    s.ok(&zhliadnut(true));
    s.ok(r#"{"prikaz":"obnov"}"#);
    s.ok(&klik);
    assert_eq!(dlzky(&s.ok(stahovanie)), (1, 0));
    s.ok(&klik);
    assert_eq!(dlzky(&s.ok(stahovanie)), (0, 0));
    s.ok(&zhliadnut(false));
    s.cakaj(program, |o| relacie(o).len() == 2);
    s.ok(&klik);
    let o = s.ok(stahovanie);
    assert_eq!(dlzky(&o), (1, 0));
    let p = o.kluc("navrh").unwrap().prvky()[0].kluc("polozka").unwrap().clone();
    assert_eq!(p.kluc("stanica").and_then(Json::text).as_deref(), Some("Stanica s archívom"));
    assert_eq!(p.kluc("dlzka_s").and_then(Json::cele), Some(3600));
    // skúšobný server prúd nedá – stopy sa nezistia, ale nič sa nezasekne a dá sa skúsiť znova
    let stav = |o: &Json| o.kluc("navrh").unwrap().prvky()[0].kluc("stav").and_then(Json::text).unwrap();
    s.cakaj(stahovanie, |o| stav(o) == "chyba");
    let kluc = o.kluc("navrh").unwrap().prvky()[0].kluc("kluc").and_then(Json::text).unwrap();
    s.ok(&format!(r#"{{"prikaz":"navrh","urob":"znova","kluc":"{kluc}"}}"#));
    s.cakaj(stahovanie, |o| stav(o) == "chyba");
    s.ok(&klik);
    assert_eq!(dlzky(&s.ok(stahovanie)), (0, 0));
    // z frontu do sťahovania až na príkaz
    s.ok(&klik);
    s.ok(r#"{"prikaz":"navrh","urob":"vsetko"}"#);
    assert_eq!(dlzky(&s.ok(stahovanie)), (0, 1));

    // relácia z Večernice, ktorá sa ešte nevysielala: vo fronte je vidieť ako čakajúca a dá sa odobrať
    std::fs::create_dir_all(&s.vymena).unwrap();
    let vyber = format!(
        r#"{{"format":"vyber-relacii","verzia":1,"relacie":[{{"stanica":"x42","nazovStanice":"Stanica s archívom","od":{},"do":{},"nazov":"Lipový med"}}]}}"#,
        T + 3600,
        T + 7200
    );
    std::fs::write(s.vymena.join("vyber-relacii-20261228T100000Z.json"), vyber).unwrap();
    let caka = |o: &Json| o.kluc("cakajuce").unwrap().prvky().len();
    let o = s.cakaj(stahovanie, |o| caka(o) == 1);
    assert_eq!(dlzky(&o), (0, 1), "do frontu príde až po odvysielaní");
    let c = o.kluc("cakajuce").unwrap().prvky()[0].clone();
    assert_eq!(c.kluc("dlzka_s").and_then(Json::cele), Some(3600));
    let kluc = c.kluc("kluc").and_then(Json::text).unwrap();
    s.ok(&format!(r#"{{"prikaz":"navrh","urob":"odobrat","kluc":"{kluc}"}}"#));
    assert_eq!(caka(&s.ok(stahovanie)), 0);
    let stav_relacii = s.vymena.join("stav-relacii.json");
    let od = Instant::now();
    while !std::fs::read_to_string(&stav_relacii).is_ok_and(|t| t.contains(r#""stav":"nejde""#)) {
        assert!(od.elapsed() < Duration::from_secs(20), "Večernica sa dozvie, že je odobratá");
        std::thread::sleep(Duration::from_millis(20));
    }

    // nastavenia a kľúče
    let n = s.ok(&format!(r#"{{"prikaz":"nastav","kluc":"tmdb","hodnota":"{KLUC}"}}"#));
    assert!(ano(&n, "tmdb") && !ano(&n, "histra"));
    let stav = s.ok(r#"{"prikaz":"stav"}"#);
    assert!(stav.zapis().contains(r#""dalsi_sam":true,"titulky_velkost":100"#));
    s.ok(r#"{"prikaz":"nastav","kluc":"dalsi_sam","hodnota":"false"}"#);
    s.ok(r#"{"prikaz":"nastav","kluc":"titulky_velkost","hodnota":"125"}"#);
    assert!(
        s.prikaz(r#"{"prikaz":"nastav","kluc":"titulky_velkost","hodnota":"20"}"#).kluc("chyba").is_some()
    );
    let stav = s.ok(r#"{"prikaz":"stav"}"#);
    assert!(stav.zapis().contains(r#""dalsi_sam":false,"titulky_velkost":125"#));
    let kedy = |h: &str| format!(r#"{{"prikaz":"nastav","kluc":"titulky_kedy","hodnota":"{h}"}}"#);
    let n = s.ok(&kedy("vzdy"));
    assert_eq!(n.kluc("titulky_kedy").and_then(Json::text).as_deref(), Some("vzdy"));
    assert!(s.prikaz(&kedy("občas")).kluc("chyba").is_some());
    assert!(!ano(&n, "hdr_obrazovka"), "predvolene vypnuté");
    assert!(ano(&s.ok(r#"{"prikaz":"nastav","kluc":"hdr_obrazovka","hodnota":"true"}"#), "hdr_obrazovka"));
    let n = s.ok(r#"{"prikaz":"nastav","kluc":"jazyky","hodnota":"slk,ces,eng"}"#);
    assert_eq!(n.kluc("jazyky").and_then(Json::text).as_deref(), Some("slk, ces, eng"));
    assert!(s.prikaz(r#"{"prikaz":"nastav","kluc":"predstih_min","hodnota":"999"}"#).kluc("chyba").is_some());
    s.ok(r#"{"prikaz":"otvor_priecinok"}"#);
    s.cakaj(stahovanie, |_| !s.ziadosti.lock().unwrap().is_empty());
    assert!(
        s.prikaz("nie je json").kluc("chyba").is_some()
            && s.prikaz(r#"{"prikaz":"x"}"#).kluc("chyba").is_some()
    );
    s.h.ukonci();
    let v = s.vypis.lock().unwrap();
    assert!(!v.is_empty() && !v.contains(HESLO) && !v.contains(MENO) && !v.contains(KLUC));
}

/// Bez IPTV: rozhranie povie, čo vie čítať, stránky sa stiahnu, prečítajú a program sa ukáže. Nič sa nedá stiahnuť.
#[test]
fn program_bez_iptv() {
    let (s, _server) = spusti("bez", Box::new(|_| Ok((200, "<p>stránka</p>".into()))));
    let stav = r#"{"prikaz":"stav"}"#;
    let o = s.ok(stav);
    assert!(ano(&o, "prihlasit") && !ano(&o, "ucet") && !ano(&o, "stanice"));
    let zdroje = r#"{"prikaz":"stranky","zdroje":[{"id":"ta3","vpred":7,"vcera":true},{"id":"x","vpred":1,"vcera":true}]}"#;
    s.ok(zdroje);
    s.cakaj(stav, |o| o.kluc("stranky").and_then(Json::cele) == Some(1));
    let caka = s.ok(r#"{"prikaz":"stranky"}"#);
    let den = caka.prvky()[0].kluc("den").and_then(Json::text).unwrap();
    let o = s.ok(&format!(r#"{{"prikaz":"stranka","id":"ta3","den":"{den}"}}"#));
    assert_eq!(o.text().as_deref(), Some("<p>stránka</p>"));
    s.ok(&format!(
        r#"{{"prikaz":"stranka_precitana","id":"ta3","den":"{den}","dni":{{"{den}":[{{"nazov":"Ráno"}}]}}}}"#
    ));
    assert_eq!(s.ok(r#"{"prikaz":"stranky"}"#).prvky().len(), 0);
    // skúšobné hodiny stoja na T, skutočný deň je iný: starší deň sa zmaže, novší ostane
    let riadky = s.ok(r#"{"prikaz":"stranky_riadky"}"#).text().unwrap();
    assert!(riadky == "[]" || riadky == r#"[{"nazov":"Ráno"}]"#, "{riadky}");
    let program = format!(
        r#"{{"format":"program-stanic","verzia":1,
        "stanice":[{{"id":"javor","nazov":"Javor","krajina":"SK"}},{{"id":"dolina","nazov":"Dolina"}}],
        "relacie":[{{"stanica":"javor","od":{},"do":{},"nazov":"Lipový med","rok":2012,"druh":"film"}}]}}"#,
        T - 600,
        T + 600
    );
    s.ok(&format!(r#"{{"prikaz":"stranky_program","program":{}}}"#, Json::Text(program).zapis()));
    s.cakaj(stav, |o| ano(o, "stanice"));
    let st = s.ok(r#"{"prikaz":"stanice"}"#);
    let v = st.kluc("stanice").unwrap().prvky();
    assert_eq!((v.len(), v[0].kluc("kluc").and_then(Json::text).as_deref()), (1, Some("vjavor")));
    assert_eq!(st.kluc("kategorie").unwrap().zapis(), r#"[{"id":"SK","meno":"Slovenské stanice"}]"#);
    let o = s.ok(r#"{"prikaz":"program","stanice":["vjavor"],"den":0}"#);
    let r = o.kluc("stanice").unwrap().prvky()[0].kluc("relacie").unwrap().prvky()[0].clone();
    let pole = |k: &str| r.kluc(k).and_then(Json::text);
    assert_eq!((pole("nazov").as_deref(), pole("stav").as_deref()), (Some("Lipový med"), Some("program")));
    let klik = format!(r#"{{"prikaz":"relacia","stanica":"vjavor","od":{},"urob":"klik"}}"#, T - 600);
    s.prikaz(&klik);
    assert_eq!(s.ok(r#"{"prikaz":"stahovanie"}"#).kluc("navrh").unwrap().prvky().len(), 0);
    s.h.ukonci();
}

//! **H473:** pohyb šípkami podľa vzoru Večernice (`vektory/pohyb.json`), trvalé označenie staníc podľa pravidiel
//! `STANICE.md` s **vymysleným** katalógom napísaným tu (skutočný katalóg do repozitára nepatrí – zariadenie si ho
//! načíta za behu) a predvolené nastavenia zo súboru `nastavenia` Večernice (kľúč rozsahu `mera` aj `jednotka`).

use orchidea_media::json::{self, Json};
use orchidea_tvprogram::nastavenia::VOLBY_TV;
use orchidea_tvprogram::ovladac::Smer;
use orchidea_tvprogram::stanice::{StanicaKatalogu, rozober_nazov};
use orchidea_tvprogram::*;

#[test]
fn pohyb_podla_vzoru() {
    let j = json::rozober(include_str!("vektory/pohyb.json").as_bytes()).unwrap();
    let c = |x: &Json, k: &str| x.kluc(k).and_then(Json::desatinne).unwrap() as f32;
    let prvky: Vec<Plocha> = j
        .kluc("prvky")
        .unwrap()
        .prvky()
        .into_iter()
        .map(|p| Plocha::nova(c(p, "x"), c(p, "y"), c(p, "sirka"), c(p, "vyska")))
        .collect();
    let pohyb = j.kluc("pohyb").unwrap();
    let mut overenych = 0;
    for (meno, smer) in
        [("vlavo", Smer::Vlavo), ("vpravo", Smer::Vpravo), ("hore", Smer::Hore), ("dole", Smer::Dole)]
    {
        for (i, ciel) in pohyb.kluc(meno).unwrap().prvky().into_iter().enumerate() {
            let ciel = ciel.desatinne().unwrap() as i64;
            let ocakavany = (ciel >= 0).then_some(ciel as usize);
            assert_eq!(najblizsi(&prvky, i, smer), ocakavany, "{meno} z prvku {i}");
            overenych += 1;
        }
    }
    assert_eq!(overenych, 4 * prvky.len());
}

/// Vymyslený katalóg (žiadna skutočná stanica): Javor (SK, aj CZ), Breza (SK) s domácim aliasom „Šport“,
/// Breza Šport (CZ) s domácim aliasom „Šport“, Kinosál (medzinárodný), Kinosál+ (CZ), Klen Dokumentárny (SK),
/// Lipa (CZ, zaniknutá) a Nová Lipa (CZ) s aliasom „Lipa“, Topoľ (SK, tvgId „topol.vymysleny“).
fn katalog() -> KatalogStanic {
    let s = |id: &str, nazov: &str, krajina: Option<&str>, plati: &[&str]| StanicaKatalogu {
        id: id.into(),
        nazov: nazov.into(),
        krajina: krajina.map(str::to_string),
        jazyk: None,
        poradie: 1,
        plati: plati.iter().map(|x| x.to_string()).collect(),
        ..StanicaKatalogu::default()
    };
    let mut breza = s("sk.breza", "Breza", Some("SK"), &["SK"]);
    breza.aliasy_doma = vec!["Šport".into()];
    let mut breza_cz = s("cz.brezasport", "Breza Šport", Some("CZ"), &["CZ"]);
    breza_cz.aliasy_doma = vec!["Šport".into()];
    let mut lipa = s("cz.lipa", "Lipa", Some("CZ"), &["CZ"]);
    lipa.zaniknuta = true;
    let mut nova_lipa = s("cz.novalipa", "Nová Lipa", Some("CZ"), &["CZ"]);
    nova_lipa.aliasy = vec!["Lipa".into()];
    let mut topol = s("sk.topol", "Topoľ", Some("SK"), &["SK"]);
    topol.tvg_id = vec!["topol.vymysleny".into()];
    let mut javor = s("sk.javor", "Javor", Some("SK"), &["SK", "CZ"]);
    javor.aliasy = vec!["JVR 1".into()];
    KatalogStanic::zo_stanic(vec![
        javor,
        breza,
        breza_cz,
        s("cs.kinosal", "Kinosál", None, &[]),
        s("cz.kinosalplus", "Kinosál+", Some("CZ"), &["CZ"]),
        s("sk.klendokumentarny", "Klen Dokumentárny", Some("SK"), &["SK"]),
        lipa,
        nova_lipa,
        topol,
    ])
}

fn id(k: &KatalogStanic, nazov: &str, tvg: Option<&str>, krajina: Option<&str>) -> Option<String> {
    k.najdi(&StanicaPoskytovatela { nazov, tvg_id: tvg, dvb: None }, krajina).map(|t| t.id)
}

#[test]
fn trvale_oznacenie_stanic() {
    let k = katalog();
    let o = |x: &str| Some(x.to_string());
    // názov: kvalita, krajina na začiatku aj v zátvorke, alias, plus
    assert_eq!(id(&k, "SK: Javor HD", None, None), o("sk.javor"));
    assert_eq!(id(&k, "JVR 1 FHD", None, None), o("sk.javor"));
    assert_eq!(id(&k, "Kinosál+ (CZ)", None, None), o("cz.kinosalplus"));
    assert_eq!(id(&k, "KINOSAL PLUS HEVC", None, Some("CZ")), o("cz.kinosalplus"));
    assert_eq!(id(&k, "Kinosál 4K", None, None), o("cs.kinosal"), "medzinárodná stanica bez krajiny");
    // posun z názvu: stanica a jej +1 majú rovnaké tvg-id
    let t =
        k.najdi(&StanicaPoskytovatela { nazov: "Javor +1 HD", tvg_id: Some("Javor.sk"), dvb: None }, None);
    assert_eq!(
        t.as_ref().map(|t| (t.id.as_str(), t.zakladne.as_str(), t.posun_h)),
        Some(("sk.javor.plus1", "sk.javor", 1))
    );
    // domáci alias len so známou krajinou; nejasný názov bez krajiny označenie nedostane
    assert_eq!(id(&k, "Šport", None, None), None);
    assert_eq!(id(&k, "Šport", None, Some("SK")), o("sk.breza"));
    assert_eq!(
        id(&k, "CZ: Šport", None, Some("SK")),
        o("cz.brezasport"),
        "krajina z názvu pred krajinou zoznamu"
    );
    assert_eq!(id(&k, "Šport", Some("Sport.cz"), None), o("cz.brezasport"), "krajina z koncovky tvg-id");
    // názov platí len v krajinách z poľa plati
    assert_eq!(id(&k, "Breza", None, Some("CZ")), None);
    assert_eq!(id(&k, "Javor", None, Some("CZ")), o("sk.javor"));
    assert_eq!(id(&k, "Javor", None, Some("PL")), None);
    // skrátený názov od 10 znakov – začína ním názov jedinej stanice; kratší nie
    assert_eq!(id(&k, "Klen Dokument", None, None), o("sk.klendokumentarny"));
    assert_eq!(id(&k, "Klen Dok", None, None), None);
    // zaniknutá stanica ustúpi novej s rovnakým názvom
    assert_eq!(id(&k, "Lipa HD", None, Some("CZ")), o("cz.novalipa"));
    // tvg-id: priama zhoda, číselné sa neberie, poistka – názov má prednosť
    assert_eq!(id(&k, "Neznáma 5", Some("topol.vymysleny"), None), o("sk.topol"));
    assert_eq!(id(&k, "Neznáma 5", Some("12345"), None), None);
    assert_eq!(id(&k, "Javor", Some("topol.vymysleny"), None), o("sk.javor"));
    assert_eq!(id(&k, "Javor", Some("12345"), None), o("sk.javor"));
    // neznáma stanica
    assert_eq!(id(&k, "Smrek TV", None, Some("SK")), None);
    assert_eq!(rozober_nazov("cz|Breza 7 +2").posun_h, 2);
    assert_eq!(k.podla_id("sk.javor.plus1").map(|s| s.nazov.as_str()), Some("Javor"));
}

#[test]
fn katalog_zo_suboru_a_presun_oznacenych() {
    let t = r#"{"format":"katalog-stanic","verzia":1,"stanice":[
        {"id":"sk.javor","nazov":"Javor","krajina":"SK","poradie":1,"plati":["SK","CZ"],"aliasy":["JVR 1"],"novePole":7},
        {"id":"cs.kinosal","nazov":"Kinosál","zaniknuta":false,"tvgId":"kinosal.vymysleny"},
        {"nazov":"bez označenia"}]}"#;
    let k = KatalogStanic::citaj(t).unwrap();
    assert_eq!(k.len(), 2);
    assert_eq!(k.stanice()[1].tvg_id, ["kinosal.vymysleny"]);
    assert_eq!(k.stanice()[1].poradie, 3);
    let vyssia = t.replace("\"verzia\":1", "\"verzia\":2");
    assert!(matches!(KatalogStanic::citaj(&vyssia), Err(ChybaSuboru::NovsiaVerzia { .. })));

    // označená relácia si pamätá trvalé označenie; po zmene zoznamu poskytovateľa sa stanica nájde podľa neho
    let mut v = Oznacene::novy();
    let r = Relacia::nova("1", "x42", 1000, 2000, "Vymyslená relácia", Druh::Film);
    let mut o = OznacenaRelacia::z_relacie(&r, Some("Javor HD"));
    o.id_stanice = Some("sk.javor".into());
    v.oznac(o);
    let text = v.zapis();
    assert!(text.contains(r#""idStanice":"sk.javor""#), "{text}");
    let (mut w, chybne) = Oznacene::citaj(&text).unwrap();
    assert_eq!(chybne, 0);
    assert_eq!(w.presun_stanice(&[("x99".into(), "sk.javor".into())]), 1);
    assert!(w.je_oznacena("x99", 1000));
}

#[test]
fn nastavenia_vecernice_s_merou() {
    let t = r#"{"format":"nastavenia","verzia":1,"nastavenia":[
        {"id":"vyniknut","druh":"volba","predvolene":"sport","moznosti":[{"hodnota":"filmy"},{"hodnota":"sport"}]},
        {"id":"plagaty","druh":"zapnute","predvolene":false},
        {"id":"tema","druh":"volba","predvolene":"les","moznosti":[{"hodnota":"les"}]},
        {"id":"zobrazenie","druh":"volba","predvolene":"stlpce","moznosti":[{"hodnota":"stlpce"}]},
        {"id":"vecerOd","druh":"cislo","predvolene":1200,"rozsah":{"od":960,"do":1380,"krok":15,"mera":"minúta od polnoci"}},
        {"id":"vecerDo","druh":"cislo","predvolene":1440,"rozsah":{"od":1020,"do":1680,"krok":15,"jednotka":"minúta od polnoci"}},
        {"id":"hodin","druh":"volba","predvolene":4,"moznosti":[{"hodnota":0},{"hodnota":4}]},
        {"id":"sila","druh":"cislo","predvolene":5,"rozsah":{"od":0,"do":0.78,"mera":"podiel"}},
        {"id":"pismo","druh":"volba","predvolene":"obrovske","moznosti":[{"hodnota":"bezne"}]},
        {"id":"neznama","predvolene":true}]}"#;
    let n = NastaveniaTvProgramu::z_vecernice(t).unwrap();
    assert_eq!(n.vyniknut, "sport");
    assert!(!n.plagaty);
    assert_eq!(n.tema_farieb, "les");
    assert_eq!(n.zobrazenie, Zobrazenie::Stlpce);
    assert_eq!((n.vecer_od, n.vecer_do), (1200, 1440));
    assert_eq!(n.hodin, 4);
    assert_eq!(n.sila_sosovky, NastaveniaTvProgramu::default().sila_sosovky, "mimo rozsahu");
    assert_eq!(n.pismo, "bezne", "hodnota mimo možností");
    // uloženie a čítanie nových volieb, prepínanie v Nastaveniach
    let mut m = NastaveniaTvProgramu::citaj(&n.zapis()).unwrap();
    assert_eq!(m, n);
    for (id, _) in VOLBY_TV {
        let pred = m.hodnota(id);
        assert!(!pred.is_empty(), "{id}");
        m.prepni(id);
        assert_ne!(m.hodnota(id), pred, "{id} sa prepne");
    }
    assert!(m.noc(23 * 60) && !m.noc(12 * 60) || m.svetlo != "auto");
}

/// Vzor Večernice `parovanie-stanic.json`: vymyslený katalóg a zoznamy vymyslených dodávateľov – všetky pravidlá
/// `STANICE.md` (kvalita, krajina, posun, tvg-id, anténa, poistka, zaniknuté, skrátený názov, nejasný názov).
#[test]
fn parovanie_stanic_podla_vzoru() {
    let j = json::rozober(include_str!("vektory/parovanie-stanic.json").as_bytes()).unwrap();
    let katalog = Json::Objekt(vec![
        ("format".into(), Json::from("katalog-stanic")),
        ("verzia".into(), Json::from(1u64)),
        ("stanice".into(), j.kluc("katalog").unwrap().clone()),
    ]);
    let k = KatalogStanic::citaj(&katalog.zapis()).unwrap();
    let mut overenych = 0;
    for z in j.kluc("zoznamy").unwrap().prvky() {
        let krajina = z.kluc("krajina").and_then(Json::text);
        for s in z.kluc("stanice").unwrap().prvky() {
            let nazov = s.kluc("nazov").and_then(Json::text).unwrap_or_default();
            let tvg = s.kluc("tvgId").and_then(Json::text);
            let dvb = s.kluc("dvb").and_then(Json::text);
            let ocakavane = s.kluc("id").and_then(Json::text);
            let p = StanicaPoskytovatela { nazov: &nazov, tvg_id: tvg.as_deref(), dvb: dvb.as_deref() };
            let id = k.najdi(&p, krajina.as_deref()).map(|t| t.id);
            assert_eq!(id, ocakavane, "{nazov:?} (tvg {tvg:?}, dvb {dvb:?}, krajina zoznamu {krajina:?})");
            overenych += 1;
        }
    }
    assert!(overenych >= 40, "{overenych}");
}

/// Vzor Večernice `vyber.json`: označené relácie a presný súbor `vyber-relacii`, ktorý z nich vznikne
/// (rovnaká stanica a začiatok raz, poradie podľa začiatku), a `najviacNaraz`.
#[test]
fn vyber_relacii_podla_vzoru() {
    let j = json::rozober(include_str!("vektory/vyber.json").as_bytes()).unwrap();
    let stanice = j.kluc("stanice").unwrap().prvky();
    let t = |x: &Json, k: &str| x.kluc(k).and_then(Json::text);
    let c = |x: &Json, k: &str| x.kluc(k).and_then(Json::desatinne);
    let mut v = Oznacene::novy();
    for r in j.kluc("relacie").unwrap().prvky() {
        let druh = t(r, "druh").and_then(|d| Druh::z_id(&d)).unwrap();
        let mut x = Relacia::nova(
            t(r, "id").unwrap(),
            t(r, "stanica").unwrap(),
            c(r, "od").unwrap() as i64,
            c(r, "do").unwrap() as i64,
            t(r, "nazov").unwrap(),
            druh,
        );
        x.seria = c(r, "seria").map(|v| v as u32);
        x.cast = c(r, "cast").map(|v| v as u32);
        x.podnazov = t(r, "podnazov");
        x.povodny = t(r, "povodny");
        x.rok = c(r, "rok").map(|v| v as i32);
        x.tmdb = t(r, "tmdb");
        x.imdb = t(r, "imdb");
        let s = stanice.iter().find(|s| t(s, "id") == Some(x.stanica.clone())).unwrap();
        let mut o = OznacenaRelacia::z_relacie(&x, t(s, "nazov").as_deref());
        o.id_stanice = t(s, "idStanice");
        v.oznac(o);
    }
    assert_eq!(v.do_json(false), j.kluc("vystup").unwrap().clone(), "{}", v.do_json(false).zapis());
    assert_eq!(v.najviac_naraz() as f64, c(&j, "najviacNaraz").unwrap());
    // súbor ORCHIDEE (s poľom epg) sa prečíta späť na ten istý výber
    let (w, chybne) = Oznacene::citaj(&v.zapis()).unwrap();
    assert_eq!((w.do_json(false), chybne), (v.do_json(false), 0));
}

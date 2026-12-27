//! Skúšky označovania na stiahnutie (`vyber-relacii.json` → plán archívu), nastavení, pravidla verzií, prevodu
//! programu EPG a spojenia zdrojov. Len vymyslené stanice (Javor, Dolina, Kinosál) a adresa 127.0.0.1.

use lyra_iptv::xmltv::{FiltrProgramu, LimityProgramu};
use lyra_iptv::{
    Archiv, KlucStanice, PrihlasenieXtream, StanicaIptv, TajnaAdresa, ZoznamIptv, rozober_program,
};
use lyra_stiahnutie::{ChybaPlanu, DruhStiahnutia, VolbyArchivu};
use orchidea_tvprogram::nastavenia::FORMAT_NASTAVENI;
use orchidea_tvprogram::oznacene::{Epizoda, MENO_SUBORU};
use orchidea_tvprogram::zdroje::{seria_a_cast, z_kratkeho_epg, z_programu_epg, z_xmltv};
use orchidea_tvprogram::*;

/// 26. 12. 2026 20:00:00 UTC
const T0: i64 = 1_798_315_200;

fn stanica(kluc: KlucStanice, meno: &str, epg: &str, archiv_dni: Option<u32>) -> StanicaIptv {
    StanicaIptv {
        kluc,
        cislo: 1,
        meno: meno.into(),
        skupina: None,
        logo: None,
        epg_id: Some(epg.into()),
        archiv: archiv_dni.map(|d| Archiv { sposob: Some("xc".into()), dni: Some(d), zdroj: None }),
        adresa: TajnaAdresa::nova("http://127.0.0.1:8080/live/skusobny/heslo123/42.ts"),
        user_agent: None,
        referer: None,
    }
}

fn stanice() -> Vec<StanicaIptv> {
    vec![
        stanica(KlucStanice::xtream("z", 42), "Javor", "javor.sk", Some(3)),
        stanica(KlucStanice::xtream("z", 43), "Dolina", "dolina.cz", None),
        stanica(KlucStanice::m3u("z", "Kinosál"), "Kinosál", "kinosal.cz", Some(7)),
    ]
}

fn relacia(stanica: &str, od: i64, minuty: i64, nazov: &str) -> Relacia {
    Relacia::nova(format!("{stanica}@{od}"), stanica, od, od + minuty * 60, nazov, Druh::Film)
}

#[test]
fn oznacovanie_mnozina_a_poradie() {
    let mut o = Oznacene::novy();
    let a = relacia("x42", T0 + 3600, 90, "Oceľové nebo");
    let mut b = relacia("x43", T0, 60, "Doktor Hrach");
    b.druh = Druh::Serial;
    b.seria = Some(2);
    b.cast = Some(5);
    b.podnazov = Some("Návrat".into());
    assert!(o.oznac_relaciu(&a, Some("Javor")));
    assert!(!o.oznac_relaciu(&a, Some("Javor")), "dvakrát sa neoznačí");
    assert!(o.prepni(&b, Some("Dolina")));
    assert_eq!(o.len(), 2);
    assert_eq!(o.relacie()[0].nazov, "Doktor Hrach", "zoradené podľa začiatku");
    assert_eq!(
        o.relacie()[0].epizoda,
        Some(Epizoda { seria: Some(2), cast: Some(5), nazov: Some("Návrat".into()) })
    );
    assert!(o.je_oznacena("x42", T0 + 3600));
    assert!(!o.prepni(&b, None), "druhé stlačenie odznačí");
    assert_eq!(o.len(), 1);
    // ľubovoľný počet
    for i in 0..500 {
        o.oznac_relaciu(&relacia("x42", T0 - i * 3600, 50, "Správy"), None);
    }
    assert_eq!(o.len(), 501);
    o.vycisti();
    assert!(o.is_empty());
    assert_eq!(MENO_SUBORU, "vyber-relacii.json");
}

#[test]
fn vyber_relacii_zapis_a_citanie() {
    let mut o = Oznacene::novy();
    let mut b = relacia("x43", T0, 60, "Doktor Hrach");
    b.druh = Druh::Serial;
    b.seria = Some(2);
    b.cast = Some(5);
    b.povodny = Some("Doctor Pea".into());
    b.rok = Some(2005);
    b.tmdb = Some("tv/900004".into());
    o.oznac_relaciu(&b, Some("Dolina"));
    o.oznac_relaciu(&relacia("x42", T0 + 3600, 90, "Oceľové nebo"), None);
    let text = o.zapis();
    assert!(text.starts_with(r#"{"format":"vyber-relacii","verzia":1,"relacie":[{"stanica":"x43","nazovStanice":"Dolina","od":1798315200,"do":1798318800,"nazov":"Doktor Hrach","epizoda":{"seria":2,"cast":5},"povodny":"Doctor Pea","rok":2005,"druh":"serial","tmdb":"tv/900004""#), "{text}");
    let (znova, chybne) = Oznacene::citaj(&text).unwrap();
    assert_eq!(chybne, 0);
    assert_eq!(znova, o);

    // vzor z dohody s Večernicou: povinné stanica, od, do, nazov; neznáme polia sa preskočia
    let cudzi = r#"{"format":"vyber-relacii","verzia":1,"novePole":{"a":1},"relacie":[
        {"stanica":"x42","nazovStanice":"Javor","od":1798312500,"do":1798318200,"nazov":"Oceľové nebo","hviezdy":5},
        {"stanica":"x42","od":1798312500,"nazov":"bez konca"},
        {"stanica":"x42","od":1798318200,"do":1798312500,"nazov":"koniec pred začiatkom"},
        {"od":1,"do":2,"nazov":"bez stanice"}]}"#;
    let (v, chybne) = Oznacene::citaj(cudzi).unwrap();
    assert_eq!((v.len(), chybne), (1, 3));
    assert_eq!(v.relacie()[0].nazov_stanice.as_deref(), Some("Javor"));
    // vyššia verzia sa odmietne, iný formát tiež
    let novsi = r#"{"format":"vyber-relacii","verzia":2,"relacie":[]}"#;
    assert_eq!(Oznacene::citaj(novsi).unwrap_err(), ChybaSuboru::NovsiaVerzia { verzia: 2, poznane: 1 });
    assert_eq!(
        Oznacene::citaj(r#"{"format":"program-stanic","verzia":1}"#).unwrap_err(),
        ChybaSuboru::InyFormat
    );
    assert!(matches!(Oznacene::citaj("{"), Err(ChybaSuboru::Json(_))));
}

#[test]
fn plan_archivu_z_oznacenych() {
    let st = stanice();
    let p = PrihlasenieXtream::nove("http://127.0.0.1:8080", "skusobny", "heslo123");
    let teraz = T0 + 86_400;
    let mut o = Oznacene::novy();
    o.oznac_relaciu(&relacia("x42", T0 + 930, 45, "Večerná relácia"), Some("Javor")); // v poriadku
    o.oznac_relaciu(&relacia("x43", T0, 60, "Bez archívu"), None); // stanica bez archívu
    o.oznac_relaciu(&relacia("n:Kinosál", T0, 60, "Zoznam M3U"), None); // nie je Xtream
    o.oznac_relaciu(&relacia("x99", T0, 60, "Zmiznutá stanica"), None);
    o.oznac_relaciu(&relacia("x42", teraz - 600, 60, "Beží"), None);
    o.oznac_relaciu(&relacia("x42", teraz + 600, 60, "Budúca"), None);
    o.oznac_relaciu(&relacia("x42", T0 - 4 * 86_400, 60, "Stará"), None);
    let plany = o.plan(&st, &p, teraz, &VolbyArchivu::default());
    let podla = |nazov: &str| plany.iter().find(|(r, _)| r.nazov == nazov).map(|(_, v)| v.clone()).unwrap();
    let dobry = podla("Večerná relácia").unwrap();
    assert_eq!(dobry.druh, DruhStiahnutia::Archiv);
    assert_eq!(dobry.kluc, format!("archiv:42:{}", T0 + 930));
    assert!(!dobry.kandidati.is_empty());
    assert_eq!(podla("Bez archívu").unwrap_err(), ChybaOznacenia::Plan(ChybaPlanu::BezArchivu));
    assert_eq!(podla("Zoznam M3U").unwrap_err(), ChybaOznacenia::NieJeXtream);
    assert_eq!(podla("Zmiznutá stanica").unwrap_err(), ChybaOznacenia::NeznamaStanica);
    assert_eq!(podla("Beží").unwrap_err(), ChybaOznacenia::Plan(ChybaPlanu::Bezi { do_konca_s: 3000 }));
    assert_eq!(podla("Budúca").unwrap_err(), ChybaOznacenia::Plan(ChybaPlanu::Nevysielana));
    assert_eq!(podla("Stará").unwrap_err(), ChybaOznacenia::Plan(ChybaPlanu::MimoArchivu));
    assert!(!format!("{:?}", plany).contains("heslo123"), "heslo nie je v zázname");
}

#[test]
fn nastavenia_predvolene_zapis_citanie() {
    let n = NastaveniaTvProgramu::default();
    assert_eq!(n.zobrazenie, Zobrazenie::Prehlad);
    assert_eq!((n.vecer_od, n.vecer_do, n.sila_sosovky), (1170, 1410, 0.78));
    assert_eq!(n.jedalnicek_den.len(), 7);
    let mut m = n.clone();
    m.zobrazenie = Zobrazenie::Jedalnicek;
    m.tema_farieb = "les".into();
    m.oblubene = vec!["x42".into()];
    m.odhad_reklam = false;
    m.povaha = Povaha::Pestry;
    m.upravy.push(orchidea_tvprogram::nastavenia::UpravaStanice {
        id: "x43".into(),
        vypnuta: Some(true),
        nazov: Some("Dolina HD".into()),
        posun_h: -1,
        miesto: Some(3),
    });
    assert_eq!(NastaveniaTvProgramu::citaj(&m.zapis()).unwrap(), m);
    // zlé hodnoty sa preskočia, neznáme polia tiež
    let zle = format!(
        r#"{{"format":"{FORMAT_NASTAVENI}","verzia":1,"zobrazenie":9,"temaFarieb":"neznama","silaSosovky":7,"vecerOd":1500,"vecerDo":1400,"svetlo":"noc","novePole":true}}"#
    );
    let z = NastaveniaTvProgramu::citaj(&zle).unwrap();
    assert_eq!(z.zobrazenie, Zobrazenie::Prehlad);
    assert_eq!(z.tema_farieb, "vecernica");
    assert_eq!(z.sila_sosovky, 0.78);
    assert_eq!((z.vecer_od, z.vecer_do), (1170, 1410));
    assert_eq!(z.svetlo, "noc");
    let novsi = format!(r#"{{"format":"{FORMAT_NASTAVENI}","verzia":3}}"#);
    assert!(matches!(NastaveniaTvProgramu::citaj(&novsi), Err(ChybaSuboru::NovsiaVerzia { verzia: 3, .. })));
}

#[test]
fn neutralny_json_a_verzie() {
    let text = include_str!("vektory/program.json").replace(
        r#""poznamka": "Časy sú sekundy od 1970 UTC, pásmo Európa/Bratislava.","#,
        r#""format": "program-stanic", "verzia": 1, "neznamePole": [1, 2],"#,
    );
    let n = citaj_json_programu(&text).unwrap();
    assert_eq!((n.program.stanice.len(), n.program.relacie.len(), n.vynechane), (3, 7, 0));
    let r = n.program.relacia("2").unwrap();
    assert_eq!((r.hodnotenie, r.dlzka_filmu, r.rok), (Some(8.4), Some(136.0), Some(1999)));
    let znova = citaj_json_programu(&zapis_json_programu(&n.program)).unwrap();
    assert_eq!(znova.program, n.program);
    let novsi = r#"{"format":"program-stanic","verzia":2,"stanice":[],"relacie":[]}"#;
    assert_eq!(citaj_json_programu(novsi).unwrap_err(), ChybaSuboru::NovsiaVerzia { verzia: 2, poznane: 1 });
    // chybné záznamy sa vynechajú a spočítajú
    let chybny = r#"{"format":"program-stanic","verzia":1,"stanice":[{"id":"a","nazov":"Javor"},{"id":"b"}],
        "relacie":[{"stanica":"a","od":10,"do":5,"nazov":"x"},{"stanica":"c","od":1,"do":5,"nazov":"x"},
        {"stanica":"a","od":1,"do":5,"nazov":"Správy","druh":"neznamy"}]}"#;
    let n = citaj_json_programu(chybny).unwrap();
    assert_eq!((n.program.relacie.len(), n.vynechane), (1, 3));
    assert_eq!(n.program.relacie[0].druh, Druh::Zabava);
    assert_eq!(n.program.relacie[0].id, "a-1");
}

const XMLTV: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<tv>
 <channel id="javor.sk"><display-name lang="sk">Javor</display-name></channel>
 <channel id="dolina.cz"><display-name>Dolina</display-name></channel>
 <programme start="20261226190000 +0000" stop="20261226195000 +0000" channel="dolina.cz">
  <title lang="cs">Doktor Hrach</title><sub-title>Návrat</sub-title><category>seriál</category><category>krimi</category>
  <episode-num system="xmltv_ns">1.4.</episode-num>
 </programme>
 <programme start="20261226201500 +0100" stop="20261226230000 +0100" channel="javor.sk">
  <title>Oceľové nebo</title><desc>Československý film (1976) o láske.</desc><category>film</category>
 </programme>
</tv>"#;

#[test]
fn program_z_xmltv_a_xtream() {
    let filter = FiltrProgramu { od: T0 - 86_400, po: T0 + 86_400, ..FiltrProgramu::okolo(T0) };
    let epg = rozober_program(&mut XMLTV.as_bytes(), filter, LimityProgramu::default()).unwrap();
    let p = z_xmltv(&epg);
    assert_eq!(p.stanice.iter().map(|s| s.nazov.as_str()).collect::<Vec<_>>(), ["Javor", "Dolina"]);
    let film = &p.relacie_stanice("javor.sk")[0];
    assert_eq!((film.druh, film.od, film.rok), (Druh::Film, T0 - 2700, Some(1976)));
    assert_eq!(film.krajiny.as_deref(), Some(&["CS".to_string()][..]));
    let serial = &p.relacie_stanice("dolina.cz")[0];
    assert_eq!((serial.druh, serial.seria, serial.cast), (Druh::Serial, Some(2), Some(5)));
    assert_eq!(serial.zanre, ["krimi"]);
    assert_eq!(temy_relacie(serial, false), [Tema::Krimi]);

    // so zoznamom IPTV: stanica = kľúč stanice (x42 …), párovanie podľa epg_id
    let zoznam = ZoznamIptv { zdroj: "z".into(), stanice: stanice(), ..ZoznamIptv::default() };
    let p = z_programu_epg(&epg, &zoznam);
    assert_eq!(p.stanice.len(), 3);
    assert_eq!(p.relacie_stanice("x42")[0].nazov, "Oceľové nebo");
    assert_eq!(p.relacie_stanice("x43")[0].nazov, "Doktor Hrach");
    assert!(p.relacie_stanice("n:Kinosál").is_empty());

    // krátky program Xtream a tabuľka programu (rovnaký tvar epg_listings)
    let kratke = br#"{"epg_listings":[{"epg_id":"1","title":"U3Byw6F2eQ==","description":"","start_timestamp":"1798315200","stop_timestamp":"1798317000","channel_id":"javor.sk","has_archive":1},
        {"title":"Bez konca","start_timestamp":"1798317000","channel_id":"javor.sk"}]}"#;
    let r = lyra_iptv::xtream::rozober_kratke_epg(kratke).unwrap();
    let v = z_kratkeho_epg(&stanice()[0], &r);
    assert_eq!(v.len(), 1);
    assert_eq!((v[0].nazov.as_str(), v[0].stanica.as_str(), v[0].od), ("Správy", "x42", T0));
    assert_eq!(v[0].druh, Druh::Zabava);

    assert_eq!(seria_a_cast("S01E05"), (Some(1), Some(5)));
    assert_eq!(seria_a_cast("S1 E12"), (Some(1), Some(12)));
    assert_eq!(seria_a_cast("E7"), (None, Some(7)));
    assert_eq!(seria_a_cast("diel"), (None, None));
}

#[test]
fn spojenie_zdrojov_a_archiv() {
    let s = |id: &str, nazov: &str| Stanica {
        id: id.into(),
        nazov: nazov.into(),
        krajina: Some("SK".into()),
        poradie: 1,
    };
    let mut a1 = relacia("a", T0, 90, "Oceľové nebo");
    a1.druh = Druh::Film;
    let prvy = Program {
        stanice: vec![s("a", "Javor")],
        relacie: vec![a1.clone(), relacia("a", T0 + 7200, 60, "Správy")],
    };
    // druhý zdroj: tá istá stanica pod iným menom (HD), doplní rok a hodnotenie a vyplní medzeru; nová stanica
    let mut a2 = relacia("javor-hd", T0 + 300, 85, "OCEĽOVÉ NEBO");
    a2.rok = Some(1999);
    a2.hodnotenie = Some(8.4);
    a2.zanre = vec!["scifi".into()];
    let druhy = Program {
        stanice: vec![s("javor-hd", "Javor HD"), s("b", "Dolina")],
        relacie: vec![
            a2,
            relacia("javor-hd", T0 + 5400, 30, "Počasie"),
            relacia("b", T0, 60, "Doktor Hrach"),
        ],
    };
    let p = spoj_programy(&[prvy, druhy]);
    assert_eq!(p.stanice.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    let a: Vec<&Relacia> = p.relacie_stanice("a");
    assert_eq!(a.iter().map(|r| r.nazov.as_str()).collect::<Vec<_>>(), ["Oceľové nebo", "Počasie", "Správy"]);
    assert_eq!(
        (a[0].rok, a[0].hodnotenie, a[0].od),
        (Some(1999), Some(8.4), T0),
        "prvý zdroj má prednosť v čase"
    );
    assert_eq!(a[0].zanre, ["scifi"]);
    assert_eq!(a[1].stanica, "a");

    // archív: starý program sa pridá len mimo rozsahu nového a po hranici
    let stary = Program {
        stanice: vec![s("JAVOR", "Javor")],
        relacie: vec![
            relacia("JAVOR", T0 - 86_400, 60, "Včera"),
            relacia("JAVOR", T0, 60, "Zrušené"),
            relacia("JAVOR", T0 - 40 * 86_400, 60, "Dávno"),
        ],
    };
    let spolu = pripoj_starsie(&p, &stary, T0 - 31 * 86_400);
    let nazvy: Vec<&str> = spolu.relacie_stanice("a").iter().map(|r| r.nazov.as_str()).collect();
    assert_eq!(nazvy, ["Včera", "Oceľové nebo", "Počasie", "Správy"]);
    assert_eq!(spolu.relacia(&format!("a@{}", T0 - 86_400)).map(|r| r.nazov.as_str()), Some("Včera"));
    let dni = rozdel_na_dni(&spolu.relacie, Pasmo::default());
    assert_eq!(dni.keys().cloned().collect::<Vec<_>>(), ["2026-12-25", "2026-12-26"]);
}

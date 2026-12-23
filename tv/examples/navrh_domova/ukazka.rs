//! Ukážkové údaje domovskej obrazovky TV (vymyslené – skutočné dodá systém: čas zo siete, meniny z kalendára mien,
//! počasie, rozpozerané filmy, zdroje). Spoločné pre obrázky návrhu (`examples/navrh.rs`) a skúšky.

#![allow(dead_code)]

use crate::obrazky::plagat;
use orchidea_tv::pocasie::KrajObce;
use orchidea_tv::texty::Jazyk;
use orchidea_tv::udalosti::{
    Cas, Datum, DenPredpovede, DruhZdroja, Meniny, Pocasie, StavPocasia, TitulDomova, UdajeDomova,
};
use orchidea_vzhlad::ikony_aplikacii::Aplikacia;

fn meniny(j: Jazyk) -> Vec<Meniny> {
    let m =
        |k: &str, v: &[&str]| Meniny { krajina: k.into(), mena: v.iter().map(|s| s.to_string()).collect() };
    match j {
        Jazyk::Cs => vec![m("CZ", &["Ondřej"]), m("SK", &["Ondrej", "Andrej"])],
        Jazyk::Sk => vec![m("SK", &["Ondrej", "Andrej"]), m("CZ", &["Ondřej"])],
        // mená bez prekladu (vlastník 5. 12. 2026); keď sa riadok s oboma skupinami nezmestí, ukáže sa len prvá
        Jazyk::En => vec![m("CZ", &["Ondřej"]), m("SK", &["Ondrej", "Andrej"])],
    }
}

/// **H394:** vymyslené tituly Kinovne (žiadne skutočné názvy) – rozpozerané filmy a diel seriálu, jeden dlhý názov,
/// zamknutý a chýbajúci súbor; novo pridané filmy (viac, než sa zmestí – rad sa posúva).
pub fn tituly() -> (Vec<TitulDomova>, Vec<TitulDomova>) {
    let t = |id: &str, n: &str, pn: &str, priebeh: Option<f32>| TitulDomova {
        id: id.into(),
        nazov: n.into(),
        podnazov: Some(pn.into()),
        priebeh,
        zamknute: false,
        dostupne: true,
    };
    let pokracovanie = vec![
        t("p1", "Svetlo nad jazerom", "2023", Some(0.64)),
        t("p2", "Mestá v daždi", "S02E05", Some(0.42)),
        t("p3", "Polárna noc nad severným morom a ďalekými ostrovmi", "2019", Some(0.81)),
        TitulDomova { zamknute: true, ..t("p4", "Hory v hmle", "2021", Some(0.2)) },
    ];
    let mut novinky: Vec<TitulDomova> = [
        "Ohnivá krajina",
        "Tichý prístav",
        "Lesná cesta",
        "Biele noci",
        "Starý most",
        "Modrá rieka",
        "Vietor z juhu",
        "Posledný vlak",
        "Zimná záhrada",
        "Hviezdy nad mestom",
    ]
    .iter()
    .enumerate()
    .map(|(i, n)| t(&format!("n{i}"), n, &format!("{}", 2026 - i), None))
    .collect();
    novinky[3].dostupne = false;
    (pokracovanie, novinky)
}

/// **H394:** plagáty titulov Kinovne na Domove (vymyslené obrázky v šírke plagátu Kinovne × `mierka`); jeden titul
/// bez plagátu – náhradná karta s názvom.
pub fn plagaty(d: &mut orchidea_tv::Domov, mierka: f32) {
    let w = (d.sirka_plagatu() * mierka).ceil() as usize;
    let h = (w as f32 * 1.5) as usize;
    let u = d.udaje().clone();
    for (i, t) in u.pokracovanie.iter().chain(&u.novinky).enumerate().filter(|(_, t)| t.id != "n1") {
        let o = plagat(i + 1, w, h, "");
        let _ = d.nastav_plagat(&t.id, orchidea_tv::s3::Plagat { body: o.body, w: o.w, h: o.h });
    }
}

/// Údaje Domova v jazyku `j` (`_mierka` – do H394 rozmer náhľadov kariet Pokračovať; plagáty dáva [`plagaty`]).
pub fn udaje(j: Jazyk, s_pocasim: bool, _mierka: f32) -> UdajeDomova {
    let (pokracovanie, novinky) = tituly();
    // H383: kód WMO dňa (ikona z 29 druhov)
    let den = |d, stav, max, min, kod| DenPredpovede {
        den_v_tyzdni: d,
        stav,
        max_c: max,
        min_c: min,
        kod: Some(kod),
    };
    UdajeDomova {
        cas: Cas { hodina: 20, minuta: 45 },
        datum: Datum { rok: 2026, mesiac: 11, den: 30, den_v_tyzdni: 1 },
        meniny: meniny(j),
        pocasie: s_pocasim
            .then(|| Pocasie {
                obec: "Bratislava".into(),
                teplota_c: 2,
                stav: StavPocasia::Zamracene,
                predpoved: vec![
                    den(2, StavPocasia::Jasno, 4, 1, 0),
                    den(3, StavPocasia::Polojasno, 6, 2, 2),
                    den(4, StavPocasia::Dazd, 5, 3, 61),
                    // H238: 6 dní (dnes + 6 z tej istej otázky), aj mráz a búrka; H383: 7 dní
                    den(5, StavPocasia::Sneh, -1, -6, 73),
                    den(6, StavPocasia::Hmla, 3, -2, 45),
                    den(7, StavPocasia::Burka, 9, 4, 95),
                    den(1, StavPocasia::Dazd, -10, -14, 80),
                ],
                pocitova_c: Some(-1),
                vietor_kmh: Some(14),
                zrazky_mm: Some(0.2),
                // H238: hodiny od polnoci 30. 11. (vymyslené)
                hodiny: (0..48u8)
                    .map(|i| orchidea_tv::udalosti::HodinaPredpovede {
                        datum: if i < 24 { (2026, 11, 30) } else { (2026, 12, 1) },
                        hodina: i % 24,
                        stav: [
                            StavPocasia::Zamracene,
                            StavPocasia::Dazd,
                            StavPocasia::Hmla,
                            StavPocasia::Polojasno,
                        ][usize::from(i / 3) % 4],
                        teplota_c: [1, 0, -1, -2, -1, 1, 3, 4][usize::from(i / 3) % 8],
                    })
                    .collect(),
                // H383: zamračené večer (noc), východ a západ slnka
                kod: Some(3),
                je_den: Some(false),
                vychod: Some("07:31".into()),
                zapad: Some("15:58".into()),
            })
            .map_or(orchidea_tv::PocasieDomova::Bez, orchidea_tv::PocasieDomova::Udaje),
        pokracovanie,
        novinky,
        zdroje: DruhZdroja::VSETKY.iter().map(|d| (*d, *d != DruhZdroja::Karta)).collect(),
        // H253: ako na krabičke (vlastník 12. 12.: LÝRA → S3 → Živá TV → S2 → …, Stav krabičky namiesto Filmov
        // a seriálov)
        aplikacie: vec![
            Aplikacia::Lyra,
            Aplikacia::MedialnyServer,
            Aplikacia::ZivaTv,
            Aplikacia::Doplnok,
            Aplikacia::StavKrabicky,
            Aplikacia::Nastavenia,
        ],
    }
}

/// Kraje a obce pre okno prvého spustenia Počasia (miestny zoznam v krabičke – ukážka, skutočný dodá systém).
pub fn kraje() -> Vec<KrajObce> {
    let k =
        |n: &str, o: &[&str]| KrajObce { kraj: n.into(), obce: o.iter().map(|s| s.to_string()).collect() };
    vec![
        k(
            "Bratislavský",
            &["Bratislava", "Bernolákovo", "Malacky", "Pezinok", "Senec", "Stupava", "Svätý Jur", "Modra"],
        ),
        k("Trnavský", &["Trnava", "Hlohovec", "Piešťany", "Senica", "Skalica"]),
        k("Trenčiansky", &["Trenčín", "Nové Mesto nad Váhom", "Prievidza", "Púchov"]),
        k("Nitriansky", &["Nitra", "Komárno", "Levice", "Nové Zámky"]),
        k("Žilinský", &["Žilina", "Martin", "Liptovský Mikuláš", "Ružomberok"]),
        k("Banskobystrický", &["Banská Bystrica", "Zvolen", "Lučenec"]),
        k("Prešovský", &["Prešov", "Poprad", "Bardejov"]),
        k("Košický", &["Košice", "Michalovce", "Spišská Nová Ves"]),
    ]
}

/// Ukážkový domov servera S3 (vymyslené tituly – skutočné dodá server), ako by prišiel z `GET /home`.
pub fn domov_s3() -> lyra_s3::typy::Domov {
    let mut filmy = String::new();
    let nazvy = [
        "Svetlo nad jazerom",
        "Mestá v daždi",
        "Polárna noc",
        "Tichý prístav",
        "Posledný vlak",
        "Záhrada pod horami",
        "Zimná cesta",
        "Hlasy z údolia",
        "Ostrov vetra",
    ];
    for (i, n) in nazvy.iter().enumerate() {
        let odznaky = if i == 1 {
            r#"["4K","HDR","DV P8","EAC3 5.1"]"#
        } else if i == 5 {
            r#"["Atmos","AAC 2.0"]"#
        } else {
            "[]"
        };
        let zamok = i == 3;
        let priebeh = if i == 0 { 0.7 } else { 0.0 };
        let popis = if i == 2 {
            r#","overview":"Meteorologička na odľahlej stanici za polárnym kruhom zachytí signál, ktorý tam nemá čo robiť. Kým príde jar, musí zistiť, kto ho vysiela.""#
        } else {
            ""
        };
        filmy.push_str(&format!(
            r#""m{i}":{{"id":"m{i}","kind":"movie","title":"{n}","year":{},"badges":{odznaky},"locked":{zamok},
               "images":{{"poster":"/p/m{i}","backdrop":"/b/m{i}"}},"user_data":{{"progress":{priebeh}}}{popis}}},"#,
            2018 + i
        ));
    }
    let diely = r#""e1":{"id":"e1","kind":"episode","title":"Prvý sneh","series_title":"Horská stanica",
               "season_number":2,"episode_number":3,"images":{"still":"/s/e1"},"user_data":{"progress":0.4},
               "badges":["DV P8","AAC 2.0"]},
             "e2":{"id":"e2","kind":"episode","title":"Most","series_title":"Rieka","season_number":1,
               "episode_number":5,"episode_number_end":6,"images":{"still":"/s/e2"},"user_data":{"progress":0.15},
               "badges":["EAC3 5.1","1080p"]},
             "e3":{"id":"e3","kind":"episode","title":"Návrat","series_title":"Horská stanica","season_number":2,
               "episode_number":4,"available":false,"images":{"still":"/s/e3"}},"#;
    let serialy = r#""s1":{"id":"s1","kind":"series","title":"Horská stanica","year":2023,"images":{"poster":"/p/s1"}},
             "s2":{"id":"s2","kind":"series","title":"Rieka","year":2021,"images":{"poster":"/p/s2"}},
             "s3":{"id":"s3","kind":"series","title":"Stará pošta","year":2019,"images":{"poster":"/p/s3"}},
             "s4":{"id":"s4","kind":"series","title":"Ľudia z prístavu","year":2024,"images":{"poster":"/p/s4"}}"#;
    let json = format!(
        r#"{{"blocks":[
              {{"id":"pokracovat","type":"row","title":"Pokračovať v pozeraní","items":["e1","e2","e3"]}},
              {{"id":"tip","type":"banner","title":"Tip","item_id":"m2"}},
              {{"id":"nove","type":"row","title":"Nové filmy","items":["m0","m1","m2","m3","m4","m5","m6","m7","m8"]}},
              {{"id":"oznam","type":"notice","message":"Údržba servera v nedeľu o 22:00 – asi na 15 minút."}},
              {{"id":"serialy","type":"row","title":"Seriály","items":["s1","s2","s3","s4"]}}
            ],
            "items":{{{filmy}{diely}{serialy}}}}}"#
    );
    lyra_s3::typy::rozober_domov(json.as_bytes()).expect("ukážkový domov")
}

/// Ukážkové obrázky položiek domova S3 (vlastné plagáty a zábery) v šírke kariet.
pub fn obrazky_s3(d: &lyra_s3::typy::Domov) -> Vec<(String, orchidea_tv::s3::Plagat)> {
    d.polozky
        .values()
        .enumerate()
        .map(|(i, p)| {
            let (w, h) = if p.druh == lyra_s3::typy::DruhPolozky::Diel { (336, 189) } else { (210, 315) };
            let o = plagat(i + 1, w, h, "");
            (p.id.clone(), orchidea_tv::s3::Plagat { body: o.body, w: o.w, h: o.h })
        })
        .collect()
}

/// Ukážkový detail filmu S3 (`GET /items/{id}`) – rozpozeraný, s verziou 4K HDR.
pub fn detail_filmu_s3() -> lyra_s3::typy::DetailPolozky {
    let json = r#"{"id":"m2","kind":"movie","title":"Polárna noc","year":2020,"rating":7.8,
        "overview":"Meteorologička na odľahlej stanici za polárnym kruhom zachytí signál, ktorý tam nemá čo robiť. Kým príde jar, musí zistiť, kto ho vysiela – a prečo ho počuje len ona. Komorný príbeh o samote, dôvere a dlhej tme.",
        "images":{"poster":"/p/m2","backdrop":"/b/m2"},"badges":["4K","HDR","Atmos"],
        "user_data":{"position_ms":4200000,"progress":0.62},
        "genres":["Dráma",{"name":"Mysteriózny"}],"runtime_minutes":112,"age_rating":"12+",
        "original_title":"Polar Night",
        "cast":[{"name":"Mária Horská","character":"Ema Lindová","image":"/o/1","person_id":"p1"},
                {"name":"Tomáš Vrba","character":"Kapitán Ruud","image":"/o/2","person_id":"p2"},
                {"name":"Lenka Ševčíková","character":"Dr. Saskia","image":"/o/3","person_id":"p3"},
                {"name":"Ondrej Kalina","character":"Jonas","person_id":"p4"},
                {"name":"Petra Malá","character":"Hlas v rádiu","image":"/o/5","person_id":"p5"},
                {"name":"Juraj Benko","character":"Mechanik","image":"/o/6","person_id":"p6"},
                {"name":"Iveta Krásna","character":"Matka","image":"/o/7","person_id":"p7"},
                {"name":"Marek Dlhý","character":"Pilot","image":"/o/8","person_id":"p8"}],
        "crew":[{"name":"Anna Severová","job":"Director"},{"name":"Anna Severová","job":"Screenplay"},
                {"name":"Pavol Žiak","job":"Screenplay"},{"name":"Viktor Rosa","job":"Original Music Composer"},
                {"name":"Kristína Hájová","job":"Director of Photography"},{"name":"Igor Lesný","job":"Editor"}],
        "preferred_version_id":"v1","versions":[
          {"id":"v1","label":"4K HDR","container":"mkv","duration_ms":6720000,"size":18400000000,
           "resolution_class":"4k","hdr_formats":["HDR10"],"audio_languages":["slk","eng"],
           "subtitle_languages":["slk","ces","eng"],
           "streams":[{"index":0,"kind":"video","codec":"hevc","width":3840,"height":2160,"hdr_formats":["HDR10"]},
             {"index":1,"kind":"audio","codec":"eac3","channels":6,"language":"slk","is_default":true},
             {"index":2,"kind":"audio","codec":"dts","profile":"DTS-HD MA","channels":8,"language":"eng"},
             {"index":3,"kind":"audio","codec":"aac","channels":2,"language":"slk","is_commentary":true,"title":"Komentár režisérky"},
             {"index":4,"kind":"subtitle","codec":"subrip","language":"slk"},
             {"index":5,"kind":"subtitle","codec":"subrip","language":"ces","is_forced":true},
             {"index":6,"kind":"subtitle","codec":"subrip","language":"eng","is_sdh":true}]},
          {"id":"v2","container":"mp4","duration_ms":6715000,"size":4200000000,"resolution_class":"1080p",
           "streams":[{"index":0,"kind":"video","codec":"h264","width":1920,"height":1080},
             {"index":1,"kind":"audio","codec":"aac","channels":2,"language":"slk","is_default":true},
             {"index":2,"kind":"subtitle","codec":"subrip","language":"slk"}]}]}"#;
    lyra_s3::typy::rozober_detail(json.as_bytes()).expect("ukážkový detail filmu")
}

/// Ukážkový detail seriálu S3 – ďalší diel na pozretie je S2 · D3.
pub fn detail_serialu_s3() -> lyra_s3::typy::DetailPolozky {
    let json = r#"{"id":"s1","kind":"series","title":"Horská stanica","year":2023,"rating":8.4,
        "overview":"Záchranári z malej horskej stanice riešia lavíny, stratených turistov aj vlastné tajomstvá.",
        "images":{"poster":"/p/s1","backdrop":"/b/s1"},"genres":["Dráma","Dobrodružný"],"age_rating":"12+",
        "next_item_id":"e1"}"#;
    lyra_s3::typy::rozober_detail(json.as_bytes()).expect("ukážkový detail seriálu")
}

/// Sezóny ukážkového seriálu (`GET /items/s1/children`) – aj špeciály.
pub fn sezony_s3() -> Vec<lyra_s3::typy::SuhrnPolozky> {
    let json = r#"[{"id":"s1x0","kind":"season","title":"Specials","season_number":0},
        {"id":"s1x1","kind":"season","title":"Season 1","season_number":1,"user_data":{"unwatched_count":0}},
        {"id":"s1x2","kind":"season","title":"Season 2","season_number":2,"user_data":{"unwatched_count":5}}]"#;
    lyra_s3::typy::rozober_deti(json.as_bytes()).expect("ukážkové sezóny")
}

/// Diely sezóny ukážkového seriálu (S2: pozreté, rozpozerané, chýbajúci a ďalšie).
pub fn diely_s3(sezona: &str) -> Vec<lyra_s3::typy::SuhrnPolozky> {
    let nazvy = ["Prvý sneh", "Lavína", "Stopy", "Most nad roklinou", "Návrat", "Hmla", "Posledný výstup"];
    let (s, n) = match sezona {
        "s1x1" => (1, 5),
        "s1x2" => (2, 7),
        _ => (0, 2),
    };
    let mut diely = Vec::new();
    for d in 1..=n {
        let id = if s == 2 && d == 3 { "e1".to_string() } else { format!("{sezona}e{d}") };
        let (pozrete, priebeh, dostupne) = match (s, d) {
            (1, _) | (2, 1) | (2, 2) => (true, 0.0, true),
            (2, 3) => (false, 0.4, true),
            (2, 4) => (false, 0.0, false),
            _ => (false, 0.0, true),
        };
        diely.push(format!(
            r#"{{"id":"{id}","kind":"episode","title":"{}","series_id":"s1","series_title":"Horská stanica",
                "season_number":{s},"episode_number":{d},"available":{dostupne},"images":{{"still":"/s/{id}"}},
                "user_data":{{"watched":{pozrete},"progress":{priebeh}}}}}"#,
            nazvy[(d - 1) % nazvy.len()]
        ));
    }
    let json = format!("[{}]", diely.join(","));
    lyra_s3::typy::rozober_deti(json.as_bytes()).expect("ukážkové diely")
}

/// Ukážkový obrázok (vlastný) v rozmere `w × h` pre položku `i`.
pub fn obrazok_s3(i: usize, w: usize, h: usize) -> orchidea_tv::s3::Plagat {
    let o = plagat(i, w, h, "");
    orchidea_tv::s3::Plagat { body: o.body, w: o.w, h: o.h }
}

/// Plán prehrávania dielu (vymyslené údaje): 47 min, úvod, štyri zvukové stopy (jedna nehrateľná), troje titulky.
pub fn plan_s3() -> lyra_s3::typy::Plan {
    lyra_s3::typy::rozober_plan(
        r#"{"method":"direct","url":"/p/1","duration_ms":2820000,
        "audio":{"mode":"copy","source_stream":1},
        "audio_options":[
          {"stream":1,"playable":"direct","codec":"eac3","channels":6,"language":"slk"},
          {"stream":2,"playable":"direct","codec":"ac3","channels":6,"language":"eng"},
          {"stream":3,"playable":"no","codec":"dts","channels":6,"language":"eng"},
          {"stream":4,"playable":"direct","codec":"aac","channels":2,"language":"slk","title":"Komentár režisérky","is_commentary":true}],
        "subtitles":[
          {"id":"emb_1_5","format":"webvtt","delivery":"external","language":"slk","selected":true},
          {"id":"emb_1_6","format":"webvtt","delivery":"external","language":"eng","is_sdh":true},
          {"id":"ext_2","format":"webvtt","delivery":"external","language":"ces","is_forced":true}],
        "segments":[{"kind":"intro","start_ms":60000,"end_ms":130000}],
        "next_item_id":"d4"}"#
            .as_bytes(),
    )
    .expect("plán")
}

/// Titulky WebVTT na ukážku (vymyslený text).
pub const TITULKY_S3: &str = "WEBVTT

00:00:00.500 --> 00:00:03.000
Snežilo celú noc.
Cesta do doliny je zavretá.

00:00:02.500 --> 00:00:04.000 line:0
<c.yellow>[vietor]</c> <i>Počkaj ma pri chate!</i>
";

/// Strana knižnice S3 (`GET /items`, vymyslené tituly): položky `od` až `od + n − 1`, kurzor na ďalšiu.
pub fn strana_s3(seria: &str, od: usize, n: usize, dalsi: Option<&str>) -> lyra_s3::typy::StranaPoloziek {
    const SLOVA: [&str; 12] = [
        "Svetlo", "Mesto", "Noc", "Prístav", "Vlak", "Záhrada", "Cesta", "Hlasy", "Ostrov", "Hory", "Rieka",
        "Les",
    ];
    const DRUHE: [&str; 8] =
        ["nad jazerom", "v daždi", "na severe", "pod horami", "bez mena", "v zime", "z údolia", ""];
    let mut polozky = Vec::new();
    for i in od..od + n {
        let nazov = format!("{} {}", SLOVA[i % SLOVA.len()], DRUHE[(i / SLOVA.len()) % DRUHE.len()]);
        let odznaky = if i % 9 == 1 { r#"["4K","HDR","DV P8","AAC 2.0"]"# } else { "[]" };
        polozky.push(format!(
            r#"{{"id":"{seria}{i}","kind":"movie","title":"{}","year":{},"badges":{odznaky},"locked":{},
               "images":{{"poster":"/p/{seria}{i}"}},"user_data":{{"progress":{}}}}}"#,
            nazov.trim(),
            1990 + i % 35,
            i % 17 == 5,
            if i % 7 == 2 { 0.4 } else { 0.0 }
        ));
    }
    let kurzor = dalsi.map_or("null".to_string(), |k| format!("\"{k}\""));
    let json = format!(r#"{{"items":[{}],"next_cursor":{kurzor}}}"#, polozky.join(","));
    lyra_s3::typy::rozober_stranu(json.as_bytes()).expect("strana")
}

/// Ľavé menu (ukážka všeobecného `LaveMenu` – skúšky správania): Hľadať · Obľúbené ·
/// História | Živá TV · Filmy · Seriály | dole Zdroje; aktívna Živá TV. Skutočné menu IPTV (H170: Živá TV · Filmy ·
/// Seriály hore, menšie písmo) je `orchidea_tv::iptv::menu_iptv`.
pub fn menu_iptv(
    st: orchidea_vzhlad::miery::StupnicaTv,
    rozbalene: bool,
) -> orchidea_tv::lave_menu::LaveMenu<u8> {
    use orchidea_tv::lave_menu::{LaveMenu, PolozkaMenu};
    use orchidea_vzhlad::ikony::Ikona;
    let p = |id: u8, ikona: Ikona, kluc: &'static str, skupina: u8, dole: bool| PolozkaMenu {
        id,
        ikona,
        kluc,
        skupina,
        dole,
    };
    LaveMenu::nove(
        st,
        vec![
            p(0, Ikona::Hladat, "menu.hladat", 0, false),
            p(1, Ikona::Hviezda, "menu.oblubene", 0, false),
            p(2, Ikona::Historia, "menu.historia", 0, false),
            p(3, Ikona::ZivaTv, "menu.ziva_tv", 1, false),
            p(4, Ikona::Film, "menu.filmy", 1, false),
            p(5, Ikona::Serial, "menu.serialy", 1, false),
            p(6, Ikona::Nastavenia, "menu.zdroje", 2, true),
        ],
        3,
        rozbalene,
    )
}

/// Kategórie živej TV (vymyslené, s počtami).
pub fn kategorie_iptv() -> Vec<orchidea_tv::stlpec_kategorii::Kategoria> {
    [
        ("Všetky", 356),
        ("Obľúbené", 12),
        ("Slovenské", 16),
        ("České", 24),
        ("Športové", 69),
        ("Správy", 18),
        ("Filmové", 41),
        ("Deti", 22),
        ("Hudba", 15),
        ("Dokumenty", 27),
        ("Regionálne", 9),
        ("Rádiá", 31),
        ("Zahraničné", 72),
    ]
    .iter()
    .map(|(n, p)| orchidea_tv::stlpec_kategorii::Kategoria { nazov: (*n).into(), pocet: Some(*p) })
    .collect()
}

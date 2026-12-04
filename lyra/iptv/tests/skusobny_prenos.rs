//! Klient IPTV proti **pamäťovému skúšobnému prenosu** – vymyslená služba `iptv.example` s pevnými odpoveďami:
//! zoznam M3U za presmerovaním (relatívne adresy, `url-tvg`), jeden prúd HLS, stránka HTML namiesto zoznamu,
//! presmerovanie z `https://` na `http://` (odmietnuté), slučka presmerovaní, 404; služba Xtream – prihlásenie
//! (aj odmietnuté), kategórie, živé stanice, filmy, detail filmu, seriály, detail seriálu, krátky program
//! a program XMLTV zbalený gzip. Telá prichádzajú po 7 bajtoch (hranice kúskov). Skutočná sieť sa nevolá.

use std::collections::HashSet;
use std::io::{self, Read};
use std::sync::{Arc, Mutex};

use lyra_iptv::{
    Chyba, DruhObsahu, FiltrProgramu, Klient, KlucStanice, Odpoved, PametZdrojov, Prenos, StavIptv, Zdroj,
    ZoznamZdrojov, adresa_dielu, adresa_filmu, adresa_zivej,
};
use orchidea_siet::http::{Hlavicka, Url};

const MENO: &str = "ján";
const HESLO: &str = "Tajné heslo&1";
/// Meno a heslo tak, ako idú v adrese (RFC 3986 2.1).
const OTAZKA: &str = "username=j%C3%A1n&password=Tajn%C3%A9%20heslo%261";

/// Telo odpovede po malých kúskoch.
struct Kusy {
    data: Vec<u8>,
    poloha: usize,
    kusok: usize,
}

impl Read for Kusy {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let n = b.len().min(self.kusok).min(self.data.len() - self.poloha);
        b[..n].copy_from_slice(&self.data[self.poloha..self.poloha + n]);
        self.poloha += n;
        Ok(n)
    }
}

/// Pamäťový prenos: odpovede podľa adresy, záznam požiadaviek.
#[derive(Clone, Default)]
struct SkusobnyPrenos {
    ziadosti: Arc<Mutex<Vec<String>>>,
    user_agent: Arc<Mutex<Vec<String>>>,
}

fn odpoved(stav: u16, polia: &[(&str, &str)], telo: Vec<u8>) -> Odpoved {
    Odpoved {
        hlavicka: Hlavicka {
            stav,
            dovod: "OK".into(),
            polia: polia.iter().map(|(k, v)| (k.to_ascii_lowercase(), v.to_string())).collect(),
        },
        telo: Box::new(Kusy { data: telo, poloha: 0, kusok: 7 }),
    }
}

const ZOZNAM: &str = "#EXTM3U url-tvg=\"http://epg.iptv.example/epg.xml.gz\"\n\
#EXTINF:-1 tvg-id=\"jednotka.sk\" tvg-logo=\"logo/j.png\" group-title=\"Správy\" tvg-chno=\"1\",Jednotka\n\
live/jednotka.m3u8\n\
#EXTINF:-1 tvg-id=\"dvojka.sk\" group-title=\"Správy\" catchup=\"shift\" catchup-days=\"2\",Dvojka\n\
/abs/dvojka.ts\n\
#EXTINF:-1 group-title=\"Hudba\",Rádio\n\
http://radio.iptv.example/r.mp3\n";

fn xmltv() -> String {
    // 4. 12. 2026 19:00 UTC = 1 796 410 800; v súbore čas s pásmom +0100
    let mut x = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE tv SYSTEM \"xmltv.dtd\">\n<tv generator-info-name=\"skúška\">\n\
<channel id=\"jednotka.sk\"><display-name lang=\"en\">One</display-name><display-name lang=\"sk\">Jednotka</display-name><icon src=\"http://iptv.example/j.png\"/></channel>\n\
<channel id=\"cudzi\"><display-name>Cudzí</display-name></channel>\n",
    );
    for (i, (zac, kon)) in
        [("190000", "200000"), ("200000", "203000"), ("203000", "220000")].iter().enumerate()
    {
        x.push_str(&format!(
            "<programme start=\"20261204{zac} +0100\" stop=\"20261204{kon} +0100\" channel=\"jednotka.sk\">\
<title lang=\"en\">Show {i}</title><title lang=\"sk\">Relácia {i} &amp; spol.</title>\
<desc lang=\"sk\"><![CDATA[Popis <b>{i}</b>]]></desc><category lang=\"sk\">Správy</category>\
<episode-num system=\"xmltv_ns\">0.{i}.</episode-num></programme>\n"
        ));
    }
    x.push_str("<programme start=\"20261204190000 +0100\" channel=\"cudzi\"><title>Nechcená</title></programme>\n</tv>\n");
    x
}

fn gzip(d: &[u8]) -> Vec<u8> {
    let mut v = vec![0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 3];
    v.extend(orchidea_formaty::deflate::zbal(d, 6));
    v.extend(orchidea_formaty::kontrola::crc32(d).to_le_bytes());
    v.extend((d.len() as u32).to_le_bytes());
    v
}

impl SkusobnyPrenos {
    fn api(&self, akcia: &str) -> Option<Odpoved> {
        let telo: &str = match akcia {
            "" => {
                r#"{"user_info":{"username":"x","password":"y","message":"","auth":1,"status":"Active","exp_date":"1830000000",
                "is_trial":"0","active_cons":"0","max_connections":"1","allowed_output_formats":["m3u8","ts"]},
                "server_info":{"url":"iptv.example","port":"8080","https_port":"8443","server_protocol":"http","timezone":"Europe/Bratislava"}}"#
            }
            "&action=get_live_categories" => {
                r#"[{"category_id":"1","category_name":"Správy","parent_id":0},{"category_id":"2","category_name":"Šport","parent_id":0},{"category_id":"3","category_name":"Prázdna","parent_id":0}]"#
            }
            "&action=get_live_streams" => {
                r#"[{"num":1,"name":"Jednotka","stream_type":"live","stream_id":101,"stream_icon":"http://iptv.example/j.png",
                "epg_channel_id":"jednotka.sk","category_id":"1","tv_archive":1,"tv_archive_duration":"3"},
                {"num":"7","name":"Šport HD","stream_id":"107","stream_icon":"","epg_channel_id":null,"category_id":"2","tv_archive":0},
                {"num":8,"name":"Bez kategórie","stream_id":108,"category_id":"99"}]"#
            }
            "&action=get_vod_categories" => {
                r#"[{"category_id":"10","category_name":"Filmy SK","parent_id":0}]"#
            }
            "&action=get_vod_streams&category_id=10" => {
                r#"[{"num":1,"name":"Film A","stream_id":501,"stream_icon":"http://iptv.example/a.jpg","rating":"7.5",
                "added":"1764000000","category_id":"10","container_extension":"mkv"}]"#
            }
            "&action=get_vod_info&vod_id=501" => {
                r#"{"info":{"plot":"Dej filmu.","duration_secs":5400,"genre":"Dráma"},"movie_data":{"stream_id":501,"name":"Film A","container_extension":"mkv"}}"#
            }
            "&action=get_series_categories" => {
                r#"[{"category_id":"20","category_name":"Seriály","parent_id":0}]"#
            }
            "&action=get_series" => {
                r#"[{"num":1,"name":"Seriál","series_id":77,"cover":"http://iptv.example/s.jpg","category_id":"20"}]"#
            }
            "&action=get_series_info&series_id=77" => {
                r#"{"seasons":[{"season_number":1,"name":"Séria 1","episode_count":2}],"info":{"name":"Seriál","plot":"P"},
                "episodes":{"1":[{"id":"9002","episode_num":2,"title":"Diel 2","container_extension":"mp4","season":1},
                {"id":"9001","episode_num":1,"title":"Diel 1","container_extension":"mp4","season":1}]}}"#
            }
            "&action=get_short_epg&stream_id=101&limit=2" => {
                r#"{"epg_listings":[{"title":"UmVsw6FjaWEgMA==","description":"","start_timestamp":"1796410800","stop_timestamp":"1796414400","channel_id":"jednotka.sk"},
                {"title":"UmVsw6FjaWEgMQ==","start_timestamp":"1796414400","stop_timestamp":"1796416200","channel_id":"jednotka.sk"}]}"#
            }
            _ => return None,
        };
        Some(odpoved(200, &[("Content-Type", "application/json")], telo.as_bytes().to_vec()))
    }
}

impl Prenos for SkusobnyPrenos {
    fn posli(&mut self, url: &Url, polia: &[(&str, &str)]) -> Result<Odpoved, Chyba> {
        self.ziadosti.lock().unwrap().push(url.to_string());
        if let Some((_, ua)) = polia.iter().find(|(k, _)| k.eq_ignore_ascii_case("user-agent")) {
            self.user_agent.lock().unwrap().push(ua.to_string());
        }
        let cesta = url.cesta.as_str();
        let o = match (url.zabezpecene, url.hostitel.as_str(), cesta) {
            (false, "iptv.example", "/zoznam.m3u") => {
                odpoved(302, &[("Location", "http://cdn.iptv.example/z/zoznam.m3u")], Vec::new())
            }
            (false, "cdn.iptv.example", "/z/zoznam.m3u") => odpoved(200, &[], ZOZNAM.as_bytes().to_vec()),
            (false, "iptv.example", "/hls/kanal.m3u8") => {
                odpoved(200, &[], b"#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:6,\nseg1.ts\n".to_vec())
            }
            (false, "iptv.example", "/chyba.m3u") => {
                odpoved(200, &[], b"<html><body>Prihl\xC3\xA1ste sa</body></html>\n".to_vec())
            }
            (true, "secure.iptv.example", "/a.m3u") => {
                odpoved(301, &[("Location", "http://iptv.example/zoznam.m3u")], Vec::new())
            }
            (false, "iptv.example", "/slucka") => odpoved(302, &[("Location", "/slucka")], Vec::new()),
            (false, "epg.iptv.example", "/epg.xml.gz") => odpoved(200, &[], gzip(xmltv().as_bytes())),
            (false, "iptv.example", c) if c.starts_with("/player_api.php?") => {
                let otazka = &c["/player_api.php?".len()..];
                match otazka.strip_prefix(OTAZKA) {
                    Some(akcia) => self.api(akcia).unwrap_or_else(|| odpoved(404, &[], Vec::new())),
                    None => odpoved(200, &[], br#"{"user_info":{"auth":0,"status":"Disabled"}}"#.to_vec()),
                }
            }
            (false, "iptv.example", c) if c == format!("/xmltv.php?{OTAZKA}") => {
                odpoved(200, &[], gzip(xmltv().as_bytes()))
            }
            _ => odpoved(404, &[], b"nie je".to_vec()),
        };
        Ok(o)
    }
}

fn klient() -> (Klient, SkusobnyPrenos) {
    let p = SkusobnyPrenos::default();
    (Klient::novy(Box::new(p.clone())), p)
}

fn bez_tajomstiev(t: &str) {
    for zle in [HESLO, "Tajn%C3%A9", MENO, "j%C3%A1n"] {
        assert!(!t.contains(zle), "tajomstvo „{zle}“ v texte: {t}");
    }
}

#[test]
fn m3u_za_presmerovanim_a_program_zo_zoznamu() {
    let (mut k, prenos) = klient();
    let mut zdroje = ZoznamZdrojov::default();
    let z = zdroje.pridaj("Domov", Zdroj::m3u("iptv.example/zoznam.m3u", None).unwrap()).unwrap().clone();
    let v = k.stanice(&z).unwrap();
    assert_eq!(v.stanice.len(), 3);
    // relatívne adresy voči adrese po presmerovaní
    assert_eq!(v.stanice[0].adresa.odkaz(), "http://cdn.iptv.example/z/live/jednotka.m3u8");
    assert_eq!(v.stanice[1].adresa.odkaz(), "http://cdn.iptv.example/abs/dvojka.ts");
    assert_eq!(v.stanice[0].logo.as_deref(), Some("http://cdn.iptv.example/z/logo/j.png"));
    assert_eq!(v.stanice[1].archiv.as_ref().and_then(|a| a.sposob.as_deref()), Some("shift"));
    assert_eq!(
        v.skupiny.iter().map(|s| (s.meno.as_str(), s.pocet)).collect::<Vec<_>>(),
        [("Správy", 2), ("Hudba", 1)]
    );
    assert_eq!(v.program[0].odkaz(), "http://epg.iptv.example/epg.xml.gz");
    // program zo zoznamu: len stanice zoznamu (jednotka.sk, dvojka.sk), okno okolo 4. 12. 2026 19:15 UTC
    let teraz = 1_796_411_700;
    let p = k.program_zdroja(&v, &FiltrProgramu::okolo(teraz)).unwrap();
    assert_eq!(
        p.kanaly.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
        ["jednotka.sk"],
        "cudzí kanál nie"
    );
    assert_eq!(p.kanaly[0].meno.as_deref(), Some("Jednotka"), "slovenčina pred angličtinou");
    let (t, d) = p.teraz_a_dalej("jednotka.sk", teraz);
    let t = t.unwrap();
    assert_eq!(
        (t.nazov.as_str(), t.zaciatok, t.koniec),
        ("Relácia 1 & spol.", 1_796_410_800, Some(1_796_412_600))
    );
    assert_eq!(t.popis.as_deref(), Some("Popis <b>1</b>"));
    assert_eq!((t.kategorie.clone(), t.epizoda.as_deref()), (vec!["Správy".to_string()], Some("S01E02")));
    assert_eq!(d.unwrap().nazov, "Relácia 2 & spol.");
    assert_eq!(p.relacie("cudzi").len(), 0);
    let z = prenos.ziadosti.lock().unwrap().clone();
    assert_eq!(
        z,
        [
            "http://iptv.example/zoznam.m3u",
            "http://cdn.iptv.example/z/zoznam.m3u",
            "http://epg.iptv.example/epg.xml.gz"
        ]
    );
}

#[test]
fn m3u_chyby_a_hls() {
    let (mut k, _) = klient();
    let h = k.nacitaj_m3u("http://iptv.example/hls/kanal.m3u8").unwrap();
    assert_eq!((h.stanice.len(), h.stanice[0].meno.as_str()), (1, "kanal.m3u8"));
    assert!(matches!(k.nacitaj_m3u("http://iptv.example/chyba.m3u"), Err(Chyba::Odpoved(_))), "stránka HTML");
    assert!(matches!(k.nacitaj_m3u("http://iptv.example/nic.m3u"), Err(Chyba::Stav(404))));
    let e = k.nacitaj_m3u("https://secure.iptv.example/a.m3u").unwrap_err();
    assert!(matches!(e, Chyba::Siet(_)), "z https na http sa nejde – {e}");
    assert!(matches!(k.nacitaj_m3u("http://iptv.example/slucka"), Err(Chyba::Siet(_))));
    k.limity.bajtov_m3u = 100;
    assert!(matches!(k.nacitaj_m3u("http://iptv.example/zoznam.m3u"), Err(Chyba::Limit(_))));
}

#[test]
fn xtream_zive_filmy_serialy_program() {
    let (mut k, prenos) = klient();
    k.user_agent = Some("LYRA-skuska/1".into());
    let mut zdroje = ZoznamZdrojov::default();
    let z = zdroje
        .pridaj("Služba", Zdroj::xtream("http://iptv.example:8080/", MENO, HESLO).unwrap())
        .unwrap()
        .clone();
    // port 8080 v zdroji, prenos porovnáva len hostiteľa
    let p = z.zdroj.prihlasenie().unwrap();
    let u = k.xtream_ucet(&p).unwrap();
    assert_eq!((u.pripona(), u.najviac_spojeni), ("ts", Some(1)));
    let v = k.stanice(&z).unwrap();
    assert_eq!(v.stanice.len(), 3);
    assert_eq!(v.skupiny.iter().map(|s| s.meno.as_str()).collect::<Vec<_>>(), ["Správy", "Šport", "99"]);
    let j = &v.stanice[0];
    assert_eq!(
        (j.kluc.clone(), j.cislo, j.epg_id.as_deref()),
        (KlucStanice::xtream("z1", 101), 1, Some("jednotka.sk"))
    );
    assert_eq!(j.archiv.as_ref().and_then(|a| a.dni), Some(3));
    assert_eq!(j.adresa, adresa_zivej(&p, 101, "ts"));
    assert_eq!(j.adresa.odkaz(), "http://iptv.example:8080/live/j%C3%A1n/Tajn%C3%A9%20heslo%261/101.ts");
    assert_eq!(v.stanice[1].cislo, 7);
    bez_tajomstiev(&format!("{v:?} {z:?} {zdroje:?}"));

    // filmy
    let kat = k.xtream_kategorie(&p, DruhObsahu::Filmy).unwrap();
    let f = k.xtream_filmy(&p, Some(&kat[0].id)).unwrap();
    assert_eq!((f.len(), f[0].pripona.as_deref()), (1, Some("mkv")));
    let d = k.xtream_film(&p, f[0].id).unwrap();
    assert_eq!(
        (d.popis.as_deref(), d.trvanie_s, d.zaner.as_deref()),
        (Some("Dej filmu."), Some(5400), Some("Dráma"))
    );
    assert!(adresa_filmu(&p, &d.film).odkaz().ends_with("/movie/j%C3%A1n/Tajn%C3%A9%20heslo%261/501.mkv"));
    // seriály
    assert_eq!(k.xtream_kategorie(&p, DruhObsahu::Serialy).unwrap()[0].meno, "Seriály");
    let s = k.xtream_serialy(&p, None).unwrap();
    let ds = k.xtream_serial(&p, s[0].id).unwrap();
    assert_eq!(ds.diely.iter().map(|d| d.meno.as_str()).collect::<Vec<_>>(), ["Diel 1", "Diel 2"]);
    assert_eq!(
        adresa_dielu(&p, &ds.diely[0]).na_zobrazenie(),
        "http://iptv.example:8080/series/…/…/9001.mp4"
    );
    // krátky program a XMLTV služby
    let e = k.xtream_kratke_epg(&p, 101, Some(2)).unwrap();
    assert_eq!(e.iter().map(|r| r.nazov.as_str()).collect::<Vec<_>>(), ["Relácia 0", "Relácia 1"]);
    let filter = FiltrProgramu::okolo(1_796_412_600).len_kanaly(["jednotka.sk".to_string()]);
    let program = k.program_zdroja(&v, &filter).unwrap();
    assert_eq!((program.pocet_relacii(), program.nenacitanych), (3, 0));

    let z = prenos.ziadosti.lock().unwrap().clone();
    assert!(z.iter().all(|a| a.starts_with("http://iptv.example:8080/")), "{z:?}");
    assert!(z.iter().any(|a| a.ends_with("action=get_vod_info&vod_id=501")));
    assert!(prenos.user_agent.lock().unwrap().iter().all(|u| u == "LYRA-skuska/1"));
}

#[test]
fn xtream_odmietnute_prihlasenie_bez_hesla_v_chybe() {
    let (mut k, _) = klient();
    let z = Zdroj::xtream("iptv.example:8080", MENO, "zle heslo").unwrap();
    let p = z.prihlasenie().unwrap();
    let e = k.xtream_ucet(&p).unwrap_err();
    assert!(matches!(&e, Chyba::Prihlasenie(Some(s)) if s == "Disabled"), "{e:?}");
    bez_tajomstiev(&format!("{e} {e:?}"));
    // neznáma akcia → 404 s dobrým heslom
    let p = Zdroj::xtream("iptv.example:8080", MENO, HESLO).unwrap().prihlasenie().unwrap();
    assert!(matches!(k.xtream_serial(&p, 5), Err(Chyba::Stav(404))));
}

#[test]
fn zdroje_a_oblubene_cez_ulozenie() {
    let (mut k, _) = klient();
    let mut karta = PametZdrojov::default();
    let mut zdroje = ZoznamZdrojov::nacitaj(&mut karta).unwrap();
    assert!(zdroje.zdroje.is_empty());
    zdroje.pridaj("Služba", Zdroj::xtream("iptv.example:8080", MENO, HESLO).unwrap()).unwrap();
    zdroje.pridaj("Domov", Zdroj::m3u("http://iptv.example/zoznam.m3u", None).unwrap()).unwrap();
    zdroje.uloz(&mut karta).unwrap();
    let zdroje = ZoznamZdrojov::nacitaj(&mut karta).unwrap();
    let v = k.stanice(zdroje.zdroj("z1").unwrap()).unwrap();
    let mut stav = StavIptv::nacitaj(&mut karta).unwrap();
    stav.prepni_oblubenu(&v.stanice[1].kluc).unwrap();
    stav.nastav_poslednu(&v.stanice[0].kluc).unwrap();
    stav.uloz(&mut karta).unwrap();
    // nové načítanie zoznamu (iné poradie by nevadilo) – obľúbené a posledná podľa kľúča
    let v2 = k.stanice(zdroje.zdroj("z1").unwrap()).unwrap();
    let stav2 = StavIptv::nacitaj(&mut karta).unwrap();
    assert_eq!(v2.oblubene(&stav2).iter().map(|s| s.meno.as_str()).collect::<Vec<_>>(), ["Šport HD"]);
    assert_eq!(v2.podla_kluca(stav2.posledna.as_ref().unwrap()).unwrap().meno, "Jednotka");
    let mut ids: HashSet<String> = HashSet::new();
    for z in &zdroje.zdroje {
        assert!(ids.insert(z.id.clone()));
    }
    bez_tajomstiev(&format!("{karta:?} {zdroje:?} {stav2:?}"));
}

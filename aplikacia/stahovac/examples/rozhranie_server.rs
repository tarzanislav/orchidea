//! **Rozhranie v prehliadači nad skutočným riadením** (vývoj a skúšky vzhľadu, nie program pre používateľa).
//!
//! `cargo run -p orchidea-stahovac --example rozhranie_server -- <priečinok zostavenej stránky> [port] [hudba]` spustí na
//! 127.0.0.1 stránku programu, za ňou to isté riadenie ako vo Windows a vymyslenú službu Xtream s vymysleným
//! programom. Žiadny skutočný účet, žiadna cudzia sieť. `hudba` je priečinok, ktorý „vyberie“ tlačidlo Vybrať priečinok
//! v LÝRE; súbory sa len čítajú. Prehrávač tu nie je.

#[path = "../tests/skusobny/mod.rs"]
mod skusobny;

use orchidea_stahovac::hostitel::Hostitel;
use orchidea_stahovac::rad::stahovac_siete;
use orchidea_stahovac::riadenie::{Prostredie, ZiadostOkna};
use orchidea_stahovac::tajne::UloziskoTajnych;
use orchidea_stahovac::testovaci;
use skusobny::{Odpoved, Server, sluzba};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

const STANICE: [(&str, &str, u32); 14] = [
    ("Orbis Jeden", "1", 30),
    ("Orbis Dva", "1", 30),
    ("Lipa TV", "1", 7),
    ("Kino Vesna", "2", 7),
    ("Kino Vesna 2", "2", 7),
    ("Kino Jeseň", "2", 7),
    ("Polárka Šport", "3", 2),
    ("Polárka Šport 2", "3", 0),
    ("Delfín", "4", 7),
    ("Žabka", "4", 7),
    ("Atlas Príroda", "5", 7),
    ("Atlas Veda", "5", 7),
    ("Mesto 24", "1", 0),
    ("Retro Projektor", "2", 7),
];
const RELACIE: [(&str, &str, i64); 16] = [
    ("Raňajky s Orbisom", "Spravodajstvo, počasie a hostia v štúdiu.", 120),
    ("Strážcovia močiara (3)", "Dokumentárny seriál. Bociany sa vracajú na hniezda.", 50),
    ("Kuchyňa pod lipou", "Varíme zo zásob.", 40),
    (
        "Maják na konci sveta",
        "Dobrodružný film. Strážca majáka nájde na pobreží starú mapu a s ňou loď, ktorá nemala existovať. (2019)",
        115,
    ),
    ("Poludňajšie správy", "Prehľad dňa.", 30),
    ("Dom na kopci II (7)", "Rodinný seriál. Sestry predávajú dom a nachádzajú listy starej mamy.", 55),
    ("Zlatý lístok", "Súťaž.", 45),
    ("Vlaky, ktoré už nejazdia", "Dokument o zabudnutých tratiach.", 60),
    ("Rozprávka pred spaním", "O troch oriešnikoch a jednej veveričke.", 20),
    ("Večerné správy", "Prehľad dňa.", 35),
    ("Orchidárium", "Film. Botanička hľadá stratený kvet a nájde brata. (2021)", 125),
    ("Nočná linka 14", "Kriminálny seriál.", 55),
    ("Koncert v opere", "Záznam z otvorenia sezóny.", 95),
    ("Polnočné kino: Tieň", "Film. Fotograf nájde na starom negatíve samého seba. (1987)", 100),
    ("Hviezdna obloha", "Magazín.", 30),
    ("Teleshopping", "", 90),
];

fn hodiny() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Verejná stránka stanice s vymysleným programom (tvar JOJ a hudobnej slučky), ostatné servery „neodpovedajú“.
fn stranka_stanice(adresa: &str) -> Result<(u16, String), String> {
    let den = adresa.rsplit('=').next().unwrap_or_default();
    let mut c = den.split('-').filter_map(|x| x.parse::<i64>().ok());
    let (Some(r), Some(m), Some(d)) = (c.next(), c.next(), c.next()) else { return Err("nejde".into()) };
    let zaciatok = orchidea_pomocky::datum::dni_z_datumu(r, m as u32, d as u32) * 86_400 + 4 * 3600;
    let cas = |t: i64| {
        let (r, m, d) = orchidea_pomocky::datum::datum_z_dni(t.div_euclid(86_400));
        let s = t.rem_euclid(86_400);
        format!("{r:04}-{m:02}-{d:02}T{:02}:{:02}:00Z", s / 3600, s / 60 % 60)
    };
    if adresa.contains("joj.sk") {
        let stanica = |id: usize| {
            let (mut v, mut t, mut i) = (Vec::new(), zaciatok, id * 5);
            while t < zaciatok + 86_400 {
                let (n, o, min) = RELACIE[i % RELACIE.len()];
                v.push(format!(
                    r#"{{"title":"{n}","description":"{o}","start_at":"{}","end_at":"{}"}}"#,
                    cas(t),
                    cas(t + min * 60)
                ));
                (t, i) = (t + min * 60, i + 1);
            }
            format!(r#""{id}":[{}]"#, v.join(","))
        };
        let v: Vec<_> = [1, 2, 3, 5, 6, 10, 11, 12, 15, 16].map(stanica).into();
        return Ok((200, format!("{{{}}}", v.join(","))));
    }
    if adresa.contains("rebel") || adresa.contains("relax") {
        let v: Vec<_> = (0..12)
            .map(|h| format!(r#"<tr><td class="text-muted">{:02}:20</td><th><div><span class="mr-3 text-nowrap">Hudba {h}</span></div></th></tr>"#, h * 2))
            .collect();
        return Ok((
            200,
            format!(
                r#"<div data-program><h2 class="mt-0">Den {d}. {m}. {r}</h2><table><tbody>{}</tbody></table></div>"#,
                v.join("")
            ),
        ));
    }
    Err("nejde".into())
}

fn program(id: u64) -> Odpoved {
    let teraz = hodiny();
    let den = (teraz / 86_400) * 86_400 - 3600 + 5 * 3600;
    let mut v = Vec::new();
    let mut t = den - 9 * 86_400;
    let mut i = id as usize * 5;
    while t < den + 4 * 86_400 {
        let (n, o, min) = RELACIE[i % RELACIE.len()];
        v.push(format!(
            r#"{{"title":"{n}","description":"{o}","start_timestamp":"{t}","stop_timestamp":"{}","has_archive":1}}"#,
            t + min * 60
        ));
        t += min * 60;
        i += 1 + (id as usize % 3);
    }
    Odpoved::json(&format!(r#"{{"epg_listings":[{}]}}"#, v.join(",")))
}

/// Archív: hlavný zoznam HLS s tromi zvukmi a titulkami; segmenty idú pomaly, aby bolo vidieť priebeh.
fn archiv(cesta: &str) -> Odpoved {
    let zoznam = |t: String| Odpoved { stav: 200, telo: t.into_bytes(), ..Odpoved::default() };
    if cesta.contains("/timeshift/") {
        return zoznam(
            "#EXTM3U\n\
             #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"Slovensky\",LANGUAGE=\"sk\",DEFAULT=YES,AUTOSELECT=YES,URI=\"/z/a_sk.m3u8\"\n\
             #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"Cesky\",LANGUAGE=\"cs\",URI=\"/z/a_cs.m3u8\"\n\
             #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"Original\",LANGUAGE=\"en\",URI=\"/z/a_en.m3u8\"\n\
             #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"Opis\",LANGUAGE=\"qad\",URI=\"/z/a_qad.m3u8\"\n\
             #EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"t\",NAME=\"Titulky\",LANGUAGE=\"sk\",FORCED=NO,URI=\"/z/t_sk.m3u8\"\n\
             #EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"t\",NAME=\"Vynutene\",LANGUAGE=\"sk\",FORCED=YES,URI=\"/z/t_skf.m3u8\"\n\
             #EXT-X-STREAM-INF:BANDWIDTH=7653000,CODECS=\"avc1.640028,mp4a.40.2\",RESOLUTION=1920x1080,AUDIO=\"a\",SUBTITLES=\"t\"\n\
             /z/v.m3u8\n"
                .into(),
        );
    }
    if let Some(meno) = cesta.strip_prefix("/z/").and_then(|c| c.strip_suffix(".m3u8")) {
        let mut t = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:6\n#EXT-X-MAP:URI=\"/s/init.mp4\"\n"
            .to_string();
        for i in 0..900 {
            t += &format!("#EXTINF:6.0,\n/s/{meno}-{i}.m4s\n");
        }
        return zoznam(t + "#EXT-X-ENDLIST\n");
    }
    std::thread::sleep(Duration::from_millis(60));
    let mut telo = 700_000u32.to_be_bytes().to_vec();
    telo.extend_from_slice(if cesta.ends_with(".mp4") { b"ftypiso6" } else { b"stypmsdh" });
    telo.resize(700_000, 0);
    Odpoved { stav: 200, telo, ..Odpoved::default() }
}

/// Adresa vymyslenej služby, aby zoznamy vedeli uviesť obrázky; známa je až po spustení.
static ADRESA: std::sync::OnceLock<String> = std::sync::OnceLock::new();
const OBRAZOK: &[u8] = include_bytes!("../../../pc/rozhranie/public/orchidea.png");
const PRVE: [&str; 9] =
    ["Tichý", "Posledný", "Zlatý", "Stratený", "Nočný", "Lipový", "Biely", "Ďaleký", "Šťastný"];
const DRUHE: [&str; 11] = [
    "maják",
    "vlak",
    "ostrov",
    "mlyn",
    "orech",
    "strážca údolia pri rieke",
    "list",
    "les",
    "hodinár",
    "most",
    "čln",
];

/// Tisíc vymyslených filmov alebo sto seriálov v ôsmich kategóriách; každý siedmy je bez obrázka.
fn tituly(serial: bool) -> Odpoved {
    let adresa = ADRESA.get().map(String::as_str).unwrap_or_default();
    let v: Vec<String> = (0..if serial { 100 } else { 1000 })
        .map(|i| {
            let nazov = format!("SK | {} {} {}", PRVE[i % 9], DRUHE[i % 11], i / 99 + 1);
            let obrazok = if i % 7 == 6 { String::new() } else { format!("{adresa}/obrazky/{i}.png") };
            let (rok, znamka, kategoria) = (1960 + i * 7 % 67, i * 13 % 101, 30 + i % 8);
            if serial {
                format!(
                    r#"{{"series_id":{},"name":"{nazov}","cover":"{obrazok}","genre":"Dráma","releaseDate":"{rok}-05-01","rating":"{}","last_modified":"{}","category_id":"{kategoria}"}}"#,
                    7000 + i,
                    znamka as f64 / 10.0,
                    1_700_000_000 + i
                )
            } else {
                format!(
                    r#"{{"stream_id":{},"name":"{nazov}","stream_icon":"{obrazok}","year":"{rok}","rating":"{}","added":"{}","category_id":"{kategoria}","container_extension":"mkv"}}"#,
                    5000 + i,
                    znamka as f64 / 10.0,
                    1_700_000_000 + i
                )
            }
        })
        .collect();
    Odpoved::json(&format!("[{}]", v.join(",")))
}

fn kategorie_titulov() -> Odpoved {
    let mena = [
        "SK Akčné",
        "SK Komédie",
        "SK Rodinné a detské filmy s dabingom",
        "CZ Dráma",
        "CZ Dokumenty",
        "EN Sci-Fi",
        "EN Thriller",
        "4K",
    ];
    let v: Vec<String> = mena
        .iter()
        .enumerate()
        .map(|(i, m)| format!(r#"{{"category_id":"{}","category_name":"{m}"}}"#, 30 + i))
        .collect();
    Odpoved::json(&format!("[{}]", v.join(",")))
}

fn detail(serial: bool, id: usize) -> Odpoved {
    let adresa = ADRESA.get().map(String::as_str).unwrap_or_default();
    let nazov = format!("{} {}", PRVE[id % 9], DRUHE[id % 11]);
    let info = format!(
        r#""plot":"Strážca opusteného majáka zachytí volanie lode, ktorá sa podľa záznamov potopila pred štyridsiatimi rokmi.","genre":"Dráma","cast":"Adam Nikto, Eva Lipová, Peter Brezový","director":"Jana Vymyslená","country":"Slovensko","backdrop_path":["{adresa}/obrazky/pozadie.png"]"#
    );
    if !serial {
        return Odpoved::json(&format!(
            r#"{{"info":{{{info},"o_name":"The Quiet Original","duration_secs":6120}},"movie_data":{{"stream_id":{id},"name":"{nazov}","container_extension":"mkv"}}}}"#
        ));
    }
    let diel = |s: usize, d: usize| {
        format!(
            r#"{{"id":"{}","episode_num":{d},"season":{s},"title":"Kapitola {d}","container_extension":"mkv","info":{{"duration_secs":2700,"plot":"Čo sa stalo v {d}. noci.","movie_image":"{adresa}/obrazky/diel{d}.png"}}}}"#,
            id * 100 + s * 20 + d
        )
    };
    let seria = |s: usize| {
        let v: Vec<String> = (1..=8).map(|d| diel(s, d)).collect();
        format!(r#""{s}":[{}]"#, v.join(","))
    };
    Odpoved::json(&format!(
        r#"{{"info":{{"name":"{nazov}",{info}}},"episodes":{{{},{}}}}}"#,
        seria(1),
        seria(2)
    ))
}

fn vymyslena_sluzba() -> Server {
    let s = Server::spusti(|p, n| match p.akcia() {
        Some("get_vod_categories" | "get_series_categories") => kategorie_titulov(),
        Some("get_vod_streams") => tituly(false),
        Some("get_series") => tituly(true),
        Some("get_vod_info") => detail(false, p.otazka["vod_id"].parse().unwrap_or(0)),
        Some("get_series_info") => detail(true, p.otazka["series_id"].parse().unwrap_or(0)),
        None if p.cesta.starts_with("/obrazky/") => {
            Odpoved { stav: 200, telo: OBRAZOK.into(), ..Odpoved::default() }
        }
        Some("get_live_categories") => Odpoved::json(
            r#"[{"category_id":"1","category_name":"Všeobecné"},{"category_id":"2","category_name":"Filmové"},{"category_id":"3","category_name":"Šport"},{"category_id":"4","category_name":"Pre deti"},{"category_id":"5","category_name":"Dokumenty"}]"#,
        ),
        Some("get_live_streams") => {
            let v: Vec<String> = STANICE
                .iter()
                .enumerate()
                .map(|(i, (m, k, d))| {
                    format!(
                        r#"{{"num":{},"stream_id":{},"name":"{m}","category_id":"{k}","tv_archive":{},"tv_archive_duration":{d}}}"#,
                        i + 1,
                        100 + i,
                        u8::from(*d > 0)
                    )
                })
                .collect();
            Odpoved::json(&format!("[{}]", v.join(",")))
        }
        Some("get_simple_data_table") => program(p.otazka["stream_id"].parse().unwrap_or(100)),
        Some(_) => sluzba(p, n),
        None if p.cesta == "/player_api.php" => sluzba(p, n),
        None => archiv(&p.cesta),
    });
    let _ = ADRESA.set(s.adresa());
    s
}

type Udalosti = Arc<(Mutex<Vec<String>>, Condvar)>;

fn odpovedz(s: &mut TcpStream, stav: &str, typ: &str, telo: &[u8]) {
    let h = format!(
        "HTTP/1.1 {stav}\r\nContent-Type: {typ}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        telo.len()
    );
    let _ = s.write_all(h.as_bytes()).and_then(|()| s.write_all(telo));
}

fn obsluz(mut s: TcpStream, koren: &Path, h: &Hostitel, udalosti: &Udalosti) -> Option<()> {
    let mut r = BufReader::new(s.try_clone().ok()?);
    let mut prvy = String::new();
    r.read_line(&mut prvy).ok()?;
    let mut dlzka = 0;
    loop {
        let mut l = String::new();
        r.read_line(&mut l).ok()?;
        if l.trim().is_empty() {
            break;
        }
        if let Some(n) = l.to_ascii_lowercase().strip_prefix("content-length:") {
            dlzka = n.trim().parse().ok()?;
        }
    }
    let cesta = prvy.split(' ').nth(1)?.split('?').next()?.to_string();
    match cesta.as_str() {
        "/most" => {
            let mut telo = vec![0; dlzka];
            r.read_exact(&mut telo).ok()?;
            let t = String::from_utf8_lossy(&telo).into_owned();
            // server počúva bez overenia, príkaz by poslala hocijaká stránka v prehliadači
            if t.contains("vymena") && !t.contains("nastavenia") {
                odpovedz(&mut s, "403 Forbidden", "text/plain", b"");
                return None;
            }
            let o = h.prikaz(t);
            odpovedz(&mut s, "200 OK", "application/json", o.as_bytes());
        }
        "/udalost" => {
            let (zamok, cond) = &**udalosti;
            let q = zamok.lock().ok()?;
            let (mut q, _) = cond.wait_timeout_while(q, Duration::from_secs(15), |q| q.is_empty()).ok()?;
            let v = std::mem::take(&mut *q);
            drop(q);
            odpovedz(&mut s, "200 OK", "application/json", format!("[{}]", v.join(",")).as_bytes());
        }
        c => {
            let c = if c == "/" { "program.html" } else { c.trim_start_matches('/') };
            let typ = match c.rsplit('.').next() {
                Some("html") => "text/html; charset=utf-8",
                Some("js") => "text/javascript",
                Some("css") => "text/css",
                Some("png") => "image/png",
                _ => "application/octet-stream",
            };
            match std::fs::read(koren.join(c)) {
                Ok(b) if !c.contains("..") => odpovedz(&mut s, "200 OK", typ, &b),
                _ => odpovedz(&mut s, "404 Not Found", "text/plain", b"nie je"),
            }
        }
    }
    Some(())
}

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let koren = PathBuf::from(args.next().unwrap_or_else(|| "pc/okno/stranka".into()));
    let port: u16 = args.next().and_then(|p| p.parse().ok()).unwrap_or(8777);
    let hudba = args.next().map(PathBuf::from);
    let sluzba = vymyslena_sluzba();
    let priecinok = std::env::temp_dir().join(format!("orchidea-rozhranie-{port}"));
    let _ = std::fs::remove_dir_all(&priecinok);
    std::fs::create_dir_all(&priecinok)?;
    let videa = priecinok.join("videa");
    // spoločný priečinok s Večernicou; vymyslené súbory doň dá ten, kto skúša
    let vymena = priecinok.join("vymena");
    let nastavenia = format!("priecinok={}\nna_stiahnutie={}\n", videa.display(), vymena.display());
    std::fs::write(priecinok.join("nastavenia.txt"), nastavenia)?;
    let prostredie = move |testovaci: bool| Prostredie {
        priecinok: if testovaci { priecinok.join(testovaci::PRIECINOK) } else { priecinok.clone() },
        ucet: testovaci.then(testovaci::ucet).flatten(),
        hodiny,
        pasmo_min: 60,
        uloz_ucet: |_, _| Ok(()),
        stahovac: stahovac_siete(),
        vyber_priecinka: false,
        tajne: UloziskoTajnych { uloz: |_, _, _| Ok(()), nacitaj: |_, _| None, zmaz: |_, _| Ok(()) },
        ucty: skusobny::ulozisko_uctov(),
        verejne: Box::new(stranka_stanice),
        testovaci,
    };
    // názvy staníc testovacieho režimu, aby sa kvôli nim nešlo na internet
    let katalog = ["sk.jednotka", "sk.dvojka", "sk.joj", "sk.ta3", "cz.ct1", "cz.ct2"].iter().zip(STANICE);
    let katalog =
        katalog.map(|(id, s)| format!(r#"{{"id":"{id}","nazov":"{}","krajina":"SK","plati":["SK"]}}"#, s.0));
    let katalog = katalog.collect::<Vec<_>>().join(",");
    let katalog = format!(r#"{{"format":"katalog-stanic","verzia":1,"stanice":[{katalog}]}}"#);
    if let Ok(k) = orchidea_tvprogram::stanice::KatalogStanic::citaj(&katalog) {
        orchidea_stahovac::siet::nastav_katalog(k);
    }
    let udalosti: Udalosti = Arc::default();
    let u = udalosti.clone();
    let ciel: Arc<OnceLock<Hostitel>> = Arc::default();
    let c = ciel.clone();
    let h = Hostitel::spusti(
        prostredie(false),
        Box::new(move |ano| Ok(prostredie(ano))),
        None,
        move |t| {
            if let Ok(mut q) = u.0.lock() {
                q.push(t);
                u.1.notify_all();
            }
        },
        move |z| match (z, &hudba, c.get()) {
            (ZiadostOkna::VyberHudbu(_), Some(p), Some(h)) => h.vybrana_hudba(p.clone()),
            (z, ..) => println!("žiadosť okna: {z:?}"),
        },
    )?;
    let _ = ciel.set(h.clone());
    println!(
        "rozhranie http://127.0.0.1:{port}/ · skúšobná služba {} (meno {}, heslo {})",
        sluzba.adresa(),
        skusobny::MENO,
        skusobny::HESLO
    );
    for s in TcpListener::bind(("127.0.0.1", port))?.incoming().flatten() {
        let (koren, h, udalosti) = (koren.clone(), h.clone(), udalosti.clone());
        std::thread::spawn(move || obsluz(s, &koren, &h, &udalosti));
    }
    Ok(())
}

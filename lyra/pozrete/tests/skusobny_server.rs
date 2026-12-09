//! Klient služby sledovania pozretého proti **vlastnému skúšobnému serveru** – malý server HTTP/1.1 napísaný tu
//! (len `std::net`), ktorý odpovedá podľa opisu rozhrania: stav v koreni, účet (overenie tokenu, 401, zmena,
//! profil, odhlásenie), tokeny rozhrania, katalóg (preklad id, hľadanie, objavovanie, tituly podľa vnútorného id,
//! sezóna, import podľa TMDb, žánre, filter), prehrávanie (všetky akcie, kontrola percent, podľa vnútorného id),
//! pozreté pre všetky druhy cieľa, hromadné označenie s počtami, stav a postup, história so stránkovaním,
//! rozpozerané, ďalší diel, štatistiky, kalendár, „chcem vidieť“, obľúbené, hodnotenia, vlastné zoznamy
//! (vytvorenie, zmena, poradie, kópia, zmazanie, stránkovanie podľa `item_count`), 429 s `Retry-After` a fronta
//! pri výpadku siete. Skutočná služba sa v CI nikdy nevolá.
//!
//! WebAssembly nemá zásuvky ani vlákna – tam sa tieto skúšky nezostavia (čisté časti skúša `src`).
#![cfg(not(target_family = "wasm"))]

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use lyra_pozrete::{
    Akcia, Chyba, Ciel, DruhKatalogu, DruhMedia, ExterneId, FilterKatalogu, Hlasenie, Hodnotenie,
    HromadnePozrete, Identifikatory, Klient, Objav, PametFronty, PolozkaZoznamu, Rozpozerane, Strana, Strop,
    SuborFronty, TrvalaFronta, UdajeZoznamu, UdalostFronty, Viditelnost, VnutornyCiel, VnutornyTitul,
    ZaznamFronty,
};
use orchidea_media::json::{self, Json};

const TOKEN: &str = "TOKEN-SKUSKA-7f3a";

// ------------------------------------------------------------------------------------- skúšobný server

#[derive(Debug, Default)]
struct Ziadost {
    metoda: String,
    cesta: String,
    otazka: String,
    polia: Vec<(String, String)>,
    telo: Vec<u8>,
}

/// Percentové dekódovanie (RFC 3986 2.1).
fn dekoduj(t: &str) -> String {
    let b = t.as_bytes();
    let mut v = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(x) = u8::from_str_radix(&t[i + 1..i + 3], 16)
        {
            v.push(x);
            i += 3;
            continue;
        }
        v.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&v).into_owned()
}

impl Ziadost {
    fn pole(&self, k: &str) -> Option<&str> {
        self.polia.iter().find(|(m, _)| m.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
    }

    fn json(&self) -> Json {
        json::rozober(&self.telo).unwrap_or(Json::Null)
    }

    fn telo_text(&self) -> String {
        String::from_utf8_lossy(&self.telo).into_owned()
    }

    fn parameter(&self, k: &str) -> Option<String> {
        self.otazka.split('&').find_map(|c| c.strip_prefix(k)?.strip_prefix('=')).map(dekoduj)
    }

    fn cislo(&self, k: &str) -> Option<u64> {
        self.parameter(k)?.parse().ok()
    }
}

/// Zoznam na serveri.
#[derive(Debug, Clone, Default)]
struct ZoznamServera {
    id: String,
    nazov: String,
    popis: String,
    viditelnost: String,
    /// (media_type, media_id)
    polozky: Vec<(String, u64)>,
}

/// Stav servera – čo prišlo (skúšky to overia) a údaje používateľa.
#[derive(Debug, Default)]
struct Stav {
    /// „METÓDA cesta?otázka“ v poradí príchodu
    log: Vec<String>,
    /// telá zmien v poradí príchodu: „METÓDA cesta telo“
    tela: Vec<String>,
    /// najbližšie odpovede 429 (s hodnotou `Retry-After`)
    pretazenie: Vec<Option<&'static str>>,
    odhlaseny: bool,
    zrusene_tokeny: Vec<String>,
    jazyk: String,
    chcem_vidiet: Vec<u64>,
    oblubene: Vec<u64>,
    hodnotenia: Vec<(u64, u64)>,
    zoznamy: Vec<ZoznamServera>,
    dalsie_id: u32,
}

struct Server {
    adresa: String,
    stav: Arc<Mutex<Stav>>,
}

impl Server {
    fn stav(&self) -> std::sync::MutexGuard<'_, Stav> {
        self.stav.lock().unwrap()
    }

    fn klient(&self) -> Klient {
        Klient::cez_siet(&self.adresa, Some(TOKEN), None).unwrap().s_cakanim(Box::new(|_| {}))
    }

    /// Počet požiadaviek, ktoré prišli.
    fn poziadaviek(&self) -> usize {
        self.stav().log.len()
    }

    fn posledna(&self) -> String {
        self.stav().log.last().cloned().unwrap_or_default()
    }

    fn posledne_telo(&self) -> String {
        self.stav().tela.last().cloned().unwrap_or_default()
    }
}

fn spusti() -> Server {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let velky = ZoznamServera {
        id: "velky".into(),
        nazov: "Velky".into(),
        viditelnost: "public".into(),
        polozky: (1..=1000).map(|i| ("movie".to_string(), i)).collect(),
        ..ZoznamServera::default()
    };
    let stav = Arc::new(Mutex::new(Stav { jazyk: "sk".into(), zoznamy: vec![velky], ..Stav::default() }));
    let s = stav.clone();
    thread::spawn(move || {
        for spojenie in l.incoming() {
            let Ok(spojenie) = spojenie else { continue };
            let stav = s.clone();
            thread::spawn(move || {
                let _ = obsluz(spojenie, &stav);
            });
        }
    });
    Server { adresa: format!("http://127.0.0.1:{port}"), stav }
}

fn precitaj(s: &mut BufReader<TcpStream>) -> io::Result<Ziadost> {
    let mut riadok = String::new();
    s.read_line(&mut riadok)?;
    let mut casti = riadok.split_whitespace();
    let metoda = casti.next().unwrap_or_default().to_string();
    let ciel = casti.next().unwrap_or_default();
    let (cesta, otazka) = ciel.split_once('?').unwrap_or((ciel, ""));
    let mut z = Ziadost { metoda, cesta: cesta.into(), otazka: otazka.into(), ..Ziadost::default() };
    loop {
        riadok.clear();
        s.read_line(&mut riadok)?;
        let r = riadok.trim_end();
        if r.is_empty() {
            break;
        }
        if let Some((k, v)) = r.split_once(':') {
            z.polia.push((k.trim().into(), v.trim().into()));
        }
    }
    let dlzka: usize = z.pole("content-length").and_then(|d| d.parse().ok()).unwrap_or(0);
    z.telo = vec![0; dlzka];
    s.read_exact(&mut z.telo)?;
    Ok(z)
}

fn dovod(stav: u16) -> &'static str {
    match stav {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        406 => "Not Acceptable",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Content",
        429 => "Too Many Requests",
        _ => "Iny",
    }
}

fn odpovedz(s: &mut TcpStream, stav: u16, polia: &[(&str, String)], telo: &str) -> io::Result<()> {
    let mut h =
        format!("HTTP/1.1 {stav} {}\r\nContent-Type: application/json\r\nConnection: close\r\n", dovod(stav));
    for (k, v) in polia {
        h += &format!("{k}: {v}\r\n");
    }
    h += &format!("Content-Length: {}\r\n\r\n", telo.len());
    s.write_all(h.as_bytes())?;
    s.write_all(telo.as_bytes())
}

fn ok(s: &mut TcpStream, telo: &str) -> io::Result<()> {
    odpovedz(s, 200, &[], telo)
}

fn bez_obsahu(s: &mut TcpStream) -> io::Result<()> {
    odpovedz(s, 204, &[], "")
}

fn chyba(s: &mut TcpStream, stav: u16, kod: &str) -> io::Result<()> {
    odpovedz(s, stav, &[], &format!(r#"{{"error":{{"code":"{kod}","message":"{}"}}}}"#, dovod(stav)))
}

/// Strana zo zoznamu podľa `limit` (predvolený, strop) a `offset`.
fn strana<T: Clone>(z: &Ziadost, vsetko: &[T], predvolene: u64, strop: u64) -> Vec<T> {
    let limit = z.cislo("limit").unwrap_or(predvolene);
    assert!(limit <= strop, "klient má limit obmedziť na strop {strop} – prišlo {limit}");
    let offset = z.cislo("offset").unwrap_or(0) as usize;
    vsetko.iter().skip(offset).take(limit as usize).cloned().collect()
}

fn film_json(tmdb: u64) -> String {
    format!(
        r#"{{"id":"m{tmdb}","title":"Film {tmdb}","year":2019,"ids":{{"tmdb":{tmdb},"imdb":"tt{tmdb:07}"}}}}"#
    )
}

fn polozky_json(polozky: &[String]) -> String {
    format!("[{}]", polozky.join(","))
}

/// tmdb filmu z tela cieľa (`{"movie": {"tmdb": …}}`).
fn tmdb_ciela(j: &Json) -> u64 {
    j.kluc("movie").or_else(|| j.kluc("show")).and_then(|m| m.kluc("tmdb")).and_then(Json::cele).unwrap_or(0)
}

/// Overí tvar cieľa: práve jeden z `movie`/`show`, identifikátory neprázdne, diel so `season` a `number`.
fn over_ciel(j: &Json) -> bool {
    let ids_ok = |o: Option<&Json>| matches!(o, Some(Json::Objekt(v)) if !v.is_empty());
    match (j.kluc("movie"), j.kluc("show")) {
        (Some(m), None) => ids_ok(Some(m)),
        (None, Some(s)) => {
            ids_ok(Some(s))
                && match j.kluc("episode") {
                    Some(e) => {
                        e.kluc("season").and_then(Json::cele).is_some()
                            && e.kluc("number").and_then(Json::cele).is_some()
                    }
                    None => true,
                }
        }
        _ => false,
    }
}

fn zoznam_json(z: &ZoznamServera, polozky: Option<&[(String, u64)]>) -> String {
    let mut t = format!(
        r#"{{"id":"{}","name":"{}","description":"{}","visibility":"{}","item_count":{}"#,
        z.id,
        z.nazov,
        z.popis,
        z.viditelnost,
        z.polozky.len()
    );
    if let Some(p) = polozky {
        let p: Vec<String> = p
            .iter()
            .map(|(typ, id)| format!(r#"{{"media_type":"{typ}","media_id":{id},"{typ}":{{"title":"T{id}","ids":{{"tmdb":{id}}}}}}}"#))
            .collect();
        t += &format!(r#","items":[{}]"#, p.join(","));
    }
    t + "}"
}

fn obsluz(spojenie: TcpStream, stav: &Mutex<Stav>) -> io::Result<()> {
    let mut r = BufReader::new(spojenie.try_clone()?);
    let mut s = spojenie;
    let z = precitaj(&mut r)?;
    let zaznam = if z.otazka.is_empty() {
        format!("{} {}", z.metoda, z.cesta)
    } else {
        format!("{} {}?{}", z.metoda, z.cesta, z.otazka)
    };
    {
        let mut st = stav.lock().unwrap();
        st.log.push(zaznam);
        if !z.telo.is_empty() {
            st.tela.push(format!("{} {} {}", z.metoda, z.cesta, z.telo_text()));
        }
    }
    // stav služby v koreni, bez tokenu
    if (z.metoda.as_str(), z.cesta.as_str()) == ("GET", "/health") {
        assert_eq!(z.pole("authorization"), None, "/health bez tokenu");
        return ok(&mut s, r#"{"status":"ok"}"#);
    }
    let Some(cesta) = z.cesta.strip_prefix("/api/v1") else { return chyba(&mut s, 404, "not_found") };
    let cesta = cesta.to_string();
    {
        let mut st = stav.lock().unwrap();
        if st.odhlaseny || z.pole("authorization") != Some(&format!("Bearer {TOKEN}")) {
            drop(st);
            return chyba(&mut s, 401, "invalid_token");
        }
        if !st.pretazenie.is_empty() {
            let po = st.pretazenie.remove(0);
            drop(st);
            let polia: Vec<(&str, String)> = po.map(|p| ("Retry-After", p.to_string())).into_iter().collect();
            return odpovedz(&mut s, 429, &polia, r#"{"error":"rate_limited"}"#);
        }
    }
    if !z.telo.is_empty() && z.pole("content-type") != Some("application/json") {
        return chyba(&mut s, 415, "unsupported_media_type");
    }
    if !z.pole("accept").unwrap_or_default().contains("application/json") {
        return chyba(&mut s, 406, "not_acceptable");
    }
    let j = z.json();
    let casti: Vec<&str> = cesta.trim_start_matches('/').split('/').collect();
    match (z.metoda.as_str(), casti.as_slice()) {
        // ------------------------------------------------------------------------------------ účet
        ("GET", ["auth", "me"]) => {
            let jazyk = stav.lock().unwrap().jazyk.clone();
            ok(
                &mut s,
                &format!(
                    r#"{{"id":1,"username":"skusobny","language":"{jazyk}","email":"e@priklad.invalid"}}"#
                ),
            )
        }
        ("PATCH", ["auth", "me"]) => {
            let jazyk = j.kluc("language").and_then(Json::text).unwrap_or_default();
            stav.lock().unwrap().jazyk = jazyk.clone();
            ok(&mut s, &format!(r#"{{"id":1,"username":"skusobny","language":"{jazyk}"}}"#))
        }
        ("GET", ["auth", "profile"]) => {
            ok(&mut s, r#"{"user":{"id":1,"display_name":"Skusobny"},"bio":null}"#)
        }
        ("POST", ["auth", "logout"]) => {
            assert!(z.telo.is_empty());
            stav.lock().unwrap().odhlaseny = true;
            bez_obsahu(&mut s)
        }
        ("GET", ["tokens"]) => ok(
            &mut s,
            r#"[{"id":"t1","name":"krabicka 1","created_at":"2026-12-01T10:00:00Z","last_used_at":null}]"#,
        ),
        ("POST", ["tokens"]) => {
            let meno = j.kluc("name").and_then(Json::text).unwrap_or_default();
            odpovedz(
                &mut s,
                201,
                &[],
                &format!(
                    r#"{{"id":"t2","name":"{meno}","token":"TAJNE-NOVY-123","created_at":"2026-12-03T12:00:00Z"}}"#
                ),
            )
        }
        ("DELETE", ["tokens", id]) if *id == "t2" => {
            stav.lock().unwrap().zrusene_tokeny.push(id.to_string());
            bez_obsahu(&mut s)
        }
        // --------------------------------------------------------------------------------- katalóg
        ("GET", ["catalog", "lookup"]) => {
            match (z.parameter("tmdb").as_deref(), z.parameter("imdb").as_deref()) {
                (Some("603"), None) => ok(
                    &mut s,
                    &format!(
                        r#"[{{"type":"movie","movie":{}}},{{"type":"show","show":{{"id":"s603","title":"Serial 603","ids":{{"tmdb":603}}}}}}]"#,
                        film_json(603)
                    ),
                ),
                (None, Some("tt0000550")) => {
                    ok(&mut s, &format!(r#"{{"type":"movie","movie":{}}}"#, film_json(550)))
                }
                _ => chyba(&mut s, 404, "not_found"),
            }
        }
        ("GET", ["catalog", druh @ ("movies" | "shows"), "search"]) => {
            let q = z.parameter("q").unwrap_or_default();
            let typ = if *druh == "movies" { "movie" } else { "show" };
            ok(
                &mut s,
                &format!(
                    r#"{{"results":[{{"type":"{typ}","title":"{q}","year":2001,"tmdb_id":"77"}}],"total":1}}"#
                ),
            )
        }
        ("GET", ["catalog", "movies", "discover"]) => {
            let druh = z.parameter("kind").unwrap_or_default();
            assert!(["trending", "popular", "new"].contains(&druh.as_str()));
            let n = strana(&z, &(1..=30).map(film_json).collect::<Vec<_>>(), 20, 50);
            ok(&mut s, &polozky_json(&n))
        }
        ("GET", ["catalog", "movies", "tmdb", t]) if *t == "550" => ok(&mut s, &film_json(550)),
        ("GET", ["catalog", _, "tmdb", _]) => chyba(&mut s, 404, "not_found"),
        ("GET", ["catalog", "genres", d @ ("movie" | "tv")]) => {
            let lang = z.parameter("lang").unwrap_or_default();
            ok(
                &mut s,
                &format!(
                    r#"{{"genres":[{{"id":18,"name":"Drama-{d}-{lang}"}},{{"id":35,"name":"Komedia"}}]}}"#
                ),
            )
        }
        ("GET", ["catalog", "movies" | "shows", "filter"]) => {
            assert_eq!(
                (z.parameter("genre").as_deref(), z.parameter("year").as_deref()),
                (Some("18"), Some("2019"))
            );
            ok(&mut s, &polozky_json(&[film_json(1), film_json(2)]))
        }
        ("GET", ["catalog", "movies", "m1"]) => ok(&mut s, &film_json(1)),
        ("GET", ["catalog", "shows", "s1"]) => ok(
            &mut s,
            r#"{"id":"s1","title":"Serial 1","first_air_date":"2011-04-17","ids":{"tmdb":1399},
               "seasons":[{"number":1,"episode_count":10},{"number":2,"episode_count":10}]}"#,
        ),
        ("GET", ["catalog", "shows", "s1", "seasons", n]) => {
            let d: Vec<String> = (1..=3)
                .map(|e| format!(r#"{{"id":"e{n}{e}","season":{n},"number":{e},"title":"Diel {e}"}}"#))
                .collect();
            ok(&mut s, &format!(r#"{{"episodes":{}}}"#, polozky_json(&d)))
        }
        // ------------------------------------------------------------------------------ prehrávanie
        ("POST", ["scrobble"]) => {
            assert!(over_ciel(&j), "cieľ scrobble: {}", z.telo_text());
            scrobble_odpoved(&mut s, &j)
        }
        ("POST", ["scrobble", "movies" | "episodes", _]) => {
            assert!(j.kluc("movie").is_none() && j.kluc("show").is_none(), "pri vnútornom id cieľ v ceste");
            scrobble_odpoved(&mut s, &j)
        }
        ("GET", ["scrobble", "movies", "m1"]) => {
            ok(&mut s, r#"{"progress":42.5,"position":1234,"paused_at":"x"}"#)
        }
        ("GET", ["scrobble", "movies" | "episodes", id]) if *id != "continue" => {
            chyba(&mut s, 404, "not_found")
        }
        // --------------------------------------------------------------------------------- pozreté
        ("POST" | "DELETE", ["watched"]) => {
            assert!(over_ciel(&j), "cieľ: {}", z.telo_text());
            if tmdb_ciela(&j) == 404_404 {
                return chyba(&mut s, 404, "title_not_found");
            }
            if z.metoda == "POST" {
                odpovedz(&mut s, 201, &[], r#"{"added":1}"#)
            } else {
                ok(&mut s, r#"{"deleted":1}"#)
            }
        }
        ("POST", ["sync", d @ ("watched" | "unwatched")]) => {
            let filmy: Vec<&Json> = j.kluc("movies").map(Json::prvky).unwrap_or_default();
            let diely: Vec<&Json> = j.kluc("episodes").map(Json::prvky).unwrap_or_default();
            for e in &diely {
                assert!(e.kluc("show").is_some() && e.kluc("season").is_some() && e.kluc("number").is_some());
            }
            let nezname: Vec<String> = filmy
                .iter()
                .filter(|f| f.kluc("tmdb").and_then(Json::cele) == Some(999_999))
                .map(|f| f.zapis())
                .collect();
            let n = filmy.len() - nezname.len();
            let kluc = if *d == "watched" { "added" } else { "deleted" };
            ok(
                &mut s,
                &format!(
                    r#"{{"{kluc}":{{"movies":{n},"episodes":{}}},"not_found":{{"movies":[{}],"episodes":[]}}}}"#,
                    diely.len(),
                    nezname.join(",")
                ),
            )
        }
        ("GET", ["state"]) => match z.parameter("type").as_deref() {
            Some("movie") => {
                ok(&mut s, r#"{"watched":true,"plays":2,"last_watched_at":"2026-12-01T21:00:00Z"}"#)
            }
            Some("show") => {
                let total = z.cislo("total").unwrap_or(0);
                ok(
                    &mut s,
                    &format!(
                        r#"{{"watched":false,"progress":{{"completed":3,"total":{total}}},"next_episode":{{"season":1,"number":4}}}}"#
                    ),
                )
            }
            Some("episode") => {
                assert!(z.parameter("season").is_some() && z.parameter("number").is_some());
                ok(&mut s, r#"{"watched":true,"plays":1}"#)
            }
            _ => chyba(&mut s, 400, "invalid_type"),
        },
        ("POST", ["progress"]) => {
            let total = j.kluc("total").and_then(Json::cele).unwrap_or(0);
            assert!(j.kluc("show").is_some());
            ok(&mut s, &format!(r#"{{"completed":{total},"aired":{total},"next_episode":null}}"#))
        }
        // --------------------------------------------------------------------- sledovanie podľa id
        ("POST" | "DELETE", ["tracking", "movies" | "episodes" | "shows", _, "watch"])
        | ("POST" | "DELETE", ["tracking", "shows", _, "seasons", _, "watch"]) => {
            if z.metoda == "POST" {
                odpovedz(&mut s, 201, &[], r#"{"ok":true}"#)
            } else {
                bez_obsahu(&mut s)
            }
        }
        ("GET", ["tracking", "movies", "m1", "state"]) => {
            ok(&mut s, r#"{"state":{"is_watched":true,"plays":3}}"#)
        }
        ("GET", ["tracking", "shows", "s1", "progress"]) => ok(
            &mut s,
            r#"{"watched_episodes":5,"total_episodes":20,"next_episode":{"season":1,"number":6,"title":"Siesty"}}"#,
        ),
        ("GET", ["tracking", "next-up"]) => {
            let v: Vec<String> = (1..=15)
                .map(|i| format!(r#"{{"show":{{"title":"S{i}","ids":{{"tmdb":{i}}}}},"next_episode":{{"season":1,"number":2}}}}"#))
                .collect();
            ok(&mut s, &polozky_json(&strana(&z, &v, 12, 500)))
        }
        ("GET", ["tracking", "stats"]) => {
            ok(&mut s, r#"{"movies":{"watched":12,"minutes":1400},"episodes":{"watched":40},"minutes":3000}"#)
        }
        ("GET", ["tracking", "history"]) => {
            let druh = z.parameter("kind");
            let v: Vec<String> = (1..=7)
                .map(|i| {
                    format!(
                        r#"{{"id":{i},"type":"movie","watched_at":"2026-11-0{i}T20:00:00Z","movie":{}}}"#,
                        film_json(i)
                    )
                })
                .collect();
            let v = if druh.as_deref() == Some("episode") { Vec::new() } else { v };
            ok(&mut s, &polozky_json(&strana(&z, &v, 100, 200)))
        }
        ("GET", ["scrobble", "continue"]) => {
            let v: Vec<String> = (1..=2)
                .map(|i| format!(r#"{{"progress":{}.5,"paused_at":"x","movie":{}}}"#, i * 10, film_json(i)))
                .collect();
            ok(&mut s, &polozky_json(&strana(&z, &v, 20, 100)))
        }
        ("GET", ["scrobble", "episodes", "continue"]) => ok(
            &mut s,
            r#"[{"progress":33.3,"show":{"title":"S","ids":{"tmdb":1399}},"episode":{"season":2,"number":3}}]"#,
        ),
        ("GET", ["scrobble", "shows", "continue"]) => {
            ok(&mut s, r#"{"items":[{"show":{"title":"S","ids":{"tmdb":1399}},"progress":25.0}]}"#)
        }
        ("GET", ["calendar", "upcoming"]) => ok(
            &mut s,
            r#"[{"type":"episode","show_title":"S","title":"Novy","season_number":3,"episode_number":1,"air_date":"2026-12-24","show_ids":{"tmdb":1399}}]"#,
        ),
        // ------------------------------------------------------------- chcem vidieť, obľúbené, hodnotenia
        (m, [z_ @ ("watchlist" | "favorites")]) => {
            let mut st = stav.lock().unwrap();
            let v = if *z_ == "watchlist" { &mut st.chcem_vidiet } else { &mut st.oblubene };
            match m {
                "GET" => {
                    let p: Vec<String> = v
                        .iter()
                        .map(|t| format!(r#"{{"listed_at":"x","movie":{}}}"#, film_json(*t)))
                        .collect();
                    let strop = if *z_ == "watchlist" { 500 } else { 50 };
                    let p = strana(&z, &p, 50, strop);
                    drop(st);
                    ok(&mut s, &polozky_json(&p))
                }
                "POST" => {
                    assert!(over_ciel(&j));
                    v.push(tmdb_ciela(&j));
                    drop(st);
                    odpovedz(&mut s, 201, &[], r#"{"added":1}"#)
                }
                "DELETE" => {
                    let t = tmdb_ciela(&j);
                    v.retain(|x| *x != t);
                    drop(st);
                    bez_obsahu(&mut s)
                }
                _ => chyba(&mut s, 405, "method"),
            }
        }
        ("GET", [z_ @ ("watchlist" | "favorites"), "status"]) => {
            let t = z.cislo("tmdb").unwrap_or(0);
            assert_eq!(z.parameter("type").as_deref(), Some("movie"));
            let st = stav.lock().unwrap();
            let je = if *z_ == "watchlist" { st.chcem_vidiet.contains(&t) } else { st.oblubene.contains(&t) };
            let kluc = if *z_ == "watchlist" { "in_watchlist" } else { "is_favorite" };
            drop(st);
            ok(&mut s, &format!(r#"{{"{kluc}":{je}}}"#))
        }
        ("GET", ["ratings"]) => {
            let p: Vec<String> = stav
                .lock()
                .unwrap()
                .hodnotenia
                .iter()
                .map(|(t, h)| format!(r#"{{"rating":{h},"rated_at":"x","movie":{}}}"#, film_json(*t)))
                .collect();
            ok(&mut s, &polozky_json(&strana(&z, &p, 50, 100)))
        }
        ("PUT", ["ratings"]) => {
            let h = j.kluc("rating").and_then(Json::cele).unwrap_or(0);
            if !(1..=10).contains(&h) {
                return chyba(&mut s, 422, "invalid_rating");
            }
            let t = tmdb_ciela(&j);
            let mut st = stav.lock().unwrap();
            st.hodnotenia.retain(|x| x.0 != t);
            st.hodnotenia.push((t, h));
            drop(st);
            ok(&mut s, &format!(r#"{{"rating":{h}}}"#))
        }
        ("DELETE", ["ratings"]) => {
            let t = tmdb_ciela(&j);
            stav.lock().unwrap().hodnotenia.retain(|x| x.0 != t);
            bez_obsahu(&mut s)
        }
        ("GET", ["ratings", "status"]) => {
            let t = z.cislo("tmdb").unwrap_or(0);
            let h = stav.lock().unwrap().hodnotenia.iter().find(|x| x.0 == t).map(|x| x.1);
            match h {
                Some(h) => ok(&mut s, &format!(r#"{{"rated":true,"rating":{{"value":{h}}}}}"#)),
                None => ok(&mut s, r#"{"rated":false,"rating":null}"#),
            }
        }
        // ------------------------------------------------------------------------------- zoznamy
        ("GET", ["lists"]) => {
            let st = stav.lock().unwrap();
            let v: Vec<String> = st.zoznamy.iter().map(|z| zoznam_json(z, None)).collect();
            drop(st);
            ok(&mut s, &polozky_json(&v))
        }
        ("POST", ["lists"]) => {
            let mut st = stav.lock().unwrap();
            st.dalsie_id += 1;
            let n = ZoznamServera {
                id: format!("L{}", st.dalsie_id),
                nazov: j.kluc("name").and_then(Json::text).unwrap_or_default(),
                popis: j.kluc("description").and_then(Json::text).unwrap_or_default(),
                viditelnost: j.kluc("visibility").and_then(Json::text).unwrap_or("private".into()),
                polozky: Vec::new(),
            };
            let t = zoznam_json(&n, None);
            st.zoznamy.push(n);
            drop(st);
            odpovedz(&mut s, 201, &[], &t)
        }
        (m, ["lists", id, rest @ ..]) => {
            let mut st = stav.lock().unwrap();
            let Some(i) = st.zoznamy.iter().position(|l| l.id == *id) else {
                drop(st);
                return chyba(&mut s, 404, "list_not_found");
            };
            match (m, rest) {
                ("GET", []) => {
                    let p = strana(&z, &st.zoznamy[i].polozky, 500, 500);
                    let t = zoznam_json(&st.zoznamy[i], Some(&p));
                    drop(st);
                    ok(&mut s, &t)
                }
                ("PATCH", []) => {
                    let l = &mut st.zoznamy[i];
                    if let Some(n) = j.kluc("name").and_then(Json::text) {
                        l.nazov = n;
                    }
                    if let Some(d) = j.kluc("description").and_then(Json::text) {
                        l.popis = d;
                    }
                    if let Some(v) = j.kluc("visibility").and_then(Json::text) {
                        l.viditelnost = v;
                    }
                    let t = zoznam_json(l, None);
                    drop(st);
                    ok(&mut s, &t)
                }
                ("DELETE", []) => {
                    st.zoznamy.remove(i);
                    drop(st);
                    bez_obsahu(&mut s)
                }
                ("POST", ["copy"]) => {
                    st.dalsie_id += 1;
                    let mut k = st.zoznamy[i].clone();
                    k.id = format!("L{}", st.dalsie_id);
                    k.viditelnost = "private".into();
                    let t = zoznam_json(&k, None);
                    st.zoznamy.push(k);
                    drop(st);
                    odpovedz(&mut s, 201, &[], &t)
                }
                ("POST", ["items"]) => {
                    assert!(over_ciel(&j));
                    let typ = if j.kluc("movie").is_some() { "movie" } else { "show" };
                    st.zoznamy[i].polozky.push((typ.into(), tmdb_ciela(&j)));
                    drop(st);
                    odpovedz(&mut s, 201, &[], r#"{"added":1}"#)
                }
                ("DELETE", ["items"]) => {
                    let typ = j.kluc("media_type").and_then(Json::text).unwrap_or_default();
                    let mid = j.kluc("media_id").and_then(Json::cele).unwrap_or(0);
                    st.zoznamy[i].polozky.retain(|p| !(p.0 == typ && p.1 == mid));
                    drop(st);
                    bez_obsahu(&mut s)
                }
                ("PUT", ["items", "position"]) => {
                    let typ = j.kluc("media_type").and_then(Json::text).unwrap_or_default();
                    let mid = j.kluc("media_id").and_then(Json::cele).unwrap_or(0);
                    let poz = j.kluc("position").and_then(Json::cele).unwrap_or(0) as usize;
                    let l = &mut st.zoznamy[i];
                    let Some(k) = l.polozky.iter().position(|p| p.0 == typ && p.1 == mid) else {
                        drop(st);
                        return chyba(&mut s, 404, "item_not_found");
                    };
                    let p = l.polozky.remove(k);
                    l.polozky.insert(poz.min(l.polozky.len()), p);
                    drop(st);
                    ok(&mut s, r#"{"ok":true}"#)
                }
                _ => {
                    drop(st);
                    chyba(&mut s, 404, "not_found")
                }
            }
        }
        _ => chyba(&mut s, 404, "not_found"),
    }
}

/// Odpoveď na scrobble: kontrola akcie a percent (0–100, najviac jedno desatinné miesto).
fn scrobble_odpoved(s: &mut TcpStream, j: &Json) -> io::Result<()> {
    let akcia = j.kluc("action").and_then(Json::text).unwrap_or_default();
    assert!(["start", "pause", "stop", "clear"].contains(&akcia.as_str()), "akcia {akcia}");
    let Some(Json::Cislo(p)) = j.kluc("progress") else { panic!("progress musí byť číslo") };
    let des = p.split_once('.').map_or(0, |(_, d)| d.len());
    assert!(des <= 1, "jedno desatinné miesto: {p}");
    let hodnota: f64 = p.parse().unwrap();
    assert!((0.0..=100.0).contains(&hodnota), "0–100: {p}");
    let pozrete = akcia == "stop" && hodnota >= 80.0;
    ok(s, &format!(r#"{{"id":5,"action":"{akcia}","progress":{p},"watched":{pozrete}}}"#))
}

// ------------------------------------------------------------------------------------------- skúšky

fn film(tmdb: u64) -> Ciel {
    Ciel::Film(Identifikatory::tmdb(tmdb))
}

#[test]
fn ucet_overenie_a_tokeny() {
    let server = spusti();
    let mut k = server.klient();
    assert!(k.zdravie().unwrap());
    assert_eq!(server.posledna(), "GET /health", "stav v koreni služby");
    let ja = k.ja().unwrap();
    assert_eq!(
        (ja.id.as_deref(), ja.meno.as_deref(), ja.jazyk.as_deref()),
        (Some("1"), Some("skusobny"), Some("sk"))
    );
    assert!(
        !format!("{ja:?}").contains("skusobny") && !format!("{ja:?}").contains("e@"),
        "meno ani e-mail do záznamu"
    );

    // zlý token – 401, token nikde v chybe
    let mut zly = Klient::cez_siet(&server.adresa, Some("ZLY-TOKEN-1"), None).unwrap();
    let e = zly.ja().unwrap_err();
    assert!(e.neprihlasene(), "{e}");
    assert!(!format!("{e} {e:?} {zly:?}").contains("ZLY-TOKEN"), "token nejde do chyby ani do záznamu");
    assert!(!format!("{k:?}").contains(TOKEN) && !format!("{k:?}").contains("127.0.0.1"));

    let ja = k.uprav_ja(&[("language", "cs-CZ".into())]).unwrap();
    assert_eq!(ja.jazyk.as_deref(), Some("cs-CZ"));
    assert!(server.posledne_telo().starts_with(r#"PATCH /api/v1/auth/me {"language":"cs-CZ"}"#));
    assert_eq!(k.profil().unwrap().meno.as_deref(), Some("Skusobny"));

    let t = k.tokeny().unwrap();
    assert_eq!((t.len(), t[0].id.as_str(), t[0].nazov.as_deref()), (1, "t1", Some("krabicka 1")));
    let n = k.token_vytvor("krabicka 2").unwrap();
    assert_eq!((n.token.id.as_str(), n.tajomstvo.odhal()), ("t2", "TAJNE-NOVY-123"));
    assert!(!format!("{n:?}").contains("TAJNE-NOVY"), "tajomstvo nového tokenu sa nevypíše");
    assert!(!n.token.surovy.zapis().contains("TAJNE-NOVY"), "ani v surovom JSON");
    k.token_zrus("t2").unwrap();
    assert_eq!(server.stav().zrusene_tokeny, ["t2"]);
    assert_eq!(k.token_zrus("t9").unwrap_err().stav(), Some(404));

    k.odhlas().unwrap();
    assert!(!k.ma_token(), "po odhlásení klient token zabudne");
    assert!(matches!(k.ja(), Err(Chyba::Token)));
}

#[test]
fn katalog() {
    let server = spusti();
    let mut k = server.klient();
    k.jazyk = Some("sk".into());
    let v = k.vyhladaj_id(&ExterneId::Tmdb(603)).unwrap();
    assert_eq!(
        v.iter().map(|p| p.druh.clone()).collect::<Vec<_>>(),
        [Some(DruhMedia::Film), Some(DruhMedia::Serial)]
    );
    assert_eq!((v[0].ids.id.as_deref(), v[0].ids.imdb.as_deref()), (Some("m603"), Some("tt0000603")));
    assert_eq!(server.posledna(), "GET /api/v1/catalog/lookup?tmdb=603&lang=sk");
    let v = k.vyhladaj_id(&ExterneId::Imdb("tt0000550".into())).unwrap();
    assert_eq!((v.len(), v[0].nazov.as_deref()), (1, Some("Film 550")));
    assert!(k.vyhladaj_id(&ExterneId::Tmdb(1)).unwrap().is_empty(), "nenájdené = prázdne");

    let h = k.hladaj_filmy("Tichý prameň & spol.", &Strana::prva(10)).unwrap();
    assert_eq!(
        (h[0].nazov.as_deref(), h[0].rok, h[0].ids.tmdb),
        (Some("Tichý prameň & spol."), Some(2001), Some(77))
    );
    let h = k.hladaj_serialy("Udolie", &Strana::default()).unwrap();
    assert_eq!(h[0].druh, Some(DruhMedia::Serial));
    let o = k.objav(Objav::Popularne, &Strana::prva(100)).unwrap();
    assert_eq!(o.len(), 30, "neznámy strop – klient pošle najviac 50");
    assert!(server.posledna().contains("kind=popular&limit=50"));

    assert_eq!(k.film("m1").unwrap().ids.tmdb, Some(1));
    let s = k.serial("s1").unwrap();
    assert_eq!((s.serial.nazov.as_deref(), s.serial.rok, s.sezony.len()), (Some("Serial 1"), Some(2011), 2));
    let d = k.sezona("s1", 2).unwrap();
    assert_eq!(
        d.iter().map(|e| e.diel.as_ref().and_then(|d| d.cislo)).collect::<Vec<_>>(),
        [Some(1), Some(2), Some(3)]
    );
    assert_eq!(k.import_tmdb(DruhKatalogu::Filmy, 550).unwrap().and_then(|p| p.ids.tmdb), Some(550));
    assert_eq!(k.import_tmdb(DruhKatalogu::Serialy, 9).unwrap(), None);
    let z = k.zanre(DruhKatalogu::Serialy).unwrap();
    assert_eq!(z[0].nazov.as_deref(), Some("Drama-tv-sk"));
    let f = FilterKatalogu { zaner: Some("18".into()), rok: Some(2019), poradie: Some("popular".into()) };
    assert_eq!(k.filtruj(DruhKatalogu::Filmy, &f, &Strana::default()).unwrap().len(), 2);
}

#[test]
fn prehravanie_vsetky_akcie() {
    let server = spusti();
    let mut k = server.klient();
    let d = Ciel::Diel { serial: Identifikatory::tmdb(1399), sezona: 1, cislo: 2 };
    let o = k.scrobble(&d, Akcia::Start, 0.0).unwrap();
    assert_eq!((o.akcia.as_deref(), o.pozrete), (Some("start"), Some(false)));
    k.scrobble(&d, Akcia::Pauza, 42.46).unwrap();
    let o = k.scrobble(&d, Akcia::Stop, 130.0).unwrap();
    assert_eq!(
        (o.postup, o.pozrete),
        (Some(100.0), Some(true)),
        "stop nad 80 % = pozreté; percentá obmedzené"
    );
    let o = k.scrobble(&film(603), Akcia::Stop, 79.94).unwrap();
    assert_eq!(o.pozrete, Some(false));
    k.scrobble(&film(603), Akcia::Zrus, -5.0).unwrap();
    let tela = server.stav().tela.clone();
    assert_eq!(
        tela,
        [
            r#"POST /api/v1/scrobble {"show":{"tmdb":1399},"episode":{"season":1,"number":2},"action":"start","progress":0.0}"#,
            r#"POST /api/v1/scrobble {"show":{"tmdb":1399},"episode":{"season":1,"number":2},"action":"pause","progress":42.5}"#,
            r#"POST /api/v1/scrobble {"show":{"tmdb":1399},"episode":{"season":1,"number":2},"action":"stop","progress":100.0}"#,
            r#"POST /api/v1/scrobble {"movie":{"tmdb":603},"action":"stop","progress":79.9}"#,
            r#"POST /api/v1/scrobble {"movie":{"tmdb":603},"action":"clear","progress":0.0}"#,
        ]
    );
    // podľa vnútorného id
    let o = k.scrobble_vnutorne(&VnutornyTitul::Diel("e12".into()), Akcia::Stop, 85.0).unwrap();
    assert_eq!(o.pozrete, Some(true));
    assert_eq!(server.posledna(), "POST /api/v1/scrobble/episodes/e12");
    let m = k.miesto_vnutorne(&VnutornyTitul::Film("m1".into())).unwrap().unwrap();
    assert_eq!((m.postup, m.miesto_ms), (Some(42.5), Some(1_234_000)));
    assert_eq!(k.miesto_vnutorne(&VnutornyTitul::Film("m2".into())).unwrap(), None);
}

#[test]
fn pozrete_vsetky_druhy_cielov() {
    let server = spusti();
    let mut k = server.klient();
    let ciele = [
        film(603),
        Ciel::Serial(Identifikatory::imdb("tt0944947")),
        Ciel::Sezona { serial: Identifikatory::tvdb(121361), sezona: 2 },
        Ciel::Diel { serial: Identifikatory::trakt(1390), sezona: 1, cislo: 9 },
    ];
    for c in &ciele {
        assert_eq!(k.pozrete(c).unwrap().kluc("added").and_then(Json::cele), Some(1));
        k.zrus_pozrete(c).unwrap();
    }
    let tela = server.stav().tela.clone();
    assert_eq!(tela.len(), 8);
    assert_eq!(tela[0], r#"POST /api/v1/watched {"movie":{"tmdb":603}}"#);
    assert_eq!(tela[3], r#"DELETE /api/v1/watched {"show":{"imdb":"tt0944947"}}"#);
    assert_eq!(tela[4], r#"POST /api/v1/watched {"show":{"tvdb":121361},"season":2}"#);
    assert_eq!(
        tela[7],
        r#"DELETE /api/v1/watched {"show":{"trakt":1390},"episode":{"season":1,"number":9}}"#
    );
    assert_eq!(k.pozrete(&film(404_404)).unwrap_err().stav(), Some(404));

    // podľa vnútorných id
    let vnutorne = [
        (VnutornyCiel::Film("m1".into()), "/api/v1/tracking/movies/m1/watch"),
        (VnutornyCiel::Diel("e1".into()), "/api/v1/tracking/episodes/e1/watch"),
        (VnutornyCiel::Serial("s1".into()), "/api/v1/tracking/shows/s1/watch"),
        (
            VnutornyCiel::Sezona { serial: "s1".into(), sezona: 3 },
            "/api/v1/tracking/shows/s1/seasons/3/watch",
        ),
    ];
    for (c, cesta) in &vnutorne {
        k.pozrete_vnutorne(c).unwrap();
        assert_eq!(server.posledna(), format!("POST {cesta}"));
        assert_eq!(k.zrus_pozrete_vnutorne(c).unwrap(), Json::Null, "204 = null");
        assert_eq!(server.posledna(), format!("DELETE {cesta}"));
    }
}

#[test]
fn hromadne_pocty() {
    let server = spusti();
    let mut k = server.klient();
    let h = HromadnePozrete {
        filmy: vec![
            Identifikatory::tmdb(1),
            Identifikatory::tmdb(999_999),
            Identifikatory::imdb("tt0000002"),
        ],
        diely: vec![(Identifikatory::tmdb(1399), 1, 1), (Identifikatory::tmdb(1399), 1, 2)],
    };
    let v = k.sync_pozrete(&h).unwrap();
    assert_eq!((v.pridane, v.nenajdene, v.surovy.len()), (4, 1, 1));
    // po dávkach – počty sa sčítajú
    k.davka = 2;
    let pred = server.poziadaviek();
    let v = k.sync_pozrete(&h).unwrap();
    assert_eq!((v.pridane, v.nenajdene), (4, 1));
    assert_eq!(server.poziadaviek() - pred, 3, "5 položiek po 2");
    let v =
        k.sync_nepozrete(&HromadnePozrete { filmy: vec![Identifikatory::tmdb(5)], diely: vec![] }).unwrap();
    assert_eq!((v.pridane, v.odobrane, v.nenajdene), (0, 1, 0));
    assert_eq!(server.posledna(), "POST /api/v1/sync/unwatched");
}

#[test]
fn stav_postup_dalsi_diel_statistiky() {
    let server = spusti();
    let mut k = server.klient();
    let s = k.stav(&film(603), None).unwrap();
    assert_eq!(
        (s.pozrete, s.pozreti, s.naposledy.as_deref()),
        (Some(true), Some(2), Some("2026-12-01T21:00:00Z"))
    );
    let s = k.stav(&Ciel::Serial(Identifikatory::tmdb(1399)), Some(10)).unwrap();
    assert_eq!(server.posledna(), "GET /api/v1/state?type=show&tmdb=1399&total=10");
    assert_eq!((s.pozrete, s.pozretych_dielov, s.dielov), (Some(false), Some(3), Some(10)));
    assert_eq!(s.dalsi_diel.map(|d| (d.sezona, d.cislo)), Some((Some(1), Some(4))));
    let s = k.stav(&Ciel::Diel { serial: Identifikatory::tmdb(1399), sezona: 1, cislo: 2 }, None).unwrap();
    assert_eq!(s.pozrete, Some(true));
    assert!(matches!(
        k.stav(&Ciel::Sezona { serial: Identifikatory::tmdb(1), sezona: 1 }, None),
        Err(Chyba::Vstup(_))
    ));
    let s = k.postup_serialu(&Identifikatory::tmdb(1399), Some(8)).unwrap();
    assert_eq!((s.pozrete, s.dalsi_diel), (Some(true), None), "všetky diely pozreté");
    let s = k.stav_filmu_vnutorne("m1").unwrap();
    assert_eq!((s.pozrete, s.pozreti), (Some(true), Some(3)));
    let s = k.postup_serialu_vnutorne("s1").unwrap();
    assert_eq!((s.pozretych_dielov, s.dielov, s.pozrete), (Some(5), Some(20), Some(false)));
    assert_eq!(s.dalsi_diel.and_then(|d| d.nazov).as_deref(), Some("Siesty"));
    let d = k.dalsie_diely(&Strana::default()).unwrap();
    assert_eq!((d.len(), d[0].druh.clone()), (12, Some(DruhMedia::Diel)), "predvolený strop 12");
    assert_eq!(k.dalsie_diely(&Strana::prva(9999)).unwrap().len(), 15);
    let st = k.statistiky().unwrap();
    assert_eq!((st.filmov, st.dielov, st.minut), (Some(12), Some(40), Some(3000)));
    assert_eq!(st.cislo(&["movies", "minutes"]), Some(1400));
}

#[test]
fn historia_strankovanie() {
    let server = spusti();
    let mut k = server.klient();
    // ručné stránkovanie po 3: 3, 3, 1 (kratšia strana = koniec)
    let mut vsetko = Vec::new();
    let mut s = Strana::prva(3);
    loop {
        let v = k.historia(Some(DruhMedia::Film), &s).unwrap();
        let n = v.len();
        vsetko.extend(v);
        if n < 3 {
            break;
        }
        s.offset += 3;
    }
    assert_eq!(vsetko.len(), 7);
    assert_eq!(vsetko[6].cas.as_deref(), Some("2026-11-07T20:00:00Z"));
    assert!(
        server.stav().log.iter().any(|l| l == "GET /api/v1/tracking/history?kind=movie&limit=3&offset=6")
    );
    // pomocník stránkovania so stropom 3
    let pred = server.poziadaviek();
    let v = k.vsetky(Strop { predvolene: 3, najviac: 3 }, true, 100, |k, s| k.historia(None, s)).unwrap();
    assert_eq!((v.len(), server.poziadaviek() - pred), (7, 3));
    assert!(server.posledna().contains("extended=full"));
    // celá história – strop 200, jedna požiadavka
    let pred = server.poziadaviek();
    assert_eq!(k.historia_cela(None, false, 1000).unwrap().len(), 7);
    assert_eq!(server.poziadaviek() - pred, 1);
    assert_eq!(server.posledna(), "GET /api/v1/tracking/history?limit=200");
    // príliš veľký limit sa obmedzí na strop (server by inak zlyhal)
    assert_eq!(k.historia(None, &Strana::prva(5000)).unwrap().len(), 7);
    assert!(k.historia(Some(DruhMedia::Diel), &Strana::default()).unwrap().is_empty());
}

#[test]
fn rozpozerane_a_kalendar() {
    let server = spusti();
    let mut k = server.klient();
    let f = k.rozpozerane(Rozpozerane::Filmy, &Strana::prva(500)).unwrap();
    assert_eq!(server.posledna(), "GET /api/v1/scrobble/continue?limit=100");
    assert_eq!(f.iter().map(|p| p.postup).collect::<Vec<_>>(), [Some(10.5), Some(20.5)]);
    let d = k.rozpozerane(Rozpozerane::Diely, &Strana::default()).unwrap();
    assert_eq!((d[0].druh.clone(), d[0].postup), (Some(DruhMedia::Diel), Some(33.3)));
    assert_eq!(d[0].diel.as_ref().map(|e| (e.sezona, e.cislo)), Some((Some(2), Some(3))));
    let s = k.rozpozerane(Rozpozerane::Serialy, &Strana::default()).unwrap();
    assert_eq!((s[0].druh.clone(), s[0].postup), (Some(DruhMedia::Serial), Some(25.0)));
    let c = k.kalendar(&Strana::default()).unwrap();
    assert_eq!((c[0].nazov.as_deref(), c[0].ids.tmdb), (Some("S"), Some(1399)));
    assert_eq!(c[0].diel.as_ref().and_then(|d| d.vysiel.as_deref()), Some("2026-12-24"));
}

#[test]
fn chcem_vidiet_oblubene_hodnotenia() {
    let server = spusti();
    let mut k = server.klient();
    assert_eq!(k.chcem_vidiet_stav(&film(7)).unwrap().je, Some(false));
    k.chcem_vidiet_pridaj(&film(7)).unwrap();
    k.chcem_vidiet_pridaj(&film(8)).unwrap();
    assert_eq!(k.chcem_vidiet_stav(&film(7)).unwrap().je, Some(true));
    assert_eq!(server.posledna(), "GET /api/v1/watchlist/status?type=movie&tmdb=7");
    let v = k.chcem_vidiet(&Strana::prva(1000)).unwrap();
    assert_eq!(v.iter().map(|p| p.ids.tmdb).collect::<Vec<_>>(), [Some(7), Some(8)]);
    assert_eq!(server.posledna(), "GET /api/v1/watchlist?limit=500");
    k.chcem_vidiet_odober(&film(7)).unwrap();
    assert_eq!(k.chcem_vidiet(&Strana::default()).unwrap().len(), 1);

    k.oblubene_pridaj(&film(9)).unwrap();
    assert_eq!(k.oblubene_stav(&film(9)).unwrap().je, Some(true));
    assert_eq!(k.oblubene(&Strana::default()).unwrap()[0].ids.tmdb, Some(9));
    k.oblubene_odober(&film(9)).unwrap();
    assert_eq!(k.oblubene_stav(&film(9)).unwrap().je, Some(false));

    // hodnotenie 1–10: mimo rozsah sa nič nepošle
    assert!(matches!(Hodnotenie::nove(11), Err(Chyba::Vstup(_))));
    k.hodnot(&film(5), Hodnotenie::nove(8).unwrap()).unwrap();
    k.hodnot(&film(5), Hodnotenie::nove(9).unwrap()).unwrap();
    let h = k.hodnotenie_stav(&film(5)).unwrap();
    assert_eq!((h.je, h.hodnotenie), (Some(true), Some(9)), "PUT prepíše");
    let v = k.hodnotenia(&Strana::prva(500)).unwrap();
    assert_eq!((v.len(), v[0].hodnotenie), (1, Some(9.0)));
    assert_eq!(server.posledna(), "GET /api/v1/ratings?limit=100");
    k.hodnotenie_zrus(&film(5)).unwrap();
    let h = k.hodnotenie_stav(&film(5)).unwrap();
    assert_eq!((h.je, h.hodnotenie), (Some(false), None));
}

#[test]
fn vlastne_zoznamy() {
    let server = spusti();
    let mut k = server.klient();
    let u = UdajeZoznamu {
        nazov: Some("Vecerne filmy".into()),
        popis: Some("na vikend".into()),
        viditelnost: Some(Viditelnost::Sukromny),
    };
    let z = k.zoznam_vytvor(&u).unwrap();
    assert_eq!(
        (z.id.as_str(), z.nazov.as_deref(), z.viditelnost.clone()),
        ("L1", Some("Vecerne filmy"), Some(Viditelnost::Sukromny))
    );
    assert!(matches!(k.zoznam_vytvor(&UdajeZoznamu::default()), Err(Chyba::Vstup(_))), "názov je povinný");
    for t in [11, 12, 13] {
        k.zoznam_pridaj("L1", &film(t)).unwrap();
    }
    let p = PolozkaZoznamu { druh: DruhMedia::Film, id: "13".into() };
    k.zoznam_poradie("L1", &p, 0).unwrap();
    let d = k.zoznam("L1", &Strana::default().uplne()).unwrap();
    assert_eq!(d.zoznam.pocet, Some(3));
    assert_eq!(d.polozky.iter().map(|p| p.ids.tmdb).collect::<Vec<_>>(), [Some(13), Some(11), Some(12)]);
    assert_eq!(d.zoznam.surovy.kluc("items"), None, "položky sú rozobraté vedľa");
    k.zoznam_odober("L1", &PolozkaZoznamu { druh: DruhMedia::Film, id: "11".into() }).unwrap();
    assert_eq!(
        server.posledne_telo(),
        r#"DELETE /api/v1/lists/L1/items {"media_type":"movie","media_id":11}"#
    );
    let zmena = UdajeZoznamu { viditelnost: Some(Viditelnost::Verejny), ..UdajeZoznamu::default() };
    let z = k.zoznam_uprav("L1", &zmena).unwrap().unwrap();
    assert_eq!(
        (z.viditelnost, z.pocet, z.nazov.as_deref()),
        (Some(Viditelnost::Verejny), Some(2), Some("Vecerne filmy"))
    );
    let kopia = k.zoznam_kopiruj("L1").unwrap();
    assert_eq!((kopia.id.as_str(), kopia.pocet), ("L2", Some(2)));
    let vsetky = k.zoznamy().unwrap();
    assert_eq!(vsetky.iter().map(|z| z.id.as_str()).collect::<Vec<_>>(), ["velky", "L1", "L2"]);
    k.zoznam_zmaz("L1").unwrap();
    assert_eq!(k.zoznam("L1", &Strana::default()).unwrap_err().stav(), Some(404));

    // stránkovanie podľa item_count: 1000 položiek po 500 = presne 2 požiadavky (bez prázdnej tretej)
    let pred = server.poziadaviek();
    let d = k.zoznam_cely("velky", false, 10_000).unwrap();
    assert_eq!((d.polozky.len(), d.zoznam.pocet), (1000, Some(1000)));
    assert_eq!(server.poziadaviek() - pred, 2);
    assert_eq!(server.posledna(), "GET /api/v1/lists/velky?limit=500&offset=500");
    assert_eq!(d.polozky[999].ids.tmdb, Some(1000));
    assert_eq!(k.zoznam_cely("velky", false, 700).unwrap().polozky.len(), 700);
}

#[test]
fn pretazenie_429_a_retry_after() {
    let server = spusti();
    let cakania = Arc::new(Mutex::new(Vec::new()));
    let c = cakania.clone();
    let mut k = Klient::cez_siet(&server.adresa, Some(TOKEN), None)
        .unwrap()
        .s_cakanim(Box::new(move |d| c.lock().unwrap().push(d)));
    // 429 s Retry-After 1, potom bez neho (odstup 2 s), potom úspech
    server.stav().pretazenie = vec![Some("1"), None];
    assert_eq!(k.statistiky().unwrap().filmov, Some(12));
    assert_eq!(*cakania.lock().unwrap(), [Duration::from_secs(1), Duration::from_secs(2)]);
    assert_eq!(server.poziadaviek(), 3);
    // scrobble: služba 429 požiadavku nespracovala – rovnaké telo sa pošle znova
    server.stav().pretazenie = vec![Some("0")];
    k.scrobble(&film(1), Akcia::Pauza, 10.0).unwrap();
    let tela = server.stav().tela.clone();
    assert_eq!(tela.len(), 2);
    assert_eq!(tela[0], tela[1]);
    // dlhý odstup: klient nečaká, vráti chybu a do uplynutia nič neposiela
    server.stav().pretazenie = vec![Some("120")];
    let e = k.ja().unwrap_err();
    assert_eq!((e.stav(), e.opakovat_po()), (Some(429), Some(Duration::from_secs(120))));
    assert!(e.docasna());
    let pred = server.poziadaviek();
    assert!(matches!(k.ja(), Err(Chyba::Odlozene(d)) if d > Duration::from_secs(100)));
    assert_eq!(server.poziadaviek(), pred, "počas odstupu sa nič neposiela");
    // priveľa 429 za sebou – najviac 3 opakovania
    let mut k = server.klient();
    server.stav().pretazenie = vec![Some("0"); 10];
    let pred = server.poziadaviek();
    assert_eq!(k.statistiky().unwrap_err().stav(), Some(429));
    assert_eq!(server.poziadaviek() - pred, 4);
}

/// Adresa, kde nik nepočúva (sieť „nejde“).
///
/// H132: port 1 (TCPMUX, RFC 1078 – nepoužíva sa) namiesto voľného portu, ktorý sa zavrie: súbežná skúška mohla ten
/// istý port hneď dostať pre svoj server ([`spusti`] – `bind` na port 0) a „mŕtvy“ klient potom posielal do cudzej
/// skúšky (slabé zariadenie f4c44ef: tu fronta 0 namiesto 4, v `pozrete_vsetky_druhy_cielov` 11 tiel namiesto 8).
/// Port pod 1024 systém pri `bind` na port 0 nikdy nepridelí (Linux 32768–60999, Windows a macOS 49152–65535).
fn mrtva_adresa() -> String {
    "http://127.0.0.1:1".into()
}

fn zaznam(udalost: UdalostFronty, cas: u64) -> ZaznamFronty {
    ZaznamFronty { udalost, cas }
}

#[test]
fn fronta_pri_vypadku_siete() {
    let server = spusti();
    let dir = std::env::temp_dir().join(format!("lyra-pozrete-skuska-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let subor = dir.join("fronta.json");
    let mut fronta = TrvalaFronta::otvor(Box::new(SuborFronty::novy(&subor)), 100).unwrap();

    // sieť nejde: hlásenia sa zaradia, novšie nahradia staršie toho istého titulu
    let mut bez_siete =
        Klient::cez_siet(&mrtva_adresa(), Some(TOKEN), None).unwrap().s_cakanim(Box::new(|_| {}));
    let d = Ciel::Diel { serial: Identifikatory::tmdb(1399), sezona: 1, cislo: 2 };
    let sc = |c: &Ciel, akcia, postup| UdalostFronty::Scrobble { ciel: c.clone(), akcia, postup };
    assert_eq!(
        bez_siete.nahlas(&mut fronta, zaznam(sc(&film(1), Akcia::Start, 0.0), 1000), 1000).unwrap(),
        Hlasenie::Zaradene
    );
    assert_eq!(
        bez_siete.nahlas(&mut fronta, zaznam(sc(&d, Akcia::Start, 0.0), 1001), 1001).unwrap(),
        Hlasenie::Zaradene
    );
    bez_siete.nahlas(&mut fronta, zaznam(sc(&d, Akcia::Pauza, 40.0), 1500), 1500).unwrap();
    bez_siete.nahlas(&mut fronta, zaznam(sc(&d, Akcia::Stop, 96.0), 2000), 2000).unwrap();
    bez_siete.nahlas(&mut fronta, zaznam(UdalostFronty::Pozrete(film(404_404)), 2001), 2001).unwrap();
    bez_siete.nahlas(&mut fronta, zaznam(UdalostFronty::Pozrete(film(3)), 2002), 2002).unwrap();
    assert_eq!(fronta.fronta().dlzka(), 4, "start a pause dielu nahradil stop");
    assert_eq!(server.poziadaviek(), 0);
    drop(fronta);

    // po reštarte (fronta zo súboru) a so sieťou: odošle sa v poradí, starý start ako pause
    let mut fronta = TrvalaFronta::otvor(Box::new(SuborFronty::novy(&subor)), 100).unwrap();
    assert_eq!(fronta.fronta().dlzka(), 4);
    let mut k = server.klient();
    let v = k.odosli_frontu(&mut fronta, 5000).unwrap();
    assert_eq!((v.odoslane, v.odmietnute, v.neiste, v.zostava), (3, 1, 0, 0));
    assert!(v.prerusene.is_none());
    let tela = server.stav().tela.clone();
    assert_eq!(
        tela,
        [
            r#"POST /api/v1/scrobble {"movie":{"tmdb":1},"action":"pause","progress":0.0}"#,
            r#"POST /api/v1/scrobble {"show":{"tmdb":1399},"episode":{"season":1,"number":2},"action":"stop","progress":96.0}"#,
            r#"POST /api/v1/watched {"movie":{"tmdb":404404}}"#,
            r#"POST /api/v1/watched {"movie":{"tmdb":3}}"#,
        ]
    );
    assert_eq!(fronta.suhrn(), "sledovanie: odoslané 3, čaká 0, zahodené 0");
    assert!(
        TrvalaFronta::otvor(Box::new(SuborFronty::novy(&subor)), 100).unwrap().fronta().je_prazdna(),
        "uložené"
    );

    // prázdna fronta a sieť ide: hneď odoslané; 429 s dlhým odstupom → zaradené, nie stratené
    assert_eq!(
        k.nahlas(&mut fronta, zaznam(sc(&film(2), Akcia::Start, 0.0), 6000), 6000).unwrap(),
        Hlasenie::Odoslane
    );
    assert_eq!(
        server.posledne_telo(),
        r#"POST /api/v1/scrobble {"movie":{"tmdb":2},"action":"start","progress":0.0}"#
    );
    server.stav().pretazenie = vec![Some("600")];
    assert_eq!(
        k.nahlas(&mut fronta, zaznam(sc(&film(2), Akcia::Stop, 90.0), 6100), 6100).unwrap(),
        Hlasenie::Zaradene
    );
    let v = k.odosli_frontu(&mut fronta, 6200).unwrap();
    assert!(matches!(v.prerusene, Some(Chyba::Odlozene(_))), "počas odstupu čaká");
    assert_eq!(v.zostava, 1);
    // služba hlásenie odmietla (4xx) – do fronty nejde
    let mut k = server.klient();
    assert_eq!(
        k.nahlas(&mut fronta, zaznam(UdalostFronty::Pozrete(film(5)), 6300), 6300).unwrap(),
        Hlasenie::Odoslane
    );
    assert_eq!(fronta.fronta().dlzka(), 0, "po odstupe (nový klient) sa odoslal aj čakajúci stop");
    let mut p = TrvalaFronta::otvor(Box::new(PametFronty::default()), 10).unwrap();
    assert!(k.nahlas(&mut p, zaznam(UdalostFronty::ZrusPozrete(film(404_404)), 1), 1).is_err());
    assert!(p.fronta().je_prazdna());
    let _ = std::fs::remove_dir_all(&dir);
}

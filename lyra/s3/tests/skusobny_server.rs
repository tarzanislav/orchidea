//! Klient S3 proti **vlastnému skúšobnému serveru** – malý server HTTP/1.1 napísaný tu (len `std::net`), ktorý
//! odpovedá pevnými odpoveďami JSON podľa popisu rozhrania: stav v koreni servera, párovanie (dvakrát „čaká“,
//! potom schválené; prepadnutý kód 410), obnova s meniacimi sa tokenmi (opätovné použitie → 401
//! `refresh_token_reused`; preťaženie 429/503 s `Retry-After` – token platí; stratená odpoveď – token minutý),
//! 401 → obnova → zopakovanie, odhlásenie 204, profil schopností, plán (priamy prúd s rozsahmi 206 a HLS remux so
//! zoznamami, inicializáciou a úsekom), priebeh, domov s voľnými blokmi a neznámym blokom (kúsky „chunked“),
//! rozloženie domova, knižnica s kurzorom, detail, deti, prúd udalostí rozdelený medzi čítania, chyba podľa
//! RFC 9457 a prepojené služby (prepojenie účtu kódom – dvakrát „čaká“, potom prepojené; zamietnuté; prepadnuté;
//! nastavenia tokenom s overením), H172 zoznamy používateľa (obľúbené, chcem vidieť, vlastné, cudzí zdieľaný –
//! správanie ako server) a zber kandidátov náhodného výberu (kombinácie filtra, strany, chyba kombinácie).
//! Skutočný server sa v CI nikdy nevolá.
//!
//! WebAssembly nemá zásuvky ani vlákna – tam sa tieto skúšky nezostavia (čisté časti skúša `src`).
#![cfg(not(target_family = "wasm"))]

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use lyra_s3::{
    Chyba, DruhBloku, DruhZoznamuServera, FilterPoloziek, HodnotyFiltra, Klient, MetodaPrehravania,
    PametTokenov, PlanZiadost, Priebeh, Schopnosti, StavParovania, StavPrepojenia, Tokeny, UdalostPriebehu,
    UlozenieTokenov, ViditelnostZoznamu, ZberKandidatov,
};
use orchidea_media::json::{self, Json};
use orchidea_siet::http::{self, Metoda};

// ------------------------------------------------------------------------------------- skúšobný server

#[derive(Debug, Default)]
struct Ziadost {
    metoda: String,
    cesta: String,
    otazka: String,
    polia: Vec<(String, String)>,
    telo: Vec<u8>,
}

impl Ziadost {
    fn pole(&self, k: &str) -> Option<&str> {
        self.polia.iter().find(|(m, _)| m.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
    }

    fn json(&self) -> Json {
        json::rozober(&self.telo).unwrap_or(Json::Null)
    }

    fn text(&self, k: &str) -> String {
        self.json().kluc(k).and_then(Json::text).unwrap_or_default()
    }

    fn parameter(&self, k: &str) -> Option<&str> {
        self.otazka.split('&').find_map(|c| c.strip_prefix(k)?.strip_prefix('='))
    }
}

/// Stav servera – tokeny a čo prišlo (skúšky to overia).
#[derive(Debug, Default)]
struct Stav {
    /// „METÓDA cesta?otázka“ v poradí príchodu
    log: Vec<String>,
    /// hodnoty `Authorization` požiadaviek rozhrania
    autorizacie: Vec<String>,
    pristupovy: String,
    obnovovaci: String,
    /// obnovovacie tokeny, ktoré už boli použité
    pouzite: Vec<String>,
    /// každý obnovovací token, ktorý prišiel (klient nesmie poslať ten istý dvakrát)
    prijate_obnovovacie: Vec<String>,
    odhlasene: bool,
    cislo: u32,
    otazok_parovania: usize,
    schopnosti: Option<(String, String)>,
    priebeh: Vec<Json>,
    last_event_id: Option<String>,
    /// najbližšie odpovede na obnovu bez spracovania tokenu: (stav, `Retry-After`)
    pretazenie: Vec<(u16, Option<&'static str>)>,
    rozlozenie: Option<String>,
    /// prepojené služby: otázky na prepojenie, prepojený účet, uložené nastavenia tokenom
    otazok_prepojenia: usize,
    prepojeny_ucet: Option<String>,
    nastavenia_sluzby: Option<Json>,
    /// H93: prístupové tokeny ako JWT s platnosťou toľko s (`iat` = `ZACIATOK_JWT` + poradie, `exp` = `iat` + platnosť)
    jwt_s: Option<u64>,
    /// H93: šírky zmenšených obrázkov (`?w=`), ktoré server berie (`None` = ľubovoľná); iná → 422
    sirky_obrazkov: Option<Vec<u32>>,
    /// H93: odpoveď 422 vymenuje povolené šírky v `errors[].message`
    sirky_v_tele: bool,
    /// **H147:** telo odpovede `GET /setup` (`None` = starší server bez `/setup` – 404)
    setup: Option<String>,
    /// H147: podpis kryje aj `w` – náhľad (`w`) → 403 `invalid_signature`, originál ide
    podpis_kryje_w: bool,
    /// **H172:** zoznamy používateľa – (id, druh, meno, viditeľnosť, tituly v poradí); obľúbené `f1` a chcem vidieť
    /// `w1` vzniknú pri prvom použití (ako na serveri), ďalšie `c1`, `c2` … z `POST /me/lists`
    zoznamy: Vec<(String, &'static str, String, String, Vec<String>)>,
    dalsi_zoznam: u32,
    /// H172: telá `POST /me/lists` v poradí príchodu
    nove_zoznamy: Vec<String>,
    /// H177 D1: koľkokrát ešte žáner „Pretazeny“ odpovie 429 s `Retry-After`
    pretazeny_429: u32,
}

/// H93: `iat` prvého tokenu JWT skúšobného servera (s od 1. 1. 1970).
const ZACIATOK_JWT: u64 = 1_800_000_000;

/// H93: base64url bez výplne (RFC 4648 5).
fn b64url(d: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::new();
    for k in d.chunks(3) {
        let x = k.iter().enumerate().fold(0u32, |x, (i, &b)| x | (b as u32) << (16 - 8 * i));
        for i in 0..=k.len() {
            s.push(A[(x >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    s
}

/// H93: prístupový token JWT (podpis skúška neoveruje – klient ho tiež nie).
fn jwt(iat: u64, exp: u64) -> String {
    let telo = format!(r#"{{"sub":"u1","iat":{iat},"exp":{exp}}}"#);
    format!("{}.{}.skusobny-podpis", b64url(br#"{"alg":"HS256","typ":"JWT"}"#), b64url(telo.as_bytes()))
}

impl Stav {
    fn nove_tokeny(&mut self, s_pouzivatelom: bool) -> String {
        self.cislo += 1;
        self.pristupovy = format!("A{}", self.cislo);
        self.obnovovaci = format!("R{}", self.cislo);
        let mut platnost = 900;
        if let Some(s) = self.jwt_s {
            let iat = ZACIATOK_JWT + u64::from(self.cislo);
            self.pristupovy = jwt(iat, iat + s);
            platnost = s;
        }
        let pouzivatel = if s_pouzivatelom {
            r#","user":{"id":"u1","display_name":"Obyvacka","language":"sk","role":"user","disabled":false}"#
        } else {
            ""
        };
        format!(
            r#"{{"access_token":"{}","expires_in":{platnost},"refresh_token":"{}","device_id":"zar-7","token_type":"Bearer"{pouzivatel}}}"#,
            self.pristupovy, self.obnovovaci
        )
    }
}

struct Server {
    adresa: String,
    stav: Arc<Mutex<Stav>>,
}

impl Server {
    fn stav(&self) -> std::sync::MutexGuard<'_, Stav> {
        self.stav.lock().unwrap()
    }
}

fn spusti() -> Server {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let stav =
        Arc::new(Mutex::new(Stav { pristupovy: "A0".into(), obnovovaci: "R0".into(), ..Stav::default() }));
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
        206 => "Partial Content",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        410 => "Gone",
        416 => "Range Not Satisfiable",
        422 => "Unprocessable Content",
        429 => "Too Many Requests",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "Iny",
    }
}

fn odpovedz(
    s: &mut TcpStream,
    stav: u16,
    typ: &str,
    polia: &[(&str, String)],
    telo: &[u8],
) -> io::Result<()> {
    let mut h = format!("HTTP/1.1 {stav} {}\r\nContent-Type: {typ}\r\nConnection: close\r\n", dovod(stav));
    for (k, v) in polia {
        h += &format!("{k}: {v}\r\n");
    }
    if !polia.iter().any(|(k, _)| *k == "Content-Length") {
        h += &format!("Content-Length: {}\r\n", telo.len());
    }
    h += "\r\n";
    s.write_all(h.as_bytes())?;
    s.write_all(telo)
}

fn json_odpoved(s: &mut TcpStream, stav: u16, telo: &str) -> io::Result<()> {
    odpovedz(s, stav, "application/json", &[], telo.as_bytes())
}

fn problem(s: &mut TcpStream, stav: u16, kod: &str) -> io::Result<()> {
    let t = format!(r#"{{"type":"about:blank","status":{stav},"code":"{kod}","title":"{}"}}"#, dovod(stav));
    odpovedz(s, stav, "application/problem+json", &[], t.as_bytes())
}

/// Obsah priameho prúdu – 1000 B so vzorom.
fn obsah_prudu() -> Vec<u8> {
    (0..1000u32).map(|i| (i % 251) as u8).collect()
}

const OBSAH_DOMOVA: &str = r#"{"version":"5","blocks":[
 {"id":"b1","type":"row","label":"Pokracovat v pozerani","layout":"poster","item_ids":["m1","e1"],"genres":["x"]},
 {"id":"b2","type":"hologram","items":["m1"]},
 {"id":"b3","type":"notice","body":"Server sa aktualizuje","severity":"info"}],
 "items":{"m1":{"id":"m1","kind":"movie","title":"Skusobny film","year":2025,
                "images":{"poster":"/api/v1/images/p1?uid=u1&exp=4102444800&sig=img"},
                "user_data":{"position_ms":60000,"progress":0.25}},
          "e1":{"id":"e1","kind":"episode","title":"Diel 1","series_title":"Skusobny serial","season_number":1,
                "episode_number":1}}}"#;

fn obsluz(spojenie: TcpStream, stav: &Mutex<Stav>) -> io::Result<()> {
    let mut r = BufReader::new(spojenie.try_clone()?);
    let mut s = spojenie;
    let z = precitaj(&mut r)?;
    let zaznam = if z.otazka.is_empty() {
        format!("{} {}", z.metoda, z.cesta)
    } else {
        format!("{} {}?{}", z.metoda, z.cesta, z.otazka)
    };
    stav.lock().unwrap().log.push(zaznam);
    // stav servera je v koreni, bez predpony rozhrania
    match (z.metoda.as_str(), z.cesta.as_str()) {
        ("GET", "/health") => return json_odpoved(&mut s, 200, r#"{"status":"ok"}"#),
        ("GET", "/ready") => return json_odpoved(&mut s, 200, r#"{"status":"ready","database":"ok"}"#),
        _ => {}
    }
    let Some(cesta) = z.cesta.strip_prefix("/api/v1") else { return problem(&mut s, 404, "not_found") };
    // podpísané adresy médií – bez tokenu, s podpisom
    if cesta.starts_with("/stream/") || (cesta.starts_with("/hls/") && z.metoda == "GET") {
        if z.parameter("sig").is_none() {
            return problem(&mut s, 403, "invalid_signature");
        }
        return medium(&mut s, &z, cesta);
    }
    // H93: podpísaný obrázok – zmenšený (`w`) len v povolených šírkach, inak 422 (RFC 9457 s `errors[]`)
    if let Some(id) = cesta.strip_prefix("/images/")
        && z.metoda == "GET"
    {
        // H460: bez podpisu server obrázok dá aj s prístupovým tokenom (`Authorization: Bearer`)
        let token = format!("Bearer {}", stav.lock().unwrap().pristupovy);
        if z.parameter("sig").is_none() && z.pole("authorization") != Some(token.as_str()) {
            return problem(&mut s, 403, "invalid_signature");
        }
        if id != "p1" {
            return problem(&mut s, 404, "not_found");
        }
        let st = stav.lock().unwrap();
        let w = z.parameter("w").map(|w| w.parse::<u32>().unwrap_or(0));
        if w.is_some() && st.podpis_kryje_w {
            drop(st);
            return problem(&mut s, 403, "invalid_signature");
        }
        return match (w, &st.sirky_obrazkov) {
            (None, _) => odpovedz(&mut s, 200, "image/jpeg", &[], b"JPEG-original-plnej-velkosti"),
            (Some(w), Some(l)) if !l.contains(&w) => {
                let sprava = if st.sirky_v_tele {
                    format!(
                        "w must be one of {}",
                        l.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
                    )
                } else {
                    "unsupported value".to_string()
                };
                let t = format!(
                    r#"{{"type":"about:blank","status":422,"code":"validation_failed","title":"Unprocessable Content","errors":[{{"field":"w","message":"{sprava}"}}]}}"#
                );
                odpovedz(&mut s, 422, "application/problem+json", &[], t.as_bytes())
            }
            (Some(w), _) => odpovedz(&mut s, 200, "image/webp", &[], format!("WEBP-{w}").as_bytes()),
        };
    }
    // H147: stav prvého spustenia a šírky náhľadov – bez prihlásenia
    if cesta == "/setup" && z.metoda == "GET" {
        let telo = stav.lock().unwrap().setup.clone();
        return match telo {
            Some(t) => json_odpoved(&mut s, 200, &t),
            None => problem(&mut s, 404, "not_found"),
        };
    }
    let verejne = matches!(cesta, "/auth/pair/start" | "/auth/pair/poll" | "/auth/refresh");
    if !verejne {
        let mut st = stav.lock().unwrap();
        let a = z.pole("authorization").unwrap_or_default().to_string();
        st.autorizacie.push(a.clone());
        if st.odhlasene || a != format!("Bearer {}", st.pristupovy) {
            drop(st);
            return problem(&mut s, 401, "token_expired");
        }
    }
    if !z.telo.is_empty() && z.pole("content-type") != Some("application/json") {
        return problem(&mut s, 415, "unsupported_media_type");
    }
    if cesta != "/events" && !z.pole("accept").unwrap_or_default().contains("application/json") {
        return problem(&mut s, 406, "not_acceptable");
    }
    match (z.metoda.as_str(), cesta) {
        ("POST", "/auth/pair/start") => {
            let kod = if z.text("device_name") == "stara" { "STARY" } else { "KOD-1" };
            assert_eq!(z.text("platform"), "linux");
            json_odpoved(&mut s, 200, &format!(r#"{{"code":"{kod}","expires_in":600,"interval":5}}"#))
        }
        ("POST", "/auth/pair/poll") => {
            if z.text("code") != "KOD-1" {
                return problem(&mut s, 410, "pairing_expired");
            }
            let mut st = stav.lock().unwrap();
            st.otazok_parovania += 1;
            if st.otazok_parovania <= 2 {
                drop(st);
                return json_odpoved(&mut s, 200, r#"{"status":"pending"}"#);
            }
            let t = st.nove_tokeny(true);
            drop(st);
            json_odpoved(&mut s, 200, &t)
        }
        ("POST", "/auth/refresh") => {
            let token = z.text("refresh_token");
            assert!(!z.text("app_version").is_empty());
            let mut st = stav.lock().unwrap();
            st.prijate_obnovovacie.push(token.clone());
            if !st.pretazenie.is_empty() {
                // server požiadavku nespracoval – token ostáva platný
                let (kod, po) = st.pretazenie.remove(0);
                drop(st);
                let telo = format!(r#"{{"status":{kod},"code":"overloaded","title":"{}"}}"#, dovod(kod));
                let polia: Vec<(&str, String)> =
                    po.map(|p| ("Retry-After", p.to_string())).into_iter().collect();
                return odpovedz(&mut s, kod, "application/problem+json", &polia, telo.as_bytes());
            }
            if token == "R-ZRUS" {
                // požiadavka prišla, odpoveď sa stratí (spojenie spadne)
                return Ok(());
            }
            if st.odhlasene {
                drop(st);
                return problem(&mut s, 401, "device_signed_out");
            }
            if st.pouzite.contains(&token) {
                st.odhlasene = true;
                drop(st);
                return problem(&mut s, 401, "refresh_token_reused");
            }
            if token != st.obnovovaci {
                drop(st);
                return problem(&mut s, 401, "invalid_refresh_token");
            }
            st.pouzite.push(token);
            let t = st.nove_tokeny(false);
            drop(st);
            json_odpoved(&mut s, 200, &t)
        }
        ("GET", "/me") => json_odpoved(&mut s, 200, r#"{"id":"u1","display_name":"Obyvacka","role":"user"}"#),
        (_, p) if p.starts_with("/me/integrations") => {
            sluzby(&mut s, &z, &p["/me/integrations".len()..], stav)
        }
        // H172: zoznamy používateľa, obľúbené, chcem vidieť, žánre s počtom
        (_, p)
            if p == "/me/lists"
                || p.starts_with("/lists/")
                || p == "/genres"
                || (p.starts_with("/items/") && (p.ends_with("/favorite") || p.ends_with("/watchlist"))) =>
        {
            zoznamy_servera(&mut s, &z, p, stav)
        }
        // H172: zber kandidátov náhodného výberu (strana 200 – skúšobná knižnica po 2 tituloch na stranu)
        ("GET", "/items") if z.parameter("limit") == Some("200") => kandidati_odpoved(&mut s, &z, stav),
        ("POST", "/auth/logout") => {
            assert!(z.telo.is_empty() && z.pole("content-length") == Some("0"), "odhlásenie bez tela");
            stav.lock().unwrap().odhlasene = true;
            odpovedz(&mut s, 204, "application/json", &[], b"")
        }
        ("GET", "/me/home-layout") => json_odpoved(
            &mut s,
            200,
            r#"[{"id":"b1","title":"Pokracovat v pozerani","hidden":false},{"id":"b3","title":"Oznamy","hidden":true}]"#,
        ),
        ("PUT", "/me/home-layout") => {
            stav.lock().unwrap().rozlozenie = Some(String::from_utf8_lossy(&z.telo).into_owned());
            odpovedz(&mut s, 204, "application/json", &[], b"")
        }
        ("PUT", p) if p.starts_with("/devices/") && p.ends_with("/capabilities") => {
            let telo = String::from_utf8_lossy(&z.telo).into_owned();
            stav.lock().unwrap().schopnosti = Some((p.to_string(), telo));
            json_odpoved(&mut s, 200, r#"{"source":"device","profile":{}}"#)
        }
        ("POST", "/playback/plan") => match z.text("media_item_id").as_str() {
            "film1" => json_odpoved(
                &mut s,
                200,
                r#"{"method":"direct","url":"/api/v1/stream/x?uid=u1&exp=4102444800&sig=abc","container":"mkv",
                   "duration_ms":3000,"resume_ms":0,"video":{"codec":"hevc","width":1920,"height":1080,"hdr":false},
                   "audio":{"mode":"copy","output_codec":"flac","channels":2,"source_stream":1},
                   "audio_options":[{"stream":1,"codec":"flac","channels":2,"language":"slk","title":"Hlavny",
                                     "is_commentary":false,"playable":"direct"}],"subtitles":[],"segments":[],
                   "next_item_id":null,"reasons":[],"download_url":"/api/v1/stream/x?dl=1&sig=abc",
                   "resume_source":"ucet-a"}"#,
            ),
            "film2" => json_odpoved(
                &mut s,
                200,
                r#"{"method":"remux","url":"/api/v1/hls/rel1/master.m3u8?uid=u1&exp=4102444800&sig=def",
                   "container":"mp4","duration_ms":6000,"stream_offset_ms":0,"session_id":"rel1",
                   "audio":{"mode":"generated","output_codec":"eac3","channels":6},
                   "segments":[{"kind":"intro","start_ms":0,"end_ms":2000},{"kind":"credits","start_ms":5000,"end_ms":6000}],
                   "next_item_id":"e2","buduce_pole":true}"#,
            ),
            _ => {
                json_odpoved(&mut s, 200, r#"{"method":"unsupported","url":null,"reasons":["video_codec"]}"#)
            }
        },
        ("PUT", "/playback/progress") => {
            let j = z.json();
            let stop = j.kluc("event").and_then(Json::text).as_deref() == Some("stop");
            let poz = j.kluc("position_ms").and_then(Json::cele).unwrap_or(0);
            stav.lock().unwrap().priebeh.push(j);
            // rovnaký tvar ako user_data
            let t = format!(
                r#"{{"position_ms":{poz},"progress":{},"watched":{stop},"watch_count":{},"favorite":false,"watchlist":false}}"#,
                poz as f64 / 3000.0,
                u32::from(stop)
            );
            json_odpoved(&mut s, 200, &t)
        }
        // H71: podmienená požiadavka – rovnaký ETag → 304 bez tela
        ("GET", "/home") if z.pole("if-none-match") == Some("\"d1\"") => {
            s.write_all(b"HTTP/1.1 304 Not Modified\r\nETag: \"d1\"\r\nContent-Length: 0\r\n\r\n")
        }
        ("GET", "/home") => {
            // kúsky „chunked“ (RFC 9112 7.1) – po 100 bajtoch
            let mut telo = Vec::new();
            for k in OBSAH_DOMOVA.as_bytes().chunks(100) {
                telo.extend_from_slice(format!("{:x}\r\n", k.len()).as_bytes());
                telo.extend_from_slice(k);
                telo.extend_from_slice(b"\r\n");
            }
            telo.extend_from_slice(b"0\r\n\r\n");
            s.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nETag: \"d1\"\r\nTransfer-Encoding: chunked\r\n\r\n",
            )?;
            s.write_all(&telo)
        }
        ("GET", "/items") => {
            assert_eq!(z.parameter("limit"), Some("2"));
            assert_eq!(z.parameter("sort"), Some("title"));
            match z.parameter("cursor") {
                None => json_odpoved(
                    &mut s,
                    200,
                    r#"{"items":[{"id":"m1","kind":"movie","title":"A",
                        "production_countries":[{"iso_3166_1":"US","name":"United States"}]},
                        {"id":"m2","kind":"movie","title":"B","origin_country":["CZ"," "]}],
                        "next_cursor":"c2"}"#,
                ),
                Some("c2") => json_odpoved(
                    &mut s,
                    200,
                    r#"{"items":[{"id":"s1","kind":"series","title":"C","unwatched_count":3}],"next_cursor":null}"#,
                ),
                Some(_) => problem(&mut s, 400, "invalid_cursor"),
            }
        }
        ("GET", "/items/m1") => json_odpoved(
            &mut s,
            200,
            r#"{"id":"m1","kind":"movie","title":"Skusobny film","runtime_minutes":50,"genres":["Dokument"],
               "cast":[{"name":"Herecka","character":"Postava","image":"/api/v1/images/o1?sig=o","person_id":"p1"}],
               "crew":[{"name":"Reziser","job":"Director","person_id":"p2"}],
               "preferred_version_id":"v1","versions":[{"id":"v1","label":"1080p","container":"mkv",
               "duration_ms":3000000,"status":"ok","streams":[
                 {"index":0,"kind":"video","codec":"hevc","width":1920,"height":1080,"bit_depth":10},
                 {"index":1,"kind":"audio","codec":"flac","channels":2,"language":"slk","is_default":true}],
               "external_tracks":[{"id":"t1","kind":"subtitle","codec":"subrip","language":"ces","title":"Cesky",
                                   "is_forced":false,"source":"sidecar","provider":"local"},
                                  {"id":"t2","kind":"audio","codec":"aac","language":"slk","derived_from_stream":1}]}]}"#,
        ),
        ("GET", "/items/serial1/children") => json_odpoved(
            &mut s,
            200,
            r#"[{"id":"sz1","kind":"season","title":"Sezona 1","season_number":1},
                {"id":"sz2","kind":"season","title":"Sezona 2","season_number":2,"available":false}]"#,
        ),
        ("GET", "/items/neexistuje") => odpovedz(
            &mut s,
            404,
            "application/problem+json",
            &[],
            br#"{"type":"about:blank","status":404,"code":"not_found","title":"Not Found",
                "detail":"polozka neexistuje","errors":[{"field":"id","message":"nezname id"}]}"#,
        ),
        ("DELETE", "/hls/rel1") => odpovedz(&mut s, 204, "application/json", &[], b""),
        ("DELETE", _) => problem(&mut s, 404, "not_found"),
        ("GET", "/events") => {
            stav.lock().unwrap().last_event_id = z.pole("last-event-id").map(String::from);
            assert_eq!(z.pole("accept"), Some("text/event-stream"));
            // bez Content-Length – prúd do konca spojenia; dve udalosti rozdelené medzi zápisy (a čítania)
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache\r\n\r\n")?;
            s.write_all(b"retry: 5000\nevent: item.updated\ndata: {\"id\":\"m1\",")?;
            s.flush()?;
            thread::sleep(Duration::from_millis(50));
            s.write_all(b"\"title\":\"Nov\xC3")?;
            s.flush()?;
            thread::sleep(Duration::from_millis(50));
            s.write_all(b"\xBD\"}\nid: 4")?;
            s.flush()?;
            thread::sleep(Duration::from_millis(50));
            s.write_all(b"2\r")?;
            s.flush()?;
            thread::sleep(Duration::from_millis(50));
            s.write_all(b"\n\r\n: udrziavanie spojenia\n\nevent: playback.progress\r\ndata: {\"position_ms\":1000}\r\n\r\n")
        }
        _ => problem(&mut s, 404, "not_found"),
    }
}

/// **H172:** skúšobná knižnica pre zber kandidátov: (id, žánre, jazyky zvuku ISO 639-2, dostupný). Filter `genre`
/// presne podľa mena, `audio_lang` ako server – `cs`/`cze` → `cze`; hodnotu, ktorú nepreloží (napr. s čiarkou),
/// potichu vynechá (vráti všetko – preto ju klient nesmie poslať). Strana 2 tituly, kurzor = posun.
const KNIZNICA_KANDIDATOV: [(&str, &[&str], &[&str], bool); 6] = [
    ("h1", &["Horor"], &["cze"], true),
    ("h2", &["Horor", "Thriller"], &["slo"], true),
    ("h3", &["Horor"], &["cze", "eng"], true),
    ("h4", &["Horor"], &["cze"], false),
    ("t1", &["Thriller"], &["cze"], true),
    ("x1", &["Drama"], &["eng"], true),
];

fn kandidati_odpoved(s: &mut TcpStream, z: &Ziadost, stav: &Mutex<Stav>) -> io::Result<()> {
    assert!(z.parameter("sort").is_some() && z.parameter("order").is_some(), "zber vždy so zoradením");
    match z.parameter("genre") {
        // trvalá chyba kombinácie
        Some("Zly") => return problem(s, 400, "invalid_genre"),
        // opakovaná chyba servera len pri tejto kombinácii (H177 D2)
        Some("Chybny") => return problem(s, 500, "internal"),
        // dočasné preťaženie (H177 D1) – kombinácia sa nesmie vyradiť
        Some("Pretazeny") => {
            let mut st = stav.lock().unwrap();
            if st.pretazeny_429 > 0 {
                st.pretazeny_429 -= 1;
                drop(st);
                let t = r#"{"type":"about:blank","status":429,"code":"too_many_requests","title":"Too Many Requests"}"#;
                return odpovedz(
                    s,
                    429,
                    "application/problem+json",
                    &[("Retry-After", "1".into())],
                    t.as_bytes(),
                );
            }
            return json_odpoved(
                s,
                200,
                r#"{"items":[{"id":"p1","kind":"movie","title":"p1"}],"next_cursor":null}"#,
            );
        }
        _ => {}
    }
    let zvuk = z.parameter("audio_lang").and_then(|l| match l {
        "cs" | "cze" | "ces" => Some("cze"),
        "sk" | "slo" | "slk" => Some("slo"),
        "en" | "eng" => Some("eng"),
        _ => None,
    });
    let vybrane: Vec<_> = KNIZNICA_KANDIDATOV
        .iter()
        .filter(|(_, g, _, _)| z.parameter("genre").is_none_or(|x| g.contains(&x)))
        .filter(|(_, _, a, _)| zvuk.is_none_or(|x| a.contains(&x)))
        .collect();
    let od: usize = z.parameter("cursor").and_then(|c| c.parse().ok()).unwrap_or(0);
    let strana: Vec<String> = vybrane
        .iter()
        .skip(od)
        .take(2)
        .map(|(id, _, _, d)| format!(r#"{{"id":"{id}","kind":"movie","title":"{id}","available":{d}}}"#))
        .collect();
    let dalsi = if od + 2 < vybrane.len() { format!(r#""{}""#, od + 2) } else { "null".into() };
    json_odpoved(s, 200, &format!(r#"{{"items":[{}],"next_cursor":{dalsi}}}"#, strana.join(",")))
}

/// H172: zoznam v tvare servera (`ListDto`).
fn zoznam_json(z: &(String, &'static str, String, String, Vec<String>), vlastny: bool) -> String {
    format!(
        r#"{{"id":"{}","kind":"{}","name":"{}","description":"","visibility":"{}","own":{vlastny},"can_edit":{vlastny},
            "share_count":0,"owner":"Obyvacka","item_count":{},"source":null,"updated_at":"2026-12-09T20:00:00Z"}}"#,
        z.0,
        z.1,
        z.2,
        z.3,
        z.4.len()
    )
}

/// H172: zoznamy používateľa, obľúbené a chcem vidieť, žánre s počtom – správanie ako server (systémové zoznamy
/// vzniknú pri prvom použití a nedajú sa zmazať, cudzí zdieľaný zoznam len na čítanie, prázdne meno 422).
fn zoznamy_servera(s: &mut TcpStream, z: &Ziadost, cesta: &str, stav: &Mutex<Stav>) -> io::Result<()> {
    let mut st = stav.lock().unwrap();
    for (id, druh) in [("f1", "favorites"), ("w1", "watchlist")] {
        if !st.zoznamy.iter().any(|x| x.0 == id) {
            st.zoznamy.push((id.into(), druh, String::new(), "private".into(), Vec::new()));
        }
    }
    let cudzi = r#"{"id":"cudzi","kind":"custom","name":"Cudzi","visibility":"shared","own":false,"can_edit":false,
                    "owner":"Iny","item_count":1}"#;
    let novy_obsah = |st: &mut Stav, zoznam: &str, polozka: &str, pridat: bool| {
        if let Some(x) = st.zoznamy.iter_mut().find(|x| x.0 == zoznam) {
            x.4.retain(|i| i != polozka);
            if pridat {
                x.4.push(polozka.to_string());
            }
        }
    };
    match (z.metoda.as_str(), cesta) {
        ("GET", "/genres") => {
            let t = match z.parameter("kind") {
                Some("series") => r#"[{"name":"Dr\u00e1ma","count":5}]"#,
                _ => r#"[{"name":"Horor","count":84},{"name":"Thriller","count":12}]"#,
            };
            drop(st);
            json_odpoved(s, 200, t)
        }
        ("GET", "/me/lists") => {
            let mut v: Vec<String> = st.zoznamy.iter().map(|x| zoznam_json(x, true)).collect();
            v.push(cudzi.into());
            drop(st);
            json_odpoved(s, 200, &format!("[{}]", v.join(",")))
        }
        ("POST", "/me/lists") => {
            st.nove_zoznamy.push(String::from_utf8_lossy(&z.telo).into_owned());
            let meno = z.text("name");
            if meno.trim().is_empty() {
                drop(st);
                let t = r#"{"type":"about:blank","status":422,"code":"validation_failed","title":"Unprocessable Content","errors":[{"field":"name","message":"required"}]}"#;
                return odpovedz(s, 422, "application/problem+json", &[], t.as_bytes());
            }
            st.dalsi_zoznam += 1;
            let id = format!("c{}", st.dalsi_zoznam);
            let vid = z.json().kluc("visibility").and_then(Json::text).unwrap_or_else(|| "private".into());
            st.zoznamy.push((id, "custom", meno, vid, Vec::new()));
            let t = zoznam_json(st.zoznamy.last().unwrap(), true);
            drop(st);
            json_odpoved(s, 201, &t)
        }
        (m, p) if p.starts_with("/items/") => {
            let (id, druh) = match p["/items/".len()..].rsplit_once('/') {
                Some((id, "favorite")) => (id.to_string(), "f1"),
                Some((id, _)) => (id.to_string(), "w1"),
                None => return problem(s, 404, "not_found"),
            };
            if id == "neexistuje" {
                drop(st);
                return problem(s, 404, "not_found");
            }
            novy_obsah(&mut st, druh, &id, m == "PUT");
            drop(st);
            odpovedz(s, 204, "application/json", &[], b"")
        }
        (m, p) => {
            let casti: Vec<&str> = p["/lists/".len()..].split('/').collect();
            if casti[0] == "cudzi" {
                drop(st);
                return match m {
                    "GET" => json_odpoved(s, 200, &format!(r#"{{"list":{cudzi},"items":[]}}"#)),
                    _ => problem(s, 403, "forbidden"),
                };
            }
            let Some(i) = st.zoznamy.iter().position(|x| x.0 == casti[0]) else {
                drop(st);
                return problem(s, 404, "not_found");
            };
            match (m, casti.as_slice()) {
                ("GET", [_]) => {
                    let mut polozky = Vec::new();
                    for t in &st.zoznamy[i].4 {
                        let v = |zoz: &str| st.zoznamy.iter().any(|x| x.0 == zoz && x.4.contains(t));
                        let vlastne: Vec<String> = st
                            .zoznamy
                            .iter()
                            .filter(|x| x.1 == "custom" && x.4.contains(t))
                            .map(|x| format!(r#""{}""#, x.0))
                            .collect();
                        polozky.push(format!(
                            r#"{{"id":"{t}","kind":"movie","title":"{t}","user_data":{{"watched":{},"favorite":{},"watchlist":{},"lists":[{}]}}}}"#,
                            t == "m-pozrety",
                            v("f1"),
                            v("w1"),
                            vlastne.join(",")
                        ));
                    }
                    let t = format!(
                        r#"{{"list":{},"items":[{}]}}"#,
                        zoznam_json(&st.zoznamy[i], true),
                        polozky.join(",")
                    );
                    drop(st);
                    json_odpoved(s, 200, &t)
                }
                ("PATCH", [_]) => {
                    let j = z.json();
                    // H177 d6: server, ktorý na PATCH odpovie bez tela (204)
                    if j.kluc("description").and_then(Json::text).as_deref() == Some("bez-tela") {
                        drop(st);
                        return odpovedz(s, 204, "application/json", &[], b"");
                    }
                    let system = st.zoznamy[i].1 != "custom";
                    if let Some(n) = j.kluc("name").and_then(Json::text) {
                        if system {
                            drop(st);
                            return problem(s, 403, "forbidden");
                        }
                        st.zoznamy[i].2 = n;
                    }
                    if let Some(v) = j.kluc("visibility").and_then(Json::text) {
                        st.zoznamy[i].3 = v;
                    }
                    let t = zoznam_json(&st.zoznamy[i], true);
                    drop(st);
                    json_odpoved(s, 200, &t)
                }
                ("DELETE", [_]) => {
                    if st.zoznamy[i].1 != "custom" {
                        drop(st);
                        return problem(s, 409, "conflict");
                    }
                    st.zoznamy.remove(i);
                    drop(st);
                    odpovedz(s, 204, "application/json", &[], b"")
                }
                ("PUT", [_, "order"]) => {
                    let nove: Vec<String> = match z.json().kluc("items") {
                        Some(Json::Pole(p)) => p.iter().filter_map(Json::text).collect(),
                        _ => Vec::new(),
                    };
                    st.zoznamy[i].4 = nove;
                    drop(st);
                    odpovedz(s, 204, "application/json", &[], b"")
                }
                (m @ ("PUT" | "DELETE"), [zoz, "items", polozka]) => {
                    let (zoz, polozka) = (zoz.to_string(), polozka.to_string());
                    novy_obsah(&mut st, &zoz, &polozka, m == "PUT");
                    drop(st);
                    odpovedz(s, 204, "application/json", &[], b"")
                }
                _ => {
                    drop(st);
                    problem(s, 404, "not_found")
                }
            }
        }
    }
}

/// Prepojené služby – skupiny podľa identifikátora, žiadne mená služieb.
fn sluzby(s: &mut TcpStream, z: &Ziadost, cesta: &str, stav: &Mutex<Stav>) -> io::Result<()> {
    let mut st = stav.lock().unwrap();
    match (z.metoda.as_str(), cesta) {
        ("GET", "") => {
            let t = r#"[
              {"id":"ucet-a","title":"Sluzba A","description":"Pozrete a zoznamy","account_link":true,"testable":false,
               "schema":{"type":"object","x-order":["sync_watched","sync_lists"],
                         "properties":{"sync_lists":{"type":"boolean"},"sync_watched":{"type":"boolean"}}},
               "values":{"sync_watched":true},"secrets":{},"customized":[]},
              {"id":"ucet-b","account_link":true},
              {"id":"ucet-c","account_link":true},
              {"id":"token-a","title":"Sluzba T","account_link":false,"testable":true,
               "schema":{"type":"object","properties":{"url":{"type":"string","x-order":2},
                         "api_key":{"type":"string","writeOnly":true,"x-order":1}}},
               "values":{},"secrets":{"api_key":false},"customized":[]}]"#;
            json_odpoved(s, 200, t)
        }
        ("POST", "/ucet-a/account" | "/ucet-b/account" | "/ucet-c/account") => json_odpoved(
            s,
            200,
            r#"{"user_code":"WXYZ-1234","verification_url":"https://overenie.priklad.sk/aktivuj","expires_in":600,"interval":5}"#,
        ),
        ("POST", "/ucet-a/account/poll") => {
            assert!(z.telo.is_empty());
            st.otazok_prepojenia += 1;
            if st.otazok_prepojenia <= 2 {
                return json_odpoved(s, 200, r#"{"state":"pending"}"#);
            }
            st.prepojeny_ucet = Some("divak".into());
            json_odpoved(s, 200, r#"{"state":"connected","account":"divak","message":"Ucet je prepojeny"}"#)
        }
        ("POST", "/ucet-b/account/poll") => {
            json_odpoved(s, 200, r#"{"state":"denied","message":"Pouzivatel prepojenie odmietol"}"#)
        }
        ("POST", "/ucet-c/account/poll") => json_odpoved(s, 200, r#"{"state":"expired"}"#),
        ("GET", "/ucet-a/account") => match &st.prepojeny_ucet {
            Some(u) => json_odpoved(s, 200, &format!(r#"{{"state":"connected","account":"{u}"}}"#)),
            None => json_odpoved(s, 200, r#"{"state":"disconnected"}"#),
        },
        ("DELETE", "/ucet-a") => {
            st.prepojeny_ucet = None;
            odpovedz(s, 204, "application/json", &[], b"")
        }
        ("PUT", "/token-a") => {
            let j = z.json();
            let hodnoty = j.kluc("values").cloned().unwrap_or(Json::Null);
            let kluc = hodnoty.kluc("api_key").and_then(Json::text).unwrap_or_default();
            let url = hodnoty.kluc("url").and_then(Json::text).unwrap_or_default();
            st.nastavenia_sluzby = Some(j);
            // tajomstvo sa nikdy nevracia – len či je nastavené
            json_odpoved(
                s,
                200,
                &format!(
                    r#"{{"id":"token-a","account_link":false,"testable":true,"values":{{"url":"{url}"}},
                        "secrets":{{"api_key":{}}},"customized":["url","api_key"]}}"#,
                    !kluc.is_empty()
                ),
            )
        }
        ("POST", "/token-a/test") => {
            let j = z.json();
            let hodnoty = match &j {
                Json::Null => st.nastavenia_sluzby.as_ref().and_then(|n| n.kluc("values")).cloned(),
                j => j.kluc("values").cloned(),
            };
            let ok = hodnoty.and_then(|h| h.kluc("api_key").and_then(Json::text)).as_deref() == Some("dobry");
            let sprava = if ok { "" } else { r#","message":"neplatny kluc""# };
            json_odpoved(
                s,
                200,
                &format!(
                    r#"{{"ok":{ok},"items":[{{"name":"spojenie","ok":true}},{{"name":"prihlasenie","ok":{ok}{sprava}}}]}}"#
                ),
            )
        }
        _ => problem(s, 404, "not_found"),
    }
}

/// Podpísané médiá: priamy prúd s rozsahmi (RFC 9110 14) a HLS (zoznamy, inicializácia, úsek fMP4).
fn medium(s: &mut TcpStream, z: &Ziadost, cesta: &str) -> io::Result<()> {
    match cesta {
        "/stream/x" => {
            let obsah = obsah_prudu();
            let n = obsah.len() as u64;
            let rozsah = z.pole("range").and_then(|r| r.strip_prefix("bytes=")).map(|r| {
                let (od, po) = r.split_once('-').unwrap();
                let od: u64 = od.parse().unwrap();
                let po: u64 = if po.is_empty() { n - 1 } else { po.parse::<u64>().unwrap().min(n - 1) };
                (od, po)
            });
            let hlava = z.metoda == "HEAD";
            match rozsah {
                Some((od, _)) if od >= n => {
                    odpovedz(s, 416, "video/x-matroska", &[("Content-Range", format!("bytes */{n}"))], b"")
                }
                Some((od, po)) => {
                    let kus = &obsah[od as usize..=po as usize];
                    let polia = [("Content-Range", format!("bytes {od}-{po}/{n}")), ("Accept-Ranges", "bytes".into())];
                    odpovedz(s, 206, "video/x-matroska", &polia, if hlava { b"" } else { kus })
                }
                None if hlava => {
                    let polia = [("Content-Length", n.to_string()), ("Accept-Ranges", "bytes".into())];
                    odpovedz(s, 200, "video/x-matroska", &polia, b"")
                }
                None => odpovedz(s, 200, "video/x-matroska", &[("Accept-Ranges", "bytes".into())], &obsah),
            }
        }
        "/hls/rel1/master.m3u8" => odpovedz(
            s,
            200,
            "audio/mpegurl",
            &[],
            b"#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-STREAM-INF:BANDWIDTH=8000000,CODECS=\"hvc1.2.4.L120.B0,ec-3\",RESOLUTION=1920x1080\nindex.m3u8?uid=u1&exp=4102444800&sig=def\n",
        ),
        "/hls/rel1/index.m3u8" => odpovedz(
            s,
            200,
            "audio/mpegurl",
            &[],
            b"#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:6\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-MAP:URI=\"init.mp4?sig=def\"\n#EXTINF:6.000,\nseg_00000.m4s?sig=def\n#EXT-X-ENDLIST\n",
        ),
        "/hls/rel1/init.mp4" => odpovedz(s, 200, "video/mp4", &[], b"\0\0\0\x10ftypiso6\0\0\0\0"),
        "/hls/rel1/seg_00000.m4s" => odpovedz(s, 200, "video/iso.segment", &[], b"\0\0\0\x08moof\0\0\0\x08mdat"),
        _ => problem(s, 404, "not_found"),
    }
}

// ------------------------------------------------------------------------------------------ pomôcky

fn tokeny(a: &str, r: &str) -> Tokeny {
    Tokeny {
        pristupovy: a.into(),
        obnovovaci: r.into(),
        plati_s: Some(900),
        zariadenie: Some("zar-7".into()),
        druh: Some("Bearer".into()),
        obnova_odoslana: false,
        // H156: generácia = číslo prístupového tokenu skúšobného servera (A1 = prvá obnova, STARY-A = 0)
        generacia: a.trim_start_matches(|c: char| !c.is_ascii_digit()).parse().unwrap_or(0),
    }
}

/// Spárovaný klient (tokeny, ktoré server práve považuje za platné: A0, R0).
fn sparovany(server: &Server) -> (Klient, PametTokenov) {
    let p = PametTokenov::s_tokenmi(tokeny("A0", "R0"));
    let k = Klient::cez_siet(&server.adresa, None, Box::new(p.clone())).unwrap();
    (k, p)
}

/// Úložisko, ktorého zápis sa dá zapnúť a vypnúť (plný disk, karta len na čítanie).
#[derive(Clone)]
struct Vrtkave {
    vnutro: PametTokenov,
    zlyhaj: Arc<AtomicBool>,
}

impl UlozenieTokenov for Vrtkave {
    fn nacitaj(&mut self) -> io::Result<Option<Tokeny>> {
        self.vnutro.nacitaj()
    }
    fn uloz(&mut self, t: &Tokeny) -> io::Result<()> {
        if self.zlyhaj.load(Ordering::SeqCst) && !t.obnova_odoslana {
            return Err(io::Error::other("karta je plná"));
        }
        self.vnutro.uloz(t)
    }
    fn zmaz(&mut self) -> io::Result<()> {
        self.vnutro.zmaz()
    }
}

// ------------------------------------------------------------------------------------------- skúšky

#[test]
fn stav_a_parovanie_kodom() {
    let server = spusti();
    let p = PametTokenov::default();
    let mut k = Klient::cez_siet(&server.adresa, None, Box::new(p.clone())).unwrap();
    let st = k.stav().unwrap();
    assert!(st.zije && st.pripraveny);
    assert_eq!(server.stav().log, ["GET /health", "GET /ready"], "stav v koreni servera, bez /api/v1");
    assert!(!k.sparovane().unwrap());
    assert!(matches!(k.ja(), Err(Chyba::Nesparovane)));

    let par = k.parovanie_zacni("Obývačka").unwrap();
    assert_eq!((par.kod.as_str(), par.interval(), par.plati_s), ("KOD-1", Duration::from_secs(5), Some(600)));
    let mut cakania = Vec::new();
    let s = k
        .parovanie_cakaj(&par, &mut |d| {
            cakania.push(d);
            true
        })
        .unwrap();
    assert_eq!(cakania, [Duration::from_secs(5); 3], "pred každou otázkou interval servera");
    let StavParovania::Schvalene(prihlasenie) = s else { panic!("{s:?}") };
    assert_eq!(prihlasenie.pouzivatel.unwrap().meno.as_deref(), Some("Obyvacka"));
    assert_eq!(p.tokeny(), Some(tokeny("A1", "R1")), "tokeny uložené");
    assert_eq!(p.zapisov(), 1);
    assert_eq!(k.zariadenie().unwrap().as_deref(), Some("zar-7"));
    assert_eq!(k.ja().unwrap().id, "u1");
    assert_eq!(server.stav().autorizacie.last().map(String::as_str), Some("Bearer A1"));

    // zrušené čakanie a prepadnutý kód (410)
    assert_eq!(k.parovanie_cakaj(&par, &mut |_| false).unwrap(), StavParovania::Caka);
    let stary = k.parovanie_zacni("stara").unwrap();
    assert_eq!(k.parovanie_over(&stary.kod).unwrap(), StavParovania::Prepadol);
    assert_eq!(p.tokeny(), Some(tokeny("A1", "R1")), "prepadnutý kód nezmení tokeny");
}

#[test]
fn obnova_pri_401_a_meniace_sa_tokeny() {
    let server = spusti();
    let p = PametTokenov::s_tokenmi(tokeny("STARY-A", "R0"));
    let mut k = Klient::cez_siet(&server.adresa, None, Box::new(p.clone())).unwrap();
    // 401 → jedna obnova (R0) → zopakovanie s novým prístupovým tokenom
    let d = k.domov().unwrap();
    assert_eq!(d.bloky.len(), 2);
    assert_eq!(p.tokeny(), Some(tokeny("A1", "R1")));
    assert_eq!(p.zapisov(), 2, "značka „obnova odoslaná“ a nová dvojica");
    // prístupový token „vyprší“ – ďalšia obnova už s novým obnovovacím tokenom
    server.stav().pristupovy = "VYPRSANY".into();
    k.domov().unwrap();
    assert_eq!(p.tokeny(), Some(tokeny("A2", "R2")));
    let st = server.stav();
    assert_eq!(st.prijate_obnovovacie, ["R0", "R1"], "každý obnovovací token len raz");
    assert_eq!(
        st.autorizacie,
        ["Bearer STARY-A", "Bearer A1", "Bearer A1", "Bearer A2"],
        "401 → obnova → jedno zopakovanie"
    );
    assert_eq!(st.log.iter().filter(|l| *l == "GET /api/v1/home").count(), 4);
}

#[test]
fn nove_tokeny_sa_ulozia_skor_ako_sa_pouziju() {
    let server = spusti();
    let vnutro = PametTokenov::s_tokenmi(tokeny("STARY-A", "R0"));
    let zlyhaj = Arc::new(AtomicBool::new(true));
    let u = Vrtkave { vnutro: vnutro.clone(), zlyhaj: zlyhaj.clone() };
    let mut k = Klient::cez_siet(&server.adresa, None, Box::new(u)).unwrap();
    assert!(matches!(k.ja(), Err(Chyba::Ulozenie(_))), "novú dvojicu nemožno uložiť");
    assert_eq!(server.stav().autorizacie, ["Bearer STARY-A"], "neuložený token A1 sa nepoužil");
    assert!(matches!(k.ja(), Err(Chyba::Ulozenie(_))), "kým sa neuloží, nič sa neposiela");
    assert_eq!(server.stav().log.len(), 2, "len prvé /me a obnova");
    zlyhaj.store(false, Ordering::SeqCst);
    assert_eq!(k.ja().unwrap().id, "u1");
    assert_eq!(vnutro.tokeny(), Some(tokeny("A1", "R1")));
    let st = server.stav();
    assert_eq!(st.prijate_obnovovacie, ["R0"], "obnovovací token sa neposlal znova");
    assert_eq!(st.autorizacie, ["Bearer STARY-A", "Bearer A1"]);
}

#[test]
fn opatovne_pouzitie_obnovovacieho_tokenu_odhlasi() {
    let server = spusti();
    server.stav().pouzite.push("R-UNIKNUTY".into());
    let p = PametTokenov::s_tokenmi(tokeny("STARY-A", "R-UNIKNUTY"));
    let mut k = Klient::cez_siet(&server.adresa, None, Box::new(p.clone())).unwrap();
    let e = k.domov().unwrap_err();
    assert!(matches!(e, Chyba::Odhlasene(Some(_))), "{e:?}");
    assert_eq!(e.kod(), Some("refresh_token_reused"));
    assert_eq!(p.tokeny(), None, "tokeny zabudnuté – treba nové párovanie");
    // H156 (nález H155 d4): dôvod pre záznam – server odmietol (nie pád uprostred obnovy), hlásenie raz
    let d = k.dovod_odhlasenia().expect("dôvod odhlásenia");
    assert_eq!(d, lyra_s3::DovodOdhlasenia::ServerOdmietol(Some("refresh_token_reused".into())));
    assert_eq!(
        d.text(),
        "S3: server odmietol obnovovací token (refresh_token_reused) – treba nové párovanie"
    );
    assert_eq!(k.dovod_odhlasenia(), None);
    assert!(matches!(k.domov(), Err(Chyba::Nesparovane)));
    assert_eq!(server.stav().prijate_obnovovacie, ["R-UNIKNUTY"]);

    // značka „obnova odoslaná“ (pád programu po odoslaní) – token sa už nikdy nepošle
    let mut t = tokeny("STARY-A", "R0");
    t.obnova_odoslana = true;
    let p = PametTokenov::s_tokenmi(t);
    let mut k = Klient::cez_siet(&server.adresa, None, Box::new(p.clone())).unwrap();
    assert!(matches!(k.domov(), Err(Chyba::Odhlasene(None))));
    assert_eq!(p.tokeny(), None);
    assert_eq!(server.stav().prijate_obnovovacie, ["R-UNIKNUTY"], "R0 neodišiel");
    let d = k.dovod_odhlasenia();
    assert_eq!(d, Some(lyra_s3::DovodOdhlasenia::Znacka), "pád uprostred obnovy – značka");
    assert!(d.unwrap().text().starts_with("S3: pád uprostred obnovy tokenu – značka na karte"));

    // odpoveď na obnovu sa stratila – neisté, token sa už nepošle
    let p = PametTokenov::s_tokenmi(tokeny("STARY-A", "R-ZRUS"));
    let mut k = Klient::cez_siet(&server.adresa, None, Box::new(p.clone())).unwrap();
    assert!(matches!(k.domov(), Err(Chyba::Odhlasene(None))));
    assert_eq!(p.tokeny(), None);
    assert_eq!(k.dovod_odhlasenia(), Some(lyra_s3::DovodOdhlasenia::StratenaOdpoved));
    assert!(matches!(k.domov(), Err(Chyba::Nesparovane)));
    assert_eq!(server.stav().prijate_obnovovacie, ["R-UNIKNUTY", "R-ZRUS"]);

    // iné 5xx bez Retry-After (501) – neisté, token sa už nepošle
    server.stav().pretazenie.push((501, None));
    let p = PametTokenov::s_tokenmi(tokeny("STARY-A", "R-501"));
    let mut k = Klient::cez_siet(&server.adresa, None, Box::new(p.clone())).unwrap();
    let e = k.domov().unwrap_err();
    assert!(matches!(e, Chyba::Odhlasene(Some(_))) && e.stav() == Some(501), "{e:?}");
    assert_eq!(p.tokeny(), None);
    assert!(matches!(k.obnov(), Err(Chyba::Nesparovane)));
    assert_eq!(server.stav().prijate_obnovovacie, ["R-UNIKNUTY", "R-ZRUS", "R-501"]);
}

/// H493: server sa reštartuje a sprostredkovateľ pred ním odpovedá 502 – jedna taká odpoveď na obnovu tokenu nesmie
/// zariadenie odhlásiť (krabička aj počítač by potrebovali nové párovanie).
#[test]
fn restart_servera_pri_obnove_neodhlasi() {
    for stav in [500, 502, 504, 522, 524] {
        let server = spusti();
        server.stav().obnovovaci = "R5".into();
        server.stav().pretazenie.push((stav, None));
        let p = PametTokenov::s_tokenmi(tokeny("STARY-A", "R5"));
        let mut k = Klient::cez_siet(&server.adresa, None, Box::new(p.clone())).unwrap();
        let e = k.domov().unwrap_err();
        assert!(matches!(e, Chyba::Server(_)) && e.stav() == Some(stav), "{e:?}");
        assert_eq!(p.tokeny(), Some(tokeny("STARY-A", "R5")), "token platí, značka zrušená");
        assert_eq!(k.dovod_odhlasenia(), None);
        // ďalší pokus až po odklade, server sa nezahltí
        assert!(matches!(k.domov(), Err(Chyba::Odlozene(o)) if o <= Duration::from_secs(5)));
        assert_eq!(server.stav().prijate_obnovovacie, ["R5"]);
        // nový klient (ďalšie spustenie programu) odklad nepozná a obnova prejde
        let mut k = Klient::cez_siet(&server.adresa, None, Box::new(p.clone())).unwrap();
        assert_eq!(k.domov().unwrap().bloky.len(), 2);
        assert_eq!(p.tokeny(), Some(tokeny("A1", "R1")));

        // ak server obnovu predsa stihol, povie to pri ďalšom pokuse a až vtedy sa zariadenie odhlási
        let server = spusti();
        server.stav().pouzite.push("R0".into());
        server.stav().pretazenie.push((stav, None));
        let p = PametTokenov::s_tokenmi(tokeny("STARY-A", "R0"));
        let k = |p: &PametTokenov| Klient::cez_siet(&server.adresa, None, Box::new(p.clone())).unwrap();
        assert!(matches!(k(&p).domov(), Err(Chyba::Server(_))));
        assert!(matches!(k(&p).domov(), Err(Chyba::Odhlasene(Some(_)))));
        assert_eq!(p.tokeny(), None);
    }
}

#[test]
fn pretazeny_server_token_zachova() {
    let server = spusti();
    server.stav().obnovovaci = "R5".into();
    // 503 s Retry-After: 0 – server obnovu nespracoval, token platí a smie sa poslať znova
    server.stav().pretazenie.push((503, Some("0")));
    let p = PametTokenov::s_tokenmi(tokeny("STARY-A", "R5"));
    let mut k = Klient::cez_siet(&server.adresa, None, Box::new(p.clone())).unwrap();
    let e = k.domov().unwrap_err();
    assert!(matches!(e, Chyba::Server(_)), "{e:?}");
    assert_eq!((e.stav(), e.kod(), e.opakovat_po()), (Some(503), Some("overloaded"), Some(Duration::ZERO)));
    assert_eq!(p.tokeny(), Some(tokeny("STARY-A", "R5")), "token platí, značka zrušená");
    assert_eq!(k.domov().unwrap().bloky.len(), 2, "po odklade obnova prejde");
    assert_eq!(p.tokeny(), Some(tokeny("A1", "R1")));
    assert_eq!(server.stav().prijate_obnovovacie, ["R5", "R5"], "druhýkrát len po nespracovanej požiadavke");

    // 429 s Retry-After: 120 – ďalšia obnova sa odloží a nič sa neposiela
    server.stav().pristupovy = "VYPRSANY".into();
    server.stav().pretazenie.push((429, Some("120")));
    let e = k.domov().unwrap_err();
    assert_eq!((e.stav(), e.opakovat_po()), (Some(429), Some(Duration::from_secs(120))));
    let e = k.domov().unwrap_err();
    let Chyba::Odlozene(za) = e else { panic!("čakaný odklad: {e:?}") };
    assert!(za > Duration::from_secs(100) && za <= Duration::from_secs(120), "{za:?}");
    assert_eq!(server.stav().prijate_obnovovacie, ["R5", "R5", "R1"], "počas odkladu nič neodišlo");
    assert_eq!(p.tokeny(), Some(tokeny("A1", "R1")));

    // iné 5xx s Retry-After (502) – tiež nespracované, token platí
    let server = spusti();
    server.stav().pretazenie.push((502, Some("1")));
    let p = PametTokenov::s_tokenmi(tokeny("STARY-A", "R0"));
    let mut k = Klient::cez_siet(&server.adresa, None, Box::new(p.clone())).unwrap();
    let e = k.domov().unwrap_err();
    assert_eq!((e.stav(), e.opakovat_po()), (Some(502), Some(Duration::from_secs(1))), "{e:?}");
    assert_eq!(p.tokeny(), Some(tokeny("STARY-A", "R0")));
    assert!(matches!(k.domov(), Err(Chyba::Odlozene(_))));
    assert_eq!(server.stav().prijate_obnovovacie, ["R0"]);
}

#[test]
fn odhlasenie_204() {
    let server = spusti();
    let (mut k, p) = sparovany(&server);
    k.odhlas().unwrap();
    assert_eq!(p.tokeny(), None);
    assert!(matches!(k.domov(), Err(Chyba::Nesparovane)));
    assert!(server.stav().log.contains(&"POST /api/v1/auth/logout".to_string()));
    assert!(server.stav().odhlasene);
}

#[test]
fn obnova_bez_spojenia_token_zachova() {
    // voľný port, na ktorom nik nepočúva – spojenie sa nenadviaže, nič neodíde
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let p = PametTokenov::s_tokenmi(tokeny("A0", "R0"));
    let mut k = Klient::cez_siet(&format!("http://127.0.0.1:{port}"), None, Box::new(p.clone())).unwrap();
    assert!(matches!(k.obnov(), Err(Chyba::Siet { odoslane: false, .. })));
    assert_eq!(p.tokeny(), Some(tokeny("A0", "R0")), "token platí ďalej, značka zrušená");
    // https bez overenia servera: spojenie TCP vznikne, ale požiadavka sa nikdy nepošle
    let server = spusti();
    let https = server.adresa.replace("http://", "https://");
    let mut k = Klient::cez_siet(&https, None, Box::new(p.clone())).unwrap();
    let e = k.obnov().unwrap_err();
    assert!(matches!(e, Chyba::Siet { chyba: http::Chyba::Zabezpecene(_), odoslane: false }), "{e:?}");
    assert_eq!(p.tokeny(), Some(tokeny("A0", "R0")));
    assert!(server.stav().prijate_obnovovacie.is_empty());
}

#[test]
fn profil_plan_priamy_prud_a_priebeh() {
    let server = spusti();
    let (mut k, _) = sparovany(&server);
    let s = Schopnosti::nove().video("hevc", 1920, 1080, 10).video("h264", 1920, 1080, 8).zvuk("flac", 8);
    k.schopnosti_uloz(&s).unwrap();
    let (cesta, telo) = server.stav().schopnosti.clone().unwrap();
    assert_eq!(cesta, "/devices/zar-7/capabilities");
    assert_eq!(telo, s.json().zapis());

    let plan = k.plan(&PlanZiadost::pre("film1")).unwrap();
    assert_eq!(
        plan.zdroj_pokracovania.as_deref(),
        Some("ucet-a"),
        "pozícia „pokračovať“ z prepojenej služby"
    );
    let z = &plan.moznosti_zvuku[0];
    assert_eq!((z.prud, z.jazyk.as_deref(), z.komentar), (Some(1), Some("slk"), false));
    assert_eq!(plan.metoda, MetodaPrehravania::Priamo);
    assert!(!plan.je_hls());
    let url = k.adresa_planu(&plan).unwrap().unwrap();
    assert_eq!(url.cesta, "/api/v1/stream/x?uid=u1&exp=4102444800&sig=abc");
    let obsah = obsah_prudu();
    let mut o = k.otvor(&url, Metoda::Get, Some((100, Some(199)))).unwrap();
    assert_eq!(o.stav(), 206);
    assert_eq!(o.rozsah(), Some(lyra_s3::RozsahObsahu { od: 100, po: 199, celkom: Some(1000) }));
    assert_eq!(o.cele(4096).unwrap(), &obsah[100..200]);
    let mut o = k.otvor(&url, Metoda::Get, Some((990, None))).unwrap();
    assert_eq!(o.cele(4096).unwrap(), &obsah[990..]);
    let mut o = k.otvor(&url, Metoda::Head, None).unwrap();
    assert_eq!((o.stav(), o.hlavicka.pole("content-length")), (200, Some("1000")));
    assert_eq!(o.cele(4096).unwrap(), b"", "HEAD bez tela");
    let mut o = k.otvor(&url, Metoda::Get, None).unwrap();
    assert_eq!(o.cele(4096).unwrap(), obsah);
    assert_eq!(k.otvor(&url, Metoda::Get, Some((5000, None))).unwrap_err().stav(), Some(416));
    let bez_podpisu = k.adresa("/api/v1/stream/x").unwrap();
    assert_eq!(k.otvor(&bez_podpisu, Metoda::Get, None).unwrap_err().kod(), Some("invalid_signature"));
    assert_eq!(server.stav().autorizacie.len(), 2, "podpísané médiá idú bez prístupového tokenu");

    let mut pr = Priebeh::nove("film1", 0, UdalostPriebehu::Start);
    pr.dlzka_ms = Some(3000);
    let u = k.priebeh(&pr).unwrap().unwrap();
    assert_eq!((u.pozrete, u.pozicia_ms, u.pocet_pozreti), (false, Some(0), Some(0)), "tvar user_data");
    pr.udalost = UdalostPriebehu::Priebeh;
    pr.pozicia_ms = 1000;
    k.priebeh(&pr).unwrap();
    pr.udalost = UdalostPriebehu::Stop;
    pr.pozicia_ms = 2900;
    assert!(k.priebeh(&pr).unwrap().unwrap().pozrete);
    let st = server.stav();
    let udalosti: Vec<String> =
        st.priebeh.iter().filter_map(|j| j.kluc("event").and_then(Json::text)).collect();
    assert_eq!(udalosti, ["start", "progress", "stop"]);
    assert_eq!(st.priebeh[2].kluc("position_ms").and_then(Json::cele), Some(2900));
    drop(st);

    let nic = k.plan(&PlanZiadost::pre("nic")).unwrap();
    assert_eq!((nic.metoda.clone(), k.adresa_planu(&nic).unwrap()), (MetodaPrehravania::Nepodporovane, None));
    assert_eq!(nic.dovody, ["video_codec"]);
}

#[test]
fn plan_hls_remux() {
    let server = spusti();
    let (mut k, _) = sparovany(&server);
    let plan = k.plan(&PlanZiadost { zaciatok_ms: Some(0), ..PlanZiadost::pre("film2") }).unwrap();
    assert_eq!(plan.metoda, MetodaPrehravania::Remux);
    assert!(plan.je_hls());
    assert_eq!((plan.relacia.as_deref(), plan.dalsia_polozka.as_deref()), (Some("rel1"), Some("e2")));
    assert_eq!(plan.useky.len(), 2);
    assert_eq!((plan.useky[1].druh.clone(), plan.useky[1].od_ms), (lyra_s3::DruhUseku::Zaver, 5000));
    let master = k.adresa_planu(&plan).unwrap().unwrap();
    let text = |k: &mut Klient, u| {
        String::from_utf8(k.otvor(u, Metoda::Get, None).unwrap().cele(1 << 16).unwrap()).unwrap()
    };
    let m = text(&mut k, &master);
    let index = master.spoj(m.lines().find(|r| !r.starts_with('#') && !r.is_empty()).unwrap()).unwrap();
    assert_eq!(index.cesta, "/api/v1/hls/rel1/index.m3u8?uid=u1&exp=4102444800&sig=def");
    let i = text(&mut k, &index);
    let init = i.lines().find_map(|r| r.strip_prefix("#EXT-X-MAP:URI=\"")?.strip_suffix('"')).unwrap();
    let usek = i.lines().find(|r| r.starts_with("seg_")).unwrap();
    let init = k.otvor(&index.spoj(init).unwrap(), Metoda::Get, None).unwrap().cele(1024).unwrap();
    assert_eq!(&init[4..8], b"ftyp");
    let usek = k.otvor(&index.spoj(usek).unwrap(), Metoda::Get, None).unwrap().cele(1024).unwrap();
    assert_eq!(&usek[4..8], b"moof");
    k.hls_koniec("rel1").unwrap();
    k.hls_koniec("uz-skoncena").unwrap();
    let st = server.stav();
    assert!(st.log.contains(&"DELETE /api/v1/hls/rel1".to_string()));
    assert!(st.log.contains(&"DELETE /api/v1/hls/uz-skoncena".to_string()));
}

#[test]
fn domov_kniznica_detail_deti_a_chyba() {
    let server = spusti();
    let (mut k, _) = sparovany(&server);
    let d = k.domov().unwrap();
    let druhy: Vec<DruhBloku> = d.bloky.iter().map(|b| b.druh.clone()).collect();
    assert_eq!(druhy, [DruhBloku::Riadok, DruhBloku::Oznam], "neznámy blok vynechaný");
    let riadok: Vec<&str> = d.polozky_bloku(&d.bloky[0]).map(|p| p.nazov.as_str()).collect();
    assert_eq!(riadok, ["Skusobny film", "Diel 1"], "položky z voľného poľa „item_ids“");
    assert_eq!(d.bloky[0].nazov.as_deref(), Some("Pokracovat v pozerani"));
    assert_eq!(d.bloky[0].surovy.kluc("layout").and_then(Json::text).as_deref(), Some("poster"));
    assert_eq!(d.bloky[1].text.as_deref(), Some("Server sa aktualizuje"));
    assert_eq!(d.nezname_bloky.len(), 1);

    let r = k.rozlozenie_domova().unwrap();
    assert_eq!((r.len(), r[1].id.as_str(), r[1].skryty), (2, "b3", true));
    let mut nove = r.clone();
    nove[1].skryty = false;
    k.rozlozenie_domova_uloz(&nove).unwrap();
    assert_eq!(
        server.stav().rozlozenie.as_deref(),
        Some(
            r#"{"blocks":[{"id":"b1","title":"Pokracovat v pozerani","hidden":false},{"id":"b3","title":"Oznamy","hidden":false}]}"#
        )
    );
    let plagat = d.polozky["m1"].obrazky.plagat.clone().unwrap();
    assert_eq!(
        k.adresa_obrazka(&plagat, Some(300)).unwrap().cesta,
        "/api/v1/images/p1?uid=u1&exp=4102444800&sig=img&w=300"
    );

    let mut f =
        FilterPoloziek { limit: Some(2), triedenie: Some("title".into()), ..FilterPoloziek::default() };
    let mut vsetky = Vec::new();
    loop {
        let s = k.polozky(&f).unwrap();
        vsetky.extend(s.polozky.into_iter().map(|p| p.id));
        match s.dalsi_kurzor {
            Some(c) => f.kurzor = Some(c),
            None => break,
        }
    }
    assert_eq!(vsetky, ["m1", "m2", "s1"]);
    // H121: krajina pôvodu – zo súhrnu (pole textov aj objektov); filter len v krabičke, serveru sa neposiela
    let s = k.polozky(&FilterPoloziek { kurzor: None, ..f.clone() }).unwrap();
    let krajiny: Vec<Vec<String>> = s.polozky.iter().map(|p| p.krajiny.clone()).collect();
    assert_eq!(krajiny, [vec!["United States".to_string()], vec!["CZ".to_string()]]);
    let f_cz = FilterPoloziek { kurzor: None, krajina: Some("cz".into()), ..f.clone() };
    let s = k.polozky(&f_cz).unwrap();
    assert_eq!(
        (s.polozky.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), s.dalsi_kurzor.as_deref()),
        (vec!["m2"], Some("c2")),
        "strana prefiltrovaná, kurzor servera ostáva"
    );
    assert!(!server.stav().log.iter().any(|r| r.contains("countr") || r.contains("krajin")), "neposiela sa");

    let det = k.polozka("m1").unwrap();
    assert_eq!((det.dlzka_min, det.preferovana_verzia.as_deref()), (Some(50), Some("v1")));
    assert_eq!(det.verzie[0].prudy[0].bitova_hlbka, Some(10));
    assert_eq!(det.verzie[0].externe[0].jazyk.as_deref(), Some("ces"));
    let x = &det.verzie[0].externe[1];
    assert_eq!(
        (x.druh.clone(), x.kodek.as_deref(), x.odvodena_z_prudu),
        (lyra_s3::DruhPrudu::Zvuk, Some("aac"), Some(1))
    );
    assert_eq!((det.herci[0].id.as_deref(), det.herci[0].uloha.as_deref()), (Some("p1"), Some("Postava")));
    assert_eq!(det.stab[0].uloha.as_deref(), Some("Director"));
    let deti = k.deti("serial1").unwrap();
    assert_eq!(deti.iter().map(|d| d.cislo_sezony).collect::<Vec<_>>(), [Some(1), Some(2)]);
    assert!(!deti[1].dostupne);

    let Err(Chyba::Server(p)) = k.polozka("neexistuje") else { panic!("čakaná chyba 404") };
    assert_eq!(
        (p.stav, p.kod.as_deref(), p.podrobnosti.as_deref()),
        (404, Some("not_found"), Some("polozka neexistuje"))
    );
    assert_eq!((p.chyby[0].pole.as_str(), p.chyby[0].sprava.as_str()), ("id", "nezname id"));
    let st = server.stav();
    assert!(st.log.contains(&"GET /api/v1/items?sort=title&limit=2&cursor=c2".to_string()), "{:?}", st.log);
}

/// H71: domov podmienene – prvý raz telo a `ETag`, s ním 304 (nezmenený, bez tela); 401 → obnova → zopakovanie.
#[test]
fn domov_podmienene_etag_h71() {
    let server = spusti();
    let p = PametTokenov::s_tokenmi(tokeny("STARY-A", "R0"));
    let mut k = Klient::cez_siet(&server.adresa, None, Box::new(p.clone())).unwrap();
    let (telo, etag) = k.domov_podmienene(None).unwrap().expect("telo domova");
    assert_eq!(etag.as_deref(), Some("\"d1\""));
    assert_eq!(lyra_s3::typy::rozober_domov(&telo).unwrap(), k.domov().unwrap());
    assert_eq!(k.domov_podmienene(etag.as_deref()).unwrap(), None, "304 – nezmenený");
    assert_eq!(k.domov_podmienene(Some("\"iny\"")).unwrap().map(|x| x.1), Some(etag));
    let st = server.stav();
    assert_eq!(st.prijate_obnovovacie, ["R0"], "401 → jedna obnova");
}

/// **H460:** obrázok bez podpisu (súhrn z uloženej knižnice) – s prístupovým tokenom ide, bez neho 403.
#[test]
fn obrazok_bez_podpisu_s_tokenom_h460() {
    let server = spusti();
    let (mut k, _) = sparovany(&server);
    let url = k.adresa_obrazka("/api/v1/images/p1", None).unwrap();
    assert!(k.otvor(&url, Metoda::Get, None).is_err(), "bez podpisu a tokenu 403");
    let mut o = k.otvor_s_tokenom(&url).unwrap();
    assert_eq!(o.cele(1 << 20).unwrap(), b"JPEG-original-plnej-velkosti");
    assert_eq!(k.hlavicka_obrazka().as_deref(), Some("Bearer A0"));
}

/// **H93:** zmenšené obrázky – server berie ľubovoľnú šírku; len povolené (zoznam v odpovedi 422); len niektoré
/// (bez zoznamu – štandardné šírky); žiadne (originál ide – „zmenšené nejdú“); obrázok, ktorý server nemá (404 –
/// nerozhodnuté). `w` sa pripája za podpis (`&w=`), podpis ostane.
#[test]
fn zmensene_obrazky_422_h93() {
    use lyra_s3::SirkyServera;
    let plagat = "/api/v1/images/p1?uid=u1&exp=4102444800&sig=img";
    let polia = [("Accept", "image/jpeg, image/png;q=0.9, image/webp;q=0.8")];

    // ľubovoľná šírka
    let server = spusti();
    let (mut k, _) = sparovany(&server);
    let v = k.over_sirky(plagat, 233, &polia);
    assert_eq!(v.sirky, SirkyServera::Lubovolne);
    assert_eq!(v.text_pokusov(), "w 240 → 200");
    assert_eq!(v.obrazok, Some((Some(240), b"WEBP-240".to_vec())));
    assert_eq!(server.stav().log, [format!("GET {plagat}&w=240")], "bez tokenu, podpis ostal, `&w=`");
    assert!(server.stav().autorizacie.is_empty(), "podpísaný obrázok bez tokenu");

    // len povolené šírky – zoznam v tele odpovede 422 → najbližšia ≥ potrebnej
    let server = spusti();
    {
        let mut st = server.stav();
        st.sirky_obrazkov = Some(vec![160, 320, 640]);
        st.sirky_v_tele = true;
    }
    let (mut k, _) = sparovany(&server);
    let v = k.over_sirky(plagat, 240, &polia);
    assert_eq!(v.sirky, SirkyServera::Povolene(vec![160, 320, 640]));
    assert_eq!(v.text_pokusov(), "w 240 → 422, w 320 → 200");
    assert_eq!(v.sirky.sirka(240), Some(320));
    let (stav, telo) = v.chyba.clone().unwrap();
    assert_eq!(stav, 422);
    assert!(String::from_utf8_lossy(&telo).contains("validation_failed"));

    // povolené len niektoré, server nepovie ktoré – raz štandardné šírky
    let server = spusti();
    server.stav().sirky_obrazkov = Some(vec![300, 500]);
    let (mut k, _) = sparovany(&server);
    let v = k.over_sirky(plagat, 240, &polia);
    assert_eq!(v.sirky, SirkyServera::Povolene(lyra_s3::obrazky::STANDARDNE_SIRKY.to_vec()));
    assert_eq!(v.text_pokusov(), "w 240 → 422, w 300 → 200");

    // zmenšené nejdú vôbec – originál áno → len originály
    let server = spusti();
    server.stav().sirky_obrazkov = Some(Vec::new());
    let (mut k, _) = sparovany(&server);
    let v = k.over_sirky(plagat, 240, &polia);
    assert_eq!(v.sirky, SirkyServera::Nejdu);
    assert_eq!(v.text_pokusov(), "w 240 → 422, w 300 → 422, originál → 200");
    assert_eq!(v.obrazok, Some((None, b"JPEG-original-plnej-velkosti".to_vec())));
    assert_eq!(server.stav().log.len(), 3, "najviac tri požiadavky");

    // obrázok, ktorý server nemá (404) – nič sa nerozhodne
    let v = k.over_sirky("/api/v1/images/chyba?sig=x", 240, &polia);
    assert_eq!((&v.sirky, v.text_pokusov().as_str()), (&SirkyServera::Nezname, "w 240 → 404"));
}

/// **H147:** `GET /setup` bez tokenu – šírky náhľadov zo servera (nezoradené → zoradené), tolerantne (pole chýba,
/// `null`), starší server bez `/setup` (404 → chyba – volajúci sonduje ako doteraz).
#[test]
fn nastavenie_servera_h147() {
    let server = spusti();
    server.stav().setup = Some(
        r#"{"needs_setup":false,"server_name":"Domaci","language":"sk","image_widths":[640,160,320],"novsie":1}"#
            .into(),
    );
    let (mut k, _) = sparovany(&server);
    let n = k.nastavenie_servera().unwrap();
    assert_eq!(n.sirky_obrazkov, [160, 320, 640], "zoradené");
    assert!(n.sirky_v_odpovedi && !n.potrebuje_nastavenie);
    assert_eq!(n.jazyk.as_deref(), Some("sk"));
    assert!(!format!("{n:?}").contains("Domaci"), "meno servera sa nečíta");
    assert_eq!(server.stav().log, ["GET /api/v1/setup"]);
    assert!(server.stav().autorizacie.is_empty(), "bez tokenu");

    // pole chýba, `null`, prázdne → žiadne náhľady
    for (telo, v_odpovedi) in [
        (r#"{"needs_setup":true}"#, false),
        (r#"{"needs_setup":false,"image_widths":null}"#, false),
        (r#"{"image_widths":[]}"#, true),
    ] {
        server.stav().setup = Some(telo.into());
        let n = k.nastavenie_servera().unwrap();
        assert_eq!((n.sirky_obrazkov.len(), n.sirky_v_odpovedi), (0, v_odpovedi), "{telo}");
    }
    // nie objekt → chyba odpovede
    server.stav().setup = Some("[160]".into());
    assert!(matches!(k.nastavenie_servera(), Err(Chyba::Odpoved(_))));
    // starší server bez `/setup`
    server.stav().setup = None;
    match k.nastavenie_servera() {
        Err(Chyba::Server(p)) => assert_eq!(p.stav, 404),
        x => panic!("{x:?}"),
    }
}

/// **H147:** plagát cez náhľad WebP – šírka vybraná zo šírok `/setup` (najmenšia ≥ potrebnej, inak najväčšia),
/// `&w=` za podpisom; náhľad odmietnutý (422 – šírka nie je povolená, 403 – podpis kryje aj `w`) → originál
/// a kód odmietnutia (do záznamu); bez šírky rovno originál.
#[test]
fn plagat_cez_nahlad_a_zaloha_h147() {
    use lyra_s3::obrazky::vyber_sirku;
    let plagat = "/api/v1/images/p1?uid=u1&exp=4102444800&sig=img";
    let polia = [("Accept", "image/webp, image/jpeg;q=0.9")];
    let server = spusti();
    {
        let mut st = server.stav();
        st.setup = Some(r#"{"image_widths":[780,160,320]}"#.into());
        st.sirky_obrazkov = Some(vec![160, 320, 780]);
    }
    let (mut k, _) = sparovany(&server);
    let sirky = k.nastavenie_servera().unwrap().sirky_obrazkov;
    // karta 233 bodov → 320
    let w = vyber_sirku(&sirky, 233);
    assert_eq!(w, Some(320));
    let o = k.obrazok(plagat, w, &polia, 1 << 20).unwrap();
    assert_eq!((o.bajty.as_slice(), o.sirka, o.odmietnuty), (&b"WEBP-320"[..], Some(320), None));
    // žiadna nestačí → najväčšia povolená (nie originál)
    assert_eq!(vyber_sirku(&sirky, 1000), Some(780));
    assert_eq!(server.stav().log[1..], [format!("GET {plagat}&w=320")]);

    // šírka, ktorú server neberie (422) → originál
    server.stav().log.clear();
    let o = k.obrazok(plagat, Some(300), &polia, 1 << 20).unwrap();
    assert_eq!((o.sirka, o.odmietnuty), (None, Some(422)));
    assert_eq!(o.bajty, b"JPEG-original-plnej-velkosti");
    assert_eq!(server.stav().log, [format!("GET {plagat}&w=300"), format!("GET {plagat}")]);

    // podpis kryje aj `w` (403) → originál
    server.stav().podpis_kryje_w = true;
    let o = k.obrazok(plagat, Some(320), &polia, 1 << 20).unwrap();
    assert_eq!((o.sirka, o.odmietnuty), (None, Some(403)));
    // bez šírky (prázdny zoznam) rovno originál – jedna požiadavka
    server.stav().log.clear();
    assert_eq!(vyber_sirku(&[], 233), None);
    let o = k.obrazok(plagat, None, &polia, 1 << 20).unwrap();
    assert_eq!((o.sirka, o.odmietnuty), (None, None));
    assert_eq!(server.stav().log.len(), 1);
    // obrázok, ktorý server nemá (404) – originál sa neskúša (dopadol by rovnako)
    server.stav().log.clear();
    assert!(matches!(
        k.obrazok("/api/v1/images/chyba?sig=x", Some(320), &polia, 1 << 20),
        Err(Chyba::Server(_))
    ));
    assert_eq!(server.stav().log.len(), 1);
    assert!(server.stav().autorizacie.is_empty(), "podpísané obrázky bez tokenu");
}

/// **H93:** token z úložiska po platnosti (`exp` z JWT voči hodinám – predohrev po dlhej pauze) sa obnoví **vopred**:
/// bez odpovede 401 a bez zopakovania (denník 02, 8. 12.: `GET home 401, POST auth/refresh 200, GET home 200`).
/// Nový token už ide podľa monotónnych hodín – ďalšia požiadavka bez obnovy. Bez hodín ako doteraz (401 → obnova).
#[test]
fn token_obnoveny_vopred_bez_401_h93() {
    let server = spusti();
    {
        let mut st = server.stav();
        st.jwt_s = Some(900);
        st.pristupovy = "NOVSI-NA-SERVERI".into();
    }
    let stary = jwt(ZACIATOK_JWT - 2000, ZACIATOK_JWT - 1100);
    let p = PametTokenov::s_tokenmi(tokeny(&stary, "R0"));
    let mut k = Klient::cez_siet(&server.adresa, None, Box::new(p.clone())).unwrap();
    k.nastav_hodiny(Box::new(|| Some(std::time::UNIX_EPOCH + Duration::from_secs(ZACIATOK_JWT))));
    k.domov().unwrap();
    let novy = jwt(ZACIATOK_JWT + 1, ZACIATOK_JWT + 901);
    {
        let st = server.stav();
        assert_eq!(st.log, ["POST /api/v1/auth/refresh", "GET /api/v1/home"], "bez 401 a zopakovania");
        assert_eq!(st.autorizacie, [format!("Bearer {novy}")]);
        assert_eq!(st.prijate_obnovovacie, ["R0"]);
    }
    assert_eq!(k.obnova_vopred(), Some(Duration::ZERO), "token už bol po platnosti");
    assert_eq!(k.obnova_vopred(), None, "hlásenie raz");
    assert_eq!(p.tokeny().map(|t| t.pristupovy), Some(novy));
    // nový token platí 900 s od prijatia – bez obnovy
    k.domov().unwrap();
    assert_eq!(server.stav().log.len(), 3);
    assert_eq!(k.obnova_vopred(), None);

    // bez času zo siete sa platnosť tokenu z úložiska neposudzuje – ako doteraz: 401 → obnova → zopakovanie
    let server = spusti();
    server.stav().pristupovy = "NOVSI-NA-SERVERI".into();
    let p = PametTokenov::s_tokenmi(tokeny(&stary, "R0"));
    let mut k = Klient::cez_siet(&server.adresa, None, Box::new(p.clone())).unwrap();
    k.nastav_hodiny(Box::new(|| None));
    k.domov().unwrap();
    assert_eq!(server.stav().log, ["GET /api/v1/home", "POST /api/v1/auth/refresh", "GET /api/v1/home"]);
    assert_eq!(k.obnova_vopred(), None);
}

/// **H93:** token prijatý v tomto behu (`expires_in` 2 s – H117: rezerva 20 %, 0,4 s) sa obnoví vopred podľa
/// monotónnych hodín; preťažený server (429) pri obnove vopred token zachová a požiadavka ide so starým tokenom,
/// ďalšia obnova až po odklade (žiadna slučka).
#[test]
fn token_vopred_podla_monotonnych_hodin_a_pretazenie_h93() {
    let server = spusti();
    server.stav().jwt_s = Some(2);
    let (mut k, p) = sparovany(&server);
    k.obnov().unwrap();
    k.ja().unwrap();
    assert_eq!(k.obnova_vopred(), None, "token práve prišiel");
    thread::sleep(Duration::from_millis(1600));
    k.ja().unwrap();
    let zostavalo = k.obnova_vopred().expect("obnova vopred");
    assert!(zostavalo <= Duration::from_millis(500), "{zostavalo:?}");
    {
        let st = server.stav();
        assert_eq!(
            st.log,
            ["POST /api/v1/auth/refresh", "GET /api/v1/me", "POST /api/v1/auth/refresh", "GET /api/v1/me"]
        );
        assert_eq!(st.prijate_obnovovacie, ["R0", "R1"]);
    }
    assert_eq!(p.tokeny().map(|t| t.obnovovaci).as_deref(), Some("R2"));

    // preťaženie pri obnove vopred: token ostáva, požiadavka ide so starým (server ho ešte berie)
    thread::sleep(Duration::from_millis(1600));
    server.stav().pretazenie = vec![(429, Some("120"))];
    server.stav().log.clear();
    k.ja().unwrap();
    k.ja().unwrap();
    assert_eq!(
        server.stav().log,
        ["POST /api/v1/auth/refresh", "GET /api/v1/me", "GET /api/v1/me"],
        "po 429 ďalšia obnova až po odklade"
    );
    assert_eq!(k.obnova_vopred(), None);
    assert_eq!(p.tokeny().map(|t| t.obnovovaci).as_deref(), Some("R2"), "token zachovaný");
}

/// **H117:** obnova vopred aj bez požiadavky (predohrev, budenie vlákna S3) – pri 80 % platnosti; `do_obnovy`
/// povie, kedy. Denník 02 X96 8. 12. 20:22: `token obnovený vopred (platil ešte 0 s)` – obnova len pri požiadavke
/// a až v poslednej minúte.
#[test]
fn token_obnoveny_pri_80_percentach_bez_poziadavky_h117() {
    let server = spusti();
    server.stav().jwt_s = Some(2);
    let (mut k, p) = sparovany(&server);
    k.obnov().unwrap();
    let d = k.do_obnovy().expect("platnosť známa");
    assert!(d > Duration::from_millis(1400) && d <= Duration::from_millis(1600), "{d:?}");
    assert!(!k.obnov_ak_treba().unwrap(), "ešte netreba");
    assert_eq!(server.stav().log, ["POST /api/v1/auth/refresh"]);
    thread::sleep(Duration::from_millis(1650));
    assert_eq!(k.do_obnovy(), Some(Duration::ZERO));
    assert!(k.obnov_ak_treba().unwrap(), "po 80 % platnosti");
    let zostavalo = k.obnova_vopred().expect("záznam obnovy vopred");
    assert!(zostavalo > Duration::ZERO && zostavalo <= Duration::from_millis(400), "{zostavalo:?}");
    assert_eq!(server.stav().log, ["POST /api/v1/auth/refresh", "POST /api/v1/auth/refresh"]);
    assert_eq!(p.tokeny().map(|t| t.obnovovaci).as_deref(), Some("R2"));
    // nový token – ďalšia požiadavka bez obnovy
    k.ja().unwrap();
    assert_eq!(server.stav().log.last().map(String::as_str), Some("GET /api/v1/me"));
    assert_eq!(k.obnova_vopred(), None);
}

#[test]
fn prepojene_sluzby() {
    let server = spusti();
    let (mut k, _) = sparovany(&server);
    let sk = k.sluzby().unwrap();
    let ids: Vec<&str> = sk.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["ucet-a", "ucet-b", "ucet-c", "token-a"]);
    assert!(sk[0].prepojenie_uctu && !sk[3].prepojenie_uctu && sk[3].overitelna);
    assert_eq!(sk[0].poradie_poli(), ["sync_watched", "sync_lists"]);
    assert_eq!(sk[3].poradie_poli(), ["api_key", "url"]);
    assert_eq!(sk[3].tajomstva.get("api_key"), Some(&false));

    // prepojenie účtu kódom: dvakrát „čaká“, potom prepojené
    assert_eq!(k.sluzba_prepojenie("ucet-a").unwrap().stav, StavPrepojenia::Odpojene);
    let kod = k.sluzba_prepoj_zacni("ucet-a").unwrap();
    assert_eq!(
        (kod.kod.as_str(), kod.adresa_overenia.as_str()),
        ("WXYZ-1234", "https://overenie.priklad.sk/aktivuj")
    );
    let mut cakania = Vec::new();
    let p = k
        .sluzba_prepoj_cakaj("ucet-a", &kod, &mut |d| {
            cakania.push(d);
            true
        })
        .unwrap();
    assert_eq!(cakania, [Duration::from_secs(5); 3], "interval servera pred každou otázkou");
    assert_eq!((p.stav, p.ucet.as_deref()), (StavPrepojenia::Prepojene, Some("divak")));
    assert_eq!(k.sluzba_prepojenie("ucet-a").unwrap().ucet.as_deref(), Some("divak"));
    k.sluzba_odpoj("ucet-a").unwrap();
    assert_eq!(k.sluzba_prepojenie("ucet-a").unwrap().stav, StavPrepojenia::Odpojene);

    // zamietnuté a prepadnuté; zrušené čakanie
    let kod = k.sluzba_prepoj_zacni("ucet-b").unwrap();
    let p = k.sluzba_prepoj_cakaj("ucet-b", &kod, &mut |_| true).unwrap();
    assert_eq!(
        (p.stav, p.sprava.as_deref()),
        (StavPrepojenia::Zamietnute, Some("Pouzivatel prepojenie odmietol"))
    );
    let kod = k.sluzba_prepoj_zacni("ucet-c").unwrap();
    assert_eq!(k.sluzba_prepoj_cakaj("ucet-c", &kod, &mut |_| true).unwrap().stav, StavPrepojenia::Prepadol);
    assert_eq!(k.sluzba_prepoj_cakaj("ucet-c", &kod, &mut |_| false).unwrap().stav, StavPrepojenia::Caka);

    // nastavenia tokenom a overenie (navrhnuté aj uložené)
    let zle = Json::Objekt(vec![("api_key".into(), "zly".into())]);
    let o = k.sluzba_over("token-a", Some((&zle, &[]))).unwrap();
    assert!(!o.ok && o.kontroly[0].ok && !o.kontroly[1].ok);
    assert_eq!(o.kontroly[1].sprava.as_deref(), Some("neplatny kluc"));
    let dobre =
        Json::Objekt(vec![("api_key".into(), "dobry".into()), ("url".into(), "http://10.0.0.9".into())]);
    let g = k.sluzba_nastav("token-a", &dobre, &["timeout"]).unwrap().unwrap();
    assert_eq!(g.tajomstva.get("api_key"), Some(&true));
    assert!(g.hodnoty.kluc("api_key").is_none(), "tajomstvo sa nevracia");
    let ulozene = server.stav().nastavenia_sluzby.clone().unwrap();
    assert_eq!(
        ulozene.zapis(),
        r#"{"values":{"api_key":"dobry","url":"http://10.0.0.9"},"reset":["timeout"]}"#
    );
    assert!(k.sluzba_over("token-a", None).unwrap().ok, "uložené nastavenia");
    let st = server.stav();
    assert!(st.log.contains(&"POST /api/v1/me/integrations/ucet-a/account/poll".to_string()));
    assert!(st.log.contains(&"DELETE /api/v1/me/integrations/ucet-a".to_string()));
}

#[test]
fn udalosti_rozdelene_medzi_citania() {
    let server = spusti();
    let (mut k, _) = sparovany(&server);
    let mut u = k.udalosti(Some("41")).unwrap();
    let a = u.dalsia().unwrap().unwrap();
    assert_eq!(
        (a.druh.as_str(), a.data.as_str(), a.id.as_str()),
        ("item.updated", r#"{"id":"m1","title":"Nový"}"#, "42")
    );
    let b = u.dalsia().unwrap().unwrap();
    assert_eq!(
        (b.druh.as_str(), b.data.as_str(), b.id.as_str()),
        ("playback.progress", r#"{"position_ms":1000}"#, "42")
    );
    assert_eq!(u.dalsia().unwrap(), None, "server prúd ukončil");
    assert_eq!((u.posledne_id(), u.opakovanie_ms()), ("42", Some(5000)));
    assert_eq!(server.stav().last_event_id.as_deref(), Some("41"));
}

// ------------------------------------------------------------------- H153: viac klientov nad jedným úložiskom

/// H153: dočasný priečinok skúšky (zmaže sa na začiatku aj na konci).
fn docasny_h153(meno: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("lyra-s3-{meno}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// H153: server – žiadny obnovovací token neprišiel dvakrát a zariadenie nie je odhlásené.
fn bez_opakovania(server: &Server) {
    let st = server.stav();
    let mut v = st.prijate_obnovovacie.clone();
    v.sort();
    v.dedup();
    assert_eq!(
        v.len(),
        st.prijate_obnovovacie.len(),
        "obnovovací token dvakrát: {:?}",
        st.prijate_obnovovacie
    );
    assert!(!st.odhlasene, "server zariadenie odhlásil (refresh_token_reused)");
}

/// **H153 (nález H151) – dvaja klienti, každý s vlastným otvorením toho istého súboru tokenov (ako dve vlákna S3
/// alebo dva procesy – `flock` patrí otvorenému súboru), obnovia naraz:** pod zámkom pošle obnovu len prvý, druhý
/// novú dvojicu prevezme zo súboru (`karta_iny_klient`). Žiadne `refresh_token_reused`, tokeny v súbore ostanú
/// a obaja s nimi pracujú. Päť kôl (poradie vlákien sa mení).
#[test]
fn h153_dvaja_klienti_jeden_subor_obnova_naraz() {
    use lyra_s3::{SuborTokenov, ZdrojObnovy};
    use std::sync::Barrier;
    let d = docasny_h153("h153-subor");
    // H156 (CI Android): bez zámkov súborov sa dvaja klienti nevylúčia – skúška nemá čo overiť
    if !lyra_s3::tokeny::zamky_suborov_funguju(&d) {
        let _ = std::fs::remove_dir_all(&d);
        return;
    }
    let server = spusti();
    let cesta = d.join("tokeny.json");
    SuborTokenov::novy(&cesta).uloz(&tokeny("A0", "R0")).unwrap();
    let novy = || Klient::cez_siet(&server.adresa, None, Box::new(SuborTokenov::novy(&cesta))).unwrap();
    let mut klienti = vec![novy(), novy()];
    for k in &mut klienti {
        assert!(k.sparovane().unwrap(), "obaja načítali A0, R0");
    }
    for kolo in 1..=5u32 {
        let b = Arc::new(Barrier::new(2));
        let vlakna: Vec<_> = klienti
            .drain(..)
            .map(|mut k| {
                let b = b.clone();
                thread::spawn(move || {
                    b.wait();
                    let r = k.obnov();
                    let z = k.zdroj_obnovy();
                    (k, r, z)
                })
            })
            .collect();
        let mut zdroje = Vec::new();
        for v in vlakna {
            let (k, r, z) = v.join().unwrap();
            assert!(r.is_ok(), "kolo {kolo}: {r:?}");
            zdroje.push(z.unwrap());
            klienti.push(k);
        }
        zdroje.sort_by_key(|z| z.text());
        assert_eq!(zdroje, [ZdrojObnovy::KartaInyKlient, ZdrojObnovy::Server], "kolo {kolo}");
        bez_opakovania(&server);
        assert_eq!(server.stav().prijate_obnovovacie.len(), kolo as usize, "jedna obnova na kolo");
        let ulozene = SuborTokenov::novy(&cesta).nacitaj().unwrap().expect("tokeny v súbore ostali");
        assert_eq!(ulozene.obnovovaci, format!("R{kolo}"));
        assert!(!ulozene.obnova_odoslana);
        for k in &mut klienti {
            assert_eq!(k.ja().unwrap().id, "u1", "kolo {kolo}: nový prístupový token u oboch");
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// **H153:** dvaja klienti nad jednou pamäťou tokenov (kópie [`PametTokenov`] – spoločný zámok): po obnove prvého
/// dostane druhý so starým prístupovým tokenom 401 → pod zámkom prečíta úložisko a dvojicu prvého prevezme bez
/// požiadavky na server; požiadavka sa zopakuje s novým tokenom. Súčasná obnova vopred oboch – jedna požiadavka.
#[test]
fn h153_dvaja_klienti_pamat_401_a_naraz() {
    use lyra_s3::ZdrojObnovy;
    use std::sync::Barrier;
    let server = spusti();
    let p = PametTokenov::s_tokenmi(tokeny("A0", "R0"));
    let mut a = Klient::cez_siet(&server.adresa, None, Box::new(p.clone())).unwrap();
    let mut b = Klient::cez_siet(&server.adresa, None, Box::new(p.clone())).unwrap();
    assert!(a.sparovane().unwrap() && b.sparovane().unwrap());
    a.obnov().unwrap();
    assert_eq!(a.zdroj_obnovy(), Some(ZdrojObnovy::Server));
    assert_eq!(a.zdroj_obnovy(), None, "hlásenie raz");
    // b má v pamäti A0/R0 – server A0 už neberie
    assert_eq!(b.ja().unwrap().id, "u1");
    assert_eq!(b.zdroj_obnovy(), Some(ZdrojObnovy::KartaInyKlient));
    {
        let st = server.stav();
        assert_eq!(st.prijate_obnovovacie, ["R0"], "R0 len raz");
        assert_eq!(st.log, ["POST /api/v1/auth/refresh", "GET /api/v1/me", "GET /api/v1/me"]);
        assert_eq!(st.autorizacie, ["Bearer A0", "Bearer A1"]);
    }
    assert_eq!(p.tokeny(), Some(tokeny("A1", "R1")));
    // obaja naraz
    let bar = Arc::new(Barrier::new(2));
    let vlakna: Vec<_> = [a, b]
        .into_iter()
        .map(|mut k| {
            let bar = bar.clone();
            thread::spawn(move || {
                bar.wait();
                (k.obnov().is_ok(), k.zdroj_obnovy())
            })
        })
        .collect();
    let mut z: Vec<_> = vlakna.into_iter().map(|v| v.join().unwrap()).collect();
    z.sort_by_key(|x| x.1.map(ZdrojObnovy::text));
    assert_eq!(z, [(true, Some(ZdrojObnovy::KartaInyKlient)), (true, Some(ZdrojObnovy::Server))]);
    assert_eq!(server.stav().prijate_obnovovacie, ["R0", "R1"]);
    bez_opakovania(&server);
    assert_eq!(p.tokeny().map(|t| t.obnovovaci).as_deref(), Some("R2"));
}

/// H153: úložisko bez zámku, do ktorého iný klient (napr. starší proces) zapíše novú dvojicu hneď po našej značke
/// „obnova odoslaná“ – server náš token odmietne (`refresh_token_reused`); pred zabudnutím sa úložisko prečíta znova
/// a dvojica iného klienta sa prevezme (nezmaže sa). Bez nej (na karte stále náš minutý) sa zabudne ako doteraz.
#[derive(Clone)]
struct InyKlientPoZnacke {
    vnutro: PametTokenov,
    novy: Arc<Mutex<Option<Tokeny>>>,
}

impl UlozenieTokenov for InyKlientPoZnacke {
    fn nacitaj(&mut self) -> io::Result<Option<Tokeny>> {
        self.vnutro.nacitaj()
    }
    fn uloz(&mut self, t: &Tokeny) -> io::Result<()> {
        self.vnutro.uloz(t)?;
        if t.obnova_odoslana
            && let Some(n) = self.novy.lock().unwrap().take()
        {
            self.vnutro.uloz(&n)?;
        }
        Ok(())
    }
    fn zmaz(&mut self) -> io::Result<()> {
        self.vnutro.zmaz()
    }
}

#[test]
fn h153_odmietnuty_token_nezmaze_dvojicu_ineho_klienta() {
    use lyra_s3::ZdrojObnovy;
    let server = spusti();
    // iný klient R0 už použil (server dal R1) a dvojicu R1 uloží až po našej značke
    server.stav().pouzite.push("R0".into());
    server.stav().obnovovaci = "R1".into();
    let p = PametTokenov::s_tokenmi(tokeny("A0", "R0"));
    let ina = tokeny("A1", "R1");
    let u = InyKlientPoZnacke { vnutro: p.clone(), novy: Arc::new(Mutex::new(Some(ina.clone()))) };
    let mut k = Klient::cez_siet(&server.adresa, None, Box::new(u)).unwrap();
    assert!(k.obnov().is_ok(), "dvojica iného klienta prevzatá");
    assert_eq!(k.zdroj_obnovy(), Some(ZdrojObnovy::KartaInyKlient));
    assert_eq!(p.tokeny(), Some(ina), "tokeny iného klienta ostali");
    assert_eq!(server.stav().prijate_obnovovacie, ["R0"]);
    // bez iného klienta – na karte stále náš minutý → zabudnúť (ako doteraz)
    let server = spusti();
    server.stav().pouzite.push("R0".into());
    let p = PametTokenov::s_tokenmi(tokeny("A0", "R0"));
    let mut k = Klient::cez_siet(&server.adresa, None, Box::new(p.clone())).unwrap();
    let e = k.obnov().unwrap_err();
    assert_eq!(e.kod(), Some("refresh_token_reused"));
    assert_eq!(p.tokeny(), None);
}

/// H153: pomocník skúšky [`h153_zamok_po_pade_procesu`] – v detskom procese zamkne súbor z `H153_ZAMOK` a čaká,
/// kým ho rodič nezabije. Sám (bez premennej) nerobí nič.
#[test]
#[ignore = "pomocník skúšky h153_zamok_po_pade_procesu (detský proces)"]
fn h153_pomocnik_drzi_zamok() {
    let Ok(p) = std::env::var("H153_ZAMOK") else { return };
    let z = lyra_s3::tokeny::zamkni_subor(std::path::Path::new(&p), Duration::from_secs(10)).unwrap();
    assert!(z.drzi());
    println!("H153-ZAMKNUTE");
    thread::sleep(Duration::from_secs(120));
    drop(z);
}

/// **H153:** zámok tokenov neuviazne pri páde: iný **proces** ho drží (klient tu čaká a skončí `TimedOut`, obnovu
/// nepošle); po zabití procesu (bez upratovania) ho jadro pustí so zatvorením deskriptora a klient ho dostane hneď.
#[test]
#[cfg(unix)]
fn h153_zamok_po_pade_procesu() {
    use std::process::{Command, Stdio};
    // 32-bitový ARM v CI beží pod qemu-arm (`-L` sysroot len pre rodiča) – dieťa cez `current_exe()` nenabehne
    // (ako `siet/tests/preklad_klica.rs`); proces s pádom overujú 64-bitové ciele, logika zámku je rovnaká
    if cfg!(target_arch = "arm") {
        return;
    }
    let d = docasny_h153("h153-pad");
    // H156 (CI Android): systém bez zámkov súborov – nie je čo pustiť
    if !lyra_s3::tokeny::zamky_suborov_funguju(&d) {
        let _ = std::fs::remove_dir_all(&d);
        return;
    }
    let zamok = d.join("tokeny.json.zamok");
    let mut dieta = Command::new(std::env::current_exe().unwrap())
        .args(["h153_pomocnik_drzi_zamok", "--exact", "--ignored", "--nocapture", "--test-threads=1"])
        .env("H153_ZAMOK", &zamok)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut riadky = BufReader::new(dieta.stdout.take().unwrap());
    let mut r = String::new();
    while !r.contains("H153-ZAMKNUTE") {
        r.clear();
        assert!(riadky.read_line(&mut r).unwrap() > 0, "detský proces skončil bez zámku");
    }
    let e = lyra_s3::tokeny::zamkni_subor(&zamok, Duration::from_millis(300)).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::TimedOut, "zámok drží iný proces");
    // klient so súborom tokenov vedľa: obnova čaká na zámok – tu len overenie, že súbor tokenov sa nezmenil
    dieta.kill().unwrap();
    dieta.wait().unwrap();
    let od = std::time::Instant::now();
    let z = lyra_s3::tokeny::zamkni_subor(&zamok, Duration::from_secs(10)).unwrap();
    assert!(z.drzi());
    assert!(od.elapsed() < Duration::from_secs(2), "po páde procesu hneď: {:?}", od.elapsed());
    drop(z);
    let _ = std::fs::remove_dir_all(&d);
}

/// **H156 (nález H155 d1):** zámok tokenov drží iný proces (čakanie skončí `TimedOut`): obnova vopred zlyhá,
/// požiadavka ide so starým tokenom; pri jej 401 sa na zámok **nečaká druhýkrát** (pred H156 vlákno S3 nemé až
/// 2 × lehota), chyba je úložisko `TimedOut` (záznam „zámok tokenov“), tokeny ostanú a obnova neodišla.
#[derive(Clone)]
struct ObsadenyZamok {
    vnutro: PametTokenov,
    pokusov: Arc<std::sync::atomic::AtomicUsize>,
}

impl UlozenieTokenov for ObsadenyZamok {
    fn nacitaj(&mut self) -> io::Result<Option<Tokeny>> {
        self.vnutro.nacitaj()
    }
    fn uloz(&mut self, t: &Tokeny) -> io::Result<()> {
        self.vnutro.uloz(t)
    }
    fn zmaz(&mut self) -> io::Result<()> {
        self.vnutro.zmaz()
    }
    fn zamkni(&mut self) -> io::Result<lyra_s3::ZamokTokenov> {
        self.pokusov.fetch_add(1, Ordering::SeqCst);
        Err(io::Error::new(io::ErrorKind::TimedOut, "zámok tokenov drží iný klient"))
    }
}

#[test]
fn h156_obsadeny_zamok_caka_sa_raz() {
    let server = spusti();
    server.stav().pristupovy = "NOVSI-NA-SERVERI".into();
    let stary = jwt(ZACIATOK_JWT - 2000, ZACIATOK_JWT - 1100);
    let p = PametTokenov::s_tokenmi(tokeny(&stary, "R0"));
    let pokusov = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let u = ObsadenyZamok { vnutro: p.clone(), pokusov: pokusov.clone() };
    let mut k = Klient::cez_siet(&server.adresa, None, Box::new(u)).unwrap();
    k.nastav_hodiny(Box::new(|| Some(std::time::UNIX_EPOCH + Duration::from_secs(ZACIATOK_JWT))));
    let e = k.domov().unwrap_err();
    assert!(matches!(&e, Chyba::Ulozenie(x) if x.kind() == io::ErrorKind::TimedOut), "{e:?}");
    assert_eq!(pokusov.load(Ordering::SeqCst), 1, "na zámok sa čaká raz (vopred), po 401 už nie");
    {
        let st = server.stav();
        assert_eq!(st.log, ["GET /api/v1/home"], "so starým tokenom, obnova neodišla");
        assert!(st.prijate_obnovovacie.is_empty());
    }
    assert_eq!(p.tokeny().map(|t| (t.obnovovaci, t.obnova_odoslana)), Some(("R0".into(), false)));
    assert!(k.sparovane().unwrap(), "tokeny ostali");
}

/// **H172:** zoznamy používateľa na serveri – obľúbené a chcem vidieť (vzniknú samé), nový zoznam, tituly do
/// zoznamu a späť, poradie, cudzí zdieľaný zoznam len na čítanie, systémové zoznamy sa nezmažú; žánre s počtom.
#[test]
fn h172_zoznamy_oblubene_a_zanre() {
    let server = spusti();
    let (mut k, _) = sparovany(&server);
    let z = k.zoznamy().unwrap();
    let druhy: Vec<(&str, DruhZoznamuServera, bool)> =
        z.iter().map(|x| (x.id.as_str(), x.druh.clone(), x.vlastny)).collect();
    assert_eq!(
        druhy,
        [
            ("f1", DruhZoznamuServera::Oblubene, true),
            ("w1", DruhZoznamuServera::ChcemVidiet, true),
            ("cudzi", DruhZoznamuServera::Vlastny, false)
        ]
    );
    assert_eq!(z[0].meno, None, "obľúbené bez mena – meno dá obrazovka");

    k.oblubene("m1", true).unwrap();
    k.oblubene("m2", true).unwrap();
    k.chcem_vidiet("m1", true).unwrap();
    k.oblubene("m-pozrety", true).unwrap();
    let f = k.zoznam("f1").unwrap();
    assert_eq!(f.zoznam.pocet, Some(3));
    let ids: Vec<&str> = f.polozky.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["m1", "m2", "m-pozrety"]);
    assert!(f.polozky[0].pouzivatel.oblubene && f.polozky[0].pouzivatel.na_neskor);
    assert!(!f.polozky[1].pouzivatel.na_neskor);
    let nepozrete: Vec<&str> = f.polozky.iter().filter(|p| !p.pozrety()).map(|p| p.id.as_str()).collect();
    assert_eq!(nepozrete, ["m1", "m2"], "Obľúbené na krabičke skryjú pozreté");
    k.oblubene("m2", false).unwrap();
    assert_eq!(k.zoznam("f1").unwrap().polozky.len(), 2);

    // nový zoznam: meno orezané; prázdne meno sa ani neposiela
    let novy = k.zoznam_novy("  Na vikend ", None, None).unwrap();
    assert_eq!(
        (novy.id.as_str(), novy.meno.as_deref(), novy.druh.clone()),
        ("c1", Some("Na vikend"), DruhZoznamuServera::Vlastny)
    );
    assert!(k.zoznam_novy("   ", None, None).is_err());
    let zdielany =
        k.zoznam_novy("Spolocny", Some("pre vsetkych"), Some(&ViditelnostZoznamu::Zdielany)).unwrap();
    assert_eq!(zdielany.viditelnost, ViditelnostZoznamu::Zdielany);
    assert_eq!(
        server.stav().nove_zoznamy,
        [
            r#"{"name":"Na vikend"}"#,
            r#"{"name":"Spolocny","description":"pre vsetkych","visibility":"shared"}"#
        ]
    );
    let u = k.zoznam_uprav("c2", Some(" Spolocny 2 "), None, None).unwrap().unwrap();
    assert_eq!(u.meno.as_deref(), Some("Spolocny 2"), "meno orezané");
    assert_eq!(
        k.zoznam_uprav("c2", None, Some("bez-tela"), None).unwrap(),
        None,
        "PATCH bez tela (204) = úspech"
    );
    let patch_pred = server.stav().log.iter().filter(|r| r.starts_with("PATCH")).count();
    assert!(k.zoznam_uprav("c2", Some("  "), None, None).is_err(), "prázdne meno sa nepošle");
    assert!(k.zoznam_poradie("c2", &[]).is_err(), "prázdne poradie sa nepošle");
    assert_eq!(server.stav().log.iter().filter(|r| r.starts_with("PATCH")).count(), patch_pred);

    k.zoznam_polozka("c1", "m1", true).unwrap();
    let f = k.zoznam("f1").unwrap();
    assert_eq!(f.polozky[0].pouzivatel.zoznamy, ["c1"], "user_data.lists – vlastné zoznamy titulu");
    k.oblubene("m3", true).unwrap();
    k.zoznam_poradie("f1", &["m3", "m-pozrety", "m1"]).unwrap();
    let ids: Vec<String> = k.zoznam("f1").unwrap().polozky.into_iter().map(|p| p.id).collect();
    assert_eq!(ids, ["m3", "m-pozrety", "m1"]);
    k.zoznam_polozka("c1", "m1", false).unwrap();
    assert!(k.zoznam("c1").unwrap().polozky.is_empty());

    // cudzí zdieľaný len na čítanie, systémové zoznamy sa nezmažú, neznámy titul 404
    let Err(Chyba::Server(p)) = k.zoznam_polozka("cudzi", "m1", true) else { panic!("čakaná chyba 403") };
    assert_eq!(p.stav, 403);
    let Err(Chyba::Server(p)) = k.zoznam_zmaz("f1") else { panic!("čakaná chyba 409") };
    assert_eq!(p.stav, 409);
    let Err(Chyba::Server(p)) = k.oblubene("neexistuje", true) else { panic!("čakaná chyba 404") };
    assert_eq!(p.stav, 404);
    k.zoznam_zmaz("c1").unwrap();
    assert!(!k.zoznamy().unwrap().iter().any(|x| x.id == "c1"));
    assert!(k.zoznam("c1").is_err());

    let zanre = k.zanre_s_poctom(Some("movie")).unwrap();
    assert_eq!((zanre[0].meno.as_str(), zanre[0].pocet), ("Horor", Some(84)));
    assert_eq!(k.zanre_s_poctom(Some("series")).unwrap()[0].meno, "Dráma");
    let st = server.stav();
    for r in [
        "PUT /api/v1/items/m1/favorite",
        "DELETE /api/v1/items/m2/favorite",
        "PUT /api/v1/items/m1/watchlist",
        "PUT /api/v1/lists/c1/items/m1",
        "PUT /api/v1/lists/f1/order",
        "PATCH /api/v1/lists/c2",
        "GET /api/v1/genres?kind=movie",
    ] {
        assert!(st.log.iter().any(|x| x == r), "{r}: {:?}", st.log);
    }
    assert_eq!(
        st.log.iter().filter(|x| x.starts_with("POST /api/v1/me/lists")).count(),
        2,
        "prázdne meno sa neposlalo"
    );
}

/// **H172:** zber kandidátov náhodného výberu – viac žánrov a jazykov ako kombinácie (jedna hodnota na parameter,
/// nikdy čiarka), strany po kurzore, zjednotenie bez opakovania a bez nedostupných; chybná kombinácia sa vynechá.
#[test]
fn h172_zber_kandidatov() {
    use lyra_s3::KrokZberu;
    let server = spusti();
    let (mut k, _) = sparovany(&server);
    let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let h = HodnotyFiltra {
        druh: Some("Movie".into()),
        zanre: v(&["Horor", "Thriller", "Zly"]),
        jazyky_zvuku: v(&["cs", "ces", "sk,en"]),
        jazyky_titulkov: Vec::new(),
    };
    let mut z = ZberKandidatov::novy(&h, 42).unwrap();
    assert_eq!(z.kombinacii(), 3, "Horor·cze, Thriller·cze, Zly·cze – „ces“ = „cs“, „sk,en“ sa vynechá");
    let mut kroky = Vec::new();
    let mut prve_po = None;
    for krok in 0..20 {
        match k.zber_krok(&mut z) {
            Ok(KrokZberu::Hotovo) => break,
            Ok(x) => kroky.push(x),
            Err(e) => panic!("{e}"),
        }
        if prve_po.is_none() && z.prve_strany() {
            prve_po = Some(krok + 1);
        }
    }
    assert!(z.hotovo());
    assert_eq!(
        kroky,
        [KrokZberu::Strana, KrokZberu::Strana, KrokZberu::Vyradena { stav: Some(400) }, KrokZberu::Strana],
        "trvalá chyba vyradí kombináciu hneď, ostatné pokračujú"
    );
    assert_eq!(prve_po, Some(3), "prvé strany všetkých kombinácií skôr ako ďalšie strany");
    let mut ids: Vec<String> = z.kandidati().iter().map(|p| p.id.clone()).collect();
    ids.sort();
    // Horor·cze: h1, h3, h4 (nedostupný) – 2 strany; Thriller·cze: t1
    assert_eq!(ids, ["h1", "h3", "t1"]);
    let st = server.stav();
    let zberu: Vec<&String> = st.log.iter().filter(|r| r.contains("limit=200")).collect();
    assert_eq!(zberu.len(), 4, "{zberu:?}");
    assert!(zberu.iter().all(|r| r.contains("kind=movie") && r.contains("audio_lang=cze")), "{zberu:?}");
    assert!(
        !st.log.iter().any(|r| r.contains("%2C") || r.contains(',')),
        "nikdy čiarka v parametri: {:?}",
        st.log
    );
}

/// **H177 D1, D2:** preťaženie (429) kombináciu nevyradí – `Err` s `opakovat_po`, po čakaní pokračuje; opakovaná
/// chyba 500 jednej kombinácie nezastaví ostatné a po 3 pokusoch ju vyradí; prvé strany sa dokončia.
#[test]
fn h177_zber_pretazenie_a_opakovana_chyba() {
    use lyra_s3::KrokZberu;
    let server = spusti();
    server.stav().pretazeny_429 = 2;
    let (mut k, _) = sparovany(&server);
    let h = HodnotyFiltra {
        zanre: ["Chybny", "Pretazeny", "Thriller"].iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    };
    let mut z = ZberKandidatov::novy(&h, 7).unwrap();
    let (mut pretazenie, mut chyb_500, mut vyradene) = (0, 0, Vec::new());
    for _ in 0..30 {
        match k.zber_krok(&mut z) {
            Ok(KrokZberu::Hotovo) => break,
            Ok(KrokZberu::Strana) => {}
            Ok(KrokZberu::Vyradena { stav }) => vyradene.push(stav),
            Err(e) if e.stav() == Some(429) => {
                assert_eq!(e.opakovat_po(), Some(Duration::from_secs(1)), "počkať podľa Retry-After");
                pretazenie += 1;
            }
            Err(e) if e.stav() == Some(500) => chyb_500 += 1,
            Err(e) => panic!("{e}"),
        }
    }
    assert!(z.hotovo() && z.prve_strany());
    assert_eq!((pretazenie, chyb_500, vyradene), (2, 2, vec![Some(500)]), "500: 2× skús znova, 3. vyradí");
    let mut ids: Vec<String> = z.kandidati().iter().map(|p| p.id.clone()).collect();
    ids.sort();
    assert_eq!(ids, ["h2", "p1", "t1"], "preťažená kombinácia nakoniec prišla, chybná nie");
    assert_eq!(z.vyradenych(), 1);
}

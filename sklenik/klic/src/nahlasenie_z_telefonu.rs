//! **H477 (A, 27. 12. 2026) – „Nahlásiť problém“ z mobilu v domácej sieti.** Obrazovka TV
//! (`orchidea_tv::nahlasit_problem`) ukáže kód QR s adresou krabičky a jednorazovým kódom; mobil v tej istej sieti
//! otvorí malú stránku krabičky (vlastné HTML a JS), vyberie kategóriu, napíše text a voliteľne pridá **fotku**
//! (len JPEG alebo PNG do 10 MB). Krabička fotku **zmenší sama** (`problem_hlasenie::spracuj_fotku`) a ukáže náhľad na
//! TV – odoslanie potvrdí človek na TV. Rovnaký princíp a tie isté overené časti ako prenos z telefónu (H429):
//!
//! - **len domáca sieť** – spojenie z verejnej adresy = 403 (`api_tokeny::klient_povoleny`, súkromné rozsahy IP), len
//!   na adresu, ktorú ukazuje TV; `Host` len adresa IP alebo `.local` (DNS rebinding); API len z vlastnej stránky
//!   (`Origin`, `Sec-Fetch-Site`); prísny rozbor hlavičky, lehota;
//! - **jednorazový kód** (6 číslic z `/dev/urandom`) pri každej žiadosti API, porovnanie v stálom čase, po
//!   [`at::NAJVIAC_ZLYCH_KODOV`] zlých koniec;
//! - **server beží len kým je obrazovka otvorená a najviac [`NAJDLHSIE`]** (aj kvôli teplu) – platnosť sa nepredlžuje;
//!   spojenia po jednom, nízka priorita;
//! - text a fotka idú len hostiteľovi (pamäť) – nikdy do denníka; do denníka len počty a veľkosti.
//!
//! **API:** `GET /` stránka · `GET /api/info` overenie kódu, kategórie · `POST /api/hlasenie` `{kategoria, text}` ·
//! `POST /api/fotka` telo = súbor JPEG/PNG (`Content-Length` ≤ 10 MB).

use crate::api_tokeny::{
    self as at, Kod, SLehotou, Ziadost, citaj_hlavicku, hostitel_povoleny, klient_povoleny, povod_povoleny,
};
use crate::problem_hlasenie::{Fotka, spracuj_fotku};
use orchidea_media::json::Json;
use orchidea_tv::texty::Jazyk;
use sklenik_korene::problem as pr;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Stránka beží najviac toľko od otvorenia (vlastník: „len na chvíľu“).
pub const NAJDLHSIE: Duration = Duration::from_secs(10 * 60);
/// Najdlhšie telo JSON (text ≤ 2000 znakov).
const NAJVIAC_JSON: usize = 32 << 10;
/// Najmenšia rýchlosť tela fotky, s ktorou sa ešte čaká (B/s).
const NAJMENSIA_RYCHLOST: u64 = 32 << 10;

/// Udalosť servera pre hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UdalostHlasenia {
    /// mobil overil kód
    Aktivita,
    /// mobil poslal kategóriu (slovo) a text
    Text {
        kategoria: Option<String>,
        text: String,
    },
    /// zmenšená fotka (JPEG a náhľad)
    Fotka(Box<Fotka>),
    /// fotka odmietnutá (slovo dôvodu – do denníka)
    FotkaZla(&'static str),
    ZlyKod(u32),
    Zablokovane,
    Vyprsal,
}

/// Nastavenie servera.
#[derive(Debug, Clone)]
pub struct NastavenieHlasenia {
    pub porty: Vec<u16>,
    pub jazyk: Jazyk,
    pub lehota: Duration,
    /// loopback len v skúškach
    pub loopback: bool,
    /// len spojenia na túto adresu (tú, ktorú ukazuje TV)
    pub adresa: Option<IpAddr>,
}

impl NastavenieHlasenia {
    pub fn prevadzka(jazyk: Jazyk, adresa: IpAddr) -> NastavenieHlasenia {
        NastavenieHlasenia {
            porty: at::PORTY_HTTP.to_vec(),
            jazyk,
            lehota: at::LEHOTA_SPOJENIA,
            loopback: false,
            adresa: Some(adresa),
        }
    }
}

/// Bežiaci server – pri zániku sa vypne.
#[derive(Debug)]
pub struct ServerHlasenia {
    port: u16,
    stop: Arc<AtomicBool>,
}

impl ServerHlasenia {
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Vypne server (zobudí čakanie na spojenie).
    pub fn zastav(&mut self) {
        if !self.stop.swap(true, Ordering::SeqCst) {
            let _ = TcpStream::connect_timeout(
                &SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)),
                Duration::from_secs(1),
            );
        }
    }
}

impl Drop for ServerHlasenia {
    fn drop(&mut self) {
        self.zastav();
    }
}

/// Odpoveď HTTP.
struct Odpoved {
    stav: u16,
    druh: &'static str,
    telo: Vec<u8>,
}

impl Odpoved {
    fn json(stav: u16, mut polia: Vec<(String, Json)>) -> Odpoved {
        polia.insert(0, ("api".into(), Json::from(at::VERZIA_API)));
        Odpoved {
            stav,
            druh: "application/json; charset=utf-8",
            telo: Json::Objekt(polia).zapis().into_bytes(),
        }
    }
    fn chyba(stav: u16, kod: &str) -> Odpoved {
        Odpoved::json(stav, vec![("chyba".into(), Json::from(kod))])
    }
    fn ok() -> Odpoved {
        Odpoved::json(200, vec![("stav".into(), Json::from("ok"))])
    }
}

fn posli_odpoved(s: &mut TcpStream, o: &Odpoved) {
    let h = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n\
         Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; \
         img-src blob:; connect-src 'self'; form-action 'none'; frame-ancestors 'none'\r\n\r\n",
        o.stav,
        match o.stav {
            415 => "Unsupported Media Type",
            s => at::dovod(s),
        },
        o.druh,
        o.telo.len()
    );
    let _ = s.write_all(h.as_bytes());
    let _ = s.write_all(&o.telo);
    let _ = s.flush();
}

/// Telo žiadosti najviac `najviac` bajtov (najprv bajty, ktoré prišli s hlavičkou).
fn citaj_telo(r: &mut SLehotou<'_>, z: &Ziadost, najviac: usize) -> Result<Vec<u8>, Odpoved> {
    let n = z.dlzka.ok_or_else(|| Odpoved::chyba(411, "dlzka"))?;
    if n > najviac as u64 {
        return Err(Odpoved::chyba(413, "velke"));
    }
    r.koniec =
        r.koniec.max(Instant::now() + at::LEHOTA_SPOJENIA + Duration::from_secs(n / NAJMENSIA_RYCHLOST));
    let mut b = z.zaciatok_tela[..z.zaciatok_tela.len().min(n as usize)].to_vec();
    (&mut *r)
        .take(n - b.len() as u64)
        .read_to_end(&mut b)
        .map_err(|e| Odpoved::chyba(at::stav_chyby_citania(&e), "ziadost"))?;
    if b.len() as u64 != n {
        return Err(Odpoved::chyba(400, "ziadost"));
    }
    Ok(b)
}

/// Stav obsluhy (vlákno servera).
struct Obsluha {
    kod: Kod,
    koniec: Instant,
    zlych: u32,
    ns: NastavenieHlasenia,
    posli: Box<dyn Fn(UdalostHlasenia) + Send>,
}

impl Obsluha {
    fn over_kod(&mut self, z: &Ziadost) -> Result<(), (Odpoved, bool)> {
        if Instant::now() >= self.koniec {
            (self.posli)(UdalostHlasenia::Vyprsal);
            return Err((Odpoved::chyba(410, "vyprsal"), true));
        }
        match z.kod.as_deref() {
            Some(k) if self.kod.sedi(k) => Ok(()),
            Some(k) if k.bytes().any(|b| b.is_ascii_digit()) => {
                self.zlych += 1;
                if self.zlych >= at::NAJVIAC_ZLYCH_KODOV {
                    (self.posli)(UdalostHlasenia::Zablokovane);
                    return Err((Odpoved::chyba(429, "privela_pokusov"), true));
                }
                (self.posli)(UdalostHlasenia::ZlyKod(at::NAJVIAC_ZLYCH_KODOV - self.zlych));
                Err((Odpoved::chyba(401, "kod"), false))
            }
            _ => Err((Odpoved::chyba(401, "kod"), false)),
        }
    }

    /// Obslúži jednu žiadosť; `true` = koniec servera.
    fn obsluz(&mut self, r: &mut SLehotou<'_>, lokalna: Option<IpAddr>) -> (Odpoved, bool) {
        let z = match citaj_hlavicku(&mut &mut *r) {
            Ok(z) => z,
            Err(stav) => return (Odpoved::chyba(stav, "ziadost"), false),
        };
        if !z.host.as_deref().is_some_and(|h| hostitel_povoleny(h, lokalna, self.ns.loopback)) {
            return (Odpoved::chyba(421, "hostitel"), false);
        }
        let cesta = z.cesta.split('?').next().unwrap_or("").to_string();
        if cesta.starts_with("/api/") && !povod_povoleny(&z) {
            return (Odpoved::chyba(403, "povod"), false);
        }
        match (z.metoda.as_str(), cesta.as_str()) {
            ("GET", "/" | "/index.html") => {
                return (
                    Odpoved {
                        stav: 200,
                        druh: "text/html; charset=utf-8",
                        telo: stranka(self.ns.jazyk).into_bytes(),
                    },
                    false,
                );
            }
            ("GET", "/api/info") | ("POST", "/api/hlasenie" | "/api/fotka") => {}
            (_, "/" | "/index.html" | "/api/info" | "/api/hlasenie" | "/api/fotka") => {
                return (Odpoved::chyba(405, "metoda"), false);
            }
            _ => return (Odpoved::chyba(404, "cesta"), false),
        }
        // kód pred telom: bez kódu sa telo (fotka) nečíta
        if let Err(x) = self.over_kod(&z) {
            return x;
        }
        let o = match cesta.as_str() {
            "/api/info" => {
                (self.posli)(UdalostHlasenia::Aktivita);
                let kat = pr::KATEGORIE.iter().map(|k| Json::from(*k)).collect();
                Odpoved::json(
                    200,
                    vec![
                        ("kategorie".into(), Json::Pole(kat)),
                        ("najviac_fotka".into(), Json::from(pr::NAJVIAC_FOTKA_Z_MOBILU_B as u64)),
                        ("najviac_znakov".into(), Json::from(pr::NAJVIAC_TEXT_ZNAKOV as u64)),
                    ],
                )
            }
            "/api/hlasenie" => match citaj_telo(r, &z, NAJVIAC_JSON)
                .and_then(|b| orchidea_media::json::rozober(&b).map_err(|_| Odpoved::chyba(400, "json")))
            {
                Ok(j) => {
                    let kategoria = j.kluc("kategoria").and_then(Json::text).filter(|k| pr::je_kategoria(k));
                    let text = pr::ocisti_text(&j.kluc("text").and_then(Json::text).unwrap_or_default());
                    (self.posli)(UdalostHlasenia::Text { kategoria, text });
                    Odpoved::ok()
                }
                Err(o) => o,
            },
            _ => match citaj_telo(r, &z, pr::NAJVIAC_FOTKA_Z_MOBILU_B) {
                Ok(b) => match spracuj_fotku(&b) {
                    Ok(f) => {
                        let kb = f.jpeg.len().div_ceil(1024);
                        (self.posli)(UdalostHlasenia::Fotka(Box::new(f)));
                        Odpoved::json(
                            200,
                            vec![("stav".into(), Json::from("ok")), ("kb".into(), Json::from(kb as u64))],
                        )
                    }
                    Err(d) => {
                        (self.posli)(UdalostHlasenia::FotkaZla(d));
                        Odpoved::chyba(415, d)
                    }
                },
                Err(o) => {
                    if o.stav == 413 {
                        (self.posli)(UdalostHlasenia::FotkaZla("priveľká"));
                    }
                    o
                }
            },
        };
        (o, false)
    }
}

/// **Spustí stránku pre mobil** (HTTP na prvom voľnom porte) – vlákno s nízkou prioritou; udalosti cez `posli`.
/// Skončí pri zablokovaní, vypršaní [`NAJDLHSIE`] alebo [`ServerHlasenia::zastav`] (obrazovka zatvorená).
pub fn spusti(
    ns: NastavenieHlasenia,
    kod: Kod,
    posli: Box<dyn Fn(UdalostHlasenia) + Send>,
) -> io::Result<ServerHlasenia> {
    let mut chyba = io::Error::new(io::ErrorKind::AddrInUse, "žiadny voľný port");
    let mut listener = None;
    for &p in &ns.porty {
        match TcpListener::bind((Ipv4Addr::UNSPECIFIED, p)) {
            Ok(l) => {
                listener = Some(l);
                break;
            }
            Err(e) => chyba = e,
        }
    }
    let listener = listener.ok_or(chyba)?;
    let port = listener.local_addr()?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let koniec = Instant::now() + kod.zostava(Instant::now()).min(NAJDLHSIE);
    let mut o = Obsluha { kod, koniec, zlych: 0, ns, posli };
    let stop2 = stop.clone();
    std::thread::Builder::new().name("hlasenie-siet".into()).spawn(move || {
        let _ = crate::sys::nizka_priorita();
        for spojenie in listener.incoming() {
            if stop2.load(Ordering::SeqCst) {
                break;
            }
            let Ok(mut s) = spojenie else {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            };
            let _ = s.set_write_timeout(Some(at::LEHOTA_SPOJENIA));
            if !s.peer_addr().is_ok_and(|a| klient_povoleny(a.ip(), o.ns.loopback)) {
                posli_odpoved(&mut s, &Odpoved::chyba(403, "len_domaca_siet"));
                continue;
            }
            let lokalna = s.local_addr().ok().map(|a| a.ip());
            if o.ns.adresa.is_some_and(|a| lokalna != Some(a)) {
                posli_odpoved(&mut s, &Odpoved::chyba(403, "rozhranie"));
                continue;
            }
            let (odpoved, koniec) =
                o.obsluz(&mut SLehotou { s: &s, koniec: Instant::now() + o.ns.lehota }, lokalna);
            posli_odpoved(&mut s, &odpoved);
            if koniec {
                break;
            }
        }
        stop2.store(true, Ordering::SeqCst);
    })?;
    Ok(ServerHlasenia { port, stop })
}

// ---------------------------------------------------------------------------------------------------------------
// stránka
// ---------------------------------------------------------------------------------------------------------------

/// Texty stránky: kľúč, čeština, slovenčina, angličtina.
const TEXTY: &[(&str, &str, &str, &str)] = &[
    ("nadpis", "Nahlásit problém – ORCHIDEA", "Nahlásiť problém – ORCHIDEA", "Report a problem – ORCHIDEA"),
    ("kod", "Kód z televizoru (6 číslic)", "Kód z televízora (6 číslic)", "Code from the TV (6 digits)"),
    ("kategoria", "Čeho se problém týká?", "Čoho sa problém týka?", "What is the problem about?"),
    ("k_zvuk", "Zvuk", "Zvuk", "Sound"),
    ("k_obraz", "Obraz", "Obraz", "Picture"),
    ("k_iptv", "IPTV", "IPTV", "IPTV"),
    ("k_kinovna", "Kinovna", "Kinovna", "Kinovna"),
    ("k_ovladanie", "Ovládání", "Ovládanie", "Controls"),
    ("k_ine", "Jiné", "Iné", "Other"),
    ("text", "Popis problému", "Popis problému", "Describe the problem"),
    (
        "fotka",
        "Fotka (nepovinná, JPEG nebo PNG do 10 MB)",
        "Fotka (nepovinná, JPEG alebo PNG do 10 MB)",
        "Photo (optional, JPEG or PNG up to 10 MB)",
    ),
    ("poslat", "Poslat do televizoru", "Poslať do televízora", "Send to the TV"),
    (
        "hotovo",
        "Hotovo – podívejte se na televizor a stiskněte Odeslat.",
        "Hotovo – pozrite sa na televízor a stlačte Odoslať.",
        "Done – look at the TV and press Send.",
    ),
    ("zly_kod", "Špatný kód.", "Zlý kód.", "Wrong code."),
    (
        "vyprsal",
        "Kód vypršel – otevřete hlášení na televizoru znovu.",
        "Kód vypršal – otvorte hlásenie na televízore znova.",
        "The code expired – open the report on the TV again.",
    ),
    (
        "zla_fotka",
        "Fotku nešlo přijmout (jen JPEG nebo PNG do 10 MB).",
        "Fotku sa nepodarilo prijať (len JPEG alebo PNG do 10 MB).",
        "The photo was not accepted (JPEG or PNG up to 10 MB only).",
    ),
    ("posiela", "Posílám…", "Posielam…", "Sending…"),
    (
        "chyba",
        "Spojení s krabičkou selhalo.",
        "Spojenie s krabičkou zlyhalo.",
        "Connection to the box failed.",
    ),
];

fn js_text(t: &str) -> String {
    Json::from(t).zapis().replace('<', "\\u003c")
}

/// Stránka: vlastné HTML a JS, texty v jazyku TV ako objekt JSON; údaje len cez `textContent`.
pub fn stranka(j: Jazyk) -> String {
    let vyber = |(_, cs, sk, en): &(&str, &'static str, &'static str, &'static str)| match j {
        Jazyk::Cs => *cs,
        Jazyk::Sk => *sk,
        Jazyk::En => *en,
    };
    let t: Vec<String> = TEXTY.iter().map(|x| format!("{}:{}", x.0, js_text(vyber(x)))).collect();
    STRANKA
        .replace("{{LANG}}", j.kod())
        .replace("{{NADPIS}}", vyber(&TEXTY[0]))
        .replace("{{T}}", &format!("{{{}}}", t.join(",")))
}

const STRANKA: &str = r#"<!doctype html>
<html lang="{{LANG}}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{{NADPIS}}</title>
<style>
body{font-family:system-ui,sans-serif;margin:0;padding:16px;background:#14121a;color:#eee;max-width:640px}
h1{font-size:1.3em}label{display:block;margin:14px 0 6px}input,textarea,button,select{font-size:1.05em;width:100%;box-sizing:border-box;padding:10px;border-radius:10px;border:1px solid #555;background:#221f2b;color:#eee}
textarea{min-height:9em}.kat{display:grid;grid-template-columns:1fr 1fr 1fr;gap:8px}.kat button{width:auto}
.kat button.on{background:#7a4fd0;border-color:#b79cff}button.hl{margin-top:18px;background:#7a4fd0}#stav{margin-top:14px;min-height:1.4em}
img{max-width:100%;margin-top:8px;border-radius:10px}
</style></head><body>
<h1 id="h"></h1>
<label for="kod" id="lkod"></label><input id="kod" inputmode="numeric" autocomplete="off" maxlength="7">
<label id="lkat"></label><div class="kat" id="kat"></div>
<label for="text" id="ltext"></label><textarea id="text" maxlength="2000"></textarea>
<label for="fotka" id="lfotka"></label><input id="fotka" type="file" accept="image/jpeg,image/png">
<img id="nahlad" alt="" hidden>
<button class="hl" id="poslat"></button>
<div id="stav"></div>
<script>
"use strict";
const T={{T}};
const $=id=>document.getElementById(id);
$("h").textContent=T.nadpis;$("lkod").textContent=T.kod;$("lkat").textContent=T.kategoria;
$("ltext").textContent=T.text;$("lfotka").textContent=T.fotka;$("poslat").textContent=T.poslat;
const m=/[#&]k=(\d{6})/.exec(location.hash);if(m){$("kod").value=m[1];history.replaceState(null,"",location.pathname);}
let kat="ine";
for(const k of ["zvuk","obraz","iptv","kinovna","ovladanie","ine"]){const b=document.createElement("button");
b.type="button";b.textContent=T["k_"+k];b.onclick=()=>{kat=k;for(const x of $("kat").children)x.classList.remove("on");b.classList.add("on");};
if(k===kat)b.classList.add("on");$("kat").appendChild(b);}
$("fotka").onchange=()=>{const f=$("fotka").files[0];if(f&&f.size<=10485760&&/^image\/(jpeg|png)$/.test(f.type)){$("nahlad").src=URL.createObjectURL(f);$("nahlad").hidden=false;}else{$("nahlad").hidden=true;if(f)$("stav").textContent=T.zla_fotka;}};
async function api(cesta,telo,druh){const r=await fetch(cesta,{method:telo===undefined?"GET":"POST",headers:Object.assign({"X-Orchidea-Kod":$("kod").value},druh?{"Content-Type":druh}:{}),body:telo});
let j={};try{j=await r.json();}catch(e){}return [r.status,j];}
$("poslat").onclick=async()=>{const s=$("stav");s.textContent=T.posiela;
try{let [st,j]=await api("/api/info");if(st===401){s.textContent=T.zly_kod;return;}if(st===410||st===429){s.textContent=T.vyprsal;return;}if(st!==200){s.textContent=T.chyba;return;}
const f=$("fotka").files[0];
if(f){if(f.size>10485760||!/^image\/(jpeg|png)$/.test(f.type)){s.textContent=T.zla_fotka;return;}
[st,j]=await api("/api/fotka",f,f.type);if(st!==200){s.textContent=st===410?T.vyprsal:T.zla_fotka;return;}}
[st,j]=await api("/api/hlasenie",JSON.stringify({kategoria:kat,text:$("text").value}),"application/json");
s.textContent=st===200?T.hotovo:(st===410?T.vyprsal:T.chyba);}catch(e){s.textContent=T.chyba;}};
</script></body></html>
"#;

#[cfg(test)]
mod skusky {
    use super::*;
    use std::sync::mpsc;

    fn server(kod: &str) -> (ServerHlasenia, mpsc::Receiver<UdalostHlasenia>) {
        let (tx, rx) = mpsc::channel();
        let ns = NastavenieHlasenia {
            porty: vec![0],
            jazyk: Jazyk::Sk,
            lehota: Duration::from_secs(5),
            loopback: true,
            adresa: None,
        };
        let tx = std::sync::Mutex::new(tx);
        let s = spusti(
            ns,
            Kod::pevny(kod, Duration::from_secs(600)),
            Box::new(move |u| {
                let _ = tx.lock().unwrap().send(u);
            }),
        )
        .unwrap();
        (s, rx)
    }

    fn ziadost(
        port: u16,
        metoda: &str,
        cesta: &str,
        kod: Option<&str>,
        druh: &str,
        telo: &[u8],
    ) -> (u16, String) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut h = format!(
            "{metoda} {cesta} HTTP/1.1\r\nHost: localhost:{port}\r\nContent-Length: {}\r\n",
            telo.len()
        );
        if let Some(k) = kod {
            h += &format!("X-Orchidea-Kod: {k}\r\n");
        }
        if !druh.is_empty() {
            h += &format!("Content-Type: {druh}\r\n");
        }
        h += "\r\n";
        s.write_all(h.as_bytes()).unwrap();
        s.write_all(telo).unwrap();
        let mut o = String::new();
        let _ = s.read_to_string(&mut o);
        let stav = o.get(9..12).and_then(|x| x.parse().ok()).unwrap_or(0);
        (stav, o)
    }

    #[test]
    fn h477_stranka_kod_text_a_fotka() {
        let (srv, rx) = server("123456");
        let p = srv.port();
        let (st, telo) = ziadost(p, "GET", "/", None, "", b"");
        assert_eq!(st, 200);
        assert!(telo.contains("Nahlásiť problém") && telo.contains("lang=\"sk\""));
        assert_eq!(ziadost(p, "GET", "/api/info", None, "", b"").0, 401);
        assert_eq!(ziadost(p, "GET", "/api/info", Some("000000"), "", b"").0, 401);
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), UdalostHlasenia::ZlyKod(4));
        assert_eq!(ziadost(p, "GET", "/api/info", Some("123 456"), "", b"").0, 200);
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), UdalostHlasenia::Aktivita);
        let j = br#"{"kategoria":"iptv","text":"Stanica sa\nseka"}"#;
        assert_eq!(ziadost(p, "POST", "/api/hlasenie", Some("123456"), "application/json", j).0, 200);
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            UdalostHlasenia::Text { kategoria: Some("iptv".into()), text: "Stanica sa\nseka".into() }
        );
        // fotka: zlý formát, potom malé PNG
        assert_eq!(ziadost(p, "POST", "/api/fotka", Some("123456"), "image/gif", b"GIF89a").0, 415);
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), UdalostHlasenia::FotkaZla("formát"));
        let o = orchidea_formaty::Obraz::novy(
            64,
            48,
            orchidea_formaty::Model::Rgb,
            false,
            orchidea_formaty::Vzorky::U8(vec![120; 64 * 48 * 3]),
        )
        .unwrap();
        let png = orchidea_formaty::png::zapis(&o, &Default::default()).unwrap();
        assert_eq!(ziadost(p, "POST", "/api/fotka", Some("123456"), "image/png", &png).0, 200);
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            UdalostHlasenia::Fotka(f) => assert_eq!((f.w, f.h), (64, 48)),
            x => panic!("{x:?}"),
        }
        assert_eq!(ziadost(p, "GET", "/nic", Some("123456"), "", b"").0, 404);
        drop(srv);
    }

    #[test]
    fn h477_len_domaca_siet_a_hostitel() {
        assert!(!klient_povoleny("8.8.8.8".parse().unwrap(), false));
        assert!(!klient_povoleny("100.64.0.1".parse().unwrap(), false));
        assert!(klient_povoleny("192.168.1.20".parse().unwrap(), false));
        assert!(!hostitel_povoleny("zla.stranka.com", None, false));
        let (srv, _rx) = server("111111");
        let mut s = TcpStream::connect(("127.0.0.1", srv.port())).unwrap();
        s.write_all(b"GET /api/info HTTP/1.1\r\nHost: zla.stranka.com\r\nX-Orchidea-Kod: 111111\r\n\r\n")
            .unwrap();
        let mut o = String::new();
        let _ = s.read_to_string(&mut o);
        assert!(o.starts_with("HTTP/1.1 421"), "{o}");
    }
}

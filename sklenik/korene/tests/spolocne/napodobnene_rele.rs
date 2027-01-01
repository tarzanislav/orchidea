//! **H501 – miestne napodobnené relé pre skúšky** (spoločné pre KLÍČ a zberač, `#[path]`). Počúva len na 127.0.0.1 a
//! správa sa podľa dohodnutého rozhrania: kľúče, stavy, stránky po 100 riadkov, opakovaná správa má pôvodné id. Stavy
//! sa dajú aj vynútiť. Bez kľúčov (`ntfy`) napodobní záložnú cestu. Na živú službu skúšky nikdy nič neposielajú.

use orchidea_kryptografia::{Odtlacok, sha2::Sha256};
use orchidea_pomocky::base64::dekoduj_url;
use std::collections::{BTreeMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard};

/// Čas prvej správy (2026-12-31 12:00 UTC).
pub const CAS: u64 = 1_798_718_400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volanie {
    pub metoda: String,
    pub cesta: String,
    pub autorizacia: Option<String>,
    pub telo: String,
}

#[derive(Debug, Default)]
pub struct Stav {
    /// `Bearer …` čítacieho a registračného kľúča; `None` = napodobnené ntfy.sh (bez kľúčov)
    pub kluce: Option<(String, String)>,
    /// odtlačok kľúča → (pseudonym, téma)
    pub krabicky: BTreeMap<String, (String, String)>,
    /// (téma, riadok) v poradí prijatia
    pub spravy: Vec<(String, String)>,
    /// stavy najbližších odpovedí (s poľami hlavičky) namiesto skutočných
    pub vynutene: VecDeque<(u16, Vec<(String, String)>)>,
    pub volania: Vec<Volanie>,
}

#[derive(Debug, Clone)]
pub struct Rele {
    pub adresa: SocketAddr,
    stav: Arc<Mutex<Stav>>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn pole_json<'a>(t: &'a str, k: &str) -> Option<&'a str> {
    t.split_once(&format!("\"{k}\":\""))?.1.split_once('"').map(|x| x.0)
}

impl Rele {
    pub fn spusti(kluce: Option<(String, String)>) -> Rele {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let r = Rele {
            adresa: l.local_addr().unwrap(),
            stav: Arc::new(Mutex::new(Stav { kluce, ..Stav::default() })),
        };
        let stav = r.stav.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let _ = obsluz(s, &stav);
            }
        });
        r
    }

    pub fn stav(&self) -> MutexGuard<'_, Stav> {
        self.stav.lock().unwrap()
    }

    pub fn vynut(&self, stav: u16, polia: &[(&str, &str)]) {
        let polia = polia.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        self.stav().vynutene.push_back((stav, polia));
    }

    /// Adresa v programe (`https://rele…/cesta`) → tento miestny server.
    pub fn miestna(&self, adresa: &str) -> String {
        let cesta = adresa.splitn(4, '/').nth(3).unwrap_or("");
        format!("http://{}/{cesta}", self.adresa)
    }
}

fn obsluz(s: TcpStream, stav: &Mutex<Stav>) -> std::io::Result<()> {
    let mut r = BufReader::new(s);
    let mut riadok = String::new();
    r.read_line(&mut riadok)?;
    let mut c = riadok.split_whitespace();
    let (metoda, cesta) = (c.next().unwrap_or("").to_string(), c.next().unwrap_or("").to_string());
    let (mut dlzka, mut autorizacia) = (0usize, None);
    loop {
        let mut h = String::new();
        if r.read_line(&mut h)? == 0 || h.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            match k.to_ascii_lowercase().as_str() {
                "content-length" => dlzka = v.trim().parse().unwrap_or(0),
                "authorization" => autorizacia = Some(v.trim().to_string()),
                _ => {}
            }
        }
    }
    let mut telo = vec![0; dlzka];
    r.read_exact(&mut telo)?;
    let v = Volanie { metoda, cesta, autorizacia, telo: String::from_utf8_lossy(&telo).into_owned() };
    let mut st = stav.lock().unwrap();
    st.volania.push(v.clone());
    let (kod, polia, telo) = match st.vynutene.pop_front() {
        Some((k, p)) => (k, p, String::new()),
        None => {
            let (k, t) = odpovedz(&mut st, &v);
            (k, Vec::new(), t)
        }
    };
    drop(st);
    let polia: String = polia.iter().map(|(a, b)| format!("{a}: {b}\r\n")).collect();
    let mut s = r.into_inner();
    s.write_all(
        format!(
            "HTTP/1.1 {kod} X\r\n{polia}Content-Length: {}\r\nConnection: close\r\n\r\n{telo}",
            telo.len()
        )
        .as_bytes(),
    )
}

fn riadok_json(i: usize, tema: &str, sprava: &str) -> String {
    let cas = CAS + i as u64;
    format!(
        "{{\"id\":\"m{:014}\",\"time\":{cas},\"event\":\"message\",\"topic\":\"{tema}\",\"message\":\"{sprava}\"}}\n",
        i + 1
    )
}

fn odpovedz(st: &mut Stav, v: &Volanie) -> (u16, String) {
    let nie = (404, "{\"chyba\":\"nenajdene\"}".to_string());
    let (cesta, otazka) = v.cesta.split_once('?').unwrap_or((&v.cesta, ""));
    let casti: Vec<&str> = cesta.trim_start_matches('/').split('/').collect();
    let kluc = v.autorizacia.as_deref();
    match (v.metoda.as_str(), casti.as_slice()) {
        ("POST", ["_krabicky"]) => {
            if st.kluce.is_none() || kluc != st.kluce.as_ref().map(|k| k.1.as_str()) {
                return nie;
            }
            let p = |k| pole_json(&v.telo, k).map(str::to_string);
            let (Some(pseudonym), Some(odtlacok), Some(tema)) = (p("pseudonym"), p("odtlacok"), p("tema"))
            else {
                return (400, String::new());
            };
            let nova = (pseudonym.clone(), tema);
            match st.krabicky.get(&odtlacok) {
                Some(s) if *s == nova => (200, "{\"vysledok\":\"bez_zmeny\"}".into()),
                Some(_) => (409, "{\"chyba\":\"kluc_ma_ina_krabicka\"}".into()),
                None if st.krabicky.values().any(|k| k.0 == pseudonym) => {
                    (409, "{\"chyba\":\"krabicka_ma_ine_udaje\"}".into())
                }
                None => {
                    st.krabicky.insert(odtlacok, nova);
                    (200, "{\"vysledok\":\"zapisana\"}".into())
                }
            }
        }
        ("POST", [tema]) => {
            if st.kluce.is_some() {
                let odtlacok = kluc
                    .and_then(|k| dekoduj_url(k.strip_prefix("Bearer ")?))
                    .map(|k| hex(&Sha256::z(&k)))
                    .unwrap_or_default();
                let Some((p, t)) = st.krabicky.get(&odtlacok) else { return nie };
                if t != tema {
                    return nie;
                }
                if v.telo.len() > 4096 {
                    return (413, String::new());
                }
                match sklenik_korene::hlasenia::oh2::tvar(&v.telo) {
                    None => return (400, String::new()),
                    Some((x, _)) if x != p => return (403, String::new()),
                    Some(_) => {}
                }
            }
            let nova = (tema.to_string(), v.telo.clone());
            let i = match st.spravy.iter().position(|s| st.kluce.is_some() && *s == nova) {
                Some(i) => i,
                None => {
                    st.spravy.push(nova);
                    st.spravy.len() - 1
                }
            };
            (200, riadok_json(i, tema, &v.telo))
        }
        ("GET", [tema, "json"]) => {
            if st.kluce.is_some() && kluc != st.kluce.as_ref().map(|k| k.0.as_str()) {
                return nie;
            }
            let od = otazka
                .split('&')
                .find_map(|p| p.strip_prefix("since=m"))
                .and_then(|n| n.parse::<usize>().ok())
                .filter(|n| *n <= st.spravy.len())
                .unwrap_or(0);
            let t: String = st
                .spravy
                .iter()
                .enumerate()
                .skip(od)
                .filter(|(_, s)| s.0 == *tema)
                .take(100)
                .map(|(i, s)| riadok_json(i, tema, &s.1))
                .collect();
            (200, t)
        }
        _ => nie,
    }
}

//! Klient HTTP/1.1 – sťahovanie zoznamov staníc IPTV, súborov a živých prúdov (rozhranie R7).
//!
//! Podľa **RFC 9112** (správa HTTP/1.1 – stavový riadok 4, polia 5, dĺžka tela 6.3, kúsky „chunked“ 7.1),
//! **RFC 9110** (sémantika – kódy 1xx 15.2, presmerovania 15.4) a **RFC 3986** (adresa URL – 3, spájanie
//! relatívnej adresy 5.2, bodkové úseky 5.2.4).
//!
//! Telo sa číta **prúdom** ([`Telo`] je `Read`) – živý prúd MPEG-TS nikdy nekončí a nesmie sa celý načítať do pamäte.
//! Klient žiada `Accept-Encoding: identity` (bez kompresie) a `Connection: close` (jedno spojenie = jedna
//! požiadavka – jednoduché a bez skrytých stavov). **H54:** trvalé spojenia (keep-alive, RFC 9112 9.3) má bazén
//! [`crate::bazen`] – požiadavka bez `Connection: close` ([`ziadost_trvala`]), verzia odpovede
//! ([`precitaj_hlavicku_s_verziou`]) a koniec tela ([`Telo::dokoncene`]) mu povedia, či sa spojenie smie vrátiť.
//!
//! Okrem GET vie aj HEAD, POST, PUT, PATCH a DELETE s telom ([`Metoda`], [`ziadost_s`], [`ziadaj_s`]) – pre
//! rozhrania JSON, napr. klient domáceho mediálneho servera S3 (`lyra-s3`) a klient služby sledovania pozretého
//! (`lyra-pozrete`); [`otvor`] oddelí nadviazanie spojenia od odoslania požiadavky.
//!
//! **HTTPS** (A12): `https://` ide cez vlastné TLS 1.3 ([`crate::tls`]) s overením servera ([`crate::x509`]) –
//! [`Nastavenie::overenie`] musí byť zadané, inak [`Chyba::Zabezpecene`]. Presmerovanie z `https://` na `http://`
//! sa neprijme – nikdy sa potichu nepošle nezabezpečená požiadavka namiesto zabezpečenej.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, UdpSocket};
use std::time::Duration;

use crate::dns;

/// Najdlhšia hlavička odpovede (všetky riadky spolu) a jeden riadok.
const NAJDLHSIA_HLAVICKA: usize = 64 * 1024;
/// **Kanál aktualizácií (H350, kontrola 25. 12. 2026):** presmerovanie GitHubu na súbor vydania (302) nesie riadok
/// `Content-Security-Policy` dlhý 4 204 B [F, `curl` 25. 12. 2026] – polovica doterajšieho limitu 8 kB. Prehliadače
/// berú riadky oveľa dlhšie, takže GitHub ho môže predĺžiť bez toho, aby si to všimol; krabička u používateľa by
/// potom nestiahla žiadnu aktualizáciu (a zberač žiadne vydanie). Pamäť stráži ďalej [`NAJDLHSIA_HLAVICKA`] (všetky
/// riadky spolu) – jeden riadok smie mať polovicu z nej.
const NAJDLHSI_RIADOK: usize = 32 * 1024;
const NAJVIAC_POLI: usize = 128;
/// Najviac presmerovaní (RFC 9110 15.4 – klient má zistiť slučku; 5 ako bežné prehliadače odporúčali v RFC 2068).
pub const NAJVIAC_PRESMEROVANI: usize = 5;
/// Ako sa klient predstaví serveru.
pub const MENO_KLIENTA: &str = "ORCHIDEA/0.1";

/// Chyba sťahovania.
#[derive(Debug)]
pub enum Chyba {
    ZlaAdresa(String),
    /// `https://` bez overenia servera, alebo presmerovanie z `https://` na `http://`
    Zabezpecene(String),
    /// šifrované spojenie (TLS 1.3) zlyhalo – aj neoverený server
    Tls(crate::tls::Chyba),
    Preklad(dns::ChybaPrekladu),
    Spojenie(io::Error),
    /// odpoveď porušuje RFC 9112 (stavový riadok, pole, dĺžka, kúsky)
    Poskodena(&'static str),
    /// kódovanie prenosu alebo obsahu, ktoré klient nežiadal (gzip, br …)
    Kodovanie(String),
    PrilisVelaPresmerovani,
}

impl std::fmt::Display for Chyba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Chyba::ZlaAdresa(a) => write!(f, "neplatná adresa „{a}“"),
            Chyba::Zabezpecene(a) => {
                write!(f, "zabezpečené spojenie (HTTPS) sa nesmie znížiť ani obísť: {a}")
            }
            Chyba::Tls(e) => write!(f, "{e}"),
            Chyba::Preklad(e) => write!(f, "{e}"),
            Chyba::Spojenie(e) => write!(f, "spojenie: {e}"),
            Chyba::Poskodena(c) => write!(f, "poškodená odpoveď HTTP ({c})"),
            Chyba::Kodovanie(k) => write!(f, "nepodporované kódovanie „{k}“"),
            Chyba::PrilisVelaPresmerovani => write!(f, "priveľa presmerovaní"),
        }
    }
}

impl std::error::Error for Chyba {}

impl From<io::Error> for Chyba {
    fn from(e: io::Error) -> Chyba {
        Chyba::Spojenie(e)
    }
}

/// **H126 (nález H125 bod 4):** osobitný druh chyby čítania tela – telo „do konca spojenia“ ([`Ramec::DoKonca`])
/// cez TLS skončilo bez upozornenia close_notify (RFC 8446 6.1), môže byť skrátené. Ide v `io::Error` druhu
/// `UnexpectedEof` ([`je_telo_bez_close_notify`]); text do denníka je bez adresy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeloBezCloseNotify;

impl std::fmt::Display for TeloBezCloseNotify {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "telo bez close_notify (TLS, telo do konca spojenia) – môže byť skrátené")
    }
}

impl std::error::Error for TeloBezCloseNotify {}

/// H126: je chyba čítania tela [`TeloBezCloseNotify`]?
pub fn je_telo_bez_close_notify(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|x| x.is::<TeloBezCloseNotify>())
}

/// **H126 (nález H125 bod 4):** čo s telom „do konca spojenia“, ktoré cez TLS skončilo bez close_notify (server,
/// ktorý ho neposiela – napr. niektoré zoznamy IPTV).
#[derive(Debug, Clone, Copy, Default)]
pub enum KoniecBezCloseNotify {
    /// chyba [`TeloBezCloseNotify`] – predvolené a povinné pre S3 a aktualizácie (skrátené telo sa nesmie prijať)
    #[default]
    Chyba,
    /// telo sa prijme ako celé a `upozornenie` sa zavolá raz (riadok do denníka, bez adresy) – len nekritické
    /// zoznamy (M3U, XMLTV, EPG), ktorých skrátenie poznať pri rozbore alebo neškodí
    Prijat(fn()),
}

/// Adresa `http://hostiteľ[:port]/cesta?otázka` (RFC 3986). Úlomok (`#…`) sa zahodí – na server nejde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Url {
    /// `https://` – šifrované spojenie (TLS 1.3, A12)
    pub zabezpecene: bool,
    /// meno alebo číselná adresa (IPv6 bez hranatých zátvoriek)
    pub hostitel: String,
    pub port: u16,
    /// cesta a otázka, vždy začína „/“
    pub cesta: String,
}

impl Url {
    /// Rozoberie absolútnu adresu `http://…`.
    pub fn rozober(t: &str) -> Result<Url, Chyba> {
        let t = t.trim();
        let zla = || Chyba::ZlaAdresa(t.to_string());
        let (schema, zvysok) = t.split_once("://").ok_or_else(zla)?;
        let zabezpecene = if schema.eq_ignore_ascii_case("https") {
            true
        } else if schema.eq_ignore_ascii_case("http") {
            false
        } else {
            return Err(zla());
        };
        let koniec = zvysok.find(['/', '?', '#']).unwrap_or(zvysok.len());
        let (autorita, cesta) = zvysok.split_at(koniec);
        if autorita.contains('@') || autorita.is_empty() {
            return Err(zla()); // meno a heslo v adrese sa neposielajú (RFC 3986 3.2.1 – zastarané)
        }
        let (hostitel, port) = if let Some(z) = autorita.strip_prefix('[') {
            let (h, za) = z.split_once(']').ok_or_else(zla)?;
            h.parse::<std::net::Ipv6Addr>().map_err(|_| zla())?;
            (h.to_string(), za.strip_prefix(':'))
        } else {
            match autorita.rsplit_once(':') {
                Some((h, p)) => (h.to_string(), Some(p)),
                None => (autorita.to_string(), None),
            }
        };
        let port = match port {
            None | Some("") => {
                if zabezpecene {
                    443
                } else {
                    80
                }
            }
            Some(p) => p.parse::<u16>().ok().filter(|&p| p > 0).ok_or_else(zla)?,
        };
        if hostitel.is_empty() || !hostitel.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_:".contains(&b))
        {
            return Err(zla());
        }
        Ok(Url {
            zabezpecene,
            hostitel: hostitel.to_ascii_lowercase(),
            port,
            cesta: normalizuj_cestu(cesta).ok_or_else(zla)?,
        })
    }

    /// Spojí adresu z poľa `Location` s touto (RFC 3986 5.2): absolútna, bez schémy (`//…`), od koreňa (`/…`)
    /// alebo relatívna k priečinku tejto cesty.
    pub fn spoj(&self, odkaz: &str) -> Result<Url, Chyba> {
        let o = odkaz.trim();
        // presmerovanie zo zabezpečeného na nezabezpečené sa neprijme (žiadne potichu odkryté spojenie)
        let bez_znizenia = |u: Url| {
            if self.zabezpecene && !u.zabezpecene { Err(Chyba::Zabezpecene(o.to_string())) } else { Ok(u) }
        };
        if o.contains("://") {
            return Url::rozober(o).and_then(bez_znizenia);
        }
        if let Some(z) = o.strip_prefix("//") {
            return Url::rozober(&format!("{}://{z}", if self.zabezpecene { "https" } else { "http" }));
        }
        let cesta = if o.starts_with('/') {
            o.to_string()
        } else if o.starts_with('?') {
            format!("{}{o}", self.cesta.split('?').next().unwrap_or("/"))
        } else {
            let zaklad = self.cesta.split('?').next().unwrap_or("/");
            format!("{}{o}", &zaklad[..zaklad.rfind('/').map_or(0, |i| i + 1)])
        };
        Ok(Url {
            zabezpecene: self.zabezpecene,
            hostitel: self.hostitel.clone(),
            port: self.port,
            cesta: normalizuj_cestu(&cesta).ok_or_else(|| Chyba::ZlaAdresa(o.to_string()))?,
        })
    }

    /// H115: ten istý pôvod (RFC 6454 4 – schéma, hostiteľ, port). Po presmerovaní na iný pôvod sa polia
    /// s prihlasovacími údajmi neposielajú ([`polia_po_presmerovani`]).
    pub fn rovnaky_povod(&self, iny: &Url) -> bool {
        self.zabezpecene == iny.zabezpecene && self.hostitel == iny.hostitel && self.port == iny.port
    }

    /// Hodnota poľa `Host` (port len ak nie je predvolený – 80, pri HTTPS 443; IPv6 v hranatých zátvorkách).
    pub fn host(&self) -> String {
        let h =
            if self.hostitel.contains(':') { format!("[{}]", self.hostitel) } else { self.hostitel.clone() };
        if self.port == if self.zabezpecene { 443 } else { 80 } { h } else { format!("{h}:{}", self.port) }
    }
}

impl std::fmt::Display for Url {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}://{}{}", if self.zabezpecene { "https" } else { "http" }, self.host(), self.cesta)
    }
}

/// Cesta bez úlomku, s odstránenými úsekmi „.“ a „..“ (RFC 3986 5.2.4), medzery ako %20; riadiace znaky nie.
fn normalizuj_cestu(c: &str) -> Option<String> {
    let c = c.split('#').next().unwrap_or("");
    if c.bytes().any(|b| b < 0x20 || b == 0x7F) {
        return None;
    }
    let c = c.replace(' ', "%20");
    // H408b: znaky mimo ASCII (napr. meno zvukového vydania v ceste zoznamu HLS – „Čeština/index.m3u8“) ako %XX
    // bajtov UTF-8 (RFC 3986 §2.1) – surové bajty ≥ 0x80 v riadku požiadavky servery odmietajú (400)
    let c = if c.is_ascii() {
        c
    } else {
        let mut k = String::with_capacity(c.len() + 16);
        for b in c.bytes() {
            if b.is_ascii() {
                k.push(b as char);
            } else {
                k.push_str(&format!("%{b:02X}"));
            }
        }
        k
    };
    let (cesta, otazka) = match c.split_once('?') {
        Some((p, q)) => (p.to_string(), Some(q.to_string())),
        None => (c, None),
    };
    let mut useky: Vec<&str> = Vec::new();
    let casti: Vec<&str> = cesta.split('/').collect();
    for (i, u) in casti.iter().enumerate() {
        let posledny = i + 1 == casti.len();
        match *u {
            "." => {
                if posledny {
                    useky.push("");
                }
            }
            ".." => {
                if useky.len() > 1 {
                    useky.pop();
                }
                if posledny {
                    useky.push("");
                }
            }
            _ => useky.push(u),
        }
    }
    let mut v = useky.join("/");
    if !v.starts_with('/') {
        v.insert(0, '/');
    }
    if let Some(q) = otazka {
        v.push('?');
        v.push_str(&q);
    }
    Some(v)
}

/// Metóda požiadavky (RFC 9110 9.3) – tie, ktoré klienti ORCHIDEE potrebujú (sťahovanie aj rozhrania JSON).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metoda {
    Get,
    /// ako GET, ale odpoveď nemá telo (RFC 9110 9.3.2) – dĺžka a typ bez sťahovania
    Head,
    Post,
    Put,
    /// čiastočná zmena zdroja (RFC 5789) – nie je idempotentná, klient ju po chybe siete sám neopakuje
    Patch,
    Delete,
}

impl Metoda {
    /// Meno metódy v požiadavke (veľkými písmenami – RFC 9110 9.1: meno rozlišuje veľkosť písmen).
    pub fn meno(self) -> &'static str {
        match self {
            Metoda::Get => "GET",
            Metoda::Head => "HEAD",
            Metoda::Post => "POST",
            Metoda::Put => "PUT",
            Metoda::Patch => "PATCH",
            Metoda::Delete => "DELETE",
        }
    }
}

/// Polia, ktoré klient nastavuje sám (ohraničenie správy a spojenie, RFC 9112 6–9) – z `navyse` sa nepošlú,
/// aby sa správa nedala rozdeliť inak (pašovanie požiadaviek).
const VLASTNE_POLIA: [&str; 4] = ["host", "connection", "content-length", "transfer-encoding"];

/// Požiadavka GET (RFC 9112 3): bez kompresie, spojenie sa po odpovedi zavrie. `navyse` = ďalšie polia
/// (napr. `Range` na pokračovanie sťahovania).
pub fn ziadost(url: &Url, navyse: &[(&str, &str)]) -> Vec<u8> {
    ziadost_s(Metoda::Get, url, navyse, None)
}

/// Požiadavka s metódou a telom (RFC 9112 3 a 6): telo má vždy `Content-Length` (6.2); POST, PUT a PATCH bez
/// tela pošlú `Content-Length: 0` (RFC 9110 8.6, RFC 5789). Pole `Accept` alebo `User-Agent` v `navyse` nahradí
/// predvolené; `Host`, `Connection`, `Content-Length` a `Transfer-Encoding` nastavuje len klient.
pub fn ziadost_s(metoda: Metoda, url: &Url, navyse: &[(&str, &str)], telo: Option<&[u8]>) -> Vec<u8> {
    ziadost_spojenia(metoda, url, navyse, telo, true)
}

/// H54: ako [`ziadost_s`], ale **bez** `Connection: close` – spojenie HTTP/1.1 ostáva trvalé (RFC 9112 9.3), kým ho
/// server nezavrie; pre bazén spojení ([`crate::bazen`]).
pub fn ziadost_trvala(metoda: Metoda, url: &Url, navyse: &[(&str, &str)], telo: Option<&[u8]>) -> Vec<u8> {
    ziadost_spojenia(metoda, url, navyse, telo, false)
}

fn ziadost_spojenia(
    metoda: Metoda,
    url: &Url,
    navyse: &[(&str, &str)],
    telo: Option<&[u8]>,
    zavriet: bool,
) -> Vec<u8> {
    let ma = |m: &str| navyse.iter().any(|(k, _)| k.eq_ignore_ascii_case(m));
    let mut t = format!("{} {} HTTP/1.1\r\nHost: {}\r\n", metoda.meno(), url.cesta, url.host());
    if !ma("user-agent") {
        t += &format!("User-Agent: {MENO_KLIENTA}\r\n");
    }
    if !ma("accept") {
        t += "Accept: */*\r\n";
    }
    t += "Accept-Encoding: identity\r\n";
    if zavriet {
        t += "Connection: close\r\n";
    }
    for (k, v) in navyse {
        let platne =
            !k.is_empty() && !k.bytes().any(|b| b < 0x21) && !v.bytes().any(|b| b == b'\r' || b == b'\n');
        if platne && !VLASTNE_POLIA.iter().any(|m| k.eq_ignore_ascii_case(m)) {
            t += &format!("{k}: {v}\r\n");
        }
    }
    match telo {
        Some(b) => t += &format!("Content-Length: {}\r\n", b.len()),
        None if matches!(metoda, Metoda::Post | Metoda::Put | Metoda::Patch) => t += "Content-Length: 0\r\n",
        None => {}
    }
    t += "\r\n";
    let mut v = t.into_bytes();
    v.extend_from_slice(telo.unwrap_or_default());
    v
}

/// Stavový riadok a polia odpovede.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hlavicka {
    pub stav: u16,
    pub dovod: String,
    /// polia v poradí; mená malými písmenami
    pub polia: Vec<(String, String)>,
}

impl Hlavicka {
    /// Prvé pole s menom (bez ohľadu na veľkosť písmen).
    pub fn pole(&self, meno: &str) -> Option<&str> {
        let m = meno.to_ascii_lowercase();
        self.polia.iter().find(|(k, _)| *k == m).map(|(_, v)| v.as_str())
    }

    /// Všetky hodnoty poľa spojené čiarkou (RFC 9110 5.3).
    pub fn pole_vsetky(&self, meno: &str) -> Option<String> {
        let m = meno.to_ascii_lowercase();
        let v: Vec<&str> = self.polia.iter().filter(|(k, _)| *k == m).map(|(_, v)| v.as_str()).collect();
        (!v.is_empty()).then(|| v.join(", "))
    }
}

fn citaj_riadok<R: BufRead>(r: &mut R, spolu: &mut usize) -> Result<String, Chyba> {
    let mut v = Vec::new();
    loop {
        let b = r.fill_buf()?;
        if b.is_empty() {
            return Err(Chyba::Poskodena(crate::odolnost::KONIEC_V_HLAVICKE));
        }
        let (kus, nasiel) = match b.iter().position(|&x| x == b'\n') {
            Some(i) => (i + 1, true),
            None => (b.len(), false),
        };
        v.extend_from_slice(&b[..kus]);
        r.consume(kus);
        *spolu += kus;
        if v.len() > NAJDLHSI_RIADOK || *spolu > NAJDLHSIA_HLAVICKA {
            return Err(Chyba::Poskodena("príliš dlhá hlavička"));
        }
        if nasiel {
            break;
        }
    }
    v.pop();
    if v.last() == Some(&b'\r') {
        v.pop(); // RFC 9112 2.2: riadok končí CRLF, samotné LF klient smie prijať
    }
    // RFC 9110 5.5: obs-text (bajty 0x80–0xFF mimo UTF-8) – historicky ISO-8859-1; staré servery rádií tak
    // posielajú icy-name. Neplatné UTF-8 sa číta ako ISO-8859-1, riadiace znaky okrem tabulátora nie.
    let text = String::from_utf8(v).unwrap_or_else(|e| e.into_bytes().iter().map(|&b| b as char).collect());
    if text.chars().any(|c| c.is_control() && c != '\t') {
        return Err(Chyba::Poskodena("hlavička nie je text"));
    }
    Ok(text)
}

/// Verzia protokolu v stavovom riadku odpovede (RFC 9112 2.3) – rozhoduje, či spojenie ostane trvalé (9.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verzia {
    /// HTTP/1.0 – trvalé len s `Connection: keep-alive`
    Http10,
    /// HTTP/1.1 (aj vyššia menšia verzia 1.x) – predvolene trvalé
    Http11,
    /// „ICY“ starých serverov rádií – telo do konca spojenia, nikdy trvalé
    Icy,
}

/// Prečíta stavový riadok a polia; medziodpovede 1xx (okrem 101) preskočí (RFC 9110 15.2).
pub fn precitaj_hlavicku<R: BufRead>(r: &mut R) -> Result<Hlavicka, Chyba> {
    precitaj_hlavicku_s_verziou(r).map(|(h, _)| h)
}

/// H54: ako [`precitaj_hlavicku`], navyše verzia protokolu konečnej odpovede (pre trvalé spojenia).
pub fn precitaj_hlavicku_s_verziou<R: BufRead>(r: &mut R) -> Result<(Hlavicka, Verzia), Chyba> {
    let mut spolu = 0;
    loop {
        let riadok = citaj_riadok(r, &mut spolu)?;
        let (verzia, zvysok) = riadok.split_once(' ').ok_or(Chyba::Poskodena("stavový riadok"))?;
        // „ICY 200 OK“ – staré servery rádií (SHOUTcast v1, de facto bez RFC): ďalej ako HTTP/1.0 (telo do konca)
        if verzia != "ICY" && (!verzia.starts_with("HTTP/1.") || verzia.len() != 8) {
            return Err(Chyba::Poskodena("nie je HTTP/1.x"));
        }
        let verzia = match verzia {
            "ICY" => Verzia::Icy,
            "HTTP/1.0" => Verzia::Http10,
            _ => Verzia::Http11,
        };
        let (kod, dovod) = zvysok.split_once(' ').unwrap_or((zvysok, ""));
        // presne 3 číslice ASCII (RFC 9112 4) – `parse` by prijal aj „+20“
        if kod.len() != 3 || !kod.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Chyba::Poskodena("stavový kód"));
        }
        let stav: u16 = kod.parse().map_err(|_| Chyba::Poskodena("stavový kód"))?;
        let mut polia = Vec::new();
        loop {
            let p = citaj_riadok(r, &mut spolu)?;
            if p.is_empty() {
                break;
            }
            if p.starts_with([' ', '\t']) {
                return Err(Chyba::Poskodena("zložené pole (obs-fold)")); // RFC 9112 5.2
            }
            let (k, v) = p.split_once(':').ok_or(Chyba::Poskodena("pole bez dvojbodky"))?;
            if k.is_empty()
                || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
            {
                return Err(Chyba::Poskodena("meno poľa"));
            }
            polia.push((k.to_ascii_lowercase(), v.trim_matches([' ', '\t']).to_string()));
            if polia.len() > NAJVIAC_POLI {
                return Err(Chyba::Poskodena("priveľa polí"));
            }
        }
        if (100..200).contains(&stav) && stav != 101 {
            continue;
        }
        return Ok((Hlavicka { stav, dovod: dovod.to_string(), polia }, verzia));
    }
}

/// Ako je ohraničené telo (RFC 9112 6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ramec {
    /// bez tela (HEAD, 1xx, 204, 304)
    Ziadne,
    /// presne toľko bajtov (Content-Length)
    Dlzka(u64),
    /// kúsky (Transfer-Encoding: chunked)
    Kusy,
    /// do konca spojenia
    DoKonca,
}

/// Ohraničenie tela odpovede na GET.
pub fn ramec(h: &Hlavicka) -> Result<Ramec, Chyba> {
    if (100..200).contains(&h.stav) || h.stav == 204 || h.stav == 304 {
        return Ok(Ramec::Ziadne);
    }
    if let Some(k) = h.pole_vsetky("content-encoding")
        && !k.split(',').all(|x| x.trim().eq_ignore_ascii_case("identity"))
    {
        return Err(Chyba::Kodovanie(k));
    }
    if let Some(te) = h.pole_vsetky("transfer-encoding") {
        let kodovania: Vec<String> = te.split(',').map(|x| x.trim().to_ascii_lowercase()).collect();
        return match kodovania.as_slice() {
            [.., p] if p == "chunked" && kodovania[..kodovania.len() - 1].iter().all(|k| k == "identity") => {
                Ok(Ramec::Kusy)
            }
            _ if kodovania.iter().all(|k| k == "identity") => Ok(Ramec::DoKonca),
            _ => Err(Chyba::Kodovanie(te)),
        };
    }
    if let Some(d) = h.pole_vsetky("content-length") {
        // RFC 9112 6.3 bod 5: viac rôznych hodnôt = chyba; rovnaké sa smú opakovať
        let mut hodnoty = d.split(',').map(|x| x.trim());
        let prva = hodnoty.next().unwrap_or("");
        if !prva.bytes().all(|b| b.is_ascii_digit()) || prva.is_empty() || hodnoty.any(|x| x != prva) {
            return Err(Chyba::Poskodena("Content-Length"));
        }
        return prva.parse().map(Ramec::Dlzka).map_err(|_| Chyba::Poskodena("Content-Length"));
    }
    Ok(Ramec::DoKonca)
}

/// Ohraničenie tela odpovede na požiadavku s metódou `metoda`: odpoveď na HEAD nemá telo nikdy, aj keď uvádza
/// `Content-Length` (RFC 9110 9.3.2, RFC 9112 6.3 bod 1); ostatné ako [`ramec`].
pub fn ramec_pre(h: &Hlavicka, metoda: Metoda) -> Result<Ramec, Chyba> {
    if metoda == Metoda::Head { Ok(Ramec::Ziadne) } else { ramec(h) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StavKusov {
    Velkost,
    Data(u64),
    KoniecKusa,
    Hotovo,
}

/// Telo odpovede čítané prúdom podľa [`Ramec`]. Predčasný koniec spojenia je chyba `UnexpectedEof`.
#[derive(Debug)]
pub struct Telo<R> {
    r: R,
    ramec: Ramec,
    zostava: u64,
    kusy: StavKusov,
    /// H115: kontrola konca tela „do konca spojenia“ ([`Telo::s_kontrolou_konca`])
    neriadny_koniec: Option<fn(&R) -> bool>,
    /// H126: čo pri neriadnom konci ([`Telo::koniec_bez_close_notify`]) a či upozornenie už išlo
    bez_close_notify: KoniecBezCloseNotify,
    upozornene: bool,
}

impl<R: BufRead> Telo<R> {
    pub fn nove(r: R, ramec: Ramec) -> Telo<R> {
        let zostava = if let Ramec::Dlzka(n) = ramec { n } else { 0 };
        Telo {
            r,
            ramec,
            zostava,
            kusy: StavKusov::Velkost,
            neriadny_koniec: None,
            bez_close_notify: KoniecBezCloseNotify::Chyba,
            upozornene: false,
        }
    }

    /// H115 (nález H113): telo „do konca spojenia“ ([`Ramec::DoKonca`]) je celé, len keď spojenie skončilo
    /// riadne – `neriadny(čítačka)` po konci povie, či nie (TLS bez close_notify – [`skratene_spojenie`]); vtedy je
    /// koniec chyba `UnexpectedEof` (RFC 9112 9.8: odpoveď bez Content-Length a bez kúskov je úplná, len ak prišlo
    /// platné close_notify). Telo s dĺžkou a po kúskoch sa nemení – ich koniec je v samom tele.
    pub fn s_kontrolou_konca(mut self, neriadny: fn(&R) -> bool) -> Telo<R> {
        self.neriadny_koniec = Some(neriadny);
        self
    }

    /// **H126:** čo s telom do konca spojenia, ktoré skončilo neriadne – predvolená chyba [`TeloBezCloseNotify`];
    /// [`KoniecBezCloseNotify::Prijat`] len pre nekritické zoznamy (IPTV M3U, XMLTV, EPG).
    pub fn koniec_bez_close_notify(&mut self, k: KoniecBezCloseNotify) {
        self.bez_close_notify = k;
    }

    pub fn ramec(&self) -> Ramec {
        self.ramec
    }

    /// H54: telo je ohraničené (bez tela, dĺžka, kúsky) a prečítané **celé** – ďalšia odpoveď na tom istom
    /// spojení začne presne za ním (RFC 9112 9.3). Telo „do konca spojenia“ nikdy.
    pub fn dokoncene(&self) -> bool {
        match self.ramec {
            Ramec::Ziadne => true,
            Ramec::Dlzka(_) => self.zostava == 0,
            Ramec::Kusy => self.kusy == StavKusov::Hotovo,
            Ramec::DoKonca => false,
        }
    }

    /// Čítačka pod telom (H54: bazén skontroluje, či v nej nič nezostalo).
    pub fn vnutro(&self) -> &R {
        &self.r
    }

    /// Čítačka pod telom – spojenie na ďalšiu požiadavku (H54).
    pub fn do_vnutra(self) -> R {
        self.r
    }

    /// Prečíta celé telo, najviac `najviac` bajtov (zoznam staníc, malý súbor) – viac je chyba.
    pub fn cele(&mut self, najviac: usize) -> io::Result<Vec<u8>> {
        let mut v = Vec::new();
        (&mut *self).take(najviac as u64 + 1).read_to_end(&mut v)?;
        if v.len() > najviac {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "telo je väčšie, ako je dovolené"));
        }
        Ok(v)
    }

    fn riadok_kusov(&mut self) -> io::Result<String> {
        let mut spolu = 0;
        citaj_riadok(&mut self.r, &mut spolu).map_err(|e| match e {
            Chyba::Spojenie(e) => e,
            _ => io::Error::new(io::ErrorKind::UnexpectedEof, "poškodený kúsok tela"),
        })
    }
}

fn zle(c: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, c)
}

impl<R: BufRead> Read for Telo<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        match self.ramec {
            Ramec::Ziadne => Ok(0),
            Ramec::DoKonca => {
                let n = self.r.read(buf)?;
                if n == 0 && self.neriadny_koniec.is_some_and(|f| f(&self.r)) {
                    match self.bez_close_notify {
                        KoniecBezCloseNotify::Chyba => {
                            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, TeloBezCloseNotify));
                        }
                        KoniecBezCloseNotify::Prijat(upozornenie) => {
                            if !std::mem::replace(&mut self.upozornene, true) {
                                upozornenie();
                            }
                        }
                    }
                }
                Ok(n)
            }
            Ramec::Dlzka(_) => {
                if self.zostava == 0 {
                    return Ok(0);
                }
                let n = buf.len().min(self.zostava.min(usize::MAX as u64) as usize);
                let n = self.r.read(&mut buf[..n])?;
                if n == 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "telo kratšie ako Content-Length",
                    ));
                }
                self.zostava -= n as u64;
                Ok(n)
            }
            Ramec::Kusy => loop {
                match self.kusy {
                    StavKusov::Hotovo => return Ok(0),
                    StavKusov::Velkost => {
                        let r = self.riadok_kusov()?;
                        let hex = r.split(';').next().unwrap_or("").trim_matches([' ', '\t']);
                        if hex.is_empty() || hex.len() > 16 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                            return Err(zle("veľkosť kúska"));
                        }
                        let n = u64::from_str_radix(hex, 16).map_err(|_| zle("veľkosť kúska"))?;
                        if n == 0 {
                            // záverečné polia (trailer) až po prázdny riadok – zahodia sa
                            while !self.riadok_kusov()?.is_empty() {}
                            self.kusy = StavKusov::Hotovo;
                            return Ok(0);
                        }
                        self.kusy = StavKusov::Data(n);
                    }
                    StavKusov::Data(zvysok) => {
                        let n = buf.len().min(zvysok.min(usize::MAX as u64) as usize);
                        let n = self.r.read(&mut buf[..n])?;
                        if n == 0 {
                            return Err(io::Error::new(
                                io::ErrorKind::UnexpectedEof,
                                "kúsok tela nedokončený",
                            ));
                        }
                        self.kusy = if zvysok == n as u64 {
                            StavKusov::KoniecKusa
                        } else {
                            StavKusov::Data(zvysok - n as u64)
                        };
                        return Ok(n);
                    }
                    StavKusov::KoniecKusa => {
                        if !self.riadok_kusov()?.is_empty() {
                            return Err(zle("kúsok bez CRLF na konci"));
                        }
                        self.kusy = StavKusov::Velkost;
                    }
                }
            },
        }
    }
}

/// Odpoveď: hlavička a telo čítané prúdom.
#[derive(Debug)]
pub struct Odpoved<R> {
    pub hlavicka: Hlavicka,
    pub telo: Telo<R>,
    /// adresa, z ktorej odpoveď naozaj prišla (po presmerovaniach)
    pub url: Url,
}

/// Pošle požiadavku GET cez hotové spojenie a prečíta hlavičku odpovede.
pub fn ziadaj<S: Read + Write>(
    spojenie: S,
    url: &Url,
    navyse: &[(&str, &str)],
) -> Result<Odpoved<BufReader<S>>, Chyba> {
    ziadaj_s(spojenie, Metoda::Get, url, navyse, None)
}

/// Pošle požiadavku s metódou a telom ([`ziadost_s`]) cez hotové spojenie a prečíta hlavičku odpovede.
pub fn ziadaj_s<S: Read + Write>(
    mut spojenie: S,
    metoda: Metoda,
    url: &Url,
    navyse: &[(&str, &str)],
    telo: Option<&[u8]>,
) -> Result<Odpoved<BufReader<S>>, Chyba> {
    spojenie.write_all(&ziadost_s(metoda, url, navyse, telo))?;
    spojenie.flush()?;
    let mut r = BufReader::with_capacity(16 * 1024, spojenie);
    let hlavicka = precitaj_hlavicku(&mut r)?;
    let ramec = ramec_pre(&hlavicka, metoda)?;
    Ok(Odpoved { hlavicka, telo: Telo::nove(r, ramec), url: url.clone() })
}

/// Nastavenie sťahovania cez sieť.
#[derive(Clone, Copy)]
pub struct Nastavenie<'a> {
    /// najdlhšie čakanie na spojenie (TCP, výmena TLS)
    pub cakanie: Duration,
    /// najdlhšia nečinnosť pri čítaní a zápise (žiadny bajt) – celkový limit pre živý prúd nie je (žiadosť D)
    pub necinnost: Duration,
    pub presmerovani: usize,
    /// overenie servera pre `https://` (napr. [`crate::x509::Overenie::mozilla`] s aktuálnym časom)
    pub overenie: Option<&'a dyn crate::tls::Overovac>,
}

impl Default for Nastavenie<'_> {
    fn default() -> Self {
        Nastavenie {
            cakanie: Duration::from_secs(10),
            necinnost: Duration::from_secs(15),
            presmerovani: NAJVIAC_PRESMEROVANI,
            overenie: None,
        }
    }
}

impl std::fmt::Debug for Nastavenie<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Nastavenie(spojenie {:?}, nečinnosť {:?}, {} presm., overenie {})",
            self.cakanie,
            self.necinnost,
            self.presmerovani,
            self.overenie.is_some()
        )
    }
}

/// Spojenie so serverom: TCP, alebo TLS 1.3 nad TCP.
#[derive(Debug)]
pub enum Prud {
    Tcp(TcpStream),
    Tls(Box<crate::tls::Tls<TcpStream>>),
}

impl Prud {
    /// Spojenie TCP (pod TLS) – limity čakania, H54 skúška živosti nečinného spojenia.
    pub fn tcp(&self) -> &TcpStream {
        match self {
            Prud::Tcp(t) => t,
            Prud::Tls(t) => t.prud(),
        }
    }

    /// H115: spojenie TLS skončilo bez close_notify ([`crate::tls::Tls::bez_close_notify`]); pri TCP bez TLS sa
    /// skrátenie rozoznať nedá – vždy `false`.
    pub fn bez_close_notify(&self) -> bool {
        match self {
            Prud::Tcp(_) => false,
            Prud::Tls(t) => t.bez_close_notify(),
        }
    }
}

/// H115: kontrola konca tela cez spojenie so serverom ([`Telo::s_kontrolou_konca`]) – TLS bez close_notify.
pub fn skratene_spojenie(r: &BufReader<Prud>) -> bool {
    r.get_ref().bez_close_notify()
}

impl Read for Prud {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        match self {
            Prud::Tcp(s) => s.read(b),
            Prud::Tls(s) => s.read(b),
        }
    }
}

impl Write for Prud {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        match self {
            Prud::Tcp(s) => s.write(b),
            Prud::Tls(s) => s.write(b),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Prud::Tcp(s) => s.flush(),
            Prud::Tls(s) => s.flush(),
        }
    }
}

/// Náhoda z jadra pre kľúče TLS (Linux, macOS, BSD) – celá vopred; bez nej sa spojenie nenadviaže (nikdy nie
/// predvídateľný kľúč).
#[cfg(not(windows))]
pub fn nahoda_jadra(n: usize) -> io::Result<Vec<u8>> {
    use std::io::Read as _;
    let mut b = vec![0u8; n];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b)
}

/// Náhoda zo systému Windows (`BCryptGenRandom` so systémovým generátorom – CNG, FIPS 140) pre kľúče TLS.
#[cfg(windows)]
pub fn nahoda_jadra(n: usize) -> io::Result<Vec<u8>> {
    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(algoritmus: *mut core::ffi::c_void, b: *mut u8, n: u32, priznaky: u32) -> i32;
    }
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 2;
    let mut b = vec![0u8; n];
    // SAFETY: vyrovnávacia pamäť má dĺžku n; bez algoritmu sa použije systémový generátor (príznak 2).
    let r = unsafe {
        BCryptGenRandom(core::ptr::null_mut(), b.as_mut_ptr(), n as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG)
    };
    if r != 0 {
        return Err(io::Error::other(format!("BCryptGenRandom 0x{r:08x}")));
    }
    Ok(b)
}

/// Preklad mena prekladačom systému (knižnica C: `/etc/resolv.conf`, vo Windows služba DNS) – pre programy mimo
/// správcu systému (zberač meraní na PC a na serveri). Meno `.local`, ktoré systém nepreloží (knižnica C v
/// ORCHIDEA OS mDNS nepozná), sa skúsi ešte jednorazovou otázkou mDNS ([`preloz_mdns`]).
///
/// H52: cez **spoločnú pamäť procesu** ([`crate::odolnost`]) – platný preklad bez otázky, po dočasnej chybe
/// (`EAI_AGAIN`, čas vypršal) posledná známa adresa, bez nej ešte 2 pokusy (0,3 s a 1 s); meno, ktoré
/// neexistuje, hneď chyba.
///
/// H55: v procesoch správcu systému (KLÍČ zapne [`crate::preklad::zapni`]) prekladá najprv **vlastný prekladač**
/// (záznam A, skutočný TTL, opakovanie po 1 s a 2 s) a knižnica C až pri jeho neúspechu; preklady sa delia
/// s ostatnými procesmi KLÍČA cez spoločnú pamäť v tmpfs. Chyba je vždy chyba knižnice C (ako doteraz).
pub fn preloz_systemom(meno: &str) -> io::Result<Vec<IpAddr>> {
    // WebAssembly bez systému (wasm32-unknown-unknown) nemá hodiny ani prekladač – len jeden pokus (chyba)
    if cfg!(all(target_family = "wasm", target_os = "unknown")) {
        return preloz_systemom_raz(meno);
    }
    crate::odolnost::preloz_odolne_ttl(meno, &mut crate::preklad::preloz_raz, &|e: &io::Error| {
        !crate::odolnost::trvala_chyba_systemu(e)
    })
}

/// Jeden pokus prekladu systémom (a mDNS pre `.local`) – bez pamäte (H55: aj záloha vlastného prekladača).
pub(crate) fn preloz_systemom_raz(meno: &str) -> io::Result<Vec<IpAddr>> {
    use std::net::ToSocketAddrs as _;
    match (meno, 0).to_socket_addrs() {
        Ok(a) => Ok(a.map(|a| a.ip()).collect()),
        Err(_) if dns::je_mdns(meno) => preloz_mdns(meno, MDNS_CAKANIE),
        Err(e) => Err(e),
    }
}

/// Najdlhšie čakanie na odpoveď mDNS (dve otázky – RFC 6762 5.1 pripúšťa opakovanie).
pub const MDNS_CAKANIE: Duration = Duration::from_millis(1500);

/// Meno `.local` jednorazovou otázkou mDNS (RFC 6762 5.1, 6.7): otázka A zo zásuvky s portom od jadra na
/// 224.0.0.251:5353 (TTL IP 255 – 11), po polovici času ešte raz; berie sa prvá platná odpoveď s tým istým
/// číslom otázky. Nikto neodpovie → chyba `NotFound` s textom bez mena (môže ísť do záznamu).
pub fn preloz_mdns(meno: &str, cakanie: Duration) -> io::Result<Vec<IpAddr>> {
    let neprelozene = || {
        io::Error::new(
            io::ErrorKind::NotFound,
            "meno .local nepreložené (mDNS bez odpovede) – zadaj adresu IP",
        )
    };
    let id = nahoda_jadra(2).map(|b| u16::from_be_bytes([b[0], b[1]])).unwrap_or(0x5a5a);
    let q =
        dns::otazka_mdns(id, meno).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
    let s = UdpSocket::bind("0.0.0.0:0")?;
    s.set_multicast_ttl_v4(255)?;
    let od = std::time::Instant::now();
    let mut poslane = 0;
    let mut b = vec![0u8; 1500];
    while od.elapsed() < cakanie {
        if poslane == 0 || (poslane == 1 && od.elapsed() >= cakanie / 2) {
            s.send_to(&q, dns::MDNS)?;
            poslane += 1;
        }
        let zostava = if poslane == 1 { cakanie / 2 } else { cakanie }.saturating_sub(od.elapsed());
        s.set_read_timeout(Some(zostava.max(Duration::from_millis(10))))?;
        match s.recv_from(&mut b) {
            Ok((n, _)) => {
                if let Ok(a) = dns::precitaj_mdns(&b[..n], id, meno) {
                    return Ok(a);
                }
            }
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return Err(neprelozene()),
        }
    }
    Err(neprelozene())
}

/// Otázka DNS cez UDP so zásuvkou spojenou len so serverom (odpoveď od iného sa neprijme).
pub fn otazka_udp(kam: SocketAddr, data: &[u8]) -> io::Result<Vec<u8>> {
    let s = UdpSocket::bind(if kam.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" })?;
    s.set_read_timeout(Some(Duration::from_secs(2)))?;
    s.connect(kam)?;
    s.send(data)?;
    let mut b = vec![0u8; 2048];
    let n = s.recv(&mut b)?;
    b.truncate(n);
    Ok(b)
}

/// H115: pole hlavičky s prihlasovacími údajmi (`Authorization`, `Proxy-Authorization`, `Cookie`).
pub fn je_pole_prihlasenia(meno: &str) -> bool {
    ["authorization", "proxy-authorization", "cookie"].iter().any(|p| meno.trim().eq_ignore_ascii_case(p))
}

/// H115 (nález H113): polia hlavičky pre požiadavku po presmerovaní z `z` na `na` – pri inom pôvode
/// ([`Url::rovnaky_povod`]) sa z `polia` odstránia prihlasovacie údaje ([`je_pole_prihlasenia`]; RFC 9110 15.4:
/// pri presmerovaní zvážiť odstránenie polí, ktoré pridal volajúci, ako Authorization a Cookie). Odstránené
/// ostanú odstránené aj pri návrate na pôvodný server (ako prehliadače). Volať v každej slučke presmerovaní.
pub fn polia_po_presmerovani<K: AsRef<str>, H>(polia: &mut Vec<(K, H)>, z: &Url, na: &Url) {
    if !z.rovnaky_povod(na) {
        polia.retain(|(k, _)| !je_pole_prihlasenia(k.as_ref()));
    }
}

/// Stiahne adresu: preklad mena (servery z `prekladac`), spojenie TCP, požiadavka GET, presmerovania 301, 302,
/// 303, 307, 308 v rámci HTTP. Vráti odpoveď s telom na čítanie prúdom (aj chybové kódy 4xx a 5xx – rozhodne
/// volajúci). `teraz` = monotónny čas volajúceho (platnosť pamäte prekladu), `nahoda` = čísla otázok DNS.
pub fn stiahni(
    adresa: &str,
    navyse: &[(&str, &str)],
    prekladac: &mut dns::Prekladac,
    teraz: Duration,
    nahoda: &mut dyn FnMut() -> u16,
    nastavenie: Nastavenie<'_>,
) -> Result<Odpoved<BufReader<Prud>>, Chyba> {
    let mut preloz = |meno: &str| {
        prekladac.preloz(meno, dns::Typ::A, teraz, &mut otazka_udp, nahoda).map_err(Chyba::Preklad)
    };
    stiahni_s(adresa, navyse, &mut preloz, nastavenie)
}

/// Ako [`stiahni`], ale mená prekladá `preloz` (napr. [`preloz_systemom`] mimo správcu systému). Pri
/// presmerovaní na iný pôvod sa prihlasovacie polia z `navyse` neposielajú ([`polia_po_presmerovani`]).
pub fn stiahni_s(
    adresa: &str,
    navyse: &[(&str, &str)],
    preloz: &mut dyn FnMut(&str) -> Result<Vec<IpAddr>, Chyba>,
    nastavenie: Nastavenie<'_>,
) -> Result<Odpoved<BufReader<Prud>>, Chyba> {
    let mut url = Url::rozober(adresa)?;
    let mut polia = navyse.to_vec();
    for _ in 0..=nastavenie.presmerovani {
        let o = ziadaj_raz(&url, &polia, preloz, &nastavenie)?;
        match (o.hlavicka.stav, o.hlavicka.pole("location")) {
            (301 | 302 | 303 | 307 | 308, Some(kam)) => {
                let novy = url.spoj(kam)?;
                polia_po_presmerovani(&mut polia, &url, &novy);
                url = novy;
            }
            _ => return Ok(o),
        }
    }
    Err(Chyba::PrilisVelaPresmerovani)
}

/// Jedna požiadavka GET bez nasledovania presmerovania (odpoveď 3xx sa vráti, napr. na zistenie nového vydania
/// podľa adresy v poli `Location` bez sťahovania súboru).
pub fn ziadaj_raz(
    url: &Url,
    navyse: &[(&str, &str)],
    preloz: &mut dyn FnMut(&str) -> Result<Vec<IpAddr>, Chyba>,
    nastavenie: &Nastavenie<'_>,
) -> Result<Odpoved<BufReader<Prud>>, Chyba> {
    let o = ziadaj(otvor(url, preloz, nastavenie)?, url, navyse)?;
    Ok(Odpoved { telo: o.telo.s_kontrolou_konca(skratene_spojenie), ..o })
}

/// Spojenie so serverom adresy: preklad mena, TCP a pri `https://` výmena TLS 1.3 s overením servera. Kým táto
/// funkcia nevráti spojenie, zo žiadosti sa na server nič neposlalo (volajúci tak vie, že požiadavku smie
/// zopakovať – napr. jednorazový obnovovací token).
pub fn otvor(
    url: &Url,
    preloz: &mut dyn FnMut(&str) -> Result<Vec<IpAddr>, Chyba>,
    nastavenie: &Nastavenie<'_>,
) -> Result<Prud, Chyba> {
    let adresy: Vec<IpAddr> = match url.hostitel.parse::<IpAddr>() {
        Ok(a) => vec![a],
        Err(_) => preloz(&url.hostitel)?,
    };
    // H58: čas TCP a výmeny TLS do [`casy_spojenia`] (rozpis času plagátu)
    let od = std::time::Instant::now();
    let mut posledna = io::Error::new(io::ErrorKind::NotFound, "bez adresy");
    let mut spojenie = None;
    for a in adresy {
        match TcpStream::connect_timeout(&SocketAddr::new(a, url.port), nastavenie.cakanie) {
            Ok(s) => {
                spojenie = Some(s);
                break;
            }
            Err(e) => posledna = e,
        }
    }
    let s = spojenie.ok_or(Chyba::Spojenie(posledna))?;
    s.set_read_timeout(Some(nastavenie.cakanie))?;
    s.set_write_timeout(Some(nastavenie.cakanie))?;
    let cas_tcp = od.elapsed();
    CASY_SPOJENIA.with(|c| c.set((cas_tcp, Duration::ZERO)));
    let prud = if url.zabezpecene {
        let overenie = nastavenie.overenie.ok_or_else(|| Chyba::Zabezpecene(url.to_string()))?;
        // ClientHello potrebuje 3 × 32 B: tajný kľúč X25519, náhodná hodnota, legacy_session_id; keď server zvolí
        // krivku NIST – v TLS 1.3 cez HelloRetryRequest, alebo v TLS 1.2 v ServerKeyExchange – ešte 40 B (P-256),
        // resp. 56 B (P-384) na tajný kľúč (FIPS 186-5 A.2.1). Obe cesty sa vylučujú (TLS 1.2 po HelloRetryRequest
        // klient odmietne) – najhoršia cesta je HelloRetryRequest so secp384r1: 96 + 56 B.
        let mut zasoba = nahoda_jadra(crate::tls::NAHODA_NAJVIAC)?.into_iter();
        let mut nahoda = |b: &mut [u8]| b.iter_mut().for_each(|x| *x = zasoba.next().unwrap_or(0));
        let t = crate::tls::nadviaz(s, &url.hostitel, overenie, &mut nahoda).map_err(Chyba::Tls)?;
        CASY_SPOJENIA.with(|c| c.set((cas_tcp, od.elapsed().saturating_sub(cas_tcp))));
        // H56: ktorú sadu server zvolil (len počet – do FILM_SIET)
        crate::odolnost::zapocitaj_sadu(t.sada);
        Prud::Tls(Box::new(t))
    } else {
        Prud::Tcp(s)
    };
    // po výmene TLS platí pre čítanie a zápis limit nečinnosti
    let tcp = prud.tcp();
    tcp.set_read_timeout(Some(nastavenie.necinnost))?;
    tcp.set_write_timeout(Some(nastavenie.necinnost))?;
    Ok(prud)
}

/// H58: časy posledného nového spojenia tohto vlákna ([`otvor`]) – (TCP, výmena TLS); len čísla. Po prečítaní
/// sú nuly – ďalšie volanie bez nového spojenia vráti nuly.
pub fn casy_spojenia() -> (Duration, Duration) {
    CASY_SPOJENIA.with(|c| c.replace((Duration::ZERO, Duration::ZERO)))
}

thread_local! {
    /// H58: (TCP, TLS) posledného [`otvor`] vo vlákne.
    static CASY_SPOJENIA: std::cell::Cell<(Duration, Duration)> =
        const { std::cell::Cell::new((Duration::ZERO, Duration::ZERO)) };
}

#[cfg(test)]
mod testy {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn adresy() {
        let u = Url::rozober("http://Example.COM:8080/a/b?x=1&y=2#cast").unwrap();
        assert_eq!(
            u,
            Url {
                zabezpecene: false,
                hostitel: "example.com".into(),
                port: 8080,
                cesta: "/a/b?x=1&y=2".into()
            }
        );
        assert_eq!(u.host(), "example.com:8080");
        assert_eq!(u.to_string(), "http://example.com:8080/a/b?x=1&y=2");
        let u = Url::rozober("http://10.0.0.1").unwrap();
        assert_eq!((u.port, u.cesta.as_str(), u.host()), (80, "/", "10.0.0.1".to_string()));
        let u = Url::rozober("http://[2001:db8::1]:81/zoznam.m3u").unwrap();
        assert_eq!((u.hostitel.as_str(), u.host()), ("2001:db8::1", "[2001:db8::1]:81".to_string()));
        assert_eq!(Url::rozober("http://h/a b.m3u").unwrap().cesta, "/a%20b.m3u");
        // H408b: znaky mimo ASCII v ceste aj v otázke ako %XX bajtov UTF-8; už zakódované ostáva
        assert_eq!(
            Url::rozober("http://h/Čeština/a%20b.m3u8?n=á").unwrap().cesta,
            "/%C4%8Ce%C5%A1tina/a%20b.m3u8?n=%C3%A1"
        );
        assert_eq!(Url::rozober("http://h/a/./b/../c").unwrap().cesta, "/a/c");
        let z = Url::rozober("HTTPS://h/").unwrap();
        assert_eq!(
            (z.zabezpecene, z.port, z.host(), z.to_string()),
            (true, 443, "h".into(), "https://h/".into())
        );
        let z = Url::rozober("https://h:8443/x").unwrap();
        assert_eq!((z.port, z.host(), z.to_string()), (8443, "h:8443".into(), "https://h:8443/x".into()));
        assert_eq!(Url::rozober("https://h:80/").unwrap().host(), "h:80");
        for zla in [
            "ftp://h/",
            "http://",
            "http://meno:heslo@h/",
            "http://h:0/",
            "http://h:99999/",
            "h/",
            "http://h/a\tb",
        ] {
            assert!(matches!(Url::rozober(zla), Err(Chyba::ZlaAdresa(_))), "{zla}");
        }
    }

    #[test]
    fn spajanie_adries() {
        let b = Url::rozober("http://h.sk/a/b/c?q=1").unwrap();
        assert_eq!(b.spoj("d").unwrap().cesta, "/a/b/d");
        assert_eq!(b.spoj("../d").unwrap().cesta, "/a/d");
        assert_eq!(b.spoj("/x").unwrap().cesta, "/x");
        assert_eq!(b.spoj("?z=2").unwrap().cesta, "/a/b/c?z=2");
        assert_eq!(b.spoj("//iny.sk/y").unwrap(), Url::rozober("http://iny.sk/y").unwrap());
        assert_eq!(b.spoj("http://iny.sk:81/").unwrap().port, 81);
        assert!(b.spoj("https://iny.sk/").unwrap().zabezpecene, "zvýšenie na HTTPS smie");
        let z = Url::rozober("https://h.sk/a/b").unwrap();
        assert!(
            matches!(z.spoj("http://iny.sk/"), Err(Chyba::Zabezpecene(_))),
            "z HTTPS nikdy potichu bez zabezpečenia"
        );
        assert_eq!(z.spoj("//iny.sk/y").unwrap().to_string(), "https://iny.sk/y");
        assert_eq!(z.spoj("c").unwrap().to_string(), "https://h.sk/a/c");
        assert_eq!(b.spoj("../../../../x").unwrap().cesta, "/x", "nad koreň sa nedá");
    }

    #[test]
    fn poziadavka_bajt_po_bajte() {
        let u = Url::rozober("http://iptv.priklad.sk:8000/get.php?u=a&p=b").unwrap();
        let z = ziadost(&u, &[("Range", "bytes=100-"), ("Zle\r\nPole", "x"), ("X", "a\r\nInjekcia: 1")]);
        assert_eq!(
            String::from_utf8(z).unwrap(),
            "GET /get.php?u=a&p=b HTTP/1.1\r\nHost: iptv.priklad.sk:8000\r\nUser-Agent: ORCHIDEA/0.1\r\nAccept: */*\r\n\
             Accept-Encoding: identity\r\nConnection: close\r\nRange: bytes=100-\r\n\r\n"
        );
    }

    #[test]
    fn poziadavka_s_metodou_a_telom() {
        let u = Url::rozober("https://media.priklad.sk:8443/api/v1/playback/plan").unwrap();
        let telo = br#"{"media_item_id":"a"}"#;
        let z = ziadost_s(
            Metoda::Post,
            &u,
            &[
                ("Authorization", "Bearer abc"),
                ("Content-Type", "application/json"),
                ("Accept", "application/json"),
                ("Content-Length", "999"),
                ("transfer-encoding", "chunked"),
                ("Host", "iny"),
                ("Connection", "keep-alive"),
            ],
            Some(telo),
        );
        assert_eq!(
            String::from_utf8(z).unwrap(),
            "POST /api/v1/playback/plan HTTP/1.1\r\nHost: media.priklad.sk:8443\r\nUser-Agent: ORCHIDEA/0.1\r\n\
             Accept-Encoding: identity\r\nConnection: close\r\nAuthorization: Bearer abc\r\n\
             Content-Type: application/json\r\nAccept: application/json\r\nContent-Length: 21\r\n\r\n\
             {\"media_item_id\":\"a\"}",
            "Accept z volajúceho nahradí predvolené; ohraničenie a spojenie len od klienta"
        );
        let z = String::from_utf8(ziadost_s(Metoda::Put, &u, &[("User-Agent", "LYRA")], None)).unwrap();
        assert!(z.starts_with("PUT /api/v1/playback/plan HTTP/1.1\r\n"));
        assert!(z.contains("\r\nUser-Agent: LYRA\r\n") && !z.contains("ORCHIDEA/0.1"));
        assert!(z.ends_with("Content-Length: 0\r\n\r\n"), "PUT bez tela (RFC 9110 8.6)");
        let z = String::from_utf8(ziadost_s(Metoda::Patch, &u, &[], Some(b"{}"))).unwrap();
        assert!(
            z.starts_with("PATCH ") && z.ends_with("Content-Length: 2\r\n\r\n{}"),
            "PATCH s telom (RFC 5789)"
        );
        let z = String::from_utf8(ziadost_s(Metoda::Delete, &u, &[], None)).unwrap();
        assert!(z.starts_with("DELETE ") && !z.contains("Content-Length"));
        assert_eq!(ziadost(&u, &[]), ziadost_s(Metoda::Get, &u, &[], None), "GET ostáva bez zmeny");
    }

    #[test]
    fn h54_trvala_poziadavka_verzia_a_koniec_tela() {
        let u = Url::rozober("http://iptv.priklad.sk:8000/seg_1.ts").unwrap();
        let z = String::from_utf8(ziadost_trvala(Metoda::Get, &u, &[("Connection", "close")], None)).unwrap();
        assert_eq!(
            z,
            "GET /seg_1.ts HTTP/1.1\r\nHost: iptv.priklad.sk:8000\r\nUser-Agent: ORCHIDEA/0.1\r\nAccept: */*\r\n\
             Accept-Encoding: identity\r\n\r\n",
            "bez Connection: close (ani z polí volajúceho)"
        );
        let v = |t: &str| precitaj_hlavicku_s_verziou(&mut Cursor::new(t.as_bytes().to_vec())).unwrap().1;
        assert_eq!(
            v("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.0 200 OK\r\n\r\n"),
            Verzia::Http10,
            "konečná odpoveď"
        );
        assert_eq!(v("HTTP/1.1 200 OK\r\n\r\n"), Verzia::Http11);
        assert_eq!(v("HTTP/1.2 200 OK\r\n\r\n"), Verzia::Http11, "vyššia menšia verzia");
        assert_eq!(v("ICY 200 OK\r\n\r\n"), Verzia::Icy);
        // koniec tela: dĺžka, kúsky až po záverečný kúsok, „do konca“ nikdy
        let (_, mut t) = odpoved(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabcDALSIA");
        assert!(!t.dokoncene());
        let mut b = [0u8; 3];
        t.read_exact(&mut b).unwrap();
        assert!(t.dokoncene());
        assert_eq!(t.vnutro().position(), 41, "ďalšia odpoveď začne za telom");
        let (_, mut t) =
            odpoved(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n");
        t.read_exact(&mut b).unwrap();
        assert!(!t.dokoncene(), "záverečný kúsok ešte neprečítaný");
        assert_eq!(t.read(&mut b).unwrap(), 0);
        assert!(t.dokoncene());
        let (_, mut t) = odpoved(b"HTTP/1.1 200 OK\r\n\r\nvsetko");
        t.cele(100).unwrap();
        assert!(!t.dokoncene(), "telo do konca spojenia");
        let (_, t) = odpoved(b"HTTP/1.1 204 No Content\r\n\r\n");
        assert!(t.dokoncene());
    }

    #[test]
    fn odpoved_na_head_nema_telo() {
        let p = Pamat {
            odpoved: Cursor::new(
                b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nAccept-Ranges: bytes\r\n\r\n".to_vec(),
            ),
            zapisane: vec![],
        };
        let u = Url::rozober("http://h/stream/x").unwrap();
        let mut o = ziadaj_s(p, Metoda::Head, &u, &[], None).unwrap();
        assert_eq!((o.hlavicka.stav, o.telo.ramec()), (200, Ramec::Ziadne));
        assert_eq!(o.hlavicka.pole("content-length"), Some("1000"));
        assert_eq!(o.telo.cele(10).unwrap(), b"");
    }

    fn hlavicka(t: &str) -> Result<Hlavicka, Chyba> {
        precitaj_hlavicku(&mut Cursor::new(t.as_bytes().to_vec()))
    }

    #[test]
    fn hlavicky() {
        let h = hlavicka("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nContent-Type: audio/x-mpegurl\r\nSet-Cookie: a\r\nset-cookie: b\r\n\r\n")
            .unwrap();
        assert_eq!((h.stav, h.dovod.as_str()), (200, "OK"), "100 Continue sa preskočí");
        assert_eq!(h.pole("CONTENT-TYPE"), Some("audio/x-mpegurl"));
        assert_eq!(h.pole_vsetky("set-cookie").as_deref(), Some("a, b"));
        assert_eq!(
            hlavicka("HTTP/1.0 404\nX:  y \n\n").unwrap().pole("x"),
            Some("y"),
            "samotné LF, bez dôvodu"
        );
        assert!(
            matches!(hlavicka("HTTP/1.1 200 OK\r\nA: b\r\n c\r\n\r\n"), Err(Chyba::Poskodena(_))),
            "obs-fold"
        );
        assert!(matches!(hlavicka("HTTP/2 200 OK\r\n\r\n"), Err(Chyba::Poskodena(_))));
        // staré rádio: ICY 200 OK, icy-name v ISO-8859-1 (0xE1 = á), telo do konca spojenia
        let mut icy = b"ICY 200 OK\r\nicy-name: R\xE1dio\r\nicy-metaint: 16000\r\n\r\n".to_vec();
        let h = precitaj_hlavicku(&mut Cursor::new(std::mem::take(&mut icy))).unwrap();
        assert_eq!((h.stav, h.pole("icy-name"), h.pole("icy-metaint")), (200, Some("Rádio"), Some("16000")));
        assert_eq!(ramec(&h).unwrap(), Ramec::DoKonca);
        assert!(matches!(hlavicka("ICY2 200 OK\r\n\r\n"), Err(Chyba::Poskodena(_))));
        assert!(matches!(hlavicka("HTTP/1.1 200 OK\r\nX: a\x01b\r\n\r\n"), Err(Chyba::Poskodena(_))));
        assert!(matches!(hlavicka("HTTP/1.1 20 OK\r\n\r\n"), Err(Chyba::Poskodena(_))));
        assert!(matches!(hlavicka("HTTP/1.1 200 OK\r\nZle meno: x\r\n\r\n"), Err(Chyba::Poskodena(_))));
        assert!(matches!(hlavicka("HTTP/1.1 200 OK\r\n"), Err(Chyba::Poskodena(_))), "koniec uprostred");
        assert!(matches!(hlavicka("HTTP/1.1 +20 OK\r\n\r\n"), Err(Chyba::Poskodena(_))), "H115: znamienko");
        let dlha = format!("HTTP/1.1 200 OK\r\nX: {}\r\n\r\n", "a".repeat(NAJDLHSI_RIADOK));
        assert!(matches!(hlavicka(&dlha), Err(Chyba::Poskodena(_))));
    }

    /// **Kanál aktualizácií (H350) – presmerovanie GitHubu na súbor vydania** [F, `curl` 25. 12. 2026: 302 má 23
    /// riadkov, spolu 6 452 B; najdlhší `Content-Security-Policy` 4 204 B, `Location` 956 B]. Hlavička sa prečíta aj
    /// s riadkom CSP päťkrát dlhším (rezerva na rast – predtým limit 8 kB); adresa úložiska na inom hostiteľovi
    /// s podpísanými parametrami (obe podoby, ktoré GitHub dáva: Azure SAS s `jwt` a S3 `X-Amz-…`) ostane po spojení
    /// **bajt po bajte** – zmenený znak by úložisko odmietlo (403).
    #[test]
    fn presmerovanie_githubu_na_subor_vydania() {
        let csp = format!("default-src 'none'; connect-src 'self'{}", " uploads.github.com".repeat(1100));
        assert!(csp.len() > 20_000 && csp.len() < NAJDLHSI_RIADOK);
        let azure = "https://release-assets.githubusercontent.com/github-production-release-asset/1463407986/\
                     87d3f215-726c-4fb2-bcbc-9198ade13a9a?sp=r&sv=2018-11-09&sr=b&spr=https&\
                     se=2026-12-25T00%3A43%3A07Z&rscd=attachment%3B+filename%3Dklic-aarch64--usr--bin--hevc_meranie&\
                     rsct=application%2Foctet-stream&skoid=96c2d410-5711-43a1-aedd-ab1947aa7ab0&\
                     sktid=398a6654-997b-47e9-b12b-9515b896b4de&skt=2026-12-24T23%3A35%3A00Z&\
                     ske=2026-12-25T00%3A36%3A00Z&sks=b&skv=2018-11-09&sig=Sk%2BUs0bny%2FPodpis%3D&\
                     jwt=eyJ0eXAi.eyJpc3MiOiJza3VzYmEifQ.c2t1c29ibnk_LXBvZHBpcw&\
                     response-content-disposition=attachment%3B%20filename%3Dklic-aarch64--usr--bin--hevc_meranie&\
                     response-content-type=application%2Foctet-stream";
        let s3 = "https://objects.githubusercontent.com/github-production-release-asset-2e65be/1463407986/\
                  87d3f215-726c-4fb2-bcbc-9198ade13a9a?X-Amz-Algorithm=AWS4-HMAC-SHA256&\
                  X-Amz-Credential=SKUSOBNY%2F20261224%2Fus-east-1%2Fs3%2Faws4_request&X-Amz-Date=20261224T235952Z&\
                  X-Amz-Expires=1800&X-Amz-Signature=0123456789abcdef&X-Amz-SignedHeaders=host&\
                  response-content-disposition=attachment%3B%20filename%3Dklic-aarch64--init&\
                  response-content-type=application%2Foctet-stream";
        let zdroj = Url::rozober(
            "https://github.com/tarzanislav/orchidea/releases/download/pouzivatel-skuska/\
             klic-aarch64--usr--lib--orchidea--moduly--kernel_2712--poradie.txt",
        )
        .unwrap();
        assert!(zdroj.cesta.ends_with("/klic-aarch64--usr--lib--orchidea--moduly--kernel_2712--poradie.txt"));
        for kam in [azure, s3] {
            let t = format!(
                "HTTP/1.1 302 Found\r\nServer: github.com\r\nContent-Type: text/html; charset=utf-8\r\n\
                 Content-Security-Policy: {csp}\r\nLocation: {kam}\r\nCache-Control: no-cache\r\n\
                 Set-Cookie: _gh_sess=skusobna; path=/; secure; httponly; SameSite=Lax\r\n\
                 Set-Cookie: logged_in=no; domain=github.com; path=/; secure; HttpOnly; SameSite=Lax\r\n\
                 Vary: X-PJAX, X-PJAX-Container, Turbo-Visit, Turbo-Frame, Accept-Encoding, Accept\r\n\
                 Content-Length: 0\r\n\r\n"
            );
            let h = hlavicka(&t).unwrap();
            assert_eq!((h.stav, h.pole("location")), (302, Some(kam)));
            assert_eq!(ramec(&h).unwrap(), Ramec::Dlzka(0));
            let u = zdroj.spoj(h.pole("location").unwrap()).unwrap();
            assert_eq!(u.to_string(), kam, "adresa úložiska bez zmeny");
            assert!(u.zabezpecene && u.port == 443 && !zdroj.rovnaky_povod(&u), "iný hostiteľ, stále HTTPS");
            assert_eq!(
                u.host(),
                kam["https://".len()..].split('/').next().unwrap(),
                "pole Host = meno úložiska"
            );
            let z = String::from_utf8(ziadost(&u, &[])).unwrap();
            assert!(z.starts_with(&format!("GET {} HTTP/1.1\r\nHost: {}\r\n", u.cesta, u.host())), "{z}");
            assert!(!z.to_ascii_lowercase().contains("cookie"), "cookies GitHubu sa úložisku neposielajú");
        }
        // úložisko po HTTP (bez šifrovania) sa z HTTPS neprijme
        assert!(matches!(
            zdroj.spoj("http://release-assets.githubusercontent.com/x"),
            Err(Chyba::Zabezpecene(_))
        ));
    }

    fn odpoved(t: &[u8]) -> (Hlavicka, Telo<Cursor<Vec<u8>>>) {
        let mut c = Cursor::new(t.to_vec());
        let h = precitaj_hlavicku(&mut c).unwrap();
        let r = ramec(&h).unwrap();
        (h, Telo::nove(c, r))
    }

    #[test]
    fn telo_podla_dlzky_a_do_konca() {
        let (_, mut t) = odpoved(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nahoj!navyse");
        assert_eq!(t.cele(100).unwrap(), b"ahoj!", "za dĺžkou sa nečíta");
        let (_, mut t) = odpoved(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nkratke");
        assert_eq!(t.cele(100).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
        let (_, mut t) = odpoved(b"HTTP/1.1 200 OK\r\n\r\nvsetko do konca");
        assert_eq!(t.cele(100).unwrap(), b"vsetko do konca");
        let (_, mut t) = odpoved(b"HTTP/1.1 200 OK\r\n\r\n0123456789");
        assert_eq!(t.cele(5).unwrap_err().kind(), io::ErrorKind::InvalidData, "limit");
        let (_, mut t) = odpoved(b"HTTP/1.1 304 Not Modified\r\nContent-Length: 50\r\n\r\n");
        assert_eq!(t.ramec(), Ramec::Ziadne);
        assert_eq!(t.cele(10).unwrap(), b"");
    }

    /// H115 (nález H113): telo do konca spojenia, ktoré skončilo neriadne (TLS bez close_notify), je neúplné –
    /// chyba až na konci (dáta pred ním prídu); riadny koniec a TCP bez kontroly ako doteraz. Dĺžka a kúsky
    /// kontrolu konca nepotrebujú (koniec je v tele).
    #[test]
    fn telo_do_konca_bez_close_notify() {
        let (_, t) = odpoved(b"HTTP/1.1 200 OK\r\n\r\nvsetko do konca");
        let mut t = t.s_kontrolou_konca(|_| true);
        let mut v = Vec::new();
        let e = t.read_to_end(&mut v).unwrap_err();
        assert_eq!((e.kind(), v.as_slice()), (io::ErrorKind::UnexpectedEof, &b"vsetko do konca"[..]));
        let (_, t) = odpoved(b"HTTP/1.1 200 OK\r\n\r\nvsetko do konca");
        assert_eq!(t.s_kontrolou_konca(|_| false).cele(100).unwrap(), b"vsetko do konca", "riadny koniec");
        let (_, t) = odpoved(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nahoj!");
        assert_eq!(t.s_kontrolou_konca(|_| true).cele(100).unwrap(), b"ahoj!", "dĺžka bez zmeny");
        let (_, t) = odpoved(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nok\r\n0\r\n\r\n");
        assert_eq!(t.s_kontrolou_konca(|_| true).cele(100).unwrap(), b"ok", "kúsky bez zmeny");
    }

    /// **H126 (nález H125 bod 4):** telo do konca spojenia bez close_notify – predvolene osobitná chyba
    /// [`TeloBezCloseNotify`] (rozoznateľná, text bez adresy); pre nekritický zoznam
    /// ([`KoniecBezCloseNotify::Prijat`]) sa telo prijme celé a upozornenie ide **raz** (aj keď sa po konci číta
    /// znova). Riadny koniec upozornenie nedá.
    #[test]
    fn telo_bez_close_notify_prijat_s_upozornenim() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static UPOZORNENI: AtomicUsize = AtomicUsize::new(0);
        fn upozorni() {
            UPOZORNENI.fetch_add(1, Ordering::Relaxed);
        }
        let (_, t) = odpoved(b"HTTP/1.1 200 OK\r\n\r\n#EXTM3U\n");
        let e = t.s_kontrolou_konca(|_| true).cele(100).unwrap_err();
        assert!(je_telo_bez_close_notify(&e), "{e}");
        assert_eq!(e.to_string(), "telo bez close_notify (TLS, telo do konca spojenia) – môže byť skrátené");
        assert!(!je_telo_bez_close_notify(&io::Error::new(io::ErrorKind::UnexpectedEof, "iné")));
        let (_, t) = odpoved(b"HTTP/1.1 200 OK\r\n\r\n#EXTM3U\n");
        let mut t = t.s_kontrolou_konca(|_| true);
        t.koniec_bez_close_notify(KoniecBezCloseNotify::Prijat(upozorni));
        assert_eq!(t.cele(100).unwrap(), b"#EXTM3U\n");
        assert_eq!(t.read(&mut [0u8; 4]).unwrap(), 0, "po konci znova 0");
        assert_eq!(UPOZORNENI.load(Ordering::Relaxed), 1, "upozornenie raz");
        let (_, t) = odpoved(b"HTTP/1.1 200 OK\r\n\r\n#EXTM3U\n");
        let mut t = t.s_kontrolou_konca(|_| false);
        t.koniec_bez_close_notify(KoniecBezCloseNotify::Prijat(upozorni));
        assert_eq!(t.cele(100).unwrap(), b"#EXTM3U\n");
        assert_eq!(UPOZORNENI.load(Ordering::Relaxed), 1, "riadny koniec – bez upozornenia");
    }

    #[test]
    fn telo_po_kuskoch() {
        let (_, mut t) = odpoved(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 999\r\n\r\n\
              5;meno=hodnota\r\n#EXTM\r\n3\r\nU\n\n\r\n0\r\nZaver: x\r\n\r\nZA KONCOM",
        );
        assert_eq!(t.ramec(), Ramec::Kusy, "Transfer-Encoding má prednosť pred Content-Length");
        assert_eq!(t.cele(100).unwrap(), b"#EXTMU\n\n");
        let (_, mut t) = odpoved(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n");
        assert_eq!(t.cele(100).unwrap_err().kind(), io::ErrorKind::InvalidData);
        let (_, mut t) = odpoved(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nabc");
        assert_eq!(t.cele(100).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
        let (_, mut t) =
            odpoved(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabcX\r\n0\r\n\r\n");
        assert_eq!(t.cele(100).unwrap_err().kind(), io::ErrorKind::InvalidData, "chýba CRLF za kúskom");
        let (_, mut t) =
            odpoved(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n11111111111111111\r\n");
        assert_eq!(t.cele(100).unwrap_err().kind(), io::ErrorKind::InvalidData, "pretečenie veľkosti");
    }

    #[test]
    fn nepodporovane_a_zle_dlzky() {
        let r = |t: &str| ramec(&hlavicka(t).unwrap());
        assert!(matches!(r("HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\n\r\n"), Err(Chyba::Kodovanie(_))));
        assert!(matches!(
            r("HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip, chunked\r\n\r\n"),
            Err(Chyba::Kodovanie(_))
        ));
        assert!(matches!(r("HTTP/1.1 200 OK\r\nContent-Length: 5, 6\r\n\r\n"), Err(Chyba::Poskodena(_))));
        assert!(matches!(r("HTTP/1.1 200 OK\r\nContent-Length: -1\r\n\r\n"), Err(Chyba::Poskodena(_))));
        assert_eq!(
            r("HTTP/1.1 200 OK\r\nContent-Length: 7\r\nContent-Length: 7\r\n\r\n").unwrap(),
            Ramec::Dlzka(7)
        );
        assert_eq!(r("HTTP/1.1 204 No Content\r\n\r\n").unwrap(), Ramec::Ziadne);
    }

    /// Spojenie v pamäti: čo klient zapíše, sa uloží; čítanie vráti pripravenú odpoveď.
    struct Pamat {
        odpoved: Cursor<Vec<u8>>,
        zapisane: Vec<u8>,
    }
    impl Read for Pamat {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            self.odpoved.read(b)
        }
    }
    impl Write for Pamat {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.zapisane.extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn ziadost_cez_spojenie() {
        let p = Pamat {
            odpoved: Cursor::new(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".to_vec()),
            zapisane: vec![],
        };
        let u = Url::rozober("http://h/z").unwrap();
        let mut o = ziadaj(p, &u, &[]).unwrap();
        assert_eq!(o.hlavicka.stav, 200);
        assert_eq!(o.telo.cele(10).unwrap(), b"ok");
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn stiahnutie_s_presmerovanim_cez_tcp() {
        use std::net::TcpListener;
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let mut ziadosti = Vec::new();
            for (i, s) in l.incoming().take(2).enumerate() {
                let mut s = s.unwrap();
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut prva = String::new();
                r.read_line(&mut prva).unwrap();
                ziadosti.push(prva.trim_end().to_string());
                let mut riadok = String::new();
                while r.read_line(&mut riadok).unwrap() > 2 {
                    riadok.clear();
                }
                let o = if i == 0 {
                    "HTTP/1.1 302 Found\r\nLocation: /nove/zoznam.m3u\r\nContent-Length: 0\r\n\r\n"
                        .to_string()
                } else {
                    "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n7\r\n#EXTM3U\r\n0\r\n\r\n"
                        .to_string()
                };
                s.write_all(o.as_bytes()).unwrap();
            }
            ziadosti
        });
        let mut k = dns::Prekladac::novy(vec![]);
        let mut n = || 1u16;
        let mut o = stiahni(
            &format!("http://127.0.0.1:{port}/stare.m3u"),
            &[],
            &mut k,
            Duration::ZERO,
            &mut n,
            Nastavenie::default(),
        )
        .unwrap();
        assert_eq!(o.telo.cele(1000).unwrap(), b"#EXTM3U");
        assert_eq!(o.url.cesta, "/nove/zoznam.m3u");
        assert_eq!(server.join().unwrap(), ["GET /stare.m3u HTTP/1.1", "GET /nove/zoznam.m3u HTTP/1.1"]);
    }

    /// Skúšobný server pre presmerovania: prijme `n` spojení (jedna požiadavka na spojenie), zapamätá si celé
    /// hlavičky požiadaviek; `/inam` → 302 na iné meno hostiteľa (iný pôvod), `/sem` → 302 na „/y“ (ten istý
    /// pôvod), inak 200.
    fn server_presmerovani(n: usize) -> (u16, std::thread::JoinHandle<Vec<String>>) {
        use std::net::TcpListener;
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let mut ziadosti = Vec::new();
            for s in l.incoming().take(n) {
                let mut s = s.unwrap();
                let mut r = BufReader::new(s.try_clone().unwrap());
                let (mut vsetko, mut riadok) = (String::new(), String::new());
                while r.read_line(&mut riadok).unwrap() > 2 {
                    vsetko += &riadok;
                    riadok.clear();
                }
                let o = if vsetko.starts_with("GET /inam ") {
                    format!(
                        "HTTP/1.1 302 Found\r\nLocation: http://iny-hostitel.test:{port}/x\r\nContent-Length: 0\r\n\r\n"
                    )
                } else if vsetko.starts_with("GET /sem ") {
                    "HTTP/1.1 302 Found\r\nLocation: /y\r\nContent-Length: 0\r\n\r\n".to_string()
                } else {
                    "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".to_string()
                };
                ziadosti.push(vsetko);
                s.write_all(o.as_bytes()).unwrap();
            }
            ziadosti
        });
        (port, server)
    }

    /// H113/H115: presmerovanie na iný pôvod (schéma, hostiteľ, port) – polia s prihlasovacími údajmi
    /// (Authorization, Proxy-Authorization, Cookie) sa ďalej neposielajú (RFC 9110 15.4); na ten istý pôvod áno.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn presmerovanie_inam_bez_prihlasenia() {
        let polia = [
            ("Authorization", "Bearer SKUSOBNY-TOKEN"),
            ("proxy-authorization", "Basic SKUSOBNE-PROXY"),
            ("Cookie", "relacia=SKUSOBNA"),
            ("User-Agent", "ORCHIDEA-skuska"),
        ];
        let mut preloz = |_: &str| -> Result<Vec<IpAddr>, Chyba> { Ok(vec![IpAddr::from([127, 0, 0, 1])]) };
        for (cesta, iny) in [("/inam", true), ("/sem", false)] {
            let (port, server) = server_presmerovani(2);
            let mut o = stiahni_s(
                &format!("http://povodny.test:{port}{cesta}"),
                &polia,
                &mut preloz,
                Nastavenie::default(),
            )
            .unwrap();
            assert_eq!(o.telo.cele(10).unwrap(), b"ok");
            let z = server.join().unwrap();
            assert!(z[0].contains("SKUSOBNY-TOKEN") && z[0].contains("SKUSOBNA"), "{cesta}: prvá požiadavka");
            for tajne in ["SKUSOBNY-TOKEN", "SKUSOBNE-PROXY", "SKUSOBNA"] {
                assert_eq!(z[1].contains(tajne), !iny, "{cesta}: {tajne} po presmerovaní\n{}", z[1]);
            }
            assert!(z[1].contains("ORCHIDEA-skuska"), "ostatné polia ostanú");
        }
    }

    #[test]
    fn rovnaky_povod() {
        let u = |t: &str| Url::rozober(t).unwrap();
        assert!(u("http://a.test/x").rovnaky_povod(&u("http://A.test:80/y?z")));
        assert!(!u("http://a.test/x").rovnaky_povod(&u("https://a.test/x")), "schéma");
        assert!(!u("http://a.test/x").rovnaky_povod(&u("http://b.test/x")), "hostiteľ");
        assert!(!u("http://a.test/x").rovnaky_povod(&u("http://a.test:8080/x")), "port");
        let mut p =
            vec![("Authorization", "a"), ("COOKIE", "c"), ("Accept", "*/*"), ("Proxy-Authorization", "p")];
        polia_po_presmerovani(&mut p, &u("http://a.test/"), &u("http://a.test/iny"));
        assert_eq!(p.len(), 4);
        polia_po_presmerovani(&mut p, &u("http://a.test/"), &u("https://a.test/"));
        assert_eq!(p, [("Accept", "*/*")]);
        let mut s = vec![("authorization".to_string(), "a".to_string())];
        polia_po_presmerovani(&mut s, &u("http://a.test/"), &u("http://b.test/"));
        assert!(s.is_empty());
    }

    /// Verejné servery HTTPS s rôznymi autoritami a kľúčmi (RSA, ECDSA) – zoznam autorít Mozilla, preklad mien
    /// cez server DNS systému. Len v CI (behúň má internet): `cargo test -p orchidea-siet -- --ignored`.
    #[test]
    #[ignore = "verejný internet – v CI úloha Internet"]
    fn verejne_servery_https() {
        let servery: Vec<IpAddr> = std::fs::read_to_string("/etc/resolv.conf")
            .unwrap()
            .lines()
            .filter_map(|r| r.strip_prefix("nameserver "))
            .filter_map(|a| a.trim().parse().ok())
            .collect();
        let mut prekladac = dns::Prekladac::novy(servery);
        let cas =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        let (overenie, _) = crate::x509::Overenie::mozilla(cas);
        let zaciatok = std::time::Instant::now();
        let mut nahoda = || (zaciatok.elapsed().as_nanos() as u16).wrapping_mul(40503);
        let mut zle = Vec::new();
        for adresa in [
            "https://www.mozilla.org/robots.txt",
            "https://letsencrypt.org/robots.txt",
            "https://github.com/robots.txt",
            "https://www.google.com/robots.txt",
            "https://www.cloudflare.com/robots.txt",
            "https://www.wikipedia.org/",
        ] {
            let n = Nastavenie { overenie: Some(&overenie), ..Default::default() };
            let t = std::time::Instant::now();
            match stiahni(adresa, &[], &mut prekladac, zaciatok.elapsed(), &mut nahoda, n) {
                Ok(mut o) => {
                    let telo = o.telo.cele(4 << 20).map(|t| t.len());
                    println!(
                        "HTTPS {adresa} stav={} telo={telo:?} čas={:?} z={}",
                        o.hlavicka.stav,
                        t.elapsed(),
                        o.url
                    );
                    if o.hlavicka.stav != 200 || telo.is_err() {
                        zle.push(adresa);
                    }
                }
                Err(e) => {
                    println!("HTTPS {adresa} CHYBA {e}");
                    zle.push(adresa);
                }
            }
        }
        assert!(zle.is_empty(), "{zle:?}");
    }
}

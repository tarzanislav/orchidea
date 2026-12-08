//! **H68 (vlákno A, 7. 12. 2026) – API tokeny zadané v krabičke, bez zberača** (vlastník: obraz karty dá kamarátom –
//! jeho kľúč nikdy nie je v obraze, každý si zadá vlastný; nepovinné – bez kľúča všetko ide ako doteraz). Kľúč TMDB
//! (plagáty v češtine, slovenčine, angličtine) a služba sledovania pozretého (adresa a osobný token) sa zadajú tromi
//! spôsobmi; uloženie je vždy to isté – vlákno sledovania ([`crate::pozrete::zmen_v_krabicke`], sloty `SLEDOVANIE/`
//! na karte, verzie častí – novšia zmena vyhrá aj voči zberaču):
//!
//! 1. **Z telefónu alebo PC v domácej sieti** (hlavná cesta – [`spusti`]): na TV adresa `http://<IP krabičky>` a
//!    jednorazový 6-miestny kód ([`Kod`] – platí [`PLATNOST_KODU`], len kým je obrazovka otvorená). Vlastný malý
//!    server HTTP: **len domáca sieť** ([`je_lan`] – súkromné adresy IPv4, link-local, ULA), meno hostiteľa len adresa
//!    IP alebo `.local` (proti DNS rebinding), hlavička najviac [`NAJVIAC_HLAVICKA`], telo [`NAJVIAC_TELO`], jedno
//!    spojenie naraz s lehotou [`LEHOTA_SPOJENIA`], po [`NAJVIAC_ZLYCH_KODOV`] nesprávnych kódoch koniec; **po uložení
//!    sa server hneď vypne** (chladný systém – beží len počas zadávania). Stránka (`GET /`) aj aplikácia pre Windows
//!    (H69) používajú to isté **JSON API** `/api/nastavenia` – jeden formulár so všetkými sekciami ([`Nastavenia`] –
//!    rozšíriteľné po sekciách: polia, overenie, uloženie). **Objavenie v sieti** ([`PORT_OBJAVENIA`]): odpoveď na
//!    vysielanie UDP `ORCHIDEA-NASTAVENIA?` menom krabičky a portom – len kým je obrazovka otvorená.
//! 2. **Súbor `API-TOKENY.TXT` na 1. oddiele karty** ([`prenes_zo_suboru`]) – pre kamarátov bez zberača: riadky
//!    `tmdb=`, `sledovanie_adresa=`, `sledovanie_token=` (H79: aj `s3_adresa=`, `iptv_…=`, `pocasie_obec=`,
//!    `doplnok_adresa=`, `jazyky_…=`, `wifi=`, `wifi_heslo=`, H89 `setric_…=` – [`crate::nastavenia_krabicky`]). KLÍČ ho pri štarte
//!    procesu TV raz prečíta, uloží a súbor **hneď prepíše na mieste** textom bez tokenov a hesiel (na karte neostane
//!    čitateľný token ani heslo). Chýbajúci súbor dostane vzor.
//! 3. **Ovládačom** v Nastaveniach (obrazovka C `orchidea_tv::api_tokeny::ZadanieApi`) – overenie a uloženie
//!    [`TokenyKrabicky`] ako pri stránke.
//!
//! Overenie pri uložení (jedna otázka, tempo procesu): kľúč TMDB `GET /3/authentication` (401 → „neplatí“), služba
//! `GET /api/v1/auth/me` (401/403 → „neplatí“); sieť nejde → uloží sa neoverené.
//!
//! **Súkromie:** kľúč, token ani adresa služby sa nevypíšu – do záznamu len „kľúč TMDB zadaný v krabičke“ a pod.;
//! obrazovka a stránka dostanú len masku (…posledné 4 znaky). Meno služby sa v kóde nepíše (z karty).

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use orchidea_media::json::Json;
use orchidea_tv::texty::Jazyk;
use sklenik_korene::sledovanie::{self as ks, Zmena};

use crate::s3::{MiestoS3, OddielKarty, Otvorene};

/// Verzia JSON API (pole `api` v každej odpovedi).
pub const VERZIA_API: u32 = 1;
/// Porty servera v poradí (80 = adresa bez čísla portu; obsadený → 8080).
pub const PORTY_HTTP: [u16; 2] = [80, 8080];
/// Port UDP na objavenie krabičky v sieti.
pub const PORT_OBJAVENIA: u16 = 47_474;
/// Žiadosť o objavenie (datagram UDP).
pub const ZIADOST_OBJAVENIA: &[u8] = b"ORCHIDEA-NASTAVENIA?";
/// Platnosť kódu – len kým je obrazovka otvorená, najviac 10 min.
pub const PLATNOST_KODU: Duration = Duration::from_secs(10 * 60);
/// Po toľkých nesprávnych kódoch sa server vypne.
pub const NAJVIAC_ZLYCH_KODOV: u32 = 5;
/// Najdlhšia hlavička žiadosti.
pub const NAJVIAC_HLAVICKA: usize = 8 << 10;
/// Najdlhšie telo žiadosti (JSON so zmenami).
pub const NAJVIAC_TELO: usize = 16 << 10;
/// Najdlhšie čakanie na pomalé spojenie (čítanie aj zápis).
pub const LEHOTA_SPOJENIA: Duration = Duration::from_secs(10);
/// Hlavička s kódom.
pub const HLAVICKA_KODU: &str = "x-orchidea-kod";

// ---------------------------------------------------------------------------------------------------------------
// súbor API-TOKENY.TXT na 1. oddiele karty
// ---------------------------------------------------------------------------------------------------------------

/// Súbor s tokenmi na 1. oddiele karty (vedľa `SKLENIK.TXT`).
pub const SUBOR_TOKENOV: &str = "API-TOKENY.TXT";
/// Windows pri skrytých príponách pridá ešte „.txt“.
const SUBOR_TOKENOV_WINDOWS: &str = "API-TOKENY.TXT.txt";
/// Najväčší súbor tokenov, ktorý sa číta.
const NAJVIAC_SUBOR: u64 = 64 << 10;

/// Koreň oddielu karty (1. oddiel FAT – pripojený len na čas práce, ako `S3/`).
#[derive(Debug, Clone)]
pub struct KorenOddielu(pub OddielKarty);

impl MiestoS3 for KorenOddielu {
    fn otvor(&self) -> io::Result<Otvorene> {
        self.0.otvor_priecinok(".")
    }
}

/// Hodnota, ktorá znamená odobrať.
fn je_odobrat(h: &str) -> bool {
    matches!(h.trim().to_lowercase().as_str(), "odobrat" | "odobrať" | "odebrat" | "remove")
}

/// **Súbor tokenov → zmeny.** Riadky `kľúč=hodnota` (veľkosť písmen kľúča nehrá rolu, BOM, `#` komentár); prázdna
/// hodnota = bez zmeny, `odobrat` = odobrať. Služba potrebuje adresu aj token. Chyba je pevný text bez obsahu.
pub fn rozober_subor(t: &str) -> Result<Vec<Zmena>, &'static str> {
    let mut hodnoty: Vec<(String, String)> = Vec::new();
    for r in t.lines() {
        let r = r.trim().trim_start_matches('\u{feff}').trim();
        if r.is_empty() || r.starts_with('#') {
            continue;
        }
        let Some((k, h)) = r.split_once('=') else { continue };
        hodnoty.push((k.trim().to_lowercase(), h.trim().to_string()));
    }
    let h = |k: &str| hodnoty.iter().rev().find(|(m, _)| m == k).map(|(_, v)| v.as_str()).unwrap_or("");
    let mut zmeny = Vec::new();
    match h("tmdb") {
        "" => {}
        k if je_odobrat(k) => zmeny.push(Zmena::Tmdb(None)),
        k => zmeny.push(Zmena::Tmdb(Some(ks::over_kluc_tmdb(k).map_err(|_| "kľúč TMDB nemá správny tvar")?))),
    }
    match (h("sledovanie_adresa"), h("sledovanie_token")) {
        ("", "") => {}
        (a, t) if je_odobrat(a) || je_odobrat(t) => zmeny.push(Zmena::Sluzba(None)),
        ("", _) | (_, "") => return Err("pre službu sledovania treba adresu aj token"),
        (a, t) => {
            let a = ks::over_adresu(a).map_err(|_| "adresa služby sledovania nie je správna")?;
            let t = ks::over_token(t).map_err(|_| "token služby sledovania nemá správny tvar")?;
            zmeny.push(Zmena::Sluzba(Some((a, t))));
        }
    }
    Ok(zmeny)
}

/// **H79:** ďalšie nastavenia zo súboru (S3, IPTV, počasie, doplnky, jazyky, Wi-Fi – id ako na stránke,
/// [`crate::nastavenia_krabicky::POLIA`]); `odobrat` pri skrytých skupinách a jazykoch = odobrať. Tvar overí až
/// uloženie (rovnako ako zo stránky).
pub fn dalsie_zo_suboru(t: &str) -> ZiadostApi {
    let mut z = ZiadostApi::default();
    for r in t.lines() {
        let r = r.trim().trim_start_matches('\u{feff}').trim();
        let Some((k, h)) = r.split_once('=').filter(|_| !r.starts_with('#')) else { continue };
        let k = k.trim().to_lowercase();
        let Some(id) = crate::nastavenia_krabicky::POLIA.iter().find(|p| **p == k) else { continue };
        let h = h.trim();
        match (*id, je_odobrat(h)) {
            (_, _) if h.is_empty() => {}
            ("iptv_skryte", true) => z.odobrat.push("iptv_skryte".into()),
            ("jazyky_zvuku" | "jazyky_titulkov", true) => z.odobrat.push("jazyky".into()),
            (id, _) => z.hodnoty.push((id.to_string(), h.to_string())),
        }
    }
    z
}

/// Vzor súboru (bez tokenov a hesiel) – vysvetlenie a prázdne riadky.
pub fn vzor_suboru() -> String {
    "# ORCHIDEA – nastavenia krabičky (nepovinné): API tokeny, S3, IPTV, počasie, doplnky, jazyky, Wi-Fi\r\n\
     # Napíš hodnotu za = , ulož a vlož kartu do krabičky. Krabička si ju pri štarte prenesie a tento súbor hneď\r\n\
     # prepíše – token ani heslo na karte neostane. Prázdne = bez zmeny. Odobrať: napíš odobrat.\r\n\
     # Pohodlnejšie: TV – Nastavenia – API tokeny – Zadať z telefónu alebo PC.\r\n\
     # Write the value after = and put the card into the box; it takes it over at start and overwrites this file.\r\n\
     #\r\n\
     # Kľúč TMDB (themoviedb.org – Nastavenia – API: kľúč API alebo token na čítanie) – plagáty v češtine, slovenčine\r\n\
     tmdb=\r\n\
     # Služba sledovania pozretého: adresa služby a osobný token zo stránky služby\r\n\
     sledovanie_adresa=\r\n\
     sledovanie_token=\r\n\
     # Domáci server S3: adresa (napr. 192.168.1.10:8096) – spárovanie kódom potom na TV\r\n\
     s3_adresa=\r\n\
     # IPTV – Xtream: server, používateľ a heslo; M3U: len adresa zoznamu (a program XMLTV)\r\n\
     iptv_adresa=\r\n\
     iptv_meno=\r\n\
     iptv_heslo=\r\n\
     iptv_xmltv=\r\n\
     # IPTV – skryté skupiny oddelené čiarkou\r\n\
     iptv_skryte=\r\n\
     # Počasie na Domove – obec (Slovensko, Česko); obec vo viacerých krajoch aj s krajom: Belá, Žilinský\r\n\
     pocasie_obec=\r\n\
     # Doplnky LÝRY – adresa doplnku (…/manifest.json)\r\n\
     doplnok_adresa=\r\n\
     # Poradie jazykov zvuku a titulkov (predvolené: cs, sk, en, povodny)\r\n\
     jazyky_zvuku=\r\n\
     jazyky_titulkov=\r\n\
     # Wi-Fi – názov siete a heslo (krabička uloží len kľúč WPA; platí od ďalšieho štartu)\r\n\
     wifi=\r\n\
     wifi_heslo=\r\n\
     # Šetrič obrazovky: nocna alebo album (fotky JPEG, PNG z priečinka ORCHIDEA/ALBUM/ na 2. oddiele karty);\r\n\
     # zapnúť po minútach 5, 10, 15, 30, 60; fotka každých 10, 30, 60, 300, 900 sekúnd; prelínanie a hodiny ano/nie\r\n\
     setric_druh=\r\n\
     setric_po_min=\r\n\
     setric_interval_s=\r\n\
     setric_prelinanie=\r\n\
     setric_hodiny=\r\n"
        .to_string()
}

/// Text po prenose: poznámka (dátum alebo chyba) a znova vzor.
fn text_po_prenose(datum: Option<&str>, chyba: Option<&str>) -> String {
    let poznamka = match (chyba, datum) {
        (Some(e), _) => format!(
            "# POZOR: {e}. Hodnoty boli zmazané (token ani heslo neostáva na karte); zapíš ich znova.\r\n"
        ),
        (None, Some(d)) => {
            format!("# Nastavenia (tokeny) prenesené do krabičky {d} – súbor môžeš zmazať.\r\n")
        }
        (None, None) => "# Nastavenia (tokeny) prenesené do krabičky – súbor môžeš zmazať.\r\n".to_string(),
    };
    format!("{poznamka}{}", vzor_suboru())
}

/// Prepíše súbor **na mieste** (tie isté zhluky FAT – starý obsah sa prepíše, nezostane v uvoľnených zhlukoch):
/// nový text doplnený medzerami na pôvodnú dĺžku, `fsync`.
fn prepis_na_mieste(p: &Path, novy: &str) -> io::Result<()> {
    let stara = std::fs::metadata(p)?.len() as usize;
    let mut b = novy.as_bytes().to_vec();
    if b.len() < stara {
        b.resize(stara, b' ');
    }
    let mut f = std::fs::OpenOptions::new().write(true).open(p)?;
    f.write_all(&b)?;
    f.sync_all()
}

/// Dátum „7. 12. 2026“ z času zo siete (miestny čas ČR/SR).
fn datum(cas_s: u64) -> String {
    let (d, _) = crate::tv_obrazovka::miestny_cas(cas_s as i64);
    format!("{}. {}. {}", d.den, d.mesiac, d.rok)
}

/// **H68:** súbor `API-TOKENY.TXT` v koreni `m` (1. oddiel karty): chýba → zapíše sa vzor; so zmenami → uložia sa
/// (`uloz` – vlákno sledovania) a súbor sa **hneď prepíše na mieste** textom bez tokenov (aj pri chybe – token na
/// karte nesmie ostať). Vráti riadky do záznamu (bez obsahu). H79: aj ďalšie nastavenia (karta tohto procesu,
/// S3 bez overenia – overí ho Domov po štarte).
pub fn prenes_zo_suboru(
    m: &dyn MiestoS3,
    cas_s: Option<u64>,
    uloz: &mut dyn FnMut(&Zmena) -> Result<(), String>,
) -> Vec<String> {
    prenes_zo_suboru_s(m, cas_s, uloz, &mut || {
        crate::nastavenia_krabicky::DalsieNastavenia::v_prevadzke().map(|mut d| {
            d.zo_suboru = true;
            d
        })
    })
}

/// [`prenes_zo_suboru`] s vloženými ďalšími nastaveniami (`dalsie` sa zavolá, len keď ich súbor má): najprv tvar
/// všetkého (chyba = nič sa neprenesie), potom tokeny, potom overenie a zápis ďalších.
pub fn prenes_zo_suboru_s(
    m: &dyn MiestoS3,
    cas_s: Option<u64>,
    uloz: &mut dyn FnMut(&Zmena) -> Result<(), String>,
    dalsie: &mut dyn FnMut() -> Option<crate::nastavenia_krabicky::DalsieNastavenia>,
) -> Vec<String> {
    let o = match m.otvor() {
        Ok(o) => o,
        Err(e) => return vec![format!("1. oddiel karty sa nedá pripojiť ({:?})", e.kind())],
    };
    let d = o.priecinok();
    let p = [SUBOR_TOKENOV, SUBOR_TOKENOV_WINDOWS].iter().map(|n| d.join(n)).find(|p| p.is_file());
    let Some(p) = p else {
        let r =
            std::fs::OpenOptions::new().write(true).create_new(true).open(d.join(SUBOR_TOKENOV)).and_then(
                |mut f| {
                    f.write_all(vzor_suboru().as_bytes())?;
                    f.sync_all()
                },
            );
        return vec![match r {
            Ok(()) => format!("vzor súboru {SUBOR_TOKENOV} zapísaný na 1. oddiel karty"),
            Err(e) => format!("vzor súboru {SUBOR_TOKENOV} sa nedá zapísať ({:?})", e.kind()),
        }];
    };
    let text = match std::fs::metadata(&p) {
        Ok(md) if md.len() > NAJVIAC_SUBOR => Err("súbor je priveľký"),
        Ok(_) => std::fs::read(&p)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .map_err(|_| "súbor sa nedá čítať"),
        Err(_) => Err("súbor sa nedá čítať"),
    };
    let ine = text.as_deref().map(dalsie_zo_suboru).unwrap_or_default();
    let zmeny = text.and_then(|t| rozober_subor(&t));
    let tyka_sa = crate::nastavenia_krabicky::DalsieNastavenia::tyka_sa(&ine);
    if matches!(&zmeny, Ok(z) if z.is_empty()) && !tyka_sa {
        return Vec::new();
    }
    let mut zaznam = Vec::new();
    // do záznamu len mená polí a stav (nikdy hodnota)
    let pridaj = |zaznam: &mut Vec<String>, v: &[VysledokPola]| {
        for x in v {
            zaznam.push(format!("zo súboru na karte – {}", text_vysledku(Jazyk::Sk, x)));
        }
    };
    // 1. tvar všetkého
    let mut d = None;
    let mut plan = None;
    let mut chyba: Option<&str> = match &zmeny {
        Err(e) => {
            zaznam.push(format!("súbor na karte – {e}"));
            Some("hodnota nemá správny tvar – nič sa neprenieslo")
        }
        Ok(_) if tyka_sa => match dalsie() {
            None => Some("karta s nastaveniami aplikácií sa nedá otvoriť – nič sa neprenieslo"),
            Some(x) => match x.priprav(&ine) {
                Ok(p) => {
                    plan = Some(p);
                    d = Some(x);
                    None
                }
                Err(v) => {
                    pridaj(&mut zaznam, &v);
                    Some("niektorá hodnota nemá správny tvar – nič sa neprenieslo")
                }
            },
        },
        Ok(_) => None,
    };
    // 2. tokeny, potom ďalšie (overenie a zápis)
    if let (None, Ok(zmeny)) = (chyba, &zmeny) {
        for z in zmeny {
            match uloz(z) {
                Ok(()) => zaznam.push(format!("zo súboru na karte – {}", z.popis())),
                Err(e) => {
                    zaznam.push(format!("zo súboru na karte – {} sa neuložil ({e})", z.popis()));
                    chyba = Some("uloženie v krabičke sa nepodarilo");
                }
            }
        }
        if let (Some(d), Some(mut p)) = (d.as_mut(), plan) {
            match d.over(&mut p) {
                Ok(()) => {
                    let v = d.zapis(p);
                    pridaj(&mut zaznam, &v);
                    if v.iter().any(|x| !x.stav.ok()) {
                        chyba = Some("niektorá hodnota sa neuložila");
                    }
                }
                Err(v) => {
                    pridaj(&mut zaznam, &v);
                    chyba = Some("niektorá hodnota sa neoverila – neuložila sa");
                }
            }
        }
    }
    let datum = cas_s.map(datum);
    match prepis_na_mieste(&p, &text_po_prenose(datum.as_deref(), chyba)) {
        Ok(()) => zaznam.push(format!("súbor {SUBOR_TOKENOV} prepísaný bez tokenov a hesiel")),
        Err(e) => zaznam.push(format!("súbor {SUBOR_TOKENOV} sa nedá prepísať ({:?})", e.kind())),
    }
    zaznam
}

// ---------------------------------------------------------------------------------------------------------------
// sekcie nastavení (spoločné pre stránku, aplikáciu a ovládač)
// ---------------------------------------------------------------------------------------------------------------

/// Druh poľa formulára (JSON `druh`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhPola {
    /// obyčajný text (H79: obec počasia, meno účtu IPTV, poradie jazykov …)
    Text,
    /// tajné (kľúč, token, heslo) – na stránke skryté, stav len maskou
    Tajne,
    /// adresa (bez medzier)
    Adresa,
}

impl DruhPola {
    fn kod(self) -> &'static str {
        match self {
            DruhPola::Text => "text",
            DruhPola::Tajne => "tajne",
            DruhPola::Adresa => "adresa",
        }
    }
}

/// Pole formulára so stavom (nikdy hodnota – len maska).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoleApi {
    pub id: &'static str,
    pub nazov: String,
    pub popis: String,
    pub druh: DruhPola,
    pub zadane: bool,
    /// „…abcd“ pri tajnom zadanom poli
    pub maska: Option<String>,
    /// id položky na odobratie (viac polí môže patriť jednej položke – adresa a token služby)
    pub odobrat: Option<&'static str>,
}

/// Sekcia formulára.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SekciaApi {
    pub id: &'static str,
    pub nazov: String,
    pub popis: String,
    pub polia: Vec<PoleApi>,
}

/// Zmeny z formulára: hodnoty podľa id poľa (prázdne = bez zmeny) a id položiek na odobratie. `Debug` bez hodnôt.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct ZiadostApi {
    pub hodnoty: Vec<(String, String)>,
    pub odobrat: Vec<String>,
}

impl std::fmt::Debug for ZiadostApi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let polia: Vec<&str> = self.hodnoty.iter().map(|(k, _)| k.as_str()).collect();
        write!(f, "ZiadostApi(polia {polia:?}, odobrať {:?})", self.odobrat)
    }
}

impl ZiadostApi {
    /// Neprázdna hodnota poľa.
    pub fn hodnota(&self, id: &str) -> Option<&str> {
        self.hodnoty.iter().rev().find(|(k, _)| k == id).map(|(_, v)| v.trim()).filter(|v| !v.is_empty())
    }

    pub fn odobrat(&self, id: &str) -> bool {
        self.odobrat.iter().any(|x| x == id)
    }

    /// Z JSON `{"hodnoty":{"id":"…"},"odobrat":["id"]}`; chyba = pevný text.
    pub fn z_json(j: &Json) -> Result<ZiadostApi, &'static str> {
        let mut z = ZiadostApi::default();
        match j.kluc("hodnoty") {
            Some(Json::Objekt(o)) => {
                for (k, v) in o {
                    let Some(t) = v.text() else { return Err("hodnota nie je text") };
                    z.hodnoty.push((k.clone(), t));
                }
            }
            None | Some(Json::Null) => {}
            Some(_) => return Err("hodnoty nie sú objekt"),
        }
        match j.kluc("odobrat") {
            Some(Json::Pole(p)) => {
                for v in p {
                    z.odobrat.push(v.text().ok_or("odobrať nie je text")?);
                }
            }
            None | Some(Json::Null) => {}
            Some(_) => return Err("odobrať nie je pole"),
        }
        Ok(z)
    }
}

/// Výsledok jedného poľa (položky) pri uložení.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StavPola {
    Ulozene,
    /// uložené, ale overiť sa nedalo (sieť, čas zo siete)
    UlozeneNeoverene,
    Odobrate,
    ZlyTvar,
    /// služba kľúč (token) odmietla
    Neplatne,
    ChybaUlozenia,
    /// chýba adresa služby (a žiadna uložená nie je)
    ChybaAdresa,
    /// chýba token služby (a žiadny uložený nie je)
    ChybaToken,
    /// nič sa nezadalo
    NicNaZmenu,
    /// H79: uložené – overenie tu nie je (tvar sedí; IPTV, jazyky, Wi-Fi)
    UlozeneBezOverenia,
    /// H79: server (doplnok) teraz neodpovedá – nič sa nezmenilo
    Nedostupne,
    /// H79: obec sa v zozname nenašla
    Nenajdene,
    /// H79: obec je vo viacerých krajoch
    Viacznacne,
    /// H79: chýba údaj, ktorý k tomuto poľu patrí (heslo k sieti, adresa k menu …)
    Chybajuce,
}

impl StavPola {
    fn kod(self) -> &'static str {
        match self {
            StavPola::Ulozene => "ulozene",
            StavPola::UlozeneNeoverene => "ulozene_neoverene",
            StavPola::Odobrate => "odobrate",
            StavPola::ZlyTvar => "zly_tvar",
            StavPola::Neplatne => "neplatne",
            StavPola::ChybaUlozenia => "chyba_ulozenia",
            StavPola::ChybaAdresa => "chyba_adresa",
            StavPola::ChybaToken => "chyba_token",
            StavPola::NicNaZmenu => "nic",
            StavPola::UlozeneBezOverenia => "ulozene_bez_overenia",
            StavPola::Nedostupne => "nedostupne",
            StavPola::Nenajdene => "nenajdene",
            StavPola::Viacznacne => "viacznacne",
            StavPola::Chybajuce => "chyba",
        }
    }

    pub(crate) fn ok(self) -> bool {
        matches!(
            self,
            StavPola::Ulozene
                | StavPola::UlozeneNeoverene
                | StavPola::Odobrate
                | StavPola::UlozeneBezOverenia
        )
    }
}

/// Výsledok poľa (id poľa alebo položky).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VysledokPola {
    pub id: &'static str,
    pub stav: StavPola,
}

/// **Nastavenia na stránke – rozšíriteľné po sekciách** (H69: S3, IPTV, počasie, doplnky …): sekcie so stavom polí
/// a uloženie zmien. `Err` = nič sa neuložilo (zlý tvar, neplatné); `Ok` = uložené (výsledky po poliach).
pub trait Nastavenia: Send {
    fn sekcie(&self, j: Jazyk) -> Vec<SekciaApi>;
    fn uloz(&mut self, z: &ZiadostApi) -> Result<Vec<VysledokPola>, Vec<VysledokPola>>;
}

/// Text v jazyku krabičky (cs, sk, en).
pub(crate) fn t3(j: Jazyk, cs: &str, sk: &str, en: &str) -> String {
    match j {
        Jazyk::Cs => cs,
        Jazyk::Sk => sk,
        Jazyk::En => en,
    }
    .to_string()
}

/// Správa k výsledku poľa (stránka, aplikácia).
pub fn text_vysledku(j: Jazyk, v: &VysledokPola) -> String {
    let co = match v.id {
        "tmdb" => t3(j, "Klíč TMDB", "Kľúč TMDB", "TMDB key"),
        "sledovanie" | "sledovanie_adresa" | "sledovanie_token" => {
            t3(j, "Služba sledování", "Služba sledovania", "Watch tracking service")
        }
        id => crate::nastavenia_krabicky::nazov_pola(j, id).unwrap_or_default(),
    };
    let s = match v.stav {
        StavPola::Ulozene => t3(j, "uloženo a ověřeno", "uložené a overené", "saved and verified"),
        StavPola::UlozeneNeoverene => t3(
            j,
            "uloženo (ověřit teď nešlo)",
            "uložené (overiť teraz nešlo)",
            "saved (could not verify now)",
        ),
        StavPola::Odobrate => t3(j, "odebráno", "odobraté", "removed"),
        StavPola::ZlyTvar => t3(j, "nemá správný tvar", "nemá správny tvar", "has the wrong format"),
        StavPola::Neplatne => {
            t3(j, "služba ho odmítla – neplatí", "služba ho odmietla – neplatí", "rejected – not valid")
        }
        StavPola::ChybaUlozenia => t3(j, "uložení se nepodařilo", "uloženie sa nepodarilo", "saving failed"),
        StavPola::ChybaAdresa => {
            t3(j, "chybí adresa služby", "chýba adresa služby", "service address is missing")
        }
        StavPola::ChybaToken => t3(j, "chybí token", "chýba token", "token is missing"),
        StavPola::NicNaZmenu => {
            return t3(j, "Nic jste nezadali.", "Nič ste nezadali.", "You did not enter anything.");
        }
        StavPola::UlozeneBezOverenia => t3(j, "uloženo", "uložené", "saved"),
        StavPola::Nedostupne => t3(
            j,
            "server teď neodpovídá – nic se nezměnilo",
            "server teraz neodpovedá – nič sa nezmenilo",
            "the server does not respond now – nothing changed",
        ),
        StavPola::Nenajdene => t3(
            j,
            "obec v seznamu není (Slovensko a Česko)",
            "obec v zozname nie je (Slovensko a Česko)",
            "town not in the list (Slovakia and Czechia)",
        ),
        StavPola::Viacznacne => t3(
            j,
            "obec je ve více krajích – připište kraj, např. „Belá, Žilinský“",
            "obec je vo viacerých krajoch – pripíšte kraj, napr. „Belá, Žilinský“",
            "the town is in several regions – add the region, e.g. “Belá, Žilinský”",
        ),
        StavPola::Chybajuce => t3(j, "chybí", "chýba", "missing"),
    };
    let s = match crate::nastavenia_krabicky::dodatok(j, v) {
        Some(d) => format!("{s} – {d}"),
        None => s,
    };
    if co.is_empty() { s } else { format!("{co}: {s}") }
}

/// Kľúč textu obrazovky C pri chybe (zadanie ovládačom): (pole 0 = kľúč TMDB / adresa, 1 = token; kľúč textu).
pub fn chyba_na_obrazovku(v: &VysledokPola) -> Option<(usize, &'static str)> {
    if v.stav.ok() {
        return None;
    }
    let token = usize::from(matches!(v.id, "sledovanie_token" | "sledovanie"));
    Some(match v.stav {
        StavPola::ZlyTvar if v.id == "tmdb" => (0, "nastavenia.api.chyba.tmdb_tvar"),
        StavPola::ZlyTvar if v.id == "sledovanie_adresa" => (0, "nastavenia.api.chyba.adresa_tvar"),
        StavPola::ZlyTvar | StavPola::ChybaToken => (1, "nastavenia.api.chyba.token_tvar"),
        StavPola::ChybaAdresa => (0, "nastavenia.api.chyba.adresa_tvar"),
        StavPola::Neplatne => (token, "nastavenia.api.chyba.neplatne"),
        _ => (token, "nastavenia.api.chyba.ulozenie"),
    })
}

/// Overenie – `Some(true)` platí, `Some(false)` odmietnuté, `None` = nevedno (sieť).
pub type Overenie = Option<bool>;
/// Overenie kľúča TMDB (kľúč).
pub type OverTmdb = Box<dyn FnMut(&str) -> Overenie + Send>;
/// Overenie služby (adresa, token).
pub type OverSluzbu = Box<dyn FnMut(&str, &str) -> Overenie + Send>;

/// **Sekcia API tokeny** – kľúč TMDB a služba sledovania; overenie a uloženie cez vlákno sledovania. Funkcie sú
/// vložené (v prevádzke [`TokenyKrabicky::v_prevadzke`], v skúškach bez siete a karty).
pub struct TokenyKrabicky {
    /// maskovaný stav a meno služby
    pub stav: Box<dyn Fn() -> crate::pozrete::StavTokenov + Send>,
    /// uložená adresa a token služby (zmena len jedného z nich)
    pub sluzba: Box<dyn Fn() -> Option<(String, String)> + Send>,
    pub over_tmdb: OverTmdb,
    pub over_sluzbu: OverSluzbu,
    pub uloz: Box<dyn FnMut(Zmena) -> Result<(), String> + Send>,
}

impl TokenyKrabicky {
    /// V procese TV: stav z vlákna sledovania, overenie cez sieť KLÍČA, uloženie vláknom sledovania.
    pub fn v_prevadzke() -> TokenyKrabicky {
        TokenyKrabicky {
            stav: Box::new(crate::pozrete::stav_tokenov),
            sluzba: Box::new(crate::pozrete::sluzba_v_krabicke),
            over_tmdb: Box::new(|k| {
                let mut st = crate::plagaty::StahovacSiete::default();
                crate::plagaty::over_kluc_tmdb_api(k, &mut st)
            }),
            over_sluzbu: Box::new(|a, t| match crate::pozrete::klient_siete(a, t).and_then(|mut k| k.ja()) {
                Ok(_) => Some(true),
                Err(e) if e.neprihlasene() || e.stav() == Some(403) => Some(false),
                Err(_) => None,
            }),
            uloz: Box::new(crate::pozrete::zmen_v_krabicke),
        }
    }
}

impl Nastavenia for TokenyKrabicky {
    fn sekcie(&self, j: Jazyk) -> Vec<SekciaApi> {
        let s = (self.stav)();
        let meno = s
            .meno_sluzby
            .clone()
            .unwrap_or_else(|| t3(j, "Služba sledování", "Služba sledovania", "Watch tracking service"));
        vec![SekciaApi {
            id: "api_tokeny",
            nazov: t3(j, "API tokeny", "API tokeny", "API tokens"),
            popis: t3(
                j,
                "Nepovinné. Prázdné pole = beze změny. Bez klíče vše funguje jako dosud.",
                "Nepovinné. Prázdne pole = bez zmeny. Bez kľúča všetko funguje ako doteraz.",
                "Optional. Empty field = no change. Everything works without a key as before.",
            ),
            polia: vec![
                PoleApi {
                    id: "tmdb",
                    nazov: t3(j, "Klíč TMDB", "Kľúč TMDB", "TMDB key"),
                    popis: t3(
                        j,
                        "Klíč API (32 znaků) nebo token pro čtení ze stránky themoviedb.org – Nastavení – API. Plakáty v češtině, slovenštině a angličtině.",
                        "Kľúč API (32 znakov) alebo token na čítanie zo stránky themoviedb.org – Nastavenia – API. Plagáty v češtine, slovenčine a angličtine.",
                        "API key (32 characters) or read access token from themoviedb.org – Settings – API. Posters in Czech, Slovak and English.",
                    ),
                    druh: DruhPola::Tajne,
                    zadane: s.tmdb.is_some(),
                    maska: s.tmdb.clone(),
                    odobrat: Some("tmdb"),
                },
                PoleApi {
                    id: "sledovanie_adresa",
                    nazov: format!("{meno} – {}", t3(j, "adresa", "adresa", "address")),
                    popis: t3(
                        j,
                        "Adresa, kterou vám dala služba (https:// nemusíte psát). Prázdné = ponechat uloženou.",
                        "Adresa, ktorú vám dala služba (https:// nemusíte písať). Prázdne = ponechať uloženú.",
                        "The address your service gave you (https:// is optional). Empty = keep the saved one.",
                    ),
                    druh: DruhPola::Adresa,
                    zadane: s.sluzba.is_some(),
                    maska: None,
                    odobrat: Some("sledovanie"),
                },
                PoleApi {
                    id: "sledovanie_token",
                    nazov: format!("{meno} – {}", t3(j, "osobní token", "osobný token", "personal token")),
                    popis: t3(
                        j,
                        "Token si vytvoříte na stránce služby. Prázdné = ponechat uložený.",
                        "Token si vytvoríte na stránke služby. Prázdne = ponechať uložený.",
                        "Create the token on the service's website. Empty = keep the saved one.",
                    ),
                    druh: DruhPola::Tajne,
                    zadane: s.sluzba.is_some(),
                    maska: s.sluzba.clone(),
                    odobrat: Some("sledovanie"),
                },
            ],
        }]
    }

    fn uloz(&mut self, z: &ZiadostApi) -> Result<Vec<VysledokPola>, Vec<VysledokPola>> {
        let mut vysledky = Vec::new();
        let mut zmeny: Vec<(&'static str, Zmena, StavPola)> = Vec::new();
        // 1. tvar (bez siete)
        let mut tmdb = None;
        if z.odobrat("tmdb") {
            zmeny.push(("tmdb", Zmena::Tmdb(None), StavPola::Odobrate));
        } else if let Some(k) = z.hodnota("tmdb") {
            match ks::over_kluc_tmdb(k) {
                Ok(k) => tmdb = Some(k),
                Err(_) => vysledky.push(VysledokPola { id: "tmdb", stav: StavPola::ZlyTvar }),
            }
        }
        let mut sluzba = None;
        if z.odobrat("sledovanie") {
            zmeny.push(("sledovanie", Zmena::Sluzba(None), StavPola::Odobrate));
        } else if z.hodnota("sledovanie_adresa").is_some() || z.hodnota("sledovanie_token").is_some() {
            let ulozena = (self.sluzba)();
            let a =
                z.hodnota("sledovanie_adresa").map(str::to_string).or(ulozena.as_ref().map(|u| u.0.clone()));
            let t = z.hodnota("sledovanie_token").map(str::to_string).or(ulozena.map(|u| u.1));
            match (a, t) {
                (None, _) => {
                    vysledky.push(VysledokPola { id: "sledovanie_adresa", stav: StavPola::ChybaAdresa })
                }
                (_, None) => {
                    vysledky.push(VysledokPola { id: "sledovanie_token", stav: StavPola::ChybaToken })
                }
                (Some(a), Some(t)) => match (ks::over_adresu(&a), ks::over_token(&t)) {
                    (Ok(a), Ok(t)) => sluzba = Some((a, t)),
                    (Err(_), _) => {
                        vysledky.push(VysledokPola { id: "sledovanie_adresa", stav: StavPola::ZlyTvar })
                    }
                    (_, Err(_)) => {
                        vysledky.push(VysledokPola { id: "sledovanie_token", stav: StavPola::ZlyTvar })
                    }
                },
            }
        }
        if !vysledky.is_empty() {
            return Err(vysledky);
        }
        // 2. overenie (jedna otázka na každé)
        if let Some(k) = tmdb {
            match (self.over_tmdb)(k.odhal()) {
                Some(false) => vysledky.push(VysledokPola { id: "tmdb", stav: StavPola::Neplatne }),
                o => zmeny.push((
                    "tmdb",
                    Zmena::Tmdb(Some(k)),
                    if o.is_some() { StavPola::Ulozene } else { StavPola::UlozeneNeoverene },
                )),
            }
        }
        if let Some((a, t)) = sluzba {
            match (self.over_sluzbu)(a.odhal(), t.odhal()) {
                Some(false) => vysledky.push(VysledokPola { id: "sledovanie", stav: StavPola::Neplatne }),
                o => zmeny.push((
                    "sledovanie",
                    Zmena::Sluzba(Some((a, t))),
                    if o.is_some() { StavPola::Ulozene } else { StavPola::UlozeneNeoverene },
                )),
            }
        }
        if !vysledky.is_empty() {
            return Err(vysledky);
        }
        if zmeny.is_empty() {
            return Err(vec![VysledokPola { id: "", stav: StavPola::NicNaZmenu }]);
        }
        // 3. uloženie
        for (id, zmena, stav) in zmeny {
            let stav = match (self.uloz)(zmena) {
                Ok(()) => stav,
                Err(_) => StavPola::ChybaUlozenia,
            };
            vysledky.push(VysledokPola { id, stav });
        }
        Ok(vysledky)
    }
}

/// Zadanie ovládačom (obrazovka C) → žiadosť ako zo stránky.
pub fn ziadost_z_obrazovky(z: &orchidea_tv::api_tokeny::ZadaneApi) -> ZiadostApi {
    use orchidea_tv::api_tokeny::ZadaneApi;
    let hodnoty = match z {
        ZadaneApi::Tmdb(k) => vec![("tmdb".to_string(), k.clone())],
        ZadaneApi::Sledovanie { adresa, token } => vec![
            ("sledovanie_adresa".to_string(), adresa.clone()),
            ("sledovanie_token".to_string(), token.clone()),
        ],
    };
    ZiadostApi { hodnoty, odobrat: Vec::new() }
}

// ---------------------------------------------------------------------------------------------------------------
// jednorazový kód a domáca sieť
// ---------------------------------------------------------------------------------------------------------------

/// Jednorazový 6-miestny kód s platnosťou. `Debug` ho nevypíše.
#[derive(Clone)]
pub struct Kod {
    text: String,
    plati_do: Instant,
}

impl std::fmt::Debug for Kod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Kod(…)")
    }
}

impl Kod {
    /// Nový náhodný kód (`/dev/urandom`, rovnomerne 000000–999999) platný `platnost`.
    pub fn novy(platnost: Duration) -> io::Result<Kod> {
        let mut f = std::fs::File::open("/dev/urandom")?;
        loop {
            let mut b = [0u8; 4];
            f.read_exact(&mut b)?;
            let n = u32::from_le_bytes(b);
            // bez skreslenia: len pod násobkom 10^6
            if n < 4_294_000_000 {
                return Ok(Kod::pevny(&format!("{:06}", n % 1_000_000), platnost));
            }
        }
    }

    /// Kód s daným textom (skúšky).
    pub fn pevny(text: &str, platnost: Duration) -> Kod {
        Kod { text: text.to_string(), plati_do: Instant::now() + platnost }
    }

    /// Na obrazovku: „123 456“.
    pub fn na_obrazovku(&self) -> String {
        let (a, b) = self.text.split_at(self.text.len().min(3));
        format!("{a} {b}")
    }

    /// Čas do konca platnosti.
    pub fn zostava(&self, teraz: Instant) -> Duration {
        self.plati_do.saturating_duration_since(teraz)
    }

    /// Celé minúty do konca platnosti (nahor).
    pub fn zostava_min(&self, teraz: Instant) -> u32 {
        (self.plati_do.saturating_duration_since(teraz).as_secs().div_ceil(60)) as u32
    }

    pub fn vyprsal(&self, teraz: Instant) -> bool {
        teraz >= self.plati_do
    }

    /// Porovnanie v stálom čase (medzery a pomlčky v zadanom sa ignorujú).
    fn sedi(&self, zadany: &str) -> bool {
        let z: Vec<u8> = zadany.bytes().filter(|b| b.is_ascii_digit()).collect();
        let k = self.text.as_bytes();
        if z.len() != k.len() {
            return false;
        }
        z.iter().zip(k).fold(0u8, |a, (x, y)| a | (x ^ y)) == 0
    }
}

/// Adresa z domácej siete: súkromná IPv4 (RFC 1918), link-local, loopback; IPv6 link-local, ULA, loopback.
pub fn je_lan(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => a.is_private() || a.is_link_local() || a.is_loopback(),
        IpAddr::V6(a) => {
            let s = a.segments()[0];
            a.is_loopback()
                || (s & 0xffc0) == 0xfe80
                || (s & 0xfe00) == 0xfc00
                || a.to_ipv4_mapped().is_some_and(|v| je_lan(IpAddr::V4(v)))
        }
    }
}

/// Meno hostiteľa v žiadosti: adresa IP (aj `[v6]`) alebo meno `.local`/`localhost` – iné meno (DNS rebinding) nie.
fn hostitel_povoleny(host: &str) -> bool {
    let h = host.trim();
    let bez_portu = if let Some(z) = h.strip_prefix('[') {
        return z.split_once(']').is_some_and(|(a, _)| a.parse::<std::net::Ipv6Addr>().is_ok());
    } else {
        h.rsplit_once(':').map_or(h, |(a, p)| if p.bytes().all(|b| b.is_ascii_digit()) { a } else { h })
    };
    let m = bez_portu.to_ascii_lowercase();
    m.parse::<Ipv4Addr>().is_ok() || m == "localhost" || (m.ends_with(".local") && m.len() > 6)
}

// ---------------------------------------------------------------------------------------------------------------
// server HTTP (len počas obrazovky spárovania)
// ---------------------------------------------------------------------------------------------------------------

/// Udalosť servera pre obrazovku TV.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UdalostServera {
    /// prišli zmeny so správnym kódom – overujú sa
    Prijate,
    /// uložené – server sa vypol; popisy zmien bez obsahu
    Ulozene,
    /// zmeny neprijaté (zlý tvar, neplatné) – stránka ukáže prečo, server beží ďalej
    Odmietnute,
    /// nesprávny kód – zostáva pokusov
    ZlyKod(u32),
    /// priveľa nesprávnych kódov – server sa vypol
    Zablokovane,
    /// kód vypršal – server sa vypol
    Vyprsal,
}

/// Nastavenie servera.
#[derive(Debug, Clone)]
pub struct NastavenieServera {
    /// porty HTTP v poradí (prvý voľný; 0 = ľubovoľný – skúšky)
    pub porty: Vec<u16>,
    /// port objavenia UDP (`None` = bez objavenia)
    pub port_objavenia: Option<u16>,
    /// meno krabičky (objavenie, stránka)
    pub meno: String,
    pub jazyk: Jazyk,
}

/// Bežiaci server – pri zániku sa vypne.
#[derive(Debug)]
pub struct ServerNastaveni {
    port: u16,
    port_objavenia: Option<u16>,
    stop: Arc<AtomicBool>,
    /// čakanie vlákien už zobudené (raz)
    zobudene: bool,
    vlakno: Option<std::thread::JoinHandle<()>>,
}

impl ServerNastaveni {
    /// Port HTTP, na ktorom server počúva.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Port objavenia UDP (ak beží).
    pub fn port_objavenia(&self) -> Option<u16> {
        self.port_objavenia
    }

    /// Beží ešte? (po uložení, zablokovaní alebo vypršaní sa vypne sám)
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn bezi(&self) -> bool {
        !self.stop.load(Ordering::SeqCst)
    }

    /// Vypne server (zobudí čakanie na spojenie aj na objavenie – aj keď sa server vypol sám); nečaká na dokončenie
    /// pomalého spojenia.
    pub fn zastav(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if std::mem::replace(&mut self.zobudene, true) {
            return;
        }
        let _ = TcpStream::connect_timeout(
            &SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)),
            Duration::from_secs(1),
        );
        if let (Some(p), Ok(u)) = (self.port_objavenia, UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))) {
            let _ = u.send_to(b"stop", (Ipv4Addr::LOCALHOST, p));
        }
    }

    /// Vypne a počká na vlákno (skúšky).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn zastav_a_pockaj(mut self) {
        self.zastav();
        if let Some(v) = self.vlakno.take() {
            let _ = v.join();
        }
    }
}

impl Drop for ServerNastaveni {
    fn drop(&mut self) {
        self.zastav();
    }
}

/// Stav obsluhy (vlákno servera).
struct Obsluha {
    kod: Kod,
    zlych: u32,
    nastavenia: Box<dyn Nastavenia>,
    ns: NastavenieServera,
    posli: Box<dyn Fn(UdalostServera) + Send>,
}

/// Odpoveď HTTP.
struct Odpoved {
    stav: u16,
    druh: &'static str,
    telo: Vec<u8>,
}

impl Odpoved {
    fn json(stav: u16, j: Json) -> Odpoved {
        Odpoved { stav, druh: "application/json; charset=utf-8", telo: j.zapis().into_bytes() }
    }

    fn chyba(stav: u16, kod: &str) -> Odpoved {
        Odpoved::json(
            stav,
            Json::Objekt(vec![("api".into(), Json::from(VERZIA_API)), ("chyba".into(), Json::from(kod))]),
        )
    }
}

fn dovod(stav: u16) -> &'static str {
    match stav {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        410 => "Gone",
        413 => "Content Too Large",
        421 => "Misdirected Request",
        422 => "Unprocessable Content",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        _ => "Error",
    }
}

fn posli_odpoved(s: &mut TcpStream, o: &Odpoved) {
    let h = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n\
         Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; \
         connect-src 'self'; form-action 'none'; frame-ancestors 'none'\r\n\r\n",
        o.stav,
        dovod(o.stav),
        o.druh,
        o.telo.len()
    );
    let _ = s.write_all(h.as_bytes());
    let _ = s.write_all(&o.telo);
    let _ = s.flush();
}

/// Žiadosť HTTP (len to, čo server potrebuje).
#[derive(Debug, Default)]
struct Ziadost {
    metoda: String,
    cesta: String,
    host: Option<String>,
    kod: Option<String>,
    dlzka: Option<usize>,
    /// bajty tela, ktoré prišli s hlavičkou
    zaciatok_tela: Vec<u8>,
}

/// Prečíta hlavičku žiadosti (najviac [`NAJVIAC_HLAVICKA`]); chyba = stav HTTP.
fn citaj_hlavicku(s: &mut impl Read) -> Result<Ziadost, u16> {
    let mut b = Vec::with_capacity(1024);
    let mut kus = [0u8; 1024];
    let koniec = loop {
        if let Some(i) = b.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if b.len() > NAJVIAC_HLAVICKA {
            return Err(431);
        }
        let n = s.read(&mut kus).map_err(|_| 400u16)?;
        if n == 0 {
            return Err(400);
        }
        b.extend_from_slice(&kus[..n]);
    };
    if koniec > NAJVIAC_HLAVICKA {
        return Err(431);
    }
    let hlavicka = std::str::from_utf8(&b[..koniec]).map_err(|_| 400u16)?;
    let mut riadky = hlavicka.split("\r\n");
    let mut prvy = riadky.next().unwrap_or("").split(' ');
    let (metoda, cesta, verzia) =
        (prvy.next().unwrap_or(""), prvy.next().unwrap_or(""), prvy.next().unwrap_or(""));
    if metoda.is_empty() || !cesta.starts_with('/') || !verzia.starts_with("HTTP/1.") {
        return Err(400);
    }
    let mut z = Ziadost { metoda: metoda.into(), cesta: cesta.into(), ..Ziadost::default() };
    for r in riadky {
        let Some((k, v)) = r.split_once(':') else { return Err(400) };
        let v = v.trim();
        match k.trim().to_ascii_lowercase().as_str() {
            "host" => z.host = Some(v.into()),
            HLAVICKA_KODU => z.kod = Some(v.into()),
            "content-length" => z.dlzka = Some(v.parse().map_err(|_| 400u16)?),
            "transfer-encoding" => return Err(400),
            _ => {}
        }
    }
    z.zaciatok_tela = b[koniec + 4..].to_vec();
    Ok(z)
}

/// Dočíta telo (najviac [`NAJVIAC_TELO`]).
fn citaj_telo(s: &mut impl Read, z: &Ziadost) -> Result<Vec<u8>, u16> {
    let n = z.dlzka.ok_or(400u16)?;
    if n > NAJVIAC_TELO {
        return Err(413);
    }
    let mut b = z.zaciatok_tela.clone();
    b.truncate(n);
    let mut kus = vec![0u8; n - b.len()];
    s.read_exact(&mut kus).map_err(|_| 400u16)?;
    b.extend_from_slice(&kus);
    Ok(b)
}

/// Čo po obslúžení spojenia.
#[derive(Debug, PartialEq, Eq)]
enum Potom {
    Dalej,
    Koniec,
}

impl Obsluha {
    /// Platný kód? Inak odpoveď a či skončiť.
    fn over_kod(&mut self, z: &Ziadost) -> Result<(), (Odpoved, Potom)> {
        if self.kod.vyprsal(Instant::now()) {
            (self.posli)(UdalostServera::Vyprsal);
            return Err((Odpoved::chyba(410, "vyprsal"), Potom::Koniec));
        }
        match z.kod.as_deref() {
            Some(k) if self.kod.sedi(k) => Ok(()),
            Some(_) => {
                self.zlych += 1;
                if self.zlych >= NAJVIAC_ZLYCH_KODOV {
                    (self.posli)(UdalostServera::Zablokovane);
                    return Err((Odpoved::chyba(429, "privela_pokusov"), Potom::Koniec));
                }
                let zostava = NAJVIAC_ZLYCH_KODOV - self.zlych;
                (self.posli)(UdalostServera::ZlyKod(zostava));
                let j = Json::Objekt(vec![
                    ("api".into(), Json::from(VERZIA_API)),
                    ("chyba".into(), Json::from("kod")),
                    ("zostava_pokusov".into(), Json::from(zostava)),
                ]);
                Err((Odpoved::json(401, j), Potom::Dalej))
            }
            None => Err((Odpoved::chyba(401, "kod"), Potom::Dalej)),
        }
    }

    fn json_sekcii(&self) -> Json {
        let j = self.ns.jazyk;
        let sekcie = self
            .nastavenia
            .sekcie(j)
            .into_iter()
            .map(|s| {
                let polia = s
                    .polia
                    .into_iter()
                    .map(|p| {
                        Json::Objekt(vec![
                            ("id".into(), Json::from(p.id)),
                            ("nazov".into(), Json::from(p.nazov)),
                            ("popis".into(), Json::from(p.popis)),
                            ("druh".into(), Json::from(p.druh.kod())),
                            ("zadane".into(), Json::from(p.zadane)),
                            ("maska".into(), p.maska.map_or(Json::Null, Json::from)),
                            ("odobrat".into(), p.odobrat.map_or(Json::Null, Json::from)),
                        ])
                    })
                    .collect();
                Json::Objekt(vec![
                    ("id".into(), Json::from(s.id)),
                    ("nazov".into(), Json::from(s.nazov)),
                    ("popis".into(), Json::from(s.popis)),
                    ("polia".into(), Json::Pole(polia)),
                ])
            })
            .collect();
        Json::Objekt(vec![
            ("api".into(), Json::from(VERZIA_API)),
            ("krabicka".into(), Json::from(self.ns.meno.as_str())),
            ("jazyk".into(), Json::from(j.kod())),
            (
                "plati_s".into(),
                Json::from(self.kod.plati_do.saturating_duration_since(Instant::now()).as_secs()),
            ),
            ("sekcie".into(), Json::Pole(sekcie)),
        ])
    }

    fn json_vysledkov(&self, ulozene: bool, v: &[VysledokPola]) -> Json {
        let j = self.ns.jazyk;
        Json::Objekt(vec![
            ("api".into(), Json::from(VERZIA_API)),
            ("ulozene".into(), Json::from(ulozene)),
            (
                "vysledky".into(),
                Json::Pole(
                    v.iter()
                        .map(|x| {
                            Json::Objekt(vec![
                                ("id".into(), Json::from(x.id)),
                                ("stav".into(), Json::from(x.stav.kod())),
                                ("ok".into(), Json::from(x.stav.ok())),
                                ("sprava".into(), Json::from(text_vysledku(j, x))),
                            ])
                        })
                        .collect(),
                ),
            ),
        ])
    }

    /// Obslúži jedno spojenie.
    fn obsluz(&mut self, s: &mut TcpStream) -> Potom {
        let z = match citaj_hlavicku(s) {
            Ok(z) => z,
            Err(stav) => {
                posli_odpoved(s, &Odpoved::chyba(stav, "ziadost"));
                return Potom::Dalej;
            }
        };
        if !z.host.as_deref().is_some_and(hostitel_povoleny) {
            posli_odpoved(s, &Odpoved::chyba(421, "hostitel"));
            return Potom::Dalej;
        }
        let cesta = z.cesta.split('?').next().unwrap_or("");
        let (odpoved, potom) = match (z.metoda.as_str(), cesta) {
            ("GET", "/" | "/index.html") => (
                Odpoved {
                    stav: 200,
                    druh: "text/html; charset=utf-8",
                    telo: stranka(self.ns.jazyk).into_bytes(),
                },
                Potom::Dalej,
            ),
            ("GET", "/api/nastavenia") => match self.over_kod(&z) {
                Ok(()) => (Odpoved::json(200, self.json_sekcii()), Potom::Dalej),
                Err(x) => x,
            },
            // telo sa dočíta pred overením kódu (odpoveď nesmie prísť pred koncom žiadosti – inak RST)
            ("POST", "/api/nastavenia") => match citaj_telo(s, &z) {
                Err(stav) => {
                    (Odpoved::chyba(stav, if stav == 413 { "velke" } else { "ziadost" }), Potom::Dalej)
                }
                Ok(b) => match self.over_kod(&z) {
                    Err(x) => x,
                    Ok(()) => match orchidea_media::json::rozober(&b).ok().map(|j| ZiadostApi::z_json(&j)) {
                        Some(Ok(ziadost)) => {
                            (self.posli)(UdalostServera::Prijate);
                            match self.nastavenia.uloz(&ziadost) {
                                Ok(v) => {
                                    (self.posli)(UdalostServera::Ulozene);
                                    (Odpoved::json(200, self.json_vysledkov(true, &v)), Potom::Koniec)
                                }
                                Err(v) => {
                                    (self.posli)(UdalostServera::Odmietnute);
                                    (Odpoved::json(422, self.json_vysledkov(false, &v)), Potom::Dalej)
                                }
                            }
                        }
                        _ => (Odpoved::chyba(400, "json"), Potom::Dalej),
                    },
                },
            },
            (_, "/" | "/index.html" | "/api/nastavenia") => (Odpoved::chyba(405, "metoda"), Potom::Dalej),
            _ => (Odpoved::chyba(404, "cesta"), Potom::Dalej),
        };
        posli_odpoved(s, &odpoved);
        potom
    }
}

/// **Spustí server nastavení** (HTTP na prvom voľnom z `ns.porty`, objavenie UDP) – vlákno s najnižšou prioritou;
/// udalosti pre obrazovku cez `posli`. Server skončí po uložení, priveľa zlých kódoch, vypršaní kódu (pri ďalšej
/// žiadosti) alebo [`ServerNastaveni::zastav`] (obrazovka zavretá, lehota 10 min – stráži hostiteľ).
pub fn spusti(
    ns: NastavenieServera,
    kod: Kod,
    nastavenia: Box<dyn Nastavenia>,
    posli: Box<dyn Fn(UdalostServera) + Send>,
) -> io::Result<ServerNastaveni> {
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
    // objavenie v sieti (nepovinné – obsadený port nevadí)
    let port_objavenia = ns.port_objavenia.and_then(|p| {
        let u = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, p)).ok()?;
        let p = u.local_addr().ok()?.port();
        let odpoved = Json::Objekt(vec![
            ("api".into(), Json::from(VERZIA_API)),
            ("sluzba".into(), Json::from("orchidea-nastavenia")),
            ("meno".into(), Json::from(ns.meno.as_str())),
            ("port".into(), Json::from(u32::from(port))),
        ])
        .zapis();
        let stop = stop.clone();
        std::thread::Builder::new()
            .name("objavenie".into())
            .spawn(move || {
                let _ = crate::sys::nizka_priorita();
                // poistka: aj bez zobudenia sa raz za 30 s pozrie, či má skončiť
                let _ = u.set_read_timeout(Some(Duration::from_secs(30)));
                let mut b = [0u8; 64];
                loop {
                    match u.recv_from(&mut b) {
                        _ if stop.load(Ordering::SeqCst) => break,
                        Ok((n, od)) => {
                            if je_lan(od.ip()) && b[..n].trim_ascii() == ZIADOST_OBJAVENIA {
                                let _ = u.send_to(odpoved.as_bytes(), od);
                            }
                        }
                        Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                        }
                        Err(_) => break,
                    }
                }
            })
            .ok()?;
        Some(p)
    });
    let mut o = Obsluha { kod, zlych: 0, nastavenia, ns, posli };
    let stop2 = stop.clone();
    let vlakno = std::thread::Builder::new().name("nastavenia-siet".into()).spawn(move || {
        let _ = crate::sys::nizka_priorita();
        for spojenie in listener.incoming() {
            if stop2.load(Ordering::SeqCst) {
                break;
            }
            let Ok(mut s) = spojenie else { continue };
            let lan = s.peer_addr().is_ok_and(|a| je_lan(a.ip()));
            let _ = s.set_read_timeout(Some(LEHOTA_SPOJENIA));
            let _ = s.set_write_timeout(Some(LEHOTA_SPOJENIA));
            if !lan {
                posli_odpoved(&mut s, &Odpoved::chyba(403, "len_domaca_siet"));
                continue;
            }
            if o.obsluz(&mut s) == Potom::Koniec {
                break;
            }
        }
        stop2.store(true, Ordering::SeqCst);
    })?;
    Ok(ServerNastaveni { port, port_objavenia, stop, zobudene: false, vlakno: Some(vlakno) })
}

/// Adresa na obrazovku: `http://192.168.1.23` (port len, keď nie je 80).
pub fn adresa_na_obrazovku(ip: Ipv4Addr, port: u16) -> String {
    if port == 80 { format!("http://{ip}") } else { format!("http://{ip}:{port}") }
}

/// Cesta k súboru tokenov v priečinku (skúšky).
#[cfg_attr(not(test), allow(dead_code))]
fn cesta_suboru(d: &Path) -> PathBuf {
    d.join(SUBOR_TOKENOV)
}

// ---------------------------------------------------------------------------------------------------------------
// stránka (prehliadač – to isté JSON API ako aplikácia)
// ---------------------------------------------------------------------------------------------------------------

/// Texty stránky: nadpis, kód, pokračovať, uložiť, uložené, zadaný, nezadaný, odobrať, chyby (kód, vypršal, priveľa,
/// sieť, hostiteľ).
fn texty_stranky(j: Jazyk) -> [&'static str; 14] {
    match j {
        Jazyk::Cs => [
            "Nastavení krabičky ORCHIDEA",
            "Kód z televizoru (6 číslic)",
            "Pokračovat",
            "Uložit",
            "Uloženo. Krabička vypnula tuto stránku – můžete ji zavřít.",
            "zadaný",
            "nezadaný",
            "odebrat",
            "Nesprávný kód.",
            "Kód vypršel – na televizoru zvolte Nový kód.",
            "Příliš mnoho pokusů – na televizoru zvolte Nový kód.",
            "Krabička neodpovídá. Je obrazovka na televizoru otevřená?",
            "Zbývá pokusů: ",
            "Prázdné pole = beze změny.",
        ],
        Jazyk::Sk => [
            "Nastavenia krabičky ORCHIDEA",
            "Kód z televízora (6 číslic)",
            "Pokračovať",
            "Uložiť",
            "Uložené. Krabička túto stránku vypla – môžete ju zavrieť.",
            "zadaný",
            "nezadaný",
            "odobrať",
            "Nesprávny kód.",
            "Kód vypršal – na televízore zvoľte Nový kód.",
            "Priveľa pokusov – na televízore zvoľte Nový kód.",
            "Krabička neodpovedá. Je obrazovka na televízore otvorená?",
            "Zostáva pokusov: ",
            "Prázdne pole = bez zmeny.",
        ],
        Jazyk::En => [
            "ORCHIDEA box settings",
            "Code from the TV (6 digits)",
            "Continue",
            "Save",
            "Saved. The box has closed this page – you can close it.",
            "set",
            "not set",
            "remove",
            "Wrong code.",
            "The code has expired – choose New code on the TV.",
            "Too many attempts – choose New code on the TV.",
            "The box does not respond. Is the screen on the TV open?",
            "Attempts left: ",
            "Empty field = no change.",
        ],
    }
}

/// Reťazec do JavaScriptu (JSON – bezpečný aj pre `</script>`).
fn js_text(t: &str) -> String {
    Json::from(t).zapis().replace('<', "\\u003c")
}

/// **Stránka nastavení** (jazyk krabičky) – volá JSON API `/api/nastavenia` s kódom v hlavičke `X-Orchidea-Kod`;
/// údaje zo servera vkladá len cez `textContent` (nie ako HTML).
pub fn stranka(j: Jazyk) -> String {
    let t = texty_stranky(j);
    let tx: Vec<String> = t.iter().map(|x| js_text(x)).collect();
    format!(
        r#"<!DOCTYPE html>
<html lang="{lang}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="referrer" content="no-referrer"><title>{nadpis}</title>
<style>
body{{font-family:system-ui,sans-serif;margin:0;background:#101418;color:#eef2f5}}
main{{max-width:40rem;margin:0 auto;padding:1.2rem}}
h1{{font-size:1.4rem}} h2{{font-size:1.15rem;margin-top:1.6rem}}
label{{display:block;margin:1rem 0 .3rem;font-weight:600}}
input[type=text],input[type=password]{{width:100%;box-sizing:border-box;font-size:1.1rem;padding:.6rem;border-radius:.4rem;border:1px solid #6b7785;background:#1b2229;color:#eef2f5}}
button{{margin-top:1.2rem;font-size:1.1rem;padding:.7rem 1.4rem;border:0;border-radius:.5rem;background:#4f8cff;color:#fff}}
.popis{{font-size:.9rem;color:#b9c3cc;margin:.2rem 0}} .stav{{font-size:.9rem;color:#9fd29f}}
.chyba{{color:#ff9a8a}} .ok{{color:#9fd29f}} .odobrat{{font-weight:400;font-size:.95rem}}
</style></head><body><main>
<h1>{nadpis}</h1><p id="krabicka" class="popis"></p>
<section id="krok1"><label for="kod">{kod}</label>
<input type="text" id="kod" inputmode="numeric" autocomplete="one-time-code" maxlength="7" autofocus>
<button id="dalej" type="button">{dalej}</button><p id="chyba1" class="chyba"></p></section>
<form id="formular" hidden><p class="popis">{prazdne}</p><div id="sekcie"></div>
<button type="submit">{ulozit}</button><div id="vysledky"></div></form>
<p id="hotovo" class="ok" hidden></p>
</main><script>
"use strict";
const T={{ulozene:{t4},zadany:{t5},nezadany:{t6},odobrat:{t7},kod:{t8},vyprsal:{t9},privela_pokusov:{t10},siet:{t11},zostava:{t12}}};
let kod="";
const $=id=>document.getElementById(id);
function el(tag,cls,text){{const e=document.createElement(tag);if(cls)e.className=cls;if(text!==undefined)e.textContent=text;return e;}}
async function api(metoda,telo){{
 try{{const r=await fetch("/api/nastavenia",{{method:metoda,cache:"no-store",headers:{{"X-Orchidea-Kod":kod,"Content-Type":"application/json"}},body:telo?JSON.stringify(telo):undefined}});
 let j={{}};try{{j=await r.json();}}catch(e){{}}return [r.status,j];}}catch(e){{return [0,{{chyba:"siet"}}];}}
}}
function chybaKodu(j){{let s=T[j.chyba]||T.siet;if(j.zostava_pokusov!==undefined)s+=" "+T.zostava+j.zostava_pokusov;return s;}}
$("dalej").onclick=async()=>{{
 kod=$("kod").value.replace(/\D/g,"");const [s,j]=await api("GET");
 if(s!==200){{$("chyba1").textContent=chybaKodu(j);return;}}
 $("krabicka").textContent=j.krabicka||"";const box=$("sekcie");box.textContent="";
 for(const sek of j.sekcie||[]){{
  box.appendChild(el("h2","",sek.nazov));if(sek.popis)box.appendChild(el("p","popis",sek.popis));
  const odobratie={{}};
  for(const p of sek.polia||[]){{
   const l=el("label","",p.nazov);l.htmlFor="p_"+p.id;box.appendChild(l);
   const i=el("input");i.type=p.druh==="tajne"?"password":"text";i.id="p_"+p.id;i.dataset.id=p.id;
   i.autocomplete="off";i.spellcheck=false;i.setAttribute("autocapitalize","off");box.appendChild(i);
   box.appendChild(el("p","stav",p.zadane?(T.zadany+(p.maska?" ("+p.maska+")":"")):T.nezadany));
   if(p.popis)box.appendChild(el("p","popis",p.popis));
   if(p.odobrat&&p.zadane)odobratie[p.odobrat]=p.nazov;
  }}
  for(const id in odobratie){{
   const l=el("label","odobrat");const c=el("input");c.type="checkbox";c.dataset.odobrat=id;
   l.appendChild(c);l.appendChild(document.createTextNode(" "+T.odobrat+": "+odobratie[id]));box.appendChild(l);
  }}
 }}
 $("krok1").hidden=true;$("formular").hidden=false;
}};
$("formular").onsubmit=async e=>{{
 e.preventDefault();const hodnoty={{}},odobrat=[];
 for(const i of document.querySelectorAll("input[data-id]"))if(i.value.trim())hodnoty[i.dataset.id]=i.value.trim();
 for(const c of document.querySelectorAll("input[data-odobrat]"))if(c.checked)odobrat.push(c.dataset.odobrat);
 const [s,j]=await api("POST",{{hodnoty,odobrat}});const v=$("vysledky");v.textContent="";
 for(const x of j.vysledky||[])v.appendChild(el("p",x.ok?"ok":"chyba",x.sprava));
 if(s===200&&j.ulozene){{$("formular").hidden=true;$("hotovo").hidden=false;$("hotovo").textContent=T.ulozene;
  for(const x of j.vysledky||[])$("hotovo").appendChild(el("p",x.ok?"ok":"chyba",x.sprava));
  for(const i of document.querySelectorAll("input"))i.value="";}}
 else if(!j.vysledky)v.appendChild(el("p","chyba",chybaKodu(j)));
}};
</script></body></html>
"#,
        lang = j.kod(),
        nadpis = t[0],
        kod = t[1],
        dalej = t[2],
        ulozit = t[3],
        prazdne = t[13],
        t4 = tx[4],
        t5 = tx[5],
        t6 = tx[6],
        t7 = tx[7],
        t8 = tx[8],
        t9 = tx[9],
        t10 = tx[10],
        t11 = tx[11],
        t12 = tx[12],
    )
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::sync::Mutex;

    const KLUC: &str = "0123456789abcdef0123456789abcdef";
    const TOKEN: &str = "tajny-token-1234567890";

    fn docasny(meno: &str) -> PathBuf {
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = std::env::temp_dir().join(format!("klic-h68-{meno}-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn subor_rozbor_a_chyby_bez_obsahu() {
        assert_eq!(rozober_subor(&vzor_suboru()).unwrap(), Vec::new(), "vzor nič nemení");
        let z = rozober_subor(&format!(
            "\u{feff}# x\r\nTMDB = {KLUC}\r\nsledovanie_adresa=sluzba.example\nsledovanie_token={TOKEN}\n"
        ))
        .unwrap();
        assert_eq!(z.len(), 2);
        assert_eq!(z[0], Zmena::Tmdb(ks::over_kluc_tmdb(KLUC).ok()));
        assert!(
            matches!(&z[1], Zmena::Sluzba(Some((a, t))) if a.odhal() == "https://sluzba.example" && t.odhal() == TOKEN)
        );
        assert_eq!(
            rozober_subor("tmdb=odobrat\nsledovanie_token=Odobrať\n").unwrap(),
            vec![Zmena::Tmdb(None), Zmena::Sluzba(None)]
        );
        for zly in [
            format!("tmdb={TOKEN}"),
            format!("sledovanie_token={TOKEN}"),
            "sledovanie_adresa=a b\nsledovanie_token=x".into(),
        ] {
            let e = rozober_subor(&zly).unwrap_err();
            assert!(!e.contains(TOKEN) && !e.contains("tajny"), "{e}");
        }
    }

    /// Súbor na karte: chýba → vzor; s tokenmi → uloží sa a súbor sa prepíše na mieste bez tokenov (aj dĺžka ostane
    /// – tie isté zhluky); chyba tvaru → nič sa neuloží, súbor sa aj tak prepíše; súbor `.txt.txt` z Windows.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn subor_na_karte_prenos_a_prepisanie() {
        let d = docasny("subor");
        let m = crate::s3::Priecinok(d.clone());
        let ulozene = Mutex::new(Vec::new());
        let mut uloz = |z: &Zmena| -> Result<(), String> {
            ulozene.lock().unwrap().push(z.clone());
            Ok(())
        };
        let r = prenes_zo_suboru(&m, None, &mut uloz);
        assert!(r[0].contains("vzor"), "{r:?}");
        let vzor = std::fs::read_to_string(cesta_suboru(&d)).unwrap();
        assert_eq!(vzor, vzor_suboru());
        assert!(prenes_zo_suboru(&m, None, &mut uloz).is_empty(), "vzor bez hodnôt – nič");
        // tokeny
        let s = vzor
            .replace("tmdb=", &format!("tmdb={KLUC}"))
            .replace("sledovanie_adresa=", "sledovanie_adresa=sluzba.example")
            .replace("sledovanie_token=", &format!("sledovanie_token={TOKEN}"));
        std::fs::write(cesta_suboru(&d), &s).unwrap();
        let r = prenes_zo_suboru(&m, Some(1_796_652_000), &mut uloz);
        assert_eq!(ulozene.lock().unwrap().len(), 2, "{r:?}");
        assert!(r.iter().any(|x| x.contains("kľúč TMDB zadaný v krabičke")), "{r:?}");
        let po = std::fs::read_to_string(cesta_suboru(&d)).unwrap();
        assert!(!po.contains(KLUC) && !po.contains(TOKEN) && !po.contains("sluzba.example"), "{po}");
        assert!(po.contains("prenesené do krabičky 7. 12. 2026"), "{po}");
        assert!(po.len() >= s.len(), "prepísané na mieste (dĺžka)");
        for x in &r {
            assert!(!x.contains(KLUC) && !x.contains(TOKEN), "{x}");
        }
        assert!(prenes_zo_suboru(&m, None, &mut uloz).is_empty(), "druhý štart nič");
        // chyba tvaru: nič sa neuloží, súbor sa prepíše; súbor .txt.txt
        std::fs::remove_file(cesta_suboru(&d)).unwrap();
        std::fs::write(d.join(SUBOR_TOKENOV_WINDOWS), format!("tmdb={TOKEN}\n")).unwrap();
        let r = prenes_zo_suboru(&m, None, &mut uloz);
        assert_eq!(ulozene.lock().unwrap().len(), 2);
        let po = std::fs::read_to_string(d.join(SUBOR_TOKENOV_WINDOWS)).unwrap();
        assert!(!po.contains(TOKEN) && po.contains("POZOR"), "{po}");
        assert!(r.iter().all(|x| !x.contains(TOKEN)), "{r:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H79: súbor na karte s ďalšími nastaveniami** – prenesené (S3 zo súboru bez otázky do siete, IPTV, Wi-Fi do
    /// `SKLENIK.TXT` len ako kľúč WPA, jazyky odobrať), súbor prepísaný bez hesiel a adries, denník bez hodnôt;
    /// zlý tvar ktorejkoľvek hodnoty = nič sa neprenesie (ani token).
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h79_subor_dalsie_nastavenia_bez_hesiel() {
        use crate::nastavenia_krabicky::{DalsieNastavenia, skusky::dalsie};
        const HESLO: &str = "heslo-wifi-tajne-42";
        const IPTV: &str = "heslo-iptv-tajne-77";
        let d = docasny("subor-h79");
        let m = crate::s3::Priecinok(d.join("koren"));
        std::fs::create_dir_all(d.join("koren")).unwrap();
        std::fs::write(d.join("koren").join("SKLENIK.TXT"), "# x\nmeno=obyvacka\n").unwrap();
        let otazky = Arc::new(Mutex::new(Vec::new()));
        let ulozene = Mutex::new(Vec::new());
        let mut uloz = |z: &Zmena| -> Result<(), String> {
            ulozene.lock().unwrap().push(z.clone());
            Ok(())
        };
        let mut nove = || Some(DalsieNastavenia { zo_suboru: true, ..dalsie(&d, otazky.clone()) });
        let s = vzor_suboru()
            .replace("tmdb=", &format!("tmdb={KLUC}"))
            .replace("s3_adresa=", "s3_adresa=10.0.0.5:7")
            .replace("iptv_adresa=", "iptv_adresa=iptv.example:8080")
            .replace("iptv_meno=", "iptv_meno=pouzivatel")
            .replace("iptv_heslo=", &format!("iptv_heslo={IPTV}"))
            .replace("jazyky_titulkov=", "jazyky_titulkov=odobrat")
            .replace("wifi=", "wifi=Domov")
            .replace("wifi_heslo=", &format!("wifi_heslo={HESLO}"));
        std::fs::write(d.join("koren").join(SUBOR_TOKENOV), &s).unwrap();
        let r = prenes_zo_suboru_s(&m, None, &mut uloz, &mut nove);
        assert_eq!(ulozene.lock().unwrap().len(), 1, "{r:?}");
        assert!(otazky.lock().unwrap().is_empty(), "S3 zo súboru bez otázky do siete");
        let spolu = r.join("\n");
        for (co, ma) in
            [("Server S3: uložené", true), ("IPTV – adresa: uložené", true), ("Wi-Fi: uložené", true)]
        {
            assert_eq!(spolu.contains(co), ma, "{co}: {spolu}");
        }
        assert!(
            spolu.contains("Poradie jazykov: odobraté") && spolu.contains("bez tokenov a hesiel"),
            "{spolu}"
        );
        for tajne in [KLUC, HESLO, IPTV, "iptv.example", "10.0.0.5", "pouzivatel"] {
            assert!(!spolu.contains(tajne), "denník: {tajne}");
        }
        let po = std::fs::read_to_string(d.join("koren").join(SUBOR_TOKENOV)).unwrap();
        for tajne in [KLUC, HESLO, IPTV, "iptv.example", "10.0.0.5"] {
            assert!(!po.contains(tajne), "súbor: {tajne}");
        }
        assert!(po.contains("prenesené do krabičky") && po.contains("wifi_heslo=\r\n"), "{po}");
        let sklenik = std::fs::read_to_string(d.join("koren").join("SKLENIK.TXT")).unwrap();
        assert!(
            sklenik.contains("meno=obyvacka\nwifi=Domov\nwifi_psk=") && !sklenik.contains(HESLO),
            "{sklenik}"
        );
        assert_eq!(
            crate::s3::adresa_servera(&crate::s3::Priecinok(d.join("S3"))).unwrap().as_deref(),
            Some("http://10.0.0.5:7")
        );
        assert!(prenes_zo_suboru_s(&m, None, &mut uloz, &mut nove).is_empty(), "druhý štart nič");
        // zlý tvar (obec vo viacerých krajoch) – nič sa neprenesie, ani token; súbor aj tak prepísaný
        let s = vzor_suboru()
            .replace("tmdb=", &format!("tmdb={KLUC}"))
            .replace("pocasie_obec=", "pocasie_obec=Belá")
            .replace("wifi_heslo=", &format!("wifi_heslo={HESLO}"));
        std::fs::write(d.join("koren").join(SUBOR_TOKENOV), &s).unwrap();
        let r = prenes_zo_suboru_s(&m, None, &mut uloz, &mut nove);
        assert_eq!(ulozene.lock().unwrap().len(), 1, "{r:?}");
        let po = std::fs::read_to_string(d.join("koren").join(SUBOR_TOKENOV)).unwrap();
        assert!(po.contains("POZOR") && !po.contains(HESLO) && !po.contains(KLUC), "{po}");
        assert!(r.iter().any(|x| x.contains("Počasie – obec: obec je vo viacerých krajoch")), "{r:?}");
        assert_eq!(dalsie_zo_suboru(&vzor_suboru()), ZiadostApi::default(), "vzor nič nemení");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// H89: šetrič zo súboru `API-TOKENY.TXT` – uloží sa do nastavení Domova (rovnako ako zo stránky), neplatná
    /// voľba = nič sa neprenesie.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h89_subor_setric() {
        use crate::nastavenia_krabicky::{DalsieNastavenia, skusky::dalsie};
        use orchidea_tv::nastavenia::DruhSetrica;
        let d = docasny("subor-h89");
        let m = crate::s3::Priecinok(d.join("koren"));
        std::fs::create_dir_all(d.join("koren")).unwrap();
        let mut uloz = |_: &Zmena| -> Result<(), String> { Ok(()) };
        let mut nove =
            || Some(DalsieNastavenia { zo_suboru: true, ..dalsie(&d, Arc::new(Mutex::new(Vec::new()))) });
        let vzor = vzor_suboru();
        for id in crate::nastavenia_krabicky::POLIA_SETRICA {
            assert!(vzor.contains(&format!("\r\n{id}=\r\n")), "vzor: {id}");
        }
        let s =
            vzor.replace("setric_druh=", "setric_druh=album").replace("setric_po_min=", "setric_po_min=7");
        std::fs::write(d.join("koren").join(SUBOR_TOKENOV), &s).unwrap();
        let r = prenes_zo_suboru_s(&m, None, &mut uloz, &mut nove);
        assert!(r.iter().any(|x| x.contains("Šetrič – zapnúť po")), "{r:?}");
        assert_eq!(crate::nastavenia_tv::citaj(&crate::s3::Priecinok(d.join("DOMOV"))).unwrap().setric, None);
        let s =
            vzor.replace("setric_druh=", "setric_druh=album").replace("setric_hodiny=", "setric_hodiny=nie");
        std::fs::write(d.join("koren").join(SUBOR_TOKENOV), &s).unwrap();
        let r = prenes_zo_suboru_s(&m, None, &mut uloz, &mut nove);
        assert!(r.iter().any(|x| x.contains("Šetrič obrazovky: uložené")), "{r:?}");
        let n = crate::nastavenia_tv::citaj(&crate::s3::Priecinok(d.join("DOMOV"))).unwrap().setric.unwrap();
        assert_eq!((n.druh, n.hodiny, n.po_min), (DruhSetrica::Album, false, 10));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Skúšobná sekcia: stav v pamäti, overenie podľa hodnoty, uložené zmeny do zoznamu.
    fn tokeny(ulozene: Arc<Mutex<Vec<Zmena>>>) -> TokenyKrabicky {
        let u = ulozene.clone();
        TokenyKrabicky {
            stav: Box::new(|| crate::pozrete::StavTokenov {
                tmdb: Some("…cdef".into()),
                sluzba: None,
                meno_sluzby: Some("Moja služba".into()),
            }),
            sluzba: Box::new(|| None),
            over_tmdb: Box::new(|k| {
                if k.starts_with('f') {
                    Some(false)
                } else if k.starts_with('a') {
                    None
                } else {
                    Some(true)
                }
            }),
            over_sluzbu: Box::new(|_, t| Some(t != "zly-token-1234567890")),
            uloz: Box::new(move |z| {
                u.lock().unwrap().push(z);
                Ok(())
            }),
        }
    }

    fn ziadost(h: &[(&str, &str)], o: &[&str]) -> ZiadostApi {
        ZiadostApi {
            hodnoty: h.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
            odobrat: o.iter().map(|x| x.to_string()).collect(),
        }
    }

    #[test]
    fn sekcia_tokenov_overenie_a_ulozenie() {
        let ulozene = Arc::new(Mutex::new(Vec::new()));
        let mut t = tokeny(ulozene.clone());
        let s = t.sekcie(Jazyk::Sk);
        assert_eq!(
            s[0].polia.iter().map(|p| p.id).collect::<Vec<_>>(),
            ["tmdb", "sledovanie_adresa", "sledovanie_token"]
        );
        assert!(s[0].polia[1].nazov.starts_with("Moja služba"));
        assert_eq!(s[0].polia[0].maska.as_deref(), Some("…cdef"));
        // nič
        assert_eq!(t.uloz(&ZiadostApi::default()).unwrap_err()[0].stav, StavPola::NicNaZmenu);
        // zlý tvar, chýbajúci token (žiadny uložený), neplatný – nič sa neuloží
        assert_eq!(t.uloz(&ziadost(&[("tmdb", "abc")], &[])).unwrap_err()[0].stav, StavPola::ZlyTvar);
        assert_eq!(
            t.uloz(&ziadost(&[("sledovanie_adresa", "sluzba.example")], &[])).unwrap_err()[0].stav,
            StavPola::ChybaToken
        );
        let neplatny = "f".repeat(32);
        let e = t
            .uloz(&ziadost(
                &[("tmdb", &neplatny), ("sledovanie_adresa", "sluzba.example"), ("sledovanie_token", TOKEN)],
                &[],
            ))
            .unwrap_err();
        assert_eq!(e, vec![VysledokPola { id: "tmdb", stav: StavPola::Neplatne }]);
        assert!(ulozene.lock().unwrap().is_empty());
        assert_eq!(chyba_na_obrazovku(&e[0]), Some((0, "nastavenia.api.chyba.neplatne")));
        // platné: oba naraz (TMDB neoverený – sieť), potom odobratie
        let neovereny = "a".repeat(32);
        let v = t
            .uloz(&ziadost(
                &[("tmdb", &neovereny), ("sledovanie_adresa", "sluzba.example"), ("sledovanie_token", TOKEN)],
                &[],
            ))
            .unwrap();
        assert_eq!(
            v.iter().map(|x| x.stav).collect::<Vec<_>>(),
            [StavPola::UlozeneNeoverene, StavPola::Ulozene]
        );
        assert_eq!(ulozene.lock().unwrap().len(), 2);
        let v = t.uloz(&ziadost(&[], &["tmdb", "sledovanie"])).unwrap();
        assert_eq!(v.iter().map(|x| x.stav).collect::<Vec<_>>(), [StavPola::Odobrate, StavPola::Odobrate]);
        assert_eq!(ulozene.lock().unwrap()[2..], [Zmena::Tmdb(None), Zmena::Sluzba(None)]);
        // služba s neplatným tokenom
        let e = t
            .uloz(&ziadost(
                &[("sledovanie_adresa", "sluzba.example"), ("sledovanie_token", "zly-token-1234567890")],
                &[],
            ))
            .unwrap_err();
        assert_eq!(e[0].stav, StavPola::Neplatne);
        assert_eq!(chyba_na_obrazovku(&e[0]), Some((1, "nastavenia.api.chyba.neplatne")));
        // texty výsledkov a Debug bez hodnôt
        assert_eq!(text_vysledku(Jazyk::Sk, &v[0]), "Kľúč TMDB: odobraté");
        let z = ziadost(&[("tmdb", KLUC)], &[]);
        assert!(!format!("{z:?}").contains(KLUC));
        let zadane = orchidea_tv::api_tokeny::ZadaneApi::Tmdb(KLUC.into());
        assert_eq!(ziadost_z_obrazovky(&zadane).hodnota("tmdb"), Some(KLUC));
    }

    #[test]
    fn kod_lan_a_hostitel() {
        let k = Kod::novy(PLATNOST_KODU).unwrap();
        assert_eq!(k.text.len(), 6);
        assert!(k.text.bytes().all(|b| b.is_ascii_digit()));
        assert!(k.sedi(&k.text) && k.sedi(&k.na_obrazovku()));
        assert!(!format!("{k:?}").contains(&k.text));
        assert_eq!(k.zostava_min(Instant::now()), 10);
        let p = Kod::pevny("012345", Duration::ZERO);
        assert!(
            p.vyprsal(Instant::now())
                && !p.sedi("012346")
                && !p.sedi("12345")
                && p.na_obrazovku() == "012 345"
        );
        for a in [
            "192.168.1.5",
            "10.0.0.1",
            "172.16.5.4",
            "169.254.1.1",
            "127.0.0.1",
            "fe80::1",
            "fd00::5",
            "::1",
            "::ffff:192.168.0.2",
        ] {
            assert!(je_lan(a.parse().unwrap()), "{a}");
        }
        for a in ["8.8.8.8", "100.64.0.1", "172.32.0.1", "2001:db8::1", "::ffff:8.8.8.8"] {
            assert!(!je_lan(a.parse().unwrap()), "{a}");
        }
        for h in ["192.168.1.5", "192.168.1.5:8080", "[fe80::1]:80", "krabicka.local", "localhost:80"] {
            assert!(hostitel_povoleny(h), "{h}");
        }
        for h in ["zly.example", "zly.example:80", "192.168.1.5.zly.example", ".local", "[nie]"] {
            assert!(!hostitel_povoleny(h), "{h}");
        }
        assert_eq!(adresa_na_obrazovku(Ipv4Addr::new(192, 168, 1, 23), 80), "http://192.168.1.23");
        assert_eq!(adresa_na_obrazovku(Ipv4Addr::new(192, 168, 1, 23), 8080), "http://192.168.1.23:8080");
    }

    /// Jedna žiadosť na server (vráti stav a telo).
    fn ziadaj(port: u16, metoda: &str, cesta: &str, polia: &[(&str, &str)], telo: &[u8]) -> (u16, String) {
        ziadaj_s_dlzkou(port, metoda, cesta, polia, telo, telo.len())
    }

    /// Žiadosť s udanou dĺžkou tela (veľké telo: len hlavička – server odmietne pred čítaním).
    fn ziadaj_s_dlzkou(
        port: u16,
        metoda: &str,
        cesta: &str,
        polia: &[(&str, &str)],
        telo: &[u8],
        dlzka: usize,
    ) -> (u16, String) {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut h = format!("{metoda} {cesta} HTTP/1.1\r\n");
        for (k, v) in polia {
            h += &format!("{k}: {v}\r\n");
        }
        h += &format!("Content-Length: {dlzka}\r\n\r\n");
        let _ = s.write_all(h.as_bytes());
        let _ = s.write_all(telo);
        let mut o = Vec::new();
        let _ = s.read_to_end(&mut o);
        let o = String::from_utf8_lossy(&o).to_string();
        let stav = o.split(' ').nth(1).and_then(|x| x.parse().ok()).unwrap_or(0);
        let telo = o.split_once("\r\n\r\n").map_or(String::new(), |(_, t)| t.to_string());
        (stav, telo)
    }

    /// **Server v sieti (len loopback):** stránka, kód (chýba, zlý, správny), zlé meno hostiteľa, veľké telo,
    /// poškodený JSON, odmietnuté zmeny, uloženie → server sa vypne; vypršaný kód; priveľa zlých kódov; objavenie UDP.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn server_kod_limity_ulozenie_a_vypnutie() {
        let udalosti = Arc::new(Mutex::new(Vec::new()));
        let ulozene = Arc::new(Mutex::new(Vec::new()));
        let ns = NastavenieServera {
            porty: vec![0],
            port_objavenia: Some(0),
            meno: "Krabička 05".into(),
            jazyk: Jazyk::Sk,
        };
        let u = udalosti.clone();
        let mut srv = spusti(
            ns.clone(),
            Kod::pevny("482913", PLATNOST_KODU),
            Box::new(tokeny(ulozene.clone())),
            Box::new(move |x| u.lock().unwrap().push(x)),
        )
        .unwrap();
        let p = srv.port();
        let host = ("Host", "127.0.0.1");
        // objavenie
        let udp = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        udp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        udp.send_to(ZIADOST_OBJAVENIA, (Ipv4Addr::LOCALHOST, srv.port_objavenia().unwrap())).unwrap();
        let mut b = [0u8; 512];
        let (n, _) = udp.recv_from(&mut b).unwrap();
        let j = orchidea_media::json::rozober(&b[..n]).unwrap();
        assert_eq!(j.kluc("port").and_then(Json::cele), Some(u64::from(p)));
        assert_eq!(j.kluc("meno").and_then(Json::text).as_deref(), Some("Krabička 05"));
        // stránka bez kódu; API bez kódu 401 (nepočíta sa), zlé meno hostiteľa 421, iná cesta 404
        let (s, t) = ziadaj(p, "GET", "/", &[host], b"");
        assert!(s == 200 && t.contains("/api/nastavenia") && t.contains("Nastavenia krabičky"), "{s}");
        assert_eq!(ziadaj(p, "GET", "/api/nastavenia", &[host], b"").0, 401);
        assert_eq!(
            ziadaj(p, "GET", "/api/nastavenia", &[("Host", "zly.example"), (HLAVICKA_KODU, "482913")], b"").0,
            421
        );
        assert_eq!(ziadaj(p, "GET", "/iny", &[host], b"").0, 404);
        assert_eq!(ziadaj(p, "PUT", "/api/nastavenia", &[host], b"").0, 405);
        // zlý kód: 401 so zostávajúcimi pokusmi
        let (s, t) = ziadaj(p, "GET", "/api/nastavenia", &[host, (HLAVICKA_KODU, "000000")], b"");
        assert!(s == 401 && t.contains("\"zostava_pokusov\":4"), "{s} {t}");
        // správny kód: sekcie s maskou, nikdy celý kľúč
        let (s, t) = ziadaj(p, "GET", "/api/nastavenia", &[host, (HLAVICKA_KODU, "482 913")], b"");
        assert_eq!(s, 200, "{t}");
        let j = orchidea_media::json::rozober(t.as_bytes()).unwrap();
        assert_eq!(j.kluc("api").and_then(Json::cele), Some(1));
        assert!(t.contains("\"maska\":\"…cdef\"") && t.contains("\"id\":\"sledovanie_token\""), "{t}");
        // veľké telo, poškodený JSON, odmietnuté zmeny (server beží ďalej)
        let k = (HLAVICKA_KODU, "482913");
        assert_eq!(ziadaj_s_dlzkou(p, "POST", "/api/nastavenia", &[host, k], b"", NAJVIAC_TELO + 1).0, 413);
        assert_eq!(ziadaj(p, "POST", "/api/nastavenia", &[host, (HLAVICKA_KODU, "482913")], b"{nie").0, 400);
        let (s, t) = ziadaj(
            p,
            "POST",
            "/api/nastavenia",
            &[host, (HLAVICKA_KODU, "482913")],
            br#"{"hodnoty":{"tmdb":"abc"}}"#,
        );
        assert!(s == 422 && t.contains("zly_tvar") && t.contains("nemá správny tvar"), "{s} {t}");
        assert!(srv.bezi());
        // uloženie → 200 a server sa vypne
        let telo = format!(
            r#"{{"hodnoty":{{"tmdb":"{KLUC}","sledovanie_adresa":"","sledovanie_token":""}},"odobrat":[]}}"#
        );
        let (s, t) =
            ziadaj(p, "POST", "/api/nastavenia", &[host, (HLAVICKA_KODU, "482913")], telo.as_bytes());
        assert!(s == 200 && t.contains("\"ulozene\":true"), "{s} {t}");
        assert!(!t.contains(KLUC));
        assert_eq!(ulozene.lock().unwrap().as_slice(), [Zmena::Tmdb(ks::over_kluc_tmdb(KLUC).ok())]);
        let od = Instant::now();
        while srv.bezi() {
            assert!(od.elapsed() < Duration::from_secs(5), "server sa nevypol");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            TcpStream::connect((Ipv4Addr::LOCALHOST, p)).is_err()
                || ziadaj(p, "GET", "/", &[host], b"").0 == 0
        );
        assert_eq!(
            udalosti.lock().unwrap().as_slice(),
            [
                UdalostServera::ZlyKod(4),
                UdalostServera::Prijate,
                UdalostServera::Odmietnute,
                UdalostServera::Prijate,
                UdalostServera::Ulozene
            ]
        );
        srv.zastav();
        // vypršaný kód
        let srv = spusti(
            NastavenieServera { port_objavenia: None, ..ns.clone() },
            Kod::pevny("111111", Duration::ZERO),
            Box::new(tokeny(ulozene.clone())),
            Box::new(|_| {}),
        )
        .unwrap();
        assert_eq!(
            ziadaj(srv.port(), "GET", "/api/nastavenia", &[host, (HLAVICKA_KODU, "111111")], b"").0,
            410
        );
        srv.zastav_a_pockaj();
        // priveľa zlých kódov → 429 a koniec
        let srv = spusti(
            NastavenieServera { port_objavenia: None, ..ns },
            Kod::pevny("222222", PLATNOST_KODU),
            Box::new(tokeny(ulozene)),
            Box::new(|_| {}),
        )
        .unwrap();
        let p = srv.port();
        for i in 1..NAJVIAC_ZLYCH_KODOV {
            assert_eq!(
                ziadaj(p, "GET", "/api/nastavenia", &[host, (HLAVICKA_KODU, &format!("00000{i}"))], b"").0,
                401
            );
        }
        assert_eq!(ziadaj(p, "GET", "/api/nastavenia", &[host, (HLAVICKA_KODU, "999999")], b"").0, 429);
        let od = Instant::now();
        while srv.bezi() {
            assert!(od.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(10));
        }
        srv.zastav_a_pockaj();
    }

    /// **H79: lokálny server so všetkými sekciami** – GET ponúkne polia Zapisovača (H69), POST uloží token aj ďalšie
    /// nastavenia naraz (S3 overený, IPTV, Wi-Fi s upozornením) a server sa vypne; potom GET heslo len maskou.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h79_server_vsetky_sekcie() {
        use crate::nastavenia_krabicky::{NastaveniaKrabicky, POLIA, skusky::dalsie};
        const HESLO: &str = "heslo-iptv-server-31";
        let d = docasny("server-h79");
        std::fs::create_dir_all(d.join("koren")).unwrap();
        std::fs::write(d.join("koren").join("SKLENIK.TXT"), "meno=a\n").unwrap();
        let ulozene = Arc::new(Mutex::new(Vec::new()));
        let nove = || NastaveniaKrabicky {
            tokeny: tokeny(ulozene.clone()),
            dalsie: Some(dalsie(&d, Arc::new(Mutex::new(Vec::new())))),
        };
        let ns = NastavenieServera {
            porty: vec![0],
            port_objavenia: None,
            meno: "Krabička 05".into(),
            jazyk: Jazyk::Sk,
        };
        let srv = spusti(ns.clone(), Kod::pevny("135790", PLATNOST_KODU), Box::new(nove()), Box::new(|_| {}))
            .unwrap();
        let h = [("Host", "127.0.0.1"), (HLAVICKA_KODU, "135790")];
        let (s, t) = ziadaj(srv.port(), "GET", "/api/nastavenia", &h, b"");
        assert_eq!(s, 200, "{t}");
        for id in ["tmdb", "sledovanie_token"].iter().chain(POLIA.iter()) {
            assert!(t.contains(&format!("\"id\":\"{id}\"")), "{id}: {t}");
        }
        let telo = format!(
            r#"{{"hodnoty":{{"tmdb":"{KLUC}","s3_adresa":"10.0.0.5:1","iptv_adresa":"iptv.example","iptv_meno":"ja","iptv_heslo":"{HESLO}","wifi":"Domov","wifi_heslo":"wifi-heslo-123"}},"odobrat":[]}}"#
        );
        let (s, t) = ziadaj(srv.port(), "POST", "/api/nastavenia", &h, telo.as_bytes());
        assert!(s == 200 && t.contains("\"ulozene\":true"), "{s} {t}");
        assert!(t.contains("Server S3: uložené a overené") && t.contains("IPTV – adresa: uložené"), "{t}");
        assert!(t.contains("Wi-Fi: uložené – platí od ďalšieho štartu krabičky – spojenie cez Wi-Fi"), "{t}");
        assert!(!t.contains(HESLO) && !t.contains(KLUC) && !t.contains("wifi-heslo"), "{t}");
        assert_eq!(ulozene.lock().unwrap().len(), 1, "token uložený");
        let od = Instant::now();
        while srv.bezi() {
            assert!(od.elapsed() < Duration::from_secs(5), "server sa nevypol");
            std::thread::sleep(Duration::from_millis(10));
        }
        // znova: zadané, heslo len maskou
        let srv =
            spusti(ns, Kod::pevny("135790", PLATNOST_KODU), Box::new(nove()), Box::new(|_| {})).unwrap();
        let (s, t) = ziadaj(srv.port(), "GET", "/api/nastavenia", &h, b"");
        assert!(s == 200 && t.contains("\"maska\":\"…r-31\"") && t.contains("\"maska\":\"Domov\""), "{t}");
        assert!(!t.contains(HESLO) && !t.contains("iptv.example") && !t.contains("10.0.0.5"), "{t}");
        srv.zastav_a_pockaj();
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn stranka_v_jazykoch_bez_vlozeneho_html() {
        for j in Jazyk::VSETKY {
            let s = stranka(j);
            assert!(s.contains(&format!("lang=\"{}\"", j.kod())) && s.contains("X-Orchidea-Kod"));
            assert!(!s.contains("innerHTML"), "údaje len cez textContent");
        }
        assert_eq!(js_text("</script>"), "\"\\u003c/script>\"");
    }
}

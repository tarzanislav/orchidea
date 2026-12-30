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
//! **H92 (8. 12. 2026) – bezpečnostná revízia servera** (RFC 9110/9112): prísny rozbor hlavičky (bez chunked,
//! jeden `Host` a `Content-Length`, bez obs-fold a riadiacich znakov), lehota na celú žiadosť, `Host` = adresa
//! spojenia, žiadosti API len z vlastnej stránky či aplikácie (`Origin`, `Sec-Fetch-Site`), zlé kódy spolu zo
//! všetkých spojení, loopback len v skúškach, objavenie UDP krátke a obmedzené (8 odpovedí za sekundu); súbor
//! tokenov prepísaný na mieste po kúskoch a skrátený, odkaz sa neprepíše. Fuzzing vlastným generátorom v skúškach.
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
/// Najdlhšie čakanie na pomalé spojenie: **celá žiadosť** (hlavička aj telo spolu – H92, proti „slowloris“: predtým
/// platila lehota pre každé čítanie zvlášť, 1 bajt za 9 s držal jediné vlákno servera hodiny) a zápis odpovede.
pub const LEHOTA_SPOJENIA: Duration = Duration::from_secs(10);
/// Hlavička s kódom.
pub const HLAVICKA_KODU: &str = "x-orchidea-kod";
/// H92: odpoveď objavenia najviac toľkokrát dlhšia ako otázka (proti zosilneniu – UDP amplification).
pub const NASOBOK_OBJAVENIA: usize = 8;
/// H92: najviac odpovedí objavenia za sekundu (všetkým spolu).
pub const NAJVIAC_OBJAVENI_ZA_S: u32 = 8;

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

/// Riadky súboru: koniec riadka CRLF (Windows), LF aj samotné CR (H92 – starý Mac, niektoré editory; predtým bol
/// celý súbor jeden riadok a hodnota prvého kľúča by obsahovala ďalšie riadky).
fn riadky_suboru(t: &str) -> impl Iterator<Item = &str> {
    t.split(['\r', '\n'])
}

/// **Súbor tokenov → zmeny.** Riadky `kľúč=hodnota` (veľkosť písmen kľúča nehrá rolu, BOM, `#` komentár); prázdna
/// hodnota = bez zmeny, `odobrat` = odobrať; kľúč viackrát = platí posledný. Služba potrebuje adresu aj token.
/// Chyba je pevný text bez obsahu.
pub fn rozober_subor(t: &str) -> Result<Vec<Zmena>, &'static str> {
    let mut hodnoty: Vec<(String, String)> = Vec::new();
    for r in riadky_suboru(t) {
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
    for r in riadky_suboru(t) {
        let r = r.trim().trim_start_matches('\u{feff}').trim();
        let Some((k, h)) = r.split_once('=').filter(|_| !r.starts_with('#')) else { continue };
        let k = k.trim().to_lowercase();
        let stare = [crate::nastavenia_krabicky::STARE_POLE_VZHLADU];
        let Some(id) = crate::nastavenia_krabicky::POLIA.iter().chain(&stare).find(|p| **p == k) else {
            continue;
        };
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
     # S3 – verzia filmu: inteligentna (predvolené), fhd, hd, 4k; seriály: inteligentne (ďalší diel sám po 10 s,\r\n\
     # zvuk a titulky ako minule, po 5 dieloch otázka), bez_prestavky (aj celú noc) alebo vypnute;\r\n\
     # riadky Domova S3: id v poradí čiarkou, ! = vypnutý\r\n\
     s3_verzia=\r\n\
     s3_serialy=\r\n\
     s3_domov_riadky=\r\n\
     # S3 – Moje zoznamy: 3 (predvolené) alebo 4 stĺpce\r\n\
     s3_zoznamy_stlpce=\r\n\
     # IPTV – Xtream: server, používateľ a heslo; M3U: len adresa zoznamu (a program XMLTV)\r\n\
     iptv_adresa=\r\n\
     iptv_meno=\r\n\
     iptv_heslo=\r\n\
     iptv_xmltv=\r\n\
     # IPTV – skryté skupiny oddelené čiarkou\r\n\
     iptv_skryte=\r\n\
     # IPTV – spustiť stanicu automaticky po otvorení Živej TV: ano (predvolené) alebo nie (zoznam staníc)\r\n\
     iptv_auto=\r\n\
     # IPTV – kvalita filmov a dielov: fhd (predvolené – najvyššia do Full HD) alebo 4k (ak je k dispozícii)\r\n\
     iptv_kvalita_filmov=\r\n\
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
     # Šetrič obrazovky: nocna, album (fotky JPEG, PNG z priečinka ORCHIDEA/ALBUM/ na 2. oddiele karty), s3 (pozadia\r\n\
     # filmov zo servera médií, ktoré krabička už má), slovensko, zem (fotky z Wikimedia Commons), maliarstvo,\r\n\
     # umenie (voľné diela z múzeí a Webu umenia), striedat alebo cierna; zapnúť po minútach 1, 3, 5, 10, 15, 30, 60;\r\n\
     # obrázok každých 10, 30, 60, 300, 900 sekúnd, 2 h, 6 h, 12 h, 1 deň, 1 týždeň alebo obdobie (so vzhľadom);\r\n\
     # prelínanie a hodiny ano/nie;\r\n\
     # striedajú sa aspoň dva z nocna, album, s3, slovensko, zem, maliarstvo, umenie (čiarkou)\r\n\
     setric_druh=\r\n\
     setric_po_min=\r\n\
     setric_interval_s=\r\n\
     setric_prelinanie=\r\n\
     setric_hodiny=\r\n\
     setric_striedat=\r\n\
     # Vzhľad podľa ročného obdobia (Zimná, Vianočná, Jarná, Letná, Jesenná orchidea, sviatky): automaticky, zima,\r\n\
     # jar, leto, jesen, vianoce, valentin, mdz, velka_noc alebo bezny (bez ozdôb)\r\n\
     vzhlad_obdobia=\r\n\
     # Okraje TV – koľko televízor oreže z obrazu v bodoch (vodorovne,zvisle – napr. 36,16; 0,0 = bez okrajov)\r\n\
     # alebo auto či 0 (podľa televízora); presne: Nastavenia → Obraz → Prispôsobiť okraje TV\r\n\
     okraje_tv=\r\n"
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

/// H92: najviac toľko bajtov starého súboru sa prepíše na mieste (väčší súbor nie je súbor tokenov napísaný
/// človekom – zvyšok sa len odstrihne).
const NAJVIAC_PREPIS: u64 = 16 << 20;

/// Prepíše súbor **na mieste** (tie isté zhluky FAT – starý obsah sa prepíše, nezostane v uvoľnených zhlukoch):
/// nový text, zvyšok starej dĺžky medzerami, `fsync`, potom skrátenie na nový text a `fsync`.
///
/// **Zámerne nie dočasný súbor + premenovanie** (H92, revízia): na FAT by premenovanie uvoľnilo staré zhluky
/// s tokenmi a heslami nedotknuté (obnoviteľné bežným nástrojom na obnovu zmazaných súborov). Výpadok prúdu počas
/// prepisu nechá začiatok nového textu a koniec starého – pri ďalšom štarte sa zvyšné hodnoty prenesú znova (uloženie
/// je rovnaké) a súbor sa prepíše; iný súbor sa nepoškodí.
///
/// H92: medzery sa píšu po kúskoch – predtým sa celý súbor doplnil v pamäti (`resize` na pôvodnú dĺžku), takže
/// obrovský `API-TOKENY.TXT` (stovky MB) by pri každom štarte procesu TV minul pamäť; a bez skrátenia by ostal
/// priveľký (nikdy by sa neprečítal a pri každom štarte by sa prepisoval znova).
fn prepis_na_mieste(p: &Path, novy: &str) -> io::Result<()> {
    let stara = std::fs::symlink_metadata(p)?.len();
    let mut f = otvor_na_prepis(p)?;
    f.write_all(novy.as_bytes())?;
    let medzery = [b' '; 4096];
    let mut zostava = stara.min(NAJVIAC_PREPIS).saturating_sub(novy.len() as u64);
    while zostava > 0 {
        let k = zostava.min(medzery.len() as u64) as usize;
        f.write_all(&medzery[..k])?;
        zostava -= k as u64;
    }
    f.sync_all()?;
    f.set_len(novy.len() as u64)?;
    f.sync_all()
}

/// Otvorí súbor na zápis; H92: súbor s atribútom „len na čítanie“ (FAT – vlastník ho mohol nastaviť vo Windows)
/// dostane právo zápisu a otvorí sa znova – inak by tokeny a heslá ostali na karte čitateľné.
fn otvor_na_prepis(p: &Path) -> io::Result<std::fs::File> {
    use std::os::unix::fs::PermissionsExt;
    match std::fs::OpenOptions::new().write(true).open(p) {
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            let mut pr = std::fs::symlink_metadata(p)?.permissions();
            pr.set_mode(pr.mode() | 0o200);
            std::fs::set_permissions(p, pr)?;
            std::fs::OpenOptions::new().write(true).open(p)
        }
        r => r,
    }
}

/// **H372:** skupiny polí súboru, ktoré sa po chybe iného poľa prenesú samostatne: (id výsledku, polia súboru).
const SAMOSTATNE_SKUPINY: [(&str, &[&str]); 2] =
    [("s3_adresa", &["s3_adresa"]), ("iptv", &["iptv_adresa", "iptv_meno", "iptv_heslo", "iptv_xmltv"])];

/// **H372:** riadok denníka o adrese servera S3 zo súboru na karte – len zdroj a dôvod, **nikdy adresa**.
fn riadok_s3(zo_suboru: bool, dovod: &str) -> String {
    format!("S3_ADRESA zdroj={} dovod={dovod}", if zo_suboru { "subor" } else { "ziadna" })
}

/// **H372:** stav poľa ako krátky kód do denníka (`ZlyTvar` → `zly_tvar`).
fn kod_stavu(s: StavPola) -> String {
    kod_ladenia(&s)
}

/// **H372:** riadok `S3_ADRESA` / `IPTV_ZDROJ zdroj=subor|ziadna dovod=…` po prenose (bez hodnôt).
fn riadok_vysledku(
    meno: &str,
    id: &str,
    polia: &[&str],
    ine: &ZiadostApi,
    vysledky: &[VysledokPola],
    samostatne: &[&str],
    ina: &str,
) -> String {
    let (zo_suboru, dovod) = if !polia.iter().any(|p| ine.hodnota(p).is_some()) {
        (false, "v_subore_nie_je".to_string())
    } else if samostatne.contains(&id) {
        (true, "prenesena_samostatne".to_string())
    } else {
        match vysledky.iter().rev().find(|x| x.id == id || polia.contains(&x.id)) {
            Some(x) if x.stav.ok() => (true, "prenesena".to_string()),
            Some(x) => (false, kod_stavu(x.stav)),
            None => (false, ina.to_string()),
        }
    };
    format!("{meno} zdroj={} dovod={dovod}", if zo_suboru { "subor" } else { "ziadna" })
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
    // H372 (O1, nález Fable 22. 12.): karta sa **nedrží otvorená** počas prenosu – uloženie (S3, IPTV, sledovanie)
    // otvára kartu samo a zámok karty nie je opakovateľný (vnorené otvorenie = vlákno navždy visí, súbor ostane
    // neprepísaný a celý Domov „neuloží nič“). 1. otvor, prečítaj, zavri; 2. spracuj a ulož; 3. otvor a prepíš.
    let (meno, text) = match precitaj_subor(m) {
        Ok(x) => x,
        Err(riadky) => return riadky,
    };
    let ine = text.as_deref().map(dalsie_zo_suboru).unwrap_or_default();
    let zmeny = text.and_then(|t| rozober_subor(&t));
    let tyka_sa = crate::nastavenia_krabicky::DalsieNastavenia::tyka_sa(&ine);
    if matches!(&zmeny, Ok(z) if z.is_empty()) && !tyka_sa {
        // H372: aj prázdny súbor (vzor, po prenose) – jeden riadok o adrese S3 do denníka
        return BEZ_HODNOT.iter().map(|r| r.to_string()).collect();
    }
    let mut zaznam = Vec::new();
    // do záznamu len mená polí a stav (nikdy hodnota)
    let pridaj = |zaznam: &mut Vec<String>, v: &[VysledokPola]| {
        for x in v {
            zaznam.push(format!("zo súboru na karte – {}", text_vysledku(Jazyk::Sk, x)));
        }
    };
    // H372: výsledky polí (aj chyby tvaru) pre riadky denníka S3/IPTV a samostatný prenos
    let mut vysledky: Vec<VysledokPola> = Vec::new();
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
                    vysledky.extend_from_slice(&v);
                    Some("niektorá hodnota nemá správny tvar – nič sa neprenieslo")
                }
            },
        },
        Ok(_) => None,
    };
    let neuspechov = crate::karta_pripojenie::neuspechov();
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
                    vysledky.extend(v);
                }
                Err(v) => {
                    pridaj(&mut zaznam, &v);
                    chyba = Some("niektorá hodnota sa neoverila – neuložila sa");
                    vysledky.extend(v);
                }
            }
        }
    }
    // H372: chyba v inom poli nezahodí adresu servera S3 ani zdroj IPTV – bez nich je kľúč u používateľa nepoužiteľný
    // (S3 by sa pýtal adresu, IPTV by bolo prázdne); každá skupina sa skúsi samostatne, ostatné polia ostanú
    // „všetko alebo nič“ (H79)
    let mut samostatne: Vec<&'static str> = Vec::new();
    if chyba.is_some() {
        for (id, polia) in SAMOSTATNE_SKUPINY {
            let uz = vysledky.iter().any(|x| x.id == id && x.stav.ok());
            let z = ZiadostApi {
                hodnoty: polia
                    .iter()
                    .filter_map(|p| ine.hodnota(p).map(|h| (p.to_string(), h.to_string())))
                    .collect(),
                odobrat: Vec::new(),
            };
            if uz || z.hodnoty.is_empty() {
                continue;
            }
            let Some(mut d) = dalsie() else { continue };
            let v = match d.priprav(&z) {
                Ok(mut p) => match d.over(&mut p) {
                    Ok(()) => d.zapis(p),
                    Err(v) => v,
                },
                Err(v) => v,
            };
            if v.iter().any(|x| x.id == id && x.stav.ok()) {
                samostatne.push(id);
                zaznam.push(format!("zo súboru na karte – {id}: prenesené samostatne (iné pole malo chybu)"));
            }
            vysledky.retain(|x| x.id != id);
            vysledky.extend(v);
        }
    }
    // H489: neuložilo sa preto, že kartu mal práve iný proces – súbor ostáva aj s hodnotami a prenos sa zopakuje
    // (predtým by sa prepísal bez nich a zadané tokeny by sa stratili)
    if chyba.is_some() && crate::karta_pripojenie::neuspechov() != neuspechov {
        zaznam.push(format!("{KARTA_ZANEPRAZDNENA} – súbor {SUBOR_TOKENOV} ostáva, prenos sa zopakuje"));
        zaznam.push(riadok_s3(false, "karta_zaneprazdnena"));
        zaznam.push("API_TOKENY prenos=chyba dovod=karta_zaneprazdnena polia=?".into());
        return zaznam;
    }
    // dôvod, keď pole nemá vlastný výsledok (chyba inde pred overením)
    let ina = match chyba {
        Some(t) if t.starts_with("karta s nastaveniami") => "nastavenia_karty_nedostupne",
        Some(t) if t.starts_with("hodnota nemá správny tvar") => "zly_tvar_tokenu",
        Some(t) if t.starts_with("uloženie v krabičke") => "ulozenie_tokenov_zlyhalo",
        _ => "ina_chyba",
    };
    let vysledok = |meno: &str, id: &str, polia: &[&str]| {
        riadok_vysledku(meno, id, polia, &ine, &vysledky, &samostatne, ina)
    };
    zaznam.push(vysledok("S3_ADRESA", "s3_adresa", &["s3_adresa"]));
    if SAMOSTATNE_SKUPINY[1].1.iter().any(|p| ine.hodnota(p).is_some()) {
        zaznam.push(vysledok("IPTV_ZDROJ", "iptv", SAMOSTATNE_SKUPINY[1].1));
    }
    let datum = cas_s.map(datum);
    // 3. otvor znova a prepíš (vždy, aj pri chybe – token na karte neostane)
    let nove = text_po_prenose(datum.as_deref(), chyba);
    let prepisane = m.otvor().and_then(|o| {
        let p = o.priecinok().join(meno);
        match std::fs::symlink_metadata(&p) {
            Ok(md) if md.file_type().is_file() => prepis_na_mieste(&p, &nove),
            Ok(_) => Err(io::Error::other("nie je obyčajný súbor")),
            Err(e) => Err(e),
        }
    });
    let prepis = match prepisane {
        Ok(()) => {
            zaznam.push(format!("súbor {SUBOR_TOKENOV} prepísaný bez tokenov a hesiel"));
            "ok".to_string()
        }
        Err(e) => {
            zaznam.push(format!("súbor {SUBOR_TOKENOV} sa nedá prepísať ({:?})", e.kind()));
            kod_ladenia(&e.kind())
        }
    };
    // H372: súhrn prenosu do denníka – len mená skupín polí, nikdy hodnoty
    let mut polia: Vec<&str> = Vec::new();
    if let Ok(z) = &zmeny {
        for x in z {
            polia.push(if matches!(x, Zmena::Tmdb(_)) { "tmdb" } else { "sledovanie" });
        }
    }
    for (k, _) in &ine.hodnoty {
        let k = if k == "s3_adresa" {
            "s3"
        } else if k.starts_with("iptv_") {
            "iptv"
        } else {
            k.as_str()
        };
        if !polia.contains(&k) {
            polia.push(k);
        }
    }
    let (stav, dovod) = match chyba {
        None => ("ok", "ok"),
        Some(_) if !samostatne.is_empty() => ("ciastocne", ina),
        Some(_) => ("chyba", ina),
    };
    zaznam.push(format!("API_TOKENY prenos={stav} dovod={dovod} polia={} prepis={prepis}", polia.join(",")));
    zaznam
}

/// **H372 (O1) – krok 1 prenosu:** otvorí 1. oddiel, nájde súbor tokenov (H92: aj odkaz či priečinok s tým menom
/// – nečíta sa ani neprepisuje), prečíta ho a **kartu zavrie** (koniec bloku). Chýba → zapíše vzor. `Err` = riadky
/// do záznamu (prenos sa nekoná).
fn precitaj_subor(m: &dyn MiestoS3) -> Result<(&'static str, Result<String, &'static str>), Vec<String>> {
    let o = match m.otvor() {
        Ok(o) => o,
        Err(e) => {
            return Err(vec![
                format!("{CHYBA_PRIPOJENIA} ({:?})", e.kind()),
                riadok_s3(false, "prvy_oddiel_sa_neda_pripojit"),
                format!("API_TOKENY prenos=chyba dovod=pripojenie_{} polia=?", kod_ladenia(&e.kind())),
            ]);
        }
    };
    let d = o.priecinok();
    let najdeny = [SUBOR_TOKENOV, SUBOR_TOKENOV_WINDOWS]
        .into_iter()
        .find_map(|n| std::fs::symlink_metadata(d.join(n)).ok().map(|m| (n, m.file_type().is_file())));
    let meno = match najdeny {
        Some((n, true)) => n,
        Some((_, false)) => {
            return Err(vec![format!("{SUBOR_TOKENOV} nie je obyčajný súbor – nečíta sa ani neprepisuje")]);
        }
        None => {
            use std::os::unix::fs::OpenOptionsExt;
            let s3 = riadok_s3(false, "subor_nie_je");
            let r = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(d.join(SUBOR_TOKENOV))
                .and_then(|mut f| {
                    f.write_all(vzor_suboru().as_bytes())?;
                    f.sync_all()
                });
            return Err(vec![
                match r {
                    Ok(()) => format!("vzor súboru {SUBOR_TOKENOV} zapísaný na 1. oddiel karty"),
                    Err(e) => format!("vzor súboru {SUBOR_TOKENOV} sa nedá zapísať ({:?})", e.kind()),
                },
                s3,
                "API_TOKENY prenos=nic dovod=subor_nie_je polia=".to_string(),
            ]);
        }
    };
    let p = d.join(meno);
    let text = match std::fs::symlink_metadata(&p) {
        Ok(md) if md.len() > NAJVIAC_SUBOR => Err("súbor je priveľký"),
        Ok(_) => std::fs::read(&p)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .map_err(|_| "súbor sa nedá čítať"),
        Err(_) => Err("súbor sa nedá čítať"),
    };
    drop(o);
    Ok((meno, text))
}

/// **H372:** začiatok riadka, keď sa 1. oddiel karty nedal pripojiť (napr. `EBUSY` – iný proces ho práve má
/// pripojený len na čítanie); volajúci skúsi prenos znova ([`treba_skusit_znova`]).
pub const CHYBA_PRIPOJENIA: &str = "1. oddiel karty sa nedá pripojiť";

/// **H489:** začiatok riadka, keď sa hodnoty nedali uložiť, lebo kartu mal práve iný proces.
const KARTA_ZANEPRAZDNENA: &str = "karta je zaneprázdnená";

/// **H372:** prenos sa nespustil, lebo 1. oddiel sa nedal pripojiť (H489: alebo sa hodnoty nedali uložiť na
/// zaneprázdnenú kartu) – súbor ostal nedotknutý, treba skúsiť znova.
pub fn treba_skusit_znova(zaznam: &[String]) -> bool {
    zaznam.iter().any(|r| r.starts_with(CHYBA_PRIPOJENIA) || r.starts_with(KARTA_ZANEPRAZDNENA))
}

/// **H372:** riadky denníka pri súbore bez hodnôt (vzor, po prenose).
pub const BEZ_HODNOT: [&str; 2] =
    ["S3_ADRESA zdroj=ziadna dovod=v_subore_nie_je", "API_TOKENY prenos=nic dovod=v_subore_nie_je polia="];

/// Krátky kód z `Debug` (`ResourceBusy` → `resource_busy`).
fn kod_ladenia(x: &impl std::fmt::Debug) -> String {
    let mut k = String::new();
    for (i, c) in format!("{x:?}").chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            k.push('_');
        }
        k.push(c.to_ascii_lowercase());
    }
    k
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

    /// Porovnanie v stálom čase (medzery a pomlčky v zadanom sa ignorujú; dĺžka – 6 – nie je tajná). H92:
    /// `black_box` – prekladač nesmie porovnanie skrátiť pri prvom rozdielnom znaku.
    pub(crate) fn sedi(&self, zadany: &str) -> bool {
        let z: Vec<u8> = zadany.bytes().filter(|b| b.is_ascii_digit()).collect();
        let k = self.text.as_bytes();
        if z.len() != k.len() {
            return false;
        }
        let mut rozdiel = 0u8;
        for (x, y) in z.iter().zip(k) {
            rozdiel = std::hint::black_box(rozdiel | (x ^ y));
        }
        rozdiel == 0
    }
}

/// Adresa z domácej siete: súkromná IPv4 (RFC 1918), link-local, loopback; IPv6 link-local, ULA, loopback.
/// (Verejné adresy, zdieľaný priestor poskytovateľa 100.64/10 ani dokumentačné nie.) Loopback pre server rozhodne
/// [`klient_povoleny`].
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

/// Adresa je loopback (127.0.0.0/8, `::1`, aj `::ffff:127.x.x.x`).
fn je_loopback(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => a.is_loopback(),
        IpAddr::V6(a) => a.is_loopback() || a.to_ipv4_mapped().is_some_and(|v| v.is_loopback()),
    }
}

/// **H92: klient servera** (spojenie HTTP aj otázka objavenia): domáca sieť ([`je_lan`]); loopback len keď ho
/// nastavenie dovolí (skúšky) – na krabičke nie je prehliadač a cez loopback by sa dalo ísť len z krabičky samej
/// (napr. adresa podstrčená klientovi IPTV alebo doplnkov).
pub(crate) fn klient_povoleny(ip: IpAddr, loopback: bool) -> bool {
    if je_loopback(ip) { loopback } else { je_lan(ip) }
}

/// Meno hostiteľa v hlavičke `Host` (RFC 9110 §7.2, RFC 3986 §3.2.2): adresa IPv4, `[IPv6]` alebo meno `.local`
/// (mDNS) – iné meno nie (**DNS rebinding**: cudzia stránka, ktorej meno sa prepne na adresu krabičky, pošle svoje
/// meno). H92: adresa musí byť tá, na ktorú spojenie prišlo (`lokalna`, ak je známa), port len číslice,
/// za `]` len port, `localhost` len so skúšobným loopback.
pub(crate) fn hostitel_povoleny(host: &str, lokalna: Option<IpAddr>, loopback: bool) -> bool {
    let port_ok = |p: &str| (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
    let ip_ok = |ip: IpAddr| lokalna.is_none_or(|l| l == ip);
    if let Some(z) = host.strip_prefix('[') {
        let Some((a, zvysok)) = z.split_once(']') else { return false };
        let port = zvysok.is_empty() || zvysok.strip_prefix(':').is_some_and(port_ok);
        return port && a.parse::<std::net::Ipv6Addr>().is_ok_and(|a| ip_ok(IpAddr::V6(a)));
    }
    let meno = match host.rsplit_once(':') {
        Some((a, p)) if port_ok(p) => a,
        Some(_) => return false,
        None => host,
    };
    if let Ok(a) = meno.parse::<Ipv4Addr>() {
        return ip_ok(IpAddr::V4(a));
    }
    let m = meno.to_ascii_lowercase();
    let dns =
        m.split('.').all(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
    (m == "localhost" && loopback) || (dns && m.len() > 6 && m.ends_with(".local"))
}

/// **H92: žiadosť z vlastnej stránky alebo aplikácie, nie z cudzej stránky v prehliadači** (CSRF, RFC 6454
/// §7, Fetch Metadata): `Origin` chýba (aplikácia, `GET` vlastnej stránky) alebo je presne `http://<Host>`
/// (`null` nie); `Sec-Fetch-Site` chýba, `same-origin` alebo `none`. Cudzia stránka kód poslať nevie (vlastná
/// hlavička = predbežná otázka CORS, ktorú server nepovolí), toto je druhá poistka – zlý pokus sa ani nezapočíta.
pub(crate) fn povod_povoleny(z: &Ziadost) -> bool {
    let bez_80 = |t: &str| t.strip_suffix(":80").unwrap_or(t).to_ascii_lowercase();
    let povod = match (z.povod.as_deref(), z.host.as_deref()) {
        (None, _) => true,
        (Some(o), Some(h)) => o.strip_prefix("http://").is_some_and(|o| bez_80(o) == bez_80(h)),
        (Some(_), None) => false,
    };
    let stranka = z
        .fetch_site
        .as_deref()
        .is_none_or(|s| s.eq_ignore_ascii_case("same-origin") || s.eq_ignore_ascii_case("none"));
    povod && stranka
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
    /// H92: lehota na celú žiadosť (prevádzka [`LEHOTA_SPOJENIA`]; skúšky kratšia)
    pub lehota: Duration,
    /// H92: klienti z loopback (127.0.0.0/8, `::1`) – len skúšky ([`klient_povoleny`])
    pub loopback: bool,
    /// H92: len spojenia na túto adresu krabičky (tú, ktorú ukazuje TV) – nie cez iné rozhranie (druhá sieťová
    /// karta, VPN, zdieľanie cez USB); `None` = každá
    pub adresa: Option<IpAddr>,
}

impl NastavenieServera {
    /// Nastavenie v prevádzke: porty [`PORTY_HTTP`], objavenie [`PORT_OBJAVENIA`], lehota [`LEHOTA_SPOJENIA`],
    /// bez loopback.
    pub fn prevadzka(meno: String, jazyk: Jazyk) -> NastavenieServera {
        NastavenieServera {
            porty: PORTY_HTTP.to_vec(),
            port_objavenia: Some(PORT_OBJAVENIA),
            meno,
            jazyk,
            lehota: LEHOTA_SPOJENIA,
            loopback: false,
            adresa: None,
        }
    }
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
    /// nesprávne kódy spolu – zo všetkých spojení a adries (jeden kód = najviac [`NAJVIAC_ZLYCH_KODOV`] pokusov)
    zlych: u32,
    nastavenia: Box<dyn Nastavenia>,
    ns: NastavenieServera,
    posli: Box<dyn Fn(UdalostServera) + Send>,
    /// H92: server vypnutý hostiteľom (obrazovka zavretá, nový kód) – žiadosť rozčítaná pred vypnutím už neprejde
    stop: Arc<AtomicBool>,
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

pub(crate) fn dovod(stav: u16) -> &'static str {
    match stav {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        410 => "Gone",
        411 => "Length Required",
        413 => "Content Too Large",
        421 => "Misdirected Request",
        422 => "Unprocessable Content",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        505 => "HTTP Version Not Supported",
        _ => "Error",
    }
}

/// Hlavička odpovede – pevné polia (žiadna hodnota zo žiadosti; H92: žiadne `Access-Control-Allow-*` – prehliadač
/// cudzej stránke odpoveď neukáže ani nepovolí vlastnú hlavičku s kódom).
fn hlavicka_odpovede(o: &Odpoved) -> String {
    format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n\
         Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; \
         connect-src 'self'; form-action 'none'; frame-ancestors 'none'\r\n\r\n",
        o.stav,
        dovod(o.stav),
        o.druh,
        o.telo.len()
    )
}

fn posli_odpoved(s: &mut TcpStream, o: &Odpoved) {
    let h = hlavicka_odpovede(o);
    let _ = s.write_all(h.as_bytes());
    let _ = s.write_all(&o.telo);
    let _ = s.flush();
}

/// Žiadosť HTTP (len to, čo server potrebuje). `Debug` bez kódu.
#[derive(Default)]
pub(crate) struct Ziadost {
    pub(crate) metoda: String,
    pub(crate) cesta: String,
    pub(crate) host: Option<String>,
    pub(crate) kod: Option<String>,
    /// H92: `Origin` a `Sec-Fetch-Site` (žiadosť z cudzej stránky – [`povod_povoleny`])
    povod: Option<String>,
    fetch_site: Option<String>,
    pub(crate) dlzka: Option<u64>,
    /// bajty tela, ktoré prišli s hlavičkou
    pub(crate) zaciatok_tela: Vec<u8>,
}

impl std::fmt::Debug for Ziadost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Ziadost({} {}, kód {}, dĺžka {:?})",
            self.metoda,
            self.cesta,
            self.kod.is_some(),
            self.dlzka
        )
    }
}

/// Chyba čítania → stav HTTP: vypršaná lehota 408, inak 400.
pub(crate) fn stav_chyby_citania(e: &io::Error) -> u16 {
    if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) { 408 } else { 400 }
}

/// Prečíta hlavičku žiadosti (najviac [`NAJVIAC_HLAVICKA`]); chyba = stav HTTP. H92: koniec hlavičky sa hľadá len
/// v nových bajtoch (predtým vždy v celej – pri 1 bajte naraz kvadraticky veľa práce).
pub(crate) fn citaj_hlavicku(s: &mut impl Read) -> Result<Ziadost, u16> {
    let mut b = Vec::with_capacity(1024);
    let mut kus = [0u8; 1024];
    let koniec = loop {
        let n = match s.read(&mut kus) {
            Ok(0) => return Err(400),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(stav_chyby_citania(&e)),
        };
        let od = b.len().saturating_sub(3);
        b.extend_from_slice(&kus[..n]);
        if let Some(i) = b[od..].windows(4).position(|w| w == b"\r\n\r\n") {
            break od + i;
        }
        if b.len() > NAJVIAC_HLAVICKA {
            return Err(431);
        }
    };
    if koniec > NAJVIAC_HLAVICKA {
        return Err(431);
    }
    let mut z = rozober_hlavicku(&b[..koniec])?;
    z.zaciatok_tela = b[koniec + 4..].to_vec();
    Ok(z)
}

/// `tchar` (RFC 9110 §5.6.2) – znak mena metódy a poľa hlavičky.
fn je_tchar(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)
}

/// `token` (RFC 9110 §5.6.2).
fn je_token(t: &str) -> bool {
    !t.is_empty() && t.bytes().all(je_tchar)
}

/// **H92: rozbor hlavičky podľa RFC 9112 prísne** (server bez proxy, jedna žiadosť na spojenie – aj tak bez
/// dvojznačností, ktoré inde vedú k „request smuggling“): riadok žiadosti presne `metóda SP cieľ SP HTTP/1.x`;
/// meno poľa len `token` – **medzera pred dvojbodkou** (§5.1) aj **pokračovací riadok obs-fold** (§5.2) = 400;
/// v hodnote žiadne riadiace znaky (CR, LF, NUL – RFC 9110 §5.5); `Host` práve raz (§3.2); `Content-Length` práve
/// raz a len číslice (§6.3 – „+5“, „5, 5“ či dvakrát = 400); `Transfer-Encoding` (aj `chunked`) = 400 – telo len
/// s `Content-Length`; kód, `Origin` a `Sec-Fetch-Site` najviac raz.
fn rozober_hlavicku(h: &[u8]) -> Result<Ziadost, u16> {
    let h = std::str::from_utf8(h).map_err(|_| 400u16)?;
    let mut riadky = h.split("\r\n");
    let prvy: Vec<&str> = riadky.next().unwrap_or("").split(' ').collect();
    let &[metoda, cesta, verzia] = prvy.as_slice() else { return Err(400) };
    if !je_token(metoda) || !cesta.starts_with('/') || !cesta.bytes().all(|b| (0x21..0x7F).contains(&b)) {
        return Err(400);
    }
    match verzia {
        "HTTP/1.1" | "HTTP/1.0" => {}
        v if v.starts_with("HTTP/") && v.len() == 8 => return Err(505),
        _ => return Err(400),
    }
    let mut z = Ziadost { metoda: metoda.into(), cesta: cesta.into(), ..Ziadost::default() };
    let mut host = false;
    for r in riadky {
        let Some((k, v)) = r.split_once(':') else { return Err(400) };
        if !je_token(k) || !v.bytes().all(|b| b == b'\t' || (b' '..0x7F).contains(&b) || b >= 0x80) {
            return Err(400);
        }
        let v = v.trim_matches([' ', '\t']);
        let pole = match k.to_ascii_lowercase().as_str() {
            "host" => {
                host = true;
                &mut z.host
            }
            HLAVICKA_KODU => &mut z.kod,
            "origin" => &mut z.povod,
            "sec-fetch-site" => &mut z.fetch_site,
            "content-length" => {
                if z.dlzka.is_some() || v.is_empty() || !v.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(400);
                }
                // len číslice: priveľké číslo (aj mimo u64) = priveľké telo
                z.dlzka = Some(v.parse().unwrap_or(u64::MAX));
                continue;
            }
            "transfer-encoding" => return Err(400),
            _ => continue,
        };
        if pole.replace(v.to_string()).is_some() {
            return Err(400);
        }
    }
    if !host && verzia == "HTTP/1.1" {
        return Err(400);
    }
    Ok(z)
}

/// Dočíta telo (najviac [`NAJVIAC_TELO`]); bez `Content-Length` 411.
fn citaj_telo(s: &mut impl Read, z: &Ziadost) -> Result<Vec<u8>, u16> {
    let n = z.dlzka.ok_or(411u16)?;
    if n > NAJVIAC_TELO as u64 {
        return Err(413);
    }
    let n = n as usize;
    let mut b = z.zaciatok_tela.clone();
    b.truncate(n);
    let mut kus = vec![0u8; n - b.len()];
    s.read_exact(&mut kus).map_err(|e| stav_chyby_citania(&e))?;
    b.extend_from_slice(&kus);
    Ok(b)
}

/// **H92: čítanie so spoločnou lehotou pre celú žiadosť** – každé čítanie čaká najviac do konca lehoty (pomalé
/// spojenie po bajtoch ju nepredĺži).
pub(crate) struct SLehotou<'a> {
    pub(crate) s: &'a TcpStream,
    pub(crate) koniec: Instant,
}

impl Read for SLehotou<'_> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let zostava = self.koniec.saturating_duration_since(Instant::now());
        if zostava.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.s.set_read_timeout(Some(zostava))?;
        let mut s = self.s;
        s.read(b)
    }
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
        if self.stop.load(Ordering::SeqCst) {
            return Err((Odpoved::chyba(410, "vypnute"), Potom::Koniec));
        }
        if self.kod.vyprsal(Instant::now()) {
            (self.posli)(UdalostServera::Vyprsal);
            return Err((Odpoved::chyba(410, "vyprsal"), Potom::Koniec));
        }
        match z.kod.as_deref() {
            Some(k) if self.kod.sedi(k) => Ok(()),
            // H92: hodnota bez číslic (prázdne pole na stránke) nie je pokus – nič neskúša, len by minula pokusy
            Some(k) if k.bytes().any(|b| b.is_ascii_digit()) => {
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
            _ => Err((Odpoved::chyba(401, "kod"), Potom::Dalej)),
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

    /// **Obslúži jednu žiadosť** (H92: bez zásuvky – čítanie `r`, adresa, na ktorú spojenie prišlo, `lokalna`;
    /// odpoveď pošle volajúci) – aj pre fuzzing. Poradie kontrol: tvar žiadosti → `Host` → pôvod (len API) →
    /// telo → kód → JSON → uloženie.
    fn obsluz(&mut self, r: &mut impl Read, lokalna: Option<IpAddr>) -> (Odpoved, Potom) {
        let z = match citaj_hlavicku(r) {
            Ok(z) => z,
            Err(stav) => {
                return (Odpoved::chyba(stav, if stav == 408 { "lehota" } else { "ziadost" }), Potom::Dalej);
            }
        };
        match z.host.as_deref() {
            None => return (Odpoved::chyba(400, "hostitel"), Potom::Dalej),
            Some(h) if !hostitel_povoleny(h, lokalna, self.ns.loopback) => {
                return (Odpoved::chyba(421, "hostitel"), Potom::Dalej);
            }
            Some(_) => {}
        }
        let cesta = z.cesta.split('?').next().unwrap_or("");
        // stránka (bez údajov) aj z odkazu cudzej stránky; API len z vlastnej stránky alebo aplikácie
        if cesta == "/api/nastavenia" && !povod_povoleny(&z) {
            return (Odpoved::chyba(403, "povod"), Potom::Dalej);
        }
        match (z.metoda.as_str(), cesta) {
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
            ("POST", "/api/nastavenia") => match citaj_telo(r, &z) {
                Err(stav) => (
                    Odpoved::chyba(
                        stav,
                        match stav {
                            413 => "velke",
                            408 => "lehota",
                            _ => "ziadost",
                        },
                    ),
                    Potom::Dalej,
                ),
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
        }
    }
}

/// **H92: odpovedať na datagram objavenia?** Len presná otázka [`ZIADOST_OBJAVENIA`] (najviac s koncom riadka – nie
/// dlhší ani orezaný datagram), z domácej siete ([`klient_povoleny`]) a z neprivilegovaného portu (≥ 1024 – odpoveď
/// sa nedá odraziť na službu ako echo či DNS inej krabičky).
fn odpovedat_na_objavenie(d: &[u8], od: SocketAddr, loopback: bool) -> bool {
    let d = d.strip_suffix(b"\n").unwrap_or(d);
    let d = d.strip_suffix(b"\r").unwrap_or(d);
    d == ZIADOST_OBJAVENIA && od.port() >= 1024 && klient_povoleny(od.ip(), loopback)
}

/// **H92: odpoveď objavenia** – JSON s menom krabičky a portom, najviac [`NASOBOK_OBJAVENIA`] × dĺžka otázky (meno sa
/// skráti na hranici znaku; riadiace znaky preč).
fn odpoved_objavenia(meno: &str, port: u16) -> Vec<u8> {
    let najviac = ZIADOST_OBJAVENIA.len() * NASOBOK_OBJAVENIA;
    let mut m: String = meno.chars().filter(|c| !c.is_control()).take(najviac).collect();
    loop {
        let t = Json::Objekt(vec![
            ("api".into(), Json::from(VERZIA_API)),
            ("sluzba".into(), Json::from("orchidea-nastavenia")),
            ("meno".into(), Json::from(m.as_str())),
            ("port".into(), Json::from(u32::from(port))),
        ])
        .zapis();
        if t.len() <= najviac || m.pop().is_none() {
            return t.into_bytes();
        }
    }
}

/// **H101 (nález kontroly 9):** odošle odpoveď objavenia zo zásuvky objavenia (port 47474). `zdroj`: `None` =
/// adresa krabičky nie je určená (adresu odosielateľa zvolí smerovanie, ako pred H92); `Some(Some(a))` = z adresy
/// `a`, ktorú ukazuje TV (H92); `Some(None)` = adresa IPv6 (objavenie je IPv4) – bez odpovede. Keď sa z adresy TV
/// odoslať nedá (adresa medzitým zmizla), odpoveď nejde – inú adresu by server aj tak odmietol.
fn odpovedz_na_objavenie(
    u: &UdpSocket,
    odpoved: &[u8],
    komu: SocketAddr,
    zdroj: Option<Option<Ipv4Addr>>,
) -> io::Result<usize> {
    match (zdroj, komu) {
        (None, _) => u.send_to(odpoved, komu),
        (Some(Some(a)), SocketAddr::V4(k)) => crate::sys::posli_z_adresy(u, odpoved, k, a),
        _ => Err(io::Error::new(io::ErrorKind::Unsupported, "objavenie len IPv4")),
    }
}

/// **H92: obmedzenie odpovedí objavenia** – najviac [`NAJVIAC_OBJAVENI_ZA_S`] v jednom sekundovom okne (všetkým
/// spolu; zaplavenie otázkami neurobí z krabičky zdroj prevádzky).
#[derive(Debug, Default)]
struct Obmedzovac {
    okno: Option<Instant>,
    pocet: u32,
}

impl Obmedzovac {
    fn smie(&mut self, teraz: Instant) -> bool {
        if !self.okno.is_some_and(|o| teraz.saturating_duration_since(o) < Duration::from_secs(1)) {
            self.okno = Some(teraz);
            self.pocet = 0;
        }
        if self.pocet >= NAJVIAC_OBJAVENI_ZA_S {
            return false;
        }
        self.pocet += 1;
        true
    }
}

/// **Spustí server nastavení** (HTTP na prvom voľnom z `ns.porty`, objavenie UDP) – vlákno s najnižšou prioritou;
/// udalosti pre obrazovku cez `posli`. Server skončí po uložení, priveľa zlých kódoch, vypršaní kódu (pri ďalšej
/// žiadosti) alebo [`ServerNastaveni::zastav`] (obrazovka zavretá, lehota 10 min – stráži hostiteľ). Spojenia
/// po jednom (jedno vlákno – súbežné spojenia čakajú vo fronte jadra), každé najviac `ns.lehota` na žiadosť.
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
        let odpoved = odpoved_objavenia(&ns.meno, port);
        let loopback = ns.loopback;
        // H92: odpoveď z adresy, ktorú ukazuje TV (server iné neprijme) – nie z adresy, ktorú zvolí smerovanie
        // (krabička v sieti káblom aj cez Wi-Fi); otázky ostávajú na všetkých adresách (vysielanie).
        // H101 (nález 9): a z portu objavenia (predtým z náhodného portu druhej zásuvky – Windows Firewall odpoveď
        // na otázku na konkrétnu adresu pustí len z adresy a portu, kam otázka išla): tá istá zásuvka, adresa
        // odosielateľa cez IP_PKTINFO (`sys::posli_z_adresy`)
        let zdroj = ns.adresa.map(|a| match a {
            IpAddr::V4(v) => Some(v),
            IpAddr::V6(_) => None,
        });
        let stop = stop.clone();
        std::thread::Builder::new()
            .name("objavenie".into())
            .spawn(move || {
                let _ = crate::sys::nizka_priorita();
                // poistka: aj bez zobudenia sa raz za 30 s pozrie, či má skončiť
                let _ = u.set_read_timeout(Some(Duration::from_secs(30)));
                let mut obmedzenie = Obmedzovac::default();
                // väčší datagram sa oreže na 64 B – a nezhoduje sa s otázkou
                let mut b = [0u8; 64];
                loop {
                    match u.recv_from(&mut b) {
                        _ if stop.load(Ordering::SeqCst) => break,
                        Ok((n, od)) => {
                            if odpovedat_na_objavenie(&b[..n], od, loopback)
                                && obmedzenie.smie(Instant::now())
                            {
                                let _ = odpovedz_na_objavenie(&u, &odpoved, od, zdroj);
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
    let mut o = Obsluha { kod, zlych: 0, nastavenia, ns, posli, stop: stop.clone() };
    let stop2 = stop.clone();
    let vlakno = std::thread::Builder::new().name("nastavenia-siet".into()).spawn(move || {
        let _ = crate::sys::nizka_priorita();
        for spojenie in listener.incoming() {
            if stop2.load(Ordering::SeqCst) {
                break;
            }
            let Ok(mut s) = spojenie else {
                // H92: chyba prijatia (napr. došli popisovače súborov) – odstup, nie slučka naprázdno
                std::thread::sleep(Duration::from_millis(200));
                continue;
            };
            let _ = s.set_write_timeout(Some(LEHOTA_SPOJENIA));
            if !s.peer_addr().is_ok_and(|a| klient_povoleny(a.ip(), o.ns.loopback)) {
                posli_odpoved(&mut s, &Odpoved::chyba(403, "len_domaca_siet"));
                continue;
            }
            let lokalna = s.local_addr().ok().map(|a| a.ip());
            if o.ns.adresa.is_some_and(|a| lokalna != Some(a)) {
                posli_odpoved(&mut s, &Odpoved::chyba(403, "rozhranie"));
                continue;
            }
            let (odpoved, potom) =
                o.obsluz(&mut SLehotou { s: &s, koniec: Instant::now() + o.ns.lehota }, lokalna);
            posli_odpoved(&mut s, &odpoved);
            if potom == Potom::Koniec {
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
        assert_eq!(prenes_zo_suboru(&m, None, &mut uloz), BEZ_HODNOT, "vzor bez hodnôt – nič");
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
        // H92: prepísané na mieste (celá stará dĺžka), potom skrátené na nový text
        assert_eq!(po, text_po_prenose(Some("7. 12. 2026"), None));
        for x in &r {
            assert!(!x.contains(KLUC) && !x.contains(TOKEN), "{x}");
        }
        assert_eq!(prenes_zo_suboru(&m, None, &mut uloz), BEZ_HODNOT, "druhý štart nič");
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
        assert_eq!(prenes_zo_suboru_s(&m, None, &mut uloz, &mut nove), BEZ_HODNOT, "druhý štart nič");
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

    /// **H372 – celá cesta S3 `https://` bez portu (krabička):** 1. oddiel kľúča presne ako po skúške Zapisovača
    /// (`sadic`: `h372_s3_https_cela_cesta` – „Pre používateľa“ s `https://example.org`, „Zapísať“ s prázdnym poľom)
    /// → KLÍČ pri štarte prenesie adresu do slotu `server` S3 (vlákno S3 potom hlási „server áno, nespárované“ –
    /// Domov → S3 ukáže párovanie) aj IPTV; riadok `S3_ADRESA zdroj=subor dovod=prenesena` bez adresy. Chyba iného
    /// poľa (obec vo viacerých krajoch) adresu S3 ani IPTV nezahodí (`prenesena_samostatne`); súbor bez adresy →
    /// `zdroj=ziadna`.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h372_s3_adresa_z_obrazu_pouzivatela() {
        use crate::nastavenia_krabicky::{DalsieNastavenia, skusky::dalsie};
        const NA_KLUCI: &str = include_str!("../data/skuska-h372-api-tokeny.txt");
        // (v repozitári LF – .gitattributes; Zapisovač píše CRLF, krabička číta oba)
        assert!(
            NA_KLUCI.lines().any(|r| r.trim_end() == "s3_adresa=https://example.org"),
            "súbor zo Zapisovača"
        );
        assert_eq!(crate::s3::over_adresu("https://example.org").as_deref(), Ok("https://example.org"));
        let d = docasny("subor-h372");
        let koren = d.join("koren");
        let m = crate::s3::Priecinok(koren.clone());
        let s3 = crate::s3::Priecinok(d.join("S3"));
        let mut uloz = |_: &Zmena| -> Result<(), String> { Ok(()) };
        let otazky = Arc::new(Mutex::new(Vec::new()));
        let mut nove = || Some(DalsieNastavenia { zo_suboru: true, ..dalsie(&d, otazky.clone()) });
        for (subor, dovod) in [
            (NA_KLUCI.to_string(), "prenesena"),
            (NA_KLUCI.replace("pocasie_obec=", "pocasie_obec=Belá"), "prenesena_samostatne"),
        ] {
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&koren).unwrap();
            std::fs::write(koren.join("SKLENIK.TXT"), "# x\nrezim=pouzivatel\n").unwrap();
            assert_eq!(crate::s3::adresa_servera(&s3).unwrap(), None);
            std::fs::write(koren.join(SUBOR_TOKENOV), &subor).unwrap();
            let r = prenes_zo_suboru_s(&m, None, &mut uloz, &mut nove);
            assert!(r.contains(&format!("S3_ADRESA zdroj=subor dovod={dovod}")), "{r:?}");
            assert!(r.contains(&format!("IPTV_ZDROJ zdroj=subor dovod={dovod}")), "{r:?}");
            assert_eq!(
                crate::s3::adresa_servera(&s3).unwrap().as_deref(),
                Some("https://example.org"),
                "S3 má server ({dovod})"
            );
            let iptv = std::fs::read_dir(d.join("IPTV")).map(|r| r.count()).unwrap_or(0);
            assert!(iptv > 0, "IPTV uložené ({dovod}): {r:?}");
            for x in &r {
                assert!(
                    !x.contains("example.org") && !x.contains("iptv.example") && !x.contains("heslo-iptv"),
                    "{x}"
                );
            }
            let po = std::fs::read_to_string(koren.join(SUBOR_TOKENOV)).unwrap();
            assert!(!po.contains("example.org") && !po.contains("heslo-iptv"), "{po}");
        }
        assert!(otazky.lock().unwrap().is_empty(), "S3 zo súboru bez otázky do siete");
        // druhý štart: súbor bez adresy – adresa ostane, denník povie prečo zo súboru nič
        let r = prenes_zo_suboru_s(&m, None, &mut uloz, &mut nove);
        assert_eq!(r, BEZ_HODNOT);
        assert_eq!(crate::s3::adresa_servera(&s3).unwrap().as_deref(), Some("https://example.org"));
        // zlý tvar samotnej adresy – dôvod v denníku
        std::fs::write(koren.join(SUBOR_TOKENOV), "s3_adresa=http://\r\ntmdb=\r\n").unwrap();
        let r = prenes_zo_suboru_s(&m, None, &mut uloz, &mut nove);
        assert!(r.contains(&"S3_ADRESA zdroj=ziadna dovod=zly_tvar".to_string()), "{r:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H489:** kartu má pri ukladaní iný proces (`EBUSY` aj po čakaní) – súbor s hodnotami ostane a prenos sa zopakuje;
    /// predtým sa prepísal bez nich a zadaný kľúč sa stratil.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h489_subor_tokenov_prezije_zaneprazdnenu_kartu() {
        let d = docasny("h489-zaneprazdnena");
        std::fs::create_dir_all(&d).unwrap();
        let k = crate::karta_pripojenie::skusobne_jadro::Karta::nova("tokeny");
        let sledovanie = crate::pozrete::KartaSledovania(k.oddiely());
        let subor = d.join(SUBOR_TOKENOV);
        std::fs::write(&subor, format!("tmdb={KLUC}\r\n")).unwrap();
        let m = crate::s3::Priecinok(d.clone());
        let mut uloz = |z: &Zmena| {
            let n = sklenik_korene::sledovanie::Nastavenie::so_zmenou(None, z, 1_796_472_000);
            crate::pozrete::uloz_na_kartu(&sledovanie, &n, None).map_err(|e| format!("{:?}", e.kind()))
        };
        k.zaneprazdni(u32::MAX);
        let r = prenes_zo_suboru_s(&m, None, &mut uloz, &mut || None);
        assert!(treba_skusit_znova(&r), "{r:?}");
        assert!(r.iter().all(|x| !x.contains(KLUC)), "{r:?}");
        assert!(std::fs::read_to_string(&subor).unwrap().contains(KLUC), "hodnota v súbore ostala");
        k.uvolni();
        let r = prenes_zo_suboru_s(&m, None, &mut uloz, &mut || None);
        assert!(!treba_skusit_znova(&r), "{r:?}");
        assert!(!std::fs::read_to_string(&subor).unwrap().contains(KLUC), "po prenose bez hodnoty");
        let n = crate::pozrete::nastavenie_na_karte(&sledovanie).unwrap().unwrap();
        assert_eq!(n.kluc_tmdb(), Some(KLUC));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H372 (O1/O2, nález Fable):** prenos so skúšobnými miestami, ktoré pri otvorení **držia zámok karty** ako
    /// skutočná karta – uloženie (S3, IPTV, Wi-Fi, sledovanie) otvára kartu samo; pred opravou vlákno navždy viselo
    /// (súbor neprepísaný, nič neuložené). Súbory H68 (tokeny), H79 (S3, IPTV, Wi-Fi, jazyky) a H339/H372 (kľúč
    /// u používateľa) – každý do 10 s, uložené a prepísané, bez riadka `KARTA_VNORENE`.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h372_prenos_so_zamkom_karty() {
        use crate::nastavenia_krabicky::{
            DalsieNastavenia,
            skusky::{dalsie, miesta_so_zamkom},
        };
        let h79 = vzor_suboru()
            .replace("tmdb=", &format!("tmdb={KLUC}"))
            .replace("s3_adresa=", "s3_adresa=10.0.0.5:7")
            .replace("iptv_adresa=", "iptv_adresa=iptv.example:8080")
            .replace("iptv_meno=", "iptv_meno=pouzivatel")
            .replace("iptv_heslo=", "iptv_heslo=heslo-iptv-77")
            .replace("jazyky_titulkov=", "jazyky_titulkov=odobrat")
            .replace("wifi=", "wifi=Domov")
            .replace("wifi_heslo=", "wifi_heslo=heslo-wifi-tajne-42");
        for (meno, subor) in [
            ("h68", format!("tmdb={KLUC}\r\n")),
            ("h79", h79),
            ("h372", include_str!("../data/skuska-h372-api-tokeny.txt").to_string()),
        ] {
            let d = docasny(&format!("zamok-{meno}"));
            let koren = d.join("koren");
            std::fs::create_dir_all(&koren).unwrap();
            std::fs::write(koren.join("SKLENIK.TXT"), "# x\nmeno=obyvacka\nrezim=pouzivatel\n").unwrap();
            std::fs::write(koren.join(SUBOR_TOKENOV), &subor).unwrap();
            let (tx, rx) = std::sync::mpsc::channel();
            let dd = d.clone();
            std::thread::spawn(move || {
                let m = crate::s3::PriecinokSoZamkom(dd.join("koren"));
                let sled = crate::s3::PriecinokSoZamkom(dd.join("SLEDOVANIE"));
                // ako `pozrete::zmen` → `uloz_na_kartu`: uloženie tokenu otvára kartu
                let mut uloz = |z: &Zmena| -> Result<(), String> {
                    let o = sled.otvor().map_err(|e| format!("{:?}", e.kind()))?;
                    std::fs::write(o.priecinok().join("zmena.txt"), z.popis()).map_err(|e| e.to_string())
                };
                let otazky = Arc::new(Mutex::new(Vec::new()));
                let mut nove = || {
                    Some(DalsieNastavenia {
                        zo_suboru: true,
                        miesta: miesta_so_zamkom(&dd),
                        ..dalsie(&dd, otazky.clone())
                    })
                };
                let r = prenes_zo_suboru_s(&m, None, &mut uloz, &mut nove);
                let _ = tx.send((r, crate::s3::vlakno_drzi_kartu()));
            });
            let (r, drzi) =
                rx.recv_timeout(Duration::from_secs(10)).expect("prenos visí – vnorené otvorenie karty");
            assert!(!drzi, "{meno}: karta ostala zamknutá");
            assert!(r.iter().any(|x| x.starts_with("API_TOKENY prenos=ok")), "{meno}: {r:?}");
            assert!(r.iter().all(|x| !x.contains("sa neuložil") && !x.contains("nedá")), "{meno}: {r:?}");
            let po = std::fs::read_to_string(koren.join(SUBOR_TOKENOV)).unwrap();
            assert!(po.contains("prenesené do krabičky") && !po.contains(KLUC), "{meno}: {po}");
            if meno != "h68" {
                assert!(
                    crate::s3::adresa_servera(&crate::s3::Priecinok(d.join("S3"))).unwrap().is_some(),
                    "{meno}"
                );
            }
            let _ = std::fs::remove_dir_all(&d);
        }
        // vnorené otvorenie v tom istom vlákne: chyba, nie visenie
        let d = docasny("zamok-vnorene");
        let a = crate::s3::PriecinokSoZamkom(d.join("a"));
        let o = a.otvor().unwrap();
        let e = crate::s3::PriecinokSoZamkom(d.join("b")).otvor().unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::WouldBlock);
        drop(o);
        assert!(crate::s3::PriecinokSoZamkom(d.join("b")).otvor().is_ok(), "po zatvorení znova áno");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H372 – idempotencia:** výpadok prúdu po uložení, pred prepisom súboru → pri ďalšom štarte sa ten istý súbor
    /// prenesie znova; IPTV ostane **jeden** zdroj, S3 tá istá adresa.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h372_opakovany_prenos_bez_druheho_zdroja_iptv() {
        use crate::nastavenia_krabicky::{DalsieNastavenia, skusky::dalsie};
        let subor = include_str!("../data/skuska-h372-api-tokeny.txt");
        let d = docasny("idempotencia");
        let koren = d.join("koren");
        std::fs::create_dir_all(&koren).unwrap();
        let m = crate::s3::Priecinok(koren.clone());
        let mut uloz = |_: &Zmena| -> Result<(), String> { Ok(()) };
        let mut nove =
            || Some(DalsieNastavenia { zo_suboru: true, ..dalsie(&d, Arc::new(Mutex::new(Vec::new()))) });
        for _ in 0..3 {
            std::fs::write(koren.join(SUBOR_TOKENOV), subor).unwrap();
            let r = prenes_zo_suboru_s(&m, None, &mut uloz, &mut nove);
            assert!(r.iter().any(|x| x.starts_with("API_TOKENY prenos=ok")), "{r:?}");
        }
        let mut u = crate::iptv::UlozenieIptv(crate::nastavenia_krabicky::skusky::miesta(&d).iptv);
        let zoznam = lyra_iptv::ZoznamZdrojov::nacitaj(&mut u).unwrap();
        assert_eq!(zoznam.zdroje.len(), 1, "jeden zdroj IPTV");
        assert_eq!(
            crate::s3::adresa_servera(&crate::s3::Priecinok(d.join("S3"))).unwrap().as_deref(),
            Some("https://example.org")
        );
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
        for id in crate::nastavenia_krabicky::POLIA_SETRICA.iter().chain(&[
            "vzhlad_obdobia",
            "okraje_tv",
            "s3_verzia",
            "s3_serialy",
            "s3_domov_riadky",
            "s3_zoznamy_stlpce",
            "iptv_auto",
            "iptv_kvalita_filmov",
        ]) {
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
        for h in [
            "192.168.1.5",
            "192.168.1.5:8080",
            "[fe80::1]:80",
            "[fe80::1]",
            "krabicka.local",
            "Krabicka.LOCAL:80",
        ] {
            assert!(hostitel_povoleny(h, None, false), "{h}");
        }
        for h in [
            "zly.example",
            "zly.example:80",
            "192.168.1.5.zly.example",
            ".local",
            "a..local",
            "[nie]",
            "[fe80::1]x",
            "[fe80::1]:",
            "[fe80::1",
            "192.168.1.5:",
            "192.168.1.5:abc",
            "192.168.1.5:123456",
            "fe80::1",
            "localhost:80",
            "",
            "a@192.168.1.5",
            "0x7f.1",
        ] {
            assert!(!hostitel_povoleny(h, None, false), "{h}");
        }
        // H92: localhost len so skúšobným loopback; adresa musí byť tá, na ktorú spojenie prišlo
        assert!(hostitel_povoleny("localhost:80", None, true));
        let l = Some(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 5)));
        assert!(hostitel_povoleny("192.168.1.5:80", l, false) && !hostitel_povoleny("192.168.1.6", l, false));
        assert!(!hostitel_povoleny("[fe80::1]", l, false) && hostitel_povoleny("box.local", l, false));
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
            lehota: LEHOTA_SPOJENIA,
            loopback: true,
            adresa: None,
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
            lehota: LEHOTA_SPOJENIA,
            loopback: true,
            adresa: None,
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

    // -----------------------------------------------------------------------------------------------------------
    // H92: bezpečnostná revízia – negatívne skúšky a fuzzing (vlastný generátor, bez cudzích knižníc)
    // -----------------------------------------------------------------------------------------------------------

    /// Rozbor hlavičky z bajtov (ako zo spojenia).
    fn rozober(t: &[u8]) -> Result<Ziadost, u16> {
        citaj_hlavicku(&mut io::Cursor::new(t.to_vec()))
    }

    /// **H92: rozbor hlavičky prísne podľa RFC 9112** – chunked, dvojitý alebo zlý `Content-Length`, medzera pred
    /// dvojbodkou, obs-fold, CR/LF/NUL v hodnote, dvojitý `Host`, zlý riadok žiadosti; nekonečný prúd bez konca
    /// hlavičky sa prestane čítať pri limite.
    #[test]
    fn h92_rozbor_hlavicky_prisne() {
        let ok =
            rozober(b"GET /api/nastavenia?x HTTP/1.1\r\nHost: 192.168.1.5\r\nX-Orchidea-Kod: 123456\r\n\r\n");
        let z = ok.unwrap();
        assert_eq!(
            (z.metoda.as_str(), z.host.as_deref(), z.kod.as_deref()),
            ("GET", Some("192.168.1.5"), Some("123456"))
        );
        assert!(!format!("{z:?}").contains("123456"), "Debug bez kódu");
        let z = rozober(b"POST / HTTP/1.1\r\nHost: a.local\r\nContent-Length:  7 \r\n\r\n{}").unwrap();
        assert_eq!((z.dlzka, z.zaciatok_tela.as_slice()), (Some(7), &b"{}"[..]));
        assert!(rozober(b"GET / HTTP/1.0\r\n\r\n").is_ok_and(|z| z.host.is_none()), "HTTP/1.0 bez Host");
        let h = "Host: 127.0.0.1\r\n";
        for (zla, stav) in [
            (format!("POST /api/nastavenia HTTP/1.1\r\n{h}Transfer-Encoding: chunked\r\n\r\n"), 400),
            (
                format!(
                    "POST /api/nastavenia HTTP/1.1\r\n{h}Transfer-Encoding: chunked\r\nContent-Length: 5\r\n\r\n"
                ),
                400,
            ),
            (format!("POST /api/nastavenia HTTP/1.1\r\n{h}transfer-encoding: identity\r\n\r\n"), 400),
            (format!("POST / HTTP/1.1\r\n{h}Content-Length: 5\r\nContent-Length: 5\r\n\r\n"), 400),
            (format!("POST / HTTP/1.1\r\n{h}Content-Length: 5\r\nContent-Length: 6\r\n\r\n"), 400),
            (format!("POST / HTTP/1.1\r\n{h}Content-Length: 5, 5\r\n\r\n"), 400),
            (format!("POST / HTTP/1.1\r\n{h}Content-Length: +5\r\n\r\n"), 400),
            (format!("POST / HTTP/1.1\r\n{h}Content-Length: -1\r\n\r\n"), 400),
            (format!("POST / HTTP/1.1\r\n{h}Content-Length: 0x10\r\n\r\n"), 400),
            (format!("POST / HTTP/1.1\r\n{h}Content-Length:\r\n\r\n"), 400),
            (format!("POST / HTTP/1.1\r\n{h}Content-Length : 5\r\n\r\n"), 400),
            (format!("POST / HTTP/1.1\r\n{h} Content-Length: 5\r\n\r\n"), 400),
            (format!("GET / HTTP/1.1\r\n{h}X-A: a\r\n b\r\n\r\n"), 400),
            (format!("GET / HTTP/1.1\r\n{h}X-A: a\tb\r\nX-B: a\nContent-Length: 5\r\n\r\n"), 400),
            (format!("GET / HTTP/1.1\r\n{h}X-A: a\rb\r\n\r\n"), 400),
            (format!("GET / HTTP/1.1\r\n{h}X-A: a\0b\r\n\r\n"), 400),
            (format!("GET / HTTP/1.1\r\n{h}X-A: a\u{7f}\r\n\r\n"), 400),
            (format!("GET / HTTP/1.1\r\n{h}{h}\r\n"), 400),
            (format!("GET / HTTP/1.1\r\n{h}X-Orchidea-Kod: 1\r\nx-orchidea-kod: 2\r\n\r\n"), 400),
            (format!("GET / HTTP/1.1\r\n{h}Origin: http://127.0.0.1\r\nOrigin: http://a\r\n\r\n"), 400),
            (format!("GET / HTTP/1.1\r\n{h}bez dvojbodky\r\n\r\n"), 400),
            (format!("GET / HTTP/1.1\r\n{h}: prazdne meno\r\n\r\n"), 400),
            ("GET / HTTP/1.1\r\nX-A: b\r\n\r\n".into(), 400),
            (format!("GET / HTTP/1.1 navyse\r\n{h}\r\n"), 400),
            (format!("GET  / HTTP/1.1\r\n{h}\r\n"), 400),
            (format!("GET http://127.0.0.1/ HTTP/1.1\r\n{h}\r\n"), 400),
            (format!("GET /a\u{7f} HTTP/1.1\r\n{h}\r\n"), 400),
            (format!("G(T / HTTP/1.1\r\n{h}\r\n"), 400),
            (format!("GET / HTTP/1.1x\r\n{h}\r\n"), 400),
            (format!("GET / HTTP/2.0\r\n{h}\r\n"), 505),
            (format!("\r\nGET / HTTP/1.1\r\n{h}\r\n"), 400),
        ] {
            assert_eq!(rozober(zla.as_bytes()).map(|_| ()), Err(stav), "{zla:?}");
        }
        assert_eq!(rozober(b"GET / HTTP/1.1\r\nHost: \xff\r\n\r\n").map(|_| ()), Err(400), "neplatné UTF-8");
        // telo: priveľké (aj mimo u64), bez dĺžky 411, neúplné
        let z =
            rozober(b"POST / HTTP/1.1\r\nHost: a.local\r\nContent-Length: 99999999999999999999999\r\n\r\n")
                .unwrap();
        assert_eq!(citaj_telo(&mut io::Cursor::new(Vec::new()), &z), Err(413));
        let z = rozober(b"POST / HTTP/1.1\r\nHost: a.local\r\n\r\n").unwrap();
        assert_eq!(citaj_telo(&mut io::Cursor::new(Vec::new()), &z), Err(411));
        let z = rozober(b"POST / HTTP/1.1\r\nHost: a.local\r\nContent-Length: 10\r\n\r\n{}").unwrap();
        assert_eq!(citaj_telo(&mut io::Cursor::new(b"[]".to_vec()), &z), Err(400));
        let mut c = io::Cursor::new(b"\"x\"\"navyse\"".to_vec());
        assert_eq!(
            citaj_telo(
                &mut c,
                &rozober(b"POST / HTTP/1.1\r\nHost: a.local\r\nContent-Length: 5\r\n\r\n{}").unwrap()
            ),
            Ok(b"{}\"x\"".to_vec())
        );
        // nekonečný prúd bez konca hlavičky: 431, prečítané najviac limit + 1 kus
        struct Nekonecny(usize);
        impl Read for Nekonecny {
            fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
                b.fill(b'a');
                self.0 += b.len();
                Ok(b.len())
            }
        }
        let mut n = Nekonecny(0);
        assert_eq!(citaj_hlavicku(&mut n).map(|_| ()), Err(431));
        assert!(n.0 <= NAJVIAC_HLAVICKA + 1024, "{}", n.0);
        // po 1 bajte (koniec hlavičky rozdelený medzi čítania) – nájde sa
        struct PoBajte(Vec<u8>, usize);
        impl Read for PoBajte {
            fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
                let Some(&x) = self.0.get(self.1) else { return Ok(0) };
                b[0] = x;
                self.1 += 1;
                Ok(1)
            }
        }
        let mut p = PoBajte(b"GET / HTTP/1.1\r\nHost: a.local\r\n\r\nTELO".to_vec(), 0);
        assert!(citaj_hlavicku(&mut p).is_ok_and(|z| z.zaciatok_tela.is_empty()));
    }

    /// Skúšobný server (loopback dovolený, kratšia lehota).
    fn skusobny_server(kod: &str, lehota: Duration, ulozene: Arc<Mutex<Vec<Zmena>>>) -> ServerNastaveni {
        let ns = NastavenieServera {
            porty: vec![0],
            port_objavenia: None,
            meno: "Krabička 05".into(),
            jazyk: Jazyk::Sk,
            lehota,
            loopback: true,
            adresa: None,
        };
        spusti(ns, Kod::pevny(kod, PLATNOST_KODU), Box::new(tokeny(ulozene)), Box::new(|_| {})).unwrap()
    }

    /// Surová žiadosť na server (vráti stav a celú odpoveď).
    fn surova(port: u16, ziadost: &[u8]) -> (u16, String) {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let _ = s.write_all(ziadost);
        let mut o = Vec::new();
        let _ = s.read_to_end(&mut o);
        let o = String::from_utf8_lossy(&o).to_string();
        (o.split(' ').nth(1).and_then(|x| x.parse().ok()).unwrap_or(0), o)
    }

    /// **H92: server – negatívne skúšky:** chunked, dvojitý `Content-Length`, iná adresa v `Host`, `Origin` cudzej
    /// stránky a `Sec-Fetch-Site: cross-site` (ani so správnym kódom; pokus sa nezapočíta), POST z prehliadača bez
    /// kódu (CSRF), prázdny kód; po 5 zlých kódoch (z rôznych spojení) 6. pokus neprejde ani so správnym kódom.
    #[test]
    fn h92_server_negativne_skusky() {
        let ulozene = Arc::new(Mutex::new(Vec::new()));
        let srv = skusobny_server("482913", LEHOTA_SPOJENIA, ulozene.clone());
        let p = srv.port();
        let telo = format!(r#"{{"hodnoty":{{"tmdb":"{KLUC}"}}}}"#);
        let post = |hlavicky: &str| {
            format!(
                "POST /api/nastavenia HTTP/1.1\r\nHost: 127.0.0.1:{p}\r\n{hlavicky}Content-Length: {}\r\n\r\n{telo}",
                telo.len()
            )
        };
        let kod = "X-Orchidea-Kod: 482913\r\n";
        // chunked a dvojitý Content-Length – 400, nič sa neuloží
        let chunked = format!(
            "POST /api/nastavenia HTTP/1.1\r\nHost: 127.0.0.1\r\n{kod}Transfer-Encoding: chunked\r\n\r\n{:x}\r\n{telo}\r\n0\r\n\r\n",
            telo.len()
        );
        assert_eq!(surova(p, chunked.as_bytes()).0, 400);
        assert_eq!(surova(p, post(&format!("{kod}Content-Length: 2\r\n")).as_bytes()).0, 400);
        // Host: iná adresa ako tá, na ktorú spojenie prišlo; meno (DNS rebinding); bez Host
        let get = |hlavicky: &str| format!("GET /api/nastavenia HTTP/1.1\r\n{hlavicky}{kod}\r\n");
        assert_eq!(surova(p, get("Host: 192.168.1.5\r\n").as_bytes()).0, 421);
        assert_eq!(surova(p, get("Host: zly.example\r\n").as_bytes()).0, 421);
        assert_eq!(surova(p, get("").as_bytes()).0, 400);
        // Origin cudzej stránky, null, Sec-Fetch-Site: cross-site/same-site – 403 aj so správnym kódom
        for h in [
            "Origin: http://zly.example\r\n",
            "Origin: null\r\n",
            "Origin: https://127.0.0.1\r\n",
            "Origin: http://127.0.0.1:1\r\n",
            "Sec-Fetch-Site: cross-site\r\n",
            "Sec-Fetch-Site: same-site\r\n",
        ] {
            let (s, o) = surova(p, post(&format!("{kod}{h}")).as_bytes());
            assert!(
                s == 403 && o.contains("\"povod\"") && !o.contains("Access-Control-Allow-Origin"),
                "{h}: {o}"
            );
        }
        // predbežná otázka CORS cudzej stránky (vlastná hlavička s kódom) – nepovolená, bez Access-Control-*
        let (s, o) = surova(
            p,
            b"OPTIONS /api/nastavenia HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: http://zly.example\r\n\
              Access-Control-Request-Method: POST\r\nAccess-Control-Request-Headers: x-orchidea-kod\r\n\r\n",
        );
        assert!(s == 403 && !o.to_ascii_lowercase().contains("access-control-allow"), "{o}");
        let (s, o) = surova(p, b"OPTIONS /api/nastavenia HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(s == 405 && !o.to_ascii_lowercase().contains("access-control-allow"), "{o}");
        // POST z prehliadača bez kódu (formulár cudzej stránky) a s prázdnym kódom – 401, pokus sa nepočíta
        let (s, o) = surova(p, post("Content-Type: text/plain\r\n").as_bytes());
        assert!(s == 401 && !o.contains("zostava_pokusov"), "{o}");
        let (s, o) = surova(p, post("X-Orchidea-Kod: \r\n").as_bytes());
        assert!(s == 401 && !o.contains("zostava_pokusov"), "{o}");
        assert!(ulozene.lock().unwrap().is_empty(), "nič sa neuložilo");
        // vlastná stránka (Origin = Host, same-origin) prejde – ešte GET, nech server beží
        let (s, o) = surova(
            p,
            get(&format!(
                "Host: 127.0.0.1:{p}\r\nOrigin: http://127.0.0.1:{p}\r\nSec-Fetch-Site: same-origin\r\n"
            ))
            .as_bytes(),
        );
        assert_eq!(s, 200, "{o}");
        // 5 zlých kódov (každý cez nové spojenie) → 429; 6. pokus ani so správnym kódom
        for i in 1..NAJVIAC_ZLYCH_KODOV {
            let (s, o) = surova(
                p,
                get(&format!("Host: 127.0.0.1\r\nX-Orchidea-Kod: 00000{i}\r\n")).replace(kod, "").as_bytes(),
            );
            assert!(
                s == 401 && o.contains(&format!("\"zostava_pokusov\":{}", NAJVIAC_ZLYCH_KODOV - i)),
                "{i}: {o}"
            );
        }
        assert_eq!(
            surova(p, get("Host: 127.0.0.1\r\nX-Orchidea-Kod: 999999\r\n").replace(kod, "").as_bytes()).0,
            429
        );
        let od = Instant::now();
        while srv.bezi() {
            assert!(od.elapsed() < Duration::from_secs(5), "server sa nevypol");
            std::thread::sleep(Duration::from_millis(10));
        }
        let siesty = TcpStream::connect((Ipv4Addr::LOCALHOST, p)).map(|_| surova(p, post(kod).as_bytes()).0);
        assert!(!matches!(siesty, Ok(200)), "6. pokus prešiel");
        assert!(ulozene.lock().unwrap().is_empty());
        srv.zastav_a_pockaj();
    }

    /// **H92: zlé kódy sa počítajú spolu** – obsluha nedostane adresu klienta vôbec (počet je jeden na server, nie
    /// na spojenie ani adresu); 5 zlých v rade → koniec, aj keď medzi nimi príde správny kód.
    #[test]
    fn h92_zle_kody_spolu_a_po_vypnuti() {
        let ulozene = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let mut o = Obsluha {
            kod: Kod::pevny("482913", PLATNOST_KODU),
            zlych: 0,
            nastavenia: Box::new(tokeny(ulozene.clone())),
            ns: NastavenieServera {
                porty: vec![],
                port_objavenia: None,
                meno: String::new(),
                jazyk: Jazyk::Sk,
                lehota: LEHOTA_SPOJENIA,
                loopback: false,
                adresa: None,
            },
            posli: Box::new(|_| {}),
            stop: stop.clone(),
        };
        let ziadaj = |o: &mut Obsluha, kod: &str| {
            let t =
                format!("GET /api/nastavenia HTTP/1.1\r\nHost: 192.168.1.5\r\nX-Orchidea-Kod: {kod}\r\n\r\n");
            let (odp, potom) =
                o.obsluz(&mut io::Cursor::new(t.into_bytes()), Some("192.168.1.5".parse().unwrap()));
            (odp.stav, potom)
        };
        for i in 1..NAJVIAC_ZLYCH_KODOV {
            assert_eq!(ziadaj(&mut o, &format!("1{i}")), (401, Potom::Dalej));
            assert_eq!(ziadaj(&mut o, "482-913"), (200, Potom::Dalej), "správny kód medzi zlými");
        }
        assert_eq!(ziadaj(&mut o, "1"), (429, Potom::Koniec));
        // vypnutý hostiteľom (nový kód, obrazovka zavretá) – ani správny kód
        o.zlych = 0;
        stop.store(true, Ordering::SeqCst);
        assert_eq!(ziadaj(&mut o, "482913"), (410, Potom::Koniec));
        assert!(ulozene.lock().unwrap().is_empty());
    }

    /// **H92: domáca sieť** – verejné adresy nie; loopback len v skúškach (server s `loopback: false` odmietne
    /// 127.0.0.1 a neodpovie ani na objavenie).
    #[test]
    fn h92_domaca_siet_bez_loopback() {
        for (a, ok) in [
            ("192.168.1.5", true),
            ("10.1.2.3", true),
            ("172.31.255.1", true),
            ("169.254.0.9", true),
            ("fe80::5", true),
            ("fd12::1", true),
            ("::ffff:10.0.0.1", true),
            ("8.8.8.8", false),
            ("100.64.0.1", false),
            ("172.32.0.1", false),
            ("192.0.2.1", false),
            ("0.0.0.0", false),
            ("255.255.255.255", false),
            ("2001:db8::1", false),
            ("2a00:1450::1", false),
            ("::ffff:8.8.8.8", false),
            ("127.0.0.1", false),
            ("127.9.9.9", false),
            ("::1", false),
            ("::ffff:127.0.0.1", false),
        ] {
            assert_eq!(klient_povoleny(a.parse().unwrap(), false), ok, "{a}");
        }
        assert!(
            klient_povoleny("127.0.0.1".parse().unwrap(), true)
                && klient_povoleny("::1".parse().unwrap(), true)
        );
        let ns = NastavenieServera {
            loopback: false,
            port_objavenia: Some(0),
            porty: vec![0],
            ..NastavenieServera::prevadzka("Krabička 05".into(), Jazyk::Sk)
        };
        let srv = spusti(
            ns,
            Kod::pevny("111111", PLATNOST_KODU),
            Box::new(tokeny(Arc::default())),
            Box::new(|_| {}),
        )
        .unwrap();
        let (s, o) = surova(srv.port(), b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(s == 403 && o.contains("len_domaca_siet"), "{o}");
        let udp = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        udp.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
        udp.send_to(ZIADOST_OBJAVENIA, (Ipv4Addr::LOCALHOST, srv.port_objavenia().unwrap())).unwrap();
        assert!(udp.recv_from(&mut [0u8; 256]).is_err(), "objavenie z loopback v prevádzke bez odpovede");
        srv.zastav_a_pockaj();
        // len adresa krabičky, ktorú ukazuje TV (127.0.0.2 = „rozhranie domácej siete“) – spojenie na inú adresu
        // tej istej krabičky (iné rozhranie) sa odmietne
        let ns = NastavenieServera {
            loopback: true,
            porty: vec![0],
            port_objavenia: Some(0),
            adresa: Some(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2))),
            ..NastavenieServera::prevadzka("Krabička 05".into(), Jazyk::Sk)
        };
        let srv = spusti(
            ns,
            Kod::pevny("111111", PLATNOST_KODU),
            Box::new(tokeny(Arc::default())),
            Box::new(|_| {}),
        )
        .unwrap();
        let (s, o) = surova(srv.port(), b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(s == 403 && o.contains("rozhranie"), "{o}");
        // objavenie odpovie z tej adresy (aj keď otázka prišla na inú); H101 (nález 9): aj z portu objavenia, nie
        // z náhodného (Windows Firewall – odpoveď na otázku na konkrétnu adresu len z adresy a portu otázky)
        let udp = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        udp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let p = srv.port_objavenia().unwrap();
        udp.send_to(ZIADOST_OBJAVENIA, (Ipv4Addr::LOCALHOST, p)).unwrap();
        let (_, od) = udp.recv_from(&mut [0u8; 256]).unwrap();
        assert_eq!(od, SocketAddr::from((Ipv4Addr::new(127, 0, 0, 2), p)));
        // otázka priamo na adresu, ktorú ukazuje TV – odpoveď presne z adresy a portu otázky
        udp.send_to(ZIADOST_OBJAVENIA, (Ipv4Addr::new(127, 0, 0, 2), p)).unwrap();
        let (n, od) = udp.recv_from(&mut [0u8; 256]).unwrap();
        assert_eq!((od, n > 0), (SocketAddr::from((Ipv4Addr::new(127, 0, 0, 2), p)), true));
        let mut t = TcpStream::connect((Ipv4Addr::new(127, 0, 0, 2), srv.port())).unwrap();
        t.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        t.write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.2\r\n\r\n").unwrap();
        let mut o = Vec::new();
        let _ = t.read_to_end(&mut o);
        assert!(o.starts_with(b"HTTP/1.1 200 "), "{}", String::from_utf8_lossy(&o));
        srv.zastav_a_pockaj();
    }

    /// **H92: pomalé spojenie** (po bajte, nič, neúplné telo) – server ho po lehote celej žiadosti ukončí (408)
    /// a hneď obslúži ďalšieho.
    #[test]
    fn h92_pomale_spojenie() {
        let lehota = Duration::from_millis(700);
        let srv = skusobny_server("482913", lehota, Arc::default());
        let p = srv.port();
        // 1. po bajte každých 100 ms – bez lehoty celej žiadosti by trvalo navždy
        let s = TcpStream::connect((Ipv4Addr::LOCALHOST, p)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut w = s.try_clone().unwrap();
        let pisar = std::thread::spawn(move || {
            let _ = w.write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Pomaly: ");
            for _ in 0..100 {
                if w.write_all(b"a").is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        let od = Instant::now();
        let mut o = Vec::new();
        let _ = (&s).read_to_end(&mut o);
        let trvalo = od.elapsed();
        assert!(o.starts_with(b"HTTP/1.1 408 "), "{}", String::from_utf8_lossy(&o));
        assert!(trvalo < Duration::from_secs(4), "{trvalo:?}");
        drop(s);
        pisar.join().unwrap();
        // 2. spojenie bez jediného bajtu; 3. neúplné telo
        let (s, _) = surova(p, b"");
        assert_eq!(s, 408);
        let (s, o) = surova(p, b"POST /api/nastavenia HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Orchidea-Kod: 482913\r\nContent-Length: 100\r\n\r\n{");
        assert!(s == 408 && o.contains("lehota"), "{o}");
        // ďalší klient hneď obslúžený
        let od = Instant::now();
        assert_eq!(surova(p, b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").0, 200);
        assert!(od.elapsed() < Duration::from_secs(2));
        srv.zastav_a_pockaj();
    }

    /// **H92: objavenie UDP** – len presná otázka, nie z privilegovaného portu ani verejnej adresy; odpoveď najviac
    /// 8× dlhšia ako otázka aj pri dlhom mene; najviac 8 odpovedí za sekundu.
    #[test]
    fn h92_objavenie_presne_kratke_obmedzene() {
        let lan: SocketAddr = "192.168.1.9:50000".parse().unwrap();
        let q = ZIADOST_OBJAVENIA;
        assert!(odpovedat_na_objavenie(q, lan, false));
        assert!(odpovedat_na_objavenie(b"ORCHIDEA-NASTAVENIA?\n", lan, false));
        assert!(odpovedat_na_objavenie(b"ORCHIDEA-NASTAVENIA?\r\n", lan, false));
        for zla in [
            &b" ORCHIDEA-NASTAVENIA?"[..],
            b"ORCHIDEA-NASTAVENIA?x",
            b"ORCHIDEA-NASTAVENIA",
            b"orchidea-nastavenia?",
            b"ORCHIDEA-NASTAVENIA?\n\n",
            b"",
        ] {
            assert!(!odpovedat_na_objavenie(zla, lan, false), "{:?}", String::from_utf8_lossy(zla));
        }
        assert!(!odpovedat_na_objavenie(q, "192.168.1.9:53".parse().unwrap(), false), "privilegovaný port");
        assert!(!odpovedat_na_objavenie(q, "8.8.8.8:50000".parse().unwrap(), false), "verejná adresa");
        assert!(
            !odpovedat_na_objavenie(q, "127.0.0.1:50000".parse().unwrap(), false),
            "loopback v prevádzke"
        );
        // dĺžka odpovede
        let najviac = q.len() * NASOBOK_OBJAVENIA;
        for meno in ["Krabička 05".to_string(), "ž".repeat(500), "a\u{0}\n\"\\".repeat(100), String::new()]
        {
            let o = odpoved_objavenia(&meno, 8080);
            assert!(o.len() <= najviac, "{} B", o.len());
            let j = orchidea_media::json::rozober(&o).unwrap();
            assert_eq!(j.kluc("port").and_then(Json::cele), Some(8080));
            let m = j.kluc("meno").and_then(Json::text).unwrap();
            assert!(
                meno.chars().filter(|c| !c.is_control()).collect::<String>().starts_with(&m)
                    && !m.contains('\0')
            );
        }
        assert!(
            String::from_utf8(odpoved_objavenia("Krabička 05", 80))
                .unwrap()
                .contains("\"meno\":\"Krabička 05\"")
        );
        // obmedzenie
        let mut ob = Obmedzovac::default();
        let t0 = Instant::now();
        let n = (0..30).filter(|i| ob.smie(t0 + Duration::from_millis(*i))).count();
        assert_eq!(n, NAJVIAC_OBJAVENI_ZA_S as usize);
        assert!(!ob.smie(t0 + Duration::from_millis(999)) && ob.smie(t0 + Duration::from_millis(1000)));
        // naživo: dávka 30 otázok → najviac 8 (+ 8 v ďalšom okne pri pomalom stroji) odpovedí, každá krátka
        let ns = NastavenieServera {
            porty: vec![0],
            port_objavenia: Some(0),
            loopback: true,
            ..NastavenieServera::prevadzka("ž".repeat(300), Jazyk::Sk)
        };
        let srv = spusti(
            ns,
            Kod::pevny("111111", PLATNOST_KODU),
            Box::new(tokeny(Arc::default())),
            Box::new(|_| {}),
        )
        .unwrap();
        let udp = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        udp.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
        let ciel = (Ipv4Addr::LOCALHOST, srv.port_objavenia().unwrap());
        udp.send_to(b"ORCHIDEA-NASTAVENIA?zle", ciel).unwrap();
        for _ in 0..30 {
            udp.send_to(q, ciel).unwrap();
        }
        let mut b = [0u8; 2048];
        let mut odpovedi = 0;
        while let Ok((n, _)) = udp.recv_from(&mut b) {
            assert!(n <= najviac, "{n} B");
            odpovedi += 1;
        }
        assert!((1..=2 * NAJVIAC_OBJAVENI_ZA_S as usize).contains(&odpovedi), "{odpovedi}");
        srv.zastav_a_pockaj();
    }

    /// **H92: súbor `API-TOKENY.TXT`** – koniec riadka CR, CRLF, LF; BOM; opakovaný kľúč (platí posledný);
    /// binárny obsah a dlhé riadky bez paniky; chyba bez obsahu.
    #[test]
    fn h92_subor_riadky_bom_opakovane_binarne() {
        for nl in ["\r", "\n", "\r\n"] {
            let t = format!(
                "\u{feff}tmdb={KLUC}{nl}sledovanie_adresa=sluzba.example{nl}sledovanie_token={TOKEN}{nl}s3_adresa=10.0.0.5:7"
            );
            let z = rozober_subor(&t).unwrap();
            assert_eq!(z.len(), 2, "{nl:?}");
            assert_eq!(z[0], Zmena::Tmdb(ks::over_kluc_tmdb(KLUC).ok()));
            assert_eq!(dalsie_zo_suboru(&t).hodnota("s3_adresa"), Some("10.0.0.5:7"), "{nl:?}");
        }
        // opakovaný kľúč – platí posledný (aj v ďalších nastaveniach)
        let t = format!("tmdb=zly\ntmdb={KLUC}\ns3_adresa=a:1\ns3_adresa=b:2\n");
        assert_eq!(rozober_subor(&t).unwrap(), vec![Zmena::Tmdb(ks::over_kluc_tmdb(KLUC).ok())]);
        assert_eq!(dalsie_zo_suboru(&t).hodnota("s3_adresa"), Some("b:2"));
        // binárny obsah, NUL, dlhý riadok – bez paniky, chyba je pevný text bez obsahu
        let mut b = b"tmdb=\x00\xff\xfeTAJNE\x01\n".to_vec();
        b.extend(std::iter::repeat_n(b'x', 60_000));
        b.extend(b"\nsledovanie_token=TAJNE2\x00\n");
        let t = String::from_utf8_lossy(&b);
        let e = rozober_subor(&t).unwrap_err();
        assert!(!e.contains("TAJNE"), "{e}");
        let _ = dalsie_zo_suboru(&t);
    }

    /// **H92: súbor na karte – priveľký** (100 MB, riedky): nečíta sa do pamäte, prepíše sa po kúskoch a skráti;
    /// **odkaz (symlink)** sa nečíta ani neprepisuje (cieľ ostane); súbor **len na čítanie** sa aj tak prepíše.
    #[test]
    fn h92_subor_priveliky_odkaz_len_na_citanie() {
        use std::os::unix::fs::PermissionsExt;
        let d = docasny("subor-h92");
        std::fs::create_dir_all(&d).unwrap();
        let m = crate::s3::Priecinok(d.clone());
        let ulozene = Mutex::new(Vec::new());
        let mut uloz = |z: &Zmena| -> Result<(), String> {
            ulozene.lock().unwrap().push(z.clone());
            Ok(())
        };
        // priveľký
        let f = std::fs::File::create(cesta_suboru(&d)).unwrap();
        (&f).write_all(format!("tmdb={KLUC}\n").as_bytes()).unwrap();
        f.set_len(100 << 20).unwrap();
        drop(f);
        let r = prenes_zo_suboru(&m, None, &mut uloz);
        let po = std::fs::read(cesta_suboru(&d)).unwrap();
        assert!(po.len() < 4096 && !String::from_utf8_lossy(&po).contains(KLUC), "{} B {r:?}", po.len());
        assert!(String::from_utf8_lossy(&po).starts_with("# POZOR"), "{r:?}");
        assert!(ulozene.lock().unwrap().is_empty());
        // odkaz na iný súbor
        std::fs::remove_file(cesta_suboru(&d)).unwrap();
        let cudzi = d.join("cudzi.txt");
        std::fs::write(&cudzi, format!("tmdb={KLUC}\n")).unwrap();
        std::os::unix::fs::symlink(&cudzi, cesta_suboru(&d)).unwrap();
        let r = prenes_zo_suboru(&m, None, &mut uloz);
        assert!(r.len() == 1 && r[0].contains("nie je obyčajný súbor"), "{r:?}");
        assert_eq!(
            std::fs::read_to_string(&cudzi).unwrap(),
            format!("tmdb={KLUC}\n"),
            "cieľ odkazu nedotknutý"
        );
        assert!(ulozene.lock().unwrap().is_empty());
        // len na čítanie
        std::fs::remove_file(cesta_suboru(&d)).unwrap();
        std::fs::write(cesta_suboru(&d), format!("tmdb={KLUC}\n")).unwrap();
        std::fs::set_permissions(cesta_suboru(&d), std::fs::Permissions::from_mode(0o444)).unwrap();
        let r = prenes_zo_suboru(&m, None, &mut uloz);
        let po = std::fs::read_to_string(cesta_suboru(&d)).unwrap();
        assert!(!po.contains(KLUC) && r.iter().any(|x| x.contains("prepísaný")), "{r:?}");
        assert_eq!(ulozene.lock().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    // --- fuzzing ---------------------------------------------------------------------------------------------

    /// Deterministický generátor xorshift64* (Marsaglia 2003, Vigna 2016) – bez cudzích knižníc.
    struct Nahoda(u64);

    impl Nahoda {
        fn nova(semeno: u64) -> Nahoda {
            Nahoda(semeno.max(1))
        }

        fn dalsie(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            self.0 = x;
            x.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        /// Číslo 0..n (n > 0).
        fn pod(&mut self, n: usize) -> usize {
            (self.dalsie() % n as u64) as usize
        }

        fn bajty(&mut self, n: usize) -> Vec<u8> {
            (0..n).map(|_| self.dalsie() as u8).collect()
        }
    }

    /// Mutácia vstupu: prehodený bit, náhodný bajt, vložené slovo zo slovníka, zmazaný či zdvojený úsek, náhodné
    /// bajty, odstrihnutie; najviac `najviac` bajtov.
    fn zmutuj(r: &mut Nahoda, v: &mut Vec<u8>, slovnik: &[&[u8]], najviac: usize) {
        for _ in 0..1 + r.pod(6) {
            let i = if v.is_empty() { 0 } else { r.pod(v.len() + 1) };
            match r.pod(8) {
                0 if i < v.len() => v[i] ^= 1 << r.pod(8),
                1 if i < v.len() => v[i] = r.dalsie() as u8,
                2 | 3 => {
                    let s = slovnik[r.pod(slovnik.len())];
                    v.splice(i..i, s.iter().copied());
                }
                4 if i < v.len() => {
                    let k = (i + 1 + r.pod(32)).min(v.len());
                    v.drain(i..k);
                }
                5 if i < v.len() => {
                    let k = (i + 1 + r.pod(64)).min(v.len());
                    let kus = v[i..k].to_vec();
                    v.splice(i..i, kus);
                }
                6 => {
                    let n = 1 + r.pod(16);
                    let b = r.bajty(n);
                    v.splice(i..i, b);
                }
                _ => v.truncate(i),
            }
        }
        v.truncate(najviac);
    }

    /// Nastavenia pre fuzzing: počíta uloženia (uloží sa žiadosť s poľom `tmdb`).
    struct FuzzNastavenia(Arc<std::sync::atomic::AtomicUsize>);

    impl Nastavenia for FuzzNastavenia {
        fn sekcie(&self, _: Jazyk) -> Vec<SekciaApi> {
            vec![SekciaApi { id: "f", nazov: "F".into(), popis: String::new(), polia: Vec::new() }]
        }

        fn uloz(&mut self, z: &ZiadostApi) -> Result<Vec<VysledokPola>, Vec<VysledokPola>> {
            if z.hodnota("tmdb").is_some() {
                self.0.fetch_add(1, Ordering::SeqCst);
                Ok(vec![VysledokPola { id: "tmdb", stav: StavPola::Ulozene }])
            } else {
                Err(vec![VysledokPola { id: "", stav: StavPola::NicNaZmenu }])
            }
        }
    }

    /// **Fuzzing rozboru a obsluhy žiadosti HTTP** (`n` vstupov zo `semeno`): bez paniky; odpoveď má známy stav
    /// a platný JSON (okrem stránky); jedna žiadosť = najviac jeden zlý pokus; **bez hlavičky kódu sa nič neuloží
    /// ani nezapočíta**; odpoveď nikdy neobsahuje odoslaný kľúč.
    fn fuzz_http(semeno: u64, n: usize) {
        let mut r = Nahoda::nova(semeno);
        let ulozenych = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut o = Obsluha {
            kod: Kod::pevny("482913", PLATNOST_KODU),
            zlych: 0,
            nastavenia: Box::new(FuzzNastavenia(ulozenych.clone())),
            ns: NastavenieServera {
                porty: vec![],
                port_objavenia: None,
                meno: "F".into(),
                jazyk: Jazyk::Sk,
                lehota: LEHOTA_SPOJENIA,
                loopback: false,
                adresa: None,
            },
            posli: Box::new(|_| {}),
            stop: Arc::new(AtomicBool::new(false)),
        };
        let telo = format!(r#"{{"hodnoty":{{"tmdb":"{KLUC}","x":"\u0000"}},"odobrat":["a"]}}"#);
        let semena: Vec<Vec<u8>> = vec![
            b"GET / HTTP/1.1\r\nHost: 192.168.1.5\r\n\r\n".to_vec(),
            b"GET /api/nastavenia HTTP/1.1\r\nHost: 192.168.1.5\r\nX-Orchidea-Kod: 482913\r\n\r\n".to_vec(),
            format!(
                "POST /api/nastavenia HTTP/1.1\r\nHost: 192.168.1.5:80\r\nOrigin: http://192.168.1.5\r\n\
                 X-Orchidea-Kod: 482 913\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{telo}",
                telo.len()
            )
            .into_bytes(),
            format!(
                "POST /api/nastavenia HTTP/1.1\r\nHost: 192.168.1.5\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{telo}\r\n0\r\n\r\n",
                telo.len()
            )
            .into_bytes(),
            b"POST /api/nastavenia HTTP/1.1\r\nHost: 192.168.1.5\r\nX-Orchidea-Kod: 482913\r\nContent-Length: 16385\r\n\r\n{"
                .to_vec(),
        ];
        let slovnik: &[&[u8]] = &[
            b"\r\n",
            b"\r\n\r\n",
            b"\n",
            b"\r",
            b":",
            b" ",
            b"\t",
            b"\0",
            b"\xff",
            b"Content-Length: ",
            b"Content-Length: 99999999999999999999\r\n",
            b"Content-Length: 16385\r\n",
            b"Content-Length: 0\r\n",
            b"Transfer-Encoding: chunked\r\n",
            b"Host: ",
            b"Host: zly.example\r\n",
            b"X-Orchidea-Kod: ",
            b"X-Orchidea-Kod: 000000\r\n",
            b"Origin: http://zly.example\r\n",
            b"Origin: null\r\n",
            b"Sec-Fetch-Site: cross-site\r\n",
            b"GET",
            b"POST",
            b"/api/nastavenia",
            b"HTTP/1.1",
            b"HTTP/1.0",
            b"482913",
            b"{",
            b"}",
            b"[",
            b"\"",
            b"\\u0000",
            b"\\uD834",
            b"[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[",
        ];
        let lokalna = Some(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 5)));
        let kluc_hlavicky = HLAVICKA_KODU.as_bytes();
        let mut stavy = std::collections::BTreeMap::new();
        for i in 0..n {
            let mut v = match r.pod(10) {
                0 => {
                    let k = r.pod(600);
                    r.bajty(k)
                }
                _ => semena[r.pod(semena.len())].clone(),
            };
            if r.pod(8) != 0 {
                zmutuj(&mut r, &mut v, slovnik, 4 * 1024);
            }
            let ma_kod = v.windows(kluc_hlavicky.len()).any(|w| w.eq_ignore_ascii_case(kluc_hlavicky));
            o.zlych = 0;
            let pred = ulozenych.load(Ordering::SeqCst);
            let (odp, _) = o.obsluz(&mut io::Cursor::new(&v), lokalna);
            let ulozene = ulozenych.load(Ordering::SeqCst) - pred;
            assert!(o.zlych <= 1, "vstup {i}: {} zlých", o.zlych);
            assert!(ma_kod || (ulozene == 0 && o.zlych == 0), "vstup {i}: bez kódu uložené/započítané");
            assert!(
                [200, 400, 401, 403, 404, 405, 408, 410, 411, 413, 421, 422, 429, 431, 505]
                    .contains(&odp.stav),
                "vstup {i}: stav {}",
                odp.stav
            );
            if odp.druh.starts_with("application/json") {
                assert!(orchidea_media::json::rozober(&odp.telo).is_ok(), "vstup {i}: odpoveď nie je JSON");
            }
            assert!(
                !odp.telo.windows(KLUC.len()).any(|w| w == KLUC.as_bytes()),
                "vstup {i}: kľúč v odpovedi"
            );
            assert!(
                !hlavicka_odpovede(&odp).to_ascii_lowercase().contains("access-control"),
                "vstup {i}: CORS"
            );
            *stavy.entry(odp.stav).or_insert(0usize) += 1;
        }
        // generátor dosiahne všetky vetvy obsluhy (inak by fuzzing skúšal len prvú kontrolu)
        println!("fuzz HTTP {n}: stavy {stavy:?}, uložené {}", ulozenych.load(Ordering::SeqCst));
        if n >= 10_000 {
            for s in [200, 400, 401, 403, 404, 405, 411, 413, 421, 422, 505] {
                assert!(stavy.contains_key(&s), "stav {s} sa nevyskytol: {stavy:?}");
            }
        }
    }

    /// Náhodný text JSON (aj neplatný): hodnoty, úniky, náhradné znaky UTF-16, čísla na hranách, hlboké vnorenie.
    fn json_nahodny(r: &mut Nahoda, hlbka: usize, o: &mut Vec<u8>) {
        match r.pod(if hlbka > 5 { 5 } else { 8 }) {
            0 => o.extend_from_slice([&b"null"[..], b"true", b"false", b"nul", b"tru"][r.pod(5)]),
            1 => {
                let c: &[&[u8]] = &[
                    b"0",
                    b"-0",
                    b"1e999",
                    b"-1.5E-3",
                    b"123456789012345678901234567890",
                    b"01",
                    b"-",
                    b"1.",
                    b".5",
                    b"1e",
                    b"18446744073709551616",
                ];
                o.extend_from_slice(c[r.pod(c.len())]);
            }
            2..=4 => {
                o.push(b'"');
                for _ in 0..r.pod(12) {
                    let c: &[&[u8]] = &[
                        b"a",
                        "ž".as_bytes(),
                        "😀".as_bytes(),
                        b"\\\"",
                        b"\\\\",
                        b"\\/",
                        b"\\n",
                        b"\\u0000",
                        b"\\u001f",
                        b"\\uD834\\uDD1E",
                        b"\\uD834",
                        b"\\uDD1E",
                        b"\\uZZZZ",
                        b"\\x",
                        b"\x01",
                        b"\xc3",
                        b"\xff",
                        b"\\u12",
                    ];
                    o.extend_from_slice(c[r.pod(c.len())]);
                }
                if r.pod(20) != 0 {
                    o.push(b'"');
                }
            }
            5 => o.extend(std::iter::repeat_n(b'[', r.pod(200))),
            6 => {
                o.push(b'[');
                for i in 0..r.pod(5) {
                    if i > 0 {
                        o.push(b',');
                    }
                    json_nahodny(r, hlbka + 1, o);
                }
                o.push(b']');
            }
            _ => {
                o.push(b'{');
                for i in 0..r.pod(5) {
                    if i > 0 {
                        o.push(b',');
                    }
                    let k = ["\"hodnoty\"", "\"odobrat\"", "\"tmdb\"", "\"\"", "\"a\\u0000\"", "x"][r.pod(6)];
                    o.extend_from_slice(k.as_bytes());
                    o.push(b':');
                    json_nahodny(r, hlbka + 1, o);
                }
                o.push(b'}');
            }
        }
    }

    /// **Fuzzing JSON** (`n` vstupov): bez paniky a pretečenia zásobníka; platný text sa zapíše a prečíta naspäť
    /// rovnako; z neho žiadosť API bez paniky.
    fn fuzz_json(semeno: u64, n: usize) {
        let mut r = Nahoda::nova(semeno);
        let mut platnych = 0usize;
        let slovnik: &[&[u8]] = &[
            b"\\",
            b"\"",
            b"\\u",
            b"{",
            b"}",
            b"[",
            b"]",
            b",",
            b":",
            b"\xef\xbb\xbf",
            b"\xed\xa0\x80",
            b" ",
            b"\0",
        ];
        for i in 0..n {
            let mut v = Vec::new();
            json_nahodny(&mut r, 0, &mut v);
            if r.pod(3) == 0 {
                zmutuj(&mut r, &mut v, slovnik, NAJVIAC_TELO);
            }
            if let Ok(j) = orchidea_media::json::rozober(&v) {
                platnych += 1;
                let t = j.zapis();
                assert_eq!(orchidea_media::json::rozober(t.as_bytes()).as_ref().ok(), Some(&j), "vstup {i}");
                let _ = ZiadostApi::z_json(&j);
            }
        }
        println!("fuzz JSON {n}: platných {platnych}");
        assert!(n < 1000 || (platnych > n / 10 && platnych < n * 9 / 10), "{platnych} z {n}");
        // hĺbka: celé telo z „[“ – chyba limitu, nie pretečenie zásobníka
        let hlboke = vec![b'['; NAJVIAC_TELO];
        assert!(orchidea_media::json::rozober(&hlboke).is_err());
    }

    /// **Fuzzing súboru `API-TOKENY.TXT`** (`n` vstupov): riadky s kľúčmi všetkých polí, náhodné hodnoty (aj CR, BOM,
    /// NUL, neplatné UTF-8), konce riadkov CR/LF/CRLF – bez paniky; chyba je pevný text bez hodnôt.
    fn fuzz_subor(semeno: u64, n: usize) {
        let mut r = Nahoda::nova(semeno);
        let mut kluce: Vec<&str> =
            vec!["tmdb", "TMDB", "sledovanie_adresa", "sledovanie_token", "#tmdb", "", "x"];
        kluce.extend(crate::nastavenia_krabicky::POLIA);
        let hodnoty: &[&[u8]] = &[
            b"",
            b"odobrat",
            b"Odobra\xc5\xa5",
            KLUC.as_bytes(),
            TOKEN.as_bytes(),
            b"sluzba.example",
            b"10.0.0.5:7",
            b"=",
            b"\xef\xbb\xbf",
            b"\0",
            b"\xff\xfe",
            b" ",
            b"cs, sk",
            b"album",
            b"30",
            b"a\rb",
        ];
        let konce = ["\r\n", "\n", "\r"];
        let (mut zmien, mut chyb) = (0usize, 0usize);
        for i in 0..n {
            let mut v = Vec::new();
            if r.pod(4) == 0 {
                v.extend_from_slice(b"\xef\xbb\xbf");
            }
            for _ in 0..r.pod(12) {
                v.extend_from_slice(kluce[r.pod(kluce.len())].as_bytes());
                v.push(b'=');
                for _ in 0..r.pod(3) {
                    v.extend_from_slice(hodnoty[r.pod(hodnoty.len())]);
                }
                v.extend_from_slice(konce[r.pod(3)].as_bytes());
            }
            if r.pod(3) == 0 {
                zmutuj(&mut r, &mut v, hodnoty, 8 * 1024);
            }
            let t = String::from_utf8_lossy(&v);
            match rozober_subor(&t) {
                Ok(z) => {
                    assert!(z.len() <= 2, "vstup {i}");
                    zmien += usize::from(!z.is_empty());
                }
                Err(e) => {
                    assert!(!e.contains(KLUC) && !e.contains(TOKEN), "vstup {i}");
                    chyb += 1;
                }
            }
            let z = dalsie_zo_suboru(&t);
            let _ = crate::nastavenia_krabicky::DalsieNastavenia::tyka_sa(&z);
            assert!(!format!("{z:?}").contains(TOKEN), "vstup {i}: Debug bez hodnôt");
        }
        println!("fuzz súbor {n}: so zmenami {zmien}, chybných {chyb}");
        assert!(n < 1000 || (zmien > n / 50 && chyb > n / 50), "{zmien} {chyb} z {n}");
    }

    /// **H92: fuzzing v CI** – po 100 000 vstupov pre žiadosť HTTP (rozbor aj celá obsluha), JSON a súbor
    /// `API-TOKENY.TXT`, pevné semená (profil testov má optimalizáciu – spolu do 2 s).
    #[test]
    fn h92_fuzz_kratky() {
        fuzz_http(0x0A92_0001, 100_000);
        fuzz_json(0x0A92_0002, 100_000);
        fuzz_subor(0x0A92_0003, 100_000);
    }

    /// **H92: dlhý fuzzing** (`cargo test -p sklenik-klic --release -- --ignored h92_fuzz_dlhy --nocapture`):
    /// 3 × 5 000 000 vstupov, semeno z `H92_SEMENO` (inak pevné).
    #[test]
    #[ignore]
    fn h92_fuzz_dlhy() {
        let s = std::env::var("H92_SEMENO").ok().and_then(|s| s.parse().ok()).unwrap_or(0x0A92_1000u64);
        fuzz_http(s, 5_000_000);
        fuzz_json(s ^ 1, 5_000_000);
        fuzz_subor(s ^ 2, 5_000_000);
    }
}

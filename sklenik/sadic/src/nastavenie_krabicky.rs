//! **H69 – Nastavenie krabičky (Setup)** v ORCHIDEA Zapisovači (vlastník 7. 12. 2026): polia ako stránka H68
//! (`sklenik/klic/src/api_tokeny.rs`) a dva spôsoby, ako ich dostať do krabičky:
//!
//! 1. **Na kartu** ([`zapis_na_kartu`]): súbor `API-TOKENY.TXT` na 1. oddiele karty – riadok `id=hodnota` pre
//!    každé pole (formát krabičky `api_tokeny::rozober_subor` a H79 `api_tokeny::dalsie_zo_suboru`); krabička ho
//!    pri štarte prenesie do svojich nastavení (sloty s CRC-32, R429 – zapisuje ich len ona) a hneď prepíše textom
//!    bez tokenov a hesiel. Wi-Fi ide pri zápise obrazu do `SKLENIK.TXT` (kľúč WPA, heslo nie – [`bez_wifi`]); na
//!    už zapísanú kartu cez `API-TOKENY.TXT` (krabička z hesla uloží len kľúč WPA do `SKLENIK.TXT`).
//! 2. **Cez sieť** ([`najdi_krabicky`], [`nacitaj`], [`uloz`]): objavenie UDP (port [`PORT_OBJAVENIA`], otázka
//!    [`ZIADOST_OBJAVENIA`]), potom JSON API v1 `GET`/`POST /api/nastavenia` s jednorazovým kódom z TV v hlavičke
//!    `X-Orchidea-Kod`. Vlastný malý klient HTTP/1.1 nad TCP – **len domáca sieť** ([`je_lan`]); krabička ponúkne
//!    len polia, ktoré vie uložiť (H79: všetky sekcie; staršia krabička len API tokeny), ostatné polia okno vypne
//!    a do žiadosti nejdú.
//!
//! **Súkromie:** hodnoty (tokeny, heslá, adresy) sa nikdy nevypíšu – [`Hodnoty`] ich v `Debug` skryje, správy
//! okna a výsledky obsahujú len mená polí. Nič sa nezapisuje do denníka.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Port UDP na objavenie krabičky v sieti (ako `api_tokeny::PORT_OBJAVENIA`).
pub const PORT_OBJAVENIA: u16 = 47_474;
/// Otázka objavenia (ako `api_tokeny::ZIADOST_OBJAVENIA`).
pub const ZIADOST_OBJAVENIA: &[u8] = b"ORCHIDEA-NASTAVENIA?";
/// Služba v odpovedi objavenia.
const SLUZBA: &str = "orchidea-nastavenia";
/// Verzia JSON API, ktorej klient rozumie.
pub const VERZIA_API: u64 = 1;
/// Cesta JSON API.
const CESTA_API: &str = "/api/nastavenia";
/// Súbor tokenov na 1. oddiele karty.
pub const SUBOR_TOKENOV: &str = "API-TOKENY.TXT";
/// Súbor nastavenia zariadenia v koreni 1. oddielu (podľa neho sa pozná karta ORCHIDEA).
pub const SUBOR_NASTAVENIA: &str = "SKLENIK.TXT";
/// Najdlhšia odpoveď krabičky, ktorú klient prečíta.
const NAJVIAC_ODPOVED: usize = 256 << 10;
/// Čakanie na spojenie s krabičkou.
const LEHOTA_SPOJENIA: Duration = Duration::from_secs(4);
/// Čakanie na odpoveď (krabička pri uložení overuje kľúč u služby – môže trvať).
const LEHOTA_ODPOVEDE: Duration = Duration::from_secs(40);

/// Jazyk textov karty Setup – spoločný jazyk okna Zapisovača (H97: modul [`crate::texty`], balík
/// `orchidea-lokalizacia`); text z trojice (cs, sk, en) dá [`Trojica::t`].
pub use crate::texty::{Jazyk, Trojica};

/// Sekcia formulára (id ako v JSON API H68).
pub struct Sekcia {
    pub id: &'static str,
    pub nazov: [&'static str; 3],
    pub popis: [&'static str; 3],
}

/// Pole formulára (id ako v JSON API H68; nové sekcie – návrh pre krabičku).
pub struct Pole {
    pub id: &'static str,
    /// index do [`SEKCIE`]
    pub sekcia: usize,
    /// tajné (token, heslo, adresa s tokenom) – v okne bodky
    pub tajne: bool,
    /// krabička ho vie prevziať z karty
    pub na_kartu: bool,
    pub nazov: [&'static str; 3],
    pub napoveda: [&'static str; 3],
}

/// Sekcie v poradí karty Setup.
pub const SEKCIE: [Sekcia; 12] = [
    Sekcia {
        id: "api_tokeny",
        nazov: [
            "API tokeny (plakáty, sledování)",
            "API tokeny (plagáty, sledovanie)",
            "API tokens (posters, tracking)",
        ],
        popis: [
            "Nepovinné. Prázdné pole = beze změny. Bez klíče vše funguje jako dosud.",
            "Nepovinné. Prázdne pole = bez zmeny. Bez kľúča všetko funguje ako doteraz.",
            "Optional. Empty field = no change. Everything works without a key as before.",
        ],
    },
    Sekcia {
        id: "s3",
        nazov: ["Domácí server S3", "Domáci server S3", "Home server S3"],
        popis: [
            "Adresa domácího serveru S3 (spárování kódem potom na televizoru); verze filmu, seriály a řádky Domova S3.",
            "Adresa domáceho servera S3 (spárovanie kódom potom na televízore); verzia filmu, seriály a riadky Domova S3.",
            "Address of the home S3 server (pairing with a code then on the TV); film version, series and S3 Home rows.",
        ],
    },
    Sekcia {
        id: "iptv",
        nazov: ["IPTV (Xtream nebo M3U)", "IPTV (Xtream alebo M3U)", "IPTV (Xtream or M3U)"],
        popis: [
            "Údaje od poskytovatele IPTV. U M3U stačí adresa seznamu.",
            "Údaje od poskytovateľa IPTV. Pri M3U stačí adresa zoznamu.",
            "Details from your IPTV provider. For M3U the list address is enough.",
        ],
    },
    Sekcia {
        id: "pocasie",
        nazov: ["Počasí na Domově", "Počasie na Domove", "Weather on Home"],
        popis: [
            "Obec pro počasí (Slovensko a Česko).",
            "Obec pre počasie (Slovensko a Česko).",
            "Town for the weather (Slovakia and Czechia).",
        ],
    },
    Sekcia {
        id: "doplnky",
        nazov: ["Doplňky LÝRY", "Doplnky LÝRY", "LÝRA add-ons"],
        popis: [
            "Adresa doplňku (manifest.json). Adresa může obsahovat osobní token – je skrytá.",
            "Adresa doplnku (manifest.json). Adresa môže obsahovať osobný token – je skrytá.",
            "Add-on address (manifest.json). It may contain a personal token – it is hidden.",
        ],
    },
    Sekcia {
        id: "jazyky",
        nazov: ["Jazyky zvuku a titulků", "Jazyky zvuku a titulkov", "Audio and subtitle languages"],
        popis: [
            "Pořadí jazyků, např. cs, sk, en (výchozí cs → sk → en → původní); výběr: inteligentní (výchozí) nebo server.",
            "Poradie jazykov, napr. cs, sk, en (predvolené cs → sk → en → pôvodný); výber: inteligentný (predvolený) alebo server.",
            "Language order, e.g. cs, sk, en (default cs → sk → en → original); choice: smart (default) or server.",
        ],
    },
    Sekcia {
        id: "wifi",
        nazov: ["Wi-Fi", "Wi-Fi", "Wi-Fi"],
        popis: [
            "Domácí síť Wi-Fi. Krabička uloží jen klíč WPA, heslo ne; platí od dalšího startu.",
            "Domáca sieť Wi-Fi. Krabička uloží len kľúč WPA, heslo nie; platí od ďalšieho štartu.",
            "Home Wi-Fi network. The box keeps only the WPA key, not the password; applies from the next start.",
        ],
    },
    // H89: šetrič obrazovky – rodinný album (krabička `nastavenia_krabicky::sekcia_setrica`)
    Sekcia {
        id: "setric",
        nazov: ["Spořič obrazovky", "Šetrič obrazovky", "Screen saver"],
        popis: [
            "Rodinné album: fotky (JPEG, PNG) ze složky ORCHIDEA\\ALBUM na 2. oddílu karty místo černé obrazovky. Filmy: pozadí filmů ze serveru médií, které krabička už má. Střídat: spořiče se střídají.",
            "Rodinný album: fotky (JPEG, PNG) z priečinka ORCHIDEA\\ALBUM na 2. oddiele karty namiesto čiernej obrazovky. Filmy: pozadia filmov zo servera médií, ktoré krabička už má. Striedať: šetriče sa striedajú.",
            "Family album: photos (JPEG, PNG) from the folder ORCHIDEA\\ALBUM on the 2nd card partition instead of a black screen. Films: backdrops from the media server the box already keeps. Rotate: screen savers take turns.",
        ],
    },
    // H174: vzhľad – vianočný vzhľad (krabička `nastavenia_krabicky::sekcia_vzhladu`)
    Sekcia {
        id: "vzhlad",
        nazov: ["Vzhled", "Vzhľad", "Appearance"],
        popis: [
            "Vánoční vzhled (Zimní orchidej): automaticky od 1. adventní neděle do 7. 1., vždy nebo nikdy.",
            "Vianočný vzhľad (Zimná orchidea): automaticky od 1. adventnej nedele do 7. 1., vždy alebo nikdy.",
            "Christmas look (Winter orchid): automatic from the 1st Sunday of Advent to 7 Jan, always or never.",
        ],
    },
    // H216: striedanie šetričov (pole `setric_striedat` – sekcia Šetrič má už 5 polí)
    Sekcia {
        id: "setric_striedanie",
        nazov: ["Spořič – střídání", "Šetrič – striedanie", "Screen saver – rotation"],
        popis: [
            "Které spořiče se střídají, když je spořič „striedat“ (aspoň dva z nocna, album, s3, slovensko, zem, maliarstvo, umenie).",
            "Ktoré šetriče sa striedajú, keď je šetrič „striedat“ (aspoň dva z nocna, album, s3, slovensko, zem, maliarstvo, umenie).",
            "Which screen savers take turns when the screen saver is “striedat” (at least two of nocna, album, s3, slovensko, zem, maliarstvo, umenie).",
        ],
    },
    // H239: zvuk – priestorový zvuk do TV (krabička `nastavenia_krabicky::sekcia_zvuku`, `zvuk_vystup=` v SKLENIK.TXT)
    Sekcia {
        id: "zvuk",
        nazov: ["Zvuk", "Zvuk", "Sound"],
        popis: [
            "Prostorový zvuk do TV: automaticky pošle AC-3 a E-AC-3 do TV, pokud ho TV podporuje; jen stereo, když TV hraje ticho.",
            "Priestorový zvuk do TV: automaticky pošle AC-3 a E-AC-3 do TV, ak ho TV podporuje; len stereo, keď TV hrá ticho.",
            "Surround sound to the TV: automatic sends AC-3 and E-AC-3 to the TV if it supports it; stereo only when the TV stays silent.",
        ],
    },
    // H253: voľby IPTV (sekcia IPTV má už 5 polí – okno ukáže najviac 5 riadkov)
    Sekcia {
        id: "iptv_volby",
        nazov: ["IPTV – volby", "IPTV – voľby", "IPTV – options"],
        popis: [
            "Spustit stanici automaticky: po otevření Živé TV hned poslední sledovaná stanice (poprvé první); ne = seznam stanic.",
            "Spustiť stanicu automaticky: po otvorení Živej TV hneď posledná pozeraná stanica (prvýkrát prvá); nie = zoznam staníc.",
            "Start channel automatically: Live TV starts the last watched channel at once (the first one the first time); no = channel list.",
        ],
    },
];

/// Všetky polia karty Setup v poradí.
pub const POLIA: [Pole; 31] = [
    Pole {
        id: "tmdb",
        sekcia: 0,
        tajne: true,
        na_kartu: true,
        nazov: ["Klíč TMDB", "Kľúč TMDB", "TMDB key"],
        napoveda: [
            "klíč API (32 znaků) nebo token – themoviedb.org",
            "kľúč API (32 znakov) alebo token – themoviedb.org",
            "API key (32 characters) or token – themoviedb.org",
        ],
    },
    Pole {
        id: "sledovanie_adresa",
        sekcia: 0,
        tajne: false,
        na_kartu: true,
        nazov: ["adresa", "adresa", "address"],
        napoveda: [
            "adresa od služby (https:// netřeba)",
            "adresa od služby (https:// netreba)",
            "address from the service",
        ],
    },
    Pole {
        id: "sledovanie_token",
        sekcia: 0,
        tajne: true,
        na_kartu: true,
        nazov: ["osobní token", "osobný token", "personal token"],
        napoveda: ["token ze stránky služby", "token zo stránky služby", "token from the service website"],
    },
    Pole {
        id: "s3_adresa",
        sekcia: 1,
        tajne: false,
        na_kartu: true,
        nazov: ["Adresa serveru", "Adresa servera", "Server address"],
        napoveda: ["např. 192.168.1.10:8096", "napr. 192.168.1.10:8096", "e.g. 192.168.1.10:8096"],
    },
    // H215 (vlastník 11. 12. 09:10): verzia filmu, seriály, riadky Domova S3 – predvolene inteligentne
    Pole {
        id: "s3_verzia",
        sekcia: 1,
        tajne: false,
        na_kartu: true,
        nazov: ["Verze filmu", "Verzia filmu", "Film version"],
        napoveda: [
            "inteligentna, fhd, hd nebo 4k",
            "inteligentna, fhd, hd alebo 4k",
            "inteligentna, fhd, hd or 4k",
        ],
    },
    Pole {
        id: "s3_serialy",
        sekcia: 1,
        tajne: false,
        na_kartu: true,
        nazov: ["Seriály", "Seriály", "Series"],
        // H222: aj bez_prestavky (ďalší diel sám bez otázky „Pozeráš ešte?“)
        napoveda: [
            "inteligentne, bez_prestavky nebo vypnute",
            "inteligentne, bez_prestavky alebo vypnute",
            "inteligentne, bez_prestavky or vypnute",
        ],
    },
    Pole {
        id: "s3_domov_riadky",
        sekcia: 1,
        tajne: false,
        na_kartu: true,
        nazov: ["Řádky Domova S3", "Riadky Domova S3", "S3 Home rows"],
        napoveda: [
            "id řádků čárkou, ! = vypnutý",
            "id riadkov čiarkou, ! = vypnutý",
            "row ids, comma; ! = off",
        ],
    },
    // H238: stĺpce Moje zoznamy (3 – predvolené, alebo 4)
    Pole {
        id: "s3_zoznamy_stlpce",
        sekcia: 1,
        tajne: false,
        na_kartu: true,
        nazov: ["Moje seznamy – sloupce", "Moje zoznamy – stĺpce", "My lists – columns"],
        napoveda: ["3 nebo 4", "3 alebo 4", "3 or 4"],
    },
    Pole {
        id: "iptv_adresa",
        sekcia: 2,
        tajne: true,
        na_kartu: true,
        nazov: ["Server nebo M3U", "Server alebo M3U", "Server or M3U"],
        napoveda: [
            "adresa serveru Xtream nebo seznamu M3U",
            "adresa servera Xtream alebo zoznamu M3U",
            "Xtream server or M3U list address",
        ],
    },
    Pole {
        id: "iptv_meno",
        sekcia: 2,
        tajne: false,
        na_kartu: true,
        nazov: ["Uživatel (Xtream)", "Používateľ (Xtream)", "User (Xtream)"],
        napoveda: ["jen u Xtream", "len pri Xtream", "Xtream only"],
    },
    Pole {
        id: "iptv_heslo",
        sekcia: 2,
        tajne: true,
        na_kartu: true,
        nazov: ["Heslo (Xtream)", "Heslo (Xtream)", "Password (Xtream)"],
        napoveda: ["jen u Xtream", "len pri Xtream", "Xtream only"],
    },
    Pole {
        id: "iptv_xmltv",
        sekcia: 2,
        tajne: true,
        na_kartu: true,
        nazov: ["Program XMLTV", "Program XMLTV", "XMLTV guide"],
        napoveda: ["adresa programu (nepovinné)", "adresa programu (nepovinné)", "guide address (optional)"],
    },
    Pole {
        id: "iptv_skryte",
        sekcia: 2,
        tajne: false,
        na_kartu: true,
        nazov: ["Skryté skupiny", "Skryté skupiny", "Hidden groups"],
        napoveda: ["skupiny oddělené čárkou", "skupiny oddelené čiarkou", "groups separated by commas"],
    },
    // H253: spustiť stanicu automaticky po otvorení Živej TV (áno – predvolené, nie – zoznam staníc)
    Pole {
        id: "iptv_auto",
        sekcia: 11,
        tajne: false,
        na_kartu: true,
        nazov: ["Spustit stanici automaticky", "Spustiť stanicu automaticky", "Start channel automatically"],
        napoveda: ["ano (výchozí) nebo ne", "ano (predvolené) alebo nie", "yes (default) or no"],
    },
    Pole {
        id: "pocasie_obec",
        sekcia: 3,
        tajne: false,
        na_kartu: true,
        nazov: ["Obec", "Obec", "Town"],
        napoveda: ["např. Brno nebo Žilina", "napr. Žilina alebo Brno", "e.g. Brno or Žilina"],
    },
    Pole {
        id: "doplnok_adresa",
        sekcia: 4,
        tajne: true,
        na_kartu: true,
        nazov: ["Adresa doplňku", "Adresa doplnku", "Add-on address"],
        napoveda: ["https://…/manifest.json", "https://…/manifest.json", "https://…/manifest.json"],
    },
    Pole {
        id: "jazyky_zvuku",
        sekcia: 5,
        tajne: false,
        na_kartu: true,
        nazov: ["Zvuk", "Zvuk", "Audio"],
        napoveda: ["cs, sk, en", "cs, sk, en", "cs, sk, en"],
    },
    Pole {
        id: "jazyky_titulkov",
        sekcia: 5,
        tajne: false,
        na_kartu: true,
        nazov: ["Titulky", "Titulky", "Subtitles"],
        napoveda: ["cs, sk, en", "cs, sk, en", "cs, sk, en"],
    },
    // H193 (vlastník 10. 12. 18:51): Inteligentný výber (predvolený) alebo podľa nastavení S3
    Pole {
        id: "vyber_zvuku",
        sekcia: 5,
        tajne: false,
        na_kartu: true,
        nazov: ["Výběr zvuku", "Výber zvuku", "Audio choice"],
        napoveda: ["inteligentny nebo server", "inteligentny alebo server", "inteligentny or server"],
    },
    Pole {
        id: "vyber_titulkov",
        sekcia: 5,
        tajne: false,
        na_kartu: true,
        nazov: ["Výběr titulků", "Výber titulkov", "Subtitle choice"],
        napoveda: ["inteligentny nebo server", "inteligentny alebo server", "inteligentny or server"],
    },
    Pole {
        id: "wifi",
        sekcia: 6,
        tajne: false,
        na_kartu: true,
        nazov: ["Síť Wi-Fi", "Sieť Wi-Fi", "Wi-Fi network"],
        napoveda: ["název sítě", "názov siete", "network name"],
    },
    Pole {
        id: "wifi_heslo",
        sekcia: 6,
        tajne: true,
        na_kartu: true,
        nazov: ["Heslo Wi-Fi", "Heslo Wi-Fi", "Wi-Fi password"],
        napoveda: ["heslo sítě", "heslo siete", "network password"],
    },
    Pole {
        id: "setric_druh",
        sekcia: 7,
        tajne: false,
        na_kartu: true,
        nazov: ["Spořič", "Šetrič", "Screen saver"],
        // H173 (S8 kontroly H180): aj „Čierna obrazovka“ (KLÍČ ju prijme)
        // H216: aj filmy zo servera médií (`s3`) a striedanie
        napoveda: [
            "nocna, album, s3 (filmy ze serveru médií), slovensko, zem (fotky – Slovensko, Země z vesmíru), maliarstvo, umenie (Světové malířství, Slovenské umění), striedat nebo cierna",
            "nocna, album, s3 (filmy zo servera médií), slovensko, zem (fotky – Slovensko, Zem z vesmíru), maliarstvo, umenie (Svetové maliarstvo, Slovenské umenie), striedat alebo cierna",
            "nocna (night orchid), album, s3 (media server films), slovensko, zem (photos – Slovakia, Earth from space), maliarstvo, umenie (World painting, Slovak art), striedat (rotate) or cierna (black)",
        ],
    },
    Pole {
        id: "setric_po_min",
        sekcia: 7,
        tajne: false,
        na_kartu: true,
        nazov: ["Zapnout po (min)", "Zapnúť po (min)", "Start after (min)"],
        // H173 (S8): aj 1 a 3 min (šetrič sa dá vyskúšať)
        napoveda: [
            "1, 3, 5, 10, 15, 30 nebo 60",
            "1, 3, 5, 10, 15, 30 alebo 60",
            "1, 3, 5, 10, 15, 30 or 60",
        ],
    },
    Pole {
        id: "setric_interval_s",
        sekcia: 7,
        tajne: false,
        na_kartu: true,
        nazov: ["Obrázek každých (s)", "Obrázok každých (s)", "Picture every (s)"],
        // H216: aj 2 h – 1 týždeň (KLÍČ prijme aj „2 h“, „1 deň“, „1 týždeň“)
        napoveda: [
            "10, 30, 60, 300, 900, 2 h, 6 h, 12 h, 1 den, 1 týden nebo obdobie (se vzhledem)",
            "10, 30, 60, 300, 900, 2 h, 6 h, 12 h, 1 deň, 1 týždeň alebo obdobie (so vzhľadom)",
            "10, 30, 60, 300, 900, 2 h, 6 h, 12 h, 1 day, 1 week or obdobie (with the seasonal look)",
        ],
    },
    Pole {
        id: "setric_prelinanie",
        sekcia: 7,
        tajne: false,
        na_kartu: true,
        nazov: ["Prolínání fotek", "Prelínanie fotiek", "Photo crossfade"],
        napoveda: ["ano nebo nie", "ano alebo nie", "ano (yes) or nie (no)"],
    },
    Pole {
        id: "setric_hodiny",
        sekcia: 7,
        tajne: false,
        na_kartu: true,
        nazov: ["Hodiny a datum fotky", "Hodiny a dátum fotky", "Clock and photo date"],
        napoveda: ["ano nebo nie", "ano alebo nie", "ano (yes) or nie (no)"],
    },
    Pole {
        id: "vzhlad_obdobia",
        sekcia: 8,
        tajne: false,
        na_kartu: true,
        nazov: ["Vzhled podle období", "Vzhľad podľa obdobia", "Seasonal look"],
        napoveda: [
            "automaticky, zima, jar, leto, jesen, vianoce, valentin, mdz, velka_noc nebo bezny",
            "automaticky, zima, jar, leto, jesen, vianoce, valentin, mdz, velka_noc alebo bezny",
            "automaticky (automatic), zima … jesen (seasons), vianoce, valentin, mdz, velka_noc or bezny (plain)",
        ],
    },
    // H208: okraje TV – orezanie obrazu televízorom (overscan) v bodoch alebo automaticky podľa EDID
    Pole {
        id: "okraje_tv",
        sekcia: 8,
        tajne: false,
        na_kartu: true,
        nazov: ["Okraje TV", "Okraje TV", "TV edges"],
        napoveda: [
            "auto nebo 0 (podle televizoru), vodorovně,svisle v bodech – např. 36,16; 0,0 = bez okrajů",
            "auto alebo 0 (podľa televízora), vodorovne,zvisle v bodoch – napr. 36,16; 0,0 = bez okrajov",
            "auto or 0 (from the TV), horizontal,vertical in points – e.g. 36,16; 0,0 = no edges",
        ],
    },
    // H216: sada striedaných šetričov (krabička `nastavenia_krabicky::POLIA_SETRICA`) – vlastná sekcia (okno
    // Zapisovača má najviac 5 riadkov)
    Pole {
        id: "setric_striedat",
        sekcia: 9,
        tajne: false,
        na_kartu: true,
        nazov: ["Střídají se", "Striedajú sa", "Rotating"],
        napoveda: [
            "aspoň dva z nocna, album, s3, slovensko, zem, maliarstvo, umenie (čárkou)",
            "aspoň dva z nocna, album, s3, slovensko, zem, maliarstvo, umenie (čiarkou)",
            "at least two of nocna, album, s3, slovensko, zem, maliarstvo, umenie (comma separated)",
        ],
    },
    // H239: priestorový zvuk do TV – Automaticky / Len stereo (krabička: Nastavenia → Zvuk)
    Pole {
        id: "zvuk_vystup",
        sekcia: 10,
        tajne: false,
        na_kartu: true,
        nazov: ["Prostorový zvuk do TV", "Priestorový zvuk do TV", "Surround sound to TV"],
        napoveda: [
            "automaticky nebo stereo (jen stereo)",
            "automaticky alebo stereo (len stereo)",
            "automaticky (automatic) or stereo (stereo only)",
        ],
    },
];

/// Indexy polí sekcie `s`.
pub fn polia_sekcie(s: usize) -> Vec<usize> {
    POLIA.iter().enumerate().filter(|(_, p)| p.sekcia == s).map(|(i, _)| i).collect()
}

/// Meno poľa pre okno: pri službe sledovania „meno služby – adresa“ (meno z karty, inak „služba sledovania“).
pub fn nazov_pola(j: Jazyk, p: &Pole, meno_sluzby: Option<&str>) -> String {
    if p.id.starts_with("sledovanie_") {
        let sluzba =
            meno_sluzby.unwrap_or_else(|| j.t(["Služba sledování", "Služba sledovania", "Tracking service"]));
        format!("{sluzba} – {}", j.t(p.nazov))
    } else {
        j.t(p.nazov).to_string()
    }
}

/// Vyplnené hodnoty polí (id → text). `Debug` hodnoty nikdy nevypíše.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Hodnoty(pub Vec<(&'static str, String)>);

impl std::fmt::Debug for Hodnoty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let polia: Vec<&str> = self.0.iter().filter(|(_, v)| !v.trim().is_empty()).map(|(k, _)| *k).collect();
        write!(f, "Hodnoty(vyplnené {polia:?})")
    }
}

impl Hodnoty {
    /// Neprázdna hodnota poľa (bez medzier na okrajoch).
    pub fn hodnota(&self, id: &str) -> Option<&str> {
        self.0.iter().rev().find(|(k, _)| *k == id).map(|(_, v)| v.trim()).filter(|v| !v.is_empty())
    }

    pub fn nastav(&mut self, id: &'static str, v: &str) {
        self.0.retain(|(k, _)| *k != id);
        self.0.push((id, v.to_string()));
    }

    /// Id vyplnených polí v poradí [`POLIA`].
    pub fn vyplnene(&self) -> Vec<&'static str> {
        POLIA.iter().map(|p| p.id).filter(|id| self.hodnota(id).is_some()).collect()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// 1. spôsob – na kartu
// ---------------------------------------------------------------------------------------------------------------

/// Hodnota do riadku súboru: bez zalomení (riadok by sa rozpadol) a bez `#` na začiatku.
fn hodnota_riadku(v: &str) -> Result<&str, &'static str> {
    let v = v.trim();
    if v.contains(['\r', '\n']) {
        return Err("hodnota má zalomenie riadka");
    }
    Ok(v)
}

/// **Text súboru `API-TOKENY.TXT`** z hodnôt – riadok `id=hodnota` pre každé pole v poradí [`POLIA`] (formát
/// krabičky `api_tokeny::rozober_subor` a H79 `api_tokeny::dalsie_zo_suboru`, CRLF; prázdne = bez zmeny).
/// `Ok(None)` = nič nie je vyplnené. Služba potrebuje adresu aj token (krabička inak súbor odmietne). Chyba je
/// pevný text bez obsahu.
pub fn text_tokenov(h: &Hodnoty) -> Result<Option<String>, &'static str> {
    let mut hodnoty = Vec::new();
    for p in &POLIA {
        hodnoty.push((p.id, h.hodnota(p.id).map(hodnota_riadku).transpose()?));
    }
    if hodnoty.iter().all(|(_, v)| v.is_none()) {
        return Ok(None);
    }
    if h.hodnota("sledovanie_adresa").is_some() != h.hodnota("sledovanie_token").is_some() {
        return Err("pre službu sledovania treba adresu aj token");
    }
    // H339: adresa servera S3 sa overí už v okne (krabička by zlý tvar odmietla a s ním celý súbor)
    if let Some(a) = h.hodnota("s3_adresa") {
        crate::kluc_pouzivatela::over_adresu_s3(a)?;
    }
    let mut t = String::from(
        "# ORCHIDEA – nastavenia pre krabičku (zapísal ORCHIDEA Zapisovač)\r\n\
         # Krabička si ich pri štarte prenesie a tento súbor hneď prepíše – token ani heslo na karte neostane.\r\n",
    );
    for (id, v) in hodnoty {
        t += &format!("{id}={}\r\n", v.unwrap_or(""));
    }
    Ok(Some(t))
}

/// Popis toho, čo pôjde na kartu (len mená polí a sekcií, nikdy hodnoty).
pub fn popis_karty(j: Jazyk, h: &Hodnoty) -> Vec<String> {
    let mut r = Vec::new();
    if h.hodnota("tmdb").is_some() {
        r.push(j.t(["klíč TMDB", "kľúč TMDB", "TMDB key"]).to_string());
    }
    if h.hodnota("sledovanie_token").is_some() {
        r.push(j.t(["služba sledování", "služba sledovania", "tracking service"]).to_string());
    }
    for p in POLIA.iter().filter(|p| p.sekcia > 0 && h.hodnota(p.id).is_some()) {
        let n = j.t(SEKCIE[p.sekcia].nazov).to_string();
        if !r.contains(&n) {
            r.push(n);
        }
    }
    r
}

/// Hodnoty bez Wi-Fi – po zápise obrazu (Wi-Fi už je v `SKLENIK.TXT`, heslo nemá ísť ešte aj do súboru).
pub fn bez_wifi(h: &Hodnoty) -> Hodnoty {
    let mut h = h.clone();
    h.0.retain(|(k, _)| !k.starts_with("wifi"));
    h
}

/// Polia vyplnené v okne, ktoré krabička z karty prevziať nevie (vynechajú sa).
pub fn mimo_karty(h: &Hodnoty) -> Vec<&'static str> {
    h.vyplnene().into_iter().filter(|id| POLIA.iter().any(|p| p.id == *id && !p.na_kartu)).collect()
}

/// **Zapíše `API-TOKENY.TXT`** do koreňa 1. oddielu karty `koren` (prepíše starý; `fsync`). Vráti popis bez
/// hodnôt; `Ok(vec![])` = nebolo čo zapísať.
pub fn zapis_na_kartu(koren: &Path, j: Jazyk, h: &Hodnoty) -> Result<Vec<String>, String> {
    let Some(t) = text_tokenov(h).map_err(str::to_string)? else { return Ok(Vec::new()) };
    let p = koren.join(SUBOR_TOKENOV);
    let mut f = std::fs::File::create(&p).map_err(|e| format!("{SUBOR_TOKENOV}: {:?}", e.kind()))?;
    f.write_all(t.as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|e| format!("{SUBOR_TOKENOV}: {:?}", e.kind()))?;
    Ok(popis_karty(j, h))
}

/// Korene oddielov, na ktorých je karta ORCHIDEA (`SKLENIK.TXT` v koreni).
pub fn karty_orchidea(korene: &[PathBuf]) -> Vec<PathBuf> {
    korene.iter().filter(|k| k.join(SUBOR_NASTAVENIA).is_file()).cloned().collect()
}

/// Meno služby sledovania z karty: `SLEDOVANIE/APLIKACIA.TXT`, riadok `meno=` (ako krabička); najviac 60 znakov.
pub fn meno_sluzby(korene: &[PathBuf]) -> Option<String> {
    korene.iter().find_map(|k| {
        let t = std::fs::read(k.join("SLEDOVANIE").join("APLIKACIA.TXT")).ok()?;
        String::from_utf8_lossy(&t).lines().find_map(|r| {
            let r = r.trim().trim_start_matches('\u{feff}');
            let (kl, v) = r.split_once('=')?;
            let v = v.trim();
            (kl.trim().eq_ignore_ascii_case("meno") && !v.is_empty()).then(|| v.chars().take(60).collect())
        })
    })
}

// ---------------------------------------------------------------------------------------------------------------
// 2. spôsob – cez sieť (objavenie UDP, JSON API v1)
// ---------------------------------------------------------------------------------------------------------------

/// Adresa z domácej siete (ako krabička `api_tokeny::je_lan`): súkromná IPv4 (RFC 1918), link-local, loopback;
/// IPv6 link-local, ULA, loopback.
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

/// Krabička nájdená v sieti.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Krabicka {
    pub meno: String,
    pub adresa: SocketAddr,
}

impl Krabicka {
    /// Do zoznamu v okne: „obývačka – 192.168.1.23“ (port len, keď nie je 80).
    pub fn popis(&self) -> String {
        format!("{} – {}", self.meno, adresa_textom(self.adresa))
    }
}

/// Adresa ako na TV: `192.168.1.23` alebo `192.168.1.23:8080`.
pub fn adresa_textom(a: SocketAddr) -> String {
    if a.port() == 80 { a.ip().to_string() } else { a.to_string() }
}

/// Adresa zadaná rukou (ako na TV): `http://192.168.1.23`, `192.168.1.23:8080`, „obývačka – 192.168.1.23“.
/// Len domáca sieť.
pub fn adresa_z_textu(t: &str) -> Option<SocketAddr> {
    let t = t.trim();
    let t = t.rsplit(" – ").next().unwrap_or(t).trim();
    let t = t.strip_prefix("http://").unwrap_or(t).trim_end_matches('/');
    let a = t
        .parse::<SocketAddr>()
        .ok()
        .or_else(|| t.parse::<IpAddr>().ok().map(|ip| SocketAddr::new(ip, 80)))?;
    je_lan(a.ip()).then_some(a)
}

/// Rozoberie odpoveď objavenia (`{"api":1,"sluzba":"orchidea-nastavenia","meno":…,"port":…}`) od `od`.
pub fn rozober_objavenie(b: &[u8], od: SocketAddr) -> Option<Krabicka> {
    if !je_lan(od.ip()) {
        return None;
    }
    let j = json::rozober(b).ok()?;
    if j.kluc("sluzba")?.text()? != SLUZBA || j.kluc("api")?.cislo()? as u64 != VERZIA_API {
        return None;
    }
    let port = j.kluc("port")?.cislo()?;
    if !(1.0..=65535.0).contains(&port) {
        return None;
    }
    let meno: String = j.kluc("meno").and_then(|m| m.text()).unwrap_or_default().chars().take(60).collect();
    Some(Krabicka { meno, adresa: SocketAddr::new(od.ip(), port as u16) })
}

/// **Nájde krabičky v sieti:** pošle otázku objavenia na `ciele` (v okne vysielanie `255.255.255.255:47474`)
/// a `cakaj` zbiera odpovede (jedna zásuvka, čakanie v `recv` – nič neťahá procesor). Bez duplicít.
pub fn najdi_krabicky(ciele: &[SocketAddr], cakaj: Duration) -> io::Result<Vec<Krabicka>> {
    let u = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    u.set_broadcast(true)?;
    for c in ciele {
        // jedna nedostupná sieť nevadí – skúsia sa ostatné
        let _ = u.send_to(ZIADOST_OBJAVENIA, c);
    }
    let koniec = Instant::now() + cakaj;
    let mut najdene: Vec<Krabicka> = Vec::new();
    let mut b = [0u8; 1024];
    loop {
        let zostava = koniec.saturating_duration_since(Instant::now());
        if zostava.is_zero() {
            break;
        }
        u.set_read_timeout(Some(zostava.max(Duration::from_millis(1))))?;
        match u.recv_from(&mut b) {
            Ok((n, od)) => {
                if let Some(k) = rozober_objavenie(&b[..n], od)
                    && !najdene.iter().any(|x| x.adresa == k.adresa)
                {
                    najdene.push(k);
                }
            }
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => break,
            // Windows hlási ICMP „port nedostupný“ ako chybu ďalšieho čítania – čaká sa ďalej
            Err(e) if e.kind() == io::ErrorKind::ConnectionReset => {}
            Err(e) => return Err(e),
        }
    }
    Ok(najdene)
}

/// Chyba siete alebo API (texty pre okno – [`text_chyby`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChybaApi {
    /// adresa nie je z domácej siete
    MimoSiete,
    /// krabička neodpovedá (spojenie, lehota)
    Neodpoveda,
    /// nesprávny kód (zostáva pokusov)
    Kod(Option<u64>),
    /// kód vypršal
    Vyprsal,
    /// priveľa nesprávnych kódov
    Privela,
    /// iná odpoveď (stav HTTP)
    Odpoved(u16),
    /// odpoveď sa nedá prečítať (iná verzia API)
    ZlaOdpoved,
}

/// Text chyby pre okno.
pub fn text_chyby(j: Jazyk, c: &ChybaApi) -> String {
    match c {
        ChybaApi::MimoSiete => j
            .t([
                "Adresa není z domácí sítě (např. 192.168.1.23).",
                "Adresa nie je z domácej siete (napr. 192.168.1.23).",
                "The address is not from the home network (e.g. 192.168.1.23).",
            ])
            .into(),
        ChybaApi::Neodpoveda => j
            .t([
                "Krabička neodpovídá. Je na televizoru otevřená obrazovka Nastavení – Zadat z telefonu nebo PC?",
                "Krabička neodpovedá. Je na televízore otvorená obrazovka Nastavenia – Zadať z telefónu alebo PC?",
                "The box does not respond. Is the screen Settings – Enter from phone or PC open on the TV?",
            ])
            .into(),
        ChybaApi::Kod(z) => {
            let mut t = j.t(["Nesprávný kód.", "Nesprávny kód.", "Wrong code."]).to_string();
            if let Some(z) = z {
                t += &format!(" {}{z}", j.t(["Zbývá pokusů: ", "Zostáva pokusov: ", "Attempts left: "]));
            }
            t
        }
        ChybaApi::Vyprsal => j
            .t([
                "Kód vypršel – na televizoru zvolte Nový kód.",
                "Kód vypršal – na televízore zvoľte Nový kód.",
                "The code has expired – choose New code on the TV.",
            ])
            .into(),
        ChybaApi::Privela => j
            .t([
                "Příliš mnoho pokusů – na televizoru zvolte Nový kód.",
                "Priveľa pokusov – na televízore zvoľte Nový kód.",
                "Too many attempts – choose New code on the TV.",
            ])
            .into(),
        ChybaApi::Odpoved(s) => format!("{} (HTTP {s})", j.t(["Krabička odmítla žádost", "Krabička odmietla žiadosť", "The box refused the request"])),
        ChybaApi::ZlaOdpoved => j
            .t([
                "Krabička odpověděla jinak – aktualizujte Zapisovač nebo krabičku.",
                "Krabička odpovedala inak – aktualizujte Zapisovač alebo krabičku.",
                "Unexpected answer – update the Writer or the box.",
            ])
            .into(),
    }
}

/// Jedna žiadosť HTTP/1.1 na JSON API (`Connection: close`, telo podľa `Content-Length` alebo do konca spojenia).
/// Vráti stav a telo. Len domáca sieť.
pub fn ziadost_api(
    adresa: SocketAddr,
    metoda: &str,
    kod: &str,
    telo: Option<&str>,
) -> Result<(u16, Vec<u8>), ChybaApi> {
    if !je_lan(adresa.ip()) {
        return Err(ChybaApi::MimoSiete);
    }
    let kod: String = kod.chars().filter(char::is_ascii_digit).take(12).collect();
    let mut s = TcpStream::connect_timeout(&adresa, LEHOTA_SPOJENIA).map_err(|_| ChybaApi::Neodpoveda)?;
    let _ = s.set_read_timeout(Some(LEHOTA_ODPOVEDE));
    let _ = s.set_write_timeout(Some(LEHOTA_SPOJENIA));
    let host = match adresa {
        SocketAddr::V4(a) => a.to_string(),
        SocketAddr::V6(a) => format!("[{}]:{}", a.ip(), a.port()),
    };
    let telo = telo.unwrap_or("");
    let mut z = format!(
        "{metoda} {CESTA_API} HTTP/1.1\r\nHost: {host}\r\nX-Orchidea-Kod: {kod}\r\nAccept: application/json\r\n\
         User-Agent: ORCHIDEA-Zapisovac\r\nConnection: close\r\n"
    );
    if metoda == "POST" {
        z += &format!("Content-Type: application/json\r\nContent-Length: {}\r\n", telo.len());
    }
    z += "\r\n";
    let mut b = z.into_bytes();
    b.extend_from_slice(telo.as_bytes());
    s.write_all(&b).and_then(|_| s.flush()).map_err(|_| ChybaApi::Neodpoveda)?;
    let mut odpoved = Vec::new();
    let mut kus = [0u8; 4096];
    loop {
        match s.read(&mut kus) {
            Ok(0) => break,
            Ok(n) => {
                odpoved.extend_from_slice(&kus[..n]);
                if odpoved.len() > NAJVIAC_ODPOVED {
                    return Err(ChybaApi::ZlaOdpoved);
                }
                if let Some(h) = odpoved.windows(4).position(|w| w == b"\r\n\r\n")
                    && let Some(d) = dlzka_tela(&odpoved[..h])
                    && odpoved.len() >= h + 4 + d
                {
                    break;
                }
            }
            Err(_) if !odpoved.is_empty() => break,
            Err(_) => return Err(ChybaApi::Neodpoveda),
        }
    }
    let h = odpoved.windows(4).position(|w| w == b"\r\n\r\n").ok_or(ChybaApi::ZlaOdpoved)?;
    let hlavicka = std::str::from_utf8(&odpoved[..h]).map_err(|_| ChybaApi::ZlaOdpoved)?;
    let stav = hlavicka
        .lines()
        .next()
        .and_then(|r| r.strip_prefix("HTTP/1."))
        .and_then(|r| r.get(2..5))
        .and_then(|c| c.parse::<u16>().ok())
        .ok_or(ChybaApi::ZlaOdpoved)?;
    let mut telo = odpoved[h + 4..].to_vec();
    if let Some(d) = dlzka_tela(&odpoved[..h]) {
        telo.truncate(d);
    }
    Ok((stav, telo))
}

/// `Content-Length` z hlavičky odpovede.
fn dlzka_tela(h: &[u8]) -> Option<usize> {
    std::str::from_utf8(h).ok()?.split("\r\n").skip(1).find_map(|r| {
        let (k, v) = r.split_once(':')?;
        k.trim().eq_ignore_ascii_case("content-length").then(|| v.trim().parse().ok())?
    })
}

/// Pole, ktoré ponúkla krabička (bez hodnoty – len stav a maska).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoleKrabicky {
    pub id: String,
    pub nazov: String,
    pub popis: String,
    pub tajne: bool,
    pub zadane: bool,
    pub maska: Option<String>,
}

/// Formulár z `GET /api/nastavenia`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formular {
    pub krabicka: String,
    /// sekúnd do konca platnosti kódu
    pub plati_s: u64,
    pub polia: Vec<PoleKrabicky>,
}

impl Formular {
    pub fn pole(&self, id: &str) -> Option<&PoleKrabicky> {
        self.polia.iter().find(|p| p.id == id)
    }
}

/// Chyba podľa odpovede (stav a `chyba` v JSON).
fn chyba_odpovede(stav: u16, j: Option<&json::J>) -> ChybaApi {
    match (stav, j.and_then(|j| j.kluc("chyba")).and_then(json::J::text).as_deref()) {
        (410, _) | (_, Some("vyprsal")) => ChybaApi::Vyprsal,
        (429, _) | (_, Some("privela_pokusov")) => ChybaApi::Privela,
        (401, _) | (_, Some("kod")) => {
            ChybaApi::Kod(j.and_then(|j| j.kluc("zostava_pokusov")).and_then(|z| z.cislo()).map(|z| z as u64))
        }
        (s, _) => ChybaApi::Odpoved(s),
    }
}

/// **Načíta formulár** z krabičky (`GET /api/nastavenia` s kódom).
pub fn nacitaj(adresa: SocketAddr, kod: &str) -> Result<Formular, ChybaApi> {
    let (stav, telo) = ziadost_api(adresa, "GET", kod, None)?;
    let j = json::rozober(&telo).ok();
    if stav != 200 {
        return Err(chyba_odpovede(stav, j.as_ref()));
    }
    let j = j.ok_or(ChybaApi::ZlaOdpoved)?;
    if j.kluc("api").and_then(json::J::cislo).map(|v| v as u64) != Some(VERZIA_API) {
        return Err(ChybaApi::ZlaOdpoved);
    }
    let mut polia = Vec::new();
    for s in j.kluc("sekcie").map(json::J::prvky).unwrap_or_default() {
        for p in s.kluc("polia").map(json::J::prvky).unwrap_or_default() {
            let Some(id) = p.kluc("id").and_then(json::J::text) else { continue };
            polia.push(PoleKrabicky {
                id,
                nazov: p.kluc("nazov").and_then(json::J::text).unwrap_or_default(),
                popis: p.kluc("popis").and_then(json::J::text).unwrap_or_default(),
                tajne: p.kluc("druh").and_then(json::J::text).as_deref() == Some("tajne"),
                zadane: p.kluc("zadane").and_then(json::J::logicka).unwrap_or(false),
                maska: p.kluc("maska").and_then(json::J::text),
            });
        }
    }
    Ok(Formular {
        krabicka: j.kluc("krabicka").and_then(json::J::text).unwrap_or_default(),
        plati_s: j.kluc("plati_s").and_then(json::J::cislo).map_or(0, |v| v as u64),
        polia,
    })
}

/// Telo `POST`: `{"hodnoty":{id:hodnota…},"odobrat":[]}` – len vyplnené polia, ktoré krabička ponúkla.
pub fn json_ziadosti(h: &Hodnoty, f: &Formular) -> String {
    let polia: Vec<String> = POLIA
        .iter()
        .filter_map(|p| Some((p.id, h.hodnota(p.id)?)))
        .filter(|(id, _)| f.pole(id).is_some())
        .map(|(id, v)| format!("{}:{}", json::text(id), json::text(v)))
        .collect();
    format!("{{\"hodnoty\":{{{}}},\"odobrat\":[]}}", polia.join(","))
}

/// Výsledok uloženia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ulozenie {
    /// krabička zmeny prijala (a server vypla)
    pub ulozene: bool,
    /// správy krabičky po poliach (bez hodnôt)
    pub spravy: Vec<String>,
}

/// **Uloží** vyplnené polia, ktoré krabička ponúkla (`POST /api/nastavenia`). 422 = krabička zmeny neprijala
/// (zlý tvar, neplatný kľúč) – `ulozene: false` so správami.
pub fn uloz(adresa: SocketAddr, kod: &str, h: &Hodnoty, f: &Formular) -> Result<Ulozenie, ChybaApi> {
    let (stav, telo) = ziadost_api(adresa, "POST", kod, Some(&json_ziadosti(h, f)))?;
    let j = json::rozober(&telo).ok();
    if stav != 200 && stav != 422 {
        return Err(chyba_odpovede(stav, j.as_ref()));
    }
    let j = j.ok_or(ChybaApi::ZlaOdpoved)?;
    let spravy = j
        .kluc("vysledky")
        .map(json::J::prvky)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|v| v.kluc("sprava").and_then(json::J::text))
        .collect();
    Ok(Ulozenie {
        ulozene: stav == 200 && j.kluc("ulozene").and_then(json::J::logicka) == Some(true),
        spravy,
    })
}

/// Vyplnené polia, ktoré krabička nepozná (do žiadosti nejdú – okno to povie).
pub fn mimo_krabicky(h: &Hodnoty, f: &Formular) -> Vec<&'static str> {
    h.vyplnene().into_iter().filter(|id| f.pole(id).is_none()).collect()
}

/// Adresa počítača v domácej sieti (rozhranie s predvolenou trasou): UDP `connect` na verejnú adresu nič
/// neposiela, len vyberie trasu (RFC 768 – spojenie UDP je len lokálny záznam).
fn adresa_pocitaca() -> Option<Ipv4Addr> {
    let u = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    u.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match u.local_addr().ok()?.ip() {
        IpAddr::V4(a) if a.is_private() => Some(a),
        _ => None,
    }
}

/// Vysielanie podsiete /24 k adrese (domáce routery: 192.168.x.0/24).
pub fn vysielanie_24(a: Ipv4Addr) -> Ipv4Addr {
    let o = a.octets();
    Ipv4Addr::new(o[0], o[1], o[2], 255)
}

/// Ciele objavenia: obmedzené vysielanie `255.255.255.255`, vysielanie podsiete /24 rozhrania s predvolenou
/// trasou (Windows posiela obmedzené vysielanie len jedným rozhraním – pri VPN alebo virtuálnych sieťových
/// kartách nemusí byť to domáce) a ďalšie adresy (skúšky: adresa servera).
pub fn ciele_objavenia(dalsie: &[&str]) -> Vec<SocketAddr> {
    let mut c = vec![SocketAddr::from((Ipv4Addr::BROADCAST, PORT_OBJAVENIA))];
    if let Some(a) = adresa_pocitaca() {
        c.push(SocketAddr::from((vysielanie_24(a), PORT_OBJAVENIA)));
    }
    for d in dalsie {
        // bez DNS: adresa IP s portom alebo bez neho (port objavenia)
        let a = d
            .parse::<SocketAddr>()
            .ok()
            .or_else(|| d.parse::<IpAddr>().ok().map(|ip| SocketAddr::new(ip, PORT_OBJAVENIA)));
        c.extend(a.filter(|a| je_lan(a.ip())));
    }
    c
}

// ---------------------------------------------------------------------------------------------------------------
// malý JSON (RFC 8259) – len to, čo klient potrebuje
// ---------------------------------------------------------------------------------------------------------------

mod json {
    /// Hodnota JSON.
    #[derive(Debug, Clone, PartialEq)]
    pub enum J {
        Null,
        Logicka(bool),
        Cislo(f64),
        Text(String),
        Pole(Vec<J>),
        Objekt(Vec<(String, J)>),
    }

    impl J {
        pub fn kluc(&self, k: &str) -> Option<&J> {
            match self {
                J::Objekt(o) => o.iter().find(|(m, _)| m == k).map(|(_, v)| v),
                _ => None,
            }
        }

        pub fn prvky(&self) -> Vec<&J> {
            match self {
                J::Pole(p) => p.iter().collect(),
                _ => Vec::new(),
            }
        }

        pub fn text(&self) -> Option<String> {
            match self {
                J::Text(t) => Some(t.clone()),
                _ => None,
            }
        }

        pub fn cislo(&self) -> Option<f64> {
            match self {
                J::Cislo(c) => Some(*c),
                _ => None,
            }
        }

        pub fn logicka(&self) -> Option<bool> {
            match self {
                J::Logicka(b) => Some(*b),
                _ => None,
            }
        }
    }

    /// Reťazec JSON s úvodzovkami (RFC 8259 7: `"` `\` a riadiace znaky ako `\uXXXX`).
    pub fn text(s: &str) -> String {
        let mut o = String::with_capacity(s.len() + 2);
        o.push('"');
        for c in s.chars() {
            match c {
                '"' => o.push_str("\\\""),
                '\\' => o.push_str("\\\\"),
                c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
                c => o.push(c),
            }
        }
        o.push('"');
        o
    }

    struct Citac<'a> {
        b: &'a [u8],
        i: usize,
        hlbka: u32,
    }

    /// Rozoberie celý text JSON; chyba = pevný text.
    pub fn rozober(b: &[u8]) -> Result<J, &'static str> {
        let mut c = Citac { b, i: 0, hlbka: 0 };
        let v = c.hodnota()?;
        c.medzery();
        if c.i != b.len() {
            return Err("za hodnotou JSON je ešte text");
        }
        Ok(v)
    }

    impl Citac<'_> {
        fn medzery(&mut self) {
            while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\r' | b'\n') {
                self.i += 1;
            }
        }

        fn ocakavaj(&mut self, s: &[u8]) -> Result<(), &'static str> {
            if self.b[self.i..].starts_with(s) {
                self.i += s.len();
                Ok(())
            } else {
                Err("neočakávaný znak v JSON")
            }
        }

        fn hodnota(&mut self) -> Result<J, &'static str> {
            self.medzery();
            match self.b.get(self.i).copied().ok_or("JSON končí predčasne")? {
                b'n' => self.ocakavaj(b"null").map(|_| J::Null),
                b't' => self.ocakavaj(b"true").map(|_| J::Logicka(true)),
                b'f' => self.ocakavaj(b"false").map(|_| J::Logicka(false)),
                b'"' => self.retazec().map(J::Text),
                b'[' | b'{' => {
                    self.hlbka += 1;
                    if self.hlbka > 32 {
                        return Err("JSON je privnorený");
                    }
                    let v = if self.b[self.i] == b'[' { self.pole() } else { self.objekt() };
                    self.hlbka -= 1;
                    v
                }
                _ => self.cislo(),
            }
        }

        fn pole(&mut self) -> Result<J, &'static str> {
            self.i += 1;
            let mut p = Vec::new();
            self.medzery();
            if self.b.get(self.i) == Some(&b']') {
                self.i += 1;
                return Ok(J::Pole(p));
            }
            loop {
                p.push(self.hodnota()?);
                self.medzery();
                match self.b.get(self.i) {
                    Some(b',') => self.i += 1,
                    Some(b']') => {
                        self.i += 1;
                        return Ok(J::Pole(p));
                    }
                    _ => return Err("v poli JSON chýba , alebo ]"),
                }
            }
        }

        fn objekt(&mut self) -> Result<J, &'static str> {
            self.i += 1;
            let mut o = Vec::new();
            self.medzery();
            if self.b.get(self.i) == Some(&b'}') {
                self.i += 1;
                return Ok(J::Objekt(o));
            }
            loop {
                self.medzery();
                if self.b.get(self.i) != Some(&b'"') {
                    return Err("kľúč JSON nie je reťazec");
                }
                let k = self.retazec()?;
                self.medzery();
                self.ocakavaj(b":")?;
                o.push((k, self.hodnota()?));
                self.medzery();
                match self.b.get(self.i) {
                    Some(b',') => self.i += 1,
                    Some(b'}') => {
                        self.i += 1;
                        return Ok(J::Objekt(o));
                    }
                    _ => return Err("v objekte JSON chýba , alebo }"),
                }
            }
        }

        fn hex4(&mut self) -> Result<u32, &'static str> {
            let h = self.b.get(self.i..self.i + 4).ok_or("krátke \\u v JSON")?;
            let h = std::str::from_utf8(h).map_err(|_| "zlé \\u v JSON")?;
            self.i += 4;
            u32::from_str_radix(h, 16).map_err(|_| "zlé \\u v JSON")
        }

        fn retazec(&mut self) -> Result<String, &'static str> {
            self.i += 1;
            let mut o: Vec<u8> = Vec::new();
            loop {
                let c = *self.b.get(self.i).ok_or("neukončený reťazec JSON")?;
                self.i += 1;
                match c {
                    b'"' => return String::from_utf8(o).map_err(|_| "reťazec JSON nie je UTF-8"),
                    b'\\' => {
                        let e = *self.b.get(self.i).ok_or("neukončený reťazec JSON")?;
                        self.i += 1;
                        let z = match e {
                            b'"' => '"',
                            b'\\' => '\\',
                            b'/' => '/',
                            b'b' => '\u{8}',
                            b'f' => '\u{c}',
                            b'n' => '\n',
                            b'r' => '\r',
                            b't' => '\t',
                            b'u' => {
                                let mut k = self.hex4()?;
                                // náhradný pár UTF-16 (RFC 8259 7)
                                if (0xD800..0xDC00).contains(&k) && self.b[self.i..].starts_with(b"\\u") {
                                    self.i += 2;
                                    let n = self.hex4()?;
                                    if (0xDC00..0xE000).contains(&n) {
                                        k = 0x10000 + ((k - 0xD800) << 10) + (n - 0xDC00);
                                    }
                                }
                                char::from_u32(k).unwrap_or('\u{FFFD}')
                            }
                            _ => return Err("neznáma úniková postupnosť JSON"),
                        };
                        let mut buf = [0u8; 4];
                        o.extend_from_slice(z.encode_utf8(&mut buf).as_bytes());
                    }
                    c if c < 0x20 => return Err("riadiaci znak v reťazci JSON"),
                    c => o.push(c),
                }
            }
        }

        fn cislo(&mut self) -> Result<J, &'static str> {
            let z = self.i;
            while self.i < self.b.len()
                && matches!(self.b[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
            {
                self.i += 1;
            }
            std::str::from_utf8(&self.b[z..self.i])
                .ok()
                .and_then(|t| t.parse::<f64>().ok())
                .map(J::Cislo)
                .ok_or("zlé číslo JSON")
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::net::TcpListener;
    use std::sync::mpsc;

    const TMDB: &str = "0123456789abcdef0123456789abcdef";
    const TOKEN: &str = "skusobny-token-XYZ987";
    const HESLO: &str = "tajne-heslo-wifi-55";

    fn hodnoty() -> Hodnoty {
        let mut h = Hodnoty::default();
        h.nastav("tmdb", TMDB);
        h.nastav("sledovanie_adresa", "sluzba.example");
        h.nastav("sledovanie_token", TOKEN);
        h.nastav("wifi_heslo", HESLO);
        h.nastav("pocasie_obec", "Žilina");
        h
    }

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("h69-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn h69_polia_maju_sekcie_a_jedinecne_id() {
        for (i, p) in POLIA.iter().enumerate() {
            assert!(p.sekcia < SEKCIE.len(), "{}", p.id);
            assert!(POLIA[..i].iter().all(|q| q.id != p.id), "dvojité id {}", p.id);
        }
        assert!(polia_sekcie(2).len() <= 5, "sekcia sa musí zmestiť do 5 riadkov okna");
        assert!((0..SEKCIE.len()).all(|s| !polia_sekcie(s).is_empty() && polia_sekcie(s).len() <= 5));
        assert_eq!(nazov_pola(Jazyk::Sk, &POLIA[1], None), "Služba sledovania – adresa");
        assert_eq!(nazov_pola(Jazyk::En, &POLIA[2], Some("Moja")), "Moja – personal token");
        assert_eq!(crate::texty::z_langid(0x05), Jazyk::Cs);
        assert_eq!(crate::texty::z_langid(0x1B), Jazyk::Sk);
        assert_eq!(crate::texty::z_langid(0x07), Jazyk::En);
    }

    /// H89: šetrič obrazovky – sekcia a polia s id krabičky (`nastavenia_krabicky::POLIA_SETRICA`), na kartu aj
    /// cez sieť (cez sieť sa pole zapne samo, keď ho krabička ponúkne – staršia krabička ho nemá).
    #[test]
    fn h89_setric_v_setupe() {
        let s = SEKCIE.iter().position(|x| x.id == "setric").expect("sekcia šetriča");
        let ids: Vec<&str> = polia_sekcie(s).into_iter().map(|i| POLIA[i].id).collect();
        assert_eq!(
            ids,
            ["setric_druh", "setric_po_min", "setric_interval_s", "setric_prelinanie", "setric_hodiny"]
        );
        // H216: striedanie vo vlastnej sekcii
        let s2 = SEKCIE.iter().position(|x| x.id == "setric_striedanie").expect("sekcia striedania");
        assert_eq!(
            polia_sekcie(s2).into_iter().map(|i| POLIA[i].id).collect::<Vec<_>>(),
            ["setric_striedat"]
        );
        assert!(polia_sekcie(s).into_iter().all(|i| POLIA[i].na_kartu && !POLIA[i].tajne));
        for j in [Jazyk::Cs, Jazyk::Sk, Jazyk::En] {
            assert!(!j.t(SEKCIE[s].nazov).is_empty() && j.t(SEKCIE[s].popis).contains("ALBUM"));
        }
        let mut h = Hodnoty::default();
        h.nastav("setric_druh", "album");
        h.nastav("setric_po_min", "15");
        let t = text_tokenov(&h).unwrap().unwrap();
        assert!(t.contains("setric_druh=album\r\n") && t.contains("setric_po_min=15\r\n"), "{t}");
        assert_eq!(popis_karty(Jazyk::Sk, &h), vec!["Šetrič obrazovky"]);
    }

    /// H174, H201: vzhľad podľa obdobia – sekcia Vzhľad s jedným poľom s id krabičky, na kartu aj cez sieť.
    #[test]
    fn h174_vianocny_vzhlad_v_setupe() {
        let s = SEKCIE.iter().position(|x| x.id == "vzhlad").expect("sekcia Vzhľad");
        let ids: Vec<&str> = polia_sekcie(s).into_iter().map(|i| POLIA[i].id).collect();
        assert_eq!(ids, ["vzhlad_obdobia", "okraje_tv"]);
        assert!(polia_sekcie(s).into_iter().all(|i| POLIA[i].na_kartu && !POLIA[i].tajne));
        let mut h = Hodnoty::default();
        h.nastav("vzhlad_obdobia", "jar");
        let t = text_tokenov(&h).unwrap().unwrap();
        assert!(t.contains("vzhlad_obdobia=jar\r\n"), "{t}");
        assert_eq!(popis_karty(Jazyk::Sk, &h), vec!["Vzhľad"]);
        // H208: okraje TV v tej istej sekcii
        h.nastav("okraje_tv", "36,16");
        let t = text_tokenov(&h).unwrap().unwrap();
        assert!(t.contains("okraje_tv=36,16\r\n"), "{t}");
    }

    /// **H239:** priestorový zvuk do TV – sekcia Zvuk s jedným poľom s id krabičky (`zvuk_vystup`), na kartu aj
    /// cez sieť.
    #[test]
    fn h239_priestorovy_zvuk_v_setupe() {
        let s = SEKCIE.iter().position(|x| x.id == "zvuk").expect("sekcia Zvuk");
        let ids: Vec<&str> = polia_sekcie(s).into_iter().map(|i| POLIA[i].id).collect();
        assert_eq!(ids, ["zvuk_vystup"]);
        assert!(polia_sekcie(s).into_iter().all(|i| POLIA[i].na_kartu && !POLIA[i].tajne));
        let mut h = Hodnoty::default();
        h.nastav("zvuk_vystup", "stereo");
        let t = text_tokenov(&h).unwrap().unwrap();
        assert!(t.contains("zvuk_vystup=stereo\r\n"), "{t}");
        assert_eq!(popis_karty(Jazyk::Sk, &h), vec!["Zvuk"]);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h69_subor_tokenov_na_kartu_bez_tokenov_vo_vypise() {
        let h = hodnoty();
        let dbg = format!("{h:?}");
        assert!(!dbg.contains(TMDB) && !dbg.contains(TOKEN) && !dbg.contains(HESLO), "{dbg}");
        let d = docasny("karta");
        std::fs::write(d.join(SUBOR_NASTAVENIA), "meno=x\n").unwrap();
        assert_eq!(karty_orchidea(&[d.clone(), d.join("nie")]), vec![d.clone()]);
        let popis = zapis_na_kartu(&d, Jazyk::Sk, &h).unwrap();
        let spolu = popis.join(" ");
        assert_eq!(popis, vec!["kľúč TMDB", "služba sledovania", "Počasie na Domove", "Wi-Fi"]);
        assert!(!spolu.contains(TMDB) && !spolu.contains(TOKEN) && !spolu.contains(HESLO));
        let t = std::fs::read_to_string(d.join(SUBOR_TOKENOV)).unwrap();
        // riadky presne ako číta krabička (api_tokeny::rozober_subor, H79 dalsie_zo_suboru): kľúč=hodnota, CRLF
        let riadky: Vec<(&str, &str)> = t
            .split("\r\n")
            .filter(|r| !r.is_empty() && !r.starts_with('#'))
            .map(|r| r.split_once('=').unwrap())
            .filter(|(_, v)| !v.is_empty())
            .collect();
        assert_eq!(
            riadky,
            vec![
                ("tmdb", TMDB),
                ("sledovanie_adresa", "sluzba.example"),
                ("sledovanie_token", TOKEN),
                ("pocasie_obec", "Žilina"),
                ("wifi_heslo", HESLO)
            ]
        );
        assert_eq!(t.matches("=\r\n").count() + riadky.len(), POLIA.len(), "každé pole jeden riadok");
        assert!(mimo_karty(&h).is_empty(), "H79: krabička prevezme všetky polia");
        // po zápise obrazu bez Wi-Fi (tá je už v SKLENIK.TXT)
        let b = bez_wifi(&h);
        assert!(b.hodnota("wifi_heslo").is_none() && b.hodnota("tmdb").is_some());
        assert!(!text_tokenov(&b).unwrap().unwrap().contains(HESLO));
        // služba bez tokenu krabička odmietne – okno to povie hneď
        let mut zla = Hodnoty::default();
        zla.nastav("sledovanie_adresa", "sluzba.example");
        assert!(text_tokenov(&zla).is_err());
        zla.nastav("sledovanie_adresa", "");
        assert_eq!(text_tokenov(&zla), Ok(None));
        assert_eq!(zapis_na_kartu(&d, Jazyk::Sk, &zla), Ok(Vec::new()));
        let mut zalomenie = Hodnoty::default();
        zalomenie.nastav("tmdb", "abc\ntmdb=x");
        assert!(text_tokenov(&zalomenie).is_err());
        // meno služby z karty
        std::fs::create_dir_all(d.join("SLEDOVANIE")).unwrap();
        std::fs::write(d.join("SLEDOVANIE").join("APLIKACIA.TXT"), "\u{feff}# x\r\nMENO=Moja služba\r\n")
            .unwrap();
        assert_eq!(meno_sluzby(&[d.join("nie"), d.clone()]).as_deref(), Some("Moja služba"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn h69_adresy_len_domaca_siet() {
        assert_eq!(adresa_z_textu("http://192.168.1.23/"), Some("192.168.1.23:80".parse().unwrap()));
        assert_eq!(adresa_z_textu("10.0.0.5:8080"), Some("10.0.0.5:8080".parse().unwrap()));
        assert_eq!(
            adresa_z_textu("obývačka – 192.168.1.23:8080"),
            Some("192.168.1.23:8080".parse().unwrap())
        );
        assert_eq!(adresa_z_textu("8.8.8.8"), None);
        assert_eq!(adresa_z_textu("nieco"), None);
        assert!(je_lan("fe80::1".parse().unwrap()) && !je_lan("2001:db8::1".parse().unwrap()));
        assert_eq!(ziadost_api("8.8.8.8:80".parse().unwrap(), "GET", "1", None), Err(ChybaApi::MimoSiete));
        let k = Krabicka { meno: "obývačka".into(), adresa: "192.168.1.23:80".parse().unwrap() };
        assert_eq!(k.popis(), "obývačka – 192.168.1.23");
    }

    #[test]
    fn h69_json_citanie_a_zapis() {
        let j = json::rozober(
            b" {\"a\":[1,-2.5e1,true,null],\"b\":\"\\u010d\\\"\\\\\\n\\ud83d\\ude00\",\"c\":{}} ",
        )
        .unwrap();
        assert_eq!(j.kluc("a").unwrap().prvky().len(), 4);
        assert_eq!(j.kluc("a").unwrap().prvky()[1].cislo(), Some(-25.0));
        assert_eq!(j.kluc("b").unwrap().text().as_deref(), Some("č\"\\\n😀"));
        assert!(json::rozober(b"{\"a\":1} x").is_err());
        assert!(json::rozober(b"{\"a\":").is_err());
        assert!(json::rozober(&[b'['; 100]).is_err());
        assert_eq!(json::text("a\"b\\\u{1}č"), "\"a\\\"b\\\\\\u0001č\"");
        let t = json::text("x\ny");
        assert_eq!(json::rozober(t.as_bytes()).unwrap().text().as_deref(), Some("x\ny"));
    }

    /// Skúšobná krabička (len 127.0.0.1): objavenie UDP ako `api_tokeny::spusti`.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá sokety ani vlákna")]
    fn h69_objavenie_udp_otazka_a_odpoved() {
        let u = UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = u.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel();
        let vlakno = std::thread::spawn(move || {
            u.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut b = [0u8; 64];
            let (n, od) = u.recv_from(&mut b).unwrap();
            tx.send(b[..n].to_vec()).unwrap();
            if b[..n].trim_ascii() == ZIADOST_OBJAVENIA {
                let o = r#"{"api":1,"sluzba":"orchidea-nastavenia","meno":"obývačka","port":8080}"#;
                u.send_to(o.as_bytes(), od).unwrap();
                // druhá rovnaká odpoveď sa nezdvojí
                u.send_to(o.as_bytes(), od).unwrap();
            }
        });
        let ciel: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
        let najdene = najdi_krabicky(&[ciel], Duration::from_millis(800)).unwrap();
        vlakno.join().unwrap();
        assert_eq!(rx.recv().unwrap(), ZIADOST_OBJAVENIA);
        assert_eq!(
            najdene,
            vec![Krabicka { meno: "obývačka".into(), adresa: "127.0.0.1:8080".parse().unwrap() }]
        );
        // iná služba, iná verzia alebo adresa mimo domácej siete sa nezaradí
        let od: SocketAddr = "192.168.1.5:47474".parse().unwrap();
        assert!(
            rozober_objavenie(br#"{"api":2,"sluzba":"orchidea-nastavenia","meno":"x","port":80}"#, od)
                .is_none()
        );
        assert!(rozober_objavenie(br#"{"api":1,"sluzba":"ine","meno":"x","port":80}"#, od).is_none());
        let von: SocketAddr = "8.8.8.8:47474".parse().unwrap();
        assert!(
            rozober_objavenie(br#"{"api":1,"sluzba":"orchidea-nastavenia","meno":"x","port":80}"#, von)
                .is_none()
        );
        assert_eq!(ciele_objavenia(&[])[0], SocketAddr::from((Ipv4Addr::BROADCAST, PORT_OBJAVENIA)));
        assert!(ciele_objavenia(&["127.0.0.1:47474"]).contains(&"127.0.0.1:47474".parse().unwrap()));
        assert!(ciele_objavenia(&["192.168.1.5"]).contains(&"192.168.1.5:47474".parse().unwrap()));
        assert!(
            !ciele_objavenia(&["8.8.8.8", "nieco.example"])
                .iter()
                .any(|a| a.port() != PORT_OBJAVENIA || a.ip() == IpAddr::from([8, 8, 8, 8]))
        );
        assert_eq!(vysielanie_24(Ipv4Addr::new(192, 168, 1, 23)), Ipv4Addr::new(192, 168, 1, 255));
    }

    /// Prečíta žiadosť skúšobného servera (hlavička + telo podľa Content-Length).
    fn citaj_ziadost(s: &mut TcpStream) -> (String, String) {
        let mut b = Vec::new();
        let mut kus = [0u8; 2048];
        loop {
            let n = s.read(&mut kus).unwrap();
            b.extend_from_slice(&kus[..n]);
            if let Some(h) = b.windows(4).position(|w| w == b"\r\n\r\n") {
                let d = dlzka_tela(&b[..h]).unwrap_or(0);
                if b.len() >= h + 4 + d || n == 0 {
                    let hl = String::from_utf8_lossy(&b[..h]).into_owned();
                    return (hl, String::from_utf8_lossy(&b[h + 4..]).into_owned());
                }
            }
            if n == 0 {
                return (String::from_utf8_lossy(&b).into_owned(), String::new());
            }
        }
    }

    fn odpovedz(s: &mut TcpStream, stav: u16, telo: &str) {
        let o = format!(
            "HTTP/1.1 {stav} X\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{telo}",
            telo.len()
        );
        s.write_all(o.as_bytes()).unwrap();
    }

    const FORMULAR: &str = r#"{"api":1,"krabicka":"obývačka","jazyk":"sk","plati_s":540,"sekcie":[{"id":"api_tokeny","nazov":"API tokeny","popis":"","polia":[{"id":"tmdb","nazov":"Kľúč TMDB","popis":"","druh":"tajne","zadane":true,"maska":"…cdef","odobrat":"tmdb"},{"id":"sledovanie_adresa","nazov":"Moja – adresa","popis":"","druh":"adresa","zadane":false,"maska":null,"odobrat":"sledovanie"},{"id":"sledovanie_token","nazov":"Moja – osobný token","popis":"","druh":"tajne","zadane":false,"maska":null,"odobrat":"sledovanie"}]}]}"#;

    /// Skúšobná krabička (len 127.0.0.1): JSON API v1 ako `api_tokeny::Obsluha::obsluz` – zlý kód, GET, POST.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá sokety ani vlákna")]
    fn h69_json_api_proti_skusobnemu_serveru() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let adresa = l.local_addr().unwrap();
        let (tx, rx) = mpsc::channel::<(String, String)>();
        let vlakno = std::thread::spawn(move || {
            for (i, s) in l.incoming().take(4).enumerate() {
                let mut s = s.unwrap();
                let (h, telo) = citaj_ziadost(&mut s);
                let kod_ok = h.to_ascii_lowercase().contains("\r\nx-orchidea-kod: 123456");
                tx.send((h.clone(), telo.clone())).unwrap();
                match i {
                    0 => odpovedz(&mut s, 401, r#"{"api":1,"chyba":"kod","zostava_pokusov":4}"#),
                    1 => {
                        assert!(kod_ok && h.starts_with("GET /api/nastavenia HTTP/1.1\r\n"), "{h}");
                        odpovedz(&mut s, 200, FORMULAR)
                    }
                    2 => odpovedz(
                        &mut s,
                        422,
                        r#"{"api":1,"ulozene":false,"vysledky":[{"id":"tmdb","stav":"neplatne","ok":false,"sprava":"Kľúč TMDB: služba ho odmietla – neplatí"}]}"#,
                    ),
                    _ => odpovedz(
                        &mut s,
                        200,
                        r#"{"api":1,"ulozene":true,"vysledky":[{"id":"tmdb","stav":"ulozene","ok":true,"sprava":"Kľúč TMDB: uložené a overené"}]}"#,
                    ),
                }
            }
        });
        assert_eq!(nacitaj(adresa, "000 000"), Err(ChybaApi::Kod(Some(4))));
        let f = nacitaj(adresa, "123 456").unwrap();
        assert_eq!((f.krabicka.as_str(), f.plati_s, f.polia.len()), ("obývačka", 540, 3));
        let tmdb = f.pole("tmdb").unwrap();
        assert!(tmdb.tajne && tmdb.zadane && tmdb.maska.as_deref() == Some("…cdef"));
        assert_eq!(f.pole("sledovanie_token").unwrap().nazov, "Moja – osobný token");
        let h = hodnoty();
        assert_eq!(mimo_krabicky(&h, &f), vec!["pocasie_obec", "wifi_heslo"]);
        let zle = uloz(adresa, "123456", &h, &f).unwrap();
        assert!(!zle.ulozene && zle.spravy == ["Kľúč TMDB: služba ho odmietla – neplatí"]);
        let ok = uloz(adresa, "123456", &h, &f).unwrap();
        assert!(ok.ulozene && ok.spravy == ["Kľúč TMDB: uložené a overené"]);
        vlakno.join().unwrap();
        let ziadosti: Vec<(String, String)> = rx.iter().collect();
        assert_eq!(ziadosti.len(), 4);
        let (h, telo) = &ziadosti[3];
        assert!(h.starts_with("POST /api/nastavenia HTTP/1.1\r\n"), "{h}");
        assert!(h.contains(&format!("\r\nHost: {adresa}")), "Host pre poistku krabičky proti DNS rebinding");
        // telo: len polia, ktoré krabička ponúkla (heslo Wi-Fi a obec nie)
        let j = json::rozober(telo.as_bytes()).unwrap();
        let hodnoty = j.kluc("hodnoty").unwrap();
        assert_eq!(hodnoty.kluc("tmdb").and_then(json::J::text).as_deref(), Some(TMDB));
        assert_eq!(hodnoty.kluc("sledovanie_token").and_then(json::J::text).as_deref(), Some(TOKEN));
        assert!(hodnoty.kluc("wifi_heslo").is_none() && hodnoty.kluc("pocasie_obec").is_none());
        assert_eq!(j.kluc("odobrat").map(|o| o.prvky().len()), Some(0));
        // krabička vypnutá → neodpovedá (žiadne čakanie navyše)
        assert_eq!(nacitaj(adresa, "123456"), Err(ChybaApi::Neodpoveda));
        assert!(text_chyby(Jazyk::Sk, &ChybaApi::Kod(Some(4))).ends_with("Zostáva pokusov: 4"));
    }
}

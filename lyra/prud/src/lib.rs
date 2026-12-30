//! **LÝRA – prehrávanie zo siete** (fáza S3-2, prúd D): vlastný kód bez cudzích knižníc.
//!
//! ```text
//! podpísaná adresa (plán S3) ─▶ OtvaracHttp ─▶ ZdrojRozsahu ─▶ kontajner (MKV, MP4, TS…) ─┐
//!                               (HTTP/1.1, TLS 1.3   (bloky, Range,          vo vlákne    │
//!                                orchidea-siet)       If-Range, obnova)       „lyra-prud“  │
//!                                                                                         ▼
//!                          jadro r5 (slučka KLÍČA, lyra-mpv) ◀── fronta paketov (rozpočet podľa krabičky)
//! ```
//!
//! - [`rozsah`] – **zdroj HTTP `Range`** (RFC 9110 §14): súbor na serveri sa číta po blokoch od ľubovoľnej
//!   pozície, súvislé čítanie pokračuje tým istým spojením, prerušené spojenie sa obnoví od posledného bajtu,
//!   zmena súboru na serveri sa rozpozná (`If-Range`, dĺžka), vypršaná podpísaná adresa sa dá vymeniť za novú
//!   bez nového otvorenia súboru ([`rozsah::Ovladanie::vymen`]).
//! - [`http`] – klient a otvárač požiadaviek cez vlastné HTTP/1.1 a TLS 1.3 (`orchidea-siet`).
//! - [`hls`] – **HLS na požiadanie s posunom** (plán S3 `remux`, `audio_transcode`): hlavný a mediálny zoznam,
//!   inicializácia a segmenty fMP4 alebo MPEG-TS do živého zdroja, rastúci zoznam, posun za vygenerovaný úsek.
//! - [`vlakno`] – **kontajner vo vlákne**: čítačka kontajnera beží vo vlastnom vlákne a plní ohraničenú frontu
//!   paketov; jadro r5 z nej berie bez čakania (prázdna fronta = [`orchidea_media::Kontajner::caka_na_udaje`]).
//!   Slučka KLÍČA tak nikdy nečaká na sieť.
//! - [`s3`] – **prehrávanie podľa plánu S3**: otvorenie podľa metódy plánu, kedy hlásiť priebeh, preskočenie
//!   úvodu a ďalší diel (bez siete – hlásenia posiela hostiteľ).
//! - [`volba_zvuku`] – **H80: jazyk zvuku živej stanice za behu** (HLS vydania aj MPEG-TS s viacerými PID).
//! - [`zvuk_vlakno`] – **H106: samostatný zvuk živého HLS vo vlastnom vlákne** (visiace spojenie zvuku nezastaví
//!   obraz).
//! - [`titulky_suboru`] – **H223: titulky priamo z pôvodného súboru pri prúde HLS** (rozsahy HTTP, index
//!   kontajnera, len pakety titulkovej stopy po dávkach).
//! - [`titulky_hls`] – **H450: titulky filmu IPTV z vydaní HLS** (`EXT-X-MEDIA:TYPE=SUBTITLES`, segmenty WebVTT
//!   s `X-TIMESTAMP-MAP`, oddelené vlákno s nízkou záťažou).
//! - [`rozpocet`] – veľkosť vyrovnávacej pamäte podľa pamäte krabičky (RPi 3 B+ 64 MiB, nie stovky MiB).
//!
//! Súkromie: adresa servera ani podpísaná adresa sa nikde nevypíše (`Debug` ukazuje len dĺžky a počty).
//! Chlad: žiadne čakanie naprázdno – vlákno spí, keď je fronta plná, a zobudí sa, až keď klesne pod 3/4.

pub mod hls;
pub mod http;
pub mod rozpocet;
pub mod rozsah;
pub mod s3;
/// H424: miestny súbor v prehrávači S3 (LÝRA – Moje médiá) – adresa úlohy `subor:<cesta>`.
pub mod subor;
pub mod titulky_hls;
pub mod titulky_suboru;
pub mod uloha;
pub mod vlakno;
pub mod volba_zvuku;
pub mod zivy;
pub mod zvuk_vlakno;

pub use hls::{
    Hlasenie, HlasenieObnovy, KontajnerHls, Obnova, PosunMimo, RIEDENIE_OBNOVY, RiedenieObnovy, Stahovac,
    VolbyHls, riadok_variantu, riadok_zvuku, vyber_zvuk, vyber_zvuk_poradie, vyber_zvuk_s,
    vyber_zvuk_s_dovodom,
};
pub use http::{KlientHttp, OtvaracHttp};
pub use rozpocet::{pamat_systemu, predvoleny_rozpocet, rozpocet_podla_pamate};
pub use rozsah::{
    BEZ_DLZKY_A_PRETACANIA, CitanieOdPozicie, NEDOVOLUJE_PRETACANIE, NEZNAMA_DLZKA, NEZNAMA_DLZKA_CHYBA,
    OdpovedRozsahu, Otvarac, Otvorenie, Ovladanie, RozsahObsahu, Statistika, VolbyRozsahu, ZdrojRozsahu,
    opis_odpovede, rozober_rozsah,
};
pub use s3::{
    HlasenieS3, OtvorenyPlan, PopisUlohy, RIADOK_DALSI, RIADOK_PREDOSLY, StopaUlohy, UlohaS3,
    VyberBezServera, otvor_plan, otvor_ulohu, riadok_zmeny,
};
pub use titulky_hls::{StatistikaTitulkovHls, TitulkoveVydanie, VolbaTitulkovHls};
pub use titulky_suboru::{CitanieTitulkov, SpravaTitulkov, VolbyTitulkovSuboru};
pub use uloha::{CisloPrudu, cislo_z_riadku, riadok_cisla};
pub use uloha::{CitacUloh, OtvorenyPrud, RiadokUlohy, UlohaPrudu, otvor_prud};
pub use vlakno::{FrontaZvuku, KontajnerVoVlakne, Otvaranie, StavFronty, VolbyVlakna, ZasahFronty};
pub use volba_zvuku::{
    DruhVyberu, JedenZvuk, VolbaZvuku, VyberZvuku, ZvukoveVydanie, poradie_jazyka, poradie_jazyka_s,
};
pub use zivy::{HlasenieNazvu, VolbyZiveho, ZivyPrud};

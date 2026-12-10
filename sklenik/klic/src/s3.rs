//! **S3** – strana správcu systému (KLÍČ) pre vlastný klient domáceho mediálneho servera S3 (vlákno F, fáza S3-6;
//! rozhodnutia R429+). Podklad: súkromný dokument projektu `claude/lyra-s3.md`. **Meno aplikácie, adresu servera ani
//! prihlasovacie údaje nikde nepíšeme – len „S3“;** do zberača a záznamov ide najviac „S3: spárované áno/nie“.
//!
//! - **R429 úložisko na karte** – adresa servera a tokeny zariadenia ([`lyra_s3::Tokeny`]) v priečinku `S3/` na
//!   druhom oddiele FAT32 spúšťacieho disku, inak na prvom (ako R420; X96 = USB kľúč, vnútorná pamäť nikdy).
//!   Oddiel sa pripojí **len na čas čítania alebo zápisu** a len pre root (`uid=0`, `fmask=0177`, `dmask=0077`).
//!   FAT nemá práva ani premenovanie odolné voči výpadku (prepis cieľa sú dve zmeny adresára), preto **dva sloty**
//!   `meno-1` a `meno-2` s poradovým číslom a CRC-32: zápis ide do staršieho slotu, potom `fsync` súboru aj
//!   priečinka; čítanie vezme platný slot s vyšším číslom. Výpadok počas zápisu nechá predošlý obsah celý, nikdy
//!   pol zápisu. Zmazanie = značka „prázdne“ s vyšším číslom v oboch slotoch (staré tokeny sa neobjavia znova).
//!   Šifrovanie nie – kľúč z verejného kódu by bol len zdanie; zmiernenie: odhlásenie zariadenia na serveri.
//!   **Fakt protokolu:** ak krabička zhasne medzi odpoveďou na obnovu tokenov a dokončeným zápisom, ostanú staré
//!   tokeny a server zariadenie odhlási → nové párovanie kódom (zriedkavé, nedá sa obísť).
//! - **R430 profil schopností** ([`profil`]) – server S3 video neprekóduje, preto profil hlási len to, čo
//!   prehrávač filmu (`klic --prehraj`) **dnes naozaj dekóduje** (6. 12. 2026): video podľa dekodéra V4L2
//!   **zisteného za behu** – jedno miesto `prehravac::hardverove_kodeky`, to isté ako výber stopy v prehrávači:
//!   bcm2835-codec → H.264, meson-vdec → H.264 a HEVC (vlastný kodek jadra, len 8 b), najviac 1080p 8 b a rozmery
//!   dekodéra. Bez dekodéra (staré jadro) profil bez videa a Prehrať povie [`BEZ_VIDEA`]. Softvérový HEVC podľa
//!   triedy dosky (vlákno B, limity #20 7374411633), odkedy ho prehrávač má (`prehravac::SOFTVEROVY_HEVC`, H50).
//!   H61: softvérový H.264 podľa triedy dosky tam, kde hardvér H.264 nedáva (06 RPi 5 – `prehravac::SOFTVEROVY_H264`).
//!   4K nikde, HDR a Dolby Vision nie (tone mapping zatiaľ nie je), VP9 nie. Zvuk: naše dekodéry (AAC aj HE-AAC,
//!   AC-3, FLAC, MP3, MP2, Opus); priechod zatiaľ nie. Každý riadok má zdroj: zmerané alebo hypotéza (záznam).
//! - **R431 meranie siete → `max_bitrate`** – dva spôsoby, oba bez ďalšieho servera: **pasívny odhad** počas
//!   prehrávania ([`OdhadToku`] – prijaté bajty priameho prúdu v úsekoch, keď čítačka nebola pribrzdená plnou
//!   frontou; žiadne prenosy navyše) a **aktívne meranie** ([`zmeraj_citanie`] – telo odpovede `Range: bytes=0-`
//!   priamej adresy, najviac 16 MiB alebo 10 s, prvý 1 MiB sa nepočíta – pomalý štart TCP). Na karte (slot `siet`)
//!   ostávajú posledné 3 merania; `max_bitrate` = **70 % z najmenšieho** z nich, zaokrúhlené nadol na 0,1 Mb/s,
//!   najviac strop dosky. Bez merania `null` (bez obmedzenia). Do záznamu len čísla.
//! - **R432 hostiteľ pre S3** – strop toku dosky ([`strop_toku`]: RPi 3 B+ 20 Mb/s, úroveň HEVC 4.1 – hypotéza,
//!   A #27 7378396046), profil tejto krabičky z karty ([`profil_krabicky`]), odoslanie profilu serveru **len pri
//!   zmene** ([`posli_profil`] – odtlačok CRC-32 zariadenia a JSON v slote `profil`; karta sa počas siete
//!   nedrží pripojená, lebo obnova tokenov ju otvára sama) a plagát pre obrazovky C (`stiahni_obrazok` –
//!   `lyra_s3::Klient::adresa_obrazka` + `otvor`, dekódovanie `tv::s3::plagat_z_bajtov`; od 6. 12. zmenšený
//!   náhľad servera vo WebP `?w=`, pri chybe originál; pamäť stiahnutých obrázkov `PamatObrazkov`).
//!   **H42:** v procese TV obrázky sťahuje spoločná služba plagátov ([`crate::plagaty`] – priorita viditeľných,
//!   súbežne, pamäť RAM a karta); relácia posiela celý zoznam obrazovky (`PrikazS3::Obrazky`) len pri zmene.
//!   Vlákno sťahuje po starom (s `PamatObrazkov`) len bez služby (skúšky vlákna).
//! - **R433 vlákno S3** ([`spusti_vlakno`]) – sieť mimo slučky obrazovky: príkazy ([`PrikazS3`]) dnu, správy
//!   ([`SpravaS3`] – priamo udalosti obrazoviek C) von cez funkciu hostiteľa (ten ich vloží do svojho jediného
//!   kanála). Párovanie sa pýta servera podľa jeho `interval` len kým nepríde iný príkaz; inak vlákno spí na
//!   kanáli (chladný systém). Chyby idú von len ako druh (žiadne adresy ani tokeny).
//! - **R434 relácia S3 v procese `klic --tv`** ([`RelaciaS3`]) – Domov → Zdroje → Domáca sieť: stav → párovanie
//!   (C `ObrazovkaParovania`) → profil → domov servera (C `DomovS3`) s plagátmi → detail (C `DetailS3`: sezóny,
//!   diely, pozadie; Prehrať zatiaľ len riadok – prehrávač `--s3` D/A). Čistá logika bez KMS (skúšky);
//!   hostiteľ len prenesie kláves, správu vlákna a minútu a nakreslí, čo relácia povie. Disk karty si proces TV
//!   nájde sám ([`disk_karty`] – ten istý disk s nastavením ORCHIDEA ako proces 1, len čítanie). Zadanie adresy
//!   servera príde s poľom textu C (`Kluc::Znak`) – dovtedy relácia bez adresy ohlási „server nie je zadaný“.
//! - **R435 `https://`** (A #27 7385010692 – server vlastníka používa HTTPS): overenie servera zoznamom autorít
//!   Mozilla (`siet::x509::Overenie`) s **časom zo siete**. Krabička nemá hodiny s batériou – pred SNTP procesu 1
//!   ukazujú rok 1970, preto sa čas berie len vtedy, keď nie je skorší než čas zostavenia KLÍČA ([`cas_pre_overenie`]);
//!   inak vlákno počká na SNTP (najviac 30 s) a bez času sa **nič neoverí ani nepošle**. Čas v overovači sa
//!   obnoví novým klientom po hodine. `http://` ostáva pre domácu sieť bez overenia.
//! - **R436 zadanie adresy servera** – bez adresy na karte relácia otvorí C `ObrazovkaAdresy` (predvyplnené
//!   `https://`). Hotovo → vlákno adresu overí (`over_adresu`), spýta sa servera (`/health`) a **uloží ju až keď
//!   server odpovie** (inak chyba v poli, text ostane na úpravu); iná adresa než doteraz = nový server → staré
//!   tokeny, merania a profil preč. Znaky do poľa ([`VstupZnakov`]): číslice ovládača ako v SMS (R424, ale pre
//!   adresy číslica najprv: `2` = 2 a b c, `1` = 1 . : / - _) a USB klávesnica (KLÍČ posiela len stlačenia –
//!   Shift platí pre najbližší kláves). Text adresy nikde v zázname (`AdresaServera` od C ho v `{:?}` skryje).
//!   **6. 12. 2026:** druh chyby siete presne ([`druh_siete`] – DNS, odmietnuté, čas vypršal, sieť nedostupná, TLS
//!   s dôvodom certifikátu, HTTP kód; 3. 12. bolo všetko „sieť“), meno `.local` cez mDNS (RFC 6762,
//!   `http::preloz_systemom`), presmerovanie `/health` (http → https, iná cesta) a stránka HTML / 404 pri ceste
//!   z prehliadača ([`over_server`]) – uloží sa konečná adresa.
//!   **H52 (7. 12. 2026):** meno servera cez spoločnú pamäť prekladov procesu (`orchidea_siet::odolnost` – po
//!   dočasnom zlyhaní servera DNS posledná známa adresa), druh „DNS dočasne“ / „DNS trvalo“ ([`DNS_DOCASNE`],
//!   [`DNS_TRVALO`]) a požiadavky s opakovaním po dočasnej chybe spojenia (`PrenosSOpakovanim`).
//! - **R437 Prehrať** – z detailu: vlákno S3 vypýta plán (`POST /playback/plan`, od začiatku alebo od uloženej
//!   pozície), z neho úlohu prehrávača (`lyra_prud::UlohaS3`, D) a hostiteľ spustí `klic --prehraj --s3` s úlohou
//!   **ako prvou** na štandardnom vstupe. Riadky prehrávača `S3_PRIEBEH` idú vláknu → `Klient::priebeh`,
//!   `S3_NOVA_ADRESA` → nový plán od tej polohy → `S3_ADRESA` späť na vstup prehrávača ([`AdresaPrudu`] skryje
//!   text v `{:?}`). Po filme koniec relácie HLS na serveri a obnovený detail (nová pozícia „pokračovať“).
//! - **R439 zmena stopy a ďalší diel** (A #27 7406186586, D zapojí OSD v prehrávači): riadok prehrávača
//!   `S3_ZMENA poloha_ms=… zvuk=<index|-> titulky=<id|->` → nový plán od polohy s vybranou zvukovou stopou a titulkami
//!   (výber ostáva aj pre ďalšie `S3_NOVA_ADRESA`) → `S3_ADRESA`; `S3_DALSI` → plán ďalšieho dielu
//!   (`dalsia_polozka`) od začiatku → nová úloha; proces TV starý prehrávač zastaví a spustí nový (nový proces).
//! - **R440 knižnica a hľadanie** (C `KniznicaS3`, b0d5972): na domove servera tlačidlo **Ponuka** otvorí knižnicu
//!   (Filmy · Seriály · Hľadať); strany cez `GET /items` (`PrikazS3::Polozky`), odpoveď späť s tým istým filtrom;
//!   hľadanie sa pošle až **0,6 s po poslednom písmene** (termín relácie, slučka sa zobudí len vtedy). Obrazovky
//!   relácie majú zásobník: Domov → Knižnica → Detail; Späť vráti predošlú, Domov zavrie S3.
//! - **R445 veľkosť titulkov**: voľba z nastavení sa uloží na kartu (slot `titulky`, „v1 <0|1|2>“ = malé, stredné,
//!   veľké); je to voľba televízora, odhlásenie ani nový server ju nemažú.
//! - **R448 titulky bez nového plánu** (D #27 7442005239): zmena len titulkov pri priamom prúde (vložené, PGS
//!   kontajnera `kontajner:<i>`, externé) nový plán nežiada – vložené číta prehrávač, externé pošle hostiteľ;
//!   pri HLS len ak stará alebo nová stopa je vložená (server ju môže napáliť). „Vypnuté“ sa líši od „predvolené“.
//! - **R447 súbor titulkov** (D 684dec2): pri štarte filmu, novej úlohe (HLS) aj novej adrese (zmena stopy) vlákno
//!   stiahne vybrané **externé** titulky plánu z podpísanej adresy (adresa ostáva u hostiteľa, najviac 8 MiB) a pošle
//!   ich prehrávaču (`S3_TITULKY_SUBOR`); vložené titulky číta prehrávač z kontajnera sám.
//! - **R446**: každá úloha prehrávača (aj ďalší diel a nová úloha pri HLS) nesie `velkost_titulkov` z karty
//!   (pole D 58353d7, riadok `S3_VELKOST_TITULKOV`).
//! - **R444 prepojenie služby kódom** (C `ObrazovkaPrepojenia`, de76f9d): v nastaveniach OK na službe otvorí
//!   prepojenie; vlákno vypýta kód (`POST /me/integrations/{skupina}/account`) a pýta sa na stav podľa `interval`
//!   (ako párovanie, prerušené každým príkazom). Kód ani meno účtu do záznamu nejdú, len stav. Po zatvorení sa
//!   nastavenia načítajú znova.
//! - **R443 HLS pri zmene stopy** (otázka D #27 7411517527): bežiaci prehrávač vymení cez `S3_ADRESA` len priamy
//!   prúd. Keď je starý alebo nový plán HLS, vlákno po `S3_ZMENA` / `S3_NOVA_ADRESA` pošle **novú úlohu** od polohy
//!   (`SpravaS3::Film`, `pokracovat_ms` = poloha) – proces TV starý prehrávač zastaví a spustí nový (ako ďalší diel).
//!   Názov pre OSD si film pamätá. Klávesy idú prehrávaču surové (`CEC`/`KLAVES`, tv_obrazovka).
//! - **R442 názov pre OSD** (prosba D #27 7409207781): po `UlohaS3::z_planu` vlákno doplní `popis.nazov`
//!   a `popis.podnazov` z detailu položky (`GET /items/{id}`) – film: názov a rok; diel: seriál a „S1 E3 · Názov
//!   dielu“. Bez detailu (chyba siete) sa film pustí aj tak, len bez názvu.
//! - **R441 nastavenia S3** (C `NastaveniaS3`, c0aaf13): v knižnici tlačidlo **Ponuka** otvorí nastavenia; vlákno
//!   načíta služby (`GET /me/integrations`) a predvoľby stôp (`GET /me/track-preferences` – do záznamu len **mená
//!   kľúčov**, tvar je zatiaľ hypotéza A). Zmena adresy → zadanie adresy (nový server = nové párovanie), Odhlásiť →
//!   `POST /auth/logout`, tokeny preč, adresa ostáva → párovanie. Jazyk zvuku/titulkov sa uloží (`PUT`) len do kľúča,
//!   ktorý server už v predvoľbách má (tolerantne); inak riadok do záznamu s menami kľúčov. Prepojenie služby kódom
//!   a veľkosť titulkov v prehrávači – ďalší krok.
//! - **R438 sonda TLS** ([`tls_sonda`], A #27 7394589296) – keď spojenie `https://` zlyhá: vlastný ClientHello
//!   (RFC 8446 4.1.2) s ponukou TLS 1.3 **aj** 1.2 (sady ECDHE/AES-GCM/ChaCha20, skupiny X25519, P-256, P-384) len na
//!   čítanie odpovede – verzia, sada, skupina (aj HelloRetryRequest) alebo upozornenie servera. Výmena sa nedokončí,
//!   nič sa neoverí ani nepošle ďalej. Do záznamu len čísla a mená algoritmov, bez mena servera a adries IP.
//! - **H95 Filmy** (vlastník 7. 12.: zoradenie, filtre, náhodný výber; C 2dd992b, F b573a73): žánre `GET /genres`
//!   raz za reláciu (`KniznicaS3::potrebne_zanre` → `PrikazS3::Zanre`), náhodný titul podľa filtra knižnice
//!   (`AkciaS3::Nahodny` → `PrikazS3::Nahodny` → detail, nič → hlásenie v knižnici), zoradenie a filtre Filmov
//!   a Seriálov zvlášť na karte (slot `KNIZNICA`, riadky `filmy …` / `serialy …`) – uložia sa po zatvorení panela,
//!   ďalšie otvorenie ich obnoví (`KniznicaS3::s_nastavenim`).
//! - **H121 Náhodný výber v ľavom menu** (vlastník 8. 12. 21:01, `s3-filtre-spec.md`): Náhodný výber z menu podľa
//!   uložených filtrov náhodného výberu (riadok `nahodny …` v slote `KNIZNICA`) – vo Filmoch filmy, v Seriáloch
//!   seriály, inak oba (vlákno pýta každý druh zvlášť); podpoložka Filtre otvorí panel filtrov náhodného výberu
//!   v knižnici (inak vo Filmoch), zmena sa uloží hneď. Krajinu pôvodu server filtrovať nevie – filtruje krabička
//!   (`lyra_s3::FilterPoloziek::krajina`, aj v indexe knižnice); riadok „súhrn – krajina pôvodu v N z M“ raz za beh
//!   a mená všetkých polí detailu ukážu, či ju server posiela.
//! - **H147 náhľady obrázkov zo servera** (popis rozhrania S3, časť 2.10; 9. 12. 2026): povolené šírky `?w=` dáva
//!   server (`GET /setup` → `image_widths`) – vlákno sa spýta **raz za pripojenie** (nový klient; otvorenie S3 po
//!   10 min) pred prvými obrázkami (`VlaknoS3::zisti_nahlady`), zoznam drží v pamäti a pri zmene ho zapíše na kartu
//!   (slot `sirky-obrazkov` v pamäti S3 – bez adresy). Karta, plagát a herec: najmenšia povolená ≥ potrebnej, inak
//!   najväčšia; pozadie (≥ 1280 bodov – detail, banner) ~1280, najviac 1920; prázdny zoznam → originály. `/setup`
//!   nejde (starší server) → šírky z karty, inak sondovanie H93. Riadok `S3: náhľady – šírky N (min–max)` / `žiadne`
//!   / `/setup nedostupné (…) → sondovanie`; v riadku `PLAGATY` pole `nahlad=ano|nie` ([`crate::plagaty`]).
//!   **H171:** dočasná chyba `/setup` (sieť, 408, 429, 5xx) → znova o 30 s pri ďalších obrázkoch (riadok `…; znova o
//!   30 s`); po úspechu služba plagátov zabudne „zmenšené nejdú“ pre povolené šírky vždy, nie len pri zmene zoznamu.
//! - **H168 stopy filmu počas prehrávania a pri štarte** (skúška vlastníka 9. 12. na 02, body 13, 14, 17, 18, 27):
//!   (a) zmena zvuku pri priamom prúde nežiada od servera nový plán – stopu prepne prehrávač v súbore (`S3_ZMENA …
//!   prehravac=1`, [`FilmVlakna::zvuk_prehravaca`]); stopu s iným kodekom, ktorú prehrávač dekóduje (`playable=direct`),
//!   hrá nový prehrávač z toho istého priameho prúdu; len stopa, ktorú treba prekladať, ide novým plánom so zvukom.
//!   Predtým nový plán so zvukom pri priamom prúde = `S3_ADRESA` (zvuk sa nezmenil) alebo prechod na prekladanie HLS
//!   (iný režim obrazovky – čierna, 21:28 epizóda bez obrazu). (b) Úloha prehrávača má vybraný zvuk, ktorý hrá,
//!   a titulky, ktoré prehrávač naozaj dostane ([`uplatni_ucinne_titulky`]) – aj nová úloha po zmene stopy (predtým
//!   výber servera: „vybrané“ v OSD, súbor nikto neposlal). (c) Titulky pri zvuku mimo CZ/SK v poradí CZ → SK → EN →
//!   originál, aj nepredvolené ([`stopy_podla_poradia`]); predvoľby stôp servera ([`PredvolbyStop`]) majú prednosť.
//!   (d) „Verzia: automaticky“ = FHD, HD, nižšia (`orchidea_tv::s3::verzia_automaticky`). (e) Riadky vlákna S3 idú do
//!   denníka hneď aj počas filmu (predtým až po ňom s časom konca filmu). Po kontrole H178: verzie najprv tie, ktoré
//!   krabička prehrá (`orchidea_tv::s3::poradie_verzii` so schopnosťami – 10-bitová FHD za HD 8 b), pri pláne
//!   `unsupported` ďalšia verzia ([`NAJVIAC_DALSICH_VERZII`]); predvoľby stôp servera sú pred poradím Domova, nie
//!   namiesto neho ([`zluc_poradie`]).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lyra_s3::typy::{rozober_json, tokeny_json, tokeny_z_json};
use lyra_s3::{Tokeny, UlozenieTokenov};

use crate::sys;

/// Priečinok S3 na oddiele karty.
pub const PRIECINOK_NA_NOSICI: &str = "S3";
/// Kam KLÍČ oddiel na chvíľu pripojí.
const BOD_PRIPOJENIA: &str = "/run/sklenik/s3";
/// Voľby FAT: len root číta a píše (súbory 0600, priečinky 0700), zápis bez odkladu (`flush`).
const VOLBY_FAT_S3: &str = "flush,utf8,uid=0,gid=0,fmask=0177,dmask=0077";
/// Slot: značka, poradové číslo (u64), dĺžka údajov (u32), údaje, CRC-32 všetkého pred ním (u32); všetko LE.
const ZNACKA_SLOTU: &[u8; 4] = b"OS3\x01";
const HLAVICKA_SLOTU: usize = 4 + 8 + 4;
/// Najväčší obsah slotu – tokeny majú stovky bajtov, adresa servera desiatky.
const NAJVIAC_UDAJOV: usize = 64 * 1024;
/// Mená uložených položiek.
const TOKENY: &str = "tokeny";
const SERVER: &str = "server";
const SIET: &str = "siet";
const PROFIL: &str = "profil";
/// R445: veľkosť titulkov (voľba televízora)
const TITULKY: &str = "titulky";
/// Posledná zadaná adresa, s ktorou sa spojenie nepodarilo (A 3. 12. 2026) – po štarte Domova sa skúsi znova
/// ([`skuska_spojenia`]); vlastník ju nemusí písať znova.
const NEOVERENA: &str = "server-neovereny";
/// Najdlhšia adresa servera.
const NAJDLHSIA_ADRESA: usize = 200;
/// H71: posledný domov servera (slot v pamäti S3 – [`MiestoS3::otvor_pamat`]).
const DOMOV: &str = "domov";
/// H71: najviac bajtov uloženého domova (278 položiek s popisom deja ≈ 150 kB).
const NAJVIAC_DOMOVA: usize = 2 << 20;
/// H71: priečinok pamäte S3 na 2. oddiele karty (vedľa `PAMAT/PLAGATY/` – H60).
pub const PRIECINOK_PAMATE_S3: &str = "ORCHIDEA/PAMAT/S3";

// ---------------------------------------------------------------------------------------------------------------
// R429: dva sloty s poradovým číslom a CRC-32
// ---------------------------------------------------------------------------------------------------------------

/// Kontrolný súčet CRC-32 (ISO 3309 – ten istý ako v PNG; `orchidea-pismo`).
fn crc32(d: &[u8]) -> u32 {
    orchidea_pismo::png::crc32(d)
}

/// Obsah slotu na zápis: hlavička, údaje, CRC-32.
fn zakoduj_slot(poradie: u64, udaje: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(HLAVICKA_SLOTU + udaje.len() + 4);
    v.extend_from_slice(ZNACKA_SLOTU);
    v.extend_from_slice(&poradie.to_le_bytes());
    v.extend_from_slice(&(udaje.len() as u32).to_le_bytes());
    v.extend_from_slice(udaje);
    let c = crc32(&v);
    v.extend_from_slice(&c.to_le_bytes());
    v
}

/// Platný slot → (poradové číslo, údaje); poškodený, neúplný alebo cudzí → `None`. H71: najviac `najviac` bajtov
/// údajov (tokeny a adresa [`NAJVIAC_UDAJOV`], domov servera [`NAJVIAC_DOMOVA`]).
fn rozober_slot(d: &[u8], najviac: usize) -> Option<(u64, Vec<u8>)> {
    if d.len() < HLAVICKA_SLOTU + 4 || &d[..4] != ZNACKA_SLOTU {
        return None;
    }
    let poradie = u64::from_le_bytes(d[4..12].try_into().ok()?);
    let dlzka = u32::from_le_bytes(d[12..16].try_into().ok()?) as usize;
    if dlzka > najviac || d.len() != HLAVICKA_SLOTU + dlzka + 4 {
        return None;
    }
    let (obsah, c) = d.split_at(HLAVICKA_SLOTU + dlzka);
    (crc32(obsah) == u32::from_le_bytes(c.try_into().ok()?))
        .then(|| (poradie, obsah[HLAVICKA_SLOTU..].to_vec()))
}

fn cesta_slotu(priecinok: &Path, meno: &str, i: u8) -> PathBuf {
    priecinok.join(format!("{meno}-{i}"))
}

/// Oba sloty: (číslo slotu, poradie, údaje) platných (H71: najviac `najviac` bajtov údajov).
fn sloty(priecinok: &Path, meno: &str, najviac: usize) -> io::Result<Vec<(u8, u64, Vec<u8>)>> {
    let mut v = Vec::new();
    for i in [1u8, 2] {
        let mut d = Vec::new();
        match File::open(cesta_slotu(priecinok, meno, i)) {
            Ok(f) => {
                f.take((HLAVICKA_SLOTU + najviac + 4 + 1) as u64).read_to_end(&mut d)?;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        }
        if let Some((p, u)) = rozober_slot(&d, najviac) {
            v.push((i, p, u));
        }
    }
    Ok(v)
}

/// Platný obsah s vyšším poradovým číslom; `None` = nič, prázdne (zmazané) alebo oba sloty poškodené.
pub fn citaj_slot(priecinok: &Path, meno: &str) -> io::Result<Option<Vec<u8>>> {
    citaj_slot_najviac(priecinok, meno, NAJVIAC_UDAJOV)
}

/// H71: [`citaj_slot`] s iným najväčším obsahom (domov servera).
pub(crate) fn citaj_slot_najviac(
    priecinok: &Path,
    meno: &str,
    najviac: usize,
) -> io::Result<Option<Vec<u8>>> {
    Ok(sloty(priecinok, meno, najviac)?
        .into_iter()
        .max_by_key(|s| s.1)
        .map(|s| s.2)
        .filter(|u| !u.is_empty()))
}

/// **H163 (nález H159 D1):** ako [`citaj_slot`], ale rozlíši **zmazané** od **poškodeného** (tokeny S3):
/// `Ok(None)` = žiadny súbor slotu alebo najnovší platný slot je prázdny (zámerne zmazané – [`zmaz_slot`]); súbory
/// sú, ale ani jeden slot nie je platný (CRC, neúplný zápis) → chyba [`io::ErrorKind::InvalidData`].
pub(crate) fn citaj_slot_rozlis(priecinok: &Path, meno: &str) -> io::Result<Option<Vec<u8>>> {
    match sloty(priecinok, meno, NAJVIAC_UDAJOV)?.into_iter().max_by_key(|s| s.1) {
        Some((_, _, u)) => Ok((!u.is_empty()).then_some(u)),
        None if ma_subory_slotu(priecinok, meno) => {
            Err(io::Error::new(io::ErrorKind::InvalidData, "oba sloty poškodené"))
        }
        None => Ok(None),
    }
}

/// H163: aspoň jeden súbor slotu `meno` je (aj poškodený alebo prázdny).
fn ma_subory_slotu(priecinok: &Path, meno: &str) -> bool {
    [1u8, 2].into_iter().any(|i| fs::symlink_metadata(cesta_slotu(priecinok, meno, i)).is_ok())
}

/// Zapíše obsah do staršieho (alebo neplatného) slotu s poradovým číslom o 1 vyšším než najvyššie platné, `fsync`
/// súboru aj priečinka. Vráti nové poradové číslo.
pub fn zapis_slot(priecinok: &Path, meno: &str, udaje: &[u8]) -> io::Result<u64> {
    zapis_slot_najviac(priecinok, meno, udaje, NAJVIAC_UDAJOV)
}

/// H71: [`zapis_slot`] s iným najväčším obsahom (domov servera).
pub(crate) fn zapis_slot_najviac(
    priecinok: &Path,
    meno: &str,
    udaje: &[u8],
    najviac: usize,
) -> io::Result<u64> {
    if udaje.len() > najviac {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "priveľa údajov pre slot S3"));
    }
    let platne = sloty(priecinok, meno, najviac)?;
    let najnovsi = platne.iter().max_by_key(|s| s.1);
    let poradie = najnovsi.map_or(1, |s| s.1 + 1);
    // do slotu, ktorý NIE je najnovší platný (pri výpadku ostane najnovší celý)
    let ciel = match najnovsi {
        Some((1, ..)) => 2,
        _ => 1,
    };
    let mut f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(cesta_slotu(priecinok, meno, ciel))?;
    f.write_all(&zakoduj_slot(poradie, udaje))?;
    f.sync_all()?;
    drop(f);
    // nové meno súboru (prvý zápis) musí prežiť výpadok – priečinok tiež; FAT/vfat to vie
    if let Ok(d) = File::open(priecinok) {
        let _ = d.sync_all();
    }
    Ok(poradie)
}

/// Zmaže obsah: značka „prázdne“ do oboch slotov (najprv starší, potom druhý), aby sa starý obsah neobjavil ani po
/// výpadku medzi zápismi. **H163:** aj keď sú oba sloty poškodené (súbory sú) – po zmazaní je obsah „zmazané“
/// ([`citaj_slot_rozlis`] → `Ok(None)`), nie „poškodené“.
pub fn zmaz_slot(priecinok: &Path, meno: &str) -> io::Result<()> {
    zmaz_slot_najviac(priecinok, meno, NAJVIAC_UDAJOV)
}

/// H71: [`zmaz_slot`] s iným najväčším obsahom (domov servera).
pub(crate) fn zmaz_slot_najviac(priecinok: &Path, meno: &str, najviac: usize) -> io::Result<()> {
    if sloty(priecinok, meno, najviac)?.is_empty() && !ma_subory_slotu(priecinok, meno) {
        return Ok(());
    }
    zapis_slot_najviac(priecinok, meno, &[], najviac)?;
    zapis_slot_najviac(priecinok, meno, &[], najviac)?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// R429: miesto na karte – pripojenie len na čas práce
// ---------------------------------------------------------------------------------------------------------------

/// Kde je priečinok S3: na krabičke oddiel karty pripojený len na čas práce, v skúškach obyčajný priečinok.
pub trait MiestoS3 {
    /// Pripraví priečinok S3 (pripojí oddiel, vytvorí `S3/`); pripojenie trvá, kým žije [`Otvorene`].
    fn otvor(&self) -> io::Result<Otvorene>;

    /// **H71:** priečinok vyrovnávacej pamäte S3 (posledný domov servera – dá sa kedykoľvek zmazať): na karte
    /// s 2. oddielom spoločný `ORCHIDEA/PAMAT/S3/` (H60), inak ten istý ako [`MiestoS3::otvor`].
    fn otvor_pamat(&self) -> io::Result<Otvorene> {
        self.otvor()
    }

    /// **H156 (nález H155 D2):** priečinok tokenov S3 – ten istý ako [`MiestoS3::otvor`], ale **nikdy záložná
    /// cesta H76** (karta s 2. oddielom, ktorý sa práve nedá pripojiť → chyba, nie staršia kópia na 1. oddiele).
    fn otvor_tokeny(&self) -> io::Result<Otvorene> {
        self.otvor()
    }

    /// **H153:** súbor zámku obnovy tokenov S3 (`flock` – vylúči vlákna aj procesy KLÍČA, ktoré obnovujú ten istý
    /// obnovovací token); `None` = bez zámku. Mimo karty, aby karta nebola pripojená celý čas obnovy (sieť).
    fn zamok_tokenov(&self) -> Option<PathBuf> {
        None
    }
}

/// **H153:** zámok obnovy tokenov S3 krabičky – tmpfs (`/run` je v RAM: nič na kartu ani do vnútornej pamäte),
/// spoločný všetkým procesom KLÍČA.
const ZAMOK_TOKENOV_KARTY: &str = "/run/sklenik/s3-tokeny.zamok";

/// Otvorený priečinok S3; pri zániku sa oddiel odpojí (jadro pritom zapíše všetko) a pustí sa zámok zápisu karty.
pub struct Otvorene {
    priecinok: PathBuf,
    bod: Option<String>,
    _zamok: Option<std::sync::MutexGuard<'static, ()>>,
}

impl Otvorene {
    pub fn priecinok(&self) -> &Path {
        &self.priecinok
    }
}

impl Drop for Otvorene {
    fn drop(&mut self) {
        if let Some(b) = &self.bod {
            let _ = sys::odpoj(b);
        }
    }
}

impl std::fmt::Debug for Otvorene {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Otvorene(pripojené: {})", self.bod.is_some())
    }
}

/// Obyčajný priečinok (skúšky, počítač).
#[derive(Debug, Clone)]
#[cfg_attr(not(test), allow(dead_code))] // použije ho zapojenie do Domova (S3-6 d)
pub struct Priecinok(pub PathBuf);

impl MiestoS3 for Priecinok {
    fn otvor(&self) -> io::Result<Otvorene> {
        fs::DirBuilder::new().recursive(true).mode(0o700).create(&self.0)?;
        Ok(Otvorene { priecinok: self.0.clone(), bod: None, _zamok: None })
    }

    /// H153: vedľa tokenov (skúšky, počítač).
    fn zamok_tokenov(&self) -> Option<PathBuf> {
        Some(self.0.join("tokeny.zamok"))
    }
}

/// Oddiel karty: zoznam oddielov FAT v poradí (druhý FAT32, … , prvý). Použije sa oddiel, na ktorom už `S3/` je,
/// inak prvý, ktorý sa dá pripojiť.
#[derive(Debug, Clone)]
pub struct OddielKarty {
    pub oddiely: Vec<String>,
}

impl OddielKarty {
    /// Oddiely spúšťacieho disku (`mmcblk0`, `sda` …) v poradí R420.
    #[allow(dead_code)] // použije ho zapojenie do Domova (S3-6 d)
    pub fn spustacieho_disku(disk: &str) -> io::Result<OddielKarty> {
        let prvy = crate::zaznam::najdi_nosice(Some(disk))
            .into_iter()
            .find(|x| x.oddiel.starts_with(disk))
            .ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "prvý oddiel FAT spúšťacieho disku nie je")
        })?;
        Ok(OddielKarty {
            oddiely: crate::hybrid::oddiely_pre_hybrid(disk, &prvy).into_iter().map(|(o, _)| o).collect(),
        })
    }

    fn pripoj(oddiel: &str) -> io::Result<()> {
        let zariadenie = if oddiel.starts_with('/') { oddiel.to_string() } else { format!("/dev/{oddiel}") };
        sys::pripoj_s_volbami(
            &zariadenie,
            BOD_PRIPOJENIA,
            "vfat",
            sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | sys::MS_NOATIME,
            VOLBY_FAT_S3,
        )
    }
}

impl MiestoS3 for OddielKarty {
    /// H76: `ORCHIDEA/NASTAVENIA/S3/` na 2. oddiele (prechod zo `S3/`, bez 2. oddielu `S3/` ako doteraz).
    fn otvor(&self) -> io::Result<Otvorene> {
        crate::nastavenia_oddiel::otvor(self, PRIECINOK_NA_NOSICI)
    }

    /// H156: tokeny bez záložnej cesty ([`crate::nastavenia_oddiel::otvor_bez_zaloznej`]).
    fn otvor_tokeny(&self) -> io::Result<Otvorene> {
        crate::nastavenia_oddiel::otvor_bez_zaloznej(self, PRIECINOK_NA_NOSICI)
    }

    /// H71: na dátovom oddiele `ORCHIDEA/PAMAT/S3/`, bez neho `S3/` na prvom.
    fn otvor_pamat(&self) -> io::Result<Otvorene> {
        if self.ma_datovy() { self.otvor_na_datovom(PRIECINOK_PAMATE_S3) } else { self.otvor() }
    }

    /// H153: [`ZAMOK_TOKENOV_KARTY`] (tmpfs).
    fn zamok_tokenov(&self) -> Option<PathBuf> {
        Some(PathBuf::from(ZAMOK_TOKENOV_KARTY))
    }
}

impl OddielKarty {
    /// Priečinok `meno` na oddiele karty: oddiel, na ktorom už je, inak prvý pripojiteľný (R420). `S3/` pre S3;
    /// A14 (4. 12. 2026): `DOMOV/` pre miesto počasia Domova – ten istý spôsob uloženia (`pocasie_domova.rs`).
    pub fn otvor_priecinok(&self, meno: &str) -> io::Result<Otvorene> {
        // kontrola karty môže práve mazať značku nečistého odpojenia (≈ 1 s) – rovnaký zámok ako hybrid (R420)
        let zamok = crate::kontrola_karty::ZAPIS.lock().unwrap_or_else(|e| e.into_inner());
        fs::DirBuilder::new().recursive(true).mode(0o700).create(BOD_PRIPOJENIA)?;
        let mut prvy_pripojitelny = None;
        let mut chyba = io::Error::new(io::ErrorKind::NotFound, "žiadny oddiel FAT na karte");
        for o in &self.oddiely {
            match Self::pripoj(o) {
                Ok(()) => {
                    let ma = Path::new(BOD_PRIPOJENIA).join(meno).is_dir();
                    let _ = sys::odpoj(BOD_PRIPOJENIA);
                    if ma {
                        prvy_pripojitelny = Some(o.clone());
                        break;
                    }
                    prvy_pripojitelny.get_or_insert_with(|| o.clone());
                }
                Err(e) => chyba = e,
            }
        }
        let Some(o) = prvy_pripojitelny else { return Err(chyba) };
        Self::pripoj(&o)?;
        let p = Path::new(BOD_PRIPOJENIA).join(meno);
        if let Err(e) = fs::DirBuilder::new().mode(0o700).create(&p)
            && e.kind() != io::ErrorKind::AlreadyExists
        {
            let _ = sys::odpoj(BOD_PRIPOJENIA);
            return Err(e);
        }
        Ok(Otvorene { priecinok: p, bod: Some(BOD_PRIPOJENIA.into()), _zamok: Some(zamok) })
    }

    /// H60: karta má dátový oddiel (2. – 4. oddiel FAT32 pred prvým v zozname).
    pub fn ma_datovy(&self) -> bool {
        self.oddiely.len() > 1
    }

    /// **H60:** priečinok `cesta` (napr. `ORCHIDEA/PAMAT/PLAGATY`) **vždy na dátovom oddiele** (2. oddiel FAT32;
    /// ten, na ktorom už je `ORCHIDEA/`, inak prvý pripojiteľný) – nikdy na malom 1. oddiele. Spoločný priečinok
    /// dostane pri prvom použití opis štruktúry (`CITAJ.TXT`) a verziu (`VERZIA.TXT`); H63: zmenený opis sa raz za
    /// beh prepíše. Bez dátového oddielu chyba.
    pub fn otvor_na_datovom(&self, cesta: &str) -> io::Result<Otvorene> {
        let zamok = crate::kontrola_karty::ZAPIS.lock().unwrap_or_else(|e| e.into_inner());
        let datove = &self.oddiely[..self.oddiely.len().saturating_sub(1)];
        fs::DirBuilder::new().recursive(true).mode(0o700).create(BOD_PRIPOJENIA)?;
        let (mut vybrany, mut pripojeny) = (None, false);
        let mut chyba = io::Error::new(io::ErrorKind::NotFound, "karta nemá 2. oddiel FAT32");
        for o in datove {
            match Self::pripoj(o) {
                // oddiel so spoločným priečinkom ostane pripojený (nie znova – jedno pripojenie na dávku)
                Ok(()) if Path::new(BOD_PRIPOJENIA).join(KOREN_ORCHIDEA).is_dir() => {
                    (vybrany, pripojeny) = (Some(o), true);
                    break;
                }
                Ok(()) => {
                    let _ = sys::odpoj(BOD_PRIPOJENIA);
                    vybrany.get_or_insert(o);
                }
                Err(e) => chyba = e,
            }
        }
        let Some(o) = vybrany else { return Err(chyba) };
        if !pripojeny {
            Self::pripoj(o)?;
        }
        let otvorene = Otvorene {
            priecinok: Path::new(BOD_PRIPOJENIA).join(cesta),
            bod: Some(BOD_PRIPOJENIA.into()),
            _zamok: Some(zamok),
        };
        priprav_koren(
            Path::new(BOD_PRIPOJENIA),
            !OPIS_OVERENY.swap(true, std::sync::atomic::Ordering::Relaxed),
        )?;
        fs::DirBuilder::new().recursive(true).mode(0o700).create(otvorene.priecinok())?;
        Ok(otvorene)
    }

    /// **H89:** priečinok `cesta` na dátovom oddiele **len na čítanie** (šetrič – rodinný album): ten istý výber
    /// oddielu ako [`Self::otvor_na_datovom`], ale nič sa nevytvorí ani nezapíše (ani opis `CITAJ.TXT`); priečinok,
    /// ktorý nie je, ostane neexistujúci (čítajúci ho uvidí prázdny). Oddiel je pripojený, kým žije [`Otvorene`].
    /// Pripája sa s tými istými voľbami ako všetci (nie `MS_RDONLY`): iný proces KLÍČA (kontrola karty, hybrid) môže
    /// ten istý oddiel súčasne pripájať na zápis a jadro by mu pri inom stave „len na čítanie“ vrátilo `EBUSY`.
    pub fn otvor_na_datovom_citanie(&self, cesta: &str) -> io::Result<Otvorene> {
        let zamok = crate::kontrola_karty::ZAPIS.lock().unwrap_or_else(|e| e.into_inner());
        let datove = &self.oddiely[..self.oddiely.len().saturating_sub(1)];
        fs::DirBuilder::new().recursive(true).mode(0o700).create(BOD_PRIPOJENIA)?;
        let mut chyba = io::Error::new(io::ErrorKind::NotFound, "karta nemá 2. oddiel FAT32");
        let mut prvy = None;
        for o in datove {
            match Self::pripoj(o) {
                Ok(()) if Path::new(BOD_PRIPOJENIA).join(KOREN_ORCHIDEA).is_dir() => {
                    return Ok(Otvorene {
                        priecinok: Path::new(BOD_PRIPOJENIA).join(cesta),
                        bod: Some(BOD_PRIPOJENIA.into()),
                        _zamok: Some(zamok),
                    });
                }
                Ok(()) => {
                    let _ = sys::odpoj(BOD_PRIPOJENIA);
                    prvy.get_or_insert(o);
                }
                Err(e) => chyba = e,
            }
        }
        // žiadny oddiel nemá `ORCHIDEA/` – prvý pripojiteľný (priečinok albumu na ňom nebude)
        let Some(o) = prvy else { return Err(chyba) };
        Self::pripoj(o)?;
        Ok(Otvorene {
            priecinok: Path::new(BOD_PRIPOJENIA).join(cesta),
            bod: Some(BOD_PRIPOJENIA.into()),
            _zamok: Some(zamok),
        })
    }

    /// **H60:** zmaže na 1. oddiele v priečinku `meno` súbory, ktoré prejdú `je_nas` (len naše – nič iné), a prázdny
    /// priečinok. Vráti počet zmazaných súborov; bez priečinka 0. Karta bez dátového oddielu – nič (1. oddiel je
    /// jediné miesto).
    pub fn zmaz_na_prvom(&self, meno: &str, je_nas: fn(&str) -> bool) -> io::Result<usize> {
        if !self.ma_datovy() {
            return Ok(0);
        }
        let Some(prvy) = self.oddiely.last() else { return Ok(0) };
        let _zamok = crate::kontrola_karty::ZAPIS.lock().unwrap_or_else(|e| e.into_inner());
        fs::DirBuilder::new().recursive(true).mode(0o700).create(BOD_PRIPOJENIA)?;
        Self::pripoj(prvy)?;
        let p = Path::new(BOD_PRIPOJENIA).join(meno);
        let mut n = 0;
        if let Ok(rd) = fs::read_dir(&p) {
            for e in rd.flatten() {
                let m = e.file_name().to_string_lossy().into_owned();
                if je_nas(&m) && e.file_type().is_ok_and(|t| t.is_file()) && fs::remove_file(e.path()).is_ok()
                {
                    n += 1;
                }
            }
            let _ = fs::remove_dir(&p);
        }
        let _ = sys::odpoj(BOD_PRIPOJENIA);
        Ok(n)
    }

    /// **H76:** každý oddiel karty v poradí zoznamu (ako výber v [`Self::otvor_priecinok`]) na chvíľu pripojí
    /// a zavolá `f(číslo oddielu, koreň)`; nepripojiteľný oddiel preskočí. Prechod nastavení aplikácií na 2. oddiel
    /// (`nastavenia_oddiel`).
    pub fn pre_kazdy_oddiel(&self, f: &mut dyn FnMut(usize, &Path)) -> io::Result<()> {
        let _zamok = crate::kontrola_karty::ZAPIS.lock().unwrap_or_else(|e| e.into_inner());
        fs::DirBuilder::new().recursive(true).mode(0o700).create(BOD_PRIPOJENIA)?;
        for (i, o) in self.oddiely.iter().enumerate() {
            if Self::pripoj(o).is_ok() {
                f(i, Path::new(BOD_PRIPOJENIA));
                let _ = sys::odpoj(BOD_PRIPOJENIA);
            }
        }
        Ok(())
    }
}

/// H60: spoločný priečinok krabičky na 2. oddiele karty.
pub const KOREN_ORCHIDEA: &str = "ORCHIDEA";
/// H60: verzia štruktúry spoločného priečinka (`ORCHIDEA/VERZIA.TXT`).
pub const VERZIA_ORCHIDEA: &str = "1";
/// H60: opis štruktúry spoločného priečinka (`ORCHIDEA/CITAJ.TXT`, CR LF – Poznámkový blok vo Windows).
pub const CITAJ_ORCHIDEA: &str = "ORCHIDEA – spoločný priečinok krabičky (2. oddiel karty)\r
Verzia štruktúry: VERZIA.TXT\r
\r
PAMAT\\           vyrovnávacia pamäť – dá sa kedykoľvek zmazať, krabička si ju stiahne znova\r
  S3\\            posledný domov servera médií (domov-1, domov-2: položky, názvy a cesty plagátov bez\r
                 podpisov a tokenov) – Server médií sa otvorí hneď aj po reštarte\r
  PLAGATY\\       plagáty a logá zmenšené na veľkosť karty (JPEG, PNG) v podpriečinkoch 0 až f;\r
                 STAV.TXT – šírky kariet, zmenšenia serverov, ktoré nejdú, a počty použití z karty\r
                 podľa veku (bez adries); ZMAZANE.TXT – mená súborov zmazaných pre vek za 30 dní\r
                 plagáty a logá spolu najviac 5 % veľkosti oddielu (aspoň 256 MiB, najviac 8 GiB;\r
                 logá z toho najviac 1/16), na oddiele ostane vždy aspoň 10 % jeho veľkosti voľných\r
                 (aspoň 1 GiB, najviac 8 GiB); mažú sa najmenej nedávno použité a všetko nepoužité\r
                 120 dní\r
REGISTER\\        register titulov – TITULY.TXT: jeden riadok na film alebo seriál (TMDB, IMDb, id v S3,\r
                 id v službe sledovania, rok, názov); zdieľajú ho S3, Moje zoznamy, IPTV a doplnky\r
NASTAVENIA\\      nastavenia aplikácií – S3, DOMOV (jazyky, počasie, hlasitosť), IPTV, DOPLNKY,\r
                 SLEDOVANIE; súbory -1 a -2 sú dva zápisy s kontrolným súčtom (platí novší),\r
                 APLIKACIA.TXT a IKONA.PNG v S3 a SLEDOVANIE môže dať vlastník; súbory starých\r
                 priečinkov v koreni oddielov (S3\\, DOMOV\\ …) majú po presune príponu .presunute\r
\r
Súbory píše a maže len krabička. Mená počítačov sa sem nezapisujú; adresy serverov, tokeny a heslá\r
sú len v NASTAVENIA (súbory len pre krabičku, nikdy v denníku).\r
";

/// H63: opis `ORCHIDEA/CITAJ.TXT` už bol v tomto behu overený (raz za beh – nie pri každom pripojení).
static OPIS_OVERENY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// H60: v spoločnom priečinku (pripojený oddiel `koren`) vytvorí `ORCHIDEA/` s opisom a verziou, ak ešte nie sú.
/// H63: s `over_opis` (raz za beh) prepíše `CITAJ.TXT`, ak sa líši od opisu tejto verzie KLÍČA (opis sa mení aj bez
/// zmeny štruktúry – limity pamäte plagátov H63); chyba prepisu nevadí.
fn priprav_koren(koren: &Path, over_opis: bool) -> io::Result<()> {
    let k = koren.join(KOREN_ORCHIDEA);
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&k)?;
    if !k.join("VERZIA.TXT").is_file() {
        fs::write(k.join("CITAJ.TXT"), CITAJ_ORCHIDEA)?;
        fs::write(k.join("VERZIA.TXT"), format!("{VERZIA_ORCHIDEA}\r\n"))?;
    } else if over_opis && fs::read(k.join("CITAJ.TXT")).map_or(true, |b| b != CITAJ_ORCHIDEA.as_bytes()) {
        let _ = fs::write(k.join("CITAJ.TXT"), CITAJ_ORCHIDEA);
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// R429: tokeny a adresa servera
// ---------------------------------------------------------------------------------------------------------------

/// Tokeny zariadenia na karte – [`UlozenieTokenov`] pre klient [`lyra_s3::Klient`].
#[derive(Debug, Clone)]
pub struct TokenyNaKarte<M: MiestoS3> {
    miesto: M,
}

impl<M: MiestoS3> TokenyNaKarte<M> {
    pub fn nove(miesto: M) -> Self {
        TokenyNaKarte { miesto }
    }
}

/// H156: tokeny len cez [`MiestoS3::otvor_tokeny`] (nikdy záložná cesta H76).
impl<M: MiestoS3> UlozenieTokenov for TokenyNaKarte<M> {
    /// **H163 (nález H159 D1):** `Ok(None)` len pre **zámerne zmazané** (prázdny platný slot – [`zabudni`], odhlásenie)
    /// alebo nikdy neuložené; oba sloty poškodené → `Err(InvalidData)` (klient pod zámkom obnoví tokenom v pamäti
    /// a kartu zahojí – H156 D3; zmazané tokeny naopak nevzkriesi).
    fn nacitaj(&mut self) -> io::Result<Option<Tokeny>> {
        let o = self.miesto.otvor_tokeny()?;
        let Some(b) = citaj_slot_rozlis(o.priecinok(), TOKENY)? else { return Ok(None) };
        let j = rozober_json(&b).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
        tokeny_z_json(&j)
            .map(Some)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "slot tokenov S3 bez tokenov"))
    }

    fn uloz(&mut self, t: &Tokeny) -> io::Result<()> {
        let o = self.miesto.otvor_tokeny()?;
        zapis_slot(o.priecinok(), TOKENY, tokeny_json(t).zapis().as_bytes()).map(|_| ())
    }

    fn zmaz(&mut self) -> io::Result<()> {
        let o = self.miesto.otvor_tokeny()?;
        zmaz_slot(o.priecinok(), TOKENY)
    }

    /// **H153 (nález H151):** výhradný zámok obnovy ([`MiestoS3::zamok_tokenov`]) – klient pod ním znova prečíta
    /// tokeny z karty a dvojicu obnovenú iným klientom (vlákno, proces) prevezme bez požiadavky na server.
    fn zamkni(&mut self) -> io::Result<lyra_s3::ZamokTokenov> {
        zamkni_tokeny(&self.miesto)
    }
}

/// **H153:** zámok tokenov S3 miesta `m` ([`MiestoS3::zamok_tokenov`]; `None` = bez zámku) – obnova tokenov
/// ([`TokenyNaKarte`]), **H163:** aj ich zmazanie v nastaveniach ([`zabudni`]). H156 (nález H155 d1): zámok drží iný
/// – riadok denníka (nie „karta“), potom čakať najviac [`lyra_s3::tokeny::CAKANIE_NA_ZAMOK`]. **H163 (nález H159
/// d4):** riadok s „TV “ ako ostatné riadky procesu Domova a bez „iný proces“ – zámok drží aj vlákno toho istého
/// procesu (obnova vo vlákne S3, koniec procesu).
fn zamkni_tokeny(m: &impl MiestoS3) -> io::Result<lyra_s3::ZamokTokenov> {
    let Some(p) = m.zamok_tokenov() else { return Ok(lyra_s3::ZamokTokenov::ziadny()) };
    if let Some(d) = p.parent() {
        fs::DirBuilder::new().recursive(true).mode(0o700).create(d)?;
    }
    match lyra_s3::tokeny::zamkni_subor(&p, Duration::ZERO) {
        Err(e) if e.kind() == io::ErrorKind::TimedOut => {
            let lehota = lyra_s3::tokeny::CAKANIE_NA_ZAMOK;
            println!(
                "TV S3: čakám na zámok tokenov (obnova alebo koniec procesu) – najviac {} s",
                lehota.as_secs()
            );
            lyra_s3::tokeny::zamkni_subor(&p, lehota)
        }
        r => r,
    }
}

/// **H156 (nález H155 D4) – koniec procesu Domova uprostred obnovy tokenu** (hybrid, meranie pri nečinnosti, nová
/// verzia): zámok obnovy tokenov ([`ZAMOK_TOKENOV_KARTY`]) najviac `najdlhsie` – obnova, ktorá práve beží, dobehne
/// a novú dvojicu uloží (inak by na karte ostala značka „obnova odoslaná“ → po štarte nové párovanie). Volajúci
/// zámok drží **do konca procesu**: novú obnovu vlákno S3 nezačne (čaká na zámku a skončí s procesom bez značky).
/// Riadok denníka len keď sa čakalo, nedočkalo alebo zámok nejde (bez ciest a tokenov).
pub fn zamok_tokenov_pri_konci(najdlhsie: Duration) -> (Option<lyra_s3::ZamokTokenov>, Option<String>) {
    zamok_tokenov_pri_konci_na(Path::new(ZAMOK_TOKENOV_KARTY), najdlhsie)
}

/// [`zamok_tokenov_pri_konci`] so súborom zámku `cesta` (skúšky).
pub(crate) fn zamok_tokenov_pri_konci_na(
    cesta: &Path,
    najdlhsie: Duration,
) -> (Option<lyra_s3::ZamokTokenov>, Option<String>) {
    let od = Instant::now();
    if let Some(d) = cesta.parent() {
        let _ = fs::DirBuilder::new().recursive(true).mode(0o700).create(d);
    }
    match lyra_s3::tokeny::zamkni_subor(cesta, najdlhsie) {
        Ok(z) => {
            let ms = od.elapsed().as_millis();
            let riadok = (ms >= 50)
                .then(|| format!("S3: koniec procesu – obnova tokenu dobehla a uložila sa ({ms} ms)"));
            (Some(z), riadok)
        }
        Err(e) if e.kind() == io::ErrorKind::TimedOut => (
            None,
            Some(format!(
                "S3: koniec procesu – obnova tokenu po {} s ešte beží, proces končí (na karte môže ostať značka – \
                 po štarte nové párovanie)",
                najdlhsie.as_secs()
            )),
        ),
        Err(e) => (None, Some(format!("S3: koniec procesu – zámok tokenov nejde ({})", druh_io(&e)))),
    }
}

/// Adresa servera, ako ju vlastník napíše (ovládačom R424 alebo USB klávesnicou): bez schémy → `http://`; len
/// tlačiteľné ASCII bez medzier, najviac 200 znakov, s menom hostiteľa.
pub fn over_adresu(a: &str) -> Result<String, &'static str> {
    let a = a.trim();
    if a.is_empty() {
        return Err("adresa servera je prázdna");
    }
    if !a.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("adresa servera smie mať len písmená, číslice a znaky bez medzier");
    }
    let s = if a.starts_with("http://") || a.starts_with("https://") {
        a.to_string()
    } else {
        format!("http://{a}")
    };
    if s.len() > NAJDLHSIA_ADRESA {
        return Err("adresa servera je pridlhá");
    }
    let hostitel = s.split_once("://").map_or("", |(_, z)| z.split(['/', '?', '#']).next().unwrap_or(""));
    if hostitel.is_empty() || hostitel.starts_with(':') {
        return Err("adresa servera nemá meno ani adresu počítača");
    }
    Ok(s)
}

/// Uložená adresa servera; `None` = ešte nezadaná.
pub fn adresa_servera(m: &impl MiestoS3) -> io::Result<Option<String>> {
    let o = m.otvor()?;
    Ok(citaj_slot(o.priecinok(), SERVER)?.and_then(|b| String::from_utf8(b).ok()))
}

/// Uloží adresu servera (po [`over_adresu`]). H83: aj ohlási zmenu bežiacemu vláknu S3 ([`generacia_adresy`]).
pub fn uloz_adresu_servera(m: &impl MiestoS3, adresa: &str) -> io::Result<()> {
    let a = over_adresu(adresa).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let o = m.otvor()?;
    zapis_slot(o.priecinok(), SERVER, a.as_bytes())?;
    oznam_zmenu_adresy(o.priecinok());
    Ok(())
}

/// **H83:** generácie adresy servera podľa priečinka S3 (karta: stály bod pripojenia, skúšky: vlastný priečinok).
/// Uloženie adresy (TV, telefón alebo PC – H79, súbor na karte, skúška spojenia) alebo zabudnutie ju zvýši; vlákno S3
/// tak vie, že jeho klient a pamäť domova môžu patriť inému serveru – bez čítania karty pri každom príkaze.
static ZMENY_ADRESY: std::sync::Mutex<Vec<(PathBuf, u64)>> = std::sync::Mutex::new(Vec::new());

fn oznam_zmenu_adresy(priecinok: &Path) {
    let mut z = ZMENY_ADRESY.lock().unwrap_or_else(|e| e.into_inner());
    match z.iter_mut().find(|(p, _)| p == priecinok) {
        Some((_, g)) => *g += 1,
        None => z.push((priecinok.to_path_buf(), 1)),
    }
}

/// **H83:** generácia adresy servera v priečinku S3 (0 = v tomto behu procesu sa nemenila).
pub fn generacia_adresy(priecinok: &Path) -> u64 {
    let z = ZMENY_ADRESY.lock().unwrap_or_else(|e| e.into_inner());
    z.iter().find(|(p, _)| p == priecinok).map_or(0, |(_, g)| *g)
}

/// H83: uložená adresa servera a priečinok S3 (jedno otvorenie karty).
fn adresa_a_priecinok(m: &impl MiestoS3) -> io::Result<(Option<String>, PathBuf)> {
    let o = m.otvor()?;
    let a = citaj_slot(o.priecinok(), SERVER)?.and_then(|b| String::from_utf8(b).ok());
    Ok((a, o.priecinok().to_path_buf()))
}

/// Zabudne adresu servera aj tokeny (vlastník zmenil server alebo chce krabičku odpojiť od S3). **H163 (nález H159
/// D1):** pod zámkom tokenov ([`zamkni_tokeny`]) – obnova, ktorá práve beží (vlákno S3), dobehne a uloží **pred**
/// zmazaním; každá ďalšia obnova pod zámkom už prečíta „zmazané“ a nič nepošle ani neuloží. Zámok nejde (drží ho
/// iný dlhšie ako lehotu) → chyba, nič sa nezmaže (vlastník uloží znova).
pub fn zabudni(m: &impl MiestoS3) -> io::Result<()> {
    {
        let _zamok = zamkni_tokeny(m)?;
        let o = m.otvor()?;
        zmaz_slot(o.priecinok(), TOKENY)?;
        zmaz_slot(o.priecinok(), SIET)?;
        zmaz_slot(o.priecinok(), PROFIL)?;
        zmaz_slot(o.priecinok(), NEOVERENA)?;
        zmaz_slot(o.priecinok(), SERVER)?;
        oznam_zmenu_adresy(o.priecinok());
    }
    // H71: aj posledný domov servera (iný server alebo používateľ) – až po odpojení `S3/` (jeden bod pripojenia);
    // H99: aj strany knižnice
    zmaz_domov(m)?;
    crate::s3_pamat::zmaz_z_karty(m)
}

/// Text chyby bez adresy servera: meno hostiteľa aj adresy IP nahradené – do záznamu (denník zberača sa
/// zhŕňa aj do verejných prehľadov).
pub fn bez_adresy(text: &str, adresa: &str) -> String {
    let bez_schemy = adresa.split_once("://").map_or(adresa, |(_, z)| z);
    let autorita = bez_schemy.split(['/', '?', '#']).next().unwrap_or("");
    let hostitel = match autorita.rsplit_once(':') {
        Some((h, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => h,
        _ => autorita,
    };
    let hostitel = hostitel.trim_start_matches('[').trim_end_matches(']');
    let mut t = text.replace(adresa.trim_end_matches('/'), "‹server›");
    for h in [autorita, hostitel] {
        if h.len() >= 3 {
            t = t.replace(h, "‹server›");
        }
    }
    skry_ip(&t).chars().take(240).collect()
}

/// Adresy IP (v4 aj v6, aj s portom) v texte → „‹IP›“.
fn skry_ip(t: &str) -> String {
    fn vypis(slovo: &mut String, von: &mut String) {
        let s = slovo.trim_matches(|c| c == '.' || c == ':');
        let v4 = s.split(':').next().is_some_and(|a| a.parse::<std::net::Ipv4Addr>().is_ok());
        let v6 = s.matches(':').count() >= 2 && s.parse::<std::net::Ipv6Addr>().is_ok();
        von.push_str(if v4 || v6 { "‹IP›" } else { slovo });
        slovo.clear();
    }
    let (mut von, mut slovo) = (String::new(), String::new());
    for c in t.chars() {
        if c.is_ascii_hexdigit() || c == '.' || c == ':' {
            slovo.push(c);
        } else {
            vypis(&mut slovo, &mut von);
            von.push(c);
        }
    }
    vypis(&mut slovo, &mut von);
    von
}

/// Nový klient pre adresu: klient a `https` (overovač s časom), alebo druh chyby.
type NovyKlient<'a> = dyn FnMut(&str) -> Result<(lyra_s3::Klient, bool), &'static str> + 'a;

/// Najviac presmerovaní pri overení adresy servera.
const NAJVIAC_PRESMEROVANI: usize = 3;

/// Druh chyby pre stavový kód `/health` (nie 2xx ani presmerovanie).
fn druh_http(kod: u16) -> &'static str {
    match kod {
        401 | 403 => "HTTP 401/403 – sprostredkovateľ žiada prihlásenie alebo prístup odmietol",
        404 => "HTTP 404 – na tejto adrese (ceste) nie je server S3",
        300..=399 => "HTTP presmerovanie inam než na server S3",
        500..=599 => "HTTP 5xx – server alebo sprostredkovateľ má chybu",
        _ => "HTTP – nečakaný stav",
    }
}

/// R436 (6. 12. 2026): overí adresu servera otázkou `/health` – **presmerovanie** 301/302/303/307/308 na `…/health`
/// (http → https, iná cesta za sprostredkovateľom) sleduje najviac 3× (z `https://` na `http://` nie), pri 404
/// s cestou v adrese skúsi ešte koreň servera (adresa skopírovaná z prehliadača, napr. s `/web/`). Vráti klienta,
/// `https` a **konečnú adresu** (tá sa uloží). Riadky do záznamu sú bez adresy ([`bez_adresy`]); chyba = druh.
fn over_server(
    adresa: &str,
    novy: &mut NovyKlient<'_>,
    zaznam: &mut Vec<String>,
) -> Result<(lyra_s3::Klient, bool, String), (&'static str, Option<lyra_s3::Chyba>)> {
    let mut a = adresa.to_string();
    let mut koren_skuseny = false;
    for _ in 0..=NAJVIAC_PRESMEROVANI {
        let (mut k, https) = novy(&a).map_err(|d| (d, None))?;
        let od = Instant::now();
        let s_cestou = |a: &str| orchidea_siet::http::Url::rozober(a).is_ok_and(|u| u.cesta.len() > 1);
        match k.zdravie() {
            // stránka HTML namiesto rozhrania – adresa z prehliadača (napr. s `/web/`) → skúsiť koreň servera
            Ok((200..=299, _, true)) if !koren_skuseny && s_cestou(&a) => {
                koren_skuseny = true;
                let u = orchidea_siet::http::Url::rozober(&a).map_err(|_| ("neplatná adresa", None))?;
                zaznam.push(
                    "S3: adresa – /health s cestou v adrese je stránka HTML – skúšam koreň servera".into(),
                );
                a = orchidea_siet::http::Url { cesta: String::new(), ..u }.to_string();
            }
            Ok((200..=299, _, html)) => {
                if html {
                    zaznam.push(
                        "S3: adresa – /health odpovedal stránkou HTML (hypotéza: iná aplikácia)".into(),
                    );
                }
                return Ok((k, https, a));
            }
            Ok((kod @ (301 | 302 | 303 | 307 | 308), Some(kam), _)) => {
                let Some(n) = lyra_s3::klient::zaklad_po_presmerovani(&a, &kam) else {
                    zaznam.push(format!("S3: adresa – server presmeroval (HTTP {kod}) inam než na /health"));
                    return Err((
                        if a.starts_with("https://") && kam.trim_start().starts_with("http://") {
                            "TLS – presmerovanie z https:// na http:// odmietnuté"
                        } else {
                            druh_http(kod)
                        },
                        None,
                    ));
                };
                zaznam.push(format!(
                    "S3: adresa – server presmeroval (HTTP {kod}{}) – skúšam novú adresu",
                    match (a.starts_with("https://"), n.starts_with("https://")) {
                        (false, true) => ", http → https",
                        _ => ", iná cesta alebo port",
                    }
                ));
                a = n;
            }
            Ok((404, _, _)) if !koren_skuseny && s_cestou(&a) => {
                koren_skuseny = true;
                let u = orchidea_siet::http::Url::rozober(&a).map_err(|_| ("neplatná adresa", None))?;
                zaznam.push("S3: adresa – /health s cestou v adrese 404 – skúšam koreň servera".into());
                a = orchidea_siet::http::Url { cesta: String::new(), ..u }.to_string();
            }
            Ok((kod, _, _)) => {
                zaznam.push(format!(
                    "S3: adresa – /health odpovedal HTTP {kod} po {} ms",
                    od.elapsed().as_millis()
                ));
                return Err((druh_http(kod), None));
            }
            Err(e) => {
                zaznam.push(format!(
                    "S3: adresa – chyba ({}) po {} ms: {}",
                    druh_chyby(&e),
                    od.elapsed().as_millis(),
                    bez_adresy(&bez_adresy(&e.to_string(), &a), adresa)
                ));
                // R438: čo server ponúka (TLS 1.2, iná skupina, upozornenie)
                if https && matches!(e, lyra_s3::Chyba::Siet { .. }) {
                    zaznam.push(tls_sonda(&a));
                }
                return Err((druh_chyby(&e), Some(e)));
            }
        }
    }
    zaznam.push("S3: adresa – priveľa presmerovaní".into());
    Err(("priveľa presmerovaní", None))
}

/// Skúška spojenia po štarte Domova (A 3. 12. 2026): uložená adresa (overená, inak posledná neoverená) → `/health`.
/// Vráti riadok do záznamu (bez adresy); `None` – adresa nie je uložená. Neoverená adresa, s ktorou sa spojenie
/// podarí, sa uloží ako adresa servera (párovanie potom netreba písať znova).
pub fn skuska_spojenia<M: MiestoS3 + Clone + Send + 'static>(
    m: &M,
    vytvor: &VytvorKlienta,
) -> Option<String> {
    let o = m.otvor().ok()?;
    let overena = citaj_slot(o.priecinok(), SERVER).ok().flatten().and_then(|b| String::from_utf8(b).ok());
    let (adresa, druh) = match overena {
        Some(a) => (a, "uložená"),
        None => (
            citaj_slot(o.priecinok(), NEOVERENA).ok().flatten().and_then(|b| String::from_utf8(b).ok())?,
            "neoverená",
        ),
    };
    drop(o);
    let mut novy = |a: &str| -> Result<(lyra_s3::Klient, bool), &'static str> {
        let overenie: Option<Overovac> = if a.starts_with("https://") {
            let teraz = cakaj_na_cas().ok_or("čas zo siete ešte nie je")?;
            let (ov, _) = orchidea_siet::x509::Overenie::mozilla(teraz);
            Some(Box::new(ov))
        } else {
            None
        };
        let https = overenie.is_some();
        vytvor(a, overenie, Box::new(TokenyNaKarte::nove(m.clone())))
            .map(|k| (k, https))
            .map_err(|e| druh_chyby(&e))
    };
    let od = Instant::now();
    let mut zaznam = Vec::new();
    let vysledok = over_server(&adresa, &mut novy, &mut zaznam);
    let mut r = match &vysledok {
        Ok((_, _, konecna)) => {
            let mut r = format!(
                "S3: skúška spojenia ({druh} adresa) – server odpovedá ✓ ({} ms)",
                od.elapsed().as_millis()
            );
            // neoverená adresa, alebo server presmeroval na inú (http → https) – uložiť konečnú
            if druh == "neoverená" || konecna != &adresa {
                // nový server = staré tokeny preč; ten istý server na novej adrese (presmerovanie) tokeny drží
                let ok =
                    (druh != "neoverená" || zabudni(m).is_ok()) && uloz_adresu_servera(m, konecna).is_ok();
                r.push_str(if ok {
                    " – adresa uložená"
                } else {
                    " – adresu sa nepodarilo uložiť (karta)"
                });
            }
            r
        }
        Err((d, _)) => {
            format!("S3: skúška spojenia ({druh} adresa) – chyba ({d}) po {} ms", od.elapsed().as_millis())
        }
    };
    for z in zaznam {
        r.push('\n');
        r.push_str(&z);
    }
    Some(r)
}

/// Riadok pre záznam a zberača – len áno/nie, nič z obsahu.
pub fn stav(m: &impl MiestoS3) -> String {
    let Ok(o) = m.otvor() else { return "S3: karta nedostupná".into() };
    let ano = |b: bool| if b { "áno" } else { "nie" };
    let server = citaj_slot(o.priecinok(), SERVER).ok().flatten().is_some();
    let tokeny = citaj_slot(o.priecinok(), TOKENY).ok().flatten().is_some();
    let siet = match merania_z_priecinka(o.priecinok()) {
        Ok(v) if !v.is_empty() => format!(
            "sieť {} (meraní {}) → max_bitrate {}",
            mb_s(v.iter().copied().min().unwrap_or(0)),
            v.len(),
            max_bitrate_z(&v, None).map_or("bez obmedzenia".into(), mb_s)
        ),
        _ => "sieť nezmeraná".into(),
    };
    format!("S3: server zadaný {} · spárované {} · {siet}", ano(server), ano(tokeny))
}

// ---------------------------------------------------------------------------------------------------------------
// R431: meranie siete → max_bitrate
// ---------------------------------------------------------------------------------------------------------------

/// Koľko posledných meraní ostáva na karte.
const MERANI: usize = 3;
/// Aktívne meranie: najviac bajtov a najdlhší čas.
#[cfg_attr(not(test), allow(dead_code))] // zapojenie do prehrávania S3 (S3-6 d)
pub const MERANIE_BAJTOV: u64 = 16 << 20;
#[cfg_attr(not(test), allow(dead_code))] // zapojenie do prehrávania S3 (S3-6 d)
pub const MERANIE_NAJDLHSIE: Duration = Duration::from_secs(10);
/// Prvé bajty sa nepočítajú (pomalý štart TCP, odozva servera).
#[cfg_attr(not(test), allow(dead_code))] // zapojenie do prehrávania S3 (S3-6 d)
pub const MERANIE_ZAHRIATIE: u64 = 1 << 20;
/// Najmenej bajtov a času po zahriatí, aby meranie platilo (kratší súbor → meranie nie).
#[cfg_attr(not(test), allow(dead_code))] // zapojenie do prehrávania S3 (S3-6 d)
const MERANIE_NAJMENEJ_BAJTOV: u64 = 2 << 20;
#[cfg_attr(not(test), allow(dead_code))] // zapojenie do prehrávania S3 (S3-6 d)
const MERANIE_NAJMENEJ_CASU: Duration = Duration::from_secs(1);
/// `max_bitrate` = 70 % z najmenšieho merania (rezerva na kolísanie Wi-Fi a réžiu kontajnera).
const PODIEL_TOKU_PERCENT: u64 = 70;

/// Výsledok merania – len čísla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeranieSiete {
    pub bajtov: u64,
    pub trvanie: Duration,
}

impl MeranieSiete {
    /// Tok v b/s.
    pub fn tok_bps(&self) -> u64 {
        let ns = self.trvanie.as_nanos().max(1);
        (self.bajtov as u128 * 8 * 1_000_000_000 / ns).min(u64::MAX as u128) as u64
    }
}

/// „23,4 Mb/s“
fn mb_s(bps: u64) -> String {
    format!("{},{} Mb/s", bps / 1_000_000, bps % 1_000_000 / 100_000)
}

/// R431: aktívne meranie z tela odpovede (`Range: bytes=0-` priamej adresy; stav 200/206 overí volajúci). Číta do
/// [`MERANIE_BAJTOV`] alebo [`MERANIE_NAJDLHSIE`]; prvý [`MERANIE_ZAHRIATIE`] sa nepočíta. Pri veľmi pomalej sieti
/// (zahriatie sa za 10 s neskončí) sa ráta všetko od otvorenia. `teraz` = hodiny (v skúške umelé).
#[cfg_attr(not(test), allow(dead_code))] // zapojenie do prehrávania S3 (S3-6 d)
pub fn zmeraj_citanie(
    telo: &mut dyn Read,
    teraz: &mut dyn FnMut() -> Instant,
) -> Result<MeranieSiete, String> {
    let zaciatok = teraz();
    let mut buf = vec![0u8; 64 * 1024];
    let mut spolu = 0u64;
    let mut po_zahriati: Option<(Instant, u64)> = None;
    let mut vyprsalo = false;
    while spolu < MERANIE_BAJTOV {
        let n = match telo.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("čítanie: {e}")),
        };
        spolu += n as u64;
        let t = teraz();
        if po_zahriati.is_none() && spolu >= MERANIE_ZAHRIATIE {
            po_zahriati = Some((t, spolu));
        }
        if t.duration_since(zaciatok) >= MERANIE_NAJDLHSIE {
            vyprsalo = true;
            break;
        }
    }
    let koniec = teraz();
    let (od, od_bajtov) = match po_zahriati {
        Some(z) if vyprsalo || spolu - z.1 >= MERANIE_NAJMENEJ_BAJTOV => z,
        // veľmi pomalá sieť: za 10 s ani zahriatie – ráta sa všetko
        None if vyprsalo => (zaciatok, 0),
        _ => return Err(format!("málo údajov na meranie ({} kB)", spolu / 1024)),
    };
    let m = MeranieSiete { bajtov: spolu - od_bajtov, trvanie: koniec.duration_since(od) };
    if m.trvanie < MERANIE_NAJMENEJ_CASU && !vyprsalo {
        return Err(format!("príliš krátke meranie ({} ms)", m.trvanie.as_millis()));
    }
    Ok(m)
}

/// R431: pasívny odhad toku počas prehrávania priameho prúdu – bez prenosov navyše. Volajúci dáva vzorky: čas,
/// prijaté bajty zdroja (`lyra_prud::rozsah::Ovladanie::statistika().bajtov`) a či čítačka mohla čítať naplno
/// (fronta pod 3/4 rozpočtu a nie koniec súboru – `StavFronty`). Rátajú sa len úseky medzi dvoma voľnými vzorkami.
#[derive(Debug, Default, Clone)]
pub struct OdhadToku {
    posledna: Option<(Instant, u64, bool)>,
    bajtov: u64,
    cas: Duration,
    prijate_celkom: u64,
}

impl OdhadToku {
    pub fn vzorka(&mut self, teraz: Instant, prijate: u64, volne: bool) {
        if let Some((t, b, v)) = self.posledna
            && v
            && volne
            && prijate >= b
            && teraz > t
            && b >= MERANIE_ZAHRIATIE
        {
            self.bajtov += prijate - b;
            self.cas += teraz - t;
        }
        self.prijate_celkom = prijate;
        self.posledna = Some((teraz, prijate, volne));
    }

    /// Meranie, ak je údajov dosť (2 MiB a 1 s rátaného času).
    pub fn vysledok(&self) -> Option<MeranieSiete> {
        (self.bajtov >= MERANIE_NAJMENEJ_BAJTOV && self.cas >= MERANIE_NAJMENEJ_CASU)
            .then_some(MeranieSiete { bajtov: self.bajtov, trvanie: self.cas })
    }
}

/// R431: `max_bitrate` z posledných meraní (b/s): 70 % z najmenšieho, nadol na 0,1 Mb/s, najviac `strop`.
pub fn max_bitrate_z(merania: &[u64], strop: Option<u64>) -> Option<u64> {
    let z_merani = merania.iter().copied().min().map(|m| m / 100 * PODIEL_TOKU_PERCENT / 100_000 * 100_000);
    match (z_merani, strop) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

fn merania_z_priecinka(priecinok: &Path) -> io::Result<Vec<u64>> {
    let Some(b) = citaj_slot(priecinok, SIET)? else { return Ok(Vec::new()) };
    let t = String::from_utf8_lossy(&b);
    let mut casti = t.split_whitespace();
    if casti.next() != Some("v1") {
        return Ok(Vec::new());
    }
    Ok(casti.filter_map(|x| x.parse().ok()).filter(|&x: &u64| x > 0).collect())
}

/// Posledné merania toku (b/s), najstaršie prvé.
pub fn merania(m: &impl MiestoS3) -> io::Result<Vec<u64>> {
    merania_z_priecinka(m.otvor()?.priecinok())
}

/// Pridá meranie; na karte ostanú posledné 3. Vráti ich.
pub fn uloz_meranie(m: &impl MiestoS3, meranie: &MeranieSiete) -> io::Result<Vec<u64>> {
    let o = m.otvor()?;
    let mut v = merania_z_priecinka(o.priecinok())?;
    v.push(meranie.tok_bps().max(1));
    let n = v.len().saturating_sub(MERANI);
    v.drain(..n);
    let text =
        std::iter::once("v1".to_string()).chain(v.iter().map(u64::to_string)).collect::<Vec<_>>().join(" ");
    zapis_slot(o.priecinok(), SIET, text.as_bytes())?;
    Ok(v)
}

/// R445: veľkosť titulkov z karty (chýba alebo neznáma → stredné).
fn velkost_titulkov(priecinok: &Path) -> orchidea_tv::s3::VelkostTitulkov {
    use orchidea_tv::s3::VelkostTitulkov as V;
    let Ok(Some(b)) = citaj_slot(priecinok, TITULKY) else { return V::default() };
    let t = String::from_utf8_lossy(&b);
    match t.split_whitespace().collect::<Vec<_>>()[..] {
        ["v1", i] => i.parse::<usize>().ok().and_then(|i| V::VSETKY.get(i).copied()).unwrap_or_default(),
        _ => V::default(),
    }
}

/// R445: uloží veľkosť titulkov na kartu.
fn uloz_velkost_titulkov(priecinok: &Path, v: orchidea_tv::s3::VelkostTitulkov) -> io::Result<()> {
    let i = orchidea_tv::s3::VelkostTitulkov::VSETKY.iter().position(|x| *x == v).unwrap_or(1);
    zapis_slot(priecinok, TITULKY, format!("v1 {i}").as_bytes()).map(|_| ())
}

/// `max_bitrate` pre profil z merania na karte; karta nedostupná alebo bez merania → `strop`.
pub fn max_bitrate(m: &impl MiestoS3, strop: Option<u64>) -> Option<u64> {
    max_bitrate_z(&merania(m).unwrap_or_default(), strop)
}

// ---------------------------------------------------------------------------------------------------------------
// R430: profil schopností podľa dosky
// ---------------------------------------------------------------------------------------------------------------

/// Trieda dosky podľa čipu (`ProfilHardveru::cip`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriedaDosky {
    /// BCM2837(B0) – RPi 3 B+ (03, 04, 07)
    Rpi3,
    /// BCM2711 – RPi 4, RPi 400 (05)
    Rpi4,
    /// BCM2712 – RPi 5 (06)
    Rpi5,
    /// Amlogic S905X3 (SM1) – ODROID C4 (01), X96 Max Plus (02)
    S905x3,
    /// iná doska – len opatrný profil
    Ina,
}

/// Trieda dosky z mena čipu (`orchidea_zariadenie::ProfilHardveru::cip`).
pub fn trieda_dosky(cip: Option<&str>) -> TriedaDosky {
    match cip.unwrap_or("") {
        c if c.starts_with("BCM2837") => TriedaDosky::Rpi3,
        c if c.starts_with("BCM2711") => TriedaDosky::Rpi4,
        c if c.starts_with("BCM2712") => TriedaDosky::Rpi5,
        c if c.contains("S905X3") || c == "Amlogic SM1" => TriedaDosky::S905x3,
        _ => TriedaDosky::Ina,
    }
}

/// Odkiaľ údaj v profile je.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zdroj {
    /// zmerané na doske (kde, čo)
    Zmerane(&'static str),
    /// hypotéza (dôvod)
    Hypoteza(&'static str),
}

/// Riadok profilu videa: kodek, rozmery, bitová hĺbka, zdroj.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OverenyKodek {
    kodek: &'static str,
    sirka: u32,
    vyska: u32,
    bitov: u32,
    zdroj: Zdroj,
}

const fn hevc(sirka: u32, vyska: u32, bitov: u32, zdroj: Zdroj) -> OverenyKodek {
    OverenyKodek { kodek: "hevc", sirka, vyska, bitov, zdroj }
}

/// H61: riadok profilu pre softvérový H.264 (dekodér B len 8 bitov 4:2:0 – High 10 a 4:2:2 nie).
const fn h264(sirka: u32, vyska: u32, zdroj: Zdroj) -> OverenyKodek {
    OverenyKodek { kodek: "h264", sirka, vyska, bitov: 8, zdroj }
}

/// H61: ktoré softvérové dekodéry prehrávač má (`prehravac::SOFTVEROVY_HEVC`, `prehravac::SOFTVEROVY_H264`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Softver {
    pub hevc: bool,
    pub h264: bool,
}

impl Softver {
    /// Len hardvér (skúšky).
    #[cfg(test)]
    pub const ZIADNY: Softver = Softver { hevc: false, h264: false };
    /// Oba softvérové dekodéry (HEVC H50, H.264 H61 – skúšky).
    #[cfg(test)]
    pub const OBA: Softver = Softver { hevc: true, h264: true };
    /// Prehrávač tejto verzie.
    pub const PREHRAVAC: Softver =
        Softver { hevc: crate::prehravac::SOFTVEROVY_HEVC, h264: crate::prehravac::SOFTVEROVY_H264 };
}

/// Meno kodeku v profile (ako ffprobe) pre štvorznak V4L2.
fn meno_kodeku_v4l2(fourcc: u32) -> &'static str {
    if fourcc == sklenik_v4l2::HEVC { "hevc" } else { "h264" }
}

/// R430 (6. 12. 2026): čo prehrávač zvládne **hardvérom** podľa ovládača V4L2 a kodeku – najviac 1080p 8 b
/// (H.264 High, HEVC Main; prehrávač A6 nemá tone mapping ani 10-bitovú rovinu). Rozmery ešte obmedzí maximum,
/// ktoré dekodér ohlási.
fn hardver(ovladac: &str, fourcc: u32) -> OverenyKodek {
    let kodek = meno_kodeku_v4l2(fourcc);
    let zdroj = match (ovladac, kodek) {
        ("bcm2835-codec", "h264") => Zdroj::Zmerane("film A6 na 03 (bcm2835-codec) 689 zo 694 snímok"),
        ("meson-vdec", "h264") => Zdroj::Zmerane("film A6 na 02 (meson-vdec) 696 zo 703 snímok"),
        ("meson-vdec", _) => {
            Zdroj::Hypoteza("vlastný kodek HEVC v jadre (R174) len Main 8 b; film HEVC na 02 nezmeraný")
        }
        _ => Zdroj::Hypoteza("iný ovládač V4L2 – do 1080p 8 b"),
    };
    OverenyKodek { kodek, sirka: 1920, vyska: 1080, bitov: 8, zdroj }
}

/// R430: **softvérový HEVC** podľa triedy dosky (vlákno B, limity #20 7374411633) – platí, keď ho prehrávač
/// použije (`prehravac::SOFTVEROVY_HEVC`, zapojený H50). RPi 3 B+: Main 10 1080p ≈ 21 obr./s (< 24) → len 8 bitov.
fn softver_hevc(t: TriedaDosky) -> OverenyKodek {
    match t {
        TriedaDosky::Rpi3 => {
            hevc(1920, 1080, 8, Zdroj::Zmerane("B na 03: 1080p bežný ≈ 30, ťažký ≈ 24 obr./s"))
        }
        TriedaDosky::S905x3 => {
            hevc(1920, 1080, 10, Zdroj::Zmerane("B na 01: Main aj Main 10 1080p ≈ 35 obr./s"))
        }
        TriedaDosky::Rpi4 => {
            hevc(1920, 1080, 10, Zdroj::Hypoteza("Cortex-A72 rýchlejší než A55 na 01 (35 obr./s); nezmerané"))
        }
        TriedaDosky::Rpi5 => {
            hevc(1920, 1080, 10, Zdroj::Hypoteza("Cortex-A76 rýchlejší než A55 na 01 (35 obr./s); nezmerané"))
        }
        TriedaDosky::Ina => hevc(1280, 720, 8, Zdroj::Hypoteza("neznáma doska – opatrne")),
    }
}

/// H61: **softvérový H.264** podľa triedy dosky (vlákno B, `orchidea_h264_dekoder`, 8 bitov) – len kde hardvér H.264
/// nie je (06 RPi 5; inde len keď dekodér V4L2 H.264 chýba). Počet vlákien `prehravac_sw::Kodek::vlakien` (jadrá,
/// najviac 4 – RPi 5: 4). Zatiaľ všetko hypotézy – na doskách nezmerané; [F] x86 (2 jadrá): softvérový H.264 1080p
/// zhruba rovnako rýchly ako softvérový HEVC na rovnakom obsahu (cesta prehrávača 56–61 / 55 obr./s, ťažký tok
/// 40–41 / 37–40), preto doska ako pri HEVC, len 03 (A53, pri HEVC 1080p tesne nad 24 obr./s) opatrne 720p.
/// Overí `FILM_SW obr/s=` na 06.
fn softver_h264(t: TriedaDosky) -> OverenyKodek {
    match t {
        TriedaDosky::Rpi5 => h264(1920, 1080, Zdroj::Hypoteza(SW_H264_RPI5)),
        TriedaDosky::Rpi4 => h264(1920, 1080, Zdroj::Hypoteza("Cortex-A72; nezmerané (05 má hardvér H.264)")),
        TriedaDosky::S905x3 => {
            h264(1920, 1080, Zdroj::Hypoteza("Cortex-A55; nezmerané (01, 02 majú hardvér H.264)"))
        }
        TriedaDosky::Rpi3 => {
            h264(1280, 720, Zdroj::Hypoteza("Cortex-A53 – opatrne; nezmerané (03 má hardvér H.264)"))
        }
        TriedaDosky::Ina => h264(1280, 720, Zdroj::Hypoteza("neznáma doska – opatrne")),
    }
}

/// H61: zdroj riadku 06 (RPi 5) – meranie na x86 (len informatívne), A76 nezmerané.
const SW_H264_RPI5: &str =
    "Cortex-A76, 4 vlákna; x86 2 jadrá 1080p ≈ 70 obr./s, ťažký ≈ 47 (dekodér B) – na 06 nezmerané";

/// Naše dekodéry zvuku (balík `media`) a najviac kanálov; LÝRA zmieša na toľko, koľko televízor prijme. AAC
/// (aj HE-AAC – v profile je to ten istý kodek `aac`, HE-AAC je jeho profil) vlastným dekodérom D (`aac-dekoder`).
const ZVUK: [(&str, u32); 6] = [("aac", 8), ("ac3", 6), ("flac", 8), ("mp3", 2), ("mp2", 2), ("opus", 8)];

/// Text pre záznam, keď profil nemá žiadne video.
pub const BEZ_VIDEA: &str =
    "táto krabička zatiaľ nevie prehrávať video (prehrávač nenašiel hardvérový dekodér V4L2)";

/// R430: profil schopností krabičky pre server S3 a súhrn do záznamu (bez adries a mien). Video **len podľa
/// dekodérov zistených za behu** – to isté zistenie ako prehrávač filmu (`prehravac::hardverove_kodeky`), nie
/// podľa tabuľky dosky; doska rozhoduje len o softvérovom HEVC a H.264 (H61) tam, kde hardvér kodek nedáva.
/// `dekoder` = hardvérový dekodér V4L2 (`sklenik_v4l2::najdi()`), `max_bitrate` z merania siete.
pub fn profil(
    t: TriedaDosky,
    dekoder: Option<&sklenik_v4l2::Dekoder>,
    max_bitrate: Option<u64>,
) -> (lyra_s3::Schopnosti, String) {
    profil_s(t, dekoder, Softver::PREHRAVAC, max_bitrate)
}

fn profil_s(
    t: TriedaDosky,
    dekoder: Option<&sklenik_v4l2::Dekoder>,
    sw: Softver,
    max_bitrate: Option<u64>,
) -> (lyra_s3::Schopnosti, String) {
    let mut s =
        lyra_s3::Schopnosti::nove().kontajnery(&["mkv", "mp4", "webm", "ts"]).max_bitrate(max_bitrate);
    let mut riadky: Vec<(OverenyKodek, String)> = Vec::new();
    if let Some(d) = dekoder {
        for f in crate::prehravac::hardverove_kodeky(Some(d)) {
            let mut k = hardver(&d.ovladac, f);
            if let Some((s_max, v_max)) = d.formaty.iter().find(|x| x.fourcc == f).and_then(|x| x.max) {
                k.sirka = k.sirka.min(s_max);
                k.vyska = k.vyska.min(v_max);
            }
            riadky.push((k, format!("hardvér {}", d.ovladac)));
        }
    }
    // softvérový HEVC a H.264 (H61) len tam, kde ho hardvér nedáva (hardvér je chladnejší) – ten istý výber ako
    // `prehravac::vyber_dekodera`
    if sw.hevc && !riadky.iter().any(|(k, _)| k.kodek == "hevc") {
        riadky.insert(0, (softver_hevc(t), "náš softvér".to_string()));
    }
    if sw.h264 && !riadky.iter().any(|(k, _)| k.kodek == "h264") {
        riadky.push((softver_h264(t), "náš softvér".to_string()));
    }
    let mut suhrn = Vec::new();
    for (k, cesta) in &riadky {
        s = s.video(k.kodek, k.sirka, k.vyska, k.bitov);
        let zdroj = match k.zdroj {
            Zdroj::Zmerane(z) => format!("zmerané – {z}"),
            Zdroj::Hypoteza(z) => format!("hypotéza – {z}"),
        };
        suhrn.push(format!("{} {}×{} {} b ({cesta}; {zdroj})", k.kodek, k.sirka, k.vyska, k.bitov));
    }
    if suhrn.is_empty() {
        suhrn.push(format!("žiadne – {BEZ_VIDEA}"));
    } else if !riadky.iter().any(|(k, _)| k.kodek == "hevc") {
        suhrn.push("hevc nie (dekodér V4L2 ho neponúka, softvérový HEVC prehrávač zatiaľ nemá)".into());
    }
    for (kodek, kanalov) in ZVUK {
        s = s.zvuk(kodek, kanalov);
    }
    let zvuk: Vec<String> = ZVUK.iter().map(|(k, n)| format!("{k} {n}")).collect();
    let tok = max_bitrate.map_or("bez obmedzenia".into(), |b| format!("{:.1} Mb/s", b as f64 / 1e6));
    let text = format!(
        "S3 profil ({t:?}): video {} · zvuk {} (AAC aj HE-AAC vlastným dekodérom) · tok {tok}",
        suhrn.join(" · "),
        zvuk.join(", ")
    );
    (s, text)
}

/// R432: strop toku podľa dosky (b/s). RPi 3 B+: najvyšší tok HEVC Main, úroveň 4.1 (H.265 tab. A.8) = 20 Mb/s –
/// **hypotéza** (A #27 7378396046): zmerať, či ťažké filmy nad 20 Mb/s aj tak nezvládne. Platí pre všetky kodeky.
pub fn strop_toku(t: TriedaDosky) -> Option<u64> {
    match t {
        TriedaDosky::Rpi3 => Some(20_000_000),
        _ => None,
    }
}

/// R430 + R431 + R432: profil tejto krabičky – čip z `orchidea-zariadenie`, dekodér V4L2 z `/dev/video*`,
/// `max_bitrate` z meraní na karte a stropu dosky.
pub fn profil_krabicky(m: &impl MiestoS3) -> (lyra_s3::Schopnosti, String) {
    let hw = orchidea_zariadenie::nacitaj(Path::new("/"));
    let t = trieda_dosky(hw.cip.as_deref());
    let dekoder = sklenik_v4l2::najdi();
    profil(t, dekoder.as_ref(), max_bitrate(m, strop_toku(t)))
}

/// Odtlačok profilu: CRC-32 z `zariadenie` + JSON profilu – rovnaký odtlačok = profil sa znova neposiela.
fn odtlacok_profilu(zariadenie: &str, s: &lyra_s3::Schopnosti) -> String {
    let mut b = zariadenie.as_bytes().to_vec();
    b.push(b'\n');
    b.extend_from_slice(s.json().zapis().as_bytes());
    format!("v1 {:08x}", crc32(&b))
}

/// R432: pošle profil serveru (`PUT /devices/{id}/capabilities`), ak sa od posledného odoslania zmenil – nové
/// párovanie (iné `device_id`), nové meranie siete, karta v inej krabičke. `Ok(true)` = odoslaný. Karta sa počas
/// siete nedrží pripojená: obnova tokenov ju otvára sama (zámok `kontrola_karty::ZAPIS` nie je opakovateľný).
pub fn posli_profil(
    klient: &mut lyra_s3::Klient,
    m: &impl MiestoS3,
    s: &lyra_s3::Schopnosti,
) -> Result<bool, String> {
    let zariadenie = klient
        .zariadenie()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "S3: server pri párovaní neposlal device_id".to_string())?;
    let odtlacok = odtlacok_profilu(&zariadenie, s);
    let posledny = {
        let o = m.otvor().map_err(|e| format!("S3: karta – {e}"))?;
        citaj_slot(o.priecinok(), PROFIL).ok().flatten()
    };
    if posledny.as_deref() == Some(odtlacok.as_bytes()) {
        return Ok(false);
    }
    klient.schopnosti_uloz(s).map_err(|e| e.to_string())?;
    let o = m.otvor().map_err(|e| format!("S3: karta – {e}"))?;
    zapis_slot(o.priecinok(), PROFIL, odtlacok.as_bytes()).map_err(|e| format!("S3: karta – {e}"))?;
    Ok(true)
}

/// Najväčší obrázok zo servera (originál plagátu JPEG má stovky kB až jednotky MB).
const NAJVIAC_BAJTOV_OBRAZKA: usize = 8 << 20;

/// **H93:** ako server zmenšuje obrázky (`?w=` – [`lyra_s3::obrazky`]): slot v pamäti S3 (`ORCHIDEA/PAMAT/S3/`).
const SIRKY_OBRAZKOV: &str = "sirky-obrazkov";
/// H93: rozhodnutie „zmenšené nejdú“ platí toľko – potom sa server overí znova (mohol sa zmeniť).
const PLATNOST_NEJDU: Duration = Duration::from_secs(7 * 86_400);
/// H93: nerozhodnuté overenie (dočasná chyba) sa skúsi znova najskôr po tomto čase.
const OVERENIE_SIRIEK_ZNOVA: Duration = Duration::from_secs(600);

/// **H147:** otvorenie S3 sa na šírky náhľadov (`GET /setup`) pýta znova najskôr po tomto čase od poslednej otázky;
/// nové pripojenie (nový klient – zmena adresy, po hodine nový overovač `https://`) vždy.
const NAHLADY_ZNOVA_PO: Duration = Duration::from_secs(600);

/// **H171 (skúška 9. 12. [F]):** `GET /setup` zlyhal dočasne – ďalšia otázka najskôr po tomto čase (len keď S3 žiada
/// obrázky). 02 X96 9. 12.: 20:07:47 `/setup nedostupné (sieť nedostupná)` hneď po štarte a ďalšia otázka až 21:23:33
/// – 76 min len originály (`nahlad=ano` 6× zo 64 dávok, potom už každá dávka zo siete náhľadom).
const NAHLADY_PO_CHYBE: Duration = Duration::from_secs(30);

/// **H171:** chyba `GET /setup`, po ktorej sa oplatí spýtať znova o chvíľu ([`NAHLADY_PO_CHYBE`]): sieť, preťažený
/// server (408, 429, 5xx, odklad). 404 (starší server bez `/setup`) a iné 4xx nie – ostáva raz za pripojenie.
fn docasna_chyba_nahladov(e: &lyra_s3::Chyba) -> bool {
    match e {
        lyra_s3::Chyba::Siet { .. } | lyra_s3::Chyba::Odlozene(_) => true,
        lyra_s3::Chyba::Server(p) => matches!(p.stav, 408 | 429) || p.stav >= 500,
        _ => false,
    }
}

/// **H147:** riadok denníka raz za pripojenie – `S3: náhľady – šírky 4 (160–1280)`, `S3: náhľady – žiadne` (bez
/// adresy a mena servera).
fn riadok_nahladov(n: &lyra_s3::NastavenieServera) -> String {
    match (n.sirky_obrazkov.first(), n.sirky_obrazkov.last()) {
        (Some(a), Some(b)) => format!("S3: náhľady – šírky {} ({a}–{b})", n.sirky_obrazkov.len()),
        _ if n.sirky_v_odpovedi => "S3: náhľady – žiadne".into(),
        _ => "S3: náhľady – žiadne (server pole image_widths neposlal)".into(),
    }
}

/// H93: zápis stavu šírok na kartu – stav, odtlačok adresy servera (nie adresa) a kedy sa rozhodlo (čas zo siete,
/// 0 = neznámy).
fn text_sirok(s: &lyra_s3::SirkyServera, adresa: &str, od_s: u64) -> String {
    format!("{}\nserver {:016x}\nod {od_s}\n", s.zapis(), odtlacok_bajtov(adresa.as_bytes()))
}

/// H93: stav šírok z karty; iný server, poškodený zápis a „nejdú“ staršie ako [`PLATNOST_NEJDU`] (alebo bez času
/// rozhodnutia) → neoverené (overí sa znova).
fn sirky_z_textu(t: &str, adresa: &str, teraz_s: Option<u64>) -> lyra_s3::SirkyServera {
    use lyra_s3::SirkyServera;
    let mut r = t.lines();
    let Some(s) = r.next().and_then(SirkyServera::rozober) else { return SirkyServera::Nezname };
    if r.next() != Some(format!("server {:016x}", odtlacok_bajtov(adresa.as_bytes())).as_str()) {
        return SirkyServera::Nezname;
    }
    let od = r.next().and_then(|x| x.strip_prefix("od ")).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
    let stare = od == 0 || teraz_s.is_some_and(|t| t.saturating_sub(od) > PLATNOST_NEJDU.as_secs());
    if s == SirkyServera::Nejdu && stare { SirkyServera::Nezname } else { s }
}

/// H93: čas zo siete v s od 1. 1. 1970.
fn sekundy_zo_siete() -> Option<u64> {
    crate::plagaty::cas_zo_siete()?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs())
}

/// H93: stav šírok servera `adresa` z karty (nič → neoverené).
fn nacitaj_sirky(m: &impl MiestoS3, adresa: &str) -> io::Result<lyra_s3::SirkyServera> {
    let b = {
        let o = m.otvor_pamat()?;
        citaj_slot(o.priecinok(), SIRKY_OBRAZKOV)?
    };
    Ok(b.map(|b| sirky_z_textu(&String::from_utf8_lossy(&b), adresa, sekundy_zo_siete())).unwrap_or_default())
}

/// H93: uloží stav šírok servera `adresa` na kartu.
fn uloz_sirky(m: &impl MiestoS3, adresa: &str, s: &lyra_s3::SirkyServera) -> io::Result<()> {
    let t = text_sirok(s, adresa, sekundy_zo_siete().unwrap_or(0));
    let o = m.otvor_pamat()?;
    zapis_slot(o.priecinok(), SIRKY_OBRAZKOV, t.as_bytes()).map(|_| ())
}

/// H93: časť riadku denníka – `zmenšené áno (šírka 320; povolené 160, 320, 640)`, `zmenšené nie (originály)`.
fn text_sirok_zaznam(s: &lyra_s3::SirkyServera, potrebna: usize) -> String {
    use lyra_s3::SirkyServera;
    let w = s
        .sirka(potrebna)
        .map_or("originál – žiadna povolená nestačí".to_string(), |w| format!("šírka {w}"));
    match s {
        SirkyServera::Nezname => "neoverené".into(),
        SirkyServera::Lubovolne => {
            format!("zmenšené áno ({w}; ľubovoľná, krok {})", lyra_s3::obrazky::KROK_SIRKY)
        }
        SirkyServera::Povolene(v) => format!(
            "zmenšené áno ({w}; povolené {})",
            v.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
        ),
        SirkyServera::Nejdu => "zmenšené nie (originály)".into(),
        SirkyServera::Nastavene(v) if v.is_empty() => {
            "náhľady nie (server žiadne šírky nedáva – originály)".into()
        }
        SirkyServera::Nastavene(v) => format!(
            "náhľady áno ({w}; šírky servera {})",
            v.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
        ),
    }
}

/// R432: plagát alebo pozadie položky pre obrazovky C (`AkciaS3` žiada obrázok, hostiteľ ho stiahne). Skúška 6. 12.:
/// originály (stovky kB až MB) sa na 02 načítavali veľmi pomaly → `zmensene`: server zmenší do WebP (`?w=` – šírka
/// nahor na [`lyra_s3::obrazky::KROK_SIRKY`]; H93: šírky, ktoré server berie – [`lyra_s3::SirkyServera`]), dekóduje
/// náš `formaty` (VP8/VP8L, 3. 12.); inak originál a zmenšenie u nás (`plagat_z_bajtov`, Lanczos). Chyba
/// neobsahuje adresu.
#[cfg(test)]
pub fn stiahni_plagat(
    klient: &mut lyra_s3::Klient,
    odkaz: &str,
    sirka: usize,
    zmensene: bool,
) -> Result<orchidea_tv::s3::Plagat, String> {
    let b = stiahni_obrazok(klient, odkaz, sirka_zo_servera(sirka, zmensene))?;
    dekoduj_plagat(&b, sirka)
}

/// Šírka zmenšeného obrázka zo servera (`?w=`): nahor na [`lyra_s3::obrazky::KROK_SIRKY`]; `None` = originál.
#[cfg(test)]
fn sirka_zo_servera(sirka: usize, zmensene: bool) -> Option<u32> {
    zmensene.then(|| lyra_s3::SirkyServera::Lubovolne.sirka(sirka)).flatten()
}

/// Bajty obrázka zo servera (zmenšený `w`, alebo originál).
fn stiahni_obrazok(klient: &mut lyra_s3::Klient, odkaz: &str, w: Option<u32>) -> Result<Vec<u8>, String> {
    let url = klient.adresa_obrazka(odkaz, w).map_err(|e| e.to_string())?;
    let mut o = klient.otvor(&url, orchidea_siet::http::Metoda::Get, None).map_err(|e| e.to_string())?;
    o.cele(NAJVIAC_BAJTOV_OBRAZKA).map_err(|e| e.to_string())
}

fn dekoduj_plagat(b: &[u8], sirka: usize) -> Result<orchidea_tv::s3::Plagat, String> {
    orchidea_tv::s3::plagat_z_bajtov(b, sirka)
        .ok_or_else(|| format!("S3: obrázok sa nedá dekódovať ({} kB)", b.len() / 1024))
}

/// Pamäť stiahnutých obrázkov (bajty – zmenšené WebP majú desiatky kB): späť na domov, iná záložka knižnice
/// alebo ten istý plagát v detaile sa nesťahuje znova. Najviac [`PAMAT_OBRAZKOV`] bajtov, najstaršie použité von.
const PAMAT_OBRAZKOV: usize = 12 << 20;
/// Väčší obrázok (originál) sa do pamäte nedáva.
const NAJVIAC_V_PAMATI: usize = 512 << 10;

#[derive(Debug, Default)]
struct PamatObrazkov {
    polozky: std::collections::VecDeque<(String, Vec<u8>)>,
    bajtov: usize,
}

impl PamatObrazkov {
    /// Kľúč: cesta obrázka bez otázky (podpis sa mení) a šírka zo servera.
    fn kluc(odkaz: &str, w: Option<u32>) -> String {
        format!("{}#{}", odkaz.split('?').next().unwrap_or(odkaz), w.unwrap_or(0))
    }

    fn najdi(&mut self, kluc: &str) -> Option<&[u8]> {
        let i = self.polozky.iter().position(|(k, _)| k == kluc)?;
        let x = self.polozky.remove(i)?;
        self.polozky.push_back(x);
        self.polozky.back().map(|(_, b)| b.as_slice())
    }

    fn vloz(&mut self, kluc: String, b: Vec<u8>) {
        if b.len() > NAJVIAC_V_PAMATI || self.polozky.iter().any(|(k, _)| *k == kluc) {
            return;
        }
        self.bajtov += b.len();
        self.polozky.push_back((kluc, b));
        while self.bajtov > PAMAT_OBRAZKOV {
            let Some((_, b)) = self.polozky.pop_front() else { break };
            self.bajtov -= b.len();
        }
    }
}

/// R432: obrázok podľa žiadosti obrazovky C (`DomovS3` aj `DetailS3::potrebne_obrazky`). `mierka` = šírka výstupu
/// v pixeloch / 1920 (šírka karty je v bodoch 1920 × 1080).
#[cfg(test)]
pub fn plagat_pre_ziadost(
    klient: &mut lyra_s3::Klient,
    z: &orchidea_tv::s3::ZiadostObrazka,
    mierka: f32,
    zmensene: bool,
) -> Result<orchidea_tv::s3::Plagat, String> {
    let sirka = ((z.sirka as f32 * mierka).ceil() as usize).max(1);
    stiahni_plagat(klient, &z.odkaz, sirka, zmensene)
}

// ---------------------------------------------------------------------------------------------------------------
// H71: Server médií sa otvorí okamžite – domov servera z pamäte (RAM, karta), obnova na pozadí, rozpis času
// ---------------------------------------------------------------------------------------------------------------

/// H71: značka uloženého domova (verzia zápisu) – iná značka = zápis sa nepoužije.
const ZNACKA_DOMOVA: &str = "s3-domov-1";
/// H71: profil schopností overený (odoslaný alebo nezmenený) platí v pamäti vlákna deň – dovtedy pri otvorení S3
/// bez V4L2, karty a riadku profilu.
const PLATNOST_PROFILU: Duration = Duration::from_secs(24 * 3600);
/// **H83:** odtlačok výstupu HDMI (CRC-32 z EDID a režimu obrazu) a generácia – zvýši sa pri každej zmene
/// (iný televízor, iný režim). Overený profil schopností S3 platí len pre generáciu, pri ktorej sa overil.
static HDMI: std::sync::Mutex<(Option<u32>, u64)> = std::sync::Mutex::new((None, 0));

/// **H83:** Domov ohlási výstup HDMI (otvorenie obrazovky – štart, návrat z prehrávača – a nový režim z Nastavení).
/// Iný EDID alebo režim ako naposledy = nová generácia ([`generacia_hdmi`]); vráti `true` pri zmene. Prvé
/// ohlásenie v behu procesu je tiež zmena (profil overený pred ním nevedel, aký televízor je pripojený).
pub fn oznam_hdmi(edid: &[u8], rezim: &str) -> bool {
    let mut b = edid.to_vec();
    b.push(b'\n');
    b.extend_from_slice(rezim.as_bytes());
    let o = crc32(&b);
    let mut h = HDMI.lock().unwrap_or_else(|e| e.into_inner());
    if h.0 == Some(o) {
        return false;
    }
    *h = (Some(o), h.1 + 1);
    true
}

/// **H83:** generácia výstupu HDMI ([`oznam_hdmi`]).
pub fn generacia_hdmi() -> u64 {
    HDMI.lock().unwrap_or_else(|e| e.into_inner()).1
}

/// **H71 + H83:** platí overený profil (kedy, zariadenie, generácia HDMI)? Deň ([`PLATNOST_PROFILU`]), to isté
/// zariadenie a ten istý výstup HDMI (iný EDID alebo režim = profil znova – [`oznam_hdmi`]).
fn profil_plati(overeny: &Option<(Instant, String, u64)>, zariadenie: Option<&str>, hdmi: u64) -> bool {
    match (overeny, zariadenie) {
        (Some((kedy, z, g)), Some(teraz)) => kedy.elapsed() < PLATNOST_PROFILU && z == teraz && *g == hdmi,
        _ => false,
    }
}

/// H71: predohrev sa zo servera pýta najviac raz za tento čas (inak len karta → RAM).
pub const PREDOHREV_PO: Duration = Duration::from_secs(5 * 60);
/// H71: predohrev zo servera len pod cieľom strážcu o toľko °C (ako predčítanie plagátov – H58).
const PREDOHREV_POD_CIELOM: f64 = 3.0;

/// H71: adresa obrázka na uloženie – len relatívna adresa servera **bez podpisu** (`sig`, `uid`, `exp` … – tie
/// isté parametre ako kľúč pamäte plagátov, [`crate::plagaty::kluc_adresy`]; plagát z karty sa tak nájde aj podľa
/// uloženého domova). Absolútna adresa (meno servera, cudzí server) sa neuloží.
pub fn odkaz_na_ulozenie(odkaz: &str) -> Option<String> {
    (!odkaz.contains("://") && !odkaz.starts_with("//")).then(|| crate::plagaty::kluc_adresy(odkaz))
}

/// H71: odtlačok bajtov (FNV-1a 64 b) – rovnaký zápis = rovnaký obsah.
pub(crate) fn odtlacok_bajtov(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ u64::from(x)).wrapping_mul(0x0000_0100_0000_01B3))
}

/// H71: domov na uloženie (JSON so značkou – [`lyra_s3::typy::domov_na_ulozenie`]: adresy obrázkov bez podpisu,
/// bez tokenov a adresy servera) a **odtlačok obsahu** – ten istý pre domov s inými podpismi adries.
pub fn domov_na_ulozenie(d: &lyra_s3::Domov) -> (String, u64) {
    let mut j = lyra_s3::typy::domov_na_ulozenie(d, &odkaz_na_ulozenie);
    if let orchidea_media::json::Json::Objekt(o) = &mut j {
        o.insert(0, ("orchidea".into(), ZNACKA_DOMOVA.into()));
    }
    let t = j.zapis();
    let h = odtlacok_bajtov(t.as_bytes());
    (t, h)
}

/// H71: domov z uloženého zápisu (iná značka, poškodený → `None`) a odtlačok obsahu.
fn domov_z_ulozenia(b: &[u8]) -> Option<(lyra_s3::Domov, u64)> {
    if !b.starts_with(format!("{{\"orchidea\":\"{ZNACKA_DOMOVA}\"").as_bytes()) {
        return None;
    }
    let d = lyra_s3::typy::rozober_domov(b).ok()?;
    let h = domov_na_ulozenie(&d).1;
    Some((d, h))
}

/// H71: uloží zápis domova na kartu (slot `domov` v pamäti S3 – [`MiestoS3::otvor_pamat`]; dva sloty s CRC –
/// výpadok nechá predošlý celý).
pub fn uloz_domov(m: &impl MiestoS3, zapis: &str) -> io::Result<()> {
    let o = m.otvor_pamat()?;
    zapis_slot_najviac(o.priecinok(), DOMOV, zapis.as_bytes(), NAJVIAC_DOMOVA).map(|_| ())
}

/// H71: posledný domov z karty a odtlačok jeho obsahu.
pub fn nacitaj_domov(m: &impl MiestoS3) -> io::Result<Option<(lyra_s3::Domov, u64)>> {
    let b = {
        let o = m.otvor_pamat()?;
        citaj_slot_najviac(o.priecinok(), DOMOV, NAJVIAC_DOMOVA)?
    };
    Ok(b.and_then(|b| domov_z_ulozenia(&b)))
}

/// H71: zmaže posledný domov z karty (odhlásenie, iný server).
pub fn zmaz_domov(m: &impl MiestoS3) -> io::Result<()> {
    let o = m.otvor_pamat()?;
    zmaz_slot_najviac(o.priecinok(), DOMOV, NAJVIAC_DOMOVA)
}

/// H71: odkiaľ je domov v pamäti.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZdrojDomova {
    /// zo servera v tomto behu procesu
    Server,
    /// z karty (po reštarte procesu – predohrev)
    Karta,
}

impl ZdrojDomova {
    /// Text do záznamu.
    pub fn text(self) -> &'static str {
        match self {
            ZdrojDomova::Server => "RAM",
            ZdrojDomova::Karta => "karta",
        }
    }
}

/// H71: domov servera v pamäti procesu TV – údaje, odtlačok obsahu, kedy a odkiaľ.
#[derive(Clone)]
pub struct UlozenyDomov {
    pub domov: lyra_s3::Domov,
    /// odtlačok obsahu bez podpisov adries ([`domov_na_ulozenie`])
    pub obsah: u64,
    pub od: Instant,
    pub zdroj: ZdrojDomova,
}

impl std::fmt::Debug for UlozenyDomov {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "UlozenyDomov(položiek {}, {}, vek {:?})",
            self.domov.polozky.len(),
            self.zdroj.text(),
            self.od.elapsed()
        )
    }
}

/// **H71:** pamäť domova servera S3 – spoločná pre vlákno S3 (zapisuje po obnove zo servera a pri predohreve
/// z karty) a hostiteľa (číta pri otvorení S3 **bez čakania na vlákno**). Len RAM procesu `klic --tv`.
/// **H99:** aj pamäť strán knižnice ([`PamatDomovaS3::kniznice`]) – hostiteľ ju dá relácii.
#[derive(Clone, Default)]
pub struct PamatDomovaS3(
    std::sync::Arc<std::sync::Mutex<Option<UlozenyDomov>>>,
    crate::s3_pamat::PamatKniznicS3,
);

impl PamatDomovaS3 {
    /// **H99:** pamäť strán knižnice (Filmy, Seriály) – tá istá pre vlákno aj reláciu
    /// ([`RelaciaS3::pouzi_pamat_kniznic`]).
    pub fn kniznice(&self) -> crate::s3_pamat::PamatKniznicS3 {
        self.1.clone()
    }

    /// Posledný domov (kópia), ak je.
    pub fn citaj(&self) -> Option<UlozenyDomov> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn nastav(&self, d: Option<UlozenyDomov>) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = d;
    }

    /// Odtlačok obsahu a zdroj (bez kópie údajov).
    fn obsah(&self) -> Option<(u64, ZdrojDomova)> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|u| (u.obsah, u.zdroj))
    }
}

impl std::fmt::Debug for PamatDomovaS3 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PamatDomovaS3({:?})", self.obsah().map(|x| x.1))
    }
}

/// H71: predohrev zo servera smie? Teplota neznáma alebo pod cieľom strážcu o [`PREDOHREV_POD_CIELOM`] °C.
pub fn chladne_na_predohrev(teplota: Option<f64>, ciel: f64) -> bool {
    teplota.is_none_or(|t| t < ciel - PREDOHREV_POD_CIELOM)
}

/// H71: krabička je teplá – predohrev nepôjde na server (čidlo jadra a cieľ strážcu ako služba plagátov).
fn je_teplo_krabicky() -> bool {
    let t = crate::plagaty::Teplo::krabicky();
    !chladne_na_predohrev((t.citaj)(), t.ciel)
}

/// H71: meranie jednej požiadavky S3 – druh cesty, stav a časy; nikdy adresa ani identifikátor.
#[derive(Debug, Clone, Default, PartialEq)]
struct MeranieZiadosti {
    /// metóda a druh cesty (`GET home`, `POST auth/refresh`)
    co: String,
    /// stav HTTP (0 = bez odpovede)
    stav: u16,
    /// nové spojenie (TCP, pri `https://` aj výmena TLS); inak znovu použité z bazéna (H54)
    nove: bool,
    dns: Duration,
    tcp: Duration,
    tls: Duration,
    /// od odoslania po hlavičku odpovede (cesta a práca servera)
    server: Duration,
}

thread_local! {
    /// H71: merania požiadaviek S3 vo vlákne od posledného výberu ([`vezmi_merania`])
    static MERANIA_S3: std::cell::RefCell<Vec<MeranieZiadosti>> = const { std::cell::RefCell::new(Vec::new()) };
    /// H71: čas prekladu mien S3 vo vlákne (prekladač [`klient_siete`])
    static DNS_S3: std::cell::Cell<Duration> = const { std::cell::Cell::new(Duration::ZERO) };
    /// H71: čítanie tiel odpovedí S3 vo vlákne – (čas, bajty)
    static PRENOS_S3: std::cell::Cell<(Duration, u64)> = const { std::cell::Cell::new((Duration::ZERO, 0)) };
}

/// H71: merania požiadaviek a čítanie tiel vo vlákne od posledného výberu (potom od nuly).
fn vezmi_merania() -> (Vec<MeranieZiadosti>, (Duration, u64)) {
    let m = MERANIA_S3.with(|m| std::mem::take(&mut *m.borrow_mut()));
    let p = PRENOS_S3.with(|p| p.replace((Duration::ZERO, 0)));
    (m, p)
}

/// H71: druh cesty rozhrania do rozpisu – prvá časť cesty za predponou rozhrania (`auth/…` aj s druhou), len
/// malé písmená a `-` (identifikátor položky ani podpis nie).
fn druh_cesty(cesta: &str) -> String {
    let c = cesta.split('?').next().unwrap_or(cesta);
    let c = c.split_once("/v1/").map_or(c.trim_start_matches('/'), |(_, z)| z);
    let mut casti = c.split('/');
    let slovo = |x: Option<&str>| -> String {
        x.filter(|x| !x.is_empty() && x.len() <= 24 && x.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'))
            .unwrap_or("…")
            .to_string()
    };
    match casti.next() {
        Some("auth") => format!("auth/{}", slovo(casti.next())),
        prva => slovo(prva),
    }
}

/// **H71:** prenos S3 s meraním (rozpis času otvorenia): druh cesty, DNS, TCP, TLS, čas po hlavičku a čítanie tela
/// – do merania vlákna ([`vezmi_merania`]). Len čísla.
struct PrenosSMeranim<P> {
    vnutri: P,
}

impl<P: lyra_s3::Prenos> lyra_s3::Prenos for PrenosSMeranim<P> {
    fn posli(
        &mut self,
        metoda: orchidea_siet::http::Metoda,
        url: &orchidea_siet::http::Url,
        polia: &[(&str, &str)],
        telo: Option<&[u8]>,
    ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
        let _ = orchidea_siet::http::casy_spojenia();
        let dns_pred = DNS_S3.with(|d| d.get());
        let t = Instant::now();
        let r = self.vnutri.posli(metoda, url, polia, telo);
        let spolu = t.elapsed();
        let (tcp, tls) = orchidea_siet::http::casy_spojenia();
        let dns = DNS_S3.with(|d| d.get()).saturating_sub(dns_pred);
        let m = MeranieZiadosti {
            co: format!("{} {}", format!("{metoda:?}").to_uppercase(), druh_cesty(&url.cesta)),
            stav: r.as_ref().map_or(0, |o| o.hlavicka.stav),
            nove: !tcp.is_zero(),
            dns,
            tcp,
            tls,
            server: spolu.saturating_sub(dns + tcp + tls),
        };
        MERANIA_S3.with(|x| x.borrow_mut().push(m));
        r.map(|o| lyra_s3::Odpoved { hlavicka: o.hlavicka, telo: Box::new(CitacSMeranim { vnutri: o.telo }) })
    }
}

/// H71: telo odpovede s meraním času čítania (prenos, pri `https://` aj dešifrovanie).
struct CitacSMeranim {
    vnutri: Box<dyn Read + Send>,
}

impl Read for CitacSMeranim {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let t = Instant::now();
        let r = self.vnutri.read(buf);
        let n = r.as_ref().map_or(0, |&n| n as u64);
        PRENOS_S3.with(|p| {
            let (d, b) = p.get();
            p.set((d + t.elapsed(), b + n));
        });
        r
    }
}

/// H71: text rozpisu požiadaviek (len čísla): počet a druh, spojenia nové/znova (H54), DNS, TCP, TLS, server,
/// prenos tela.
fn text_rozpisu(m: &[MeranieZiadosti], prenos: (Duration, u64)) -> String {
    if m.is_empty() {
        return "bez požiadavky".into();
    }
    let ms = |d: Duration| d.as_millis();
    let sucet = |f: fn(&MeranieZiadosti) -> Duration| m.iter().map(f).sum::<Duration>();
    let nove = m.iter().filter(|x| x.nove).count();
    let zoznam: Vec<String> = m.iter().map(|x| format!("{} {}", x.co, x.stav)).collect();
    format!(
        "požiadavky {} po sebe ({}) – spojenia nové {nove}, znova {}; dns {} ms, tcp {} ms, tls {} ms, server {} ms, \
         prenos {} ms ({} kB)",
        m.len(),
        zoznam.join(", "),
        m.len() - nove,
        ms(sucet(|x| x.dns)),
        ms(sucet(|x| x.tcp)),
        ms(sucet(|x| x.tls)),
        ms(sucet(|x| x.server)),
        ms(prenos.0),
        prenos.1 / 1024
    )
}

// ---------------------------------------------------------------------------------------------------------------
// R433: vlákno S3 – sieť mimo slučky obrazovky
// ---------------------------------------------------------------------------------------------------------------

/// Príkaz pre vlákno S3.
#[derive(Debug, Clone, PartialEq)]
pub enum PrikazS3 {
    /// zistiť, či je zadaný server a či je krabička spárovaná
    Stav,
    /// uložiť adresu servera (zadanie na TV); potom správa `Stav`
    Adresa(orchidea_tv::s3::AdresaServera),
    /// párovanie: nový kód a otázky na potvrdenie podľa `interval` servera, kým nepríde iný príkaz
    Parovanie { meno: String },
    /// poslať profil schopností (len pri zmene – R432)
    Profil,
    /// obsah domova servera (`GET /home`)
    Domov,
    /// obrázok pre domov alebo detail (C `potrebne_obrazky`); `mierka` = šírka výstupu / 1920
    Obrazok { ziadost: orchidea_tv::s3::ZiadostObrazka, mierka: f32 },
    /// H42: **celý** zoznam chýbajúcich obrázkov obrazovky v poradí priority (nahradí predošlý – čo v ňom nie je,
    /// sa zruší); s bežiacou službou plagátov ([`crate::plagaty`]) ich sťahuje ona, inak vlákno po jednom.
    /// H58: `predcitanie` – susedné karty a rady (C `predcitanie_obrazkov`) s nižšou prioritou, len do pamäte služby
    Obrazky {
        ziadosti: Vec<orchidea_tv::s3::ZiadostObrazka>,
        mierka: f32,
        predcitanie: Vec<orchidea_tv::s3::ZiadostObrazka>,
    },
    /// detail položky (`GET /items/{id}`)
    Polozka(String),
    /// **H117:** detail vopred – zameraná karta po pokoji ([`crate::s3_detail::POKOJ_VOPRED`]) → `GET /items/{id}`
    /// do pamäte relácie (`SpravaS3::DetailVopred`); novší výber (vopred, OK, náhodný) ho preskočí
    DetailVopred(String),
    /// deti položky – sezóny seriálu alebo diely sezóny (`GET /items/{id}/children`)
    Deti(String),
    /// R440: strana knižnice alebo hľadania (`GET /items`) → `SpravaS3::Kniznica`
    Polozky(Box<lyra_s3::FilterPoloziek>),
    /// R441: údaje nastavení (služby, predvoľby stôp) → `SpravaS3::Nastavenia`
    Nastavenia,
    /// R441: predvolený jazyk zvuku (`true`) alebo titulkov (`false`); `None` = pôvodný / vypnuté
    Jazyk { zvuk: bool, jazyk: Option<String> },
    /// R441: odhlásiť televízor zo servera – adresa ostáva, tokeny preč → párovanie
    Odhlas,
    /// R444: prepojenie účtu služby (skupiny) kódom – kód a otázky na stav → `SpravaS3::Prepojenie`
    Prepoj(String),
    /// R445: uložiť veľkosť titulkov na kartu
    VelkostTitulkov(orchidea_tv::s3::VelkostTitulkov),
    /// R437: plán prehrávania položky → `SpravaS3::Film`
    Plan { polozka: String, od_zaciatku: bool },
    /// H169: „Prehrať“ seriálu – vlákno vyberie diel ([`vyber_dielu`]) a prehrá ho → `SpravaS3::Film`
    PlanSerialu { serial: String },
    /// C 0e92a76: plán so zvolenou verziou a stopami z detailu (Verzia, Stopy) → `SpravaS3::Film`
    PlanVolby {
        polozka: String,
        od_zaciatku: bool,
        subor: Option<String>,
        zvuk: Option<u32>,
        titulky: Option<orchidea_tv::s3::StopaTitulkov>,
    },
    /// C 0e92a76: označiť položku ako pozretú / nepozretú (`POST/DELETE /items/{id}/watched`) → nový detail
    Pozrete { polozka: String, pozrete: bool },
    /// C 35cf3f7: uložiť voľbu ľavého menu (ikony s názvami / len ikony) – spoločná pre všetky aplikácie
    LaveMenu(bool),
    /// Moje zoznamy (vlastník 7. 12.: zoznamy zo služby sledovania, S3 ich len zobrazuje) → `SpravaS3::Zoznamy`
    Zoznamy,
    /// Filmy (skúška 7. 12., dohoda C/F #27 7494692826): žánre knižnice `GET /genres` → `SpravaS3::Zanre`
    /// (H95: relácia ich pýta raz, keď knižnica dá `KniznicaS3::potrebne_zanre`)
    Zanre,
    /// Filmy: náhodný titul podľa filtra (jednoduchý = len druh) → `SpravaS3::Nahodny` (H95: z `AkciaS3::Nahodny`)
    Nahodny(Box<lyra_s3::FilterPoloziek>),
    /// **H172 – Náhodný výber** (body 3e, 3g): `filtre.pocet` návrhov zo zásobníka kandidátov filtra (prvá strana –
    /// odpoveď, ďalšie na pozadí); tituly vo `vynechat` (práve na obrazovke) nie → [`SpravaS3::NahodneNavrhy`]
    NahodneNavrhy { filtre: Box<orchidea_tv::s3::FiltreNahodneho>, vynechat: Vec<String> },
    /// **H172:** zásobník kandidátov vopred (zmena filtra, otvorenie Náhodného výberu) – bez odpovede
    NahodneVopred(Box<orchidea_tv::s3::FiltreNahodneho>),
    /// **H172 (bod 7):** nový vlastný zoznam na serveri S3 s týmto menom; potom Moje zoznamy znova
    NovyZoznam(String),
    /// **H172 (bod 4):** obľúbené / chcem vidieť na serveri (`PUT/DELETE /items/{id}/favorite|watchlist`);
    /// `detail` = potom nový detail (server potvrdí stav) → [`SpravaS3::Oznacene`]
    Oznac { polozka: String, co: orchidea_tv::s3::Oznacenie, zapnut: bool, detail: bool },
    /// Filmy: posledná voľba zoradenia a filtrov na kartu – `NASTAVENIA/S3/` slot `KNIZNICA`. **H95:** riadky
    /// `<záložka> <text C>` (`filmy …`, `serialy …` – [`zluc_nastavenie_kniznice`]); vlákno ich zlúči s uloženými
    /// (ostatné záložky ostanú) a zapíše celé
    UlozKniznicu(String),
    /// tituly zoznamu služby sledovania ako strana knižnice (žiadosť obrazovky = žeton) → `SpravaS3::TitulyZoznamu`
    PolozkyZoznamu { zoznam: String, filter: Box<lyra_s3::FilterPoloziek> },
    /// R437: riadok výstupu prehrávača (`S3_PRIEBEH`, `S3_NOVA_ADRESA`) – len čísla
    Prehravac(String),
    /// R437: prehrávač skončil (koniec relácie HLS)
    KoniecFilmu,
    /// **H71:** predohrev – domov S3 do pamäte pred kliknutím (Domov zameraný na dlaždicu Server médií, nečinnosť
    /// po štarte Domova): karta → RAM, zo servera najviac raz za [`PREDOHREV_PO`], len spárované a v chlade;
    /// relácii nič (len riadok do záznamu)
    Predohrev,
    /// odhlásiť a zabudnúť server, tokeny aj merania
    #[cfg_attr(not(test), allow(dead_code))] // nastavenia S3 (C, S3-3) ešte nie sú
    Zabudni,
    /// **H83:** nastavenia sa zmenili mimo vlákna (telefón alebo PC – H79, Nastavenia TV): iná adresa servera =
    /// klient, pamäť domova (RAM aj `ORCHIDEA/PAMAT/S3/`), obrázky a index knižnice preč, potom `SpravaS3::Stav`
    ZmenaNastaveni,
    /// **H156 (nález H155 d3):** nič – skúška, či vlákno žije ([`vlakno_zije`]: odoslanie zlyhá, keď vlákno skončilo,
    /// napr. po panike). Nepočíta sa ako činnosť (obnova tokenu) a nepreruší párovanie.
    Zije,
}

/// **H156 (nález H155 d3):** vlákno S3 ešte žije – prázdny príkaz [`PrikazS3::Zije`] prejde (po panike vlákna je
/// prijímač preč a odoslanie zlyhá).
pub fn vlakno_zije(t: &std::sync::mpsc::Sender<PrikazS3>) -> bool {
    t.send(PrikazS3::Zije).is_ok()
}

/// **H156 (nález H155 d3):** stráž vlákna S3 – pri zániku počas paniky pošle riadok [`PANIKA_VLAKNA_S3`] do
/// záznamu (vlákno potom skončí; register Domova ho pri ďalšom otvorení S3 nahradí – [`vlakno_zije`]).
struct StrazPanikyS3(PosliPodZamkom);

/// Posielanie správ vlákna S3 spoločné pre viac vlákien (plagáty, titulky, stráž paniky).
type PosliPodZamkom = std::sync::Arc<std::sync::Mutex<Box<dyn Fn(SpravaS3) + Send>>>;

impl Drop for StrazPanikyS3 {
    fn drop(&mut self) {
        if std::thread::panicking() {
            (self.0.lock().unwrap_or_else(|e| e.into_inner()))(SpravaS3::Zaznam(PANIKA_VLAKNA_S3.into()));
        }
    }
}

/// H156 (d3): riadok denníka po panike vlákna S3 (bez textu paniky – môže v ňom byť čokoľvek zo servera).
pub const PANIKA_VLAKNA_S3: &str =
    "S3: vlákno S3 skončilo po chybe (panika) – ďalšie otvorenie S3 spustí nové";

/// R441: kandidáti na kľúč jazyka v `GET /me/track-preferences` – tvar rozhranie neurčuje ([H] A e073c4b);
/// zapisuje sa len do kľúča, ktorý server už vrátil.
const KLUCE_JAZYKA_ZVUKU: &[&str] = &["audio_language", "preferred_audio_language", "audio_lang", "audio"];
const KLUCE_JAZYKA_TITULKOV: &[&str] =
    &["subtitle_language", "preferred_subtitle_language", "subtitle_lang", "subtitles", "subtitle"];

/// R442: najviac znakov názvu a podnázvu v úlohe prehrávača.
const NAJVIAC_ZNAKOV_NAZVU: usize = 120;

/// R442: názov a podnázov pre OSD – film: názov a rok; diel: seriál a „S1 E3 · Názov dielu“ (aj „E3–4“).
fn nazov_pre_osd(s: &lyra_s3::SuhrnPolozky) -> (Option<String>, Option<String>) {
    let skrat = |t: &str| -> Option<String> {
        let t = t.trim();
        (!t.is_empty()).then(|| t.chars().take(NAJVIAC_ZNAKOV_NAZVU).collect())
    };
    let nazov = skrat(&s.nazov);
    if s.serial_nazov.is_none() && s.cislo_dielu.is_none() {
        return (nazov, s.rok.map(|r| r.to_string()));
    }
    let mut oznacenie = String::new();
    if let Some(sez) = s.cislo_sezony {
        oznacenie.push_str(&format!("S{sez}"));
    }
    if let Some(d) = s.cislo_dielu {
        if !oznacenie.is_empty() {
            oznacenie.push(' ');
        }
        oznacenie.push_str(&format!("E{d}"));
        if let Some(do_) = s.cislo_dielu_do.filter(|&x| x > d) {
            oznacenie.push_str(&format!("–{do_}"));
        }
    }
    let podnazov = match (oznacenie.is_empty(), &nazov) {
        (true, n) => n.clone(),
        (false, Some(n)) => skrat(&format!("{oznacenie} · {n}")),
        (false, None) => Some(oznacenie),
    };
    match s.serial_nazov.as_deref().and_then(skrat) {
        Some(serial) => (Some(serial), podnazov),
        None => (podnazov, None),
    }
}

/// Jazyk z predvolieb (prvý známy kľúč s textom).
fn jazyk_z_predvolieb(j: &orchidea_media::json::Json, kluce: &[&str]) -> Option<String> {
    let orchidea_media::json::Json::Objekt(o) = j else { return None };
    kluce.iter().find_map(|k| {
        o.iter().rev().find(|(m, _)| m == k).and_then(|(_, h)| match h {
            orchidea_media::json::Json::Text(t) => Some(t.clone()),
            _ => None,
        })
    })
}

/// Nastaví jazyk do prvého známeho kľúča, ktorý v objekte je; `false` = taký kľúč nie je.
fn nastav_jazyk(
    j: &mut orchidea_media::json::Json,
    kluce: &[&str],
    hodnota: orchidea_media::json::Json,
) -> bool {
    let orchidea_media::json::Json::Objekt(o) = j else { return false };
    for k in kluce {
        if let Some((_, h)) = o.iter_mut().rev().find(|(m, _)| m == k) {
            *h = hodnota;
            return true;
        }
    }
    false
}

/// Ľavé menu našich aplikácií (S3, IPTV, doplnky – C e87081e): ikony s názvami (`true`) alebo len ikony – jedna
/// voľba pre všetky, na karte v `DOMOV/` (slot `MENU`, „v1 0|1“). 0 = nenačítané (predvolene s názvami).
static LAVE_MENU: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
const PRIECINOK_DOMOVA: &str = "DOMOV";
const SLOT_MENU: &str = "MENU";

/// Ľavé menu s názvami? (predvolene áno – vlastník: menu môže byť stále rozbalené)
pub fn lave_menu_rozbalene() -> bool {
    LAVE_MENU.load(std::sync::atomic::Ordering::Relaxed) != 1
}

/// Načíta voľbu ľavého menu z karty (raz po štarte Domova, vo vlákne).
pub fn nacitaj_lave_menu(o: &OddielKarty) {
    let Ok(ot) = crate::nastavenia_oddiel::otvor(o, PRIECINOK_DOMOVA) else { return };
    if let Ok(Some(b)) = citaj_slot(ot.priecinok(), SLOT_MENU) {
        let t = String::from_utf8_lossy(&b);
        let h = match t.split_whitespace().collect::<Vec<_>>()[..] {
            ["v1", "0"] => 1,
            ["v1", "1"] => 2,
            _ => return,
        };
        LAVE_MENU.store(h, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Uloží voľbu ľavého menu (hneď platí v procese; na kartu, ak je).
pub fn uloz_lave_menu(rozbalene: bool) -> io::Result<()> {
    LAVE_MENU.store(if rozbalene { 2 } else { 1 }, std::sync::atomic::Ordering::Relaxed);
    let disk = disk_karty().ok_or_else(|| io::Error::other("karta"))?;
    let o = OddielKarty::spustacieho_disku(&disk)?;
    let ot = crate::nastavenia_oddiel::otvor(&o, PRIECINOK_DOMOVA)?;
    zapis_slot(ot.priecinok(), SLOT_MENU, format!("v1 {}", u8::from(rozbalene)).as_bytes()).map(|_| ())
}

/// Vlastník 6. 12.: vlastné meno a ikona dlaždice servera médií na Domove z karty – `Debug` nevypíše nič z nich.
#[derive(Clone, PartialEq, Default)]
pub struct DlazdicaKarty {
    pub meno: Option<String>,
    /// bajty PNG alebo JPEG (dekóduje a zmenší Domov – C `nastav_dlazdicu`)
    pub ikona: Option<Vec<u8>>,
}

impl std::fmt::Debug for DlazdicaKarty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DlazdicaKarty(meno {}, ikona {})", self.meno.is_some(), self.ikona.is_some())
    }
}

/// Súbor s menom dlaždice (riadok `meno=…`) v priečinku `S3/` na karte.
pub const SUBOR_MENA_DLAZDICE: &str = "APLIKACIA.TXT";
/// Ikona dlaždice v priečinku `S3/` (prvá, ktorá je).
pub const SUBORY_IKONY_DLAZDICE: [&str; 3] = ["IKONA.PNG", "IKONA.JPG", "IKONA.JPEG"];
/// Najväčšia ikona, ktorá sa číta (väčšia sa vynechá).
const NAJVIAC_IKONA: u64 = 4 << 20;

/// Meno z textu `APLIKACIA.TXT`: riadok `meno=…` (bez ohľadu na veľkosť písmen, BOM), najviac 120 znakov. H68: aj
/// meno služby sledovania (`SLEDOVANIE/APLIKACIA.TXT` – `pozrete::meno_z_karty`).
pub(crate) fn meno_dlazdice(text: &str) -> Option<String> {
    text.lines().find_map(|r| {
        let (k, h) = r.trim().trim_start_matches('\u{feff}').split_once('=')?;
        let h = h.trim();
        (k.trim().eq_ignore_ascii_case("meno") && !h.is_empty()).then(|| h.chars().take(120).collect())
    })
}

/// Vlastník 6. 12.: meno a ikona dlaždice servera médií z priečinka `S3/` na karte ([`SUBOR_MENA_DLAZDICE`],
/// [`SUBORY_IKONY_DLAZDICE`]); chýba alebo sa nedá prečítať = `None` (Domov ukáže naše meno a ikonu). **H162:** meno
/// a ikona zo zberača (`_domov/S3` v priečinku meraní na PC – [`crate::domov_zberaca`]) majú prednosť po poliach.
pub fn dlazdica_z_karty(m: &impl MiestoS3) -> io::Result<DlazdicaKarty> {
    let o = m.otvor()?;
    let p = o.priecinok();
    let meno =
        fs::read(p.join(SUBOR_MENA_DLAZDICE)).ok().and_then(|b| meno_dlazdice(&String::from_utf8_lossy(&b)));
    let ikona = SUBORY_IKONY_DLAZDICE.iter().find_map(|n| {
        let c = p.join(n);
        let velkost = fs::metadata(&c).ok()?.len();
        (velkost > 0 && velkost <= NAJVIAC_IKONA).then(|| fs::read(&c).ok()).flatten()
    });
    Ok(DlazdicaKarty { meno, ikona })
}

/// R447: súbor titulkov (id stopy a bajty) – `Debug` vypíše len id a dĺžku.
#[derive(Clone, PartialEq)]
pub struct SuborTitulkov {
    pub id: String,
    pub bajty: Vec<u8>,
}

impl std::fmt::Debug for SuborTitulkov {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SuborTitulkov({}, {} B)", self.id, self.bajty.len())
    }
}

/// R447: stopa titulkov doručená samostatným súborom → (id, odkaz): voľba z OSD (`S3_ZMENA titulky=<id>`, D
/// #27 7434753531), inak vybraná alebo vynútená stopa plánu.
fn externe_titulky(plan: &lyra_s3::Plan, volba: Option<&str>) -> Option<(String, String)> {
    let id = vybrane_titulky(plan, volba, volba.is_some())?;
    let t = plan.titulky.iter().find(|t| t.id == id)?;
    // H117: aj vložené textové, ktoré server dá súborom – prehrávač ich z HLS neprečíta a z kontajnera (priamy prúd)
    // číta len obrazové PGS (`kontajner:<index>`)
    let suborom = t.dorucenie == lyra_s3::DorucenieTitulkov::Externe || textove_suborom(t);
    suborom.then_some(())?;
    Some((t.id.clone(), t.url.clone()?))
}

/// **H117 (vlastník 8. 12. 20:43: „pri spustení titulkov čierna obrazovka, potom sa opraví“):** vložená stopa
/// titulkov je textová (SRT, WebVTT, ASS …) a server k nej dáva adresu súboru – prehrávač ju dostane súborom
/// (`S3_TITULKY_SUBOR`) a zapne či vypne **bez nového plánu a reštartu prehrávača**. Obrázkové (PGS, DVD) alebo
/// bez adresy server pri HLS musí vpáliť – vtedy nový plán. \[H\] Či server S3 adresu vložených textových titulkov
/// pri HLS dáva, popis rozhrania neurčuje – bez nej ako doteraz.
fn textove_suborom(t: &lyra_s3::TitulkyPlanu) -> bool {
    let textovy = t.format.as_deref().is_some_and(|f| {
        matches!(
            f.to_ascii_lowercase().as_str(),
            "srt" | "subrip" | "webvtt" | "vtt" | "ass" | "ssa" | "text" | "mov_text" | "ttml"
        )
    });
    t.url.is_some() && textovy
}

/// R448: id vybranej stopy titulkov – voľba z OSD (`zvolene`; `None` = vypnuté), inak vybraná alebo vynútená plánu.
fn vybrane_titulky<'a>(plan: &'a lyra_s3::Plan, volba: Option<&'a str>, zvolene: bool) -> Option<&'a str> {
    if zvolene {
        return volba;
    }
    plan.titulky
        .iter()
        .find(|t| t.vybrane)
        .or_else(|| plan.titulky.iter().find(|t| t.vynutene))
        .map(|t| t.id.as_str())
}

/// **H117:** výsledok poradia jazykov pre titulky filmu.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TitulkyPoradia {
    /// voľba servera ostáva (nič sa nemení)
    Servera,
    /// vypnuté (vynútené, ktoré server vybral, ostávajú)
    Vypnute,
    /// tieto titulky (id servera)
    Zapnute(String),
}

/// **H117 (vlastník 8. 12. 20:43):** domáce jazyky – zvuk v nich = bez titulkov; zvuk v inom jazyku (aj v angličtine)
/// = titulky automaticky v poradí titulkov.
const DOMACE_JAZYKY: [&str; 2] = ["cs", "sk"];

/// **H168:** režim titulkov z predvolieb stôp servera S3 (`subtitle_mode`, tvar [H] – hodnoty ako bežné prehrávače:
/// `none`, `always`, `forced`/`only_forced`, inak automaticky).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum RezimTitulkov {
    /// pravidlo vlastníka ([`stopy_podla_poradia`])
    #[default]
    Automaticky,
    /// titulky vždy (prvé v poradí titulkov), aj pri domácom zvuku
    Vzdy,
    /// len vynútené
    LenVynutene,
    /// žiadne
    Ziadne,
}

/// **H168 (zadanie A 9. 12.: „rešpektuj nastavenia S3 `audio_languages`, `subtitle_languages`, `subtitle_mode`“):**
/// predvoľby stôp používateľa na serveri (`GET /me/track-preferences` – kľúče z denníka 02, 22:00:03). Nastavené
/// majú prednosť pred poradím jazykov Domova; prázdne = poradie Domova. Jazyky sú základné (`fre` → `fr`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct PredvolbyStop {
    zvuk: Vec<String>,
    titulky: Vec<String>,
    rezim: Option<RezimTitulkov>,
}

impl PredvolbyStop {
    /// Z objektu servera: jazyky ako pole textov alebo text („cs,en“); neznámy tvar = nenastavené.
    fn z_json(j: &orchidea_media::json::Json) -> PredvolbyStop {
        use lyra_prud::volba_zvuku::zakladny_jazyk;
        use orchidea_media::json::Json;
        let jazyky = |k: &str| -> Vec<String> {
            let texty: Vec<String> = match j.kluc(k) {
                Some(Json::Text(t)) => t.split([',', ';', ' ']).map(str::to_string).collect(),
                Some(Json::Pole(p)) => p
                    .iter()
                    .filter_map(|x| match x {
                        Json::Text(t) => Some(t.clone()),
                        _ => None,
                    })
                    .collect(),
                _ => Vec::new(),
            };
            let mut v: Vec<String> = Vec::new();
            for t in texty {
                let z = zakladny_jazyk(&t);
                if !z.is_empty() && z != "und" && !v.contains(&z) && v.len() < 8 {
                    v.push(z);
                }
            }
            v
        };
        let rezim = match j.kluc("subtitle_mode") {
            Some(Json::Text(t)) => {
                Some(match t.trim().to_ascii_lowercase().replace(['-', ' '], "_").as_str() {
                    "none" | "off" | "disabled" | "never" => RezimTitulkov::Ziadne,
                    "always" | "on" => RezimTitulkov::Vzdy,
                    "forced" | "only_forced" | "onlyforced" | "forced_only" => RezimTitulkov::LenVynutene,
                    _ => RezimTitulkov::Automaticky,
                })
            }
            _ => None,
        };
        PredvolbyStop { zvuk: jazyky("audio_languages"), titulky: jazyky("subtitle_languages"), rezim }
    }

    /// Do záznamu: len jazyky a režim.
    fn popis(&self) -> String {
        let z = |v: &[String]| if v.is_empty() { "-".to_string() } else { v.join(",") };
        format!(
            "zvuk {}, titulky {}, režim {}",
            z(&self.zvuk),
            z(&self.titulky),
            match self.rezim {
                None => "-",
                Some(RezimTitulkov::Automaticky) => "automaticky",
                Some(RezimTitulkov::Vzdy) => "vždy",
                Some(RezimTitulkov::LenVynutene) => "len vynútené",
                Some(RezimTitulkov::Ziadne) => "žiadne",
            }
        )
    }
}

/// **H168:** titulky, ktoré prehrávač naozaj dostane bez ďalšieho: súbor od hostiteľa (externé, textové so súborom
/// servera – [`externe_titulky`]) alebo pri HLS vložená stopa v prúde (server ju vpáli – nový plán).
/// **H193:** pri priamom prúde aj každá vložená stopa – prehrávač ju číta z prehrávaného súboru (aj PGS), stopu bez
/// dekodéra si vypýta od servera súborom.
fn dorucitelne_titulky(plan: &lyra_s3::Plan, t: &lyra_s3::TitulkyPlanu) -> bool {
    externe_titulky(plan, Some(&t.id)).is_some() || t.dorucenie == lyra_s3::DorucenieTitulkov::Vlozene
}

/// **H193 (vlastník 10. 12. 17:57: „prehrávač musí vedieť prehrávať akýkoľvek typ titulkov priamo zo súboru … nič
/// neextrahovať“):** vložená stopa priameho prúdu – číta ju prehrávač z kontajnera, hostiteľ ju od servera
/// nesťahuje (predtým server stopu vyťahoval: 02, 17:55 – 20 s bez odpovede, potom 13,8 s). Pri HLS (server
/// prekladá, súbor prehrávač nemá) ako doteraz – súbor servera alebo vpálenie.
fn vlozene_zo_suboru(plan: &lyra_s3::Plan, id: &str) -> bool {
    !plan.je_hls()
        && plan.titulky.iter().any(|t| t.id == id && t.dorucenie == lyra_s3::DorucenieTitulkov::Vlozene)
}

/// **H83, H117, H168:** zvuk a titulky filmu podľa poradia jazykov, keď ich vlastník v detaile nezvolil. Poradie:
/// predvoľby stôp servera S3 ([`PredvolbyStop`] – nastavené majú prednosť), potom poradie Domova (H79 – telefón
/// alebo PC; predvolené cs → sk → en → pôvodný) – [`zluc_poradie`]. Vráti zmenu oproti plánu servera: (zvukový prúd, titulky).
/// - **Zvuk:** prvý jazyk poradia, ktorý plán ponúka (hrateľný, nie komentár); `povodny` = zvuk servera (pôvodný).
///   Zvuk servera v tom istom jazyku ostáva (iné kanály – server vie lepšie).
/// - **Titulky (H168 – vlastník 9. 12., bod 17: film v hindčine, vnútorné titulky bez príznaku „predvolené“ sa
///   nezapli):** zvuk nie je CZ ani SK → titulky v poradí **CZ → SK → EN → originál** (jazyky poradia titulkov,
///   `povodny` = jazyk zvuku; aj keď stopa nie je predvolená ani vybraná serverom; radšej nie vynútené a bez SDH),
///   ako posledné titulky bez jazyka (\[H\] jediná neoznačená stopa v cudzojazyčnom filme býva preklad). Zvuk CZ
///   alebo SK → len vynútené (v jazyku zvuku alebo bez jazyka), inak žiadne. Len titulky, ktoré prehrávač naozaj dostane
///   ([`dorucitelne_titulky`]). Predtým (H117): pri anglickom zvuku EN titulky nikdy a „originál“ nebol.
///   Režim servera `subtitle_mode`: žiadne / vždy (aj pri domácom zvuku) / len vynútené.
/// - Jazyk zvuku nevedno (server ho nedal) → voľba servera ostáva.
fn stopy_podla_poradia(
    plan: &lyra_s3::Plan,
    p: &crate::nastavenia_krabicky::PoradieJazykov,
    pred: Option<&PredvolbyStop>,
) -> (Option<u32>, TitulkyPoradia) {
    use crate::nastavenia_krabicky::POVODNY;
    use lyra_prud::volba_zvuku::zakladny_jazyk;
    let jazyk = |j: &Option<String>| j.as_deref().map(zakladny_jazyk).filter(|j| !j.is_empty() && j != "und");
    let zvuk_servera = plan.zvuk.as_ref().and_then(|z| z.zdrojovy_prud);
    let jazyk_servera = plan.zvuk.as_ref().and_then(|z| jazyk(&z.jazyk));
    // poradie zvuku (kontrola H178 D3): predvoľby servera, **potom** poradie Domova (CZ → SK → EN → pôvodný), bez
    // opakovania – predvoľby poradie nenahradia (server `["cs"]` a film so SK zvukom = SK, nie pôvodný)
    let poradie_zvuku = zluc_poradie(pred.map_or(&[][..], |x| x.zvuk.as_slice()), &p.zvuk);
    let mut zvuk = None;
    let mut jazyk_zvuku = jazyk_servera.clone();
    for j in poradie_zvuku {
        if j == POVODNY || jazyk_servera.as_deref() == Some(j.as_str()) {
            break;
        }
        let m = plan.moznosti_zvuku.iter().find(|m| {
            !m.komentar
                && m.hratelnost != lyra_s3::Hratelnost::Nie
                && m.prud.is_some()
                && jazyk(&m.jazyk) == Some(j.clone())
        });
        if let Some(m) = m {
            zvuk = m.prud.filter(|&x| Some(x) != zvuk_servera);
            jazyk_zvuku = Some(j);
            break;
        }
    }
    let Some(jazyk_zvuku) = jazyk_zvuku else {
        return (zvuk, TitulkyPoradia::Servera);
    };
    let rezim = pred.and_then(|x| x.rezim).unwrap_or_default();
    let vybrane_servera = plan.titulky.iter().find(|t| t.vybrane);
    let vysledok = |id: Option<&lyra_s3::TitulkyPlanu>| vysledok_titulkov(vybrane_servera, id);
    // vynútené (preklad cudzojazyčných častí) patria k zvuku: v jazyku zvuku, inak bez jazyka
    let vynutene: Vec<&lyra_s3::TitulkyPlanu> =
        plan.titulky.iter().filter(|t| t.vynutene && dorucitelne_titulky(plan, t)).collect();
    let vynutena = vynutene
        .iter()
        .copied()
        .find(|t| jazyk(&t.jazyk).as_deref() == Some(jazyk_zvuku.as_str()))
        .or_else(|| vynutene.iter().copied().find(|t| jazyk(&t.jazyk).is_none()));
    match rezim {
        RezimTitulkov::Ziadne => return (zvuk, vysledok(None)),
        RezimTitulkov::LenVynutene => return (zvuk, vysledok(vynutena)),
        RezimTitulkov::Automaticky if DOMACE_JAZYKY.contains(&jazyk_zvuku.as_str()) => {
            return (zvuk, vysledok(vynutena));
        }
        RezimTitulkov::Automaticky | RezimTitulkov::Vzdy => {}
    }
    // poradie titulkov: predvoľby servera, potom Domova (D3); `povodny` = jazyk zvuku (na konci, ak v poradí nie je)
    let mut poradie: Vec<String> = Vec::new();
    let zdroj = zluc_poradie(pred.map_or(&[][..], |x| x.titulky.as_slice()), &p.titulky);
    for j in zdroj.iter().chain([POVODNY.to_string()].iter()) {
        let j = if j == POVODNY { jazyk_zvuku.clone() } else { zakladny_jazyk(j) };
        if !j.is_empty() && !poradie.contains(&j) {
            poradie.push(j);
        }
    }
    let nevynutene: Vec<&lyra_s3::TitulkyPlanu> =
        plan.titulky.iter().filter(|t| !t.vynutene && dorucitelne_titulky(plan, t)).collect();
    for j in &poradie {
        for sdh in [false, true] {
            if let Some(t) =
                nevynutene.iter().copied().find(|t| t.sdh == sdh && jazyk(&t.jazyk).as_ref() == Some(j))
            {
                return (zvuk, vysledok(Some(t)));
            }
        }
    }
    // [H] stopa bez jazyka (vlastník: film v hindčine s jedinými, neoznačenými titulkami)
    if let Some(t) = nevynutene.iter().copied().find(|t| jazyk(&t.jazyk).is_none()) {
        return (zvuk, vysledok(Some(t)));
    }
    (zvuk, vysledok(vynutena))
}

/// **H168 (kontrola H178 D2):** po automatickej verzii, ktorú server odmietol (`unsupported`), najviac toľko ďalších
/// verzií v poradí (každá = plán navyše).
const NAJVIAC_DALSICH_VERZII: usize = 2;

/// **H168:** verzia do záznamu: „2/3 (1080p, 8 b, preferovaná servera)“ – bez mien súborov.
fn popis_verzie(d: &lyra_s3::DetailPolozky, i: usize) -> String {
    let Some(v) = d.verzie.get(i) else { return format!("{}/{}", i + 1, d.verzie.len()) };
    let hlbka = v
        .prudy
        .iter()
        .find(|p| p.druh == lyra_s3::typy::DruhPrudu::Video)
        .and_then(|p| p.bitova_hlbka)
        .map_or(String::new(), |b| format!(", {b} b"));
    format!(
        "{}/{} ({}{hlbka}{})",
        i + 1,
        d.verzie.len(),
        v.trieda_rozlisenia.as_deref().unwrap_or("?"),
        if d.preferovana_verzia.as_deref() == Some(v.id.as_str()) { ", preferovaná servera" } else { "" }
    )
}

/// **H168 (kontrola H178 D3):** poradie jazykov – najprv predvoľby servera S3, potom poradie Domova (základné jazyky,
/// `povodny` ostáva), bez opakovania. Prázdne predvoľby = poradie Domova.
fn zluc_poradie(server: &[String], domov: &[String]) -> Vec<String> {
    use crate::nastavenia_krabicky::POVODNY;
    use lyra_prud::volba_zvuku::zakladny_jazyk;
    let mut v: Vec<String> = Vec::new();
    for j in server.iter().chain(domov) {
        let j = if j == POVODNY { j.clone() } else { zakladny_jazyk(j) };
        if !j.is_empty() && !v.contains(&j) {
            v.push(j);
        }
    }
    v
}

/// **H168:** zvolené titulky → zmena oproti výberu servera (`Servera`, keď je to tá istá stopa alebo server nevybral
/// nič a nič sa nezapína).
fn vysledok_titulkov(
    vybrane_servera: Option<&lyra_s3::TitulkyPlanu>,
    zvolene: Option<&lyra_s3::TitulkyPlanu>,
) -> TitulkyPoradia {
    match (zvolene, vybrane_servera) {
        (Some(t), Some(v)) if t.id == v.id => TitulkyPoradia::Servera,
        (Some(t), _) => TitulkyPoradia::Zapnute(t.id.clone()),
        (None, Some(_)) => TitulkyPoradia::Vypnute,
        (None, None) => TitulkyPoradia::Servera,
    }
}

/// H117: jazyk titulkov plánu do záznamu (id servera nie); neznámy `?`.
fn jazyk_titulkov_planu(plan: &lyra_s3::Plan, id: &str) -> String {
    plan.titulky.iter().find(|t| t.id == id).and_then(|t| t.jazyk.clone()).unwrap_or_else(|| "?".into())
}

/// **H168 (vlastník 9. 12., body 18 a 27: titulky v OSD označené ako vybrané, ale nebežia – až po vypnutí
/// a zapnutí):** vybraná je v úlohe prehrávača len stopa, ktorú prehrávač naozaj dostane – súbor od hostiteľa
/// ([`externe_titulky`], ten istý výber ako [`VlaknoS3::titulky_filmu`]) alebo pri HLS vložená stopa v prúde
/// (server ju vpáli); voľba filmu ([`vybrane_titulky`]: OSD, poradie jazykov, inak výber servera a vynútené).
/// Predtým: bez voľby výber servera (aj vložené textové bez súboru – nikto ich nedodal) a nová úloha po zmene stopy
/// výber servera aj po „vypnuté“ v OSD.
fn uplatni_ucinne_titulky(
    titulky: &mut [lyra_prud::s3::StopaUlohy],
    plan: &lyra_s3::Plan,
    volby: &VolbyFilmu,
) {
    // H193: vložené aj pri priamom prúde (prehrávač ich číta zo súboru)
    let ucinne = vybrane_titulky(plan, volby.titulky.as_deref(), volby.titulky_zvolene).filter(|id| {
        externe_titulky(plan, Some(*id)).is_some()
            || plan.titulky.iter().any(|t| t.id == *id && t.dorucenie == lyra_s3::DorucenieTitulkov::Vlozene)
    });
    for t in titulky {
        t.vybrana = ucinne == Some(t.id.as_str());
    }
}

/// R448: treba pre zmenu stôp nový plán? Áno pri inom zvuku; pri titulkách len pri HLS a vloženej stope (starej
/// alebo novej – server ju môže napáliť). Priamy prúd: vložené (aj PGS kontajnera) číta prehrávač, externé hostiteľ.
fn zmena_ziada_plan(plan: &lyra_s3::Plan, stare: &VolbyFilmu, nove: &VolbyFilmu) -> bool {
    if stare.zvuk != nove.zvuk {
        return true;
    }
    if !plan.je_hls() {
        return false;
    }
    // H117: vložené textové so súborom servera nie (prehrávač ich dostane súborom – bez reštartu, bez čiernej)
    let vlozena = |id: Option<&str>| {
        id.and_then(|i| plan.titulky.iter().find(|t| t.id == i))
            .is_some_and(|t| t.dorucenie == lyra_s3::DorucenieTitulkov::Vlozene && !textove_suborom(t))
    };
    let stara = vybrane_titulky(plan, stare.titulky.as_deref(), stare.titulky_zvolene);
    vlozena(stara) || vlozena(nove.titulky.as_deref())
}

/// R437: podpísaná adresa prúdu – text sa nikdy nevypíše (`{:?}` ukáže len „‹adresa prúdu›“).
#[derive(Clone, PartialEq)]
pub struct AdresaPrudu(String);

impl AdresaPrudu {
    /// Text pre riadok `S3_ADRESA` na vstup prehrávača – nikam inam.
    pub fn ako_text(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for AdresaPrudu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("‹adresa prúdu›")
    }
}

/// R437: film, ktorý práve hrá – plán ostáva vo vlákne (priebeh, nová adresa).
struct FilmVlakna {
    polozka: String,
    plan: lyra_s3::Plan,
    /// R439: vybraná zvuková stopa a titulky (`None` = predvolené servera / vypnuté) – platí aj pre ďalšie plány
    volby: VolbyFilmu,
    /// R443: názov a podnázov pre OSD (R442) – pre novú úlohu po zmene stopy pri HLS
    nazov: (Option<String>, Option<String>),
    /// **H168:** zvukový prúd, ktorý pri priamom prúde vybral prehrávač sám (stopa v kontajneri, bez nového plánu);
    /// server o ňom nevie (`volby.zvuk` ostáva – inak by plán prešiel na prekladanie HLS); `None` = podľa plánu
    zvuk_prehravaca: Option<u32>,
}

impl FilmVlakna {
    /// **H168:** zvukový prúd, ktorý práve hrá: voľba prehrávača (priamy prúd), voľba pre server, inak plánu.
    fn hrajuci_zvuk(&self) -> Option<u32> {
        self.zvuk_prehravaca
            .or(self.volby.zvuk)
            .or_else(|| self.plan.zvuk.as_ref().and_then(|z| z.zdrojovy_prud))
    }
}

/// **H168:** úloha pre prehrávač so zvukom `zvuk` (index prúdu) – vybraná je len tá stopa (prehrávač ňou pri
/// priamom prúde začne – `lyra_prud::s3::otvor_ulohu_so_zvukom`, OSD ju ukáže ako vybranú). Stopa, ktorú úloha
/// nemá (nehrateľná), nič nezmení.
fn uplatni_zvuk(zvuk: &mut [lyra_prud::s3::StopaUlohy], prud: Option<u32>) {
    let Some(p) = prud.map(|p| p.to_string()) else { return };
    if zvuk.iter().any(|s| s.id == p) {
        for s in zvuk {
            s.vybrana = s.id == p;
        }
    }
}

/// **H168:** riadok `S3_ZMENA … prehravac=1` – zvukovú stopu už prepol prehrávač (priamy prúd).
fn zvuk_v_prehravaci(r: &str) -> bool {
    r.starts_with("S3_ZMENA ") && r.split_whitespace().any(|c| c == "prehravac=1")
}

/// **H193:** riadok `S3_ZMENA … titulky_zdroj=<subor|server>` – `Some(true)`: vloženú stopu prehrávač z kontajnera
/// nečíta (bez dekodéra) a žiada súbor servera; `Some(false)`: číta ju z prehrávaného súboru (nič nesťahovať);
/// `None`: bez údaja (ako doteraz).
fn titulky_od_servera(r: &str) -> Option<bool> {
    if !r.starts_with("S3_ZMENA ") {
        return None;
    }
    r.split_whitespace().find_map(|c| match c {
        "titulky_zdroj=server" => Some(true),
        "titulky_zdroj=subor" => Some(false),
        _ => None,
    })
}

/// R439: výber stôp pre plán (`PlanZiadost::zvukovy_prud`, `titulky`).
#[derive(Debug, Clone, Default, PartialEq)]
struct VolbyFilmu {
    /// C 0e92a76: zvolená verzia súboru (`media_file_id`) – platí aj pre ďalšie plány toho istého filmu
    subor: Option<String>,
    zvuk: Option<u32>,
    titulky: Option<String>,
    /// R448: titulky zvolené v OSD (`titulky: None` = vypnuté); inak predvolené servera
    titulky_zvolene: bool,
}

/// R439: rozbor `S3_ZMENA poloha_ms=… zvuk=<index|-> titulky=<id|->` (len čísla a id; `-` = predvolená / vypnuté).
fn zmena_z_riadku(r: &str) -> Option<(u64, VolbyFilmu)> {
    let telo = r.strip_prefix("S3_ZMENA ")?;
    let mut poloha = None;
    let mut v = VolbyFilmu::default();
    for cast in telo.split_whitespace() {
        match cast.split_once('=')? {
            ("poloha_ms", x) => poloha = Some(x.parse().ok()?),
            ("zvuk", "-") => v.zvuk = None,
            ("zvuk", x) => v.zvuk = Some(x.parse().ok()?),
            ("titulky", "-") => {
                v.titulky = None;
                v.titulky_zvolene = true;
            }
            // id titulkov servera: `emb_…`/`ext_…` – bez medzier a bez adresy
            ("titulky", x) if x.len() <= 120 && !x.contains("://") => {
                v.titulky = Some(x.to_string());
                v.titulky_zvolene = true;
            }
            // H168: zvuk prepol prehrávač ([`zvuk_v_prehravaci`])
            ("prehravac", "1") => {}
            // H193: odkiaľ prehrávač titulky berie ([`titulky_od_servera`])
            ("titulky_zdroj", "subor" | "server") => {}
            _ => return None,
        }
    }
    Some((poloha?, v))
}

/// Správa z vlákna S3 pre hostiteľa – udalosti obrazoviek C a stav; bez adries a tokenov.
#[derive(Debug, Clone, PartialEq)]
pub enum SpravaS3 {
    /// vlastník 6. 12.: meno a ikona dlaždice servera médií z karty (pre Domov, nie pre reláciu)
    Dlazdica(DlazdicaKarty),
    /// Moje zoznamy: zoznamy zo služby sledovania alebo chyba (obrazovka C)
    Zoznamy(orchidea_tv::s3::UdalostZoznamov),
    /// Filmy: žánre knižnice (prázdne = server ich nedal)
    Zanre(Vec<String>),
    /// **H101 (nález kontroly 8):** žánre sa nepodarilo vypýtať (sieť, server, bez spojenia) – relácia si ich
    /// nezapamätá a vypýta znova s odstupom ([`ODSTUP_ZANROV`])
    ZanreChyba,
    /// Filmy: id náhodného titulu (`None` = nič nenájdené) – relácia otvorí detail ako OK na karte
    Nahodny(Option<String>),
    /// **H172:** návrhy náhodného výberu pre filtre s kľúčom `kluc` (`FiltreNahodneho::kluc_zasobnika`)
    NahodneNavrhy {
        kluc: String,
        tituly: Vec<lyra_s3::SuhrnPolozky>,
        z_kolkych: usize,
        opakuju_sa: bool,
    },
    /// **H172:** náhodný výber bez návrhov (nič, priveľa kombinácií, chyba servera)
    NahodneStav {
        kluc: String,
        stav: orchidea_tv::s3::StavNahodneho,
    },
    /// **H190 D3:** nový zoznam: `None` = vytvorený, inak kľúč textu chyby (hlásenie v poli mena)
    NovyZoznam(Option<&'static str>),
    /// **H172 (bod 4):** výsledok označenia (`ok = false` – server neodpovedal, stav bez zmeny)
    Oznacene {
        polozka: String,
        co: orchidea_tv::s3::Oznacenie,
        zapnute: bool,
        ok: bool,
    },
    /// **H117:** detail vopred (len do pamäte detailov relácie – OK potom nečaká na sieť)
    DetailVopred(Box<lyra_s3::DetailPolozky>),
    /// **H95:** uložené nastavenie knižníc (zoradenie a filtre Filmov a Seriálov – riadky `<záložka> <text C>`)
    /// po stave – relácia ho dá knižnici pri otvorení (`KniznicaS3::s_nastavenim`)
    NastavenieKniznice(String),
    Stav {
        server: bool,
        sparovane: bool,
    },
    /// **H163 (nález H159 D2):** adresa servera je, ale tokeny na karte sa nedajú prečítať (2. oddiel sa nedá
    /// pripojiť) – relácia ukáže hlášku o karte (`ObrazovkaParovania::karta`), **nový kód nežiada**
    KartaNedostupna,
    /// pre `ObrazovkuParovania` (kód, stav, chyba)
    Parovanie(orchidea_tv::s3::UdalostParovania),
    /// profil odoslaný (`true`) alebo nezmenený
    Profil(bool),
    /// pre `DomovS3` (údaje)
    Domov(orchidea_tv::s3::UdalostDomovaS3),
    /// pre `DetailS3` (údaje, deti)
    Detail(orchidea_tv::s3::UdalostDetailuS3),
    /// R440: pre `KniznicaS3` (strana alebo chyba s tým istým filtrom)
    Kniznica(orchidea_tv::s3::UdalostKniznice),
    /// **H99:** tituly zoznamu `zoznam` (odpoveď na `PrikazS3::PolozkyZoznamu`; žetón strany je pre všetky zoznamy
    /// rovnaký) – relácia ich zapamätá a dá len knižnici toho zoznamu
    TitulyZoznamu {
        zoznam: String,
        udalost: orchidea_tv::s3::UdalostKniznice,
    },
    /// R441: údaje pre `NastaveniaS3`
    Nastavenia(Box<orchidea_tv::s3::UdajeNastaveni>),
    /// R447: súbor externých titulkov pre bežiaci (alebo práve spúšťaný) prehrávač
    Titulky(SuborTitulkov),
    /// R444: pre `ObrazovkaPrepojenia` (kód, stav, chyba)
    Prepojenie(orchidea_tv::s3::UdalostPrepojenia),
    /// obrázok položky `id` – relácia ho dá obrazovke, ktorá ho chcela
    Obrazok(String, orchidea_tv::s3::Plagat),
    /// adresa servera neplatná alebo server neodpovedá – pre `ObrazovkaAdresy` (`UdalostAdresy::Neplatna`)
    AdresaNeplatna,
    /// riadok do záznamu – už bez adresy servera ([`bez_adresy`])
    Zaznam(String),
    /// R437: úloha pre prehrávač `klic --prehraj --s3` (adresu v `{:?}` skryje `UlohaS3`)
    Film(lyra_prud::UlohaS3),
    /// R437: nová podpísaná adresa prúdu počas prehrávania → `S3_ADRESA` na vstup prehrávača
    AdresaPrehravaca(AdresaPrudu),
    /// operácia zlyhala – len druh chyby (do záznamu)
    Chyba {
        operacia: &'static str,
        druh: &'static str,
    },
}

/// Druh chyby bez obsahu (text chyby môže niesť podrobnosti servera – do záznamu ide len toto). Sieť sa delí na
/// druhy (6. 12. 2026 – 3. 12. bolo len „sieť“, a to zahŕňalo aj DNS a TLS): [`druh_siete`].
/// H156 (d1): druh chyby, keď obnovu tokenov drží iný proces dlhšie ako [`lyra_s3::tokeny::CAKANIE_NA_ZAMOK`].
pub const ZAMOK_TOKENOV_INY: &str = "zámok tokenov (iný proces)";

/// **H163 (nález H159 D2):** chyba čítania tokenov z karty znamená „karta nedostupná“ (2. oddiel sa nedá pripojiť,
/// chyba vstupu a výstupu) – nie poškodené sloty (`InvalidData` – tokeny sú preč, párovanie áno) ani zámok tokenov
/// (`TimedOut`).
fn karta_tokenov_nedostupna(e: &io::Error) -> bool {
    !matches!(e.kind(), io::ErrorKind::InvalidData | io::ErrorKind::TimedOut)
}

/// H163: chyba karty do záznamu – číslo chyby jadra, inak druh; nikdy cesta ani text s cestou.
fn kod_io(e: &io::Error) -> String {
    e.raw_os_error().map_or_else(|| format!("{:?}", e.kind()), |n| format!("errno {n}"))
}

pub fn druh_chyby(e: &lyra_s3::Chyba) -> &'static str {
    use lyra_s3::Chyba::*;
    match e {
        Adresa(_) => "neplatná adresa",
        Siet { chyba, .. } => druh_siete(chyba),
        Server(_) => "server",
        Odpoved(_) => "nečakaná odpoveď",
        Nesparovane => "nespárované",
        Odhlasene(_) => "odhlásené – treba nové párovanie",
        // H156 (nález H155 d1): zámok tokenov v /run (obnovu drží iný proces), nie karta
        Ulozenie(e) if e.kind() == io::ErrorKind::TimedOut => ZAMOK_TOKENOV_INY,
        Ulozenie(_) => "karta",
        Odlozene(_) => "server preťažený",
    }
}

/// **H169:** druh chyby a pri odpovedi servera aj stavový kód HTTP a kód problému (RFC 9457 `code`, len
/// `[a-z0-9_.-]`, najviac 48 znakov) – do záznamu; denník 02 9. 12. 21:26–21:28 mal len „plán – chyba (server)“.
pub fn popis_chyby(e: &lyra_s3::Chyba) -> String {
    let d = druh_chyby(e);
    match (e.stav(), e.kod()) {
        (Some(s), Some(k))
            if !k.is_empty()
                && k.len() <= 48
                && k.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b)) =>
        {
            format!("{d} {s}, {k}")
        }
        (Some(s), _) => format!("{d} {s}"),
        _ => d.to_string(),
    }
}

/// **H169:** druh chyby plánu pre reláciu (`SpravaS3::Chyba`). Denník 02 9. 12. 21:26: seriál 1 – server dal
/// `unsupported` s dôvodom `bit_depth:10` (10-bitový obraz; profil krabičky hlási dekodéry len 8-bitové) – to
/// nie je chyba siete ani servera, krabička taký diel zatiaľ neprehrá.
fn chyba_planu(z: &str) -> &'static str {
    if z.contains("bit_depth") { "10-bitový obraz – krabička ho zatiaľ neprehrá" } else { "plán" }
}

/// **H169:** ktorý diel seriálu sa prehrá na „Prehrať“ seriálu (bod 24 vlastníka 9. 12.).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VyberDielu {
    /// rozpozeraný diel (nie pozretý, priebeh alebo poloha > 0) – pokračovať
    Rozpozerany,
    /// prvý nepozretý diel
    Nepozrety,
    /// všetko pozreté – prvý diel od začiatku
    Prvy,
}

impl VyberDielu {
    pub fn text(self) -> &'static str {
        match self {
            VyberDielu::Rozpozerany => "rozpozeraný",
            VyberDielu::Nepozrety => "prvý nepozretý",
            VyberDielu::Prvy => "všetko pozreté – prvý",
        }
    }
}

/// H169: poradie sezón ako v detaile (C): 1, 2, … a špeciály (0) na koniec, bez čísla posledné.
fn poradie_sezony(s: &lyra_s3::SuhrnPolozky) -> (u8, u32) {
    match s.cislo_sezony {
        Some(0) => (1, 0),
        Some(n) => (0, n),
        None => (2, 0),
    }
}

/// H169: diely sezóny podľa čísla (bez čísla na koniec) – ako v detaile.
fn zorad_diely(d: &mut [lyra_s3::SuhrnPolozky]) {
    d.sort_by(|a, b| {
        (a.cislo_dielu.unwrap_or(u32::MAX), &a.nazov).cmp(&(b.cislo_dielu.unwrap_or(u32::MAX), &b.nazov))
    });
}

/// **H169:** diel na „Prehrať“ seriálu z dielov v poradí seriálu (sezóny aj diely zoradené): rozpozeraný (ak ich je
/// viac, posledný v poradí – najďalej), inak prvý nepozretý, inak prvý. Len dostupné diely. **H175 D2:** priebeh
/// ≥ [`POZRETE_OD`] = pozreté (opustený záver, „Ďalší diel“ počas titulkov); špeciály (sezóna 0) až keď riadne diely
/// nemajú rozpozeraný ani nepozretý.
pub fn vyber_dielu(diely: &[lyra_s3::SuhrnPolozky]) -> Option<(&str, VyberDielu)> {
    let vyber = |specialy: bool| {
        let dostupne = || {
            diely.iter().filter(move |d| {
                d.dostupne && d.druh == lyra_s3::DruhPolozky::Diel && (d.cislo_sezony == Some(0)) == specialy
            })
        };
        let pozrete = |d: &lyra_s3::SuhrnPolozky| {
            d.pouzivatel.pozrete || d.pouzivatel.priebeh.is_some_and(|p| p >= POZRETE_OD)
        };
        let rozpozerany = |d: &&lyra_s3::SuhrnPolozky| {
            let u = &d.pouzivatel;
            !pozrete(d) && (u.priebeh.is_some_and(|p| p > 0.0) || u.pozicia_ms.is_some_and(|p| p > 0))
        };
        if let Some(d) = dostupne().rfind(rozpozerany) {
            return Some((d.id.as_str(), VyberDielu::Rozpozerany));
        }
        if let Some(d) = dostupne().find(|d| !pozrete(d)) {
            return Some((d.id.as_str(), VyberDielu::Nepozrety));
        }
        dostupne().next().map(|d| (d.id.as_str(), VyberDielu::Prvy))
    };
    let riadne = vyber(false);
    if riadne.is_some_and(|(_, v)| v != VyberDielu::Prvy) {
        return riadne;
    }
    let specialy = vyber(true);
    if specialy.is_some_and(|(_, v)| v != VyberDielu::Prvy) {
        return specialy;
    }
    riadne.or(specialy)
}

/// H175 D2: od tohto priebehu je diel pozretý (záver, titulky).
const POZRETE_OD: f64 = 0.9;

/// Druh chyby siete pre obrazovku a záznam – bez mena servera a adries IP: DNS, spojenie odmietnuté, čas vypršal,
/// sieť nedostupná, TLS (certifikát, ponuka, upozornenie), zlá odpoveď HTTP.
pub fn druh_siete(c: &orchidea_siet::http::Chyba) -> &'static str {
    use orchidea_siet::dns::ChybaPrekladu;
    use orchidea_siet::http::Chyba as H;
    use orchidea_siet::tls::Chyba as T;
    match c {
        H::Preklad(ChybaPrekladu::BezServera) => "DNS – krabička nemá server DNS (DHCP)",
        H::Preklad(ChybaPrekladu::Zlyhanie(t)) if t.contains(".local") => {
            "DNS – meno .local nepreložené (mDNS), zadaj adresu IP servera"
        }
        // H52: dočasne (server DNS neodpovedal – EAI_AGAIN, čas vypršal) a trvalo (meno neexistuje – NXDOMAIN)
        H::Preklad(ChybaPrekladu::Zlyhanie(t)) if !orchidea_siet::odolnost::trvaly_text(t) => DNS_DOCASNE,
        H::Preklad(_) => DNS_TRVALO,
        H::Spojenie(e) | H::Tls(T::Spojenie(e)) => druh_io(e),
        H::Tls(T::Overenie(t)) if t.contains("ešte neplatí") || t.contains("platnosť skončila") => {
            "TLS – certifikát mimo platnosti (čas krabičky?)"
        }
        H::Tls(T::Overenie(t)) if t.contains("nepatrí menu") => "TLS – certifikát nepatrí zadanému menu",
        H::Tls(T::Overenie(t)) if t.contains("autorit") => {
            "TLS – certifikát nevydala známa autorita (vydaný sebe alebo miestnou CA)"
        }
        H::Tls(T::Overenie(_)) => "TLS – server sa neoveril",
        H::Tls(T::Nezhoda(_)) => "TLS – server nepodporuje nič z ponuky",
        H::Tls(T::Upozornenie(_)) => "TLS – server ukončil výmenu (upozornenie)",
        H::Tls(_) => "TLS – chyba výmeny",
        H::Zabezpecene(_) => "TLS – presmerovanie z https:// na http:// odmietnuté",
        H::Poskodena(_) | H::Kodovanie(_) => "zlá odpoveď HTTP",
        H::PrilisVelaPresmerovani => "priveľa presmerovaní",
        H::ZlaAdresa(_) => "neplatná adresa",
    }
}

/// Druh chyby vstupu a výstupu siete (jadro, knižnica C).
fn druh_io(e: &io::Error) -> &'static str {
    use io::ErrorKind as K;
    let t = e.to_string();
    match e.kind() {
        K::ConnectionRefused => "spojenie odmietnuté (zlý port alebo server nebeží)",
        K::TimedOut | K::WouldBlock => "čas vypršal (server neodpovedá)",
        K::NetworkUnreachable | K::HostUnreachable | K::AddrNotAvailable => "sieť nedostupná",
        K::ConnectionReset | K::ConnectionAborted | K::UnexpectedEof | K::BrokenPipe => {
            "spojenie prerušené serverom"
        }
        _ if t.contains(".local") => "DNS – meno .local nepreložené (mDNS), zadaj adresu IP servera",
        _ if t.contains("lookup address") || t.contains("name resolution") => {
            if orchidea_siet::odolnost::trvaly_text(&t) {
                DNS_TRVALO
            } else {
                DNS_DOCASNE
            }
        }
        _ => "sieť – iná chyba",
    }
}

/// H52: preklad mena zlyhal dočasne – server DNS neodpovedal (`EAI_AGAIN`, čas vypršal) a krabička adresu servera
/// ešte nepoznala (inak by použila poslednú známu, `orchidea_siet::odolnost`). Bez mena servera.
pub const DNS_DOCASNE: &str = "DNS dočasne – server DNS neodpovedal";
/// H52: preklad mena zlyhal trvalo – meno servera neexistuje (NXDOMAIN) alebo nemá adresu. Bez mena servera.
pub const DNS_TRVALO: &str = "DNS trvalo – meno servera neexistuje";

/// Klient servera S3 cez sieť KLÍČA (6. 12. 2026): mená prekladá systém (`/etc/resolv.conf` z DHCP) a `.local`
/// mDNS (`http::preloz_systemom`); chyba prekladu je [`orchidea_siet::http::Chyba::Preklad`], nie „spojenie“ –
/// obrazovka a záznam potom povedia „DNS“.
pub fn klient_siete(
    adresa: &str,
    overenie: Option<Overovac>,
    ulozenie: Box<dyn UlozenieTokenov + Send>,
) -> Result<lyra_s3::Klient, lyra_s3::Chyba> {
    use orchidea_siet::dns::ChybaPrekladu;
    use orchidea_siet::http;
    let preloz: lyra_s3::klient::Prekladac = Box::new(|meno: &str| {
        // H71: čas prekladu do rozpisu (DNS)
        let t = Instant::now();
        let r = http::preloz_systemom(meno)
            .map_err(|e| http::Chyba::Preklad(ChybaPrekladu::Zlyhanie(e.to_string())));
        DNS_S3.with(|d| d.set(d.get() + t.elapsed()));
        r
    });
    let prenos = lyra_s3::PrenosSiete::novy(overenie).s_prekladom(preloz);
    // H52: plán, titulky, obrázky a priebeh s opakovaním po dočasnej chybe siete
    let prenos = PrenosSOpakovanim { vnutri: prenos, spi: std::thread::sleep };
    // H71: rozpis času (druh cesty, DNS, TCP, TLS, server, prenos) – len čísla
    let prenos = PrenosSMeranim { vnutri: prenos };
    lyra_s3::Klient::novy(adresa, Box::new(prenos), ulozenie)
}

/// **H117:** vlákno S3 budí obnovu tokenu vopred len toľko po poslednom príkaze relácie (S3 sa používa).
const AKTIVITA_TOKENU: Duration = Duration::from_secs(15 * 60);
/// H117: po chybe obnovy tokenu vopred (sieť) ďalší pokus najskôr po tomto čase; aj najkratšie budenie.
const ODSTUP_OBNOVY_TOKENU: Duration = Duration::from_secs(60);

/// **H117:** o koľko zobudiť vlákno S3 na obnovu tokenu vopred: `do_obnovy` od klienta (`None` = nebudiť), najskôr
/// po odklade po chybe (`neskor`), najmenej 1 s.
fn budenie_tokenu(do_obnovy: Option<Duration>, neskor: Option<Instant>, teraz: Instant) -> Option<Duration> {
    let d = do_obnovy?;
    let odklad = neskor.map_or(Duration::ZERO, |t| t.saturating_duration_since(teraz));
    Some(d.max(odklad).max(Duration::from_secs(1)))
}

/// **H126 (nález H125 bod 6):** obnovený token, ktorý je hneď zase na obnovu (do obnovy menej ako toľko), sa
/// znova obnovuje až po [`ODSTUP_OBNOVY_TOKENU`].
const NAJKRATSIE_DO_OBNOVY: Duration = Duration::from_secs(10);

/// **H117, H126:** odklad ďalšej obnovy tokenu vopred po pokuse – obnovené (`Ok(true)`) a nový token má do obnovy
/// aspoň [`NAJKRATSIE_DO_OBNOVY`]: bez odkladu (budenie podľa novej platnosti); inak (chyba, netreba, bez klienta,
/// alebo obnovený token je hneď zase na obnovu – napr. JWT len s `exp`, hodiny krabičky napred) o
/// [`ODSTUP_OBNOVY_TOKENU`]. Predtým po `Ok(true)` vždy bez odkladu → budenie a obnova každú 1 s až 15 min.
fn odklad_obnovy_tokenu(obnovene: bool, do_obnovy: Option<Duration>, teraz: Instant) -> Option<Instant> {
    let hned_znova = do_obnovy.is_some_and(|d| d < NAJKRATSIE_DO_OBNOVY);
    (!obnovene || hned_znova).then(|| teraz + ODSTUP_OBNOVY_TOKENU)
}

/// **H117:** odstupy ďalších pokusov o hlásenie priebehu, ktoré neprešlo pre sieť (po 3 pokusoch prenosu).
const ODSTUPY_PRIEBEHU: [Duration; 3] =
    [Duration::from_secs(3), Duration::from_secs(10), Duration::from_secs(30)];
/// H117: najviac odložených hlásení (po jednom na položku).
const NAJVIAC_ODLOZENYCH_PRIEBEHOV: usize = 4;

/// **H117 – odložené hlásenia priebehu** (denník 02 X96 8. 12. 20:29: po Stop dlhého filmu 3× `S3: priebeh – chyba
/// (sieť nedostupná)`, o 7 s sieť v poriadku – poloha „Pokračovať od minúty“ by sa stratila). `PUT
/// /playback/progress` je stav (idempotentný – RFC 9110 9.2.2): hlásenie, ktoré pre sieť neprešlo, sa pošle znova
/// po [`ODSTUPY_PRIEBEHU`]; novšie hlásenie tej istej položky staršie nahradí (úspešné ho zruší). Vlákno S3 sa na
/// termín zobudí (`VlaknoS3::cakaj_na_prikaz`), inak spí.
#[derive(Debug, Default)]
struct OdlozenePriebehy {
    /// (hlásenie, koľký ďalší pokus, termín)
    v: Vec<(lyra_s3::Priebeh, usize, Instant)>,
}

impl OdlozenePriebehy {
    /// Hlásenie neprešlo pre sieť – `pokus` (0 = prvé odloženie) na ďalší termín; `false` = vzdané (pokusy minuli).
    fn odloz(&mut self, p: lyra_s3::Priebeh, pokus: usize, teraz: Instant) -> bool {
        self.v.retain(|(x, _, _)| x.polozka != p.polozka);
        let Some(d) = ODSTUPY_PRIEBEHU.get(pokus) else { return false };
        self.v.push((p, pokus, teraz + *d));
        if self.v.len() > NAJVIAC_ODLOZENYCH_PRIEBEHOV {
            self.v.remove(0);
        }
        true
    }

    /// Novšie hlásenie položky prešlo – odložené staršie preč.
    fn preslo(&mut self, polozka: &str) {
        self.v.retain(|(x, _, _)| x.polozka != polozka);
    }

    /// Za koľko je najbližší termín (`None` = nič odložené).
    fn najblizsi(&self, teraz: Instant) -> Option<Duration> {
        self.v.iter().map(|(_, _, t)| t.saturating_duration_since(teraz)).min()
    }

    /// Hlásenia na rade (termín prišiel) – vyberú sa; (hlásenie, pokus).
    fn na_rade(&mut self, teraz: Instant) -> Vec<(lyra_s3::Priebeh, usize)> {
        let (na_rade, ostava): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.v).into_iter().partition(|x| x.2 <= teraz);
        self.v = ostava;
        na_rade.into_iter().map(|(p, n, _)| (p, n)).collect()
    }
}

/// H117: posielanie správ relácii zdieľané medzi vláknami (vlákno S3, sťahovanie titulkov).
pub type PosliZdielane = std::sync::Arc<dyn Fn(SpravaS3) + Send + Sync>;

/// **H154 (nález H151 D1, bod 12 vlastníka – titulky bez reštartu):** ako dlho čakať na odpoveď servera pri
/// titulkoch. Súbor titulkov má desiatky kB; vložené titulky filmu (`emb_…`) server vyťahuje zo súboru až na žiadosť
/// (denník 02 X96 8. 12.: 20:29:15, 20:35:52 – `titulky – chyba (čas vypršal)` po 30 s). H117 čakal 120 s a po 20 s
/// ešte 120 s – jedno sťahovanie tak držalo miesto až ~4,3 min a ďalšia voľba v OSD sa vynechala. Teraz 20 s
/// a zvolená stopa ešte raz po [`TITULKY_ZNOVA_PO`] s čakaním [`CAKANIE_TITULKOV_ZNOVA`] (server ich medzitým mohol
/// vytiahnuť a uložiť), spolu najviac ~1 min; stopa, ktorá už nie je zvolená, sa neopakuje. \[H\] Či server
/// po zatvorení spojenia vo vyťahovaní pokračuje, popis rozhrania neurčuje.
const CAKANIE_TITULKOV: Duration = Duration::from_secs(20);
/// H154: po vypršaní čakania ešte jeden pokus (len zvolená stopa) po tomto odstupe.
const TITULKY_ZNOVA_PO: Duration = Duration::from_secs(5);
/// H154: čakanie pri opakovanom pokuse (server už titulky vyťahuje).
const CAKANIE_TITULKOV_ZNOVA: Duration = Duration::from_secs(30);
/// **H169 (rozbor 9. 12., časť 8 – titulky S3 `emb_…`: „server neodpovedal – opakuje (za 22 s)“, „čas vypršal“,
/// stiahnuté p95 53 s):** server vyťahuje vložené titulky z celého súboru (film 2,6 h: ~45–60 s) a vo vyťahovaní po
/// zatvorení spojenia pokračuje \[F denník: film 5 – dva pokusy spolu ~57 s zlyhali, film 6 o minútu – 81 kB za 13 s;
/// film 7 – 2. pokus po 53 s\]. Jeden opakovaný pokus (spolu ~57 s) preto nestačil: teraz
/// [`OPAKOVANI_TITULKOV`] opakovaní, každé s dlhším odstupom (5 s, 10 s) a čakaním (30 s, 45 s) – spolu ~2 min,
/// len kým je stopa zvolená.
const OPAKOVANI_TITULKOV: u32 = 2;
/// H169: o koľko sa predĺži čakanie každého ďalšieho opakovania.
const CAKANIE_TITULKOV_NAVYSE: Duration = Duration::from_secs(15);
/// **H169 – prednosť filmu:** titulky pri štarte filmu sa pýtajú až po tomto odklade – vyťahovanie titulkov číta
/// celý súbor na disku servera a nemá brzdiť otváranie filmu (prvý obraz p50/p95 1,5/3 s; 9. 12. 20:55 film 5 sa
/// otváral súčasne s vyťahovaním titulkov toho istého súboru). Voľba v OSD počas filmu ide hneď.
const ODKLAD_TITULKOV_PRI_STARTE: Duration = Duration::from_secs(4);
/// H117: najviac súčasných sťahovaní titulkov; ďalšia voľba čaká na voľné miesto (H154 – nevynechá sa).
const NAJVIAC_STAHOVANI_TITULKOV: usize = 2;

/// **H154:** lehoty sťahovania titulkov (skúšky ich skracujú).
#[derive(Debug, Clone, Copy)]
struct LehotyTitulkov {
    cakanie: Duration,
    znova_po: Duration,
    cakanie_znova: Duration,
    /// H169: koľkokrát zopakovať po vypršaní čakania (odstup `znova_po` × poradie, čakanie + 15 s každé ďalšie)
    opakovani: u32,
}

/// **H154:** žiadosť o titulky: kľúč = položka a id stopy (adresa sa podpisuje pri každej žiadosti znova).
struct ZiadostTitulkov {
    kluc: String,
    id: String,
    url: orchidea_siet::http::Url,
    posli: PosliZdielane,
    /// H169: odklad pred prvou požiadavkou (štart filmu – prednosť má otváranie filmu)
    odklad: Duration,
}

/// **H154:** čo urobiť so žiadosťou o titulky.
enum KrokTitulkov {
    /// spustiť sťahovanie (miesto je zabraté)
    Spusti(ZiadostTitulkov),
    /// tá istá stopa sa už sťahuje – výsledok príde s jej id (prehrávač ho ukáže pri zvolenej stope)
    Pripojene,
    /// obe miesta sú zabraté – spustí sa po uvoľnení miesta, ak bude ešte zvolená
    Caka,
}

/// **H154 (nález H151 D1):** sťahovania titulkov procesu. Tú istú stopu (kľúč) sťahuje najviac jedno vlákno;
/// pri plných miestach čaká **posledná** voľba (staršia čakajúca sa zruší) a spustí sa, keď sa miesto uvoľní;
/// sťahovanie stopy, ktorá už nie je zvolená, sa po vypršaní čakania neopakuje (uvoľní miesto hneď).
struct RadTitulkov {
    lehoty: LehotyTitulkov,
    /// stopa, ktorú vlastník chce teraz (posledná voľba; `None` = vypnuté alebo ich prehrávač číta z kontajnera)
    zvolena: Option<String>,
    /// kľúče bežiacich sťahovaní (najviac [`NAJVIAC_STAHOVANI_TITULKOV`])
    beziace: Vec<String>,
    /// posledná voľba, ktorá čaká na voľné miesto
    caka: Option<ZiadostTitulkov>,
}

type ZamokRaduTitulkov = std::sync::Mutex<RadTitulkov>;

/// H154: rad titulkov procesu (vlákno S3 je jedno, sťahovania vo vlastných vláknach).
static RAD_TITULKOV: ZamokRaduTitulkov = std::sync::Mutex::new(RadTitulkov::novy(LehotyTitulkov {
    cakanie: CAKANIE_TITULKOV,
    znova_po: TITULKY_ZNOVA_PO,
    cakanie_znova: CAKANIE_TITULKOV_ZNOVA,
    opakovani: OPAKOVANI_TITULKOV,
}));

fn zamkni_rad(r: &ZamokRaduTitulkov) -> std::sync::MutexGuard<'_, RadTitulkov> {
    r.lock().unwrap_or_else(|e| e.into_inner())
}

impl RadTitulkov {
    const fn novy(lehoty: LehotyTitulkov) -> Self {
        RadTitulkov { lehoty, zvolena: None, beziace: Vec::new(), caka: None }
    }

    /// Voľba bez titulkov súborom (vypnuté, z kontajnera, iný film): čakajúca voľba preč → jej id do záznamu.
    fn zvol_nic(&mut self) -> Option<String> {
        self.zvolena = None;
        self.caka.take().map(|c| c.id)
    }

    /// Nová voľba stopy → (krok, id zrušenej staršej čakajúcej voľby inej stopy).
    fn ziadaj(&mut self, z: ZiadostTitulkov) -> (KrokTitulkov, Option<String>) {
        self.zvolena = Some(z.kluc.clone());
        let zrusena = self.caka.take().filter(|c| c.kluc != z.kluc).map(|c| c.id);
        if self.beziace.contains(&z.kluc) {
            return (KrokTitulkov::Pripojene, zrusena);
        }
        if self.beziace.len() < NAJVIAC_STAHOVANI_TITULKOV {
            self.beziace.push(z.kluc.clone());
            return (KrokTitulkov::Spusti(z), zrusena);
        }
        self.caka = Some(z);
        (KrokTitulkov::Caka, zrusena)
    }

    fn je_zvolena(&self, kluc: &str) -> bool {
        self.zvolena.as_deref() == Some(kluc)
    }

    /// Sťahovanie `kluc` skončilo (alebo sa vzdalo) – miesto je voľné; čakajúca voľba, ak je ešte zvolená, na rad.
    fn hotovo(&mut self, kluc: &str) -> Option<ZiadostTitulkov> {
        if let Some(i) = self.beziace.iter().position(|k| k == kluc) {
            self.beziace.remove(i);
        }
        let c = self.caka.take()?;
        if !self.je_zvolena(&c.kluc) || self.beziace.contains(&c.kluc) {
            return None;
        }
        self.beziace.push(c.kluc.clone());
        Some(c)
    }

    /// Po vypršaní čakania: zvolená stopa sa skúsi ešte raz (miesto ostáva, `None`); inak sa sťahovanie vzdá
    /// a miesto uvoľní – `Some(čakajúca voľba na spustenie)`.
    fn po_vyprsani(&mut self, kluc: &str) -> Option<Option<ZiadostTitulkov>> {
        if self.je_zvolena(kluc) { None } else { Some(self.hotovo(kluc)) }
    }
}

/// **H117:** stiahne súbor titulkov (podpísaná adresa – bez tokenu) cez bazén spojení procesu s čakaním na odpoveď
/// `necinnost`; `https://` s autoritami Mozilla a časom zo siete ako klient S3. Chyba = druh (bez adresy).
fn stiahni_titulky(url: &orchidea_siet::http::Url, necinnost: Duration) -> Result<Vec<u8>, &'static str> {
    use orchidea_siet::http;
    let overenie = if url.zabezpecene {
        let teraz = cakaj_na_cas().ok_or("čas zo siete ešte nie je")?;
        Some(orchidea_siet::x509::Overenie::mozilla(teraz).0)
    } else {
        None
    };
    let n = http::Nastavenie {
        cakanie: Duration::from_secs(10),
        necinnost,
        presmerovani: 0,
        overenie: overenie.as_ref().map(|o| o as &dyn orchidea_siet::tls::Overovac),
    };
    let mut preloz = |meno: &str| {
        http::preloz_systemom(meno)
            .map_err(|e| http::Chyba::Preklad(orchidea_siet::dns::ChybaPrekladu::Zlyhanie(e.to_string())))
    };
    let bazen = orchidea_siet::bazen::spolocny();
    let mut o = orchidea_siet::bazen::ziadaj(bazen, http::Metoda::Get, url, &[], None, &mut preloz, &n)
        .map_err(|z| druh_siete(&z.chyba))?;
    if !(200..300).contains(&o.hlavicka.stav) {
        return Err("server odmietol (stav HTTP)");
    }
    o.telo.cele(lyra_prud::s3::NAJVIAC_TITULKOV).map_err(|e| druh_io(&e))
}

/// **H117/H154:** titulky stopy `id` (kľúč `kluc` = položka a id) z adresy `url` vo vlastnom vlákne →
/// `SpravaS3::Titulky` (a riadok do záznamu). H154: tá istá stopa sa druhýkrát nesťahuje (pripojí sa k bežiacemu),
/// pri [`NAJVIAC_STAHOVANI_TITULKOV`] bežiacich čaká posledná voľba na voľné miesto ([`RadTitulkov`]).
fn titulky_vo_vlakne(
    rad: &'static ZamokRaduTitulkov,
    kluc: String,
    id: String,
    url: orchidea_siet::http::Url,
    posli: PosliZdielane,
    odklad: Duration,
) {
    let p = posli.clone();
    let (krok, zrusena) =
        zamkni_rad(rad).ziadaj(ZiadostTitulkov { kluc, id: id.clone(), url, posli, odklad });
    if let Some(z) = zrusena {
        p(SpravaS3::Zaznam(format!("S3: titulky {z} – už nie sú zvolené, z radu preč")));
    }
    match krok {
        KrokTitulkov::Spusti(z) => stahuj_titulky(rad, z),
        KrokTitulkov::Pripojene => {
            p(SpravaS3::Zaznam(format!("S3: titulky {id} – už sa sťahujú, bez druhého sťahovania")))
        }
        KrokTitulkov::Caka => p(SpravaS3::Zaznam(format!(
            "S3: titulky {id} – {NAJVIAC_STAHOVANI_TITULKOV} sťahovania bežia, spustia sa po uvoľnení miesta"
        ))),
    }
}

/// **H154:** voľba bez titulkov súborom (vypnuté, vložené z kontajnera) – čakajúca voľba sa zruší a bežiace
/// sťahovanie sa po vypršaní čakania neopakuje.
fn titulky_nezvolene(rad: &ZamokRaduTitulkov, posli: &PosliZdielane) {
    if let Some(z) = zamkni_rad(rad).zvol_nic() {
        posli(SpravaS3::Zaznam(format!("S3: titulky {z} – už nie sú zvolené, z radu preč")));
    }
}

/// **H154:** sťahovanie žiadosti `z` (miesto v rade je už zabraté) vo vlastnom vlákne; po skončení uvoľní miesto
/// a spustí čakajúcu zvolenú stopu.
fn stahuj_titulky(rad: &'static ZamokRaduTitulkov, z: ZiadostTitulkov) {
    let ZiadostTitulkov { kluc, id, url, posli, odklad } = z;
    let lehoty = zamkni_rad(rad).lehoty;
    let (k, i, p) = (kluc.clone(), id.clone(), posli.clone());
    let r = std::thread::Builder::new().name("s3-titulky".into()).spawn(move || {
        // H169: prednosť otváraniu filmu (chladne – vlákno spí)
        if !odklad.is_zero() {
            std::thread::sleep(odklad);
            // H175 d1: film medzitým skončil alebo je zvolená iná stopa – server nemá vyťahovať titulky, ktoré nikto
            // nechce; miesto sa uvoľní (čakajúca voľba na rad)
            if let Some(dalsia) = zamkni_rad(rad).po_vyprsani(&kluc) {
                posli(SpravaS3::Zaznam(format!(
                    "S3: titulky {id} – po odklade už nie sú zvolené, nesťahujú sa"
                )));
                if let Some(d) = dalsia {
                    (d.posli)(SpravaS3::Zaznam(format!("S3: titulky {} – miesto voľné, sťahujú sa", d.id)));
                    stahuj_titulky(rad, d);
                }
                return;
            }
        }
        let t = Instant::now();
        let mut r = stiahni_titulky(&url, lehoty.cakanie);
        // Some = miesto už uvoľnené (a čakajúca voľba na spustenie)
        let mut uvolnene = None;
        // H169: viac opakovaní s rastúcim odstupom a čakaním (server vo vyťahovaní pokračuje)
        let mut pokus = 0;
        while uvolnene.is_none()
            && pokus < lehoty.opakovani
            && r.as_ref().is_err_and(|d| d.starts_with("čas vypršal"))
        {
            pokus += 1;
            let s = t.elapsed().as_secs();
            uvolnene = zamkni_rad(rad).po_vyprsani(&kluc);
            if uvolnene.is_some() {
                posli(SpravaS3::Zaznam(format!(
                    "S3: titulky {id} – server neodpovedal za {s} s, už nie sú zvolené – bez opakovania"
                )));
                break;
            }
            let odstup = lehoty.znova_po * pokus;
            posli(SpravaS3::Zaznam(format!(
                "S3: titulky {id} – server neodpovedal za {s} s, ešte raz o {} s",
                odstup.as_secs()
            )));
            std::thread::sleep(odstup);
            uvolnene = zamkni_rad(rad).po_vyprsani(&kluc);
            if uvolnene.is_none() {
                r = stiahni_titulky(&url, lehoty.cakanie_znova + CAKANIE_TITULKOV_NAVYSE * (pokus - 1));
            } else {
                posli(SpravaS3::Zaznam(format!("S3: titulky {id} – už nie sú zvolené, bez opakovania")));
            }
        }
        // H158 (nález H157 d4): je stopa (položka a id) ešte zvolená? – zistí sa pred uvoľnením miesta
        let (dalsia, zvolena) = {
            let mut rad = zamkni_rad(rad);
            let zvolena = rad.je_zvolena(&kluc);
            (uvolnene.unwrap_or_else(|| rad.hotovo(&kluc)), zvolena)
        };
        match r {
            // H158 (nález H157 d4): správa nesie len id stopy – výsledok stopy, ktorá už nie je zvolená (koniec filmu,
            // iná voľba), by dostal prehrávač ďalšieho filmu s rovnakým id (`ext_1`); zahodí sa
            Ok(bajty) if !zvolena => posli(SpravaS3::Zaznam(format!(
                "S3: titulky {id} – {} kB, už nie sú zvolené – zahodené",
                bajty.len().div_ceil(1024)
            ))),
            Ok(bajty) => {
                posli(SpravaS3::Zaznam(format!(
                    "S3: titulky {id} – {} kB za {} ms",
                    bajty.len().div_ceil(1024),
                    t.elapsed().as_millis()
                )));
                posli(SpravaS3::Titulky(SuborTitulkov { id, bajty }));
            }
            Err(d) => posli(SpravaS3::Zaznam(format!("S3: titulky {id} – chyba ({d})"))),
        }
        if let Some(d) = dalsia {
            (d.posli)(SpravaS3::Zaznam(format!("S3: titulky {} – miesto voľné, sťahujú sa", d.id)));
            stahuj_titulky(rad, d);
        }
    });
    if r.is_err() {
        // miesto voľné; čakajúca voľba sa nespúšťa (vlákna nejdú) – zvolí sa znova pri ďalšej zmene v OSD
        let mut q = zamkni_rad(rad);
        if let Some(d) = q.hotovo(&k) {
            q.hotovo(&d.kluc);
        }
        drop(q);
        p(SpravaS3::Zaznam(format!("S3: titulky {i} – vlákno sa nespustilo")));
    }
}

/// H52: odstupy pred opakovaním požiadavky S3 (spolu 3 pokusy – obrazovka čaká, preto krátko).
const ODSTUPY_S3: [std::time::Duration; 2] =
    [std::time::Duration::from_millis(500), std::time::Duration::from_millis(1000)];

/// H52: prenos S3 s opakovaním po **dočasnej** chybe spojenia (`orchidea_siet::odolnost::docasna_chyba_http` –
/// spojenie odmietnuté, prerušené, čas nadviazania vypršal, sieť nedostupná): ešte 2 pokusy s odstupom 0,5 s
/// a 1 s. Zopakuje sa len to, čo server ešte nedostal (`odoslane: false` – nadviazanie spojenia, aj POST plánu),
/// alebo GET a HEAD (RFC 9110 9.2.2 – idempotentné: titulky, obrázky) po spojení prerušenom pred odpoveďou. Nie po
/// vypršaní čakania na odpoveď: server mohol žiadosť ešte spracúvať (titulky z MKV) a ďalšie čakanie by držalo
/// vlákno S3. Preklad mena sa tu neopakuje – opakoval ho už prekladač s pamäťou procesu a poslednou známou
/// adresou (`http::preloz_systemom`); znova by sa len násobilo čakanie (musl 5 s na pokus).
///
/// **H117** (denník 02 X96 8. 12.: 20:22:33 `S3: detail – chyba (sieť nedostupná)` a o 4 s v poriadku; 20:29:15 po
/// Stop filmu `titulky – čas vypršal` a 3× `priebeh – chyba (sieť nedostupná)`, o 7 s v poriadku): idempotentná
/// žiadosť (GET, HEAD, **PUT** – priebeh `PUT /playback/progress` je stav, nie udalosť navyše; RFC 9110 9.2.2), ktorá
/// zlyhala **po** nadviazaní spojenia prerušením alebo „sieť/hostiteľ nedostupný“, sa prvýkrát zopakuje **hneď**
/// (bez odstupu) a **na novom spojení** – nečinné spojenia toho istého servera v bazéne procesu sa zahodia (rovnako
/// staré). Presný druh poslednej chyby (číslo chyby jadra, fáza, spojenie z bazéna, pokusy, čas) ide do záznamu
/// ([`podrobnosti_siete`]); POST (plán, obnova tokenu) po odoslaní ďalej nikdy.
struct PrenosSOpakovanim<P> {
    vnutri: P,
    spi: fn(std::time::Duration),
}

/// Oplatí sa požiadavku S3 zopakovať?
fn opakovat_s3(metoda: orchidea_siet::http::Metoda, e: &lyra_s3::Chyba) -> bool {
    use orchidea_siet::http::{Chyba as H, Metoda as M};
    let lyra_s3::Chyba::Siet { chyba, odoslane } = e else { return false };
    if matches!(chyba, H::Preklad(_)) || !orchidea_siet::odolnost::docasna_chyba_http(chyba) {
        return false;
    }
    if !odoslane {
        return true;
    }
    mrtve_spojenie(chyba) && matches!(metoda, M::Get | M::Head | M::Put)
}

/// **H117:** spojenie skončilo pred odpoveďou alebo stratilo cestu (prerušené, koniec, sieť či hostiteľ nedostupný)
/// – nové spojenie má zmysel. Čas vypršal nie (server mohol žiadosť spracúvať).
fn mrtve_spojenie(chyba: &orchidea_siet::http::Chyba) -> bool {
    use orchidea_siet::http::Chyba as H;
    match chyba {
        H::Spojenie(e) | H::Tls(orchidea_siet::tls::Chyba::Spojenie(e)) => matches!(
            e.kind(),
            io::ErrorKind::ConnectionReset
                | io::ErrorKind::ConnectionAborted
                | io::ErrorKind::UnexpectedEof
                | io::ErrorKind::BrokenPipe
                | io::ErrorKind::NotConnected
                | io::ErrorKind::HostUnreachable
                | io::ErrorKind::NetworkUnreachable
                | io::ErrorKind::NetworkDown
        ),
        H::Poskodena(_) => true,
        _ => false,
    }
}

thread_local! {
    /// H117: presný druh poslednej chyby siete požiadavky S3 v tomto vlákne ([`podrobnosti_siete`]).
    static PODROBNOSTI_SIETE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// **H117:** presný druh poslednej neúspešnej požiadavky S3 vlákna (číslo chyby jadra, fáza, spojenie z bazéna,
/// pokusy, čas) – po prečítaní `None`; úspešná požiadavka ho zmaže. Bez adries a mien.
pub fn podrobnosti_siete() -> Option<String> {
    PODROBNOSTI_SIETE.with(|p| p.borrow_mut().take())
}

/// H117: meno čísla chyby jadra Linux (chyby siete), inak len číslo.
fn meno_errno(n: i32) -> String {
    let m = match n {
        4 => "EINTR",
        11 => "EAGAIN",
        32 => "EPIPE",
        99 => "EADDRNOTAVAIL",
        100 => "ENETDOWN",
        101 => "ENETUNREACH",
        103 => "ECONNABORTED",
        104 => "ECONNRESET",
        107 => "ENOTCONN",
        110 => "ETIMEDOUT",
        111 => "ECONNREFUSED",
        112 => "EHOSTDOWN",
        113 => "EHOSTUNREACH",
        _ => return format!("chyba {n}"),
    };
    format!("{m} ({n})")
}

/// **H117:** text presného druhu chyby siete pre záznam: číslo chyby jadra (alebo druh), fáza (pri nadväzovaní
/// spojenia / po ňom), spojenie z bazéna (znovu použité, mŕtve a zopakované na novom), pokusy a čas. `None` = nie je
/// to chyba siete.
pub fn popis_chyby_siete(
    e: &lyra_s3::Chyba,
    bazen: Option<orchidea_siet::bazen::PopisZlyhania>,
    pokusov: usize,
    ms: u128,
) -> Option<String> {
    use orchidea_siet::http::Chyba as H;
    let lyra_s3::Chyba::Siet { chyba, odoslane } = e else { return None };
    let druh = match chyba {
        H::Spojenie(e) | H::Tls(orchidea_siet::tls::Chyba::Spojenie(e)) => match e.raw_os_error() {
            Some(n) => meno_errno(n),
            None => format!("{:?}", e.kind()),
        },
        H::Tls(_) => "TLS".into(),
        H::Preklad(_) => "DNS".into(),
        H::Poskodena(_) => "koniec spojenia v hlavičke".into(),
        _ => druh_siete(chyba).into(),
    };
    let mut r =
        format!("{druh}, {}", if *odoslane { "po nadviazaní spojenia" } else { "pri nadväzovaní spojenia" });
    match bazen {
        Some(b) if b.znova => r += ", spojenie z bazéna",
        Some(b) if b.opakovane => r += ", mŕtve spojenie z bazéna – zopakované na novom",
        _ if *odoslane => r += ", nové spojenie",
        _ => {}
    }
    r += &format!(", pokusov {pokusov}, {ms} ms");
    Some(r)
}

impl<P: lyra_s3::Prenos> lyra_s3::Prenos for PrenosSOpakovanim<P> {
    fn posli(
        &mut self,
        metoda: orchidea_siet::http::Metoda,
        url: &orchidea_siet::http::Url,
        polia: &[(&str, &str)],
        telo: Option<&[u8]>,
    ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
        let mut odstupy = ODSTUPY_S3.iter();
        let od = Instant::now();
        let mut pokusov = 0;
        let mut hned = true;
        PODROBNOSTI_SIETE.with(|p| *p.borrow_mut() = None);
        loop {
            let _ = orchidea_siet::bazen::posledne_zlyhanie();
            pokusov += 1;
            match self.vnutri.posli(metoda, url, polia, telo) {
                Err(e) if opakovat_s3(metoda, &e) => {
                    // H117: idempotentná žiadosť po mŕtvom spojení – raz hneď a na novom spojení
                    let mrtve_po_odoslani = matches!(
                        &e,
                        lyra_s3::Chyba::Siet { chyba, odoslane: true } if mrtve_spojenie(chyba)
                    );
                    if mrtve_po_odoslani && std::mem::take(&mut hned) {
                        orchidea_siet::bazen::spolocny().zahod_kluc(&orchidea_siet::bazen::Kluc::z(url));
                        orchidea_siet::odolnost::zapocitaj_opakovanie();
                        continue;
                    }
                    let Some(&d) = odstupy.next() else {
                        return Err(self.zapis_podrobnosti(e, pokusov, od));
                    };
                    orchidea_siet::odolnost::zapocitaj_opakovanie();
                    (self.spi)(d);
                }
                Err(e) => return Err(self.zapis_podrobnosti(e, pokusov, od)),
                r => return r,
            }
        }
    }
}

impl<P> PrenosSOpakovanim<P> {
    /// H117: presný druh chyby siete do [`podrobnosti_siete`] (chyba sa vráti nezmenená).
    fn zapis_podrobnosti(&self, e: lyra_s3::Chyba, pokusov: usize, od: Instant) -> lyra_s3::Chyba {
        let b = orchidea_siet::bazen::posledne_zlyhanie();
        let p = popis_chyby_siete(&e, b, pokusov, od.elapsed().as_millis());
        PODROBNOSTI_SIETE.with(|x| *x.borrow_mut() = p);
        e
    }
}

/// Overovač servera pre `https://` (R435).
pub type Overovac = Box<dyn orchidea_siet::tls::Overovac + Send + Sync>;

/// Vytvorí klienta pre adresu servera z karty (v prevádzke `Klient::cez_siet`, v skúške skúšobný server);
/// overovač je `Some` pre `https://`.
pub type VytvorKlienta = Box<
    dyn Fn(&str, Option<Overovac>, Box<dyn UlozenieTokenov + Send>) -> Result<lyra_s3::Klient, lyra_s3::Chyba>
        + Send,
>;

/// Najskorší čas zo siete, ak KLÍČ nemá čas zostavenia (zostavenie mimo CI): 1. 11. 2026 0:00 UTC.
const NAJSKORSI_CAS_S: i64 = 1_793_491_200;
/// Ako dlho platí čas v overovači `https://` – potom nový klient s novým časom.
const OVERENIE_PLATI: Duration = Duration::from_secs(3600);
/// Najdlhšie čakanie na čas zo siete (SNTP procesu 1) pred prvým spojením `https://`.
const CAKANIE_NA_CAS: Duration = Duration::from_secs(30);

/// R435: čas na overenie servera (s od 1. 1. 1970) – len ak už hodiny nastavil čas zo siete: nie skorší než čas
/// zostavenia KLÍČA (`zostavene_s`, 0 = neznámy → 1. 11. 2026). Inak `None` – overovať sa nesmie.
pub fn cas_pre_overenie(teraz_s: i64, zostavene_s: i64) -> Option<i64> {
    let hranica = if zostavene_s > 0 { zostavene_s } else { NAJSKORSI_CAS_S };
    (teraz_s >= hranica).then_some(teraz_s)
}

/// Čas zo siete pre overenie; počká najviac [`CAKANIE_NA_CAS`] (proces 1 nastavuje hodiny po pripojení).
pub(crate) fn cakaj_na_cas() -> Option<i64> {
    let od = std::time::Instant::now();
    loop {
        let teraz = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        if let Some(t) = cas_pre_overenie(teraz, crate::aktualizacia::cas() as i64) {
            return Some(t);
        }
        if od.elapsed() >= CAKANIE_NA_CAS {
            return None;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Monotónny čas v ms – ten istý, aký dáva hostiteľ obrazovke párovania (`UdalostParovania::Cas`).
pub fn teraz_ms() -> u64 {
    (sys::monotonny_ns() / 1_000_000).max(0) as u64
}

// ------------------------------------------------------------------------- Moje zoznamy (služba sledovania)

/// Index knižnice servera S3 na spárovanie titulov zoznamov: po 15 min sa **doplní** (len nové – strany podľa
/// pridania, kým nepríde známa položka; A 7484329885 bod 4: nie všetky strany každých 15 min), celý znova po dni
/// (zmazané a premenované tituly).
const PLATNOST_INDEXU: Duration = Duration::from_secs(15 * 60);
const PLATNOST_CELEHO_INDEXU: Duration = Duration::from_secs(24 * 3600);
/// Tituly zoznamu, ktorého verzia (`updated_at` a počet zo služby) sa nezmenila, platia v pamäti deň – bez novej
/// požiadavky do služby (A 7484329885 bod 4); bez verzie (Obľúbené, Chcem vidieť, služba ju nedá) 15 min.
const PLATNOST_ZOZNAMU_S_VERZIOU: Duration = Duration::from_secs(24 * 3600);
/// Tituly zoznamu v pamäti a klient služby sledovania platia 15 min (A 7475778111: obnova ~15 min alebo pri otvorení).
const PLATNOST_ZOZNAMU: Duration = Duration::from_secs(15 * 60);
/// Najviac titulov jedného zoznamu (2 strany).
const NAJVIAC_V_ZOZNAME: usize = 1000;
/// Strana zoznamu služby (A 7475778111: `limit=500`).
const STRANA_ZOZNAMU: u32 = 500;
/// Najviac položiek indexu knižnice na druh (filmy, seriály) a veľkosť strany servera S3 pri indexe.
const NAJVIAC_INDEXU: usize = 10_000;
const STRANA_INDEXU: u32 = 200;
/// Tempo služby sledovania – najviac 2 požiadavky za sekundu (A 7475778111).
const ODSTUP_SLEDOVANIA: Duration = Duration::from_millis(500);
/// Obrázkový server TMDB (bezplatný) – plagáty titulov mimo knižnice; odkaz = predpona + `/súbor`, veľkosť
/// (`w154`, `w342`, `w500`) doplní [`adresa_tmdb`] podľa šírky karty.
const OBRAZKY_TMDB: &str = "https://image.tmdb.org/t/p";
/// Id titulu zo zoznamu, ktorý server S3 nemá (stlmená karta – neotvára sa).
const PREDPONA_MIMO_KNIZNICE: &str = "mimo-kniznice:";
/// Najviac zoznamov s titulmi v pamäti.
const NAJVIAC_ZOZNAMOV_V_PAMATI: usize = 8;

/// **H172 (bod 7):** id zoznamu servera S3 na obrazovke (karty Moje zoznamy, tituly zoznamu) – predpona odlíši
/// zoznamy servera od zoznamov služby sledovania (záloha pre starší server).
const PREDPONA_ZOZNAMU_SERVERA: &str = "s3-zoznam:";
/// **H190 D5:** karta Chcem vidieť, keď ho server ešte nemá (vytvorí ho pri prvom použití) – tituly prázdne.
const ID_CHCEM_VIDIET_SERVERA: &str = "s3-zoznam:chcem-vidieť";

/// **H172 (bod 4):** Obľúbené z ľavého menu – zoznam obľúbených servera (id zistí vlákno z `GET /me/lists`).
const ID_OBLUBENE_SERVERA: &str = "s3-zoznam:obľúbené";

/// **H172 (bod 7):** zoznamy servera S3 → karty Moje zoznamy: Obľúbené, Chcem vidieť (mená v jazyku rozhrania),
/// vlastné a zdieľané; synchronizované rozšírením servera = „prevzatý“ (meno služby nikde).
fn karty_zoznamov_servera(
    j: orchidea_tv::texty::Jazyk,
    z: &[lyra_s3::ZoznamServera],
) -> Vec<orchidea_tv::s3::ZoznamTitulov> {
    use lyra_s3::DruhZoznamuServera as D;
    use orchidea_tv::s3::{DruhZoznamu, ZoznamTitulov};
    let mut k = z
        .iter()
        .map(|x| {
            let (druh, meno) = match &x.druh {
                D::Oblubene => {
                    (DruhZoznamu::Oblubene, orchidea_tv::texty::text(j, "menu.oblubene").to_string())
                }
                D::ChcemVidiet => (
                    DruhZoznamu::ChcemVidiet,
                    orchidea_tv::texty::text(j, "s3.domov.chcem_vidiet").to_string(),
                ),
                _ => (DruhZoznamu::Vlastny, x.meno.clone().unwrap_or_else(|| x.id.clone())),
            };
            ZoznamTitulov {
                id: format!("{PREDPONA_ZOZNAMU_SERVERA}{}", x.id),
                meno,
                pocet: x.pocet,
                druh,
                prevzaty: x.prevzaty(),
                zdielany: !matches!(x.druh, D::Oblubene | D::ChcemVidiet) && x.zdielany(),
            }
        })
        .collect::<Vec<_>>();
    // H190 D5: Obľúbené a Chcem vidieť vždy (server ich vytvorí pri prvom použití) – zatiaľ prázdne s počtom 0
    let karta = |id: &str, druh, kluc| ZoznamTitulov {
        id: id.to_string(),
        meno: orchidea_tv::texty::text(j, kluc).to_string(),
        pocet: Some(0),
        druh,
        prevzaty: false,
        zdielany: false,
    };
    if !z.iter().any(|x| x.druh == D::ChcemVidiet) {
        k.insert(0, karta(ID_CHCEM_VIDIET_SERVERA, DruhZoznamu::ChcemVidiet, "s3.domov.chcem_vidiet"));
    }
    if !z.iter().any(|x| x.druh == D::Oblubene) {
        k.insert(0, karta(ID_OBLUBENE_SERVERA, DruhZoznamu::Oblubene, "menu.oblubene"));
    }
    k
}

/// Moje zoznamy: Obľúbené a Chcem vidieť zo služby sledovania (zbierky `/favorites`, `/watchlist` – len čítanie).
const ID_OBLUBENE: &str = "orchidea:oblubene";
const ID_CHCEM_VIDIET: &str = "orchidea:chcem-vidiet";

/// Karty Moje zoznamy: najprv Obľúbené a Chcem vidieť (ikona hviezdy a záložky – C), potom zoznamy služby.
fn zbierky_a_zoznamy(
    j: orchidea_tv::texty::Jazyk,
    z: Vec<lyra_pozrete::Zoznam>,
) -> Vec<orchidea_tv::s3::ZoznamTitulov> {
    use orchidea_tv::s3::{DruhZoznamu, ZoznamTitulov};
    let mut v = vec![
        ZoznamTitulov {
            id: ID_OBLUBENE.into(),
            meno: orchidea_tv::texty::text(j, "menu.oblubene").into(),
            druh: DruhZoznamu::Oblubene,
            ..Default::default()
        },
        ZoznamTitulov {
            id: ID_CHCEM_VIDIET.into(),
            meno: orchidea_tv::texty::text(j, "s3.domov.chcem_vidiet").into(),
            druh: DruhZoznamu::ChcemVidiet,
            ..Default::default()
        },
    ];
    v.extend(zoznamy_titulov(z));
    v
}

/// Zoznamy služby → karty obrazovky Moje zoznamy (C). Meno služby sa nikde nepíše; bez mena zoznamu jeho id.
fn zoznamy_titulov(z: Vec<lyra_pozrete::Zoznam>) -> Vec<orchidea_tv::s3::ZoznamTitulov> {
    z.into_iter()
        .map(|z| orchidea_tv::s3::ZoznamTitulov {
            meno: z.nazov.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| z.id.clone()),
            pocet: z.pocet,
            id: z.id,
            ..Default::default()
        })
        .collect()
}

// --------------------------------------------------------------- Filmy: žánre, náhodný výber, nastavenie

/// **H101 (nález kontroly 8):** žánre po chybe siete znova najskôr po tomto odstupe.
const ODSTUP_ZANROV: Duration = Duration::from_secs(30);

/// Náhodný výber podľa filtra: najviac toľko strán po 200 – nikdy celá knižnica na krabičku (A 7494294049).
const NAHODNY_STRAN: usize = 5;
/// Slot nastavenia knižnice (zoradenie a filtre – text obrazovky C) v `NASTAVENIA/S3/`; najviac 1 KiB.
const SLOT_KNIZNICA: &str = "KNIZNICA";
const NAJVIAC_NASTAVENIA_KNIZNICE: usize = 1024;

/// Náhodné číslo bez cudzej knižnice: čas (ns) a počítadlo cez SplitMix64 (Steele, Lea, Flood 2014).
fn nahodne_cislo() -> u64 {
    static POCITADLO: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let ns =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    zamiesaj(ns ^ POCITADLO.fetch_add(0x9e37_79b9_7f4a_7c15, std::sync::atomic::Ordering::Relaxed))
}

/// SplitMix64 – zamiešanie 64-bitového čísla.
fn zamiesaj(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Jednoduchý náhodný výber = filter len s druhom a krajinou pôvodu (H121 – krajinu filtruje krabička, index ju
/// pozná zo súhrnov); zoradenie, strana a kurzor sa nerátajú.
fn jednoduchy_nahodny(f: &lyra_s3::FilterPoloziek) -> bool {
    let holy = lyra_s3::FilterPoloziek {
        triedenie: None,
        poradie: None,
        limit: None,
        kurzor: None,
        druh: None,
        krajina: None,
        ..f.clone()
    };
    holy == lyra_s3::FilterPoloziek::default()
}

/// Jednoduchý náhodný výber z indexu knižnice (už v pamäti pre Moje zoznamy) – rovnomerne zo všetkých dostupných
/// titulov druhu (`None` = filmy aj seriály) a krajiny pôvodu, bez požiadavky na server.
fn nahodny_z_indexu(
    i: &IndexKniznice,
    druh: Option<&str>,
    krajina: Option<&str>,
    nahoda: u64,
) -> Option<String> {
    let mut ids: Vec<&str> = i
        .tituly
        .values()
        .flatten()
        .filter(|p| p.dostupne && druh.is_none_or(|d| p.druh.text() == d))
        .filter(|p| krajina.is_none_or(|k| lyra_s3::ziadosti::ma_krajinu(p, k)))
        .map(|p| p.id.as_str())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    (!ids.is_empty()).then(|| ids[(nahoda % ids.len() as u64) as usize].to_string())
}

/// **H154 (nález H151 d2):** počet dostupných filmov a seriálov v indexe knižnice (pomer druhov pre náhodný výber
/// z ľavého menu – mení sa pomaly, preto aj zo staršieho indexu).
fn pocty_druhov(i: &IndexKniznice) -> (usize, usize) {
    let pocet = |druh: &str| {
        let mut ids: Vec<&str> = i
            .tituly
            .values()
            .flatten()
            .filter(|p| p.dostupne && p.druh.text() == druh)
            .map(|p| p.id.as_str())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids.len()
    };
    (pocet("movie"), pocet("series"))
}

/// Náhodný dostupný titul podľa filtra: najviac [`NAHODNY_STRAN`] strán po 200 → (id, počet kandidátov). Bez
/// zoradenia vo filtri náhodné zoradenie z (názov, rok, pridané, hodnotenie) × (vzostupne, zostupne) – pri knižnici
/// väčšej ako 1000 titulov tak výber nie je vždy z toho istého začiatku abecedy **\[H\]** (server náhodné
/// zoradenie podľa protokolu nemá).
///
/// **H154 (nález H151 d2):** z ľavého menu (filmy aj seriály) najviac [`NAHODNY_STRAN`] strán **spolu** (H121 až
/// 2 × 5 – ~2× pomalší). `pomer` = (filmov, seriálov) z indexu knižnice v pamäti: druh sa vyberie náhodne podľa
/// neho (titul je tak zhruba rovnomerne z celej knižnice) a pýta sa len ten – druhý len vtedy, keď prvý nedá nič
/// (filter); server celkový počet nedáva. Bez indexu oba druhy striedavo (strana filmov, strana seriálov, …).
fn nahodny_titul(
    k: &mut lyra_s3::Klient,
    f: &lyra_s3::FilterPoloziek,
    nahoda: u64,
    pomer: Option<(usize, usize)>,
) -> Result<(Option<String>, usize), lyra_s3::Chyba> {
    const ZORADENIA: [&str; 4] = ["title", "year", "added", "rating"];
    let mut f = f.clone();
    f.limit = Some(200);
    f.kurzor = None;
    if f.triedenie.is_none() {
        f.triedenie = Some(ZORADENIA[(nahoda % 4) as usize].into());
        f.poradie = Some(if (nahoda >> 2) & 1 == 0 { "asc" } else { "desc" }.into());
    }
    // H121: z ľavého menu mimo Filmov a Seriálov (druh nie je) – filmy aj seriály, každý druh zvlášť (server
    // `kind` s viacerými hodnotami podľa opisu nemá; bez druhu by vrátil aj diely a sezóny **\[H\]**)
    let (druhy, podla_pomeru): (Vec<String>, bool) = match (f.druh.take(), pomer.filter(|(m, s)| m + s > 0)) {
        (Some(d), _) => (vec![d], false),
        (None, Some((filmov, serialov))) => {
            // H154: druh podľa pomeru titulov (iné bity náhody ako zoradenie)
            let film = zamiesaj(nahoda ^ 0x0154) % ((filmov + serialov) as u64) < filmov as u64;
            let d = if film { ["movie", "series"] } else { ["series", "movie"] };
            (d.map(String::from).to_vec(), true)
        }
        (None, None) => (vec!["movie".into(), "series".into()], false),
    };
    let mut kandidati = Vec::new();
    // (druh, kurzor ďalšej strany); `None` v kurzore = prvá strana
    let mut rad: Vec<(String, Option<String>)> = druhy.into_iter().map(|d| (d, None)).collect();
    let mut stran = 0;
    while stran < NAHODNY_STRAN && !rad.is_empty() {
        // podľa pomeru: len prvý druh, kým má strany; inak striedavo
        let i = if podla_pomeru { 0 } else { stran % rad.len() };
        f.druh = Some(rad[i].0.clone());
        f.kurzor = rad[i].1.take();
        let s = k.polozky(&f)?;
        stran += 1;
        kandidati.extend(s.polozky.into_iter().filter(|p| p.dostupne).map(|p| p.id));
        match s.dalsi_kurzor {
            Some(c) => rad[i].1 = Some(c),
            None => {
                rad.remove(i);
                // podľa pomeru: druhý druh len vtedy, keď prvý nedal nič
                if podla_pomeru && !kandidati.is_empty() {
                    break;
                }
            }
        }
    }
    let n = kandidati.len();
    if n == 0 {
        return Ok((None, 0));
    }
    Ok((Some(kandidati.swap_remove((zamiesaj(nahoda) % n as u64) as usize)), n))
}

// --------------------------------------------------------------- H172: Náhodný výber – zásobníky a pamäť videných

/// **H172:** zásobník kandidátov jedného filtra (`FiltreNahodneho::kluc_zasobnika`).
struct ZasobnikNahodneho {
    kluc: String,
    zber: lyra_s3::ZberKandidatov,
    od: Instant,
    /// filtre (krajiny filtruje vlákno – server ich nevie)
    filtre: orchidea_tv::s3::FiltreNahodneho,
}

/// **H172:** Náhodný výber vo vlákne S3 – zásobníky (najviac [`crate::s3_nahodny::NAJVIAC_ZASOBNIKOV`], RAM),
/// pamäť videných (z karty pri prvom použití), odklad zberu na pozadí po chybe.
struct NahodneVlakna {
    zasobniky: Vec<ZasobnikNahodneho>,
    videne: Option<crate::s3_nahodny::PamatVidenych>,
    videne_zmenene: bool,
    videne_zapisane: Option<Instant>,
    odklad: Option<Instant>,
    /// **H181 d3:** chýb zberu za sebou (odklad rastie – [`crate::s3_nahodny::odklad_po_chybe`])
    chyb_za_sebou: u32,
    /// **H181 D2:** kľúč zásobníka, z ktorého sú návrhy na obrazovke (vopred ho nezahodí)
    na_obrazovke: Option<String>,
    /// **H181 D1:** pokoj pred krokom zberu na pozadí ([`crate::s3_nahodny::POKOJ_ZBERU`])
    pokoj: Duration,
    /// **H181 D1:** zber čaká pre teplo – riadok do záznamu raz, kým krabička nevychladne
    v_teple: bool,
    /// **H181 D1:** koniec posledného príkazu relácie (pokoj sa počíta od neho aj od jeho začiatku)
    prikaz_hotovy: Option<Instant>,
}

impl Default for NahodneVlakna {
    fn default() -> Self {
        NahodneVlakna {
            zasobniky: Vec::new(),
            videne: None,
            videne_zmenene: false,
            videne_zapisane: None,
            odklad: None,
            chyb_za_sebou: 0,
            na_obrazovke: None,
            pokoj: crate::s3_nahodny::POKOJ_ZBERU,
            v_teple: false,
            prikaz_hotovy: None,
        }
    }
}

impl NahodneVlakna {
    /// **H181 d15:** iný server (adresa, odhlásenie a nové párovanie) – zásobníky a odklad preč (id titulov a kurzory
    /// patria starému serveru); pamäť videných ostáva.
    fn zabudni_zasobniky(&mut self) {
        self.zasobniky.clear();
        self.na_obrazovke = None;
        self.odklad = None;
        self.chyb_za_sebou = 0;
    }

    /// **H181 d3:** chyba zberu (odpoveď aj pozadie) – odklad podľa `Retry-After`, inak rastúci po chybách za sebou.
    fn chyba_zberu(&mut self, e: &lyra_s3::Chyba) -> Duration {
        self.chyb_za_sebou = self.chyb_za_sebou.saturating_add(1);
        let po = e.opakovat_po().unwrap_or_else(|| crate::s3_nahodny::odklad_po_chybe(self.chyb_za_sebou));
        self.odklad = Some(Instant::now() + po);
        po
    }
}

/// **H181 D1:** prečo zber na pozadí teraz nejde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BrzdaZberu {
    /// nie je čo zbierať alebo hrá film – čaká sa na príkaz (bez budenia)
    Nic,
    /// krabička je teplá – znova o [`crate::s3_nahodny::TEPLO_ZNOVA`]
    Teplo,
    /// pokoj alebo odklad po chybe – znova o tento čas
    Cakaj(Duration),
}

/// Sekundy od 1970 (hodiny systému; pred SNTP 1970 – pamäť videných potom len v rámci behu).
fn teraz_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// **H172:** pamäť videných návrhov z karty (slot v pamäti S3); chyba alebo nič = prázdna.
fn nacitaj_videne<M: MiestoS3 + ?Sized>(m: &M) -> crate::s3_nahodny::PamatVidenych {
    use crate::s3_nahodny::{NAJVIAC_BAJTOV_VIDENYCH, PamatVidenych, SLOT_VIDENYCH};
    let b = m
        .otvor_pamat()
        .and_then(|o| citaj_slot_najviac(o.priecinok(), SLOT_VIDENYCH, NAJVIAC_BAJTOV_VIDENYCH));
    match b {
        Ok(Some(b)) => PamatVidenych::z_textu(&String::from_utf8_lossy(&b)),
        _ => PamatVidenych::default(),
    }
}

/// **H172:** zapíše pamäť videných návrhov na kartu.
fn uloz_videne<M: MiestoS3 + ?Sized>(m: &M, t: &str) -> io::Result<()> {
    use crate::s3_nahodny::{NAJVIAC_BAJTOV_VIDENYCH, SLOT_VIDENYCH};
    let o = m.otvor_pamat()?;
    zapis_slot_najviac(o.priecinok(), SLOT_VIDENYCH, t.as_bytes(), NAJVIAC_BAJTOV_VIDENYCH).map(|_| ())
}

impl<M: MiestoS3 + Clone + Send + 'static> VlaknoS3<M> {
    /// **H172:** zásobník filtra `f` (platný v RAM, inak nový zber); chyba filtra (priveľa kombinácií, neplatná
    /// hodnota) → stav pre obrazovku.
    fn zasobnik_nahodneho(
        &mut self,
        f: &orchidea_tv::s3::FiltreNahodneho,
    ) -> Result<ZasobnikNahodneho, orchidea_tv::s3::StavNahodneho> {
        use crate::s3_nahodny::{NAJVIAC_ZASOBNIKOV, PLATNOST_ZASOBNIKA};
        let kluc = f.kluc_zasobnika();
        self.nahodne.zasobniky.retain(|z| z.od.elapsed() < PLATNOST_ZASOBNIKA);
        if let Some(i) = self.nahodne.zasobniky.iter().position(|z| z.kluc == kluc) {
            return Ok(self.nahodne.zasobniky.remove(i));
        }
        let zber = lyra_s3::ZberKandidatov::novy(&f.hodnoty(), nahodne_cislo()).map_err(|e| match e {
            lyra_s3::ChybaKandidatov::PrilisVelaKombinacii { .. } => {
                orchidea_tv::s3::StavNahodneho::PrilisVela
            }
            lyra_s3::ChybaKandidatov::NeplatnaHodnota(_) => orchidea_tv::s3::StavNahodneho::Nic,
        })?;
        while self.nahodne.zasobniky.len() >= NAJVIAC_ZASOBNIKOV {
            self.nahodne.zasobniky.remove(0);
        }
        Ok(ZasobnikNahodneho { kluc, zber, od: Instant::now(), filtre: f.clone() })
    }

    /// **H172:** kandidáti zásobníka po filtri krajiny (server ho nevie – krajiny zo súhrnov, keď sú).
    fn kandidati_nahodneho(z: &ZasobnikNahodneho) -> Vec<&lyra_s3::SuhrnPolozky> {
        z.zber
            .kandidati()
            .iter()
            .filter(|p| {
                z.filtre.krajiny.is_empty()
                    || z.filtre.krajiny.iter().any(|k| lyra_s3::ziadosti::ma_krajinu(p, k))
            })
            .collect()
    }

    /// **H172 (body 3e, 3g):** návrhy náhodného výberu – zásobník z RAM (hneď), inak zber po prvú stranu s kandidátmi;
    /// výber `pocet` titulov bez videných za 7 dní a bez tých na obrazovke → [`SpravaS3::NahodneNavrhy`].
    fn nahodne_navrhy(&mut self, f: &orchidea_tv::s3::FiltreNahodneho, vynechat: &[String]) {
        use crate::s3_nahodny::{NAJVIAC_KROKOV_PRED_ODPOVEDOU, OKNO_VIDENYCH, popis_filtra};
        let od = Instant::now();
        let kluc = f.kluc_zasobnika();
        let popis = popis_filtra(f);
        let mut z = match self.zasobnik_nahodneho(f) {
            Ok(z) => z,
            Err(stav) => {
                (self.posli)(SpravaS3::Zaznam(format!("S3: náhodný výber – {popis} · filter: {stav:?}")));
                return (self.posli)(SpravaS3::NahodneStav { kluc, stav });
            }
        };
        let stran_pred = z.zber.stran();
        let mut chyba = None;
        for _ in 0..NAJVIAC_KROKOV_PRED_ODPOVEDOU {
            if z.zber.hotovo() || (z.zber.stran() > 0 && !Self::kandidati_nahodneho(&z).is_empty()) {
                break;
            }
            let Some(k) = self.klient() else {
                chyba = Some("bez spojenia".to_string());
                break;
            };
            match k.zber_krok(&mut z.zber) {
                Ok(_) => {}
                Err(e) => {
                    chyba = Some(druh_chyby(&e).to_string());
                    // H181 d3: odklad zberu na pozadí aj pri chybe siete (nielen pri `Retry-After`)
                    let _ = self.nahodne.chyba_zberu(&e);
                    break;
                }
            }
        }
        let zdroj = if stran_pred > 0 { "RAM" } else { "server" };
        let teraz = teraz_s();
        if self.nahodne.videne.is_none() {
            self.nahodne.videne = Some(nacitaj_videne(&self.m));
        }
        let videne = self.nahodne.videne.clone().unwrap_or_default();
        let kandidati: Vec<lyra_s3::SuhrnPolozky> =
            Self::kandidati_nahodneho(&z).into_iter().cloned().collect();
        let nevidenych = kandidati
            .iter()
            .filter(|p| videne.vek(&p.id, teraz).is_none_or(|v| v >= OKNO_VIDENYCH.as_secs()))
            .count();
        let nahoda = nahodne_cislo();
        let mut vyber = lyra_s3::vyber_navrhy(
            &kandidati,
            usize::from(f.pocet),
            OKNO_VIDENYCH.as_secs(),
            nahoda,
            &|id| videne.vek(id, teraz),
            &|id| vynechat.iter().any(|x| x == id),
        );
        // malá knižnica: okrem titulov na obrazovke nič – radšej tie isté ako „nič sa nenašlo“
        if vyber.is_empty() {
            vyber = lyra_s3::vyber_navrhy(
                &kandidati,
                usize::from(f.pocet),
                OKNO_VIDENYCH.as_secs(),
                nahoda,
                &|id| videne.vek(id, teraz),
                &|_| false,
            );
        }
        let tituly: Vec<lyra_s3::SuhrnPolozky> = vyber.iter().map(|&i| kandidati[i].clone()).collect();
        let opakuju_sa =
            tituly.iter().any(|t| videne.vek(&t.id, teraz).is_some_and(|v| v < OKNO_VIDENYCH.as_secs()));
        (self.posli)(SpravaS3::Zaznam(format!(
            "S3: náhodný výber – {popis} · kombinácií {} · zásobník {zdroj} · kandidátov {} (nevidených {nevidenych}) \
             · návrhov {} · za {} ms (strán {}{}){}",
            z.zber.kombinacii(),
            kandidati.len(),
            tituly.len(),
            od.elapsed().as_millis(),
            z.zber.stran(),
            if z.zber.hotovo() { ", hotovo" } else { "" },
            chyba.as_deref().map(|c| format!(" · chyba ({c})")).unwrap_or_default()
        )));
        if chyba.is_none() && z.zber.stran() > stran_pred {
            self.nahodne.chyb_za_sebou = 0;
        }
        let sprava = if !tituly.is_empty() {
            if let Some(p) = self.nahodne.videne.as_mut() {
                p.zapamataj(tituly.iter().map(|t| t.id.as_str()), teraz);
                self.nahodne.videne_zmenene = true;
            }
            self.nahodne.na_obrazovke = Some(kluc.clone());
            SpravaS3::NahodneNavrhy { kluc, tituly, z_kolkych: kandidati.len(), opakuju_sa }
        } else if chyba.is_some() && kandidati.is_empty() {
            SpravaS3::NahodneStav { kluc, stav: orchidea_tv::s3::StavNahodneho::Chyba }
        } else {
            SpravaS3::NahodneStav { kluc, stav: orchidea_tv::s3::StavNahodneho::Nic }
        };
        self.nahodne.zasobniky.push(z);
        (self.posli)(sprava);
        self.uloz_videne_nahodneho(false);
    }

    /// **H172:** zásobník filtra vopred – len vznikne (strany dopĺňa [`Self::zber_na_pozadi`], najnovší prvý).
    /// **H181 D2:** nedokončené zásobníky iných filtrov (medzistavy pri zaškrtávaní) preč – okrem toho, z ktorého
    /// sú návrhy na obrazovke; hotové ostávajú (návrat k filtru bez servera).
    fn nahodne_vopred(&mut self, f: &orchidea_tv::s3::FiltreNahodneho) {
        let kluc = f.kluc_zasobnika();
        let na = self.nahodne.na_obrazovke.clone();
        self.nahodne
            .zasobniky
            .retain(|z| z.zber.hotovo() || z.kluc == kluc || na.as_deref() == Some(z.kluc.as_str()));
        if let Ok(z) = self.zasobnik_nahodneho(f) {
            self.nahodne.zasobniky.push(z);
        }
    }

    /// **H172:** pamäť videných na kartu – pri zmene, najviac raz za [`crate::s3_nahodny::ZAPIS_VIDENYCH_PO`]
    /// (`hned` = bez čakania).
    fn uloz_videne_nahodneho(&mut self, hned: bool) {
        let n = &mut self.nahodne;
        if !n.videne_zmenene
            || (!hned
                && n.videne_zapisane.is_some_and(|t| t.elapsed() < crate::s3_nahodny::ZAPIS_VIDENYCH_PO))
        {
            return;
        }
        let Some(t) = n.videne.as_ref().map(|p| p.na_text(teraz_s())) else { return };
        n.videne_zapisane = Some(Instant::now());
        match uloz_videne(&self.m, &t) {
            Ok(()) => self.nahodne.videne_zmenene = false,
            Err(e) => (self.posli)(SpravaS3::Zaznam(format!(
                "S3: náhodný výber – pamäť videných sa neuložila ({:?})",
                e.kind()
            ))),
        }
    }

    /// **H181 D1:** smie teraz krok zberu na pozadí? Nehrá žiadny film (ani IPTV či LÝRA), je čo zbierať, krabička
    /// nie je teplá, neplatí odklad po chybe a od posledného príkazu relácie aj klávesu ovládača ubehol pokoj
    /// [`crate::s3_nahodny::POKOJ_ZBERU`].
    fn podmienky_zberu(&self) -> Result<(), BrzdaZberu> {
        use crate::s3_nahodny::PLATNOST_ZASOBNIKA;
        if self.film.is_some() || (self.hra_film)() {
            return Err(BrzdaZberu::Nic);
        }
        if !self.nahodne.zasobniky.iter().any(|z| !z.zber.hotovo() && z.od.elapsed() < PLATNOST_ZASOBNIKA) {
            return Err(BrzdaZberu::Nic);
        }
        if (self.teplo)() {
            return Err(BrzdaZberu::Teplo);
        }
        let teraz = Instant::now();
        if let Some(t) = self.nahodne.odklad.filter(|&t| teraz < t) {
            return Err(BrzdaZberu::Cakaj(t - teraz));
        }
        // H190 D6: detail na obrazovke – vlastník číta a stlačí Prehrať; znova po pokoji
        if (self.detail_otvoreny)() {
            return Err(BrzdaZberu::Cakaj(self.nahodne.pokoj));
        }
        let od_prikazu = self
            .posledny_prikaz
            .into_iter()
            .chain(self.nahodne.prikaz_hotovy)
            .max()
            .map(|t| teraz.saturating_duration_since(t));
        let pokoj = match (od_prikazu, (self.pokoj_klaves)()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        match pokoj {
            Some(p) if p < self.nahodne.pokoj => Err(BrzdaZberu::Cakaj(self.nahodne.pokoj - p)),
            _ => Ok(()),
        }
    }

    /// **H181 D1:** o koľko zobudiť čakajúce vlákno na krok zberu (`None` = nebudiť – čaká sa na príkaz).
    fn budenie_zberu(&self) -> Option<Duration> {
        const NAJMENEJ: Duration = Duration::from_millis(50);
        match self.podmienky_zberu() {
            Ok(()) => Some(NAJMENEJ),
            Err(BrzdaZberu::Nic) => None,
            Err(BrzdaZberu::Teplo) => Some(crate::s3_nahodny::TEPLO_ZNOVA),
            Err(BrzdaZberu::Cakaj(d)) => Some(d.max(NAJMENEJ)),
        }
    }

    /// **H172:** jeden krok zberu na pozadí (vlákno nemá iný príkaz): **najnovší** nedokončený zásobník (H181 D2),
    /// menšia strana ([`crate::s3_nahodny::STRANA_NA_POZADI`]), len keď to dovolia [`Self::podmienky_zberu`] (H181
    /// D1 – film, teplo, pokoj, odklad); `true` = krok bol (slučka hneď pozrie príkazy). Inak zapíše čakajúcu pamäť
    /// videných.
    fn zber_na_pozadi(&mut self) -> bool {
        use crate::s3_nahodny::{PLATNOST_ZASOBNIKA, STRANA_NA_POZADI};
        match self.podmienky_zberu() {
            Ok(()) => self.nahodne.v_teple = false,
            Err(b) => {
                if b == BrzdaZberu::Teplo && !self.nahodne.v_teple {
                    self.nahodne.v_teple = true;
                    (self.posli)(SpravaS3::Zaznam(
                        "S3: náhodný výber – zber na pozadí čaká, krabička je teplá".into(),
                    ));
                }
                self.uloz_videne_nahodneho(false);
                return false;
            }
        }
        let Some(i) = self
            .nahodne
            .zasobniky
            .iter()
            .rposition(|z| !z.zber.hotovo() && z.od.elapsed() < PLATNOST_ZASOBNIKA)
        else {
            self.uloz_videne_nahodneho(false);
            return false;
        };
        let mut z = self.nahodne.zasobniky.remove(i);
        let od = Instant::now();
        let vysledok = match self.klient() {
            Some(k) => k.zber_krok_strana(&mut z.zber, STRANA_NA_POZADI).map(|_| ()),
            None => Err(lyra_s3::Chyba::Nesparovane),
        };
        if let Err(e) = vysledok {
            let po = self.nahodne.chyba_zberu(&e);
            (self.posli)(SpravaS3::Zaznam(format!(
                "S3: náhodný výber – zber na pozadí: chyba ({}), odklad {} s",
                druh_chyby(&e),
                po.as_secs()
            )));
        } else {
            self.nahodne.chyb_za_sebou = 0;
            if z.zber.hotovo() {
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: náhodný výber – zásobník hotový: kandidátov {}, strán {}, vyradených kombinácií {} \
                     (posledná strana za {} ms)",
                    z.zber.kandidati().len(),
                    z.zber.stran(),
                    z.zber.vyradenych(),
                    od.elapsed().as_millis()
                )));
            }
        }
        self.nahodne.zasobniky.insert(i, z);
        true
    }
}

/// Uloží nastavenie knižnice (text obrazovky C – zoradenie a filtre) do priečinka S3 na karte (od H76
/// `ORCHIDEA/NASTAVENIA/S3/`) slot `KNIZNICA` (dva sloty + CRC ako ostatné nastavenia).
pub fn uloz_nastavenie_kniznice<M: MiestoS3 + ?Sized>(m: &M, t: &str) -> io::Result<()> {
    if t.len() > NAJVIAC_NASTAVENIA_KNIZNICE {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "nastavenie knižnice je dlhé"));
    }
    let ot = m.otvor()?;
    zapis_slot_najviac(ot.priecinok(), SLOT_KNIZNICA, t.as_bytes(), NAJVIAC_NASTAVENIA_KNIZNICE).map(|_| ())
}

/// Nastavenie knižnice z karty (`None` = nie je, je poškodené alebo sa nedá čítať) – skúšky (vlákno od H101 číta
/// [`citaj_nastavenie_kniznice`]).
#[cfg(test)]
pub fn nacitaj_nastavenie_kniznice<M: MiestoS3 + ?Sized>(m: &M) -> Option<String> {
    citaj_nastavenie_kniznice(m).ok().flatten()
}

/// **H101 (nález kontroly 6):** nastavenie knižnice z karty – `Ok(None)` = nie je (alebo poškodené), `Err` = karta
/// sa nedá čítať (oddiel, súbor slotu). Chyba sa nesmie brať ako prázdne nastavenie: zlúčenie a zápis by zmazali
/// nastavenie druhej záložky.
pub fn citaj_nastavenie_kniznice<M: MiestoS3 + ?Sized>(m: &M) -> io::Result<Option<String>> {
    let ot = m.otvor()?;
    let b = citaj_slot_najviac(ot.priecinok(), SLOT_KNIZNICA, NAJVIAC_NASTAVENIA_KNIZNICE)?;
    Ok(b.and_then(|b| String::from_utf8(b).ok()))
}

/// **H121:** kľúč riadku filtrov náhodného výberu v slote `KNIZNICA` (vedľa `filmy`, `serialy`).
const KLUC_NAHODNEHO: &str = "nahodny";

/// **H95:** kľúč záložky v nastavení knižníc (Filmy a Seriály zvlášť – C `nastavenie_kniznice`); Hľadať nemá.
fn kluc_zalozky(z: orchidea_tv::s3::Zalozka) -> Option<&'static str> {
    match z {
        orchidea_tv::s3::Zalozka::Filmy => Some("filmy"),
        orchidea_tv::s3::Zalozka::Serialy => Some("serialy"),
        _ => None,
    }
}

/// **H95:** nastavenie záložky `kluc` z textu slotu `KNIZNICA` (riadky `<záložka> <text C>`; text C nemá konce
/// riadkov – riadiace znaky kóduje `%XX`).
fn nastavenie_zalozky<'a>(text: &'a str, kluc: &str) -> Option<&'a str> {
    text.lines().find_map(|r| r.split_once(' ').filter(|(k, _)| *k == kluc).map(|(_, t)| t.trim()))
}

/// **H95:** zlúči riadky `nove` do nastavenia knižníc `stare` – riadok záložky nahradí jej starý, ostatné ostanú
/// v poradí; prázdne a poškodené riadky (bez medzery) preč.
pub fn zluc_nastavenie_kniznice(stare: &str, nove: &str) -> String {
    let mut riadky: Vec<(&str, &str)> =
        stare.lines().filter_map(|r| r.split_once(' ')).filter(|(k, _)| !k.is_empty()).collect();
    for (k, t) in nove.lines().filter_map(|r| r.split_once(' ')).filter(|(k, _)| !k.is_empty()) {
        match riadky.iter_mut().find(|(x, _)| *x == k) {
            Some(r) => r.1 = t,
            None => riadky.push((k, t)),
        }
    }
    riadky.iter().map(|(k, t)| format!("{k} {}\n", t.trim())).collect()
}

/// Druh chyby služby sledovania do záznamu – nikdy adresa ani token.
fn druh_chyby_sledovania(e: &lyra_pozrete::Chyba) -> String {
    use lyra_pozrete::Chyba as C;
    match e {
        C::Adresa(_) => "adresa".into(),
        C::Token => "token".into(),
        C::Vstup(_) => "vstup".into(),
        C::Siet { .. } => "sieť".into(),
        C::Server(p) => format!("stav {}", p.stav),
        C::Odpoved(_) => "odpoveď".into(),
        C::Odlozene(d) => format!("odstup {} s", d.as_secs()),
        C::Ulozenie(_) => "karta".into(),
    }
}

/// Kľúč názvu na spárovanie: malé písmená bez diakritiky, len písmená a číslice oddelené jednou medzerou.
fn kluc_nazvu(t: &str) -> String {
    let t = lyra_iptv::bez_diakritiky(t);
    let mut v = String::with_capacity(t.len());
    for slovo in t.split(|c: char| !c.is_alphanumeric()).filter(|s| !s.is_empty()) {
        if !v.is_empty() {
            v.push(' ');
        }
        v.push_str(slovo);
    }
    v
}

/// Knižnica servera S3 (filmy a seriály) na spárovanie titulov zo služby sledovania. Server S3 v zozname
/// položiek externé id (TMDB, IMDb) nedáva, preto sa páruje **podľa názvu a roku** – aj pôvodného názvu, rok
/// presne, inak ±1 (databázy sa v roku niekedy líšia) **\[H\]**. Keď záznam „S3: detail – polia“ ukáže externé
/// id servera, párovanie sa spresní.
#[derive(Default)]
struct IndexKniznice {
    /// (seriál?, kľúč názvu) → položky servera
    tituly: std::collections::HashMap<(bool, String), Vec<lyra_s3::SuhrnPolozky>>,
    /// id položiek v indexe (doplnenie končí pri prvej známej)
    zname: std::collections::HashSet<String>,
}

impl IndexKniznice {
    /// Všetky filmy a seriály servera po stranách; zlyhanie → `None` (tituly zoznamu potom všetky stlmené).
    fn zo_servera(k: &mut lyra_s3::Klient) -> Option<IndexKniznice> {
        let mut i = IndexKniznice::default();
        for druh in ["movie", "series"] {
            let (mut kurzor, mut n) = (None, 0);
            loop {
                let f = lyra_s3::FilterPoloziek {
                    druh: Some(druh.into()),
                    limit: Some(STRANA_INDEXU),
                    kurzor,
                    ..Default::default()
                };
                let s = k.polozky(&f).ok()?;
                n += s.polozky.len();
                for p in s.polozky {
                    i.pridaj(p);
                }
                match s.dalsi_kurzor {
                    Some(c) if n < NAJVIAC_INDEXU => kurzor = Some(c),
                    _ => break,
                }
            }
        }
        Some(i)
    }

    /// Doplní len nové filmy a seriály: strany podľa pridania (najnovšie prvé), kým strana nemá známu položku.
    /// Vráti počet nových; zlyhanie → `None` (index ostane, ako bol).
    fn doplni(&mut self, k: &mut lyra_s3::Klient) -> Option<usize> {
        let pred = self.zname.len();
        for druh in ["movie", "series"] {
            let (mut kurzor, mut n) = (None, 0);
            loop {
                let f = lyra_s3::FilterPoloziek {
                    druh: Some(druh.into()),
                    triedenie: Some("added".into()),
                    poradie: Some("desc".into()),
                    limit: Some(STRANA_INDEXU),
                    kurzor,
                    ..Default::default()
                };
                let s = k.polozky(&f).ok()?;
                n += s.polozky.len();
                let znama = s.polozky.iter().any(|p| self.zname.contains(&p.id));
                for p in s.polozky {
                    self.pridaj(p);
                }
                match s.dalsi_kurzor {
                    Some(c) if !znama && n < NAJVIAC_INDEXU => kurzor = Some(c),
                    _ => break,
                }
            }
        }
        Some(self.zname.len() - pred)
    }

    fn pridaj(&mut self, p: lyra_s3::SuhrnPolozky) {
        self.zname.insert(p.id.clone());
        let serial = match p.druh {
            lyra_s3::DruhPolozky::Film => false,
            lyra_s3::DruhPolozky::Serial => true,
            _ => return,
        };
        let mut kluce = vec![kluc_nazvu(&p.nazov)];
        if let Some(k) = p.povodny_nazov.as_deref().map(kluc_nazvu)
            && !kluce.contains(&k)
        {
            kluce.push(k);
        }
        for k in kluce.into_iter().filter(|k| !k.is_empty()) {
            // tá istá položka druhý raz (strany sa môžu prekryť) nerobí názov nejednoznačným
            let v = self.tituly.entry((serial, k)).or_default();
            if !v.iter().any(|x| x.id == p.id) {
                v.push(p.clone());
            }
        }
    }

    /// Položka servera pre titul zoznamu: rovnaký druh a názov (alebo pôvodný); rok presne, inak ±1; bez roku
    /// (na ktorejkoľvek strane) len jednoznačný názov.
    fn najdi(&self, t: &lyra_pozrete::Polozka) -> Option<&lyra_s3::SuhrnPolozky> {
        let serial = match t.druh {
            Some(lyra_pozrete::DruhMedia::Film) => false,
            Some(lyra_pozrete::DruhMedia::Serial) => true,
            _ => return None,
        };
        for nazov in [t.nazov.as_deref(), t.povodny_nazov.as_deref()].into_iter().flatten() {
            let Some(v) = self.tituly.get(&(serial, kluc_nazvu(nazov))) else { continue };
            let jediny = if v.len() == 1 { v.first() } else { None };
            let najdeny = match t.rok {
                Some(r) => v
                    .iter()
                    .find(|p| p.rok == Some(r))
                    .or_else(|| v.iter().find(|p| p.rok.is_some_and(|x| x.abs_diff(r) == 1)))
                    .or_else(|| jediny.filter(|p| p.rok.is_none())),
                None => jediny,
            };
            if najdeny.is_some() {
                return najdeny;
            }
        }
        None
    }
}

/// Tituly zoznamu v pamäti vlákna.
struct TitulyVPamati {
    od: Instant,
    /// verzia zoznamu pri načítaní ([`verzia_zoznamu`]); `None` = služba ju nedala
    verzia: Option<String>,
    polozky: Vec<lyra_s3::SuhrnPolozky>,
}

impl TitulyVPamati {
    /// Platia ešte? Rovnaká verzia zo služby → deň, inak 15 min.
    fn platne(&self, verzia: Option<&str>) -> bool {
        match (self.verzia.as_deref(), verzia) {
            (Some(a), Some(b)) if a == b => self.od.elapsed() < PLATNOST_ZOZNAMU_S_VERZIOU,
            (Some(_), Some(_)) => false,
            _ => self.od.elapsed() < PLATNOST_ZOZNAMU,
        }
    }
}

/// Verzia zoznamu služby: čas zmeny (`updated_at`) a počet titulov **\[H\]** – služba podobná Trakt `updated_at`
/// posiela; bez neho `None` (tituly potom platia 15 min).
fn verzia_zoznamu(z: &lyra_pozrete::Zoznam) -> Option<String> {
    let surovy = match &z.surovy {
        orchidea_media::json::Json::Objekt(_) => z.surovy.kluc("list").unwrap_or(&z.surovy),
        _ => return None,
    };
    match surovy.kluc("updated_at") {
        Some(orchidea_media::json::Json::Text(t)) if !t.trim().is_empty() => {
            Some(format!("{t}|{}", z.pocet.map_or(String::new(), |p| p.to_string())))
        }
        _ => None,
    }
}

/// Tituly zoznamu → položky knižnice: spárované z knižnice servera (dajú sa prehrať), ostatné stlmené.
fn polozky_zo_zoznamu(
    zoznam: &str,
    tituly: &[lyra_pozrete::Polozka],
    index: &IndexKniznice,
) -> Vec<lyra_s3::SuhrnPolozky> {
    tituly
        .iter()
        .enumerate()
        .map(|(i, t)| match index.najdi(t) {
            Some(p) => p.clone(),
            None => titul_mimo_kniznice(zoznam, i, t),
        })
        .collect()
}

/// Titul, ktorý server S3 nemá: stlmená karta s plagátom TMDB. Id je jedinečné aj medzi zoznamami (TMDB, IMDb,
/// inak zoznam a poradie) – plagát nedorazí na cudziu kartu.
fn titul_mimo_kniznice(zoznam: &str, i: usize, t: &lyra_pozrete::Polozka) -> lyra_s3::SuhrnPolozky {
    use lyra_pozrete::DruhMedia as M;
    use lyra_s3::DruhPolozky as D;
    let druh = match t.druh {
        Some(M::Serial) => D::Serial,
        Some(M::Sezona) => D::Sezona,
        Some(M::Diel) => D::Diel,
        _ => D::Film,
    };
    let kluc = match (t.ids.tmdb, t.ids.imdb.as_deref()) {
        (Some(x), _) => format!("tmdb-{}-{x}", druh.text()),
        (None, Some(x)) => format!("imdb-{x}"),
        _ => format!("{zoznam}-{i}"),
    };
    lyra_s3::SuhrnPolozky {
        id: format!("{PREDPONA_MIMO_KNIZNICE}{kluc}"),
        druh,
        nazov: t.nazov.clone().or_else(|| t.povodny_nazov.clone()).unwrap_or_default(),
        povodny_nazov: t.povodny_nazov.clone(),
        rok: t.rok,
        popis: t.popis.clone(),
        hodnotenie: None,
        obrazky: lyra_s3::Obrazky { plagat: t.plagat.as_deref().and_then(plagat_tmdb), ..Default::default() },
        dostupne: false,
        odznaky: Vec::new(),
        krajiny: Vec::new(),
        zamknute: false,
        serial_id: None,
        serial_nazov: None,
        cislo_sezony: t.sezona.or(t.diel.as_ref().and_then(|d| d.sezona)),
        cislo_dielu: t.diel.as_ref().and_then(|d| d.cislo),
        cislo_dielu_do: None,
        pocet_verzii: None,
        pouzivatel: Default::default(),
    }
}

/// H60: kľúč plagátu titulu mimo knižnice z jeho id ([`titul_mimo_kniznice`]): TMDB filmu alebo seriálu, inak IMDb
/// (register titulov ho preloží na TMDB, ak ho pozná). Sezóna a diel nie (iný plagát).
fn kluc_plagatu_mimo_kniznice(id: &str) -> Option<String> {
    let k = id.strip_prefix(PREDPONA_MIMO_KNIZNICE)?;
    if let Some(x) = k.strip_prefix("tmdb-movie-") {
        return crate::plagaty::titul_tmdb(false, x);
    }
    if let Some(x) = k.strip_prefix("tmdb-series-") {
        return crate::plagaty::titul_tmdb(true, x);
    }
    k.strip_prefix("imdb-")
        .filter(|x| crate::plagaty::titul_imdb(x).is_some())
        .and_then(crate::register_titulov::kluc_plagatu_imdb)
}

/// H60: záznam registra titulov z titulu zoznamu a jeho spárovanej položky S3 (len film a seriál s TMDB alebo
/// IMDb). Cesta plagátu S3 bez podpisu – plagát S3 sa zdieľa len vtedy, keď je to tento obrázok.
fn zaznam_registra(
    t: &lyra_pozrete::Polozka,
    s3: Option<&lyra_s3::SuhrnPolozky>,
    dnes: u64,
) -> Option<crate::register_titulov::Titul> {
    let serial = match t.druh {
        Some(lyra_pozrete::DruhMedia::Film) => false,
        Some(lyra_pozrete::DruhMedia::Serial) => true,
        _ => return None,
    };
    Some(crate::register_titulov::Titul {
        tmdb: t.ids.tmdb.filter(|&x| x > 0).map(|x| (serial, x)),
        imdb: t.ids.imdb.clone().filter(|i| crate::plagaty::titul_imdb(i).is_some()),
        s3: s3.map(|p| p.id.clone()),
        s3_plagat: s3
            .and_then(|p| p.obrazky.plagat.as_deref())
            .map(|o| o.split('?').next().unwrap_or(o).to_string()),
        sledovanie: t.ids.id.clone().or_else(|| t.ids.trakt.map(|x| x.to_string())),
        nazov: t.nazov.clone().or_else(|| t.povodny_nazov.clone()).unwrap_or_default(),
        rok: t.rok,
        videne: dnes,
        // H64: výber plagátu podľa jazyka a pôvodný jazyk zapisuje služba plagátov (párovanie ich nemení)
        ..Default::default()
    })
}

/// Plagát titulu mimo knižnice: cesta TMDB (`/abc.jpg`) alebo celá adresa obrázkového servera TMDB → odkaz
/// [`OBRAZKY_TMDB`] + `/abc.jpg`. Iné adresy zo služby nie – sťahuje sa len z bezplatného obrázkového servera.
fn plagat_tmdb(t: &str) -> Option<String> {
    let t = t.trim();
    let subor = match t.strip_prefix(OBRAZKY_TMDB) {
        // `/w342/abc.jpg`, `/original/abc.jpg` → `abc.jpg`
        Some(zvysok) => {
            let (velkost, subor) = zvysok.strip_prefix('/')?.split_once('/')?;
            let w = velkost
                .strip_prefix('w')
                .is_some_and(|c| !c.is_empty() && c.bytes().all(|b| b.is_ascii_digit()));
            if !(w || velkost == "original") {
                return None;
            }
            subor
        }
        None if t.contains(':') => return None,
        None => t.strip_prefix('/').unwrap_or(t),
    };
    let platny = !subor.is_empty()
        && subor.len() <= 100
        && !subor.starts_with('.')
        && subor.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    platny.then(|| format!("{OBRAZKY_TMDB}/{subor}"))
}

/// Adresa plagátu TMDB pre šírku karty v pixeloch – najmenšia veľkosť servera, ktorá stačí (A 7475778111:
/// `w154`, `w342`; väčšia karta `w500`). Odkaz iný ako z [`plagat_tmdb`] → `None`.
fn adresa_tmdb(odkaz: &str, sirka: usize) -> Option<String> {
    let subor = odkaz.strip_prefix(OBRAZKY_TMDB)?.strip_prefix('/')?;
    if subor.contains('/') {
        return None;
    }
    let velkost = match sirka {
        0..=154 => "w154",
        155..=342 => "w342",
        _ => "w500",
    };
    Some(format!("{OBRAZKY_TMDB}/{velkost}/{subor}"))
}

/// R433: spustí vlákno S3. `profil` = profil krabičky (v prevádzke `profil_krabicky(m).0`), `posli` = vloží
/// správu do kanála hostiteľa. Vlákno skončí, keď hostiteľ zahodí odosielač príkazov. H71: v prevádzke
/// [`spusti_vlakno_s_pamatou`] (pamäť domova spoločná s hostiteľom).
#[cfg(test)]
pub fn spusti_vlakno<M: MiestoS3 + Clone + Send + 'static>(
    miesto: M,
    profil: Box<dyn Fn(&M) -> lyra_s3::Schopnosti + Send>,
    vytvor: VytvorKlienta,
    posli: Box<dyn Fn(SpravaS3) + Send>,
) -> io::Result<std::sync::mpsc::Sender<PrikazS3>> {
    spusti_vlakno_s_pamatou(miesto, profil, vytvor, PamatDomovaS3::default(), posli)
}

/// **H71:** [`spusti_vlakno`] so spoločnou pamäťou domova (hostiteľ ju číta pri otvorení S3 – [`RelaciaS3::nova_z_pamate`]).
pub fn spusti_vlakno_s_pamatou<M: MiestoS3 + Clone + Send + 'static>(
    miesto: M,
    profil: Box<dyn Fn(&M) -> lyra_s3::Schopnosti + Send>,
    vytvor: VytvorKlienta,
    pamat: PamatDomovaS3,
    posli: Box<dyn Fn(SpravaS3) + Send>,
) -> io::Result<std::sync::mpsc::Sender<PrikazS3>> {
    spusti_vlakno_cele(
        miesto,
        profil,
        vytvor,
        Box::new(crate::pozrete::klient_na_citanie),
        pamat,
        PORADIE_JAZYKOV,
        posli,
    )
}

/// H83: poradie jazykov pre zvuk a titulky filmu – v prevádzke Domova (karta), v skúškach žiadne (voľba servera).
const PORADIE_JAZYKOV: fn() -> Option<crate::nastavenia_krabicky::PoradieJazykov> =
    if cfg!(test) { || None } else { || Some(crate::nastavenia_krabicky::poradie_jazykov_domova()) };

/// **H117:** [`spusti_vlakno`] s daným poradím jazykov (skúšky voľby zvuku a titulkov filmu).
#[cfg(test)]
pub fn spusti_vlakno_s_poradim<M: MiestoS3 + Clone + Send + 'static>(
    miesto: M,
    profil: Box<dyn Fn(&M) -> lyra_s3::Schopnosti + Send>,
    vytvor: VytvorKlienta,
    poradie: fn() -> Option<crate::nastavenia_krabicky::PoradieJazykov>,
    posli: Box<dyn Fn(SpravaS3) + Send>,
) -> io::Result<std::sync::mpsc::Sender<PrikazS3>> {
    let sledovanie = Box::new(crate::pozrete::klient_na_citanie);
    spusti_vlakno_cele(miesto, profil, vytvor, sledovanie, PamatDomovaS3::default(), poradie, posli)
}

/// Klient služby sledovania na čítanie zoznamov (v prevádzke z karty – [`crate::pozrete::klient_na_citanie`]).
pub type VytvorSledovanie = Box<dyn FnMut() -> Option<lyra_pozrete::Klient> + Send>;

/// [`spusti_vlakno`] s vlastným klientom služby sledovania (skúšky: falošný server).
#[cfg(test)]
pub fn spusti_vlakno_so_sledovanim<M: MiestoS3 + Clone + Send + 'static>(
    miesto: M,
    profil: Box<dyn Fn(&M) -> lyra_s3::Schopnosti + Send>,
    vytvor: VytvorKlienta,
    vytvor_sledovanie: VytvorSledovanie,
    posli: Box<dyn Fn(SpravaS3) + Send>,
) -> io::Result<std::sync::mpsc::Sender<PrikazS3>> {
    spusti_vlakno_cele(
        miesto,
        profil,
        vytvor,
        vytvor_sledovanie,
        PamatDomovaS3::default(),
        PORADIE_JAZYKOV,
        posli,
    )
}

fn spusti_vlakno_cele<M: MiestoS3 + Clone + Send + 'static>(
    miesto: M,
    profil: Box<dyn Fn(&M) -> lyra_s3::Schopnosti + Send>,
    vytvor: VytvorKlienta,
    vytvor_sledovanie: VytvorSledovanie,
    pamat_domova: PamatDomovaS3,
    poradie: fn() -> Option<crate::nastavenia_krabicky::PoradieJazykov>,
    posli: Box<dyn Fn(SpravaS3) + Send>,
) -> io::Result<std::sync::mpsc::Sender<PrikazS3>> {
    let (tx, rx) = std::sync::mpsc::channel::<PrikazS3>();
    // H42: plagáty doručuje služba plagátov z vlastných vlákien – posielanie je spoločné
    let posli = std::sync::Arc::new(std::sync::Mutex::new(posli));
    let posli_plagatov = std::sync::Arc::clone(&posli);
    let dorucenie: crate::plagaty::Dorucenie = std::sync::Arc::new(move |id: &str, p| {
        (posli_plagatov.lock().unwrap_or_else(|e| e.into_inner()))(SpravaS3::Obrazok(id.to_string(), p))
    });
    // H117: titulky sťahuje vlastné vlákno (server ich môže vyťahovať zo súboru aj minúty) – posielanie spoločné
    let posli_titulkov = std::sync::Arc::clone(&posli);
    let posli_titulkov: PosliZdielane =
        std::sync::Arc::new(move |s| (posli_titulkov.lock().unwrap_or_else(|e| e.into_inner()))(s));
    // H156 (nález H155 d3): panika vlákna do záznamu (stderr procesu Domova nikam nevedie) – stráž pri zániku
    let straz = StrazPanikyS3(std::sync::Arc::clone(&posli));
    let posli: Box<dyn Fn(SpravaS3) + Send> =
        Box::new(move |s| (posli.lock().unwrap_or_else(|e| e.into_inner()))(s));
    let pamat_kniznic = pamat_domova.kniznice();
    std::thread::Builder::new().name("s3".into()).spawn(move || {
        let _straz = straz;
        let mut v = VlaknoS3::novy(
            miesto,
            profil,
            vytvor,
            posli,
            dorucenie,
            posli_titulkov,
            vytvor_sledovanie,
            pamat_domova,
            poradie,
            pamat_kniznic,
        );
        let mut odlozeny: Option<PrikazS3> = None;
        // skúška 6. 12.: obrázky nesmú zdržať iné príkazy (detail, plán, knižnica) – idú, až keď nič iné nečaká
        let mut obrazky: std::collections::VecDeque<PrikazS3> = std::collections::VecDeque::new();
        loop {
            let (p, z_fronty) = match odlozeny.take() {
                Some(p) => (p, false),
                None => match rx.try_recv() {
                    Ok(p) => (p, false),
                    Err(std::sync::mpsc::TryRecvError::Empty) => match obrazky.pop_front() {
                        Some(p) => (p, true),
                        // H172: zásobník Náhodného výberu na pozadí – po strane, keď nič iné nečaká a nehrá film
                        None if v.zber_na_pozadi() => continue,
                        // H117: kým je S3 činné, vlákno sa zobudí pri 80 % platnosti tokenu a obnoví ho vopred
                        None => match v.cakaj_na_prikaz(&rx) {
                            Some(p) => (p, false),
                            None => return,
                        },
                    },
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => match obrazky.pop_front() {
                        Some(p) => (p, true),
                        None => return,
                    },
                },
            };
            // H156 (d3): skúška, či vlákno žije – nič (ani činnosť pre obnovu tokenu)
            if p == PrikazS3::Zije {
                continue;
            }
            if !z_fronty {
                v.posledny_prikaz = Some(Instant::now());
            }
            if !z_fronty && matches!(p, PrikazS3::Obrazok { .. }) {
                obrazky.push_back(p);
                continue;
            }
            // H42: nový zoznam obrazovky – službe plagátov, inak do fronty vlákna (nepotrebné z nej preč)
            if let PrikazS3::Obrazky { ziadosti, mierka, predcitanie } = p {
                match crate::plagaty::sluzba() {
                    Some(sl) => v.obrazky_sluzbe(sl, ziadosti, mierka, predcitanie),
                    None => {
                        obrazky.retain(|x| {
                            matches!(x, PrikazS3::Obrazok { ziadost, .. } if ziadosti.iter().any(|z| z.id == ziadost.id))
                        });
                        for ziadost in ziadosti {
                            if !obrazky.iter().any(|x| matches!(x, PrikazS3::Obrazok { ziadost: z, .. } if z.id == ziadost.id)) {
                                obrazky.push_back(PrikazS3::Obrazok { ziadost, mierka });
                            }
                        }
                    }
                }
                continue;
            }
            // H117: detail vopred je starý, keď už čaká novší výber (ďalší vopred, OK, náhodný titul) – preskočiť
            if matches!(p, PrikazS3::DetailVopred(_))
                && let Ok(dalsi) = rx.try_recv()
            {
                let novsi = matches!(
                    dalsi,
                    PrikazS3::DetailVopred(_) | PrikazS3::Polozka(_) | PrikazS3::Nahodny(_)
                );
                if novsi {
                    odlozeny = Some(dalsi);
                    continue;
                }
                if !z_fronty && matches!(dalsi, PrikazS3::Obrazok { .. }) {
                    obrazky.push_back(dalsi);
                } else {
                    odlozeny = Some(dalsi);
                }
            }
            if let PrikazS3::Parovanie { meno } = &p {
                v.parovanie(meno, &rx, &mut odlozeny);
            } else if let PrikazS3::Prepoj(skupina) = &p {
                v.prepojenie(skupina, &rx, &mut odlozeny);
            } else {
                v.prikaz(p);
            }
            // H181 D1: pokoj pre zber na pozadí sa počíta od konca príkazu relácie (párovanie, plán trvajú)
            if !z_fronty {
                v.nahodne.prikaz_hotovy = Some(Instant::now());
            }
            v.zaznam_tokenu();
        }
    })?;
    Ok(tx)
}

struct VlaknoS3<M> {
    m: M,
    profil: Box<dyn Fn(&M) -> lyra_s3::Schopnosti + Send>,
    vytvor: VytvorKlienta,
    posli: Box<dyn Fn(SpravaS3) + Send>,
    /// H42: doručenie plagátu zo služby plagátov (to isté posielanie)
    dorucenie: crate::plagaty::Dorucenie,
    /// **H117:** titulky sťahuje samostatné vlákno s dlhším čakaním ([`stiahni_titulky`]); `None` (skúšky) = vo
    /// vlákne S3 cez klienta
    posli_titulkov: Option<PosliZdielane>,
    klient: Option<lyra_s3::Klient>,
    /// kedy vznikol overovač `https://` (čas v ňom) – po [`OVERENIE_PLATI`] nový klient
    overenie_od: Option<Instant>,
    /// R437: film, ktorý práve hrá
    film: Option<FilmVlakna>,
    /// S3-6 (d): pasívne meranie siete počas filmu (riadky `S3_SIET`)
    meranie_filmu: MeranieFilmu,
    /// tvar blokov domova už v zázname (raz za beh vlákna)
    domov_opisany: bool,
    /// polia detailu už v zázname (raz za beh vlákna)
    detail_opisany: bool,
    /// H121: riadok „súhrn – krajina pôvodu“ už bol (raz za beh)
    krajiny_opisane: bool,
    /// Moje zoznamy: knižnica servera na spárovanie titulov zoznamov (obnova po [`PLATNOST_INDEXU`])
    /// (posledné doplnenie, posledné celé načítanie, index)
    index_kniznice: Option<(Instant, Instant, IndexKniznice)>,
    /// **H172:** Náhodný výber – zásobníky kandidátov, pamäť videných návrhov
    nahodne: NahodneVlakna,
    /// **H172 (bod 4):** id zoznamu obľúbených na serveri S3 (z `GET /me/lists`)
    oblubene_servera: Option<String>,
    /// verzia zoznamu služby (`updated_at` a počet) z posledného `GET /lists` – id zoznamu → verzia
    verzie_zoznamov: std::collections::HashMap<String, String>,
    /// klient služby sledovania na čítanie zoznamov (z karty; skúšky falošný server)
    vytvor_sledovanie: VytvorSledovanie,
    klient_sledovania: Option<(lyra_pozrete::Klient, Instant)>,
    /// čas poslednej požiadavky do služby sledovania (tempo)
    posledna_sledovania: Option<Instant>,
    /// tituly zoznamov v pamäti: id zoznamu → (kedy, položky)
    pamat_zoznamov: std::collections::HashMap<String, TitulyVPamati>,
    /// zmenšené obrázky zo servera (`?w=`) nešli – len originály
    originaly_obrazkov: bool,
    /// **H93:** ako server zmenšuje obrázky (`?w=`) – adresa servera, pre ktorú platí, a stav (z karty alebo overený)
    sirky_obrazkov: Option<(String, lyra_s3::SirkyServera)>,
    /// H93: posledné nerozhodnuté overenie šírok (dočasná chyba) – znova najskôr po [`OVERENIE_SIRIEK_ZNOVA`]
    overenie_sirok: Option<Instant>,
    /// **H147:** kedy sa vlákno pre súčasného klienta (pripojenie) pýtalo `GET /setup` na šírky náhľadov – `None` =
    /// ešte nie (nový klient sa pýta pred prvými obrázkami, [`VlaknoS3::zisti_nahlady`])
    nahlady_od: Option<Instant>,
    /// H147: otvorenie S3 po [`NAHLADY_ZNOVA_PO`] – pred ďalšími obrázkami sa spýtať znova (obnova)
    nahlady_znova: bool,
    /// **H171:** `GET /setup` zlyhal dočasne (sieť, čas, 408, 429, 5xx) – kedy; ďalšia otázka pri obrázkoch po
    /// [`NAHLADY_PO_CHYBE`] (nie až po [`NAHLADY_ZNOVA_PO`] a novom otvorení S3)
    nahlady_chyba: Option<(Instant, Duration)>,
    /// stiahnuté obrázky (bajty) – ten istý plagát sa znova nesťahuje
    pamat_obrazkov: PamatObrazkov,
    /// H71: pamäť domova servera (spoločná s hostiteľom – otvorenie S3 bez čakania)
    pamat_domova: PamatDomovaS3,
    /// H71: `ETag` a odtlačok tela poslednej odpovede domova (304 alebo rovnaké telo sa znova nerozoberá)
    etag_domova: Option<String>,
    telo_domova: Option<u64>,
    /// H71: odtlačok obsahu domova na karte (zapíše sa len pri zmene)
    domov_na_karte: Option<u64>,
    /// H71: posledná obnova domova zo servera (predohrev nie častejšie ako [`PREDOHREV_PO`])
    obnova_domova: Option<Instant>,
    /// H71: profil schopností overený – kedy a pre ktoré zariadenie (deň bez V4L2 a karty – [`PLATNOST_PROFILU`]);
    /// H83: aj pre ktorú generáciu výstupu HDMI ([`generacia_hdmi`])
    profil_overeny: Option<(Instant, String, u64)>,
    /// H83: generácia výstupu HDMI (v prevádzke [`generacia_hdmi`], v skúškach stála – iné skúšky ju nemenia)
    hdmi: fn() -> u64,
    /// H83: poradie jazykov Domova pre zvuk a titulky filmu (v prevádzke [`crate::nastavenia_krabicky::poradie_jazykov_domova`],
    /// v skúškach `None` – plán servera ako doteraz)
    poradie: fn() -> Option<crate::nastavenia_krabicky::PoradieJazykov>,
    /// H83: adresa, pre ktorú je klient (a domov v pamäti), priečinok S3 a generácia adresy pri jeho vzniku
    /// ([`generacia_adresy`]) – zmena mimo vlákna = klient a pamäť nanovo
    adresa_klienta: Option<String>,
    priecinok_s3: Option<PathBuf>,
    generacia_adresy: u64,
    /// H71: krabička je teplá (predohrev nejde na server; H154 – ani detail vopred; H181 – ani zber na pozadí)
    teplo: fn() -> bool,
    /// **H181 D1:** hrá film – akýkoľvek (S3, IPTV, LÝRA): Domov nemá obrazovku ([`crate::tv_obrazovka::hra_film`])
    hra_film: fn() -> bool,
    /// **H181 D1:** pokoj od posledného klávesu ovládača ([`crate::plagaty::pokoj`]; `None` = nevedno)
    pokoj_klaves: fn() -> Option<Duration>,
    /// **H190 D6:** relácia má na obrazovke detail ([`DETAIL_NA_OBRAZOVKE`]) – zber na pozadí čaká
    detail_otvoreny: fn() -> bool,
    /// **H154:** detail vopred sa v teple vynechal – riadok do záznamu raz, kým krabička nevychladne
    detail_vopred_v_teple: bool,
    /// H71: posledný predohrev bez domova v pamäti a bez klienta (S3 nenastavené) – karta sa potom skúša najviac
    /// raz za [`PREDOHREV_PO`] (každé zameranie dlaždice by inak pripájalo oddiely)
    predohrev_naprazdno: Option<Instant>,
    /// **H117:** posledný príkaz relácie (okno, v ktorom vlákno budí obnovu tokenu – [`AKTIVITA_TOKENU`])
    posledny_prikaz: Option<Instant>,
    /// H117: obnova tokenu vopred zlyhala – ďalší pokus najskôr vtedy
    obnova_tokenu_neskor: Option<Instant>,
    /// **H117:** hlásenia priebehu, ktoré neprešli pre sieť – znova po odstupe ([`OdlozenePriebehy`])
    odlozene_priebehy: OdlozenePriebehy,
    /// **H95:** nastavenie knižníc (slot `KNIZNICA`) v pamäti vlákna – z karty raz (`None` = ešte nečítané)
    nastavenie_kniznice: Option<String>,
    /// **H109 (nález kontroly H108 6):** riadky záložiek, ktoré sa pre chybu karty (čítanie pred zápisom alebo
    /// zápis) na kartu nedostali – pri ďalšej príležitosti (ďalšie uloženie, aj rovnaké, alebo stav pri otvorení S3)
    /// sa zlúčia s kartou a zapíšu ([`VlaknoS3::zapis_nastavenie_kniznice`])
    kniznica_neulozena: Option<String>,
    /// **H99:** prvé strany knižnice (Filmy, Seriály podľa zoradenia a filtrov) – spoločné s reláciou, karta
    /// `ORCHIDEA/PAMAT/S3/` slot `kniznice`
    pamat_kniznic: crate::s3_pamat::PamatKniznicS3,
    /// **H99:** Moje zoznamy zo služby sledovania (kedy, zoznamy) – [`PLATNOST_ZOZNAMU`] bez novej požiadavky
    zoznamy_v_pamati: Option<(Instant, Vec<lyra_pozrete::Zoznam>)>,
    /// **H168:** predvoľby stôp servera (kedy, predvoľby; `None` = server ich nedal) – [`PLATNOST_PREDVOLIEB`]
    predvolby_stop: Option<(Instant, Option<PredvolbyStop>)>,
}

/// **H190 D6:** relácia S3 má na obrazovke detail – zber Náhodného výberu na pozadí čaká (vlákno S3 ho číta cez
/// `VlaknoS3::detail_otvoreny`).
static DETAIL_NA_OBRAZOVKE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn detail_na_obrazovke() -> bool {
    DETAIL_NA_OBRAZOVKE.load(std::sync::atomic::Ordering::Relaxed)
}

/// **H172 (bod 7):** najdlhšie meno nového zoznamu (znakov).
const NAJDLHSIE_MENO_ZOZNAMU: usize = 60;

/// **H168:** predvoľby stôp servera sa pred filmom pýtajú znova najskôr po tomto čase (zmena v nastaveniach S3 na
/// TV ich zabudne hneď).
const PLATNOST_PREDVOLIEB: Duration = Duration::from_secs(30 * 60);

/// S3-6 (d): okno merania od prvého riadku `S3_SIET` (prehrávač ich posiela každé 2 s počas prvých 60 s – D).
const OKNO_MERANIA_FILMU: Duration = Duration::from_secs(50);

/// S3-6 (d): stav pasívneho merania jedného filmu – čas prvej vzorky (tu a v prehrávači), uložené raz za film.
#[derive(Debug, Default)]
struct MeranieFilmu {
    odhad: OdhadToku,
    /// (čas tu, `cas_ms` prehrávača) prvej vzorky; prehrávač s novým časom → nový základ
    zaklad: Option<(Instant, u64)>,
    posledny_cas: u64,
    hotove: bool,
}

/// S3-6 (d): rozbor `S3_SIET cas_ms=<ms> bajtov=<n> volne=<0|1>` (D 82d6dde, #27 7406046803) – len čísla.
/// Po zlúčení D (`lyra_prud::s3::siet_z_riadku`) sa nahradí jeho funkciou.
fn siet_z_riadku(r: &str) -> Option<(u64, u64, bool)> {
    let telo = r.strip_prefix("S3_SIET ")?;
    let (mut cas, mut bajtov, mut volne) = (None, None, None);
    for c in telo.split_whitespace() {
        match c.split_once('=')? {
            ("cas_ms", x) => cas = Some(x.parse().ok()?),
            ("bajtov", x) => bajtov = Some(x.parse().ok()?),
            ("volne", "0") => volne = Some(false),
            ("volne", "1") => volne = Some(true),
            _ => {}
        }
    }
    Some((cas?, bajtov?, volne?))
}

impl<M: MiestoS3 + Clone + Send + 'static> VlaknoS3<M> {
    /// Stav nového vlákna (bez klienta). H147: samostatne – skúšky metód vlákna aj bez slučky príkazov.
    #[allow(clippy::too_many_arguments)]
    fn novy(
        miesto: M,
        profil: Box<dyn Fn(&M) -> lyra_s3::Schopnosti + Send>,
        vytvor: VytvorKlienta,
        posli: Box<dyn Fn(SpravaS3) + Send>,
        dorucenie: crate::plagaty::Dorucenie,
        posli_titulkov: PosliZdielane,
        vytvor_sledovanie: VytvorSledovanie,
        pamat_domova: PamatDomovaS3,
        poradie: fn() -> Option<crate::nastavenia_krabicky::PoradieJazykov>,
        pamat_kniznic: crate::s3_pamat::PamatKniznicS3,
    ) -> VlaknoS3<M> {
        VlaknoS3 {
            m: miesto,
            profil,
            vytvor,
            posli,
            dorucenie,
            posli_titulkov: (!cfg!(test)).then_some(posli_titulkov),
            klient: None,
            overenie_od: None,
            film: None,
            meranie_filmu: MeranieFilmu::default(),
            domov_opisany: false,
            detail_opisany: false,
            krajiny_opisane: false,
            index_kniznice: None,
            nahodne: NahodneVlakna::default(),
            oblubene_servera: None,
            verzie_zoznamov: std::collections::HashMap::new(),
            vytvor_sledovanie,
            klient_sledovania: None,
            posledna_sledovania: None,
            pamat_zoznamov: std::collections::HashMap::new(),
            originaly_obrazkov: false,
            sirky_obrazkov: None,
            overenie_sirok: None,
            nahlady_od: None,
            nahlady_znova: false,
            nahlady_chyba: None,
            pamat_obrazkov: PamatObrazkov::default(),
            pamat_domova,
            etag_domova: None,
            telo_domova: None,
            domov_na_karte: None,
            obnova_domova: None,
            profil_overeny: None,
            // skúšky: teplota stroja nerozhoduje
            teplo: if cfg!(test) { || false } else { je_teplo_krabicky },
            hra_film: if cfg!(test) { || false } else { crate::tv_obrazovka::hra_film },
            pokoj_klaves: if cfg!(test) { || None } else { crate::plagaty::pokoj },
            detail_otvoreny: if cfg!(test) { || false } else { detail_na_obrazovke },
            detail_vopred_v_teple: false,
            hdmi: if cfg!(test) { || 0 } else { generacia_hdmi },
            poradie,
            adresa_klienta: None,
            priecinok_s3: None,
            generacia_adresy: 0,
            predohrev_naprazdno: None,
            posledny_prikaz: None,
            obnova_tokenu_neskor: None,
            odlozene_priebehy: OdlozenePriebehy::default(),
            nastavenie_kniznice: None,
            kniznica_neulozena: None,
            pamat_kniznic,
            zoznamy_v_pamati: None,
            predvolby_stop: None,
        }
    }

    /// **H168:** predvoľby stôp servera pre poradie stôp filmu – z pamäte vlákna, inak `GET /me/track-preferences`
    /// (raz za [`PLATNOST_PREDVOLIEB`]); chyba = bez predvolieb (poradie Domova). Do záznamu jazyky a režim.
    fn predvolby_stop(&mut self) -> Option<PredvolbyStop> {
        if let Some((t, p)) = &self.predvolby_stop
            && t.elapsed() < PLATNOST_PREDVOLIEB
        {
            return p.clone();
        }
        let k = self.klient()?;
        let p = match k.preferencie_stop() {
            Ok(j) => {
                let p = PredvolbyStop::z_json(&j);
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: prehrať – predvoľby stôp servera: {}",
                    p.popis()
                )));
                Some(p)
            }
            Err(e) => {
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: prehrať – predvoľby stôp servera – chyba ({}), poradie Domova",
                    druh_chyby(&e)
                )));
                None
            }
        };
        self.predvolby_stop = Some((Instant::now(), p.clone()));
        p
    }

    fn chyba(&self, operacia: &'static str, druh: &'static str) {
        // H117: presný druh chyby siete (číslo chyby jadra, fáza, bazén, pokusy) – riadok pred chybou
        if let Some(p) = podrobnosti_siete() {
            (self.posli)(SpravaS3::Zaznam(format!("S3: {operacia} – sieť podrobne: {p}")));
        }
        (self.posli)(SpravaS3::Chyba { operacia, druh });
    }

    /// H42: zoznam obrázkov obrazovky → služba plagátov: adresa zmenšeného obrázka servera (`?w=`), potom originál.
    /// Adresy ostávajú vo vláknach (nikdy do záznamu). H58: aj predčítanie (nižšia priorita, len do pamäte).
    fn obrazky_sluzbe(
        &mut self,
        sl: &crate::plagaty::Plagaty,
        ziadosti: Vec<orchidea_tv::s3::ZiadostObrazka>,
        mierka: f32,
        predcitanie: Vec<orchidea_tv::s3::ZiadostObrazka>,
    ) {
        let d = std::sync::Arc::clone(&self.dorucenie);
        let z = self.ziadosti_sluzby(ziadosti, mierka);
        let p = self.ziadosti_sluzby(predcitanie, mierka);
        sl.nastav("s3", d, z);
        sl.predcitaj("s3", crate::plagaty::Druh::Plagat, p);
    }

    /// Žiadosti služby plagátov z obrázkov obrazovky (šírka × mierka).
    fn ziadosti_sluzby(
        &mut self,
        ziadosti: Vec<orchidea_tv::s3::ZiadostObrazka>,
        mierka: f32,
    ) -> Vec<crate::plagaty::Ziadost> {
        if ziadosti.is_empty() {
            return Vec::new();
        }
        let len_originaly = self.originaly_obrazkov;
        // H93: šírky, ktoré server berie (z karty, inak overené na prvom obrázku)
        let sirky = self.priprav_sirky(&ziadosti, mierka);
        let Some(k) = self.klient() else { return Vec::new() };
        // H171 („jeden plagát sa nenačítal“ 9. 12. – denník bez chyby plagátu): obrázok bez platnej adresy sa nežiada
        // – počet do denníka (adresa nikdy)
        let mut bez_adresy = 0usize;
        let v: Vec<crate::plagaty::Ziadost> = ziadosti
            .into_iter()
            .filter_map(|z| {
                let sirka = ((z.sirka as f32 * mierka).ceil() as usize).max(1);
                // Moje zoznamy: titul mimo knižnice – plagát priamo z obrázkového servera TMDB (bezplatný)
                if let Some(u) = adresa_tmdb(&z.odkaz, sirka) {
                    // H60: spoločný kľúč titulu (ten istý film z IPTV či doplnkov sa nesťahuje znova)
                    let titul = kluc_plagatu_mimo_kniznice(&z.id);
                    return Some(crate::plagaty::Ziadost {
                        kluc: z.id,
                        adresy: vec![u],
                        sirka,
                        povolena: None,
                        titul,
                    });
                }
                // H147: pozadie (detail, banner – celá šírka) stačí ~1280, najviac 1920; ostatné najmenšia povolená
                // ≥ potrebnej, inak najväčšia povolená
                let w = if z.sirka >= lyra_s3::obrazky::SIRKA_POZADIA {
                    sirky.sirka_pozadia(sirka)
                } else {
                    sirky.sirka(sirka)
                };
                let Ok(original) = k.adresa_obrazka(&z.odkaz, None).map(|u| u.to_string()) else {
                    bez_adresy += 1;
                    return None;
                };
                let mut adresy = Vec::new();
                if !len_originaly && let Some(u) = w.and_then(|w| k.adresa_obrazka(&z.odkaz, Some(w)).ok()) {
                    adresy.push(u.to_string());
                }
                adresy.push(original);
                // H60: plagát položky, ktorú register titulov pozná (spárovaná v Mojich zoznamoch) – spoločný kľúč
                // titulu; pozadie, záber ani fotka herca nie (kľúč len pre spárovaný obrázok plagátu)
                let titul = crate::register_titulov::kluc_plagatu_s3(&z.id, &z.odkaz);
                Some(crate::plagaty::Ziadost { kluc: z.id, adresy, sirka, povolena: None, titul })
            })
            .collect();
        if bez_adresy > 0 {
            (self.posli)(SpravaS3::Zaznam(format!(
                "S3: obrázky – {bez_adresy} bez platnej adresy (plagát sa nežiada, ostane náhradný)"
            )));
        }
        v
    }

    /// **H147 – šírky náhľadov zo servera:** raz za pripojenie (nový klient; otvorenie S3 po [`NAHLADY_ZNOVA_PO`])
    /// `GET /setup` → [`lyra_s3::SirkyServera::Nastavene`] do pamäte vlákna a pri zmene na kartu (slot
    /// `sirky-obrazkov` v pamäti S3 – bez adresy, len odtlačok servera); nový zoznam → služba plagátov zabudne staré
    /// „zmenšené zo servera nejdú“ pre povolené šírky. Riadok denníka raz za pripojenie. `/setup` nejde (starší
    /// server, sieť) → doterajšie: karta, inak sondovanie ([`VlaknoS3::priprav_sirky`]). Chladne: jedna požiadavka
    /// za pripojenie, nie pri obrázku.
    fn zisti_nahlady(&mut self) {
        use lyra_s3::SirkyServera;
        // H171: po dočasnej chybe znova o [`NAHLADY_PO_CHYBE`] (predtým až nové pripojenie alebo otvorenie po 10 min)
        let po_chybe = self.nahlady_chyba.is_some_and(|(t, d)| t.elapsed() >= d);
        if self.nahlady_od.is_some() && !self.nahlady_znova && !po_chybe {
            return;
        }
        let Some(k) = self.klient() else { return };
        let r = k.nastavenie_servera();
        // adresy so šírkou len pre kľúč „zmenšené nejdú“ služby plagátov (server a `w` – nikdy do záznamu)
        let adresy: Vec<String> = r
            .as_ref()
            .map(|n| n.sirky_obrazkov.clone())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|w| k.adresa_obrazka("images/nahlad", Some(w)).ok().map(|u| u.to_string()))
            .collect();
        let Some(adresa) = self.adresa_klienta.clone() else { return };
        self.nahlady_od = Some(Instant::now());
        self.nahlady_znova = false;
        let n = match r {
            Ok(n) => {
                self.nahlady_chyba = None;
                n
            }
            Err(e) => {
                let preco = match &e {
                    lyra_s3::Chyba::Server(p) => format!("HTTP {}", p.stav),
                    e => druh_chyby(e).to_string(),
                };
                // H171: dočasná chyba – znova o 30 s (pri ďalších obrázkoch), medzitým karta alebo sondovanie; H176 d7:
                // ďalšia chyba za sebou zdvojnásobí odstup až po [`NAHLADY_ZNOVA_PO`] (nedostupný server nezdrží každú
                // dávku obrázkov a nepíše riadok každých 30 s)
                let znova = if docasna_chyba_nahladov(&e) {
                    let odstup =
                        self.nahlady_chyba.map_or(NAHLADY_PO_CHYBE, |(_, d)| (d * 2).min(NAHLADY_ZNOVA_PO));
                    self.nahlady_chyba = Some((Instant::now(), odstup));
                    format!("; znova o {} s", odstup.as_secs())
                } else {
                    self.nahlady_chyba = None;
                    String::new()
                };
                return (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: náhľady – /setup nedostupné ({preco}) → sondovanie{znova}"
                )));
            }
        };
        // predošlé: pamäť vlákna (ten istý server), inak karta
        let predosle = match &self.sirky_obrazkov {
            Some((a, s)) if *a == adresa => s.clone(),
            _ => nacitaj_sirky(&self.m, &adresa).unwrap_or_default(),
        };
        // H152 (nález H150 d1): `/setup` bez poľa `image_widths` (starší server) – ako keď `/setup` nejde: karta, inak
        // sondovanie; predtým „žiadne šírky“ = len originály pre celé pripojenie (väčšie sťahovanie a dekódovanie).
        // Prázdny zoznam z karty zapísaný kvôli chýbajúcemu poľu (H147) neplatí – sonduje sa znova.
        if !n.sirky_v_odpovedi {
            if matches!(&predosle, SirkyServera::Nastavene(v) if v.is_empty()) {
                self.sirky_obrazkov = Some((adresa, SirkyServera::Nezname));
                self.overenie_sirok = None;
            }
            return (self.posli)(SpravaS3::Zaznam(
                "S3: náhľady – /setup bez poľa image_widths → sondovanie".into(),
            ));
        }
        let nove = SirkyServera::Nastavene(n.sirky_obrazkov.clone());
        let mut riadok = riadok_nahladov(&n);
        if predosle != nove
            && let Err(e) = uloz_sirky(&self.m, &adresa, &nove)
        {
            riadok += &format!("; na kartu nie ({:?})", e.kind());
        }
        // šírky povolil server – staré „zmenšené nejdú“ (sondovanie, 422 spred H147, záznam z karty) pre ne neplatí.
        // H171: vždy, nie len pri zmene zoznamu – rovnaký zoznam na karte neznamená, že služba plagátov zabudla
        // (záznam „prva“ z karty sa načíta až s kartou plagátov; zabudnutie ho pred načítaním zablokuje)
        if let Some(sl) = crate::plagaty::sluzba() {
            for a in &adresy {
                sl.zmensene_overene("s3", a);
            }
        }
        (self.posli)(SpravaS3::Zaznam(riadok));
        self.sirky_obrazkov = Some((adresa, nove));
        self.overenie_sirok = None;
    }

    /// **H93:** ako server zmenšuje obrázky (`?w=`): z pamäte vlákna, inak z karty (raz na adresu servera; riadok
    /// do záznamu). Neoverené → overí sa na prvom obrázku servera zo zoznamu ([`lyra_s3::Klient::over_sirky`] – 1 až
    /// 3 požiadavky; po dočasnej chybe najskôr o [`OVERENIE_SIRIEK_ZNOVA`]); rozhodnutie ide na kartu a služba
    /// plagátov zabudne staré „zmenšené nejdú“. Zmenšený obrázok, ktorý nevieme dekódovať → nejdú (originály).
    fn priprav_sirky(
        &mut self,
        ziadosti: &[orchidea_tv::s3::ZiadostObrazka],
        mierka: f32,
    ) -> lyra_s3::SirkyServera {
        use lyra_s3::SirkyServera;
        if self.klient().is_none() {
            return SirkyServera::Nezname;
        }
        // H147: šírky zo servera (`/setup`) raz za pripojenie – sondovanie nižšie len ako záloha
        self.zisti_nahlady();
        let Some(adresa) = self.adresa_klienta.clone() else { return SirkyServera::Nezname };
        let sirka_z =
            |z: &orchidea_tv::s3::ZiadostObrazka| ((z.sirka as f32 * mierka).ceil() as usize).max(1);
        // prvý obrázok servera (nie TMDB – Moje zoznamy)
        let prvy = ziadosti
            .iter()
            .find(|z| adresa_tmdb(&z.odkaz, 1).is_none())
            .map(|z| (z.odkaz.clone(), sirka_z(z)));
        if self.sirky_obrazkov.as_ref().is_none_or(|(a, _)| *a != adresa) {
            let s = nacitaj_sirky(&self.m, &adresa).unwrap_or_default();
            if s.overene() {
                let potrebna = prvy.as_ref().map_or(240, |p| p.1);
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: obrázky zo servera – {} – z karty",
                    text_sirok_zaznam(&s, potrebna)
                )));
            }
            self.sirky_obrazkov = Some((adresa.clone(), s));
            self.overenie_sirok = None;
        }
        let s = self.sirky_obrazkov.as_ref().map(|x| x.1.clone()).unwrap_or_default();
        if s.overene()
            || self.originaly_obrazkov
            || self.overenie_sirok.is_some_and(|t| t.elapsed() < OVERENIE_SIRIEK_ZNOVA)
        {
            return s;
        }
        let Some((odkaz, potrebna)) = prvy else { return s };
        self.overenie_sirok = Some(Instant::now());
        let Some(k) = self.klient() else { return s };
        let t = Instant::now();
        let mut v = k.over_sirky(&odkaz, potrebna, &[("Accept", crate::plagaty::PRIJIMA_OBRAZKY)]);
        let ms = t.elapsed().as_millis();
        let zmensena = v.sirky.sirka(potrebna).and_then(|w| k.adresa_obrazka(&odkaz, Some(w)).ok());
        // zmenšený obrázok musí ísť aj dekódovať (WebP – vlastný `formaty`)
        let mut dekodovanie = "";
        if matches!(v.sirky, SirkyServera::Lubovolne | SirkyServera::Povolene(_))
            && v.obrazok.as_ref().is_some_and(|(_, b)| dekoduj_plagat(b, potrebna).is_err())
        {
            v.sirky = SirkyServera::Nejdu;
            dekodovanie = " – zmenšený obrázok nevieme dekódovať";
        }
        let opis = v
            .chyba
            .as_ref()
            .and_then(|(st, b)| crate::plagaty::opis_problemu(*st, b))
            .map_or(String::new(), |o| format!(" ({o})"));
        let pokusy = v.text_pokusov();
        if !v.sirky.overene() {
            (self.posli)(SpravaS3::Zaznam(format!(
                "S3: obrázky zo servera – neoverené za {ms} ms: {pokusy}{opis} – zatiaľ ako doteraz, znova o {} min",
                OVERENIE_SIRIEK_ZNOVA.as_secs() / 60
            )));
            return s;
        }
        let karta = match uloz_sirky(&self.m, &adresa, &v.sirky) {
            Ok(()) if v.sirky == SirkyServera::Nejdu => {
                format!("; karta si to pamätá {} dní", PLATNOST_NEJDU.as_secs() / 86_400)
            }
            Ok(()) => "; karta si to pamätá".to_string(),
            Err(e) => format!("; na kartu nie ({:?})", e.kind()),
        };
        if let (Some(sl), Some(u)) =
            (crate::plagaty::sluzba(), zmensena.filter(|_| v.sirky != SirkyServera::Nejdu))
        {
            sl.zmensene_overene("s3", &u.to_string());
        }
        (self.posli)(SpravaS3::Zaznam(format!(
            "S3: obrázky zo servera – {} – overené za {ms} ms: {pokusy}{opis}{dekodovanie}{karta}",
            text_sirok_zaznam(&v.sirky, potrebna)
        )));
        self.sirky_obrazkov = Some((adresa, v.sirky.clone()));
        v.sirky
    }

    /// Klient služby sledovania z karty (po 15 min alebo po odmietnutom tokene znova – nastavenie sa mohlo zmeniť).
    fn sledovanie(&mut self) -> Option<&mut lyra_pozrete::Klient> {
        if self.klient_sledovania.as_ref().is_some_and(|(_, t)| t.elapsed() >= PLATNOST_ZOZNAMU) {
            self.klient_sledovania = None;
        }
        if self.klient_sledovania.is_none() {
            self.klient_sledovania = (self.vytvor_sledovanie)().map(|k| (k, Instant::now()));
        }
        self.klient_sledovania.as_mut().map(|(k, _)| k)
    }

    /// Tempo služby sledovania: najviac 2 požiadavky za sekundu (A 7475778111) – pred každou požiadavkou.
    fn tempo_sledovania(&mut self) {
        if let Some(t) = self.posledna_sledovania {
            let d = ODSTUP_SLEDOVANIA.saturating_sub(t.elapsed());
            if !d.is_zero() {
                std::thread::sleep(d);
            }
        }
        self.posledna_sledovania = Some(Instant::now());
    }

    /// Odmietnutý token alebo adresa → klienta zabudnúť (ďalší sa vytvorí z karty). Pri 429 a odstupe klient
    /// ostáva – pamätá si, dokedy nesmie nič poslať.
    fn chyba_sledovania(&mut self, e: &lyra_pozrete::Chyba) -> String {
        use lyra_pozrete::Chyba as C;
        if matches!(e, C::Token | C::Adresa(_)) || e.stav().is_some_and(|s| s == 401 || s == 403) {
            self.klient_sledovania = None;
        }
        druh_chyby_sledovania(e)
    }

    /// H59: odpovede klienta služby sledovania na (novom, znovu použitom) spojení od posledného volania.
    fn spojenia_sledovania(&mut self) -> (usize, usize) {
        self.klient_sledovania.as_mut().map_or((0, 0), |(k, _)| k.spojenia())
    }

    /// Moje zoznamy: zoznamy zo služby sledovania – **H99:** najviac raz za [`PLATNOST_ZOZNAMU`] (dovtedy z pamäte
    /// vlákna; náhľad ani OK nič nesťahujú), inak jedna požiadavka.
    fn zoznamy(&mut self) {
        // H172 (bod 7): zoznamy servera S3 – obľúbené, chcem vidieť, vlastné a zdieľané (server ich sám
        // synchronizuje so službou sledovania, ak je prepojená); naplnia sa hneď po spárovaní, bez ďalšieho
        // tokenu. Starší server bez nich → služba sledovania ako doteraz.
        match self.zoznamy_servera() {
            Some(Ok(z)) => {
                let u = orchidea_tv::s3::UdalostZoznamov::Zoznamy(karty_zoznamov_servera(
                    crate::tv_obrazovka::jazyk_karty(),
                    &z,
                ));
                return (self.posli)(SpravaS3::Zoznamy(u));
            }
            // H190 D5: chyba servera S3 (nie starší server) – „Server médií neodpovedá“, OK = znova
            Some(Err(_)) => {
                return (self.posli)(SpravaS3::Zoznamy(orchidea_tv::s3::UdalostZoznamov::Chyba));
            }
            None => {}
        }
        if let Some((od, z)) =
            self.zoznamy_v_pamati.as_ref().filter(|(od, _)| od.elapsed() < PLATNOST_ZOZNAMU)
        {
            (self.posli)(SpravaS3::Zaznam(format!(
                "S3: Moje zoznamy z pamäte (vek {} s) – zoznamov {}",
                od.elapsed().as_secs(),
                z.len()
            )));
            let u = orchidea_tv::s3::UdalostZoznamov::Zoznamy(zbierky_a_zoznamy(
                crate::tv_obrazovka::jazyk_karty(),
                z.clone(),
            ));
            return (self.posli)(SpravaS3::Zoznamy(u));
        }
        self.tempo_sledovania();
        let _ = self.spojenia_sledovania();
        let r = self.sledovanie().map(|k| k.zoznamy());
        let spojenia = self.spojenia_sledovania();
        if let Some(Ok(z)) = &r {
            self.verzie_zoznamov =
                z.iter().filter_map(|z| Some((z.id.clone(), verzia_zoznamu(z)?))).collect();
            self.zoznamy_v_pamati = Some((Instant::now(), z.clone()));
        }
        let (riadok, u) = match r {
            Some(Ok(z)) => (
                format!("S3: Moje zoznamy – zoznamov {}{}", z.len(), crate::doplnky::text_spojeni(spojenia)),
                orchidea_tv::s3::UdalostZoznamov::Zoznamy(zbierky_a_zoznamy(
                    crate::tv_obrazovka::jazyk_karty(),
                    z,
                )),
            ),
            Some(Err(e)) => (
                format!("S3: Moje zoznamy – služba sledovania: chyba ({})", self.chyba_sledovania(&e)),
                orchidea_tv::s3::UdalostZoznamov::Chyba,
            ),
            None => (
                "S3: Moje zoznamy – služba sledovania nie je nastavená (token v zberači na PC)".into(),
                orchidea_tv::s3::UdalostZoznamov::Chyba,
            ),
        };
        (self.posli)(SpravaS3::Zaznam(riadok));
        (self.posli)(SpravaS3::Zoznamy(u));
    }

    /// Moje zoznamy: tituly zoznamu služby sledovania → strana knižnice. Titul, ktorý server S3 má, sa dá
    /// prehrať; ostatné sú stlmené (nie sú v knižnici) s plagátom z obrázkového servera TMDB. Tituly sú 15 min
    /// v pamäti (návrat do zoznamu bez požiadavky). Do záznamu len počty.
    /// **H172 (bod 7):** zoznamy servera S3 (`GET /me/lists`); `None` = server ich nedal (chyba, starší server).
    /// Zapamätá id obľúbených (ľavé menu Obľúbené). Do záznamu len počty.
    fn zoznamy_servera(&mut self) -> Option<Result<Vec<lyra_s3::ZoznamServera>, String>> {
        let r = self.klient()?.zoznamy();
        match r {
            // H190 D5: starší server zoznamy nemá (cesta neexistuje) → služba sledovania; `[]` = zoznamy prázdne
            Err(e) if matches!(e.stav(), Some(404 | 405)) => {
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: Moje zoznamy – server S3 zoznamy nemá ({}) → služba sledovania",
                    druh_chyby(&e)
                )));
                None
            }
            Ok(z) => {
                self.oblubene_servera =
                    z.iter().find(|x| x.druh == lyra_s3::DruhZoznamuServera::Oblubene).map(|x| x.id.clone());
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: Moje zoznamy – zo servera S3: zoznamov {} (vlastných {}, zdieľaných od iných {}, prevzatých {})",
                    z.len(),
                    z.iter().filter(|x| x.vlastny).count(),
                    z.iter().filter(|x| !x.vlastny).count(),
                    z.iter().filter(|x| x.prevzaty()).count()
                )));
                Some(Ok(z))
            }
            Err(e) => {
                let d = druh_chyby(&e).to_string();
                (self.posli)(SpravaS3::Zaznam(format!("S3: Moje zoznamy – server S3: chyba ({d})")));
                Some(Err(d))
            }
        }
    }

    /// **H172 (body 4, 7):** tituly zoznamu servera S3 (`GET /lists/{id}` – všetky naraz, hrateľné); v Obľúbených
    /// a Chcem vidieť sa pozreté **skryjú** (na serveri ostanú – odporúčanie, otázka vlastníkovi).
    fn tituly_zoznamu_servera(&mut self, zoznam: &str, f: Box<lyra_s3::FilterPoloziek>) {
        let mut id = zoznam.strip_prefix(PREDPONA_ZOZNAMU_SERVERA).unwrap_or(zoznam).to_string();
        // H190 D5: zoznam, ktorý server ešte nemá (obľúbené či chcem vidieť pred prvým použitím) = prázdny, nie chyba
        let prazdny =
            |f: Box<lyra_s3::FilterPoloziek>| orchidea_tv::s3::UdalostKniznice::Strana(f, Box::default());
        if zoznam == ID_CHCEM_VIDIET_SERVERA {
            let u = prazdny(f);
            return (self.posli)(SpravaS3::TitulyZoznamu { zoznam: zoznam.to_string(), udalost: u });
        }
        if zoznam == ID_OBLUBENE_SERVERA {
            let server = if self.oblubene_servera.is_none() { self.zoznamy_servera() } else { None };
            match (self.oblubene_servera.clone(), server) {
                (Some(o), _) => id = o,
                (None, Some(Ok(_))) => {
                    (self.posli)(SpravaS3::Zaznam("S3: Obľúbené – na serveri zatiaľ prázdne".into()));
                    let u = prazdny(f);
                    return (self.posli)(SpravaS3::TitulyZoznamu { zoznam: zoznam.to_string(), udalost: u });
                }
                (None, _) => {
                    (self.posli)(SpravaS3::Zaznam("S3: Obľúbené – zoznam obľúbených servera nie je".into()));
                    let u = orchidea_tv::s3::UdalostKniznice::Chyba(f);
                    return (self.posli)(SpravaS3::TitulyZoznamu { zoznam: zoznam.to_string(), udalost: u });
                }
            }
        }
        let r = match self.klient() {
            Some(k) => k.zoznam(&id).map_err(|e| druh_chyby(&e).to_string()),
            None => Err("bez spojenia".into()),
        };
        let u = match r {
            Ok(t) => {
                let skryt = matches!(
                    t.zoznam.druh,
                    lyra_s3::DruhZoznamuServera::Oblubene | lyra_s3::DruhZoznamuServera::ChcemVidiet
                );
                let vsetkych = t.polozky.len();
                let polozky: Vec<lyra_s3::SuhrnPolozky> =
                    t.polozky.into_iter().filter(|p| !(skryt && p.pozrety())).collect();
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: zoznam servera – titulov {vsetkych}, na obrazovke {} (pozreté skryté: {})",
                    polozky.len(),
                    if skryt { "áno" } else { "nie" }
                )));
                orchidea_tv::s3::UdalostKniznice::Strana(
                    f,
                    Box::new(lyra_s3::StranaPoloziek { polozky, dalsi_kurzor: None }),
                )
            }
            Err(d) => {
                (self.posli)(SpravaS3::Zaznam(format!("S3: zoznam servera – chyba ({d})")));
                orchidea_tv::s3::UdalostKniznice::Chyba(f)
            }
        };
        (self.posli)(SpravaS3::TitulyZoznamu { zoznam: zoznam.to_string(), udalost: u });
    }

    fn polozky_zoznamu(&mut self, zoznam: &str, f: Box<lyra_s3::FilterPoloziek>) {
        if zoznam.starts_with(PREDPONA_ZOZNAMU_SERVERA) {
            return self.tituly_zoznamu_servera(zoznam, f);
        }
        let verzia = self.verzie_zoznamov.get(zoznam).cloned();
        let v_pamati = self
            .pamat_zoznamov
            .get(zoznam)
            .filter(|t| t.platne(verzia.as_deref()))
            .map(|t| t.polozky.clone());
        let z_pamate = v_pamati.is_some();
        let polozky = match v_pamati {
            Some(p) => Ok(p),
            None => {
                let _ = self.spojenia_sledovania();
                self.nacitaj_zoznam(zoznam)
            }
        };
        let spojenia = self.spojenia_sledovania();
        let u = match polozky {
            Ok(polozky) => {
                let v_kniznici = polozky.iter().filter(|p| p.dostupne).count();
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: Moje zoznamy – titulov {}, v knižnici {v_kniznici}{}",
                    polozky.len(),
                    crate::doplnky::text_spojeni(spojenia)
                )));
                // H99: z pamäte sa znova nevkladá – vek by sa vynuloval a tituly by nikdy nezastarali
                if !z_pamate {
                    if self.pamat_zoznamov.len() >= NAJVIAC_ZOZNAMOV_V_PAMATI {
                        self.pamat_zoznamov.clear();
                    }
                    let t = TitulyVPamati { od: Instant::now(), verzia, polozky: polozky.clone() };
                    self.pamat_zoznamov.insert(zoznam.to_string(), t);
                }
                let strana = lyra_s3::StranaPoloziek { polozky, dalsi_kurzor: None };
                orchidea_tv::s3::UdalostKniznice::Strana(f, Box::new(strana))
            }
            Err(d) => {
                (self.posli)(SpravaS3::Zaznam(format!("S3: Moje zoznamy – zoznam: chyba ({d})")));
                orchidea_tv::s3::UdalostKniznice::Chyba(f)
            }
        };
        (self.posli)(SpravaS3::TitulyZoznamu { zoznam: zoznam.to_string(), udalost: u });
    }

    /// Index knižnice servera S3: prvý raz a po dni celý, po 15 min len doplniť nové (zvyčajne 2 požiadavky).
    /// Do záznamu len počty.
    fn obnov_index(&mut self) {
        let teraz = Instant::now();
        let riadok = match self.index_kniznice.take() {
            Some((doplneny, cely, mut i)) if cely.elapsed() < PLATNOST_CELEHO_INDEXU => {
                if doplneny.elapsed() < PLATNOST_INDEXU {
                    self.index_kniznice = Some((doplneny, cely, i));
                    return;
                }
                let novych = self.klient().and_then(|k| i.doplni(k));
                // zlyhanie: starý index ostane, skúsi sa pri ďalšom otvorení
                let kedy = if novych.is_some() { teraz } else { doplneny };
                let r = match novych {
                    Some(n) => format!("doplnený +{n}, spolu {}", i.zname.len()),
                    None => "doplnenie zlyhalo – ostáva starý".into(),
                };
                self.index_kniznice = Some((kedy, cely, i));
                r
            }
            _ => match self.klient().and_then(IndexKniznice::zo_servera) {
                Some(i) => {
                    let r = format!("celý, položiek {}", i.zname.len());
                    self.index_kniznice = Some((teraz, teraz, i));
                    r
                }
                None => "nenačítaný (server)".into(),
            },
        };
        (self.posli)(SpravaS3::Zaznam(format!("S3: Moje zoznamy – index knižnice {riadok}")));
    }

    /// Tituly zoznamu po stranách (`limit=500`, koniec podľa `item_count`) a spárovanie s knižnicou servera S3.
    fn nacitaj_zoznam(&mut self, zoznam: &str) -> Result<Vec<lyra_s3::SuhrnPolozky>, String> {
        self.obnov_index();
        let mut tituly: Vec<lyra_pozrete::Polozka> = Vec::new();
        loop {
            self.tempo_sledovania();
            let strana = lyra_pozrete::Strana {
                limit: Some(STRANA_ZOZNAMU),
                offset: u32::try_from(tituly.len()).unwrap_or(u32::MAX),
                uplne: true,
            };
            let Some(k) = self.sledovanie() else {
                return Err("služba sledovania nie je nastavená".into());
            };
            // Obľúbené a Chcem vidieť sú zbierky služby (bez celkového počtu – koniec pri kratšej strane)
            let d = match zoznam {
                ID_OBLUBENE => k.oblubene(&strana).map(|p| (p, None)),
                ID_CHCEM_VIDIET => k.chcem_vidiet(&strana).map(|p| (p, None)),
                _ => k.zoznam(zoznam, &strana).map(|d| (d.polozky, d.zoznam.pocet)),
            };
            let (polozky, pocet) = match d {
                Ok(d) => d,
                Err(e) => return Err(self.chyba_sledovania(&e)),
            };
            let n = polozky.len();
            tituly.extend(polozky);
            let koniec = match pocet {
                Some(celkom) => tituly.len() >= celkom as usize,
                None => n < STRANA_ZOZNAMU as usize,
            };
            if koniec || n == 0 || tituly.len() >= NAJVIAC_V_ZOZNAME {
                break;
            }
        }
        tituly.truncate(NAJVIAC_V_ZOZNAME);
        let prazdny = IndexKniznice::default();
        let index = self.index_kniznice.as_ref().map_or(&prazdny, |(_, _, i)| i);
        // H60: párovanie do registra titulov – jeden záznam na film (TMDB, IMDb, id v S3, id v službe); nič sa
        // nepýta navyše, uloží sa len pri zmene (najviac raz za deň na titul)
        let dnes = crate::register_titulov::dnes();
        let novych = crate::register_titulov::s_registrom(|r| {
            tituly
                .iter()
                .filter_map(|t| zaznam_registra(t, index.najdi(t), dnes))
                .filter(|z| r.zapamataj(z.clone()))
                .count()
        });
        // bez 2. oddielu je register len v pamäti procesu – do záznamu len uloženie na kartu
        let riadok = match crate::register_titulov::uloz() {
            Ok(Some(n)) => {
                Some(format!("S3: Moje zoznamy – register titulov: zmenených {novych}, spolu {n}"))
            }
            Ok(None) => None,
            Err(e) => Some(format!("S3: Moje zoznamy – register titulov sa neuložil ({:?})", e.kind())),
        };
        if let Some(r) = riadok.filter(|_| novych > 0) {
            (self.posli)(SpravaS3::Zaznam(r));
        }
        Ok(polozky_zo_zoznamu(zoznam, &tituly, index))
    }

    /// **H83:** adresa uložená (alebo tokeny zabudnuté) mimo vlákna – telefón alebo PC, súbor; bez karty, len
    /// generácia v pamäti procesu ([`generacia_adresy`]) → [`VlaknoS3::zmena_nastaveni`]. **H163 (nález H159 D1):**
    /// volá sa pred **každým** použitím klienta – aj pred obnovou tokenu bez požiadavky (budenie H117, predohrev) a pred
    /// stavom: klient starého servera inak obnoví token a novú dvojicu uloží na kartu k novej adrese.
    fn over_zmenu_adresy(&mut self) {
        if self.priecinok_s3.as_deref().is_some_and(|p| generacia_adresy(p) != self.generacia_adresy) {
            self.zmena_nastaveni(false);
        }
    }

    /// Klient z adresy na karte (raz; po zmene adresy, zabudnutí alebo po hodine pri `https://` znova).
    fn klient(&mut self) -> Option<&mut lyra_s3::Klient> {
        // H83: adresa uložená mimo vlákna (telefón alebo PC, súbor) – bez karty, len generácia v pamäti procesu
        self.over_zmenu_adresy();
        if self.overenie_od.is_some_and(|t| t.elapsed() >= OVERENIE_PLATI) {
            self.klient = None;
            self.overenie_od = None;
        }
        if self.klient.is_none() {
            let (adresa, priecinok) = match adresa_a_priecinok(&self.m) {
                Ok((Some(a), p)) => (a, p),
                Ok((None, _)) => return None,
                Err(_) => {
                    self.chyba("klient", "karta");
                    return None;
                }
            };
            match self.novy_klient(&adresa) {
                Ok((k, https)) => {
                    self.klient = Some(k);
                    // H147: nové pripojenie – šírky náhľadov sa pred prvými obrázkami zistia znova (`/setup`)
                    self.nahlady_od = None;
                    self.overenie_od = https.then(Instant::now);
                    self.generacia_adresy = generacia_adresy(&priecinok);
                    self.priecinok_s3 = Some(priecinok);
                    self.adresa_klienta = Some(adresa);
                }
                Err(druh) => {
                    self.chyba("klient", druh);
                    return None;
                }
            }
        }
        self.klient.as_mut()
    }

    /// Klient pre adresu; `true` = `https://` s overovačom. R435: `https://` len s časom zo siete a zoznamom
    /// autorít; bez času sa nič nepošle.
    fn novy_klient(&self, adresa: &str) -> Result<(lyra_s3::Klient, bool), &'static str> {
        let overenie: Option<Overovac> = if adresa.starts_with("https://") {
            let teraz = cakaj_na_cas().ok_or("čas zo siete ešte nie je")?;
            let (o, _) = orchidea_siet::x509::Overenie::mozilla(teraz);
            Some(Box::new(o))
        } else {
            None
        };
        let https = overenie.is_some();
        let mut k = (self.vytvor)(adresa, overenie, Box::new(TokenyNaKarte::nove(self.m.clone())))
            .map_err(|e| druh_chyby(&e))?;
        // H93: platnosť tokenu z karty podľa času zo siete (hodiny po štarte nemusia sedieť)
        k.nastav_hodiny(Box::new(crate::plagaty::cas_zo_siete));
        Ok((k, https))
    }

    /// **H117:** čaká na príkaz relácie. Kým bola relácia S3 činná (posledný príkaz pred menej ako
    /// [`AKTIVITA_TOKENU`]) a platnosť tokenu je známa, vlákno sa zobudí pri 80 % platnosti a token obnoví vopred
    /// (`Klient::obnov_ak_treba`) – ďalšia požiadavka (OK na karte) už nečaká na obnovu. Inak spí na kanáli (chladný
    /// systém); po chybe obnovy ďalší pokus najskôr o [`ODSTUP_OBNOVY_TOKENU`]. `None` = kanál zavretý.
    fn cakaj_na_prikaz(&mut self, rx: &std::sync::mpsc::Receiver<PrikazS3>) -> Option<PrikazS3> {
        loop {
            // H163 (nález H159 D1): `do_obnovy` aj obnova nižšie idú priamo na klienta – najprv zmena mimo vlákna
            self.over_zmenu_adresy();
            let teraz = Instant::now();
            let do_obnovy = match self.posledny_prikaz {
                Some(t) if teraz.saturating_duration_since(t) < AKTIVITA_TOKENU => {
                    self.klient.as_mut().and_then(|k| k.do_obnovy())
                }
                _ => None,
            };
            let token = budenie_tokenu(do_obnovy, self.obnova_tokenu_neskor, teraz);
            // odložené hlásenia priebehu (sieť) – na ich termín
            let priebeh = self.odlozene_priebehy.najblizsi(teraz);
            // H181 D1: krok zberu Náhodného výberu na pozadí – po pokoji, odklade alebo vychladnutí
            let zber = self.budenie_zberu();
            let cakaj = match [token, priebeh, zber].into_iter().flatten().min() {
                Some(d) => d,
                None => return rx.recv().ok(),
            };
            match rx.recv_timeout(cakaj) {
                Ok(p) => return Some(p),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return None,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if priebeh.is_some_and(|d| d <= cakaj) {
                        self.odlozene_priebehy_znova();
                    }
                    if token.is_none_or(|d| d > cakaj) {
                        // slučka vlákna: bez príkazu → krok zberu (`Zije` sa nepočíta ako príkaz relácie)
                        if zber.is_some_and(|d| d <= cakaj) {
                            return Some(PrikazS3::Zije);
                        }
                        continue;
                    }
                    // H163 (nález H159 D1): adresa zmenená počas spánku (telefón, PC) – klient starého servera preč,
                    // skôr ako obnoví token a novú dvojicu uloží na kartu k novej adrese
                    self.over_zmenu_adresy();
                    let r = self.klient.as_mut().map(|k| k.obnov_ak_treba());
                    // obnovené → ďalšie budenie podľa novej platnosti; inak (chyba, netreba, bez klienta) s odkladom
                    // – H126: aj keď je obnovený token hneď zase na obnovu
                    let obnovene = matches!(r, Some(Ok(true)));
                    let do_obnovy =
                        if obnovene { self.klient.as_mut().and_then(|k| k.do_obnovy()) } else { None };
                    self.obnova_tokenu_neskor = odklad_obnovy_tokenu(obnovene, do_obnovy, Instant::now());
                    if let Some(Err(e)) = r {
                        let d = druh_chyby(&e);
                        (self.posli)(SpravaS3::Zaznam(format!("S3: obnova tokenu vopred zlyhala ({d})")));
                    }
                    self.zaznam_tokenu();
                }
            }
        }
    }

    /// **H117:** hlásenie priebehu na server; neprešlo pre sieť → odloží sa ([`OdlozenePriebehy`]). `pokus` = koľký
    /// ďalší pokus odloženého hlásenia (`None` = nové hlásenie prehrávača).
    fn priebeh(&mut self, p: lyra_s3::Priebeh, pokus: Option<usize>) {
        let Some(k) = self.klient() else { return };
        match k.priebeh(&p) {
            Ok(_) => {
                self.odlozene_priebehy.preslo(&p.polozka);
                if let Some(n) = pokus {
                    (self.posli)(SpravaS3::Zaznam(format!(
                        "S3: priebeh – odložené hlásenie ({}) prešlo na {}. ďalší pokus",
                        p.udalost.text(),
                        n + 1
                    )));
                }
            }
            Err(e) => {
                let d = druh_chyby(&e);
                self.chyba("priebeh", d);
                if !matches!(e, lyra_s3::Chyba::Siet { .. }) {
                    return;
                }
                let n = pokus.map_or(0, |n| n + 1);
                let udalost = p.udalost.text();
                let r = if self.odlozene_priebehy.odloz(p, n, Instant::now()) {
                    format!(
                        "S3: priebeh – hlásenie ({udalost}) odložené, znova o {} s",
                        ODSTUPY_PRIEBEHU[n].as_secs()
                    )
                } else {
                    format!(
                        "S3: priebeh – hlásenie ({udalost}) vzdané po {} ďalších pokusoch",
                        ODSTUPY_PRIEBEHU.len()
                    )
                };
                (self.posli)(SpravaS3::Zaznam(r));
            }
        }
    }

    /// H117: odložené hlásenia priebehu, ktorým prišiel termín – znova.
    fn odlozene_priebehy_znova(&mut self) {
        for (p, n) in self.odlozene_priebehy.na_rade(Instant::now()) {
            self.priebeh(p, Some(n));
        }
    }

    /// **H93:** prístupový token sa obnovil vopred (pred požiadavkou, bez 401) – riadok do záznamu; token nikdy.
    /// **H153:** aj zdroj každej obnovy – server, alebo dvojica z karty po inom klientovi (bez požiadavky na server).
    /// **H156:** aj dôvod zabudnutia tokenov ([`lyra_s3::DovodOdhlasenia`]).
    fn zaznam_tokenu(&mut self) {
        let Some(k) = self.klient.as_mut() else { return };
        let (vopred, zdroj, dovod) = (k.obnova_vopred(), k.zdroj_obnovy(), k.dovod_odhlasenia());
        let trvanie = k.trvanie_obnovy();
        if let Some(zostavalo) = vopred {
            (self.posli)(SpravaS3::Zaznam(format!(
                "S3: token obnovený vopred (platil ešte {} s)",
                zostavalo.as_secs()
            )));
        }
        // H163 (nález H159 d4): pri obnove zo servera aj trvanie pod zámkom – či stačí lehota pri konci procesu (za
        // zátvorkou – rozbor skúšky číta `S3: token obnovený (zdroj=…)` od začiatku riadku)
        if let Some(z) = zdroj {
            let ms = match (z, trvanie) {
                (lyra_s3::ZdrojObnovy::Server, Some(t)) => format!(" – pod zámkom {} ms", t.as_millis()),
                _ => String::new(),
            };
            (self.posli)(SpravaS3::Zaznam(format!("S3: token obnovený (zdroj={}){ms}", z.text())));
        }
        // H156 (nález H155 d4): prečo treba nové párovanie – pád uprostred obnovy (značka na karte) ≠ server odmietol
        if let Some(d) = dovod {
            (self.posli)(SpravaS3::Zaznam(d.text()));
        }
    }

    /// R436: nová adresa servera – overiť, spýtať sa servera (`/health`), až potom uložiť. Iný server = staré
    /// tokeny, merania a odtlačok profilu preč.
    fn adresa(&mut self, a: orchidea_tv::s3::AdresaServera) {
        let adresa = match over_adresu(a.ako_text()) {
            Ok(x) => x,
            Err(e) => {
                (self.posli)(SpravaS3::Zaznam(format!("S3: adresa – {e}")));
                return (self.posli)(SpravaS3::AdresaNeplatna);
            }
        };
        // A 3. 12. 2026: adresa, s ktorou sa spojenie nepodarí, sa uloží ako neoverená – Domov ju po štarte skúsi
        // znova ([`skuska_spojenia`]); do záznamu ide aj podrobný dôvod bez adresy
        let neoverena = |m: &M| {
            if let Ok(o) = m.otvor() {
                let _ = zapis_slot(o.priecinok(), NEOVERENA, adresa.as_bytes());
            }
        };
        let mut zaznam = Vec::new();
        let vysledok = over_server(&adresa, &mut |a| self.novy_klient(a), &mut zaznam);
        for z in zaznam {
            (self.posli)(SpravaS3::Zaznam(z));
        }
        let (k, https, adresa) = match vysledok {
            Ok(x) => x,
            Err((druh, _)) => {
                neoverena(&self.m);
                self.chyba("adresa", druh);
                return (self.posli)(SpravaS3::AdresaNeplatna);
            }
        };
        let doterajsia = adresa_servera(&self.m).ok().flatten();
        if doterajsia.as_deref() != Some(adresa.as_str()) {
            // H71: iný server – domov v RAM preč (kartu zmaže `zabudni`)
            self.zabudni_domov(false);
            if zabudni(&self.m).is_err() {
                return self.chyba("adresa", "karta");
            }
        }
        if uloz_adresu_servera(&self.m, &adresa).is_err() {
            return self.chyba("adresa", "karta");
        }
        self.klient = Some(k);
        // H152 (nález H150 d2): nové pripojenie aj tu (adresa nastavená vláknom – párovanie) – šírky náhľadov sa
        // pred prvými obrázkami zistia znova (`/setup`), nie až po 10 min
        self.nahlady_od = None;
        self.overenie_od = https.then(Instant::now);
        // H83: zmenu zapísalo samo vlákno – generácia a adresa nového klienta (klient() ju už znova nerieši)
        if let Ok((_, p)) = adresa_a_priecinok(&self.m) {
            self.generacia_adresy = generacia_adresy(&p);
            self.priecinok_s3 = Some(p);
        }
        self.adresa_klienta = Some(adresa);
        self.stav();
    }

    /// **H83:** nastavenia zmenené mimo vlákna (telefón alebo PC – H79, súbor na karte, Nastavenia TV). Iná (alebo
    /// zabudnutá) adresa servera ako adresa klienta = klient, pamäť domova (RAM aj karta – pri inom serveri
    /// neplatí), obrázky, index knižnice a tituly zoznamov preč; ďalší príkaz sa pripojí nanovo. Tá istá adresa =
    /// nič. `ohlas` = potom `SpravaS3::Stav` (príkaz [`PrikazS3::ZmenaNastaveni`]).
    fn zmena_nastaveni(&mut self, ohlas: bool) {
        let (adresa, p) = match adresa_a_priecinok(&self.m) {
            Ok(x) => x,
            Err(_) => {
                // H163 (nález H159 D1): zmena mimo vlákna, ale novú adresu nevidno (karta) – klient starej adresy
                // radšej preč (nič neobnoví, nepošle ani neuloží); ďalší príkaz sa pripojí nanovo
                if self.priecinok_s3.as_deref().is_some_and(|p| generacia_adresy(p) != self.generacia_adresy)
                {
                    self.klient = None;
                    self.overenie_od = None;
                }
                return self.chyba("nastavenia", "karta");
            }
        };
        let g = generacia_adresy(&p);
        let zmenena = g != self.generacia_adresy;
        self.generacia_adresy = g;
        self.priecinok_s3 = Some(p);
        let ina = adresa.is_none() || adresa != self.adresa_klienta;
        // H163 (nález H159 D1): tá istá adresa, ale zmena mimo vlákna a tokeny na karte zmazané (zabudnutie a nové
        // uloženie tej istej adresy) – klient s tokenmi v pamäti preč (stav by hlásil „spárované“), pamäť domova
        // ostáva; tá istá adresa uložená znova s tokenmi na karte = nič (H83)
        if zmenena
            && !ina
            && self.klient.is_some()
            && matches!(TokenyNaKarte::nove(self.m.clone()).nacitaj(), Ok(None))
        {
            self.klient = None;
            self.overenie_od = None;
            // H181 d15: nové párovanie – zásobníky Náhodného výberu patria starému
            self.nahodne.zabudni_zasobniky();
        }
        // bez klienta (domov v pamäti z karty – predohrev): adresa domova nie je známa – pamäť sa načíta znova
        if zmenena
            && ina
            && (self.klient.is_some() || self.adresa_klienta.is_some() || self.pamat_domova.obsah().is_some())
        {
            let mal_klienta = self.klient.is_some();
            self.klient = None;
            self.overenie_od = None;
            self.adresa_klienta = None;
            self.zabudni_domov(true);
            self.pamat_obrazkov = PamatObrazkov::default();
            self.originaly_obrazkov = false;
            self.index_kniznice = None;
            self.pamat_zoznamov.clear();
            self.verzie_zoznamov.clear();
            self.zoznamy_v_pamati = None;
            // H181 d15: id titulov a kurzory zásobníkov patria starému serveru
            self.nahodne.zabudni_zasobniky();
            self.oblubene_servera = None;
            (self.posli)(SpravaS3::Zaznam(format!(
                "S3: adresa servera zmenená mimo S3 (telefón, PC alebo Nastavenia){} – pamäť domova S3 zahodená, \
                 pripojenie nanovo",
                if mal_klienta { " – starý klient zahodený" } else { "" }
            )));
        }
        if ohlas {
            self.stav();
        }
    }

    fn stav(&mut self) {
        // H163 (nález H159 D1): adresa alebo tokeny zmenené mimo vlákna – klient starého servera nehlási „spárované“
        self.over_zmenu_adresy();
        // H71: s klientom v pamäti bez karty (tokeny drží klient – z karty len prvýkrát); inak z karty
        let (server, zariadenie) = match self.klient.as_mut() {
            Some(k) => (true, k.zariadenie()),
            None => {
                let server = adresa_servera(&self.m).ok().flatten().is_some();
                let z = if server {
                    TokenyNaKarte::nove(self.m.clone())
                        .nacitaj()
                        .map(|t| t.and_then(|t| t.zariadenie))
                        .map_err(lyra_s3::Chyba::Ulozenie)
                } else {
                    Ok(None)
                };
                (server, z)
            }
        };
        let sparovane = match zariadenie {
            Ok(z) => z.is_some(),
            // H163 (nález H159 D2): tokeny na karte sa nedajú prečítať (2. oddiel sa nedá pripojiť, chyba čítania) –
            // to nie je „nespárované“: žiadne párovanie (nový kód = ďalšie zariadenie na serveri), hláška o karte
            Err(lyra_s3::Chyba::Ulozenie(e)) if karta_tokenov_nedostupna(&e) => {
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: tokeny – 2. oddiel karty sa nedá pripojiť alebo prečítať ({}) – párovanie sa nespúšťa",
                    kod_io(&e)
                )));
                return (self.posli)(SpravaS3::KartaNedostupna);
            }
            // oba sloty poškodené (H163: `InvalidData`) – tokeny sú preč, nové párovanie áno
            Err(lyra_s3::Chyba::Ulozenie(_)) => {
                (self.posli)(SpravaS3::Zaznam(
                    "S3: tokeny na karte poškodené (oba sloty) – treba nové párovanie".into(),
                ));
                false
            }
            Err(_) => false,
        };
        (self.posli)(SpravaS3::Stav { server, sparovane });
        // H147: otvorenie S3 = pripojenie – šírky náhľadov znova pred ďalšími obrázkami, ak sa vlákno nepýtalo nedávno
        self.nahlady_znova |= self.nahlady_od.is_some_and(|t| t.elapsed() >= NAHLADY_ZNOVA_PO);
        // H95: nastavenie knižníc relácii (po stave – domov naň nečaká); z karty len prvýkrát
        let t = self.nastavenie_kniznice().to_string();
        let nahodny = orchidea_tv::s3::FiltreNahodneho::z_nastavenia(
            nastavenie_zalozky(&t, KLUC_NAHODNEHO).unwrap_or_default(),
        );
        if !t.is_empty() {
            (self.posli)(SpravaS3::NastavenieKniznice(t));
        }
        // H99: strany knižnice z karty (raz za beh) – otvorenie Filmov potom z pamäte aj bez predohrevu
        if sparovane {
            self.kniznice_z_karty();
            // H181 D4 (návrh H172 3.4): zásobník uložených filtrov Náhodného výberu vopred – strany až v pokoji,
            // chlade a bez filmu (zber na pozadí); prvé návrhy potom z viacerých strán, nie z prvých 200 titulov
            self.nahodne_vopred(&nahodny);
        }
    }

    /// **H95:** nastavenie knižníc z pamäte vlákna, prvýkrát z karty (poškodené = prázdne). **H101 (nález 6):**
    /// chyba čítania karty sa nezapamätá – teraz prázdne, nabudúce znova z karty (predtým sa zapamätalo prázdne
    /// a ďalšie uloženie zmazalo nastavenie druhej záložky).
    fn nastavenie_kniznice(&mut self) -> &str {
        // H109: nezapísaná zmena (chyba karty) – teraz príležitosť zapísať ju (zlúčená s kartou)
        if let Some(n) = self.kniznica_neulozena.clone() {
            self.zapis_nastavenie_kniznice(n);
        }
        if self.nastavenie_kniznice.is_none() {
            match citaj_nastavenie_kniznice(&self.m) {
                Ok(t) => self.nastavenie_kniznice = Some(t.unwrap_or_default()),
                Err(_) => return "",
            }
        }
        self.nastavenie_kniznice.as_deref().unwrap_or_default()
    }

    /// **H95, H101 (nález 6), H109 (nález kontroly H108 6):** zapíše riadky záložiek `nove` na kartu – zlúčené so
    /// slotom `KNIZNICA` prečítaným tesne pred zápisom (iné záložky ostanú). Pri chybe čítania sa nezapíše nič
    /// (zlúčenie s prázdnym by zmazalo nastavenie druhej záložky); pri chybe čítania aj zápisu ostanú riadky v pamäti
    /// vlákna aj ako nezapísané ([`VlaknoS3::kniznica_neulozena`]) – zapíšu sa pri ďalšej príležitosti. Predtým
    /// ostali len v pamäti: rovnaké uloženie potom skončilo skoro (na kartu nikdy) a iné uloženie pamäť prepísalo
    /// kartou (skoršia zmena sa stratila).
    fn zapis_nastavenie_kniznice(&mut self, nove: String) {
        let opakovanie = self.kniznica_neulozena.take().is_some();
        let stare = match citaj_nastavenie_kniznice(&self.m) {
            Ok(s) => s.unwrap_or_default(),
            Err(e) => {
                if let Some(v_pamati) = self.nastavenie_kniznice.as_mut() {
                    *v_pamati = zluc_nastavenie_kniznice(v_pamati, &nove);
                }
                self.kniznica_neulozena = Some(nove);
                return (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: nastavenie knižnice – neuložené, karta sa nedá čítať ({})",
                    e.kind()
                )));
            }
        };
        let t = zluc_nastavenie_kniznice(&stare, &nove);
        self.nastavenie_kniznice = Some(t.clone());
        if t == stare {
            return;
        }
        match uloz_nastavenie_kniznice(&self.m, &t) {
            Ok(()) if opakovanie => {
                (self.posli)(SpravaS3::Zaznam("S3: nastavenie knižnice – uložené po chybe karty".into()))
            }
            Ok(()) => {}
            Err(e) => {
                // príliš dlhé nastavenie sa nezapíše nikdy – neopakuje sa
                if e.kind() != io::ErrorKind::InvalidInput {
                    self.kniznica_neulozena = Some(nove);
                }
                (self.posli)(SpravaS3::Zaznam(format!("S3: nastavenie knižnice – neuložené ({})", e.kind())))
            }
        }
    }

    /// R432 + H71: profil schopností – overený profil (odoslaný alebo nezmenený) platí v pamäti vlákna deň pre to
    /// isté zariadenie: vtedy nič (bez V4L2, karty a riadku profilu). Inak profil krabičky, porovnanie s kartou
    /// a pri zmene odoslanie (R432); do záznamu čas.
    fn profil_prikaz(&mut self) {
        let zariadenie = self.klient.as_mut().and_then(|k| k.zariadenie().ok().flatten());
        // H83: aj iný výstup HDMI (EDID, režim) = profil znova
        let hdmi = (self.hdmi)();
        if profil_plati(&self.profil_overeny, zariadenie.as_deref(), hdmi) {
            return;
        }
        let od = Instant::now();
        let s = (self.profil)(&self.m);
        let m = self.m.clone();
        let Some(k) = self.klient() else { return self.chyba("profil", "bez servera") };
        let r = posli_profil(k, &m, &s);
        let zariadenie = k.zariadenie().ok().flatten();
        match r {
            Ok(b) => {
                self.profil_overeny = zariadenie.map(|z| (Instant::now(), z, hdmi));
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: profil schopností overený za {} ms (V4L2, karta{}) – ďalší deň z pamäte",
                    od.elapsed().as_millis(),
                    if b { ", server" } else { "" }
                )));
                (self.posli)(SpravaS3::Profil(b))
            }
            Err(_) => self.chyba("profil", "server alebo karta"),
        }
    }

    /// H71: zabudne domov v pamäti (RAM, `ETag`, stav obnovy, overený profil); s `karta` aj zápis na karte –
    /// odhlásenie, iný server, server zariadenie odhlásil.
    fn zabudni_domov(&mut self, karta: bool) {
        self.pamat_domova.nastav(None);
        self.etag_domova = None;
        self.telo_domova = None;
        self.domov_na_karte = None;
        self.obnova_domova = None;
        self.profil_overeny = None;
        // H99: aj strany knižnice a Moje zoznamy (iný používateľ alebo server)
        self.pamat_kniznic.zabudni();
        self.zoznamy_v_pamati = None;
        if karta && zmaz_domov(&self.m).is_err() {
            self.chyba("domov", "karta");
        }
        if karta && crate::s3_pamat::zmaz_z_karty(&self.m).is_err() {
            self.chyba("knižnica", "karta");
        }
    }

    /// **H99:** strany knižnice z karty do RAM (raz za beh procesu) – riadok do záznamu.
    fn kniznice_z_karty(&mut self) {
        if let Some(r) = self.pamat_kniznic.nacitaj_z_karty(&self.m) {
            (self.posli)(SpravaS3::Zaznam(r));
        }
    }

    /// **H99:** strana knižnice zo servera – najprv relácii, potom prvá strana Filmov či Seriálov (kľúč filtra) do
    /// pamäte a na kartu (len pri zmene).
    fn strana_kniznice(&mut self, f: Box<lyra_s3::FilterPoloziek>) {
        let kluc = crate::s3_pamat::kluc(&f);
        if kluc.is_some() {
            self.kniznice_z_karty();
        }
        let Some(k) = self.klient() else { return self.chyba("knižnica", "bez servera") };
        let (u, ulozit) = match k.polozky(&f) {
            Ok(strana) => {
                // H121: raz za beh – posiela server krajinu pôvodu v súhrne? (bez hodnôt; filter krajiny v krabičke)
                if !self.krajiny_opisane && !strana.polozky.is_empty() {
                    self.krajiny_opisane = true;
                    let s_krajinou = strana.polozky.iter().filter(|p| !p.krajiny.is_empty()).count();
                    (self.posli)(SpravaS3::Zaznam(format!(
                        "S3: súhrn – krajina pôvodu v {s_krajinou} z {} titulov",
                        strana.polozky.len()
                    )));
                }
                let ulozit = kluc.map(|kl| (kl, strana.clone()));
                (orchidea_tv::s3::UdalostKniznice::Strana(f, Box::new(strana)), ulozit)
            }
            Err(e) => {
                let d = druh_chyby(&e);
                self.chyba("knižnica", d);
                (orchidea_tv::s3::UdalostKniznice::Chyba(f), None)
            }
        };
        (self.posli)(SpravaS3::Kniznica(u));
        if let Some((kl, strana)) = ulozit {
            self.pamat_kniznic.vloz(kl, strana);
            if let Some(r) = self.pamat_kniznic.uloz_na_kartu(&self.m) {
                (self.posli)(SpravaS3::Zaznam(r));
            }
        }
    }

    /// R433 + **H71:** domov servera – podmienene (`ETag`, RFC 9110 13.1.2), rovnaké telo sa znova nerozoberá;
    /// výsledok do pamäte (RAM vždy, karta len pri zmene obsahu – až po relácii), relácii (nie pri predohreve)
    /// a riadok s rozpisom času – klient, požiadavky (DNS, TCP, TLS, server, prenos), JSON, obsah, karta.
    fn domov(&mut self, predohrev: bool) {
        let od = Instant::now();
        let _ = vezmi_merania();
        let etag = self.etag_domova.clone();
        let pamat = self.pamat_domova.citaj();
        let Some(k) = self.klient() else {
            if !predohrev {
                self.chyba("domov", "bez servera");
            }
            return;
        };
        let klient_ms = od.elapsed().as_millis();
        let r = k.domov_podmienene(etag.as_deref());
        let mut json = Duration::ZERO;
        let mut telo_kb = 0;
        let z_ram = pamat.filter(|u| u.zdroj == ZdrojDomova::Server);
        let (d, ako) = match r {
            // 304 – nezmenený (RAM zo servera v tomto behu)
            Ok(None) if z_ram.is_some() => (z_ram.map(|u| u.domov).unwrap_or_default(), "304"),
            Ok(Some((telo, etag))) if z_ram.is_some() && self.telo_domova == Some(odtlacok_bajtov(&telo)) => {
                self.etag_domova = etag;
                (z_ram.map(|u| u.domov).unwrap_or_default(), "telo rovnaké")
            }
            Ok(x) => {
                let Some((telo, etag)) = x else {
                    // 304 bez domova v pamäti (nemalo by nastať) – nabudúce bez ETag
                    self.etag_domova = None;
                    return self.chyba("domov", "nečakaná odpoveď");
                };
                telo_kb = telo.len() / 1024;
                let t = Instant::now();
                let d = match lyra_s3::typy::rozober_domov(&telo) {
                    Ok(d) => d,
                    Err(e) => {
                        let d = druh_chyby(&e);
                        return self.chyba("domov", d);
                    }
                };
                json = t.elapsed();
                self.etag_domova = etag;
                self.telo_domova = Some(odtlacok_bajtov(&telo));
                (self.dopln_domov(d), "rozobraté")
            }
            Err(e) => {
                let druh = druh_chyby(&e);
                // H71: server zariadenie odhlásil – pamäť preč, relácia dostane stav (párovanie)
                if matches!(e, lyra_s3::Chyba::Odhlasene(_) | lyra_s3::Chyba::Nesparovane) {
                    self.zabudni_domov(true);
                    if !predohrev {
                        self.chyba("domov", druh);
                    }
                    return self.stav();
                }
                if predohrev {
                    return (self.posli)(SpravaS3::Zaznam(format!(
                        "S3: predohrev – domov zo servera nie ({druh})"
                    )));
                }
                return self.chyba("domov", druh);
            }
        };
        let siet_ms = od.elapsed().as_millis();
        let t = Instant::now();
        let (zapis, obsah) = domov_na_ulozenie(&d);
        let obsah_ms = t.elapsed().as_millis();
        let predtym = self.pamat_domova.obsah();
        let zmena = predtym.map(|x| x.0) != Some(obsah);
        let n = d.polozky.len();
        if predohrev {
            self.pamat_domova.nastav(Some(UlozenyDomov {
                domov: d,
                obsah,
                od: Instant::now(),
                zdroj: ZdrojDomova::Server,
            }));
        } else {
            self.pamat_domova.nastav(Some(UlozenyDomov {
                domov: d.clone(),
                obsah,
                od: Instant::now(),
                zdroj: ZdrojDomova::Server,
            }));
            (self.posli)(SpravaS3::Domov(orchidea_tv::s3::UdalostDomovaS3::Udaje(Box::new(d))));
        }
        self.obnova_domova = Some(Instant::now());
        // karta až po relácii (obrazovka na zápis nečaká), len pri zmene obsahu
        let karta = if self.domov_na_karte == Some(obsah) {
            "bez zmeny".to_string()
        } else {
            let t = Instant::now();
            match uloz_domov(&self.m, &zapis) {
                Ok(()) => {
                    self.domov_na_karte = Some(obsah);
                    format!("zapísaný za {} ms ({} kB)", t.elapsed().as_millis(), zapis.len() / 1024)
                }
                Err(e) => format!("nezapísaný ({:?})", e.kind()),
            }
        };
        let (m, prenos) = vezmi_merania();
        (self.posli)(SpravaS3::Zaznam(format!(
            "S3: domov{} – {siet_ms} ms po údaje: klient {klient_ms} ms · {} · telo {telo_kb} kB {ako}, JSON {} ms · \
             obsah {} ({n} položiek, odtlačok {obsah_ms} ms; v pamäti bol: {}) · karta {karta}",
            if predohrev { " (predohrev)" } else { "" },
            text_rozpisu(&m, prenos),
            json.as_millis(),
            if zmena { "zmenený" } else { "nezmenený" },
            predtym.map_or("nič", |x| x.1.text()),
        )));
    }

    /// R433: domov zo servera – diagnostika blokov (raz za beh) a záchranné rady KLÍČa, keď bloky nemajú karty.
    fn dopln_domov(&mut self, d: lyra_s3::Domov) -> lyra_s3::Domov {
        // diagnostika blokov bez názvov a hodnôt (6. 12.: domov servera bez kariet) – tvary raz
        let diag = d.diagnostika();
        let n = if self.domov_opisany { 1 } else { diag.len() };
        self.domov_opisany = true;
        for r in diag.into_iter().take(n) {
            (self.posli)(SpravaS3::Zaznam(format!("S3: {r}")));
        }
        // vlastník 6. 12.: rady domova nikdy prázdne – keď sa bloky servera nespárovali, KLÍČ zostaví
        // Pokračovať · Ďalšia epizóda · Chcem vidieť (z user_data) a Novo pridané filmy/seriály
        let mut d = d;
        if !d.ma_karty() {
            let novo = |k: &mut lyra_s3::Klient, druh: &str| {
                let f = lyra_s3::FilterPoloziek {
                    druh: Some(druh.into()),
                    triedenie: Some("added".into()),
                    poradie: Some("desc".into()),
                    limit: Some(20),
                    ..Default::default()
                };
                k.polozky(&f).map(|s| s.polozky).unwrap_or_default()
            };
            let (filmy, serialy) = match self.klient() {
                Some(k) => (novo(k, "movie"), novo(k, "series")),
                None => (Vec::new(), Vec::new()),
            };
            let pred = d.bloky.len();
            d.pridaj_rady_klica(filmy, serialy);
            (self.posli)(SpravaS3::Zaznam(format!(
                "S3: domov – rady KLÍČa {} (bloky servera bez kariet)",
                d.bloky.len() - pred
            )));
        }
        d
    }

    /// **H71:** predohrev – domov S3 do pamäte pred kliknutím: karta → RAM (bez siete), keď RAM nemá nič; potom
    /// zo servera, ak posledná obnova je staršia ako [`PREDOHREV_PO`], krabička nie je teplá a je spárovaná (bez
    /// adresy alebo tokenov nič – ani chyba): najprv profil schopností (raz za beh – [`PLATNOST_PROFILU`]), potom
    /// domov. Relácii nič – len riadky do záznamu.
    fn predohrev(&mut self) {
        // H117: prístupový token obnoviť vopred už pri predohreve (Domov zameraný na Server médií) – po 80 % platnosti,
        // nie až pri prvej požiadavke po vypršaní (denník 02 X96 8. 12. 20:22: „token obnovený vopred (platil ešte
        // 0 s)“); riadok do záznamu dá slučka vlákna (`zaznam_tokenu`). Len existujúci klient – kvôli tokenu sa karta
        // nečíta. H163 (nález H159 D1): najprv zmena adresy mimo vlákna (klient starého servera preč).
        self.over_zmenu_adresy();
        if let Some(k) = self.klient.as_mut()
            && let Err(e) = k.obnov_ak_treba()
            && !matches!(e, lyra_s3::Chyba::Nesparovane)
        {
            let d = druh_chyby(&e);
            (self.posli)(SpravaS3::Zaznam(format!("S3: predohrev – obnova tokenu zlyhala ({d})")));
        }
        if self.pamat_domova.obsah().is_none() && self.klient.is_none() {
            if self.predohrev_naprazdno.is_some_and(|t| t.elapsed() < PREDOHREV_PO) {
                return;
            }
            self.predohrev_naprazdno = Some(Instant::now());
        }
        if self.pamat_domova.obsah().is_none() {
            let t = Instant::now();
            match nacitaj_domov(&self.m) {
                Ok(Some((d, obsah))) => {
                    let n = d.polozky.len();
                    self.pamat_domova.nastav(Some(UlozenyDomov {
                        domov: d,
                        obsah,
                        od: Instant::now(),
                        zdroj: ZdrojDomova::Karta,
                    }));
                    self.domov_na_karte = Some(obsah);
                    (self.posli)(SpravaS3::Zaznam(format!(
                        "S3: predohrev – domov z karty do RAM ({n} položiek) za {} ms",
                        t.elapsed().as_millis()
                    )));
                }
                Ok(None) => {}
                Err(e) => (self.posli)(SpravaS3::Zaznam(format!("S3: predohrev – karta ({:?})", e.kind()))),
            }
        }
        if self.obnova_domova.is_some_and(|t| t.elapsed() < PREDOHREV_PO) {
            return;
        }
        if (self.teplo)() {
            return (self.posli)(SpravaS3::Zaznam("S3: predohrev – krabička je teplá, server počká".into()));
        }
        if self.klient.is_none() && adresa_servera(&self.m).ok().flatten().is_none() {
            return;
        }
        let sparovane = self.klient().and_then(|k| k.zariadenie().ok().flatten()).is_some();
        if sparovane {
            // profil schopností raz po štarte (V4L2, karta) – otvorenie S3 ho potom má v pamäti vlákna
            self.profil_prikaz();
            // H95: aj nastavenie knižníc (karta raz) – stav pri otvorení S3 ho potom pošle z pamäte
            let _ = self.nastavenie_kniznice();
            // H99: aj strany knižnice (karta raz)
            self.kniznice_z_karty();
            self.domov(true);
        }
    }

    fn prikaz(&mut self, p: PrikazS3) {
        match p {
            PrikazS3::Stav => self.stav(),
            PrikazS3::Adresa(a) => self.adresa(a),
            PrikazS3::ZmenaNastaveni => self.zmena_nastaveni(true),
            PrikazS3::Parovanie { .. } | PrikazS3::Zije => {}
            // H71: profil deň z pamäte vlákna; domov podmienene, do pamäte a s rozpisom času
            PrikazS3::Profil => self.profil_prikaz(),
            PrikazS3::Domov => self.domov(false),
            PrikazS3::Predohrev => self.predohrev(),
            PrikazS3::Obrazok { ziadost, mierka } => {
                let sirka = ((ziadost.sirka as f32 * mierka).ceil() as usize).max(1);
                // H93: šírka, ktorú server berie (neoverené – nahor na krok ako doteraz); nejdú → originál
                let w = if self.originaly_obrazkov {
                    None
                } else {
                    let s =
                        self.sirky_obrazkov.as_ref().map_or(lyra_s3::SirkyServera::Nezname, |x| x.1.clone());
                    // H147: pozadie stačí ~1280 (najviac 1920)
                    if ziadost.sirka >= lyra_s3::obrazky::SIRKA_POZADIA {
                        s.sirka_pozadia(sirka)
                    } else {
                        s.sirka(sirka)
                    }
                };
                let zmensene = w.is_some();
                let kluc = PamatObrazkov::kluc(&ziadost.odkaz, w);
                if let Some(p) = self.pamat_obrazkov.najdi(&kluc).and_then(|b| dekoduj_plagat(b, sirka).ok())
                {
                    return (self.posli)(SpravaS3::Obrazok(ziadost.id, p));
                }
                let Some(k) = self.klient() else { return };
                let mut r =
                    stiahni_obrazok(k, &ziadost.odkaz, w).and_then(|b| Ok((dekoduj_plagat(&b, sirka)?, b)));
                let mut kluc = kluc;
                // zmenšenie servera nejde (iná šírka, formát) → odteraz originály, tento obrázok hneď znova
                if r.is_err() && zmensene {
                    r = stiahni_obrazok(k, &ziadost.odkaz, None)
                        .and_then(|b| Ok((dekoduj_plagat(&b, sirka)?, b)));
                    kluc = PamatObrazkov::kluc(&ziadost.odkaz, None);
                    if r.is_ok() {
                        self.originaly_obrazkov = true;
                        (self.posli)(SpravaS3::Zaznam(
                            "S3: obrázky – zmenšené zo servera nejdú, beriem originály".into(),
                        ));
                    }
                }
                match r {
                    Ok((p, b)) => {
                        self.pamat_obrazkov.vloz(kluc, b);
                        (self.posli)(SpravaS3::Obrazok(ziadost.id, p))
                    }
                    Err(_) => self.chyba("obrázok", "server alebo formát"),
                }
            }
            // R444: obsluhuje slučka vlákna (`prepojenie`) – sem sa nedostane; H42 `Obrazky` tiež
            PrikazS3::Prepoj(_) | PrikazS3::Obrazky { .. } => {}
            PrikazS3::VelkostTitulkov(t) => {
                let ok = self.m.otvor().and_then(|o| uloz_velkost_titulkov(o.priecinok(), t)).is_ok();
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: nastavenia – veľkosť titulkov {}",
                    if ok { "uložená" } else { "sa neuložila (karta)" }
                )));
            }
            // H99: prvá strana Filmov a Seriálov aj do pamäte (RAM, karta)
            PrikazS3::Polozky(f) => self.strana_kniznice(f),
            PrikazS3::Nastavenia => self.nastavenia(),
            PrikazS3::Jazyk { zvuk, jazyk } => {
                // H168: predvoľby stôp sa zmenili – pred ďalším filmom znova zo servera
                self.predvolby_stop = None;
                self.jazyk(zvuk, jazyk)
            }
            PrikazS3::Odhlas => {
                if let Some(k) = self.klient.as_mut() {
                    let _ = k.odhlas();
                }
                self.klient = None;
                self.odlozene_priebehy = OdlozenePriebehy::default();
                self.overenie_od = None;
                let mut chyba = TokenyNaKarte::nove(self.m.clone()).zmaz().is_err();
                if let Ok(o) = self.m.otvor() {
                    chyba |= zmaz_slot(o.priecinok(), PROFIL).is_err();
                }
                if chyba {
                    self.chyba("odhlásiť", "karta");
                }
                // H71: domov odhláseného používateľa preč (RAM aj karta)
                self.zabudni_domov(true);
                // H181 d15: zásobníky Náhodného výberu patria odhlásenému (nové párovanie môže byť iný používateľ)
                self.nahodne.zabudni_zasobniky();
                self.oblubene_servera = None;
                (self.posli)(SpravaS3::Zaznam("S3: odhlásené – adresa servera ostáva".into()));
                self.stav();
            }
            PrikazS3::Polozka(id) => {
                let opisat = !self.detail_opisany;
                let Some(k) = self.klient() else { return self.chyba("detail", "bez servera") };
                // diagnostika raz za beh: mená polí detailu bez hodnôt (či server posiela externé id – obľúbené)
                let r = if opisat {
                    k.polozka_s_tvarom(&id).map(|(d, t)| (d, Some(t)))
                } else {
                    k.polozka(&id).map(|d| (d, None))
                };
                match r {
                    Ok((d, tvar)) => {
                        if let Some(t) = tvar {
                            self.detail_opisany = true;
                            // H121: mená všetkých polí (32 polí detailu ≈ 600 znakov) – či server posiela krajinu
                            let t: String = t.chars().take(1200).collect();
                            (self.posli)(SpravaS3::Zaznam(format!("S3: detail – polia {t}")));
                        }
                        (self.posli)(SpravaS3::Detail(orchidea_tv::s3::UdalostDetailuS3::Udaje(Box::new(d))))
                    }
                    Err(e) => {
                        let d = druh_chyby(&e);
                        self.chyba("detail", d)
                    }
                }
            }
            // H117: detail vopred – len do pamäte relácie; chyba len do záznamu (obrazovka nič nečaká)
            PrikazS3::DetailVopred(id) => {
                // H154 (nález H151 d4): v teple nie – rovnaké pravidlo tepla ako predohrev a plagáty (čidlo jadra
                // a cieľ strážcu); OK na karte ide na server ako pred H117
                if (self.teplo)() {
                    if !self.detail_vopred_v_teple {
                        self.detail_vopred_v_teple = true;
                        (self.posli)(SpravaS3::Zaznam(
                            "S3: detail vopred – krabička je teplá, vynechané".into(),
                        ));
                    }
                    return;
                }
                self.detail_vopred_v_teple = false;
                let t = Instant::now();
                let Some(k) = self.klient() else { return };
                match k.polozka(&id) {
                    Ok(d) => {
                        (self.posli)(SpravaS3::Zaznam(format!(
                            "S3: detail vopred (id skryté) · {} ms",
                            t.elapsed().as_millis()
                        )));
                        (self.posli)(SpravaS3::DetailVopred(Box::new(d)));
                    }
                    Err(e) => {
                        let d = druh_chyby(&e);
                        let p = podrobnosti_siete().map(|p| format!(" – {p}")).unwrap_or_default();
                        (self.posli)(SpravaS3::Zaznam(format!("S3: detail vopred – chyba ({d}){p}")));
                    }
                }
            }
            PrikazS3::Plan { polozka, od_zaciatku } => self.plan(polozka, od_zaciatku, VolbyFilmu::default()),
            PrikazS3::PlanSerialu { serial } => self.plan_serialu(&serial),
            PrikazS3::PlanVolby { polozka, od_zaciatku, subor, zvuk, titulky } => {
                let volby = self.volby_z_detailu(&polozka, subor, zvuk, titulky);
                self.plan(polozka, od_zaciatku, volby)
            }
            PrikazS3::Zoznamy => self.zoznamy(),
            PrikazS3::Zanre => {
                // H101 (nález 8): chyba ≠ „server žánre nemá“ – relácia ich po chybe nezapamätá
                let (sprava, riadok) = match self.klient().map(|k| k.zanre()) {
                    Some(Ok(z)) => {
                        let n = z.len();
                        (SpravaS3::Zanre(z), format!("S3: žánre {n}"))
                    }
                    Some(Err(e)) => (SpravaS3::ZanreChyba, format!("S3: žánre – chyba ({})", druh_chyby(&e))),
                    None => (SpravaS3::ZanreChyba, "S3: žánre – bez spojenia".into()),
                };
                (self.posli)(SpravaS3::Zaznam(riadok));
                (self.posli)(sprava);
            }
            PrikazS3::NahodneNavrhy { filtre, vynechat } => self.nahodne_navrhy(&filtre, &vynechat),
            PrikazS3::NahodneVopred(filtre) => self.nahodne_vopred(&filtre),
            // H172 (bod 7): nový zoznam na serveri (nie je idempotentný – po chybe sa neopakuje); Moje zoznamy znova
            PrikazS3::NovyZoznam(meno) => {
                let r = match self.klient() {
                    Some(k) => k.zoznam_novy(&meno, None, None).map(|_| ()),
                    None => Err(lyra_s3::Chyba::Nesparovane),
                };
                (self.posli)(SpravaS3::Zaznam(match &r {
                    Ok(()) => "S3: nový zoznam vytvorený na serveri".to_string(),
                    Err(e) => format!("S3: nový zoznam – chyba ({})", druh_chyby(e)),
                }));
                // H190 D3: výsledok relácii (chyba v poli mena); 422 = meno server neprijal
                (self.posli)(SpravaS3::NovyZoznam(match &r {
                    Ok(()) => None,
                    Err(e) if e.stav() == Some(422) => Some("s3.zoznamy.meno_neplatne"),
                    Err(_) => Some("s3.zoznamy.nevytvoreny"),
                }));
                if r.is_ok() {
                    self.zoznamy();
                }
            }
            PrikazS3::Oznac { polozka, co, zapnut, detail } => {
                use orchidea_tv::s3::Oznacenie as O;
                let r = match self.klient() {
                    Some(k) => match co {
                        O::Oblubene => k.oblubene(&polozka, zapnut),
                        O::ChcemVidiet => k.chcem_vidiet(&polozka, zapnut),
                        O::Pozrete => k.pozrete(&polozka, zapnut),
                    },
                    None => Err(lyra_s3::Chyba::Nesparovane),
                };
                let ok = r.is_ok();
                (self.posli)(SpravaS3::Zaznam(match &r {
                    Ok(()) => format!("S3: označené {co:?} = {zapnut}"),
                    Err(e) => format!("S3: označiť {co:?} – chyba ({})", druh_chyby(e)),
                }));
                (self.posli)(SpravaS3::Oznacene { polozka: polozka.clone(), co, zapnute: zapnut, ok });
                if detail {
                    self.prikaz(PrikazS3::Polozka(polozka));
                }
            }
            PrikazS3::Nahodny(f) => {
                let nahoda = nahodne_cislo();
                let z_indexu = self.index_kniznice.as_ref().and_then(|(_, cely, i)| {
                    (jednoduchy_nahodny(&f) && cely.elapsed() < PLATNOST_CELEHO_INDEXU)
                        .then(|| nahodny_z_indexu(i, f.druh.as_deref(), f.krajina.as_deref(), nahoda))
                });
                let (id, riadok) = match z_indexu {
                    Some(id) => (id, "S3: náhodný výber – z indexu knižnice".to_string()),
                    None => {
                        // H154: pomer filmov a seriálov z indexu (aj staršieho) – z ľavého menu potom len jeden
                        // druh; H158 (nález H157 d6): počíta sa len keď index nevybral (zoradenie celého indexu)
                        let pomer = self.index_kniznice.as_ref().map(|(_, _, i)| pocty_druhov(i));
                        match self.klient().map(|k| nahodny_titul(k, &f, nahoda, pomer)) {
                            Some(Ok((id, n))) => (id, format!("S3: náhodný výber – z {n} titulov")),
                            Some(Err(e)) => (None, format!("S3: náhodný výber – chyba ({})", druh_chyby(&e))),
                            None => (None, "S3: náhodný výber – bez spojenia".into()),
                        }
                    }
                };
                (self.posli)(SpravaS3::Zaznam(riadok));
                (self.posli)(SpravaS3::Nahodny(id));
            }
            PrikazS3::UlozKniznicu(t) => {
                // H95: riadok záložky do uložených (ostatné záložky ostanú), na kartu len pri zmene; H109: nezapísaná
                // zmena (chyba karty) sa skúsi znova aj pri rovnakom texte (predtým skončil skoro – na kartu nikdy)
                if self.kniznica_neulozena.is_none()
                    && let Some(v_pamati) = self.nastavenie_kniznice.as_deref()
                    && zluc_nastavenie_kniznice(v_pamati, &t) == v_pamati
                {
                    return;
                }
                let nove =
                    zluc_nastavenie_kniznice(self.kniznica_neulozena.as_deref().unwrap_or_default(), &t);
                self.zapis_nastavenie_kniznice(nove);
            }
            PrikazS3::PolozkyZoznamu { zoznam, filter } => self.polozky_zoznamu(&zoznam, filter),
            PrikazS3::LaveMenu(b) => {
                let ok = uloz_lave_menu(b).is_ok();
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: ľavé menu – {}{}",
                    if b { "ikony s názvami" } else { "len ikony" },
                    if ok { "" } else { " (na kartu sa neuložilo)" }
                )));
            }
            PrikazS3::Pozrete { polozka, pozrete } => {
                let Some(k) = self.klient() else { return self.chyba("pozreté", "bez servera") };
                match k.pozrete(&polozka, pozrete) {
                    Ok(()) => {
                        (self.posli)(SpravaS3::Zaznam(format!(
                            "S3: označené ako {}",
                            if pozrete { "pozreté" } else { "nepozreté" }
                        )));
                        // nový detail (server potvrdí stav; zameranie ostáva)
                        self.prikaz(PrikazS3::Polozka(polozka));
                    }
                    Err(e) => {
                        let d = druh_chyby(&e);
                        self.chyba("pozreté", d);
                    }
                }
            }
            PrikazS3::Prehravac(r) => self.riadok_prehravaca(&r),
            PrikazS3::KoniecFilmu => {
                self.dokonci_meranie_filmu();
                // H154: titulky skončeného filmu sa už nečakajú ani neopakujú
                if let Some(p) = &self.posli_titulkov {
                    titulky_nezvolene(&RAD_TITULKOV, p);
                }
                if let Some(f) = self.film.take()
                    && let Some(rel) = f.plan.relacia.as_deref()
                    && let Some(k) = self.klient()
                    && let Err(e) = k.hls_koniec(rel)
                {
                    let d = druh_chyby(&e);
                    self.chyba("koniec HLS", d);
                }
            }
            PrikazS3::Deti(id) => {
                let Some(k) = self.klient() else { return };
                match k.deti(&id) {
                    Ok(v) => (self.posli)(SpravaS3::Detail(orchidea_tv::s3::UdalostDetailuS3::Deti(id, v))),
                    Err(e) => {
                        let d = druh_chyby(&e);
                        self.chyba("deti", d)
                    }
                }
            }
            PrikazS3::Zabudni => {
                if let Some(k) = self.klient.as_mut() {
                    let _ = k.odhlas();
                }
                self.klient = None;
                self.odlozene_priebehy = OdlozenePriebehy::default();
                self.overenie_od = None;
                // H83: zabudnutie zapísalo samo vlákno – klient() ho nerieši ako zmenu mimo vlákna
                self.adresa_klienta = None;
                // H71: domov v RAM preč (kartu zmaže `zabudni`)
                self.zabudni_domov(false);
                // H181 d15: zásobníky Náhodného výberu patria zabudnutému serveru
                self.nahodne.zabudni_zasobniky();
                self.oblubene_servera = None;
                if zabudni(&self.m).is_err() {
                    self.chyba("zabudni", "karta");
                }
                self.stav();
            }
        }
    }

    /// R447: externé titulky plánu filmu → `SpravaS3::Titulky`; do záznamu id a veľkosť, adresa nie.
    fn titulky_filmu(&mut self) {
        self.titulky_filmu_po(Duration::ZERO, false)
    }

    /// H169: ako [`Self::titulky_filmu`], sťahovanie začne po `odklad` (štart filmu – prednosť má film).
    /// **H193 (vlastník 10. 12.: „nič neextrahovať“):** vložené titulky priameho prúdu číta prehrávač z prehrávaného
    /// súboru – server ich vyťahuje len na žiadosť prehrávača (`zo_servera`: `S3_ZMENA … titulky_zdroj=server`, stopa
    /// bez dekodéra v prehrávači, napr. VobSub).
    fn titulky_filmu_po(&mut self, odklad: Duration, zo_servera: bool) {
        let posli_titulkov = self.posli_titulkov.clone();
        let Some((polozka, id, odkaz)) = self.film.as_ref().and_then(|f| {
            let id = vybrane_titulky(&f.plan, f.volby.titulky.as_deref(), f.volby.titulky_zvolene)?;
            if !zo_servera && vlozene_zo_suboru(&f.plan, id) {
                return None;
            }
            externe_titulky(&f.plan, Some(id)).map(|(id, odkaz)| (f.polozka.clone(), id, odkaz))
        }) else {
            // H154: bez titulkov súborom (vypnuté, z kontajnera) – čakajúca voľba preč, bežiace sa neopakuje
            if let Some(p) = &posli_titulkov {
                titulky_nezvolene(&RAD_TITULKOV, p);
            }
            return;
        };
        let Some(k) = self.klient() else { return };
        // H117: vo vlastnom vlákne – vlákno S3 (priebeh, detail, ďalšie príkazy) nečaká na server
        if let Some(posli) = posli_titulkov {
            match k.adresa(&odkaz) {
                // H154: kľúč = položka a stopa (tá istá stopa sa nesťahuje dvakrát); do záznamu len id stopy
                Ok(url) => {
                    titulky_vo_vlakne(&RAD_TITULKOV, format!("{polozka}\n{id}"), id, url, posli, odklad)
                }
                Err(e) => {
                    let d = druh_chyby(&e);
                    (self.posli)(SpravaS3::Zaznam(format!("S3: titulky {id} – chyba ({d})")));
                }
            }
            return;
        }
        let stiahnute = k
            .adresa(&odkaz)
            .and_then(|url| k.otvor(&url, orchidea_siet::http::Metoda::Get, None))
            .and_then(|mut o| o.cele(lyra_prud::s3::NAJVIAC_TITULKOV));
        match stiahnute {
            Ok(bajty) => {
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: titulky {id} – {} kB",
                    bajty.len().div_ceil(1024)
                )));
                (self.posli)(SpravaS3::Titulky(SuborTitulkov { id, bajty }));
            }
            Err(e) => {
                let d = druh_chyby(&e);
                (self.posli)(SpravaS3::Zaznam(format!("S3: titulky {id} – chyba ({d})")));
            }
        }
    }

    /// R446: veľkosť titulkov pre úlohu prehrávača – index vo `VelkostTitulkov::VSETKY` (karta nedostupná → stredné).
    fn velkost_titulkov_ulohy(&self) -> u8 {
        let v = self.m.otvor().map(|o| velkost_titulkov(o.priecinok())).unwrap_or_default();
        orchidea_tv::s3::VelkostTitulkov::VSETKY.iter().position(|x| *x == v).unwrap_or(1) as u8
    }

    /// R441: údaje nastavení – služby zo servera; predvoľby stôp len ako mená kľúčov do záznamu (tvar [H]).
    fn nastavenia(&mut self) {
        let mut u = orchidea_tv::s3::UdajeNastaveni::default();
        if let Ok(o) = self.m.otvor() {
            u.velkost_titulkov = velkost_titulkov(o.priecinok());
        }
        let Some(k) = self.klient() else { return self.chyba("nastavenia", "bez servera") };
        let mut zaznam = Vec::new();
        match k.preferencie_stop() {
            Ok(j) => {
                zaznam.push(format!(
                    "S3: nastavenia – predvoľby stôp, kľúče: {}",
                    lyra_s3::klient::kluce_objektu(&j).join(", ")
                ));
                u.jazyk_zvuku = jazyk_z_predvolieb(&j, KLUCE_JAZYKA_ZVUKU);
                u.jazyk_titulkov = jazyk_z_predvolieb(&j, KLUCE_JAZYKA_TITULKOV);
            }
            Err(e) => zaznam.push(format!("S3: nastavenia – predvoľby stôp – chyba ({})", druh_chyby(&e))),
        }
        match k.sluzby() {
            Ok(sl) => {
                u.sluzby = sl
                    .into_iter()
                    .map(|g| orchidea_tv::s3::SluzbaNastaveni {
                        nazov: g.nazov.clone().unwrap_or_else(|| g.id.clone()),
                        id: g.id,
                        prepojenie_kodom: g.prepojenie_uctu,
                        prepojena: None,
                    })
                    .collect();
            }
            Err(e) => zaznam.push(format!("S3: nastavenia – služby – chyba ({})", druh_chyby(&e))),
        }
        for z in zaznam {
            (self.posli)(SpravaS3::Zaznam(z));
        }
        (self.posli)(SpravaS3::Nastavenia(Box::new(u)));
    }

    /// R441: predvolený jazyk – zapíše sa len do kľúča, ktorý server v predvoľbách už má (tolerantne, A e073c4b).
    fn jazyk(&mut self, zvuk: bool, jazyk: Option<String>) {
        let Some(k) = self.klient() else { return self.chyba("nastavenia", "bez servera") };
        let co = if zvuk { "zvuku" } else { "titulkov" };
        let mut j = match k.preferencie_stop() {
            Ok(j) => j,
            Err(e) => {
                let d = druh_chyby(&e);
                return self.chyba("nastavenia", d);
            }
        };
        let kluce = if zvuk { KLUCE_JAZYKA_ZVUKU } else { KLUCE_JAZYKA_TITULKOV };
        let hodnota = jazyk.map_or(orchidea_media::json::Json::Null, orchidea_media::json::Json::Text);
        if !nastav_jazyk(&mut j, kluce, hodnota) {
            let z = format!(
                "S3: nastavenia – jazyk {co} sa neuložil: kľúč nepoznám (kľúče servera: {})",
                lyra_s3::klient::kluce_objektu(&j).join(", ")
            );
            return (self.posli)(SpravaS3::Zaznam(z));
        }
        match k.preferencie_stop_uloz(&j) {
            Ok(()) => (self.posli)(SpravaS3::Zaznam(format!("S3: nastavenia – jazyk {co} uložený"))),
            Err(e) => {
                let d = druh_chyby(&e);
                self.chyba("nastavenia", d)
            }
        }
    }

    /// R437: plán prehrávania a adresa prúdu; `Err` = riadok do záznamu (bez adresy).
    fn plan_a_adresa(
        &mut self,
        polozka: &str,
        zaciatok_ms: Option<u64>,
        volby: &VolbyFilmu,
    ) -> Result<(lyra_s3::Plan, String), String> {
        let k = self.klient().ok_or("bez servera")?;
        let z = lyra_s3::PlanZiadost {
            polozka: polozka.to_string(),
            subor: volby.subor.clone(),
            zaciatok_ms,
            zvukovy_prud: volby.zvuk,
            titulky: volby.titulky.clone(),
            ..Default::default()
        };
        // H169: pri odpovedi servera aj stav HTTP a kód problému (seriál namiesto dielu, nehrateľná položka …)
        let plan = k.plan(&z).map_err(|e| format!("plán – chyba ({})", popis_chyby(&e)))?;
        let url = match k.adresa_planu(&plan) {
            Ok(Some(u)) => u.to_string(),
            Ok(None) => {
                return Err(format!(
                    "server nedal adresu prúdu (metóda {}, dôvody: {})",
                    plan.metoda.text(),
                    {
                        let d = plan.dovody.join(", ");
                        if d.is_empty() { "-".to_string() } else { d.chars().take(160).collect() }
                    }
                ));
            }
            Err(e) => return Err(format!("adresa prúdu – chyba ({})", druh_chyby(&e))),
        };
        Ok((plan, url))
    }

    /// R437: Prehrať z detailu – plán → úloha prehrávača → `SpravaS3::Film`.
    /// C 0e92a76: voľby z okna Verzia/Stopy detailu → voľby plánu. Titulky: vypnuté; externé `ext_{id}`;
    /// vložené `emb_{súbor}_{index}` (lyra-s3 `TitulkyPlanu::id`) – súbor zvolený, inak preferovaná verzia z detailu.
    fn volby_z_detailu(
        &mut self,
        polozka: &str,
        subor: Option<String>,
        zvuk: Option<u32>,
        titulky: Option<orchidea_tv::s3::StopaTitulkov>,
    ) -> VolbyFilmu {
        use orchidea_tv::s3::StopaTitulkov as T;
        let titulky = match titulky {
            None => None,
            Some(T::Vypnute) => Some(None),
            Some(T::Externa(id)) => Some(Some(if id.starts_with("ext_") { id } else { format!("ext_{id}") })),
            Some(T::Prud(i)) => {
                let s = subor.clone().or_else(|| {
                    let d = self.klient()?.polozka(polozka).ok()?;
                    d.preferovana_verzia.or_else(|| d.verzie.first().map(|v| v.id.clone()))
                });
                s.map(|s| Some(format!("emb_{s}_{i}")))
            }
        };
        VolbyFilmu { subor, zvuk, titulky_zvolene: titulky.is_some(), titulky: titulky.flatten() }
    }

    fn plan(&mut self, polozka: String, od_zaciatku: bool, volby: VolbyFilmu) {
        // R430 (6. 12.): bez dekodéra videa sa film nespustí – povedať to rovno, nie chybou prehrávača
        let schopnosti = (self.profil)(&self.m);
        if schopnosti.video.is_empty() {
            (self.posli)(SpravaS3::Zaznam(format!("S3: prehrať – {BEZ_VIDEA}")));
            return self.chyba("prehrať", "bez dekodéra videa");
        }
        // R442: detail položky (názov pre OSD); H168 (vlastník 9. 12., bod 14): bez zvolenej verzie pri viacerých
        // verziách „automaticky“ = FHD, ak nie je, HD, potom nižšia – 4K len zvolená (aj diel seriálu, Prehrať z Domova);
        // kontrola H178 D2: najprv verzie, ktoré krabička prehrá (10-bitová FHD za HD 8 b), pri `unsupported` ďalšia
        let detail = self.klient().and_then(|k| k.polozka(&polozka).ok());
        let mut volby = volby;
        let mut dalsie_verzie: Vec<usize> = Vec::new();
        if volby.subor.is_none()
            && let Some(d) = &detail
            && d.verzie.len() >= 2
            && let Some((&i, zvysok)) = orchidea_tv::s3::poradie_verzii(d, Some(&schopnosti)).split_first()
        {
            (self.posli)(SpravaS3::Zaznam(format!(
                "S3: prehrať – verzia automaticky {}",
                popis_verzie(d, i)
            )));
            volby.subor = Some(d.verzie[i].id.clone());
            dalsie_verzie = zvysok.iter().copied().take(NAJVIAC_DALSICH_VERZII).collect();
        }
        let (mut plan, mut url) = loop {
            let z = match self.plan_a_adresa(&polozka, od_zaciatku.then_some(0), &volby) {
                Ok(x) => break x,
                Err(z) => z,
            };
            // D2: automatická verzia, ktorú server pre krabičku nevie pripraviť – ďalšia v poradí
            if z.contains("metóda unsupported")
                && let Some(d) = &detail
                && !dalsie_verzie.is_empty()
            {
                let i = dalsie_verzie.remove(0);
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: prehrať – {z}; ďalšia verzia {}",
                    popis_verzie(d, i)
                )));
                volby.subor = Some(d.verzie[i].id.clone());
                continue;
            }
            {
                (self.posli)(SpravaS3::Zaznam(format!("S3: prehrať – {z}")));
                // H169: server odmietol plán – ak je to seriál (napr. „Prehrať“ odinakiaľ ako z tlačidla detailu),
                // prehrá sa diel podľa poradia; diel ani film sa znova nepýtajú
                if z.starts_with("plán – chyba (server")
                    && let Some(k) = self.klient()
                    && k.polozka(&polozka).is_ok_and(|d| d.suhrn.druh == lyra_s3::DruhPolozky::Serial)
                {
                    (self.posli)(SpravaS3::Zaznam("S3: prehrať – položka je seriál, vyberám diel".into()));
                    return self.plan_serialu(&polozka);
                }
                return self.chyba("prehrať", chyba_planu(&z));
            }
        };
        // H83: zvuk a titulky podľa poradia jazykov Domova, keď ich vlastník v detaile nezvolil – iný výber ako
        // servera = druhý plán (prvá relácia HLS sa ukončí); chyba druhého plánu = ostáva plán servera
        // H117: riadok o voľbe vždy (aj keď ostáva voľba servera) – na krabičke sa overí, čo sa uplatnilo
        // H168: predvoľby stôp servera S3 (nastavené majú prednosť) – len keď sa poradie uplatní
        let poradie = if volby.zvuk.is_none() && !volby.titulky_zvolene {
            (self.poradie)().map(|p| {
                let pred = self.predvolby_stop();
                stopy_podla_poradia(&plan, &p, pred.as_ref())
            })
        } else {
            None
        };
        // H168: zvuk podľa poradia v priamom prúde, ktorý prehrávač dekóduje (`playable=direct`) – stopu vyberie
        // prehrávač v súbore, server sa nepýta (inak plán `audio_transcode` HLS – 21:28 epizóda: 7 dekódovaných,
        // 0 zobrazených, čierna obrazovka)
        let mut zvuk_prehravaca = None;
        if let Some((zvuk, titulky)) = &poradie {
            let jazyk_zvuku = plan.zvuk.as_ref().and_then(|z| z.jazyk.clone()).unwrap_or_else(|| "?".into());
            (self.posli)(SpravaS3::Zaznam(format!(
                "S3: prehrať – poradie jazykov: zvuk servera {jazyk_zvuku} → {}, titulky {}",
                zvuk.map_or("ostáva".to_string(), |z| format!("prúd {z}")),
                match titulky {
                    TitulkyPoradia::Servera => "servera".to_string(),
                    TitulkyPoradia::Vypnute => "vypnuté".to_string(),
                    TitulkyPoradia::Zapnute(id) => format!("zapnuté ({})", jazyk_titulkov_planu(&plan, id)),
                }
            )));
        }
        if let Some((zvuk, titulky)) = poradie
            && (zvuk.is_some() || titulky != TitulkyPoradia::Servera)
        {
            let v_subore = zvuk.filter(|z| {
                !plan.je_hls()
                    && plan
                        .moznosti_zvuku
                        .iter()
                        .any(|m| m.prud == Some(*z) && m.hratelnost == lyra_s3::Hratelnost::Priamo)
            });
            if v_subore.is_some() {
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: prehrať – zvuk podľa poradia (prúd {}) vyberie prehrávač v súbore, bez nového plánu",
                    v_subore.unwrap_or_default()
                )));
            }
            zvuk_prehravaca = v_subore;
            let nove = VolbyFilmu {
                zvuk: if v_subore.is_some() { volby.zvuk } else { zvuk.or(volby.zvuk) },
                titulky_zvolene: titulky != TitulkyPoradia::Servera,
                titulky: match &titulky {
                    TitulkyPoradia::Zapnute(id) => Some(id.clone()),
                    _ => None,
                },
                subor: volby.subor.clone(),
            };
            // zvuk servera ostáva a titulky prehrávač dostane súborom (externé, textové so súborom servera) alebo sú
            // vypnuté – nový plán netreba (pri HLS by sa začínala druhá relácia prekódovania); rieši ich úloha
            // prehrávača a `titulky_filmu` (R448)
            let treba_plan = zmena_ziada_plan(&plan, &volby, &nove);
            // **H169 (bod 25 vlastníka 9. 12., film 8 21:28:09 – diel HLS bez obrazu: 87 paketov, 7 dekódovaných,
            // 0 zobrazených, 1 blok zvuku, 100 požiadaviek na zoznam za 57 s):** prvá relácia prekladu servera
            // (`audio_transcode`, zvuk fre) sa ukončila až **po** druhom pláne (zvuk 2) toho istého dielu – server
            // [H] zastavil preklad dielu aj pre novú reláciu a jej zoznam prestal rásť. Jediný rozdiel voči fungujúcemu
            // filmu 10 (zmena zvuku z priameho prúdu – prvá relácia nebola). Prvú reláciu (nikto ju nehrá) preto
            // ukončiť **pred** druhým plánom; keď druhý plán zlyhá, plán servera sa vypýta znova.
            let prva_ukoncena = if treba_plan
                && let Some(rel) = plan.relacia.clone()
                && let Some(k) = self.klient()
            {
                let _ = k.hls_koniec(&rel);
                true
            } else {
                false
            };
            let novy_plan = if treba_plan {
                self.plan_a_adresa(&polozka, od_zaciatku.then_some(0), &nove)
            } else {
                Ok((plan.clone(), url.clone()))
            };
            match novy_plan {
                Ok((p2, u2)) => {
                    (self.posli)(SpravaS3::Zaznam(format!(
                        "S3: prehrať – stopy podľa poradia jazykov: zvuk {}, titulky {}{}{}",
                        zvuk.map_or("servera".to_string(), |z| z.to_string()),
                        nove.titulky.as_deref().map_or("vypnuté".to_string(), |id| format!(
                            "zapnuté ({})",
                            jazyk_titulkov_planu(&p2, id)
                        )),
                        if treba_plan { "" } else { " (bez nového plánu)" },
                        if prva_ukoncena { ", prvá relácia HLS ukončená pred plánom" } else { "" }
                    )));
                    (plan, url, volby) = (p2, u2, nove);
                }
                Err(z) => {
                    zvuk_prehravaca = None;
                    (self.posli)(SpravaS3::Zaznam(format!(
                        "S3: prehrať – stopy podľa poradia jazykov nešli ({z}), plán servera"
                    )));
                    // H169: relácia prvého plánu je už ukončená – plán servera znova
                    if prva_ukoncena {
                        match self.plan_a_adresa(&polozka, od_zaciatku.then_some(0), &volby) {
                            Ok(x) => (plan, url) = x,
                            Err(z) => {
                                (self.posli)(SpravaS3::Zaznam(format!("S3: prehrať – {z}")));
                                return self.chyba("prehrať", chyba_planu(&z));
                            }
                        }
                    }
                }
            }
        }
        match lyra_prud::UlohaS3::z_planu(&plan, &url) {
            Ok(mut u) => {
                // H117, H168: vybraná len stopa titulkov, ktorú prehrávač naozaj dostane; zvuk v súbore
                uplatni_ucinne_titulky(&mut u.popis.titulky, &plan, &volby);
                if !plan.je_hls() {
                    uplatni_zvuk(&mut u.popis.zvuk, zvuk_prehravaca);
                } else {
                    zvuk_prehravaca = None;
                }
                // R442: názov a podnázov pre OSD – z plánu nie sú
                if let Some(d) = &detail {
                    (u.popis.nazov, u.popis.podnazov) = nazov_pre_osd(&d.suhrn);
                }
                u.velkost_titulkov = self.velkost_titulkov_ulohy();
                let nazov = (u.popis.nazov.clone(), u.popis.podnazov.clone());
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: prehrať – plán {}{}{}",
                    plan.metoda.text(),
                    if u.hls { " (HLS)" } else { " (priamo)" },
                    u.pokracovat_ms.map_or(String::new(), |p| format!(", pokračovať od {} s", p / 1000))
                )));
                self.film = Some(FilmVlakna { polozka, plan, volby, nazov, zvuk_prehravaca });
                self.meranie_filmu = MeranieFilmu::default();
                (self.posli)(SpravaS3::Film(u));
                self.titulky_filmu_po(ODKLAD_TITULKOV_PRI_STARTE, false);
            }
            Err(e) => {
                (self.posli)(SpravaS3::Zaznam(bez_adresy(&format!("S3: prehrať – {e}"), &url)));
                self.chyba("prehrať", "nepodporované");
            }
        }
    }

    /// **H169 (bod 24 vlastníka 9. 12.):** „Prehrať“ seriálu – diel podľa [`vyber_dielu`], potom plán dielu. Celé
    /// pozretý seriál sa pustí od začiatku prvého dielu; rozpozeraný a nepozretý diel ako „Pokračovať“ servera.
    fn plan_serialu(&mut self, serial: &str) {
        match self.diel_serialu(serial) {
            Ok((diel, vyber, poziadaviek)) => {
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: prehrať seriál – {} diel (požiadaviek {poziadaviek}) – žiadam plán",
                    vyber.text()
                )));
                self.plan(diel, vyber == VyberDielu::Prvy, VolbyFilmu::default());
            }
            Err(z) => {
                (self.posli)(SpravaS3::Zaznam(format!("S3: prehrať seriál – {z}")));
                self.chyba("prehrať", "seriál bez dielu");
            }
        }
    }

    /// H169: diel seriálu na prehratie – sezóny (`GET /items/{id}/children`) v poradí detailu, diely sezón
    /// s nepozretými (celé pozreté sa nepýtajú); keď je všetko pozreté, prvý diel prvej sezóny. Vráti (id dielu,
    /// výber, počet požiadaviek). Chyba = text do záznamu (bez id a mien).
    fn diel_serialu(&mut self, serial: &str) -> Result<(String, VyberDielu, usize), String> {
        let mut preskocene = Vec::new();
        let r = self.diel_serialu_s(serial, &mut preskocene);
        for z in preskocene {
            (self.posli)(SpravaS3::Zaznam(z));
        }
        r
    }

    /// H169: [`Self::diel_serialu`]; riadky o preskočených sezónach do `preskocene` (H175 d2).
    fn diel_serialu_s(
        &mut self,
        serial: &str,
        preskocene: &mut Vec<String>,
    ) -> Result<(String, VyberDielu, usize), String> {
        use lyra_s3::DruhPolozky as D;
        let k = self.klient().ok_or("bez servera")?;
        let mut poziadaviek = 1;
        let deti = k.deti(serial).map_err(|e| format!("sezóny – chyba ({})", popis_chyby(&e)))?;
        // server môže dať diely priamo pod seriálom (bez sezón); H175 d2: iné deti (film, doplnky) nie sú sezóny
        let (mut sezony, mut diely): (Vec<_>, Vec<_>) = deti
            .into_iter()
            .filter(|d| matches!(d.druh, D::Sezona | D::Diel))
            .partition(|d| d.druh == D::Sezona);
        sezony.sort_by_key(poradie_sezony);
        zorad_diely(&mut diely);
        let diely_sezony =
            |k: &mut lyra_s3::Klient, s: &lyra_s3::SuhrnPolozky, preskocene: &mut Vec<String>| {
                match k.deti(&s.id) {
                    Ok(mut d) => {
                        d.retain(|d| d.druh == D::Diel);
                        zorad_diely(&mut d);
                        Some(d)
                    }
                    // H175 d2: chybná sezóna nezruší Prehrať – preskočí sa
                    Err(e) => {
                        preskocene.push(format!(
                            "S3: prehrať seriál – sezóna {} preskočená (diely – chyba ({}))",
                            s.cislo_sezony.map_or("?".to_string(), |c| c.to_string()),
                            popis_chyby(&e)
                        ));
                        None
                    }
                }
            };
        let mut prva_nacitana = sezony.is_empty();
        for (i, s) in sezony.iter().enumerate() {
            if s.pouzivatel.nepozretych == Some(0) {
                continue;
            }
            poziadaviek += 1;
            if let Some(d) = diely_sezony(k, s, preskocene) {
                diely.extend(d);
                prva_nacitana |= i == 0;
            }
        }
        if let Some((id, vyber)) = vyber_dielu(&diely)
            && (vyber != VyberDielu::Prvy || prva_nacitana)
        {
            return Ok((id.to_string(), vyber, poziadaviek));
        }
        // všetko pozreté (alebo len pozreté sezóny) – prvý diel prvej sezóny s dielmi
        for s in &sezony {
            poziadaviek += 1;
            if let Some((id, _)) = diely_sezony(k, s, preskocene).as_deref().and_then(vyber_dielu) {
                return Ok((id.to_string(), VyberDielu::Prvy, poziadaviek));
            }
        }
        match vyber_dielu(&diely) {
            Some((id, _)) => Ok((id.to_string(), VyberDielu::Prvy, poziadaviek)),
            None => Err("seriál nemá dostupný diel".into()),
        }
    }

    /// R437: riadok prehrávača – priebeh na server, alebo nová adresa prúdu od polohy.
    fn riadok_prehravaca(&mut self, r: &str) {
        if let Some((cas, bajtov, volne)) = siet_z_riadku(r) {
            if self.film.is_some() {
                self.vzorka_siete(cas, bajtov, volne);
            }
            return;
        }
        let Some(film) = self.film.take() else { return };
        if let Some(p) = lyra_prud::s3::priebeh_z_riadku(r, &film.polozka, None, &film.plan) {
            self.priebeh(p, None);
            self.film = Some(film);
        } else if let Some(poloha) = lyra_prud::s3::nova_adresa_z_riadku(r) {
            let volby = film.volby.clone();
            self.nova_adresa(film, poloha, volby, "nová adresa prúdu");
        } else if let Some((poloha, mut volby)) = zmena_z_riadku(r) {
            // zvolená verzia súboru (detail) ostáva aj pri zmene stopy v OSD
            volby.subor.clone_from(&film.volby.subor);
            let v_prehravaci = zvuk_v_prehravaci(r);
            // H168: prehrávač posiela vždy zvuk, ktorý má v OSD – zmena zvuku je len iný ako hrajúci (predtým
            // `volby.zvuk` (None) ≠ zvuk OSD → nový plán aj pri zmene len titulkov)
            let zmena_zvuku = volby.zvuk.is_some() && volby.zvuk != film.hrajuci_zvuk();
            // R439: iná zvuková stopa alebo titulky – nový plán od polohy, výber ostáva
            (self.posli)(SpravaS3::Zaznam(format!(
                "S3: zmena stopy – zvuk {}{}, titulky {}",
                volby.zvuk.map_or("predvolený".into(), |z| z.to_string()),
                match (zmena_zvuku, v_prehravaci) {
                    (false, _) => " (bez zmeny)",
                    (true, true) => " (prepnutý v prehrávači)",
                    (true, false) => "",
                },
                if volby.titulky.is_some() { "zapnuté" } else { "vypnuté" }
            )));
            let mut film = film;
            if !zmena_zvuku || v_prehravaci {
                // H168: zvuk ostáva alebo ho prepol prehrávač (priamy prúd) – pre server sa nemení (`volby.zvuk`)
                if zmena_zvuku {
                    film.zvuk_prehravaca = volby.zvuk;
                }
                let nove = VolbyFilmu { zvuk: film.volby.zvuk, ..volby };
                // R448: len titulky (priamy prúd, alebo HLS bez vloženej stopy) – bez nového plánu
                if !zmena_ziada_plan(&film.plan, &film.volby, &nove) {
                    let zdroj = titulky_od_servera(r);
                    (self.posli)(SpravaS3::Zaznam(format!(
                        "S3: zmena titulkov – bez nového plánu{}",
                        match zdroj {
                            Some(false) => ", titulky zo súboru v prehrávači",
                            Some(true) => ", titulky súborom servera (prehrávač ich zo súboru nečíta)",
                            None => "",
                        }
                    )));
                    film.volby = nove;
                    self.film = Some(film);
                    // H193: vložené zo súboru – nič nesťahovať (`titulky_filmu_po` ich bez žiadosti vynechá)
                    self.titulky_filmu_po(Duration::ZERO, zdroj == Some(true));
                    return;
                }
                return self.nova_adresa(film, poloha, nove, "zmena titulkov");
            }
            // H168: priamy prúd a stopa, ktorú prehrávač nevie prepnúť za behu (iný kodek či parametre), ale
            // dekóduje ju (server: `playable=direct`) – nový prehrávač s tou stopou z toho istého súboru, bez
            // prekladania HLS (21:30 epizóda: plán `audio_transcode` – iný režim obrazovky, čierna)
            let priamo = volby.zvuk.is_some_and(|z| {
                film.plan
                    .moznosti_zvuku
                    .iter()
                    .any(|m| m.prud == Some(z) && m.hratelnost == lyra_s3::Hratelnost::Priamo)
            });
            if !film.plan.je_hls() && priamo {
                let nove = VolbyFilmu { zvuk: film.volby.zvuk, ..volby };
                return self.novy_prehravac_so_zvukom(film, poloha, nove, volby.zvuk);
            }
            (self.posli)(SpravaS3::Zaznam(format!(
                "S3: zmena zvuku – stopa {} ({}) – nový plán servera",
                volby.zvuk.map_or("-".into(), |z| z.to_string()),
                volby.zvuk.and_then(|z| film.plan.moznosti_zvuku.iter().find(|m| m.prud == Some(z))).map_or(
                    "v pláne nie je".to_string(),
                    |m| format!("{}, {}", m.hratelnost.text(), m.kodek.as_deref().unwrap_or("?"))
                )
            )));
            film.zvuk_prehravaca = None;
            self.nova_adresa_so_zvukom(film, poloha, volby, "zmena stopy", true);
        } else if r.trim() == "S3_DALSI" {
            // R439: ďalší diel – stará relácia HLS preč, plán ďalšej položky od začiatku → nová úloha
            let Some(dalsia) = film.plan.dalsia_polozka.clone() else {
                (self.posli)(SpravaS3::Zaznam("S3: ďalší diel – server žiadny neponúka".into()));
                self.film = Some(film);
                return;
            };
            if let Some(rel) = film.plan.relacia.as_deref()
                && let Some(k) = self.klient()
            {
                let _ = k.hls_koniec(rel);
            }
            (self.posli)(SpravaS3::Zaznam("S3: ďalší diel – žiadam plán".into()));
            self.plan(dalsia, true, VolbyFilmu::default());
        } else {
            self.film = Some(film);
        }
    }

    /// S3-6 (d): vzorka `S3_SIET` do odhadu toku; po [`OKNO_MERANIA_FILMU`] meranie uloží (raz za film).
    fn vzorka_siete(&mut self, cas: u64, bajtov: u64, volne: bool) {
        let m = &mut self.meranie_filmu;
        if m.hotove {
            return;
        }
        // prehrávač s vlastným časom od nuly (nový proces po zmene stopy pri HLS) → nový základ
        if m.zaklad.is_none() || cas < m.posledny_cas {
            m.zaklad = Some((Instant::now(), cas));
        }
        m.posledny_cas = cas;
        let Some((t0, c0)) = m.zaklad else { return };
        let uplynulo = Duration::from_millis(cas - c0);
        m.odhad.vzorka(t0 + uplynulo, bajtov, volne);
        if uplynulo >= OKNO_MERANIA_FILMU {
            self.dokonci_meranie_filmu();
        }
    }

    /// S3-6 (d): platné meranie na kartu (posledné 3, R431) a profil serveru len pri zmene (R432).
    fn dokonci_meranie_filmu(&mut self) {
        if self.meranie_filmu.hotove {
            return;
        }
        let Some(meranie) = self.meranie_filmu.odhad.vysledok() else { return };
        self.meranie_filmu.hotove = true;
        if uloz_meranie(&self.m, &meranie).is_err() {
            return self.chyba("meranie siete", "karta");
        }
        let tok = meranie.tok_bps();
        // H71: nové meranie – profil sa overí znova (aj pri ďalšom otvorení)
        self.profil_overeny = None;
        (self.posli)(SpravaS3::Zaznam(format!(
            "S3: meranie siete počas filmu – {}.{} Mb/s, uložené",
            tok / 1_000_000,
            tok / 100_000 % 10
        )));
        let s = (self.profil)(&self.m);
        let m = self.m.clone();
        let Some(k) = self.klient() else { return };
        match posli_profil(k, &m, &s) {
            Ok(true) => (self.posli)(SpravaS3::Zaznam("S3: profil odoslaný (nové meranie siete)".into())),
            Ok(false) => (self.posli)(SpravaS3::Zaznam("S3: profil bez zmeny".into())),
            Err(_) => self.chyba("profil", "server alebo karta"),
        }
    }

    /// Nový plán od `poloha` s výberom stôp → `S3_ADRESA` pre prehrávač; nová relácia HLS → stará sa ukončí.
    fn nova_adresa(&mut self, film: FilmVlakna, poloha: u64, volby: VolbyFilmu, co: &str) {
        self.nova_adresa_so_zvukom(film, poloha, volby, co, false)
    }

    /// Ako [`VlaknoS3::nova_adresa`]; `zmena_zvuku` = nový plán je pre inú zvukovú stopu – **H168:** aj priamy prúd
    /// potom ide novou úlohou (nový prehrávač so stopou), nie `S3_ADRESA` (nová adresa toho istého súboru zvuk
    /// v bežiacom prehrávači nemení – vlastník 9. 12., bod 13: 20:49–20:52 `S3_ZMENA zvuk=2` 3×, hral ďalej CZ).
    fn nova_adresa_so_zvukom(
        &mut self,
        film: FilmVlakna,
        poloha: u64,
        volby: VolbyFilmu,
        co: &str,
        zmena_zvuku: bool,
    ) {
        // H169 (film 8 9. 12.): stará relácia HLS sa ukončí **pred** novým plánom – po ňom server [H] zastavil preklad
        // dielu aj pre novú reláciu (prehrávač ju pri HLS aj tak nahrádza novým procesom)
        let stara_ukoncena = if let Some(rel) = film.plan.relacia.clone()
            && let Some(k) = self.klient()
        {
            let _ = k.hls_koniec(&rel);
            true
        } else {
            false
        };
        match self.plan_a_adresa(&film.polozka, Some(poloha), &volby) {
            Ok((plan, url)) => {
                // R443: pri HLS (starom alebo novom) nová adresa v bežiacom prehrávači nestačí → nová úloha od polohy
                if plan.je_hls() || film.plan.je_hls() || zmena_zvuku {
                    return self.uloha_od_polohy(film, plan, url, volby, poloha, co);
                }
                let zvuk_prehravaca = film.zvuk_prehravaca;
                self.film = Some(FilmVlakna {
                    polozka: film.polozka,
                    plan,
                    volby,
                    nazov: film.nazov,
                    zvuk_prehravaca,
                });
                (self.posli)(SpravaS3::AdresaPrehravaca(AdresaPrudu(url)));
                self.titulky_filmu();
            }
            Err(z) => {
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: {co} – {z}{}",
                    if stara_ukoncena { " (stará relácia HLS už ukončená)" } else { "" }
                )));
                // **H175 D1:** stará relácia je preč – bežiaci prehrávač by ostal na zmazanom zozname. Plán s pôvodnými
                // stopami od polohy a nová úloha (film hrá ďalej so starou stopou ako pred H169); keď nejde ani ten,
                // chyba prehrávania.
                if stara_ukoncena {
                    let stare = film.volby.clone();
                    match self.plan_a_adresa(&film.polozka, Some(poloha), &stare) {
                        Ok((plan, url)) => {
                            (self.posli)(SpravaS3::Zaznam(format!(
                                "S3: {co} – pôvodné stopy, nová relácia od {} s",
                                poloha / 1000
                            )));
                            return self.uloha_od_polohy(film, plan, url, stare, poloha, co);
                        }
                        Err(z) => {
                            (self.posli)(SpravaS3::Zaznam(format!(
                                "S3: {co} – ani pôvodné stopy nešli ({z})"
                            )));
                            return self.chyba("prehrať", chyba_planu(&z));
                        }
                    }
                }
                self.film = Some(film);
            }
        }
    }

    /// R443: nová úloha prehrávača od `poloha` (HLS – nová adresa v bežiacom prehrávači nestačí).
    fn uloha_od_polohy(
        &mut self,
        film: FilmVlakna,
        plan: lyra_s3::Plan,
        url: String,
        volby: VolbyFilmu,
        poloha: u64,
        co: &str,
    ) {
        // H168: zvuk, ktorý vybral prehrávač, ostáva aj v novom priamom prúde (server o ňom nevie)
        let zvuk_prehravaca = if plan.je_hls() { None } else { film.zvuk_prehravaca.or(volby.zvuk) };
        let novy = FilmVlakna {
            polozka: film.polozka.clone(),
            plan,
            volby,
            nazov: film.nazov.clone(),
            zvuk_prehravaca,
        };
        match self.uloha_filmu_od_polohy(&novy, &url, poloha) {
            Ok(u) => {
                (self.posli)(SpravaS3::Zaznam(format!(
                    "S3: {co} – plán {}{}, nový prehrávač od {} s",
                    novy.plan.metoda.text(),
                    if u.hls { " (HLS)" } else { " (priamo)" },
                    poloha / 1000
                )));
                self.film = Some(novy);
                (self.posli)(SpravaS3::Film(u));
                self.titulky_filmu();
            }
            Err(e) => {
                (self.posli)(SpravaS3::Zaznam(bez_adresy(&format!("S3: {co} – {e}"), &url)));
                self.film = Some(film);
            }
        }
    }

    /// **H168:** úloha prehrávača pre film vlákna od polohy `poloha`: názov pre OSD, veľkosť titulkov a **vybrané
    /// stopy podľa toho, čo naozaj hrá** – zvuk (voľba prehrávača pri priamom prúde) a titulky (voľba filmu; R448 –
    /// predtým nová úloha po zmene stopy niesla výber servera: titulky „vybrané“ v OSD, ale súbor nikto neposlal –
    /// vlastník 9. 12., bod 27).
    fn uloha_filmu_od_polohy(
        &self,
        f: &FilmVlakna,
        url: &str,
        poloha: u64,
    ) -> orchidea_jadro::Vysledok<lyra_prud::UlohaS3> {
        let mut u = lyra_prud::UlohaS3::z_planu(&f.plan, url)?;
        u.pokracovat_ms = Some(poloha);
        (u.popis.nazov, u.popis.podnazov) = f.nazov.clone();
        u.velkost_titulkov = self.velkost_titulkov_ulohy();
        if !f.plan.je_hls() {
            uplatni_zvuk(&mut u.popis.zvuk, f.zvuk_prehravaca);
        }
        uplatni_ucinne_titulky(&mut u.popis.titulky, &f.plan, &f.volby);
        Ok(u)
    }

    /// **H168:** zvuk `zvuk`, ktorý prehrávač priameho prúdu za behu neprepne (iný kodek či parametre – jadro má
    /// jeden dekodér), ale dekóduje ho: plán s doterajšou voľbou pre server (ostane priamy prúd, čerstvá adresa)
    /// a nový prehrávač od polohy so stopou `zvuk` (posledná snímka ostane na obrazovke – H122; rovnaký režim
    /// obrazovky, bez prekladania HLS). Server dal iný ako priamy plán → nový plán so zvukom (ako doteraz).
    fn novy_prehravac_so_zvukom(
        &mut self,
        film: FilmVlakna,
        poloha: u64,
        volby: VolbyFilmu,
        zvuk: Option<u32>,
    ) {
        let film = FilmVlakna { volby, zvuk_prehravaca: zvuk, ..film };
        match self.plan_a_adresa(&film.polozka, Some(poloha), &film.volby) {
            Ok((plan, url)) if !plan.je_hls() => {
                let novy = FilmVlakna { plan, ..film };
                match self.uloha_filmu_od_polohy(&novy, &url, poloha) {
                    Ok(u) => {
                        (self.posli)(SpravaS3::Zaznam(format!(
                            "S3: zmena zvuku – stopa {} v súbore, nový prehrávač od {} s (priamo, bez nového plánu zvuku)",
                            zvuk.map_or("-".into(), |z| z.to_string()),
                            poloha / 1000
                        )));
                        self.film = Some(novy);
                        (self.posli)(SpravaS3::Film(u));
                        self.titulky_filmu();
                    }
                    Err(e) => {
                        (self.posli)(SpravaS3::Zaznam(bez_adresy(&format!("S3: zmena zvuku – {e}"), &url)));
                        self.film = Some(novy);
                    }
                }
            }
            Ok((plan, _)) => {
                // server prešiel na HLS – relácia preč, zvuk novým plánom (prekladanie)
                if let Some(rel) = plan.relacia.as_deref()
                    && let Some(k) = self.klient()
                {
                    let _ = k.hls_koniec(rel);
                }
                let volby = VolbyFilmu { zvuk, ..film.volby.clone() };
                self.nova_adresa_so_zvukom(
                    FilmVlakna { zvuk_prehravaca: None, ..film },
                    poloha,
                    volby,
                    "zmena stopy",
                    true,
                );
            }
            Err(z) => {
                (self.posli)(SpravaS3::Zaznam(format!("S3: zmena zvuku – {z}")));
                self.film = Some(FilmVlakna { zvuk_prehravaca: None, ..film });
            }
        }
    }

    /// Párovanie: kód na obrazovku, potom otázky podľa `interval`; iný príkaz otázky ukončí (spracuje sa potom).
    fn parovanie(
        &mut self,
        meno: &str,
        rx: &std::sync::mpsc::Receiver<PrikazS3>,
        odlozeny: &mut Option<PrikazS3>,
    ) {
        use orchidea_tv::s3::UdalostParovania as U;
        let posli = |s: &Self, u: U| (s.posli)(SpravaS3::Parovanie(u));
        if self.klient().is_none() {
            return posli(self, U::Chyba);
        }
        let Some(k) = self.klient.as_mut() else { return };
        // H163 (nález H159 D2): karta s tokenmi nedostupná (aj neuložená dvojica z minulého párovania) → stav (hláška
        // o karte), nie nový kód – každé schválenie by bolo ďalšie zariadenie na serveri a uložiť ho aj tak nejde.
        // Spárovaná krabička nové párovanie smie (relácia ho pýta len z obrazovky párovania).
        if let Err(lyra_s3::Chyba::Ulozenie(e)) = k.sparovane()
            && karta_tokenov_nedostupna(&e)
        {
            return self.stav();
        }
        let Some(k) = self.klient.as_mut() else { return };
        let p = match k.parovanie_zacni(meno) {
            Ok(p) => p,
            Err(_) => return posli(self, U::Chyba),
        };
        (self.posli)(SpravaS3::Parovanie(U::Kod(p.clone(), teraz_ms())));
        let mut spi = |d: Duration| cakaj_medzi_otazkami(rx, d, odlozeny);
        let Some(k) = self.klient.as_mut() else { return };
        match k.parovanie_cakaj(&p, &mut spi) {
            // prerušené iným príkazom
            Ok(lyra_s3::StavParovania::Caka) => {}
            Ok(s) => {
                let schvalene = matches!(s, lyra_s3::StavParovania::Schvalene(_));
                posli(self, U::Stav(s));
                if schvalene {
                    self.stav();
                }
            }
            Err(_) => posli(self, U::Chyba),
        }
    }
}

/// Párovanie a prepojenie služby (R444): čakanie `d` medzi otázkami na server – `true` = čas uplynul (pýtať sa
/// ďalej); iný príkaz čakanie ukončí (`false`, príkaz sa odloží a spracuje potom), koniec kanála tiež. **H156 (nález
/// H155 d2):** predohrev (vlákno skúšky spojenia ho pošle po 5 s bez klávesu – práve keď vlastník schvaľuje kód na
/// telefóne) čakanie **neukončí**: zahodí sa (domov sa po schválení aj tak načíta) a čaká sa zvyšok `d`.
fn cakaj_medzi_otazkami(
    rx: &std::sync::mpsc::Receiver<PrikazS3>,
    d: Duration,
    odlozeny: &mut Option<PrikazS3>,
) -> bool {
    let koniec = Instant::now() + d;
    loop {
        match rx.recv_timeout(koniec.saturating_duration_since(Instant::now())) {
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => return true,
            Ok(PrikazS3::Predohrev | PrikazS3::Zije) => {}
            Ok(iny) => {
                *odlozeny = Some(iny);
                return false;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return false,
        }
    }
}

impl<M: MiestoS3 + Clone + Send + 'static> VlaknoS3<M> {
    /// R444: prepojenie účtu služby – kód na obrazovku, potom otázky podľa `interval`; iný príkaz ich ukončí.
    /// Do záznamu len stav (kód ani meno účtu nie).
    fn prepojenie(
        &mut self,
        skupina: &str,
        rx: &std::sync::mpsc::Receiver<PrikazS3>,
        odlozeny: &mut Option<PrikazS3>,
    ) {
        use orchidea_tv::s3::UdalostPrepojenia as U;
        let posli = |s: &Self, u: U| (s.posli)(SpravaS3::Prepojenie(u));
        if self.klient().is_none() {
            return posli(self, U::Chyba);
        }
        let Some(k) = self.klient.as_mut() else { return };
        let kod = match k.sluzba_prepoj_zacni(skupina) {
            Ok(kod) => kod,
            Err(e) => {
                let d = druh_chyby(&e);
                (self.posli)(SpravaS3::Zaznam(format!("S3: prepojenie služby – kód – chyba ({d})")));
                return posli(self, U::Chyba);
            }
        };
        posli(self, U::Kod(kod.clone(), teraz_ms()));
        let mut spi = |d: Duration| cakaj_medzi_otazkami(rx, d, odlozeny);
        let Some(k) = self.klient.as_mut() else { return };
        match k.sluzba_prepoj_cakaj(skupina, &kod, &mut spi) {
            // prerušené iným príkazom (zavretá obrazovka)
            Ok(p) if p.stav == lyra_s3::StavPrepojenia::Caka => {}
            Ok(p) => {
                (self.posli)(SpravaS3::Zaznam(format!("S3: prepojenie služby – stav {:?}", p.stav)));
                posli(self, U::Stav(p));
            }
            Err(e) => {
                let d = druh_chyby(&e);
                (self.posli)(SpravaS3::Zaznam(format!("S3: prepojenie služby – chyba ({d})")));
                posli(self, U::Chyba);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// R434: relácia S3 v procese `klic --tv`
// ---------------------------------------------------------------------------------------------------------------

/// Meno zariadenia pri párovaní (server ho ukáže vlastníkovi v zozname zariadení).
const MENO_ZARIADENIA: &str = "ORCHIDEA TV";

/// R434: disk karty ORCHIDEA – ten, z ktorého KLÍČ číta nastavenie (proces TV ho hľadá sám, len čítaním prvých
/// sektorov). Oddiely `boot` a `rpmb` vnútornej pamäte eMMC sa preskočia.
pub fn disk_karty() -> Option<String> {
    let mut mena: Vec<String> = fs::read_dir("/sys/block")
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|m| {
            (m.starts_with("mmcblk") || m.starts_with("sd") || m.starts_with("nvme"))
                && !m.contains("boot")
                && !m.contains("rpmb")
        })
        .collect();
    mena.sort();
    mena.into_iter().find(|m| {
        !crate::zaznam::je_chybny(m)
            && fs::File::open(format!("/dev/{m}"))
                .is_ok_and(|mut f| sklenik_karta::citaj_nastavenie(&mut f).is_ok())
    })
}

/// Obrazovka relácie S3.
enum ObrazovkaS3 {
    /// čaká sa na stav alebo domov zo servera – na TV ostáva Domov
    Ziadna,
    /// R436: zadanie adresy servera (C)
    Adresa(orchidea_tv::s3::ObrazovkaAdresy),
    Parovanie(orchidea_tv::s3::ObrazovkaParovania),
    Domov(Box<orchidea_tv::s3::DomovS3>),
    /// R440: knižnica a hľadanie (C)
    Kniznica(Box<orchidea_tv::s3::KniznicaS3>),
    Detail(Box<orchidea_tv::s3::DetailS3>),
    /// R441: nastavenia (C)
    Nastavenia(Box<orchidea_tv::s3::NastaveniaS3>),
    /// R444: prepojenie služby kódom (C) a skupina služby pre nový kód
    Prepojenie(Box<orchidea_tv::s3::ObrazovkaPrepojenia>, String),
    /// Moje zoznamy (C `ZoznamyS3`) – zoznamy zo služby sledovania
    Zoznamy(Box<orchidea_tv::s3::ZoznamyS3>),
    /// **H172 (bod 7):** meno nového zoznamu na serveri S3 (spoločné zadanie textu)
    NovyZoznam(Box<orchidea_tv::zadanie::ZadanieTextu>),
}

/// Čo má hostiteľ urobiť po kroku relácie.
#[derive(Debug, Clone, PartialEq)]
pub enum KrokS3 {
    Nic,
    /// nakresliť obrazovku relácie ([`RelaciaS3::kresli`])
    Kresli,
    /// H57: zmenilo sa len ľavé menu (pohyb v zameranom menu) – pás menu na uloženom obsahu
    /// ([`RelaciaS3::kresli_menu`]); keď ho relácia nedá, celé kreslenie
    KresliMenu,
    /// H57-3 (C 424bb0f): na domove alebo v knižnici servera sa zmenili len časti (body; z obrazovky po každom
    /// klávese – zlúčené klávesy ich spoja) – výrezy z [`RelaciaS3::kresli_casti`]
    KresliOblast {
        casti: Vec<orchidea_tv::navigacia::Obdlznik>,
    },
    /// relácia skončila – späť na Domov TV
    Zavriet,
    /// R437: prehrať film zo servera – hostiteľ uvoľní obrazovku a spustí `klic --prehraj --s3` s touto úlohou
    Prehraj(lyra_prud::UlohaS3),
}

/// H57-3: tieň podložiek ľavého menu za jeho šírkou (body; C 1235af3 – `LaveMenu::oblast` pri názvoch).
const TIEN_MENU: f32 = 40.0;

/// H62: najviac obrazov obrazoviek v zásobníku (8 MB každý pri 1080p).
pub(crate) const OBRAZOV_V_ZASOBNIKU: usize = 2;

/// H62: obraz obrazovky v zásobníku – verzia obrazovky (C 5020d9f), vzhľad a šírka menu, pre ktoré platí.
struct UlozenyObraz {
    verzia: u64,
    vzhlad: String,
    menu_sirka: f32,
    k: orchidea_vzhlad::kreslic::Kreslic,
    obsah_pod_menu: Option<(usize, usize, Vec<u32>)>,
}

/// H62: vzhľad, od ktorého závisí obraz (téma, pozadie, jazyk) – C: „kľúč: verzia + vzhľad + mierka“ (mierka je
/// relácie).
pub(crate) fn kluc_vzhladu(v: &orchidea_tv::kreslenie::Vzhlad) -> String {
    format!("{:p} {:?} {:?}", v.tema, v.pozadie, v.jazyk)
}

/// H99: najviac kópií plagátov knižnice čakajúcej na overenie (≈ dve obrazovky kariet).
const NAJVIAC_PLAGATOV_OVERENIA: usize = 64;

/// R440: hľadanie sa pošle až po tejto pauze v písaní (C: „napr. 0,6 s bez klávesu“).
const PAUZA_HLADANIA: Duration = Duration::from_millis(600);

/// R434: relácia S3 – obrazovky C a príkazy pre vlákno S3. Každý krok vráti, čo nakresliť, príkazy pre vlákno a
/// riadky do záznamu (bez adries a tokenov).
pub struct RelaciaS3 {
    obrazovka: ObrazovkaS3,
    /// R440: predošlé obrazovky (Domov → Knižnica → Detail); Späť vráti poslednú
    spat: Vec<ObrazovkaS3>,
    /// R437: položka, ktorej plán sa čaká alebo ktorá hrá (po filme sa jej detail obnoví)
    film: Option<String>,
    /// R440: otvoriť nový detail (Otvor), nie obnoviť zobrazený (po filme)
    novy_detail: bool,
    /// Filmy: žánre knižnice zo servera (raz za reláciu) – pre panel filtrov C
    zanre: Option<Vec<String>>,
    /// H95: `PrikazS3::Zanre` už odišiel (odpoveď dostanú všetky knižnice relácie)
    zanre_vyziadane: bool,
    /// **H101 (nález 8):** posledná chyba žánrov (sieť) – znova najskôr po [`ODSTUP_ZANROV`]
    zanre_chyba: Option<Instant>,
    /// **H172:** posledné návrhy náhodného výberu (kľúč filtrov, tituly, z koľkých, opakujú sa) – ostávajú, kým sa
    /// filter nezmení (bod 3g)
    posledne_navrhy: Option<(String, Vec<lyra_s3::SuhrnPolozky>, usize, bool)>,
    /// **H190 D1:** jeden zdroj pravdy o Obľúbených v relácii – zmeny potvrdené serverom (id → stav). Uplatnia sa na
    /// všetky obrazovky (aj v zásobníku Späť), pamäte detailov, súhrnov a strán a na údaje, ktoré prídu neskôr.
    oblubene: std::collections::HashMap<String, bool>,
    /// **H95:** uložené nastavenie knižníc z vlákna (riadky `<záložka> <text C>` – [`SpravaS3::NastavenieKniznice`])
    nastavenie_kniznic: String,
    /// **H95:** zmenené zoradenie či filter knižnice (záložka, text C) – uloží sa po zatvorení panela (alebo pri
    /// odchode z knižnice), nie pri každej voľbe v paneli
    nastavenie_na_ulozenie: Option<(orchidea_tv::s3::Zalozka, String)>,
    /// H95: riadky, ktoré táto relácia uložila – staršia správa vlákna (stav pred uložením) ich neprepíše
    ulozene_v_relacii: String,
    /// R440: hľadanie čakajúce na pauzu v písaní
    hladanie: Option<(lyra_s3::FilterPoloziek, Instant)>,
    /// R440: po filme je riadok „Pokračovať“ na domove servera starý – pri návrate na domov ho obnoviť
    domov_zastaraly: bool,
    stupnica: orchidea_vzhlad::miery::StupnicaTv,
    mierka: f32,
    /// R444: skupina → meno služby z posledných údajov nastavení (pre obrazovku prepojenia)
    mena_sluzieb: Vec<(String, String)>,
    /// H42: posledný zoznam obrázkov poslaný vláknu (nový sa pošle len pri zmene)
    poslane_obrazky: Vec<orchidea_tv::s3::ZiadostObrazka>,
    /// H58: posledný zoznam predčítania poslaný vláknu
    poslane_predcitanie: Vec<orchidea_tv::s3::ZiadostObrazka>,
    /// vlastník 6. 12.: otvorené z Nastavení → Server médií – po spojení rovno nastavenia S3 (nie domov servera)
    na_nastavenia: bool,
    /// ľavé menu S3 (C 35cf3f7) pri domove a knižnici – Ponuka alebo ◀ na ľavom okraji ho zameria
    menu: orchidea_tv::lave_menu::LaveMenu<orchidea_tv::s3::PolozkaNavigacie>,
    /// nastavenia S3 vyžiadané z panela – otvoriť ich nad hocijakou obrazovkou, keď vlákno pošle údaje
    cakaju_nastavenia: bool,
    /// H57: obsah pod pásom ľavého menu a podložky menu – len kým je menu zamerané (`crate::pas_menu`)
    pas_menu: Option<crate::pas_menu::PasMenu>,
    /// H57-3: obsah (bez menu) pod pásom ľavého menu z posledného celého kreslenia – (šírka pásu v bodoch
    /// plátna, výška, body po riadkoch); časť, ktorá pod pás siaha, sa smie preniesť len za ním, ak sa obsah
    /// pod pásom nezmenil
    obsah_pod_menu: Option<(usize, usize, Vec<u32>)>,
    /// H71: prečo pohyb kreslí celú obrazovku (posun radov, nová strana, zamerané menu, iný obsah pod pásom
    /// menu) – hostiteľ ho dá do riadku merania odozvy namiesto „S3“ ([`RelaciaS3::vezmi_dovod_celeho`])
    dovod_celeho: std::cell::Cell<Option<&'static str>>,
    /// H57-6 (C c3e3007): kreslič na celé kreslenie a výrezy – plátno aj písmo sa znova použijú
    kreslic: Option<orchidea_vzhlad::kreslic::Kreslic>,
    /// H62: obraz na televízore (po celom kreslení ho hostiteľ vráti – [`RelaciaS3::vrat_kreslic`]; výrezy a pás
    /// menu sa doň dopĺňajú) a (verzia obrazovky, vzhľad, šírka menu), pre ktoré platí
    obraz: Option<orchidea_vzhlad::kreslic::Kreslic>,
    obraz_meta: Option<(u64, String, f32)>,
    /// H62: meta posledného celého kreslenia, kým hostiteľ obraz nevráti
    cakajuci_meta: Option<(u64, String, f32)>,
    /// H62 (A 7488953200, C 5020d9f): obrazy obrazoviek v zásobníku (najviac [`OBRAZOV_V_ZASOBNIKU`]) – pri návrate
    /// s rovnakou verziou sa len prenesú (Späť okamžite)
    obrazy: Vec<UlozenyObraz>,
    /// H62: návrat na obrazovku so zhodným obrazom – najbližšie kreslenie ho len vráti
    navrat: Option<UlozenyObraz>,
    /// H71: domov sa ukázal z pamäte – po stave „spárované“ ho obnoviť zo servera (profil, domov)
    obnova_domova: bool,
    /// H71: obrazovka domova a jej obraz pre ďalšie otvorenie – odložené pri zatvorení ([`RelaciaS3::odloz`])
    odlozeny: Option<OdlozenyDomovS3>,
    /// H71: domov ukázaný z pamäte – kedy a za koľko ms bol obraz na TV (hostiteľ –
    /// [`RelaciaS3::otvorene_za`]); po obnove zo servera riadok „otvorenie z pamäte · obnova · zmien“
    otvorenie_z_pamate: Option<(Instant, Option<u128>)>,
    /// **H99:** prvé strany knižnice z pamäte (spoločná s vláknom – hostiteľ ju dá
    /// [`RelaciaS3::pouzi_pamat_kniznic`]; bez nej prázdna)
    pamat_kniznic: crate::s3_pamat::PamatKniznicS3,
    /// H99: najbližšia prvá strana knižnice smie z pamäte (otvorenie Filmov či Seriálov – náhľad, OK, Zobraziť
    /// všetko); zmena zoradenia či filtra v knižnici nie (normálne načítanie)
    kniznica_z_pamate: bool,
    /// H99: strany ukázané z pamäte, ktoré vlákno overuje so serverom – (filter, ukázaná strana)
    overenie_kniznic: Vec<(lyra_s3::FilterPoloziek, lyra_s3::StranaPoloziek)>,
    /// H99: server po overení dal ten istý obsah s iným kurzorom ďalšej strany – (kurzor z pamäte, nový)
    nahrada_kurzora: Option<(String, String)>,
    /// H99: ďalšia strana odoslaná s novým kurzorom – (odoslaný filter, filter knižnice)
    cakajuca_nahrada: Option<(lyra_s3::FilterPoloziek, lyra_s3::FilterPoloziek)>,
    /// H99: plagáty knižnice z pamäte, kým čaká na overenie (len vtedy – po ňom preč) – obnovená knižnica ich
    /// dostane hneď
    plagaty_overenia: Vec<(String, orchidea_tv::s3::Plagat)>,
    /// **H117:** detail hneď po OK – pamäť detailov a súhrnov, detail vopred, plagát z RAM, meranie
    /// ([`crate::s3_detail`])
    detail_hned: crate::s3_detail::DetailHned,
}

/// H99: knižnicu ukázanú z pamäte smie overená strana servera nahradiť – nie zoznam Mojich zoznamov, nie s otvoreným
/// panelom a nie po načítaní ďalších strán (H109: aj knižnica v zásobníku pod detailom).
fn da_sa_obnovit(k: &orchidea_tv::s3::KniznicaS3, ukazana: &lyra_s3::StranaPoloziek) -> bool {
    k.zoznam().is_none() && !k.panel_otvoreny() && k.pocet() <= ukazana.polozky.len()
}

/// H71: časť obdĺžnika na obrazovke `sirka` × 1080 (body návrhu); celá mimo → `None`. H139 (D6 kontroly H138): šírka
/// plochy relácie (H130 – široký televízor 2560), nie pevných 1920 – plagát karty vpravo od 1920 sa inak neprekreslil.
fn na_obrazovke(
    o: &orchidea_tv::navigacia::Obdlznik,
    sirka: f32,
) -> Option<orchidea_tv::navigacia::Obdlznik> {
    let (x0, y0) = (o.x.max(0.0), o.y.max(0.0));
    let (x1, y1) = ((o.x + o.w).min(sirka.max(1920.0)), (o.y + o.h).min(1080.0));
    (x1 > x0 && y1 > y0).then(|| orchidea_tv::navigacia::Obdlznik::novy(x0, y0, x1 - x0, y1 - y0))
}

/// **H71:** obrazovka domova servera po zatvorení relácie (aj s plagátmi, zameraním a obrazom na TV, ak
/// zodpovedá jej verzii) – ďalšie otvorenie ju ukáže hneď ([`RelaciaS3::nova_z_pamate`]). Platí pre tú istú
/// stupnicu a mierku; obraz len pre ten istý vzhľad a šírku ľavého menu.
pub struct OdlozenyDomovS3 {
    domov: Box<orchidea_tv::s3::DomovS3>,
    obraz: Option<UlozenyObraz>,
    stupnica: orchidea_vzhlad::miery::StupnicaTv,
    mierka: f32,
}

impl std::fmt::Debug for OdlozenyDomovS3 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "OdlozenyDomovS3(obraz {}, mierka {})", self.obraz.is_some(), self.mierka)
    }
}

/// Výsledok kroku relácie.
#[derive(Debug, Clone, PartialEq)]
pub struct VysledokS3 {
    pub krok: KrokS3,
    pub prikazy: Vec<PrikazS3>,
    pub zaznam: Vec<String>,
}

impl VysledokS3 {
    fn nic() -> VysledokS3 {
        VysledokS3 { krok: KrokS3::Nic, prikazy: Vec::new(), zaznam: Vec::new() }
    }

    /// H42: zlúči ďalší výsledok (viac plagátov naraz – jedno kreslenie); iný krok ako kreslenie má prednosť.
    /// H57: aj zlúčené klávesy – celé kreslenie má prednosť pred pásom menu.
    pub fn pridaj(&mut self, d: VysledokS3) {
        self.prikazy.extend(d.prikazy);
        self.zaznam.extend(d.zaznam);
        match d.krok {
            KrokS3::Nic => {}
            // H57-3: oblasti sa spoja; oblasť s pásom menu → celé kreslenie
            KrokS3::KresliOblast { casti } => match &mut self.krok {
                KrokS3::Nic => self.krok = KrokS3::KresliOblast { casti },
                KrokS3::KresliOblast { casti: a } => a.extend(casti),
                KrokS3::KresliMenu => self.krok = KrokS3::Kresli,
                _ => {}
            },
            KrokS3::KresliMenu if matches!(self.krok, KrokS3::KresliOblast { .. }) => {
                self.krok = KrokS3::Kresli
            }
            KrokS3::KresliMenu if self.krok != KrokS3::Nic => {}
            KrokS3::Kresli
                if !matches!(self.krok, KrokS3::Nic | KrokS3::KresliMenu | KrokS3::KresliOblast { .. }) => {}
            k => self.krok = k,
        }
    }
}

impl RelaciaS3 {
    /// Nová relácia; `mierka` = výška výstupu / 1080 (ako Domov). Prvý príkaz pre vlákno: [`PrikazS3::Stav`].
    pub fn nova(stupnica: orchidea_vzhlad::miery::StupnicaTv, mierka: f32) -> (RelaciaS3, Vec<PrikazS3>) {
        // H190 D6: nová relácia – detail ešte nie je (stará mohla skončiť v detaile)
        DETAIL_NA_OBRAZOVKE.store(false, std::sync::atomic::Ordering::Relaxed);
        (
            RelaciaS3 {
                obrazovka: ObrazovkaS3::Ziadna,
                spat: Vec::new(),
                film: None,
                novy_detail: false,
                zanre: None,
                zanre_vyziadane: false,
                zanre_chyba: None,
                posledne_navrhy: None,
                oblubene: std::collections::HashMap::new(),
                nastavenie_kniznic: String::new(),
                nastavenie_na_ulozenie: None,
                ulozene_v_relacii: String::new(),
                hladanie: None,
                domov_zastaraly: false,
                mena_sluzieb: Vec::new(),
                poslane_obrazky: Vec::new(),
                poslane_predcitanie: Vec::new(),
                na_nastavenia: false,
                menu: orchidea_tv::s3::menu_s3(
                    stupnica,
                    orchidea_tv::s3::PolozkaNavigacie::Domov,
                    lave_menu_rozbalene(),
                ),
                cakaju_nastavenia: false,
                pas_menu: None,
                obsah_pod_menu: None,
                dovod_celeho: std::cell::Cell::new(None),
                kreslic: None,
                obraz: None,
                obraz_meta: None,
                cakajuci_meta: None,
                obrazy: Vec::new(),
                navrat: None,
                obnova_domova: false,
                odlozeny: None,
                otvorenie_z_pamate: None,
                pamat_kniznic: Default::default(),
                kniznica_z_pamate: false,
                overenie_kniznic: Vec::new(),
                nahrada_kurzora: None,
                cakajuca_nahrada: None,
                plagaty_overenia: Vec::new(),
                // H117: v prevádzke pamäť detailov procesu (ďalšie otvorenie S3 ju má), v skúškach vlastná
                detail_hned: crate::s3_detail::DetailHned {
                    pamat: if cfg!(test) { Default::default() } else { crate::s3_detail::spolocna() },
                    ..Default::default()
                },
                stupnica,
                mierka,
            },
            vec![PrikazS3::Stav],
        )
    }

    /// **H71 – Server médií sa otvorí okamžite** (vlastník 7. 12. 20:48: „nech hneď nabehne aplikácia a pri každej
    /// nech to funguje tak“): nová relácia, ktorá ukáže domov servera **hneď** – obrazovku z posledného zatvorenia
    /// (`odlozeny` – zameranie, plagáty, a ak sa nič nezmenilo, aj jej obraz: kreslenie ho len vráti), inak domov
    /// z pamäte (`pamat` – RAM procesu alebo karta po reštarte). Údaje sa potom obnovia na pozadí: stav → profil
    /// (deň z pamäte vlákna) → domov; prekreslí sa len zmena ([`orchidea_tv::s3::DomovS3::obnov_udaje`]). Bez
    /// pamäte ako [`RelaciaS3::nova`] (čaká sa na server). Výsledok: kreslenie, príkazy vláknu, riadok do záznamu.
    pub fn nova_z_pamate(
        stupnica: orchidea_vzhlad::miery::StupnicaTv,
        mierka: f32,
        pamat: Option<UlozenyDomov>,
        odlozeny: Option<OdlozenyDomovS3>,
    ) -> (RelaciaS3, VysledokS3) {
        let (mut r, prikazy) = RelaciaS3::nova(stupnica, mierka);
        let mut v = VysledokS3 { krok: KrokS3::Nic, prikazy, zaznam: Vec::new() };
        let odlozeny = odlozeny.filter(|o| o.stupnica == stupnica && o.mierka == mierka);
        let (domov, obraz, mut opis) = match (odlozeny, pamat) {
            (Some(o), pamat) => {
                let mut dm = o.domov;
                let mut obraz = o.obraz;
                // novší domov v pamäti (predohrev, obnova po zatvorení) – zmena = obraz neplatí
                if let Some(u) = pamat
                    && dm.obnov_udaje(u.domov) != orchidea_tv::s3::AkciaS3::Nic
                {
                    obraz = None;
                }
                (dm, obraz, "obrazovka z minulého otvorenia".to_string())
            }
            (None, Some(u)) => (
                Box::new(orchidea_tv::s3::DomovS3::novy(u.domov, stupnica)),
                None,
                format!("domov z pamäte ({}, vek {} s)", u.zdroj.text(), u.od.elapsed().as_secs()),
            ),
            (None, None) => return (r, v),
        };
        r.obrazovka = ObrazovkaS3::Domov(domov);
        r.okraj_obrazovky();
        if let (Some(u), Some(ver)) = (obraz, r.verzia_obrazovky())
            && u.verzia == ver
            && u.menu_sirka == r.menu.sirka()
        {
            r.navrat = Some(u);
            opis += ", obraz z pamäte";
        }
        r.obnova_domova = true;
        r.otvorenie_z_pamate = Some((Instant::now(), None));
        v.zaznam.push(format!("S3: {opis} – obnova zo servera na pozadí"));
        v.krok = KrokS3::Kresli;
        r.ziadosti(&mut v, false);
        (r, v)
    }

    /// **H99:** pamäť strán knižnice spoločná s vláknom S3 ([`PamatDomovaS3::kniznice`]) – Filmy a Seriály sa potom
    /// otvoria z nej hneď a vlákno ich overí so serverom na pozadí.
    pub fn pouzi_pamat_kniznic(&mut self, p: crate::s3_pamat::PamatKniznicS3) {
        self.pamat_kniznic = p;
    }

    /// **H71:** obrazovka domova odložená pri zatvorení relácie (pre ďalšie otvorenie – hostiteľ si ju drží).
    pub fn odloz(&mut self) -> Option<OdlozenyDomovS3> {
        self.odlozeny.take()
    }

    /// **H71:** hostiteľ zmeral otvorenie z pamäte (od stlačenia po obraz na TV) – do riadku po obnove zo servera.
    pub fn otvorene_za(&mut self, ms: u128) {
        if let Some((_, x)) = self.otvorenie_z_pamate.as_mut() {
            *x = Some(ms);
        }
    }

    /// H71: riadok „S3: otvorenie z pamäte X ms · obnova zo servera Y ms · zmien Z“ (raz za otvorenie z pamäte;
    /// `zmien` = `None` – obnova zlyhala, `druh` chyby).
    fn riadok_obnovy(&mut self, zmien: Result<usize, &str>, v: &mut VysledokS3) {
        let Some((od, x)) = self.otvorenie_z_pamate.take() else { return };
        let x = x.map_or("?".to_string(), |x| x.to_string());
        let y = od.elapsed().as_millis();
        v.zaznam.push(match zmien {
            Ok(z) => format!("S3: otvorenie z pamäte {x} ms · obnova zo servera {y} ms · zmien {z}"),
            Err(druh) => {
                format!("S3: otvorenie z pamäte {x} ms · obnova zo servera zlyhala po {y} ms ({druh})")
            }
        });
    }

    /// H71: pri zatvorení – obrazovka domova servera (aj spod knižnice či detailu) a jej obraz na TV: obraz len keď je
    /// domov na TV, zodpovedá jeho verzii a zameraný je obsah; domov zo zásobníka s obrazom zo zásobníka (H62).
    fn odloz_domov(&mut self) -> Option<OdlozenyDomovS3> {
        let verzia = self.verzia_obrazovky();
        let v_menu = self.menu.v_menu();
        let na_tv = matches!(self.obrazovka, ObrazovkaS3::Domov(_));
        let (mut domov, mut obraz) = match std::mem::replace(&mut self.obrazovka, ObrazovkaS3::Ziadna) {
            ObrazovkaS3::Domov(d) => {
                let obraz = match (self.obraz.take(), self.obraz_meta.take()) {
                    (Some(k), Some((ver, vzhlad, menu_sirka))) if !v_menu && verzia == Some(ver) => {
                        Some(UlozenyObraz {
                            verzia: ver,
                            vzhlad,
                            menu_sirka,
                            k,
                            obsah_pod_menu: self.obsah_pod_menu.take(),
                        })
                    }
                    _ => None,
                };
                (Some(d), obraz)
            }
            ina => {
                self.obrazovka = ina;
                (None, None)
            }
        };
        if domov.is_none()
            && let Some(i) = self.spat.iter().position(|o| matches!(o, ObrazovkaS3::Domov(_)))
            && let ObrazovkaS3::Domov(d) = self.spat.remove(i)
        {
            let ver = d.verzia_obrazu();
            obraz = self.obrazy.iter().position(|u| u.verzia == ver).map(|j| self.obrazy.remove(j));
            domov = Some(d);
        }
        let mut d = domov?;
        // ďalšie otvorenie: zameraný obsah (nie ľavé menu) – zmena obrazu
        if v_menu && na_tv {
            d.nastav_aktivny(true);
            obraz = None;
        }
        Some(OdlozenyDomovS3 { domov: d, obraz, stupnica: self.stupnica, mierka: self.mierka })
    }

    /// Vlastník 6. 12.: Nastavenia → Server médií – adresa, odhlásenie, jazyky. Bez adresy zadanie adresy, bez
    /// párovania párovanie (ako dlaždica), potom rovno nastavenia S3; Späť z nich zavrie reláciu.
    pub fn nova_na_nastaveniach(
        stupnica: orchidea_vzhlad::miery::StupnicaTv,
        mierka: f32,
    ) -> (RelaciaS3, Vec<PrikazS3>) {
        let (mut r, p) = RelaciaS3::nova(stupnica, mierka);
        r.na_nastavenia = true;
        (r, p)
    }

    /// Nakreslí aktuálnu obrazovku (`None` – žiadna, na TV ostáva Domov). H57: keď je zamerané ľavé menu, uloží
    /// obsah pod jeho pásom pre [`RelaciaS3::kresli_menu`] (inak nie – pohyb v obsahu nič nekopíruje).
    pub fn kresli(
        &mut self,
        v: &orchidea_tv::kreslenie::Vzhlad,
    ) -> Option<orchidea_vzhlad::kreslic::Kreslic> {
        let vzhlad = kluc_vzhladu(v);
        // H62: návrat zo zásobníka s nezmeneným obrazom – len ho vrátiť (bez kreslenia)
        if let Some(u) = self.navrat.take()
            && u.vzhlad == vzhlad
            && let Some(verzia) = self.verzia_obrazovky()
        {
            self.obsah_pod_menu = u.obsah_pod_menu;
            self.pas_menu = None;
            if let Some(stary) = self.obraz.take() {
                self.kreslic.get_or_insert(stary);
            }
            self.cakajuci_meta = Some((verzia, vzhlad, self.menu.sirka()));
            return Some(u.k);
        }
        // H57-6: domov, knižnica a zoznamy do znova použitého kresliča; predošlý obraz ostane, kým hostiteľ nevráti nový
        let mut k = match &self.obrazovka {
            ObrazovkaS3::Domov(_) | ObrazovkaS3::Kniznica(_) | ObrazovkaS3::Zoznamy(_) => {
                let mut k = self.kreslic.take().unwrap_or_else(|| {
                    orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, self.mierka, 0)
                });
                match &self.obrazovka {
                    ObrazovkaS3::Domov(d) => d.kresli_do(&mut k, v),
                    ObrazovkaS3::Kniznica(kn) => kn.kresli_do(&mut k, v),
                    ObrazovkaS3::Zoznamy(z) => z.kresli_do(&mut k, v),
                    _ => {}
                }
                k
            }
            _ => self.kresli_obrazovku(v)?,
        };
        // ľavé menu (C 35cf3f7) – po obsahu, len pri domove a knižnici (detail a nastavenia na celú obrazovku)
        let s_menu = self.s_menu();
        // H57-3: obsah pod pásom menu pre výrezy (domov, knižnica, Moje zoznamy) – skopíruje sa len pás
        self.obsah_pod_menu = if s_menu {
            let (pw, ph) = (k.p.sirka, k.p.vyska);
            let za = (((self.menu.sirka() + TIEN_MENU) * k.mierka).ceil() as usize).min(pw);
            let mut body = self.obsah_pod_menu.take().map(|(_, _, b)| b).unwrap_or_default();
            body.clear();
            for y in 0..ph {
                body.extend_from_slice(&k.p.body[y * pw..y * pw + za]);
            }
            Some((za, ph, body))
        } else {
            None
        };
        self.pas_menu = if s_menu && self.menu.v_menu() {
            crate::pas_menu::PasMenu::z_obrazovky(&k, self.menu.oblast(), self.pas_menu.take())
        } else {
            None
        };
        if s_menu {
            self.menu.kresli_na(&mut k, v);
        }
        // H62: nový obraz platí, keď ho hostiteľ vráti; dovtedy žiadny (výrezy by sa dopĺňali do starého)
        if let Some(stary) = self.obraz.take() {
            self.kreslic.get_or_insert(stary);
        }
        self.obraz_meta = None;
        self.cakajuci_meta = self.verzia_obrazovky().map(|x| (x, vzhlad, self.menu.sirka()));
        // H117: detail z pamäte – čas od OK po nakreslený obraz (riadok merania pri ďalšom kroku relácie)
        if let ObrazovkaS3::Detail(d) = &self.obrazovka
            && let Some(m) = self.detail_hned.meranie.as_mut()
            && m.obraz_ms.is_none()
            && m.id == d.id()
        {
            m.obraz_ms = Some(m.od.elapsed().as_millis());
        }
        Some(k)
    }

    /// H62: hostiteľ vráti kreslič z [`RelaciaS3::kresli`] po prenose – relácia si ho drží ako obraz na
    /// televízore (výrezy a pás menu sa doň dopĺňajú; pri odchode do zásobníka sa uloží), predošlý obraz je
    /// kreslič na ďalšie kreslenie (H57-6).
    pub fn vrat_kreslic(&mut self, k: orchidea_vzhlad::kreslic::Kreslic) {
        if let Some(stary) = self.obraz.replace(k) {
            self.kreslic = Some(stary);
        }
        self.obraz_meta = self.cakajuci_meta.take();
    }

    /// **H71:** prečo posledný pohyb kreslil celú obrazovku (napr. „S3, celé – posun radov“) – raz, potom `None`.
    /// Hostiteľ ho dá do riadku merania odozvy klávesu (`TV vstup (…)`) – na krabičke sa tak zmeria, ktoré pohyby
    /// ešte kreslia celé a prečo.
    pub fn vezmi_dovod_celeho(&self) -> Option<&'static str> {
        self.dovod_celeho.take()
    }

    /// **H95:** nová knižnica Filmy alebo Seriály s uloženým zoradením a filtrami ([`SpravaS3::NastavenieKniznice`]),
    /// inak predvolená (Hľadať vždy).
    fn nova_kniznica(&self, z: orchidea_tv::s3::Zalozka) -> orchidea_tv::s3::KniznicaS3 {
        match kluc_zalozky(z).and_then(|k| nastavenie_zalozky(&self.nastavenie_kniznic, k)) {
            Some(t) => orchidea_tv::s3::KniznicaS3::s_nastavenim(self.stupnica, z, t),
            None => orchidea_tv::s3::KniznicaS3::nova(self.stupnica, z),
        }
    }

    /// **H95:** (záložka, nastavenie C, otvorený panel) knižnice na obrazovke – len Filmy a Seriály (nie tituly
    /// zoznamu ani Hľadať).
    fn nastavenie_obrazovky(&self) -> Option<(orchidea_tv::s3::Zalozka, String, bool)> {
        match &self.obrazovka {
            ObrazovkaS3::Kniznica(k)
                if !k.je_nahodny() && k.zoznam().is_none() && kluc_zalozky(k.zalozka()).is_some() =>
            {
                Some((k.zalozka(), k.nastavenie_kniznice(), k.panel_otvoreny()))
            }
            _ => None,
        }
    }

    /// **H95:** po klávese – zmena zoradenia či filtra tej istej knižnice sa zapamätá; uloží sa (`UlozKniznicu`),
    /// keď je panel zatvorený alebo knižnica už nie je na obrazovke. Rovnaké ako uložené sa neukladá.
    fn sleduj_nastavenie_kniznice(
        &mut self,
        pred: Option<(orchidea_tv::s3::Zalozka, String, bool)>,
        v: &mut VysledokS3,
    ) {
        let teraz = self.nastavenie_obrazovky();
        if let (Some((z0, t0, _)), Some((z1, t1, _))) = (&pred, &teraz)
            && z0 == z1
            && t0 != t1
        {
            self.nastavenie_na_ulozenie = Some((*z1, t1.clone()));
        }
        if teraz.as_ref().is_some_and(|x| x.2) {
            return;
        }
        let Some((z, t)) = self.nastavenie_na_ulozenie.take() else { return };
        let Some(k) = kluc_zalozky(z) else { return };
        if nastavenie_zalozky(&self.nastavenie_kniznic, k) == Some(t.as_str()) {
            return;
        }
        let riadok = format!("{k} {t}");
        self.nastavenie_kniznic = zluc_nastavenie_kniznice(&self.nastavenie_kniznic, &riadok);
        self.ulozene_v_relacii = zluc_nastavenie_kniznice(&self.ulozene_v_relacii, &riadok);
        v.zaznam.push(format!("S3: knižnica {k} – zoradenie a filtre uložené ({t})"));
        v.prikazy.push(PrikazS3::UlozKniznicu(riadok));
    }

    /// **H121:** filtre náhodného výberu (panel knižnice – ľavé menu Filtre) sa zapamätajú a uložia (riadok
    /// [`KLUC_NAHODNEHO`] v slote `KNIZNICA`) hneď po zmene; rovnaké ako uložené a prázdne bez uložených nie.
    fn sleduj_nahodny(&mut self, v: &mut VysledokS3) {
        let ObrazovkaS3::Kniznica(k) = &self.obrazovka else { return };
        let Some(t) = k.nastavenie_nahodneho() else { return };
        let ulozene = nastavenie_zalozky(&self.nastavenie_kniznic, KLUC_NAHODNEHO);
        if ulozene == Some(t.as_str())
            || (ulozene.is_none() && t == orchidea_tv::s3::FiltreNahodneho::default().nastavenie())
        {
            return;
        }
        // H172: zásobník nových filtrov vopred – strany až v pokoji 5 s (H181 D1, H190 D6); nedokončené medzistavy
        // zaškrtávania vlákno zahodí, zbiera sa len najnovší filter (H181 D2)
        if let Some(f) = k.filtre_nahodneho_vyberu() {
            v.prikazy.push(PrikazS3::NahodneVopred(Box::new(f.clone())));
        }
        let riadok = format!("{KLUC_NAHODNEHO} {t}");
        self.nastavenie_kniznic = zluc_nastavenie_kniznice(&self.nastavenie_kniznic, &riadok);
        self.ulozene_v_relacii = zluc_nastavenie_kniznice(&self.ulozene_v_relacii, &riadok);
        v.zaznam.push(format!("S3: náhodný výber – filtre uložené ({t})"));
        v.prikazy.push(PrikazS3::UlozKniznicu(riadok));
    }

    /// **H172:** obrazovka Náhodný výber s uloženými filtrami; posledné návrhy tých istých filtrov (relácia ich drží –
    /// výsledky platia, kým sa filter nezmení), inak sa vypýtajú (`v`).
    fn otvor_nahodny(&mut self, v: &mut VysledokS3) {
        self.hladanie = None;
        let filtre = orchidea_tv::s3::FiltreNahodneho::z_nastavenia(&self.nastavenie_nahodneho());
        let kluc = filtre.kluc_zasobnika();
        let mut kn = orchidea_tv::s3::KniznicaS3::nahodneho(self.stupnica, filtre.clone());
        match self.posledne_navrhy.as_ref().filter(|n| n.0 == kluc) {
            Some((_, tituly, z_kolkych, opakuju_sa)) => {
                let _ = kn.udalost(orchidea_tv::s3::UdalostKniznice::Navrhy {
                    tituly: tituly.clone(),
                    z_kolkych: *z_kolkych,
                    opakuju_sa: *opakuju_sa,
                });
            }
            None => {
                let _ = kn.udalost(orchidea_tv::s3::UdalostKniznice::StavNahodneho(
                    orchidea_tv::s3::StavNahodneho::Hladam,
                ));
                v.prikazy.push(PrikazS3::NahodneNavrhy { filtre: Box::new(filtre), vynechat: Vec::new() });
            }
        }
        self.otvor(ObrazovkaS3::Kniznica(Box::new(kn)), v);
        self.ziadosti(v, false);
    }

    /// **H172 (bod 3b):** ďalšie (iné) návrhy na obrazovke Náhodný výber – „Hľadám…“ a príkaz vláknu.
    fn dalsie_navrhy(&mut self, v: &mut VysledokS3) {
        let ObrazovkaS3::Kniznica(kn) = &mut self.obrazovka else { return };
        if !kn.je_nahodny() {
            return;
        }
        let filtre = kn.filtre_nahodneho_vyberu().cloned().unwrap_or_default();
        let vynechat = kn.id_poloziek();
        let _ = kn
            .udalost(orchidea_tv::s3::UdalostKniznice::StavNahodneho(orchidea_tv::s3::StavNahodneho::Hladam));
        v.prikazy.push(PrikazS3::NahodneNavrhy { filtre: Box::new(filtre), vynechat });
        v.krok = KrokS3::Kresli;
    }

    /// **H121:** uložené filtre náhodného výberu (riadok nastavenia; bez nich prázdny).
    fn nastavenie_nahodneho(&self) -> String {
        nastavenie_zalozky(&self.nastavenie_kniznic, KLUC_NAHODNEHO).unwrap_or_default().to_string()
    }

    /// H62: verzia obrazu aktuálnej obrazovky (C 5020d9f); `None` = obrazovka ju nemá (obraz sa neukladá).
    fn verzia_obrazovky(&self) -> Option<u64> {
        match &self.obrazovka {
            ObrazovkaS3::Domov(d) => Some(d.verzia_obrazu()),
            ObrazovkaS3::Kniznica(k) => Some(k.verzia_obrazu()),
            ObrazovkaS3::Zoznamy(z) => Some(z.verzia_obrazu()),
            ObrazovkaS3::Detail(d) => Some(d.verzia_obrazu()),
            ObrazovkaS3::Nastavenia(n) => Some(n.verzia_obrazu()),
            _ => None,
        }
    }

    /// H62: výrez alebo pás menu aj do obrazu na televízore (verzia obrazovky po kroku).
    fn dopln_obraz(&mut self, x0: usize, y0: usize, p: &orchidea_pismo::Platno) {
        let Some(k) = self.obraz.as_mut() else { return };
        let (pw, ph) = (k.p.sirka, k.p.vyska);
        if x0 + p.sirka > pw || y0 + p.vyska > ph {
            self.obraz = None;
            self.obraz_meta = None;
            return;
        }
        for y in 0..p.vyska {
            let i = (y0 + y) * pw + x0;
            k.p.body[i..i + p.sirka].copy_from_slice(&p.body[y * p.sirka..(y + 1) * p.sirka]);
        }
    }

    /// H57-3 (C 424bb0f, e2b4f43): po kroku [`KrokS3::KresliOblast`] len zmenené časti domova, knižnice alebo
    /// Moje zoznamy – (obdĺžnik
    /// v bodoch, obraz) bod po bode ako tie isté kusy celého kreslenia. Zamerané menu, menu nad obsahom alebo
    /// časť karty pod pásom menu → `None` (celé kreslenie).
    pub fn kresli_casti(
        &mut self,
        v: &orchidea_tv::kreslenie::Vzhlad,
        casti: &[orchidea_tv::navigacia::Obdlznik],
    ) -> Option<Vec<(orchidea_tv::navigacia::Obdlznik, orchidea_pismo::Platno)>> {
        if self.menu.v_menu() || self.menu.oblast().w >= 1920.0 || casti.is_empty() {
            self.dovod_celeho.set(Some(if self.menu.v_menu() {
                "S3, celé – zamerané menu"
            } else {
                "S3, celé – menu nad obsahom"
            }));
            return None;
        }
        // H71: bez obsahu pod pásom menu (prvé kreslenie) – celé
        self.dovod_celeho.set(Some("S3, celé – bez obsahu pod menu"));
        // nezamerané menu kreslí len svoj pás s tieňom podložiek (C 1235af3: šírka + 40) – a ten sa pri pohybe
        // nemení. Časť, ktorá pod pás siaha (pás nadpisu radu cez celú šírku, tieň prvej karty), sa nakreslí od
        // ľavého okraja; ak sa jej obsah pod pásom nezmenil (porovnanie s obsahom z posledného celého kreslenia),
        // prenesie sa len za pásom, inak celé kreslenie (skúška `h57_3_casti_s3_ako_cele_kreslenie` bod po bode)
        let m = self.mierka;
        let za_menu = self.obsah_pod_menu.as_ref()?.0 as f32 / m;
        let rozsirene: Vec<_> = casti
            .iter()
            .map(|c| {
                if c.x < za_menu && c.x > 0.0 {
                    orchidea_tv::navigacia::Obdlznik::novy(0.0, c.y, c.x + c.w, c.h)
                } else {
                    *c
                }
            })
            .collect();
        // H57-6: do znova použitého kresliča (plátno a písmo)
        let mut kr = self
            .kreslic
            .take()
            .unwrap_or_else(|| orchidea_vzhlad::kreslic::Kreslic::novy(1920.0, 1080.0, m, 0));
        let vyrezy = match &self.obrazovka {
            ObrazovkaS3::Domov(d) => d.kresli_casti_do(&mut kr, v, &rozsirene),
            ObrazovkaS3::Kniznica(k) => k.kresli_casti_do(&mut kr, v, &rozsirene),
            ObrazovkaS3::Zoznamy(z) => z.kresli_casti_do(&mut kr, v, &rozsirene),
            _ => Vec::new(),
        };
        self.kreslic = Some(kr);
        let (za, vyska, pod_menu) = self.obsah_pod_menu.as_ref()?;
        let za = *za;
        // H71: odtiaľ `None` = časť siaha pod spodok plátna
        self.dovod_celeho.set(Some("S3, celé – časť mimo plátna"));
        let mut vysledok = Vec::with_capacity(vyrezy.len());
        // H71: časti, pod ktorými sa obsah pod pásom menu zmenil (posun radu, tieň prvej karty) – (časť, x0, y0, obraz)
        let mut zmenene = Vec::new();
        for (r, p) in vyrezy {
            let x0 = (r.x * m).round().max(0.0) as usize;
            let y0 = (r.y * m).round().max(0.0) as usize;
            if x0 >= za {
                vysledok.push((r, p));
                continue;
            }
            if y0 + p.vyska > *vyska {
                return None;
            }
            // stĺpce pod pásom menu: obsah ten istý ako pri poslednom celom kreslení?
            let pod = (za - x0).min(p.sirka);
            let rovnake = (0..p.vyska).all(|y| {
                p.body[y * p.sirka..y * p.sirka + pod]
                    == pod_menu[(y0 + y) * za + x0..(y0 + y) * za + x0 + pod]
            });
            if !rovnake {
                zmenene.push((r, x0, y0, p));
                continue;
            }
            if pod == p.sirka {
                continue;
            }
            // len stĺpce za pásom
            let w = p.sirka - pod;
            let mut o = orchidea_pismo::Platno::nove(w, p.vyska, 0);
            for y in 0..p.vyska {
                o.body[y * w..(y + 1) * w].copy_from_slice(&p.body[y * p.sirka + pod..(y + 1) * p.sirka]);
            }
            let r2 = orchidea_tv::navigacia::Obdlznik::novy((x0 + pod) as f32 / m, r.y, w as f32 / m, r.h);
            vysledok.push((r2, o));
        }
        // H71 (pohyb v S3 bez celej obrazovky): obsah pod pásom menu sa zmenil – predtým celé kreslenie (02:
        // 150–210 ms). Teraz: nový obsah do pamäte pod menu, menu (podložky s tieňom a položky – skladá sa bod po
        // bode na obsah pod ním) na kreslič s práve nakreslenými časťami a časť sa vyreže aj s menu – bod po bode
        // ako celé kreslenie (skúška `h57_3_casti_s3_ako_cele_kreslenie`)
        if !zmenene.is_empty() {
            let (_, _, pod_menu) = self.obsah_pod_menu.as_mut()?;
            for (_, x0, y0, p) in &zmenene {
                let pod = (za - x0).min(p.sirka);
                for y in 0..p.vyska {
                    let i = (y0 + y) * za + x0;
                    pod_menu[i..i + pod].copy_from_slice(&p.body[y * p.sirka..y * p.sirka + pod]);
                }
            }
            let mut kr = self.kreslic.take()?;
            self.menu.kresli_na(&mut kr, v);
            for (r, ..) in zmenene {
                vysledok.push(orchidea_tv::kreslenie::vyrez(&kr, r));
            }
            self.kreslic = Some(kr);
        }
        self.dovod_celeho.set(None);
        // H62: výrezy aj do obrazu na televízore – ten potom zodpovedá aktuálnej verzii obrazovky
        if self.obraz_meta.is_some() {
            for (r, p) in &vysledok {
                self.dopln_obraz((r.x * m).round().max(0.0) as usize, (r.y * m).round().max(0.0) as usize, p);
            }
            let verzia = self.verzia_obrazovky();
            match (&mut self.obraz_meta, verzia) {
                (Some(meta), Some(x)) if self.obraz.is_some() => meta.0 = x,
                _ => self.obraz_meta = None,
            }
        }
        Some(vysledok)
    }

    /// H57: po pohybe v zameranom ľavom menu (obsah sa nezmenil) – menu na uloženom obsahu, len v páse menu, podložky
    /// s tieňom z pamäte. Vráti obraz pásu a jeho ľavý horný bod v bodoch plátna – bod po bode rovnaký ako ten istý
    /// kus z [`RelaciaS3::kresli`]. `None` = treba celé kreslenie (prvé zameranie menu, iná šírka menu).
    pub fn kresli_menu(
        &mut self,
        v: &orchidea_tv::kreslenie::Vzhlad,
    ) -> Option<(&orchidea_pismo::Platno, usize, usize)> {
        if !(self.s_menu() && self.menu.v_menu()) {
            return None;
        }
        let (p, x0, y0) = self.pas_menu.as_mut()?.kresli(&self.menu, v)?;
        // H62: pás menu aj do obrazu na televízore (pohyb v menu obsah nemení)
        if let Some(k) = self.obraz.as_mut() {
            let (pw, ph) = (k.p.sirka, k.p.vyska);
            if x0 + p.sirka <= pw && y0 + p.vyska <= ph {
                for y in 0..p.vyska {
                    let i = (y0 + y) * pw + x0;
                    k.p.body[i..i + p.sirka].copy_from_slice(&p.body[y * p.sirka..(y + 1) * p.sirka]);
                }
            } else {
                self.obraz = None;
                self.obraz_meta = None;
            }
        }
        Some((p, x0, y0))
    }

    fn kresli_obrazovku(
        &self,
        v: &orchidea_tv::kreslenie::Vzhlad,
    ) -> Option<orchidea_vzhlad::kreslic::Kreslic> {
        match &self.obrazovka {
            ObrazovkaS3::Ziadna => None,
            ObrazovkaS3::Adresa(o) => Some(o.kresli(v, self.mierka)),
            ObrazovkaS3::Parovanie(o) => Some(o.kresli(v, self.mierka)),
            ObrazovkaS3::Domov(d) => Some(d.kresli(v, self.mierka)),
            ObrazovkaS3::Kniznica(k) => Some(k.kresli(v, self.mierka)),
            ObrazovkaS3::Detail(d) => Some(d.kresli(v, self.mierka)),
            ObrazovkaS3::Nastavenia(n) => Some(n.kresli(v, self.mierka)),
            ObrazovkaS3::Prepojenie(o, _) => Some(o.kresli(v, self.mierka)),
            ObrazovkaS3::Zoznamy(z) => Some(z.kresli(v, self.mierka)),
            ObrazovkaS3::NovyZoznam(z) => Some(z.kresli(v, self.mierka)),
        }
    }

    /// R436, R440: píše sa text (adresa servera, hľadanie)? Vtedy idú do relácie znaky – číslice ovládača ako
    /// v SMS a USB klávesnica.
    pub fn pise_text(&self) -> bool {
        match &self.obrazovka {
            ObrazovkaS3::Adresa(_) | ObrazovkaS3::NovyZoznam(_) => true,
            ObrazovkaS3::Kniznica(k) => k.zalozka() == orchidea_tv::s3::Zalozka::Hladat,
            _ => false,
        }
    }

    /// R440: kedy sa má relácia zobudiť (čakajúce hľadanie; H117: detail vopred po pokoji) – hostiteľ podľa toho
    /// skráti čakanie slučky.
    pub fn najblizsi_termin(&self) -> Option<Instant> {
        let h = self.hladanie.as_ref().map(|(_, t)| *t);
        let d = self.detail_hned.vopred.as_ref().map(|(_, t)| *t);
        match (h, d) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// R440: termín prišiel – pošle čakajúce hľadanie. **H117:** detail vopred zameranej karty (raz za
    /// [`crate::s3_detail::VOPRED_ZNOVA`] na id).
    pub fn termin(&mut self, teraz: Instant) -> VysledokS3 {
        let mut v = VysledokS3::nic();
        if self.hladanie.as_ref().is_some_and(|(_, t)| teraz >= *t)
            && let Some((f, _)) = self.hladanie.take()
        {
            v.prikazy.push(PrikazS3::Polozky(Box::new(f)));
        }
        if self.detail_hned.vopred.as_ref().is_some_and(|(_, t)| teraz >= *t)
            && let Some((id, _)) = self.detail_hned.vopred.take()
            && self.zamerana_karta().as_deref() == Some(id.as_str())
            && self.detail_hned.ziadosti_vopred.smie(&id, teraz)
        {
            v.prikazy.push(PrikazS3::DetailVopred(id));
        }
        self.riadok_detailu(&mut v);
        v
    }

    /// Je na TV obrazovka relácie (inak ešte Domov)?
    #[cfg(test)]
    pub fn kresli_sa(&self) -> bool {
        !matches!(self.obrazovka, ObrazovkaS3::Ziadna)
    }

    /// Otvorí obrazovku nad aktuálnou (zásobník pre Späť).
    fn otvor(&mut self, o: ObrazovkaS3, v: &mut VysledokS3) {
        // H62: obraz odchádzajúcej obrazovky, ak zodpovedá jej verzii – pre okamžitý návrat
        let verzia = self.verzia_obrazovky();
        let obsah_pod_menu = self.obsah_pod_menu.take();
        if let (Some(k), Some((ver, vzhlad, menu_sirka))) = (self.obraz.take(), self.obraz_meta.take()) {
            if verzia == Some(ver) {
                if self.obrazy.len() >= OBRAZOV_V_ZASOBNIKU {
                    let u = self.obrazy.remove(0);
                    self.kreslic.get_or_insert(u.k);
                }
                self.obrazy.push(UlozenyObraz { verzia: ver, vzhlad, menu_sirka, k, obsah_pod_menu });
            } else {
                self.kreslic.get_or_insert(k);
            }
        }
        let stara = std::mem::replace(&mut self.obrazovka, o);
        if !matches!(stara, ObrazovkaS3::Ziadna) {
            self.spat.push(stara);
        }
        self.okraj_obrazovky();
        v.krok = KrokS3::Kresli;
    }

    /// Akcia obrazovky C → krok a príkazy.
    fn akcia(&mut self, a: orchidea_tv::s3::AkciaS3, v: &mut VysledokS3) {
        use orchidea_tv::s3::AkciaS3 as A;
        match a {
            A::Nic => {}
            A::Prekresli(_) => v.krok = KrokS3::Kresli,
            A::NovyKod => match &self.obrazovka {
                // R444: nový kód prepojenia služby
                ObrazovkaS3::Prepojenie(_, skupina) => v.prikazy.push(PrikazS3::Prepoj(skupina.clone())),
                _ => v.prikazy.push(PrikazS3::Parovanie { meno: MENO_ZARIADENIA.into() }),
            },
            // vlákno po schválení samo pošle stav (spárované) → profil a domov
            A::Prihlaseny => v.zaznam.push("S3: párovanie schválené".into()),
            A::Zavriet => match self.spat.pop() {
                // R440: späť na predošlú obrazovku (detail → knižnica/domov, knižnica → domov)
                Some(predosla)
                    if !matches!(self.obrazovka, ObrazovkaS3::Adresa(_) | ObrazovkaS3::Parovanie(_)) =>
                {
                    // R444: z prepojenia späť do nastavení – načítať znova (stav služby; ukončí aj otázky vlákna)
                    if matches!(self.obrazovka, ObrazovkaS3::Prepojenie(..)) {
                        v.prikazy.push(PrikazS3::Nastavenia);
                    }
                    self.obrazovka = predosla;
                    self.hladanie = None;
                    self.okraj_obrazovky();
                    v.krok = KrokS3::Kresli;
                    // po filme obnoviť domov servera (riadok „Pokračovať“)
                    if matches!(self.obrazovka, ObrazovkaS3::Domov(_))
                        && std::mem::take(&mut self.domov_zastaraly)
                    {
                        v.prikazy.push(PrikazS3::Domov);
                    }
                }
                _ => {
                    self.zavri(v);
                }
            },
            // Moje zoznamy: titul mimo knižnice servera sa neotvára (stlmený – nie je čo prehrať)
            A::Otvor(id) if id.starts_with(PREDPONA_MIMO_KNIZNICE) => {
                v.zaznam.push("S3: Moje zoznamy – titul nie je v knižnici servera".into())
            }
            // H117: detail hneď z pamäte (vopred alebo súhrn karty), inak po starom – čaká na server
            A::Otvor(id) => self.otvor_detail(id, v),
            // H169 (bod 24 vlastníka 9. 12. – „Prehrať“ v detaile seriálu nezačne prehrávať): tlačidlo seriálu
            // posielalo id seriálu (bez `next_item_id` v detaile) → plán servera zlyhal; diel teraz vyberie vlákno
            // (rozpozeraný, inak prvý nepozretý, inak prvý). **H175 D2:** keď detail `next_item_id` má, tlačidlo pošle
            // ten diel (jeho text „Pokračovať S · D“ = čo sa prehrá) – ide ako doteraz `Plan`; diel z radu dielov tiež.
            A::Prehraj { id, .. }
                if matches!(&self.obrazovka, ObrazovkaS3::Detail(d) if d.je_serial() && d.id() == id
                    && matches!(d.zameranie(), Some((orchidea_tv::s3::ZonaDetailu::Tlacidla, _)))) =>
            {
                v.zaznam.push("S3: prehrať seriál – vyberám diel".into());
                // po filme sa obnoví detail seriálu (tlačidlo „Pokračovať S · D“)
                self.film = Some(id.clone());
                v.prikazy.push(PrikazS3::PlanSerialu { serial: id });
            }
            A::Prehraj { id, od_zaciatku } => {
                v.zaznam.push(format!(
                    "S3: prehrať{} – žiadam plán",
                    if od_zaciatku { " od začiatku" } else { "" }
                ));
                self.film = Some(id.clone());
                v.prikazy.push(PrikazS3::Plan { polozka: id, od_zaciatku });
            }
            // R436: adresa ide len vláknu – do záznamu nikdy
            A::Adresa(a) => {
                v.zaznam.push("S3: adresa servera zadaná – overuje sa".into());
                v.prikazy.push(PrikazS3::Adresa(a));
                // H117: iný server – detaily a súhrny preč
                let mut p = crate::s3_detail::zamkni(&self.detail_hned.pamat);
                p.detaily.zabudni();
                p.suhrny.zabudni();
                drop(p);
            }
            // C 6. 12.: karta „Zobraziť všetko“ na konci radu domova – celý rad ako mriežka zapojí F (A 7456077686)
            // C df8be98/78631ee: „Zobraziť všetko“ na konci radu domova – rady KLÍČa `orchidea:novo-*` = knižnica
            // s triedením Novo pridané; blok servera zatiaľ knižnica Filmy (filter bloku podľa diagnostiky neskôr)
            A::ZobrazVsetko(id) => {
                use orchidea_tv::s3::{KniznicaS3, Triedenie, Zalozka};
                let kn = match id.as_str() {
                    "orchidea:novo-filmy" => {
                        KniznicaS3::s_triedenim(self.stupnica, Zalozka::Filmy, Triedenie::Pridane)
                    }
                    "orchidea:novo-serialy" => {
                        KniznicaS3::s_triedenim(self.stupnica, Zalozka::Serialy, Triedenie::Pridane)
                    }
                    _ => KniznicaS3::nova(self.stupnica, Zalozka::Filmy),
                };
                v.zaznam.push(format!(
                    "S3: Zobraziť všetko – {}",
                    if id.starts_with("orchidea:") { "rad KLÍČa" } else { "blok servera, knižnica Filmy" }
                ));
                self.otvor(ObrazovkaS3::Kniznica(Box::new(kn)), v);
                self.kniznica_z_pamate = true;
                self.ziadosti(v, false);
            }
            // C 6. 12.: detail – verzia a stopy; kým F nezapojí verziu a stopy do plánu, prehrá sa ako doteraz
            // C 0e92a76: Verzia a Stopy z detailu – plán s nimi (súbor, zvuk, titulky)
            A::PrehrajVolbu { id, od_zaciatku, verzia, zvuk, titulky } => {
                v.zaznam.push(format!(
                    "S3: prehrať{} – verzia {}, zvuk {}, titulky {} – žiadam plán",
                    if od_zaciatku { " od začiatku" } else { "" },
                    if verzia.is_some() { "zvolená" } else { "predvolená" },
                    zvuk.map_or("predvolený".into(), |z| z.to_string()),
                    match &titulky {
                        None => "predvolené",
                        Some(orchidea_tv::s3::StopaTitulkov::Vypnute) => "vypnuté",
                        Some(_) => "zvolené",
                    }
                ));
                self.film = Some(id.clone());
                v.prikazy.push(PrikazS3::PlanVolby {
                    polozka: id,
                    od_zaciatku,
                    subor: verzia,
                    zvuk,
                    titulky,
                });
            }
            // C 0e92a76: Pozreté – server; Obľúbené a Chcem vidieť čakajú na klienta (D)
            A::Oznac { id, co: orchidea_tv::s3::Oznacenie::Pozrete, zapnut } => {
                self.novy_detail = false;
                v.prikazy.push(PrikazS3::Pozrete { polozka: id, pozrete: zapnut });
            }
            // H172 (bod 4): Obľúbené a Chcem vidieť na serveri S3 (detail – okrúhle tlačidlá)
            A::Oznac { id, co, zapnut } => {
                self.novy_detail = false;
                v.prikazy.push(PrikazS3::Oznac { polozka: id, co, zapnut, detail: true });
            }
            A::DoZoznamu(_) => v.zaznam.push("S3: do zoznamu – zatiaľ nezapojené".into()),
            // C (dohoda s F/A 7494692826): náhodný výber v knižnici – H95: filter knižnice serveru bez zmeny, titul
            // potom otvorí `SpravaS3::Nahodny`
            A::Nahodny(f) => {
                v.prikazy.push(PrikazS3::Nahodny(f));
                // H172 (3f): panel sa zavrel bez prekreslenia – obraz s panelom nesmie ostať platný (H62)
                v.krok = KrokS3::Kresli;
            }
            // H172: návrhy náhodného výberu (Ďalšie návrhy, Zobraziť návrhy, zmena filtrov) – obrazovka už ukazuje
            // „Hľadám…“ a panel je zavretý → prekresliť hneď (3f), vynechať tituly na obrazovke
            A::NahodneNavrhy { filtre, dalsie } => {
                let vynechat = match &self.obrazovka {
                    ObrazovkaS3::Kniznica(k) if dalsie => k.id_poloziek(),
                    _ => Vec::new(),
                };
                v.prikazy.push(PrikazS3::NahodneNavrhy { filtre, vynechat });
                v.krok = KrokS3::Kresli;
            }
        }
    }

    /// R441: príkaz obrazovky nastavení.
    fn prikaz_nastaveni(&mut self, p: orchidea_tv::s3::PrikazNastaveni, v: &mut VysledokS3) {
        use orchidea_tv::s3::PrikazNastaveni as P;
        match p {
            P::JazykZvuku(j) => v.prikazy.push(PrikazS3::Jazyk { zvuk: true, jazyk: j }),
            P::JazykTitulkov(j) => v.prikazy.push(PrikazS3::Jazyk { zvuk: false, jazyk: j }),
            P::VelkostTitulkov(t) => v.prikazy.push(PrikazS3::VelkostTitulkov(t)),
            // R444: obrazovka prepojenia nad nastaveniami; meno služby z údajov nastavení (inak skupina)
            P::Prepoj(skupina) => {
                let meno = self
                    .mena_sluzieb
                    .iter()
                    .find(|(id, _)| *id == skupina)
                    .map_or_else(|| skupina.clone(), |(_, n)| n.clone());
                let (o, a) = orchidea_tv::s3::ObrazovkaPrepojenia::nova(self.stupnica, meno);
                v.zaznam.push("S3: prepojenie služby".into());
                self.otvor(ObrazovkaS3::Prepojenie(Box::new(o), skupina), v);
                self.akcia(a, v);
            }
            // nová adresa = nový server: zadanie, po overení párovanie (zásobník sa vyprázdni)
            P::Adresa => {
                self.spat.clear();
                self.obrazovka = ObrazovkaS3::Adresa(orchidea_tv::s3::ObrazovkaAdresy::nova(
                    self.stupnica,
                    Some("https://"),
                ));
                v.krok = KrokS3::Kresli;
            }
            P::Odhlasit => {
                v.zaznam.push("S3: odhlásiť".into());
                v.prikazy.push(PrikazS3::Odhlas);
                // H117: detaily a súhrny (údaje používateľa) preč
                let mut p = crate::s3_detail::zamkni(&self.detail_hned.pamat);
                p.detaily.zabudni();
                p.suhrny.zabudni();
                drop(p);
            }
            P::Zavriet => self.akcia(orchidea_tv::s3::AkciaS3::Zavriet, v),
        }
    }

    /// Koniec relácie – späť na Domov TV; iný príkaz ukončí otázky párovania vo vlákne. H71: obrazovka domova
    /// (a jej obraz) ostane pre ďalšie otvorenie ([`RelaciaS3::odloz`]).
    fn zavri(&mut self, v: &mut VysledokS3) {
        self.odlozeny = self.odloz_domov();
        // H99: overenie knižnice už nikomu – kópie plagátov preč
        self.overenie_kniznic.clear();
        self.plagaty_overenia.clear();
        self.obnova_domova = false;
        self.otvorenie_z_pamate = None;
        self.obrazovka = ObrazovkaS3::Ziadna;
        self.spat.clear();
        self.hladanie = None;
        // H42: čakajúce plagáty preč (chladne); H58: aj predčítanie
        if !self.poslane_obrazky.is_empty() || !self.poslane_predcitanie.is_empty() {
            self.poslane_obrazky.clear();
            self.poslane_predcitanie.clear();
            v.prikazy.push(PrikazS3::Obrazky {
                ziadosti: Vec::new(),
                mierka: self.mierka,
                predcitanie: Vec::new(),
            });
        }
        v.prikazy.push(PrikazS3::Stav);
        v.krok = KrokS3::Zavriet;
    }

    /// Plagáty, deti a strany, ktoré si obrazovka pýta (po údajoch a po pohybe). `pauza` = hľadanie počká na
    /// pauzu v písaní (R440).
    fn ziadosti(&mut self, v: &mut VysledokS3, pauza: bool) {
        let mierka = self.mierka;
        // H99: prvá strana z pamäte len hneď po otvorení knižnice (nie po zmene zoradenia či filtra)
        let z_pamate = std::mem::take(&mut self.kniznica_z_pamate);
        // H42: obrazovka zabudne vypýtané obrázky → celý zoznam chýbajúcich v poradí obrazovky (služba plagátov
        // nahradí predošlý zoznam, nepotrebné zruší); pošle sa len pri zmene
        let obrazky = match &mut self.obrazovka {
            ObrazovkaS3::Domov(d) => {
                d.zabudni_ziadosti();
                d.potrebne_obrazky()
            }
            ObrazovkaS3::Detail(detail) => {
                v.prikazy.extend(detail.potrebne_deti().into_iter().map(PrikazS3::Deti));
                detail.zabudni_ziadosti();
                let mut z = detail.potrebne_obrazky();
                // **H142:** plagát detailu, ktorý ešte nemá (nebol v RAM – náhodný výber, Moje zoznamy …), pred
                // pozadím stránky – služba plagátov ide podľa poradia a v teple dekóduje po jednom; pozadie (1920
                // bodov z originálu) je najdrahšie (02 X96 8. 12. 20:11:52: detail 9 obrázkov zo siete, priemer
                // 1663 ms, najdlhšie 2392 ms – vlastník: „plagát v detaile ~2 s“)
                if let Some(i) = z.iter().position(|x| x.id.strip_suffix("#plagat") == Some(detail.id())) {
                    let p = z.remove(i);
                    z.insert(0, p);
                }
                // H117: plagát z RAM bol užší – ostrejší v šírke detailu na pozadí (po pozadí stránky)
                match &self.detail_hned.ostry_plagat {
                    Some(o) if o.id.strip_suffix("#plagat") == Some(detail.id()) => {
                        if !z.iter().any(|x| x.id == o.id) {
                            z.push(o.clone());
                        }
                    }
                    Some(_) => self.detail_hned.ostry_plagat = None,
                    None => {}
                }
                z
            }
            ObrazovkaS3::Kniznica(k) => {
                // H95: žánre pre panel filtrov – zo servera raz za reláciu, ďalšie knižnice z pamäte relácie;
                // H101 (nález 8): po chybe siete znova pri ďalšom kroku v knižnici, najskôr po `ODSTUP_ZANROV`
                // (bez časovača – len keď človek v knižnici niečo robí)
                let potrebuje = k.potrebne_zanre();
                match &self.zanre {
                    Some(z) if potrebuje => {
                        let _ = k.udalost(orchidea_tv::s3::UdalostKniznice::Zanre(z.clone()));
                    }
                    None if !self.zanre_vyziadane
                        && (potrebuje || self.zanre_chyba.is_some())
                        && self.zanre_chyba.is_none_or(|t| t.elapsed() >= ODSTUP_ZANROV) =>
                    {
                        self.zanre_vyziadane = true;
                        v.prikazy.push(PrikazS3::Zanre);
                    }
                    _ => {}
                }
                k.zabudni_ziadosti();
                if let Some(f) = k.potrebna_strana() {
                    if let Some(z) = k.zoznam().map(str::to_string) {
                        // H99: tituly zoznamu z pamäte (kým platia) – bez príkazu vláknu
                        // H172: zoznamy servera S3 vždy čerstvé (Obľúbené po pridaní či odobratí, pozreté skryté)
                        let z_pamate = f.kurzor.is_none() && !z.starts_with(PREDPONA_ZOZNAMU_SERVERA);
                        match self.pamat_kniznic.tituly(&z).filter(|_| z_pamate) {
                            Some((vek, strana)) => {
                                v.zaznam.push(format!(
                                    "S3: Moje zoznamy – tituly z pamäte (vek {} s)",
                                    vek.as_secs()
                                ));
                                // H117: súhrny a poradie kariet (detail hneď, vopred)
                                crate::s3_detail::zamkni(&self.detail_hned.pamat)
                                    .suhrny
                                    .vloz_vsetky(&strana.polozky);
                                self.detail_hned.poradie.strana(true, &strana.polozky);
                                let _ = k.udalost(orchidea_tv::s3::UdalostKniznice::Strana(
                                    Box::new(f),
                                    Box::new(strana),
                                ));
                            }
                            None => {
                                v.prikazy.push(PrikazS3::PolozkyZoznamu { zoznam: z, filter: Box::new(f) })
                            }
                        }
                    } else if pauza {
                        // novšia nahradí staršiu
                        self.hladanie = Some((f, Instant::now() + PAUZA_HLADANIA));
                    } else {
                        self.hladanie = None;
                        // H99: ďalšia strana po overení s novým kurzorom servera (ten istý obsah prvej strany)
                        let poslat = match &self.nahrada_kurzora {
                            Some((stary, novy)) if f.kurzor.as_deref() == Some(stary.as_str()) => {
                                let f2 = lyra_s3::FilterPoloziek { kurzor: Some(novy.clone()), ..f.clone() };
                                self.cakajuca_nahrada = Some((f2.clone(), f.clone()));
                                f2
                            }
                            _ => f.clone(),
                        };
                        // H99: prvá strana Filmov či Seriálov z pamäte hneď (pred prvým kreslením); vlákno ju
                        // overí so serverom na pozadí (rovnaký príkaz ako bez pamäte)
                        let ulozena = crate::s3_pamat::kluc(&f)
                            .filter(|_| z_pamate)
                            .and_then(|kl| self.pamat_kniznic.najdi(&kl));
                        if let Some(u) = ulozena {
                            v.zaznam.push(format!(
                                "S3: knižnica {} z pamäte (vek {} s)",
                                crate::s3_pamat::zalozka(&f),
                                u.od.elapsed().as_secs()
                            ));
                            // H117: súhrny a poradie kariet (detail hneď, vopred)
                            crate::s3_detail::zamkni(&self.detail_hned.pamat)
                                .suhrny
                                .vloz_vsetky(&u.strana.polozky);
                            self.detail_hned.poradie.strana(true, &u.strana.polozky);
                            let _ = k.udalost(orchidea_tv::s3::UdalostKniznice::Strana(
                                Box::new(f.clone()),
                                Box::new(u.strana.clone()),
                            ));
                            self.overenie_kniznic.retain(|(x, _)| *x != f);
                            self.overenie_kniznic.push((f, u.strana));
                            self.nahrada_kurzora = None;
                            // plagáty predošlej knižnice z pamäte tejto nepatria
                            self.plagaty_overenia.clear();
                        }
                        v.prikazy.push(PrikazS3::Polozky(Box::new(poslat)));
                    }
                }
                k.potrebne_obrazky()
            }
            _ => Vec::new(),
        };
        // H58: predčítanie susedných kariet a radov (nižšia priorita, len do pamäte služby plagátov)
        let predcitanie = match &self.obrazovka {
            ObrazovkaS3::Domov(d) => d.predcitanie_obrazkov(),
            ObrazovkaS3::Kniznica(k) => k.predcitanie_obrazkov(),
            _ => Vec::new(),
        };
        if self.poslane_obrazky != obrazky || self.poslane_predcitanie != predcitanie {
            self.poslane_obrazky.clone_from(&obrazky);
            self.poslane_predcitanie.clone_from(&predcitanie);
            v.prikazy.push(PrikazS3::Obrazky { ziadosti: obrazky, mierka, predcitanie });
        }
    }

    /// Kláves ovládača.
    pub fn kluc(&mut self, k: orchidea_tv::Kluc) -> VysledokS3 {
        // H62: návrat platí len pre kreslenie hneď po ňom
        self.navrat = None;
        let pred = self.verzia_obrazovky();
        let druh = std::mem::discriminant(&self.obrazovka);
        let zasobnik = self.spat.len();
        let nastavenie = self.nastavenie_obrazovky();
        self.detail_hned.verzia_pred_klucom = pred;
        let mut v = self.kluc_obrazovky(k);
        self.detail_hned.verzia_pred_klucom = None;
        // H95: zoradenie a filtre knižnice na kartu (po zatvorení panela)
        self.sleduj_nastavenie_kniznice(nastavenie, &mut v);
        // H121: filtre náhodného výberu na kartu hneď po zmene
        self.sleduj_nahodny(&mut v);
        // H117: detail vopred po pokoji na zameranej karte (každý kláves termín posunie)
        self.naplanuj_vopred(true);
        self.riadok_detailu(&mut v);
        // H62: kláves bez kreslenia (napr. OK otvorí detail) obraz nezmenil, hoci obrazovka zmenila verziu –
        // obraz na televízore platí ďalej (inak by sa pri odchode do zásobníka neuložil)
        let teraz = self.verzia_obrazovky();
        if v.krok == KrokS3::Nic
            && druh == std::mem::discriminant(&self.obrazovka)
            && zasobnik == self.spat.len()
            && let (Some(meta), Some(pred), Some(teraz)) = (self.obraz_meta.as_mut(), pred, teraz)
            && meta.0 == pred
        {
            meta.0 = teraz;
        }
        self.oznam_detail();
        v
    }

    fn kluc_obrazovky(&mut self, k: orchidea_tv::Kluc) -> VysledokS3 {
        use orchidea_tv::Kluc;
        let mut v = VysledokS3::nic();
        // Domov na ovládači vždy späť na Domov TV
        if k == Kluc::Domov {
            self.zavri(&mut v);
            return v;
        }
        // ľavé menu zamerané: klávesy patria jemu
        if self.s_menu() && self.menu.v_menu() {
            use orchidea_tv::lave_menu::{PrikazMenu, UdalostMenu};
            // H96 (menu bez OK): ▶ pred uplynutím pokoja – najprv náhľad zameranej časti, potom do jej obsahu
            if k == Kluc::Vpravo && self.potrebny_pokoj().is_some() {
                v = self.pokoj();
                if self.s_menu() && self.menu.v_menu() {
                    v.pridaj(self.kluc_obrazovky(k));
                }
                return v;
            }
            let o = self.menu.udalost(UdalostMenu::Kluc(k));
            if o.prekresli.is_some() {
                // H57: pohyb v menu (bez príkazu) mení len menu – pás menu na uloženom obsahu; príkaz kreslí celé
                v.krok = if o.prikaz.is_none() { KrokS3::KresliMenu } else { KrokS3::Kresli };
            }
            match o.prikaz {
                // C 1235af3: zameranie späť do obsahu – obsah znova s rámikom (aj ten, ktorý pôjde do zásobníka)
                // H172 (bod 3b): OK na Náhodnom výbere – nové (iné) návrhy, zameranie ostáva v menu (ďalšie OK = ďalšie
                // tituly, do mriežky ▶); prvé otvorenie návrhy vypýta samo
                Some(PrikazMenu::Otvor(p @ orchidea_tv::s3::PolozkaNavigacie::NahodnyVyber)) => {
                    let uz_otvoreny = matches!(&self.obrazovka, ObrazovkaS3::Kniznica(k) if k.je_nahodny());
                    // obrazovka, ktorá ide do zásobníka, so zameraním (návrat Späť) – ako pri inej časti menu
                    if !uz_otvoreny {
                        self.obsah_aktivny(true);
                    }
                    self.otvor_z_panela(p, &mut v);
                    if uz_otvoreny {
                        self.dalsie_navrhy(&mut v);
                    }
                    self.obsah_aktivny(false);
                    self.menu.nastav_aktivnu(p);
                    v.krok = KrokS3::Kresli;
                }
                Some(PrikazMenu::Otvor(p)) => {
                    self.menu.zameraj(false);
                    self.obsah_aktivny(true);
                    self.otvor_z_panela(p, &mut v);
                }
                Some(PrikazMenu::DoObsahu) => {
                    self.obsah_aktivny(true);
                    v.krok = KrokS3::Kresli;
                }
                Some(PrikazMenu::Spat) => {
                    self.menu.zameraj(false);
                    self.obsah_aktivny(true);
                    v.krok = KrokS3::Kresli;
                }
                // ikony / názvy – obsah sa posunie (celé prekreslenie), voľba na kartu (spoločná)
                Some(PrikazMenu::Rozbalene(b)) => {
                    self.okraj_obrazovky();
                    v.prikazy.push(PrikazS3::LaveMenu(b));
                    v.krok = KrokS3::Kresli;
                }
                // menu bez OK: náhľad časti len po pokoji – `RelaciaS3::pokoj` (H96), kláves ho nedá
                Some(PrikazMenu::Nahlad(_)) => {}
                None => {}
            }
            return v;
        }
        // Ponuka na domove a v knižnici servera = ľavé menu (Domov, Filmy, Seriály, Moje zoznamy, Hľadať,
        // Nastavenia, Odhlásiť); predtým Ponuka na domove otvorila knižnicu (R440) a v knižnici nastavenia (R441)
        let s_panelom = self.s_menu() && !self.pise_text();
        // H172 (bod 4): Ponuka na karte (Filmy, Seriály, Náhodný výber, tituly zoznamu, Obľúbené) = pridať do
        // Obľúbených / odobrať bez otvorenia titulu; ľavé menu potom ◀ na ľavom okraji (alebo Ponuka mimo karty)
        // H190 D2 (bod 4): aj na Domove S3; titul mimo knižnice (zoznam služby sledovania) nie
        let titul = match &self.obrazovka {
            ObrazovkaS3::Kniznica(kn) if s_panelom && k == Kluc::Ponuka => kn.zamerany_titul(),
            ObrazovkaS3::Domov(d) if s_panelom && k == Kluc::Ponuka => d.zamerany_titul(),
            _ => None,
        }
        .filter(|t| !t.id.starts_with(PREDPONA_MIMO_KNIZNICE))
        .map(|t| (t.id.clone(), self.je_oblubene(t)));
        if let Some((id, oblubene)) = titul {
            let zapnut = !oblubene;
            v.zaznam.push(format!("S3: Ponuka na karte – Obľúbené = {zapnut}"));
            v.prikazy.push(PrikazS3::Oznac {
                polozka: id,
                co: orchidea_tv::s3::Oznacenie::Oblubene,
                zapnut,
                detail: false,
            });
            return v;
        }
        if s_panelom && k == Kluc::Ponuka {
            self.otvor_panel(&mut v);
            return v;
        }
        let pauza = matches!(k, Kluc::Znak(_) | Kluc::Zmaz) && self.pise_text();
        let a = match &mut self.obrazovka {
            // Späť bez obrazovky (čaká sa na server) zavrie
            ObrazovkaS3::Ziadna if k == Kluc::Spat => orchidea_tv::s3::AkciaS3::Zavriet,
            ObrazovkaS3::Ziadna => return v,
            ObrazovkaS3::Adresa(o) => o.udalost(orchidea_tv::s3::UdalostAdresy::Kluc(k)),
            ObrazovkaS3::NovyZoznam(z) => {
                use orchidea_tv::zadanie::{OdozvaZadania as O, UdalostZadania};
                match z.udalost(UdalostZadania::Kluc(k)) {
                    O::Nic => {}
                    O::Prekresli(_) => v.krok = KrokS3::Kresli,
                    O::Spat => self.akcia(orchidea_tv::s3::AkciaS3::Zavriet, &mut v),
                    O::Hotovo(meno) => {
                        // meno zoznamu do denníka nie (súkromné) – len dĺžka
                        v.zaznam.push(format!(
                            "S3: Moje zoznamy – nový zoznam (meno {} znakov)",
                            meno.chars().count()
                        ));
                        v.prikazy.push(PrikazS3::NovyZoznam(meno));
                        self.pamat_kniznic.zabudni_zoznamy();
                        // H190 D3: zadanie ostane do odpovede servera (chyba sa ukáže v poli mena)
                    }
                }
                return v;
            }
            ObrazovkaS3::Parovanie(o) => o.udalost(orchidea_tv::s3::UdalostParovania::Kluc(k)),
            ObrazovkaS3::Domov(d) => d.udalost(orchidea_tv::s3::UdalostDomovaS3::Kluc(k)),
            ObrazovkaS3::Kniznica(kn) => kn.udalost(orchidea_tv::s3::UdalostKniznice::Kluc(k)),
            ObrazovkaS3::Nastavenia(n) => {
                let o = n.udalost(orchidea_tv::s3::UdalostNastaveni::Kluc(k));
                if o.prekresli.is_some() {
                    v.krok = KrokS3::Kresli;
                }
                if let Some(p) = o.prikaz {
                    self.prikaz_nastaveni(p, &mut v);
                }
                return v;
            }
            ObrazovkaS3::Detail(detail) => detail.udalost(orchidea_tv::s3::UdalostDetailuS3::Kluc(k)),
            ObrazovkaS3::Prepojenie(o, _) => o.udalost(orchidea_tv::s3::UdalostPrepojenia::Kluc(k)),
            ObrazovkaS3::Zoznamy(z) => {
                let o = z.udalost(orchidea_tv::s3::UdalostZoznamov::Kluc(k));
                // ◀ na ľavom okraji (nič sa nepohlo) = ľavé menu
                if s_panelom && k == Kluc::Vlavo && o == orchidea_tv::s3::OdozvaZoznamov::default() {
                    self.otvor_panel(&mut v);
                } else if let (None, Some(p)) = (&o.prikaz, o.prekresli) {
                    // H57-3 (C e2b4f43): pohyb medzi kartami zoznamov – len časti
                    let c = z.casti_prekreslenia();
                    v.krok = KrokS3::KresliOblast { casti: if c.is_empty() { vec![p] } else { c.to_vec() } };
                } else {
                    self.odozva_zoznamov(o, &mut v);
                }
                return v;
            }
        };
        // ◀ na ľavom okraji domova alebo knižnice (obrazovka sa nepohla) = bočný panel; H70 (vlastník 7. 12. 21:01
        // na 02: „aby sa dalo šípkou doľava presunúť späť do ľavého menu“): aj v Hľadať – z prvého stĺpca klávesnice
        // alebo zo záložiek (pri písaní sa ◀ inak nikam nepohne)
        if self.s_menu() && k == Kluc::Vlavo && a == orchidea_tv::s3::AkciaS3::Nic {
            self.otvor_panel(&mut v);
            return v;
        }
        // H57-3 (C 424bb0f): pohyb na domove a v knižnici mení len oblasť – výrezy namiesto celého kreslenia
        if let orchidea_tv::s3::AkciaS3::Prekresli(oblast) = a {
            let casti = match &self.obrazovka {
                ObrazovkaS3::Domov(d) => Some(d.casti_prekreslenia()),
                ObrazovkaS3::Kniznica(k) => Some(k.casti_prekreslenia()),
                _ => None,
            };
            if let Some(c) = casti {
                // časti platia len do ďalšej udalosti – hneď do kroku; prázdne = celá oblasť
                let casti = if c.is_empty() { vec![oblast] } else { c.to_vec() };
                self.ziadosti(&mut v, pauza);
                // nová strana knižnice (iná záložka, hľadanie) mení mriežku mimo častí – celé kreslenie
                let strana = self.hladanie.is_some()
                    || v.prikazy
                        .iter()
                        .any(|p| matches!(p, PrikazS3::Polozky(_) | PrikazS3::PolozkyZoznamu { .. }));
                // H71: posun radov (oblasť cez celú obrazovku) – rovno celé kreslenie: výrez celej obrazovky by sa
                // nakreslil a pri inom obsahu pod pásom menu zahodil (na 02 tak dvakrát celé kreslenie)
                let cela = casti.iter().any(|c| c.x <= 0.0 && c.y <= 0.0 && c.w >= 1920.0 && c.h >= 1080.0);
                self.dovod_celeho.set(if strana {
                    Some("S3, celé – nová strana")
                } else if cela {
                    Some("S3, celé – posun radov")
                } else {
                    None
                });
                v.krok = if strana || cela { KrokS3::Kresli } else { KrokS3::KresliOblast { casti } };
                return v;
            }
        }
        self.akcia(a, &mut v);
        self.ziadosti(&mut v, pauza);
        v
    }

    /// Odozva obrazovky Moje zoznamy → krok a príkazy. Nový zoznam sa nevytvára – služba sledovania je len na
    /// čítanie (rozhodnutie vlastníka 28. 10.).
    fn odozva_zoznamov(&mut self, o: orchidea_tv::s3::OdozvaZoznamov, v: &mut VysledokS3) {
        use orchidea_tv::s3::PrikazZoznamov as P;
        if o.prekresli.is_some() {
            v.krok = KrokS3::Kresli;
        }
        match o.prikaz {
            Some(P::Otvor(id)) if !id.is_empty() => {
                let karta = match &self.obrazovka {
                    ObrazovkaS3::Zoznamy(z) => z
                        .zoznamy()
                        .and_then(|x| x.iter().find(|x| x.id == id))
                        .map(|x| (x.meno.clone(), x.druh)),
                    _ => None,
                };
                v.zaznam.push("S3: Moje zoznamy – otvoriť zoznam".into());
                self.hladanie = None;
                let (meno, druh) = karta.unzip();
                let mut k =
                    orchidea_tv::s3::KniznicaS3::zoznamu(self.stupnica, &id, &meno.unwrap_or_default());
                // H190 D1: Obľúbené servera aj cez Moje zoznamy – odobratý titul zmizne
                if id.starts_with(PREDPONA_ZOZNAMU_SERVERA)
                    && druh == Some(orchidea_tv::s3::DruhZoznamu::Oblubene)
                {
                    k.nastav_zoznam_oblubenych();
                }
                self.otvor(ObrazovkaS3::Kniznica(Box::new(k)), v);
                self.ziadosti(v, false);
            }
            // H172 (bod 7): zoznamy zo servera S3 – meno nového zoznamu; služba sledovania je len na čítanie
            Some(P::Novy) if self.zoznamy_servera() => {
                let z = orchidea_tv::zadanie::ZadanieTextu::nove(
                    self.stupnica,
                    orchidea_tv::s3::POLE_NOVEHO_ZOZNAMU,
                    None,
                )
                .s_najdlhsou(NAJDLHSIE_MENO_ZOZNAMU);
                v.zaznam.push("S3: Moje zoznamy – nový zoznam: meno".into());
                self.otvor(ObrazovkaS3::NovyZoznam(Box::new(z)), v);
            }
            Some(P::Novy) => v.zaznam.push(
                "S3: Moje zoznamy – nový zoznam sa nevytvára (služba sledovania len na čítanie)".into(),
            ),
            Some(P::Znova) => v.prikazy.push(PrikazS3::Zoznamy),
            Some(P::Zavriet) => self.akcia(orchidea_tv::s3::AkciaS3::Zavriet, v),
            Some(P::Otvor(_)) | None => {}
        }
    }

    /// **H190 D1:** je titul v Obľúbených – zmena potvrdená v relácii má prednosť pred údajmi karty.
    fn je_oblubene(&self, t: &lyra_s3::SuhrnPolozky) -> bool {
        self.oblubene.get(&t.id).copied().unwrap_or(t.pouzivatel.oblubene)
    }

    /// **H190 D1:** server potvrdil zmenu Obľúbených titulu `id` – zapamätať a uplatniť všade: obrazovka (knižnicu na
    /// obrazovke rieši jej hlásenie `Oznacene`), obrazovky v zásobníku Späť, posledné návrhy, pamäť detailov
    /// a súhrnov (H117 – detail z pamäte ukáže nový stav) a strany knižníc a titulov zoznamov (H99).
    fn zmen_oblubene(&mut self, id: &str, z: bool, v: &mut VysledokS3) {
        self.oblubene.insert(id.to_string(), z);
        for (i, o) in std::iter::once(&mut self.obrazovka).chain(self.spat.iter_mut()).enumerate() {
            let na_obrazovke = i == 0;
            match o {
                ObrazovkaS3::Kniznica(kn) if !na_obrazovke => {
                    let _ = kn.nastav_oblubene(id, z);
                }
                ObrazovkaS3::Detail(d) => {
                    if d.nastav_oblubene(id, z) && na_obrazovke {
                        v.krok = KrokS3::Kresli;
                    }
                }
                ObrazovkaS3::Domov(d) => {
                    let a = d.nastav_oblubene(id, z);
                    if na_obrazovke && a != orchidea_tv::s3::AkciaS3::Nic && v.krok == KrokS3::Nic {
                        v.krok = KrokS3::Kresli;
                    }
                }
                _ => {}
            }
        }
        if let Some((_, tituly, ..)) = self.posledne_navrhy.as_mut() {
            for t in tituly.iter_mut().filter(|t| t.id == id) {
                t.pouzivatel.oblubene = z;
            }
        }
        {
            let mut p = crate::s3_detail::zamkni(&self.detail_hned.pamat);
            p.suhrny.nastav_oblubene(id, z);
            p.detaily.nastav_oblubene(id, z);
        }
        self.pamat_kniznic.nastav_oblubene(id, z);
    }

    /// **H190 D1:** údaje, ktoré prídu po zmene Obľúbených (strana, tituly zoznamu, detail, domov, návrhy – aj
    /// z pamäte alebo odpoveď na staršiu žiadosť), dostanú stav potvrdený v relácii.
    fn uplatni_oblubene(&self, s: &mut SpravaS3) {
        use orchidea_tv::s3::{UdalostDetailuS3 as UD, UdalostDomovaS3 as UDo, UdalostKniznice as UK};
        if self.oblubene.is_empty() {
            return;
        }
        let prepis = |p: &mut lyra_s3::SuhrnPolozky| {
            if let Some(&z) = self.oblubene.get(&p.id) {
                p.pouzivatel.oblubene = z;
            }
        };
        match s {
            SpravaS3::Kniznica(UK::Strana(_, st))
            | SpravaS3::TitulyZoznamu { udalost: UK::Strana(_, st), .. } => {
                st.polozky.iter_mut().for_each(prepis)
            }
            SpravaS3::Detail(UD::Udaje(d)) => prepis(&mut d.suhrn),
            SpravaS3::DetailVopred(d) => prepis(&mut d.suhrn),
            SpravaS3::Domov(UDo::Udaje(d)) => d.polozky.values_mut().for_each(prepis),
            SpravaS3::NahodneNavrhy { tituly, .. } => tituly.iter_mut().for_each(prepis),
            _ => {}
        }
    }

    /// **H172 (bod 7):** Moje zoznamy na obrazovke sú zo servera S3 (nie zo služby sledovania)?
    fn zoznamy_servera(&self) -> bool {
        match &self.obrazovka {
            ObrazovkaS3::Zoznamy(z) => {
                z.zoznamy().is_some_and(|x| x.iter().any(|x| x.id.starts_with(PREDPONA_ZOZNAMU_SERVERA)))
            }
            _ => false,
        }
    }

    /// Položka panela pre otvorenú obrazovku.
    fn aktivna_polozka(&self) -> orchidea_tv::s3::PolozkaNavigacie {
        use orchidea_tv::s3::{PolozkaNavigacie as P, Zalozka};
        match &self.obrazovka {
            ObrazovkaS3::Kniznica(k) if k.je_nahodny() => P::NahodnyVyber,
            ObrazovkaS3::Kniznica(k) if k.zoznam() == Some(ID_OBLUBENE_SERVERA) => P::Oblubene,
            ObrazovkaS3::Kniznica(k) if k.zoznam().is_some() => P::MojeZoznamy,
            ObrazovkaS3::Kniznica(k) => match k.zalozka() {
                Zalozka::Filmy => P::Filmy,
                Zalozka::Serialy => P::Serialy,
                Zalozka::Hladat => P::Hladat,
            },
            ObrazovkaS3::Nastavenia(_) | ObrazovkaS3::Prepojenie(..) => P::Nastavenia,
            ObrazovkaS3::Zoznamy(_) => P::MojeZoznamy,
            _ => P::Domov,
        }
    }

    /// Obrazovka s ľavým menu (domov a knižnica; detail, nastavenia, zadanie adresy a párovanie bez neho).
    fn s_menu(&self) -> bool {
        matches!(self.obrazovka, ObrazovkaS3::Domov(_) | ObrazovkaS3::Kniznica(_) | ObrazovkaS3::Zoznamy(_))
    }

    /// Ľavý okraj obsahu za menu a aktívna položka menu – po každej zmene obrazovky alebo šírky menu.
    fn okraj_obrazovky(&mut self) {
        // H62: návrat na obrazovku, ktorej obraz je v zásobníku s tou istou verziou (a šírkou menu) – pred
        // zmenou okraja (aj rovnaký okraj mení verziu)
        if let Some(ver) = self.verzia_obrazovky()
            && let Some(i) =
                self.obrazy.iter().position(|u| u.verzia == ver && u.menu_sirka == self.menu.sirka())
        {
            self.navrat = Some(self.obrazy.remove(i));
        }
        let x = self.menu.sirka();
        match &mut self.obrazovka {
            ObrazovkaS3::Domov(d) => d.nastav_lavy_okraj(x),
            ObrazovkaS3::Kniznica(k) => k.nastav_lavy_okraj(x),
            ObrazovkaS3::Zoznamy(z) => z.nastav_lavy_okraj(x),
            _ => return,
        }
        let a = self.aktivna_polozka();
        self.menu.nastav_aktivnu(a);
    }

    fn otvor_panel(&mut self, v: &mut VysledokS3) {
        v.zaznam.push("S3: ľavé menu".into());
        let a = self.aktivna_polozka();
        self.menu.nastav_aktivnu(a);
        self.menu.zameraj(true);
        // C 1235af3 (H53): na obrazovke jedno zameranie – obsah bez rámika, kým je zamerané menu
        self.obsah_aktivny(false);
        v.krok = KrokS3::Kresli;
    }

    /// C 1235af3 (H53): obsah so zameraním (`true`) alebo bez neho (zamerané ľavé menu). Vracia, či sa stav
    /// zmenil – relácia potom kreslí celú obrazovku (krok `Kresli`).
    fn obsah_aktivny(&mut self, aktivny: bool) -> bool {
        match &mut self.obrazovka {
            ObrazovkaS3::Domov(d) => d.nastav_aktivny(aktivny),
            ObrazovkaS3::Kniznica(k) => k.nastav_aktivny(aktivny),
            ObrazovkaS3::Zoznamy(z) => z.nastav_aktivny(aktivny),
            _ => false,
        }
    }

    /// Položka bočného panela → obrazovka. Domov: späť na domov servera v zásobníku (inak nový); Filmy, Seriály,
    /// Hľadať: knižnica; Nastavenia a Odhlásiť: nastavenia S3 (odhlásenie sa potvrdí tam).
    fn otvor_z_panela(&mut self, p: orchidea_tv::s3::PolozkaNavigacie, v: &mut VysledokS3) {
        use orchidea_tv::s3::{PolozkaNavigacie as P, Zalozka};
        v.krok = KrokS3::Kresli;
        if p == self.aktivna_polozka() && p != P::MojeZoznamy {
            return;
        }
        v.zaznam.push(format!("S3: panel – {p:?}"));
        match p {
            P::Domov => match self.spat.iter().position(|o| matches!(o, ObrazovkaS3::Domov(_))) {
                Some(i) => {
                    self.obrazovka = self.spat.remove(i);
                    self.spat.truncate(i);
                    self.hladanie = None;
                    self.okraj_obrazovky();
                    if std::mem::take(&mut self.domov_zastaraly) {
                        v.prikazy.push(PrikazS3::Domov);
                    }
                }
                None => v.prikazy.push(PrikazS3::Domov),
            },
            P::Filmy | P::Serialy | P::Hladat => {
                let z = match p {
                    P::Filmy => Zalozka::Filmy,
                    P::Serialy => Zalozka::Serialy,
                    _ => Zalozka::Hladat,
                };
                self.hladanie = None;
                // H95: Filmy a Seriály s uloženým zoradením a filtrami
                let kn = self.nova_kniznica(z);
                self.otvor(ObrazovkaS3::Kniznica(Box::new(kn)), v);
                // H99: prvá strana z pamäte (ak je), overenie so serverom na pozadí
                self.kniznica_z_pamate = true;
                self.ziadosti(v, false);
            }
            P::Nastavenia | P::Odhlasit => {
                self.cakaju_nastavenia = true;
                v.prikazy.push(PrikazS3::Nastavenia);
            }
            // H172 (vlastník 9. 12., body 3a–c): Náhodný výber je obrazovka (nie akcia ani panel nad Filmami) –
            // posledné návrhy tých istých filtrov, inak nové; druh je filter (Všetko / Film / Seriál), nie obrazovka
            P::NahodnyVyber => self.otvor_nahodny(v),
            // H172 (bod 4): Obľúbené – zoznam obľúbených servera S3 (pozreté skryté), vždy čerstvý
            P::Oblubene => {
                self.hladanie = None;
                let meno = orchidea_tv::texty::text(crate::tv_obrazovka::jazyk_karty(), "menu.oblubene");
                let mut k = orchidea_tv::s3::KniznicaS3::zoznamu(self.stupnica, ID_OBLUBENE_SERVERA, meno);
                k.nastav_zoznam_oblubenych();
                self.otvor(ObrazovkaS3::Kniznica(Box::new(k)), v);
                self.ziadosti(v, false);
            }
            // H172: podpoložka Filtre – panel filtrov na obrazovke Náhodný výber (pozadie: návrhy, nie Filmy)
            P::FiltreNahodneho => {
                let nahodny = matches!(&self.obrazovka, ObrazovkaS3::Kniznica(k) if k.je_nahodny());
                if !nahodny {
                    self.otvor_nahodny(v);
                }
                if let ObrazovkaS3::Kniznica(kn) = &mut self.obrazovka {
                    let _ = kn.otvor_filtre_nahodneho();
                }
            }
            // vlastník 7. 12.: zoznamy zo služby sledovania (S3 ich len zobrazuje)
            // (z titulov zoznamu späť na zoznamy v zásobníku; vždy načítať znova – obnova pri otvorení)
            P::MojeZoznamy => {
                self.hladanie = None;
                if let Some(i) = self.spat.iter().position(|o| matches!(o, ObrazovkaS3::Zoznamy(_))) {
                    self.obrazovka = self.spat.remove(i);
                    self.spat.truncate(i);
                    self.okraj_obrazovky();
                } else if !matches!(self.obrazovka, ObrazovkaS3::Zoznamy(_)) {
                    let z = orchidea_tv::s3::ZoznamyS3::nova(self.stupnica);
                    self.otvor(ObrazovkaS3::Zoznamy(Box::new(z)), v);
                }
                // H99: zoznamy z pamäte (aj z minulého otvorenia S3), kým platia – náhľad ani OK nesťahujú znova
                let ulozene = self.pamat_kniznic.zoznamy();
                match (ulozene, &mut self.obrazovka) {
                    (Some((vek, z)), ObrazovkaS3::Zoznamy(o)) => {
                        v.zaznam.push(format!("S3: Moje zoznamy z pamäte (vek {} s)", vek.as_secs()));
                        if o.zoznamy() != Some(z.as_slice()) {
                            let _ = o.udalost(orchidea_tv::s3::UdalostZoznamov::Zoznamy(z));
                        }
                    }
                    _ => v.prikazy.push(PrikazS3::Zoznamy),
                }
            }
        }
    }

    /// R437: po filme – nakresliť detail znova a obnoviť jeho údaje (nová pozícia „pokračovať“).
    pub fn po_filme(&mut self) -> VysledokS3 {
        let mut v = VysledokS3::nic();
        if let Some(id) = self.film.take()
            && matches!(self.obrazovka, ObrazovkaS3::Detail(_))
        {
            self.novy_detail = false;
            v.prikazy.push(PrikazS3::Polozka(id));
        }
        self.domov_zastaraly = true;
        v.krok = KrokS3::Kresli;
        v
    }

    /// Minúta (odpočet platnosti kódu párovania).
    pub fn minuta(&mut self, teraz_ms: u64) -> VysledokS3 {
        let mut v = VysledokS3::nic();
        let a = match &mut self.obrazovka {
            ObrazovkaS3::Parovanie(o) => o.udalost(orchidea_tv::s3::UdalostParovania::Cas(teraz_ms)),
            // R444: odpočet platnosti kódu prepojenia
            ObrazovkaS3::Prepojenie(o, _) => o.udalost(orchidea_tv::s3::UdalostPrepojenia::Cas(teraz_ms)),
            _ => return v,
        };
        self.akcia(a, &mut v);
        v
    }

    /// Správa z vlákna S3.
    /// **H190 D6:** vláknu S3 (zber Náhodného výberu na pozadí), či je na obrazovke detail – vtedy sa nezbiera
    /// (Prehrať nikdy nečaká na stranu zberu).
    fn oznam_detail(&self) {
        DETAIL_NA_OBRAZOVKE
            .store(matches!(self.obrazovka, ObrazovkaS3::Detail(_)), std::sync::atomic::Ordering::Relaxed);
    }

    pub fn sprava(&mut self, s: SpravaS3) -> VysledokS3 {
        // H71: správa bez kreslenia (obnova domova bez zmeny, stav, obrázok mimo obrazovky) obraz na TV nezmenila,
        // hoci obrazovka zmenila verziu (žiadosti o obrázky) – obraz platí ďalej (ako pri klávese – H62); inak by
        // sa pri zatvorení neodložil a ďalšie otvorenie S3 by kreslilo celú obrazovku
        let pred = self.verzia_obrazovky();
        let druh = std::mem::discriminant(&self.obrazovka);
        let zasobnik = self.spat.len();
        let mut s = s;
        self.uplatni_oblubene(&mut s);
        let mut v = self.sprava_obrazovky(s);
        let teraz = self.verzia_obrazovky();
        if v.krok == KrokS3::Nic
            && druh == std::mem::discriminant(&self.obrazovka)
            && zasobnik == self.spat.len()
            && let (Some(meta), Some(pred), Some(teraz)) = (self.obraz_meta.as_mut(), pred, teraz)
            && meta.0 == pred
        {
            meta.0 = teraz;
        }
        // H117: detail vopred zameranej karty (údaje mohli zameranie zmeniť – termín pri tej istej karte ostáva)
        self.naplanuj_vopred(false);
        self.riadok_detailu(&mut v);
        self.oznam_detail();
        v
    }

    fn sprava_obrazovky(&mut self, s: SpravaS3) -> VysledokS3 {
        self.navrat = None;
        let mut v = VysledokS3::nic();
        // H57: obsah sa mohol zmeniť (plagát, údaje) – aj keď hostiteľ kreslenie odloží (plagáty), pás menu z pamäte
        // by mal starý obsah; ďalší pohyb v menu nakreslí celú obrazovku
        self.pas_menu = None;
        match s {
            SpravaS3::Stav { server: false, .. } => {
                self.obnova_domova = false;
                // R436: bez adresy → zadanie adresy (server vlastníka používa HTTPS – predvyplnené)
                if !matches!(self.obrazovka, ObrazovkaS3::Adresa(_)) {
                    v.zaznam.push("S3: server nie je zadaný – zadanie adresy".into());
                    self.spat.clear();
                    self.obrazovka = ObrazovkaS3::Adresa(orchidea_tv::s3::ObrazovkaAdresy::nova(
                        self.stupnica,
                        Some("https://"),
                    ));
                    v.krok = KrokS3::Kresli;
                }
            }
            SpravaS3::AdresaNeplatna => {
                if let ObrazovkaS3::Adresa(o) = &mut self.obrazovka {
                    let a = o.udalost(orchidea_tv::s3::UdalostAdresy::Neplatna);
                    self.akcia(a, &mut v);
                    v.krok = KrokS3::Kresli;
                }
            }
            SpravaS3::Stav { server: true, sparovane: false } => {
                self.obnova_domova = false;
                if !matches!(self.obrazovka, ObrazovkaS3::Parovanie(_)) {
                    let (o, a) = orchidea_tv::s3::ObrazovkaParovania::nova(self.stupnica);
                    self.spat.clear();
                    self.obrazovka = ObrazovkaS3::Parovanie(o);
                    v.krok = KrokS3::Kresli;
                    self.akcia(a, &mut v);
                }
            }
            // H163 (nález H159 D2): tokeny na karte nejdú prečítať – hláška na obrazovke párovania, bez nového kódu
            SpravaS3::KartaNedostupna => {
                self.obnova_domova = false;
                let uz = matches!(&self.obrazovka, ObrazovkaS3::Parovanie(o)
                    if *o.stav() == orchidea_tv::s3::StavObrazovkyParovania::Karta);
                if !uz {
                    v.zaznam
                        .push("S3: karta s tokenmi nedostupná – hláška na obrazovke, párovanie nie".into());
                    self.spat.clear();
                    self.obrazovka =
                        ObrazovkaS3::Parovanie(orchidea_tv::s3::ObrazovkaParovania::karta(self.stupnica));
                    v.krok = KrokS3::Kresli;
                }
            }
            SpravaS3::Stav { server: true, sparovane: true } => {
                if matches!(
                    self.obrazovka,
                    ObrazovkaS3::Ziadna | ObrazovkaS3::Adresa(_) | ObrazovkaS3::Parovanie(_)
                ) {
                    let ciel = if self.na_nastavenia { PrikazS3::Nastavenia } else { PrikazS3::Domov };
                    v.prikazy.extend([PrikazS3::Profil, ciel]);
                } else if std::mem::take(&mut self.obnova_domova) {
                    // H71: domov z pamäte je na TV – obnova zo servera na pozadí
                    v.prikazy.extend([PrikazS3::Profil, PrikazS3::Domov]);
                }
            }
            SpravaS3::Parovanie(u) => {
                if let ObrazovkaS3::Parovanie(o) = &mut self.obrazovka {
                    let a = o.udalost(u);
                    self.akcia(a, &mut v);
                }
            }
            SpravaS3::Profil(odoslany) => {
                v.zaznam.push(format!(
                    "S3: profil schopností {}",
                    if odoslany { "odoslaný" } else { "nezmenený" }
                ));
            }
            SpravaS3::Domov(orchidea_tv::s3::UdalostDomovaS3::Udaje(d)) => {
                // H117: súhrny kariet domova (detail hneď po OK)
                crate::s3_detail::zamkni(&self.detail_hned.pamat).suhrny.vloz_vsetky(d.polozky.values());
                match &mut self.obrazovka {
                    // H71: obnova (domov z pamäte, po filme) – nič, len zmenené karty, alebo celá obrazovka
                    ObrazovkaS3::Domov(dm) => {
                        let a = dm.obnov_udaje(*d);
                        let zmien = dm.zmien_pri_obnove();
                        match a {
                            orchidea_tv::s3::AkciaS3::Prekresli(oblast) => {
                                let c = dm.casti_prekreslenia();
                                let casti = if c.is_empty() { vec![oblast] } else { c.to_vec() };
                                v.krok = if casti.iter().any(|c| c.w >= 1920.0 && c.h >= 1080.0) {
                                    KrokS3::Kresli
                                } else {
                                    KrokS3::KresliOblast { casti }
                                };
                            }
                            a => self.akcia(a, &mut v),
                        }
                        self.riadok_obnovy(Ok(zmien), &mut v);
                    }
                    // domov je dole v zásobníku (knižnica, detail) – nevytvárať nový; H71: údaje doň (obraz pri
                    // návrate podľa verzie – zmena = nové kreslenie)
                    _ if self.spat.iter().any(|o| matches!(o, ObrazovkaS3::Domov(_))) => {
                        if let Some(ObrazovkaS3::Domov(dm)) =
                            self.spat.iter_mut().find(|o| matches!(o, ObrazovkaS3::Domov(_)))
                        {
                            let _ = dm.obnov_udaje(*d);
                            let zmien = dm.zmien_pri_obnove();
                            self.riadok_obnovy(Ok(zmien), &mut v);
                        }
                    }
                    _ => {
                        v.zaznam.push(format!("S3: domov servera – položiek {}", d.polozky.len()));
                        self.spat.clear();
                        self.obrazovka =
                            ObrazovkaS3::Domov(Box::new(orchidea_tv::s3::DomovS3::novy(*d, self.stupnica)));
                        self.okraj_obrazovky();
                        // H96: náhľad Domova z menu (domov nebol v zásobníku) – zameranie ostáva v menu
                        if self.menu.v_menu() {
                            self.obsah_aktivny(false);
                        }
                        v.krok = KrokS3::Kresli;
                    }
                }
                self.ziadosti(&mut v, false);
            }
            SpravaS3::Domov(u) => {
                if let ObrazovkaS3::Domov(dm) = &mut self.obrazovka {
                    let a = dm.udalost(u);
                    self.akcia(a, &mut v);
                }
            }
            SpravaS3::Detail(u) => {
                // H117: údaje do pamäte; detail otvorený z pamäte ich dostane ako doplnenie (nový sa neotvára)
                let u = match u {
                    orchidea_tv::s3::UdalostDetailuS3::Udaje(d) => match self.doplnenie_detailu(d, &mut v) {
                        Some(d) => orchidea_tv::s3::UdalostDetailuS3::Udaje(d),
                        None => {
                            self.ziadosti(&mut v, false);
                            return v;
                        }
                    },
                    orchidea_tv::s3::UdalostDetailuS3::Deti(rodic, deti) => {
                        crate::s3_detail::zamkni(&self.detail_hned.pamat).suhrny.vloz_vsetky(&deti);
                        orchidea_tv::s3::UdalostDetailuS3::Deti(rodic, deti)
                    }
                    u => u,
                };
                let na_detaile = matches!(self.obrazovka, ObrazovkaS3::Detail(_));
                let nad_obrazovkou = matches!(
                    self.obrazovka,
                    ObrazovkaS3::Domov(_) | ObrazovkaS3::Kniznica(_) | ObrazovkaS3::Detail(_)
                );
                match u {
                    // R440: nový detail (Otvor z detailu, knižnice alebo domova) nad aktuálnou obrazovkou
                    orchidea_tv::s3::UdalostDetailuS3::Udaje(d)
                        if nad_obrazovkou && (self.novy_detail || !na_detaile) =>
                    {
                        self.novy_detail = false;
                        let detail = Box::new(orchidea_tv::s3::DetailS3::novy(*d, self.stupnica));
                        self.otvor(ObrazovkaS3::Detail(detail), &mut v);
                    }
                    u => {
                        if let ObrazovkaS3::Detail(detail) = &mut self.obrazovka {
                            let a = detail.udalost(u);
                            self.akcia(a, &mut v);
                        }
                    }
                }
                self.ziadosti(&mut v, false);
            }
            // H117: detail vopred – do pamäte (a ako doplnenie, ak je ten detail už otvorený z pamäte)
            SpravaS3::DetailVopred(d) => {
                if self.doplnenie_detailu(d, &mut v).is_none() {
                    self.ziadosti(&mut v, false);
                }
            }
            SpravaS3::Kniznica(u) => {
                // H117: súhrny a poradie kariet (detail hneď, detail vopred zameranej karty)
                if let orchidea_tv::s3::UdalostKniznice::Strana(f, s) = &u {
                    self.zapamataj_stranu(f, s);
                }
                // H99: overenie strany z pamäte, nový kurzor
                if let Some(u) = self.kniznica_z_vlakna(u, &mut v)
                    && let ObrazovkaS3::Kniznica(kn) = &mut self.obrazovka
                {
                    let a = kn.udalost(u);
                    self.akcia(a, &mut v);
                    self.ziadosti(&mut v, false);
                }
            }
            SpravaS3::TitulyZoznamu { zoznam, udalost } => {
                if let orchidea_tv::s3::UdalostKniznice::Strana(f, s) = &udalost {
                    self.zapamataj_stranu(f, s);
                }
                // H99: prvá strana titulov do pamäte; knižnici len toho istého zoznamu
                if let orchidea_tv::s3::UdalostKniznice::Strana(f, s) = &udalost
                    && f.kurzor.is_none()
                {
                    self.pamat_kniznic.uloz_tituly(&zoznam, (**s).clone());
                }
                if let ObrazovkaS3::Kniznica(kn) = &mut self.obrazovka
                    && kn.zoznam() == Some(zoznam.as_str())
                {
                    let a = kn.udalost(udalost);
                    self.akcia(a, &mut v);
                    self.ziadosti(&mut v, false);
                }
            }
            SpravaS3::Zoznamy(u) => {
                // H99: zoznamy do pamäte (chyba – ďalšie otvorenie sa pýta znova)
                match &u {
                    // vlákno ich mohlo dať zo svojej pamäte – rovnaké platné sa neukladajú znova (vek by sa
                    // vynuloval a pamäť by platila dlhšie ako 15 min)
                    orchidea_tv::s3::UdalostZoznamov::Zoznamy(z)
                        if self.pamat_kniznic.zoznamy().is_none_or(|(_, x)| x != *z) =>
                    {
                        self.pamat_kniznic.uloz_zoznamy(z.clone())
                    }
                    orchidea_tv::s3::UdalostZoznamov::Chyba => self.pamat_kniznic.zabudni_zoznamy(),
                    _ => {}
                }
                if let ObrazovkaS3::Zoznamy(z) = &mut self.obrazovka {
                    let o = z.udalost(u);
                    self.odozva_zoznamov(o, &mut v);
                }
            }
            // Filmy (dohoda C/F): žánre pre panel filtrov – H95: knižnici na obrazovke aj v zásobníku (vypýtala ich
            // ktorákoľvek; ďalšie ich dostanú z pamäte relácie)
            SpravaS3::Zanre(z) => {
                for o in &mut self.spat {
                    if let ObrazovkaS3::Kniznica(kn) = o {
                        let _ = kn.udalost(orchidea_tv::s3::UdalostKniznice::Zanre(z.clone()));
                    }
                }
                if let ObrazovkaS3::Kniznica(kn) = &mut self.obrazovka {
                    let a = kn.udalost(orchidea_tv::s3::UdalostKniznice::Zanre(z.clone()));
                    self.akcia(a, &mut v);
                }
                self.zanre = Some(z);
                self.zanre_chyba = None;
            }
            // H101 (nález 8): žánre sa nepodarilo vypýtať – knižnice dostanú prázdne (panel nečaká), relácia si ich
            // nezapamätá (predtým prázdne do konca relácie) a vypýta znova s odstupom
            SpravaS3::ZanreChyba => {
                for o in &mut self.spat {
                    if let ObrazovkaS3::Kniznica(kn) = o {
                        let _ = kn.udalost(orchidea_tv::s3::UdalostKniznice::Zanre(Vec::new()));
                    }
                }
                if let ObrazovkaS3::Kniznica(kn) = &mut self.obrazovka {
                    let a = kn.udalost(orchidea_tv::s3::UdalostKniznice::Zanre(Vec::new()));
                    self.akcia(a, &mut v);
                }
                self.zanre_vyziadane = false;
                self.zanre_chyba = Some(Instant::now());
            }
            // Filmy: náhodný titul → detail ako OK na karte (H95: len keď je knižnica ešte na obrazovke); nič →
            // hlásenie v knižnici (C `UdalostKniznice::NahodnyNic`) – len pás hlavičky
            // H172: návrhy náhodného výberu – relácia ich drží (návrat na obrazovku); na obrazovke len pre tie isté
            // filtre (staršia odpoveď po zmene filtra sa zahodí)
            SpravaS3::NahodneNavrhy { kluc, tituly, z_kolkych, opakuju_sa } => {
                // H181 d14 (H117): OK na návrhu otvorí detail hneď zo súhrnu ako vo Filmoch
                crate::s3_detail::zamkni(&self.detail_hned.pamat).suhrny.vloz_vsetky(&tituly);
                self.posledne_navrhy = Some((kluc.clone(), tituly.clone(), z_kolkych, opakuju_sa));
                if let ObrazovkaS3::Kniznica(kn) = &mut self.obrazovka
                    && kn.je_nahodny()
                    && kn.filtre_nahodneho_vyberu().map(|f| f.kluc_zasobnika()).as_deref()
                        == Some(kluc.as_str())
                {
                    let a = kn.udalost(orchidea_tv::s3::UdalostKniznice::Navrhy {
                        tituly,
                        z_kolkych,
                        opakuju_sa,
                    });
                    self.akcia(a, &mut v);
                    self.ziadosti(&mut v, false);
                }
            }
            // H172 (bod 4), H190 D1: stav Obľúbených všade (obrazovka, zásobník Späť, pamäte) a hlásenie na obrazovke
            SpravaS3::Oznacene { polozka, co, zapnute, ok } => {
                if co == orchidea_tv::s3::Oznacenie::Oblubene {
                    if ok {
                        self.zmen_oblubene(&polozka, zapnute, &mut v);
                    }
                    let hlasenie = match (ok, zapnute) {
                        (false, _) => "s3.kniznica.chyba",
                        (true, true) => "s3.oblubene.pridane",
                        (true, false) => "s3.oblubene.odobrate",
                    };
                    let a = match &mut self.obrazovka {
                        ObrazovkaS3::Kniznica(kn) => kn.udalost(orchidea_tv::s3::UdalostKniznice::Oznacene {
                            id: polozka.clone(),
                            oblubene: zapnute,
                            ok,
                        }),
                        ObrazovkaS3::Domov(d) => d.ukaz_hlasenie(hlasenie),
                        _ => orchidea_tv::s3::AkciaS3::Nic,
                    };
                    self.akcia(a, &mut v);
                }
                // Moje zoznamy (počty) – pri ďalšom otvorení znova
                if ok {
                    self.pamat_kniznic.zabudni_zoznamy();
                }
            }
            // H190 D3: nový zoznam – vytvorený = späť na Moje zoznamy (prídu znova zo servera); chyba v poli mena
            SpravaS3::NovyZoznam(chyba) => {
                if let ObrazovkaS3::NovyZoznam(z) = &mut self.obrazovka {
                    match chyba {
                        None => self.akcia(orchidea_tv::s3::AkciaS3::Zavriet, &mut v),
                        Some(kl) => {
                            let _ = z.udalost(orchidea_tv::zadanie::UdalostZadania::Chyba(kl));
                            v.krok = KrokS3::Kresli;
                        }
                    }
                }
            }
            SpravaS3::NahodneStav { kluc, stav } => {
                if self.posledne_navrhy.as_ref().is_some_and(|n| n.0 == kluc) {
                    self.posledne_navrhy = None;
                }
                if let ObrazovkaS3::Kniznica(kn) = &mut self.obrazovka
                    && kn.je_nahodny()
                    && kn.filtre_nahodneho_vyberu().map(|f| f.kluc_zasobnika()).as_deref()
                        == Some(kluc.as_str())
                {
                    let a = kn.udalost(orchidea_tv::s3::UdalostKniznice::StavNahodneho(stav));
                    self.akcia(a, &mut v);
                }
            }
            SpravaS3::Nahodny(Some(id)) => {
                // H121: náhodný výber je v ľavom menu – detail z každej obrazovky s menu (domov, knižnica, zoznamy)
                if self.s_menu() {
                    // H117: ako OK na karte – z pamäte, ak súhrn titulu prešiel knižnicou
                    self.otvor_detail(id, &mut v);
                } else {
                    v.zaznam.push("S3: náhodný výber – knižnica už nie je na obrazovke".into());
                }
            }
            SpravaS3::Nahodny(None) => {
                v.zaznam.push("S3: náhodný výber – nič nenájdené".into());
                if let ObrazovkaS3::Kniznica(kn) = &mut self.obrazovka {
                    match kn.udalost(orchidea_tv::s3::UdalostKniznice::NahodnyNic) {
                        orchidea_tv::s3::AkciaS3::Prekresli(oblast) => {
                            let c = kn.casti_prekreslenia();
                            let casti = if c.is_empty() {
                                na_obrazovke(&oblast, self.stupnica.sirka_plochy).into_iter().collect()
                            } else {
                                c.to_vec()
                            };
                            v.krok = if casti.is_empty() {
                                KrokS3::Kresli
                            } else {
                                KrokS3::KresliOblast { casti }
                            };
                        }
                        a => self.akcia(a, &mut v),
                    }
                }
            }
            // H95: uložené zoradenie a filtre knižníc (po stave) – pre ďalšie otvorenie Filmov a Seriálov
            SpravaS3::NastavenieKniznice(t) => {
                self.nastavenie_kniznic = zluc_nastavenie_kniznice(&t, &self.ulozene_v_relacii)
            }
            // R447: titulky mimo filmu (prehrávač už skončil) – zahodiť
            SpravaS3::Titulky(_) => {}
            SpravaS3::Prepojenie(u) => {
                if let ObrazovkaS3::Prepojenie(o, _) = &mut self.obrazovka {
                    let a = o.udalost(u);
                    self.akcia(a, &mut v);
                }
            }
            SpravaS3::Nastavenia(u) => {
                self.mena_sluzieb = u.sluzby.iter().map(|x| (x.id.clone(), x.nazov.clone())).collect();
                match &mut self.obrazovka {
                    ObrazovkaS3::Nastavenia(n) => {
                        if n.udalost(orchidea_tv::s3::UdalostNastaveni::Udaje(u)).prekresli.is_some() {
                            v.krok = KrokS3::Kresli;
                        }
                    }
                    ObrazovkaS3::Kniznica(_) | ObrazovkaS3::Domov(_) | ObrazovkaS3::Detail(_)
                        if std::mem::take(&mut self.cakaju_nastavenia) =>
                    {
                        let n = orchidea_tv::s3::NastaveniaS3::nove(self.stupnica, *u);
                        self.otvor(ObrazovkaS3::Nastavenia(Box::new(n)), &mut v);
                    }
                    // vlastník 6. 12.: z Nastavení → Server médií – nastavenia S3 ako prvá obrazovka relácie
                    ObrazovkaS3::Ziadna | ObrazovkaS3::Adresa(_) | ObrazovkaS3::Parovanie(_)
                        if self.na_nastavenia =>
                    {
                        self.na_nastavenia = false;
                        v.zaznam.push("S3: nastavenia (z Nastavení)".into());
                        let n = orchidea_tv::s3::NastaveniaS3::nove(self.stupnica, *u);
                        self.spat.clear();
                        self.obrazovka = ObrazovkaS3::Nastavenia(Box::new(n));
                        v.krok = KrokS3::Kresli;
                    }
                    _ => {}
                }
            }
            SpravaS3::Obrazok(id, p) => {
                // H42: prišiel – zo zoznamu poslaného vláknu (ďalší zoznam sa tak pošle len pri skutočnej zmene)
                self.poslane_obrazky.retain(|z| z.id != id);
                // H117: ostrejší plagát detailu (po plagáte z RAM) prišiel – v hocijakej šírke (originál môže byť
                // užší ako detail; ďalšia žiadosť by ho len doručila znova)
                if self.detail_hned.ostry_plagat.as_ref().is_some_and(|z| z.id == id) {
                    self.detail_hned.ostry_plagat = None;
                }
                let (a, s_vyrezmi) = match &mut self.obrazovka {
                    ObrazovkaS3::Domov(dm) => {
                        (dm.udalost(orchidea_tv::s3::UdalostDomovaS3::Obrazok(id, p)), true)
                    }
                    ObrazovkaS3::Kniznica(kn) => {
                        // H99: knižnica z pamäte čaká na overenie – kópia plagátu pre prípadnú obnovu (nová
                        // knižnica ich dostane hneď, bez prázdnych kariet)
                        if !self.overenie_kniznic.is_empty()
                            && kn.zoznam().is_none()
                            && self.plagaty_overenia.len() < NAJVIAC_PLAGATOV_OVERENIA
                        {
                            self.plagaty_overenia.push((id.clone(), p.clone()));
                        }
                        (kn.udalost(orchidea_tv::s3::UdalostKniznice::Obrazok(id, p)), true)
                    }
                    ObrazovkaS3::Detail(detail) => {
                        (detail.udalost(orchidea_tv::s3::UdalostDetailuS3::Obrazok(id, p)), false)
                    }
                    _ => (orchidea_tv::s3::AkciaS3::Nic, false),
                };
                match a {
                    // H72 (A) + H71: plagát domova a knižnice mení len svoju kartu – výrez (H57-3), nie celé kreslenie
                    // (meranie H72 na x86: celé 30 ms, karta 0,7 ms; 02 celé 150–210 ms); karta mimo obrazovky – nič
                    orchidea_tv::s3::AkciaS3::Prekresli(oblast) if s_vyrezmi => {
                        if let Some(c) = na_obrazovke(&oblast, self.stupnica.sirka_plochy) {
                            v.krok = KrokS3::KresliOblast { casti: vec![c] };
                        }
                    }
                    a => self.akcia(a, &mut v),
                }
                // H71: obrázok bez kreslenia (karta mimo obrazovky, položka mimo radov) – obraz platí ďalej
                // ([`RelaciaS3::sprava`])
            }
            SpravaS3::Zaznam(z) => v.zaznam.push(z),
            // patrí Domovu (dlaždica) – relácia nič
            SpravaS3::Dlazdica(_) => {}
            // R437: film len vtedy, keď je detail stále na TV (inak ho vlastník medzitým zavrel)
            SpravaS3::Film(u) => {
                if matches!(self.obrazovka, ObrazovkaS3::Detail(_)) && self.film.is_some() {
                    v.krok = KrokS3::Prehraj(u);
                } else {
                    self.film = None;
                    v.prikazy.push(PrikazS3::KoniecFilmu);
                }
            }
            // patrí prehrávaču – mimo filmu nič
            SpravaS3::AdresaPrehravaca(_) => {}
            SpravaS3::Chyba { operacia, druh } => {
                v.zaznam.push(format!("S3: {operacia} – chyba ({druh})"));
                // H117: doplnenie detailu z pamäte zlyhalo – detail ostáva (súhrn), riadok merania s chybou
                if operacia == "detail"
                    && let Some(m) = self.detail_hned.meranie.as_mut().filter(|m| m.doplnene.is_none())
                    && let Some(i) = self.detail_hned.doplnenie.iter().position(|x| *x == m.id)
                {
                    self.detail_hned.doplnenie.remove(i);
                    m.doplnene = Some(Err(druh));
                }
                // H71: obnova domova ukázaného z pamäte zlyhala – obrazovka z pamäte ostáva
                if operacia == "domov" {
                    self.riadok_obnovy(Err(druh), &mut v);
                }
                if operacia == "prehrať" {
                    self.film = None;
                }
                if operacia == "detail" {
                    self.novy_detail = false;
                }
                match &mut self.obrazovka {
                    ObrazovkaS3::Parovanie(o) => {
                        let a = o.udalost(orchidea_tv::s3::UdalostParovania::Chyba);
                        self.akcia(a, &mut v);
                    }
                    // bez obrazovky (stav, domov) → späť na Domov TV; zlý plagát domov nezatvára
                    ObrazovkaS3::Ziadna if operacia != "obrázok" && operacia != "profil" => {
                        self.zavri(&mut v);
                        v.prikazy.clear();
                    }
                    _ => {}
                }
            }
        }
        v
    }
}

// ---------------------------------------------------------------------------------------------------------------
// H117 (vlastník 8. 12. 20:23): detail hneď po OK – z pamäte (vopred, súhrn karty), plagát z RAM, doplnenie zo servera
// ---------------------------------------------------------------------------------------------------------------

impl RelaciaS3 {
    /// **H117:** OK na karte (aj náhodný titul) – detail **hneď** z pamäte: celý detail vopred, inak súhrn karty;
    /// polia zo servera doplní `GET /items/{id}` (detail mladší ako [`crate::s3_detail::CERSTVY_DETAIL`] sa nepýta).
    /// Bez pamäte po starom: detail sa otvorí, až keď server odpovie.
    fn otvor_detail(&mut self, id: String, v: &mut VysledokS3) {
        use crate::s3_detail::{CERSTVY_DETAIL, MeranieDetailu, ZdrojDetailu, zamkni};
        self.detail_hned.vopred = None;
        let nad = matches!(
            self.obrazovka,
            ObrazovkaS3::Domov(_) | ObrazovkaS3::Kniznica(_) | ObrazovkaS3::Detail(_)
        );
        let z_pamate = {
            let mut p = zamkni(&self.detail_hned.pamat);
            match p.detaily.najdi(&id) {
                Some((vek, d)) => Some((d, ZdrojDetailu::Vopred, vek < CERSTVY_DETAIL)),
                None => p
                    .suhrny
                    .najdi(&id)
                    .cloned()
                    .map(|s| (lyra_s3::DetailPolozky::zo_suhrnu(s), ZdrojDetailu::Suhrn, false)),
            }
        };
        let Some((d, zdroj, cerstvy)) = z_pamate.filter(|_| nad) else {
            self.novy_detail = true;
            v.prikazy.push(PrikazS3::Polozka(id));
            return;
        };
        let mut detail = Box::new(orchidea_tv::s3::DetailS3::novy(d, self.stupnica));
        let plagat = self.plagat_detailu_z_ram(&mut detail);
        self.novy_detail = false;
        // H62: OK na karte obraz na televízore nezmenil (verziu obrazovky zmenil len kláves) – obraz platí a ide do
        // zásobníka (Späť bez kreslenia), ako keď detail prišiel zo servera po kroku bez kreslenia
        if let (Some(pred), Some(teraz)) = (self.detail_hned.verzia_pred_klucom, self.verzia_obrazovky())
            && let Some(meta) = self.obraz_meta.as_mut()
            && meta.0 == pred
        {
            meta.0 = teraz;
        }
        self.otvor(ObrazovkaS3::Detail(detail), v);
        if !cerstvy {
            self.detail_hned.doplnenie.retain(|x| *x != id);
            self.detail_hned.doplnenie.push(id.clone());
            v.prikazy.push(PrikazS3::Polozka(id.clone()));
        }
        self.detail_hned.meranie = Some(MeranieDetailu::nove(&id, zdroj, cerstvy, plagat));
    }

    /// **H117:** plagát detailu hneď z RAM služby plagátov (najširší toho istého obrázka – karta knižnice či domova;
    /// kreslič ho zväčší). Užší ako 85 % šírky detailu → ostrejší sa ešte vypýta na pozadí
    /// (`detail_hned.ostry_plagat` – pridáva ho [`RelaciaS3::ziadosti`]). Vráti, či plagát z RAM bol.
    fn plagat_detailu_z_ram(&mut self, detail: &mut orchidea_tv::s3::DetailS3) -> bool {
        self.detail_hned.ostry_plagat = None;
        let id_plagatu = format!("{}#plagat", detail.id());
        let ziadosti = detail.potrebne_obrazky();
        detail.zabudni_ziadosti();
        let Some(z) = ziadosti.into_iter().find(|z| z.id == id_plagatu) else { return false };
        let cesta = crate::plagaty::kluc_adresy(&z.odkaz);
        let titul = if cfg!(test) { None } else { crate::register_titulov::kluc_plagatu_s3(&z.id, &z.odkaz) };
        let Some(p) = (self.detail_hned.plagat_z_ram)(&cesta, titul.as_deref()) else { return false };
        let potrebna = ((z.sirka as f32 * self.mierka).ceil() as usize).max(1);
        let uzsi = p.w * 1000 < potrebna * 850;
        let _ = detail.udalost(orchidea_tv::s3::UdalostDetailuS3::Obrazok(id_plagatu, p));
        if uzsi {
            self.detail_hned.ostry_plagat = Some(z);
        }
        true
    }

    /// H117: id zameranej karty domova či knižnice (obsah zameraný, nie ľavé menu); karty bez detailu (Zobraziť
    /// všetko, tituly mimo knižnice) nie.
    fn zamerana_karta(&self) -> Option<String> {
        if self.s_menu() && self.menu.v_menu() {
            return None;
        }
        let id = match &self.obrazovka {
            ObrazovkaS3::Domov(d) => d.zamerana().map(str::to_string),
            ObrazovkaS3::Kniznica(k) => match k.zameranie() {
                orchidea_tv::s3::ZonaKniznice::Mriezka(i) => {
                    let vid = k.karty_na_obrazovke();
                    self.detail_hned.poradie.zamerana(&vid, i, k.pocet()).map(str::to_string)
                }
                _ => None,
            },
            _ => None,
        }?;
        (!id.is_empty() && !id.starts_with("orchidea:") && !id.starts_with(PREDPONA_MIMO_KNIZNICE))
            .then_some(id)
    }

    /// **H117:** naplánuje detail vopred zameranej karty po pokoji ([`crate::s3_detail::POKOJ_VOPRED`]); karta bez
    /// zmeny – termín ostáva (obrázky ho neposúvajú); detail v pamäti (mladší ako `VOPRED_ZNOVA`) – nič.
    fn naplanuj_vopred(&mut self, po_klavese: bool) {
        use crate::s3_detail::{POKOJ_VOPRED, VOPRED_ZNOVA, zamkni};
        let Some(id) = self.zamerana_karta() else {
            self.detail_hned.vopred = None;
            return;
        };
        let v_pamati = zamkni(&self.detail_hned.pamat).detaily.vek(&id).is_some_and(|t| t < VOPRED_ZNOVA);
        if v_pamati {
            self.detail_hned.vopred = None;
            return;
        }
        match &self.detail_hned.vopred {
            Some((x, _)) if *x == id && !po_klavese => {}
            _ => self.detail_hned.vopred = Some((id, Instant::now() + POKOJ_VOPRED)),
        }
    }

    /// H117: riadok merania detailu z pamäte, keď je známe všetko (obraz a údaje servera).
    fn riadok_detailu(&mut self, v: &mut VysledokS3) {
        if let Some(r) = self.detail_hned.meranie.as_ref().and_then(|m| m.riadok()) {
            v.zaznam.push(r);
            self.detail_hned.meranie = None;
        }
    }

    /// H117: súhrny prechádzajúcej strany knižnice (aj Moje zoznamy) do pamäte a poradie kariet.
    fn zapamataj_stranu(&mut self, f: &lyra_s3::FilterPoloziek, s: &lyra_s3::StranaPoloziek) {
        crate::s3_detail::zamkni(&self.detail_hned.pamat).suhrny.vloz_vsetky(&s.polozky);
        self.detail_hned.poradie.strana(f.kurzor.is_none(), &s.polozky);
    }

    /// **H117:** údaje detailu zo servera: do pamäte; detail otvorený z pamäte (čaká na doplnenie) ich dostane bez
    /// zmeny zamerania – aj keď je v zásobníku; nikdy neotvorí nový detail (človek medzitým odišiel). `None` = nebol
    /// to detail z pamäte (spracuje sa po starom).
    fn doplnenie_detailu(
        &mut self,
        d: Box<lyra_s3::DetailPolozky>,
        v: &mut VysledokS3,
    ) -> Option<Box<lyra_s3::DetailPolozky>> {
        {
            let mut p = crate::s3_detail::zamkni(&self.detail_hned.pamat);
            p.detaily.vloz((*d).clone());
            p.suhrny.vloz(&d.suhrn);
        }
        let id = d.suhrn.id.clone();
        let Some(i) = self.detail_hned.doplnenie.iter().position(|x| *x == id) else { return Some(d) };
        self.detail_hned.doplnenie.remove(i);
        let ms = self.detail_hned.meranie.as_ref().filter(|m| m.id == id).map(|m| m.od.elapsed().as_millis());
        let mut zmena = false;
        match &mut self.obrazovka {
            ObrazovkaS3::Detail(det) if det.id() == id => {
                let a = det.udalost(orchidea_tv::s3::UdalostDetailuS3::Udaje(d));
                zmena = a != orchidea_tv::s3::AkciaS3::Nic;
                self.akcia(a, v);
            }
            _ => {
                for o in &mut self.spat {
                    if let ObrazovkaS3::Detail(det) = o
                        && det.id() == id
                    {
                        let _ = det.udalost(orchidea_tv::s3::UdalostDetailuS3::Udaje(d.clone()));
                    }
                }
            }
        }
        if let (Some(ms), Some(m)) = (ms, self.detail_hned.meranie.as_mut()) {
            m.doplnene = Some(Ok((ms, zmena)));
        }
        None
    }
}

// ---------------------------------------------------------------------------------------------------------------
// H96 (vlastník 7. 12. 21:01): ľavé menu bez OK – po pokoji sa zameraná časť ukáže sama (C 745fcec)
// ---------------------------------------------------------------------------------------------------------------

impl RelaciaS3 {
    /// **Menu bez OK:** `Some(ms)` – hostiteľ po `ms` bez ďalšieho klávesu zavolá [`RelaciaS3::pokoj`]
    /// (C `LaveMenu::potrebny_pokoj`: zamerané menu, iná časť ako otvorená, nie dolná skupina ani prepínač; raz po
    /// pohybe). Hľadať len cez OK alebo ▶ – v náhľade by sa otvorila klávesnica a klávesy by išli ako znaky.
    pub fn potrebny_pokoj(&self) -> Option<u32> {
        if !(self.s_menu() && self.menu.v_menu())
            || self.menu.zamerana() == Some(orchidea_tv::s3::PolozkaNavigacie::Hladat)
        {
            return None;
        }
        self.menu.potrebny_pokoj()
    }

    /// **Menu bez OK:** pokoj po poslednom pohybe v menu – obsah sa prepne na zameranú časť (Domov zo zásobníka,
    /// Filmy, Seriály, Moje zoznamy), **zameranie ostáva v menu** (do obsahu ▶ alebo OK). Náhľad kategórie nahradí
    /// predošlý náhľad (zásobník pre Späť pri prechádzaní menu nerastie). Bez pokoja nič.
    pub fn pokoj(&mut self) -> VysledokS3 {
        use orchidea_tv::lave_menu::{PrikazMenu, UdalostMenu};
        use orchidea_tv::s3::PolozkaNavigacie as P;
        let mut v = VysledokS3::nic();
        if self.potrebny_pokoj().is_none() {
            return v;
        }
        self.navrat = None;
        let o = self.menu.udalost(UdalostMenu::Pokoj);
        let Some(PrikazMenu::Nahlad(p)) = o.prikaz else { return v };
        v.zaznam.push(format!("S3: náhľad menu – {p:?}"));
        if !matches!(p, P::Domov | P::Filmy | P::Serialy | P::MojeZoznamy | P::Oblubene | P::NahodnyVyber) {
            // (iné časti potrebny_pokoj nedá) – menu späť na otvorenú časť
            let a = self.aktivna_polozka();
            self.menu.nastav_aktivnu(a);
            v.krok = KrokS3::KresliMenu;
            return v;
        }
        // obsah už je táto časť (napr. domov ešte čaká na údaje servera a menu sa vrátilo) – len menu
        if p == self.aktivna_polozka() {
            v.krok = KrokS3::KresliMenu;
            return v;
        }
        // knižnica alebo zoznamy z predošlého náhľadu (alebo otvorené z menu) sa nahradia – Späť z obsahu potom
        // ide na domov servera, nie cez všetky prezreté časti
        if p != P::Domov && matches!(self.obrazovka, ObrazovkaS3::Kniznica(_) | ObrazovkaS3::Zoznamy(_)) {
            if let Some(stary) = self.obraz.take() {
                self.kreslic.get_or_insert(stary);
            }
            self.obraz_meta = None;
            self.obsah_pod_menu = None;
            self.obrazovka = ObrazovkaS3::Ziadna;
        }
        self.otvor_z_panela(p, &mut v);
        // obraz zo zásobníka (H62) mal zameraný obsah a menu bez zamerania – nakreslí sa nový
        self.navrat = None;
        self.obsah_aktivny(false);
        // časť z pamäte (domov) alebo čakajúca na údaje – menu ukazuje zameranú časť ako otvorenú
        self.menu.nastav_aktivnu(p);
        v.krok = KrokS3::Kresli;
        v
    }
}

// ---------------------------------------------------------------------------------------------------------------
// H99: knižnica a Moje zoznamy z pamäte – overenie so serverom na pozadí
// ---------------------------------------------------------------------------------------------------------------

impl RelaciaS3 {
    /// **H99:** strana knižnice z vlákna: (1) ďalšia strana poslaná s novým kurzorom → späť na filter knižnice;
    /// (2) overenie strany ukázanej z pamäte → obnova bez straty zamerania ([`RelaciaS3::obnov_kniznicu`]), knižnici
    /// nič. Vráti udalosť pre knižnicu na obrazovke (`None` = nič).
    fn kniznica_z_vlakna(
        &mut self,
        u: orchidea_tv::s3::UdalostKniznice,
        v: &mut VysledokS3,
    ) -> Option<orchidea_tv::s3::UdalostKniznice> {
        use orchidea_tv::s3::UdalostKniznice as U;
        let filter = |u: &U| match u {
            U::Strana(f, _) | U::Chyba(f) => Some((**f).clone()),
            _ => None,
        };
        let mut u = u;
        let Some(f) = filter(&u) else { return Some(u) };
        if let Some((poslany, kniznice)) = self.cakajuca_nahrada.take() {
            if poslany == f {
                u = match u {
                    U::Strana(_, s) => U::Strana(Box::new(kniznice), s),
                    _ => U::Chyba(Box::new(kniznice)),
                };
            } else {
                self.cakajuca_nahrada = Some((poslany, kniznice));
            }
        }
        let Some(f) = filter(&u) else { return Some(u) };
        let Some(i) = self.overenie_kniznic.iter().position(|(x, _)| *x == f) else { return Some(u) };
        let (f, ukazana) = self.overenie_kniznic.remove(i);
        let plagaty = if self.overenie_kniznic.is_empty() {
            std::mem::take(&mut self.plagaty_overenia)
        } else {
            self.plagaty_overenia.clone()
        };
        match u {
            U::Strana(_, s) => self.obnov_kniznicu(&f, *s, &ukazana, plagaty, v),
            _ => v.zaznam.push(format!(
                "S3: knižnica {} – overenie so serverom zlyhalo (ostáva z pamäte)",
                crate::s3_pamat::zalozka(&f)
            )),
        }
        None
    }

    /// **H99:** server overil stranu knižnice ukázanú z pamäte: rovnaký obsah → nič (iný kurzor ďalšej strany sa
    /// zapamätá); zmena → knižnica na obrazovke s novou stranou, tým istým zoradením, filtrami a zameraním (karta,
    /// posun radov, hlavička). Nejde (iný filter, otvorený panel, ďalšie strany už načítané) → ostane, nová pri
    /// ďalšom otvorení. H109: navrchu iná obrazovka → obnoví sa knižnica v zásobníku
    /// ([`RelaciaS3::obnov_kniznicu_v_zasobniku`]).
    fn obnov_kniznicu(
        &mut self,
        f: &lyra_s3::FilterPoloziek,
        s: lyra_s3::StranaPoloziek,
        ukazana: &lyra_s3::StranaPoloziek,
        plagaty: Vec<(String, orchidea_tv::s3::Plagat)>,
        v: &mut VysledokS3,
    ) {
        let z = crate::s3_pamat::zalozka(f);
        let zmena = !crate::s3_pamat::rovnaky_obsah(ukazana, &s)
            || ukazana.dalsi_kurzor.is_some() != s.dalsi_kurzor.is_some();
        v.zaznam.push(format!(
            "S3: knižnica {z} obnovená zo servera (zmena {})",
            if zmena { "áno" } else { "nie" }
        ));
        if !zmena {
            if let (Some(a), Some(b)) = (&ukazana.dalsi_kurzor, &s.dalsi_kurzor)
                && a != b
            {
                self.nahrada_kurzora = Some((a.clone(), b.clone()));
            }
            return;
        }
        let nova = match &self.obrazovka {
            ObrazovkaS3::Kniznica(k) if da_sa_obnovit(k, ukazana) => self.obnovena_kniznica(k, f, s, ukazana),
            ObrazovkaS3::Kniznica(_) => None,
            // H109 (nález kontroly H108 7): navrchu iná obrazovka (detail) – knižnica v zásobníku sa obnoví tam
            _ => return self.obnov_kniznicu_v_zasobniku(f, s, ukazana, plagaty, v),
        };
        // plagáty starej knižnice novej (titul, ktorý v novej strane nie je, knižnica ignoruje)
        let nova = nova.map(|mut k| {
            for (id, p) in plagaty {
                let _ = k.udalost(orchidea_tv::s3::UdalostKniznice::Obrazok(id, p));
            }
            k
        });
        let Some(nova) = nova else {
            v.zaznam.push(format!("S3: knižnica {z} – obrazovka ostáva (zmenená, nová pri ďalšom otvorení)"));
            return;
        };
        // ako náhľad z menu (H96): obraz starej knižnice neplatí – kreslič sa použije znova
        if let Some(stary) = self.obraz.take() {
            self.kreslic.get_or_insert(stary);
        }
        self.obraz_meta = None;
        self.obsah_pod_menu = None;
        self.nahrada_kurzora = None;
        self.cakajuca_nahrada = None;
        self.obrazovka = ObrazovkaS3::Kniznica(Box::new(nova));
        self.okraj_obrazovky();
        let aktivny = !self.menu.v_menu();
        self.obsah_aktivny(aktivny);
        v.krok = KrokS3::Kresli;
        self.ziadosti(v, false);
    }

    /// **H109 (nález kontroly H108 7):** overenie strany z pamäte prišlo, keď je nad knižnicou iná obrazovka (detail
    /// otvorený z knižnice) a obsah sa zmenil – najvyššia knižnica v zásobníku sa nahradí obnovenou (nová strana
    /// a kurzor ďalšej strany, to isté nastavenie a zameranie – [`RelaciaS3::obnovena_kniznica`]); po Späť je na
    /// obrazovke nová. Predtým sa overenie zahodilo: knižnica po Späť mala stranu z pamäte a pri posune nadol
    /// pýtala ďalšiu stranu so starým kurzorom (náhrada kurzora len pri rovnakom obsahu). Uložený obraz starej
    /// knižnice (H62) preč – po Späť sa kreslí nová. Nejde (iný filter, panel, ďalšie strany) → ako doteraz.
    fn obnov_kniznicu_v_zasobniku(
        &mut self,
        f: &lyra_s3::FilterPoloziek,
        s: lyra_s3::StranaPoloziek,
        ukazana: &lyra_s3::StranaPoloziek,
        plagaty: Vec<(String, orchidea_tv::s3::Plagat)>,
        v: &mut VysledokS3,
    ) {
        let z = crate::s3_pamat::zalozka(f);
        let i = self.spat.iter().rposition(|o| matches!(o, ObrazovkaS3::Kniznica(_)));
        let nova = i.and_then(|i| match &self.spat[i] {
            ObrazovkaS3::Kniznica(k) if da_sa_obnovit(k, ukazana) => self.obnovena_kniznica(k, f, s, ukazana),
            _ => None,
        });
        let (Some(i), Some(mut nova)) = (i, nova) else {
            v.zaznam.push(format!("S3: knižnica {z} – obrazovka ostáva (zmenená, nová pri ďalšom otvorení)"));
            return;
        };
        for (id, p) in plagaty {
            let _ = nova.udalost(orchidea_tv::s3::UdalostKniznice::Obrazok(id, p));
        }
        if let ObrazovkaS3::Kniznica(stara) =
            std::mem::replace(&mut self.spat[i], ObrazovkaS3::Kniznica(Box::new(nova)))
            && let Some(j) = self.obrazy.iter().position(|u| u.verzia == stara.verzia_obrazu())
        {
            let u = self.obrazy.remove(j);
            self.kreslic.get_or_insert(u.k);
        }
        self.nahrada_kurzora = None;
        self.cakajuca_nahrada = None;
        v.zaznam.push(format!("S3: knižnica {z} – obnovená pod inou obrazovkou (po Späť nová strana)"));
    }

    /// H99: nová knižnica s nastavením starej (zoradenie, smer, filtre), stranou servera a zameraním starej –
    /// hlavička: rovnaký prvok; karta: ten istý titul (inak tá istá pozícia, pri kratšej strane posledná) a posun
    /// radov ako predtým, len aby bol na obrazovke (rozhranie C nemá obnovu strany so zameraním – koliesko a kurzor
    /// myši na karte). `None` = iný filter ako overený.
    fn obnovena_kniznica(
        &self,
        stara: &orchidea_tv::s3::KniznicaS3,
        f: &lyra_s3::FilterPoloziek,
        s: lyra_s3::StranaPoloziek,
        ukazana: &lyra_s3::StranaPoloziek,
    ) -> Option<orchidea_tv::s3::KniznicaS3> {
        use orchidea_tv::s3::{KniznicaS3, UdalostKniznice as U, ZonaKniznice as Z};
        use orchidea_tv::udalosti::Mys;
        let mut k = KniznicaS3::s_nastavenim(self.stupnica, stara.zalozka(), &stara.nastavenie_kniznice());
        if k.potrebna_strana().as_ref() != Some(f) {
            return None;
        }
        k.nastav_lavy_okraj(self.menu.sirka());
        let _ = k.udalost(U::Strana(Box::new(f.clone()), Box::new(s.clone())));
        match stara.zameranie() {
            Z::Hlavicka(j) => {
                for _ in 0..j {
                    let _ = k.udalost(U::Kluc(orchidea_tv::Kluc::Vpravo));
                }
            }
            Z::Mriezka(i) if k.pocet() > 0 => {
                let (n, radov) = stara.rozmer_mriezky();
                let (n, radov) = (n.max(1), radov.max(1));
                let prva = stara
                    .karty_na_obrazovke()
                    .first()
                    .and_then(|(id, _)| ukazana.polozky.iter().position(|p| p.id == *id));
                // titul so zameraním ostáva zameraný (aj keď sa posunul); keď v novej strane nie je, tá istá pozícia
                let ciel = ukazana
                    .polozky
                    .get(i)
                    .and_then(|t| s.polozky.iter().position(|p| p.id == t.id))
                    .unwrap_or(i)
                    .min(k.pocet() - 1);
                // posun radov ako predtým, len aby bol cieľ na obrazovke
                let (rad, rad_ciela) = (prva.unwrap_or(0) / n, ciel / n);
                let rad = rad.clamp((rad_ciela + 1).saturating_sub(radov), rad_ciela);
                if rad > 0 {
                    let _ =
                        k.udalost(U::Mys(Mys::Koliesko { riadky: i32::try_from(rad).unwrap_or(i32::MAX) }));
                }
                let karty = k.karty_na_obrazovke();
                let od =
                    karty.first().and_then(|(id, _)| s.polozky.iter().position(|p| p.id == *id)).unwrap_or(0);
                if let Some((_, o)) = ciel.checked_sub(od).and_then(|j| karty.get(j)).or(karty.first()) {
                    let _ = k.udalost(U::Mys(Mys::Pohyb { x: o.x + o.w / 2.0, y: o.y + o.h / 2.0 }));
                }
            }
            _ => {}
        }
        Some(k)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// R436: znaky do poľa adresy – číslice ovládača ako v SMS a USB klávesnica
// ---------------------------------------------------------------------------------------------------------------

/// Znaky číslic pri písaní adresy (číslica najprv – adresy sú najmä čísla; `0` len nula, medzera v adrese nie je).
const ZNAKY_ADRESY: [&str; 10] =
    ["0", "1.:/-_", "2abc", "3def", "4ghi", "5jkl", "6mno", "7pqrs", "8tuv", "9wxyz"];
/// Rovnaká číslica do tohto času = ďalší znak jej cyklu (ako R424).
const OKNO_ZNAKU: Duration = Duration::from_secs(1);

/// R436: premena vstupu na znaky poľa adresy.
#[derive(Debug, Default)]
pub struct VstupZnakov {
    posledna: Option<(u8, Instant)>,
    index: usize,
    shift: bool,
}

impl VstupZnakov {
    /// Číslica ovládača (CEC, IR) → klávesy poľa: prvé stlačenie číslica, ďalšie do 1 s zmaže a dá ďalší znak.
    pub fn cislica(&mut self, d: u8, teraz: Instant) -> Vec<orchidea_tv::Kluc> {
        use orchidea_tv::Kluc;
        let Some(znaky) = ZNAKY_ADRESY.get(usize::from(d)) else { return Vec::new() };
        let znaky: Vec<char> = znaky.chars().collect();
        let opakovanie = self.posledna.is_some_and(|(p, t)| p == d && teraz.duration_since(t) < OKNO_ZNAKU);
        let mut von = Vec::new();
        if opakovanie && znaky.len() > 1 {
            self.index = (self.index + 1) % znaky.len();
            von.push(Kluc::Zmaz);
        } else {
            self.index = 0;
        }
        self.posledna = Some((d, teraz));
        von.push(Kluc::Znak(znaky[self.index]));
        von
    }

    /// Kláves USB klávesnice (kód Linuxu, len stlačenie) → kláves poľa. Shift (42, 54) platí pre najbližší
    /// kláves – KLÍČ pustenia neposiela, ale Shift sa stláča tesne pred znakom.
    pub fn klaves(&mut self, kod: u16) -> Option<orchidea_tv::Kluc> {
        use orchidea_tv::Kluc;
        self.posledna = None;
        if kod == 42 || kod == 54 {
            self.shift = true;
            return None;
        }
        let shift = std::mem::take(&mut self.shift);
        Some(match kod {
            14 => Kluc::Zmaz,                                           // KEY_BACKSPACE
            28 | 96 => Kluc::Ok,                                        // KEY_ENTER, KEY_KPENTER
            1 => Kluc::Spat,                                            // KEY_ESC
            103 => Kluc::Hore,                                          // KEY_UP
            108 => Kluc::Dole,                                          // KEY_DOWN
            105 => Kluc::Vlavo,                                         // KEY_LEFT
            106 => Kluc::Vpravo,                                        // KEY_RIGHT
            71..=73 => Kluc::Znak(char::from(b'7' + (kod - 71) as u8)), // KEY_KP7 … KEY_KP9
            75..=77 => Kluc::Znak(char::from(b'4' + (kod - 75) as u8)), // KEY_KP4 … KEY_KP6
            79..=81 => Kluc::Znak(char::from(b'1' + (kod - 79) as u8)), // KEY_KP1 … KEY_KP3
            82 => Kluc::Znak('0'),                                      // KEY_KP0
            83 => Kluc::Znak('.'),                                      // KEY_KPDOT
            74 => Kluc::Znak('-'),                                      // KEY_KPMINUS
            98 => Kluc::Znak('/'),                                      // KEY_KPSLASH
            // H41 (ako `ovladac::z_klavesu`): Domov = KEY_LEFTMETA, KEY_RIGHTMETA (Windows), KEY_HOMEPAGE;
            // KEY_HOME, KEY_END = prvá / posledná položka
            125 | 126 | 172 => Kluc::Domov,
            102 => Kluc::Zaciatok,
            107 => Kluc::Koniec,
            // rovnaká tabuľka ako R424 (rozloženie US), naopak
            _ => Kluc::Znak((' '..='~').find(|&c| crate::hybrid::klaves_znaku(c) == Some((kod, shift)))?),
        })
    }
}

// ---------------------------------------------------------------------------------------------------------------
// R438: sonda TLS – čo server ponúka (diagnostika chyby spojenia https://)
// ---------------------------------------------------------------------------------------------------------------

/// Sady v ponuke sondy: TLS 1.3 (RFC 8446 B.4) a bežné TLS 1.2 ECDHE (RFC 5289, 7905) + SCSV obnovy (RFC 5746).
const SONDA_SADY: [u16; 12] =
    [0x1301, 0x1302, 0x1303, 0xC02B, 0xC02F, 0xC02C, 0xC030, 0xCCA9, 0xCCA8, 0xC013, 0xC014, 0x00FF];
/// Skupiny: X25519, secp256r1, secp384r1 (RFC 8446 4.2.7).
const SONDA_SKUPINY: [u16; 3] = [0x001D, 0x0017, 0x0018];
/// Podpisy: ecdsa_secp256r1_sha256, rsa_pss_rsae_sha256, rsa_pkcs1_sha256, ecdsa_secp384r1_sha384,
/// rsa_pss_rsae_sha384, rsa_pkcs1_sha384, rsa_pss_rsae_sha512, rsa_pkcs1_sha512, ed25519.
const SONDA_PODPISY: [u16; 9] = [0x0403, 0x0804, 0x0401, 0x0503, 0x0805, 0x0501, 0x0806, 0x0601, 0x0807];
/// Náhodné číslo ServerHello, ktoré značí HelloRetryRequest (RFC 8446 4.1.3, SHA-256 „HelloRetryRequest“).
const HRR_NAHODNE: [u8; 32] = [
    0xCF, 0x21, 0xAD, 0x74, 0xE5, 0x9A, 0x61, 0x11, 0xBE, 0x1D, 0x8C, 0x02, 0x1E, 0x65, 0xB8, 0x91, 0xC2,
    0xA2, 0x11, 0x16, 0x7A, 0xBB, 0x8C, 0x5E, 0x07, 0x9E, 0x09, 0xE2, 0xC8, 0xA8, 0x33, 0x9C,
];

fn s_dlzkou2(v: &mut Vec<u8>, data: &[u8]) {
    v.extend_from_slice(&(data.len() as u16).to_be_bytes());
    v.extend_from_slice(data);
}

fn rozsirenie(v: &mut Vec<u8>, typ: u16, data: &[u8]) {
    v.extend_from_slice(&typ.to_be_bytes());
    s_dlzkou2(v, data);
}

/// Záznam TLS so správou ClientHello sondy (`nahodne` = 32 B náhodné, 32 B relácia, 32 B kľúč X25519).
fn sonda_client_hello(meno: &str, nahodne: &[u8; 96]) -> Vec<u8> {
    let mut t = vec![0x03, 0x03];
    t.extend_from_slice(&nahodne[..32]);
    t.push(32);
    t.extend_from_slice(&nahodne[32..64]);
    s_dlzkou2(&mut t, &SONDA_SADY.iter().flat_map(|x| x.to_be_bytes()).collect::<Vec<u8>>());
    t.extend_from_slice(&[1, 0]);
    let mut r = Vec::new();
    if meno.parse::<std::net::IpAddr>().is_err() {
        let mut zoznam = vec![0u8];
        s_dlzkou2(&mut zoznam, meno.as_bytes());
        let mut sni = Vec::new();
        s_dlzkou2(&mut sni, &zoznam);
        rozsirenie(&mut r, 0x0000, &sni);
    }
    let mut skupiny = Vec::new();
    s_dlzkou2(&mut skupiny, &SONDA_SKUPINY.iter().flat_map(|x| x.to_be_bytes()).collect::<Vec<u8>>());
    rozsirenie(&mut r, 0x000A, &skupiny);
    rozsirenie(&mut r, 0x000B, &[1, 0]); // ec_point_formats: uncompressed
    let mut podpisy = Vec::new();
    s_dlzkou2(&mut podpisy, &SONDA_PODPISY.iter().flat_map(|x| x.to_be_bytes()).collect::<Vec<u8>>());
    rozsirenie(&mut r, 0x000D, &podpisy);
    let mut alpn = Vec::new();
    s_dlzkou2(&mut alpn, b"\x08http/1.1");
    rozsirenie(&mut r, 0x0010, &alpn);
    rozsirenie(&mut r, 0x002B, &[4, 0x03, 0x04, 0x03, 0x03]); // supported_versions: 1.3, 1.2
    let mut podiel = 0x001Du16.to_be_bytes().to_vec();
    s_dlzkou2(&mut podiel, &nahodne[64..96]);
    let mut podiely = Vec::new();
    s_dlzkou2(&mut podiely, &podiel);
    rozsirenie(&mut r, 0x0033, &podiely);
    s_dlzkou2(&mut t, &r);
    let mut hs = vec![1u8];
    hs.extend_from_slice(&(t.len() as u32).to_be_bytes()[1..]);
    hs.extend_from_slice(&t);
    let mut zaznam = vec![0x16, 0x03, 0x01];
    s_dlzkou2(&mut zaznam, &hs);
    zaznam
}

fn meno_sady(sada: u16) -> &'static str {
    match sada {
        0x1301 => "TLS_AES_128_GCM_SHA256",
        0x1302 => "TLS_AES_256_GCM_SHA384",
        0x1303 => "TLS_CHACHA20_POLY1305_SHA256",
        0xC02B => "ECDHE_ECDSA_AES_128_GCM_SHA256",
        0xC02F => "ECDHE_RSA_AES_128_GCM_SHA256",
        0xC02C => "ECDHE_ECDSA_AES_256_GCM_SHA384",
        0xC030 => "ECDHE_RSA_AES_256_GCM_SHA384",
        0xCCA9 => "ECDHE_ECDSA_CHACHA20_POLY1305",
        0xCCA8 => "ECDHE_RSA_CHACHA20_POLY1305",
        0xC013 => "ECDHE_RSA_AES_128_CBC_SHA",
        0xC014 => "ECDHE_RSA_AES_256_CBC_SHA",
        _ => "?",
    }
}

fn meno_skupiny(g: u16) -> &'static str {
    match g {
        0x001D => "X25519",
        0x0017 => "secp256r1",
        0x0018 => "secp384r1",
        _ => "?",
    }
}

/// Mená upozornení TLS (RFC 8446 6).
fn meno_upozornenia(k: u8) -> &'static str {
    match k {
        0 => "close_notify",
        10 => "unexpected_message",
        40 => "handshake_failure",
        42 => "bad_certificate",
        47 => "illegal_parameter",
        50 => "decode_error",
        70 => "protocol_version",
        71 => "insufficient_security",
        80 => "internal_error",
        86 => "inappropriate_fallback",
        109 => "missing_extension",
        110 => "unsupported_extension",
        112 => "unrecognized_name",
        120 => "no_application_protocol",
        _ => "?",
    }
}

/// Rozbor prvého záznamu odpovede servera na ClientHello sondy → riadok do záznamu (len čísla a algoritmy).
fn rozober_odpoved_sondy(b: &[u8]) -> String {
    let Some(&[typ, _, _, d0, d1]) = b.get(..5).and_then(|x| <&[u8; 5]>::try_from(x).ok()) else {
        return format!("odpoveď príliš krátka ({} B)", b.len());
    };
    let telo = &b[5..b.len().min(5 + usize::from(u16::from_be_bytes([d0, d1])))];
    match typ {
        0x15 if telo.len() >= 2 => {
            format!("server odmietol – upozornenie {} ({})", telo[1], meno_upozornenia(telo[1]))
        }
        0x16 => rozober_server_hello(telo).unwrap_or_else(|| "ServerHello sa nedá rozobrať".into()),
        t => format!("nečakaný záznam typu {t} (nie je to TLS?)"),
    }
}

fn rozober_server_hello(hs: &[u8]) -> Option<String> {
    if *hs.first()? != 2 {
        return Some(format!("nečakaná správa výmeny {}", hs[0]));
    }
    let mut i = 4;
    let verzia = u16::from_be_bytes([*hs.get(i)?, *hs.get(i + 1)?]);
    i += 2;
    let nahodne = hs.get(i..i + 32)?;
    let hrr = nahodne == HRR_NAHODNE;
    i += 32;
    i += 1 + usize::from(*hs.get(i)?);
    let sada = u16::from_be_bytes([*hs.get(i)?, *hs.get(i + 1)?]);
    i += 3;
    let mut zvolena = verzia;
    let mut skupina = None;
    if let Some(r) = hs.get(i + 2..) {
        let mut j = 0;
        while j + 4 <= r.len() {
            let typ = u16::from_be_bytes([r[j], r[j + 1]]);
            let n = usize::from(u16::from_be_bytes([r[j + 2], r[j + 3]]));
            let data = r.get(j + 4..j + 4 + n)?;
            match typ {
                0x002B if n == 2 => zvolena = u16::from_be_bytes([data[0], data[1]]),
                0x0033 if n >= 2 => skupina = Some(u16::from_be_bytes([data[0], data[1]])),
                _ => {}
            }
            j += 4 + n;
        }
    }
    let verzia_text = match zvolena {
        0x0304 => "TLS 1.3",
        0x0303 => "TLS 1.2",
        0x0302 => "TLS 1.1",
        0x0301 => "TLS 1.0",
        _ => "neznáma verzia",
    };
    let mut t = format!("server zvolil {verzia_text}, sada 0x{sada:04X} ({})", meno_sady(sada));
    if let Some(g) = skupina {
        t.push_str(&format!(", skupina 0x{g:04X} ({})", meno_skupiny(g)));
    }
    if hrr {
        // klient TLS vie X25519 a po HelloRetryRequest aj secp256r1 (RFC 8446 9.1) a secp384r1 (H5)
        match skupina {
            Some(g @ (0x0017 | 0x0018)) => t.push_str(&format!(
                " – HelloRetryRequest: server chce {}, náš klient ju vie; chyba je ďalej (certifikát, podpis)",
                meno_skupiny(g)
            )),
            _ => t.push_str(
                " – HelloRetryRequest: server chce inú skupinu (náš klient vie X25519, secp256r1 a secp384r1)",
            ),
        }
    } else if zvolena == 0x0303 && SONDA_SADY[3..9].contains(&sada) {
        // H2: klient vie TLS 1.2 so sadami ECDHE + AEAD; H5: skupiny v ServerKeyExchange (X25519, secp256r1,
        // secp384r1) a krivky certifikátu ECDSA (P-256, P-384) sú tie isté, ktoré ponúka sonda (RFC 8422 5.1) –
        // ostáva certifikát, podpis a povinné renegotiation_info (RFC 5746)
        t.push_str(
            " – server nevie TLS 1.3; TLS 1.2 s touto sadou náš klient vie, chyba je ďalej (certifikát, podpis, \
             renegotiation_info RFC 5746)",
        );
    } else if zvolena == 0x0303 {
        t.push_str(
            " – server nevie TLS 1.3 a zvolil sadu TLS 1.2, ktorú náš klient nevie (vie len ECDHE s AEAD)",
        );
    } else if zvolena == 0x0304 && skupina == Some(0x001D) && SONDA_SADY[..3].contains(&sada) {
        t.push_str(" – výmenu TLS 1.3 s X25519 náš klient vie; chyba je ďalej (certifikát, podpis)");
    }
    Some(t)
}

/// R438: sonda TLS pre adresu `https://` – jeden ClientHello, prečíta prvú odpoveď a spojenie zavrie. Vráti riadok
/// do záznamu bez mena servera a adries IP.
pub fn tls_sonda(adresa: &str) -> String {
    use std::io::{Read, Write};
    let vysledok = (|| -> Result<String, String> {
        let url = orchidea_siet::http::Url::rozober(adresa).map_err(|_| "adresa".to_string())?;
        if !url.zabezpecene {
            return Err("adresa nie je https://".into());
        }
        // ten istý preklad ako klient (aj `.local` cez mDNS)
        let ip = orchidea_siet::http::preloz_systemom(&url.hostitel)
            .map_err(|e| format!("preklad mena: {}", e.kind()))?
            .into_iter()
            .next()
            .ok_or("preklad mena: žiadna adresa")?;
        let ciel = std::net::SocketAddr::new(ip, url.port);
        let mut s = std::net::TcpStream::connect_timeout(&ciel, Duration::from_secs(5))
            .map_err(|e| format!("spojenie TCP: {}", e.kind()))?;
        let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
        let mut nahodne = [0u8; 96];
        fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut nahodne))
            .map_err(|e| format!("náhodné čísla: {}", e.kind()))?;
        s.write_all(&sonda_client_hello(&url.hostitel, &nahodne))
            .map_err(|e| format!("odoslanie: {}", e.kind()))?;
        let mut b = vec![0u8; 5];
        s.read_exact(&mut b).map_err(|e| format!("bez odpovede servera: {}", e.kind()))?;
        let n = usize::from(u16::from_be_bytes([b[3], b[4]])).min(1 << 14);
        b.resize(5 + n, 0);
        s.read_exact(&mut b[5..]).map_err(|e| format!("odpoveď skrátená: {}", e.kind()))?;
        Ok(rozober_odpoved_sondy(&b))
    })();
    let t = match vysledok {
        Ok(t) => format!("S3: sonda TLS – {t}"),
        Err(e) => format!("S3: sonda TLS – {e}"),
    };
    bez_adresy(&t, adresa)
}

// ---------------------------------------------------------------------------------------------------------------
// Skúška na skutočnom oddiele FAT (CI: obraz FAT32 cez loop) – `klic --s3-skuska /dev/loopN`
// ---------------------------------------------------------------------------------------------------------------

/// `klic --s3-skuska <zariadenie FAT>`: zápis a čítanie tokenov a adresy cez skutočné pripojenie vfat s voľbami
/// R429, práva súborov, výpadok počas zápisu (neúplný novší slot), zmazanie. Vráti kód procesu (0 = všetko OK).
pub fn skuska(argumenty: &[String]) -> i32 {
    let Some(zariadenie) = argumenty.iter().skip_while(|a| *a != "--s3-skuska").nth(1) else {
        eprintln!("použitie: klic --s3-skuska <zariadenie FAT>");
        return 2;
    };
    let m = OddielKarty { oddiely: vec![zariadenie.clone()] };
    let mut chyby = 0;
    let mut over = |ok: bool, t: &str| {
        println!("{} {t}", if ok { "OK:" } else { "CHYBA:" });
        if !ok {
            chyby += 1;
        }
    };
    let t1 = Tokeny {
        pristupovy: "skuska-pristup-1".into(),
        obnovovaci: "skuska-obnova-1".into(),
        plati_s: Some(3600),
        zariadenie: Some("skuska-zariadenie".into()),
        druh: Some("Bearer".into()),
        obnova_odoslana: false,
        generacia: 0,
    };
    let t2 =
        Tokeny { pristupovy: "skuska-pristup-2".into(), obnovovaci: "skuska-obnova-2".into(), ..t1.clone() };
    let mut k = TokenyNaKarte::nove(m.clone());
    over(k.nacitaj().is_ok_and(|t| t.is_none()), "prázdna karta: žiadne tokeny");
    over(stav(&m) == "S3: server zadaný nie · spárované nie · sieť nezmeraná", &stav(&m));
    over(uloz_adresu_servera(&m, "10.0.0.5:8096").is_ok(), "adresa servera uložená");
    over(
        adresa_servera(&m).ok().flatten().as_deref() == Some("http://10.0.0.5:8096"),
        "adresa servera prečítaná",
    );
    over(k.uloz(&t1).is_ok() && k.uloz(&t2).is_ok(), "tokeny uložené dvakrát (oba sloty)");
    over(k.nacitaj().ok().flatten().as_ref() == Some(&t2), "prečítané najnovšie tokeny");
    // práva na vfat s voľbami R429 a výpadok počas zápisu: novší slot neúplný → predošlé tokeny celé
    match m.otvor() {
        Ok(o) => {
            use std::os::unix::fs::PermissionsExt;
            let rezim = |p: &Path| fs::metadata(p).map(|x| x.permissions().mode() & 0o777).unwrap_or(0);
            let (s1, s2) = (cesta_slotu(o.priecinok(), TOKENY, 1), cesta_slotu(o.priecinok(), TOKENY, 2));
            over(
                rezim(&s1) == 0o600 && rezim(o.priecinok()) == 0o700,
                "práva: súbory 0600, priečinok 0700 (root)",
            );
            let novsi = if citaj_jeden(&s2).is_some_and(|x| citaj_jeden(&s1).is_none_or(|y| x > y)) {
                s2
            } else {
                s1
            };
            let d = fs::read(&novsi).unwrap_or_default();
            over(fs::write(&novsi, &d[..d.len() / 2]).is_ok(), "napodobnený výpadok: novší slot neúplný");
        }
        Err(e) => over(false, &format!("pripojenie: {e}")),
    }
    over(k.nacitaj().ok().flatten().as_ref() == Some(&t1), "po výpadku predošlé tokeny celé");
    over(k.uloz(&t2).is_ok() && k.nacitaj().ok().flatten().as_ref() == Some(&t2), "ďalší zápis po výpadku");
    over(k.zmaz().is_ok() && k.nacitaj().is_ok_and(|t| t.is_none()), "zmazané tokeny sa neobjavia");
    // R431: merania siete – ostanú posledné 3, max_bitrate = 70 % z najmenšieho
    let mer = |mb: u64| MeranieSiete { bajtov: mb * 1_000_000 / 8, trvanie: Duration::from_secs(1) };
    for mb in [50, 20, 40, 30] {
        let _ = uloz_meranie(&m, &mer(mb));
    }
    over(
        merania(&m).ok() == Some(vec![20_000_000, 40_000_000, 30_000_000]),
        "merania siete: ostali posledné 3",
    );
    over(max_bitrate(&m, None) == Some(14_000_000), "max_bitrate = 70 % z najmenšieho (14 Mb/s)");
    over(
        stav(&m)
            == "S3: server zadaný áno · spárované nie · sieť 20,0 Mb/s (meraní 3) → max_bitrate 14,0 Mb/s",
        &stav(&m),
    );
    over(zabudni(&m).is_ok() && adresa_servera(&m).is_ok_and(|a| a.is_none()), "zabudnutý server");
    over(merania(&m).is_ok_and(|v| v.is_empty()), "zabudnuté merania siete");
    println!("VÝSLEDOK: {}", if chyby == 0 { "OK".to_string() } else { format!("{chyby} chýb") });
    i32::from(chyby > 0)
}

/// Poradové číslo platného slotu (skúška).
fn citaj_jeden(p: &Path) -> Option<u64> {
    rozober_slot(&fs::read(p).ok()?, NAJVIAC_UDAJOV).map(|s| s.0)
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("s3-{meno}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    /// H63: `ORCHIDEA/CITAJ.TXT` – nový priečinok dostane opis a verziu; starý opis (napr. pevné limity H60) sa
    /// prepíše len pri overení (raz za beh), verzia ostane.
    #[test]
    fn opis_spolocneho_priecinka_raz_za_beh() {
        let d = docasny("opis");
        priprav_koren(&d, false).unwrap();
        let k = d.join(KOREN_ORCHIDEA);
        assert_eq!(fs::read_to_string(k.join("CITAJ.TXT")).unwrap(), CITAJ_ORCHIDEA);
        assert_eq!(fs::read_to_string(k.join("VERZIA.TXT")).unwrap(), "1\r\n");
        assert!(
            CITAJ_ORCHIDEA.contains("5 % veľkosti oddielu") && CITAJ_ORCHIDEA.contains("10 % jeho veľkosti")
        );
        let stary = "najviac 1 GiB plagátov a 64 MiB log\r\n";
        fs::write(k.join("CITAJ.TXT"), stary).unwrap();
        priprav_koren(&d, false).unwrap();
        assert_eq!(
            fs::read_to_string(k.join("CITAJ.TXT")).unwrap(),
            stary,
            "bez overenia sa nečíta ani nepíše"
        );
        priprav_koren(&d, true).unwrap();
        assert_eq!(fs::read_to_string(k.join("CITAJ.TXT")).unwrap(), CITAJ_ORCHIDEA);
        assert_eq!(fs::read_to_string(k.join("VERZIA.TXT")).unwrap(), "1\r\n");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn slot_kodovanie() {
        let s = zakoduj_slot(7, b"abc");
        assert_eq!(rozober_slot(&s, NAJVIAC_UDAJOV), Some((7, b"abc".to_vec())));
        assert_eq!(rozober_slot(&zakoduj_slot(1, b""), NAJVIAC_UDAJOV), Some((1, Vec::new())));
        // poškodenie: každý bajt, skrátenie, predĺženie, cudzí súbor
        for i in 0..s.len() {
            let mut z = s.clone();
            z[i] ^= 0x40;
            assert_eq!(rozober_slot(&z, NAJVIAC_UDAJOV), None, "bajt {i}");
        }
        assert_eq!(rozober_slot(&s[..s.len() - 1], NAJVIAC_UDAJOV), None);
        let mut dlhy = s.clone();
        dlhy.push(0);
        assert_eq!(rozober_slot(&dlhy, NAJVIAC_UDAJOV), None);
        assert_eq!(rozober_slot(b"{\"access_token\":\"x\"}", NAJVIAC_UDAJOV), None);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926, "CRC-32 kontrolná hodnota");
    }

    #[test]
    fn dva_sloty_a_vypadok() {
        let d = docasny("sloty");
        fs::create_dir_all(&d).unwrap();
        assert_eq!(citaj_slot(&d, "x").unwrap(), None);
        assert_eq!(zapis_slot(&d, "x", b"A").unwrap(), 1);
        assert_eq!(zapis_slot(&d, "x", b"B").unwrap(), 2);
        assert_eq!(zapis_slot(&d, "x", b"C").unwrap(), 3);
        assert_eq!(citaj_slot(&d, "x").unwrap().as_deref(), Some(&b"C"[..]));
        // C je v slote 1 (1 → 2 → 1), B v slote 2
        assert_eq!(citaj_jeden(&cesta_slotu(&d, "x", 1)), Some(3));
        assert_eq!(citaj_jeden(&cesta_slotu(&d, "x", 2)), Some(2));
        // výpadok počas zápisu D (do slotu 2): neúplný → ostane C
        let s = zakoduj_slot(4, b"D");
        fs::write(cesta_slotu(&d, "x", 2), &s[..s.len() - 3]).unwrap();
        assert_eq!(citaj_slot(&d, "x").unwrap().as_deref(), Some(&b"C"[..]));
        // ďalší zápis ide do poškodeného slotu 2, nie cez platné C
        assert_eq!(zapis_slot(&d, "x", b"E").unwrap(), 4);
        assert_eq!(citaj_jeden(&cesta_slotu(&d, "x", 1)), Some(3));
        assert_eq!(citaj_slot(&d, "x").unwrap().as_deref(), Some(&b"E"[..]));
        // oba poškodené → nič (nové párovanie), zápis začne odznova
        fs::write(cesta_slotu(&d, "x", 1), b"zle").unwrap();
        fs::write(cesta_slotu(&d, "x", 2), b"zle").unwrap();
        assert_eq!(citaj_slot(&d, "x").unwrap(), None);
        assert_eq!(zapis_slot(&d, "x", b"F").unwrap(), 1);
        assert_eq!(citaj_slot(&d, "x").unwrap().as_deref(), Some(&b"F"[..]));
        // zmazanie: značka v oboch slotoch, staré sa neobjaví ani keď druhý zápis „nestihne“
        zapis_slot(&d, "x", b"G").unwrap();
        zmaz_slot(&d, "x").unwrap();
        assert_eq!(citaj_slot(&d, "x").unwrap(), None);
        assert!(
            citaj_jeden(&cesta_slotu(&d, "x", 1)).is_some()
                && citaj_jeden(&cesta_slotu(&d, "x", 2)).is_some()
        );
        zapis_slot(&d, "x", b"H").unwrap();
        assert_eq!(citaj_slot(&d, "x").unwrap().as_deref(), Some(&b"H"[..]));
        // priveľa údajov
        assert!(zapis_slot(&d, "x", &vec![0u8; NAJVIAC_UDAJOV + 1]).is_err());
        // práva súborov 0600
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(cesta_slotu(&d, "x", 1)).unwrap().permissions().mode() & 0o777, 0o600);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn tokeny_a_server_v_priecinku() {
        let d = docasny("tokeny");
        let m = Priecinok(d.join("S3"));
        let mut k = TokenyNaKarte::nove(m.clone());
        assert_eq!(k.nacitaj().unwrap(), None);
        assert_eq!(stav(&m), "S3: server zadaný nie · spárované nie · sieť nezmeraná");
        let t = Tokeny {
            pristupovy: "a".into(),
            obnovovaci: "b".into(),
            plati_s: Some(900),
            zariadenie: Some("z".into()),
            druh: None,
            obnova_odoslana: true,
            generacia: 0,
        };
        k.uloz(&t).unwrap();
        assert_eq!(k.nacitaj().unwrap(), Some(t.clone()));
        // obsah súboru nevypisuje Debug miesta ani stav
        assert!(!format!("{k:?}").contains("\"b\""));
        uloz_adresu_servera(&m, "  https://server.domov:8443/  ").unwrap();
        assert_eq!(adresa_servera(&m).unwrap().as_deref(), Some("https://server.domov:8443/"));
        assert_eq!(stav(&m), "S3: server zadaný áno · spárované áno · sieť nezmeraná");
        assert!(uloz_adresu_servera(&m, "").is_err());
        k.zmaz().unwrap();
        assert_eq!(k.nacitaj().unwrap(), None);
        zabudni(&m).unwrap();
        assert_eq!(adresa_servera(&m).unwrap(), None);
        // slot s cudzím JSON → chyba, nie tichý pád
        zapis_slot(&d.join("S3"), TOKENY, b"{\"nic\":1}").unwrap();
        assert!(k.nacitaj().is_err());
        let _ = fs::remove_dir_all(&d);
    }

    fn dekoder(ovladac: &str, formaty: &[(u32, Option<(u32, u32)>)]) -> sklenik_v4l2::Dekoder {
        sklenik_v4l2::Dekoder {
            cesta: "/dev/video10".into(),
            ovladac: ovladac.into(),
            karta: String::new(),
            formaty: formaty
                .iter()
                .map(|&(fourcc, max)| sklenik_v4l2::FormatDekodera { fourcc, popis: String::new(), max })
                .collect(),
        }
    }

    #[test]
    fn profil_podla_dosky() {
        assert_eq!(trieda_dosky(Some("BCM2837B0")), TriedaDosky::Rpi3);
        assert_eq!(trieda_dosky(Some("BCM2711")), TriedaDosky::Rpi4);
        assert_eq!(trieda_dosky(Some("BCM2712 D0")), TriedaDosky::Rpi5);
        assert_eq!(trieda_dosky(Some("Amlogic S905X3")), TriedaDosky::S905x3);
        assert_eq!(trieda_dosky(Some("Amlogic SM1")), TriedaDosky::S905x3);
        assert_eq!(trieda_dosky(None), TriedaDosky::Ina);
        let v = |s: &lyra_s3::Schopnosti| {
            s.video
                .iter()
                .map(|x| (x.kodek.clone(), x.max_sirka, x.max_vyska, x.max_bitova_hlbka))
                .collect::<Vec<_>>()
        };
        // RPi 3 B+ s bcm2835-codec (H.264 do 1920×1920): dnes len H.264 1080p hardvérom (prehrávač nemá SW HEVC)
        let rpi = dekoder("bcm2835-codec", &[(sklenik_v4l2::H264, Some((1920, 1920)))]);
        let (s, t) = profil_s(TriedaDosky::Rpi3, Some(&rpi), Softver::ZIADNY, Some(40_000_000));
        assert_eq!(v(&s), [("h264".into(), 1920, 1080, 8)]);
        assert_eq!(s.max_bitrate, Some(40_000_000));
        assert!(
            t.contains("h264 1920×1080 8 b (hardvér bcm2835-codec; zmerané") && t.contains("hevc nie"),
            "{t}"
        );
        assert!(t.contains("tok 40.0 Mb/s") || t.contains("tok 40,0 Mb/s"), "{t}");
        // to isté pre RPi 400 (05) po novom jadre – rozhoduje dekodér zistený za behu, nie doska
        assert_eq!(
            v(&profil_s(TriedaDosky::Rpi4, Some(&rpi), Softver::ZIADNY, None).0),
            [("h264".into(), 1920, 1080, 8)]
        );
        // D zapne softvérový HEVC → HEVC podľa dosky pred H.264
        let (s, t) = profil_s(TriedaDosky::Rpi3, Some(&rpi), Softver::OBA, None);
        assert_eq!(v(&s), [("hevc".into(), 1920, 1080, 8), ("h264".into(), 1920, 1080, 8)]);
        assert!(t.contains("hevc 1920×1080 8 b (náš softvér; zmerané"), "{t}");
        // bez dekodéra V4L2 (staré jadro) → bez videa, zrozumiteľný text
        let (s, t) = profil_s(TriedaDosky::Rpi4, None, Softver::ZIADNY, None);
        assert!(s.video.is_empty());
        assert!(
            t.contains("video žiadne – táto krabička zatiaľ nevie prehrávať video")
                && t.contains("tok bez obmedzenia"),
            "{t}"
        );
        // H61: 06 RPi 5 nemá hardvér H.264 ani HEVC (klient V4L2 nič nenájde) – oba softvérom, H.264 do 1080p 8 b
        let (s, t) = profil_s(TriedaDosky::Rpi5, None, Softver::OBA, None);
        assert_eq!(v(&s), [("hevc".into(), 1920, 1080, 10), ("h264".into(), 1920, 1080, 8)]);
        assert!(t.contains("h264 1920×1080 8 b (náš softvér; hypotéza"), "{t}");
        assert!(!t.contains("žiadne") && !t.contains("hevc nie"), "{t}");
        assert_eq!(
            v(&profil_s(TriedaDosky::Rpi5, None, Softver { hevc: true, h264: false }, None).0),
            [("hevc".into(), 1920, 1080, 10)]
        );
        assert_eq!(
            v(&profil_s(TriedaDosky::Ina, None, Softver::OBA, None).0),
            [("hevc".into(), 1280, 720, 8), ("h264".into(), 1280, 720, 8)]
        );
        // H61: hardvér H.264 má prednosť (bcm2835-codec, aj s menším maximom) – softvérový H.264 sa nepridá
        assert_eq!(
            v(&profil_s(TriedaDosky::Rpi4, Some(&rpi), Softver::OBA, None).0),
            [("hevc".into(), 1920, 1080, 10), ("h264".into(), 1920, 1080, 8)]
        );
        assert!(
            profil_s(TriedaDosky::Rpi4, Some(&rpi), Softver::OBA, None)
                .1
                .contains("h264 1920×1080 8 b (hardvér")
        );
        // prehrávač tejto verzie má oba (H50, H61)
        assert_eq!(Softver::PREHRAVAC, Softver::OBA);
        // dekodér s menším maximom obmedzí rozmery
        let maly = dekoder("x", &[(sklenik_v4l2::H264, Some((1280, 720)))]);
        assert_eq!(
            v(&profil_s(TriedaDosky::S905x3, Some(&maly), Softver::ZIADNY, None).0),
            [("h264".into(), 1280, 720, 8)]
        );
        // S905X3 (meson-vdec): H.264 a HEVC hardvérom, HEVC len 8 b a 1080p (vlastný kodek jadra); so SW HEVC
        // ostáva hardvér (chladnejší)
        let meson =
            dekoder("meson-vdec", &[(sklenik_v4l2::H264, None), (sklenik_v4l2::HEVC, Some((3840, 2160)))]);
        for sw in [Softver::ZIADNY, Softver::OBA] {
            let (s, t) = profil_s(TriedaDosky::S905x3, Some(&meson), sw, None);
            assert_eq!(v(&s), [("h264".into(), 1920, 1080, 8), ("hevc".into(), 1920, 1080, 8)]);
            assert!(t.contains("hevc 1920×1080 8 b (hardvér meson-vdec; hypotéza"), "{t}");
        }
        // nikde 4K, HDR ani Dolby Vision; zvuk s AAC (aj HE-AAC), priechod prázdny
        for tr in
            [TriedaDosky::Rpi3, TriedaDosky::Rpi4, TriedaDosky::Rpi5, TriedaDosky::S905x3, TriedaDosky::Ina]
        {
            let (s, t) = profil_s(tr, Some(&meson), Softver::OBA, None);
            assert!(
                s.video.iter().all(|x| x.max_sirka <= 1920 && x.hdr.is_empty() && x.dv_profily.is_empty())
            );
            assert_eq!(s.zvuk.iter().find(|z| z.kodek == "aac").map(|z| z.max_kanalov), Some(8));
            assert!(t.contains("AAC aj HE-AAC"), "{t}");
            assert!(s.priechod_zvuku.is_empty());
            assert_eq!(s.zvuk.iter().find(|z| z.kodek == "ac3").map(|z| z.max_kanalov), Some(6));
            assert!(s.priamo && s.hls);
        }
        // jedno miesto s prehrávačom: čo dekodér neponúka, prehrávač ani profil nehlási
        assert_eq!(crate::prehravac::hardverove_kodeky(Some(&rpi)), [sklenik_v4l2::H264]);
        assert_eq!(crate::prehravac::hardverove_kodeky(None), Vec::<u32>::new());
    }

    /// Adresa servera ako ju dá obrazovka C (typ bez verejného konštruktora – text sa nedá vypísať).
    fn adresa(text: &str) -> orchidea_tv::s3::AdresaServera {
        use orchidea_tv::Kluc;
        use orchidea_tv::s3::{AkciaS3, UdalostAdresy};
        let mut o = orchidea_tv::s3::ObrazovkaAdresy::nova(stupnica(), Some(""));
        for c in text.chars() {
            o.udalost(UdalostAdresy::Kluc(Kluc::Znak(c)));
        }
        match o.udalost(UdalostAdresy::Kluc(Kluc::Ok)) {
            AkciaS3::Adresa(a) => a,
            x => panic!("{x:?}"),
        }
    }

    fn stupnica() -> orchidea_vzhlad::miery::StupnicaTv {
        orchidea_vzhlad::miery::StupnicaTv::pre(&orchidea_vzhlad::miery::MeraniaObrazovky::z_edid(
            110,
            62,
            orchidea_vzhlad::miery::VelkostPisma::Bezne,
        ))
    }

    #[test]
    fn vstup_znakov_pre_adresu() {
        use orchidea_tv::Kluc::{self, Zmaz, Znak};
        let t0 = Instant::now();
        let ms = |x: u64| t0 + Duration::from_millis(x);
        let mut z = VstupZnakov::default();
        // 1 → '1', znova do 1 s → zmaž a '.', potom ':' ; po 1 s nová '1'
        assert_eq!(z.cislica(1, ms(0)), vec![Znak('1')]);
        assert_eq!(z.cislica(1, ms(400)), vec![Zmaz, Znak('.')]);
        assert_eq!(z.cislica(1, ms(800)), vec![Zmaz, Znak(':')]);
        assert_eq!(z.cislica(1, ms(2000)), vec![Znak('1')]);
        // 2 2 → 'a'; iná číslica hneď → nový znak; 0 vždy nula (bez zmazania)
        assert_eq!(z.cislica(2, ms(2100)), vec![Znak('2')]);
        assert_eq!(z.cislica(2, ms(2200)), vec![Zmaz, Znak('a')]);
        assert_eq!(z.cislica(3, ms(2300)), vec![Znak('3')]);
        assert_eq!(z.cislica(0, ms(2400)), vec![Znak('0')]);
        assert_eq!(z.cislica(0, ms(2500)), vec![Znak('0')]);
        // USB klávesnica: písmená, číslice, Shift + ; = ':', / . - ; Backspace, Enter; Shift len pre jeden kláves
        let mut z = VstupZnakov::default();
        let napis = |z: &mut VstupZnakov, kody: &[u16]| -> Vec<Kluc> {
            kody.iter().filter_map(|&k| z.klaves(k)).collect()
        };
        // h t t p s Shift+; / / 1 0 . 0 KP. 5 Shift+; 8 0 9 6
        let v =
            napis(&mut z, &[35, 20, 20, 25, 31, 42, 39, 53, 53, 2, 11, 52, 11, 83, 6, 54, 39, 9, 11, 10, 7]);
        let text: String = v.iter().map(|k| if let Znak(c) = k { *c } else { '?' }).collect();
        assert_eq!(text, "https://10.0.5:8096");
        assert_eq!(napis(&mut z, &[39]), vec![], "bez Shift ';' adresa nepotrebuje – tabuľka R424 ho nemá");
        assert_eq!(napis(&mut z, &[14, 28, 1]), vec![Zmaz, Kluc::Ok, Kluc::Spat]);
        // H41: Home / End ako v `ovladac::z_klavesu`; Domov = Windows a Home Page
        assert_eq!(
            napis(&mut z, &[102, 107, 125, 126, 172]),
            vec![Kluc::Zaciatok, Kluc::Koniec, Kluc::Domov, Kluc::Domov, Kluc::Domov]
        );
        assert_eq!(
            napis(&mut z, &[42, 30, 30]),
            vec![Znak('A'), Znak('a')],
            "Shift platí len pre jeden kláves"
        );
    }

    /// Telo, ktoré pri každom čítaní posunie umelé hodiny podľa toku (b/s).
    struct PomaleTelo {
        zostava: u64,
        tok_bps: u64,
        hodiny: std::sync::Arc<std::sync::atomic::AtomicU64>,
    }

    impl Read for PomaleTelo {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = (buf.len() as u64).min(self.zostava).min(64 * 1024) as usize;
            self.zostava -= n as u64;
            let ns = n as u64 * 8 * 1_000_000_000 / self.tok_bps;
            self.hodiny.fetch_add(ns, std::sync::atomic::Ordering::Relaxed);
            buf[..n].fill(0x5A);
            Ok(n)
        }
    }

    fn zmeraj(dlzka: u64, tok_bps: u64) -> Result<MeranieSiete, String> {
        let hodiny = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let t0 = Instant::now();
        let h = hodiny.clone();
        let mut teraz = move || t0 + Duration::from_nanos(h.load(std::sync::atomic::Ordering::Relaxed));
        zmeraj_citanie(&mut PomaleTelo { zostava: dlzka, tok_bps, hodiny }, &mut teraz)
    }

    #[test]
    fn meranie_siete() {
        // 40 Mb/s: číta sa 16 MiB, ráta sa 15 MiB po zahriatí
        let m = zmeraj(1 << 30, 40_000_000).unwrap();
        assert_eq!(m.bajtov, 15 << 20);
        assert!(m.tok_bps().abs_diff(40_000_000) < 10_000, "{}", m.tok_bps());
        // 4 Mb/s: po 10 s koniec (≈ 5 MB), stále platné
        let m = zmeraj(1 << 30, 4_000_000).unwrap();
        assert!(m.trvanie <= MERANIE_NAJDLHSIE && m.tok_bps().abs_diff(4_000_000) < 10_000, "{m:?}");
        // 0,5 Mb/s: za 10 s ani zahriatie – ráta sa od otvorenia
        let m = zmeraj(1 << 30, 500_000).unwrap();
        assert!(m.tok_bps().abs_diff(500_000) < 10_000, "{m:?}");
        // krátky súbor → meranie nie
        assert!(zmeraj(2 << 20, 40_000_000).unwrap_err().contains("málo údajov"));
        // max_bitrate: 70 % z najmenšieho, nadol na 0,1 Mb/s, strop
        assert_eq!(max_bitrate_z(&[], None), None);
        assert_eq!(max_bitrate_z(&[], Some(20_000_000)), Some(20_000_000));
        assert_eq!(max_bitrate_z(&[47_890_000, 33_333_333], None), Some(23_300_000));
        assert_eq!(max_bitrate_z(&[47_890_000, 33_333_333], Some(20_000_000)), Some(20_000_000));
        assert_eq!(mb_s(23_350_000), "23,3 Mb/s");
    }

    #[test]
    fn odhad_toku_pocas_prehravania() {
        let t0 = Instant::now();
        let s = |ms: u64| t0 + Duration::from_millis(ms);
        let mut o = OdhadToku::default();
        // 10 MB/s = 80 Mb/s; vzorky každých 100 ms; od 1,5 s fronta plná (čítačka spí) – nerátané
        let mut b = 0u64;
        for i in 0..=30 {
            let volne = i < 15;
            if volne {
                b = i * 1_000_000;
            }
            o.vzorka(s(i * 100), b, volne);
        }
        let m = o.vysledok().unwrap();
        // rátané od vzorky s ≥ 1 MiB (i = 2) po i = 14 → 12 úsekov po 100 ms
        assert_eq!((m.bajtov, m.trvanie), (12_000_000, Duration::from_millis(1200)));
        assert_eq!(m.tok_bps(), 80_000_000);
        // málo údajov → nič
        let mut o = OdhadToku::default();
        o.vzorka(s(0), 0, true);
        o.vzorka(s(100), 1_500_000, true);
        assert_eq!(o.vysledok(), None);
    }

    #[test]
    fn merania_na_karte() {
        let d = docasny("siet");
        let m = Priecinok(d.clone());
        assert_eq!(merania(&m).unwrap(), Vec::<u64>::new());
        assert_eq!(max_bitrate(&m, None), None);
        for mb in [10u64, 20, 30, 40] {
            uloz_meranie(&m, &MeranieSiete { bajtov: mb * 125_000, trvanie: Duration::from_secs(1) })
                .unwrap();
        }
        assert_eq!(merania(&m).unwrap(), vec![20_000_000, 30_000_000, 40_000_000]);
        assert_eq!(max_bitrate(&m, Some(12_000_000)), Some(12_000_000));
        assert_eq!(max_bitrate(&m, None), Some(14_000_000));
        let _ = fs::remove_dir_all(&d);
    }

    /// Požiadavky skúšobného servera: (metóda, cesta, telo).
    type Ziadosti = std::sync::Arc<std::sync::Mutex<Vec<(String, String, String)>>>;

    /// Skúšobný server v pamäti: zapisuje požiadavky a odpovedá podľa cesty.
    struct Server {
        ziadosti: Ziadosti,
        obrazok: Vec<u8>,
    }

    impl lyra_s3::Prenos for Server {
        fn posli(
            &mut self,
            metoda: orchidea_siet::http::Metoda,
            url: &orchidea_siet::http::Url,
            _: &[(&str, &str)],
            telo: Option<&[u8]>,
        ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
            let telo = String::from_utf8_lossy(telo.unwrap_or(&[])).into_owned();
            self.ziadosti.lock().unwrap().push((format!("{metoda:?}"), url.cesta.clone(), telo));
            let (typ, data) = if url.cesta.starts_with("/api/v1/images/") {
                ("image/png", self.obrazok.clone())
            } else {
                ("application/json", b"{}".to_vec())
            };
            Ok(lyra_s3::Odpoved {
                hlavicka: orchidea_siet::http::Hlavicka {
                    stav: 200,
                    dovod: "OK".into(),
                    polia: vec![("content-type".into(), typ.into())],
                },
                telo: Box::new(io::Cursor::new(data)),
            })
        }
    }

    fn klient_s3(zariadenie: &str, obrazok: Vec<u8>) -> (lyra_s3::Klient, Ziadosti) {
        let ziadosti = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let t = Tokeny {
            pristupovy: "p".into(),
            obnovovaci: "o".into(),
            plati_s: Some(3600),
            zariadenie: Some(zariadenie.into()),
            druh: Some("Bearer".into()),
            obnova_odoslana: false,
            generacia: 0,
        };
        let k = lyra_s3::Klient::novy(
            "http://10.0.0.5:8096",
            Box::new(Server { ziadosti: ziadosti.clone(), obrazok }),
            Box::new(lyra_s3::PametTokenov::s_tokenmi(t)),
        )
        .unwrap();
        (k, ziadosti)
    }

    /// Skúšobný server pre zadanie adresy a Prehrať (6. 12. 2026): `http://10.0.0.5:8096/health` presmeruje (308)
    /// na `https://kniznica.example/s3/health`; plán podľa uloženého profilu – H.264 a AAC v profile → priamo,
    /// zvuk AAC kópiou (bez prekódovania), inak „unsupported“ (server video neprekóduje).
    struct ServerPresmerovania {
        profil: std::sync::Arc<std::sync::Mutex<String>>,
    }

    impl lyra_s3::Prenos for ServerPresmerovania {
        fn posli(
            &mut self,
            _: orchidea_siet::http::Metoda,
            url: &orchidea_siet::http::Url,
            _: &[(&str, &str)],
            telo: Option<&[u8]>,
        ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
            let t = String::from_utf8_lossy(telo.unwrap_or(&[])).into_owned();
            let mut polia = vec![("content-type".to_string(), "application/json".to_string())];
            let (stav, data): (u16, String) = match (url.hostitel.as_str(), url.cesta.as_str()) {
                ("10.0.0.5", "/health") => {
                    polia.push(("location".into(), "https://kniznica.example/s3/health".into()));
                    (308, String::new())
                }
                ("kniznica.example", "/s3/health") | ("media.example", "/health") => {
                    (200, "{\"status\":\"ok\"}".into())
                }
                ("media.example", "/web/health") => {
                    polia[0].1 = "text/html; charset=utf-8".into();
                    (200, "<html></html>".into())
                }
                ("kniznica.example", "/s3/api/v1/devices/zar-1/capabilities") => {
                    *self.profil.lock().unwrap() = t;
                    (204, String::new())
                }
                ("kniznica.example", "/s3/api/v1/playback/plan") => {
                    let p = self.profil.lock().unwrap().clone();
                    if p.contains("\"h264\"") && p.contains("\"aac\"") {
                        (
                            200,
                            r#"{"method":"direct","url":"/s3/api/v1/stream/f?sig=a","container":"mp4",
                            "video":{"codec":"h264","width":1920,"height":1080},
                            "audio":{"mode":"copy","output_codec":"aac","channels":2}}"#
                                .into(),
                        )
                    } else {
                        (200, r#"{"method":"unsupported","url":null,"reasons":["video_codec"]}"#.into())
                    }
                }
                _ => (404, String::new()),
            };
            Ok(lyra_s3::Odpoved {
                hlavicka: orchidea_siet::http::Hlavicka { stav, dovod: String::new(), polia },
                telo: Box::new(std::io::Cursor::new(data.into_bytes())),
            })
        }
    }

    #[test]
    fn druh_chyby_siete() {
        use orchidea_siet::dns::ChybaPrekladu as P;
        use orchidea_siet::http::Chyba as H;
        use orchidea_siet::tls::Chyba as T;
        let siet = |c: H| druh_chyby(&lyra_s3::Chyba::Siet { chyba: c, odoslane: false });
        let io = |k: io::ErrorKind, t: &str| io::Error::new(k, t.to_string());
        assert!(
            siet(H::Preklad(P::Zlyhanie("meno .local nepreložené (mDNS bez odpovede)".into())))
                .contains(".local")
        );
        assert!(
            siet(H::Preklad(P::Zlyhanie("failed to lookup address information".into()))).starts_with("DNS")
        );
        // H52: dočasne / trvalo (musl EAI_AGAIN a EAI_NONAME) – bez mena servera
        assert_eq!(
            siet(H::Preklad(P::Zlyhanie("failed to lookup address information: Try again".into()))),
            DNS_DOCASNE
        );
        assert_eq!(
            siet(H::Preklad(P::Zlyhanie(
                "failed to lookup address information: Name does not resolve".into()
            ))),
            DNS_TRVALO
        );
        assert_eq!(siet(H::Preklad(P::Neexistuje("s3.test".into()))), DNS_TRVALO);
        assert_eq!(
            siet(H::Spojenie(io(io::ErrorKind::Other, "failed to lookup address information: Try again"))),
            DNS_DOCASNE
        );
        assert!(!DNS_DOCASNE.contains("s3.test") && !DNS_TRVALO.contains("s3.test"));
        assert!(
            siet(H::Spojenie(io(io::ErrorKind::Other, "failed to lookup address information: x")))
                .starts_with("DNS")
        );
        assert!(
            siet(H::Spojenie(io(io::ErrorKind::ConnectionRefused, "x"))).starts_with("spojenie odmietnuté")
        );
        assert!(siet(H::Spojenie(io(io::ErrorKind::TimedOut, "x"))).starts_with("čas vypršal"));
        assert_eq!(siet(H::Spojenie(io(io::ErrorKind::HostUnreachable, "x"))), "sieť nedostupná");
        assert!(siet(H::Tls(T::Spojenie(io(io::ErrorKind::ConnectionReset, "x")))).contains("prerušené"));
        assert!(
            siet(H::Tls(T::Overenie("chýba dôveryhodná autorita vydavateľa".into()))).contains("vydaný sebe")
        );
        assert!(
            siet(H::Tls(T::Overenie("certifikát servera: ešte neplatí (…)".into()))).contains("čas krabičky")
        );
        assert!(siet(H::Tls(T::Upozornenie(40))).starts_with("TLS"));
        assert!(siet(H::Zabezpecene("x".into())).contains("https:// na http://"));
        assert_eq!(siet(H::Poskodena("riadok")), "zlá odpoveď HTTP");
    }

    /// H52: prenos S3 opakuje len dočasné chyby – a len to, čo server ešte nedostal, alebo GET po prerušení.
    #[test]
    fn prenos_s3_opakuje_len_docasne() {
        use orchidea_siet::dns::ChybaPrekladu;
        use orchidea_siet::http::{Chyba as H, Metoda, Url};
        struct Falosny {
            chyby: Vec<lyra_s3::Chyba>,
            pokusov: usize,
        }
        impl lyra_s3::Prenos for Falosny {
            fn posli(
                &mut self,
                _: Metoda,
                _: &Url,
                _: &[(&str, &str)],
                _: Option<&[u8]>,
            ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
                self.pokusov += 1;
                if self.chyby.is_empty() {
                    return Ok(lyra_s3::Odpoved {
                        hlavicka: orchidea_siet::http::Hlavicka {
                            stav: 200,
                            dovod: String::new(),
                            polia: vec![],
                        },
                        telo: Box::new(std::io::Cursor::new(Vec::new())),
                    });
                }
                Err(self.chyby.remove(0))
            }
        }
        let url = Url::rozober("https://s3.test/api/v1/playback/plan").unwrap();
        let eai = |t: &str| lyra_s3::Chyba::Siet {
            chyba: H::Preklad(ChybaPrekladu::Zlyhanie(format!("failed to lookup address information: {t}"))),
            odoslane: false,
        };
        let io_chyba = |k: io::ErrorKind, odoslane: bool| lyra_s3::Chyba::Siet {
            chyba: H::Spojenie(io::Error::from(k)),
            odoslane,
        };
        let p = |chyby: Vec<lyra_s3::Chyba>| PrenosSOpakovanim {
            vnutri: Falosny { chyby, pokusov: 0 },
            spi: |_: std::time::Duration| {},
        };
        // plán (POST): spojenie raz odmietnuté (nič neodišlo) → druhý pokus prejde
        let mut x = p(vec![io_chyba(io::ErrorKind::ConnectionRefused, false)]);
        assert!(lyra_s3::Prenos::posli(&mut x, Metoda::Post, &url, &[], Some(b"{}")).is_ok());
        assert_eq!(x.vnutri.pokusov, 2);
        // preklad mena tu nie – dočasný aj trvalý už vyriešil prekladač s pamäťou procesu
        for t in ["Try again", "Name does not resolve"] {
            let mut x = p(vec![eai(t)]);
            assert!(lyra_s3::Prenos::posli(&mut x, Metoda::Post, &url, &[], None).is_err());
            assert_eq!(x.vnutri.pokusov, 1, "{t}");
        }
        // tri dočasné za sebou: chyba po 3 pokusoch (prvý a 2 opakovania)
        let mut x = p(vec![
            io_chyba(io::ErrorKind::ConnectionRefused, false),
            io_chyba(io::ErrorKind::HostUnreachable, false),
            io_chyba(io::ErrorKind::ConnectionReset, false),
        ]);
        assert!(lyra_s3::Prenos::posli(&mut x, Metoda::Get, &url, &[], None).is_err());
        assert_eq!(x.vnutri.pokusov, 3);
        // titulky a obrázky (GET) po spojení prerušenom pred odpoveďou áno; POST po odoslaní nie
        let mut x = p(vec![io_chyba(io::ErrorKind::ConnectionReset, true)]);
        assert!(lyra_s3::Prenos::posli(&mut x, Metoda::Get, &url, &[], None).is_ok());
        let mut x = p(vec![io_chyba(io::ErrorKind::ConnectionReset, true)]);
        assert!(lyra_s3::Prenos::posli(&mut x, Metoda::Post, &url, &[], None).is_err());
        assert_eq!(x.vnutri.pokusov, 1);
        // vypršané čakanie na odpoveď (server ešte pracuje) nie; vypršané nadviazanie spojenia áno
        let mut x = p(vec![io_chyba(io::ErrorKind::TimedOut, true)]);
        assert!(lyra_s3::Prenos::posli(&mut x, Metoda::Get, &url, &[], None).is_err());
        assert_eq!(x.vnutri.pokusov, 1);
        let mut x = p(vec![io_chyba(io::ErrorKind::TimedOut, false)]);
        assert!(lyra_s3::Prenos::posli(&mut x, Metoda::Get, &url, &[], None).is_ok());

        // H117: idempotentná žiadosť (GET, PUT priebehu) po mŕtvom spojení – „sieť nedostupná“ po nadviazaní
        // (denník 02 X96 8. 12. 20:22:33 a 20:29:15) – raz hneď na novom spojení, bez čakania
        let hned = |chyby: Vec<lyra_s3::Chyba>| PrenosSOpakovanim {
            vnutri: Falosny { chyby, pokusov: 0 },
            spi: |_: std::time::Duration| panic!("prvé opakovanie bez čakania"),
        };
        for (m, k) in [
            (Metoda::Get, io::ErrorKind::HostUnreachable),
            (Metoda::Put, io::ErrorKind::NetworkUnreachable),
            (Metoda::Put, io::ErrorKind::ConnectionReset),
        ] {
            let mut x = hned(vec![io_chyba(k, true)]);
            assert!(lyra_s3::Prenos::posli(&mut x, m, &url, &[], Some(b"{}")).is_ok(), "{m:?} {k:?}");
            assert_eq!(x.vnutri.pokusov, 2, "{m:?} {k:?}");
            assert_eq!(podrobnosti_siete(), None, "úspech zmaže podrobnosti");
        }
        // POST (plán, obnova tokenu) po odoslaní ďalej nie
        let mut x = hned(vec![io_chyba(io::ErrorKind::HostUnreachable, true)]);
        assert!(lyra_s3::Prenos::posli(&mut x, Metoda::Post, &url, &[], Some(b"{}")).is_err());
        assert_eq!(x.vnutri.pokusov, 1);
        // stále mŕtve: hneď, potom 2 opakovania s odstupom → presný druh do záznamu
        let e113 =
            || lyra_s3::Chyba::Siet { chyba: H::Spojenie(io::Error::from_raw_os_error(113)), odoslane: true };
        let mut x = p(vec![e113(), e113(), e113(), e113()]);
        assert!(lyra_s3::Prenos::posli(&mut x, Metoda::Get, &url, &[], None).is_err());
        assert_eq!(x.vnutri.pokusov, 4);
        let t = podrobnosti_siete().expect("podrobnosti");
        assert!(
            t.starts_with("EHOSTUNREACH (113), po nadviazaní spojenia, nové spojenie, pokusov 4, "),
            "{t}"
        );
        assert_eq!(podrobnosti_siete(), None, "číta sa raz");
        // pri nadväzovaní spojenia (nič neodišlo) – presný druh tiež
        let e =
            lyra_s3::Chyba::Siet { chyba: H::Spojenie(io::Error::from_raw_os_error(101)), odoslane: false };
        let b = orchidea_siet::bazen::PopisZlyhania { znova: false, opakovane: true, ms: 3 };
        assert_eq!(
            popis_chyby_siete(&e, Some(b), 3, 1500).unwrap(),
            "ENETUNREACH (101), pri nadväzovaní spojenia, mŕtve spojenie z bazéna – zopakované na novom, \
             pokusov 3, 1500 ms"
        );
        let b = orchidea_siet::bazen::PopisZlyhania { znova: true, opakovane: false, ms: 3 };
        let e = lyra_s3::Chyba::Siet {
            chyba: H::Spojenie(io::Error::from(io::ErrorKind::TimedOut)),
            odoslane: true,
        };
        assert_eq!(
            popis_chyby_siete(&e, Some(b), 1, 30_000).unwrap(),
            "TimedOut, po nadviazaní spojenia, spojenie z bazéna, pokusov 1, 30000 ms"
        );
        assert_eq!(popis_chyby_siete(&lyra_s3::Chyba::Nesparovane, None, 1, 0), None);
    }

    #[test]
    fn adresa_s_presmerovanim_a_plan_pre_03() {
        let profil_servera = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let p = profil_servera.clone();
        let mut novy = move |a: &str| -> Result<(lyra_s3::Klient, bool), &'static str> {
            let t = Tokeny {
                pristupovy: "p".into(),
                obnovovaci: "o".into(),
                plati_s: Some(3600),
                zariadenie: Some("zar-1".into()),
                druh: Some("Bearer".into()),
                obnova_odoslana: false,
                generacia: 0,
            };
            lyra_s3::Klient::novy(
                a,
                Box::new(ServerPresmerovania { profil: p.clone() }),
                Box::new(lyra_s3::PametTokenov::s_tokenmi(t)),
            )
            .map(|k| (k, a.starts_with("https://")))
            .map_err(|e| druh_chyby(&e))
        };
        // http://IP:port → 308 na https s cestou za sprostredkovateľom → uloží sa konečná adresa
        let mut zaznam = Vec::new();
        let (mut k, https, konecna) = over_server("http://10.0.0.5:8096", &mut novy, &mut zaznam).unwrap();
        assert!(https);
        assert_eq!(konecna, "https://kniznica.example/s3");
        assert!(zaznam.iter().any(|z| z.contains("HTTP 308, http → https")), "{zaznam:?}");
        assert!(zaznam.iter().all(|z| !z.contains("10.0.0.5") && !z.contains("kniznica")), "{zaznam:?}");
        // zlá cesta (404) bez ďalšej možnosti → druh HTTP 404
        let mut z2 = Vec::new();
        let e = over_server("https://kniznica.example/ine/", &mut novy, &mut z2).err().unwrap();
        assert_eq!(e.0, druh_http(404), "{z2:?}");
        assert!(z2.iter().any(|z| z.contains("skúšam koreň")), "{z2:?}");
        // adresa z prehliadača s /web/ – /health je tam stránka HTML → koreň servera
        let mut z3 = Vec::new();
        let (_, _, a3) = over_server("https://media.example/web/", &mut novy, &mut z3).unwrap();
        assert_eq!(a3, "https://media.example", "{z3:?}");
        // profil 03 (bcm2835-codec): H.264 + AAC → plán priamo, H.264, zvuk AAC kópiou → úloha prehrávača
        let d = docasny("presmerovanie");
        let m = Priecinok(d.clone());
        let rpi = dekoder("bcm2835-codec", &[(sklenik_v4l2::H264, Some((1920, 1088)))]);
        let (s, _) = profil_s(TriedaDosky::Rpi3, Some(&rpi), Softver::ZIADNY, None);
        assert_eq!(posli_profil(&mut k, &m, &s), Ok(true));
        let ps = profil_servera.lock().unwrap().clone();
        assert!(ps.contains("\"h264\"") && !ps.contains("\"hevc\"") && ps.contains("\"aac\""), "{ps}");
        let plan = k.plan(&lyra_s3::PlanZiadost { polozka: "film1".into(), ..Default::default() }).unwrap();
        assert_eq!(plan.metoda, lyra_s3::MetodaPrehravania::Priamo);
        assert_eq!(plan.video.as_ref().and_then(|v| v.kodek.as_deref()), Some("h264"));
        let z = plan.zvuk.as_ref().unwrap();
        assert_eq!((&z.rezim, z.kodek.as_deref()), (&lyra_s3::RezimZvuku::Kopia, Some("aac")));
        let url = k.adresa_planu(&plan).unwrap().unwrap().to_string();
        assert!(url.starts_with("https://kniznica.example/s3/api/v1/stream/f"), "{url}");
        let u = lyra_prud::UlohaS3::z_planu(&plan, &url).unwrap();
        assert!(!u.hls);
        // bez dekodéra (staré jadro na 05) → profil bez videa → server by dal „unsupported“
        let (s0, t0) = profil_s(TriedaDosky::Rpi4, None, Softver::ZIADNY, None);
        assert!(s0.video.is_empty() && t0.contains(BEZ_VIDEA), "{t0}");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn profil_len_pri_zmene() {
        let d = docasny("profil");
        let m = Priecinok(d.clone());
        let (s, _) = profil(TriedaDosky::Rpi3, None, max_bitrate(&m, strop_toku(TriedaDosky::Rpi3)));
        assert_eq!(s.max_bitrate, Some(20_000_000), "bez merania strop dosky");
        let (mut k, z) = klient_s3("zar-1", Vec::new());
        assert_eq!(posli_profil(&mut k, &m, &s), Ok(true));
        assert_eq!(posli_profil(&mut k, &m, &s), Ok(false), "ten istý profil sa znova neposiela");
        {
            let z = z.lock().unwrap();
            assert_eq!(z.len(), 1);
            assert_eq!((z[0].0.as_str(), z[0].1.as_str()), ("Put", "/api/v1/devices/zar-1/capabilities"));
            assert!(z[0].2.contains("\"max_bitrate\":20000000") && z[0].2.contains("\"aac\""), "{}", z[0].2);
        }
        // nové meranie siete → iný max_bitrate → odoslať
        uloz_meranie(&m, &MeranieSiete { bajtov: 2_000_000, trvanie: Duration::from_secs(1) }).unwrap();
        let (s2, _) = profil(TriedaDosky::Rpi3, None, max_bitrate(&m, strop_toku(TriedaDosky::Rpi3)));
        assert_eq!(s2.max_bitrate, Some(11_200_000));
        assert_eq!(posli_profil(&mut k, &m, &s2), Ok(true));
        // nové párovanie (iné zariadenie) → odoslať aj ten istý profil
        let (mut k2, z2) = klient_s3("zar-2", Vec::new());
        assert_eq!(posli_profil(&mut k2, &m, &s2), Ok(true));
        assert_eq!(z2.lock().unwrap()[0].1, "/api/v1/devices/zar-2/capabilities");
        // zabudnutý server → aj odtlačok preč
        zabudni(&m).unwrap();
        assert_eq!(posli_profil(&mut k2, &m, &s2), Ok(true));
        assert_eq!(strop_toku(TriedaDosky::S905x3), None);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn pamat_obrazkov_lru_a_strop() {
        let mut p = PamatObrazkov::default();
        assert_eq!(PamatObrazkov::kluc("/api/v1/images/p1?uid=u&sig=s", Some(160)), "/api/v1/images/p1#160");
        p.vloz("a".into(), vec![1; 100]);
        p.vloz("b".into(), vec![2; 100]);
        assert_eq!(p.najdi("a"), Some(&[1u8; 100][..]));
        p.vloz("velky".into(), vec![0; NAJVIAC_V_PAMATI + 1]);
        assert!(p.najdi("velky").is_none(), "originál sa nedáva do pamäte");
        // plná pamäť: von najstaršie použité („b“), „a“ bolo práve použité
        let kus = NAJVIAC_V_PAMATI;
        for i in 0..PAMAT_OBRAZKOV / kus {
            p.vloz(format!("k{i}"), vec![3; kus]);
        }
        assert!(p.bajtov <= PAMAT_OBRAZKOV);
        assert!(p.najdi("b").is_none());
    }

    #[test]
    fn dlazdica_z_karty_meno_a_ikona() {
        let d = docasny("dlazdica");
        let m = Priecinok(d.clone());
        assert_eq!(
            dlazdica_z_karty(&m).unwrap(),
            DlazdicaKarty::default(),
            "bez súborov – naše meno a ikona"
        );
        fs::write(d.join(SUBOR_MENA_DLAZDICE), "\u{feff}# poznámka\r\nMENO = Môj server\r\n").unwrap();
        fs::write(d.join("IKONA.JPG"), [0xFF, 0xD8, 0xFF]).unwrap();
        let k = dlazdica_z_karty(&m).unwrap();
        assert_eq!(k.meno.as_deref(), Some("Môj server"));
        assert_eq!(k.ikona.as_deref(), Some(&[0xFF, 0xD8, 0xFF][..]));
        assert_eq!(format!("{k:?}"), "DlazdicaKarty(meno true, ikona true)", "meno ani ikona do záznamu");
        assert_eq!(meno_dlazdice("meno=\n"), None);
        assert_eq!(meno_dlazdice(&format!("meno={}", "x".repeat(200))).map(|m| m.len()), Some(120));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn plagat_zo_servera() {
        let png = orchidea_pismo::Platno::nove(400, 600, 0x33_66_99).png();
        let (mut k, z) = klient_s3("zar-1", png);
        let p = stiahni_plagat(&mut k, "/api/v1/images/p1?uid=u&sig=s", 200, false).unwrap();
        assert_eq!((p.w, p.h), (200, 300));
        assert!(p.body.iter().all(|&b| b == 0x33_66_99));
        // originál – bez `w`
        assert_eq!(z.lock().unwrap()[0].1, "/api/v1/images/p1?uid=u&sig=s");
        // 6. 12.: zmenšený náhľad servera – šírka nahor na krok 40
        stiahni_plagat(&mut k, "/api/v1/images/p1?uid=u&sig=s", 134, true).unwrap();
        assert_eq!(z.lock().unwrap()[1].1, "/api/v1/images/p1?uid=u&sig=s&w=160");
        // žiadosť domova C: karta 200 bodov, výstup 1280 × 720 → 134 pixelov
        let z = orchidea_tv::s3::ZiadostObrazka {
            id: "x1".into(),
            odkaz: "/api/v1/images/p1".into(),
            sirka: 200,
        };
        let p = plagat_pre_ziadost(&mut k, &z, 1280.0 / 1920.0, false).unwrap();
        assert_eq!((p.w, p.h), (134, 201));
        let (mut k, _) = klient_s3("zar-1", b"RIFF\0\0\0\0WEBPVP8 ".to_vec());
        let e = stiahni_plagat(&mut k, "/api/v1/images/p2", 200, true).unwrap_err();
        assert!(e.contains("nedá dekódovať") && !e.contains("10.0.0.5"), "{e}");
        // stratový WebP (náhľad servera) dekóduje náš `formaty`
        let webp = include_bytes!("../../../formaty/tests/data/stratovy_q80.webp").to_vec();
        let (mut k, _) = klient_s3("zar-1", webp);
        let p = stiahni_plagat(&mut k, "/api/v1/images/p3", 40, true).unwrap();
        assert_eq!(p.w, 40);
    }

    /// Skúšobný server pre vlákno S3: párovanie (prvá otázka „pending“, druhá tokeny), profil, domov, obrázok.
    struct ServerVlakna {
        otazok: std::sync::Arc<std::sync::atomic::AtomicU32>,
        log: Ziadosti,
    }

    impl lyra_s3::Prenos for ServerVlakna {
        fn posli(
            &mut self,
            metoda: orchidea_siet::http::Metoda,
            url: &orchidea_siet::http::Url,
            _: &[(&str, &str)],
            telo: Option<&[u8]>,
        ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
            let t = String::from_utf8_lossy(telo.unwrap_or(&[])).into_owned();
            self.log.lock().unwrap().push((format!("{metoda:?}"), url.cesta.clone(), t.clone()));
            let (typ, data): (&str, Vec<u8>) = match url.cesta.as_str() {
                "/api/v1/auth/pair/start" => ("application/json", br#"{"code":"KOD-1","expires_in":600,"interval":1}"#.to_vec()),
                "/api/v1/auth/pair/poll" => {
                    if self.otazok.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                        ("application/json", br#"{"status":"pending"}"#.to_vec())
                    } else {
                        (
                            "application/json",
                            br#"{"access_token":"a1","expires_in":900,"refresh_token":"r1","device_id":"zar-7","token_type":"Bearer"}"#
                                .to_vec(),
                        )
                    }
                }
                "/api/v1/home" => (
                    "application/json",
                    br#"{"version":"1","blocks":[{"id":"b1","type":"row","layout":"poster","item_ids":["m1"]}],
                        "items":{"m1":{"id":"m1","kind":"movie","title":"Film","images":{"poster":"/api/v1/images/p1?sig=x"}}}}"#
                        .to_vec(),
                ),
                "/api/v1/me/track-preferences" => (
                    "application/json",
                    br#"{"audio_language":"en","subtitle_language":null}"#.to_vec(),
                ),
                "/api/v1/me/integrations/sl1/account" => (
                    "application/json",
                    br#"{"user_code":"AB12","verification_url":"https://s3.test/link","expires_in":600,"interval":1}"#
                        .to_vec(),
                ),
                "/api/v1/me/integrations/sl1/account/poll" => {
                    ("application/json", br#"{"state":"connected","account":"vlastnik"}"#.to_vec())
                }
                "/api/v1/me/integrations" => (
                    "application/json",
                    br#"[{"id":"sl1","title":"Sledovanie","account_link":true}]"#.to_vec(),
                ),
                // H95: žáner Drama – server nič nenájde (náhodný výber → hlásenie)
                c if c.starts_with("/api/v1/items?") && c.contains("genre=Drama") => {
                    ("application/json", br#"{"items":[],"next_cursor":null}"#.to_vec())
                }
                // H121: seriály (náhodný výber z menu – filmy aj seriály, každý druh zvlášť)
                c if c.starts_with("/api/v1/items?") && c.contains("kind=series") && c.contains("genre=Akcia") => (
                    "application/json",
                    br#"{"items":[{"id":"s9","kind":"series","title":"S","origin_country":["SK"]}],"next_cursor":null}"#
                        .to_vec(),
                ),
                c if c.starts_with("/api/v1/items?") => (
                    "application/json",
                    br#"{"items":[{"id":"k1","kind":"movie","title":"K","images":{"poster":"/api/v1/images/k1"}}],
                        "next_cursor":null}"#
                        .to_vec(),
                ),
                // H95: detail náhodného titulu
                "/api/v1/items/k1" => ("application/json", br#"{"id":"k1","kind":"movie","title":"K"}"#.to_vec()),
                "/api/v1/genres" => ("application/json", br#"[{"name":"Akcia"},"Drama"]"#.to_vec()),
                // R442: detail pre názov v OSD – film1 je film, e2 diel seriálu
                // H168 (kontrola H178 D2): film s tromi verziami – 4K HEVC 10 b (preferovaná), FHD HEVC 10 b, HD H.264
                // a FHD H.264 8 b, ktorú server odmietne
                "/api/v1/items/ver1" => (
                    "application/json",
                    br#"{"id":"ver1","kind":"movie","title":"Verzie","preferred_version_id":"v4k","versions":[
                      {"id":"v4k","resolution_class":"4k","streams":[{"index":0,"kind":"video","codec":"hevc",
                        "width":3840,"height":2160,"bit_depth":10}]},
                      {"id":"vfhd10","resolution_class":"1080p","streams":[{"index":0,"kind":"video","codec":"hevc",
                        "width":1920,"height":1080,"bit_depth":10}]},
                      {"id":"vfhd8","resolution_class":"1080p","streams":[{"index":0,"kind":"video","codec":"h264",
                        "width":1920,"height":1080,"bit_depth":8}]},
                      {"id":"vhd","resolution_class":"720p","streams":[{"index":0,"kind":"video","codec":"h264",
                        "width":1280,"height":720,"bit_depth":8}]}]}"#
                        .to_vec(),
                ),
                "/api/v1/items/film1" => (
                    "application/json",
                    br#"{"id":"film1","kind":"movie","title":"Film jeden","year":2019}"#.to_vec(),
                ),
                "/api/v1/items/e2" => (
                    "application/json",
                    r#"{"id":"e2","kind":"episode","title":"Druhý","series_title":"Seriál","season_number":1,
                        "episode_number":2}"#
                        .as_bytes()
                        .to_vec(),
                ),
                // R447: plán s vloženými a externými titulkami (vybrané externé)
                "/api/v1/playback/plan" if t.contains("\"sub1\"") => (
                    "application/json",
                    br#"{"method":"direct","url":"/api/v1/stream/s?sig=a","container":"mkv","subtitles":[
                        {"id":"st1","delivery":"embedded","language":"ces"},
                        {"id":"st2","delivery":"external","format":"webvtt","url":"/api/v1/subtitles/st2.vtt?sig=t",
                         "selected":true,"language":"slk"}]}"#
                        .to_vec(),
                ),
                c if c.starts_with("/api/v1/subtitles/st2.vtt") => {
                    ("text/vtt", b"WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nAhoj\n".to_vec())
                }
                "/api/v1/playback/plan" if t.contains("\"hls1\"") => (
                    "application/json",
                    br#"{"method":"remux","url":"/api/v1/hls/rel1/master.m3u8?uid=u1&exp=4102444800&sig=def",
                        "container":"mp4","duration_ms":6000,"stream_offset_ms":0,"session_id":"rel1","next_item_id":"e2"}"#
                        .to_vec(),
                ),
                // H117: poradie jazykov – HLS, zvuk podľa názvu položky, externé české a vložené PGS slovenské
                "/api/v1/playback/plan" if t.contains("\"por_") => {
                    let zvuk = if t.contains("\"por_cs\"") { "ces" } else { "eng" };
                    let vybrane = t.contains("\"por_cs\"");
                    let plan = format!(
                        r#"{{"method":"remux","url":"/api/v1/hls/rel3/master.m3u8?sig=x","container":"mp4",
                        "duration_ms":6000000,"session_id":"rel3","audio":{{"source_stream":1,"language":"{zvuk}"}},
                        "audio_options":[{{"stream":1,"language":"{zvuk}","playable":"direct"}}],"subtitles":[
                        {{"id":"emb_f_4","delivery":"embedded","format":"pgs","language":"slk"}},
                        {{"id":"ext_7","delivery":"external","format":"subrip","language":"cze","selected":{vybrane},
                         "url":"/api/v1/subtitles/e3.srt?sig=t"}}]}}"#
                    );
                    ("application/json", plan.into_bytes())
                }
                // H117: HLS s vloženými titulkami – textové so súborom servera, obrázkové PGS bez neho
                "/api/v1/playback/plan" if t.contains("\"hlstit\"") => (
                    "application/json",
                    br#"{"method":"remux","url":"/api/v1/hls/rel2/master.m3u8?sig=x","container":"mp4",
                        "duration_ms":6000000,"session_id":"rel2","subtitles":[
                        {"id":"emb_f_3","delivery":"embedded","format":"subrip","language":"ces",
                         "url":"/api/v1/subtitles/e3.srt?sig=t"},
                        {"id":"emb_f_4","delivery":"embedded","format":"pgs","language":"slk"}]}"#
                        .to_vec(),
                ),
                c if c.starts_with("/api/v1/subtitles/e3.srt") => {
                    ("text/plain", b"1\n00:00:01,000 --> 00:00:02,000\nAhoj\n".to_vec())
                }
                "/api/v1/playback/plan" if t.contains("\"ver1\"") && t.contains("\"vfhd8\"") => (
                    "application/json",
                    br#"{"method":"unsupported","url":null,"reasons":["container"]}"#.to_vec(),
                ),
                "/api/v1/playback/plan" if t.contains("\"ver1\"") => (
                    "application/json",
                    br#"{"method":"direct","url":"/api/v1/stream/v?sig=a","container":"mkv","duration_ms":9000000}"#
                        .to_vec(),
                ),
                // H168: priamy prúd s tromi zvukmi (cs priamo, fr priamo, en len prekladom) a titulkami
                "/api/v1/playback/plan" if t.contains("\"zv1\"") => (
                    "application/json",
                    br#"{"method":"direct","url":"/api/v1/stream/z?sig=a","container":"mkv","duration_ms":9000000,
                        "audio":{"source_stream":1,"language":"cze"},
                        "audio_options":[{"stream":1,"language":"cze","playable":"direct","codec":"ac3"},
                          {"stream":2,"language":"fre","playable":"direct","codec":"ac3"},
                          {"stream":3,"language":"eng","playable":"transcode","codec":"dts"}],
                        "subtitles":[{"id":"ext_7","delivery":"external","format":"subrip","language":"cze",
                          "url":"/api/v1/subtitles/e3.srt?sig=t"},
                          {"id":"emb_f_9","delivery":"embedded","format":"subrip","language":"fre"}]}"#
                        .to_vec(),
                ),
                // H193: priamy prúd s vloženými titulkami, ktoré server vie vytiahnuť (adresa) – vybrané
                "/api/v1/playback/plan" if t.contains("\"h193\"") => (
                    "application/json",
                    br#"{"method":"direct","url":"/api/v1/stream/h?sig=a","container":"mkv","duration_ms":9000000,
                        "audio":{"source_stream":1,"language":"eng"},
                        "audio_options":[{"stream":1,"language":"eng","playable":"direct","codec":"ac3"}],
                        "subtitles":[{"id":"emb_f_4","delivery":"embedded","format":"subrip","language":"cze",
                          "url":"/api/v1/subtitles/e4.srt?sig=t","selected":true}]}"#
                        .to_vec(),
                ),
                c if c.starts_with("/api/v1/subtitles/e4.srt") => {
                    ("text/plain", b"1\n00:00:01,000 --> 00:00:02,000\nAhoj\n".to_vec())
                }
                "/api/v1/playback/plan" if t.contains("\"zly\"") => (
                    "application/json",
                    br#"{"method":"unsupported","url":null,"reasons":["video_codec"]}"#.to_vec(),
                ),
                "/api/v1/playback/plan" => (
                    "application/json",
                    br#"{"method":"direct","url":"/api/v1/stream/x?uid=u1&exp=4102444800&sig=abc","container":"mkv",
                        "duration_ms":3000,"resume_ms":120000}"#
                        .to_vec(),
                ),
                c if c.starts_with("/api/v1/images/") => ("image/png", orchidea_pismo::Platno::nove(40, 60, 0x10_20_30).png()),
                _ => ("application/json", b"{}".to_vec()),
            };
            // H190 D5: starší server – zoznamy servera nemá (404), Moje zoznamy zo služby sledovania
            let stav = if url.cesta == "/api/v1/me/lists" { 404 } else { 200 };
            Ok(lyra_s3::Odpoved {
                hlavicka: orchidea_siet::http::Hlavicka {
                    stav,
                    dovod: "OK".into(),
                    polia: vec![("content-type".into(), typ.into())],
                },
                telo: Box::new(io::Cursor::new(data)),
            })
        }
    }

    /// H169: skúšobný server seriálov – sezóny a diely (`/items/{id}/children`), plán dielu priamo, plán seriálu
    /// 422 (seriál sa nedá prehrať ako celok – ako na 02 9. 12. 21:26–21:28 „plán – chyba (server)“).
    struct ServerSerialov {
        log: Ziadosti,
    }

    impl lyra_s3::Prenos for ServerSerialov {
        fn posli(
            &mut self,
            metoda: orchidea_siet::http::Metoda,
            url: &orchidea_siet::http::Url,
            _: &[(&str, &str)],
            telo: Option<&[u8]>,
        ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
            let t = String::from_utf8_lossy(telo.unwrap_or(&[])).into_owned();
            self.log.lock().unwrap().push((format!("{metoda:?}"), url.cesta.clone(), t.clone()));
            let diel = |id: &str, s: u32, d: u32, u: &str| {
                format!(
                    r#"{{"id":"{id}","kind":"episode","season_number":{s},"episode_number":{d},"user_data":{u}}}"#
                )
            };
            let sezona = |id: &str, s: u32, nepozretych: u32| {
                format!(
                    r#"{{"id":"{id}","kind":"season","season_number":{s},"user_data":{{"unwatched_count":{nepozretych}}}}}"#
                )
            };
            let pozrete = r#"{"watched":true}"#;
            let nic = r#"{}"#;
            let (stav, data): (u16, String) = match url.cesta.as_str() {
                // seriál A: špeciály, S2 (rozpozeraný D2), S1 celá pozretá – poradie od servera zmiešané
                "/api/v1/items/serA/children" => {
                    (200, format!("[{},{},{}]", sezona("a0", 0, 3), sezona("a2", 2, 2), sezona("a1", 1, 0)))
                }
                "/api/v1/items/a2/children" => (
                    200,
                    format!(
                        "[{},{},{}]",
                        diel("a2d3", 2, 3, nic),
                        diel("a2d1", 2, 1, pozrete),
                        diel("a2d2", 2, 2, r#"{"progress":0.4,"position_ms":600000}"#)
                    ),
                ),
                "/api/v1/items/a0/children" => (200, format!("[{}]", diel("a0d1", 0, 1, nic))),
                // seriál B: nič nepozreté – S1 D1
                "/api/v1/items/serB/children" => (200, format!("[{},{}]", sezona("b2", 2, 2), sezona("b1", 1, 2))),
                "/api/v1/items/b1/children" => {
                    (200, format!("[{},{}]", diel("b1d2", 1, 2, nic), diel("b1d1", 1, 1, nic)))
                }
                "/api/v1/items/b2/children" => (200, format!("[{}]", diel("b2d1", 2, 1, nic))),
                // seriál C: všetko pozreté – prvý diel od začiatku
                "/api/v1/items/serC/children" => (200, format!("[{},{}]", sezona("c1", 1, 0), sezona("c2", 2, 0))),
                "/api/v1/items/c1/children" => {
                    (200, format!("[{},{}]", diel("c1d2", 1, 2, pozrete), diel("c1d1", 1, 1, pozrete)))
                }
                "/api/v1/items/serB" => (200, r#"{"id":"serB","kind":"series","title":"B"}"#.into()),
                // H175 d2: seriál D – medzi deťmi film (nie sezóna), sezóna 1 chybná (500), sezóna 2 s dielom
                "/api/v1/items/serD/children" => (
                    200,
                    format!(
                        r#"[{{"id":"xfilm","kind":"movie"}},{},{}]"#,
                        sezona("d1", 1, 1),
                        sezona("d2", 2, 1)
                    ),
                ),
                "/api/v1/items/d1/children" => (500, r#"{"status":500,"code":"db_error"}"#.into()),
                "/api/v1/items/d2/children" => (200, format!("[{}]", diel("d2d1", 2, 1, nic))),
                // H175 D1: HLS film – zmena zvuku na 2 server odmietne (500); plán s pôvodnými stopami od polohy ide
                "/api/v1/playback/plan" if t.contains("\"hlsx\"") => {
                    if t.contains("\"audio_stream\":2") {
                        (500, r#"{"status":500,"code":"transcode_failed"}"#.into())
                    } else {
                        let rel = if t.contains("\"start_ms\":60000") { "relY" } else { "relX" };
                        (
                            200,
                            format!(
                                r#"{{"method":"remux","url":"/api/v1/hls/{rel}/master.m3u8?sig=x","container":"mp4",
                                "duration_ms":3000000,"session_id":"{rel}"}}"#
                            ),
                        )
                    }
                }
                // H169: diel s prekladom zvuku – server dá zvuk fre (prúd 1), poradie jazykov chce češtinu (prúd 2)
                "/api/v1/playback/plan" if t.contains("\"hlsfr\"") => {
                    let rel = if t.contains("\"audio_stream\":2") { "relB" } else { "relA" };
                    (
                        200,
                        format!(
                            r#"{{"method":"audio_transcode","url":"/api/v1/hls/{rel}/master.m3u8?sig=x","container":"mp4",
                            "duration_ms":3000000,"session_id":"{rel}","audio":{{"source_stream":1,"language":"fre"}},
                            "audio_options":[{{"stream":1,"language":"fre","playable":"transcode"}},
                            {{"stream":2,"language":"cze","playable":"transcode"}}]}}"#
                        ),
                    )
                }
                "/api/v1/playback/plan" if t.contains("\"ser") => {
                    (422, r#"{"status":422,"code":"not_playable","title":"x"}"#.into())
                }
                "/api/v1/playback/plan" => (
                    200,
                    r#"{"method":"direct","url":"/api/v1/stream/x?sig=abc","container":"mkv","duration_ms":3000}"#
                        .into(),
                ),
                _ => (200, "{}".into()),
            };
            Ok(lyra_s3::Odpoved {
                hlavicka: orchidea_siet::http::Hlavicka {
                    stav,
                    dovod: "x".into(),
                    polia: vec![(
                        "content-type".into(),
                        if stav == 200 { "application/json" } else { "application/problem+json" }.into(),
                    )],
                },
                telo: Box::new(io::Cursor::new(data.into_bytes())),
            })
        }
    }

    /// **H169 (bod 24 vlastníka 9. 12. – „Prehrať“ v detaile seriálu nezačne prehrávať):** vlákno vyberie diel
    /// seriálu – rozpozeraný (S2 D2, celá pozretá S1 sa nepýta), inak prvý nepozretý (S1 D1 aj pri zmiešanom poradí
    /// servera), inak prvý diel od začiatku; plán ide na diel, nie na seriál. Plán seriálu, ktorý server odmietne
    /// (422), sa po zistení druhu prehrá ako diel; riadok záznamu nesie stav a kód problému. Pred opravou: plán
    /// s id seriálu → „plán – chyba (server)“ a nič.
    #[test]
    fn h169_vlakno_prehrat_serial() {
        let d = docasny("h169ser");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone())
            .uloz(&Tokeny {
                pristupovy: "p".into(),
                obnovovaci: "o".into(),
                plati_s: Some(3600),
                zariadenie: Some("zar-7".into()),
                druh: Some("Bearer".into()),
                obnova_odoslana: false,
                generacia: 0,
            })
            .unwrap();
        let log: Ziadosti = Default::default();
        let l = log.clone();
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            lyra_s3::Klient::novy(adresa, Box::new(ServerSerialov { log: l.clone() }), ulozenie)
        });
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno(
            m,
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8)),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let dalsia = || srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3");
        let plany = |log: &Ziadosti| -> Vec<String> {
            log.lock()
                .unwrap()
                .iter()
                .filter(|x| x.1 == "/api/v1/playback/plan")
                .map(|x| x.2.clone())
                .collect()
        };
        let film = |dalsia: &dyn Fn() -> SpravaS3| loop {
            match dalsia() {
                SpravaS3::Film(u) => return u,
                SpravaS3::Zaznam(_) => {}
                x => panic!("{x:?}"),
            }
        };
        // A: rozpozeraný S2 D2 – 2 požiadavky (seriál, S2), S1 (všetko pozreté) sa nepýta
        tx.send(PrikazS3::PlanSerialu { serial: "serA".into() }).unwrap();
        assert!(
            matches!(dalsia(), SpravaS3::Zaznam(z)
            if z == "S3: prehrať seriál – rozpozeraný diel (požiadaviek 3) – žiadam plán"),
            "špeciály sa pýtajú tiež"
        );
        let _ = film(&dalsia);
        let p = plany(&log);
        assert!(p[0].contains("\"a2d2\"") && !p[0].contains("start_ms"), "{p:?}");
        assert!(!log.lock().unwrap().iter().any(|x| x.1 == "/api/v1/items/a1/children"));
        tx.send(PrikazS3::KoniecFilmu).unwrap();
        // B: nič nepozreté – S1 D1 (sezóny aj diely v poradí, nie podľa servera)
        tx.send(PrikazS3::PlanSerialu { serial: "serB".into() }).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("prvý nepozretý diel")));
        let _ = film(&dalsia);
        assert!(plany(&log)[1].contains("\"b1d1\""), "{:?}", plany(&log));
        tx.send(PrikazS3::KoniecFilmu).unwrap();
        // C: všetko pozreté – S1 D1 od začiatku
        tx.send(PrikazS3::PlanSerialu { serial: "serC".into() }).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("všetko pozreté – prvý diel")));
        let _ = film(&dalsia);
        let p = plany(&log);
        assert!(p[2].contains("\"c1d1\"") && p[2].contains("\"start_ms\":0"), "{p:?}");
        tx.send(PrikazS3::KoniecFilmu).unwrap();
        // plán seriálu odinakiaľ (id seriálu) → 422 s kódom do záznamu → druh položky → diel
        tx.send(PrikazS3::Plan { polozka: "serB".into(), od_zaciatku: false }).unwrap();
        assert!(
            matches!(dalsia(), SpravaS3::Zaznam(z)
            if z == "S3: prehrať – plán – chyba (server 422, not_playable)"),
            "stav a kód problému"
        );
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("položka je seriál")));
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("prvý nepozretý diel")));
        let _ = film(&dalsia);
        assert!(plany(&log).last().unwrap().contains("\"b1d1\""));
        // žiadne id ani mená v zázname (overené rovnosťou riadkov vyššie)
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H169 (bod 24):** relácia – „Prehrať“ na tlačidle detailu seriálu pošle vláknu `PlanSerialu` (aj keď server
    /// v detaile dal `next_item_id`); diel z radu dielov ide ako doteraz `Plan` dielu. Pred opravou `Plan` s id
    /// seriálu (bez `next_item_id`).
    #[test]
    fn h169_relacia_prehrat_serial() {
        use orchidea_tv::s3::UdalostDomovaS3 as D;
        let (mut r, _) = RelaciaS3::nova(stupnica(), 1.0);
        r.sprava(SpravaS3::Stav { server: true, sparovane: true });
        let domov = lyra_s3::typy::rozober_domov(
            br#"{"blocks":[{"id":"b1","type":"row","layout":"poster","item_ids":["s1"]}],
                "items":{"s1":{"id":"s1","kind":"series","title":"A","images":{"poster":"/i/1"}}}}"#,
        )
        .unwrap();
        r.sprava(SpravaS3::Domov(D::Udaje(Box::new(domov))));
        r.kluc(orchidea_tv::Kluc::Ok);
        assert!(matches!(r.obrazovka, ObrazovkaS3::Detail(_)));
        let detail = lyra_s3::typy::rozober_detail(br#"{"id":"s1","kind":"series","title":"A"}"#).unwrap();
        r.sprava(SpravaS3::Detail(orchidea_tv::s3::UdalostDetailuS3::Udaje(Box::new(detail))));
        let v = r.kluc(orchidea_tv::Kluc::Ok);
        assert_eq!(v.prikazy, vec![PrikazS3::PlanSerialu { serial: "s1".into() }], "{:?}", v.zaznam);
        assert!(v.zaznam.iter().any(|z| z == "S3: prehrať seriál – vyberám diel"));
        // H175 D2: s `next_item_id` v detaile – ten diel (text tlačidla „Pokračovať S · D“ = čo sa prehrá)
        let detail =
            lyra_s3::typy::rozober_detail(br#"{"id":"s1","kind":"series","title":"A","next_item_id":"e7"}"#)
                .unwrap();
        r.sprava(SpravaS3::Detail(orchidea_tv::s3::UdalostDetailuS3::Udaje(Box::new(detail))));
        let v = r.kluc(orchidea_tv::Kluc::Ok);
        assert!(
            matches!(v.prikazy.as_slice(), [PrikazS3::Plan { polozka, od_zaciatku: false }] if polozka == "e7"),
            "{:?}",
            v.prikazy
        );
        // diel z radu dielov: sezóny a diely prídu, zameranie dole na diel → Plan dielu
        let sez =
            lyra_s3::typy::rozober_detail(br#"{"id":"z1","kind":"season","season_number":1}"#).unwrap().suhrn;
        r.sprava(SpravaS3::Detail(orchidea_tv::s3::UdalostDetailuS3::Deti("s1".into(), vec![sez])));
        let diel = lyra_s3::typy::rozober_detail(
            br#"{"id":"e1","kind":"episode","season_number":1,"episode_number":1}"#,
        )
        .unwrap()
        .suhrn;
        r.sprava(SpravaS3::Detail(orchidea_tv::s3::UdalostDetailuS3::Deti("z1".into(), vec![diel])));
        r.kluc(orchidea_tv::Kluc::Dole);
        r.kluc(orchidea_tv::Kluc::Dole);
        let v = r.kluc(orchidea_tv::Kluc::Ok);
        assert!(
            matches!(v.prikazy.as_slice(), [PrikazS3::Plan { polozka, .. }] if polozka == "e1"),
            "{:?}",
            v.prikazy
        );
    }

    /// **H169 (bod 25 vlastníka 9. 12., film 8 – diel HLS čierny):** druhý plán podľa poradia jazykov (zvuk 2 namiesto
    /// fre) – prvá relácia HLS sa ukončí **pred** druhým plánom (predtým až po ňom → server [H] zastavil preklad dielu
    /// aj pre novú reláciu). Prehrá sa relácia druhého plánu.
    #[test]
    fn h169_druhy_plan_po_ukonceni_prvej_relacie() {
        let d = docasny("h169rel");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone())
            .uloz(&Tokeny {
                pristupovy: "p".into(),
                obnovovaci: "o".into(),
                plati_s: Some(3600),
                zariadenie: Some("zar-7".into()),
                druh: Some("Bearer".into()),
                obnova_odoslana: false,
                generacia: 0,
            })
            .unwrap();
        let log: Ziadosti = Default::default();
        let l = log.clone();
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            lyra_s3::Klient::novy(adresa, Box::new(ServerSerialov { log: l.clone() }), ulozenie)
        });
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno_s_poradim(
            m,
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8)),
            vytvor,
            || Some(crate::nastavenia_krabicky::PoradieJazykov::default()),
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        tx.send(PrikazS3::Plan { polozka: "hlsfr".into(), od_zaciatku: true }).unwrap();
        let u = loop {
            match srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3") {
                SpravaS3::Film(u) => break u,
                SpravaS3::Zaznam(z) if z.contains("stopy podľa poradia jazykov: zvuk") => {
                    assert!(
                        z.contains("zvuk 2") && z.contains("prvá relácia HLS ukončená pred plánom"),
                        "{z}"
                    )
                }
                SpravaS3::Zaznam(_) => {}
                x => panic!("{x:?}"),
            }
        };
        assert!(u.hls && u.adresa.contains("/hls/relB/"), "hrá sa relácia druhého plánu");
        let z = log.lock().unwrap().clone();
        let poradie: Vec<String> = z
            .iter()
            .filter(|x| x.1 == "/api/v1/playback/plan" || x.1.starts_with("/api/v1/hls/"))
            .map(|x| format!("{} {}", x.0, x.1))
            .collect();
        assert_eq!(
            poradie,
            ["Post /api/v1/playback/plan", "Delete /api/v1/hls/relA", "Post /api/v1/playback/plan"],
            "{z:?}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Vlákno S3 nad skúšobným serverom seriálov (H169, H175) – (príkazy, správy, záznam požiadaviek, priečinok).
    fn vlakno_serialov(
        meno: &str,
    ) -> (std::sync::mpsc::Sender<PrikazS3>, std::sync::mpsc::Receiver<SpravaS3>, Ziadosti, PathBuf) {
        let d = docasny(meno);
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone())
            .uloz(&Tokeny {
                pristupovy: "p".into(),
                obnovovaci: "o".into(),
                plati_s: Some(3600),
                zariadenie: Some("zar-7".into()),
                druh: Some("Bearer".into()),
                obnova_odoslana: false,
                generacia: 0,
            })
            .unwrap();
        let log: Ziadosti = Default::default();
        let l = log.clone();
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            lyra_s3::Klient::novy(adresa, Box::new(ServerSerialov { log: l.clone() }), ulozenie)
        });
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno(
            m,
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8)),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        (tx, srx, log, d)
    }

    /// **H175 D1 (kontrola H169):** zmena stopy pri HLS – stará relácia sa zmaže pred novým plánom; keď nový plán zlyhá
    /// (500), vypýta sa plán s **pôvodnými** stopami od polohy a príde nová úloha – film neskončí na zmazanej relácii.
    /// Pred opravou: len riadok „(stará relácia HLS už ukončená)“, žiadna úloha.
    #[test]
    fn h175_zmena_stopy_hls_zlyhany_plan() {
        let (tx, srx, log, d) = vlakno_serialov("h175zm");
        let dalsia = || srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3");
        tx.send(PrikazS3::Plan { polozka: "hlsx".into(), od_zaciatku: true }).unwrap();
        let u = loop {
            match dalsia() {
                SpravaS3::Film(u) => break u,
                SpravaS3::Zaznam(_) => {}
                x => panic!("{x:?}"),
            }
        };
        assert!(u.hls && u.adresa.contains("/hls/relX/"));
        tx.send(PrikazS3::Prehravac("S3_ZMENA poloha_ms=60000 zvuk=2 titulky=-".into())).unwrap();
        let mut zaznam = Vec::new();
        let u = loop {
            match dalsia() {
                SpravaS3::Film(u) => break u,
                SpravaS3::Zaznam(z) => zaznam.push(z),
                x => panic!("{x:?} / {zaznam:?}"),
            }
        };
        assert!(u.hls && u.adresa.contains("/hls/relY/") && u.pokracovat_ms == Some(60_000), "{zaznam:?}");
        assert!(zaznam.iter().any(|z| z.contains("server 500, transcode_failed")), "{zaznam:?}");
        assert!(zaznam.iter().any(|z| z.contains("pôvodné stopy, nová relácia od 60 s")), "{zaznam:?}");
        let z = log.lock().unwrap().clone();
        let poradie: Vec<String> = z
            .iter()
            .filter(|x| x.1 == "/api/v1/playback/plan" || x.1.starts_with("/api/v1/hls/"))
            .map(|x| format!("{} {} {}", x.0, x.1, x.2.contains("audio_stream")))
            .collect();
        assert_eq!(
            poradie,
            [
                "Post /api/v1/playback/plan false",
                "Delete /api/v1/hls/relX false",
                "Post /api/v1/playback/plan true",
                "Post /api/v1/playback/plan false"
            ],
            "{z:?}"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H175 d2:** výber dielu – dieťa seriálu, ktoré nie je sezóna (film), sa nepýta; chybná sezóna sa preskočí
    /// (riadok do záznamu) a diel sa nájde v ďalšej. Pred opravou: „seriál bez dielu“.
    #[test]
    fn h175_serial_chybna_sezona_preskocena() {
        let (tx, srx, log, d) = vlakno_serialov("h175sez");
        tx.send(PrikazS3::PlanSerialu { serial: "serD".into() }).unwrap();
        let mut zaznam = Vec::new();
        loop {
            match srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3") {
                SpravaS3::Film(_) => break,
                SpravaS3::Zaznam(z) => zaznam.push(z),
                x => panic!("{x:?} / {zaznam:?}"),
            }
        }
        assert!(
            zaznam.iter().any(|z| z.contains("sezóna 1 preskočená") && z.contains("server 500")),
            "{zaznam:?}"
        );
        assert!(zaznam.iter().any(|z| z.contains("prvý nepozretý diel")), "{zaznam:?}");
        let z = log.lock().unwrap().clone();
        assert!(z.iter().any(|x| x.1 == "/api/v1/playback/plan" && x.2.contains("\"d2d1\"")), "{z:?}");
        assert!(!z.iter().any(|x| x.1 == "/api/v1/items/xfilm/children"), "film nie je sezóna: {z:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// H169: výber dielu bez servera – dostupné diely, rozpozeraný posledný v poradí, inak prvý nepozretý.
    #[test]
    fn h169_vyber_dielu() {
        let diel = |id: &str, j: &str| {
            lyra_s3::typy::rozober_detail(
                format!(r#"{{"id":"{id}","kind":"episode","user_data":{j}}}"#).as_bytes(),
            )
            .unwrap()
            .suhrn
        };
        let mut nedostupny = diel("x", r#"{"progress":0.5}"#);
        nedostupny.dostupne = false;
        let v = [
            diel("d1", r#"{"watched":true}"#),
            nedostupny,
            diel("d2", r#"{"progress":0.2}"#),
            diel("d3", r#"{}"#),
            diel("d4", r#"{"position_ms":5000}"#),
        ];
        assert_eq!(vyber_dielu(&v), Some(("d4", VyberDielu::Rozpozerany)));
        assert_eq!(vyber_dielu(&v[..4]), Some(("d2", VyberDielu::Rozpozerany)));
        assert_eq!(vyber_dielu(&[v[0].clone(), v[3].clone()]), Some(("d3", VyberDielu::Nepozrety)));
        assert_eq!(vyber_dielu(&v[..1]), Some(("d1", VyberDielu::Prvy)));
        assert_eq!(vyber_dielu(&v[1..2]), None);
        // H175 D2: priebeh ≥ 0,9 = pozreté; špeciál (sezóna 0) až po riadnych dieloch
        let mut koniec = diel("k", r#"{"progress":0.93}"#);
        koniec.cislo_sezony = Some(1);
        let mut special = diel("s0", r#"{"progress":0.3}"#);
        special.cislo_sezony = Some(0);
        let mut dalsi = diel("k2", r#"{}"#);
        dalsi.cislo_sezony = Some(1);
        assert_eq!(
            vyber_dielu(&[koniec.clone(), dalsi.clone(), special.clone()]),
            Some(("k2", VyberDielu::Nepozrety))
        );
        assert_eq!(vyber_dielu(&[koniec.clone(), special.clone()]), Some(("s0", VyberDielu::Rozpozerany)));
        assert_eq!(vyber_dielu(&[koniec, diel("x0", r#"{"watched":true}"#)]), Some(("k", VyberDielu::Prvy)));
        assert_eq!(
            chyba_planu("server nedal adresu prúdu (metóda unsupported, dôvody: bit_depth:10)"),
            "10-bitový obraz – krabička ho zatiaľ neprehrá"
        );
        assert_eq!(chyba_planu("plán – chyba (server 404)"), "plán");
    }

    /// **H168 (vlastník 9. 12., bod 13 – 20:49–20:52 `S3_ZMENA zvuk=2` 3×, hral ďalej CZ; bod 27 – zmena zvuku
    /// s čiernou):** priamy prúd – zvuk prepnutý v prehrávači (`prehravac=1`) nový plán nežiada a server o ňom
    /// nevie (ďalšia nová adresa bez `audio_stream`); zmena len titulkov pri inom zvuku v OSD ako „zvuk servera“
    /// nový plán nežiada; stopa, ktorú prehrávač za behu neprepol, ale je v súbore hrateľná (`direct`) → nový
    /// prehrávač s tou stopou z toho istého priameho prúdu (predtým `S3_ADRESA` – nová adresa toho istého súboru,
    /// zvuk sa nezmenil); stopa len prekladom → nový plán so zvukom a nový prehrávač (nie `S3_ADRESA`). Úloha má
    /// vybranú tú zvukovú stopu, ktorá hrá, a titulky, ktoré prehrávač dostane.
    #[test]
    fn h168_zmena_zvuku_priameho_prudu() {
        let d = docasny("h168zvuk");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone())
            .uloz(&Tokeny {
                pristupovy: "p".into(),
                obnovovaci: "o".into(),
                plati_s: Some(3600),
                zariadenie: Some("zar-7".into()),
                druh: Some("Bearer".into()),
                obnova_odoslana: false,
                generacia: 0,
            })
            .unwrap();
        let log: Ziadosti = Default::default();
        let l = log.clone();
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            let otazok = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
            lyra_s3::Klient::novy(adresa, Box::new(ServerVlakna { otazok, log: l.clone() }), ulozenie)
        });
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno(
            m,
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8)),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let dalsia = || srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3");
        let plany = || {
            log.lock()
                .unwrap()
                .iter()
                .filter(|x| x.1 == "/api/v1/playback/plan")
                .map(|x| x.2.clone())
                .collect::<Vec<_>>()
        };
        let vybrany_zvuk =
            |u: &lyra_prud::UlohaS3| u.popis.zvuk.iter().find(|s| s.vybrana).map(|s| s.id.clone());
        let vybrane_titulky =
            |u: &lyra_prud::UlohaS3| u.popis.titulky.iter().find(|s| s.vybrana).map(|s| s.id.clone());
        tx.send(PrikazS3::Plan { polozka: "zv1".into(), od_zaciatku: true }).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("plán direct (priamo)")));
        match dalsia() {
            SpravaS3::Film(u) => {
                assert_eq!(vybrany_zvuk(&u).as_deref(), Some("1"));
                assert_eq!(vybrane_titulky(&u), None, "server titulky nevybral");
            }
            x => panic!("{x:?}"),
        }
        assert_eq!(plany().len(), 1);
        // fr prepol prehrávač sám – bez nového plánu
        tx.send(PrikazS3::Prehravac("S3_ZMENA poloha_ms=30000 zvuk=2 titulky=- prehravac=1".into())).unwrap();
        match dalsia() {
            SpravaS3::Zaznam(z) => {
                assert_eq!(z, "S3: zmena stopy – zvuk 2 (prepnutý v prehrávači), titulky vypnuté")
            }
            x => panic!("{x:?}"),
        }
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z == "S3: zmena titulkov – bez nového plánu"));
        // titulky pri zvuku 2 (zvuk sa nemení) – bez nového plánu, súbor pre prehrávač
        tx.send(PrikazS3::Prehravac("S3_ZMENA poloha_ms=31000 zvuk=2 titulky=ext_7".into())).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("zvuk 2 (bez zmeny), titulky zapnuté")));
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z == "S3: zmena titulkov – bez nového plánu"));
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.starts_with("S3: titulky ext_7 – ")));
        assert!(matches!(dalsia(), SpravaS3::Titulky(t) if t.id == "ext_7"));
        assert_eq!(plany().len(), 1, "zvuk v prehrávači ani titulky súborom nový plán nežiadajú");
        // nová adresa (vypršaná) – server o zvuku prehrávača nevie (inak by prešiel na prekladanie)
        tx.send(PrikazS3::Prehravac("S3_NOVA_ADRESA poloha_ms=40000".into())).unwrap();
        assert!(matches!(dalsia(), SpravaS3::AdresaPrehravaca(_)));
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.starts_with("S3: titulky ext_7 – ")));
        assert!(matches!(dalsia(), SpravaS3::Titulky(_)));
        assert!(!plany()[1].contains("audio_stream") && plany()[1].contains("ext_7"), "{:?}", plany());
        // en (len prekladom) – nový plán so zvukom a nový prehrávač (nie S3_ADRESA)
        tx.send(PrikazS3::Prehravac("S3_ZMENA poloha_ms=50000 zvuk=3 titulky=ext_7".into())).unwrap();
        assert!(
            matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("zmena stopy – zvuk 3, titulky zapnuté"))
        );
        assert!(
            matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("stopa 3 (transcode, dts) – nový plán servera"))
        );
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("nový prehrávač od 50 s")));
        match dalsia() {
            SpravaS3::Film(u) => {
                assert_eq!(u.pokracovat_ms, Some(50_000));
                assert_eq!(
                    (vybrany_zvuk(&u).as_deref(), vybrane_titulky(&u).as_deref()),
                    (Some("3"), Some("ext_7"))
                );
            }
            x => panic!("{x:?}"),
        }
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.starts_with("S3: titulky ext_7 – ")));
        assert!(matches!(dalsia(), SpravaS3::Titulky(_)));
        assert!(plany()[2].contains("\"audio_stream\":3"), "{:?}", plany());
        // cs (priamo hrateľná, iný kodek – prehrávač ju za behu neprepol): nový prehrávač s cs z priameho prúdu,
        // server dostane doterajšiu voľbu; titulky vypnuté → v úlohe žiadne vybrané
        tx.send(PrikazS3::Prehravac("S3_ZMENA poloha_ms=60000 zvuk=1 titulky=-".into())).unwrap();
        assert!(
            matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("zmena stopy – zvuk 1, titulky vypnuté"))
        );
        assert!(
            matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("stopa 1 v súbore, nový prehrávač od 60 s"))
        );
        match dalsia() {
            SpravaS3::Film(u) => {
                assert!(!u.hls);
                assert_eq!(u.pokracovat_ms, Some(60_000));
                assert_eq!((vybrany_zvuk(&u).as_deref(), vybrane_titulky(&u)), (Some("1"), None));
            }
            x => panic!("{x:?}"),
        }
        assert!(plany()[3].contains("\"audio_stream\":3") && !plany()[3].contains("ext_7"), "{:?}", plany());
        tx.send(PrikazS3::KoniecFilmu).unwrap();
        let _ = fs::remove_dir_all(&d);
    }

    /// **H168 (kontrola H178 D2 – 10-bitový obraz, denník 02 9. 12. 21:26 `unsupported, bit_depth:10`):** „Verzia:
    /// automaticky“ podľa schopností krabičky – HEVC (aj FHD 10 b) krabička s H.264 8 b nedekóduje, preto FHD H.264
    /// 8 b; server ju odmietne (`unsupported`) → ďalšia verzia v poradí (HD H.264), nie chyba filmu.
    #[test]
    fn h168_verzia_automaticky_podla_schopnosti() {
        let d = docasny("h168ver");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone())
            .uloz(&Tokeny {
                pristupovy: "p".into(),
                obnovovaci: "o".into(),
                plati_s: Some(3600),
                zariadenie: Some("zar-7".into()),
                druh: Some("Bearer".into()),
                obnova_odoslana: false,
                generacia: 0,
            })
            .unwrap();
        let log: Ziadosti = Default::default();
        let l = log.clone();
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            let otazok = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
            lyra_s3::Klient::novy(adresa, Box::new(ServerVlakna { otazok, log: l.clone() }), ulozenie)
        });
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno(
            m,
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8)),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let dalsia = || srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3");
        tx.send(PrikazS3::Plan { polozka: "ver1".into(), od_zaciatku: true }).unwrap();
        match dalsia() {
            SpravaS3::Zaznam(z) => assert_eq!(z, "S3: prehrať – verzia automaticky 3/4 (1080p, 8 b)"),
            x => panic!("{x:?}"),
        }
        match dalsia() {
            SpravaS3::Zaznam(z) => {
                assert!(
                    z.contains("metóda unsupported") && z.ends_with("ďalšia verzia 4/4 (720p, 8 b)"),
                    "{z}"
                )
            }
            x => panic!("{x:?}"),
        }
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("plán direct (priamo)")));
        assert!(matches!(dalsia(), SpravaS3::Film(u) if !u.hls));
        let plany: Vec<String> = log
            .lock()
            .unwrap()
            .iter()
            .filter(|x| x.1 == "/api/v1/playback/plan")
            .map(|x| x.2.clone())
            .collect();
        assert_eq!(plany.len(), 2, "{plany:?}");
        assert!(plany[0].contains("\"vfhd8\"") && plany[1].contains("\"vhd\""), "{plany:?}");
        tx.send(PrikazS3::KoniecFilmu).unwrap();
        let _ = fs::remove_dir_all(&d);
    }

    /// **H117 (vlastník 8. 12. 20:43, bod 12):** voľba titulkov podľa poradia jazykov sa naozaj uplatní – film so
    /// zvukom EN: české titulky automaticky, externé idú súborom bez druhého plánu a relácia HLS ostáva; film so
    /// zvukom CZ, kde server vybral české titulky: vypnuté, tiež bez druhého plánu.
    #[test]
    fn h117_vlakno_titulky_podla_poradia() {
        let d = docasny("h117por");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone())
            .uloz(&Tokeny {
                pristupovy: "p".into(),
                obnovovaci: "o".into(),
                plati_s: Some(3600),
                zariadenie: Some("zar-7".into()),
                druh: Some("Bearer".into()),
                obnova_odoslana: false,
                generacia: 0,
            })
            .unwrap();
        let log: Ziadosti = Default::default();
        let l = log.clone();
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            let otazok = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
            lyra_s3::Klient::novy(adresa, Box::new(ServerVlakna { otazok, log: l.clone() }), ulozenie)
        });
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno_s_poradim(
            m,
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8)),
            vytvor,
            || Some(crate::nastavenia_krabicky::PoradieJazykov::default()),
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let dalsia = || srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3");
        // zvuk EN (detail: verzia zvolená, zvuk a titulky predvolené) → české titulky automaticky
        tx.send(PrikazS3::PlanVolby {
            polozka: "por_en".into(),
            od_zaciatku: true,
            subor: Some("f".into()),
            zvuk: None,
            titulky: None,
        })
        .unwrap();
        let z = |x: SpravaS3| match x {
            SpravaS3::Zaznam(z) => z,
            x => panic!("{x:?}"),
        };
        // H168: predvoľby stôp servera (tu prázdne – poradie Domova), raz za čas
        assert_eq!(z(dalsia()), "S3: prehrať – predvoľby stôp servera: zvuk -, titulky -, režim -");
        assert_eq!(
            z(dalsia()),
            "S3: prehrať – poradie jazykov: zvuk servera eng → ostáva, titulky zapnuté (cze)"
        );
        assert_eq!(
            z(dalsia()),
            "S3: prehrať – stopy podľa poradia jazykov: zvuk servera, titulky zapnuté (cze) (bez nového plánu)"
        );
        assert!(z(dalsia()).contains("remux (HLS)"));
        match dalsia() {
            SpravaS3::Film(u) => {
                let vybrane: Vec<&str> =
                    u.popis.titulky.iter().filter(|t| t.vybrana).map(|t| t.id.as_str()).collect();
                assert_eq!(vybrane, ["ext_7"], "v OSD vybrané české");
            }
            x => panic!("{x:?}"),
        }
        assert!(z(dalsia()).starts_with("S3: titulky ext_7 – "));
        assert!(matches!(dalsia(), SpravaS3::Titulky(t) if t.id == "ext_7"));
        // zvuk CZ, server vybral české titulky → vypnuté (bez druhého plánu)
        tx.send(PrikazS3::KoniecFilmu).unwrap();
        tx.send(PrikazS3::PlanVolby {
            polozka: "por_cs".into(),
            od_zaciatku: true,
            subor: None,
            zvuk: None,
            titulky: None,
        })
        .unwrap();
        assert_eq!(z(dalsia()), "S3: prehrať – poradie jazykov: zvuk servera ces → ostáva, titulky vypnuté");
        assert!(z(dalsia()).ends_with("titulky vypnuté (bez nového plánu)"));
        assert!(z(dalsia()).contains("remux (HLS)"));
        assert!(matches!(dalsia(), SpravaS3::Film(u) if u.popis.titulky.iter().all(|t| !t.vybrana)));
        tx.send(PrikazS3::Stav).unwrap();
        loop {
            match dalsia() {
                SpravaS3::Stav { .. } => break,
                SpravaS3::Titulky(_) => panic!("vypnuté titulky sa nesťahujú"),
                _ => {}
            }
        }
        let z = log.lock().unwrap().clone();
        let plany = z.iter().filter(|x| x.1 == "/api/v1/playback/plan").count();
        assert_eq!(plany, 2, "jeden plán na film: {z:?}");
        let koniec: Vec<_> = z.iter().filter(|x| x.1.starts_with("/api/v1/hls/")).collect();
        assert_eq!(koniec.len(), 1, "relácia HLS skončí len po filme (KoniecFilmu): {koniec:?}");
        drop(tx);
        let _ = fs::remove_dir_all(&d);
    }

    /// **H117 (vlastník 8. 12. 20:43: „zapnutie titulkov dá čiernu obrazovku“):** HLS s vloženými textovými
    /// titulkami, ktoré server dá súborom – zapnutie aj vypnutie v OSD bez nového plánu a bez nového prehrávača
    /// (súbor ide bežiacemu prehrávaču); obrázkové PGS server vpaľuje – nový plán od polohy.
    #[test]
    fn h117_vlakno_titulky_hls_bez_restartu() {
        let d = docasny("h117tit");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone())
            .uloz(&Tokeny {
                pristupovy: "p".into(),
                obnovovaci: "o".into(),
                plati_s: Some(3600),
                zariadenie: Some("zar-7".into()),
                druh: Some("Bearer".into()),
                obnova_odoslana: false,
                generacia: 0,
            })
            .unwrap();
        let log: Ziadosti = Default::default();
        let l = log.clone();
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            let otazok = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
            lyra_s3::Klient::novy(adresa, Box::new(ServerVlakna { otazok, log: l.clone() }), ulozenie)
        });
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno(
            m,
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8)),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let dalsia = || srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3");
        tx.send(PrikazS3::Plan { polozka: "hlstit".into(), od_zaciatku: true }).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("remux (HLS)")));
        assert!(matches!(dalsia(), SpravaS3::Film(u) if u.hls));
        // zapnúť české (textové, súbor servera) – bez nového plánu, súbor bežiacemu prehrávaču
        tx.send(PrikazS3::Prehravac("S3_ZMENA poloha_ms=30000 zvuk=- titulky=emb_f_3".into())).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("titulky zapnuté")));
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z == "S3: zmena titulkov – bez nového plánu"));
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.starts_with("S3: titulky emb_f_3 – ")));
        assert!(matches!(dalsia(), SpravaS3::Titulky(t) if t.id == "emb_f_3" && t.bajty.starts_with(b"1\n")));
        // vypnúť – tiež bez nového plánu
        tx.send(PrikazS3::Prehravac("S3_ZMENA poloha_ms=40000 zvuk=- titulky=-".into())).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("titulky vypnuté")));
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z == "S3: zmena titulkov – bez nového plánu"));
        // obrázkové PGS – server ich vpáli: nový plán od polohy, nový prehrávač
        tx.send(PrikazS3::Prehravac("S3_ZMENA poloha_ms=50000 zvuk=- titulky=emb_f_4".into())).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("titulky zapnuté")));
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("nový prehrávač od 50 s")));
        assert!(matches!(dalsia(), SpravaS3::Film(u) if u.hls && u.pokracovat_ms == Some(50_000)));
        tx.send(PrikazS3::Stav).unwrap();
        loop {
            if matches!(dalsia(), SpravaS3::Stav { .. }) {
                break;
            }
        }
        let z = log.lock().unwrap().clone();
        let plany = z.iter().filter(|x| x.1 == "/api/v1/playback/plan").count();
        assert_eq!(plany, 2, "plán len na začiatku a pre PGS: {z:?}");
        drop(tx);
        let _ = fs::remove_dir_all(&d);
    }

    /// A 3. 12. 2026 (05 RPi 400): dôvod chyby do záznamu bez adresy servera; neoverená adresa sa po štarte skúsi
    /// znova a pri úspechu uloží.
    #[test]
    fn skuska_spojenia_a_zaznam_bez_adresy() {
        let a = "https://srv.priklad.org:8443/";
        let t = "spojenie: TLS: srv.priklad.org:8443 (203.0.113.5:8443, 2001:db8::1) poslal upozornenie 70 (os error 111)";
        let z = bez_adresy(t, a);
        assert!(!z.contains("priklad") && !z.contains("203.0") && !z.contains("2001:db8"), "{z}");
        assert!(z.contains("upozornenie 70") && z.contains("os error 111"), "{z}");
        assert_eq!(bez_adresy("chyba s https://10.0.0.5:8096", "https://10.0.0.5:8096"), "chyba s ‹server›");

        let d = docasny("skuska-spojenia");
        let m = Priecinok(d.clone());
        let log: Ziadosti = Default::default();
        let otazok = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let dobry: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            lyra_s3::Klient::novy(
                adresa,
                Box::new(ServerVlakna { otazok: otazok.clone(), log: log.clone() }),
                ulozenie,
            )
        });
        assert_eq!(skuska_spojenia(&m, &dobry), None, "bez adresy sa neskúša");
        let zly: VytvorKlienta = Box::new(|_, _, _| {
            Err(lyra_s3::Chyba::Siet {
                chyba: orchidea_siet::http::Chyba::Spojenie(io::Error::new(
                    io::ErrorKind::ConnectionRefused,
                    "10.0.0.5:8096 odmietol spojenie",
                )),
                odoslane: false,
            })
        });
        zapis_slot(&d, NEOVERENA, b"http://10.0.0.5:8096").unwrap();
        let r = skuska_spojenia(&m, &zly).unwrap();
        assert!(
            r.contains("neoverená adresa")
                && r.contains("chyba (spojenie odmietnuté")
                && !r.contains("10.0.0.5"),
            "{r}"
        );
        assert_eq!(adresa_servera(&m).unwrap(), None);
        let r = skuska_spojenia(&m, &dobry).unwrap();
        assert!(r.contains("server odpovedá ✓") && r.contains("adresa uložená"), "{r}");
        assert_eq!(adresa_servera(&m).unwrap().as_deref(), Some("http://10.0.0.5:8096"));
        assert_eq!(citaj_slot(&d, NEOVERENA).unwrap(), None, "neoverená zabudnutá");
        assert!(skuska_spojenia(&m, &dobry).unwrap().contains("uložená adresa"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn vlakno_s3() {
        use orchidea_tv::s3::{UdalostDomovaS3 as D, UdalostParovania as U};
        let d = docasny("vlakno");
        let m = Priecinok(d.clone());
        let log: Ziadosti = Default::default();
        let otazok = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let (l, o) = (log.clone(), otazok.clone());
        let vytvor: VytvorKlienta = Box::new(move |adresa, overenie, ulozenie| {
            assert!(overenie.is_none(), "http:// bez overovača");
            lyra_s3::Klient::novy(
                adresa,
                Box::new(ServerVlakna { otazok: o.clone(), log: l.clone() }),
                ulozenie,
            )
        });
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno(
            m.clone(),
            Box::new(|m: &Priecinok| {
                let d = dekoder("bcm2835-codec", &[(sklenik_v4l2::H264, None)]);
                profil_s(
                    TriedaDosky::Rpi3,
                    Some(&d),
                    Softver::ZIADNY,
                    max_bitrate(m, strop_toku(TriedaDosky::Rpi3)),
                )
                .0
            }),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let dalsia = || srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3");
        tx.send(PrikazS3::Stav).unwrap();
        assert_eq!(dalsia(), SpravaS3::Stav { server: false, sparovane: false });
        // bez servera: domov nejde
        tx.send(PrikazS3::Domov).unwrap();
        assert_eq!(dalsia(), SpravaS3::Chyba { operacia: "domov", druh: "bez servera" });
        // adresa s otázkou: klient ju neprijme → druh chyby do záznamu a chyba v poli
        tx.send(PrikazS3::Adresa(adresa("nie/adresa?s=1"))).unwrap();
        assert_eq!(dalsia(), SpravaS3::Chyba { operacia: "adresa", druh: "neplatná adresa" });
        assert_eq!(dalsia(), SpravaS3::AdresaNeplatna);
        // bez hostiteľa → hneď chyba v poli
        tx.send(PrikazS3::Adresa(adresa("http://"))).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("nemá meno ani adresu")));
        assert_eq!(dalsia(), SpravaS3::AdresaNeplatna);
        tx.send(PrikazS3::Adresa(adresa("10.0.0.5:8096"))).unwrap();
        assert_eq!(dalsia(), SpravaS3::Stav { server: true, sparovane: false });
        // párovanie: kód hneď, po druhej otázke (interval 1 s) schválené a tokeny na karte. H156 (nález H155 d2):
        // predohrev zo skúšky spojenia počas čakania na schválenie párovanie nepreruší (pred H156 áno – kód ostal na
        // obrazovke a schválenie sa na krabičke neprejavilo) a interval otázok ostane celý
        tx.send(PrikazS3::Parovanie { meno: "TV".into() }).unwrap();
        tx.send(PrikazS3::Predohrev).unwrap();
        match dalsia() {
            SpravaS3::Parovanie(U::Kod(p, _)) => assert_eq!((p.kod.as_str(), p.interval_s), ("KOD-1", 1)),
            x => panic!("{x:?}"),
        }
        assert!(matches!(dalsia(), SpravaS3::Parovanie(U::Stav(lyra_s3::StavParovania::Schvalene(_)))));
        assert_eq!(dalsia(), SpravaS3::Stav { server: true, sparovane: true });
        assert_eq!(otazok.load(std::sync::atomic::Ordering::SeqCst), 2);
        // profil raz (riadok s časom), potom deň z pamäte vlákna – nič (H71: bez V4L2, karty a správy)
        tx.send(PrikazS3::Profil).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.starts_with("S3: profil schopností overený za")));
        assert_eq!(dalsia(), SpravaS3::Profil(true));
        tx.send(PrikazS3::Profil).unwrap();
        // domov a plagát pre DomovS3; najprv diagnostika blokov (bez názvov a hodnôt)
        tx.send(PrikazS3::Domov).unwrap();
        assert!(
            matches!(dalsia(), SpravaS3::Zaznam(z) if z == "S3: domov – blokov 1 (row 1), s kartami 1, položiek 1")
        );
        match dalsia() {
            SpravaS3::Domov(D::Udaje(d)) => assert!(d.polozky.contains_key("m1")),
            x => panic!("{x:?}"),
        }
        // H71: rozpis času a domov na karte (prvý raz – zmena)
        match dalsia() {
            SpravaS3::Zaznam(z) => {
                assert!(
                    z.starts_with("S3: domov – ")
                        && z.contains("obsah zmenený")
                        && z.contains("karta zapísaný"),
                    "{z}"
                )
            }
            x => panic!("{x:?}"),
        }
        let z = orchidea_tv::s3::ZiadostObrazka {
            id: "m1".into(),
            odkaz: "/api/v1/images/p1?sig=x".into(),
            sirka: 20,
        };
        tx.send(PrikazS3::Obrazok { ziadost: z, mierka: 1.0 }).unwrap();
        match dalsia() {
            SpravaS3::Obrazok(id, p) => assert_eq!((id.as_str(), p.w, p.h), ("m1", 20, 30)),
            x => panic!("{x:?}"),
        }
        // nové párovanie prerušené iným príkazom: kód, potom hneď odpoveď na ďalší príkaz (bez čakania)
        otazok.store(0, std::sync::atomic::Ordering::SeqCst);
        tx.send(PrikazS3::Parovanie { meno: "TV".into() }).unwrap();
        tx.send(PrikazS3::Stav).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Parovanie(U::Kod(..))));
        assert_eq!(dalsia(), SpravaS3::Stav { server: true, sparovane: true });
        // zabudnúť: odhlásenie, karta prázdna
        tx.send(PrikazS3::Zabudni).unwrap();
        assert_eq!(dalsia(), SpravaS3::Stav { server: false, sparovane: false });
        assert!(merania(&m).unwrap().is_empty() && adresa_servera(&m).unwrap().is_none());
        let cesty: Vec<String> = log.lock().unwrap().iter().map(|x| format!("{} {}", x.0, x.1)).collect();
        assert!(cesty.contains(&"Put /api/v1/devices/zar-7/capabilities".to_string()), "{cesty:?}");
        assert!(cesty.contains(&"Post /api/v1/auth/logout".to_string()), "{cesty:?}");
        drop(tx);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn relacia_s3() {
        use orchidea_tv::s3::{UdalostDomovaS3 as D, UdalostParovania as U};
        let st = stupnica();
        let (mut r, p) = RelaciaS3::nova(st, 1.0);
        assert_eq!(p, vec![PrikazS3::Stav]);
        assert!(!r.kresli_sa());
        // R436: bez servera → zadanie adresy; Hotovo → príkaz pre vlákno (text adresy nie je v zázname)
        let v = r.sprava(SpravaS3::Stav { server: false, sparovane: false });
        assert_eq!(v.krok, KrokS3::Kresli);
        assert!(r.pise_text() && v.zaznam[0].contains("zadanie adresy"));
        for k in [orchidea_tv::Kluc::Znak('x'), orchidea_tv::Kluc::Ok] {
            let v = r.kluc(k);
            if k == orchidea_tv::Kluc::Ok {
                assert!(matches!(v.prikazy.as_slice(), [PrikazS3::Adresa(_)]), "{:?}", v.prikazy);
                assert!(v.zaznam.iter().all(|z| !z.contains("https")), "{:?}", v.zaznam);
                assert!(!format!("{:?}", v.prikazy).contains("https"), "adresa nejde ani do {{:?}}");
            }
        }
        assert_eq!(r.sprava(SpravaS3::AdresaNeplatna).krok, KrokS3::Kresli);
        // adresa prijatá → server, nespárované → párovanie
        let v = r.sprava(SpravaS3::Stav { server: true, sparovane: false });
        assert_eq!(v.prikazy, vec![PrikazS3::Parovanie { meno: MENO_ZARIADENIA.into() }]);
        assert!(!r.pise_text());
        // server, nespárované → obrazovka párovania a žiadosť o kód
        let (mut r, _) = RelaciaS3::nova(st, 1.0);
        let v = r.sprava(SpravaS3::Stav { server: true, sparovane: false });
        assert_eq!(v.krok, KrokS3::Kresli);
        assert_eq!(v.prikazy, vec![PrikazS3::Parovanie { meno: MENO_ZARIADENIA.into() }]);
        assert!(r.kresli_sa());
        let par = lyra_s3::Parovanie { kod: "KOD-1".into(), plati_s: Some(600), interval_s: 5 };
        assert_eq!(r.sprava(SpravaS3::Parovanie(U::Kod(par, 0))).krok, KrokS3::Kresli);
        assert!(r.kresli(&vzhlad()).is_some());
        // chyba siete pri párovaní → obrazovka chyby; OK → nový kód
        assert_eq!(r.sprava(SpravaS3::Chyba { operacia: "párovanie", druh: "sieť" }).krok, KrokS3::Kresli);
        assert_eq!(
            r.kluc(orchidea_tv::Kluc::Ok).prikazy,
            vec![PrikazS3::Parovanie { meno: MENO_ZARIADENIA.into() }]
        );
        // spárované → profil a domov; domov → obrazovka domova a plagáty
        let v = r.sprava(SpravaS3::Stav { server: true, sparovane: true });
        assert_eq!(v.prikazy, vec![PrikazS3::Profil, PrikazS3::Domov]);
        let domov = lyra_s3::typy::rozober_domov(
            br#"{"blocks":[{"id":"b1","type":"row","layout":"poster","item_ids":["m1","m2"]}],
                "items":{"m1":{"id":"m1","kind":"movie","title":"A","images":{"poster":"/i/1"}},
                         "m2":{"id":"m2","kind":"movie","title":"B","images":{"poster":"/i/2"}}}}"#,
        )
        .unwrap();
        let v = r.sprava(SpravaS3::Domov(D::Udaje(Box::new(domov))));
        assert_eq!(v.krok, KrokS3::Kresli);
        let ziadosti: Vec<String> = v
            .prikazy
            .iter()
            .flat_map(|p| match p {
                PrikazS3::Obrazky { ziadosti, .. } => ziadosti.iter().map(|z| z.id.clone()).collect(),
                _ => Vec::new(),
            })
            .collect();
        assert_eq!(ziadosti, ["m1", "m2"]);
        assert!(v.zaznam[0].contains("položiek 2"));
        // plagát → prekresliť (H72: len výrez karty); chyba plagátu domov nezatvára
        let p = orchidea_tv::s3::Plagat { body: vec![0; 4 * 6], w: 4, h: 6 };
        assert!(matches!(r.sprava(SpravaS3::Obrazok("m1".into(), p)).krok, KrokS3::KresliOblast { .. }));
        assert_eq!(
            r.sprava(SpravaS3::Chyba { operacia: "obrázok", druh: "server alebo formát" }).krok,
            KrokS3::Nic
        );
        // OK na karte → detail položky; detail nad domovom; Prehrať zatiaľ len riadok; Späť → domov
        // H117: detail hneď zo súhrnu karty (bez čakania na server), server ho doplní
        let v = r.kluc(orchidea_tv::Kluc::Ok);
        assert_eq!(v.krok, KrokS3::Kresli);
        assert!(matches!(r.obrazovka, ObrazovkaS3::Detail(_)));
        assert_eq!(
            v.prikazy.iter().filter(|p| **p == PrikazS3::Polozka("m1".into())).count(),
            1,
            "{:?}",
            v.prikazy
        );
        let detail = lyra_s3::typy::rozober_detail(
            br#"{"id":"m1","kind":"movie","title":"A","images":{"poster":"/i/1","backdrop":"/i/b1"}}"#,
        )
        .unwrap();
        let v = r.sprava(SpravaS3::Detail(orchidea_tv::s3::UdalostDetailuS3::Udaje(Box::new(detail))));
        assert_eq!(v.krok, KrokS3::Kresli);
        assert!(r.kresli(&vzhlad()).is_some());
        let v = r.kluc(orchidea_tv::Kluc::Ok);
        assert!(v.zaznam.iter().any(|z| z.contains("prehrať")), "{:?}", v.zaznam);
        // R437: Prehrať → plán; úloha prišla → film; po filme detail znova a jeho obnova
        assert!(
            matches!(v.prikazy.as_slice(), [PrikazS3::Plan { polozka, .. }] if polozka == "m1"),
            "{:?}",
            v.prikazy
        );
        let u = lyra_prud::UlohaS3 {
            adresa: "http://s/api/v1/stream/x?sig=abc".into(),
            hls: false,
            dlzka_ms: Some(3000),
            pokracovat_ms: None,
            posun_prudu_ms: None,
            useky: Vec::new(),
            dalsi_diel: false,
            popis: Default::default(),
            velkost_titulkov: 1,
        };
        assert_eq!(r.sprava(SpravaS3::Film(u.clone())).krok, KrokS3::Prehraj(u.clone()));
        let v = r.po_filme();
        assert_eq!((v.krok, v.prikazy), (KrokS3::Kresli, vec![PrikazS3::Polozka("m1".into())]));
        assert!(r.domov_zastaraly);
        // úloha bez čakajúceho filmu (oneskorená) → nehrá sa, vlákno ukončí film
        assert_eq!(r.sprava(SpravaS3::Film(u)).prikazy, vec![PrikazS3::KoniecFilmu]);
        let v = r.kluc(orchidea_tv::Kluc::Spat);
        assert_eq!(
            (v.krok, v.prikazy.contains(&PrikazS3::Stav)),
            (KrokS3::Kresli, false),
            "z detailu späť na domov"
        );
        // po filme sa domov servera obnoví (riadok „Pokračovať“), len raz
        assert!(v.prikazy.contains(&PrikazS3::Domov) && !r.domov_zastaraly, "{:?}", v.prikazy);
        // Domov na ovládači → koniec relácie, vlákno dostane Stav (ukončí prípadné otázky párovania)
        // (H42: pred ním zrušenie čakajúcich plagátov)
        let v = r.kluc(orchidea_tv::Kluc::Domov);
        assert_eq!((v.krok, v.prikazy.last()), (KrokS3::Zavriet, Some(&PrikazS3::Stav)));
        assert!(
            v.prikazy[..v.prikazy.len() - 1]
                .iter()
                .all(|p| matches!(p, PrikazS3::Obrazky { ziadosti, .. } if ziadosti.is_empty()))
        );
        assert!(!r.kresli_sa());
        // záznam bez adries
        assert!(v.zaznam.iter().all(|z| !z.contains("/i/")));
    }

    fn vzhlad() -> orchidea_tv::kreslenie::Vzhlad<'static> {
        orchidea_tv::kreslenie::Vzhlad {
            tema: orchidea_vzhlad::tema::TEMY[0],
            pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
            jazyk: orchidea_tv::texty::Jazyk::default(),
        }
    }

    #[test]
    fn vlakno_s3_prehrat() {
        let d = docasny("prehrat");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone())
            .uloz(&Tokeny {
                pristupovy: "p".into(),
                obnovovaci: "o".into(),
                plati_s: Some(3600),
                zariadenie: Some("zar-7".into()),
                druh: Some("Bearer".into()),
                obnova_odoslana: false,
                generacia: 0,
            })
            .unwrap();
        // R446: veľkosť titulkov z karty ide do každej úlohy
        uloz_velkost_titulkov(m.otvor().unwrap().priecinok(), orchidea_tv::s3::VelkostTitulkov::Velke)
            .unwrap();
        let log: Ziadosti = Default::default();
        let l = log.clone();
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            let otazok = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
            lyra_s3::Klient::novy(adresa, Box::new(ServerVlakna { otazok, log: l.clone() }), ulozenie)
        });
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno(
            m,
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8)),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let dalsia = || srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3");
        let poradie = |tx: &std::sync::mpsc::Sender<PrikazS3>| {
            tx.send(PrikazS3::Stav).unwrap();
            assert!(matches!(dalsia(), SpravaS3::Stav { .. }));
        };
        // priamy prúd od uloženej pozície
        tx.send(PrikazS3::Plan { polozka: "film1".into(), od_zaciatku: false }).unwrap();
        match dalsia() {
            SpravaS3::Zaznam(z) => {
                assert!(z.contains("plán direct (priamo), pokračovať od 120 s") && !z.contains("sig="), "{z}")
            }
            x => panic!("{x:?}"),
        }
        match dalsia() {
            SpravaS3::Film(u) => {
                assert_eq!(u.adresa, "http://10.0.0.5:8096/api/v1/stream/x?uid=u1&exp=4102444800&sig=abc");
                assert!(!u.hls && !format!("{u:?}").contains("sig="));
                assert_eq!(u.velkost_titulkov, 2, "R446: veľké");
                // R442: názov pre OSD z detailu
                assert_eq!(
                    (u.popis.nazov.as_deref(), u.popis.podnazov.as_deref()),
                    (Some("Film jeden"), Some("2019"))
                );
            }
            x => panic!("{x:?}"),
        }
        // S3-6 (d): S3_SIET každé 2 s, 1 MiB/s voľne → po 50 s meranie na kartu a profil (len pri zmene)
        for i in 0..=30u64 {
            let cas = 7_000 + i * 2_000;
            let bajtov = i * 2 * 1_048_576;
            tx.send(PrikazS3::Prehravac(format!("S3_SIET cas_ms={cas} bajtov={bajtov} volne=1"))).unwrap();
        }
        assert!(
            matches!(dalsia(), SpravaS3::Zaznam(z) if z == "S3: meranie siete počas filmu – 8.3 Mb/s, uložené")
        );
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z == "S3: profil odoslaný (nové meranie siete)"));
        assert_eq!(merania(&Priecinok(d.clone())).unwrap(), vec![8_388_608]);
        assert!(log.lock().unwrap().iter().any(|x| x.1.ends_with("/capabilities")), "profil serveru");
        // priebeh na server; nová adresa od polohy → S3_ADRESA (text skrytý v {:?})
        tx.send(PrikazS3::Prehravac("S3_PRIEBEH udalost=start poloha_ms=1000".into())).unwrap();
        tx.send(PrikazS3::Prehravac("S3_NOVA_ADRESA poloha_ms=60000".into())).unwrap();
        match dalsia() {
            SpravaS3::AdresaPrehravaca(a) => {
                assert!(a.ako_text().ends_with("/api/v1/stream/x?uid=u1&exp=4102444800&sig=abc"));
                assert_eq!(format!("{a:?}"), "‹adresa prúdu›");
            }
            x => panic!("{x:?}"),
        }
        // R439: zmena stopy → nový plán od polohy so zvukom a titulkami; výber ostáva pre ďalšiu novú adresu
        // H168: iný zvuk aj pri priamom prúde = nový prehrávač (nová adresa toho istého súboru zvuk nemenila)
        tx.send(PrikazS3::Prehravac("S3_ZMENA poloha_ms=90000 zvuk=2 titulky=emb_f1_3".into())).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("zvuk 2, titulky zapnuté")));
        assert!(
            matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("stopa 2 (v pláne nie je) – nový plán servera"))
        );
        assert!(
            matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("plán direct (priamo), nový prehrávač od 90 s"))
        );
        assert!(matches!(dalsia(), SpravaS3::Film(u) if !u.hls && u.pokracovat_ms == Some(90_000)));
        tx.send(PrikazS3::Prehravac("S3_NOVA_ADRESA poloha_ms=95000".into())).unwrap();
        assert!(matches!(dalsia(), SpravaS3::AdresaPrehravaca(_)));
        // H168: zvuk „predvolený“ (OSD bez stopy) zvuk nemení; titulky vypnuté pri priamom prúde bez nového plánu
        tx.send(PrikazS3::Prehravac("S3_ZMENA poloha_ms=96000 zvuk=- titulky=-".into())).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("(bez zmeny), titulky vypnuté")));
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z == "S3: zmena titulkov – bez nového plánu"));
        // priamy film bez ďalšieho dielu
        tx.send(PrikazS3::Prehravac("S3_DALSI".into())).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("žiadny neponúka")));
        tx.send(PrikazS3::KoniecFilmu).unwrap();
        poradie(&tx);
        // HLS od začiatku; po filme koniec relácie na serveri
        tx.send(PrikazS3::Plan { polozka: "hls1".into(), od_zaciatku: true }).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("remux (HLS)")));
        assert!(matches!(dalsia(), SpravaS3::Film(u) if u.hls && u.dalsi_diel));
        // R443: zmena stopy pri HLS → nová úloha od polohy (nie S3_ADRESA)
        tx.send(PrikazS3::Prehravac("S3_ZMENA poloha_ms=60000 zvuk=2 titulky=-".into())).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("zmena stopy – zvuk 2")));
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("nový plán servera")));
        assert!(
            matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("nový prehrávač od 60 s") && !z.contains("sig="))
        );
        assert!(
            matches!(dalsia(), SpravaS3::Film(u) if u.hls && u.pokracovat_ms == Some(60_000) && u.velkost_titulkov == 2)
        );
        assert!(log.lock().unwrap().iter().any(|x| x.1 == "/api/v1/playback/plan" && x.2.contains("60000")));
        // R439: ďalší diel → relácia HLS preč, plán dielu e2 od začiatku → nová úloha
        tx.send(PrikazS3::Prehravac("S3_DALSI".into())).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("ďalší diel – žiadam plán")));
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("plán direct")));
        assert!(matches!(dalsia(), SpravaS3::Film(u) if !u.hls
            && u.popis.nazov.as_deref() == Some("Seriál") && u.popis.podnazov.as_deref() == Some("S1 E2 · Druhý")));
        tx.send(PrikazS3::KoniecFilmu).unwrap();
        poradie(&tx);
        // nepodporovaný súbor → dôvod servera do záznamu, chyba
        tx.send(PrikazS3::Plan { polozka: "zly".into(), od_zaciatku: false }).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("video_codec")));
        assert_eq!(dalsia(), SpravaS3::Chyba { operacia: "prehrať", druh: "plán" });
        let z = log.lock().unwrap().clone();
        let plany: Vec<&String> = z.iter().filter(|x| x.1 == "/api/v1/playback/plan").map(|x| &x.2).collect();
        // H168: vypnutie titulkov pri priamom prúde nový plán nežiada (predtým 9)
        assert_eq!(plany.len(), 8, "{z:?}");
        assert!(!plany[0].contains("start_ms") && plany[1].contains("\"start_ms\":60000"), "{plany:?}");
        // zmena stopy a nová adresa so zachovaným výberom
        assert!(
            plany[2].contains("\"start_ms\":90000") && plany[2].contains("\"audio_stream\":2"),
            "{plany:?}"
        );
        assert!(plany[2].contains("emb_f1_3") && plany[3].contains("\"audio_stream\":2"), "{plany:?}");
        assert!(plany[3].contains("emb_f1_3") && !plany[4].contains("audio_stream"), "{plany:?}");
        assert!(plany[4].contains("\"start_ms\":0") && plany[4].contains("hls1"), "{plany:?}");
        assert!(plany[5].contains("hls1") && plany[5].contains("\"start_ms\":60000"), "{plany:?}");
        assert!(plany[6].contains("\"e2\"") && plany[6].contains("\"start_ms\":0"), "{plany:?}");
        assert!(
            z.iter().any(|x| x.0 == "Put" && x.1 == "/api/v1/playback/progress" && x.2.contains("\"film1\""))
        );
        // H169: relácia sa ukončí pred plánom zmeny stopy (aj keď server dá to isté id) a po ďalšom diele
        assert!(z.iter().filter(|x| x.0 == "Delete" && x.1 == "/api/v1/hls/rel1").count() == 2, "{z:?}");
        // R447: vybrané externé titulky → súbor pre prehrávač (adresa nie v zázname); vložené sa nesťahujú
        tx.send(PrikazS3::Plan { polozka: "sub1".into(), od_zaciatku: true }).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("plán direct")));
        assert!(matches!(dalsia(), SpravaS3::Film(_)));
        match dalsia() {
            SpravaS3::Zaznam(z) => assert!(z == "S3: titulky st2 – 1 kB", "{z}"),
            x => panic!("{x:?}"),
        }
        match dalsia() {
            SpravaS3::Titulky(t) => {
                assert_eq!(t.id, "st2");
                assert!(t.bajty.starts_with(b"WEBVTT"));
                assert_eq!(format!("{t:?}"), format!("SuborTitulkov(st2, {} B)", t.bajty.len()));
            }
            x => panic!("{x:?}"),
        }
        assert!(log.lock().unwrap().iter().any(|x| x.1.starts_with("/api/v1/subtitles/st2.vtt")));
        tx.send(PrikazS3::KoniecFilmu).unwrap();
        poradie(&tx);
        // C 0e92a76: Verzia a Stopy z detailu – súbor, zvuk a vložené titulky emb_{súbor}_{index} v pláne
        tx.send(PrikazS3::PlanVolby {
            polozka: "film1".into(),
            od_zaciatku: true,
            subor: Some("f2".into()),
            zvuk: Some(2),
            titulky: Some(orchidea_tv::s3::StopaTitulkov::Prud(3)),
        })
        .unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("plán direct")));
        assert!(matches!(dalsia(), SpravaS3::Film(_)));
        let posledny =
            log.lock().unwrap().iter().rev().find(|x| x.1 == "/api/v1/playback/plan").cloned().unwrap();
        for c in ["\"media_file_id\":\"f2\"", "\"audio_stream\":2", "\"subtitle\":\"emb_f2_3\""] {
            assert!(posledny.2.contains(c), "{c} v {}", posledny.2);
        }
        tx.send(PrikazS3::KoniecFilmu).unwrap();
        // Pozreté → POST /items/{id}/watched, potom nový detail
        tx.send(PrikazS3::Pozrete { polozka: "film1".into(), pozrete: true }).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z == "S3: označené ako pozreté"));
        // prvý detail za beh: polia bez hodnôt (názov filmu ani id nie)
        match dalsia() {
            SpravaS3::Zaznam(z) => {
                assert!(z.starts_with("S3: detail – polia {id:t,") && !z.contains("Film jeden"), "{z}")
            }
            x => panic!("{x:?}"),
        }
        assert!(matches!(dalsia(), SpravaS3::Detail(_)));
        assert!(log.lock().unwrap().iter().any(|x| x.0 == "Post" && x.1 == "/api/v1/items/film1/watched"));
        drop(tx);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn zmena_titulkov_bez_planu() {
        let plan = |t: &str| lyra_s3::typy::rozober_plan(t.as_bytes()).unwrap();
        let priamy = plan(
            r#"{"method":"direct","url":"/s","subtitles":[{"id":"emb_1","delivery":"embedded","selected":true},
               {"id":"ext_2","delivery":"external","url":"/b.vtt"}]}"#,
        );
        let hls = plan(
            r#"{"method":"hls","url":"/h.m3u8","subtitles":[{"id":"emb_1","delivery":"embedded","selected":true},
               {"id":"ext_2","delivery":"external","url":"/b.vtt"}]}"#,
        );
        let zvol = |t: Option<&str>| VolbyFilmu {
            titulky: t.map(String::from),
            titulky_zvolene: true,
            ..Default::default()
        };
        let pred = VolbyFilmu::default();
        // priamy prúd: titulky nikdy nový plán (aj PGS kontajnera → titulky=-), zvuk áno
        assert!(!zmena_ziada_plan(&priamy, &pred, &zvol(None)));
        assert!(!zmena_ziada_plan(&priamy, &pred, &zvol(Some("ext_2"))));
        assert!(zmena_ziada_plan(&priamy, &pred, &VolbyFilmu { zvuk: Some(2), ..Default::default() }));
        // HLS: z predvolenej vloženej (server môže napáliť) → nový plán; z externej na vypnuté → nie
        assert!(zmena_ziada_plan(&hls, &pred, &zvol(None)));
        assert!(!zmena_ziada_plan(&hls, &zvol(Some("ext_2")), &zvol(None)));
        assert!(zmena_ziada_plan(&hls, &zvol(None), &zvol(Some("emb_1"))));
        // vypnuté sa líši od predvolených
        assert_eq!(vybrane_titulky(&priamy, None, true), None);
        assert_eq!(vybrane_titulky(&priamy, None, false), Some("emb_1"));
        // H117: HLS s vloženými textovými, ktoré server dá súborom – zapnúť aj vypnúť bez nového plánu (bez čiernej);
        // obrázkové PGS ďalej nový plán (server ich vpáli)
        let hls_text = plan(
            r#"{"method":"hls","url":"/h.m3u8","subtitles":[
               {"id":"emb_1","delivery":"embedded","format":"subrip","url":"/e1.srt","selected":true},
               {"id":"emb_2","delivery":"embedded","format":"pgs"},
               {"id":"emb_3","delivery":"embedded","format":"ass","url":"/e3.ass"}]}"#,
        );
        assert!(!zmena_ziada_plan(&hls_text, &pred, &zvol(None)), "vypnúť textové");
        assert!(!zmena_ziada_plan(&hls_text, &zvol(None), &zvol(Some("emb_3"))), "zapnúť textové");
        assert!(zmena_ziada_plan(&hls_text, &zvol(None), &zvol(Some("emb_2"))), "PGS sa vpaľuje");
        assert_eq!(externe_titulky(&hls_text, Some("emb_3")), Some(("emb_3".into(), "/e3.ass".into())));
        assert_eq!(externe_titulky(&hls_text, None), Some(("emb_1".into(), "/e1.srt".into())));
        assert_eq!(externe_titulky(&hls_text, Some("emb_2")), None);
        // priamy prúd: vložené textové prehrávač z kontajnera nečíta (len PGS) – súborom tiež; bez adresy nie
        let priamy_text = plan(
            r#"{"method":"direct","url":"/s","subtitles":[
               {"id":"emb_1","delivery":"embedded","format":"subrip","url":"/e1.srt","selected":true},
               {"id":"emb_2","delivery":"embedded","format":"subrip"}]}"#,
        );
        assert_eq!(externe_titulky(&priamy_text, None), Some(("emb_1".into(), "/e1.srt".into())));
        assert_eq!(externe_titulky(&priamy_text, Some("emb_2")), None);
        assert!(!zmena_ziada_plan(&priamy_text, &pred, &zvol(Some("emb_2"))));
    }

    #[test]
    fn externe_titulky_planu() {
        let plan = |t: &str| lyra_s3::typy::rozober_plan(t.as_bytes()).unwrap();
        let p = plan(
            r#"{"method":"direct","url":"/s","subtitles":[{"id":"a","delivery":"embedded","selected":true},
               {"id":"b","delivery":"external","url":"/b.vtt"}]}"#,
        );
        assert_eq!(externe_titulky(&p, None), None, "vybrané sú vložené");
        assert_eq!(externe_titulky(&p, Some("b")), Some(("b".into(), "/b.vtt".into())), "voľba z OSD");
        let p = plan(
            r#"{"method":"direct","url":"/s","subtitles":[{"id":"b","delivery":"external","url":"/b.vtt",
               "is_forced":true}]}"#,
        );
        assert_eq!(externe_titulky(&p, None), Some(("b".into(), "/b.vtt".into())), "vynútené bez vybraných");
        assert_eq!(externe_titulky(&plan(r#"{"method":"direct","url":"/s"}"#), None), None);
    }

    #[test]
    fn vlakno_s3_https_s_overenim() {
        let d = docasny("https");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "https://media.priklad.sk:8443").unwrap();
        let log: Ziadosti = Default::default();
        let l = log.clone();
        let vytvor: VytvorKlienta = Box::new(move |adresa, overenie, ulozenie| {
            // R435: https:// dostane overovač s časom zo siete (hodiny skúšky sú po 1. 11. 2026)
            assert!(overenie.is_some(), "https:// bez overovača sa nesmie");
            let otazok = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
            lyra_s3::Klient::novy(adresa, Box::new(ServerVlakna { otazok, log: l.clone() }), ulozenie)
        });
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno(
            m,
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8)),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        tx.send(PrikazS3::Parovanie { meno: "TV".into() }).unwrap();
        assert!(matches!(
            srx.recv_timeout(Duration::from_secs(10)).unwrap(),
            SpravaS3::Parovanie(orchidea_tv::s3::UdalostParovania::Kod(..))
        ));
        drop(tx);
        let _ = fs::remove_dir_all(&d);
    }

    /// ServerHello zo zložiek (RFC 8446 4.1.3) v zázname TLS.
    fn server_hello(verzia: u16, nahodne: [u8; 32], sada: u16, rozsirenia: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let mut t = 0x0303u16.to_be_bytes().to_vec();
        t.extend_from_slice(&nahodne);
        t.push(0);
        t.extend_from_slice(&sada.to_be_bytes());
        t.push(0);
        let mut r = Vec::new();
        for (typ, d) in rozsirenia {
            rozsirenie(&mut r, *typ, d);
        }
        s_dlzkou2(&mut t, &r);
        let _ = verzia;
        let mut hs = vec![2u8];
        hs.extend_from_slice(&(t.len() as u32).to_be_bytes()[1..]);
        hs.extend_from_slice(&t);
        let mut z = vec![0x16, 0x03, 0x03];
        s_dlzkou2(&mut z, &hs);
        z
    }

    /// Bočný panel S3 (C 0018141): ◀ na ľavom okraji domova ho otvorí, Späť zavrie; z knižnice „Domov“ vráti ten
    /// istý domov servera zo zásobníka (bez novej žiadosti); Moje zoznamy zatiaľ len záznam.
    #[test]
    fn relacia_bocny_panel() {
        use orchidea_tv::Kluc;
        use orchidea_tv::s3::{PolozkaNavigacie as P, UdalostDomovaS3};
        let st = stupnica();
        let (mut r, _) = RelaciaS3::nova(st, 1.0);
        let domov = lyra_s3::typy::rozober_domov(
            br#"{"blocks":[{"id":"b1","type":"row","item_ids":["m1"]}],
                "items":{"m1":{"id":"m1","kind":"movie","title":"A","images":{"poster":"/i/1"}}}}"#,
        )
        .unwrap();
        r.sprava(SpravaS3::Domov(UdalostDomovaS3::Udaje(Box::new(domov))));
        let v = r.kluc(Kluc::Vlavo);
        assert!(r.menu.v_menu() && v.krok == KrokS3::Kresli, "◀ na prvej karte = panel");
        assert!(r.kresli(&vzhlad()).is_some());
        assert_eq!(r.kluc(Kluc::Spat).krok, KrokS3::Kresli);
        assert!(!r.menu.v_menu() && matches!(r.obrazovka, ObrazovkaS3::Domov(_)));
        // panel → Seriály → knižnica nad domovom; panel → Domov → späť na ten istý domov
        r.kluc(Kluc::Vlavo);
        r.kluc(Kluc::Dole);
        r.kluc(Kluc::Dole);
        assert_eq!(r.menu.zamerana(), Some(P::Serialy));
        r.kluc(Kluc::Ok);
        assert!(
            matches!(&r.obrazovka, ObrazovkaS3::Kniznica(k) if k.zalozka() == orchidea_tv::s3::Zalozka::Serialy)
        );
        // C 1235af3: domov v zásobníku má zameranie späť (menu ho počas výberu stlmilo)
        let Some(ObrazovkaS3::Domov(d)) = r.spat.last_mut() else { panic!("domov v zásobníku") };
        assert!(!d.nastav_aktivny(true));
        r.kluc(Kluc::Vlavo);
        r.kluc(Kluc::Hore);
        r.kluc(Kluc::Hore);
        let v = r.kluc(Kluc::Ok);
        assert!(matches!(r.obrazovka, ObrazovkaS3::Domov(_)) && r.spat.is_empty() && v.prikazy.is_empty());
        // Moje zoznamy: obrazovka zoznamov a žiadosť vláknu (zoznamy zo služby sledovania)
        r.kluc(Kluc::Vlavo);
        for _ in 0..3 {
            r.kluc(Kluc::Dole);
        }
        let v = r.kluc(Kluc::Ok);
        assert_eq!(v.prikazy, vec![PrikazS3::Zoznamy]);
        assert!(matches!(r.obrazovka, ObrazovkaS3::Zoznamy(_)));
        // prepínač ikony / názvy na konci menu → voľba vláknu (uloží ju na kartu pre všetky aplikácie)
        r.kluc(Kluc::Vlavo);
        assert!(r.menu.v_menu());
        let n = r.menu.pocet();
        for _ in 0..n {
            r.kluc(Kluc::Dole);
        }
        let v = r.kluc(Kluc::Ok);
        assert!(v.prikazy.iter().any(|p| matches!(p, PrikazS3::LaveMenu(_))), "{:?}", v.prikazy);
        assert_eq!(v.krok, KrokS3::Kresli);
        // Zobraziť všetko pri rade KLÍČa „Novo pridané filmy“ → knižnica Filmy, prvá žiadosť sort=added desc
        let mut v = VysledokS3::nic();
        r.akcia(orchidea_tv::s3::AkciaS3::ZobrazVsetko("orchidea:novo-filmy".into()), &mut v);
        match v.prikazy.as_slice() {
            [PrikazS3::Polozky(f)] => {
                assert_eq!((f.triedenie.as_deref(), f.poradie.as_deref()), (Some("added"), Some("desc")))
            }
            x => panic!("{x:?}"),
        }
    }

    /// H96 (vlastník 7. 12. 21:01, C 745fcec): ľavé menu bez OK – po pokoji (hostiteľ: `potrebny_pokoj` → `pokoj`)
    /// sa zameraná časť ukáže sama a zameranie ostáva v menu; náhľad kategórie nahradí predošlý (zásobník nerastie),
    /// Domov zo zásobníka bez siete; ▶ alebo OK do obsahu (▶ pred pokojom najprv náhľad); Hľadať, dolná skupina
    /// a prepínač bez náhľadu.
    #[test]
    fn h96_menu_bez_ok_nahlad_po_pokoji() {
        use orchidea_tv::Kluc;
        use orchidea_tv::lave_menu::POKOJ_MENU_MS;
        use orchidea_tv::s3::{PolozkaNavigacie as P, UdalostDomovaS3, Zalozka};
        let polozky = |v: &VysledokS3| v.prikazy.iter().any(|p| matches!(p, PrikazS3::Polozky(_)));
        let kniznica =
            |r: &RelaciaS3, z: Zalozka| matches!(&r.obrazovka, ObrazovkaS3::Kniznica(k) if k.zalozka() == z);
        let (mut r, _) = RelaciaS3::nova(stupnica(), 1.0);
        let domov = lyra_s3::typy::rozober_domov(
            br#"{"blocks":[{"id":"b1","type":"row","item_ids":["m1"]}],
                "items":{"m1":{"id":"m1","kind":"movie","title":"A","images":{"poster":"/i/1"}}}}"#,
        )
        .unwrap();
        r.sprava(SpravaS3::Domov(UdalostDomovaS3::Udaje(Box::new(domov))));
        assert_eq!(r.potrebny_pokoj(), None, "zameraný obsah");
        r.kluc(Kluc::Vlavo);
        assert!(r.menu.v_menu());
        assert_eq!(r.potrebny_pokoj(), None, "zameraná otvorená časť");
        assert_eq!(r.pokoj().krok, KrokS3::Nic, "bez pokoja nič");
        // ▼ Filmy → po pokoji knižnica Filmy, zameranie v menu
        r.kluc(Kluc::Dole);
        assert_eq!(r.menu.zamerana(), Some(P::Filmy));
        assert_eq!(r.potrebny_pokoj(), Some(POKOJ_MENU_MS));
        let v = r.pokoj();
        assert_eq!(v.krok, KrokS3::Kresli);
        assert!(polozky(&v), "{:?}", v.prikazy);
        assert!(v.zaznam.iter().any(|z| z == "S3: náhľad menu – Filmy"), "{:?}", v.zaznam);
        assert!(kniznica(&r, Zalozka::Filmy));
        assert!(r.menu.v_menu(), "zameranie ostáva v menu");
        assert_eq!((r.menu.aktivna(), r.menu.zamerana()), (P::Filmy, Some(P::Filmy)));
        assert!(!r.obsah_aktivny(false), "obsah bez zamerania (menu zamerané)");
        assert_eq!(r.potrebny_pokoj(), None, "raz po pohybe");
        assert!(r.kresli(&vzhlad()).is_some());
        // ďalší pohyb kreslí len pás menu; náhľad Seriálov nahradí Filmy (v zásobníku len domov)
        assert_eq!(r.kluc(Kluc::Dole).krok, KrokS3::KresliMenu);
        r.pokoj();
        assert!(kniznica(&r, Zalozka::Serialy) && r.spat.len() == 1 && r.menu.v_menu());
        r.kluc(Kluc::Dole);
        assert_eq!(r.pokoj().prikazy, vec![PrikazS3::Zoznamy]);
        assert!(matches!(r.obrazovka, ObrazovkaS3::Zoznamy(_)) && r.spat.len() == 1 && r.menu.v_menu());
        // H172 (bod 4): Obľúbené – zoznam obľúbených servera S3 (tituly sa vypýtajú), zameranie v menu
        r.kluc(Kluc::Dole);
        assert_eq!((r.menu.zamerana(), r.potrebny_pokoj()), (Some(P::Oblubene), Some(POKOJ_MENU_MS)));
        let v = r.pokoj();
        assert!(
            v.prikazy.iter().any(
                |p| matches!(p, PrikazS3::PolozkyZoznamu { zoznam, .. } if zoznam == ID_OBLUBENE_SERVERA)
            ),
            "{:?}",
            v.prikazy
        );
        assert_eq!(r.aktivna_polozka(), P::Oblubene);
        assert!(r.spat.len() == 1 && r.menu.v_menu());
        // H172: Náhodný výber je časť s náhľadom – obrazovka Náhodný výber (návrhy sa vypýtajú), zameranie v menu
        r.kluc(Kluc::Dole);
        assert_eq!((r.menu.zamerana(), r.potrebny_pokoj()), (Some(P::NahodnyVyber), Some(POKOJ_MENU_MS)));
        let v = r.pokoj();
        assert!(v.prikazy.iter().any(|p| matches!(p, PrikazS3::NahodneNavrhy { .. })), "{:?}", v.prikazy);
        assert!(matches!(&r.obrazovka, ObrazovkaS3::Kniznica(k) if k.je_nahodny()) && r.spat.len() == 1);
        assert!(r.menu.v_menu());
        // Filtre (akcia), Hľadať (klávesnica), Nastavenia, Odhlásiť (dolná skupina) a prepínač – bez náhľadu
        for _ in 0..r.menu.pocet() {
            r.kluc(Kluc::Dole);
            assert_eq!(r.potrebny_pokoj(), None, "{:?}", r.menu.zamerana());
        }
        // späť na Domov: zo zásobníka, bez siete; zameranie v menu
        while r.menu.zamerana() != Some(P::Domov) {
            r.kluc(Kluc::Hore);
        }
        let v = r.pokoj();
        assert!(v.prikazy.is_empty() && v.krok == KrokS3::Kresli, "{v:?}");
        assert!(matches!(r.obrazovka, ObrazovkaS3::Domov(_)) && r.spat.is_empty() && r.menu.v_menu());
        assert!(!r.obsah_aktivny(false));
        // ▶ do obsahu ukázanej časti
        assert_eq!(r.kluc(Kluc::Vpravo).krok, KrokS3::Kresli);
        assert!(!r.menu.v_menu() && matches!(r.obrazovka, ObrazovkaS3::Domov(_)));
        assert!(!r.obsah_aktivny(true), "obsah zameraný");
        // ▶ pred uplynutím pokoja: najprv náhľad zameranej časti, potom do jej obsahu
        r.kluc(Kluc::Vlavo);
        r.kluc(Kluc::Dole);
        let v = r.kluc(Kluc::Vpravo);
        assert!(polozky(&v) && v.krok == KrokS3::Kresli, "{v:?}");
        assert!(kniznica(&r, Zalozka::Filmy) && !r.menu.v_menu());
        assert_eq!(r.potrebny_pokoj(), None);
        // OK po náhľade: do obsahu bez novej žiadosti servera
        r.kluc(Kluc::Vlavo);
        r.kluc(Kluc::Dole);
        r.pokoj();
        assert!(kniznica(&r, Zalozka::Serialy) && r.menu.v_menu());
        let v = r.kluc(Kluc::Ok);
        assert!(!polozky(&v) && !r.menu.v_menu() && kniznica(&r, Zalozka::Serialy), "{v:?}");
        // rýchly pohyb (bez pokoja medzi klávesmi) náhľad nevyvolá – len posledná zameraná časť
        r.kluc(Kluc::Vlavo);
        r.kluc(Kluc::Hore);
        r.kluc(Kluc::Hore);
        assert!(kniznica(&r, Zalozka::Serialy), "pohyb bez pokoja obsah nemení");
        let v = r.pokoj();
        assert!(v.prikazy.is_empty() && matches!(r.obrazovka, ObrazovkaS3::Domov(_)), "{v:?}");
    }

    /// H57: pohyb v ľavom menu S3 – pás menu z pamäte (obsah + podložky s tieňom, kreslia sa len položky) je bod po
    /// bode rovnaký ako celé kreslenie: 720p, 1080p (a 4K na x86-64), všetky 4 veľkosti písma, menu s názvami aj len
    /// ikony. Druhá relácia s tými istými klávesmi kreslí vždy celé (porovnanie po každom kroku bez zásahu do pamäte
    /// pásu prvej); podložky sa pri pohybe nakreslia len raz.
    /// H57-3 (C 424bb0f): pohyb na domove a v knižnici servera prenesie len zmenené časti – obraz po nich je bod
    /// po bode rovnaký ako celé kreslenie (720p a 1080p, menu ikony aj názvy, jeden krok aj dva zlúčené).
    #[test]
    fn h57_3_casti_s3_ako_cele_kreslenie() {
        use orchidea_tv::Kluc;
        use orchidea_tv::s3::{UdalostDomovaS3, UdalostKniznice, Zalozka};
        let v = vzhlad();
        let st = stupnica();
        let polozky: Vec<String> = (0..24)
            .map(|i| {
                format!(r#""m{i}":{{"id":"m{i}","kind":"movie","title":"Film {i}","year":{}}}"#, 2000 + i)
            })
            .collect();
        let ids: Vec<String> = (0..24).map(|i| format!(r#""m{i}""#)).collect();
        let domov = lyra_s3::typy::rozober_domov(
            format!(
                r#"{{"blocks":[{{"id":"b1","type":"row","item_ids":[{}]}},{{"id":"b2","type":"row","layout":"poster","item_ids":[{}]}}],"items":{{{}}}}}"#,
                ids[..12].join(","),
                ids[12..].join(","),
                polozky.join(",")
            )
            .as_bytes(),
        )
        .unwrap();
        let strana = lyra_s3::typy::rozober_stranu(
            format!(
                r#"{{"items":[{}],"next_cursor":null}}"#,
                (0..24)
                    .map(|i| format!(r#"{{"id":"k{i}","kind":"movie","title":"K {i}"}}"#))
                    .collect::<Vec<_>>()
                    .join(",")
            )
            .as_bytes(),
        )
        .unwrap();
        for (mierka, rozbalene, kniznica) in
            [(2.0 / 3.0, false, false), (1.0, true, false), (2.0 / 3.0, false, true), (1.0, false, true)]
        {
            let meno = format!("{mierka} menu názvy {rozbalene} knižnica {kniznica}");
            let nova = || {
                let (mut r, _) = RelaciaS3::nova(st, mierka);
                r.sprava(SpravaS3::Domov(UdalostDomovaS3::Udaje(Box::new(domov.clone()))));
                // menu s názvami: prepínač na konci menu, potom ▶ späť do obsahu
                if rozbalene != r.menu.rozbalene() {
                    r.kluc(Kluc::Vlavo);
                    for _ in 0..r.menu.pocet() {
                        r.kluc(Kluc::Dole);
                    }
                    r.kluc(Kluc::Ok);
                    r.kluc(Kluc::Vpravo);
                    assert!(r.menu.rozbalene() == rozbalene && !r.menu.v_menu());
                }
                if kniznica {
                    let mut v = VysledokS3::nic();
                    r.otvor(
                        ObrazovkaS3::Kniznica(Box::new(orchidea_tv::s3::KniznicaS3::nova(
                            st,
                            Zalozka::Filmy,
                        ))),
                        &mut v,
                    );
                    r.ziadosti(&mut v, false);
                    let f = v
                        .prikazy
                        .iter()
                        .find_map(|p| match p {
                            PrikazS3::Polozky(f) => Some(f.clone()),
                            _ => None,
                        })
                        .expect("strana knižnice");
                    r.sprava(SpravaS3::Kniznica(UdalostKniznice::Strana(f, Box::new(strana.clone()))));
                    r.kluc(Kluc::Dole);
                }
                r
            };
            let (mut r, mut vzor) = (nova(), nova());
            let k = r.kresli(&v).unwrap();
            let (sirka, vyska) = (k.p.sirka, k.p.vyska);
            let mut tv = k.p.body;
            let prenes =
                |tv: &mut Vec<u32>, casti: &[(orchidea_tv::navigacia::Obdlznik, orchidea_pismo::Platno)]| {
                    for (c, p) in casti {
                        let (x0, y0) = ((c.x * mierka).round() as usize, (c.y * mierka).round() as usize);
                        assert!(x0 + p.sirka <= sirka && y0 + p.vyska <= vyska);
                        for y in 0..p.vyska {
                            let i = (y0 + y) * sirka + x0;
                            tv[i..i + p.sirka].copy_from_slice(&p.body[y * p.sirka..(y + 1) * p.sirka]);
                        }
                    }
                };
            let mut s_castami = 0;
            // H71: aj posun radu doprava (obsah pod pásom menu sa mení) – časti s menu, nie celé kreslenie
            let mut klavesy =
                vec![Kluc::Vpravo, Kluc::Vpravo, Kluc::Dole, Kluc::Vpravo, Kluc::Hore, Kluc::Vpravo];
            klavesy.extend([Kluc::Vpravo; 9]);
            klavesy.extend([Kluc::Vlavo; 9]);
            for kl in klavesy {
                let krok = r.kluc(kl).krok;
                assert_eq!(vzor.kluc(kl).krok, krok, "{meno} {kl:?}");
                match krok {
                    KrokS3::Nic => continue,
                    KrokS3::KresliOblast { casti } => match r.kresli_casti(&v, &casti) {
                        Some(c) => {
                            s_castami += 1;
                            prenes(&mut tv, &c);
                        }
                        None => panic!("{meno} {kl:?}: celé kreslenie ({:?})", r.vezmi_dovod_celeho()),
                    },
                    KrokS3::Kresli => tv = r.kresli(&v).unwrap().p.body,
                    x => panic!("{meno} {kl:?}: {x:?}"),
                }
                let cele = vzor.kresli(&v).unwrap().p.body;
                let rozdiel = tv.iter().zip(cele.iter()).filter(|(a, b)| a != b).count();
                assert_eq!(rozdiel, 0, "{meno} {kl:?}: {rozdiel} bodov iných ako celé kreslenie");
            }
            assert!(s_castami >= 20, "{meno}: krokov len s časťami {s_castami}");
            // dva kroky naraz (podržaná šípka) – časti oboch klávesov; aj od prvej karty (tieň pod menu → celé)
            for zaciatok in [false, true] {
                if zaciatok {
                    // H121: hlavička knižnice má jediný prvok („Filtre:“) – v knižnici od prvej karty
                    let od: &[Kluc] =
                        if kniznica { &[Kluc::Zaciatok] } else { &[Kluc::Zaciatok, Kluc::Hore] };
                    for &kl in od {
                        r.kluc(kl);
                        vzor.kluc(kl);
                    }
                    tv = r.kresli(&v).unwrap().p.body;
                }
                let mut spolu = r.kluc(Kluc::Vpravo);
                spolu.pridaj(r.kluc(Kluc::Vpravo));
                vzor.kluc(Kluc::Vpravo);
                vzor.kluc(Kluc::Vpravo);
                let KrokS3::KresliOblast { casti } = &spolu.krok else { panic!("{meno}: {:?}", spolu.krok) };
                match r.kresli_casti(&v, casti) {
                    Some(c) => prenes(&mut tv, &c),
                    None => tv = r.kresli(&v).unwrap().p.body,
                }
                let cele = vzor.kresli(&v).unwrap().p.body;
                let rozdiel = tv.iter().zip(cele.iter()).filter(|(a, b)| a != b).count();
                assert_eq!(rozdiel, 0, "{meno}: dva kroky od začiatku {zaciatok}");
            }
        }
        // zlúčenie: oblasť + pás menu → celé; oblasť + plagát (celé) → celé
        let s = |k: KrokS3| VysledokS3 { krok: k, prikazy: Vec::new(), zaznam: Vec::new() };
        let o = orchidea_tv::navigacia::Obdlznik::novy(0.0, 0.0, 10.0, 10.0);
        let o2 = orchidea_tv::navigacia::Obdlznik::novy(50.0, 0.0, 10.0, 10.0);
        let mut a = s(KrokS3::KresliOblast { casti: vec![o] });
        a.pridaj(s(KrokS3::KresliOblast { casti: vec![o2] }));
        assert_eq!(a.krok, KrokS3::KresliOblast { casti: vec![o, o2] }, "časti oboch klávesov");
        a.pridaj(s(KrokS3::KresliMenu));
        assert_eq!(a.krok, KrokS3::Kresli);
        let mut a = s(KrokS3::KresliOblast { casti: vec![o] });
        a.pridaj(s(KrokS3::Kresli));
        assert_eq!(a.krok, KrokS3::Kresli);
        let mut a = s(KrokS3::Kresli);
        a.pridaj(s(KrokS3::KresliOblast { casti: vec![o] }));
        assert_eq!(a.krok, KrokS3::Kresli);
    }

    /// H57-3 (C e2b4f43): pohyb medzi kartami Moje zoznamy prenesie len zmenené časti – bod po bode ako celé.
    #[test]
    fn h57_3_casti_mojich_zoznamov_ako_cele_kreslenie() {
        use orchidea_tv::Kluc;
        use orchidea_tv::s3::{PolozkaNavigacie as P, UdalostZoznamov, ZoznamTitulov};
        let v = vzhlad();
        let st = stupnica();
        for mierka in [2.0 / 3.0, 1.0] {
            let nova = || {
                let (mut r, _) = RelaciaS3::nova(st, mierka);
                let mut x = VysledokS3::nic();
                r.otvor_z_panela(P::MojeZoznamy, &mut x);
                let z = (0..9)
                    .map(|i| ZoznamTitulov {
                        id: format!("z{i}"),
                        meno: format!("Zoznam {i}"),
                        pocet: Some(i),
                        ..Default::default()
                    })
                    .collect();
                r.sprava(SpravaS3::Zoznamy(UdalostZoznamov::Zoznamy(z)));
                r
            };
            let (mut r, mut vzor) = (nova(), nova());
            let k = r.kresli(&v).unwrap();
            let sirka = k.p.sirka;
            let mut tv = k.p.body;
            let mut s_castami = 0;
            for kl in [Kluc::Vpravo, Kluc::Dole, Kluc::Vlavo, Kluc::Dole, Kluc::Hore, Kluc::Hore, Kluc::Dole]
            {
                let krok = r.kluc(kl).krok;
                vzor.kluc(kl);
                match krok {
                    KrokS3::Nic => continue,
                    KrokS3::KresliOblast { casti } => match r.kresli_casti(&v, &casti) {
                        Some(c) => {
                            s_castami += 1;
                            for (o, p) in &c {
                                let (x0, y0) =
                                    ((o.x * mierka).round() as usize, (o.y * mierka).round() as usize);
                                for y in 0..p.vyska {
                                    let i = (y0 + y) * sirka + x0;
                                    tv[i..i + p.sirka]
                                        .copy_from_slice(&p.body[y * p.sirka..(y + 1) * p.sirka]);
                                }
                            }
                        }
                        None => tv = r.kresli(&v).unwrap().p.body,
                    },
                    KrokS3::Kresli => tv = r.kresli(&v).unwrap().p.body,
                    x => panic!("{mierka} {kl:?}: {x:?}"),
                }
                let cele = vzor.kresli(&v).unwrap().p.body;
                let rozdiel = tv.iter().zip(cele.iter()).filter(|(a, b)| a != b).count();
                assert_eq!(rozdiel, 0, "{mierka} {kl:?}: {rozdiel} bodov iných ako celé kreslenie");
            }
            // karta v prvom stĺpci siaha tieňom pod pás menu – tam celé kreslenie (obsah pod menu sa mení)
            assert!(s_castami >= 1, "{mierka}: krokov len s časťami {s_castami}");
        }
    }

    /// H62: domov → (pohyb výrezmi) → detail → Späť: obraz domova z pamäte relácie bez kreslenia, bod po bode ako
    /// nové kreslenie; iný vzhľad alebo zmena domova v zásobníku → celé kreslenie.
    #[test]
    fn h62_navrat_zo_zasobnika_z_pamate() {
        use orchidea_tv::Kluc;
        use orchidea_tv::s3::{UdalostDetailuS3, UdalostDomovaS3};
        let v = vzhlad();
        let st = stupnica();
        let polozky: Vec<String> =
            (0..12).map(|i| format!(r#""m{i}":{{"id":"m{i}","kind":"movie","title":"Film {i}"}}"#)).collect();
        let ids: Vec<String> = (0..12).map(|i| format!(r#""m{i}""#)).collect();
        let domov = lyra_s3::typy::rozober_domov(
            format!(
                r#"{{"blocks":[{{"id":"b1","type":"row","item_ids":[{}]}}],"items":{{{}}}}}"#,
                ids.join(","),
                polozky.join(",")
            )
            .as_bytes(),
        )
        .unwrap();
        // hostiteľ: celé kreslenie (kreslič späť relácii), výrezy do obrazu
        let nakresli = |r: &mut RelaciaS3| {
            let k = r.kresli(&v).unwrap();
            let body = k.p.body.clone();
            r.vrat_kreslic(k);
            body
        };
        let kroky = [Kluc::Vpravo, Kluc::Vpravo, Kluc::Vpravo];
        let nova = || {
            let (mut r, _) = RelaciaS3::nova(st, 1.0);
            r.sprava(SpravaS3::Domov(UdalostDomovaS3::Udaje(Box::new(domov.clone()))));
            r
        };
        let (mut r, mut vzor) = (nova(), nova());
        let mut tv = nakresli(&mut r);
        let sirka = 1920;
        for kl in kroky {
            vzor.kluc(kl);
            match r.kluc(kl).krok {
                KrokS3::KresliOblast { casti } => match r.kresli_casti(&v, &casti) {
                    Some(c) => {
                        for (o, p) in &c {
                            let (x0, y0) = (o.x.round() as usize, o.y.round() as usize);
                            for y in 0..p.vyska {
                                let i = (y0 + y) * sirka + x0;
                                tv[i..i + p.sirka].copy_from_slice(&p.body[y * p.sirka..(y + 1) * p.sirka]);
                            }
                        }
                    }
                    None => tv = nakresli(&mut r),
                },
                KrokS3::Kresli => tv = nakresli(&mut r),
                KrokS3::Nic => {}
                x => panic!("{x:?}"),
            }
        }
        // OK na karte → detail od vlákna (domov ide do zásobníka aj s obrazom)
        let ok = r.kluc(Kluc::Ok);
        let Some(PrikazS3::Polozka(id)) = ok.prikazy.first().cloned() else { panic!("{:?}", ok.prikazy) };
        let d = lyra_s3::typy::rozober_detail(
            format!(r#"{{"id":"{id}","kind":"movie","title":"F"}}"#).as_bytes(),
        )
        .unwrap();
        assert_eq!(
            r.sprava(SpravaS3::Detail(UdalostDetailuS3::Udaje(Box::new(d.clone())))).krok,
            KrokS3::Kresli
        );
        assert_eq!(r.obrazy.len(), 1, "obraz domova v zásobníku");
        nakresli(&mut r);
        // Späť → obraz domova z pamäte (bez kreslenia), bod po bode ako nové kreslenie
        assert_eq!(r.kluc(Kluc::Spat).krok, KrokS3::Kresli);
        assert!(r.navrat.is_some(), "návrat z pamäte");
        let z_pamate = nakresli(&mut r);
        let cele = vzor.kresli(&v).unwrap().p.body;
        assert_eq!(
            z_pamate.iter().zip(cele.iter()).filter(|(a, b)| a != b).count(),
            0,
            "obraz z pamäte = celé"
        );
        assert_eq!(z_pamate, tv, "to isté, čo bolo na televízore");
        // druhý raz: domov → detail → iný vzhľad → Späť kreslí celé
        r.kluc(Kluc::Ok);
        r.sprava(SpravaS3::Detail(UdalostDetailuS3::Udaje(Box::new(d.clone()))));
        nakresli(&mut r);
        assert_eq!(r.kluc(Kluc::Spat).krok, KrokS3::Kresli);
        let tema2 = orchidea_tv::kreslenie::Vzhlad { tema: orchidea_vzhlad::tema::TEMY[1], ..vzhlad() };
        assert!(r.navrat.is_some());
        let k = r.kresli(&tema2).unwrap();
        assert!(r.navrat.is_none());
        let cele2 = vzor.kresli(&tema2).unwrap().p.body;
        assert_eq!(k.p.body, cele2, "iný vzhľad – nové kreslenie");
    }

    #[test]
    fn h57_pas_menu_s3_ako_cele_kreslenie() {
        use orchidea_tv::Kluc;
        use orchidea_tv::s3::UdalostDomovaS3;
        use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
        let v = vzhlad();
        let domov = lyra_s3::typy::rozober_domov(
            br#"{"blocks":[{"id":"b1","type":"row","item_ids":["m1","m2","m3"]},
                {"id":"b2","type":"row","layout":"poster","item_ids":["m2","m3"]}],
                "items":{"m1":{"id":"m1","kind":"movie","title":"Alfa","images":{"poster":"/i/1"}},
                         "m2":{"id":"m2","kind":"movie","title":"Beta","images":{"poster":"/i/2"}},
                         "m3":{"id":"m3","kind":"series","title":"Gama","images":{"poster":"/i/3"}}}}"#,
        )
        .unwrap();
        let mut rezimy = vec![("720p", 2.0 / 3.0), ("1080p", 1.0)];
        if cfg!(target_arch = "x86_64") {
            rezimy.push(("4K", 2.0));
        }
        for (rezim, mierka) in rezimy {
            for vp in VelkostPisma::VSETKY {
                let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
                for prepnut in [false, true] {
                    let meno = format!("{rezim} {vp:?} prepnuté menu {prepnut}");
                    let nova = || {
                        let (mut r, _) = RelaciaS3::nova(st, mierka);
                        r.sprava(SpravaS3::Domov(UdalostDomovaS3::Udaje(Box::new(domov.clone()))));
                        r
                    };
                    let (mut r, mut vzor) = (nova(), nova());
                    // do menu (celé kreslenie – obsah bez zamerania), voliteľne prepínač ikony ↔ názvy
                    let mut uvod = vec![Kluc::Vlavo];
                    if prepnut {
                        uvod.extend(std::iter::repeat_n(Kluc::Dole, r.menu.pocet()));
                        uvod.push(Kluc::Ok);
                    }
                    for kl in &uvod {
                        r.kluc(*kl);
                        vzor.kluc(*kl);
                    }
                    assert!(r.menu.v_menu(), "{meno}");
                    let k = r.kresli(&v).unwrap();
                    let sirka = k.p.sirka;
                    assert_eq!(
                        (sirka, k.p.vyska),
                        ((1920.0 * mierka).round() as usize, (1080.0 * mierka).round() as usize),
                        "{meno}"
                    );
                    let mut tv = k.p.body;
                    let mut pasov = 0;
                    for kl in [Kluc::Dole, Kluc::Dole, Kluc::Hore, Kluc::Dole, Kluc::Zaciatok, Kluc::Dole] {
                        let krok = r.kluc(kl).krok;
                        assert_eq!(vzor.kluc(kl).krok, krok, "{meno} {kl:?}");
                        match krok {
                            KrokS3::Nic => continue,
                            KrokS3::KresliMenu => {}
                            x => panic!("{meno} {kl:?}: pohyb v menu {x:?}"),
                        }
                        let uzky = r.menu.oblast().w < 1920.0;
                        let (pas, x0, y0) = r.kresli_menu(&v).expect("pás menu z pamäte");
                        assert_eq!((x0, y0), (0, 0), "{meno}");
                        if uzky {
                            assert!(pas.sirka < sirka, "{meno}: pás {} z {sirka}", pas.sirka);
                        }
                        for y in 0..pas.vyska {
                            let z = (y0 + y) * sirka + x0;
                            tv[z..z + pas.sirka]
                                .copy_from_slice(&pas.body[y * pas.sirka..(y + 1) * pas.sirka]);
                        }
                        pasov += 1;
                        let cele = vzor.kresli(&v).unwrap().p.body;
                        let rozdiel = tv.iter().zip(cele.iter()).filter(|(a, b)| a != b).count();
                        assert_eq!(rozdiel, 0, "{meno} {kl:?}: {rozdiel} bodov iných ako celé kreslenie");
                    }
                    assert!(pasov >= 3, "{meno}: pohybov v menu {pasov}");
                    let p = r.pas_menu.as_ref().expect("pás");
                    assert_eq!(p.kreslenia_podloziek, 1, "{meno}: podložky z pamäte");
                    // správa vlákna (plagát, údaje – hostiteľ môže kreslenie odložiť) – pás z pamäte už nie
                    r.sprava(SpravaS3::Zaznam("x".into()));
                    assert!(r.kresli_menu(&v).is_none(), "{meno}: po správe celé kreslenie");
                    assert!(r.kresli(&v).is_some() && r.kresli_menu(&v).is_some(), "{meno}");
                    // ▶ späť do obsahu – obsah znova so zameraním (celé kreslenie), pás sa zahodí
                    assert_eq!(r.kluc(Kluc::Vpravo).krok, KrokS3::Kresli, "{meno}");
                    assert!(r.kresli_menu(&v).is_none() && r.kresli(&v).is_some() && r.pas_menu.is_none());
                }
            }
        }
        // H57: zlúčené výsledky – celé kreslenie má prednosť pred pásom, iný krok pred kreslením
        let s = |k: KrokS3| VysledokS3 { krok: k, prikazy: Vec::new(), zaznam: Vec::new() };
        for (a, b, c) in [
            (KrokS3::Nic, KrokS3::KresliMenu, KrokS3::KresliMenu),
            (KrokS3::KresliMenu, KrokS3::Nic, KrokS3::KresliMenu),
            (KrokS3::KresliMenu, KrokS3::Kresli, KrokS3::Kresli),
            (KrokS3::Kresli, KrokS3::KresliMenu, KrokS3::Kresli),
            (KrokS3::KresliMenu, KrokS3::Zavriet, KrokS3::Zavriet),
        ] {
            let mut x = s(a.clone());
            x.pridaj(s(b.clone()));
            assert_eq!(x.krok, c, "{a:?} + {b:?}");
        }
    }

    /// H70 (vlastník 7. 12. 21:01 a 21:10 na 02): v poli Hľadať ◀ z prvého stĺpca klávesnice aj zo záložiek presunie
    /// zameranie do ľavého menu (predtým pri písaní nikam); Späť ovládača vráti z klávesnice na záložky; Domov zavrie
    /// celú reláciu z každej hĺbky – detail filmu nad knižnicou, knižnica, menu, písanie.
    #[test]
    fn h70_hladanie_vlavo_do_menu_a_domov_z_hlbky() {
        use orchidea_tv::Kluc;
        use orchidea_tv::s3::{PolozkaNavigacie as P, UdalostDetailuS3, UdalostDomovaS3, UdalostKniznice};
        let st = stupnica();
        let novy = || {
            let (mut r, _) = RelaciaS3::nova(st, 1.0);
            let domov = lyra_s3::typy::rozober_domov(
                br#"{"blocks":[{"id":"b1","type":"row","layout":"poster","item_ids":["m1"]}],
                    "items":{"m1":{"id":"m1","kind":"movie","title":"A","images":{"poster":"/i/1"}}}}"#,
            )
            .unwrap();
            r.sprava(SpravaS3::Domov(UdalostDomovaS3::Udaje(Box::new(domov))));
            r
        };
        // menu → Hľadať → OK: písanie, zameranie na klávesnici
        let do_hladania = |r: &mut RelaciaS3| {
            r.kluc(Kluc::Vlavo);
            for _ in 0..10 {
                if r.menu.zamerana() == Some(P::Hladat) {
                    break;
                }
                r.kluc(Kluc::Dole);
            }
            assert_eq!(r.menu.zamerana(), Some(P::Hladat));
            r.kluc(Kluc::Ok);
            assert!(r.pise_text() && !r.menu.v_menu());
        };
        let mut r = novy();
        do_hladania(&mut r);
        // napísané písmeno a ◀ z prvého stĺpca klávesnice → ľavé menu
        r.kluc(Kluc::Znak('m'));
        let v = r.kluc(Kluc::Vlavo);
        assert!(r.menu.v_menu(), "◀ z klávesnice do menu");
        assert_eq!(v.krok, KrokS3::Kresli);
        // ▶ späť do obsahu (písanie ostáva), Späť ovládača: z klávesnice na záložky, ◀ zo záložiek do menu
        r.kluc(Kluc::Vpravo);
        assert!(!r.menu.v_menu() && r.pise_text());
        r.kluc(Kluc::Spat);
        assert!(!r.menu.v_menu());
        for _ in 0..3 {
            r.kluc(Kluc::Vlavo);
        }
        assert!(r.menu.v_menu(), "◀ zo záložiek do menu");
        // Domov z písania zavrie reláciu
        r.kluc(Kluc::Vpravo);
        assert_eq!(r.kluc(Kluc::Domov).krok, KrokS3::Zavriet);
        // Domov z detailu filmu (knižnica → detail, zásobník 2)
        let mut r = novy();
        r.kluc(Kluc::Vlavo);
        r.kluc(Kluc::Dole);
        let v = r.kluc(Kluc::Ok);
        // H95: žánre pre panel filtrov (raz za reláciu) pred prvou stranou
        let f = match v.prikazy.as_slice() {
            [PrikazS3::Zanre, PrikazS3::Polozky(f), ..] => f.clone(),
            x => panic!("{x:?}"),
        };
        let strana = lyra_s3::typy::rozober_stranu(
            br#"{"items":[{"id":"k1","kind":"movie","title":"K","images":{"poster":"/i/k1"}}],"next_cursor":null}"#,
        )
        .unwrap();
        r.sprava(SpravaS3::Kniznica(UdalostKniznice::Strana(f, Box::new(strana))));
        r.kluc(Kluc::Dole);
        r.kluc(Kluc::Ok);
        let d = lyra_s3::typy::rozober_detail(br#"{"id":"k1","kind":"movie","title":"K"}"#).unwrap();
        r.sprava(SpravaS3::Detail(UdalostDetailuS3::Udaje(Box::new(d))));
        assert!(matches!(r.obrazovka, ObrazovkaS3::Detail(_)) && r.spat.len() == 2);
        assert_eq!(r.kluc(Kluc::Domov).krok, KrokS3::Zavriet);
        assert!(r.spat.is_empty() && !r.kresli_sa());
        // Domov zo zameraného ľavého menu
        let mut r = novy();
        r.kluc(Kluc::Vlavo);
        assert!(r.menu.v_menu());
        assert_eq!(r.kluc(Kluc::Domov).krok, KrokS3::Zavriet);
    }

    #[test]
    fn relacia_kniznica_a_hladanie() {
        use orchidea_tv::Kluc;
        use orchidea_tv::s3::{UdalostDetailuS3, UdalostDomovaS3, UdalostKniznice, Zalozka};
        let st = stupnica();
        let (mut r, _) = RelaciaS3::nova(st, 1.0);
        let domov = lyra_s3::typy::rozober_domov(
            br#"{"blocks":[{"id":"b1","type":"row","layout":"poster","item_ids":["m1"]}],
                "items":{"m1":{"id":"m1","kind":"movie","title":"A","images":{"poster":"/i/1"}}}}"#,
        )
        .unwrap();
        r.sprava(SpravaS3::Domov(UdalostDomovaS3::Udaje(Box::new(domov))));
        // ◀ na domove → bočný panel (H190: Ponuka na karte = Obľúbené); ▼ na Filmy, OK → knižnica Filmy a hneď žiadosť o prvú stranu
        let v = r.kluc(Kluc::Vlavo);
        assert_eq!(v.krok, KrokS3::Kresli);
        assert!(r.menu.v_menu() && v.prikazy.is_empty());
        // H57: pohyb v menu = len pás menu
        assert_eq!(r.kluc(Kluc::Dole).krok, KrokS3::KresliMenu);
        let v = r.kluc(Kluc::Ok);
        assert!(!r.menu.v_menu());
        assert_eq!(v.krok, KrokS3::Kresli);
        // (H42: plagáty domova, ktoré ešte neprišli, sa zrušia – prázdny zoznam; H95: najprv žánre pre filtre)
        let f = match v.prikazy.as_slice() {
            [PrikazS3::Zanre, PrikazS3::Polozky(f), PrikazS3::Obrazky { ziadosti, .. }]
                if ziadosti.is_empty() =>
            {
                f.clone()
            }
            x => panic!("{x:?}"),
        };
        assert_eq!(f.druh.as_deref(), Some("movie"));
        assert!(!r.pise_text() && r.najblizsi_termin().is_none());
        // strana prišla → plagáty
        let strana = lyra_s3::typy::rozober_stranu(
            br#"{"items":[{"id":"k1","kind":"movie","title":"K","images":{"poster":"/i/k1"}}],"next_cursor":null}"#,
        )
        .unwrap();
        let v = r.sprava(SpravaS3::Kniznica(UdalostKniznice::Strana(f, Box::new(strana))));
        assert!(
            v.prikazy.iter().any(
                |p| matches!(p, PrikazS3::Obrazky { ziadosti, .. } if ziadosti.iter().any(|z| z.id == "k1"))
            ),
            "{:?}",
            v.prikazy
        );
        // OK na karte → detail nad knižnicou; Späť → knižnica; Späť → domov servera (relácia ostáva)
        // zameranie začína na záložkách – dole do mriežky
        r.kluc(Kluc::Dole);
        // H117: detail hneď zo súhrnu karty knižnice, server ho doplní
        let v = r.kluc(Kluc::Ok);
        assert!(v.prikazy.contains(&PrikazS3::Polozka("k1".into())), "{:?}", v.prikazy);
        assert!(matches!(r.obrazovka, ObrazovkaS3::Detail(_)));
        let d = lyra_s3::typy::rozober_detail(br#"{"id":"k1","kind":"movie","title":"K"}"#).unwrap();
        assert_eq!(r.sprava(SpravaS3::Detail(UdalostDetailuS3::Udaje(Box::new(d)))).krok, KrokS3::Kresli);
        assert!(matches!(r.obrazovka, ObrazovkaS3::Detail(_)) && r.spat.len() == 2);
        // (H42: knižnica znova vypýta plagát, ktorý ešte nemá – zoznam pre službu plagátov)
        let v = r.kluc(Kluc::Spat);
        assert_eq!(v.krok, KrokS3::Kresli);
        assert!(v.prikazy.iter().all(|p| matches!(p, PrikazS3::Obrazky { .. })), "{:?}", v.prikazy);
        assert!(matches!(r.obrazovka, ObrazovkaS3::Kniznica(_)));
        // Späť z mriežky ide najprv na záložky (C), zo záložiek zavrie knižnicu
        for _ in 0..3 {
            if matches!(r.obrazovka, ObrazovkaS3::Domov(_)) {
                break;
            }
            // H57-3: na záložky len oblasť, zatvorenie knižnice celé
            assert!(matches!(r.kluc(Kluc::Spat).krok, KrokS3::Kresli | KrokS3::KresliOblast { .. }));
        }
        assert!(matches!(r.obrazovka, ObrazovkaS3::Domov(_)) && r.spat.is_empty());
        // hľadanie: písanie čaká na pauzu 0,6 s, potom jedna žiadosť s posledným textom
        r.otvor(
            ObrazovkaS3::Kniznica(Box::new(orchidea_tv::s3::KniznicaS3::nova(st, Zalozka::Hladat))),
            &mut VysledokS3::nic(),
        );
        assert!(r.pise_text());
        r.ziadosti(&mut VysledokS3::nic(), false);
        for c in ['m', 'a', 't'] {
            let v = r.kluc(Kluc::Znak(c));
            assert!(!v.prikazy.iter().any(|p| matches!(p, PrikazS3::Polozky(_))), "{:?}", v.prikazy);
        }
        let t = r.najblizsi_termin().expect("čakajúce hľadanie");
        assert!(r.termin(t - Duration::from_millis(1)).prikazy.is_empty());
        let v = r.termin(t);
        match v.prikazy.as_slice() {
            [PrikazS3::Polozky(f)] => assert_eq!(f.hladaj.as_deref(), Some("mat")),
            x => panic!("{x:?}"),
        }
        assert!(r.najblizsi_termin().is_none());
        // Domov zavrie celú reláciu
        let v = r.kluc(Kluc::Domov);
        assert_eq!(v.krok, KrokS3::Zavriet);
        assert!(r.spat.is_empty() && !r.kresli_sa());
    }

    fn suhrn(nazov: &str) -> lyra_s3::SuhrnPolozky {
        lyra_s3::SuhrnPolozky {
            id: "p1".into(),
            druh: lyra_s3::DruhPolozky::Film,
            nazov: nazov.into(),
            povodny_nazov: None,
            rok: None,
            popis: None,
            hodnotenie: None,
            obrazky: Default::default(),
            dostupne: true,
            odznaky: Vec::new(),
            krajiny: Vec::new(),
            zamknute: false,
            serial_id: None,
            serial_nazov: None,
            cislo_sezony: None,
            cislo_dielu: None,
            cislo_dielu_do: None,
            pocet_verzii: None,
            pouzivatel: Default::default(),
        }
    }

    #[test]
    fn nazov_filmu_a_dielu_pre_osd() {
        let mut s = lyra_s3::SuhrnPolozky { rok: Some(2019), ..suhrn("Film") };
        assert_eq!(nazov_pre_osd(&s), (Some("Film".into()), Some("2019".into())));
        s = lyra_s3::SuhrnPolozky {
            druh: lyra_s3::DruhPolozky::Diel,
            serial_nazov: Some("Seriál".into()),
            cislo_sezony: Some(1),
            cislo_dielu: Some(3),
            ..suhrn("Pilot")
        };
        assert_eq!(nazov_pre_osd(&s), (Some("Seriál".into()), Some("S1 E3 · Pilot".into())));
        s.cislo_dielu_do = Some(4);
        assert_eq!(nazov_pre_osd(&s).1.as_deref(), Some("S1 E3–4 · Pilot"));
        s.serial_nazov = None;
        s.nazov = " ".into();
        assert_eq!(nazov_pre_osd(&s), (Some("S1 E3–4".into()), None));
        s.nazov = "x".repeat(300);
        assert_eq!(nazov_pre_osd(&s).0.unwrap().chars().count(), NAJVIAC_ZNAKOV_NAZVU);
    }

    #[test]
    fn velkost_titulkov_na_karte() {
        use orchidea_tv::s3::VelkostTitulkov as V;
        let d = std::env::temp_dir().join(format!("s3-titulky-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(velkost_titulkov(&d), V::Stredne, "bez slotu stredné");
        for v in V::VSETKY {
            uloz_velkost_titulkov(&d, v).unwrap();
            assert_eq!(velkost_titulkov(&d), v);
        }
        zapis_slot(&d, TITULKY, b"v1 9").unwrap();
        assert_eq!(velkost_titulkov(&d), V::Stredne, "neznáma hodnota → stredné");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn jazyk_v_predvolbach() {
        use orchidea_media::json::Json;
        let mut j =
            Json::Objekt(vec![("audio_language".into(), Json::Text("sk".into())), ("x".into(), Json::Null)]);
        assert_eq!(jazyk_z_predvolieb(&j, KLUCE_JAZYKA_ZVUKU), Some("sk".into()));
        assert_eq!(jazyk_z_predvolieb(&j, KLUCE_JAZYKA_TITULKOV), None);
        assert!(nastav_jazyk(&mut j, KLUCE_JAZYKA_ZVUKU, Json::Text("cs".into())));
        assert_eq!(jazyk_z_predvolieb(&j, KLUCE_JAZYKA_ZVUKU), Some("cs".into()));
        assert!(!nastav_jazyk(&mut j, KLUCE_JAZYKA_TITULKOV, Json::Null), "neznámy kľúč sa nepridáva");
        assert!(!nastav_jazyk(&mut Json::Pole(vec![]), KLUCE_JAZYKA_ZVUKU, Json::Null));
    }

    /// Vlastník 6. 12.: Nastavenia → Server médií – bez adresy zadanie adresy; spárovaný → profil a rovno
    /// nastavenia S3 (nie domov servera); Späť z nich zavrie reláciu.
    #[test]
    fn relacia_z_nastaveni_systemu() {
        use orchidea_tv::Kluc;
        let st = stupnica();
        let (mut r, p) = RelaciaS3::nova_na_nastaveniach(st, 1.0);
        assert_eq!(p, vec![PrikazS3::Stav]);
        let v = r.sprava(SpravaS3::Stav { server: false, sparovane: false });
        assert!(matches!(r.obrazovka, ObrazovkaS3::Adresa(_)) && v.krok == KrokS3::Kresli);
        let v = r.sprava(SpravaS3::Stav { server: true, sparovane: true });
        assert_eq!(v.prikazy, vec![PrikazS3::Profil, PrikazS3::Nastavenia]);
        let v = r.sprava(SpravaS3::Nastavenia(Box::default()));
        assert_eq!(v.krok, KrokS3::Kresli);
        assert!(v.zaznam.iter().any(|z| z == "S3: nastavenia (z Nastavení)"));
        assert!(matches!(r.obrazovka, ObrazovkaS3::Nastavenia(_)) && r.spat.is_empty());
        // ďalšie údaje nastavení (napr. po zmene jazyka) obrazovku neotvárajú znova
        r.sprava(SpravaS3::Nastavenia(Box::default()));
        assert!(matches!(r.obrazovka, ObrazovkaS3::Nastavenia(_)));
        assert_eq!(r.kluc(Kluc::Spat).krok, KrokS3::Zavriet);
        // bežná relácia (dlaždica) ide po spojení na domov servera
        let (mut r, _) = RelaciaS3::nova(st, 1.0);
        let v = r.sprava(SpravaS3::Stav { server: true, sparovane: true });
        assert_eq!(v.prikazy, vec![PrikazS3::Profil, PrikazS3::Domov]);
    }

    #[test]
    fn relacia_nastavenia() {
        use orchidea_tv::Kluc;
        use orchidea_tv::s3::{PrikazNastaveni, UdajeNastaveni, Zalozka};
        let st = stupnica();
        let (mut r, _) = RelaciaS3::nova(st, 1.0);
        r.otvor(
            ObrazovkaS3::Kniznica(Box::new(orchidea_tv::s3::KniznicaS3::nova(st, Zalozka::Filmy))),
            &mut VysledokS3::nic(),
        );
        // Ponuka v knižnici → panel → Nastavenia (H121: za Náhodným výberom a Filtrami, H172: aj Obľúbenými 7× ▼)
        // → vlákno načíta údaje → nastavenia nad knižnicou
        r.kluc(Kluc::Ponuka);
        assert_eq!(r.menu.zamerana(), Some(orchidea_tv::s3::PolozkaNavigacie::Filmy));
        for _ in 0..7 {
            r.kluc(Kluc::Dole);
        }
        assert_eq!(r.menu.zamerana(), Some(orchidea_tv::s3::PolozkaNavigacie::Nastavenia));
        assert_eq!(r.kluc(Kluc::Ok).prikazy, vec![PrikazS3::Nastavenia]);
        let v = r.sprava(SpravaS3::Nastavenia(Box::default()));
        assert_eq!(v.krok, KrokS3::Kresli);
        assert!(matches!(r.obrazovka, ObrazovkaS3::Nastavenia(_)));
        // príkazy nastavení
        let mut v = VysledokS3::nic();
        r.prikaz_nastaveni(PrikazNastaveni::JazykZvuku(Some("sk".into())), &mut v);
        r.prikaz_nastaveni(PrikazNastaveni::JazykTitulkov(None), &mut v);
        r.prikaz_nastaveni(PrikazNastaveni::Odhlasit, &mut v);
        r.prikaz_nastaveni(PrikazNastaveni::VelkostTitulkov(orchidea_tv::s3::VelkostTitulkov::Velke), &mut v);
        assert_eq!(
            v.prikazy,
            vec![
                PrikazS3::Jazyk { zvuk: true, jazyk: Some("sk".into()) },
                PrikazS3::Jazyk { zvuk: false, jazyk: None },
                PrikazS3::Odhlas,
                PrikazS3::VelkostTitulkov(orchidea_tv::s3::VelkostTitulkov::Velke)
            ]
        );
        // R444: služba z údajov → prepojenie kódom nad nastaveniami; nový kód pre tú istú skupinu; Späť → nastavenia
        let udaje = UdajeNastaveni {
            sluzby: vec![orchidea_tv::s3::SluzbaNastaveni {
                id: "sl1".into(),
                nazov: "Sledovanie".into(),
                prepojenie_kodom: true,
                prepojena: None,
            }],
            ..UdajeNastaveni::default()
        };
        r.sprava(SpravaS3::Nastavenia(Box::new(udaje)));
        let mut v = VysledokS3::nic();
        r.prikaz_nastaveni(PrikazNastaveni::Prepoj("sl1".into()), &mut v);
        assert_eq!(v.prikazy, vec![PrikazS3::Prepoj("sl1".into())]);
        assert!(matches!(&r.obrazovka, ObrazovkaS3::Prepojenie(_, s) if s == "sl1"));
        let kod = lyra_s3::KodPrepojenia {
            kod: "AB12".into(),
            adresa_overenia: "https://s3.test/link".into(),
            plati_s: Some(60),
            interval_s: 1,
        };
        let v = r.sprava(SpravaS3::Prepojenie(orchidea_tv::s3::UdalostPrepojenia::Kod(kod, 0)));
        assert_eq!(v.krok, KrokS3::Kresli);
        // platnosť prešla → nový kód pre tú istú skupinu
        assert_eq!(r.minuta(61_000).prikazy, vec![PrikazS3::Prepoj("sl1".into())]);
        let v = r.kluc(Kluc::Spat);
        assert!(matches!(r.obrazovka, ObrazovkaS3::Nastavenia(_)) && v.prikazy == vec![PrikazS3::Nastavenia]);
        // Zavrieť → knižnica; Adresa → zadanie adresy bez zásobníka
        let mut v = VysledokS3::nic();
        r.prikaz_nastaveni(PrikazNastaveni::Zavriet, &mut v);
        assert!(matches!(r.obrazovka, ObrazovkaS3::Kniznica(_)) && v.krok == KrokS3::Kresli);
        let mut v = VysledokS3::nic();
        r.prikaz_nastaveni(PrikazNastaveni::Adresa, &mut v);
        assert!(r.pise_text() && r.spat.is_empty() && v.krok == KrokS3::Kresli);
    }

    #[test]
    fn vlakno_s3_kniznica() {
        let d = docasny("kniznica");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone())
            .uloz(&Tokeny {
                pristupovy: "p".into(),
                obnovovaci: "o".into(),
                plati_s: Some(3600),
                zariadenie: Some("zar-7".into()),
                druh: Some("Bearer".into()),
                obnova_odoslana: false,
                generacia: 0,
            })
            .unwrap();
        let log: Ziadosti = Default::default();
        let l = log.clone();
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            let otazok = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
            lyra_s3::Klient::novy(adresa, Box::new(ServerVlakna { otazok, log: l.clone() }), ulozenie)
        });
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno(
            m,
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8)),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let f = lyra_s3::FilterPoloziek {
            druh: Some("movie".into()),
            hladaj: Some("mat".into()),
            ..Default::default()
        };
        tx.send(PrikazS3::Polozky(Box::new(f.clone()))).unwrap();
        // H121: raz za beh riadok, či súhrn nesie krajinu pôvodu (bez hodnôt)
        assert!(matches!(
            srx.recv_timeout(Duration::from_secs(10)).unwrap(),
            SpravaS3::Zaznam(z) if z == "S3: súhrn – krajina pôvodu v 0 z 1 titulov"
        ));
        match srx.recv_timeout(Duration::from_secs(10)).unwrap() {
            SpravaS3::Kniznica(orchidea_tv::s3::UdalostKniznice::Strana(f2, strana)) => {
                assert_eq!(*f2, f, "ten istý filter späť");
                assert_eq!(strana.polozky.len(), 1);
            }
            x => panic!("{x:?}"),
        }
        assert!(
            log.lock().unwrap().iter().any(|x| x.1.starts_with("/api/v1/items?") && x.1.contains("q=mat"))
        );
        // R441: nastavenia – kľúče predvolieb do záznamu (bez hodnôt), služby, uloženie jazyka, odhlásenie
        let dalsia = || srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3");
        // R445: veľkosť titulkov na kartu – nastavenia ju potom ukážu
        tx.send(PrikazS3::VelkostTitulkov(orchidea_tv::s3::VelkostTitulkov::Male)).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("veľkosť titulkov uložená")));
        tx.send(PrikazS3::Nastavenia).unwrap();
        match dalsia() {
            SpravaS3::Zaznam(z) => assert!(
                z.contains("kľúče: audio_language, subtitle_language") && !z.contains("\"en\""),
                "{z}"
            ),
            x => panic!("{x:?}"),
        }
        match dalsia() {
            SpravaS3::Nastavenia(u) => {
                assert_eq!((u.jazyk_zvuku.as_deref(), u.jazyk_titulkov.as_deref()), (Some("en"), None));
                assert_eq!(u.velkost_titulkov, orchidea_tv::s3::VelkostTitulkov::Male);
                assert_eq!(u.sluzby.len(), 1);
                assert!(u.sluzby[0].prepojenie_kodom && u.sluzby[0].nazov == "Sledovanie");
            }
            x => panic!("{x:?}"),
        }
        tx.send(PrikazS3::Jazyk { zvuk: true, jazyk: Some("sk".into()) }).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("jazyk zvuku uložený")));
        // R444: prepojenie služby – kód, potom stav po intervale; kód ani účet nie v zázname
        tx.send(PrikazS3::Prepoj("sl1".into())).unwrap();
        match dalsia() {
            SpravaS3::Prepojenie(orchidea_tv::s3::UdalostPrepojenia::Kod(k, _)) => assert_eq!(k.kod, "AB12"),
            x => panic!("{x:?}"),
        }
        match dalsia() {
            SpravaS3::Zaznam(z) => assert!(z.contains("stav Prepojene") && !z.contains("vlastnik"), "{z}"),
            x => panic!("{x:?}"),
        }
        assert!(matches!(
            dalsia(),
            SpravaS3::Prepojenie(orchidea_tv::s3::UdalostPrepojenia::Stav(p))
                if p.stav == lyra_s3::StavPrepojenia::Prepojene && p.ucet.as_deref() == Some("vlastnik")
        ));
        tx.send(PrikazS3::Odhlas).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z.contains("odhlásené")));
        assert_eq!(dalsia(), SpravaS3::Stav { server: true, sparovane: false });
        let z = log.lock().unwrap().clone();
        assert!(
            z.iter().any(|x| x.0 == "Put"
                && x.1 == "/api/v1/me/track-preferences"
                && x.2.contains("\"audio_language\":\"sk\"")),
            "{z:?}"
        );
        assert!(z.iter().any(|x| x.0 == "Post" && x.1 == "/api/v1/auth/logout"), "{z:?}");
        drop(tx);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn zmena_stopy_z_riadku() {
        let v = |z: Option<u32>, t: Option<&str>| VolbyFilmu {
            zvuk: z,
            titulky: t.map(String::from),
            titulky_zvolene: true,
            ..Default::default()
        };
        assert_eq!(
            zmena_z_riadku("S3_ZMENA poloha_ms=5 zvuk=1 titulky=ext_9"),
            Some((5, v(Some(1), Some("ext_9"))))
        );
        assert_eq!(zmena_z_riadku("S3_ZMENA poloha_ms=0 zvuk=- titulky=-"), Some((0, v(None, None))));
        assert_eq!(zmena_z_riadku("S3_ZMENA zvuk=1"), None, "bez polohy");
        assert_eq!(zmena_z_riadku("S3_ZMENA poloha_ms=1 titulky=http://x"), None, "adresa nie");
        assert_eq!(zmena_z_riadku("S3_ZMENA poloha_ms=1 iny=2"), None);
        assert_eq!(zmena_z_riadku("S3_PRIEBEH poloha_ms=1"), None);
        // S3-6 (d)
        assert_eq!(
            siet_z_riadku("S3_SIET cas_ms=2000 bajtov=1048576 volne=1"),
            Some((2000, 1_048_576, true))
        );
        assert_eq!(siet_z_riadku("S3_SIET cas_ms=4000 bajtov=5 volne=0"), Some((4000, 5, false)));
        assert_eq!(siet_z_riadku("S3_SIET cas_ms=4000 bajtov=5"), None);
        assert_eq!(siet_z_riadku("S3_SIET cas_ms=x bajtov=5 volne=1"), None);
        assert_eq!(siet_z_riadku("S3_PRIEBEH poloha_ms=1"), None);
    }

    #[test]
    fn sonda_tls_rozbor() {
        // ClientHello: záznam handshake, ponuka 1.3 aj 1.2, SNI len pre meno
        let ch = sonda_client_hello("media.priklad.sk", &[7; 96]);
        assert_eq!((ch[0], ch[5]), (0x16, 1));
        assert_eq!(usize::from(u16::from_be_bytes([ch[3], ch[4]])), ch.len() - 5);
        let w = |x: &[u8]| ch.windows(x.len()).any(|o| o == x);
        assert!(w(&[0x00, 0x2B, 0x00, 0x05, 4, 3, 4, 3, 3]) && w(b"media.priklad.sk") && w(&[0xC0, 0x2F]));
        assert!(!sonda_client_hello("10.0.0.5", &[7; 96]).windows(8).any(|o| o == b"10.0.0.5"));
        // TLS 1.2 (bez supported_versions), sada ECDHE-RSA-AES128-GCM
        let z = rozober_odpoved_sondy(&server_hello(0x0303, [1; 32], 0xC02F, &[]));
        assert!(
            z.contains("TLS 1.2, sada 0xC02F (ECDHE_RSA_AES_128_GCM_SHA256)") && z.contains("nevie TLS 1.3"),
            "{z}"
        );
        assert!(z.contains("klient vie"), "TLS 1.2 s AEAD klient vie (H2): {z}");
        let z = rozober_odpoved_sondy(&server_hello(0x0303, [1; 32], 0xC013, &[]));
        assert!(z.contains("nevie TLS 1.3") && z.contains("klient nevie"), "CBC klient nevie: {z}");
        // TLS 1.3 s X25519 → chyba je ďalej
        let mut kluc = 0x001Du16.to_be_bytes().to_vec();
        s_dlzkou2(&mut kluc, &[9; 32]);
        let z = rozober_odpoved_sondy(&server_hello(
            0x0303,
            [1; 32],
            0x1301,
            &[(0x002B, vec![3, 4]), (0x0033, kluc)],
        ));
        assert!(z.contains("TLS 1.3") && z.contains("X25519") && z.contains("certifikát"), "{z}");
        // HelloRetryRequest so skupinou P-256
        let z = rozober_odpoved_sondy(&server_hello(
            0x0303,
            HRR_NAHODNE,
            0x1301,
            &[(0x002B, vec![3, 4]), (0x0033, vec![0x00, 0x17])],
        ));
        assert!(
            z.contains("HelloRetryRequest") && z.contains("secp256r1") && z.contains("klient ju vie"),
            "{z}"
        );
        // HelloRetryRequest so skupinou P-384 – klient ju vie (H5)
        let z = rozober_odpoved_sondy(&server_hello(
            0x0303,
            HRR_NAHODNE,
            0x1302,
            &[(0x002B, vec![3, 4]), (0x0033, vec![0x00, 0x18])],
        ));
        assert!(
            z.contains("HelloRetryRequest") && z.contains("secp384r1") && z.contains("klient ju vie"),
            "{z}"
        );
        // HelloRetryRequest so skupinou mimo ponuky (secp521r1)
        let z = rozober_odpoved_sondy(&server_hello(
            0x0303,
            HRR_NAHODNE,
            0x1301,
            &[(0x002B, vec![3, 4]), (0x0033, vec![0x00, 0x19])],
        ));
        assert!(z.contains("inú skupinu") && z.contains("secp384r1"), "{z}");
        // upozornenie protocol_version; nie TLS
        assert!(
            rozober_odpoved_sondy(&[0x15, 3, 3, 0, 2, 2, 70]).contains("upozornenie 70 (protocol_version)")
        );
        assert!(rozober_odpoved_sondy(b"HTTP/1.1 400 Bad").contains("nie je to TLS"));
        assert!(rozober_odpoved_sondy(&[0x16]).contains("príliš krátka"));
        // sonda na http:// a zlú adresu – bez siete, bez adresy v texte
        assert!(tls_sonda("http://10.0.0.5:8096").contains("nie je https"));
    }

    /// Ručná skúška sondy proti skutočnému serveru TLS (`SONDA_ADRESA=https://127.0.0.1:44330 cargo test …
    /// sonda_tls_server -- --ignored --nocapture`); v CI nebeží.
    #[test]
    #[ignore]
    fn sonda_tls_server() {
        let a = std::env::var("SONDA_ADRESA").expect("SONDA_ADRESA");
        println!("{}", tls_sonda(&a));
    }

    #[test]
    fn cas_na_overenie_https() {
        // hodiny bez času zo siete (rok 1970, čas pred zostavením) → overovať sa nesmie
        assert_eq!(cas_pre_overenie(60, 1_796_000_000), None);
        assert_eq!(cas_pre_overenie(1_795_999_999, 1_796_000_000), None);
        assert_eq!(cas_pre_overenie(1_796_000_000, 1_796_000_000), Some(1_796_000_000));
        // bez času zostavenia: hranica 1. 11. 2026
        assert_eq!(cas_pre_overenie(1_793_491_199, 0), None);
        assert_eq!(cas_pre_overenie(1_800_000_000, 0), Some(1_800_000_000));
        // overovač Mozilla s časom vznikne (koreňové autority v programe)
        let (o, zle) = orchidea_siet::x509::Overenie::mozilla(1_800_000_000);
        assert!(o.pocet_korenov() > 100 && zle == 0, "{} {zle}", o.pocet_korenov());
    }

    #[test]
    fn adresa_servera_overenie() {
        assert_eq!(over_adresu("192.168.1.20:8096").unwrap(), "http://192.168.1.20:8096");
        assert_eq!(over_adresu("https://a.b").unwrap(), "https://a.b");
        assert_eq!(over_adresu(" http://x/api ").unwrap(), "http://x/api");
        assert!(over_adresu("").is_err());
        assert!(over_adresu("a b").is_err());
        assert!(over_adresu("http://").is_err());
        assert!(over_adresu("http://:80").is_err());
        assert!(over_adresu("čšť.sk").is_err());
        assert!(over_adresu(&"a".repeat(300)).is_err());
    }

    // ---------------------------------------------------------------------- Moje zoznamy (služba sledovania)

    fn titul(druh: lyra_pozrete::DruhMedia, nazov: &str, rok: Option<u32>) -> lyra_pozrete::Polozka {
        let j = orchidea_media::json::rozober(br#"{"type":"movie","title":"x"}"#).unwrap();
        let mut p = lyra_pozrete::typy::rozober_polozku(&j).unwrap();
        p.druh = Some(druh);
        p.nazov = Some(nazov.into());
        p.rok = rok;
        p
    }

    fn suhrn_s3(id: &str, druh: &str, nazov: &str, rok: Option<u32>) -> lyra_s3::SuhrnPolozky {
        let rok = rok.map(|r| format!(r#","year":{r}"#)).unwrap_or_default();
        let t = format!(r#"{{"id":"{id}","kind":"{druh}","title":"{nazov}"{rok}}}"#);
        lyra_s3::typy::rozober_suhrn(&rozober_json(t.as_bytes()).unwrap()).unwrap()
    }

    /// Párovanie titulov zoznamu s knižnicou servera: názov bez diakritiky a interpunkcie, rok presne alebo ±1,
    /// pôvodný názov, druh (film ≠ seriál); bez roku len jednoznačný názov.
    #[test]
    fn moje_zoznamy_parovanie_s_kniznicou() {
        use lyra_pozrete::DruhMedia as M;
        assert_eq!(kluc_nazvu("  Pelíšky: Návrat!  "), "pelisky navrat");
        let mut i = IndexKniznice::default();
        i.pridaj(suhrn_s3("f1", "movie", "Pelíšky", Some(1999)));
        i.pridaj(suhrn_s3("f2", "movie", "Matrix", Some(1999)));
        i.pridaj(suhrn_s3("f3", "movie", "Matrix", Some(2021)));
        i.pridaj(suhrn_s3("s1", "series", "Pelíšky", Some(2005)));
        i.pridaj(suhrn_s3("s1", "series", "Pelíšky", Some(2005)));
        let mut povodny = suhrn_s3("f4", "movie", "Vzdušný zámok", Some(2010));
        povodny.povodny_nazov = Some("Castle in the Air".into());
        i.pridaj(povodny);
        let najdi = |t: &lyra_pozrete::Polozka| i.najdi(t).map(|p| p.id.clone());
        assert_eq!(najdi(&titul(M::Film, "pelisky", Some(1999))).as_deref(), Some("f1"));
        assert_eq!(najdi(&titul(M::Film, "Pelíšky", Some(1998))).as_deref(), Some("f1"), "rok ±1");
        assert_eq!(najdi(&titul(M::Film, "Pelíšky", Some(1990))), None);
        assert_eq!(najdi(&titul(M::Serial, "Pelíšky", Some(2005))).as_deref(), Some("s1"), "seriál nie film");
        assert_eq!(najdi(&titul(M::Film, "Matrix", Some(2021))).as_deref(), Some("f3"));
        assert_eq!(najdi(&titul(M::Film, "Matrix", None)), None, "bez roku nejednoznačné");
        assert_eq!(najdi(&titul(M::Film, "castle in the air", Some(2010))).as_deref(), Some("f4"));
        let mut t = titul(M::Film, "Hrad vo vzduchu", Some(2010));
        t.povodny_nazov = Some("Castle in the Air".into());
        assert_eq!(najdi(&t).as_deref(), Some("f4"), "pôvodný názov titulu");
        assert_eq!(najdi(&titul(M::Diel, "Pelíšky", Some(2005))), None);
        assert_eq!(
            najdi(&titul(M::Serial, "Pelíšky", None)).as_deref(),
            Some("s1"),
            "dvakrát tá istá položka"
        );
        // titul mimo knižnice: stlmený, id s predponou (neotvára sa), plagát TMDB
        let mut t = titul(M::Film, "Iný film", Some(2001));
        t.ids.tmdb = Some(7);
        t.plagat = Some("/abc.jpg".into());
        let v = polozky_zo_zoznamu("z1", &[titul(M::Film, "Matrix", Some(1999)), t], &i);
        assert_eq!(v[0].id, "f2");
        assert!(
            !v[1].dostupne && v[1].id == format!("{PREDPONA_MIMO_KNIZNICE}tmdb-movie-7"),
            "{:?}",
            v[1].id
        );
        assert_eq!(v[1].obrazky.plagat.as_deref(), Some("https://image.tmdb.org/t/p/abc.jpg"));
        let bez_id = polozky_zo_zoznamu("z1", &[titul(M::Film, "X", None)], &i);
        assert_eq!(bez_id[0].id, format!("{PREDPONA_MIMO_KNIZNICE}z1-0"));
    }

    /// H60: záznam registra titulov z párovania (jeden záznam na film – TMDB, IMDb, id a plagát v S3) a spoločný
    /// kľúč plagátu titulu mimo knižnice.
    #[test]
    fn moje_zoznamy_register_a_kluc_plagatu() {
        use lyra_pozrete::DruhMedia as M;
        let mut t = titul(M::Film, "Matrix", Some(1999));
        t.ids.tmdb = Some(603);
        t.ids.imdb = Some("tt0133093".into());
        let mut p = suhrn_s3("f2", "movie", "Matrix", Some(1999));
        p.obrazky.plagat = Some("/api/v1/images/f2/poster?uid=u&sig=s".into());
        let z = zaznam_registra(&t, Some(&p), 20_429).unwrap();
        assert_eq!(
            (z.tmdb, z.imdb.as_deref(), z.s3.as_deref()),
            (Some((false, 603)), Some("tt0133093"), Some("f2"))
        );
        assert_eq!(z.s3_plagat.as_deref(), Some("/api/v1/images/f2/poster"), "bez podpisu");
        assert_eq!((z.nazov.as_str(), z.rok, z.videne), ("Matrix", Some(1999), 20_429));
        let mut r = crate::register_titulov::Register::default();
        r.zapamataj(z);
        assert_eq!(
            r.kluc_plagatu_s3("f2", "/api/v1/images/f2/poster?uid=u&sig=iny").as_deref(),
            Some("tmdb:film:603")
        );
        // diel ani titul bez TMDB a IMDb sa nezapíše
        assert!(zaznam_registra(&titul(M::Diel, "X", None), None, 1).is_none());
        let mut s = titul(M::Serial, "Seriál", None);
        s.ids.tmdb = Some(1399);
        assert_eq!(zaznam_registra(&s, None, 1).unwrap().tmdb, Some((true, 1399)));
        // kľúč plagátu titulu mimo knižnice: TMDB filmu a seriálu, IMDb; sezóna a zoznam s poradím nie
        let k = |x: &str| kluc_plagatu_mimo_kniznice(&format!("{PREDPONA_MIMO_KNIZNICE}{x}"));
        assert_eq!(k("tmdb-movie-603").as_deref(), Some("tmdb:film:603"));
        assert_eq!(k("tmdb-series-1399").as_deref(), Some("tmdb:tv:1399"));
        assert_eq!(k("tmdb-season-1399"), None);
        assert_eq!(k("z1-0"), None);
        assert!(k("imdb-tt0944947").is_some_and(|x| x == "imdb:tt0944947" || x.starts_with("tmdb:")));
        assert_eq!(kluc_plagatu_mimo_kniznice("f2"), None, "položka S3 nie je mimo knižnice");
    }

    /// Plagáty mimo knižnice len z obrázkového servera TMDB; veľkosť podľa šírky karty.
    #[test]
    fn moje_zoznamy_plagaty_tmdb() {
        let t = "https://image.tmdb.org/t/p";
        assert_eq!(plagat_tmdb("/abc.jpg").as_deref(), Some("https://image.tmdb.org/t/p/abc.jpg"));
        assert_eq!(plagat_tmdb("abc.jpg").as_deref(), Some("https://image.tmdb.org/t/p/abc.jpg"));
        assert_eq!(
            plagat_tmdb(&format!("{t}/w500/abc.jpg")).as_deref(),
            Some("https://image.tmdb.org/t/p/abc.jpg")
        );
        assert_eq!(
            plagat_tmdb(&format!("{t}/original/abc.jpg")).as_deref(),
            Some("https://image.tmdb.org/t/p/abc.jpg")
        );
        for zly in [
            "https://cudzi.example/abc.jpg",
            "/../x.jpg",
            "/a/b.jpg",
            "",
            "/.jpg",
            &format!("{t}/xx/abc.jpg"),
        ] {
            assert_eq!(plagat_tmdb(zly), None, "{zly}");
        }
        let o = "https://image.tmdb.org/t/p/abc.jpg";
        assert_eq!(adresa_tmdb(o, 120).as_deref(), Some("https://image.tmdb.org/t/p/w154/abc.jpg"));
        assert_eq!(adresa_tmdb(o, 300).as_deref(), Some("https://image.tmdb.org/t/p/w342/abc.jpg"));
        assert_eq!(adresa_tmdb(o, 400).as_deref(), Some("https://image.tmdb.org/t/p/w500/abc.jpg"));
        assert_eq!(adresa_tmdb("/api/v1/images/p1", 300), None, "plagát servera S3 ide cez server");
    }

    /// Relácia: ľavé menu → Moje zoznamy → zoznamy z vlákna → OK = tituly zoznamu (knižnica so žetónom strany pre
    /// službu) → Späť na zoznamy; nový zoznam sa nevytvára (len čítanie); ◀ na okraji = menu.
    #[test]
    fn relacia_moje_zoznamy() {
        use orchidea_tv::Kluc;
        use orchidea_tv::s3::{PolozkaNavigacie as P, UdalostZoznamov, ZoznamTitulov};
        let st = stupnica();
        let (mut r, _) = RelaciaS3::nova(st, 1.0);
        r.otvor(
            ObrazovkaS3::Kniznica(Box::new(orchidea_tv::s3::KniznicaS3::nova(
                st,
                orchidea_tv::s3::Zalozka::Filmy,
            ))),
            &mut VysledokS3::nic(),
        );
        let mut v = VysledokS3::nic();
        r.otvor_z_panela(P::MojeZoznamy, &mut v);
        assert_eq!(v.prikazy, vec![PrikazS3::Zoznamy]);
        assert!(matches!(r.obrazovka, ObrazovkaS3::Zoznamy(_)));
        assert_eq!(r.aktivna_polozka(), P::MojeZoznamy);
        let z = vec![
            ZoznamTitulov {
                id: "z1".into(), meno: "Na víkend".into(), pocet: Some(2), ..Default::default()
            },
            ZoznamTitulov { id: "z2".into(), meno: "Klasika".into(), ..Default::default() },
        ];
        assert_eq!(r.sprava(SpravaS3::Zoznamy(UdalostZoznamov::Zoznamy(z))).krok, KrokS3::Kresli);
        // ◀ na prvej karte = ľavé menu; obsah bez zamerania (C 1235af3: jedno zameranie), ▶ späť so zameraním
        r.kluc(Kluc::Vlavo);
        assert!(r.menu.v_menu());
        assert!(!r.obsah_aktivny(false), "obsah už bez zamerania");
        r.kluc(Kluc::Vpravo);
        assert!(!r.menu.v_menu());
        assert!(!r.obsah_aktivny(true), "obsah znova so zameraním");
        let v = r.kluc(Kluc::Ok);
        let ObrazovkaS3::Kniznica(k) = &r.obrazovka else { panic!("tituly zoznamu") };
        assert_eq!(k.zoznam(), Some("z1"));
        assert_eq!(r.aktivna_polozka(), P::MojeZoznamy);
        assert!(
            matches!(v.prikazy.as_slice(), [PrikazS3::PolozkyZoznamu { zoznam, .. }, ..] if zoznam == "z1"),
            "{:?}",
            v.prikazy
        );
        // titul mimo knižnice sa neotvára
        let mut v = VysledokS3::nic();
        r.akcia(orchidea_tv::s3::AkciaS3::Otvor(format!("{PREDPONA_MIMO_KNIZNICE}tmdb-movie-7")), &mut v);
        assert!(v.prikazy.is_empty() && v.zaznam.iter().any(|z| z.contains("nie je v knižnici")));
        // Späť → zoznamy; Moje zoznamy z menu – H99: z pamäte relácie, kým platia (bez novej žiadosti)
        r.kluc(Kluc::Spat);
        assert!(matches!(r.obrazovka, ObrazovkaS3::Zoznamy(_)));
        let mut v = VysledokS3::nic();
        r.otvor_z_panela(P::MojeZoznamy, &mut v);
        assert_eq!(v.prikazy, vec![]);
        assert!(v.zaznam.iter().any(|z| z.starts_with("S3: Moje zoznamy z pamäte (vek ")), "{:?}", v.zaznam);
        // chyba služby → OK = znova
        r.sprava(SpravaS3::Zoznamy(UdalostZoznamov::Chyba));
        assert_eq!(r.kluc(Kluc::Ok).prikazy, vec![PrikazS3::Zoznamy]);
        // nový zoznam: nič sa nezapisuje
        let mut v = VysledokS3::nic();
        r.odozva_zoznamov(
            orchidea_tv::s3::OdozvaZoznamov {
                prikaz: Some(orchidea_tv::s3::PrikazZoznamov::Novy),
                prekresli: None,
            },
            &mut v,
        );
        assert!(v.prikazy.is_empty() && v.zaznam.iter().any(|z| z.contains("len na čítanie")));
    }

    /// Doplnenie indexu knižnice: strany podľa pridania, kým nepríde známa položka (A 7484329885 bod 4).
    #[test]
    fn moje_zoznamy_index_doplnenie() {
        #[derive(Clone)]
        struct Stranky(std::sync::Arc<std::sync::Mutex<Vec<String>>>);
        impl lyra_s3::Prenos for Stranky {
            fn posli(
                &mut self,
                _: orchidea_siet::http::Metoda,
                url: &orchidea_siet::http::Url,
                _: &[(&str, &str)],
                _: Option<&[u8]>,
            ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
                self.0.lock().unwrap().push(url.cesta.clone());
                let film = |id: &str| format!(r#"{{"id":"{id}","kind":"movie","title":"T {id}"}}"#);
                let telo = if !url.cesta.contains("movie") {
                    r#"{"items":[],"next_cursor":null}"#.to_string()
                } else if url.cesta.contains("cursor=c2") {
                    format!(r#"{{"items":[{},{}],"next_cursor":"c3"}}"#, film("stary1"), film("stary0"))
                } else if url.cesta.contains("cursor=c3") {
                    panic!("za známou položkou sa už nečíta");
                } else {
                    format!(r#"{{"items":[{},{}],"next_cursor":"c2"}}"#, film("novy2"), film("novy1"))
                };
                Ok(lyra_s3::Odpoved {
                    hlavicka: orchidea_siet::http::Hlavicka {
                        stav: 200,
                        dovod: "OK".into(),
                        polia: vec![("content-type".into(), "application/json".into())],
                    },
                    telo: Box::new(io::Cursor::new(telo.into_bytes())),
                })
            }
        }
        let cesty = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let t = Tokeny {
            pristupovy: "p".into(),
            obnovovaci: "o".into(),
            plati_s: Some(3600),
            zariadenie: Some("z".into()),
            druh: Some("Bearer".into()),
            obnova_odoslana: false,
            generacia: 0,
        };
        let mut k = lyra_s3::Klient::novy(
            "http://10.0.0.5:8096",
            Box::new(Stranky(cesty.clone())),
            Box::new(lyra_s3::PametTokenov::s_tokenmi(t)),
        )
        .unwrap();
        let mut i = IndexKniznice::default();
        i.pridaj(suhrn_s3("stary1", "movie", "T stary1", None));
        i.pridaj(suhrn_s3("stary0", "movie", "T stary0", None));
        assert_eq!(i.doplni(&mut k), Some(2));
        assert!(i.zname.contains("novy2") && i.zname.contains("novy1") && i.zname.len() == 4);
        let c = cesty.lock().unwrap();
        assert_eq!(c.len(), 3, "filmy 2 strany, seriály 1: {c:?}");
        assert!(c[0].contains("sort=added") || c[0].contains("added"), "{}", c[0]);
    }

    /// Verzia zoznamu (`updated_at` a počet): rovnaká → tituly z pamäte deň, iná → znova; bez verzie 15 min.
    #[test]
    fn moje_zoznamy_verzia_zoznamu() {
        let zoznam = |t: &str| {
            let j = orchidea_media::json::rozober(t.as_bytes()).unwrap();
            lyra_pozrete::typy::rozober_zoznam(&j).unwrap()
        };
        let v = verzia_zoznamu(&zoznam(r#"{"id":"z1","item_count":3,"updated_at":"2026-12-07T10:00:00Z"}"#));
        assert_eq!(v.as_deref(), Some("2026-12-07T10:00:00Z|3"));
        assert_eq!(verzia_zoznamu(&zoznam(r#"{"id":"z1","item_count":3}"#)), None);
        assert_eq!(
            verzia_zoznamu(&zoznam(r#"{"list":{"id":"z1","updated_at":"x"}}"#)).as_deref(),
            Some("x|"),
            "vnorený objekt list"
        );
        let stare = Instant::now() - Duration::from_secs(3600);
        let t = TitulyVPamati { od: stare, verzia: Some("a|3".into()), polozky: Vec::new() };
        assert!(t.platne(Some("a|3")), "rovnaká verzia – hodinu staré platia");
        assert!(!t.platne(Some("b|3")), "zmenený zoznam");
        assert!(!t.platne(None), "bez verzie len 15 min");
        let t = TitulyVPamati { od: Instant::now(), verzia: None, polozky: Vec::new() };
        assert!(t.platne(None) && t.platne(Some("a|3")));
    }

    /// Falošná služba sledovania (nikdy skutočná – A 7475778111): zoznamy, tituly zoznamu; čas každej požiadavky.
    #[derive(Clone, Default)]
    struct FalosneSledovanie {
        ziadosti: std::sync::Arc<std::sync::Mutex<Vec<(Instant, String)>>>,
    }

    impl lyra_pozrete::Prenos for FalosneSledovanie {
        fn posli(
            &mut self,
            metoda: orchidea_siet::http::Metoda,
            url: &orchidea_siet::http::Url,
            polia: &[(&str, &str)],
            _: Option<&[u8]>,
        ) -> Result<lyra_pozrete::Odpoved, lyra_pozrete::Chyba> {
            assert!(polia.iter().any(|(k, v)| *k == "Authorization" && *v == "Bearer skuska"));
            self.ziadosti.lock().unwrap().push((Instant::now(), format!("{metoda:?} {}", url.cesta)));
            let telo = if url.cesta.starts_with("/api/v1/favorites") {
                r#"[{"type":"movie","movie":{"title":"K","year":2020,"ids":{"tmdb":5}}}]"#
            } else if url.cesta.starts_with("/api/v1/lists/z1") {
                r#"{"id":"z1","name":"Na víkend","item_count":2,"items":[
                    {"type":"movie","movie":{"title":"K","year":2020,"ids":{"tmdb":5}}},
                    {"type":"movie","movie":{"title":"Iný film","year":2001,"ids":{"tmdb":7},"poster_path":"/abc.jpg"}}]}"#
            } else if url.cesta.starts_with("/api/v1/lists") {
                r#"[{"id":"z1","name":"Na víkend","item_count":2},{"id":"z2","name":" ","item_count":0}]"#
            } else {
                "{}"
            };
            Ok(lyra_pozrete::Odpoved {
                hlavicka: orchidea_siet::http::Hlavicka {
                    stav: 200,
                    dovod: "OK".into(),
                    polia: vec![("content-type".into(), "application/json".into())],
                },
                telo: Box::new(io::Cursor::new(telo.as_bytes().to_vec())),
            })
        }
    }

    /// Vlákno: zoznamy zo služby (len počet do záznamu), tituly zoznamu spárované s knižnicou servera S3, druhé
    /// otvorenie z pamäte; do služby len GET a najviac 2 požiadavky za sekundu.
    #[test]
    fn vlakno_s3_moje_zoznamy() {
        let d = docasny("moje-zoznamy");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone())
            .uloz(&Tokeny {
                pristupovy: "p".into(),
                obnovovaci: "o".into(),
                plati_s: Some(3600),
                zariadenie: Some("zar-7".into()),
                druh: Some("Bearer".into()),
                obnova_odoslana: false,
                generacia: 0,
            })
            .unwrap();
        let log: Ziadosti = Default::default();
        let l = log.clone();
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            let otazok = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
            lyra_s3::Klient::novy(adresa, Box::new(ServerVlakna { otazok, log: l.clone() }), ulozenie)
        });
        let sl = FalosneSledovanie::default();
        let ziadosti = sl.ziadosti.clone();
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno_so_sledovanim(
            m,
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8)),
            vytvor,
            Box::new(move || {
                lyra_pozrete::Klient::novy("https://sledovanie.test", Some("skuska"), Box::new(sl.clone()))
                    .ok()
            }),
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let dalsia = || srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3");
        tx.send(PrikazS3::Zoznamy).unwrap();
        // H190 D5: starší server (404 na zoznamy servera) → služba sledovania
        assert!(
            matches!(dalsia(), SpravaS3::Zaznam(z) if z.starts_with("S3: Moje zoznamy – server S3 zoznamy nemá"))
        );
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z == "S3: Moje zoznamy – zoznamov 2"));
        match dalsia() {
            SpravaS3::Zoznamy(orchidea_tv::s3::UdalostZoznamov::Zoznamy(v)) => {
                use orchidea_tv::s3::DruhZoznamu as D;
                assert_eq!((v[0].id.as_str(), v[0].druh), (ID_OBLUBENE, D::Oblubene));
                assert_eq!((v[1].id.as_str(), v[1].druh), (ID_CHCEM_VIDIET, D::ChcemVidiet));
                assert_eq!((v[2].id.as_str(), v[2].meno.as_str(), v[2].pocet), ("z1", "Na víkend", Some(2)));
                assert_eq!(v[3].meno, "z2", "bez mena id");
            }
            x => panic!("{x:?}"),
        }
        let f = lyra_s3::FilterPoloziek { limit: Some(40), ..Default::default() };
        let ziadost = || PrikazS3::PolozkyZoznamu { zoznam: "z1".into(), filter: Box::new(f.clone()) };
        for kolo in 0..2 {
            tx.send(ziadost()).unwrap();
            // prvý raz index knižnice celý (falošný server: jedna položka); druhý raz tituly z pamäte bez indexu
            if kolo == 0 {
                let z = dalsia();
                assert!(
                    matches!(&z, SpravaS3::Zaznam(z) if z == "S3: Moje zoznamy – index knižnice celý, položiek 1"),
                    "{z:?}"
                );
            }
            let z = dalsia();
            assert!(
                matches!(&z, SpravaS3::Zaznam(z) if z == "S3: Moje zoznamy – titulov 2, v knižnici 1"),
                "kolo {kolo}: {z:?}"
            );
            match dalsia() {
                SpravaS3::TitulyZoznamu {
                    zoznam,
                    udalost: orchidea_tv::s3::UdalostKniznice::Strana(f2, s),
                } => {
                    assert_eq!(zoznam, "z1");
                    assert_eq!(*f2, f, "ten istý žetón strany späť");
                    assert!(s.dalsi_kurzor.is_none());
                    assert!(s.polozky[0].id == "k1" && s.polozky[0].dostupne, "{:?}", s.polozky[0].id);
                    let p = &s.polozky[1];
                    assert!(!p.dostupne && p.id.starts_with(PREDPONA_MIMO_KNIZNICE));
                    assert_eq!(p.obrazky.plagat.as_deref(), Some("https://image.tmdb.org/t/p/abc.jpg"));
                }
                x => panic!("{x:?}"),
            }
        }
        // Obľúbené: zbierka služby (len GET), spárovaná rovnako
        tx.send(PrikazS3::PolozkyZoznamu { zoznam: ID_OBLUBENE.into(), filter: Box::new(f.clone()) })
            .unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z == "S3: Moje zoznamy – titulov 1, v knižnici 1"));
        assert!(
            matches!(dalsia(), SpravaS3::TitulyZoznamu { udalost: orchidea_tv::s3::UdalostKniznice::Strana(_, s), .. } if s.polozky[0].id == "k1")
        );
        let z = ziadosti.lock().unwrap();
        assert_eq!(z.len(), 3, "druhé otvorenie z pamäte: {:?}", z.iter().map(|x| &x.1).collect::<Vec<_>>());
        assert!(z[2].1.starts_with("Get /api/v1/favorites"), "{}", z[2].1);
        assert!(z.iter().all(|(_, c)| c.starts_with("Get ")), "len čítanie");
        assert!(z[1].1.contains("limit=500") && z[1].1.contains("extended=full"), "{}", z[1].1);
        assert!(
            z[1].0.duration_since(z[0].0) >= Duration::from_millis(490),
            "najviac 2 požiadavky za sekundu"
        );
        assert!(
            log.lock().unwrap().iter().any(|x| x.1.starts_with("/api/v1/items?") && x.1.contains("movie"))
        );
        let _ = fs::remove_dir_all(d);
    }

    /// H72: falošný sťahovač služby plagátov – každá adresa dá ten istý malý JPEG.
    struct FalosnyStahovac(Vec<u8>);

    impl crate::plagaty::Stahovac for FalosnyStahovac {
        fn stiahni(
            &mut self,
            _: &str,
            _: usize,
            _: Option<fn(&str) -> bool>,
        ) -> Result<Vec<u8>, &'static str> {
            Ok(self.0.clone())
        }
    }

    /// H72: strana knižnice so `n` filmami s plagátom (`k0` … ).
    fn strana_s_plagatmi(n: usize) -> lyra_s3::typy::StranaPoloziek {
        lyra_s3::typy::rozober_stranu(
            format!(
                r#"{{"items":[{}],"next_cursor":null}}"#,
                (0..n)
                    .map(|i| format!(
                        r#"{{"id":"k{i}","kind":"movie","title":"K {i}","images":{{"poster":"/i/k{i}"}}}}"#
                    ))
                    .collect::<Vec<_>>()
                    .join(",")
            )
            .as_bytes(),
        )
        .unwrap()
    }

    /// H72: relácia s knižnicou (Filmy alebo zoznam Mojich zoznamov) a prvou stranou; vráti reláciu a výsledok
    /// posledného kroku (príkazy vláknu – zoznam obrázkov).
    fn kniznica_so_stranou(
        st: orchidea_vzhlad::miery::StupnicaTv,
        mierka: f32,
        zoznam: bool,
        strana: &lyra_s3::typy::StranaPoloziek,
    ) -> (RelaciaS3, VysledokS3) {
        use orchidea_tv::s3::{KniznicaS3, UdalostKniznice, Zalozka};
        let (mut r, _) = RelaciaS3::nova(st, mierka);
        let mut v = VysledokS3::nic();
        let k = if zoznam {
            KniznicaS3::zoznamu(st, "z1", "Pozrieť")
        } else {
            KniznicaS3::nova(st, Zalozka::Filmy)
        };
        r.otvor(ObrazovkaS3::Kniznica(Box::new(k)), &mut v);
        r.ziadosti(&mut v, false);
        let f = v
            .prikazy
            .iter()
            .find_map(|p| match p {
                PrikazS3::Polozky(f) => Some(f.clone()),
                PrikazS3::PolozkyZoznamu { filter, .. } => Some(filter.clone()),
                _ => None,
            })
            .expect("strana knižnice");
        let v = r.sprava(SpravaS3::Kniznica(UdalostKniznice::Strana(f, Box::new(strana.clone()))));
        (r, v)
    }

    /// Posledný zoznam obrázkov, ktorý relácia poslala vláknu.
    fn posledne_obrazky(v: &VysledokS3) -> Option<Vec<orchidea_tv::s3::ZiadostObrazka>> {
        v.prikazy.iter().rev().find_map(|p| match p {
            PrikazS3::Obrazky { ziadosti, .. } => Some(ziadosti.clone()),
            _ => None,
        })
    }

    /// **H72** (vlastník 7. 12. 20:56 na 02: „keď som klikol na Filmy, … v poslednom riadku sa nenačítali, až keď
    /// som stlačil nejaké tlačidlo … posledný riadok vždy nezobrazí“): hostiteľ S3 – **každý** plagát, ktorý si
    /// knižnica vypýta (Filmy pri každej veľkosti písma, po posune mriežky, zoznam Mojich zoznamov), po doručení
    /// **bez klávesu** prekreslí obrazovku. Doručuje služba plagátov (falošný sťahovač) ako v prevádzke. Pred H72
    /// plagát naznačeného radu pod celými (kreslí sa a pýta sa) vrátil „nič“ – čakal na ďalší kláves.
    #[test]
    fn h72_plagat_kniznice_prekresli_bez_klavesu() {
        use orchidea_tv::Kluc;
        use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
        let jpeg = {
            let v: Vec<u8> =
                (0..60 * 90).flat_map(|i| [(i % 60 * 4) as u8, (i / 60 * 2) as u8, 90]).collect();
            let o = orchidea_formaty::obraz::Obraz::novy(
                60,
                90,
                orchidea_formaty::obraz::Model::Rgb,
                false,
                orchidea_formaty::obraz::Vzorky::U8(v),
            )
            .unwrap();
            orchidea_formaty::jpeg::zapis(&o, &Default::default()).unwrap()
        };
        let sl = crate::plagaty::Plagaty::spusti(
            2,
            std::sync::Arc::new(move || {
                Box::new(FalosnyStahovac(jpeg.clone())) as Box<dyn crate::plagaty::Stahovac>
            }),
            None,
            Box::new(|r| assert!(!r.contains("://"), "{r}")),
        );
        let (tx, rx) = std::sync::mpsc::channel::<(String, orchidea_tv::s3::Plagat)>();
        let tx = std::sync::Mutex::new(tx);
        let d: crate::plagaty::Dorucenie = std::sync::Arc::new(move |k: &str, p| {
            let _ = tx.lock().unwrap().send((k.to_string(), p));
        });
        let strana = strana_s_plagatmi(60);
        let mut naznacenych = 0;
        let mut pripady = Vec::new();
        for vp in VelkostPisma::VSETKY {
            pripady.push((StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp)), false, 0));
        }
        pripady.extend([(stupnica(), false, 5), (stupnica(), true, 0), (stupnica(), true, 3)]);
        // H139 (D6): široký televízor 21 : 9 – plocha 2560, karty aj vpravo od 1920
        pripady.extend([(stupnica().na_plochu(2560.0), false, 0), (stupnica().na_plochu(2560.0), true, 3)]);
        for (st, zoznam, posun) in pripady {
            let (mut r, mut v) = kniznica_so_stranou(st, 1.0, zoznam, &strana);
            for _ in 0..posun {
                v.pridaj(r.kluc(Kluc::Dole));
            }
            let ziadosti = posledne_obrazky(&v).expect("zoznam obrázkov");
            assert!(!ziadosti.is_empty());
            let cele: std::collections::HashSet<String> = match &r.obrazovka {
                ObrazovkaS3::Kniznica(k) => k.karty_na_obrazovke().into_iter().map(|(id, _)| id).collect(),
                _ => panic!("knižnica"),
            };
            naznacenych += ziadosti.iter().filter(|z| !cele.contains(&z.id)).count();
            let z = ziadosti
                .iter()
                .map(|z| crate::plagaty::Ziadost {
                    kluc: z.id.clone(),
                    adresy: vec![format!("http://s{}", z.odkaz)],
                    sirka: 30,
                    povolena: None,
                    titul: None,
                })
                .collect();
            sl.nastav("s3", d.clone(), z);
            for _ in 0..ziadosti.len() {
                let (id, p) = rx.recv_timeout(Duration::from_secs(30)).expect("plagát zo služby");
                let krok = r.sprava(SpravaS3::Obrazok(id.clone(), p)).krok;
                assert!(
                    matches!(krok, KrokS3::KresliOblast { .. }),
                    "písmo {} zoznam {zoznam} posun {posun}: plagát {id} (naznačený rad: {}) neprekreslil: {krok:?}",
                    st.text.velkost,
                    !cele.contains(&id)
                );
            }
        }
        assert!(naznacenych > 0, "knižnica pýta aj naznačený rad pod celými");
    }

    /// H138 (D6) → H139 regresná: široký televízor (plocha 2560) – plagát karty vpravo od x = 1920 sa po doručení
    /// prekreslí celý (výrez pokryje celú kartu), nie `Nic` ani výrez orezaný na 1920.
    #[test]
    fn h138_plagat_karty_za_1920_na_sirokej_ploche() {
        let st = stupnica().na_plochu(2560.0);
        let (mut r, _) = kniznica_so_stranou(st, 1.0, false, &strana_s_plagatmi(60));
        let karty = match &r.obrazovka {
            ObrazovkaS3::Kniznica(k) => k.karty_na_obrazovke(),
            _ => panic!("knižnica"),
        };
        assert!(karty.iter().any(|(_, o)| o.x + o.w > 1920.0), "na ploche 2560 sú karty aj vpravo od 1920");
        let p = orchidea_tv::s3::Plagat { body: vec![0x405060; 240 * 360], w: 240, h: 360 };
        let mut zle = Vec::new();
        for (id, o) in karty.iter().filter(|(_, o)| o.x + o.w > 1920.0) {
            let pokryva = match r.sprava(SpravaS3::Obrazok(id.clone(), p.clone())).krok {
                KrokS3::Kresli => true,
                KrokS3::KresliOblast { casti } => {
                    casti.iter().any(|c| c.x <= o.x + 1.0 && c.x + c.w >= o.x + o.w - 1.0)
                }
                _ => false,
            };
            if !pokryva {
                zle.push((id.clone(), o.x));
            }
        }
        assert!(zle.is_empty(), "plagát sa neprekreslí celý: {zle:?}");
    }

    /// **H72:** plagát doručený na domov aj do knižnice prenesie len výrez svojej karty – obraz po ňom je **bod po
    /// bode** rovnaký ako celé kreslenie (1080p a 720p; aj naznačený rad pod celými, aj po posune mriežky).
    #[test]
    fn h72_vyrez_plagatu_ako_cele_kreslenie() {
        use orchidea_tv::Kluc;
        use orchidea_tv::s3::UdalostDomovaS3;
        let v = vzhlad();
        let st = stupnica();
        let strana = strana_s_plagatmi(60);
        let domov = lyra_s3::typy::rozober_domov(
            format!(
                r#"{{"blocks":[{{"id":"b1","type":"row","item_ids":[{}]}},{{"id":"b2","type":"row","layout":"poster","item_ids":[{}]}}],"items":{{{}}}}}"#,
                (0..12).map(|i| format!(r#""m{i}""#)).collect::<Vec<_>>().join(","),
                (12..24).map(|i| format!(r#""m{i}""#)).collect::<Vec<_>>().join(","),
                (0..24)
                    .map(|i| format!(
                        r#""m{i}":{{"id":"m{i}","kind":"movie","title":"Film {i}","images":{{"poster":"/i/m{i}","backdrop":"/i/b{i}"}}}}"#
                    ))
                    .collect::<Vec<_>>()
                    .join(",")
            )
            .as_bytes(),
        )
        .unwrap();
        let plagat = |i: usize| orchidea_tv::s3::Plagat {
            body: (0..60 * 90).map(|j| ((i * 40) as u32 % 256) << 16 | (j % 60 * 4) as u32).collect(),
            w: 60,
            h: 90,
        };
        let mut s_vyrezom = 0;
        for (mierka, kniznica, posun) in
            [(1.0, true, 0), (2.0 / 3.0, true, 0), (1.0, true, 5), (1.0, false, 0)]
        {
            let meno = format!("mierka {mierka} knižnica {kniznica} posun {posun}");
            // dve rovnaké relácie: `r` prenáša výrezy (ako televízor), `vzor` kreslí vždy celé
            let nova = || {
                let (mut r, mut v0) = if kniznica {
                    kniznica_so_stranou(st, mierka, false, &strana)
                } else {
                    let (mut r, _) = RelaciaS3::nova(st, mierka);
                    let v0 = r.sprava(SpravaS3::Domov(UdalostDomovaS3::Udaje(Box::new(domov.clone()))));
                    (r, v0)
                };
                for _ in 0..posun {
                    v0.pridaj(r.kluc(Kluc::Dole));
                }
                (r, v0)
            };
            let ((mut r, v0), (mut vzor, _)) = (nova(), nova());
            let ziadosti = posledne_obrazky(&v0).expect("zoznam obrázkov");
            let mut tv = r.kresli(&v).unwrap().p;
            for (n, z) in ziadosti.iter().enumerate() {
                let krok = r.sprava(SpravaS3::Obrazok(z.id.clone(), plagat(n))).krok;
                vzor.sprava(SpravaS3::Obrazok(z.id.clone(), plagat(n)));
                match krok {
                    KrokS3::KresliOblast { casti } => match r.kresli_casti(&v, &casti) {
                        Some(c) => {
                            s_vyrezom += 1;
                            for (c, p) in c {
                                let (x0, y0) =
                                    ((c.x * mierka).round() as usize, (c.y * mierka).round() as usize);
                                for y in 0..p.vyska.min(tv.vyska.saturating_sub(y0)) {
                                    let w = p.sirka.min(tv.sirka.saturating_sub(x0));
                                    let i = (y0 + y) * tv.sirka + x0;
                                    tv.body[i..i + w].copy_from_slice(&p.body[y * p.sirka..y * p.sirka + w]);
                                }
                            }
                        }
                        None => tv = r.kresli(&v).unwrap().p,
                    },
                    KrokS3::Kresli => tv = r.kresli(&v).unwrap().p,
                    KrokS3::Nic => {}
                    x => panic!("{meno} {}: {x:?}", z.id),
                }
                let cele = vzor.kresli(&v).unwrap().p;
                let rozdiel = tv.body.iter().zip(&cele.body).filter(|(a, b)| a != b).count();
                assert_eq!(rozdiel, 0, "{meno}: plagát {} – {rozdiel} bodov iných ako celé kreslenie", z.id);
            }
        }
        assert!(s_vyrezom >= 20, "výrezov {s_vyrezom}");
    }

    /// **Meranie H72** (ručne: `cargo test -p sklenik-klic --bin klic h72_meranie_kreslenia -- --ignored
    /// --nocapture`): knižnica Filmy 1080p s plagátmi – celé kreslenie relácie (ako po dávke plagátov) a výrez jednej
    /// karty (H57-3), najlepší z 10.
    #[test]
    #[ignore]
    fn h72_meranie_kreslenia() {
        use orchidea_tv::s3::UdalostKniznice;
        let v = vzhlad();
        let strana = strana_s_plagatmi(60);
        let (mut r, v0) = kniznica_so_stranou(stupnica(), 1.0, false, &strana);
        let p = orchidea_tv::s3::Plagat {
            body: (0..240 * 360).map(|i| 0x30_50_70 + (i % 240) as u32).collect(),
            w: 240,
            h: 360,
        };
        for z in posledne_obrazky(&v0).unwrap() {
            r.sprava(SpravaS3::Kniznica(UdalostKniznice::Obrazok(z.id, p.clone())));
        }
        let karta = match &r.obrazovka {
            ObrazovkaS3::Kniznica(k) => k.karty_na_obrazovke()[3].1,
            _ => panic!(),
        };
        let najlepsi = |f: &mut dyn FnMut()| {
            (0..10)
                .map(|_| {
                    let t = Instant::now();
                    f();
                    t.elapsed()
                })
                .min()
                .unwrap()
        };
        let cele = najlepsi(&mut || {
            let k = r.kresli(&v).unwrap();
            r.vrat_kreslic(k);
        });
        let vyrez = najlepsi(&mut || {
            let _ = r.kresli_casti(&v, &[karta]);
        });
        println!("knižnica 1080p: celé kreslenie {cele:?}, výrez jednej karty {vyrez:?} ({karta:?})");
    }

    // ------------------------------------------------------------------------------------------------------- H71

    /// H71: domov ako u vlastníka (denník 7. 12.: blokov 5 (row 5), s kartami 5, položiek 278) – popis deja,
    /// podpísané adresy plagátov (`podpis` – server ho môže meniť pri každej odpovedi), `nazov0` = názov `m0`.
    fn domov_vlastnika(podpis: &str, nazov0: &str) -> String {
        let n = 278;
        let polozky: Vec<String> = (0..n)
            .map(|i| {
                let nazov = if i == 0 { nazov0.to_string() } else { format!("Film číslo {i}") };
                format!(
                    r#""m{i}":{{"id":"m{i}","kind":"movie","title":"{nazov}","year":{},"rating":7.{},
                    "overview":"Dej filmu {i}: meteorologička na odľahlej stanici za polárnym kruhom zachytí signál, ktorý tam nemá čo robiť. Kým príde jar, musí zistiť, kto ho vysiela.",
                    "images":{{"poster":"/api/v1/images/p{i}?uid=u1&exp=4102444800&sig={podpis}",
                               "backdrop":"/api/v1/images/b{i}?uid=u1&exp=4102444800&sig={podpis}"}},
                    "user_data":{{"progress":0.25,"position_ms":600000}}}}"#,
                    2000 + i % 25,
                    i % 10
                )
            })
            .collect();
        let bloky: Vec<String> = (0..5)
            .map(|b| {
                let ids: Vec<String> = (b * 56..((b + 1) * 56).min(n)).map(|i| format!("\"m{i}\"")).collect();
                format!(
                    r#"{{"id":"b{b}","type":"row","title":"Rad {b}","layout":"poster","item_ids":[{}]}}"#,
                    ids.join(",")
                )
            })
            .collect();
        format!(r#"{{"version":"1","blocks":[{}],"items":{{{}}}}}"#, bloky.join(","), polozky.join(","))
    }

    /// H71: skúšobný server – domov s oneskorením (`GET /home` čaká `oneskorenie_ms`), profil, obrázky; zapisuje
    /// požiadavky.
    struct ServerH71 {
        domov: std::sync::Arc<std::sync::Mutex<String>>,
        oneskorenie_ms: std::sync::Arc<std::sync::atomic::AtomicU64>,
        log: Ziadosti,
    }

    impl lyra_s3::Prenos for ServerH71 {
        fn posli(
            &mut self,
            metoda: orchidea_siet::http::Metoda,
            url: &orchidea_siet::http::Url,
            _: &[(&str, &str)],
            telo: Option<&[u8]>,
        ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
            let t = String::from_utf8_lossy(telo.unwrap_or(&[])).into_owned();
            self.log.lock().unwrap().push((format!("{metoda:?}"), url.cesta.clone(), t));
            let (typ, data): (&str, Vec<u8>) = match url.cesta.as_str() {
                "/api/v1/home" => {
                    let ms = self.oneskorenie_ms.load(std::sync::atomic::Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(ms));
                    ("application/json", self.domov.lock().unwrap().clone().into_bytes())
                }
                c if c.starts_with("/api/v1/images/") => {
                    ("image/png", orchidea_pismo::Platno::nove(40, 60, 0x10_20_30).png())
                }
                _ => ("application/json", b"{}".to_vec()),
            };
            Ok(lyra_s3::Odpoved {
                hlavicka: orchidea_siet::http::Hlavicka {
                    stav: 200,
                    dovod: "OK".into(),
                    polia: vec![("content-type".into(), typ.into())],
                },
                telo: Box::new(io::Cursor::new(data)),
            })
        }
    }

    /// H71: druh správy vlákna pre skúšku (bez údajov).
    fn druh_spravy(s: &SpravaS3) -> String {
        match s {
            SpravaS3::Domov(orchidea_tv::s3::UdalostDomovaS3::Udaje(_)) => "domov".into(),
            SpravaS3::Obrazok(..) => "obrázok".into(),
            SpravaS3::Zaznam(z) => format!("záznam {z}"),
            SpravaS3::Stav { .. } => "stav".into(),
            SpravaS3::Profil(_) => "profil".into(),
            SpravaS3::Chyba { operacia, druh } => format!("chyba {operacia} {druh}"),
            _ => "iná".into(),
        }
    }

    /// H71: hostiteľ v skúške (ako `vykonaj_s3`): príkazy kroku vláknu, kreslenie celé (obraz späť relácii) alebo
    /// výrezy; správy vlákna relácii, kým `koniec` (druh správy) nie je pravda alebo neuplynie `najdlhsie`.
    /// Vráti (druh správy, krok) a riadky záznamu.
    fn h71_hostitel(
        r: &mut RelaciaS3,
        prvy: VysledokS3,
        tx: &std::sync::mpsc::Sender<PrikazS3>,
        rx: &std::sync::mpsc::Receiver<SpravaS3>,
        koniec: impl Fn(&str) -> bool,
        najdlhsie: Duration,
    ) -> (Vec<(String, KrokS3)>, Vec<String>) {
        let vz = vzhlad();
        let mut kroky = Vec::new();
        let mut zaznam = Vec::new();
        let vykonaj = |r: &mut RelaciaS3, v: VysledokS3, zaznam: &mut Vec<String>| -> KrokS3 {
            zaznam.extend(v.zaznam);
            for p in v.prikazy {
                let _ = tx.send(p);
            }
            match &v.krok {
                KrokS3::Kresli | KrokS3::KresliMenu => {
                    if let Some(k) = r.kresli(&vz) {
                        r.vrat_kreslic(k);
                    }
                }
                KrokS3::KresliOblast { casti } => {
                    if r.kresli_casti(&vz, casti).is_none()
                        && let Some(k) = r.kresli(&vz)
                    {
                        r.vrat_kreslic(k);
                    }
                }
                _ => {}
            }
            v.krok
        };
        vykonaj(r, prvy, &mut zaznam);
        let od = Instant::now();
        while let Ok(s) = rx.recv_timeout(najdlhsie.saturating_sub(od.elapsed())) {
            let druh = druh_spravy(&s);
            let v = r.sprava(s);
            let k = vykonaj(r, v, &mut zaznam);
            let hotovo = koniec(&druh);
            kroky.push((druh, k));
            if hotovo {
                break;
            }
        }
        (kroky, zaznam)
    }

    /// **H71 – Server médií sa otvorí okamžite, zakaždým** (falošný server s oneskorením domova 3 s): pred H71
    /// obraz až po údajoch (≥ 3 s); s H71 druhé a ďalšie otvorenie z pamäte < 100 ms (obrazovka s obrazom – len
    /// prenos), obnova na pozadí – rovnaký obsah (nový podpis adries) nič nekreslí, zmenená karta len výrezy;
    /// profil sa neposiela znova ani nepočíta; po reštarte procesu predohrev z karty a prvý obraz < 100 ms; na
    /// karte žiadne tokeny, podpisy ani adresa servera; odhlásenie pamäť zmaže.
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá vlákna ani dočasný priečinok")]
    fn h71_otvorenie_z_pamate_bez_cakania() {
        use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
        use std::sync::{Arc, Mutex};
        let d = docasny("h71");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "http://10.0.0.5:8096").unwrap();
        let tokeny = Tokeny {
            pristupovy: "PRISTUPOVY-TAJNY-71".into(),
            obnovovaci: "OBNOVOVACI-TAJNY-71".into(),
            plati_s: Some(900),
            zariadenie: Some("zar-71".into()),
            druh: Some("Bearer".into()),
            obnova_odoslana: false,
            generacia: 0,
        };
        TokenyNaKarte::nove(m.clone()).uloz(&tokeny).unwrap();
        let domov = Arc::new(Mutex::new(domov_vlastnika("PODPIS-TAJNY-1", "Prvý film")));
        let oneskorenie = Arc::new(AtomicU64::new(3000));
        let log: Ziadosti = Default::default();
        let profilov = Arc::new(AtomicU32::new(0));
        let spusti = |pamat: PamatDomovaS3| {
            let (dm, o, l, pr) = (domov.clone(), oneskorenie.clone(), log.clone(), profilov.clone());
            let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
                let server = ServerH71 { domov: dm.clone(), oneskorenie_ms: o.clone(), log: l.clone() };
                lyra_s3::Klient::novy(adresa, Box::new(PrenosSMeranim { vnutri: server }), ulozenie)
            });
            let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
            let tx = spusti_vlakno_s_pamatou(
                m.clone(),
                Box::new(move |m: &Priecinok| {
                    pr.fetch_add(1, Ordering::SeqCst);
                    lyra_s3::Schopnosti::nove()
                        .video("h264", 1920, 1080, 8)
                        .max_bitrate(max_bitrate(m, strop_toku(TriedaDosky::Rpi3)))
                }),
                vytvor,
                pamat,
                Box::new(move |s| {
                    let _ = stx.send(s);
                }),
            )
            .unwrap();
            (tx, srx)
        };
        // riadok rozpisu obnovy domova relácie (nie predohrevu) – posledná správa domova
        let doma = |z: &str| z.starts_with("záznam S3: domov – ") && z.contains(" ms po údaje");
        let zbytok = |srx: &std::sync::mpsc::Receiver<SpravaS3>| {
            while srx.recv_timeout(Duration::from_millis(300)).is_ok() {}
        };
        let st = stupnica();
        let vz = vzhlad();
        let pamat = PamatDomovaS3::default();
        let (tx, srx) = spusti(pamat.clone());
        let nic = |prikazy| VysledokS3 { krok: KrokS3::Nic, prikazy, zaznam: Vec::new() };

        // (0) PRED H71: relácia bez pamäte – obraz domova až po stave, profile a domove zo servera
        let t = Instant::now();
        let (mut r, p) = RelaciaS3::nova(st, 1.0);
        let (kroky, _) = h71_hostitel(&mut r, nic(p), &tx, &srx, |x| x == "domov", Duration::from_secs(20));
        let pred = t.elapsed();
        assert_eq!(kroky.last().map(|x| (x.0.as_str(), &x.1)), Some(("domov", &KrokS3::Kresli)), "{kroky:?}");
        assert!(pred >= Duration::from_millis(3000), "{pred:?}");
        let (_, z) = h71_hostitel(&mut r, nic(Vec::new()), &tx, &srx, doma, Duration::from_secs(20));
        let rozpis = z.iter().find(|x| x.contains(" ms po údaje")).cloned().unwrap_or_default();
        assert!(
            rozpis.contains("požiadavky 1 po sebe (GET home 200)")
                && rozpis.contains("obsah zmenený (278 položiek")
                && rozpis.contains("karta zapísaný"),
            "{rozpis}"
        );
        eprintln!("H71 pred: prvý obraz {} ms · {rozpis}", pred.as_millis());
        // zatvoriť: obrazovka domova a jej obraz ostanú pre ďalšie otvorenie
        let v = r.kluc(orchidea_tv::Kluc::Domov);
        assert_eq!(v.krok, KrokS3::Zavriet);
        let odlozeny = r.odloz();
        assert!(odlozeny.as_ref().is_some_and(|o| o.obraz.is_some()), "{odlozeny:?}");
        for p in v.prikazy {
            tx.send(p).unwrap();
        }
        zbytok(&srx);

        // (1) DRUHÉ OTVORENIE: obrazovka z minulého otvorenia s obrazom – kreslenie ho len vráti
        *domov.lock().unwrap() = domov_vlastnika("PODPIS-TAJNY-2", "Prvý film");
        let t = Instant::now();
        let (mut r, v) = RelaciaS3::nova_z_pamate(st, 1.0, pamat.citaj(), odlozeny);
        assert_eq!(v.krok, KrokS3::Kresli);
        let k = r.kresli(&vz).expect("obraz");
        let po_1 = t.elapsed();
        r.vrat_kreslic(k);
        // cieľ < 100 ms (tu 5 ms); hranica voľnejšia – ladiaci preklad na stroji s mnohými prekladmi naraz
        assert!(po_1 < Duration::from_millis(1000), "druhé otvorenie {po_1:?}");
        assert!(v.zaznam[0].contains("obrazovka z minulého otvorenia, obraz z pamäte"), "{:?}", v.zaznam);
        assert!(r.kresli_sa());
        // obnova na pozadí: stav → profil (deň z pamäte vlákna – nič) → domov po 3 s; nový podpis → nič nekresliť
        let t = Instant::now();
        let (kroky, z) = h71_hostitel(&mut r, nic(v.prikazy), &tx, &srx, doma, Duration::from_secs(20));
        let obnova = t.elapsed();
        let domov_krok: Vec<&KrokS3> = kroky.iter().filter(|x| x.0 == "domov").map(|x| &x.1).collect();
        assert_eq!(domov_krok, [&KrokS3::Nic], "rovnaký obsah, iný podpis: {kroky:?}");
        assert!(!kroky.iter().any(|x| x.0 == "profil"), "profil z pamäte vlákna – bez správy: {kroky:?}");
        let rozpis = z.iter().find(|x| x.contains(" ms po údaje")).cloned().unwrap_or_default();
        assert!(rozpis.contains("obsah nezmenený") && rozpis.contains("karta bez zmeny"), "{rozpis}");
        assert!(
            z.iter().any(|x| x.starts_with("S3: otvorenie z pamäte ? ms · obnova zo servera ")
                && x.ends_with(" · zmien 0")),
            "{z:?}"
        );
        eprintln!(
            "H71 po (2. otvorenie): prvý obraz {} µs · obnova na pozadí {} ms · {rozpis}",
            po_1.as_micros(),
            obnova.as_millis()
        );
        let v = r.kluc(orchidea_tv::Kluc::Domov);
        let odlozeny = r.odloz();
        let obrazkov = kroky.iter().filter(|x| x.0 == "obrázok").count();
        assert!(
            odlozeny.as_ref().is_some_and(|o| o.obraz.is_some()),
            "obraz po {obrazkov} obrázkoch: {kroky:?}"
        );
        for p in v.prikazy {
            tx.send(p).unwrap();
        }
        zbytok(&srx);

        // (2) ZMENA NA SERVERI: názov prvej karty – obraz z pamäte hneď, po obnove len výrezy zmenenej karty
        *domov.lock().unwrap() = domov_vlastnika("PODPIS-TAJNY-3", "Celkom nový názov");
        oneskorenie.store(300, Ordering::SeqCst);
        let t = Instant::now();
        let (mut r, v) = RelaciaS3::nova_z_pamate(st, 1.0, pamat.citaj(), odlozeny);
        let k = r.kresli(&vz).expect("obraz");
        let po_2 = t.elapsed();
        r.vrat_kreslic(k);
        r.otvorene_za(po_2.as_millis());
        assert!(v.zaznam[0].contains("obraz z pamäte"), "obraz bez kreslenia: {:?}", v.zaznam);
        assert!(po_2 < Duration::from_millis(1000), "tretie otvorenie {po_2:?}");
        let (kroky, z) = h71_hostitel(&mut r, nic(v.prikazy), &tx, &srx, doma, Duration::from_secs(20));
        let riadok = format!("S3: otvorenie z pamäte {} ms · obnova zo servera ", po_2.as_millis());
        assert!(z.iter().any(|x| x.starts_with(&riadok) && x.ends_with(" · zmien 1")), "{z:?}");
        let domov_krok: Vec<&KrokS3> = kroky.iter().filter(|x| x.0 == "domov").map(|x| &x.1).collect();
        match domov_krok.as_slice() {
            [KrokS3::KresliOblast { casti }] => {
                let plocha: f32 = casti.iter().map(|c| c.w * c.h).sum();
                assert!(plocha < 1920.0 * 1080.0 * 0.25, "len zmenená karta: {casti:?}");
            }
            x => panic!("zmena karty → výrezy: {x:?}"),
        }
        let profil_put = log.lock().unwrap().iter().filter(|x| x.1.ends_with("/capabilities")).count();
        assert_eq!(
            (profil_put, profilov.load(Ordering::SeqCst)),
            (1, 1),
            "profil raz – odoslaný aj počítaný"
        );
        let domov_get = log.lock().unwrap().iter().filter(|x| x.1 == "/api/v1/home").count();
        assert_eq!(domov_get, 3, "domov raz za otvorenie (na pozadí)");
        let v = r.kluc(orchidea_tv::Kluc::Domov);
        for p in v.prikazy {
            tx.send(p).unwrap();
        }
        zbytok(&srx);
        drop(tx);

        // (3) REŠTART PROCESU: nová pamäť a vlákno – predohrev z karty do RAM, prvé otvorenie z pamäte
        let pamat = PamatDomovaS3::default();
        let (tx, srx) = spusti(pamat.clone());
        oneskorenie.store(3000, Ordering::SeqCst);
        tx.send(PrikazS3::Predohrev).unwrap();
        let karta = srx.recv_timeout(Duration::from_secs(10)).map(|s| druh_spravy(&s)).unwrap_or_default();
        assert!(karta.starts_with("záznam S3: predohrev – domov z karty do RAM (278 položiek)"), "{karta}");
        let u = pamat.citaj().expect("domov z karty v RAM");
        assert_eq!(u.zdroj, ZdrojDomova::Karta);
        assert_eq!(u.domov.polozky["m0"].nazov, "Celkom nový názov");
        let t = Instant::now();
        let (mut r, v) = RelaciaS3::nova_z_pamate(st, 1.0, pamat.citaj(), None);
        let k = r.kresli(&vz).expect("obraz");
        let po_3 = t.elapsed();
        r.vrat_kreslic(k);
        assert!(v.zaznam[0].contains("domov z pamäte (karta"), "{:?}", v.zaznam);
        eprintln!(
            "H71 po (po reštarte z karty): prvý obraz {} ms (DomovS3 a celé kreslenie)",
            po_3.as_millis()
        );
        // celé kreslenie (ladiaci preklad) – nečaká na server (3 s)
        assert!(po_3 < Duration::from_millis(3000), "po reštarte z karty {po_3:?}");
        // predohrev ide aj na server (chladno, spárované) – relácia potom ešte raz; profil sa po reštarte počíta
        // raz, ale neposiela (karta ho pozná)
        let (_, z) = h71_hostitel(&mut r, nic(v.prikazy), &tx, &srx, doma, Duration::from_secs(20));
        assert!(z.iter().any(|x| x.starts_with("S3: domov (predohrev) – ")), "{z:?}");
        zbytok(&srx);
        let profil_put = log.lock().unwrap().iter().filter(|x| x.1.ends_with("/capabilities")).count();
        assert_eq!(profil_put, 1, "profil nezmenený – neposiela sa");
        // na karte len obsah domova – bez tokenov, podpisov a adresy servera
        for i in [1, 2] {
            let b = fs::read(d.join(format!("{DOMOV}-{i}"))).unwrap_or_default();
            let t = String::from_utf8_lossy(&b);
            for tajne in ["TAJNY", "sig=", "uid=", "10.0.0.5", "Bearer"] {
                assert!(!t.contains(tajne), "domov-{i} obsahuje {tajne}");
            }
        }
        assert!(nacitaj_domov(&m).unwrap().is_some());
        // (4) odhlásenie – domov preč z RAM aj z karty
        tx.send(PrikazS3::Odhlas).unwrap();
        let (kroky, _) =
            h71_hostitel(&mut r, nic(Vec::new()), &tx, &srx, |x| x == "stav", Duration::from_secs(10));
        assert_eq!(kroky.last().map(|x| x.0.as_str()), Some("stav"));
        assert!(pamat.citaj().is_none() && nacitaj_domov(&m).unwrap().is_none());
        drop(tx);
        let _ = fs::remove_dir_all(&d);
    }

    /// H71 (pohyby v S3): posun radov domova kreslí rovno celú obrazovku (nie výrez celej obrazovky, ktorý by sa
    /// pri inom obsahu pod pásom menu zahodil a kreslil znova) a dôvod ide hostiteľovi do merania odozvy; pohyb
    /// v rade bez posunu ostáva výrez.
    #[test]
    fn h71_posun_radov_rovno_cele() {
        let d = lyra_s3::typy::rozober_domov(domov_vlastnika("x", "Prvý film").as_bytes()).unwrap();
        let u = UlozenyDomov { domov: d, obsah: 0, od: Instant::now(), zdroj: ZdrojDomova::Karta };
        let vz = vzhlad();
        let (mut r, v) = RelaciaS3::nova_z_pamate(stupnica(), 1.0, Some(u), None);
        assert_eq!(v.krok, KrokS3::Kresli);
        let k = r.kresli(&vz).expect("obraz");
        r.vrat_kreslic(k);
        let v = r.kluc(orchidea_tv::Kluc::Vpravo);
        assert!(matches!(v.krok, KrokS3::KresliOblast { .. }), "{:?}", v.krok);
        assert_eq!(r.vezmi_dovod_celeho(), None, "pohyb v rade bez posunu – výrez");
        let mut posun = false;
        for _ in 0..5 {
            let v = r.kluc(orchidea_tv::Kluc::Dole);
            if v.krok == KrokS3::Nic {
                break;
            }
            if v.krok == KrokS3::Kresli {
                assert_eq!(r.vezmi_dovod_celeho(), Some("S3, celé – posun radov"));
                assert_eq!(r.vezmi_dovod_celeho(), None, "dôvod len raz");
                posun = true;
                let k = r.kresli(&vz).expect("obraz");
                r.vrat_kreslic(k);
            } else {
                assert!(matches!(v.krok, KrokS3::KresliOblast { .. }), "{:?}", v.krok);
            }
        }
        assert!(posun, "5 radov sa na obrazovku nezmestí – aspoň jeden posun");
    }

    /// H71: rozpis času cez skutočnú sieť (vlastný server HTTP/1.1 na 127.0.0.1 s trvalým spojením): druhá
    /// požiadavka domova ide po tom istom spojení z bazéna (H54 – bez nového TCP, pri `https://` bez novej výmeny
    /// TLS); rozpis len čísla a druh cesty.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h71_rozpis_a_spojenie_z_bazena() {
        use std::io::{BufRead, BufReader};
        let telo = domov_vlastnika("p", "Prvý film");
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let prijatych = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let p2 = prijatych.clone();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(s) = s else { continue };
                p2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let telo = telo.clone();
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut s = s;
                    loop {
                        let mut riadok = String::new();
                        loop {
                            riadok.clear();
                            if r.read_line(&mut riadok).unwrap_or(0) == 0 {
                                return;
                            }
                            if riadok.trim().is_empty() {
                                break;
                            }
                        }
                        let h = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
                            telo.len()
                        );
                        if s.write_all(h.as_bytes()).and_then(|_| s.write_all(telo.as_bytes())).is_err() {
                            return;
                        }
                    }
                });
            }
        });
        let mut k = klient_siete(
            &format!("http://127.0.0.1:{port}"),
            None,
            Box::new(lyra_s3::PametTokenov::s_tokenmi(Tokeny {
                pristupovy: "a".into(),
                obnovovaci: "r".into(),
                plati_s: None,
                zariadenie: Some("z".into()),
                druh: None,
                obnova_odoslana: false,
                generacia: 0,
            })),
        )
        .unwrap();
        let _ = vezmi_merania();
        let (b, _) = k.domov_podmienene(None).unwrap().unwrap();
        let t = Instant::now();
        let d = lyra_s3::typy::rozober_domov(&b).unwrap();
        let json = t.elapsed();
        let (m1, p1) = vezmi_merania();
        let t = Instant::now();
        let (obsah_zapis, _) = domov_na_ulozenie(&d);
        let odtlacok = t.elapsed();
        k.domov_podmienene(None).unwrap().unwrap();
        let (m2, p2) = vezmi_merania();
        assert_eq!(
            (m1.len(), m1[0].co.as_str(), m1[0].stav, m1[0].nove),
            (1, "GET home", 200, true),
            "{m1:?}"
        );
        assert_eq!((m2.len(), m2[0].nove), (1, false), "druhá požiadavka po tom istom spojení: {m2:?}");
        assert!(m2[0].tcp.is_zero() && m2[0].tls.is_zero());
        assert_eq!(prijatych.load(std::sync::atomic::Ordering::SeqCst), 1, "jedno spojenie TCP");
        assert_eq!(p1.1, b.len() as u64);
        let r1 = text_rozpisu(&m1, p1);
        let r2 = text_rozpisu(&m2, p2);
        assert!(
            r1.contains("spojenia nové 1, znova 0") && r2.contains("spojenia nové 0, znova 1"),
            "{r1} | {r2}"
        );
        assert!(!r1.contains("127.0.0.1") && !r1.contains(&port.to_string()), "{r1}");
        eprintln!(
            "H71 rozpis (x86, 127.0.0.1, {} kB, {} položiek): 1. {r1} · 2. {r2} · JSON {} ms · odtlačok a zápis {} ms ({} kB)",
            b.len() / 1024,
            d.polozky.len(),
            json.as_millis(),
            odtlacok.as_millis(),
            obsah_zapis.len() / 1024
        );
        assert_eq!(druh_cesty("/api/v1/items/m1/children?x=1"), "items");
        assert_eq!(druh_cesty("/api/v1/auth/refresh"), "auth/refresh");
        assert_eq!(druh_cesty("/s3/api/v1/devices/zar-7/capabilities"), "devices");
        assert_eq!(druh_cesty("/api/v1/X9/y"), "…");
        assert!(chladne_na_predohrev(None, 70.0) && chladne_na_predohrev(Some(60.0), 70.0));
        assert!(!chladne_na_predohrev(Some(67.5), 70.0));
    }

    /// H83: overený profil platí deň pre to isté zariadenie a ten istý výstup HDMI; iný EDID alebo režim = nová
    /// generácia (prvé ohlásenie tiež), rovnaký = nič.
    #[test]
    fn h83_profil_neplati_po_zmene_hdmi() {
        let edid_a = [0u8, 255, 255, 255, 255, 255, 255, 0, 1, 2];
        let edid_b = [0u8, 255, 255, 255, 255, 255, 255, 0, 3, 4];
        oznam_hdmi(&edid_a, "1920×1080@60");
        let g = generacia_hdmi();
        assert!(!oznam_hdmi(&edid_a, "1920×1080@60"), "ten istý výstup");
        assert_eq!(generacia_hdmi(), g);
        let overeny = Some((Instant::now(), "zar-1".to_string(), g));
        assert!(profil_plati(&overeny, Some("zar-1"), generacia_hdmi()));
        assert!(!profil_plati(&overeny, Some("zar-2"), g), "iné zariadenie");
        assert!(!profil_plati(&overeny, None, g));
        assert!(!profil_plati(&None, Some("zar-1"), g));
        // iný televízor
        assert!(oznam_hdmi(&edid_b, "1920×1080@60"));
        assert!(generacia_hdmi() > g);
        assert!(!profil_plati(&overeny, Some("zar-1"), generacia_hdmi()), "iný EDID – profil znova");
        // iný režim toho istého televízora
        let g2 = generacia_hdmi();
        assert!(oznam_hdmi(&edid_b, "3840×2160@60"));
        assert!(generacia_hdmi() > g2);
        // (monotónne hodiny začínajú štartom stroja – deň dozadu len ak stroj beží dlhšie)
        if let Some(davno) = Instant::now().checked_sub(PLATNOST_PROFILU) {
            let stary = Some((davno, "zar-1".to_string(), generacia_hdmi()));
            assert!(!profil_plati(&stary, Some("zar-1"), generacia_hdmi()), "po dni znova");
        }
    }

    /// **H83:** adresa servera zmenená mimo vlákna (telefón alebo PC – H79: `zabudni` + uloženie) – vlákno pri
    /// správe `ZmenaNastaveni` zahodí starého klienta a pamäť domova a ďalší príkaz sa pripojí na novú adresu; tá
    /// istá adresa znova = nič; zmena bez správy sa zistí pri ďalšom príkaze (generácia adresy, bez karty).
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá vlákna ani dočasný priečinok")]
    fn h83_zmena_adresy_za_behu() {
        use std::sync::atomic::AtomicU64;
        use std::sync::{Arc, Mutex};
        let d = docasny("h83-adresa");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "http://10.0.0.5:8096").unwrap();
        let tokeny = Tokeny {
            pristupovy: "PRISTUPOVY-83".into(),
            obnovovaci: "OBNOVOVACI-83".into(),
            plati_s: Some(900),
            zariadenie: Some("zar-83".into()),
            druh: Some("Bearer".into()),
            obnova_odoslana: false,
            generacia: 0,
        };
        TokenyNaKarte::nove(m.clone()).uloz(&tokeny).unwrap();
        let domov = Arc::new(Mutex::new(domov_vlastnika("PODPIS-83", "Film")));
        let vytvorene: Arc<Mutex<Vec<String>>> = Default::default();
        let (dm, v2, log) = (domov.clone(), vytvorene.clone(), Ziadosti::default());
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            v2.lock().unwrap().push(adresa.to_string());
            let server = ServerH71 {
                domov: dm.clone(),
                oneskorenie_ms: Arc::new(AtomicU64::new(0)),
                log: log.clone(),
            };
            lyra_s3::Klient::novy(adresa, Box::new(PrenosSMeranim { vnutri: server }), ulozenie)
        });
        let pamat = PamatDomovaS3::default();
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno_s_pamatou(
            m.clone(),
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove()),
            vytvor,
            pamat.clone(),
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        // správy vlákna, kým nepríde `koniec` (druh správy)
        let cakaj = |koniec: &str| -> Vec<String> {
            let mut v = Vec::new();
            while let Ok(s) = srx.recv_timeout(Duration::from_secs(10)) {
                let d = druh_spravy(&s);
                let hotovo = d == koniec;
                v.push(d);
                if hotovo {
                    break;
                }
            }
            v
        };
        tx.send(PrikazS3::Domov).unwrap();
        let v = cakaj("domov");
        assert_eq!(v.last().map(String::as_str), Some("domov"), "{v:?}");
        assert!(pamat.citaj().is_some(), "domov v pamäti");
        assert_eq!(*vytvorene.lock().unwrap(), ["http://10.0.0.5:8096"]);

        // tá istá adresa uložená znova (telefón poslal nezmenenú) – nič sa nezahodí
        uloz_adresu_servera(&m, "http://10.0.0.5:8096").unwrap();
        tx.send(PrikazS3::ZmenaNastaveni).unwrap();
        let v = cakaj("stav");
        assert!(!v.iter().any(|x| x.contains("zmenená mimo S3")), "{v:?}");
        assert!(pamat.citaj().is_some());
        assert_eq!(vytvorene.lock().unwrap().len(), 1);

        // iný server z telefónu alebo PC (H79: zabudni + uloženie) → správa vláknu
        zabudni(&m).unwrap();
        uloz_adresu_servera(&m, "http://10.0.0.6:8096").unwrap();
        TokenyNaKarte::nove(m.clone()).uloz(&tokeny).unwrap();
        tx.send(PrikazS3::ZmenaNastaveni).unwrap();
        let v = cakaj("stav");
        assert!(
            v.iter()
                .any(|x| x.contains("adresa servera zmenená mimo S3") && x.contains("starý klient zahodený")),
            "{v:?}"
        );
        assert!(pamat.citaj().is_none(), "pamäť domova starého servera preč");
        assert!(nacitaj_domov(&m).unwrap().is_none(), "ani na karte");
        tx.send(PrikazS3::Domov).unwrap();
        let _ = cakaj("domov");
        assert_eq!(vytvorene.lock().unwrap().last().map(String::as_str), Some("http://10.0.0.6:8096"));

        // zmena bez správy (súbor na karte) – zistí ju ďalší príkaz
        let n = vytvorene.lock().unwrap().len();
        zabudni(&m).unwrap();
        uloz_adresu_servera(&m, "http://10.0.0.7:8096").unwrap();
        TokenyNaKarte::nove(m.clone()).uloz(&tokeny).unwrap();
        tx.send(PrikazS3::Domov).unwrap();
        let _ = cakaj("domov");
        let v = vytvorene.lock().unwrap().clone();
        assert_eq!((v.len(), v.last().map(String::as_str)), (n + 1, Some("http://10.0.0.7:8096")), "{v:?}");
        drop(tx);
        let _ = fs::remove_dir_all(&d);
    }

    /// **H142:** plagát detailu, ktorý nie je v RAM, sa pýta pred pozadím stránky (služba plagátov ide podľa poradia).
    #[test]
    fn h142_detail_plagat_pred_pozadim() {
        use orchidea_tv::Kluc;
        use orchidea_tv::s3::UdalostDomovaS3;
        let (mut r, _) = RelaciaS3::nova(stupnica(), 1.0);
        r.detail_hned.plagat_z_ram = |_, _| None;
        let domov = lyra_s3::typy::rozober_domov(
            br#"{"blocks":[{"id":"b1","type":"row","layout":"poster","item_ids":["m1"]}],
                "items":{"m1":{"id":"m1","kind":"movie","title":"A","images":{"poster":"/i/1","backdrop":"/b/1"}}}}"#,
        )
        .unwrap();
        r.sprava(SpravaS3::Domov(UdalostDomovaS3::Udaje(Box::new(domov))));
        let v = r.kluc(Kluc::Ok);
        assert!(matches!(&r.obrazovka, ObrazovkaS3::Detail(d) if d.id() == "m1"));
        let ziadosti: Vec<String> = v
            .prikazy
            .iter()
            .flat_map(|p| match p {
                PrikazS3::Obrazky { ziadosti, .. } => ziadosti.iter().map(|z| z.id.clone()).collect(),
                _ => Vec::new(),
            })
            .collect();
        assert_eq!(ziadosti.first().map(String::as_str), Some("m1#plagat"), "{ziadosti:?}");
        assert!(ziadosti.contains(&"m1".to_string()), "pozadie po plagáte: {ziadosti:?}");
    }

    /// **H117 (vlastník 8. 12. 20:23):** OK na karte → detail **hneď** (prvé kreslenie pred odpoveďou servera) zo
    /// súhrnu karty, plagát z RAM a ostrejší na pozadí; doplnenie polí zo servera bez nového detailu; detail vopred
    /// po pokoji a z neho OK bez otázky na server; neskoré doplnenie po odchode detail neotvorí; chyba doplnenia.
    #[test]
    fn h117_detail_hned_vopred_a_doplnenie() {
        use orchidea_tv::Kluc;
        use orchidea_tv::s3::{UdalostDetailuS3 as UD, UdalostDomovaS3};
        let (mut r, _) = RelaciaS3::nova(stupnica(), 1.0);
        r.detail_hned.plagat_z_ram = |cesta, _| {
            (cesta == "/i/1").then(|| orchidea_tv::s3::Plagat { body: vec![0; 20 * 30], w: 20, h: 30 })
        };
        let domov = lyra_s3::typy::rozober_domov(
            br#"{"blocks":[{"id":"b1","type":"row","layout":"poster","item_ids":["m1","m2","m3"]}],
                "items":{"m1":{"id":"m1","kind":"movie","title":"Tajny","year":2001,"images":{"poster":"/i/1?sig=x"}},
                         "m2":{"id":"m2","kind":"movie","title":"B","images":{"poster":"/i/2"}},
                         "m3":{"id":"m3","kind":"movie","title":"C","images":{"poster":"/i/3"}}}}"#,
        )
        .unwrap();
        r.sprava(SpravaS3::Domov(UdalostDomovaS3::Udaje(Box::new(domov))));
        // zameraná karta m1 – detail vopred naplánovaný po pokoji
        let t = r.najblizsi_termin().expect("detail vopred po pokoji");
        assert!(t > Instant::now() + Duration::from_millis(200));
        // OK pred pokojom → detail hneď zo súhrnu (bez siete), plagát z RAM, ostrejší sa pýta na pozadí
        let v = r.kluc(Kluc::Ok);
        assert_eq!(v.krok, KrokS3::Kresli);
        assert!(matches!(&r.obrazovka, ObrazovkaS3::Detail(d) if d.id() == "m1"));
        assert!(r.najblizsi_termin().is_none(), "vopred zrušené");
        assert!(v.prikazy.contains(&PrikazS3::Polozka("m1".into())));
        let ziadosti: Vec<String> = v
            .prikazy
            .iter()
            .flat_map(|p| match p {
                PrikazS3::Obrazky { ziadosti, .. } => ziadosti.iter().map(|z| z.id.clone()).collect(),
                _ => Vec::new(),
            })
            .collect();
        assert!(ziadosti.contains(&"m1#plagat".to_string()), "ostrejší plagát na pozadí: {ziadosti:?}");
        assert!(
            r.detail_hned
                .meranie
                .as_ref()
                .is_some_and(|m| m.plagat_z_ram && m.zdroj == crate::s3_detail::ZdrojDetailu::Suhrn)
        );
        // prvé kreslenie pred odpoveďou servera
        assert!(r.kresli(&vzhlad()).is_some());
        assert!(r.detail_hned.meranie.as_ref().is_some_and(|m| m.obraz_ms.is_some()));
        // doplnenie zo servera: ten istý detail (zásobník len domov), riadok merania bez id a názvu
        let d = lyra_s3::typy::rozober_detail(
            br#"{"id":"m1","kind":"movie","title":"Tajny","year":2001,"images":{"poster":"/i/1?sig=x"},
                "runtime_minutes":95,"genres":["Drama"]}"#,
        )
        .unwrap();
        let v = r.sprava(SpravaS3::Detail(UD::Udaje(Box::new(d.clone()))));
        assert_eq!(v.krok, KrokS3::Kresli, "zmenené polia");
        assert_eq!(r.spat.len(), 1, "nový detail sa neotvoril");
        let riadok = v.zaznam.iter().find(|z| z.starts_with("S3: detail z pamäte ")).expect("riadok merania");
        assert!(riadok.contains(" ms · doplnené zo servera ") && riadok.contains("zmena"), "{riadok}");
        assert!(!riadok.contains("m1") && !riadok.contains("Tajny") && !riadok.contains("/i/"), "{riadok}");
        // ostrejší plagát prišiel → už sa nepýta
        let p = orchidea_tv::s3::Plagat { body: vec![0; 200 * 300], w: 200, h: 300 };
        r.sprava(SpravaS3::Obrazok("m1#plagat".into(), p));
        assert!(r.detail_hned.ostry_plagat.is_none());
        // ten istý detail znova od servera (po pozretí a pod.) – bez zmeny nič
        assert_eq!(r.sprava(SpravaS3::Detail(UD::Udaje(Box::new(d)))).krok, KrokS3::Nic);
        // Späť → domov; m1 v pamäti – vopred nie; ▶ na m2 → vopred po pokoji
        r.kluc(Kluc::Spat);
        assert!(matches!(r.obrazovka, ObrazovkaS3::Domov(_)));
        assert!(r.najblizsi_termin().is_none(), "m1 už v pamäti");
        r.kluc(Kluc::Vpravo);
        let t = r.najblizsi_termin().expect("vopred m2");
        assert!(r.termin(Instant::now()).prikazy.is_empty(), "pred pokojom nič");
        assert_eq!(r.termin(t).prikazy, vec![PrikazS3::DetailVopred("m2".into())]);
        assert!(r.termin(t).prikazy.is_empty() && r.najblizsi_termin().is_none(), "raz");
        let d2 =
            lyra_s3::typy::rozober_detail(br#"{"id":"m2","kind":"movie","title":"B","runtime_minutes":80}"#)
                .unwrap();
        assert_eq!(r.sprava(SpravaS3::DetailVopred(Box::new(d2))).krok, KrokS3::Nic, "len do pamäte");
        // OK na m2 → celý detail z pamäte, čerstvý – bez otázky na server
        let v = r.kluc(Kluc::Ok);
        assert!(matches!(&r.obrazovka, ObrazovkaS3::Detail(d) if d.id() == "m2"));
        assert!(!v.prikazy.iter().any(|p| matches!(p, PrikazS3::Polozka(_))), "{:?}", v.prikazy);
        assert!(r.kresli(&vzhlad()).is_some());
        let v = r.kluc(Kluc::Dole);
        assert!(
            v.zaznam
                .iter()
                .any(|z| z.starts_with("S3: detail z pamäte ") && z.contains("bez otázky na server")),
            "{:?}",
            v.zaznam
        );
        // m3 zo súhrnu; Späť pred doplnením → neskoré doplnenie detail neotvorí (len do pamäte)
        r.kluc(Kluc::Spat);
        r.kluc(Kluc::Vpravo);
        let v = r.kluc(Kluc::Ok);
        assert!(v.prikazy.contains(&PrikazS3::Polozka("m3".into())));
        r.kluc(Kluc::Spat);
        assert!(matches!(r.obrazovka, ObrazovkaS3::Domov(_)));
        let d3 = lyra_s3::typy::rozober_detail(br#"{"id":"m3","kind":"movie","title":"C"}"#).unwrap();
        r.sprava(SpravaS3::Detail(UD::Udaje(Box::new(d3))));
        assert!(matches!(r.obrazovka, ObrazovkaS3::Domov(_)), "človek odišiel – detail sa neotvoril");
        assert!(crate::s3_detail::zamkni(&r.detail_hned.pamat).detaily.vek("m3").is_some());
        // doplnenie zlyhalo – detail zo súhrnu ostáva, riadok s druhom chyby
        r.detail_hned.pamat = Default::default();
        crate::s3_detail::zamkni(&r.detail_hned.pamat).suhrny.vloz(
            &lyra_s3::typy::rozober_detail(br#"{"id":"m2","kind":"movie","title":"B"}"#).unwrap().suhrn,
        );
        r.kluc(Kluc::Vlavo);
        r.kluc(Kluc::Ok);
        assert!(matches!(&r.obrazovka, ObrazovkaS3::Detail(d) if d.id() == "m2"));
        assert!(r.kresli(&vzhlad()).is_some());
        let v = r.sprava(SpravaS3::Chyba { operacia: "detail", druh: "sieť nedostupná" });
        assert!(matches!(r.obrazovka, ObrazovkaS3::Detail(_)), "detail ostáva");
        assert!(
            v.zaznam.iter().any(|z| z.contains("doplnenie zo servera zlyhalo (sieť nedostupná")),
            "{:?}",
            v.zaznam
        );
    }

    /// **H117:** titulky vo vlastnom vlákne – súbor zo skúšobného servera (http, lokálne), chybový stav ako chyba.
    #[test]
    fn h117_titulky_vo_vlastnom_vlakne() {
        use std::io::{BufRead, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let mut r = io::BufReader::new(s.try_clone().unwrap());
                let mut s = s;
                let mut prvy = String::new();
                r.read_line(&mut prvy).unwrap();
                loop {
                    let mut x = String::new();
                    if r.read_line(&mut x).unwrap_or(0) == 0 || x.trim().is_empty() {
                        break;
                    }
                }
                let telo = "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nAhoj\n";
                let o = if prvy.contains("/t.vtt") {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{telo}",
                        telo.len()
                    )
                } else {
                    "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                };
                let _ = s.write_all(o.as_bytes());
            }
        });
        let url =
            |c: &str| orchidea_siet::http::Url::rozober(&format!("http://127.0.0.1:{port}{c}")).unwrap();
        assert!(stiahni_titulky(&url("/t.vtt?sig=x"), CAKANIE_TITULKOV).unwrap().starts_with(b"WEBVTT"));
        assert_eq!(stiahni_titulky(&url("/nie.vtt"), CAKANIE_TITULKOV), Err("server odmietol (stav HTTP)"));
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        let posli: PosliZdielane = std::sync::Arc::new(move |s| {
            let _ = tx.lock().unwrap().send(s);
        });
        static RAD: ZamokRaduTitulkov = std::sync::Mutex::new(RadTitulkov::novy(LehotyTitulkov {
            cakanie: CAKANIE_TITULKOV,
            znova_po: TITULKY_ZNOVA_PO,
            cakanie_znova: CAKANIE_TITULKOV_ZNOVA,
            opakovani: 1,
        }));
        titulky_vo_vlakne(&RAD, "m\next_1".into(), "ext_1".into(), url("/t.vtt"), posli, Duration::ZERO);
        let z = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(matches!(&z, SpravaS3::Zaznam(z) if z.starts_with("S3: titulky ext_1 – 1 kB za ")), "{z:?}");
        let t = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(matches!(&t, SpravaS3::Titulky(t) if t.id == "ext_1" && t.bajty.starts_with(b"WEBVTT")));
    }

    /// **H154 (nález H151 d2):** náhodný výber z ľavého menu (filmy aj seriály, filter, ktorý index nevie) –
    /// najviac [`NAHODNY_STRAN`] žiadostí spolu. H121 pýtal každý druh zvlášť po [`NAHODNY_STRAN`] strán (až 10
    /// žiadostí a rozbor JSON s 200 položkami na X96 – ~2× pomalší ako Filmy či Seriály).
    #[test]
    fn h154_nahodny_oba_druhy_najviac_stran() {
        #[derive(Clone)]
        struct Nekonecne(std::sync::Arc<std::sync::Mutex<Vec<String>>>, bool);
        impl lyra_s3::Prenos for Nekonecne {
            fn posli(
                &mut self,
                _: orchidea_siet::http::Metoda,
                url: &orchidea_siet::http::Url,
                _: &[(&str, &str)],
                _: Option<&[u8]>,
            ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
                let mut c = self.0.lock().unwrap();
                c.push(url.cesta.clone());
                let n = c.len();
                let druh = if url.cesta.contains("kind=series") { "series" } else { "movie" };
                // bez filmov (self.1) – strana filmov prázdna
                let telo = if self.1 && druh == "movie" {
                    r#"{"items":[],"next_cursor":null}"#.to_string()
                } else {
                    format!(
                        r#"{{"items":[{{"id":"{druh}{n}","kind":"{druh}","title":"T"}}],"next_cursor":"c{n}"}}"#
                    )
                };
                Ok(lyra_s3::Odpoved {
                    hlavicka: orchidea_siet::http::Hlavicka {
                        stav: 200,
                        dovod: "OK".into(),
                        polia: vec![("content-type".into(), "application/json".into())],
                    },
                    telo: Box::new(io::Cursor::new(telo.into_bytes())),
                })
            }
        }
        let klient = |bez_filmov: bool| {
            let cesty = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let t = Tokeny {
                pristupovy: "p".into(),
                obnovovaci: "o".into(),
                plati_s: Some(3600),
                zariadenie: Some("z".into()),
                druh: Some("Bearer".into()),
                obnova_odoslana: false,
                generacia: 0,
            };
            let k = lyra_s3::Klient::novy(
                "http://10.0.0.5:8096",
                Box::new(Nekonecne(cesty.clone(), bez_filmov)),
                Box::new(lyra_s3::PametTokenov::s_tokenmi(t)),
            )
            .unwrap();
            (k, cesty)
        };
        let f = lyra_s3::FilterPoloziek { zaner: Some("Akcia".into()), ..Default::default() };
        let (mut k, cesty) = klient(false);
        let (id, n) = nahodny_titul(&mut k, &f, 7, None).unwrap();
        let c = cesty.lock().unwrap().clone();
        println!("H154 náhodný výber bez indexu: {} žiadostí, {n} kandidátov", c.len());
        assert!(id.is_some());
        assert!(c.len() <= NAHODNY_STRAN, "najviac {NAHODNY_STRAN} žiadostí spolu: {c:?}");
        assert!(
            c.iter().any(|x| x.contains("kind=movie")) && c.iter().any(|x| x.contains("kind=series")),
            "{c:?}"
        );
        // pomer z indexu: len vybraný druh (najviac 5 strán)
        for (pomer, druh) in [((5, 0), "movie"), ((0, 5), "series")] {
            let (mut k, cesty) = klient(false);
            let (id, _) = nahodny_titul(&mut k, &f, 7, Some(pomer)).unwrap();
            let c = cesty.lock().unwrap().clone();
            assert!(id.is_some_and(|i| i.starts_with(druh)), "{druh}");
            let len_druh = c.iter().all(|x| x.contains(&format!("kind={druh}")));
            assert!(c.len() == NAHODNY_STRAN && len_druh, "{c:?}");
        }
        // vybraný druh s filtrom nedá nič → druhý (spolu stále najviac 5 strán)
        let (mut k, cesty) = klient(true);
        let (id, _) = nahodny_titul(&mut k, &f, 7, Some((5, 0))).unwrap();
        let c = cesty.lock().unwrap().clone();
        assert!(id.is_some_and(|i| i.starts_with("series")));
        assert!(c[0].contains("kind=movie") && c.len() == NAHODNY_STRAN, "{c:?}");
        // pomer filmov a seriálov z indexu (dostupné, každý titul raz)
        let mut i = IndexKniznice::default();
        i.pridaj(suhrn_s3("m1", "movie", "A", None));
        i.pridaj(suhrn_s3("m2", "movie", "B", None));
        i.pridaj(suhrn_s3("s1", "series", "C", None));
        assert_eq!(pocty_druhov(&i), (2, 1));
    }

    /// **H154 (nález H151 d4):** detail vopred (karta v knižnici po 300 ms pokoja) sa v teple nepýta – rovnaké pravidlo
    /// tepla ako predohrev a plagáty; OK na karte ide na server ako predtým.
    #[test]
    fn h154_detail_vopred_nie_v_teple() {
        let d = docasny("h154-detail-teplo");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "http://10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone())
            .uloz(&Tokeny {
                pristupovy: "p".into(),
                obnovovaci: "o".into(),
                plati_s: Some(3600),
                zariadenie: Some("z".into()),
                druh: Some("Bearer".into()),
                obnova_odoslana: false,
                generacia: 0,
            })
            .unwrap();
        let setup = std::sync::Arc::new(std::sync::Mutex::new(None));
        let (mut v, log, zaznam) = vlakno_h147(&m, &setup);
        let detailov =
            |l: &Ziadosti| l.lock().unwrap().iter().filter(|x| x.1.starts_with("/api/v1/items/")).count();
        v.teplo = || true;
        v.prikaz(PrikazS3::DetailVopred("m1".into()));
        v.prikaz(PrikazS3::DetailVopred("m2".into()));
        println!("H154 záznam v teple {:?}", zaznam.lock().unwrap());
        assert_eq!(detailov(&log), 0, "v teple detail vopred nejde na server");
        let teplych =
            |z: &Zaznam147| z.lock().unwrap().iter().filter(|x| x.contains("krabička je teplá")).count();
        assert_eq!(teplych(&zaznam), 1, "riadok raz: {:?}", zaznam.lock().unwrap());
        v.teplo = || false;
        v.prikaz(PrikazS3::DetailVopred("m3".into()));
        assert_eq!(detailov(&log), 1, "chladná krabička – detail vopred ide");
        let _ = fs::remove_dir_all(d);
    }

    /// **H154:** rad titulkov – tá istá stopa raz, pri plných miestach čaká posledná voľba (staršia čakajúca preč),
    /// nezvolená sa po vypršaní neopakuje a uvoľní miesto čakajúcej, vypnutie zruší čakajúcu.
    #[test]
    fn h154_rad_titulkov() {
        let mut r = RadTitulkov::novy(LehotyTitulkov {
            cakanie: Duration::ZERO,
            znova_po: Duration::ZERO,
            cakanie_znova: Duration::ZERO,
            opakovani: 1,
        });
        let z = |k: &str| ZiadostTitulkov {
            kluc: k.into(),
            id: k.into(),
            url: orchidea_siet::http::Url::rozober("http://127.0.0.1/t.vtt").unwrap(),
            posli: std::sync::Arc::new(|_| {}),
            odklad: Duration::ZERO,
        };
        assert!(matches!(r.ziadaj(z("a")), (KrokTitulkov::Spusti(_), None)));
        assert!(
            matches!(r.ziadaj(z("a")), (KrokTitulkov::Pripojene, None)),
            "tá istá stopa sa nesťahuje znova"
        );
        assert!(matches!(r.ziadaj(z("b")), (KrokTitulkov::Spusti(_), None)));
        assert!(matches!(r.ziadaj(z("c")), (KrokTitulkov::Caka, None)));
        assert!(
            matches!(r.ziadaj(z("d")), (KrokTitulkov::Caka, Some(ref x)) if x == "c"),
            "staršia čakajúca preč"
        );
        // a vypršalo – už nie je zvolená: bez opakovania, miesto voľné → d na rad
        let d = r.po_vyprsani("a").expect("a sa vzdá").expect("d na rad");
        assert_eq!(d.kluc, "d");
        assert_eq!(r.beziace, ["b", "d"]);
        // d je zvolená – po vypršaní sa skúsi ešte raz (miesto ostáva)
        assert!(r.po_vyprsani("d").is_none());
        // ďalšia voľba čaká; vypnutie titulkov ju zruší a nič nejde na rad
        assert!(matches!(r.ziadaj(z("e")), (KrokTitulkov::Caka, None)));
        assert_eq!(r.zvol_nic().as_deref(), Some("e"));
        assert!(r.hotovo("b").is_none());
        assert!(matches!(r.po_vyprsani("d"), Some(None)), "už nie je zvolená");
        assert!(r.beziace.is_empty());
    }

    /// **H154 (nález H151 D1, bod 12 vlastníka – titulky bez reštartu):** pomalý server (vložené titulky vyťahuje až
    /// na žiadosť). Zapnutá stopa A, znova A (vypnúť a zapnúť v OSD), potom B (pomalá) a nakoniec C – posledná voľba
    /// sa musí stiahnuť, keď sa miesto uvoľní; A sa nesťahuje druhýkrát. Pred opravou: A dvakrát, C „priveľa
    /// sťahovaní naraz, vynechané“ a titulky C neprídu (2–4 min ani potom).
    #[test]
    fn h154_titulky_posledna_volba_a_bez_dvojiteho() {
        use std::io::{BufRead, Write};
        use std::sync::{Arc, Mutex};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let ziadosti: Arc<Mutex<Vec<String>>> = Arc::default();
        let z = ziadosti.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let z = z.clone();
                std::thread::spawn(move || {
                    let mut r = io::BufReader::new(s.try_clone().unwrap());
                    let mut s = s;
                    let mut prvy = String::new();
                    r.read_line(&mut prvy).unwrap_or(0);
                    loop {
                        let mut x = String::new();
                        if r.read_line(&mut x).unwrap_or(0) == 0 || x.trim().is_empty() {
                            break;
                        }
                    }
                    let cesta = prvy.split(' ').nth(1).unwrap_or("").to_string();
                    z.lock().unwrap().push(cesta.clone());
                    if cesta.starts_with("/pomale") {
                        // server vyťahuje titulky – neodpovedá (spojenie drží, kým ho klient nezavrie)
                        let mut b = [0u8; 64];
                        let _ = io::Read::read(&mut r, &mut b);
                        return;
                    }
                    let telo = "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nAhoj\n";
                    let _ = s.write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{telo}",
                            telo.len()
                        )
                        .as_bytes(),
                    );
                });
            }
        });
        let url =
            |c: &str| orchidea_siet::http::Url::rozober(&format!("http://127.0.0.1:{port}{c}")).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        let posli: PosliZdielane = Arc::new(move |s| {
            let _ = tx.lock().unwrap().send(s);
        });
        // lehoty skrátené (čakanie 1 s, opakovanie po 0,2 s s čakaním 1 s)
        static RAD: ZamokRaduTitulkov = std::sync::Mutex::new(RadTitulkov::novy(LehotyTitulkov {
            cakanie: Duration::from_secs(1),
            znova_po: Duration::from_millis(200),
            cakanie_znova: Duration::from_secs(1),
            opakovani: 1,
        }));
        let ziadaj = |id: &str, cesta: &str| {
            titulky_vo_vlakne(
                &RAD,
                format!("film\n{id}"),
                id.into(),
                url(cesta),
                posli.clone(),
                Duration::ZERO,
            )
        };
        ziadaj("emb_a", "/pomale-a.vtt");
        std::thread::sleep(Duration::from_millis(200));
        ziadaj("emb_a", "/pomale-a.vtt");
        std::thread::sleep(Duration::from_millis(200));
        ziadaj("emb_b", "/pomale-b.vtt");
        std::thread::sleep(Duration::from_millis(200));
        ziadaj("ext_c", "/rychle-c.vtt");
        let mut zaznam = Vec::new();
        let mut prisli = None;
        let koniec = Instant::now() + Duration::from_secs(15);
        while let Some(zostava) = koniec.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(zostava) {
                Ok(SpravaS3::Titulky(t)) => {
                    prisli = Some(t.id);
                    break;
                }
                Ok(SpravaS3::Zaznam(z)) => zaznam.push(z),
                Ok(_) => {}
                Err(_) => break,
            }
        }
        let ziadosti = ziadosti.lock().unwrap().clone();
        println!("H154 záznam {zaznam:?}\nH154 žiadosti {ziadosti:?}");
        assert_eq!(prisli.as_deref(), Some("ext_c"), "posledná voľba sa stiahne: {zaznam:?}");
        assert_eq!(
            ziadosti.iter().filter(|c| c.starts_with("/pomale-a")).count(),
            1,
            "A len raz: {ziadosti:?}"
        );
        assert!(!zaznam.iter().any(|z| z.contains("vynechané")), "{zaznam:?}");
        assert!(
            zaznam.iter().any(|z| z == "S3: titulky emb_a – už sa sťahujú, bez druhého sťahovania"),
            "{zaznam:?}"
        );
        assert!(zaznam.iter().any(|z| z.starts_with("S3: titulky ext_c – 2 sťahovania bežia")), "{zaznam:?}");
        assert!(
            zaznam
                .iter()
                .any(|z| z.starts_with("S3: titulky emb_a – server neodpovedal za 1 s, už nie sú zvolené")),
            "{zaznam:?}"
        );
    }

    /// **H169 (rozbor 9. 12. časť 8 – titulky `emb_…` „čas vypršal“ po dvoch pokusoch, server ich vyťahoval ~45–60 s):**
    /// server odpovie až na tretiu požiadavku – titulky prídu (viac opakovaní s rastúcim odstupom); pri štarte filmu
    /// sa prvá požiadavka pošle až po odklade. Pred opravou: po 2. pokuse „chyba (čas vypršal)“.
    #[test]
    fn h169_titulky_viac_opakovani_a_odklad() {
        use std::io::{BufRead, Write};
        use std::sync::{Arc, Mutex};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let ziadosti: Arc<Mutex<Vec<(String, Instant)>>> = Arc::default();
        let z = ziadosti.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let z = z.clone();
                std::thread::spawn(move || {
                    let mut r = io::BufReader::new(s.try_clone().unwrap());
                    let mut s = s;
                    let mut prvy = String::new();
                    r.read_line(&mut prvy).unwrap_or(0);
                    loop {
                        let mut x = String::new();
                        if r.read_line(&mut x).unwrap_or(0) == 0 || x.trim().is_empty() {
                            break;
                        }
                    }
                    let cesta = prvy.split(' ').nth(1).unwrap_or("").to_string();
                    let n = {
                        let mut z = z.lock().unwrap();
                        z.push((cesta.clone(), Instant::now()));
                        z.iter().filter(|(c, _)| *c == cesta).count()
                    };
                    // prvé dve požiadavky: server vyťahuje – neodpovedá, kým klient spojenie nezavrie
                    if n <= 2 {
                        let mut b = [0u8; 64];
                        let _ = io::Read::read(&mut r, &mut b);
                        return;
                    }
                    let telo = "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nAhoj\n";
                    let _ = s.write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{telo}",
                            telo.len()
                        )
                        .as_bytes(),
                    );
                });
            }
        });
        let url = orchidea_siet::http::Url::rozober(&format!("http://127.0.0.1:{port}/emb.vtt")).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        let posli: PosliZdielane = Arc::new(move |s| {
            let _ = tx.lock().unwrap().send(s);
        });
        static RAD: ZamokRaduTitulkov = std::sync::Mutex::new(RadTitulkov::novy(LehotyTitulkov {
            cakanie: Duration::from_millis(400),
            znova_po: Duration::from_millis(100),
            cakanie_znova: Duration::from_millis(400),
            opakovani: OPAKOVANI_TITULKOV,
        }));
        let t0 = Instant::now();
        titulky_vo_vlakne(&RAD, "film\nemb_1".into(), "emb_1".into(), url, posli, Duration::from_millis(300));
        let mut zaznam = Vec::new();
        let titulky = loop {
            match rx.recv_timeout(Duration::from_secs(30)).expect("titulky alebo chyba") {
                SpravaS3::Titulky(t) => break t,
                SpravaS3::Zaznam(z) => {
                    assert!(!z.contains("chyba"), "{z} / {zaznam:?}");
                    zaznam.push(z)
                }
                x => panic!("{x:?}"),
            }
        };
        assert_eq!(titulky.id, "emb_1");
        let z = ziadosti.lock().unwrap().clone();
        assert_eq!(z.len(), 3, "{z:?}");
        assert!(z[0].1.duration_since(t0) >= Duration::from_millis(300), "odklad pri štarte filmu");
        assert_eq!(zaznam.iter().filter(|z| z.contains("server neodpovedal")).count(), 2, "{zaznam:?}");
    }

    /// **H175 d1:** titulky odložené pri štarte filmu sa po odklade nepýtajú, keď medzitým film skončil (voľba zrušená)
    /// – server ich nevyťahuje zbytočne a miesto v rade sa uvoľní. Pred opravou: požiadavka po odklade aj tak.
    #[test]
    fn h175_odlozene_titulky_po_konci_filmu() {
        use std::sync::{Arc, Mutex};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let spojeni = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let sp = spojeni.clone();
        std::thread::spawn(move || {
            for _s in l.incoming().flatten() {
                sp.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        });
        let url = orchidea_siet::http::Url::rozober(&format!("http://127.0.0.1:{port}/emb.vtt")).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        let posli: PosliZdielane = Arc::new(move |s| {
            let _ = tx.lock().unwrap().send(s);
        });
        static RAD: ZamokRaduTitulkov = std::sync::Mutex::new(RadTitulkov::novy(LehotyTitulkov {
            cakanie: Duration::from_secs(1),
            znova_po: Duration::from_millis(100),
            cakanie_znova: Duration::from_secs(1),
            opakovani: 1,
        }));
        titulky_vo_vlakne(
            &RAD,
            "film\nemb_1".into(),
            "emb_1".into(),
            url,
            posli.clone(),
            Duration::from_millis(300),
        );
        // koniec filmu počas odkladu (KoniecFilmu → titulky_nezvolene)
        titulky_nezvolene(&RAD, &posli);
        let z = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(
            matches!(&z, SpravaS3::Zaznam(z) if z == "S3: titulky emb_1 – po odklade už nie sú zvolené, nesťahujú sa"),
            "{z:?}"
        );
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(spojeni.load(std::sync::atomic::Ordering::SeqCst), 0, "server sa nepýtal");
        assert!(zamkni_rad(&RAD).beziace.is_empty(), "miesto uvoľnené");
    }

    /// **H158 (nález H157 d4):** titulky filmu A (`ext_1`) prídu až po konci filmu A, keď hrá film B s titulkami
    /// `ext_1` – správa nesie len id stopy, preto sa výsledok stopy, ktorá už nie je zvolená, zahodí (do záznamu len
    /// id a veľkosť). Prehrávač filmu B dostane len svoje titulky.
    #[test]
    fn h158_titulky_ineho_filmu_sa_neposlu() {
        use std::io::{BufRead, Write};
        use std::sync::{Arc, Mutex};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let (pusti_tx, pusti_rx) = std::sync::mpsc::channel::<()>();
        let pusti_rx = Arc::new(Mutex::new(pusti_rx));
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let pusti = pusti_rx.clone();
                std::thread::spawn(move || {
                    let mut r = io::BufReader::new(s.try_clone().unwrap());
                    let mut s = s;
                    let mut prvy = String::new();
                    r.read_line(&mut prvy).unwrap_or(0);
                    loop {
                        let mut x = String::new();
                        if r.read_line(&mut x).unwrap_or(0) == 0 || x.trim().is_empty() {
                            break;
                        }
                    }
                    let cesta = prvy.split(' ').nth(1).unwrap_or("").to_string();
                    if cesta.starts_with("/film-a") {
                        // odpoveď filmu A až keď skúška povie (po konci filmu A)
                        let _ = pusti.lock().unwrap().recv_timeout(Duration::from_secs(10));
                    }
                    let telo = format!("WEBVTT\n\n00:00:01.000 --> 00:00:02.000\n{cesta}\n");
                    let _ = s.write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{telo}",
                            telo.len()
                        )
                        .as_bytes(),
                    );
                });
            }
        });
        let url =
            |c: &str| orchidea_siet::http::Url::rozober(&format!("http://127.0.0.1:{port}{c}")).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        let posli: PosliZdielane = Arc::new(move |s| {
            let _ = tx.lock().unwrap().send(s);
        });
        static RAD: ZamokRaduTitulkov = std::sync::Mutex::new(RadTitulkov::novy(LehotyTitulkov {
            cakanie: Duration::from_secs(10),
            znova_po: Duration::from_millis(200),
            cakanie_znova: Duration::from_secs(1),
            opakovani: 1,
        }));
        // film A: titulky ext_1 (server odpovie neskôr); koniec filmu A (KoniecFilmu → bez voľby); film B: ext_1
        titulky_vo_vlakne(
            &RAD,
            "film-a\next_1".into(),
            "ext_1".into(),
            url("/film-a.vtt"),
            posli.clone(),
            Duration::ZERO,
        );
        std::thread::sleep(Duration::from_millis(200));
        titulky_nezvolene(&RAD, &posli);
        titulky_vo_vlakne(
            &RAD,
            "film-b\next_1".into(),
            "ext_1".into(),
            url("/film-b.vtt"),
            posli.clone(),
            Duration::ZERO,
        );
        let mut titulky = Vec::new();
        let mut zaznam = Vec::new();
        let cakaj = |do_: Instant, titulky: &mut Vec<String>, zaznam: &mut Vec<String>| {
            while let Some(zostava) = do_.checked_duration_since(Instant::now()) {
                match rx.recv_timeout(zostava) {
                    Ok(SpravaS3::Titulky(t)) => titulky.push(String::from_utf8_lossy(&t.bajty).into_owned()),
                    Ok(SpravaS3::Zaznam(z)) => zaznam.push(z),
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
        };
        cakaj(Instant::now() + Duration::from_millis(1500), &mut titulky, &mut zaznam);
        assert_eq!(titulky.len(), 1, "titulky filmu B: {zaznam:?}");
        assert!(titulky[0].contains("/film-b.vtt"), "{titulky:?}");
        // teraz dobehne sťahovanie filmu A – prehrávaču filmu B nejde
        pusti_tx.send(()).unwrap();
        cakaj(Instant::now() + Duration::from_millis(1500), &mut titulky, &mut zaznam);
        println!("H158 záznam {zaznam:?}");
        assert_eq!(titulky.len(), 1, "titulky filmu A po jeho konci prišli prehrávaču B: {titulky:?}");
        assert!(
            zaznam.iter().any(|z| z.starts_with("S3: titulky ext_1 – 1 kB, už nie sú zvolené – zahodené"))
        );
        assert!(RAD.lock().unwrap().beziace.is_empty(), "miesto uvoľnené");
    }

    /// **H117:** hlásenie priebehu, ktoré neprešlo pre sieť (po Stop dlhého filmu), sa pošle znova po 3, 10, 30 s;
    /// novšie tej istej položky ho nahradí, úspešné zruší; najviac 4 položky.
    #[test]
    fn h117_odlozene_priebehy() {
        let p = |id: &str, ms: u64| lyra_s3::Priebeh {
            polozka: id.into(),
            subor: None,
            pozicia_ms: ms,
            dlzka_ms: None,
            udalost: lyra_s3::UdalostPriebehu::Stop,
            relacia: None,
            jazyk_zvuku: None,
            jazyk_titulkov: None,
        };
        let t = Instant::now();
        let mut o = OdlozenePriebehy::default();
        assert_eq!(o.najblizsi(t), None);
        assert!(o.odloz(p("a", 1), 0, t));
        assert_eq!(o.najblizsi(t), Some(Duration::from_secs(3)));
        assert!(o.na_rade(t + Duration::from_secs(2)).is_empty());
        // novšie hlásenie tej istej položky nahradí staršie
        assert!(o.odloz(p("a", 2), 0, t));
        let r = o.na_rade(t + Duration::from_secs(3));
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].0.pozicia_ms, r[0].1), (2, 0));
        assert_eq!(o.najblizsi(t), None, "vybrané");
        assert!(o.odloz(p("a", 2), 1, t) && o.najblizsi(t) == Some(Duration::from_secs(10)));
        assert!(o.odloz(p("a", 2), 2, t) && o.najblizsi(t) == Some(Duration::from_secs(30)));
        assert!(!o.odloz(p("a", 2), 3, t), "pokusy minuli – vzdané");
        assert_eq!(o.najblizsi(t), None);
        for i in 0..6 {
            o.odloz(p(&format!("x{i}"), 0), 0, t);
        }
        assert_eq!(o.v.len(), NAJVIAC_ODLOZENYCH_PRIEBEHOV);
        o.preslo("x5");
        assert_eq!(o.v.len(), NAJVIAC_ODLOZENYCH_PRIEBEHOV - 1);
    }

    /// **H168:** titulky plánu bez adresy (skúšky poradia jazykov) dostanú adresu súboru – prehrávač ich dostane
    /// súborom ([`dorucitelne_titulky`]).
    fn s_adresami_titulkov(mut p: lyra_s3::Plan) -> lyra_s3::Plan {
        for t in &mut p.titulky {
            if t.url.is_none() {
                t.url = Some(format!("/titulky/{}", t.id));
                t.dorucenie = lyra_s3::DorucenieTitulkov::Externe;
            }
        }
        p
    }

    /// H83: zvuk a titulky filmu podľa poradia jazykov Domova (cs → sk → en → pôvodný a uložené z telefónu).
    #[test]
    fn h83_stopy_filmu_podla_poradia() {
        use crate::nastavenia_krabicky::PoradieJazykov;
        let plan = |zvuk: &str, titulky: &str| {
            lyra_s3::typy::rozober_plan(
                format!(
                    r#"{{"method":"direct","url":"/s","audio":{{"source_stream":1,"language":"{zvuk}"}},
                    "audio_options":[{{"stream":1,"language":"{zvuk}","playable":"direct"}},
                      {{"stream":2,"language":"slk","playable":"transcode"}},
                      {{"stream":3,"language":"ces","playable":"direct","is_commentary":true}},
                      {{"stream":4,"language":"eng","playable":"no"}}],
                    "subtitles":[{titulky}]}}"#
                )
                .as_bytes(),
            )
            .map(s_adresami_titulkov)
            .unwrap()
        };
        let tit = r#"{"id":"ext_1","language":"ces","is_sdh":true},{"id":"ext_2","language":"cze"},
                     {"id":"emb_f_5","language":"slk","is_forced":true}"#;
        let predvolene = PoradieJazykov::default();
        let z = TitulkyPoradia::Zapnute;
        let stopy_podla_poradia =
            |plan: &lyra_s3::Plan, p: &PoradieJazykov| stopy_podla_poradia(plan, p, None);
        // server dal japončinu: cs je len komentár → sk (prúd 2); zvuk v domácom jazyku = len vynútené (H168: tie
        // slovenské sa zapnú)
        assert_eq!(stopy_podla_poradia(&plan("jpn", tit), &predvolene), (Some(2), z("emb_f_5".into())));
        // server dal češtinu – ostáva; vynútené české nie sú (slovenské k českému zvuku nie)
        assert_eq!(stopy_podla_poradia(&plan("cze", tit), &predvolene), (None, TitulkyPoradia::Servera));
        // vlastník chce zvuk en → pôvodný: en sa hrať nedá → pôvodný (japončina) → titulky podľa poradia
        // titulkov (predvolené cs → sk): české bez SDH (ext_2)
        let mut p = PoradieJazykov { zvuk: vec!["en".into(), "povodny".into()], ..PoradieJazykov::default() };
        assert_eq!(stopy_podla_poradia(&plan("jpn", tit), &p), (None, z("ext_2".into())));
        // titulky len sk → vynútené slovenské sa neberú, iné nie sú
        p.titulky = vec!["sk".into()];
        assert_eq!(stopy_podla_poradia(&plan("jpn", tit), &p), (None, TitulkyPoradia::Servera));
        // H117: server vybral anglické titulky – české (domáce) majú prednosť
        p.titulky = vec!["cs".into()];
        let vybrane = r#"{"id":"ext_9","language":"eng","selected":true},{"id":"ext_2","language":"cze"}"#;
        assert_eq!(stopy_podla_poradia(&plan("jpn", vybrane), &p), (None, z("ext_2".into())));
        // server vybral české – jeho voľba ostáva
        let vybrane_cs = r#"{"id":"ext_9","language":"cze","selected":true},{"id":"ext_2","language":"cze"}"#;
        assert_eq!(stopy_podla_poradia(&plan("jpn", vybrane_cs), &p), (None, TitulkyPoradia::Servera));
        // H117: zvuk eng servera – nie je domáci → české titulky (predtým H83 nie)
        assert_eq!(stopy_podla_poradia(&plan("eng", tit), &p), (None, z("ext_2".into())));
        // jazyk zvuku nevedno (zvuk servera ostáva) – voľba titulkov servera
        let povodny = PoradieJazykov { zvuk: vec!["povodny".into()], ..PoradieJazykov::default() };
        assert_eq!(stopy_podla_poradia(&plan("und", tit), &povodny), (None, TitulkyPoradia::Servera));
    }

    /// H117: budenie vlákna S3 na obnovu tokenu vopred – len pri známej platnosti, po chybe s odkladom, najmenej 1 s.
    #[test]
    fn h117_budenie_obnovy_tokenu() {
        let t = Instant::now();
        let s = Duration::from_secs;
        assert_eq!(budenie_tokenu(None, None, t), None, "platnosť nevedno – spať na kanáli");
        assert_eq!(budenie_tokenu(Some(s(500)), None, t), Some(s(500)));
        assert_eq!(budenie_tokenu(Some(Duration::ZERO), None, t), Some(s(1)), "najmenej 1 s");
        assert_eq!(budenie_tokenu(Some(Duration::ZERO), Some(t + s(60)), t), Some(s(60)), "po chybe odklad");
        assert_eq!(budenie_tokenu(Some(s(90)), Some(t + s(60)), t), Some(s(90)));
    }

    /// **H126 (nález H125 bod 6):** obnova vopred prešla, ale nový token je hneď zase na obnovu (do obnovy 0 s – JWT
    /// len s `exp`, hodiny krabičky napred) → ďalšie budenie o 60 s, nie o 1 s (predtým obnova každú sekundu až
    /// 15 min). Obnovený token s dlhou platnosťou – budenie podľa nej; chyba – odklad ako doteraz.
    #[test]
    fn h126_obnovy_tokenu_nie_kazdu_sekundu() {
        let t = Instant::now();
        let s = Duration::from_secs;
        let budenie =
            |obnovene: bool, d: Option<Duration>| budenie_tokenu(d, odklad_obnovy_tokenu(obnovene, d, t), t);
        assert_eq!(budenie(true, Some(Duration::ZERO)), Some(s(60)), "obnovený, hneď zase na obnovu");
        assert_eq!(budenie(true, Some(s(9))), Some(s(60)));
        assert_eq!(budenie(true, Some(s(600))), Some(s(600)), "obnovený – podľa novej platnosti");
        assert_eq!(odklad_obnovy_tokenu(true, None, t), None, "platnosť nevedno – nebudí sa");
        assert_eq!(budenie(false, Some(Duration::ZERO)), Some(s(60)), "chyba – odklad");
    }

    /// **H117 (vlastník 8. 12. 20:43):** film bez českého a slovenského zvuku → titulky CZ, inak SK, automaticky (aj
    /// pri anglickom zvuku); zvuk CZ/SK → bez titulkov (vynútené servera ostávajú). Úloha prehrávača má vybranú len
    /// zvolenú stopu (plán nemá „vypnuté“).
    #[test]
    fn h117_titulky_cz_sk_ked_zvuk_nie_je_domaci() {
        use crate::nastavenia_krabicky::PoradieJazykov;
        let plan = |zvuk: &str, moznosti: &str, titulky: &str| {
            lyra_s3::typy::rozober_plan(
                format!(
                    r#"{{"method":"direct","url":"/s","audio":{{"source_stream":1,"language":"{zvuk}"}},
                    "audio_options":[{moznosti}],"subtitles":[{titulky}]}}"#
                )
                .as_bytes(),
            )
            .map(s_adresami_titulkov)
            .unwrap()
        };
        let p = PoradieJazykov::default();
        let z = TitulkyPoradia::Zapnute;
        let stopy_podla_poradia =
            |plan: &lyra_s3::Plan, p: &PoradieJazykov| stopy_podla_poradia(plan, p, None);
        // film en + de zvuk (server dal nemčinu), titulky cs + sk + en → zvuk en, titulky cs
        let en_de = r#"{"stream":1,"language":"deu","playable":"direct"},{"stream":2,"language":"eng","playable":"direct"}"#;
        let cs_sk_en = r#"{"id":"emb_f_3","language":"eng"},{"id":"emb_f_4","language":"slk"},
                          {"id":"emb_f_5","language":"ces","is_sdh":true},{"id":"ext_7","language":"cze"}"#;
        assert_eq!(stopy_podla_poradia(&plan("deu", en_de, cs_sk_en), &p), (Some(2), z("ext_7".into())));
        // len SDH v češtine – berie sa (radšej bez SDH, ale lepšie ako slovenské)
        let cs_sdh = r#"{"id":"emb_f_4","language":"slk"},{"id":"emb_f_5","language":"ces","is_sdh":true}"#;
        assert_eq!(stopy_podla_poradia(&plan("eng", en_de, cs_sdh), &p), (None, z("emb_f_5".into())));
        // film len de zvuk, titulky sk → sk
        let de = r#"{"stream":1,"language":"ger","playable":"direct"}"#;
        assert_eq!(
            stopy_podla_poradia(&plan("ger", de, r#"{"id":"ext_1","language":"slo"}"#), &p),
            (None, z("ext_1".into()))
        );
        // ani cs, ani sk titulky: zvuk mimo poradia zvuku (nemčina) → ďalší jazyk poradia titulkov (en, H83)
        let len_en = r#"{"id":"ext_1","language":"eng"}"#;
        assert_eq!(stopy_podla_poradia(&plan("ger", de, len_en), &p), (None, z("ext_1".into())));
        // zvuk en (v poradí zvuku), titulky len en, ktoré vybral server → voľba servera ostáva
        let en = r#"{"stream":1,"language":"eng","playable":"direct"}"#;
        let en_vybrane = r#"{"id":"ext_1","language":"eng","selected":true}"#;
        assert_eq!(stopy_podla_poradia(&plan("eng", en, en_vybrane), &p), (None, TitulkyPoradia::Servera));
        // H168 (vlastník 9. 12., bod 17: CZ → SK → EN → originál, keď zvuk nie je CZ/SK): anglický zvuk bez CZ a SK
        // titulkov → anglické (predtým H117 voľba servera – žiadne)
        assert_eq!(stopy_podla_poradia(&plan("eng", en, len_en), &p), (None, z("ext_1".into())));
        // film cs zvuk → bez titulkov; server vybral české (nie vynútené) → H168: vynútené české sa zapnú
        let cs = r#"{"stream":1,"language":"ces","playable":"direct"},{"stream":2,"language":"eng","playable":"direct"}"#;
        assert_eq!(stopy_podla_poradia(&plan("ces", cs, cs_sk_en), &p), (None, TitulkyPoradia::Servera));
        let vybrane = r#"{"id":"ext_7","language":"cze","selected":true},{"id":"emb_f_9","language":"ces","is_forced":true}"#;
        assert_eq!(stopy_podla_poradia(&plan("ces", cs, vybrane), &p), (None, z("emb_f_9".into())));
        let len_vybrane = r#"{"id":"ext_7","language":"cze","selected":true}"#;
        assert_eq!(stopy_podla_poradia(&plan("ces", cs, len_vybrane), &p), (None, TitulkyPoradia::Vypnute));
        let vynutene = r#"{"id":"emb_f_9","language":"ces","is_forced":true,"selected":true}"#;
        assert_eq!(stopy_podla_poradia(&plan("ces", cs, vynutene), &p), (None, TitulkyPoradia::Servera));
    }

    /// **H193 (vlastník 10. 12.: „nič neextrahovať“; 02, 17:55 – server vyťahoval vložené titulky 20 s a 13,8 s):**
    /// priamy prúd – vložené titulky vybrané v úlohe hostiteľ od servera nesťahuje (číta ich prehrávač zo súboru),
    /// ani pri `S3_ZMENA … titulky_zdroj=subor`; súbor servera len na žiadosť prehrávača (`titulky_zdroj=server` –
    /// stopa bez dekodéra). Rozbor riadku a pravidlo [`vlozene_zo_suboru`].
    #[test]
    fn h193_vlozene_priameho_prudu_bez_vytahovania() {
        let r = "S3_ZMENA poloha_ms=5 zvuk=1 titulky=emb_f_4 titulky_zdroj=subor";
        assert_eq!(zmena_z_riadku(r).map(|x| x.1.titulky), Some(Some("emb_f_4".into())));
        assert_eq!(titulky_od_servera(r), Some(false));
        assert_eq!(
            titulky_od_servera("S3_ZMENA poloha_ms=5 zvuk=1 titulky=x titulky_zdroj=server"),
            Some(true)
        );
        assert_eq!(titulky_od_servera("S3_ZMENA poloha_ms=5 zvuk=1 titulky=x"), None);
        assert_eq!(zmena_z_riadku("S3_ZMENA poloha_ms=5 titulky=x titulky_zdroj=ine"), None);
        let plan = |t: &str| lyra_s3::typy::rozober_plan(t.as_bytes()).unwrap();
        let tit = r#""subtitles":[{"id":"emb_1","delivery":"embedded","format":"subrip","url":"/e1"},
                     {"id":"ext_2","delivery":"external","url":"/b.vtt"}]"#;
        let priamy = plan(&format!(r#"{{"method":"direct","url":"/s",{tit}}}"#));
        let hls = plan(&format!(r#"{{"method":"hls","url":"/h.m3u8",{tit}}}"#));
        assert!(vlozene_zo_suboru(&priamy, "emb_1"));
        assert!(!vlozene_zo_suboru(&priamy, "ext_2"), "externé súborom");
        assert!(!vlozene_zo_suboru(&hls, "emb_1"), "HLS – súbor prehrávač nemá, ako doteraz");

        let d = docasny("h193vloz");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone())
            .uloz(&Tokeny {
                pristupovy: "p".into(),
                obnovovaci: "o".into(),
                plati_s: Some(3600),
                zariadenie: Some("zar-7".into()),
                druh: Some("Bearer".into()),
                obnova_odoslana: false,
                generacia: 0,
            })
            .unwrap();
        let log: Ziadosti = Default::default();
        let l = log.clone();
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            let otazok = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
            lyra_s3::Klient::novy(adresa, Box::new(ServerVlakna { otazok, log: l.clone() }), ulozenie)
        });
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno(
            m,
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8)),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let dalsia = || srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3");
        let titulkov =
            || log.lock().unwrap().iter().filter(|x| x.1.starts_with("/api/v1/subtitles/")).count();
        // do stavu: žiadne titulky súborom
        let po_stav = || {
            tx.send(PrikazS3::Stav).unwrap();
            let mut z = Vec::new();
            loop {
                match dalsia() {
                    SpravaS3::Stav { .. } => break z,
                    SpravaS3::Titulky(t) => panic!("vložené sa nesťahujú: {t:?}"),
                    SpravaS3::Zaznam(x) => z.push(x),
                    _ => {}
                }
            }
        };
        tx.send(PrikazS3::Plan { polozka: "h193".into(), od_zaciatku: true }).unwrap();
        loop {
            match dalsia() {
                SpravaS3::Film(u) => {
                    let v: Vec<&str> =
                        u.popis.titulky.iter().filter(|t| t.vybrana).map(|t| t.id.as_str()).collect();
                    assert_eq!(v, ["emb_f_4"], "vybrané vložené – prehrávač ich číta zo súboru");
                    break;
                }
                SpravaS3::Titulky(t) => panic!("{t:?}"),
                _ => {}
            }
        }
        // štart: odklad titulkov uplynie – nič sa nesťahuje
        std::thread::sleep(ODKLAD_TITULKOV_PRI_STARTE + Duration::from_millis(300));
        po_stav();
        tx.send(PrikazS3::Prehravac(r.replace("poloha_ms=5", "poloha_ms=1000"))).unwrap();
        let z = po_stav();
        assert!(z.iter().any(|x| x.ends_with("titulky zo súboru v prehrávači")), "{z:?}");
        assert_eq!(titulkov(), 0, "server titulky nevyťahuje");
        // prehrávač stopu nedekóduje → súbor servera
        tx.send(PrikazS3::Prehravac(
            "S3_ZMENA poloha_ms=2000 zvuk=1 titulky=emb_f_4 titulky_zdroj=server".into(),
        ))
        .unwrap();
        let od = std::time::Instant::now();
        loop {
            match dalsia() {
                SpravaS3::Titulky(t) => {
                    assert_eq!(t.id, "emb_f_4");
                    break;
                }
                _ => assert!(od.elapsed() < Duration::from_secs(10)),
            }
        }
        assert_eq!(titulkov(), 1);
        tx.send(PrikazS3::KoniecFilmu).unwrap();
        let _ = fs::remove_dir_all(&d);
    }

    /// **H168 (vlastník 9. 12., bod 17 – film v hindčine, vnútorné titulky bez príznaku „predvolené“ sa nezapli):**
    /// zvuk nie je CZ/SK → titulky CZ → SK → EN → originál (aj nepredvolené), napokon stopa bez jazyka; predvoľby
    /// stôp servera S3 (`audio_languages`, `subtitle_languages`, `subtitle_mode`) majú prednosť.
    #[test]
    fn h168_titulky_cz_sk_en_original_a_predvolby_s3() {
        use crate::nastavenia_krabicky::PoradieJazykov;
        let plan = |zvuk: &str, moznosti: &str, titulky: &str| {
            lyra_s3::typy::rozober_plan(
                format!(
                    r#"{{"method":"direct","url":"/s","audio":{{"source_stream":1,"language":"{zvuk}"}},
                    "audio_options":[{moznosti}],"subtitles":[{titulky}]}}"#
                )
                .as_bytes(),
            )
            .map(s_adresami_titulkov)
            .unwrap()
        };
        let p = PoradieJazykov::default();
        let z = |id: &str| TitulkyPoradia::Zapnute(id.into());
        let hin = r#"{"stream":1,"language":"hin","playable":"direct"}"#;
        // bod 17: jediné titulky bez jazyka (nie predvolené, server ich nevybral) → zapnúť (predtým nič)
        let bez_jazyka = r#"{"id":"emb_f_3","delivery":"embedded","format":"subrip","url":"/t3"}"#;
        assert_eq!(stopy_podla_poradia(&plan("hin", hin, bez_jazyka), &p, None), (None, z("emb_f_3")));
        // EN pred originálom
        let en_hin = r#"{"id":"emb_f_4","language":"hin"},{"id":"emb_f_3","language":"eng"}"#;
        assert_eq!(stopy_podla_poradia(&plan("hin", hin, en_hin), &p, None), (None, z("emb_f_3")));
        // len originál
        let len_hin = r#"{"id":"emb_f_4","language":"hin"}"#;
        assert_eq!(stopy_podla_poradia(&plan("hin", hin, len_hin), &p, None), (None, z("emb_f_4")));
        // H193: vložené textové bez súboru servera číta prehrávač z prehrávaného súboru – zapnú sa (predtým H168:
        // nedoručiteľné, ostal výber servera)
        let bez_suboru = lyra_s3::typy::rozober_plan(
            br#"{"method":"direct","url":"/s","audio":{"source_stream":1,"language":"hin"},
               "subtitles":[{"id":"emb_f_3","delivery":"embedded","format":"subrip","language":"eng"}]}"#,
        )
        .unwrap();
        assert_eq!(stopy_podla_poradia(&bez_suboru, &p, None), (None, z("emb_f_3")));
        // predvoľby servera: titulky fr pred poradím Domova
        let fr_en = r#"{"id":"ext_1","language":"eng"},{"id":"ext_2","language":"fre"}"#;
        let pred = PredvolbyStop::z_json(
            &orchidea_media::json::rozober(br#"{"audio_languages":[],"subtitle_languages":["fra"]}"#)
                .unwrap(),
        );
        assert_eq!(pred.titulky, ["fr"]);
        assert_eq!(stopy_podla_poradia(&plan("hin", hin, fr_en), &p, Some(&pred)), (None, z("ext_2")));
        // režim „žiadne“ – nič (server nevybral nič → voľba servera)
        let ziadne = PredvolbyStop { rezim: Some(RezimTitulkov::Ziadne), ..PredvolbyStop::default() };
        assert_eq!(
            stopy_podla_poradia(&plan("hin", hin, fr_en), &p, Some(&ziadne)),
            (None, TitulkyPoradia::Servera)
        );
        // režim „vždy“ – aj pri českom zvuku české titulky
        let cs = r#"{"stream":1,"language":"ces","playable":"direct"},{"stream":2,"language":"eng","playable":"direct"}"#;
        let cs_tit = r#"{"id":"ext_5","language":"cze"}"#;
        let vzdy = PredvolbyStop { rezim: Some(RezimTitulkov::Vzdy), ..PredvolbyStop::default() };
        assert_eq!(stopy_podla_poradia(&plan("ces", cs, cs_tit), &p, Some(&vzdy)), (None, z("ext_5")));
        assert_eq!(stopy_podla_poradia(&plan("ces", cs, cs_tit), &p, None), (None, TitulkyPoradia::Servera));
        // zvuk z predvolieb servera (en pred cs) – a titulky k nemu podľa pravidla (cs)
        let en_pred = PredvolbyStop::z_json(
            &orchidea_media::json::rozober(
                br#"{"audio_languages":"eng,cze","subtitle_languages":null,"subtitle_mode":"OnlyForced"}"#,
            )
            .unwrap(),
        );
        assert_eq!(
            (en_pred.zvuk.clone(), en_pred.titulky.clone(), en_pred.rezim),
            (
                vec!["en".to_string(), "cs".to_string()],
                Vec::<String>::new(),
                Some(RezimTitulkov::LenVynutene)
            )
        );
        let auto = PredvolbyStop { rezim: None, ..en_pred };
        assert_eq!(stopy_podla_poradia(&plan("ces", cs, cs_tit), &p, Some(&auto)), (Some(2), z("ext_5")));
        // kontrola H178 D3: predvoľby servera poradie Domova nenahradia – server `cs`, film so SK zvukom → SK (nie
        // pôvodný), titulky server `cs`, film v hindčine so SK titulkami → SK (nie hindské)
        let len_cs = PredvolbyStop { zvuk: vec!["cs".into()], titulky: vec!["cs".into()], rezim: None };
        let hin_sk_en = r#"{"stream":1,"language":"hin","playable":"direct"},{"stream":2,"language":"slk","playable":"direct"},
                          {"stream":3,"language":"eng","playable":"direct"}"#;
        assert_eq!(stopy_podla_poradia(&plan("hin", hin_sk_en, ""), &p, Some(&len_cs)).0, Some(2));
        let sk_hin = r#"{"id":"ext_1","language":"hin"},{"id":"ext_2","language":"slk"}"#;
        assert_eq!(stopy_podla_poradia(&plan("hin", hin, sk_hin), &p, Some(&len_cs)), (None, z("ext_2")));
        assert_eq!(zluc_poradie(&["fr".into(), "cze".into()], &p.zvuk), ["fr", "cs", "sk", "en", "povodny"]);
    }

    /// **H168 (vlastník 9. 12., body 18 a 27 – titulky v OSD vybrané, ale nebežia):** v úlohe prehrávača je vybraná
    /// len stopa, ktorú prehrávač naozaj dostane: súbor (externé, textové so súborom servera) alebo pri HLS vložená
    /// (server ju vpáli). Vypnuté v OSD = nič (aj keď server titulky vybral) – predtým nová úloha po zmene zvuku
    /// niesla výber servera („vybrané“ v OSD, súbor nikto neposlal).
    #[test]
    fn h168_titulky_ulohy_len_dorucitelne() {
        let plan = |metoda: &str, titulky: &str| {
            lyra_s3::typy::rozober_plan(
                format!(
                    r#"{{"method":"{metoda}","url":"/s{}","audio":{{"source_stream":1,"language":"eng"}},
                    "subtitles":[{titulky}]}}"#,
                    if metoda == "direct" { "" } else { ".m3u8" }
                )
                .as_bytes(),
            )
            .unwrap()
        };
        let tit = r#"{"id":"emb_f_3","language":"ces","delivery":"embedded","format":"subrip","url":"/t3","selected":true},
                     {"id":"emb_f_4","language":"slk","delivery":"embedded","format":"pgs"},
                     {"id":"ext_7","language":"cze","delivery":"external","url":"/t7"},
                     {"id":"emb_f_5","language":"eng","delivery":"embedded","format":"subrip","is_forced":true},
                     {"id":"emb_f_6","language":"ger","delivery":"embedded","format":"subrip"}"#;
        let priamo = plan("direct", tit);
        let mut u = lyra_prud::UlohaS3::z_planu(&priamo, "http://x/s").unwrap();
        let vybrane = |u: &lyra_prud::UlohaS3| {
            u.popis.titulky.iter().filter(|t| t.vybrana).map(|t| t.id.clone()).collect::<Vec<_>>()
        };
        // bez voľby: výber servera (textové so súborom)
        uplatni_ucinne_titulky(&mut u.popis.titulky, &priamo, &VolbyFilmu::default());
        assert_eq!(vybrane(&u), ["emb_f_3"]);
        // vypnuté v OSD → nič, aj keď server vybral
        let vyp = VolbyFilmu { titulky_zvolene: true, ..Default::default() };
        uplatni_ucinne_titulky(&mut u.popis.titulky, &priamo, &vyp);
        assert!(vybrane(&u).is_empty());
        // externé zvolené
        let ext = VolbyFilmu { titulky: Some("ext_7".into()), titulky_zvolene: true, ..Default::default() };
        uplatni_ucinne_titulky(&mut u.popis.titulky, &priamo, &ext);
        assert_eq!(vybrane(&u), ["ext_7"]);
        // H193: priamy prúd – vložené textové bez súboru servera číta prehrávač z prehrávaného súboru – vybrané
        let vlozene =
            VolbyFilmu { titulky: Some("emb_f_6".into()), titulky_zvolene: true, ..Default::default() };
        uplatni_ucinne_titulky(&mut u.popis.titulky, &priamo, &vlozene);
        assert_eq!(vybrane(&u), ["emb_f_6"]);
        // H193: priamy prúd – vložené PGS ostávajú v úlohe (prehrávač ich číta zo súboru)
        let pgs = VolbyFilmu { titulky: Some("emb_f_4".into()), titulky_zvolene: true, ..Default::default() };
        uplatni_ucinne_titulky(&mut u.popis.titulky, &priamo, &pgs);
        assert_eq!(vybrane(&u), ["emb_f_4"]);
        // HLS: vložené bez súboru vpáli server (nový plán) – vybrané
        let hls = plan("remux", tit);
        let mut u = lyra_prud::UlohaS3::z_planu(&hls, "http://x/s.m3u8").unwrap();
        uplatni_ucinne_titulky(&mut u.popis.titulky, &hls, &vlozene);
        assert_eq!(vybrane(&u), ["emb_f_6"]);
    }

    /// Filmy (dohoda C/F 7. 12.): žánre zo servera, náhodný titul podľa filtra (najviac 5 strán, len dostupné)
    /// a z indexu knižnice, nastavenie knižnice na karte; relácia otvorí náhodný titul ako OK na karte.
    #[test]
    fn filmy_zanre_nahodny_a_nastavenie() {
        // jednoduchý = len druh (zoradenie, strana a kurzor sa nerátajú)
        let f = |druh: &str| lyra_s3::FilterPoloziek { druh: Some(druh.into()), ..Default::default() };
        assert!(jednoduchy_nahodny(&lyra_s3::FilterPoloziek {
            limit: Some(40),
            triedenie: Some("year".into()),
            ..f("movie")
        }));
        assert!(!jednoduchy_nahodny(&lyra_s3::FilterPoloziek { zaner: Some("Akcia".into()), ..f("movie") }));
        // z indexu: rovnomerne z dostupných titulov druhu
        let mut i = IndexKniznice::default();
        i.pridaj(suhrn_s3("f1", "movie", "A", None));
        i.pridaj(suhrn_s3("f2", "movie", "B", None));
        i.pridaj(suhrn_s3("s1", "series", "C", None));
        let mut videne = std::collections::BTreeSet::new();
        for n in 0..64 {
            let id = nahodny_z_indexu(&i, Some("movie"), None, zamiesaj(n)).unwrap();
            assert!(id.starts_with('f'), "{id}");
            videne.insert(id);
        }
        assert_eq!(videne.len(), 2, "oba filmy");
        assert_eq!(nahodny_z_indexu(&i, Some("series"), None, 7).as_deref(), Some("s1"));
        assert_eq!(nahodny_z_indexu(&IndexKniznice::default(), Some("movie"), None, 7), None);
        // H121: z menu mimo knižnice filmy aj seriály; krajina pôvodu z indexu (súhrn ju pozná) – krabička
        let mut videne = std::collections::BTreeSet::new();
        for n in 0..64 {
            videne.insert(nahodny_z_indexu(&i, None, None, zamiesaj(n)).unwrap());
        }
        assert_eq!(videne.len(), 3, "filmy aj seriály: {videne:?}");
        let mut s_krajinou = suhrn_s3("f3", "movie", "D", None);
        s_krajinou.krajiny = vec!["CZ".into()];
        i.pridaj(s_krajinou);
        for n in 0..16 {
            assert_eq!(nahodny_z_indexu(&i, None, Some("cz"), zamiesaj(n)).as_deref(), Some("f3"));
        }
        assert_eq!(nahodny_z_indexu(&i, None, Some("SK"), 7), None);
        assert!(jednoduchy_nahodny(&lyra_s3::FilterPoloziek { krajina: Some("CZ".into()), ..f("movie") }));
        // nastavenie knižnice na karte
        let d = docasny("nastavenie-kniznice");
        let m = Priecinok(d.clone());
        assert_eq!(nacitaj_nastavenie_kniznice(&m), None);
        uloz_nastavenie_kniznice(&m, "v1 added desc zaner=Akcia").unwrap();
        assert_eq!(nacitaj_nastavenie_kniznice(&m).as_deref(), Some("v1 added desc zaner=Akcia"));
        assert!(uloz_nastavenie_kniznice(&m, &"x".repeat(2000)).is_err(), "najviac 1 KiB");
        let _ = fs::remove_dir_all(&d);
        // relácia: náhodný titul → detail ako OK na karte (H121: z každej obrazovky s ľavým menu); nič → riadok
        let (mut r, _) = RelaciaS3::nova(stupnica(), 1.0);
        let v = r.sprava(SpravaS3::Nahodny(Some("k7".into())));
        assert!(v.prikazy.is_empty() && !r.novy_detail, "bez obrazovky s menu nič");
        r.obrazovka = ObrazovkaS3::Kniznica(Box::new(orchidea_tv::s3::KniznicaS3::nova(
            stupnica(),
            orchidea_tv::s3::Zalozka::Filmy,
        )));
        let v = r.sprava(SpravaS3::Nahodny(Some("k7".into())));
        assert_eq!(v.prikazy, vec![PrikazS3::Polozka("k7".into())]);
        assert!(r.novy_detail);
        let v = r.sprava(SpravaS3::Nahodny(None));
        assert!(v.prikazy.is_empty() && v.zaznam.iter().any(|z| z.contains("nič")));
        // H95: hlásenie len v páse hlavičky (výrez), nie celé kreslenie
        assert!(matches!(v.krok, KrokS3::KresliOblast { .. }), "{:?}", v.krok);
        r.sprava(SpravaS3::Zanre(vec!["Akcia".into()]));
        assert_eq!(r.zanre.as_deref(), Some(&["Akcia".to_string()][..]));
        // H95: nastavenie knižníc – riadok záložky nahradí svoj, ostatné ostanú; poškodené riadky preč
        assert_eq!(zluc_nastavenie_kniznice("", "filmy v1;t=year"), "filmy v1;t=year\n");
        assert_eq!(
            zluc_nastavenie_kniznice(
                "serialy v1;t=title\nzle\nfilmy v1;t=added\n",
                "filmy v1;t=year;g=Sci Fi"
            ),
            "serialy v1;t=title\nfilmy v1;t=year;g=Sci Fi\n"
        );
        assert_eq!(nastavenie_zalozky("serialy v1;t=title\nfilmy v1;t=year\n", "filmy"), Some("v1;t=year"));
        assert_eq!(nastavenie_zalozky("filmy v1;t=year\n", "serialy"), None);
        assert_eq!(kluc_zalozky(orchidea_tv::s3::Zalozka::Hladat), None);
    }

    /// Vlákno: `GET /genres` a náhodný výber cez falošný server (najviac 5 strán, len dostupné tituly).
    #[test]
    fn vlakno_s3_zanre_a_nahodny() {
        let d = docasny("zanre-nahodny");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone())
            .uloz(&Tokeny {
                pristupovy: "p".into(),
                obnovovaci: "o".into(),
                plati_s: Some(3600),
                zariadenie: Some("zar-7".into()),
                druh: Some("Bearer".into()),
                obnova_odoslana: false,
                generacia: 0,
            })
            .unwrap();
        let log: Ziadosti = Default::default();
        let l = log.clone();
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            let otazok = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
            lyra_s3::Klient::novy(adresa, Box::new(ServerVlakna { otazok, log: l.clone() }), ulozenie)
        });
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno_so_sledovanim(
            m.clone(),
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8)),
            vytvor,
            Box::new(|| None),
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let dalsia = || srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3");
        tx.send(PrikazS3::Zanre).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z == "S3: žánre 2"));
        assert!(matches!(dalsia(), SpravaS3::Zanre(z) if z == ["Akcia", "Drama"]));
        let f = lyra_s3::FilterPoloziek {
            druh: Some("movie".into()),
            zaner: Some("Akcia".into()),
            ..Default::default()
        };
        tx.send(PrikazS3::Nahodny(Box::new(f))).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z == "S3: náhodný výber – z 1 titulov"));
        assert!(matches!(dalsia(), SpravaS3::Nahodny(Some(id)) if id == "k1"));
        // H117: detail vopred – do pamäte relácie, riadok bez id
        tx.send(PrikazS3::DetailVopred("k1".into())).unwrap();
        assert!(
            matches!(dalsia(), SpravaS3::Zaznam(z) if z.starts_with("S3: detail vopred (id skryté) · ") && !z.contains("k1"))
        );
        assert!(matches!(dalsia(), SpravaS3::DetailVopred(d) if d.suhrn.id == "k1"));
        let c = log.lock().unwrap();
        let polozky: Vec<_> = c.iter().filter(|x| x.1.starts_with("/api/v1/items?")).collect();
        assert_eq!(polozky.len(), 1, "jedna strana – server nedal ďalší kurzor");
        assert!(
            polozky[0].1.contains("genre=Akcia") && polozky[0].1.contains("limit=200"),
            "{}",
            polozky[0].1
        );
        drop(c);
        // H121: z ľavého menu mimo knižnice – filmy aj seriály, každý druh zvlášť (2 žiadosti), kandidáti z oboch
        let f = lyra_s3::FilterPoloziek { zaner: Some("Akcia".into()), ..Default::default() };
        tx.send(PrikazS3::Nahodny(Box::new(f.clone()))).unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z == "S3: náhodný výber – z 2 titulov"));
        assert!(matches!(dalsia(), SpravaS3::Nahodny(Some(id)) if id == "k1" || id == "s9"));
        // krajina pôvodu: server ju nevie – vyberie krabička (k1 krajinu nemá, s9 SK); serveru sa neposiela
        tx.send(PrikazS3::Nahodny(Box::new(lyra_s3::FilterPoloziek { krajina: Some("sk".into()), ..f })))
            .unwrap();
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z == "S3: náhodný výber – z 1 titulov"));
        assert!(matches!(dalsia(), SpravaS3::Nahodny(Some(id)) if id == "s9"));
        let c = log.lock().unwrap();
        let polozky: Vec<_> =
            c.iter().filter(|x| x.1.starts_with("/api/v1/items?")).map(|x| x.1.clone()).collect();
        assert_eq!(polozky.len(), 5, "{polozky:?}");
        assert!(polozky[1].contains("kind=movie") && polozky[2].contains("kind=series"), "{polozky:?}");
        assert!(!polozky.iter().any(|p| p.contains("countr") || p.contains("krajin")), "{polozky:?}");
        drop(c);
        // H95: riadok záložky sa zlúči s uloženými (iná záložka ostane)
        uloz_nastavenie_kniznice(&m, "serialy v1;t=year\n").unwrap();
        tx.send(PrikazS3::UlozKniznicu("filmy v1;t=title".into())).unwrap();
        drop(tx);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(nacitaj_nastavenie_kniznice(&m).as_deref(), Some("serialy v1;t=year\nfilmy v1;t=title\n"));
        let _ = fs::remove_dir_all(d);
    }

    /// **H101 (nález kontroly 8):** chyba siete pri žánroch sa v relácii nezapamätá ako „žiadne žánre“ – po odstupe
    /// ich knižnica vypýta znova (aj tá na obrazovke, pri ďalšom kroku), úspech ich dá všetkým knižniciam; vlákno
    /// bez spojenia pošle `ZanreChyba`, nie prázdne žánre.
    #[test]
    fn h101_zanre_po_chybe_siete_znova() {
        let (mut r, _) = RelaciaS3::nova(stupnica(), 1.0);
        r.obrazovka = ObrazovkaS3::Kniznica(Box::new(orchidea_tv::s3::KniznicaS3::nova(
            stupnica(),
            orchidea_tv::s3::Zalozka::Filmy,
        )));
        let zanre = |r: &mut RelaciaS3| {
            let mut v = VysledokS3::nic();
            r.ziadosti(&mut v, false);
            v.prikazy.iter().filter(|p| **p == PrikazS3::Zanre).count()
        };
        assert_eq!(zanre(&mut r), 1, "prvý raz");
        assert_eq!(zanre(&mut r), 0, "odpoveď sa čaká");
        r.sprava(SpravaS3::ZanreChyba);
        assert_eq!(r.zanre, None, "chyba sa nezapamätá ako prázdne žánre");
        assert_eq!(zanre(&mut r), 0, "hneď nie – odstup");
        r.zanre_chyba = Instant::now().checked_sub(ODSTUP_ZANROV + Duration::from_secs(1));
        assert!(r.zanre_chyba.is_some());
        assert_eq!(zanre(&mut r), 1, "po odstupe znova (knižnica na obrazovke ich už raz dostala prázdne)");
        assert_eq!(zanre(&mut r), 0);
        r.sprava(SpravaS3::Zanre(vec!["Akcia".into()]));
        assert_eq!(r.zanre.as_deref(), Some(&["Akcia".to_string()][..]));
        assert_eq!((r.zanre_chyba, zanre(&mut r)), (None, 0), "žánre v pamäti relácie – už nie");
        // vlákno bez spojenia (karta bez adresy servera): `ZanreChyba`, nie prázdne žánre
        let d = docasny("h101-zanre");
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno(
            Priecinok(d.clone()),
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove()),
            Box::new(|_, _, _| panic!("bez servera")),
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        tx.send(PrikazS3::Zanre).unwrap();
        let dalsia = || srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3");
        assert!(matches!(dalsia(), SpravaS3::Zaznam(z) if z == "S3: žánre – bez spojenia"));
        assert!(matches!(dalsia(), SpravaS3::ZanreChyba));
        drop(tx);
        let _ = fs::remove_dir_all(d);
    }

    /// H101: karta, ktorá sa dá „vybrať“ – kým je `nie_je` nastavené, otvorenie zlyhá (oddiel sa nedá pripojiť).
    #[derive(Clone)]
    struct VyberatelnaKarta(Priecinok, std::sync::Arc<std::sync::atomic::AtomicBool>);

    impl MiestoS3 for VyberatelnaKarta {
        fn otvor(&self) -> io::Result<Otvorene> {
            if self.1.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(io::Error::new(io::ErrorKind::NotFound, "oddiel sa nedá pripojiť"));
            }
            self.0.otvor()
        }
    }

    /// **H101 (nález kontroly 6):** chyba čítania slotu `KNIZNICA` sa nezapamätá ako prázdne nastavenie – po návrate
    /// karty uloženie Filmov nezmaže Seriály (predtým: stav pri nečitateľnej karte zapamätal „“ a zápis prepísal slot
    /// len riadkom Filmov [F skúškou]); pri chybe čítania tesne pred zápisom sa nezapíše nič.
    #[test]
    fn h101_chyba_citania_kniznice_nezmaze_druhu_zalozku() {
        use std::sync::atomic::Ordering::SeqCst;
        let d = docasny("h101-kniznica");
        let karta = Priecinok(d.clone());
        uloz_nastavenie_kniznice(&karta, "serialy v1;t=year\n").unwrap();
        let nie_je = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let m = VyberatelnaKarta(karta.clone(), nie_je.clone());
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno(
            m,
            Box::new(|_: &VyberatelnaKarta| lyra_s3::Schopnosti::nove()),
            Box::new(|_, _, _| panic!("bez servera")),
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let cakaj_stav = || loop {
            match srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3") {
                SpravaS3::Stav { .. } => break,
                _ => continue,
            }
        };
        // karta nečitateľná pri stave (prvé čítanie nastavenia knižníc)
        tx.send(PrikazS3::Stav).unwrap();
        cakaj_stav();
        // karta späť – uloženie Filmov sa zlúči so Seriálmi z karty
        nie_je.store(false, SeqCst);
        tx.send(PrikazS3::UlozKniznicu("filmy v1;t=title".into())).unwrap();
        tx.send(PrikazS3::Stav).unwrap();
        cakaj_stav();
        assert_eq!(
            nacitaj_nastavenie_kniznice(&karta).as_deref(),
            Some("serialy v1;t=year\nfilmy v1;t=title\n"),
            "Seriály ostali"
        );
        // karta nečitateľná tesne pred zápisom – nič sa nezapíše, riadok do denníka
        nie_je.store(true, SeqCst);
        tx.send(PrikazS3::UlozKniznicu("serialy v1;t=added".into())).unwrap();
        let riadok = loop {
            match srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3") {
                SpravaS3::Zaznam(z) if z.contains("nastavenie knižnice") => break z,
                _ => continue,
            }
        };
        assert_eq!(riadok, "S3: nastavenie knižnice – neuložené, karta sa nedá čítať (entity not found)");
        nie_je.store(false, SeqCst);
        assert_eq!(
            nacitaj_nastavenie_kniznice(&karta).as_deref(),
            Some("serialy v1;t=year\nfilmy v1;t=title\n")
        );
        drop(tx);
        let _ = fs::remove_dir_all(d);
    }

    /// **H109 (nález kontroly H108 6):** zmena nastavenia knižnice pri nečitateľnej karte sa po návrate karty zapíše:
    /// pri rovnakom uložení (predtým skončilo skoro – zmena len v pamäti vlákna, na kartu nikdy), pri inom uložení
    /// ostanú obe zmeny (predtým karta prepísala pamäť – skoršia zmena sa stratila) a aj pri stave (otvorenie S3).
    #[test]
    fn h109_neulozene_nastavenie_kniznice_sa_zapise() {
        use std::sync::atomic::Ordering::SeqCst;
        let d = docasny("h109-kniznica");
        let karta = Priecinok(d.clone());
        uloz_nastavenie_kniznice(&karta, "serialy v1;t=year\nfilmy v1;t=title\n").unwrap();
        let nie_je = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let m = VyberatelnaKarta(karta.clone(), nie_je.clone());
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno(
            m,
            Box::new(|_: &VyberatelnaKarta| lyra_s3::Schopnosti::nove()),
            Box::new(|_, _, _| panic!("bez servera")),
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let zaznam = || loop {
            match srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3") {
                SpravaS3::Zaznam(z) if z.contains("nastavenie knižnice") => break z,
                _ => continue,
            }
        };
        let neulozene = "S3: nastavenie knižnice – neuložené, karta sa nedá čítať (entity not found)";
        let ulozene = "S3: nastavenie knižnice – uložené po chybe karty";
        let na_karte = || nacitaj_nastavenie_kniznice(&karta);
        // stav: nastavenie z karty do pamäte vlákna
        tx.send(PrikazS3::Stav).unwrap();
        // 1. karta nečitateľná, po návrate rovnaké uloženie – zapíše sa
        nie_je.store(true, SeqCst);
        tx.send(PrikazS3::UlozKniznicu("serialy v1;t=added".into())).unwrap();
        assert_eq!(zaznam(), neulozene);
        nie_je.store(false, SeqCst);
        tx.send(PrikazS3::UlozKniznicu("serialy v1;t=added".into())).unwrap();
        assert_eq!(zaznam(), ulozene, "rovnaké uloženie po návrate karty");
        assert_eq!(na_karte().as_deref(), Some("serialy v1;t=added\nfilmy v1;t=title\n"));
        // 2. karta nečitateľná, po návrate iné uloženie – obe zmeny na karte
        nie_je.store(true, SeqCst);
        tx.send(PrikazS3::UlozKniznicu("filmy v1;t=year".into())).unwrap();
        assert_eq!(zaznam(), neulozene);
        nie_je.store(false, SeqCst);
        tx.send(PrikazS3::UlozKniznicu("serialy v1;t=title".into())).unwrap();
        assert_eq!(zaznam(), ulozene);
        assert_eq!(
            na_karte().as_deref(),
            Some("serialy v1;t=title\nfilmy v1;t=year\n"),
            "Filmy z času chyby karty ostali"
        );
        // 3. karta nečitateľná aj pri ďalšom pokuse, po návrate stav (otvorenie S3) – zapíše sa
        nie_je.store(true, SeqCst);
        tx.send(PrikazS3::UlozKniznicu("filmy v1;t=added".into())).unwrap();
        assert_eq!(zaznam(), neulozene);
        tx.send(PrikazS3::Stav).unwrap();
        assert_eq!(zaznam(), neulozene, "karta stále nečitateľná – zmena čaká");
        nie_je.store(false, SeqCst);
        tx.send(PrikazS3::Stav).unwrap();
        assert_eq!(zaznam(), ulozene);
        assert_eq!(na_karte().as_deref(), Some("serialy v1;t=title\nfilmy v1;t=added\n"));
        // bez nezapísanej zmeny rovnaké uloženie kartu nečíta ani nezapisuje (H95)
        nie_je.store(true, SeqCst);
        tx.send(PrikazS3::UlozKniznicu("filmy v1;t=added".into())).unwrap();
        tx.send(PrikazS3::Zanre).unwrap();
        let dalsi = loop {
            match srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna S3") {
                SpravaS3::Zaznam(z) if z.contains("nastavenie knižnice") || z.starts_with("S3: žánre") => {
                    break z;
                }
                _ => continue,
            }
        };
        assert!(dalsi.starts_with("S3: žánre"), "žiadny riadok o nastavení knižnice: {dalsi}");
        drop(tx);
        let _ = fs::remove_dir_all(d);
    }

    /// **H95 – Filmy v KLÍČi** (vlastník 7. 12.: zoradenie, filtre, náhodný výber): relácia a vlákno s falošným
    /// serverom – žánre raz za reláciu (aj pre ďalšiu knižnicu), filter ide serveru bez zmeny, náhodný titul otvorí
    /// detail a „nič“ ukáže hlásenie, zoradenie a filtre sa po zatvorení panela uložia na kartu (Seriály ostanú)
    /// a ďalšia relácia ich obnoví.
    /// **H172 (body 4, 7):** zoznamy servera S3 → karty Moje zoznamy (Obľúbené a Chcem vidieť menom v jazyku
    /// rozhrania, prevzatý bez mena služby, zdieľaný); Obľúbené z ľavého menu = tituly zoznamu obľúbených servera;
    /// Ponuka na karte odoberie titul z Obľúbených, hlásenie a zoznam znova (bez pamäte).
    #[test]
    fn h172_zoznamy_servera_a_oblubene() {
        use orchidea_tv::Kluc;
        use orchidea_tv::s3::{DruhZoznamu, Oznacenie, PolozkaNavigacie as P, UdalostKniznice};
        let z = lyra_s3::typy::rozober_zoznamy(
            br#"[{"id":"f1","kind":"favorites","name":"","own":true,"can_edit":true,"item_count":3},
                {"id":"w1","kind":"watchlist","name":"","own":true,"item_count":0},
                {"id":"c1","kind":"custom","name":"Na vikend","own":true,"can_edit":true,"item_count":2,"source":"x"},
                {"id":"c2","kind":"custom","name":"Cudzi","own":false,"visibility":"shared"}]"#,
        )
        .unwrap();
        let k = karty_zoznamov_servera(orchidea_tv::texty::Jazyk::Sk, &z);
        let ids: Vec<&str> = k.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["s3-zoznam:f1", "s3-zoznam:w1", "s3-zoznam:c1", "s3-zoznam:c2"]);
        assert_eq!((k[0].druh, k[0].meno.as_str(), k[0].pocet), (DruhZoznamu::Oblubene, "Obľúbené", Some(3)));
        assert_eq!((k[1].druh, k[1].meno.as_str()), (DruhZoznamu::ChcemVidiet, "Chcem vidieť"));
        assert!(k[2].prevzaty && !k[2].zdielany && k[3].zdielany && !k[0].zdielany && !k[0].prevzaty);
        assert_eq!(k[2].meno, "Na vikend");
        // H190 D5: `[]` = zoznamy servera prázdne – Obľúbené a Chcem vidieť s počtom 0 (server ich vytvorí neskôr)
        let p = karty_zoznamov_servera(orchidea_tv::texty::Jazyk::Sk, &[]);
        let ids: Vec<&str> = p.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, [ID_OBLUBENE_SERVERA, ID_CHCEM_VIDIET_SERVERA]);
        assert!(p.iter().all(|x| x.pocet == Some(0)));
        // Obľúbené z ľavého menu: tituly zoznamu obľúbených servera
        let (mut r, _) = RelaciaS3::nova(stupnica(), 1.0);
        let mut v = VysledokS3::nic();
        r.otvor_z_panela(P::Oblubene, &mut v);
        let filter = v
            .prikazy
            .iter()
            .find_map(|p| match p {
                PrikazS3::PolozkyZoznamu { zoznam, filter } if zoznam == ID_OBLUBENE_SERVERA => {
                    Some(filter.clone())
                }
                _ => None,
            })
            .expect("tituly Obľúbených");
        assert_eq!(r.aktivna_polozka(), P::Oblubene);
        let strana = lyra_s3::typy::rozober_stranu(
            br#"{"items":[{"id":"m1","kind":"movie","title":"A","user_data":{"favorite":true}}],"next_cursor":null}"#,
        )
        .unwrap();
        r.sprava(SpravaS3::TitulyZoznamu {
            zoznam: ID_OBLUBENE_SERVERA.into(),
            udalost: UdalostKniznice::Strana(filter, Box::new(strana)),
        });
        // Ponuka na karte: titul je obľúbený → odobrať (bez otvorenia titulu, bez ľavého menu)
        let v = r.kluc(Kluc::Ponuka);
        assert_eq!(
            v.prikazy,
            [PrikazS3::Oznac { polozka: "m1".into(), co: Oznacenie::Oblubene, zapnut: false, detail: false }]
        );
        assert!(!r.menu.v_menu(), "ľavé menu sa neotvorilo");
        // odobraté: hlásenie a titul zmizne hneď, bez nového načítania (H190 D4)
        let v = r.sprava(SpravaS3::Oznacene {
            polozka: "m1".into(),
            co: Oznacenie::Oblubene,
            zapnute: false,
            ok: true,
        });
        assert!(v.prikazy.is_empty(), "{:?}", v.prikazy);
        assert_ne!(v.krok, KrokS3::Nic);
        let ObrazovkaS3::Kniznica(kn) = &r.obrazovka else { panic!("Obľúbené") };
        assert!(kn.polozky().is_empty() && kn.je_zoznam_oblubenych());
        // bod 7: Nový zoznam pri zoznamoch servera – meno (USB klávesnica alebo klávesnica na obrazovke) → príkaz
        // vláknu, späť na Moje zoznamy; meno nie je v denníku
        let mut v = VysledokS3::nic();
        r.otvor_z_panela(P::MojeZoznamy, &mut v);
        r.sprava(SpravaS3::Zoznamy(orchidea_tv::s3::UdalostZoznamov::Zoznamy(k.clone())));
        let mut v = VysledokS3::nic();
        r.odozva_zoznamov(
            orchidea_tv::s3::OdozvaZoznamov {
                prikaz: Some(orchidea_tv::s3::PrikazZoznamov::Novy),
                prekresli: None,
            },
            &mut v,
        );
        assert!(matches!(r.obrazovka, ObrazovkaS3::NovyZoznam(_)) && r.pise_text());
        r.kluc(Kluc::Znak('K'));
        r.kluc(Kluc::Znak('i'));
        let v = r.kluc(Kluc::Ok);
        assert_eq!(v.prikazy, [PrikazS3::NovyZoznam("Ki".into())]);
        assert!(v.zaznam.iter().all(|z| !z.contains("Ki")), "{:?}", v.zaznam);
        // H190 D3: zadanie ostane do odpovede; chyba servera v poli mena, vytvorený → Moje zoznamy
        assert!(matches!(r.obrazovka, ObrazovkaS3::NovyZoznam(_)));
        let v = r.sprava(SpravaS3::NovyZoznam(Some("s3.zoznamy.meno_neplatne")));
        assert_eq!(v.krok, KrokS3::Kresli);
        assert!(matches!(&r.obrazovka, ObrazovkaS3::NovyZoznam(z) if z.ukazuje_chybu()));
        r.sprava(SpravaS3::NovyZoznam(None));
        assert!(matches!(r.obrazovka, ObrazovkaS3::Zoznamy(_)));
        // Späť zruší bez príkazu
        let mut v = VysledokS3::nic();
        r.odozva_zoznamov(
            orchidea_tv::s3::OdozvaZoznamov {
                prikaz: Some(orchidea_tv::s3::PrikazZoznamov::Novy),
                prekresli: None,
            },
            &mut v,
        );
        let v = r.kluc(Kluc::Spat);
        assert!(v.prikazy.is_empty() && matches!(r.obrazovka, ObrazovkaS3::Zoznamy(_)));
    }

    /// **H172 (bod 7):** vlákno – nový zoznam na server (`POST /me/lists`), potom Moje zoznamy znova; meno nie je
    /// v denníku.
    #[test]
    fn h172_novy_zoznam_vo_vlakne() {
        let (mut v, log, spravy, _, d) = vlakno_h181("h172-novy-zoznam", 10);
        v.prikaz(PrikazS3::NovyZoznam("Tajne meno".into()));
        let cesty: Vec<String> = log.lock().unwrap().iter().map(|x| x.1.clone()).collect();
        // skúšobný server odpovie `{}` – nový zoznam nečitateľný → chyba v poli mena (H190 D3), zoznamy sa nepýtajú
        assert_eq!(cesty.iter().filter(|c| *c == "/api/v1/me/lists").count(), 1, "{cesty:?}");
        assert!(
            spravy.lock().unwrap().contains(&SpravaS3::NovyZoznam(Some("s3.zoznamy.nevytvoreny"))),
            "chyba relácii"
        );
        let z = zaznamy_h181(&spravy);
        assert!(z.iter().any(|z| z.starts_with("S3: nový zoznam")), "{z:?}");
        assert!(z.iter().all(|z| !z.contains("Tajne")), "{z:?}");
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn h95_filmy_v_relacii() {
        use orchidea_tv::Kluc;
        use orchidea_tv::s3::PolozkaNavigacie as P;
        let d = docasny("h95-filmy");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone())
            .uloz(&Tokeny {
                pristupovy: "p".into(),
                obnovovaci: "o".into(),
                plati_s: Some(3600),
                zariadenie: Some("zar-7".into()),
                druh: Some("Bearer".into()),
                obnova_odoslana: false,
                generacia: 0,
            })
            .unwrap();
        // Seriály už majú uložené zoradenie (názov); H121: aj staré filtre HDR a Atmos – vynechajú sa bez chyby
        uloz_nastavenie_kniznice(&m, "serialy v1;t=title;h=1;a=0\n").unwrap();
        let log: Ziadosti = Default::default();
        let l = log.clone();
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            let otazok = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
            lyra_s3::Klient::novy(adresa, Box::new(ServerVlakna { otazok, log: l.clone() }), ulozenie)
        });
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno(
            m.clone(),
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8)),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        // príkazy relácie vláknu (bez obrázkov), správy vlákna relácii – kým vlákno 300 ms mlčí
        let tok = |r: &mut RelaciaS3, v: VysledokS3| -> Vec<VysledokS3> {
            let mut fronta = std::collections::VecDeque::from([v]);
            let mut vsetko = Vec::new();
            while let Some(v) = fronta.pop_front() {
                let mut poslane = 0;
                for p in v.prikazy.iter().filter(|p| !matches!(p, PrikazS3::Obrazky { .. })) {
                    tx.send(p.clone()).unwrap();
                    poslane += 1;
                }
                while poslane > 0
                    && let Ok(s) = srx.recv_timeout(Duration::from_millis(300))
                {
                    fronta.push_back(r.sprava(s));
                }
                vsetko.push(v);
            }
            vsetko
        };
        let zanrov = || log.lock().unwrap().iter().filter(|x| x.1 == "/api/v1/genres").count();
        let ma = |p: &[PrikazS3], f: &dyn Fn(&lyra_s3::FilterPoloziek) -> bool| {
            p.iter().any(|p| matches!(p, PrikazS3::Polozky(x) if f(x)))
        };
        let ulozene = |p: &[PrikazS3]| -> Vec<String> {
            p.iter()
                .filter_map(|p| match p {
                    PrikazS3::UlozKniznicu(t) => Some(t.clone()),
                    _ => None,
                })
                .collect()
        };

        // otvorenie: stav → domov a uložené nastavenie knižníc z karty
        let (mut r, p) = RelaciaS3::nova(stupnica(), 1.0);
        tok(&mut r, VysledokS3 { krok: KrokS3::Nic, prikazy: p, zaznam: Vec::new() });
        assert!(matches!(r.obrazovka, ObrazovkaS3::Domov(_)));
        assert_eq!(r.nastavenie_kniznic, "serialy v1;t=title;h=1;a=0\n");
        // Filmy: žánre zo servera raz, prvá strana len filmov
        let mut v = VysledokS3::nic();
        r.otvor_z_panela(P::Filmy, &mut v);
        assert_eq!(v.prikazy.iter().filter(|p| **p == PrikazS3::Zanre).count(), 1, "{:?}", v.prikazy);
        assert!(ma(&v.prikazy, &|f| f.druh.as_deref() == Some("movie") && f.zaner.is_none()));
        tok(&mut r, v);
        assert_eq!(r.zanre.as_deref(), Some(&["Akcia".to_string(), "Drama".to_string()][..]));
        assert_eq!(zanrov(), 1);
        // Seriály: žánre z pamäte relácie, uložené zoradenie podľa názvu
        let mut v = VysledokS3::nic();
        r.otvor_z_panela(P::Serialy, &mut v);
        assert!(!v.prikazy.contains(&PrikazS3::Zanre), "{:?}", v.prikazy);
        assert!(ma(&v.prikazy, &|f| f.druh.as_deref() == Some("series")
            && f.triedenie.as_deref() == Some("title")));
        tok(&mut r, v);
        assert_eq!(zanrov(), 1, "žánre raz za reláciu");
        // späť Filmy: Zoradiť → Rok (najnovšie) – panel sa zavrie, uloží sa hneď; nová strana podľa roku
        let mut v = VysledokS3::nic();
        r.otvor_z_panela(P::Filmy, &mut v);
        tok(&mut r, v);
        assert!(ulozene(&r.kluc(Kluc::Ok).prikazy).is_empty(), "panel Zoradiť");
        r.kluc(Kluc::Dole);
        r.kluc(Kluc::Dole);
        let v = r.kluc(Kluc::Ok);
        assert_eq!(ulozene(&v.prikazy), ["filmy v1;t=year"]);
        assert!(ma(&v.prikazy, &|f| f.triedenie.as_deref() == Some("year")
            && f.poradie.as_deref() == Some("desc")));
        tok(&mut r, v);
        // H121: „Filtre:“ → Žáner → Akcia (jeden zoznam zoradení a filtrov; krajina pôvodu skrytá – server ju
        // neposiela); po výbere sa panel zavrie a nastavenie sa uloží
        assert!(ulozene(&r.kluc(Kluc::Ok).prikazy).is_empty(), "panel Filtre");
        r.kluc(Kluc::Dole);
        r.kluc(Kluc::Dole);
        r.kluc(Kluc::Ok);
        r.kluc(Kluc::Dole);
        let v = r.kluc(Kluc::Ok);
        assert_eq!(ulozene(&v.prikazy), ["filmy v1;t=year;g=Akcia"]);
        assert!(ma(&v.prikazy, &|f| f.zaner.as_deref() == Some("Akcia")
            && f.triedenie.as_deref() == Some("year")));
        tok(&mut r, v);
        assert_eq!(
            nacitaj_nastavenie_kniznice(&m).as_deref(),
            Some("serialy v1;t=title;h=1;a=0\nfilmy v1;t=year;g=Akcia\n"),
            "Seriály ostali"
        );
        assert!(log.lock().unwrap().iter().any(|x| x.1.starts_with("/api/v1/items?")
            && x.1.contains("genre=Akcia")
            && x.1.contains("sort=year")));
        let nahodne = |p: &[PrikazS3]| {
            p.iter()
                .find_map(|p| match p {
                    PrikazS3::NahodneNavrhy { filtre, vynechat } => {
                        Some(((**filtre).clone(), vynechat.clone()))
                    }
                    _ => None,
                })
                .expect("návrhy náhodného výberu")
        };
        // H172 (3a–c, 9): Náhodný výber z ľavého menu – obrazovka Náhodný výber (nie Filmy), filtre zatiaľ žiadne
        // (druh Všetko), návrhy zo servera (zber kandidátov – strana 200) → mriežka návrhov
        let mut v = VysledokS3::nic();
        r.otvor_z_panela(P::NahodnyVyber, &mut v);
        let (f, vynechat) = nahodne(&v.prikazy);
        assert_eq!(f, orchidea_tv::s3::FiltreNahodneho::default());
        assert!(vynechat.is_empty());
        assert_eq!(r.aktivna_polozka(), P::NahodnyVyber);
        let vs = tok(&mut r, v);
        let ObrazovkaS3::Kniznica(k) = &r.obrazovka else { panic!("Náhodný výber") };
        assert!(k.je_nahodny() && k.pocet() == 1, "{:?}", k.stav_nahodneho());
        // H181 d14 (H117): súhrn návrhu v pamäti detailu – OK na karte otvorí detail hneď
        let id = k.id_poloziek()[0].clone();
        assert!(crate::s3_detail::zamkni(&r.detail_hned.pamat).suhrny.najdi(&id).is_some());
        assert!(vs.iter().flat_map(|v| &v.zaznam).any(|z| z.starts_with("S3: náhodný výber – druh=vsetko")));
        assert!(
            log.lock().unwrap().iter().any(|x| x.1.starts_with("/api/v1/items?")
                && x.1.contains("limit=200")
                && !x.1.contains("kind=")),
            "Všetko = filmy aj seriály jedným dotazom"
        );
        // OK na Náhodnom výbere v menu (3b): ďalšie návrhy, zameranie ostáva v menu – nie „Nový zoznam“
        let v = r.kluc(Kluc::Ponuka);
        tok(&mut r, v);
        assert_eq!(r.menu.zamerana(), Some(P::NahodnyVyber), "menu na otvorenej časti");
        let v = r.kluc(Kluc::Ok);
        let (_, vynechat) = nahodne(&v.prikazy);
        assert_eq!(vynechat, ["k1"], "ďalšie návrhy bez titulov na obrazovke");
        assert!(r.menu.v_menu(), "zameranie ostáva v menu");
        tok(&mut r, v);
        let v = r.kluc(Kluc::Spat);
        tok(&mut r, v);
        // Filtre náhodného výberu (podpoložka menu): panel na obrazovke Náhodný výber; Žáner → Drama – riadok
        // `nahodny` sa uloží hneď (v2) a zásobník sa začne plniť vopred
        let mut v = VysledokS3::nic();
        r.otvor_z_panela(P::FiltreNahodneho, &mut v);
        let ObrazovkaS3::Kniznica(k) = &r.obrazovka else { panic!("Náhodný výber") };
        assert!(k.je_nahodny() && k.panel_nahodneho());
        tok(&mut r, v);
        r.kluc(Kluc::Dole);
        r.kluc(Kluc::Ok);
        r.kluc(Kluc::Dole);
        r.kluc(Kluc::Dole);
        let v = r.kluc(Kluc::Ok);
        assert_eq!(ulozene(&v.prikazy), ["nahodny v2;d=vsetko;g=Drama;n=10"]);
        assert!(v.prikazy.iter().any(|p| matches!(p, PrikazS3::NahodneVopred(_))), "{:?}", v.prikazy);
        assert!(!v.prikazy.iter().any(|p| matches!(p, PrikazS3::Polozky(_))), "{:?}", v.prikazy);
        tok(&mut r, v);
        // Späť (možnosti → riadky), Späť (panel zavretý, iné filtre) → nové návrhy: žáner Drama – server nič
        r.kluc(Kluc::Spat);
        let v = r.kluc(Kluc::Spat);
        let (f, _) = nahodne(&v.prikazy);
        assert_eq!(f.zanre, ["Drama"]);
        assert_eq!(v.krok, KrokS3::Kresli, "panel zavretý a „Hľadám…“ hneď (3f)");
        tok(&mut r, v);
        let ObrazovkaS3::Kniznica(k) = &r.obrazovka else { panic!("Náhodný výber") };
        assert_eq!(k.stav_nahodneho(), orchidea_tv::s3::StavNahodneho::Nic);
        // z Domova späť na Náhodný výber: posledné návrhy tých istých filtrov ostali (bez novej otázky)? – po „nič“
        // sa pýta znova
        let mut v = VysledokS3::nic();
        r.otvor_z_panela(P::Domov, &mut v);
        tok(&mut r, v);
        assert!(matches!(r.obrazovka, ObrazovkaS3::Domov(_)));
        let mut v = VysledokS3::nic();
        r.otvor_z_panela(P::NahodnyVyber, &mut v);
        let (f, _) = nahodne(&v.prikazy);
        assert_eq!(f.zanre, ["Drama"], "uložené filtre náhodného výberu");
        tok(&mut r, v);
        let v = r.kluc(Kluc::Domov);
        assert!(ulozene(&v.prikazy).is_empty());
        let (mut r, p) = RelaciaS3::nova(stupnica(), 1.0);
        tok(&mut r, VysledokS3 { krok: KrokS3::Nic, prikazy: p, zaznam: Vec::new() });
        let mut v = VysledokS3::nic();
        r.otvor_z_panela(P::Filmy, &mut v);
        let ObrazovkaS3::Kniznica(k) = &r.obrazovka else { panic!("Filmy") };
        assert_eq!(k.nastavenie_kniznice(), "v1;t=year;g=Akcia");
        tok(&mut r, v);
        assert_eq!(r.nastavenie_nahodneho(), "v2;d=vsetko;g=Drama;n=10", "filtre náhodného výberu z karty");
        drop(tx);
        assert_eq!(
            nacitaj_nastavenie_kniznice(&m).as_deref(),
            Some("serialy v1;t=title;h=1;a=0\nfilmy v1;t=year;g=Akcia\nnahodny v2;d=vsetko;g=Drama;n=10\n")
        );
        let _ = fs::remove_dir_all(&d);
    }

    /// **H93:** šírky zmenšených obrázkov servera na karte – len odtlačok adresy (nie adresa); iný server → neoverené;
    /// „nejdú“ platí 7 dní (bez času rozhodnutia nie); riadok denníka `zmenšené áno/nie (šírka W)`.
    #[test]
    fn h93_sirky_obrazkov_na_karte() {
        use lyra_s3::SirkyServera;
        let a = "https://kniznica.priklad.sk";
        let p = SirkyServera::Povolene(vec![160, 320, 640]);
        let t = text_sirok(&p, a, 1_800_000_000);
        assert!(
            t.starts_with("sirky-1 povolene 160,320,640\nserver ") && t.ends_with("\nod 1800000000\n"),
            "{t}"
        );
        assert!(!t.contains("priklad"), "adresa servera nie");
        assert_eq!(sirky_z_textu(&t, a, Some(1_900_000_000)), p, "povolené platia");
        assert_eq!(sirky_z_textu(&t, "https://iny.priklad.sk", None), SirkyServera::Nezname, "iný server");
        assert_eq!(sirky_z_textu("sirky-1 povolene x\n", a, None), SirkyServera::Nezname);
        let n = text_sirok(&SirkyServera::Nejdu, a, 1_800_000_000);
        assert_eq!(sirky_z_textu(&n, a, Some(1_800_000_000 + 6 * 86_400)), SirkyServera::Nejdu);
        assert_eq!(
            sirky_z_textu(&n, a, Some(1_800_000_000 + 8 * 86_400)),
            SirkyServera::Nezname,
            "po 7 dňoch znova"
        );
        assert_eq!(sirky_z_textu(&n, a, None), SirkyServera::Nejdu, "bez času zo siete platí");
        let bez_casu = text_sirok(&SirkyServera::Nejdu, a, 0);
        assert_eq!(sirky_z_textu(&bez_casu, a, None), SirkyServera::Nezname, "bez času rozhodnutia znova");
        assert_eq!(text_sirok_zaznam(&p, 240), "zmenšené áno (šírka 320; povolené 160, 320, 640)");
        assert_eq!(
            text_sirok_zaznam(&p, 700),
            "zmenšené áno (originál – žiadna povolená nestačí; povolené 160, 320, 640)"
        );
        assert_eq!(
            text_sirok_zaznam(&SirkyServera::Lubovolne, 233),
            "zmenšené áno (šírka 240; ľubovoľná, krok 40)"
        );
        assert_eq!(text_sirok_zaznam(&SirkyServera::Nejdu, 233), "zmenšené nie (originály)");

        // karta: zápis a čítanie v pamäti S3
        let d = docasny("h93-sirky");
        let m = Priecinok(d.clone());
        assert_eq!(nacitaj_sirky(&m, a).unwrap(), SirkyServera::Nezname, "nič na karte");
        uloz_sirky(&m, a, &SirkyServera::Lubovolne).unwrap();
        assert_eq!(nacitaj_sirky(&m, a).unwrap(), SirkyServera::Lubovolne);
        uloz_sirky(&m, a, &p).unwrap();
        assert_eq!(nacitaj_sirky(&m, a).unwrap(), p);
        assert_eq!(nacitaj_sirky(&m, "http://10.0.0.5:8096").unwrap(), SirkyServera::Nezname);
        let _ = fs::remove_dir_all(d);
    }

    // ------------------------------------------------------------------------- H147: šírky náhľadov zo servera

    /// H147: skúšobný server – `GET /setup` (telo, alebo 404 staršieho servera), ostatné `{}`; zapisuje požiadavky.
    struct ServerH147 {
        setup: std::sync::Arc<std::sync::Mutex<Option<String>>>,
        log: Ziadosti,
    }

    impl lyra_s3::Prenos for ServerH147 {
        fn posli(
            &mut self,
            metoda: orchidea_siet::http::Metoda,
            url: &orchidea_siet::http::Url,
            polia: &[(&str, &str)],
            _: Option<&[u8]>,
        ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
            let token = polia.iter().any(|(k, _)| k.eq_ignore_ascii_case("authorization"));
            self.log.lock().unwrap().push((format!("{metoda:?}"), url.cesta.clone(), token.to_string()));
            let (stav, data) = match url.cesta.as_str() {
                "/api/v1/setup" => match self.setup.lock().unwrap().clone() {
                    // H171: sieť nedostupná (krabička tesne po štarte)
                    Some(t) if t == "!siet" => {
                        return Err(lyra_s3::Chyba::Siet {
                            chyba: orchidea_siet::http::Chyba::Spojenie(io::Error::new(
                                io::ErrorKind::NetworkUnreachable,
                                "skúška",
                            )),
                            odoslane: false,
                        });
                    }
                    Some(t) => (200, t.into_bytes()),
                    None => (404, br#"{"status":404,"code":"not_found","title":"Not Found"}"#.to_vec()),
                },
                _ => (200, b"{}".to_vec()),
            };
            Ok(lyra_s3::Odpoved {
                hlavicka: orchidea_siet::http::Hlavicka {
                    stav,
                    dovod: "x".into(),
                    polia: vec![("content-type".into(), "application/json".into())],
                },
                telo: Box::new(io::Cursor::new(data)),
            })
        }
    }

    type Zaznam147 = std::sync::Arc<std::sync::Mutex<Vec<String>>>;

    /// H147: vlákno S3 bez slučky (metódy priamo) nad kartou `m` a serverom [`ServerH147`].
    fn vlakno_h147(
        m: &Priecinok,
        setup: &std::sync::Arc<std::sync::Mutex<Option<String>>>,
    ) -> (VlaknoS3<Priecinok>, Ziadosti, Zaznam147) {
        let log: Ziadosti = Default::default();
        let zaznam: Zaznam147 = Default::default();
        let (s2, l2, z2) =
            (std::sync::Arc::clone(setup), std::sync::Arc::clone(&log), std::sync::Arc::clone(&zaznam));
        let vytvor: VytvorKlienta = Box::new(move |a, _, ulozenie| {
            let server = ServerH147 { setup: std::sync::Arc::clone(&s2), log: std::sync::Arc::clone(&l2) };
            lyra_s3::Klient::novy(a, Box::new(server), ulozenie)
        });
        let posli: Box<dyn Fn(SpravaS3) + Send> = Box::new(move |s| {
            if let SpravaS3::Zaznam(z) = s {
                z2.lock().unwrap().push(z);
            }
        });
        let v = VlaknoS3::novy(
            m.clone(),
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove()),
            vytvor,
            posli,
            std::sync::Arc::new(|_: &str, _| {}),
            std::sync::Arc::new(|_| {}),
            Box::new(|| None),
            PamatDomovaS3::default(),
            PORADIE_JAZYKOV,
            crate::s3_pamat::PamatKniznicS3::default(),
        );
        (v, log, zaznam)
    }

    fn ziadost_147(id: &str, sirka: u32) -> orchidea_tv::s3::ZiadostObrazka {
        orchidea_tv::s3::ZiadostObrazka {
            id: id.into(),
            odkaz: format!("/api/v1/images/{id}?uid=u&sig=s"),
            sirka,
        }
    }

    /// Šírka `w` v adresách žiadosti služby plagátov (`None` = len originál).
    fn w_147(z: &crate::plagaty::Ziadost) -> Option<String> {
        z.adresy
            .first()
            .filter(|_| z.adresy.len() == 2)
            .and_then(|a| a.split("&w=").nth(1))
            .map(str::to_string)
    }

    /// **H147:** šírky náhľadov zo `/setup` raz za pripojenie (bez tokenu), na kartu a riadok denníka; karta plagátu,
    /// pozadie (~1280, najviac 1920) a herec podľa šírok servera; otvorenie S3 po 10 min = znova (rovnaký zoznam –
    /// karta sa neprepisuje); prázdny zoznam → len originály; starší server (404) → riadok „sondovanie“ a šírky
    /// z karty, inak sondovanie ako doteraz.
    #[test]
    fn h147_nahlady_zo_setup() {
        let d = docasny("h147-nahlady");
        let m = Priecinok(d.clone());
        let a = "http://10.0.0.5:8096";
        uloz_adresu_servera(&m, a).unwrap();
        let setup = std::sync::Arc::new(std::sync::Mutex::new(Some(
            r#"{"needs_setup":false,"server_name":"Doma","image_widths":[780,160,320]}"#.to_string(),
        )));
        let (mut v, log, zaznam) = vlakno_h147(&m, &setup);
        let obrazky =
            || vec![ziadost_147("karta", 200), ziadost_147("pozadie", 1920), ziadost_147("herec", 120)];
        let z = v.ziadosti_sluzby(obrazky(), 1.0);
        let w: Vec<Option<String>> = z.iter().map(w_147).collect();
        assert_eq!(w, [Some("320".into()), Some("780".into()), Some("160".into())], "karta, pozadie, herec");
        assert!(z.iter().all(|x| x.adresy.last().is_some_and(|o| !o.contains("w="))), "záloha originál");
        let setupov = |l: &Ziadosti| l.lock().unwrap().iter().filter(|x| x.1 == "/api/v1/setup").count();
        assert_eq!(setupov(&log), 1);
        assert!(log.lock().unwrap().iter().all(|x| x.2 == "false"), "bez tokenu");
        assert!(!log.lock().unwrap().iter().any(|x| x.1.starts_with("/api/v1/images/")), "žiadne sondovanie");
        assert_eq!(zaznam.lock().unwrap().as_slice(), ["S3: náhľady – šírky 3 (160–780)"]);
        assert_eq!(nacitaj_sirky(&m, a).unwrap(), lyra_s3::SirkyServera::Nastavene(vec![160, 320, 780]));
        // slot šírok na karte bez adresy a mena servera
        let karta: String = fs::read_dir(&d)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(SIRKY_OBRAZKOV))
            .map(|e| String::from_utf8_lossy(&fs::read(e.path()).unwrap()).into_owned())
            .collect();
        assert!(karta.contains("sirky-1 nastavene 160,320,780"), "{karta}");
        assert!(!karta.contains("10.0.0.5") && !karta.contains("Doma"), "{karta}");

        // ďalšia obrazovka – bez novej otázky (chladne)
        v.ziadosti_sluzby(obrazky(), 1.0);
        assert_eq!(setupov(&log), 1);
        // otvorenie S3 hneď – nič; po 10 min – znova pred ďalšími obrázkami (obnova)
        v.stav();
        v.ziadosti_sluzby(obrazky(), 1.0);
        assert_eq!(setupov(&log), 1);
        v.nahlady_od = Some(Instant::now() - NAHLADY_ZNOVA_PO);
        v.stav();
        assert_eq!(setupov(&log), 1, "stav sám nič neposiela");
        v.ziadosti_sluzby(obrazky(), 1.0);
        assert_eq!(setupov(&log), 2);
        assert_eq!(
            zaznam.lock().unwrap().last().map(String::as_str),
            Some("S3: náhľady – šírky 3 (160–780)")
        );

        // server náhľady vypol – prázdny zoznam (nové pripojenie) → len originály, na kartu
        *setup.lock().unwrap() = Some(r#"{"image_widths":[]}"#.into());
        v.klient = None;
        let z = v.ziadosti_sluzby(obrazky(), 1.0);
        assert!(z.iter().all(|x| x.adresy.len() == 1), "len originál");
        assert_eq!(zaznam.lock().unwrap().last().map(String::as_str), Some("S3: náhľady – žiadne"));
        assert_eq!(nacitaj_sirky(&m, a).unwrap(), lyra_s3::SirkyServera::Nastavene(Vec::new()));

        // starší server bez `/setup` (404): šírky z karty, bez sondovania
        *setup.lock().unwrap() = Some(r#"{"image_widths":[300,500]}"#.into());
        let (mut v, _, _) = vlakno_h147(&m, &setup);
        v.ziadosti_sluzby(obrazky(), 1.0);
        *setup.lock().unwrap() = None;
        let (mut v, log, zaznam) = vlakno_h147(&m, &setup);
        let z = v.ziadosti_sluzby(obrazky(), 1.0);
        assert_eq!(w_147(&z[0]).as_deref(), Some("300"));
        assert_eq!(w_147(&z[1]).as_deref(), Some("500"), "pozadie – najväčšia ≤ 1920");
        let r = zaznam.lock().unwrap().clone();
        assert_eq!(r[0], "S3: náhľady – /setup nedostupné (HTTP 404) → sondovanie");
        assert!(
            r[1].starts_with("S3: obrázky zo servera – náhľady áno (šírka 300;") && r[1].ends_with("z karty"),
            "{r:?}"
        );
        assert!(!log.lock().unwrap().iter().any(|x| x.1.starts_with("/api/v1/images/")), "šírky z karty");

        // starší server a nič na karte → sondovanie na prvom obrázku (záloha H93)
        let d2 = docasny("h147-sondovanie");
        let m2 = Priecinok(d2.clone());
        uloz_adresu_servera(&m2, a).unwrap();
        let (mut v, log, zaznam) = vlakno_h147(&m2, &setup);
        v.ziadosti_sluzby(obrazky(), 1.0);
        assert_eq!(zaznam.lock().unwrap()[0], "S3: náhľady – /setup nedostupné (HTTP 404) → sondovanie");
        assert!(
            log.lock()
                .unwrap()
                .iter()
                .any(|x| x.1.starts_with("/api/v1/images/karta?") && x.1.contains("&w=")),
            "{:?}",
            log.lock().unwrap()
        );
        let _ = fs::remove_dir_all(d);
        let _ = fs::remove_dir_all(d2);
    }

    /// **H152 (nález H150 d1, d2):** `/setup` bez poľa `image_widths` (starší server) → sondovanie ako pri
    /// nedostupnom `/setup`, nie len originály – aj keď karta má prázdny zoznam, ktorý tam H147 zapísal kvôli
    /// chýbajúcemu poľu; nová adresa nastavená vláknom (párovanie) = nové pripojenie – `/setup` hneď, nie po 10 min.
    #[test]
    fn h152_setup_bez_sirok_sondovanie_a_nova_adresa() {
        let d = docasny("h152-nahlady");
        let m = Priecinok(d.clone());
        let a = "http://10.0.0.5:8096";
        uloz_adresu_servera(&m, a).unwrap();
        uloz_sirky(&m, a, &lyra_s3::SirkyServera::Nastavene(Vec::new())).unwrap();
        let setup = std::sync::Arc::new(std::sync::Mutex::new(Some(
            r#"{"needs_setup":false,"server_name":"Doma"}"#.to_string(),
        )));
        let (mut v, log, zaznam) = vlakno_h147(&m, &setup);
        v.ziadosti_sluzby(vec![ziadost_147("karta", 200)], 1.0);
        assert_eq!(
            zaznam.lock().unwrap().first().map(String::as_str),
            Some("S3: náhľady – /setup bez poľa image_widths → sondovanie")
        );
        assert!(
            log.lock()
                .unwrap()
                .iter()
                .any(|x| x.1.starts_with("/api/v1/images/karta?") && x.1.contains("&w=")),
            "sondovanie: {:?}",
            log.lock().unwrap()
        );
        // d2: adresa nastavená vláknom – šírky náhľadov sa zistia znova hneď
        let setupov = |l: &Ziadosti| l.lock().unwrap().iter().filter(|x| x.1 == "/api/v1/setup").count();
        let pred = setupov(&log);
        assert!(v.nahlady_od.is_some());
        v.adresa(adresa("http://10.0.0.6:8096"));
        assert!(v.nahlady_od.is_none(), "nové pripojenie");
        v.ziadosti_sluzby(vec![ziadost_147("karta", 200)], 1.0);
        assert_eq!(setupov(&log), pred + 1);
        let _ = fs::remove_dir_all(d);
    }

    /// **H171 (skúška 9. 12., 02 X96 [F]):** `/setup` hneď po štarte zlyhal pre sieť („sieť nedostupná“) – ďalšia otázka
    /// prišla až o 76 min (do vtedy len originály). Teraz po dočasnej chybe znova o [`NAHLADY_PO_CHYBE`] pri ďalších
    /// obrázkoch (nie skôr – chladne); po 404 (starší server) nie.
    #[test]
    fn h171_setup_po_docasnej_chybe_znova() {
        let d = docasny("h171-nahlady");
        let m = Priecinok(d.clone());
        let a = "http://10.0.0.5:8096";
        uloz_adresu_servera(&m, a).unwrap();
        // na karte „zmenšené nejdú“ zo sondovania (02 X96: 8. 12. 20:11, platí 7 dní)
        uloz_sirky(&m, a, &lyra_s3::SirkyServera::Nejdu).unwrap();
        let setup = std::sync::Arc::new(std::sync::Mutex::new(Some("!siet".to_string())));
        let (mut v, log, zaznam) = vlakno_h147(&m, &setup);
        let setupov = |l: &Ziadosti| l.lock().unwrap().iter().filter(|x| x.1 == "/api/v1/setup").count();
        let z = v.ziadosti_sluzby(vec![ziadost_147("karta", 200)], 1.0);
        assert_eq!(setupov(&log), 1);
        assert!(z.iter().all(|x| x.adresy.len() == 1), "zatiaľ originály (karta)");
        assert!(
            zaznam.lock().unwrap()[0].starts_with("S3: náhľady – /setup nedostupné (")
                && zaznam.lock().unwrap()[0].ends_with("→ sondovanie; znova o 30 s"),
            "{:?}",
            zaznam.lock().unwrap()
        );
        // hneď ďalšia obrazovka – bez otázky (chladne)
        *setup.lock().unwrap() = Some(r#"{"image_widths":[200,400,800,1280,1920]}"#.into());
        v.ziadosti_sluzby(vec![ziadost_147("karta", 200)], 1.0);
        assert_eq!(setupov(&log), 1);
        // H176 d7: ďalšia dočasná chyba za sebou – odstup 60 s, potom 120 s … najviac 600 s
        for (n, odstup) in [(2, 60), (3, 120), (4, 240), (5, 480), (6, 600), (7, 600)] {
            *setup.lock().unwrap() = Some("!siet".into());
            v.nahlady_chyba = v.nahlady_chyba.map(|(_, d)| (Instant::now() - d, d));
            v.ziadosti_sluzby(vec![ziadost_147("karta", 200)], 1.0);
            assert_eq!(setupov(&log), n);
            assert!(
                zaznam.lock().unwrap().last().is_some_and(|r| r.ends_with(&format!("; znova o {odstup} s"))),
                "{:?}",
                zaznam.lock().unwrap().last()
            );
            v.ziadosti_sluzby(vec![ziadost_147("karta", 200)], 1.0);
            assert_eq!(setupov(&log), n, "pred odstupom nie");
        }
        // po odstupe – znova; náhľady hneď (záznam z karty „nejdú“ neplatí)
        *setup.lock().unwrap() = Some(r#"{"image_widths":[200,400,800,1280,1920]}"#.into());
        v.nahlady_chyba = v.nahlady_chyba.map(|(_, d)| (Instant::now() - d, d));
        let z = v.ziadosti_sluzby(vec![ziadost_147("karta", 200)], 1.0);
        assert_eq!(setupov(&log), 8, "po dočasnej chybe znova");
        assert_eq!(w_147(&z[0]).as_deref(), Some("200"), "{:?}", z[0].adresy.len());
        assert_eq!(
            zaznam.lock().unwrap().last().map(String::as_str),
            Some("S3: náhľady – šírky 5 (200–1920)")
        );
        assert!(v.nahlady_chyba.is_none());
        assert_eq!(
            nacitaj_sirky(&m, a).unwrap(),
            lyra_s3::SirkyServera::Nastavene(vec![200, 400, 800, 1280, 1920])
        );
        // starší server (404) – nie je dočasná chyba, znova až pri novom pripojení
        *setup.lock().unwrap() = None;
        v.klient = None;
        v.ziadosti_sluzby(vec![ziadost_147("karta", 200)], 1.0);
        assert_eq!(setupov(&log), 9);
        assert!(v.nahlady_chyba.is_none(), "404 nie je dočasná");
        assert!(
            zaznam
                .lock()
                .unwrap()
                .iter()
                .any(|r| r == "S3: náhľady – /setup nedostupné (HTTP 404) → sondovanie")
        );
        let _ = fs::remove_dir_all(d);
    }

    // ------------------------------------------------------------------------------------- H99: knižnica z pamäte

    /// H99: skúšobný server – strana knižnice (`GET /items`) z premennej (každý filter tá istá), zapisuje požiadavky.
    struct ServerH99 {
        strana: std::sync::Arc<std::sync::Mutex<String>>,
        log: Ziadosti,
    }

    impl lyra_s3::Prenos for ServerH99 {
        fn posli(
            &mut self,
            metoda: orchidea_siet::http::Metoda,
            url: &orchidea_siet::http::Url,
            _: &[(&str, &str)],
            _: Option<&[u8]>,
        ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
            self.log.lock().unwrap().push((format!("{metoda:?}"), url.cesta.clone(), String::new()));
            let data = if url.cesta.starts_with("/api/v1/items?") {
                self.strana.lock().unwrap().clone().into_bytes()
            } else {
                b"{}".to_vec()
            };
            Ok(lyra_s3::Odpoved {
                hlavicka: orchidea_siet::http::Hlavicka {
                    stav: 200,
                    dovod: "OK".into(),
                    polia: vec![("content-type".into(), "application/json".into())],
                },
                telo: Box::new(io::Cursor::new(data)),
            })
        }
    }

    /// H99: strana `n` filmov (id `<pred><i>`, názov `<nazov> <i>`) s podpísanými adresami plagátov a kurzorom.
    fn strana_h99(pred: &str, nazov: &str, podpis: &str, n: usize, kurzor: &str) -> String {
        let p: Vec<String> = (0..n)
            .map(|i| {
                format!(
                    r#"{{"id":"{pred}{i}","kind":"movie","title":"{nazov} {i}","year":2001,"overview":"Dej {i}",
                    "images":{{"poster":"/api/v1/images/p{i}?uid=u1&exp=4102444800&sig={podpis}"}}}}"#
                )
            })
            .collect();
        format!(r#"{{"items":[{}],"next_cursor":{kurzor}}}"#, p.join(","))
    }

    /// H99: adresa a tokeny skúšobného servera na karte (`d`).
    fn h99_karta(meno: &str) -> (PathBuf, Priecinok) {
        let d = docasny(meno);
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "http://10.0.0.5:8096").unwrap();
        let tokeny = Tokeny {
            pristupovy: "PRISTUPOVY-TAJNY-99".into(),
            obnovovaci: "OBNOVOVACI-TAJNY-99".into(),
            plati_s: Some(900),
            zariadenie: Some("zar-99".into()),
            druh: Some("Bearer".into()),
            obnova_odoslana: false,
            generacia: 0,
        };
        TokenyNaKarte::nove(m.clone()).uloz(&tokeny).unwrap();
        (d, m)
    }

    type VlaknoH99 = (std::sync::mpsc::Sender<PrikazS3>, std::sync::mpsc::Receiver<SpravaS3>);

    /// H99: vlákno S3 so skúšobným serverom a pamäťou `pamat` (nový proces = nová pamäť).
    fn h99_vlakno(
        m: &Priecinok,
        strana: &std::sync::Arc<std::sync::Mutex<String>>,
        log: &Ziadosti,
        pamat: PamatDomovaS3,
    ) -> VlaknoH99 {
        let (st, l) = (strana.clone(), log.clone());
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            let server = ServerH99 { strana: st.clone(), log: l.clone() };
            lyra_s3::Klient::novy(adresa, Box::new(server), ulozenie)
        });
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno_s_pamatou(
            m.clone(),
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8)),
            vytvor,
            pamat,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        (tx, srx)
    }

    /// H99: hostiteľ v skúške – príkazy kroku vláknu (bez obrázkov – plagáty tu nie sú predmetom), správy vlákna
    /// relácii, kým nepríde strana knižnice (`SpravaS3::Kniznica`), potom ešte zvyšok (karta). Vráti krok po strane
    /// a riadky záznamu.
    fn h99_hostitel(
        r: &mut RelaciaS3,
        v: VysledokS3,
        vl: &VlaknoH99,
    ) -> (KrokS3, Vec<String>, Vec<PrikazS3>) {
        let mut zaznam = v.zaznam;
        let mut prikazy = Vec::new();
        for p in v.prikazy {
            if !matches!(p, PrikazS3::Obrazky { .. } | PrikazS3::Obrazok { .. }) {
                vl.0.send(p).unwrap();
            }
        }
        let mut krok = None;
        loop {
            let cakat = if krok.is_some() { 300 } else { 10_000 };
            let Ok(s) = vl.1.recv_timeout(Duration::from_millis(cakat)) else { break };
            let strana =
                matches!(s, SpravaS3::Kniznica(_) | SpravaS3::Zoznamy(_) | SpravaS3::TitulyZoznamu { .. });
            let x = r.sprava(s);
            zaznam.extend(x.zaznam);
            prikazy.extend(x.prikazy);
            if strana {
                krok = Some(x.krok);
            }
        }
        (krok.expect("strana z vlákna"), zaznam, prikazy)
    }

    fn kniznica_h99(r: &RelaciaS3) -> &orchidea_tv::s3::KniznicaS3 {
        match &r.obrazovka {
            ObrazovkaS3::Kniznica(k) => k,
            _ => panic!("knižnica nie je na obrazovke"),
        }
    }

    fn otvor_h99(r: &mut RelaciaS3, p: orchidea_tv::s3::PolozkaNavigacie) -> VysledokS3 {
        let mut v = VysledokS3::nic();
        r.otvor_z_panela(p, &mut v);
        v
    }

    fn relacia_h99(pamat: &PamatDomovaS3) -> RelaciaS3 {
        let (mut r, _) = RelaciaS3::nova(stupnica(), 1.0);
        r.pouzi_pamat_kniznic(pamat.kniznice());
        r
    }

    /// **H99 – Filmy a Seriály z pamäte:** druhé otvorenie Filmov ukáže prvú stranu **pred prvým kreslením bez
    /// žiadosti** (overenie so serverom až potom, na pozadí); rovnaký obsah s novým podpisom adries nič nekreslí ani
    /// nezapisuje; zmena na serveri obnoví knižnicu so zameraním na tej istej karte; iná záložka a iný filter = iná
    /// pamäť; po reštarte procesu z karty (na karte bez tokenov, podpisov a adresy servera); poškodený súbor pamäte
    /// → normálne načítanie.
    /// Správy vlákna S3 (druh), kým nepríde hľadaná (najviac 10 s), potom ešte to, čo príde do 300 ms.
    fn h99_riadky_az(
        rx: &std::sync::mpsc::Receiver<SpravaS3>,
        hladany: impl Fn(&str) -> bool,
    ) -> Vec<String> {
        let koniec = Instant::now() + Duration::from_secs(10);
        let mut riadky = Vec::new();
        let mut najdeny = false;
        loop {
            let zostava = if najdeny {
                Duration::from_millis(300)
            } else {
                koniec.saturating_duration_since(Instant::now())
            };
            match rx.recv_timeout(zostava) {
                Ok(s) => {
                    let d = druh_spravy(&s);
                    najdeny |= hladany(&d);
                    riadky.push(d);
                }
                Err(_) => return riadky,
            }
        }
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá vlákna ani dočasný priečinok")]
    fn h99_kniznica_z_pamate() {
        use orchidea_tv::s3::{PolozkaNavigacie as P, ZonaKniznice as Z};
        use std::sync::{Arc, Mutex};
        let (d, m) = h99_karta("h99-kniznica");
        let strana = Arc::new(Mutex::new(strana_h99("f", "Film", "PODPIS-TAJNY-1", 60, "\"c2\"")));
        let log: Ziadosti = Default::default();
        let ziadosti_items =
            || log.lock().unwrap().iter().filter(|x| x.1.starts_with("/api/v1/items?")).count();
        let vz = vzhlad();
        let pamat = PamatDomovaS3::default();
        let vl = h99_vlakno(&m, &strana, &log, pamat.clone());

        // (1) prvé otvorenie: pamäť prázdna – čaká sa na server; strana potom do RAM aj na kartu
        let mut r = relacia_h99(&pamat);
        let v = otvor_h99(&mut r, P::Filmy);
        assert_eq!(kniznica_h99(&r).pocet(), 0);
        assert!(!v.zaznam.iter().any(|z| z.contains("z pamäte")), "{:?}", v.zaznam);
        let (krok, z, _) = h99_hostitel(&mut r, v, &vl);
        assert_eq!(krok, KrokS3::Kresli);
        assert_eq!(kniznica_h99(&r).pocet(), 60);
        assert_eq!(pamat.kniznice().pocet(), 1);
        assert!(z.iter().any(|x| x.starts_with("S3: knižnica – pamäť na kartu (strán 1, ")), "{z:?}");
        assert_eq!(ziadosti_items(), 1);

        // (2) druhé otvorenie (nová relácia): strana z pamäte hneď – kreslenie bez žiadosti, overenie na pozadí
        let mut r = relacia_h99(&pamat);
        let t = Instant::now();
        let v = otvor_h99(&mut r, P::Filmy);
        assert_eq!(v.krok, KrokS3::Kresli);
        assert_eq!(kniznica_h99(&r).pocet(), 60, "strana z pamäte pred prvým kreslením");
        let k = r.kresli(&vz).expect("obraz knižnice");
        r.vrat_kreslic(k);
        let prvy_obraz = t.elapsed();
        assert_eq!(ziadosti_items(), 1, "žiadna žiadosť pred prvým kreslením");
        assert!(
            v.zaznam.iter().any(|x| x.starts_with("S3: knižnica Filmy z pamäte (vek ")),
            "{:?}",
            v.zaznam
        );
        assert!(v.prikazy.iter().any(|p| matches!(p, PrikazS3::Polozky(_))), "overenie na pozadí");
        eprintln!("H99: Filmy z pamäte – prvý obraz {} ms", prvy_obraz.as_millis());
        // server: ten istý obsah, nový podpis adries – nič nekresliť, karta bez zápisu
        *strana.lock().unwrap() = strana_h99("f", "Film", "PODPIS-TAJNY-2", 60, "\"c2\"");
        let (krok, z, _) = h99_hostitel(&mut r, v, &vl);
        assert_eq!(krok, KrokS3::Nic, "{z:?}");
        assert!(z.iter().any(|x| x == "S3: knižnica Filmy obnovená zo servera (zmena nie)"), "{z:?}");
        assert!(!z.iter().any(|x| x.contains("pamäť na kartu")), "karta bez zmeny: {z:?}");
        assert_eq!(ziadosti_items(), 2);

        // (3) zmena na serveri (nový film na začiatku): z pamäte hneď (staré), zameranie na 2. karte (f1) a jej plagát;
        // po overení nová strana – zameraný ostáva ten istý titul (teraz 3. karta), plagát bez novej žiadosti
        let polozka = |id: &str, nazov: &str| {
            format!(
                r#"{{"id":"{id}","kind":"movie","title":"{nazov}","images":{{"poster":"/api/v1/images/{id}?sig=TAJNY"}}}}"#
            )
        };
        let mut polozky = vec![polozka("g0", "Nový film")];
        polozky.extend((0..59).map(|i| polozka(&format!("f{i}"), &format!("Film {i}"))));
        *strana.lock().unwrap() = format!(r#"{{"items":[{}],"next_cursor":"c2"}}"#, polozky.join(","));
        let mut r = relacia_h99(&pamat);
        let v = otvor_h99(&mut r, P::Filmy);
        assert_eq!(kniznica_h99(&r).karty_na_obrazovke()[0].0, "f0");
        let _ = r.kluc(orchidea_tv::Kluc::Dole);
        let _ = r.kluc(orchidea_tv::Kluc::Vpravo);
        assert_eq!(kniznica_h99(&r).zameranie(), Z::Mriezka(1));
        let plagat = orchidea_tv::s3::Plagat { body: vec![0xff20_3040; 20 * 30], w: 20, h: 30 };
        let _ = r.sprava(SpravaS3::Obrazok("f1".into(), plagat));
        let (krok, z, prikazy) = h99_hostitel(&mut r, v, &vl);
        assert_eq!(krok, KrokS3::Kresli, "{z:?}");
        assert!(z.iter().any(|x| x == "S3: knižnica Filmy obnovená zo servera (zmena áno)"), "{z:?}");
        let kn = kniznica_h99(&r);
        let karty: Vec<String> = kn.karty_na_obrazovke().iter().take(3).map(|x| x.0.clone()).collect();
        assert_eq!((karty, kn.zameranie()), (vec!["g0".into(), "f0".into(), "f1".into()], Z::Mriezka(2)));
        let ziadane: Vec<String> = prikazy
            .iter()
            .filter_map(|p| match p {
                PrikazS3::Obrazky { ziadosti, .. } => Some(ziadosti.iter().map(|z| z.id.clone())),
                _ => None,
            })
            .flatten()
            .collect();
        assert!(ziadane.contains(&"g0".to_string()) && !ziadane.contains(&"f1".to_string()), "{ziadane:?}");
        assert!(z.iter().any(|x| x.starts_with("S3: knižnica – pamäť na kartu (strán 1, ")), "{z:?}");
        let r_filmy = r;

        // (4) iná záložka a iný filter = iná pamäť (normálne načítanie, potom tiež v pamäti)
        let mut r = relacia_h99(&pamat);
        let v = otvor_h99(&mut r, P::Serialy);
        assert!(!v.zaznam.iter().any(|z| z.contains("z pamäte")) && kniznica_h99(&r).pocet() == 0);
        let _ = h99_hostitel(&mut r, v, &vl);
        assert_eq!(pamat.kniznice().pocet(), 2);
        let mut r = relacia_h99(&pamat);
        r.nastavenie_kniznic = "filmy v1;t=added;g=Drama\n".into();
        let v = otvor_h99(&mut r, P::Filmy);
        assert!(!v.zaznam.iter().any(|z| z.contains("z pamäte")) && kniznica_h99(&r).pocet() == 0);
        let _ = h99_hostitel(&mut r, v, &vl);
        assert_eq!(pamat.kniznice().pocet(), 3);
        assert_eq!(ziadosti_items(), 5);
        drop(r_filmy);
        drop(vl);

        // (5) reštart procesu: nová pamäť a vlákno – stav načíta kartu do RAM; Filmy z pamäte (karta)
        let pamat = PamatDomovaS3::default();
        let vl = h99_vlakno(&m, &strana, &log, pamat.clone());
        vl.0.send(PrikazS3::Stav).unwrap();
        // čakať na riadok (najviac 10 s), nie na 500 ms ticha – vyťažený stroj CI (c88905e: len „stav“)
        let riadky =
            h99_riadky_az(&vl.1, |x| x.starts_with("záznam S3: knižnica – pamäť z karty do RAM (strán 3)"));
        assert!(
            riadky.iter().any(|x| x.starts_with("záznam S3: knižnica – pamäť z karty do RAM (strán 3)")),
            "{riadky:?}"
        );
        let mut r = relacia_h99(&pamat);
        let v = otvor_h99(&mut r, P::Filmy);
        assert!(
            v.zaznam.iter().any(|x| x.starts_with("S3: knižnica Filmy z pamäte (vek ")),
            "{:?}",
            v.zaznam
        );
        assert_eq!(kniznica_h99(&r).karty_na_obrazovke()[1].0, "f0");
        let (krok, z, _) = h99_hostitel(&mut r, v, &vl);
        assert_eq!(krok, KrokS3::Nic, "z karty bez podpisov – rovnaký obsah: {z:?}");
        for i in [1, 2] {
            let b = fs::read(d.join(format!("kniznice-{i}"))).unwrap_or_default();
            let t = String::from_utf8_lossy(&b);
            for tajne in ["TAJNY", "sig=", "uid=", "10.0.0.5", "Bearer"] {
                assert!(!t.contains(tajne), "kniznice-{i} obsahuje {tajne}");
            }
        }
        drop(vl);

        // (6) poškodený súbor pamäte (oba sloty) → nič z karty, normálne načítanie
        for i in [1, 2] {
            fs::write(d.join(format!("kniznice-{i}")), b"OS3\x01poskodene").unwrap();
        }
        let pamat = PamatDomovaS3::default();
        let vl = h99_vlakno(&m, &strana, &log, pamat.clone());
        let mut r = relacia_h99(&pamat);
        vl.0.send(PrikazS3::Stav).unwrap();
        while vl.1.recv_timeout(Duration::from_millis(500)).is_ok() {}
        assert_eq!(pamat.kniznice().pocet(), 0);
        let v = otvor_h99(&mut r, P::Filmy);
        assert!(!v.zaznam.iter().any(|z| z.contains("z pamäte")) && kniznica_h99(&r).pocet() == 0);
        let (krok, _, _) = h99_hostitel(&mut r, v, &vl);
        assert_eq!((krok, kniznica_h99(&r).pocet()), (KrokS3::Kresli, 60));
        drop(vl);

        // (7) platný slot s poškodeným riadkom → riadok sa preskočí (v zázname), normálne načítanie
        zapis_slot_najviac(&d, "kniznice", b"{\"orchidea\":\"s3-kniznica-1\",zle\n", 1 << 20).unwrap();
        let pamat = PamatDomovaS3::default();
        let vl = h99_vlakno(&m, &strana, &log, pamat.clone());
        vl.0.send(PrikazS3::Stav).unwrap();
        let riadky = h99_riadky_az(&vl.1, |x| x.contains("(strán 0, poškodených 1)"));
        assert!(riadky.iter().any(|x| x.contains("(strán 0, poškodených 1)")), "{riadky:?}");
        let mut r = relacia_h99(&pamat);
        let v = otvor_h99(&mut r, P::Filmy);
        assert_eq!(kniznica_h99(&r).pocet(), 0);
        let (krok, _, _) = h99_hostitel(&mut r, v, &vl);
        assert_eq!((krok, kniznica_h99(&r).pocet()), (KrokS3::Kresli, 60));
        // (8) odhlásenie – pamäť knižníc preč z RAM aj z karty
        vl.0.send(PrikazS3::Odhlas).unwrap();
        while vl.1.recv_timeout(Duration::from_millis(500)).is_ok() {}
        assert_eq!(pamat.kniznice().pocet(), 0);
        assert!(citaj_slot_najviac(&d, "kniznice", 1 << 20).unwrap().is_none());
        drop(vl);
        let _ = fs::remove_dir_all(d);
    }

    /// **H109 (nález kontroly H108 7):** overenie Filmov z pamäte príde, keď je nad knižnicou detail – obsah sa zmenil
    /// (nový film na začiatku, nový kurzor ďalšej strany). Knižnica v zásobníku sa obnoví: po Späť nová strana
    /// so zameraním na tom istom titule a ďalšia strana s novým kurzorom (predtým overenie zahodené – po Späť strana
    /// z pamäte a ďalšia strana so starým kurzorom `c-stary`).
    #[test]
    fn h109_overenie_kniznice_pod_detailom() {
        use orchidea_tv::Kluc;
        use orchidea_tv::s3::{PolozkaNavigacie as P, UdalostKniznice as U, ZonaKniznice as Z};
        let rozober = |t: String| lyra_s3::typy::rozober_stranu(t.as_bytes()).unwrap();
        let pamat = PamatDomovaS3::default();
        // filter prvej strany Filmov (prvé otvorenie – pamäť prázdna) a strana v pamäti
        let mut r = relacia_h99(&pamat);
        let v = otvor_h99(&mut r, P::Filmy);
        let f = v
            .prikazy
            .iter()
            .find_map(|p| match p {
                PrikazS3::Polozky(f) => Some((**f).clone()),
                _ => None,
            })
            .expect("prvá strana Filmov");
        let kluc = crate::s3_pamat::kluc(&f).expect("kľúč pamäte Filmov");
        pamat.kniznice().vloz(kluc, rozober(strana_h99("f", "Film", "P1", 60, "\"c-stary\"")));
        // nová relácia: Filmy z pamäte, zameranie na 2. karte (f1), OK → detail nad knižnicou
        let mut r = relacia_h99(&pamat);
        let v = otvor_h99(&mut r, P::Filmy);
        assert!(v.zaznam.iter().any(|x| x.starts_with("S3: knižnica Filmy z pamäte")), "{:?}", v.zaznam);
        let _ = r.kluc(Kluc::Dole);
        let _ = r.kluc(Kluc::Vpravo);
        assert_eq!(kniznica_h99(&r).zameranie(), Z::Mriezka(1));
        let d = lyra_s3::typy::rozober_detail(br#"{"id":"f1","kind":"movie","title":"Film 1"}"#).unwrap();
        r.novy_detail = true;
        let _ = r.sprava(SpravaS3::Detail(orchidea_tv::s3::UdalostDetailuS3::Udaje(Box::new(d))));
        assert!(matches!(r.obrazovka, ObrazovkaS3::Detail(_)));
        // overenie so serverom: nový film na začiatku, nový kurzor
        let mut polozky = vec![r#"{"id":"g0","kind":"movie","title":"Nový film"}"#.to_string()];
        polozky.extend((0..59).map(|i| format!(r#"{{"id":"f{i}","kind":"movie","title":"Film {i}"}}"#)));
        let nova = rozober(format!(r#"{{"items":[{}],"next_cursor":"c-novy"}}"#, polozky.join(",")));
        let x = r.sprava(SpravaS3::Kniznica(U::Strana(Box::new(f.clone()), Box::new(nova))));
        assert!(
            x.zaznam.iter().any(|z| z == "S3: knižnica Filmy obnovená zo servera (zmena áno)"),
            "{:?}",
            x.zaznam
        );
        assert!(
            x.zaznam
                .iter()
                .any(|z| z == "S3: knižnica Filmy – obnovená pod inou obrazovkou (po Späť nová strana)"),
            "{:?}",
            x.zaznam
        );
        assert!(matches!(r.obrazovka, ObrazovkaS3::Detail(_)), "detail ostáva navrchu");
        // Späť: nová strana, zameraný ten istý titul (teraz 3. karta)
        let _ = r.kluc(Kluc::Spat);
        let kn = kniznica_h99(&r);
        let karty: Vec<String> = kn.karty_na_obrazovke().iter().take(3).map(|x| x.0.clone()).collect();
        assert_eq!((karty, kn.zameranie()), (vec!["g0".into(), "f0".into(), "f1".into()], Z::Mriezka(2)));
        // dole na koniec strany – ďalšia strana s novým kurzorom servera
        let mut kurzory = Vec::new();
        for _ in 0..20 {
            for p in r.kluc(Kluc::Dole).prikazy {
                if let PrikazS3::Polozky(f) = p {
                    kurzory.push(f.kurzor.clone());
                }
            }
        }
        assert_eq!(kurzory, [Some("c-novy".to_string())]);
    }

    /// **H99 – Moje zoznamy z pamäte:** druhý náhľad (aj OK) zoznamov v relácii nič nepýta; nová relácia dostane
    /// zoznamy z pamäte vlákna bez požiadavky do služby; tituly zoznamu druhýkrát z pamäte relácie bez príkazu.
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá vlákna ani dočasný priečinok")]
    fn h99_moje_zoznamy_z_pamate() {
        use orchidea_tv::s3::PolozkaNavigacie as P;
        let (d, m) = h99_karta("h99-zoznamy");
        let log: Ziadosti = Default::default();
        let l = log.clone();
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            let otazok = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
            lyra_s3::Klient::novy(adresa, Box::new(ServerVlakna { otazok, log: l.clone() }), ulozenie)
        });
        let sl = FalosneSledovanie::default();
        let ziadosti = sl.ziadosti.clone();
        let zoznamov =
            || ziadosti.lock().unwrap().iter().filter(|x| x.1.starts_with("Get /api/v1/lists")).count();
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno_so_sledovanim(
            m,
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8)),
            vytvor,
            Box::new(move || {
                lyra_pozrete::Klient::novy("https://sledovanie.test", Some("skuska"), Box::new(sl.clone()))
                    .ok()
            }),
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let vl = (tx, srx);
        let pamat = PamatDomovaS3::default();
        let mut r = relacia_h99(&pamat);

        // (1) prvý náhľad: zoznamy zo služby (jedna požiadavka)
        let v = otvor_h99(&mut r, P::MojeZoznamy);
        assert!(v.prikazy.contains(&PrikazS3::Zoznamy));
        let _ = h99_hostitel(&mut r, v, &vl);
        assert_eq!(zoznamov(), 1);
        // (2) Filmy a späť na Moje zoznamy (náhľad aj OK idú cez to isté otvorenie) – z pamäte relácie, bez príkazu
        let _ = otvor_h99(&mut r, P::Filmy);
        let v = otvor_h99(&mut r, P::MojeZoznamy);
        assert!(!v.prikazy.contains(&PrikazS3::Zoznamy), "{:?}", v.prikazy);
        assert!(v.zaznam.iter().any(|x| x.starts_with("S3: Moje zoznamy z pamäte (vek ")), "{:?}", v.zaznam);
        match &r.obrazovka {
            ObrazovkaS3::Zoznamy(z) => assert_eq!(z.zoznamy().map(<[_]>::len), Some(4)),
            _ => panic!("Moje zoznamy nie sú na obrazovke"),
        }
        // (3) ďalšie otvorenie S3 (nová relácia, tá istá pamäť procesu): zoznamy hneď, bez príkazu
        let mut r3 = relacia_h99(&pamat);
        let v = otvor_h99(&mut r3, P::MojeZoznamy);
        assert!(v.prikazy.is_empty(), "{:?}", v.prikazy);
        match &r3.obrazovka {
            ObrazovkaS3::Zoznamy(z) => assert_eq!(z.zoznamy().map(<[_]>::len), Some(4)),
            _ => panic!("Moje zoznamy nie sú na obrazovke"),
        }
        // relácia bez pamäte procesu (skúška vlákna): príkaz ide, vlákno odpovie z pamäte – služba nič
        let mut r2 = relacia_h99(&PamatDomovaS3::default());
        let v = otvor_h99(&mut r2, P::MojeZoznamy);
        let (_, z, _) = h99_hostitel(&mut r2, v, &vl);
        assert!(
            z.iter()
                .any(|x| x.starts_with("S3: Moje zoznamy z pamäte (vek ") && x.ends_with(" s) – zoznamov 2")),
            "{z:?}"
        );
        assert_eq!(zoznamov(), 1, "zoznamy najviac raz za 15 min");
        // (4) tituly zoznamu: prvýkrát z vlákna, druhýkrát z pamäte relácie bez príkazu
        let otvor_zoznam = |r: &mut RelaciaS3| {
            let k = orchidea_tv::s3::KniznicaS3::zoznamu(stupnica(), "z1", "Na víkend");
            let mut v = VysledokS3::nic();
            r.otvor(ObrazovkaS3::Kniznica(Box::new(k)), &mut v);
            r.ziadosti(&mut v, false);
            v
        };
        let v = otvor_zoznam(&mut r);
        assert!(v.prikazy.iter().any(|p| matches!(p, PrikazS3::PolozkyZoznamu { .. })));
        let _ = h99_hostitel(&mut r, v, &vl);
        assert_eq!(kniznica_h99(&r).pocet(), 2);
        let v = otvor_zoznam(&mut r);
        assert!(!v.prikazy.iter().any(|p| matches!(p, PrikazS3::PolozkyZoznamu { .. })), "{:?}", v.prikazy);
        assert!(
            v.zaznam.iter().any(|x| x.starts_with("S3: Moje zoznamy – tituly z pamäte (vek ")),
            "{:?}",
            v.zaznam
        );
        assert_eq!(kniznica_h99(&r).pocet(), 2);
        drop(vl);
        let _ = fs::remove_dir_all(d);
    }

    /// **H99 + H96:** náhľad z ľavého menu (bez OK) – Filmy z pamäte hneď, zameranie ostáva v menu aj po obnove
    /// zmenenej strany; Moje zoznamy pri druhom náhľade bez príkazu vláknu.
    #[test]
    fn h99_nahlad_z_menu_z_pamate() {
        use orchidea_tv::Kluc;
        use orchidea_tv::s3::{KniznicaS3, PolozkaNavigacie as P, UdalostDomovaS3, UdalostKniznice, Zalozka};
        let st = stupnica();
        let f = KniznicaS3::nova(st, Zalozka::Filmy).potrebna_strana().unwrap();
        let strana = |pred: &str| {
            lyra_s3::typy::rozober_stranu(strana_h99(pred, "Film", "x", 12, "null").as_bytes()).unwrap()
        };
        let pamat = PamatDomovaS3::default();
        pamat.kniznice().vloz(crate::s3_pamat::kluc(&f).unwrap(), strana("f"));
        let mut r = relacia_h99(&pamat);
        let domov = lyra_s3::typy::rozober_domov(
            br#"{"blocks":[{"id":"b1","type":"row","item_ids":["m1"]}],
                "items":{"m1":{"id":"m1","kind":"movie","title":"A","images":{"poster":"/i/1"}}}}"#,
        )
        .unwrap();
        r.sprava(SpravaS3::Domov(UdalostDomovaS3::Udaje(Box::new(domov))));
        r.kluc(Kluc::Vlavo);
        r.kluc(Kluc::Dole);
        assert_eq!(r.menu.zamerana(), Some(P::Filmy));
        let v = r.pokoj();
        assert_eq!(v.krok, KrokS3::Kresli);
        assert!(
            v.zaznam.iter().any(|z| z.starts_with("S3: knižnica Filmy z pamäte (vek ")),
            "{:?}",
            v.zaznam
        );
        assert_eq!(kniznica_h99(&r).pocet(), 12, "strana z pamäte v náhľade");
        assert!(v.prikazy.contains(&PrikazS3::Polozky(Box::new(f.clone()))), "overenie na pozadí");
        assert!(r.menu.v_menu());
        assert!(r.kresli(&vzhlad()).is_some());
        // overenie: zmenená strana – nová knižnica, zameranie ostáva v menu (obsah bez zamerania)
        let v =
            r.sprava(SpravaS3::Kniznica(UdalostKniznice::Strana(Box::new(f.clone()), Box::new(strana("g")))));
        assert_eq!(v.krok, KrokS3::Kresli);
        assert!(
            v.zaznam.iter().any(|z| z == "S3: knižnica Filmy obnovená zo servera (zmena áno)"),
            "{:?}",
            v.zaznam
        );
        assert_eq!(kniznica_h99(&r).karty_na_obrazovke()[0].0, "g0");
        assert!(r.menu.v_menu() && !r.obsah_aktivny(false), "zameranie v menu, obsah bez neho");
        // ďalšia odpoveď s tým istým filtrom (bez overenia) – knižnica ju nečaká, nič
        let v = r.sprava(SpravaS3::Kniznica(UdalostKniznice::Strana(Box::new(f), Box::new(strana("h")))));
        assert_eq!(v.krok, KrokS3::Nic);
        // Moje zoznamy: prvý náhľad sa pýta, druhý z pamäte relácie
        r.kluc(Kluc::Dole);
        r.kluc(Kluc::Dole);
        assert_eq!(r.menu.zamerana(), Some(P::MojeZoznamy));
        assert_eq!(r.pokoj().prikazy, vec![PrikazS3::Zoznamy]);
        let z = vec![orchidea_tv::s3::ZoznamTitulov {
            id: "z1".into(),
            meno: "Na víkend".into(),
            ..Default::default()
        }];
        r.sprava(SpravaS3::Zoznamy(orchidea_tv::s3::UdalostZoznamov::Zoznamy(z)));
        r.kluc(Kluc::Hore);
        r.pokoj();
        r.kluc(Kluc::Dole);
        let v = r.pokoj();
        assert!(matches!(r.obrazovka, ObrazovkaS3::Zoznamy(_)));
        assert!(v.prikazy.is_empty(), "{:?}", v.prikazy);
        assert!(v.zaznam.iter().any(|z| z.starts_with("S3: Moje zoznamy z pamäte (vek ")), "{:?}", v.zaznam);
    }

    /// H151/H153: stav skúšobného servera s rotáciou obnovovacieho tokenu.
    #[derive(Default)]
    struct StavH151 {
        obnovovaci: String,
        /// obnovovacie tokeny už použité (ďalšie použitie → 401 `refresh_token_reused`, zariadenie odhlásené)
        pouzite: Vec<String>,
        /// každý obnovovací token, ktorý prišiel
        prijate: Vec<String>,
        odhlasene: bool,
        cislo: u32,
    }

    /// H151: base64url bez výplne (RFC 4648 5) – telo skúšobného JWT.
    fn b64url_h151(d: &[u8]) -> String {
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

    /// H151: prístupový token JWT s platnosťou 5 s od skutočných hodín (podpis sa neoveruje).
    fn jwt_h151(n: u32) -> String {
        let iat = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let telo = format!(r#"{{"sub":"u1","n":{n},"iat":{iat},"exp":{}}}"#, iat + 5);
        format!(
            "{}.{}.skusobny-podpis",
            b64url_h151(br#"{"alg":"HS256","typ":"JWT"}"#),
            b64url_h151(telo.as_bytes())
        )
    }

    /// **H151:** skúšobný server – obnova s rotáciou (minutý obnovovací token → 401 `refresh_token_reused`
    /// a odhlásenie zariadenia), prístupové tokeny JWT na 5 s; domov, ostatné `{}`.
    struct ServerH151(std::sync::Arc<std::sync::Mutex<StavH151>>);

    impl lyra_s3::Prenos for ServerH151 {
        fn posli(
            &mut self,
            _: orchidea_siet::http::Metoda,
            url: &orchidea_siet::http::Url,
            _: &[(&str, &str)],
            telo: Option<&[u8]>,
        ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
            let (stav, data): (u16, String) = match url.cesta.as_str() {
                "/api/v1/auth/refresh" => {
                    let j = rozober_json(telo.unwrap_or(&[])).unwrap();
                    let r = j.kluc("refresh_token").and_then(|x| x.text()).unwrap_or_default();
                    let mut st = self.0.lock().unwrap();
                    st.prijate.push(r.clone());
                    if st.odhlasene {
                        (401, r#"{"status":401,"code":"device_signed_out"}"#.into())
                    } else if st.pouzite.contains(&r) {
                        st.odhlasene = true;
                        (401, r#"{"status":401,"code":"refresh_token_reused"}"#.into())
                    } else if r != st.obnovovaci {
                        (401, r#"{"status":401,"code":"invalid_refresh_token"}"#.into())
                    } else {
                        st.pouzite.push(r);
                        st.cislo += 1;
                        st.obnovovaci = format!("OBNOVOVACI-TAJNY-151-{}", st.cislo);
                        let a = jwt_h151(st.cislo);
                        (
                            200,
                            format!(
                                r#"{{"access_token":"{a}","expires_in":5,"refresh_token":"{}","token_type":"Bearer"}}"#,
                                st.obnovovaci
                            ),
                        )
                    }
                }
                "/api/v1/home" => (
                    200,
                    r#"{"version":"1","blocks":[{"id":"b1","type":"row","layout":"poster","item_ids":["m1"]}],
                        "items":{"m1":{"id":"m1","kind":"movie","title":"Film","images":{}}}}"#
                        .into(),
                ),
                _ => (200, "{}".into()),
            };
            Ok(lyra_s3::Odpoved {
                hlavicka: orchidea_siet::http::Hlavicka {
                    stav,
                    dovod: if stav == 200 { "OK".into() } else { "Unauthorized".into() },
                    polia: vec![("content-type".into(), "application/json".into())],
                },
                telo: Box::new(io::Cursor::new(data.into_bytes())),
            })
        }
    }

    /// **H151 → H153 – dve vlákna S3 v jednom procese obnovia token naraz** (nález H151: vlákno skúšky spojenia po
    /// štarte spustilo vlákno B, otvorenie S3 skôr vlastné vlákno A): obe s vlastným klientom a tými istými tokenmi
    /// z karty (JWT na 5 s) – H117 ich zobudí pri 80 % platnosti naraz. Pred H153 poslali obe ten istý obnovovací
    /// token → druhé `refresh_token_reused` → tokeny na karte zmazané, nové párovanie. S H153 (zámok tokenov,
    /// karta znova pod ním) obnovu pošle len jedno, druhé novú dvojicu prevezme z karty: každý obnovovací token na
    /// server raz, tokeny na karte ostanú; riadky `S3: token obnovený (zdroj=server|karta_iny_klient)` bez tokenov.
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá vlákna ani dočasný priečinok")]
    fn h151_dve_vlakna_s3_obnova_tokenu_naraz() {
        use std::sync::{Arc, Mutex};
        let d = docasny("h151");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "http://10.0.0.5:8096").unwrap();
        let stav = Arc::new(Mutex::new(StavH151 {
            obnovovaci: "OBNOVOVACI-TAJNY-151-0".into(),
            ..Default::default()
        }));
        let tokeny = Tokeny {
            pristupovy: jwt_h151(0),
            obnovovaci: "OBNOVOVACI-TAJNY-151-0".into(),
            plati_s: Some(5),
            zariadenie: Some("zar-151".into()),
            druh: Some("Bearer".into()),
            obnova_odoslana: false,
            generacia: 0,
        };
        TokenyNaKarte::nove(m.clone()).uloz(&tokeny).unwrap();
        let spusti = || {
            let st = stav.clone();
            let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
                lyra_s3::Klient::novy(adresa, Box::new(ServerH151(st.clone())), ulozenie)
            });
            let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
            let tx = spusti_vlakno(
                m.clone(),
                Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8)),
                vytvor,
                Box::new(move |s| {
                    let _ = stx.send(s);
                }),
            )
            .unwrap();
            (tx, srx)
        };
        let (a, a_rx) = spusti();
        let (b, b_rx) = spusti();
        a.send(PrikazS3::Domov).unwrap();
        b.send(PrikazS3::Predohrev).unwrap();
        // H117: budenie pri 80 % z 5 s – zbierať záznam oboch, kým sa obe nepokúsili o obnovu (najviac 20 s)
        let pokus = |z: &str| z.starts_with("S3: token obnovený vopred") || z.contains("obnova tokenu");
        let (mut za, mut zb) = (Vec::<String>::new(), Vec::<String>::new());
        let od = Instant::now();
        while od.elapsed() < Duration::from_secs(20)
            && !(za.iter().any(|z| pokus(z)) && zb.iter().any(|z| pokus(z)))
        {
            for (rx, z) in [(&a_rx, &mut za), (&b_rx, &mut zb)] {
                while let Ok(s) = rx.recv_timeout(Duration::from_millis(50)) {
                    if let SpravaS3::Zaznam(t) = s {
                        z.push(t);
                    }
                }
            }
        }
        // riadky zdroja idú hneď za obnovou – ešte chvíľu
        std::thread::sleep(Duration::from_millis(300));
        for (rx, z) in [(&a_rx, &mut za), (&b_rx, &mut zb)] {
            z.extend(rx.try_iter().filter_map(|s| match s {
                SpravaS3::Zaznam(t) => Some(t),
                _ => None,
            }));
        }
        drop((a, b));
        let vsetko: Vec<&String> = za.iter().chain(zb.iter()).collect();
        assert!(
            za.iter().any(|z| pokus(z)) && zb.iter().any(|z| pokus(z)),
            "obe vlákna obnovovali: {vsetko:?}"
        );
        {
            let st = stav.lock().unwrap();
            assert_eq!(
                st.prijate,
                ["OBNOVOVACI-TAJNY-151-0"],
                "obnovovací token na server len raz: {vsetko:?}"
            );
            assert!(!st.odhlasene, "refresh_token_reused – zariadenie odhlásené");
        }
        let na_karte = TokenyNaKarte::nove(m.clone()).nacitaj().unwrap().expect("tokeny na karte ostali");
        assert_eq!(na_karte.obnovovaci, "OBNOVOVACI-TAJNY-151-1");
        assert!(!na_karte.obnova_odoslana);
        let zdroje: Vec<&&String> =
            vsetko.iter().filter(|z| z.starts_with("S3: token obnovený (zdroj=")).collect();
        assert_eq!(zdroje.len(), 2, "{vsetko:?}");
        // H163 (d4): za zdrojom servera trvanie pod zámkom
        assert!(
            zdroje
                .iter()
                .any(|z| z.starts_with("S3: token obnovený (zdroj=server) – pod zámkom ")
                    && z.ends_with(" ms")),
            "{vsetko:?}"
        );
        assert!(
            zdroje.iter().any(|z| z.as_str() == "S3: token obnovený (zdroj=karta_iny_klient)"),
            "{vsetko:?}"
        );
        assert!(!vsetko.iter().any(|z| z.contains("TAJNY") || z.contains("eyJ")), "tokeny nikdy do záznamu");
        let _ = fs::remove_dir_all(&d);
    }

    // ------------------------------------------------------------------ H156 (nálezy H155 – kontrola H153)
    fn tokeny_h155(n: u32) -> Tokeny {
        Tokeny {
            pristupovy: jwt_h151(n),
            obnovovaci: format!("OBNOVOVACI-TAJNY-151-{n}"),
            plati_s: Some(5),
            zariadenie: Some("zar-155".into()),
            druh: Some("Bearer".into()),
            obnova_odoslana: false,
            generacia: 0,
        }
    }

    fn sloty_h155(d: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        (1..=2)
            .map(|i| d.join(format!("{TOKENY}-{i}")))
            .filter(|p| p.exists())
            .map(|p| {
                let b = fs::read(&p).unwrap();
                (p, b)
            })
            .collect()
    }

    fn klient_h155(m: &Priecinok, stav: &std::sync::Arc<std::sync::Mutex<StavH151>>) -> lyra_s3::Klient {
        lyra_s3::Klient::novy(
            "http://10.0.0.5:8096",
            Box::new(ServerH151(stav.clone())),
            Box::new(TokenyNaKarte::nove(m.clone())),
        )
        .unwrap()
    }

    fn stav_h155() -> std::sync::Arc<std::sync::Mutex<StavH151>> {
        std::sync::Arc::new(std::sync::Mutex::new(StavH151 {
            obnovovaci: "OBNOVOVACI-TAJNY-151-0".into(),
            ..Default::default()
        }))
    }

    /// **H155-1 → H156 (D3):** oba sloty tokenov na chvíľu nečitateľné (CRC – poškodenie) počas obnovy → pod zámkom
    /// `Ok(None)`. Pred H156 sa klient „odhlásil v pamäti“ bez otázky na server a ostal tak aj po návrate karty;
    /// teraz obnoví tokenom v pamäti a novú dvojicu uloží – karta sa zahojí (ako pred H153).
    #[test]
    fn h155_prazdne_ulozisko_pri_obnove() {
        let d = docasny("h155-prazdne");
        let m = Priecinok(d.clone());
        let stav = stav_h155();
        TokenyNaKarte::nove(m.clone()).uloz(&tokeny_h155(0)).unwrap();
        let mut k = klient_h155(&m, &stav);
        assert!(k.sparovane().unwrap());
        for (p, b) in sloty_h155(&d) {
            let mut b = b.clone();
            let n = b.len();
            b[n - 1] ^= 0xff;
            fs::write(p, b).unwrap();
        }
        // H163 (nález H159 D1): poškodené ≠ zmazané – oba sloty poškodené = `InvalidData` (zmazané = `Ok(None)`)
        assert_eq!(
            TokenyNaKarte::nove(m.clone()).nacitaj().unwrap_err().kind(),
            io::ErrorKind::InvalidData,
            "oba sloty poškodené = InvalidData"
        );
        let r = k.obnov();
        let prijate = stav.lock().unwrap().prijate.clone();
        let sparovane = k.sparovane().unwrap();
        let na_karte = TokenyNaKarte::nove(m.clone()).nacitaj().unwrap();
        println!(
            "H155-1 obnova pri nečitateľných slotoch: {:?}; obnov na serveri: {}; spárované: {sparovane}; na karte: {}",
            r.as_ref().map_err(druh_chyby),
            prijate.len(),
            na_karte.is_some()
        );
        let _ = fs::remove_dir_all(&d);
        assert!(r.is_ok() && sparovane, "platná dvojica stratená bez otázky na server");
        assert_eq!(prijate, ["OBNOVOVACI-TAJNY-151-0"], "obnova tokenom v pamäti – raz");
        let na_karte = na_karte.expect("karta sa zahojila – nová dvojica uložená");
        assert_eq!(
            (na_karte.obnovovaci.as_str(), na_karte.obnova_odoslana),
            ("OBNOVOVACI-TAJNY-151-1", false)
        );
        assert!(!stav.lock().unwrap().odhlasene);
    }

    /// **H155-2 → H156 (D2):** karta na chvíľu ukáže **staršiu** dvojicu (záložná cesta H76 – `.presunute` na prvom
    /// oddiele, alebo posledné uloženie išlo na iný oddiel). Pred H156 ju klient pod zámkom prevzal (`Ina`) a ďalšia
    /// obnova poslala minutý obnovovací token → `refresh_token_reused` → server odhlásil zariadenie. Teraz sa
    /// prevezme len novšia dvojica (`generacia`, potom `iat`/`exp`) – staršia = obnoviť vlastnou a uložiť.
    #[test]
    fn h155_starsia_dvojica_na_karte() {
        let d = docasny("h155-starsia");
        let m = Priecinok(d.clone());
        let stav = stav_h155();
        TokenyNaKarte::nove(m.clone()).uloz(&tokeny_h155(0)).unwrap();
        let snimka = sloty_h155(&d);
        let mut k = klient_h155(&m, &stav);
        k.obnov().unwrap();
        assert_eq!(k.zdroj_obnovy(), Some(lyra_s3::ZdrojObnovy::Server));
        assert_eq!(TokenyNaKarte::nove(m.clone()).nacitaj().unwrap().unwrap().generacia, 1);
        // karta ukáže staršiu dvojicu 0 (kópia z iného oddielu)
        for (p, _) in sloty_h155(&d) {
            fs::remove_file(p).unwrap();
        }
        for (p, b) in &snimka {
            fs::write(p, b).unwrap();
        }
        let r1 = k.obnov();
        let z1 = k.zdroj_obnovy();
        let r2 = k.obnov();
        let st = stav.lock().unwrap();
        println!(
            "H155-2 prvá obnova so staršou kartou: {:?} zdroj {:?}; druhá: {:?}; server prijal {} obnov, \
             zariadenie odhlásené serverom: {}",
            r1.as_ref().map_err(druh_chyby),
            z1.map(|z| z.text()),
            r2.as_ref().map_err(druh_chyby),
            st.prijate.len(),
            st.odhlasene
        );
        let (odhlasene, prijate) = (st.odhlasene, st.prijate.clone());
        drop(st);
        let na_karte = TokenyNaKarte::nove(m.clone()).nacitaj().unwrap().unwrap();
        let _ = fs::remove_dir_all(&d);
        assert!(!odhlasene, "starší (minutý) obnovovací token z karty prevzatý a poslaný znova");
        assert!(r1.is_ok() && r2.is_ok());
        assert_eq!(z1, Some(lyra_s3::ZdrojObnovy::Server), "staršia dvojica sa neprevezme");
        assert_eq!(prijate, ["OBNOVOVACI-TAJNY-151-0", "OBNOVOVACI-TAJNY-151-1", "OBNOVOVACI-TAJNY-151-2"]);
        assert_eq!((na_karte.obnovovaci.as_str(), na_karte.generacia), ("OBNOVOVACI-TAJNY-151-3", 3));
    }

    /// **H156 (D2):** súbory spred H156 (bez poľa `generacia` – obe 0): novšia dvojica podľa `iat` prístupového tokenu
    /// sa prevezme, staršia nie; novšia so značkou odoslanej obnovy = pád iného klienta → zabudnúť.
    #[test]
    fn h156_porovnanie_veku_bez_generacie() {
        let d = docasny("h156-iat");
        let m = Priecinok(d.clone());
        let stav = stav_h155();
        let mut t0 = tokeny_h155(0);
        // `iat` o 100 s skôr – staršia dvojica
        t0.pristupovy = {
            let iat =
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() - 100;
            let telo = format!(r#"{{"sub":"u1","n":0,"iat":{iat},"exp":{}}}"#, iat + 5);
            format!("{}.{}.p", b64url_h151(br#"{"alg":"HS256"}"#), b64url_h151(telo.as_bytes()))
        };
        let mut t1 = tokeny_h155(1);
        t1.obnovovaci = "OBNOVOVACI-TAJNY-151-0".into();
        // klient má v pamäti novšiu (iat teraz), karta staršiu (iat −100 s) → obnoví vlastnou
        TokenyNaKarte::nove(m.clone()).uloz(&t1).unwrap();
        let mut k = klient_h155(&m, &stav);
        assert!(k.sparovane().unwrap());
        let mut stara = t0.clone();
        stara.obnovovaci = "OBNOVOVACI-STARY".into();
        TokenyNaKarte::nove(m.clone()).uloz(&stara).unwrap();
        k.obnov().unwrap();
        assert_eq!(k.zdroj_obnovy(), Some(lyra_s3::ZdrojObnovy::Server));
        assert_eq!(stav.lock().unwrap().prijate, ["OBNOVOVACI-TAJNY-151-0"]);
        // klient so staršou (iat −100 s) v pamäti, karta novšia bez generácie → prevezme
        let d2 = docasny("h156-iat-2");
        let m2 = Priecinok(d2.clone());
        TokenyNaKarte::nove(m2.clone()).uloz(&t0).unwrap();
        let mut k2 = klient_h155(&m2, &stav);
        assert!(k2.sparovane().unwrap());
        let mut nova = tokeny_h155(7);
        nova.obnovovaci = "OBNOVOVACI-INY-KLIENT".into();
        TokenyNaKarte::nove(m2.clone()).uloz(&nova).unwrap();
        k2.obnov().unwrap();
        assert_eq!(k2.zdroj_obnovy(), Some(lyra_s3::ZdrojObnovy::KartaInyKlient));
        // novšia so značkou = pád iného klienta uprostred obnovy → nič neodíde, zabudnúť
        let d3 = docasny("h156-iat-3");
        let m3 = Priecinok(d3.clone());
        TokenyNaKarte::nove(m3.clone()).uloz(&t0).unwrap();
        let mut k3 = klient_h155(&m3, &stav);
        assert!(k3.sparovane().unwrap());
        nova.obnova_odoslana = true;
        TokenyNaKarte::nove(m3.clone()).uloz(&nova).unwrap();
        assert!(matches!(k3.obnov(), Err(lyra_s3::Chyba::Odhlasene(None))));
        assert_eq!(stav.lock().unwrap().prijate.len(), 1, "nič ďalšie neodišlo");
        for x in [d, d2, d3] {
            let _ = fs::remove_dir_all(&x);
        }
    }

    /// H156: skúšobný server H151 s pomalou obnovou tokenu (obnova „práve beží“).
    struct PomalyH156(ServerH151, Duration);

    impl lyra_s3::Prenos for PomalyH156 {
        fn posli(
            &mut self,
            m: orchidea_siet::http::Metoda,
            url: &orchidea_siet::http::Url,
            p: &[(&str, &str)],
            telo: Option<&[u8]>,
        ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
            if url.cesta.ends_with("/auth/refresh") {
                std::thread::sleep(self.1);
            }
            self.0.posli(m, url, p, telo)
        }
    }

    /// **H156 (nález H155 D4):** koniec procesu Domova uprostred obnovy tokenu. Kým obnova beží, je na karte značka
    /// „obnova odoslaná“ – proces, ktorý by skončil v tejto chvíli (pred H156), ju tam nechá a po štarte treba nové
    /// párovanie. [`zamok_tokenov_pri_konci_na`] počká na dobeh (nová dvojica uložená, bez značky) a zámok drží –
    /// novú obnovu už nikto nezačne.
    #[test]
    fn h156_koniec_procesu_pocka_na_obnovu() {
        let d = docasny("h156-koniec");
        let m = Priecinok(d.clone());
        let stav = stav_h155();
        TokenyNaKarte::nove(m.clone()).uloz(&tokeny_h155(0)).unwrap();
        let cesta = m.zamok_tokenov().unwrap();
        let mut k = lyra_s3::Klient::novy(
            "http://10.0.0.5:8096",
            Box::new(PomalyH156(ServerH151(stav.clone()), Duration::from_millis(400))),
            Box::new(TokenyNaKarte::nove(m.clone())),
        )
        .unwrap();
        let obnova = std::thread::spawn(move || k.obnov().is_ok());
        // obnova beží – na karte značka (koniec procesu teraz = párovanie po štarte)
        let od = Instant::now();
        while !TokenyNaKarte::nove(m.clone()).nacitaj().ok().flatten().is_some_and(|t| t.obnova_odoslana) {
            assert!(od.elapsed() < Duration::from_secs(5), "obnova sa nezačala");
            std::thread::sleep(Duration::from_millis(5));
        }
        let (zamok, riadok) = zamok_tokenov_pri_konci_na(&cesta, Duration::from_secs(2));
        let cakal = od.elapsed();
        // „koniec procesu“: čo ostane na karte
        let na_karte = TokenyNaKarte::nove(m.clone()).nacitaj().unwrap().expect("tokeny na karte");
        let nova_obnova = lyra_s3::tokeny::zamkni_subor(&cesta, Duration::from_millis(100));
        println!(
            "H156 koniec procesu po {} ms: {riadok:?}; značka na karte {}",
            cakal.as_millis(),
            na_karte.obnova_odoslana
        );
        assert!(zamok.as_ref().is_some_and(|z| z.drzi()), "{riadok:?}");
        assert!(!na_karte.obnova_odoslana, "značka na karte – po štarte nové párovanie");
        assert_eq!(na_karte.obnovovaci, "OBNOVOVACI-TAJNY-151-1", "nová dvojica uložená");
        assert!(
            riadok
                .is_some_and(|r| r.starts_with("S3: koniec procesu – obnova tokenu dobehla a uložila sa ("))
        );
        assert_eq!(
            nova_obnova.map(|_| ()).unwrap_err().kind(),
            io::ErrorKind::TimedOut,
            "zámok sa drží – novú obnovu vlákno S3 nezačne"
        );
        assert!(obnova.join().unwrap());
        drop(zamok);
        // nikto nedrží → hneď, bez riadku; cudzí drží dlhšie → riadok o značke
        let (z, r) = zamok_tokenov_pri_konci_na(&cesta, Duration::from_secs(2));
        assert!(z.is_some() && r.is_none(), "{r:?}");
        let (z2, r2) = zamok_tokenov_pri_konci_na(&cesta, Duration::from_millis(100));
        assert!(z2.is_none());
        assert!(r2.is_some_and(|r| r.contains("ešte beží") && r.contains("značka")));
        drop(z);
        let _ = fs::remove_dir_all(&d);
    }

    /// **H156 (nález H155 d1):** obnovu drží iný proces dlhšie ako lehota zámku → v denníku „zámok tokenov (iný
    /// proces)“, nie „karta“ (pred H156 `S3: obnova tokenu vopred zlyhala (karta)` – zámok je v `/run`, nie na karte);
    /// lehota 20 s (bolo 60 s).
    #[test]
    fn h156_druh_chyby_zamku_tokenov() {
        let u = |k: io::ErrorKind| druh_chyby(&lyra_s3::Chyba::Ulozenie(io::Error::new(k, "x")));
        assert_eq!(u(io::ErrorKind::TimedOut), "zámok tokenov (iný proces)");
        assert_eq!(u(io::ErrorKind::PermissionDenied), "karta");
        assert_eq!(lyra_s3::tokeny::CAKANIE_NA_ZAMOK, Duration::from_secs(20));
    }

    /// **H155-3 → H156 (d1):** zámok tokenov drží iný proces dlhšie ako lehota (20 s) → obnova skončí `TimedOut`
    /// („zámok tokenov (iný proces)“), nič sa nepošle, tokeny ostanú (v pamäti aj na karte, bez značky); po uvoľnení
    /// ďalšia obnova prejde. Trvá ~20 s.
    #[test]
    #[ignore = "H155-3 – trvá 20 s (lehota zámku)"]
    fn h155_zamok_timeout_bez_odhlasenia() {
        let d = docasny("h155-timeout");
        let m = Priecinok(d.clone());
        let stav = stav_h155();
        TokenyNaKarte::nove(m.clone()).uloz(&tokeny_h155(0)).unwrap();
        let mut k = klient_h155(&m, &stav);
        assert!(k.sparovane().unwrap());
        let cudzi =
            lyra_s3::tokeny::zamkni_subor(&m.zamok_tokenov().unwrap(), Duration::from_secs(1)).unwrap();
        let od = Instant::now();
        let r = k.obnov();
        let cakal = od.elapsed();
        let prijate = stav.lock().unwrap().prijate.len();
        let sparovane = k.sparovane().unwrap();
        let na_karte = TokenyNaKarte::nove(m.clone()).nacitaj().unwrap();
        drop(cudzi);
        let r2 = k.obnov();
        println!(
            "H155-3 obnova pri cudzom zámku: {:?} po {} ms; obnov na serveri {prijate}; spárované {sparovane}; \
             na karte {} (značka {}); po uvoľnení: {:?}",
            r.as_ref().map_err(druh_chyby),
            cakal.as_millis(),
            na_karte.is_some(),
            na_karte.as_ref().is_some_and(|t| t.obnova_odoslana),
            r2.as_ref().map_err(druh_chyby)
        );
        let _ = fs::remove_dir_all(&d);
        assert_eq!(r.as_ref().map_err(druh_chyby).unwrap_err(), ZAMOK_TOKENOV_INY);
        assert!(cakal >= Duration::from_secs(19) && cakal < Duration::from_secs(25), "{cakal:?}");
        assert!(prijate == 0 && sparovane && na_karte.is_some_and(|t| !t.obnova_odoslana) && r2.is_ok());
    }

    // ------------------------------------------------------------------ H159 (kontrola H156) → H163: trvalé skúšky
    /// H159: „nový server“ – každá požiadavka s tokenom 401; obnova zaznamená prijatý obnovovací token a odmietne.
    struct ServerH159Novy(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

    impl lyra_s3::Prenos for ServerH159Novy {
        fn posli(
            &mut self,
            _: orchidea_siet::http::Metoda,
            url: &orchidea_siet::http::Url,
            _: &[(&str, &str)],
            telo: Option<&[u8]>,
        ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
            let (stav, data): (u16, String) = match url.cesta.as_str() {
                "/api/v1/auth/refresh" => {
                    let j = rozober_json(telo.unwrap_or(&[])).unwrap();
                    let r = j.kluc("refresh_token").and_then(|x| x.text()).unwrap_or_default();
                    self.0.lock().unwrap().push(r);
                    (401, r#"{"status":401,"code":"invalid_refresh_token"}"#.into())
                }
                _ => (401, r#"{"status":401,"code":"invalid_token"}"#.into()),
            };
            Ok(lyra_s3::Odpoved {
                hlavicka: orchidea_siet::http::Hlavicka {
                    stav,
                    dovod: "Unauthorized".into(),
                    polia: vec![("content-type".into(), "application/json".into())],
                },
                telo: Box::new(io::Cursor::new(data.into_bytes())),
            })
        }
    }

    /// **H159-1 → H163 (D1, knižnica):** tokeny zabudnuté mimo klienta (`zabudni` – zmena servera z telefónu/PC, H79)
    /// a klient s tokenmi v pamäti obnovuje → pod zámkom „zmazané“ (`Ok(None)`) → nič nepošle, nič neuloží, zabudne
    /// v pamäti (H156 ich obnovil a uložil späť na kartu).
    #[test]
    fn h159_zabudnute_tokeny_sa_obnovou_vratia() {
        let d = docasny("h159-zabudnute");
        let m = Priecinok(d.clone());
        let stav = stav_h155();
        uloz_adresu_servera(&m, "http://10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone()).uloz(&tokeny_h155(0)).unwrap();
        let mut k = klient_h155(&m, &stav);
        assert!(k.sparovane().unwrap());
        zabudni(&m).unwrap();
        uloz_adresu_servera(&m, "http://10.0.0.9:8096").unwrap();
        assert!(TokenyNaKarte::nove(m.clone()).nacitaj().unwrap().is_none());
        let r = k.obnov();
        let na_karte = TokenyNaKarte::nove(m.clone()).nacitaj().unwrap();
        let prijate = stav.lock().unwrap().prijate.len();
        let dovod = k.dovod_odhlasenia();
        println!(
            "H159-1 obnova po zabudnutí v nastaveniach: {:?}; server prijal {prijate} obnov; tokeny na karte: {}; \
             dôvod {dovod:?}",
            r.as_ref().map_err(druh_chyby),
            if na_karte.is_some() { "znova sú (vzkriesené)" } else { "nie sú" }
        );
        let sparovane = k.sparovane().unwrap();
        let _ = fs::remove_dir_all(&d);
        assert!(na_karte.is_none(), "tokeny zabudnuté v nastaveniach sa obnovou vrátili na kartu");
        assert_eq!(prijate, 0, "obnovovací token po zmazaní odišiel");
        assert!(matches!(r, Err(lyra_s3::Chyba::Odhlasene(None))) && !sparovane);
        assert_eq!(dovod, Some(lyra_s3::DovodOdhlasenia::Zmazane));
        assert!(!lyra_s3::DovodOdhlasenia::Zmazane.text().contains("TAJNY"));
    }

    /// **H159-2 → H163 (D1, vlákno S3):** vlastník zmení adresu S3 z telefónu/PC (`nastavenia_krabicky::zapis` →
    /// `zabudni` + nová adresa, v procese Domova), kým je S3 činné. Budenie H117 najprv overí generáciu adresy →
    /// klient starého servera zanikne → tokeny sa na kartu nevrátia, nový server nedostane nič, stav = nespárované.
    #[test]
    fn h159_zmena_servera_z_telefonu_vzkriesi_tokeny() {
        use std::sync::{Arc, Mutex};
        let d = docasny("h159-vzkriesenie");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "http://10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone()).uloz(&tokeny_h155(0)).unwrap();
        let stav = stav_h155();
        let novy_prijal = Arc::new(Mutex::new(Vec::<String>::new()));
        let novy_ziadosti = Arc::new(Mutex::new(0usize));
        let (st, np, nz) = (stav.clone(), novy_prijal.clone(), novy_ziadosti.clone());
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            if adresa.contains("10.0.0.5") {
                lyra_s3::Klient::novy(adresa, Box::new(ServerH151(st.clone())), ulozenie)
            } else {
                *nz.lock().unwrap() += 1;
                lyra_s3::Klient::novy(adresa, Box::new(ServerH159Novy(np.clone())), ulozenie)
            }
        });
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno(
            m.clone(),
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove().video("h264", 1920, 1080, 8)),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        tx.send(PrikazS3::Domov).unwrap();
        std::thread::sleep(Duration::from_millis(800));
        // obnovy starého servera pred zmenou (domov) sú v poriadku – po zmene už žiadna
        let stary_pred = stav.lock().unwrap().prijate.len();
        // telefón/PC: iný server – staré tokeny a párovanie preč, nová adresa (to isté ako nastavenia_krabicky::zapis)
        zabudni(&m).unwrap();
        uloz_adresu_servera(&m, "http://10.0.0.9:8096").unwrap();
        let hned = TokenyNaKarte::nove(m.clone()).nacitaj().unwrap().is_some();
        // H117: budenie pri 80 % z 5 s
        std::thread::sleep(Duration::from_secs(6));
        let po_budeni = TokenyNaKarte::nove(m.clone()).nacitaj().unwrap();
        // návrat z obrazovky API párovania – ZmenaNastaveni; potom vlastník otvorí S3: stav, domov
        tx.send(PrikazS3::ZmenaNastaveni).unwrap();
        tx.send(PrikazS3::Stav).unwrap();
        tx.send(PrikazS3::Domov).unwrap();
        std::thread::sleep(Duration::from_secs(2));
        drop(tx);
        let mut zaznam = Vec::new();
        let mut stavy = Vec::new();
        while let Ok(s) = srx.recv_timeout(Duration::from_millis(300)) {
            match s {
                SpravaS3::Zaznam(z) => zaznam.push(z),
                SpravaS3::Stav { server, sparovane } => stavy.push((server, sparovane)),
                _ => {}
            }
        }
        let novy = novy_prijal.lock().unwrap().clone();
        let stary = stav.lock().unwrap().prijate.clone();
        println!("H159-2 tokeny na karte hneď po zabudnutí: {hned}; po budení H117: {}", po_budeni.is_some());
        println!(
            "H159-2 starý server prijal obnovy: {} (pred zmenou {stary_pred}); nový server prijal obnovovacie tokeny: \
             {} (klientov nového {})",
            stary.len(),
            novy.len(),
            novy_ziadosti.lock().unwrap()
        );
        println!("H159-2 stavy {stavy:?}");
        println!("H159-2 záznam {zaznam:?}");
        let _ = fs::remove_dir_all(&d);
        assert!(!zaznam.iter().any(|z| z.contains("TAJNY") || z.contains("eyJ")));
        assert!(!hned);
        assert!(po_budeni.is_none(), "tokeny starého servera sa po zmene servera vrátili na kartu");
        assert!(novy.is_empty(), "obnovovací token starého servera poslaný novému serveru");
        assert_eq!(stary.len(), stary_pred, "starý klient po zmene adresy obnovil token");
        assert!(!stavy.is_empty() && stavy.iter().all(|s| *s == (true, false)), "stavy {stavy:?}");
        assert!(zaznam.iter().any(|z| z.contains("adresa servera zmenená mimo S3")));
    }

    /// **H163 (D1, okno pred budením):** obnova starého klienta beží pod zámkom práve vtedy, keď telefón zabúda
    /// tokeny – `zabudni` počká na zámok (obnova dobehne a uloží), potom zmaže; ďalšia obnova toho istého klienta
    /// (ešte s tokenmi v pamäti, napr. tá istá adresa) prečíta „zmazané“ a nič nepošle ani neuloží.
    #[test]
    fn h163_zabudni_pocka_na_obnovu() {
        let d = docasny("h163-zabudni-zamok");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "http://10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone()).uloz(&tokeny_h155(0)).unwrap();
        let stav = stav_h155();
        let mut k = klient_h155(&m, &stav);
        assert!(k.sparovane().unwrap());
        // obnovu (zámok) drží „vlákno S3“ 600 ms
        let zamok = TokenyNaKarte::nove(m.clone()).zamkni().unwrap();
        let m2 = m.clone();
        let od = Instant::now();
        let telefon = std::thread::spawn(move || {
            zabudni(&m2).unwrap();
            od.elapsed()
        });
        std::thread::sleep(Duration::from_millis(600));
        let pocas = TokenyNaKarte::nove(m.clone()).nacitaj().unwrap().is_some();
        drop(zamok);
        let cakal = telefon.join().unwrap();
        let r = k.obnov();
        let prijate = stav.lock().unwrap().prijate.len();
        let na_karte = TokenyNaKarte::nove(m.clone()).nacitaj().unwrap();
        println!(
            "H163 zabudni čakal {} ms; tokeny počas obnovy {pocas}; obnova potom {:?}, na serveri {prijate}",
            cakal.as_millis(),
            r.as_ref().map_err(druh_chyby)
        );
        let _ = fs::remove_dir_all(&d);
        assert!(pocas, "zabudni nemaže pod rukami bežiacej obnovy");
        assert!(cakal >= Duration::from_millis(500), "{cakal:?}");
        assert!(matches!(r, Err(lyra_s3::Chyba::Odhlasene(None))) && prijate == 0 && na_karte.is_none());
    }

    /// **H163 (D1):** zabudnutie mimo vlákna a nové uloženie **tej istej** adresy – klient s tokenmi v pamäti nehlási
    /// „spárované“ (tokeny na karte sú preč) a nič neobnoví.
    #[test]
    fn h163_zabudnute_ta_ista_adresa() {
        let d = docasny("h163-ta-ista");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "http://10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone()).uloz(&tokeny_h155(0)).unwrap();
        let stav = stav_h155();
        let st = stav.clone();
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            lyra_s3::Klient::novy(adresa, Box::new(ServerH151(st.clone())), ulozenie)
        });
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno(
            m.clone(),
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove()),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let stavy = |srx: &std::sync::mpsc::Receiver<SpravaS3>| {
            let mut v = Vec::new();
            while let Ok(s) = srx.recv_timeout(Duration::from_millis(700)) {
                if let SpravaS3::Stav { server, sparovane } = s {
                    v.push((server, sparovane));
                }
            }
            v
        };
        tx.send(PrikazS3::Domov).unwrap();
        tx.send(PrikazS3::Stav).unwrap();
        let pred = stavy(&srx);
        let obnov_pred = stav.lock().unwrap().prijate.len();
        zabudni(&m).unwrap();
        uloz_adresu_servera(&m, "http://10.0.0.5:8096").unwrap();
        tx.send(PrikazS3::ZmenaNastaveni).unwrap();
        let po = stavy(&srx);
        drop(tx);
        let obnov_po = stav.lock().unwrap().prijate.len();
        let na_karte = TokenyNaKarte::nove(m.clone()).nacitaj().unwrap();
        println!("H163 tá istá adresa: stavy pred {pred:?}, po {po:?}; obnov {obnov_pred} → {obnov_po}");
        let _ = fs::remove_dir_all(&d);
        assert_eq!(pred.last(), Some(&(true, true)));
        assert_eq!(po, [(true, false)]);
        assert!(obnov_po == obnov_pred && na_karte.is_none());
    }

    /// **H163 (D1):** zmazanie pri oboch slotoch poškodených zapíše „zmazané“ (nie ostane „poškodené“ – to by
    /// klient pod zámkom obnovil a vzkriesil).
    #[test]
    fn h163_zmazanie_poskodenych_slotov() {
        let d = docasny("h163-zmaz-poskodene");
        let m = Priecinok(d.clone());
        TokenyNaKarte::nove(m.clone()).uloz(&tokeny_h155(0)).unwrap();
        for (p, b) in sloty_h155(&d) {
            let mut b = b.clone();
            let n = b.len();
            b[n - 1] ^= 0xff;
            fs::write(p, b).unwrap();
        }
        let pred = TokenyNaKarte::nove(m.clone()).nacitaj().map_err(|e| e.kind());
        TokenyNaKarte::nove(m.clone()).zmaz().unwrap();
        let po = TokenyNaKarte::nove(m.clone()).nacitaj().map_err(|e| e.kind());
        // bez súborov = nikdy neuložené = `Ok(None)`
        let prazdny = docasny("h163-zmaz-prazdne");
        let nic = TokenyNaKarte::nove(Priecinok(prazdny.clone())).nacitaj().map_err(|e| e.kind());
        let _ = fs::remove_dir_all(&d);
        let _ = fs::remove_dir_all(&prazdny);
        assert_eq!(pred, Err(io::ErrorKind::InvalidData));
        assert_eq!(po, Ok(None));
        assert_eq!(nic, Ok(None));
    }

    /// H159: miesto karty, kde 2. oddiel s tokenmi práve nejde pripojiť (`otvor_tokeny` → ENXIO), ostatné z karty
    /// (adresa servera – záložná cesta H76) ide.
    #[derive(Clone)]
    struct BezDruhehoH159(Priecinok);

    impl MiestoS3 for BezDruhehoH159 {
        fn otvor(&self) -> io::Result<Otvorene> {
            self.0.otvor()
        }
        fn otvor_tokeny(&self) -> io::Result<Otvorene> {
            Err(io::Error::from_raw_os_error(6))
        }
        fn zamok_tokenov(&self) -> Option<PathBuf> {
            self.0.zamok_tokenov()
        }
    }

    /// H159: server pre párovanie – kód hneď, potom „čaká“; zaznamená cesty.
    struct ServerH159Par(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

    impl lyra_s3::Prenos for ServerH159Par {
        fn posli(
            &mut self,
            _: orchidea_siet::http::Metoda,
            url: &orchidea_siet::http::Url,
            _: &[(&str, &str)],
            _: Option<&[u8]>,
        ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
            self.0.lock().unwrap().push(url.cesta.clone());
            let data = match url.cesta.as_str() {
                "/api/v1/auth/pair/start" => r#"{"code":"KOD-159","expires_in":600,"interval":1}"#,
                "/api/v1/auth/pair/poll" => r#"{"status":"pending"}"#,
                _ => "{}",
            };
            Ok(lyra_s3::Odpoved {
                hlavicka: orchidea_siet::http::Hlavicka {
                    stav: 200,
                    dovod: "OK".into(),
                    polia: vec![("content-type".into(), "application/json".into())],
                },
                telo: Box::new(io::Cursor::new(data.as_bytes().to_vec())),
            })
        }
    }

    /// **H159-3 → H163 (D2):** 2. oddiel s tokenmi sa práve nedá pripojiť. Spárovaná krabička (tokeny na karte sú) –
    /// po otvorení S3 **nie** stav „nespárované“ (obrazovka párovania + nový kód), ale `KartaNedostupna` a riadok
    /// o karte (číslo chyby, bez cesty); ani priamy príkaz párovania nový kód nepýta.
    #[test]
    fn h159_druhy_oddiel_nedostupny_ukaze_parovanie() {
        use std::sync::{Arc, Mutex};
        let d = docasny("h159-bez-druheho");
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "http://10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone()).uloz(&tokeny_h155(0)).unwrap();
        let cesty = Arc::new(Mutex::new(Vec::<String>::new()));
        let c = cesty.clone();
        let vytvor: VytvorKlienta = Box::new(move |adresa, _, ulozenie| {
            lyra_s3::Klient::novy(adresa, Box::new(ServerH159Par(c.clone())), ulozenie)
        });
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno(
            BezDruhehoH159(m.clone()),
            Box::new(|_: &BezDruhehoH159| lyra_s3::Schopnosti::nove()),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        tx.send(PrikazS3::Stav).unwrap();
        let mut zaznam = Vec::new();
        let mut stavy = Vec::new();
        let mut karta = 0;
        let mut parovanie = false;
        while let Ok(s) = srx.recv_timeout(Duration::from_millis(1500)) {
            match s {
                SpravaS3::Zaznam(z) => zaznam.push(z),
                SpravaS3::KartaNedostupna => {
                    karta += 1;
                    // relácia s hláškou o karte nový kód nežiada; skúška pošle párovanie aj tak (obrana vo vlákne)
                    if !parovanie {
                        parovanie = true;
                        tx.send(PrikazS3::Parovanie { meno: "TV".into() }).unwrap();
                    }
                }
                SpravaS3::Stav { server, sparovane } => {
                    stavy.push((server, sparovane));
                    // relácia: obrazovka párovania → hneď nový kód (AkciaS3::NovyKod)
                    if server && !sparovane && !parovanie {
                        parovanie = true;
                        tx.send(PrikazS3::Parovanie { meno: "TV".into() }).unwrap();
                    }
                }
                SpravaS3::Parovanie(u) => zaznam.push(format!(
                    "párovanie: {}",
                    if matches!(u, orchidea_tv::s3::UdalostParovania::Kod(..)) {
                        "kód na obrazovke"
                    } else {
                        "iné"
                    }
                )),
                _ => {}
            }
        }
        drop(tx);
        let cesty = cesty.lock().unwrap().clone();
        println!(
            "H159-3 stavy {stavy:?}; karta nedostupná {karta}×; záznam {zaznam:?}; požiadavky {cesty:?}"
        );
        let na_karte = TokenyNaKarte::nove(m.clone()).nacitaj().unwrap().is_some();
        let _ = fs::remove_dir_all(&d);
        assert!(na_karte);
        assert!(
            stavy.iter().all(|s| s.1) || zaznam.iter().any(|z| z.contains("karta") || z.contains("oddiel")),
            "spárovaná krabička s nedostupným 2. oddielom ukáže párovanie bez hlášky o karte"
        );
        assert!(stavy.is_empty() && karta == 2, "stavy {stavy:?}, karta {karta}");
        assert!(!cesty.iter().any(|c| c.contains("/auth/pair")), "nový kód pri nedostupnej karte: {cesty:?}");
        assert!(!zaznam.iter().any(|z| z.contains("kód na obrazovke")));
        assert!(zaznam.iter().any(|z| z.contains("2. oddiel karty") && z.contains("errno 6")), "{zaznam:?}");
        assert!(!zaznam.iter().any(|z| z.contains(d.to_str().unwrap())), "cesta v zázname");
    }

    /// **H163 (D2):** relácia – `KartaNedostupna` ukáže hlášku o karte (obrazovka párovania v stave `Karta`), nič
    /// nežiada (žiadny `PrikazS3::Parovanie`); ďalší stav „spárované“ z nej pokračuje na domov.
    #[test]
    fn h163_relacia_karta_nedostupna() {
        let mut r = RelaciaS3::nova(orchidea_vzhlad::miery::StupnicaTv::REFERENCNA, 1.0).0;
        let v = r.sprava(SpravaS3::KartaNedostupna);
        assert!(v.prikazy.is_empty(), "{:?}", v.prikazy);
        assert_eq!(v.krok, KrokS3::Kresli);
        assert!(matches!(&r.obrazovka, ObrazovkaS3::Parovanie(o)
            if *o.stav() == orchidea_tv::s3::StavObrazovkyParovania::Karta));
        // druhýkrát nič (už ukázané)
        assert_eq!(r.sprava(SpravaS3::KartaNedostupna).krok, KrokS3::Nic);
        // chyba servera hlášku neprepíše
        assert!(r.sprava(SpravaS3::Chyba { operacia: "domov", druh: "karta" }).prikazy.is_empty());
        let v = r.sprava(SpravaS3::Stav { server: true, sparovane: true });
        assert_eq!(v.prikazy, vec![PrikazS3::Profil, PrikazS3::Domov]);
    }

    /// **H159-4 → H163 (d2):** zvyšok dočasného súboru `SuborTokenov` po páde iného procesu (`.novy-<pid>-<n>`,
    /// s tokenmi) sa pri prvom zápise zmaže (pid za `pid_max` 2^22 – na Linuxe isto nežije).
    #[test]
    fn h159_zvysok_docasneho_suboru_tokenov() {
        let d = docasny("h159-novy");
        fs::create_dir_all(&d).unwrap();
        let cesta = d.join("tokeny.json");
        let zvysok = d.join("tokeny.json.novy-999999999-0");
        fs::write(&zvysok, b"{\"refresh_token\":\"STARY\"}").unwrap();
        let mut s = lyra_s3::SuborTokenov::novy(&cesta);
        lyra_s3::UlozenieTokenov::uloz(&mut s, &tokeny_h155(1)).unwrap();
        lyra_s3::UlozenieTokenov::uloz(&mut s, &tokeny_h155(2)).unwrap();
        let ostal = zvysok.exists();
        println!(
            "H159-4 zvyšok po páde iného procesu po dvoch zápisoch: {}",
            if ostal { "ostal" } else { "zmazaný" }
        );
        let _ = fs::remove_dir_all(&d);
        assert!(!ostal, "zvyšok dočasného súboru s tokenmi ostal na disku");
    }

    /// **H163 (d5):** kód problému zo servera ide do záznamu len bezpečný (`[a-z0-9_.-]`, ≤ 48 znakov).
    #[test]
    fn h163_kod_servera_v_zazname() {
        let t = |k: &str| lyra_s3::DovodOdhlasenia::ServerOdmietol(Some(k.into())).text();
        assert!(t("refresh_token_reused").contains("(refresh_token_reused)"));
        assert!(t("http://10.0.0.5/tajne").contains("(iný kód)"));
        assert!(t("Bearer eyJ").contains("(iný kód)"));
        assert!(t(&"a".repeat(49)).contains("(iný kód)"));
        assert!(t("").contains("(iný kód)"));
        assert!(lyra_s3::DovodOdhlasenia::ServerOdmietol(None).text().contains("(bez kódu)"));
    }

    // ------------------------------------------------------------------ H166 (kontrola H163) – súbeh zabudni z telefónu/PC s obnovou
    /// H166: server, ktorý pri obnove (`/auth/refresh`) dá vedieť (`prisla`) a počká na „telefón“ (`hotovo`, najviac
    /// 3 s); potom odpovie ako [`ServerH151`] (nová dvojica).
    struct ServerH166 {
        vnutri: ServerH151,
        prisla: std::sync::mpsc::Sender<()>,
        hotovo: std::sync::mpsc::Receiver<()>,
    }

    impl lyra_s3::Prenos for ServerH166 {
        fn posli(
            &mut self,
            metoda: orchidea_siet::http::Metoda,
            url: &orchidea_siet::http::Url,
            polia: &[(&str, &str)],
            telo: Option<&[u8]>,
        ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
            if url.cesta == "/api/v1/auth/refresh" {
                let _ = self.prisla.send(());
                let _ = self.hotovo.recv_timeout(Duration::from_secs(3));
            }
            lyra_s3::Prenos::posli(&mut self.vnutri, metoda, url, polia, telo)
        }
    }

    /// H166: obnova práve beží (požiadavka na serveri) a „telefón“ (`nastavenia_krabicky::zapis` – iný server)
    /// zabudne tokeny a uloží novú adresu – `cez_miesto` = tak ako v prevádzke cez `nastavenia_krabicky::Miesto`,
    /// inak priamo cez miesto S3. Vráti (tokeny na karte po obnove, ako dlho `zabudni` čakal).
    fn h166_beh(cez_miesto: bool) -> (bool, Duration) {
        let d = docasny(if cez_miesto { "h166-miesto" } else { "h166-priecinok" });
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "http://10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone()).uloz(&tokeny_h155(0)).unwrap();
        let stav = stav_h155();
        let (prisla_tx, prisla_rx) = std::sync::mpsc::channel::<()>();
        let (hotovo_tx, hotovo_rx) = std::sync::mpsc::channel::<()>();
        let mut k = lyra_s3::Klient::novy(
            "http://10.0.0.5:8096",
            Box::new(ServerH166 { vnutri: ServerH151(stav.clone()), prisla: prisla_tx, hotovo: hotovo_rx }),
            Box::new(TokenyNaKarte::nove(m.clone())),
        )
        .unwrap();
        assert!(k.sparovane().unwrap());
        let m2 = m.clone();
        let telefon = std::thread::spawn(move || {
            prisla_rx.recv().unwrap();
            let od = Instant::now();
            if cez_miesto {
                let miesto = crate::nastavenia_krabicky::Miesto(std::sync::Arc::new(m2.clone()));
                zabudni(&miesto).unwrap();
                uloz_adresu_servera(&miesto, "http://10.0.0.9:8096").unwrap();
            } else {
                zabudni(&m2).unwrap();
                uloz_adresu_servera(&m2, "http://10.0.0.9:8096").unwrap();
            }
            let cakal = od.elapsed();
            let _ = hotovo_tx.send(());
            cakal
        });
        let r = k.obnov();
        let cakal = telefon.join().unwrap();
        let na_karte = TokenyNaKarte::nove(m.clone()).nacitaj().unwrap();
        println!(
            "H166 {}: obnova {:?}, zabudni čakal {} ms, server prijal {} obnov, tokeny na karte po obnove: {}",
            if cez_miesto { "cez nastavenia_krabicky::Miesto (prevádzka)" } else { "priamo cez miesto S3" },
            r.as_ref().map_err(druh_chyby),
            cakal.as_millis(),
            stav.lock().unwrap().prijate.len(),
            if na_karte.is_some() { "sú (vzkriesené k novej adrese)" } else { "nie sú" }
        );
        let _ = fs::remove_dir_all(&d);
        (na_karte.is_some(), cakal)
    }

    /// **H166-1:** v prevádzke ide `zabudni` z telefónu/PC cez `nastavenia_krabicky::Miesto`, ktorý
    /// `zamok_tokenov` nepreposiela (predvolené `None`) → nečaká na bežiacu obnovu a obnova potom novú dvojicu
    /// starého servera uloží na kartu k novej adrese (H163 bod 3 v prevádzke neúčinný).
    #[test]
    fn h166_zabudni_z_telefonu_cez_miesto() {
        let (vzkriesene, cakal) = h166_beh(true);
        assert!(!vzkriesene, "tokeny starého servera vzkriesené (zabudni čakal {cakal:?})");
    }

    /// H166: kontrola – priamo cez miesto S3 zabudni počká na obnovu a zmaže až po nej.
    #[test]
    fn h166_zabudni_priamo_so_zamkom() {
        let (vzkriesene, cakal) = h166_beh(false);
        assert!(!vzkriesene && cakal >= Duration::from_millis(500), "{cakal:?}");
    }

    // ------------------------------------------------- H181: zber Náhodného výberu na pozadí (nálezy D1–D4, d3, d15)

    /// Záznam požiadaviek skúšobného servera H181 (čas, cesta s dotazom).
    type ZaznamH181 = std::sync::Arc<std::sync::Mutex<Vec<(Instant, String)>>>;

    /// Skúšobný server knižnice: `titulov` titulov (párne filmy, nepárne seriály), strana podľa `limit` a kurzora
    /// (posun), oneskorenie strany; `chyba` 1 = chyba siete pri `/items`.
    #[derive(Clone)]
    struct ServerH181 {
        log: ZaznamH181,
        titulov: usize,
        oneskorenie_ms: u64,
        chyba: std::sync::Arc<std::sync::atomic::AtomicU32>,
    }

    impl lyra_s3::Prenos for ServerH181 {
        fn posli(
            &mut self,
            _: orchidea_siet::http::Metoda,
            url: &orchidea_siet::http::Url,
            _: &[(&str, &str)],
            _: Option<&[u8]>,
        ) -> Result<lyra_s3::Odpoved, lyra_s3::Chyba> {
            self.log.lock().unwrap().push((Instant::now(), url.cesta.clone()));
            let ok = |telo: String| {
                Ok(lyra_s3::Odpoved {
                    hlavicka: orchidea_siet::http::Hlavicka {
                        stav: 200,
                        dovod: "OK".into(),
                        polia: vec![("content-type".into(), "application/json".into())],
                    },
                    telo: Box::new(io::Cursor::new(telo.into_bytes())),
                })
            };
            if url.cesta == "/api/v1/genres" {
                return ok(r#"[{"name":"Akcia"}]"#.into());
            }
            let Some(q) = url.cesta.strip_prefix("/api/v1/items?") else { return ok("{}".into()) };
            std::thread::sleep(Duration::from_millis(self.oneskorenie_ms));
            if self.chyba.load(std::sync::atomic::Ordering::SeqCst) == 1 {
                return Err(lyra_s3::Chyba::Siet {
                    chyba: orchidea_siet::http::Chyba::Spojenie(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "skúška",
                    )),
                    odoslane: true,
                });
            }
            let par =
                |k: &str| q.split('&').find_map(|p| p.strip_prefix(&format!("{k}=")).map(str::to_string));
            let od: usize = par("cursor").and_then(|c| c.parse().ok()).unwrap_or(0);
            let limit: usize = par("limit").and_then(|c| c.parse().ok()).unwrap_or(50);
            let vsetky: Vec<usize> = (0..self.titulov)
                .filter(|i| match par("kind").as_deref() {
                    Some("movie") => i % 2 == 0,
                    Some("series") => i % 2 == 1,
                    _ => true,
                })
                .collect();
            let strana: Vec<String> = vsetky
                .iter()
                .skip(od)
                .take(limit)
                .map(|i| {
                    let k = if i % 2 == 0 { "movie" } else { "series" };
                    format!(r#"{{"id":"t{i}","kind":"{k}","title":"Titul {i}","available":true}}"#)
                })
                .collect();
            let dalsi =
                if od + limit < vsetky.len() { format!(r#""{}""#, od + limit) } else { "null".into() };
            ok(format!(r#"{{"items":[{}],"next_cursor":{dalsi}}}"#, strana.join(",")))
        }
    }

    type SpravyH181 = std::sync::Arc<std::sync::Mutex<Vec<SpravaS3>>>;

    fn sparuj_h181(meno: &str) -> (Priecinok, PathBuf) {
        let d = docasny(meno);
        let m = Priecinok(d.clone());
        uloz_adresu_servera(&m, "http://10.0.0.5:8096").unwrap();
        TokenyNaKarte::nove(m.clone())
            .uloz(&Tokeny {
                pristupovy: "p".into(),
                obnovovaci: "o".into(),
                plati_s: Some(3600),
                zariadenie: Some("z".into()),
                druh: Some("Bearer".into()),
                obnova_odoslana: false,
                generacia: 0,
            })
            .unwrap();
        (m, d)
    }

    fn vytvor_h181(
        log: &ZaznamH181,
        titulov: usize,
        oneskorenie_ms: u64,
        chyba: &std::sync::Arc<std::sync::atomic::AtomicU32>,
    ) -> VytvorKlienta {
        let (l, c) = (log.clone(), chyba.clone());
        Box::new(move |a, _, ulozenie| {
            let server = ServerH181 { log: l.clone(), titulov, oneskorenie_ms, chyba: c.clone() };
            lyra_s3::Klient::novy(a, Box::new(server), ulozenie)
        })
    }

    /// Vlákno S3 bez slučky (metódy priamo) nad skúšobným serverom H181.
    fn vlakno_h181(
        meno: &str,
        titulov: usize,
    ) -> (VlaknoS3<Priecinok>, ZaznamH181, SpravyH181, std::sync::Arc<std::sync::atomic::AtomicU32>, PathBuf)
    {
        let (m, d) = sparuj_h181(meno);
        let log: ZaznamH181 = Default::default();
        let chyba = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let spravy: SpravyH181 = Default::default();
        let s2 = spravy.clone();
        let v = VlaknoS3::novy(
            m,
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove()),
            vytvor_h181(&log, titulov, 0, &chyba),
            Box::new(move |s| s2.lock().unwrap().push(s)),
            std::sync::Arc::new(|_: &str, _| {}),
            std::sync::Arc::new(|_| {}),
            Box::new(|| None),
            PamatDomovaS3::default(),
            PORADIE_JAZYKOV,
            crate::s3_pamat::PamatKniznicS3::default(),
        );
        (v, log, spravy, chyba, d)
    }

    fn items_h181(l: &ZaznamH181) -> Vec<String> {
        l.lock().unwrap().iter().filter(|x| x.1.starts_with("/api/v1/items?")).map(|x| x.1.clone()).collect()
    }

    fn zaznamy_h181(s: &SpravyH181) -> Vec<String> {
        s.lock()
            .unwrap()
            .iter()
            .filter_map(|x| if let SpravaS3::Zaznam(z) = x { Some(z.clone()) } else { None })
            .collect()
    }

    /// **H181 D1:** zber na pozadí nejde v teple, počas filmu (aj IPTV či LÝRA – Domov bez obrazovky) ani bez pokoja
    /// 2 s po príkaze relácie či klávese; potom menšia strana (100).
    #[test]
    fn h181_d1_zber_len_v_chlade_bez_filmu_a_v_pokoji() {
        let (mut v, log, spravy, _, d) = vlakno_h181("h181-d1", 1000);
        v.nahodne_vopred(&orchidea_tv::s3::FiltreNahodneho::default());
        // teplo: nič na server, riadok do záznamu raz; budenie o minútu
        v.teplo = || true;
        assert!(!v.zber_na_pozadi() && !v.zber_na_pozadi());
        assert_eq!(v.budenie_zberu(), Some(crate::s3_nahodny::TEPLO_ZNOVA));
        let teplo: Vec<String> = zaznamy_h181(&spravy).into_iter().filter(|z| z.contains("teplá")).collect();
        assert_eq!(teplo.len(), 1, "{teplo:?}");
        // film (Domov bez obrazovky): nič a bez budenia (čaká sa na príkaz)
        v.teplo = || false;
        v.hra_film = || true;
        assert!(!v.zber_na_pozadi());
        assert_eq!(v.budenie_zberu(), None);
        // pokoj: príkaz relácie práve teraz → čaká ~5 s; kláves pred 0,5 s → ~4,5 s
        v.hra_film = || false;
        v.posledny_prikaz = Some(Instant::now());
        assert!(!v.zber_na_pozadi());
        let b = v.budenie_zberu().unwrap();
        assert!(b > Duration::from_millis(4500) && b <= Duration::from_secs(5), "{b:?}");
        v.posledny_prikaz = Instant::now().checked_sub(Duration::from_secs(9));
        v.pokoj_klaves = || Some(Duration::from_millis(500));
        let b = v.budenie_zberu().unwrap();
        assert!(b > Duration::from_millis(4000) && b <= Duration::from_millis(4500), "{b:?}");
        assert!(items_h181(&log).is_empty(), "teplo, film ani pohyb – žiadna strana");
        // H190 D6: detail na obrazovke – nič, znova po pokoji
        v.pokoj_klaves = || Some(Duration::from_secs(6));
        v.detail_otvoreny = || true;
        assert!(!v.zber_na_pozadi());
        assert_eq!(v.budenie_zberu(), Some(crate::s3_nahodny::POKOJ_ZBERU));
        v.detail_otvoreny = || false;
        // pokoj ≥ 5 s: krok zberu, strana 100 titulov
        assert!(v.zber_na_pozadi());
        let i = items_h181(&log);
        assert_eq!(i.len(), 1);
        assert!(i[0].contains("limit=100"), "{i:?}");
        assert!(!i[0].contains("sort=title") && !i[0].contains("sort=year"), "D4: zoradenie, ktoré nevidno");
        let _ = fs::remove_dir_all(d);
    }

    /// **H181 D1:** vlákno so slučkou – príkaz používateľa hneď po návrhoch nečaká na stranu zberu (zber začne až
    /// po pokoji 5 s, vlákno sa naň samo zobudí).
    #[test]
    fn h181_d1_prikaz_po_navrhoch_bez_zdrzania() {
        let (m, d) = sparuj_h181("h181-d1-vlakno");
        let log: ZaznamH181 = Default::default();
        let chyba = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let (stx, srx) = std::sync::mpsc::channel::<SpravaS3>();
        let tx = spusti_vlakno(
            m,
            Box::new(|_: &Priecinok| lyra_s3::Schopnosti::nove()),
            vytvor_h181(&log, 3000, 600, &chyba),
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let cakaj = |co: &dyn Fn(&SpravaS3) -> bool| loop {
            let s = srx.recv_timeout(Duration::from_secs(30)).expect("správa vlákna");
            if co(&s) {
                return;
            }
        };
        let f = orchidea_tv::s3::FiltreNahodneho::default();
        tx.send(PrikazS3::NahodneNavrhy { filtre: Box::new(f.clone()), vynechat: Vec::new() }).unwrap();
        cakaj(&|s| matches!(s, SpravaS3::NahodneNavrhy { .. }));
        assert_eq!(items_h181(&log).len(), 1, "prvá strana pri OK");
        // vlastník hneď stlačí – iný príkaz aj ďalšie návrhy (zásobník v RAM) bez čakania na server
        std::thread::sleep(Duration::from_millis(300));
        let t = Instant::now();
        tx.send(PrikazS3::Zanre).unwrap();
        cakaj(&|s| matches!(s, SpravaS3::Zanre(_) | SpravaS3::ZanreChyba));
        tx.send(PrikazS3::NahodneNavrhy { filtre: Box::new(f), vynechat: Vec::new() }).unwrap();
        cakaj(&|s| matches!(s, SpravaS3::NahodneNavrhy { .. }));
        assert!(t.elapsed() < Duration::from_millis(400), "príkazy čakali {:?}", t.elapsed());
        assert_eq!(items_h181(&log).len(), 1, "počas pohybu žiadna strana zberu");
        // pokoj 5 s → vlákno sa zobudí samo a zber pokračuje menšími stranami
        std::thread::sleep(Duration::from_millis(6400));
        let i = items_h181(&log);
        assert!(i.len() >= 2, "{i:?}");
        let pokoj = {
            let l = log.lock().unwrap();
            let zanre = l.iter().find(|x| x.1 == "/api/v1/genres").unwrap().0;
            l.iter().filter(|x| x.1.starts_with("/api/v1/items?")).nth(1).unwrap().0 - zanre
        };
        assert!(pokoj >= Duration::from_millis(4900), "zber pred pokojom: {pokoj:?}");
        assert!(i[1..].iter().all(|x| x.contains("limit=100")), "{i:?}");
        drop(tx);
        let _ = fs::remove_dir_all(d);
    }

    /// **H181 D2:** pri zaškrtávaní sa zbiera len najnovší filter – medzistavy (nedokončené) preč, zásobník návrhov
    /// na obrazovke ostáva; zber na pozadí berie najnovší.
    #[test]
    fn h181_d2_vopred_len_najnovsi() {
        let (mut v, log, _, _, d) = vlakno_h181("h181-d2", 3000);
        let f = orchidea_tv::s3::FiltreNahodneho::z_nastavenia;
        // návrhy na obrazovke: Drama
        v.nahodne_navrhy(&f("v2;g=Drama"), &[]);
        assert_eq!(items_h181(&log).len(), 1);
        // zaškrtávanie (každé = vopred), medzi stlačeniami nie je pokoj → žiadna strana
        for t in ["v2;g=Akcia", "v2;g=Akcia,Horor", "v2;g=Akcia,Horor,Sci-fi"] {
            v.nahodne_vopred(&f(t));
            v.posledny_prikaz = Some(Instant::now());
            assert!(!v.zber_na_pozadi());
        }
        assert_eq!(items_h181(&log).len(), 1, "medzistavy bez strán");
        let kluce: Vec<String> = v.nahodne.zasobniky.iter().map(|z| z.kluc.clone()).collect();
        assert_eq!(kluce, [f("v2;g=Drama").kluc_zasobnika(), f("v2;g=Akcia,Horor,Sci-fi").kluc_zasobnika()]);
        // pokoj → najnovší filter (3 kombinácie – prvé strany všetkých)
        v.posledny_prikaz = None;
        for _ in 0..3 {
            assert!(v.zber_na_pozadi());
        }
        let i = items_h181(&log);
        let zanre: Vec<&str> =
            i[1..].iter().map(|x| x.split("genre=").nth(1).unwrap().split('&').next().unwrap()).collect();
        let mut z = zanre.clone();
        z.sort_unstable();
        assert_eq!(z, ["Akcia", "Horor", "Sci-fi"], "{i:?}");
        let _ = fs::remove_dir_all(d);
    }

    /// **H181 D4:** otvorenie S3 (stav) pripraví zásobník uložených filtrov Náhodného výberu – bez strany (tá až
    /// v pokoji na pozadí).
    #[test]
    fn h181_d4_zasobnik_pri_otvoreni_s3() {
        let (mut v, log, _, _, d) = vlakno_h181("h181-d4", 1000);
        uloz_nastavenie_kniznice(&v.m, "nahodny v2;d=film;g=Akcia\n").unwrap();
        v.stav();
        let kluce: Vec<String> = v.nahodne.zasobniky.iter().map(|z| z.kluc.clone()).collect();
        assert_eq!(
            kluce,
            [orchidea_tv::s3::FiltreNahodneho::z_nastavenia("v2;d=film;g=Akcia").kluc_zasobnika()]
        );
        assert!(items_h181(&log).is_empty(), "pri otvorení nič zo servera");
        assert!(v.zber_na_pozadi());
        assert_eq!(items_h181(&log).len(), 1);
        let _ = fs::remove_dir_all(d);
    }

    /// **H181 d3:** chyba siete – odklad aj pri odpovedi (bez `Retry-After`), po 3 chybách za sebou rastie; úspech ho
    /// vynuluje.
    #[test]
    fn h181_d3_chyba_siete_odklad_rastie() {
        let (mut v, log, spravy, chyba, d) = vlakno_h181("h181-d3", 1000);
        chyba.store(1, std::sync::atomic::Ordering::SeqCst);
        let f = orchidea_tv::s3::FiltreNahodneho::default();
        v.nahodne_navrhy(&f, &[]);
        assert!(v.nahodne.odklad.is_some(), "odklad aj bez Retry-After");
        assert!(!v.zber_na_pozadi(), "počas odkladu nič");
        let mut odklady = Vec::new();
        for _ in 0..5 {
            v.nahodne.odklad = None;
            assert!(v.zber_na_pozadi());
            let o = v.nahodne.odklad.unwrap().saturating_duration_since(Instant::now());
            odklady.push((o.as_millis() as u64 + 500) / 1000);
        }
        assert_eq!(odklady, [5, 5, 10, 20, 40], "chyba pri OK + 5 na pozadí");
        assert_eq!(items_h181(&log).len(), 6);
        assert!(zaznamy_h181(&spravy).iter().any(|z| z.contains("odklad 40 s")));
        chyba.store(0, std::sync::atomic::Ordering::SeqCst);
        v.nahodne.odklad = None;
        assert!(v.zber_na_pozadi());
        assert_eq!(v.nahodne.chyb_za_sebou, 0);
        let _ = fs::remove_dir_all(d);
    }

    /// **H181 d15:** nová adresa servera aj odhlásenie zahodia zásobníky (id a kurzory starého servera).
    #[test]
    fn h181_d15_iny_server_bez_starych_zasobnikov() {
        let (mut v, _, _, _, d) = vlakno_h181("h181-d15", 1000);
        let f = orchidea_tv::s3::FiltreNahodneho::default();
        v.nahodne_navrhy(&f, &[]);
        assert_eq!(v.nahodne.zasobniky.len(), 1);
        uloz_adresu_servera(&v.m, "http://10.0.0.6:8096").unwrap();
        v.over_zmenu_adresy();
        assert!(v.nahodne.zasobniky.is_empty() && v.nahodne.na_obrazovke.is_none());
        v.nahodne_vopred(&f);
        v.prikaz(PrikazS3::Odhlas);
        assert!(v.nahodne.zasobniky.is_empty(), "odhlásenie");
        let _ = fs::remove_dir_all(d);
    }

    /// **H190 D1:** Ponuka na karte (Obľúbené) → jeden stav všade: pamäť detailu a súhrnu, detail otvorený z pamäte,
    /// knižnica pod detailom po zmene v detaile; ďalšia Ponuka pošle opačný stav. D2: Ponuka aj na Domove S3.
    #[test]
    fn h190_oblubene_vsade() {
        use orchidea_tv::Kluc;
        use orchidea_tv::s3::{Oznacenie, PolozkaNavigacie as P, UdalostDomovaS3, UdalostKniznice};
        let oznac = |v: &VysledokS3| {
            v.prikazy.iter().find_map(|p| match p {
                PrikazS3::Oznac { polozka, co: Oznacenie::Oblubene, zapnut, detail: false } => {
                    Some((polozka.clone(), *zapnut))
                }
                _ => None,
            })
        };
        let (mut r, _) = RelaciaS3::nova(stupnica(), 1.0);
        let mut v = VysledokS3::nic();
        r.otvor_z_panela(P::Filmy, &mut v);
        let f = v
            .prikazy
            .iter()
            .find_map(|p| match p {
                PrikazS3::Polozky(f) => Some(f.clone()),
                _ => None,
            })
            .expect("strana Filmov");
        let strana = lyra_s3::typy::rozober_stranu(
            br#"{"items":[{"id":"k1","kind":"movie","title":"K","user_data":{"favorite":false}}],"next_cursor":null}"#,
        )
        .unwrap();
        r.sprava(SpravaS3::Kniznica(UdalostKniznice::Strana(f, Box::new(strana))));
        r.kluc(Kluc::Dole);
        let d = lyra_s3::typy::rozober_detail(
            br#"{"id":"k1","kind":"movie","title":"K","user_data":{"favorite":false}}"#,
        )
        .unwrap();
        r.sprava(SpravaS3::DetailVopred(Box::new(d)));
        assert_eq!(oznac(&r.kluc(Kluc::Ponuka)), Some(("k1".to_string(), true)));
        r.sprava(SpravaS3::Oznacene {
            polozka: "k1".into(),
            co: Oznacenie::Oblubene,
            zapnute: true,
            ok: true,
        });
        {
            let mut p = crate::s3_detail::zamkni(&r.detail_hned.pamat);
            assert_eq!(p.suhrny.najdi("k1").map(|s| s.pouzivatel.oblubene), Some(true));
            assert_eq!(p.detaily.najdi("k1").map(|(_, d)| d.suhrn.pouzivatel.oblubene), Some(true));
        }
        // OK → detail z pamäte (bez servera) ukazuje „v Obľúbených“
        r.kluc(Kluc::Ok);
        let ObrazovkaS3::Detail(det) = &r.obrazovka else { panic!("detail") };
        assert!(det.oblubene());
        // v detaile odobrať → Späť → karta v knižnici má nový stav; Ponuka pošle opačný (pridať)
        r.sprava(SpravaS3::Oznacene {
            polozka: "k1".into(),
            co: Oznacenie::Oblubene,
            zapnute: false,
            ok: true,
        });
        let ObrazovkaS3::Detail(det) = &r.obrazovka else { panic!("detail") };
        assert!(!det.oblubene());
        r.kluc(Kluc::Spat);
        let ObrazovkaS3::Kniznica(kn) = &r.obrazovka else { panic!("knižnica") };
        assert_eq!(kn.zamerany_titul().map(|t| t.pouzivatel.oblubene), Some(false));
        assert_eq!(oznac(&r.kluc(Kluc::Ponuka)), Some(("k1".to_string(), true)));
        // údaje, ktoré prídu neskôr (stará odpoveď), dostanú potvrdený stav
        let mut s = SpravaS3::DetailVopred(Box::new(
            lyra_s3::typy::rozober_detail(
                br#"{"id":"k1","kind":"movie","title":"K","user_data":{"favorite":true}}"#,
            )
            .unwrap(),
        ));
        r.uplatni_oblubene(&mut s);
        let SpravaS3::DetailVopred(d) = s else { unreachable!() };
        assert!(!d.suhrn.pouzivatel.oblubene);
        // Domov S3: Ponuka na karte = Obľúbené (ľavé menu ◀), hlásenie a ★
        let (mut r, _) = RelaciaS3::nova(stupnica(), 1.0);
        let domov = lyra_s3::typy::rozober_domov(
            br#"{"blocks":[{"id":"b1","type":"row","layout":"poster","item_ids":["m1"]}],
                "items":{"m1":{"id":"m1","kind":"movie","title":"A","images":{"poster":"/i/1"}}}}"#,
        )
        .unwrap();
        r.sprava(SpravaS3::Domov(UdalostDomovaS3::Udaje(Box::new(domov))));
        assert_eq!(oznac(&r.kluc(Kluc::Ponuka)), Some(("m1".to_string(), true)));
        assert!(!r.menu.v_menu(), "ľavé menu sa neotvorilo");
        let v = r.sprava(SpravaS3::Oznacene {
            polozka: "m1".into(),
            co: Oznacenie::Oblubene,
            zapnute: true,
            ok: true,
        });
        assert_ne!(v.krok, KrokS3::Nic);
        let ObrazovkaS3::Domov(d) = &r.obrazovka else { panic!("domov") };
        assert_eq!(d.hlasenie(), Some("s3.oblubene.pridane"));
        assert_eq!(d.zamerany_titul().map(|t| t.pouzivatel.oblubene), Some(true));
        r.kluc(Kluc::Vpravo);
        let ObrazovkaS3::Domov(d) = &r.obrazovka else { panic!("domov") };
        assert_eq!(d.hlasenie(), None, "hlásenie do ďalšieho klávesu");
    }
}

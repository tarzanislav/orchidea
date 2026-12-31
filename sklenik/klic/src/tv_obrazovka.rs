//! A8 – domovská obrazovka TV (Domov) na KMS s diaľkovým ovládačom a film zo zdroja (USB kľúč).
//!
//! Samostatný proces `klic --tv` (ako prehrávač – chyba v obrazovke nikdy nezastaví správcu systému, proces 1):
//! - kreslí Domov z balíka `tv` (vlákno C, Mozaika) priamo do obrazového buffra KMS; mierka podľa režimu,
//!   stupnica písma podľa veľkosti televízora z EDID (rozhranie R8);
//! - tlačidlá dostáva od správcu systému (KLÍČ) na štandardnom vstupe – riadky `CEC <kód>` a `KLAVES <kód>`
//!   (KLÍČ číta CEC aj vstupné zariadenia); bez udalosti nič nekreslí (chladný systém) – len raz za minútu hodiny,
//!   prebudenie zarovnané na celú minútu (A8, 4. 12. 2026);
//! - **zhasínanie** (A8, 4. 12. 2026): KLÍČ posiela stav obrazu podľa nečinnosti ako pri stavovej obrazovke
//!   (`OBRAZ zapnuty|cierny|vypnuty` – „zhasne po 3 min“, `zhasni=`, `vypni=`); pri zhasnutom obraze Domov nemá
//!   žiadny časovač a prvé tlačidlo ho len prebudí (nevykoná sa); počas filmu hlási `PREHRAVANIE 1` / `0` – pre
//!   KLÍČ je to činnosť (obraz ani televízor nezhasnú uprostred filmu);
//! - **Zdroje → USB kľúč** pripojí kľúč len na čítanie a prehrá prvý film (LÝRA – obrazovky súborov sú D3);
//!   počas filmu idú tlačidlá prehrávaču (pauza, posun, koniec), potom späť na Domov;
//! - **Vypnúť** pošle správcovi systému riadok `VYPNUT` a obraz hneď vypne; KLÍČ potom urobí to isté ako po
//!   nečinnosti – vypnutý obraz, televízor do pohotovosti cez CEC podľa `cec=` (A8, 4. 12. 2026); prebudí ho
//!   ľubovoľné tlačidlo ovládača (Domov so zameraním na predvolenom prvku). Potvrdenie zatiaľ nie je.
//! - **Počasie** (A14, 4. 12. 2026 – `pocasie_domova.rs`): voľba miesta z okna sa uloží na kartu, vlákno `pocasie`
//!   sa pýta Open-Meteo (HTTPS, súradnice 0,1°) a údaje posiela do toho istého kanála; pri prvom spustení (nič
//!   uložené) sa okno výberu otvorí samo. Miesto ani súradnice nejdú do záznamu.
//! - **Meniny** (A16, R9, 4. 12. 2026): mená dňa z kalendára mien v programe (balík `orchidea-lokalizacia`) podľa
//!   voľby `kalendar_mien=` na karte (`cz`, `sk`, `ziadny`), inak predvolene podľa jazyka; mená sa neprekladajú
//!   (vlastník 5. 12. 2026); nič sa neposiela von.
//! - **Zdroje → Domáca sieť** otvorí server médií S3 (vlákno F, R434 – `s3::RelaciaS3`): sieť beží vo vlákne `s3`,
//!   jeho správy idú do toho istého kanála ako tlačidlá ([`Vstup`]) – slučka sa budí len tlačidlom, správou zo
//!   siete alebo minútou (chladný systém). Tokeny ani adresy servera nejdú na výstup (záznam).
//!
//! - **Nastavenia** (H26, 5. 12. 2026 – obrazovka C `orchidea_tv::nastavenia`, strana KLÍČA `nastavenia_tv.rs`):
//!   Domov → Systém → Nastavenia; jazyk, kalendár mien a veľkosť písma platia hneď, výstup zvuku pri ďalšom
//!   prehrávaní, rozlíšenie sa nastaví hneď a na kartu (`DOMOV/nastavenia`) sa uloží až po potvrdení – bez neho sa
//!   o 15 s vráti pôvodné. Teplota a sieť sa obnovujú len pri otvorených Nastaveniach (raz za 3 s).
//!   H49 (vlastník 6. 12. 16:47): na doske so 4K (`nastavenia_tv::doska_4k`) aj režimy 3840 × 2160 zo zoznamu
//!   konektora a voľba **Ostrosť rozhrania pri 4K** – Úsporná (rozhranie 1920 × 1080 zväčšené rovinou KMS, ak to
//!   ovládač dovolí, inak natívne) alebo Ostrá (natívne 3840 × 2160, mierka 2); platí hneď (nová snímka KMS).
//! - **Doplnky LÝRY** (H31, 6. 12. 2026 – `doplnky_tv.rs`): Nastavenia → Doplnky LÝRY → obrazovky C (prehľad
//!   katalógov, správa doplnkov, zoznam prúdov); sieť a karta (`DOPLNKY/`) vo vlákne `doplnky`, prúd hrá prehrávač
//!   S3 s úlohou bez servera. Adresy doplnkov ani prúdov nejdú do záznamu.
//!   H34 (6. 12. 2026): aj **Domov → Aplikácie → Filmy a seriály** (prehľad, pri prázdnej zbierke správa doplnkov;
//!   Späť a Domov vrátia na Domov). Po prehrávaní titulu so známym identifikátorom (IMDb, TMDb) a dĺžkou z
//!   podrobností hlási pozreté ako VOD IPTV (`pozrete::nahlas` – štart, koniec s percentami).
//! - **Poistka Domova** (H43, 6. 12. 2026): proces TV beží vo vlastnej skupine procesov (aj s prehrávačom). Po
//!   tlačidle Domov (aj podržanom Späť) a po `FILM_VYSLEDOK` sa KLÍČ opýta `ZIJES`; Domov odpovie `ZIJEM`, až keď má
//!   obrazovku a jeho slučka čaká na vstup ([`Potvrdenie`]). Bez odpovede v lehote KLÍČ skupinu ukončí (SIGTERM,
//!   po 2 s SIGKILL, proces v stave D opustí) a Domov spustí znova ([`PoistkaDomova`], [`Ukoncenie`]).
//!   **H343 (21. 12. 2026):** navyše tep – KLÍČ sa raz za 10 s opýta `TEP`, vlákno vstupu odpovie `TEP_ZIJEM caka=…
//!   vek_ms=…`; proces bez odpovede (2 otázky) alebo slučka mimo čakania 90 s sa obnoví tou istou cestou aj bez
//!   tlačidla, tretia obnova za 10 min = riadený reštart krabičky (`strazca_zivota.rs`).
//!
//! - **Aplikácia hybridu** (H37, 6. 12. 2026 – `aplikacia_hybridu.rs`; zlúčenie H48): dlaždica súkromného doplnku
//!   (S2) v poradí LÝRA → Server médií → S2 s menom a ikonou z jeho balíka na karte (vyrovnávacia pamäť
//!   `HYBRID/aplikacia/`, inak balík vo vlákne) – kreslí ju Domov rovnako ako vlastnú dlaždicu servera médií
//!   (`Domov::nastav_dlazdicu`). OK pošle správcovi systému `HYBRID <jazyk>` a Domov skončí – KLÍČ spustí hybrid
//!   a po jeho konci Domov znova (`--po-hybride` = zameranie na dlaždicu). Poistka H43 počas hybridu nebeží (Domov
//!   nebeží – `RiadenieTv` čaká na koniec hybridu). Meno ani ikona nejdú do záznamu.
//!
//! - **Odozva ovládača** (H57, 7. 12. 2026 – vlastník: „pohyb po menu musí byť svižný a rýchly“): čakajúce smerové
//!   klávesy (podržaná šípka) sa vybavia naraz a obrazovka sa nakreslí raz (Domov, okno Počasia, Nastavenia, IPTV,
//!   S3, Doplnky – [`dalsi_smerovy`]); pohyb v ľavom menu S3 aj Doplnkov kreslí len pás menu s podložkami z pamäte
//!   (`pas_menu.rs`); kláves v okne Počasia obnoví z podkladu a prenesie len obdĺžnik okna. Riadok merania
//!   `TV vstup …` má za zátvorkou „zlúčených klávesov N“ a „údaje po N ms“ (obraz čakal na sieť, nie na kreslenie).
//!
//! - **Domov okamžite** (H62, 7. 12. 2026 – vlastník: menu „ako formula 1“): posledný hotový obraz Domova je
//!   v pamäti ([`PamatDomova`]); pri návrate na Domov (zo S3, IPTV, Doplnkov, Nastavení, okna Počasia, po filme –
//!   pamäť prežije zatvorenie obrazovky) ide na obrazovku hneď a dokreslí sa len zmena (hodiny, počasie, zameranie).
//!   Iný režim, mierka, jazyk, téma alebo písmo – obraz sa zahodí. Okno Počasia má podklad z Domova zloženého
//!   z uložených kusov (nie kresleného znova). Po hybride (nový proces) obraz Domova z `/run` (RAM, najviac
//!   1920 × 1080, po prečítaní zmazaný). Riadky `TV návrat (Domov): obraz z pamäte N ms, dokreslenie M ms` a pri
//!   štarte `TV štart Domova: obrazovka K ms, prvý obraz L ms`.
//! - **Plagáty okamžite** (H65, 7. 12. 2026): služba plagátov dostane každý kláves (z karty do RAM vopred len pri
//!   pokoji), prvý obraz Domova (raz po 5 s pokoja úvod S3 a najnovšie plagáty z karty do RAM), otvorenie S3, IPTV
//!   a Doplnkov (ich prvé plagáty = úvod) a či Domov má obrazovku (počas filmu nič vopred) – `crate::plagaty`.
//!
//! - **Obrazovka bez zmeny režimu** (H66, 7. 12. 2026): keď CRTC beží v rovnakom režime (iný proces KLÍČA ho tak
//!   nechal – H38 – alebo ten istý proces po prehrávaní), `Kms::nastav` nastaví len rovinu bez ALLOW_MODESET –
//!   televízor sa znova nesynchronizuje. Riadky `TV obrazovka …`, `TV štart Domova …` a `TV návrat (Domov) … po
//!   hybride` končia `karta N ms · modeset nie · commit M ms` alebo `modeset áno (<dôvod>) · commit M ms`.
//!
//! - **Šetrič – rodinný album** (H89, 8. 12. 2026 – nápad vlastníka 7. 12.; obrazovka C `orchidea_tv::album`,
//!   služba `setric_album.rs`): voľba v Nastaveniach (`PrikazSystemu::Setric` – slot `nastavenia` Domova,
//!   `/api/nastavenia`, `API-TOKENY.TXT`, Zapisovač). Domov povie správcovi systému `SETRIC <min>` (H94) – ten potom
//!   pošle `OBRAZ setric` (H101; predtým `OBRAZ cierny`) po „Zapnúť po“ (`chlad::Zhasinanie::so_setricom`) a Domov
//!   namiesto čierneho obrazu ukáže
//!   fotky z karty (`ORCHIDEA/ALBUM/`); fotka každých N s, hodiny raz za minútu, snímky len počas prelínania, inak
//!   slučka spí. Ľubovoľný kláves šetrič ukončí a nevykoná sa (H70); bez fotiek šetrič Nočná orchidea (H94).
//!
//! - **Šetrič – Nočná orchidea** (H94, 8. 12. 2026; obrazovka C `kreslenie::setric`): predvolený druh šetriča. Domov
//!   povie správcovi `SETRIC <min>` ([`setric_po_min`] – „Zapnúť po“, inak `zhasni=` zo `SKLENIK.TXT`, inak 10 min);
//!   po `OBRAZ setric` nad Domovom ukáže Nočnú orchideu, prekreslí ju raz za minútu (hodiny a posun proti vypáleniu
//!   OLED), inak slučka spí. Kláves šetrič ukončí a nevykoná sa (H70). Obraz sa vypne najskôr 30 min po začiatku
//!   šetriča – to isté pravidlo ako pri albume (`chlad::SETRIC_NAJMENEJ_S`).
//!
//! - **Šetrič len z nečinnosti** (H101, nálezy kontroly 1, 5): `OBRAZ setric` posiela správca len pri „čiernom“ zo
//!   zhasínania pri nečinnosti (`chlad::cierny_je_setric`); `OBRAZ cierny` (ochrana pamäte DDR R164, skúška zvuku
//!   H67, spiaci televízor pri `vypni=0`) vždy zhasne rovinu, aj bežiaci šetrič ukončí.
//! - **Šetrič na každej obrazovke okrem filmu** (H173, vlastník 9. 12. bod 44 – „zhasínanie nesmie predbehnúť
//!   zvolený šetrič“; predtým H101 nad S3, Počasím, IPTV, Doplnkami a Nastaveniami `SETRIC 0` → čierny po `zhasni=`,
//!   3 min): Domov hlási `SETRIC N` stále; nad S3 a oknom Počasia šetrič v slučke Domova, nad Nastaveniami, IPTV,
//!   Doplnkami a API tokenmi [`setric_nad_relaciou`] – kláves vráti tú istú obrazovku. Voľba „Čierna obrazovka“ =
//!   `SETRIC N C` (správca: čierny obraz po N min, nič sa nekreslí); riadok Nastavení „Vyskúšať šetrič“ ho spustí
//!   hneď.
//! - **Jeden spúšťač šetriča** (H191 – krok 1 návrhu H185, viac šetričov): slučka Domova aj [`setric_nad_relaciou`]
//!   spúšťajú šetrič len cez [`spusti_setric`] (druh → [`spustenie_setrica`]), správy albumu cez [`sprava_albumu`]
//!   a spánok cez [`cakanie_setrica`] – nový druh (obrázky zo siete, filmy S3, striedanie) pribudne na jednom mieste.
//! - **H216 – viac šetričov** (vlastník 9. 12., bod 41b–d; 10. 12.): **Filmy zo servera médií** (pozadia z pamäte
//!   plagátov na karte, bez siete – [`crate::setric_filmy`]), **Striedať šetriče** (sada Orchidea · Album · Filmy;
//!   krátky interval – pri každom spustení ďalší, dlhý – podľa obdobia; album len ak sú fotky – [`druh_striedania`])
//!   a „Obrázok každých“ aj **2 h, 6 h, 12 h, 1 deň, 1 týždeň** – obrázok (a pri striedaní aj šetrič) určený
//!   obdobím miestneho času ([`obdobie_setrica`]), zmena na hranici obdobia; služby obrázkových šetričov
//!   v [`SluzbySetrica`].
//!
//! Riadky na štandardnom výstupe idú do záznamu (`TV …`, a pri filme `FILM …` ako pri skúške prehrávania).

use crate::aktualizacia_pouzivatel::rucna::Ziadost;
use crate::chlad::StavObrazu;
use crate::kms::Kms;
use crate::nastavenia_tv as nt;
#[cfg(test)]
use crate::odozva_klavesov::SledovanieOdozvy;
use crate::odozva_klavesov::odozva;
use crate::ovladac::{self, Tlacidlo};
use crate::pocasie_domova::{self as pd, PrikazPocasia, VolbaPocasia};
use crate::sys;
use dlazdica_s2::usb_bez_filmu;
use orchidea_lokalizacia::{KalendarMien, TabulkyMien};
use orchidea_tv::kreslenie::{self, Vzhlad};
use orchidea_tv::nastavenia::{
    DruhSetrica, NastaveniaSetrica, NastaveniaSystemu, OstrostRozhrania, PrikazSystemu, UdajeSystemu,
    UdalostSystemu,
};
use orchidea_tv::udalosti::{Cas, Datum, DruhZdroja, Meniny, Pocasie, TitulDomova};
use orchidea_tv::vzhlad_obdobia::VolbaVzhladu;
use orchidea_tv::{Akcia, Domov, Kluc, PocasieDomova, UdajeDomova, Udalost};
use orchidea_vzhlad::ikony_aplikacii::Aplikacia;
use orchidea_vzhlad::miery::{MeraniaObrazovky, OkrajeTv, StupnicaTv, VelkostPisma, sirka_plochy};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, mpsc};
use std::time::Duration;

// H242 (vlastník 12. 12. 11:07): dlaždica S2 podľa `_domov/S2` a oznam bez aplikácie na karte; obrazovka Stav krabičky
mod dlazdica_s2;
// fronta C (25. 12.): časovač vypnutia, ukazovateľ hlasitosti, predpoveď počasia, Čo je nové – zapojenie do Domova
mod fronta_c;
mod karta_znova; // H489: nastavenia Domova po zaneprázdnenej karte
// H424: LÝRA – Moje médiá (vlastné fotky, videá a hudba z USB, karty a krabičky)
mod lyra_media;
// H318: otázka správcu systému (klon karty) – panel s tlačidlami, odpoveď KLÍČU
mod otazka;
// H429: prenos fotiek, hudby a videí z telefónu alebo PC (server v domácej sieti len kým je okno otvorené)
mod nahlasit; // H477: Nahlásiť problém (obrazovka, stránka pre mobil, uloženie na kľúč)
mod prenos;
mod skratky_domova; // H440: skratky Domova (plagát hneď hrá, číslice = stanice, ponuka vypnutia)
mod spustenie; // H497: proces Domova, budík správcu systému, klávesy s časom stlačenia
mod stav_krabicky;

/// Vstup hlavnej slučky Domova: tlačidlo od správcu systému alebo správa vlákna S3 (R434) – jeden kanál.
/// Kanál drží otvorený aj vlákno S3, preto koniec vstupu od správcu systému je vlastná správa `Koniec`.
enum Vstup {
    /// tlačidlo CEC
    Tlacidlo(Tlacidlo),
    /// kláves vstupného zariadenia (kód Linuxu) – R436: pri písaní adresy servera znak, inak tlačidlo; **H420:** so
    /// stavom modifikátorov pred stlačením (`orchidea_lokalizacia::klavesnica::Modifikatory` – Shift, AltGr, Caps
    /// Lock …), podľa ktorého sa pri písaní kláves preloží na znak zvoleného rozloženia
    Klaves(u16, u8),
    S3(crate::s3::SpravaS3),
    /// I4 (F): správa z vlákna IPTV
    Iptv(crate::iptv::SpravaIptv),
    /// H31 (A): správa z vlákna doplnkov LÝRY
    Doplnky(crate::doplnky_tv::SpravaVlakna),
    /// správca systému zavrel štandardný vstup – koniec Domova
    Koniec,
    /// R437: riadok výstupu prehrávača `klic --prehraj --s3`
    Prehravac(String),
    /// R437: prehrávač zavrel výstup (skončil)
    PrehravacKoniec,
    /// A14 (4. 12. 2026): nové počasie z vlákna `pocasie` (`None` = bez počasia)
    Pocasie(Option<Pocasie>),
    /// **H337:** miesto domácnosti zo zberača sa má použiť ako voľba počasia (miesto a odtlačok zápisu) – rozhodlo
    /// vlákno `domov-zberac` podľa karty; Domov ho pošle vláknu počasia (to ho uloží) a samé otvorené okno zavrie
    PocasieDomacnosti(pd::MiestoPocasia, String),
    /// H489: karta, ktorá bola pri štarte (alebo ukladaní) zaneprázdnená, sa uvoľnila – prečítať a uložiť voľby
    KartaVolna,
    /// A8 (4. 12. 2026): stav obrazu od správcu systému (`OBRAZ …`) – zhasínanie ako pri stavovej obrazovke;
    /// H101: `OBRAZ cierny` vždy zhasne rovinu (aj počas šetriča)
    Obraz(StavObrazu),
    /// **H101 (nález kontroly 1):** `OBRAZ setric` – „čierny“ zo zhasínania pri nečinnosti, smie byť šetrič Domova
    /// (nad Domovom šetrič, inde čierny obraz); `OBRAZ cierny` (ochrana pamäte R164, skúška zvuku H67) šetrič nie
    Setric,
    /// H37: dlaždica aplikácie hybridu po prečítaní balíka vo vlákne (`None` = dlaždica nie je)
    AplikaciaHybridu(Option<crate::aplikacia_hybridu::Dlazdica>),
    /// H68: API tokeny – udalosť servera v domácej sieti alebo výsledok uloženia zadaného ovládačom
    Api(SpravaApi),
    /// H89: šetrič – rodinný album: fotka z vlákna albumu (alebo žiadna na karte)
    Album(crate::setric_album::SpravaAlbumu),
    /// **H162:** meno a ikona dlaždíc S2 a S3 zo zberača (`_domov` na PC) – po štarte z karty, počas behu po riadku
    /// `DOMOV_ZBERAC` od správcu systému
    DomovZberaca(crate::domov_zberaca::Nacitane),
    /// **H225:** zmena výstupu obrazu (riadok `HDMI hotplug` od správcu systému – udalosť jadra DRM)
    Hdmi,
    /// **H318:** otázka správcu systému (`OTAZKA …`, `OTAZKA_ZAVRI …` – celý riadok; klon karty)
    Otazka(String),
    /// **H453:** výsledok ručnej kontroly aktualizácie (`AKTUALIZACIA_VYSLEDOK <slovo>` – slovo) pre Stav krabičky
    Aktualizacia(String),
    /// **Fronta C:** ukazovateľ hlasitosti, časovač vypnutia od správcu systému, kláves vybavený oknom fronty C
    FrontaC(fronta_c::SpravaC),
}

/// H68: správa pre obrazovky API tokenov.
#[derive(Debug)]
enum SpravaApi {
    /// server v domácej sieti (stránka, aplikácia)
    Server(crate::api_tokeny::UdalostServera),
    /// výsledok overenia a uloženia zadaného ovládačom (číslo úlohy – po Späť sa starý výsledok zahodí)
    Ulozene(u64, Result<Vec<crate::api_tokeny::VysledokPola>, Vec<crate::api_tokeny::VysledokPola>>),
    /// **H429:** udalosť servera prenosu z telefónu alebo PC (len čísla)
    Prenos(crate::prenos_z_telefonu::UdalostPrenosu),
    /// **H477:** udalosť stránky Nahlásiť problém v mobile (text a fotka len pre obrazovku – nikdy do denníka)
    Problem(crate::nahlasenie_z_telefonu::UdalostHlasenia),
}

/// A8 (4. 12. 2026): stav obrazu v riadku `OBRAZ <slovo>` medzi správcom systému a Domovom.
pub fn slovo_obrazu(s: StavObrazu) -> &'static str {
    match s {
        StavObrazu::Zapnuty => "zapnuty",
        StavObrazu::Cierny => "cierny",
        StavObrazu::Vypnuty => "vypnuty",
    }
}

/// **H101 (nález kontroly 1):** slovo `OBRAZ setric` – „čierny“, ktorý smie byť šetrič Domova.
const SLOVO_SETRIC: &str = "setric";

/// **H101:** slovo riadku `OBRAZ` od správcu systému – „čierny“ so šetričom (`setric`) je `setric`, inak
/// [`slovo_obrazu`].
fn slovo_pokynu(s: StavObrazu, setric: bool) -> &'static str {
    if setric && s == StavObrazu::Cierny { SLOVO_SETRIC } else { slovo_obrazu(s) }
}

fn obraz_zo_slova(t: &str) -> Option<StavObrazu> {
    [StavObrazu::Zapnuty, StavObrazu::Cierny, StavObrazu::Vypnuty]
        .into_iter()
        .find(|s| slovo_obrazu(*s) == t.trim())
}

/// Čas Unix v ms (hodiny systému, SNTP).
fn teraz_unix_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// A8 (4. 12. 2026): spánok slučky Domova do najbližšej celej minúty hodín (+ 20 ms, aby už platila nová minúta)
/// – hodiny sa posunú presne a slučka sa nebudí častejšie (predtým každých 5 s).
pub fn do_dalsej_minuty(unix_ms: i64) -> Duration {
    Duration::from_millis((60_000 - unix_ms.rem_euclid(60_000) + 20) as u64)
}

/// Kam sa pripojí USB kľúč (len na čítanie).
const USB: &str = "/run/tv-usb";
/// Prípony filmov, ktoré LÝRA otvorí (kontajnery jadra prehrávania R5d).
const FILMY: [&str; 8] = ["mkv", "webm", "mp4", "m4v", "mov", "ts", "m2ts", "mts"];

/// Miestny čas v Česku a na Slovensku (SEČ, letný čas SELČ podľa smernice EÚ 2000/84/ES: od poslednej nedele
/// v marci 1:00 UTC do poslednej nedele v októbri 1:00 UTC). Vráti (dátum, čas) z času Unix v sekundách.
pub fn miestny_cas(unix_s: i64) -> (Datum, Cas) {
    let (r, _, _) = datum_z_dni(unix_s.div_euclid(86_400));
    let posledna_nedela = |mesiac: u32| {
        // deň v týždni 31. dňa (1 = pondelok … 7 = nedeľa), posledná nedeľa = 31 − (dw mod 7)
        let dni = dni_z_datumu(r, mesiac, 31);
        let dw = (dni + 3).rem_euclid(7) + 1;
        dni_z_datumu(r, mesiac, 31 - (dw % 7) as u32) * 86_400 + 3600
    };
    let letny = unix_s >= posledna_nedela(3) && unix_s < posledna_nedela(10);
    let t = unix_s + if letny { 7200 } else { 3600 };
    let dni = t.div_euclid(86_400);
    let (r, m2, d2) = datum_z_dni(dni);
    let sek = t.rem_euclid(86_400);
    let den_v_tyzdni = ((dni + 3).rem_euclid(7) + 1) as u8;
    (
        Datum { rok: r as u16, mesiac: m2 as u8, den: d2 as u8, den_v_tyzdni },
        Cas { hodina: (sek / 3600) as u8, minuta: (sek / 60 % 60) as u8 },
    )
}

/// Dni od 1. 1. 1970 → (rok, mesiac, deň) – gregoriánsky kalendár (algoritmus „days from civil“, H. Hinnant).
fn datum_z_dni(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let r = (yoe + era * 400 + i64::from(m <= 2)) as i32;
    (r, m, d)
}

fn dni_z_datumu(r: i32, m: u32, d: u32) -> i64 {
    let r = i64::from(r) - i64::from(m <= 2);
    let era = r.div_euclid(400);
    let yoe = r.rem_euclid(400);
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Tlačidlo ovládača → kláves Domova (ostatné Domov nepoužíva).
pub fn kluc_domova(t: Tlacidlo) -> Option<Kluc> {
    Some(match t {
        Tlacidlo::Hore => Kluc::Hore,
        Tlacidlo::Dole => Kluc::Dole,
        Tlacidlo::Vlavo => Kluc::Vlavo,
        Tlacidlo::Vpravo => Kluc::Vpravo,
        Tlacidlo::Ok | Tlacidlo::Prehraj | Tlacidlo::PrehrajPauza => Kluc::Ok,
        Tlacidlo::Spat => Kluc::Spat,
        Tlacidlo::Domov => Kluc::Domov,
        Tlacidlo::Ponuka => Kluc::Ponuka,
        // H41: číslica ovládača mimo písania – skok na písmeno ako na klávesnici telefónu (okno Počasia, Nastavenia,
        // Doplnky; IPTV a S3 ju vybavia skôr samé)
        Tlacidlo::Cislo(c) => Kluc::Cislica(c),
        // H41: o stranu (Page Up/Down, CH±) a prvá / posledná položka (Home / End) v zoznamoch a mriežkach
        Tlacidlo::StranaHore => Kluc::StranaHore,
        Tlacidlo::StranaDole => Kluc::StranaDole,
        Tlacidlo::Zaciatok => Kluc::Zaciatok,
        Tlacidlo::Koniec => Kluc::Koniec,
        _ => return None,
    })
}

/// H41: písmeno z USB klávesnice mimo písania (rozloženie US, tabuľka R424) → `Kluc::Znak` – skok na písmeno
/// v zoznamoch (`tv::zoznam`). `ovladac::z_klavesu` písmená nepozná – bez tohto sa zahodili (postreh vlastníka
/// 6. 12. 13:39: skok vo výbere mesta Počasia nefungoval).
///
/// **H420:** písmeno podľa zvoleného rozloženia klávesnice (na slovenskej a českej Z a Y vymenené), len a – z.
fn pismeno_klavesu(kod: u16) -> Option<Kluc> {
    use orchidea_lokalizacia::klavesnica::Symbol;
    let r = orchidea_tv::klavesnica::rozlozenie(orchidea_tv::texty::Jazyk::default());
    match r.klaves(kod)?.zakladny {
        Symbol::Znak(c) if c.is_ascii_lowercase() => Some(Kluc::Znak(c)),
        _ => None,
    }
}

/// Kláves klávesnice alebo IR mimo písania → kláves obrazovky: tlačidlo ovládača, inak písmeno (skok v zozname).
fn kluc_klavesu(kod: u16) -> Option<Kluc> {
    ovladac::z_klavesu(kod).and_then(kluc_domova).or_else(|| pismeno_klavesu(kod))
}

/// H70 (vlastník 7. 12. 21:01 na 02 – pole Hľadať: „na ovládači od TV mi to funguje, ale na ovládači od X96 Späť
/// nefunguje“): kláves vstupného zariadenia pri **písaní textu** → klávesy poľa. Znaky, Backspace (zmaž znak), Enter
/// a šípky z klávesnice ako doteraz (`VstupZnakov::klaves`); číslice ovládača IR (`KEY_NUMERIC_0` … `9`) ako v SMS
/// (ako číslice ovládača TV cez CEC); ostatné tlačidlá ovládača ako mimo písania – Späť (`KEY_BACK`, `KEY_EXIT` –
/// ovládač X96, mapa jadra `rc-x96max` 0x119), OK (`KEY_OK`, `KEY_SELECT`), CH±, Ponuka. Predtým sa tieto kódy pri
/// písaní zahodili (ovládač TV išiel cestou tlačidiel CEC a fungoval). Tlačidlo „Del“ ovládača X96 posiela
/// `KEY_BACKSPACE` – maže znak ako na klávesnici.
///
/// **H420:** znaky z klávesnice podľa zvoleného rozloženia (SK, CZ, EN) a stavu modifikátorov `m` (Shift, AltGr,
/// Caps Lock, mŕtve klávesy) – `VstupZnakov::klaves`.
fn klavesy_pri_pisani(
    znaky: &mut crate::s3::VstupZnakov,
    kod: u16,
    m: u8,
    teraz: std::time::Instant,
) -> Vec<Kluc> {
    // KEY_NUMERIC_0 … KEY_NUMERIC_9 (ovládač IR) – H437: číslica do poľa (T9 robí pole) – pred `klaves`, ktorý zabudne predošlú číslicu (opakované
    // stlačenie do 1 s by inak nedalo ďalší znak); číslice klávesnice (KEY_1 …) sú znaky
    if (0x200..=0x209).contains(&kod)
        && let Some(Tlacidlo::Cislo(c)) = ovladac::z_klavesu(kod)
    {
        return znaky.cislica(c, teraz);
    }
    if let Some(k) = znaky.klaves(kod, m) {
        return k;
    }
    match ovladac::z_klavesu(kod) {
        Some(t) => kluc_domova(t).into_iter().collect(),
        None => Vec::new(),
    }
}

/// H70 (vlastník 7. 12. 21:10 na 02: „tlačidlo Domov funguje iba keď som v ľavom menu … ani na ovládači od TV, ani
/// na ovládači X96“): je vstup tlačidlo **Domov** – CEC Root Menu, `KEY_HOMEPAGE`, kláves Windows, domček ovládača
/// IR (KLÍČ ho z prijímača IR posiela ako `KEY_HOMEPAGE` – `sys::DavkaVstupu`)? Hostiteľ ho vybaví **pred**
/// obrazovkou (relácia IPTV a Doplnkov sa zavrie celá a ide sa na Domov aj z Nastavení; počas filmu film skončí
/// a ide sa na Domov – [`DOMOV_POCAS_FILMU`]).
fn je_domov(x: &Vstup) -> bool {
    match x {
        Vstup::Tlacidlo(t) => *t == Tlacidlo::Domov,
        Vstup::Klaves(kod, _) => ovladac::z_klavesu(*kod) == Some(Tlacidlo::Domov),
        _ => false,
    }
}

/// H70: počas filmu (prehrávač S3, živá stanica IPTV) prišlo tlačidlo Domov – film sa zastaví a po ňom sa relácia
/// (S3, IPTV, Doplnky) zavrie a ide sa na Domov (predtým sa vrátil detail alebo zoznam staníc). Nastaví a vezme
/// len hlavné vlákno Domova.
static DOMOV_POCAS_FILMU: AtomicBool = AtomicBool::new(false);

/// H70: po filme – bolo počas neho stlačené Domov? (raz; ďalší film začína bez neho)
fn domov_po_filme() -> bool {
    DOMOV_POCAS_FILMU.swap(false, Ordering::Relaxed)
}

/// H70: riadok záznamu pre tlačidlo ovládača TV (`CEC <kód>`) – okrem šípok, OK a číslic (tých je veľa a sú známe):
/// kód a čo z neho Domov urobí, napr. „TV vstup (CEC): kód 0x09 → Domov“, „kód 0x0B → Ponuka“, neznámy „→ nič“.
fn popis_kodu_cec(r: &str) -> Option<String> {
    let kod: u8 = r.trim().strip_prefix("CEC ")?.trim().parse().ok()?;
    let t = ovladac::z_cec(kod);
    if matches!(
        t,
        Some(
            Tlacidlo::Hore
                | Tlacidlo::Dole
                | Tlacidlo::Vlavo
                | Tlacidlo::Vpravo
                | Tlacidlo::Ok
                | Tlacidlo::Cislo(_)
        )
    ) {
        return None;
    }
    Some(format!("TV vstup (CEC): kód 0x{kod:02X} → {}", t.map_or("nič".to_string(), |t| format!("{t:?}"))))
}

/// H70: čo urobí tlačidlo počas živej stanice IPTV ([`krok_zivej`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KrokZivej {
    /// číslica – rozpísané číslo stanice
    Cislica(u8),
    /// ďalšia (+1) alebo predošlá (−1) stanica – úloha tomu istému prehrávaču (bez modesetu)
    Stanica(isize),
    /// zastaviť a späť na zoznam staníc
    Zoznam,
    /// zastaviť a na Domov
    Domov,
    /// príkaz prehrávaču (pauza, pokračovať)
    Prehravacu(ovladac::Prikaz),
    /// H80: ďalší (+1) alebo predošlý (−1) jazyk zvuku
    Zvuk(isize),
    /// **H202:** ☰ – prehrávaná stanica do Obľúbených staníc alebo z nich (panel stanice to povie)
    Oblubena,
    /// **H421:** Info – panel stanice (číslo, meno, logo, relácia) znova na chvíľu
    Panel,
    /// **H421:** Predošlá stanica – posledná pozeraná stanica
    PoslednaStanica,
    Nic,
}

/// H70 (vlastník 7. 12. 21:40 na 02: prepínanie staníc počas hrania šlo len ovládačom TV): tlačidlo počas živej
/// stanice – rovnako z ovládača X96 (IR) aj TV (CEC): **▲ = ďalšia stanica, ▼ = predošlá** (aj CH±, Page Up/Down,
/// ⏭ ⏮ – `KEY_NEXT`, `KEY_PREVIOUS` ovládača X96), **OK = zoznam staníc** (predtým pauza – tá ostáva na ⏯ a Pauza),
/// Späť a Stop zoznam staníc, Domov na Domov, číslica = číslo stanice. Posun (◀ ▶ ⏪ ⏩) nie – v živom HLS by čakal
/// na úsek až 60 s (A H47).
///
/// H80: **jazyk zvuku** – tlačidlo výberu zvuku (CEC Sound Select, `KEY_SOUND`, `KEY_LANGUAGE`) a ▶ = ďalší jazyk,
/// ◀ = predošlý. Ovládač X96 (mapa jadra `rc-x96max`) tlačidlo zvuku nemá a ◀ ▶ nechal H70 voľné.
///
/// **H421 (posudok Fable 25. 12., bod 4):** žlté tlačidlo = ďalší jazyk zvuku (ako vo filme Zvuk a titulky), Info =
/// panel stanice, Predošlá stanica = posledná pozeraná stanica. Titulky živá stanica nemá – tlačidlo Titulky, červené,
/// zelené a modré nič. ◀ ▶ ostávajú jazykom zvuku (rozhodne vlastník).
fn krok_zivej(t: Tlacidlo) -> KrokZivej {
    match t {
        Tlacidlo::Zvuk | Tlacidlo::Vpravo | Tlacidlo::Farba(ovladac::Farba::Zlta) => KrokZivej::Zvuk(1),
        Tlacidlo::Info => KrokZivej::Panel,
        Tlacidlo::PredoslaStanica => KrokZivej::PoslednaStanica,
        Tlacidlo::Titulky | Tlacidlo::Farba(_) => KrokZivej::Nic,
        Tlacidlo::Vlavo => KrokZivej::Zvuk(-1),
        Tlacidlo::Cislo(c) => KrokZivej::Cislica(c),
        Tlacidlo::Dalsi | Tlacidlo::Hore | Tlacidlo::StranaHore => KrokZivej::Stanica(1),
        Tlacidlo::Predosly | Tlacidlo::Dole | Tlacidlo::StranaDole => KrokZivej::Stanica(-1),
        Tlacidlo::Ok | Tlacidlo::Spat | Tlacidlo::Stop => KrokZivej::Zoznam,
        Tlacidlo::Domov => KrokZivej::Domov,
        Tlacidlo::Ponuka => KrokZivej::Oblubena,
        t => match ovladac::prikaz_filmu(t) {
            Some(ovladac::Prikaz::Posun(_)) | None => KrokZivej::Nic,
            Some(p) => KrokZivej::Prehravacu(p),
        },
    }
}

/// **H225:** riadok správcu systému – zmena výstupu obrazu (kábel HDMI, iný televízor).
pub const RIADOK_HDMI: &str = "HDMI hotplug";

/// R436: riadok od správcu systému → vstup slučky (kláves ostáva kódom – pri písaní je z neho znak).
fn vstup_z_riadku(r: &str) -> Option<Vstup> {
    match r.trim().split_once(' ')? {
        ("HDMI", "hotplug") => Some(Vstup::Hdmi),
        (crate::aktualizacia_pouzivatel::rucna::RIADOK_VYSLEDOK, s) => {
            Some(Vstup::Aktualizacia(s.trim().into()))
        }
        (crate::otazka::RIADOK_OTAZKY | crate::otazka::RIADOK_ZAVRI, _) => {
            Some(Vstup::Otazka(r.trim().to_string()))
        }
        ("KLAVES", _) => {
            let (kod, m) = klaves_z_riadku(r)?;
            Some(Vstup::Klaves(kod, m))
        }
        ("OBRAZ", s) if s.trim() == SLOVO_SETRIC => Some(Vstup::Setric),
        ("OBRAZ", s) => Some(Vstup::Obraz(obraz_zo_slova(s)?)),
        _ => tlacidlo_z_riadku(r).map(Vstup::Tlacidlo),
    }
}

/// Riadok od správcu systému (`CEC <kód>`, `KLAVES <kód>`, H420 aj `KLAVES <kód> <modifikátory>`) → tlačidlo.
pub fn tlacidlo_z_riadku(r: &str) -> Option<Tlacidlo> {
    let (druh, kod) = r.trim().split_once(' ')?;
    match druh {
        "CEC" => ovladac::z_cec(kod.parse().ok()?),
        "KLAVES" => ovladac::z_klavesu(klaves_z_riadku(r)?.0),
        _ => None,
    }
}

/// **H420:** riadok klávesu pre Domov – `KLAVES <kód>`, s modifikátormi (Shift, AltGr, Caps Lock …, bity
/// `orchidea_lokalizacia::klavesnica::Modifikatory`) `KLAVES <kód> <stav>`.
pub fn riadok_klavesu(kod: u16, modifikatory: u8) -> String {
    if modifikatory == 0 { format!("KLAVES {kod}") } else { format!("KLAVES {kod} {modifikatory}") }
}

/// **H420:** (kód, stav modifikátorov) z riadku `KLAVES <kód> [<stav>]`; bez stavu 0, neplatný stav = chyba.
fn klaves_z_riadku(r: &str) -> Option<(u16, u8)> {
    let mut casti = r.split_whitespace();
    if casti.next()? != "KLAVES" {
        return None;
    }
    let kod = casti.next()?.parse().ok()?;
    let m = match casti.next() {
        Some(m) => m
            .parse::<u8>()
            .ok()
            .filter(|m| m & !orchidea_lokalizacia::klavesnica::Modifikatory::VSETKY == 0)?,
        None => 0,
    };
    casti.next().is_none().then_some((kod, m))
}

/// Filmy v priečinku (bez podpriečinkov), zoradené podľa mena bez ohľadu na veľkosť písmen.
pub fn filmy(priecinok: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(priecinok)
        .into_iter()
        .flatten()
        .flatten()
        .map(|z| z.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| FILMY.contains(&e.to_ascii_lowercase().as_str()))
                && !p.file_name().and_then(|m| m.to_str()).is_some_and(|m| m.starts_with('.'))
        })
        .collect();
    v.sort_by_key(|p| p.file_name().map(|m| m.to_string_lossy().to_lowercase()));
    v
}

/// Oddiely USB kľúčov (`/sys/block/sd*` s `removable` alebo na zbernici USB) – `/dev/sdX1` …, inak celé zariadenie.
fn oddiely_usb() -> Vec<String> {
    let mut v = Vec::new();
    for z in std::fs::read_dir("/sys/block").into_iter().flatten().flatten() {
        let meno = z.file_name().to_string_lossy().to_string();
        if !meno.starts_with("sd") {
            continue;
        }
        let mut oddiely: Vec<String> = std::fs::read_dir(z.path())
            .into_iter()
            .flatten()
            .flatten()
            .map(|o| o.file_name().to_string_lossy().to_string())
            .filter(|o| o.starts_with(&meno))
            .collect();
        oddiely.sort();
        if oddiely.is_empty() {
            oddiely.push(meno);
        }
        v.extend(oddiely.into_iter().map(|o| format!("/dev/{o}")));
    }
    v
}

/// **H327:** voľby pripojenia cudzieho ext4 len na čítanie – `noload` (denník sa nenačíta ani neprehrá, takže sa na
/// disk nič nezapíše; ext4 bez nej pri nečisto odpojenom disku zapisuje aj pri `MS_RDONLY`).
pub(crate) const VOLBY_EXT4_CITANIE: &str = "noload";

/// Pripojí USB kľúč len na čítanie (súborové systémy kľúčov: FAT, exFAT, NTFS, ext4) a vráti filmy na ňom
/// (koreň kľúča a priečinok `Filmy`). Pri ďalšom volaní pripojí znova (kľúč mohol byť vymenený).
fn filmy_na_usb() -> Result<Vec<PathBuf>, String> {
    let _ = sys::odpoj(USB);
    let _ = std::fs::create_dir_all(USB);
    let mut chyby = Vec::new();
    for o in oddiely_usb() {
        // H250: mená súborov v UTF-8 (č, š, ž …) – bez voľby by ntfs3 (CONFIG_NLS_DEFAULT) a vfat
        // (CONFIG_FAT_DEFAULT_IOCHARSET), predvolene iso8859-1, znaky mimo neho nahradili („_“, „?“) → súbor sa nedá
        // otvoriť; ext4 voľbu nemá
        // H327: ext4 s `noload` – bez nej jadro aj pri pripojení „len na čítanie“ prehrá denník (žurnál) a na cudzí
        // disk tým zapíše; s `noload` sa denník nenačíta a na disk sa nezapíše nič
        let utf8 = [
            ("vfat", "utf8"),
            ("exfat", "iocharset=utf8"),
            ("ntfs3", "iocharset=utf8"),
            ("ext4", VOLBY_EXT4_CITANIE),
        ];
        for (typ, volby) in utf8 {
            let priznaky = sys::MS_RDONLY | sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC;
            match sys::pripoj_s_volbami(&o, USB, typ, priznaky, volby) {
                Ok(()) => {
                    let mut f = filmy(Path::new(USB));
                    f.extend(filmy(&Path::new(USB).join("Filmy")));
                    if !f.is_empty() {
                        return Ok(f);
                    }
                    let _ = sys::odpoj(USB);
                    chyby.push(format!("{o}: bez filmov"));
                    break;
                }
                Err(e) if e.raw_os_error() == Some(16) => {
                    chyby.push(format!("{o}: už pripojený (EBUSY)"));
                    break;
                }
                Err(_) => {}
            }
        }
    }
    Err(if chyby.is_empty() { "USB kľúč nenájdený".into() } else { chyby.join("; ") })
}

/// A14: kraje a obce SK a CZ so súradnicami (Wikidata, CC0 – `nastroje/obce_wikidata.py`, `zdroje.json`).
pub(crate) const OBCE: &str = include_str!("../data/obce-sk-cz.tsv");

/// Poradie písmen v abecede (čeština a slovenčina spolu): samostatné písmená č, ř, š, ž, ľ, ĺ, ŕ, ä, ô a „ch“
/// za „h“; samohlásky s dĺžňom a ď, ť, ň, ě, ů sa na prvej úrovni radia ako základné písmeno (ČSN 97 6030,
/// STN 01 0181 – zjednodušene, rovnaké pre oba jazyky).
pub fn kluc_abecedy(t: &str) -> Vec<u16> {
    const PORADIE: &str = "aäbcčdefghijklľmnoôpqrřsštuvwxyzž";
    let mut v = Vec::new();
    let mut z = t.chars().flat_map(char::to_lowercase).peekable();
    while let Some(c) = z.next() {
        let zakladne = match c {
            'á' => 'a',
            'é' | 'ě' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ů' => 'u',
            'ý' => 'y',
            'ď' => 'd',
            'ť' => 't',
            'ň' => 'n',
            'ĺ' => 'l',
            'ŕ' => 'r',
            x => x,
        };
        if zakladne == 'c' && z.peek() == Some(&'h') {
            z.next();
            // „ch“ hneď za „h“
            v.push(PORADIE.chars().position(|p| p == 'h').unwrap_or(0) as u16 * 2 + 1);
            continue;
        }
        v.push(match PORADIE.chars().position(|p| p == zakladne) {
            Some(i) => i as u16 * 2,
            None if c.is_ascii_digit() => 200 + c as u16,
            None => 1000 + (c as u32).min(60_000) as u16,
        });
    }
    v
}

/// Kraje a obce na výber miesta (Domov → Počasie): kraje krajiny jazyka prostredia najprv (čeština → CZ, inak SK
/// najprv), kraje aj obce podľa abecedy.
pub fn kraje_obce(jazyk: orchidea_tv::texty::Jazyk) -> Vec<orchidea_tv::pocasie::KrajObce> {
    kraje_obce_z(OBCE, jazyk)
}

fn kraje_obce_z(data: &str, jazyk: orchidea_tv::texty::Jazyk) -> Vec<orchidea_tv::pocasie::KrajObce> {
    use std::collections::BTreeMap;
    let prva = if jazyk == orchidea_tv::texty::Jazyk::Cs { "CZ" } else { "SK" };
    let mut kraje: BTreeMap<(bool, Vec<u16>, String), Vec<String>> = BTreeMap::new();
    for r in data.lines().filter(|r| !r.starts_with('#')) {
        let mut c = r.split('\t');
        let (Some(krajina), Some(kraj), Some(obec)) = (c.next(), c.next(), c.next()) else { continue };
        kraje
            .entry((krajina != prva, kluc_abecedy(kraj), kraj.to_string()))
            .or_default()
            .push(obec.to_string());
    }
    kraje
        .into_iter()
        .map(|((_, _, kraj), mut obce)| {
            obce.sort_by_cached_key(|o| kluc_abecedy(o));
            orchidea_tv::pocasie::KrajObce { kraj, obce }
        })
        .collect()
}

/// Súradnice obce (šírka, dĺžka; zaokrúhlené na 0,1°) – pre službu počasia až po súhlase používateľa.
pub fn suradnice(kraj: &str, obec: &str) -> Option<(f32, f32)> {
    OBCE.lines().filter(|r| !r.starts_with('#')).find_map(|r| {
        let c: Vec<&str> = r.split('\t').collect();
        (c.len() >= 5 && c[1] == kraj && c[2] == obec)
            .then(|| Some((c[3].parse().ok()?, c[4].parse().ok()?)))?
    })
}

/// A16 (R9, 4. 12. 2026): kalendár mien Domova – nastaví ho `beh` pri štarte z karty (`kalendar_mien=`, inak
/// predvolený podľa jazyka) a H26 po zmene v Nastaveniach; kým nie je nastavený, české prednostne (predvolený jazyk
/// čeština).
static KALENDAR_MIEN: Mutex<Option<KalendarMien>> = Mutex::new(None);

/// H26: potvrdený režim obrazu z Nastavení (uložený na karte) – [`Obrazovka::otvor`] ho použije, ak ho televízor
/// ponúka (aj po filme); inak režim Domova (`kms::vyber_rezim_domov`).
static REZIM_TV: Mutex<Option<nt::UlozenyRezim>> = Mutex::new(None);

/// H49: ostrosť rozhrania pri 4K z Nastavení (uložená na karte) – [`Obrazovka`] podľa nej kreslí rozhranie v 4K
/// režime v 1080p so zväčšením rovinou (Úsporná, predvolené) alebo natívne (Ostrá).
static OSTROST_TV: Mutex<OstrostRozhrania> = Mutex::new(OstrostRozhrania::Usporna);

fn ostrost_tv() -> OstrostRozhrania {
    *OSTROST_TV.lock().unwrap_or_else(|e| e.into_inner())
}

/// H49: zvládne táto doska 4K (`/proc/device-tree/compatible`)?
fn doska_4k() -> bool {
    nt::doska_4k(&std::fs::read("/proc/device-tree/compatible").unwrap_or_default())
}

/// H26: prostredie pre proces prehrávača spustený z Domova – jazyk OSD a karta zvuku z Nastavení.
static PROSTREDIE_PREHRAVACA: Mutex<Vec<(&'static str, String)>> = Mutex::new(Vec::new());

/// **H208:** orezanie obrazu televízorom, ktoré naposledy platilo pre Domov (kalibrácia alebo EDID) – prehrávač ho
/// dostane v premennej `KLIC_OKRAJE_TV` (OSD a titulky v tej istej ploche).
static OKRAJE_OBRAZU: Mutex<OkrajeTv> = Mutex::new(OkrajeTv::ZIADNE);

fn prostredie_prehravaca() -> Vec<(&'static str, String)> {
    let mut p = PROSTREDIE_PREHRAVACA.lock().unwrap_or_else(|e| e.into_inner()).clone();
    p.push((nt::PREMENNA_OKRAJE, OKRAJE_OBRAZU.lock().unwrap_or_else(|e| e.into_inner()).kod()));
    p
}

/// H37 (A, 6. 12. 2026): dlaždica aplikácie hybridného obrazu (S2) – meno a ikona z balíka na karte
/// (`aplikacia_hybridu.rs`); `None` = dlaždica nie je (bez hybridného obrazu alebo balíka).
static APLIKACIA_HYBRIDU: Mutex<Option<crate::aplikacia_hybridu::Dlazdica>> = Mutex::new(None);
/// H37: čítanie balíka `.deb` vo vlákne – zastaví sa pri konci Domova (oddiel karty sa odpojí).
static ZRUSIT_BALIK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static VLAKNO_BALIKA: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);

/// H37: dlaždica aplikácie pri štarte Domova – z vyrovnávacej pamäte na karte hneď; keď nie je platná, balík sa
/// prečíta vo vlákne a výsledok príde ako [`Vstup::AplikaciaHybridu`]. Do záznamu len áno/nie a rozmer ikony.
/// Meno a ikonu dá Domovu [`nastav_dlazdicu_hybridu`] (po vytvorení Domova).
fn aplikacia_hybridu_pri_starte(jazyk: &'static str, odosli: &mpsc::Sender<Vstup>) {
    use crate::aplikacia_hybridu as ah;
    let Some(disk) = crate::s3::disk_karty() else { return };
    let p = ah::pre_domov(&disk, jazyk, false, &ZRUSIT_BALIK);
    println!("TV {}", p.zaznam);
    *APLIKACIA_HYBRIDU.lock().unwrap_or_else(|e| e.into_inner()) = p.dlazdica;
    if p.treba_balik {
        let tx = odosli.clone();
        let v = std::thread::Builder::new().name("aplikacia-hybridu".into()).spawn(move || {
            let p = ah::pre_domov(&disk, jazyk, true, &ZRUSIT_BALIK);
            println!("TV {}", p.zaznam);
            let _ = tx.send(Vstup::AplikaciaHybridu(p.dlazdica));
        });
        *VLAKNO_BALIKA.lock().unwrap_or_else(|e| e.into_inner()) = v.ok();
    }
}

/// H48: meno a ikona dlaždice aplikácie hybridu do Domova – rovnaký mechanizmus ako vlastná dlaždica servera médií
/// (C `Domov::nastav_dlazdicu`: PNG s alfou – H170 cez celú dlaždicu, priehľadné body ukážu pozadie Domova). Bez
/// mena a ikony naše meno a ikona doplnku.
///
/// **H162:** meno a ikona po poliach – zberač (`_domov/S2` na PC) > balík .deb > katalóg Domova.
fn nastav_dlazdicu_hybridu(d: &mut Domov) -> Akcia {
    let a = APLIKACIA_HYBRIDU.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
    let z = DLAZDICE_ZBERACA.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let (meno, ikona) =
        crate::domov_zberaca::zluc(z.as_ref().map(|z| &z.s2), a.meno.as_deref(), a.ikona.as_deref());
    d.nastav_dlazdicu(Aplikacia::Doplnok, meno.as_deref(), ikona.as_deref())
}

/// H48: je na Domove dlaždica aplikácie hybridu (na karte hybridný obraz aj balík)?
fn je_aplikacia_hybridu() -> bool {
    APLIKACIA_HYBRIDU.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// **H162:** dlaždice S2 a S3 zo zberača (`None` = nič – platí karta a balík .deb) a odtlačok balíka, ktorý Domov
/// ukazuje; zámok prevzatia – štart a riadok `DOMOV_ZBERAC` nezapisujú na kartu naraz.
static DLAZDICE_ZBERACA: Mutex<Option<crate::domov_zberaca::DlazdiceZberaca>> = Mutex::new(None);
static ODTLACOK_ZBERACA: Mutex<String> = Mutex::new(String::new());
/// **H206:** odtlačok pravidiel tematických zoznamov S3, ktoré relácia S3 má (samostatne od balíka `_domov`).
static ODTLACOK_TEMATICKYCH: Mutex<String> = Mutex::new(String::new());
/// **H337:** odtlačok miesta domácnosti z `/run`, o ktorom už Domov rozhodol (štart alebo riadok `DOMOV_ZBERAC`).
static ODTLACOK_POLOHY: Mutex<String> = Mutex::new(String::new());
static PREVZATIE_ZBERACA: Mutex<()> = Mutex::new(());
/// **H162:** vlastné meno a ikona servera médií z karty (`S3/APLIKACIA.TXT`, `S3/IKONA.*`) – nižšia prednosť než
/// zberač.
static KARTA_S3: Mutex<Option<crate::s3::DlazdicaKarty>> = Mutex::new(None);

/// **H162:** balík zo zberača vo vlákne (karta sa pripája – nie v hlavnej slučke): pri štarte z karty a `/run`
/// ([`crate::domov_zberaca::pri_starte`]), počas behu z `/run` ([`crate::domov_zberaca::prevezmi`]); výsledok príde
/// ako [`Vstup::DomovZberaca`]. Do záznamu len áno/nie, rozmer ikony a odtlačok.
fn domov_zberaca_vo_vlakne(pri_starte: bool, odosli: mpsc::Sender<Vstup>) {
    use crate::domov_zberaca as dz;
    let _ = std::thread::Builder::new().name("domov-zberac".into()).spawn(move || {
        let _ = sys::nizka_priorita();
        let karta = pd::karta();
        if let Some(k) = karta.as_ref().filter(|_| pri_starte) {
            crate::karta_pripojenie::pockaj_na_kartu(&k.0); // H489
        }
        let _zamok = PREVZATIE_ZBERACA.lock().unwrap_or_else(|e| e.into_inner());
        // H206: pravidlá tematických zoznamov S3 – samostatne od balíka (vlastné sloty na karte, `/run`); relácia S3 ich
        // vezme pri otvorení či otvorení ľavého menu; do denníka len veľkosť, odtlačok a čísla chybných riadkov
        let prijate_t = Path::new(dz::PRIJATE_TEMATICKE);
        let t = if pri_starte {
            dz::tematicke_pri_starte(karta.as_ref(), prijate_t)
        } else {
            let posledny = ODTLACOK_TEMATICKYCH.lock().unwrap_or_else(|e| e.into_inner()).clone();
            dz::prevezmi_tematicke(karta.as_ref(), prijate_t, &posledny)
        };
        if let Some(t) = t {
            for r in &t.riadky {
                println!("TV {r}");
            }
            *ODTLACOK_TEMATICKYCH.lock().unwrap_or_else(|e| e.into_inner()) = t.odtlacok;
            if let Some(r) = crate::s3_tematicke::nastav_zo_zberaca(t.text) {
                println!("TV {r}");
            }
        }
        // H337: nové miesto domácnosti v `/run` (pri štarte rozhodol už štart Domova) – pravidlo podľa voľby a značky
        // na karte; použiť → Domov a vlákno počasia (to ho uloží – počas behu jediný zapisovač voľby)
        if !pri_starte && let Some((md, o)) = dz::poloha_z_pamate(Path::new(dz::PRIJATE_POLOHA)) {
            let nove =
                std::mem::replace(&mut *ODTLACOK_POLOHY.lock().unwrap_or_else(|e| e.into_inner()), o.clone())
                    != o;
            if let (true, Some(k)) = (nove, karta.as_ref()) {
                let (miesto, riadok) = pd::domacnost_pocas_behu(k, &md, &o, OBCE);
                if let Some(r) = riadok {
                    println!("TV {r}");
                }
                if let Some(m) = miesto {
                    let _ = odosli.send(Vstup::PocasieDomacnosti(m, o));
                }
            }
        }
        let prijate = Path::new(dz::PRIJATE);
        let n = if pri_starte {
            Some(dz::pri_starte(karta.as_ref(), prijate))
        } else {
            let posledny = ODTLACOK_ZBERACA.lock().unwrap_or_else(|e| e.into_inner()).clone();
            dz::prevezmi(karta.as_ref(), prijate, &posledny)
        };
        let Some(n) = n else { return };
        for r in &n.riadky {
            println!("TV {r}");
        }
        if n.odtlacok.is_empty() {
            return;
        }
        *ODTLACOK_ZBERACA.lock().unwrap_or_else(|e| e.into_inner()) = n.odtlacok.clone();
        let _ = odosli.send(Vstup::DomovZberaca(n));
    });
}

/// Domov, ktorý má názov a ikonu Kinovne od prvého obrazu, aj keď sa karta ešte neprečítala.
fn novy_domov(u: UdajeDomova, st: StupnicaTv) -> Domov {
    let mut d = Domov::so_stupnicou(u, st);
    let _ = nastav_dlazdicu_s3(&mut d);
    d
}

/// **H162:** dlaždica Kinovne (S3) – meno a ikona po poliach: zberač > karta `S3/…` > názov z katalógu textov a ikona
/// z programu ([`crate::domov_zberaca::IKONA_KINOVNA`]).
fn nastav_dlazdicu_s3(d: &mut Domov) -> Akcia {
    let z = DLAZDICE_ZBERACA.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let k = KARTA_S3.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
    let (meno, ikona) =
        crate::domov_zberaca::zluc(z.as_ref().map(|z| &z.s3), k.meno.as_deref(), k.ikona.as_deref());
    // H238: Nastavenia S3 – riadok „<meno S3> – menu“ s menom z dlaždice (len na obrazovku)
    orchidea_tv::s3::nastav_meno_s3(meno.as_deref());
    let ikona = ikona.as_deref().unwrap_or(crate::domov_zberaca::IKONA_KINOVNA);
    d.nastav_dlazdicu(Aplikacia::MedialnyServer, meno.as_deref(), Some(ikona))
}

/// **H340:** meno dlaždice S3 (zberač > karta `S3/…`) pre riadok Nastavení „Spustiť … hneď po štarte“; `None` = bez
/// vlastného mena (riadok povie „server médií“).
fn meno_dlazdice_s3() -> Option<String> {
    let z = DLAZDICE_ZBERACA.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let k = KARTA_S3.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
    crate::domov_zberaca::zluc(z.as_ref().map(|z| &z.s3), k.meno.as_deref(), k.ikona.as_deref()).0
}

/// **H340 (vlastník 20. 12.):** „Spustiť server médií hneď po štarte“ – len raz za beh krabičky (značka v `/run`), nie
/// po hybride ani po meraní (Domov vtedy štartuje znova) a nie pri otvorenom okne Počasia. Vráti, či S3 otvoriť.
fn s3_po_starte_raz(zapnute: bool, po_navrate: bool, okno: bool, znacka: &Path) -> bool {
    if !zapnute || po_navrate || okno || znacka.exists() {
        return false;
    }
    let _ = std::fs::create_dir_all(znacka.parent().unwrap_or(Path::new("/run")));
    std::fs::write(znacka, b"1").is_ok()
}

/// **H383:** počet dní počasia na Domove z uložených nastavení (3, 5 alebo 7; nič = 3).
fn dni_pocasia(volby: &VolbyTv) -> u8 {
    orchidea_tv::domov::platne_dni_pocasia(
        volby.ulozene.dni_pocasia.unwrap_or(orchidea_tv::domov::DNI_POCASIA[0]),
    )
}

/// **H340:** značka „S3 po štarte už bolo“ (tmpfs – po reštarte krabičky znova).
const ZNACKA_S3_PO_STARTE: &str = "/run/sklenik/s3-po-starte";

/// **H236** (vlastník 12. 12.: „pri návrate z akéhokoľvek podokna kurzor na S3“): zameranie na dlaždicu servera médií
/// S3 – pri štarte Domova a pred návratom z podokna (Nastavenia, S3, Živá TV, Filmy a seriály, šetrič a prebudenie,
/// film z USB, okno Počasia), teda pred kreslením Domova. Bez dlaždice S3 ostáva doterajšie zameranie
/// (`Domov::zamer` → `Akcia::Nic`). Po aplikácii hybridu ostáva H37 (jej dlaždica).
fn zamer_s3(d: &mut Domov) -> Akcia {
    d.zamer(orchidea_tv::PrvokDomova::Aplikacia(Aplikacia::MedialnyServer))
}

/// Kláves na Domove. **H488** (30. 12. 2026): kláves Domov od robota na meranie skončí na dlaždici Kinovne. Pre človeka
/// ide na prvý prvok, a ten je podľa rozloženia LÝRA alebo Počasie; robot s Počasím nerátal a 29. 12. Kinovnu ani raz
/// neotvoril.
pub(crate) fn kluc_domova_tv(d: &mut Domov, k: Kluc, robot: bool) -> Akcia {
    let akcia = d.udalost(Udalost::Kluc(k));
    if !robot || k != Kluc::Domov {
        return akcia;
    }
    match (akcia, zamer_s3(d)) {
        (Akcia::Prekresli(a), Akcia::Prekresli(b)) => Akcia::Prekresli(zjednot(a, b)),
        (a, Akcia::Nic) => a,
        (_, b) => b,
    }
}

/// H37: koniec Domova – čítanie balíka zastaviť a počkať naň (oddiel karty sa odpojí, nič neostane pripojené).
fn zastav_citanie_balika() {
    ZRUSIT_BALIK.store(true, std::sync::atomic::Ordering::Relaxed);
    if let Some(v) = VLAKNO_BALIKA.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = v.join();
    }
}

/// Meniny dňa pre Domov v poradí voľby kalendára (R9): kód krajiny „CZ“, „SK“, mená v pôvodnom tvare. Bez údajov
/// kalendára (súbory len s hlavičkou) prázdne – Domov meniny nezobrazí.
fn meniny_domova(t: &TabulkyMien, datum: Datum, kalendar: KalendarMien) -> Vec<Meniny> {
    t.meniny(datum.mesiac, datum.den, kalendar)
        .into_iter()
        .map(|(krajina, mena)| Meniny {
            krajina: krajina.kod().to_string(),
            mena: mena.into_iter().map(str::to_string).collect(),
        })
        .collect()
}

/// Údaje Domova pre tento okamih: hodiny, meniny (A16), zdroje, aplikácie a posledné počasie z vlákna `pocasie`
/// (pokračovanie doplní A14).
pub(crate) fn udaje(pocasie: PocasieDomova) -> UdajeDomova {
    let (datum, cas) = miestny_cas(teraz_unix_ms().div_euclid(1000));
    let usb = !oddiely_usb().is_empty();
    let kalendar =
        KALENDAR_MIEN.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or(KalendarMien::CeskePrednostne);
    // I4 (F, návrh C #27 7433416118): Živá TV = IPTV (zdroje M3U a Xtream na karte); vlastník 6. 12.: server médií
    // ako aplikácia hneď za LÝROU. **H253 (vlastník 12. 12. skúška 16:22–17:40):** dlaždica „Filmy a seriály“
    // (doplnky LÝRY – pozostatok vývoja, to isté čo S3) z hlavných aplikácií preč, na jej miesto Stav krabičky;
    // v paneli Systém ostáva aj on (ako Nastavenia – hlavné aplikácie sú rýchla cesta, Systém celý zoznam)
    let mut aplikacie = vec![
        Aplikacia::Lyra,
        Aplikacia::MedialnyServer,
        Aplikacia::ZivaTv,
        Aplikacia::StavKrabicky,
        Aplikacia::Nastavenia,
    ];
    // H37: dlaždica aplikácie hybridu (S2); H242: aj keď je S2 len nastavené v `_domov/S2` (bez hybridu na karte);
    // poradie z jediného miesta `ikony_aplikacii::PORADIE_DOMOVA` (H253: LÝRA → S3 → Živá TV → S2 → Web → ostatné)
    // – Domov ho zaistí aj sám (C)
    if dlazdica_s2::je_dlazdica() {
        crate::aplikacia_hybridu::zarad_dlazdicu(&mut aplikacie);
    }
    orchidea_vzhlad::ikony_aplikacii::zorad_pre_domov(&mut aplikacie);
    let (pokracovanie, novinky) = tituly_kinovne();
    // Domáca sieť (S3, R434) sa dá otvoriť vždy – bez siete alebo servera ukáže obrazovka S3 vlastnú chybu
    // (vlastník 3. 12. 22:02 na 05 RPi 400: zdroj bol tlmený, zameranie ho preskočilo – nedal sa otvoriť)
    UdajeDomova {
        cas,
        datum,
        meniny: meniny_domova(&TabulkyMien::VSTAVANE, datum, kalendar),
        // A14 (4. 12. 2026, žiadosť C): Bez · Caka(obec) – miesto zadané, údaje ešte nie · Udaje
        pocasie,
        // H394: rozpozerané a novo pridané z Kinovne (posledný domov S3 v pamäti procesu)
        pokracovanie,
        novinky,
        zdroje: vec![(DruhZdroja::UsbKluc, usb), (DruhZdroja::Karta, false), (DruhZdroja::DomacaSiet, true)],
        aplikacie,
    }
}

/// **H394:** tituly Kinovne pre Domov podľa posledného domova S3 v pamäti procesu – odtlačok obsahu a rady
/// (prepočítajú sa len pri inom odtlačku: obnova domova zo servera, predohrev z karty, film).
static TITULY_KINOVNE: Mutex<Option<TitulyKinovne>> = Mutex::new(None);

/// **H394:** odtlačok obsahu domova S3, rozpozerané a novo pridané tituly.
type TitulyKinovne = (u64, Vec<TitulDomova>, Vec<TitulDomova>);

/// **H394 (vlastník 23. 12. 20:04):** rozpozerané a novo pridané tituly Kinovne pre rady Domova – z posledného domova
/// S3 v pamäti procesu (vlákno S3 ho píše po obnove zo servera a pri predohreve z karty; bez siete ostáva posledný
/// známy – ako Kinovna). Domov v pamäti nie je (S3 nespárované, ešte nenačítané) → prázdne (rady sa nezobrazia).
/// Nič na sieť ani na kartu; pri rovnakom odtlačku len kópia malých zoznamov.
fn tituly_kinovne() -> (Vec<TitulDomova>, Vec<TitulDomova>) {
    let mut c = TITULY_KINOVNE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(odtlacok) = pamat_s3().odtlacok() else {
        *c = None;
        return (Vec::new(), Vec::new());
    };
    if let Some((o, p, n)) = c.as_ref()
        && *o == odtlacok
    {
        return (p.clone(), n.clone());
    }
    let Some(u) = pamat_s3().citaj() else { return (Vec::new(), Vec::new()) };
    let (p, n) = orchidea_tv::s3::tituly_domova_tv(&u.domov);
    // do záznamu len počty (názvy titulov nie)
    println!("TV Domov: rady Kinovne – rozpozerané {}, novo pridané {} (z pamäte S3)", p.len(), n.len());
    *c = Some((u.obsah, p.clone(), n.clone()));
    (p, n)
}

/// **H394:** rady Kinovne na Domove podľa pamäte domova S3 (pri vstupe na Domov, po zatvorení Kinovne, po filme,
/// po obnove domova S3 na pozadí) – zmena = celé prekreslenie (`Akcia::Prekresli`), inak `Akcia::Nic`.
fn obnov_kinovnu(d: &mut Domov) -> Akcia {
    let (p, n) = tituly_kinovne();
    d.nastav_kinovnu(p, n)
}

/// **H394:** chýbajúce plagáty radov Kinovne na Domove – najprv z RAM služby plagátov (hneď, bez siete a karty),
/// ostatné cez vlákno S3 existujúcou službou plagátov (RAM → karta → server; skupina `s3`, keď je Kinovna
/// zatvorená). Bez vlákna S3 sa nič nežiada (skúsi sa pri ďalšej udalosti). Vráti oblasť na prekreslenie (plagáty
/// z RAM). Volá sa pri udalostiach Domova – bez časovača; každý plagát sa žiada raz (`Domov::chybajuce_plagaty`).
fn plagaty_kinovne(
    d: &mut Domov,
    s3_vlakno: &mut Option<mpsc::Sender<crate::s3::PrikazS3>>,
    mierka: f32,
) -> Option<orchidea_tv::navigacia::Obdlznik> {
    let ids = d.chybajuce_plagaty();
    if ids.is_empty() {
        return None;
    }
    vlakno_s3_z_pozadia(s3_vlakno);
    let Some(t) = s3_vlakno.as_ref() else {
        d.zabudni_ziadosti_plagatov();
        return None;
    };
    let u = pamat_s3().citaj()?;
    let sirka = d.sirka_plagatu();
    let mut oblast: Option<orchidea_tv::navigacia::Obdlznik> = None;
    let mut ziadosti = Vec::new();
    for id in ids {
        let Some(z) = orchidea_tv::s3::ziadost_plagatu_domova_tv(&u.domov, &id, sirka) else { continue };
        let cesta = crate::plagaty::kluc_adresy(&z.odkaz);
        let titul = crate::register_titulov::kluc_plagatu_s3(&z.id, &z.odkaz);
        match crate::plagaty::plagat_z_ram(&cesta, titul.as_deref()) {
            Some(p) => {
                // H410: plagát Domova je väčší ako v Kinovni – užší plagát z RAM (napr. z mriežky Kinovne) sa ukáže
                // hneď a vypýta sa aj v šírke Domova (príde neskôr, prekreslí sa len plagát)
                let maly = (p.w as f32) < (sirka * mierka).floor() * 0.9;
                if let Akcia::Prekresli(o) = d.nastav_plagat(&id, p) {
                    oblast = Some(oblast.map_or(o, |a| zjednot(a, o)));
                }
                if maly {
                    ziadosti.push(z);
                }
            }
            None => ziadosti.push(z),
        }
    }
    if !ziadosti.is_empty() {
        println!("TV Domov: plagáty Kinovne – žiadam {} (služba plagátov)", ziadosti.len());
        posli_s3(t, crate::s3::PrikazS3::Obrazky { ziadosti, mierka, predcitanie: Vec::new() });
    }
    oblast
}

/// Obrazovka Domova na KMS.
struct Obrazovka {
    kms: Kms,
    mierka: f32,
    /// H49: doska zvládne 4K – režimy 3840 × 2160 na výber
    doska_4k: bool,
    /// H26: režimy televízora, nastavený režim (poradie v `rezimy`) a EDID (stupnica písma, meno televízora)
    rezimy: Vec<crate::kms::Rezim>,
    rezim: usize,
    edid: Vec<u8>,
    /// H27: statický podklad Domova (pozadie, panely Mozaiky) – pri zmene zamerania sa prekreslí len oblasť;
    /// H62: aj posledný hotový obraz Domova (návrat na Domov bez celého kreslenia)
    pamat: PamatDomova,
    /// H62: pamäť Domova prevzatá po prehrávaní (obrazovka zatvorená a otvorená znova) – do riadku merania návratu
    po_prehravani: bool,
    /// H27: v obrazovom buffri je Domov z `pamat` (inak – iná obrazovka, nový režim – obraz z pamäte, ak platí, alebo
    /// celé kreslenie)
    domov_na_obrazovke: bool,
    /// H27: obrazovka pre riadok merania odozvy (Domov, Nastavenia, Počasie, IPTV, S3 …)
    meno: &'static str,
    /// H27: podklad okna Počasia (Domov pod clonou, tieň, plocha okna) – pri klávese v okne sa kreslí len obsah
    podklad_pocasia: Option<Vec<u32>>,
    /// H57: plátno okna Počasia z posledného kreslenia (mimo okna = podklad) – pri klávese sa z podkladu obnoví a na
    /// obrazovku prenesie len obdĺžnik okna (bez novej pamäte 8 MB a kópie celej obrazovky pri každom klávese)
    platno_pocasia: Option<orchidea_vzhlad::kreslic::Kreslic>,
    /// H36: posun obrazovky a riadok (y) zameraného prvku pri poslednom kreslení Domova – druh pohybu v meraní
    posledny_domov: Option<(f32, f32)>,
    /// počet prenosov do obrazového buffra (odložené kreslenie plagátov S3 vie, či sa medzitým kreslilo)
    prenosov: u64,
    /// H43: Domov má obrazovku (živé potvrdenie pre poistku správcu systému – [`Potvrdenie`])
    _ziva: ZivaObrazovka,
    /// H66: meranie otvorenia – „karta N ms · modeset áno (dôvod)|nie · commit M ms“ (riadky `TV obrazovka`,
    /// `TV štart Domova`)
    otvorenie: String,
    /// H70: stav roviny obrazu (zapnutý, čierny, vypnutý) – jedno miesto pre Domov aj obrazovky nad ním (S3, IPTV,
    /// Doplnky, Nastavenia); podľa neho [`krok_obrazu`] rozhodne, či kláves len prebudí. Nová obrazovka svieti.
    stav_obrazu: StavObrazu,
    /// **H89:** šetrič – rodinný album ukazuje fotky: rovina svieti, ale pre slučky je obraz „čierny“ (kláves len
    /// prebudí, Domov sa nekreslí) – do buffra ide len šetrič ([`Obrazovka::prenes_setric`])
    setric: bool,
    /// **H145:** šetrič na menšej rovine (960 × 540 RGB565 zväčšený obvodom obrazu – `setric_rovina.rs`) od začiatku
    /// šetriča po návrat roviny na buffer Domova (zapnutie, čierny alebo vypnutý obraz)
    setric_rovina: Option<crate::setric_rovina::RovinaSetrica>,
    /// **H130:** šírka plochy obrazoviek v bodoch podľa pomeru strán rozhrania (`miery::sirka_plochy`: 16 : 9 =
    /// 1920, 21 : 9 = 2560 až 2592) – dostanú ju obrazovky v stupnici ([`Obrazovka::stupnica`])
    plocha: f32,
    /// **H130:** obrazovka užšia ako snímka (na ploche 21 : 9 obrazovky bez širokého rozloženia – Domov, detail,
    /// Nastavenia …, 1920 bodov) leží v strede: posun v obrazových bodoch od posledného celého prenosu
    /// ([`Obrazovka::prenes_cele`]); výrezy a obdĺžniky tej istej obrazovky sa posunú rovnako. Pri 16 : 9 vždy 0.
    posun_x: usize,
}

/// H70 (vlastník 7. 12. 20:48: „stlačenie klávesu je PREBUDENIE, ale po prebudení už majú klávesy presné svoje
/// funkcie“): čo urobiť so vstupom pri stave obrazu `obraz` – spoločné pre všetky slučky obrazoviek.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KrokObrazu {
    /// vstup spracovať ako doteraz (obraz svieti, alebo to nie je kláves ani stav obrazu)
    Spracuj,
    /// **akýkoľvek** kláves (šípka, číslica, OK, farebné, Domov, Späť, kláves klávesnice) pri čiernom alebo vypnutom
    /// obraze, alebo `OBRAZ zapnuty` od správcu systému pri zhasnutom: nakresliť terajšiu obrazovku a zapnúť – kláves
    /// sa **nevykoná**
    Prebud,
    /// `OBRAZ cierny|vypnuty`: zhasnúť (H101: aj bežiaci šetrič končí)
    Zhasni(StavObrazu),
    /// **H101:** `OBRAZ setric`: nad Domovom šetrič, inde čierny obraz ([`KrokObrazu::stav_zhasnutia`])
    Setric,
    /// stav obrazu, ktorý už platí – nič
    Nic,
}

impl KrokObrazu {
    /// **H101:** stav roviny pri zhasnutí obrazovky s vlastnou slučkou – `OBRAZ setric` je čierny obraz (H173: šetrič
    /// tam spúšťa [`setric_nad_relaciou`], toto platí pre `OBRAZ cierny|vypnuty`).
    fn stav_zhasnutia(self) -> StavObrazu {
        if let KrokObrazu::Zhasni(s) = self { s } else { StavObrazu::Cierny }
    }
}

/// **H89, H94:** stav obrazu pre slučky – počas šetriča (album, Nočná orchidea) „čierny“, hoci rovina svieti so
/// šetričom: kláves len prebudí a nevykoná sa (H70), Domov sa pod šetričom nekreslí.
fn obraz_slucky(setric: bool, stav: StavObrazu) -> StavObrazu {
    if setric { StavObrazu::Cierny } else { stav }
}

/// H70: krok pre vstup `x` pri stave roviny `obraz` ([`KrokObrazu`]). Stav drží obrazovka (nie slučka) – predtým
/// mal Domov vlastnú premennú a po odchode z IPTV či Doplnkov klávesom pri zhasnutom obraze si myslel, že svieti:
/// `OBRAZ zapnuty` od správcu systému potom ignoroval a obraz ostal čierny.
///
/// **H101 (nález kontroly 1):** `setric` – beží šetrič (rovina svieti so šetričom, pre slučky „čierny“ –
/// [`obraz_slucky`]). `OBRAZ setric` pri ňom nič; `OBRAZ cierny` ho ukončí a zhasne rovinu (predtým „nič“ – horúca
/// pamäť DDR, R164, tak šetrič nezastavila). `OBRAZ setric` pri čiernej alebo vypnutej rovine šetrič spustí (ako
/// predtým `OBRAZ cierny` po `vypnuty` – televízor sa zobudil, H94).
fn krok_obrazu(obraz: StavObrazu, setric: bool, x: &Vstup) -> KrokObrazu {
    let pre_slucky = obraz_slucky(setric, obraz);
    match x {
        Vstup::Tlacidlo(_) | Vstup::Klaves(..) if pre_slucky != StavObrazu::Zapnuty => KrokObrazu::Prebud,
        Vstup::Obraz(StavObrazu::Zapnuty) if pre_slucky == StavObrazu::Zapnuty => KrokObrazu::Nic,
        Vstup::Obraz(StavObrazu::Zapnuty) => KrokObrazu::Prebud,
        Vstup::Obraz(s) if !setric && *s == obraz => KrokObrazu::Nic,
        Vstup::Obraz(s) => KrokObrazu::Zhasni(*s),
        Vstup::Setric if setric => KrokObrazu::Nic,
        Vstup::Setric => KrokObrazu::Setric,
        _ => KrokObrazu::Spracuj,
    }
}

/// **H208:** do riadku denníka: čo televízor hlási o orezaní (EDID, Video Capability Data Block) a okraje, ktoré
/// platia (kalibrácia vlastníka alebo podľa EDID) – v bodoch plochy; `odporucany` = režim je odporúčaný formát
/// televízora (CTA-861-G 7.5.6: S_PT).
fn popis_okrajov(edid: &[u8], plocha: f32, odporucany: bool) -> String {
    let hlasi = orchidea_vzhlad::miery::orezanie_edid(edid, odporucany).popis();
    match nt::okraje_ulozene() {
        Some(o) => format!("orezanie EDID {hlasi} · okraje TV {}×{} (vlastné)", o.x, o.y),
        None => {
            let o = OkrajeTv::z_edid(edid, plocha, odporucany);
            format!("orezanie EDID {hlasi} · okraje TV {}×{} (automaticky)", o.x, o.y)
        }
    }
}

/// H170: doplnok riadku `TV obrazovka … · EDID a×b cm`, keď bajty 21 a 22 rozmer nedajú (02, 9. 12.: „79×0 cm“ =
/// pomer 16 : 9 v EDID 1.4) – ` (pomer 1,78 · rozmer z DTD 95×54 cm)`, ` (rozmer z DTD …)` pri 0×0, inak ` (… rozmer
/// neznámy – stupnica 50″)`; D3 kontroly H179: neplatný blok (hlavička, súčet) ` (neplatný EDID – stupnica 50″)`.
/// Rovnaké pravidlá ako stupnica (`MeraniaObrazovky::z_edid_bloku`); pri rozmere v cm prázdny (riadok ako doteraz).
fn popis_rozmeru_edid(edid: &[u8]) -> String {
    use orchidea_vzhlad::miery::{platny_edid, pomer_stran_bloku, rozmer_z_dtd};
    if !platny_edid(edid) {
        return " (neplatný EDID – stupnica 50″)".to_string();
    }
    if edid[21] != 0 && edid[22] != 0 {
        return String::new();
    }
    let pomer = pomer_stran_bloku(edid);
    let p = pomer.map(|p| format!("pomer {} · ", format!("{p:.2}").replace('.', ","))).unwrap_or_default();
    match rozmer_z_dtd(edid, pomer) {
        Some((w, h)) => format!(" ({p}rozmer z DTD {w}×{h} cm)"),
        None => format!(" ({p}rozmer neznámy – stupnica 50″)"),
    }
}

/// **H225:** čo urobiť po udalosti HDMI (hotplug): výstup odpojený – nič (príde ďalšia udalosť pri pripojení);
/// pripojený s iným EDID (iný televízor, umelý monitor → TV) – obrazovka znova (režim, stupnica, okraje); ten istý
/// EDID – nič (bez zbytočnej práce).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KrokHdmi {
    Odpojeny,
    TenIsty,
    Znova,
}

fn krok_hdmi(stary: &[u8], pripojeny: bool, novy: Option<&[u8]>) -> KrokHdmi {
    match (pripojeny, novy) {
        (false, _) => KrokHdmi::Odpojeny,
        (true, Some(e)) if e != stary => KrokHdmi::Znova,
        (true, None) if !stary.is_empty() => KrokHdmi::Znova,
        (true, _) => KrokHdmi::TenIsty,
    }
}

/// **H236:** pripojený výstup bez EDID hneď po udalosti (televízor ho cez DDC ešte nedal) – výstup sa zistí znova
/// najviac `POKUSY_EDID`-krát po `ODSTUP_EDID` (inak by obrazovka vzala záložné režimy jadra bez EDID).
const POKUSY_EDID: u32 = 3;
const ODSTUP_EDID: Duration = Duration::from_millis(300);

/// **H236 – výstup HDMI v Domove** (skúška 12. 12. na 02 X96 Max Plus: po „výstup odpojený“ pripojenie televízora
/// Domov nespracoval – ikony ostali v stupnici umelého monitora, pomohol až reštart). Po odpojení Domov čaká na
/// pripojenie: zistí ho udalosť jadra (KLÍČ ju už nezahodí – `sys::dobehni_davku`), a keby sa predsa stratila, pri
/// klávese alebo prebudení sa výstup zistí znova (jedno volanie jadra – nič sa samo nebudí, chladný systém).
#[derive(Debug, Default)]
struct SledovanieHdmi {
    odpojeny: bool,
}

impl SledovanieHdmi {
    /// Čaká sa na pripojenie výstupu (posledné zistenie: odpojený)?
    fn caka(&self) -> bool {
        self.odpojeny
    }

    /// Krok po udalosti (alebo pri klávese počas čakania): `sonda` zistí výstup (pripojený, EDID), `cakaj` počká pred
    /// ďalším pokusom, keď je výstup pripojený, ale EDID ešte nie je. Vráti krok a počet zistení.
    fn zisti(
        &mut self,
        stary: &[u8],
        mut sonda: impl FnMut() -> (bool, Option<Vec<u8>>),
        mut cakaj: impl FnMut(Duration),
    ) -> (KrokHdmi, u32) {
        let (mut pripojeny, mut novy) = sonda();
        let mut pokusov = 1;
        while pripojeny && novy.is_none() && !stary.is_empty() && pokusov < POKUSY_EDID {
            cakaj(ODSTUP_EDID);
            (pripojeny, novy) = sonda();
            pokusov += 1;
        }
        let krok = krok_hdmi(stary, pripojeny, novy.as_deref());
        self.odpojeny = krok == KrokHdmi::Odpojeny;
        (krok, pokusov)
    }
}

/// **H236:** riadok denníka k zisteniu výstupu – pri klávese (alebo `OBRAZ zapnuty`) počas čakania na pripojenie
/// (okrem „stále odpojený“ – nie pri každom klávese bez televízora) a pri EDID až na ďalší pokus.
fn riadok_hdmi_znova(krok: KrokHdmi, pokusov: u32, z_klavesu: bool) -> Option<String> {
    let edid = if pokusov > 1 { format!(" · EDID na {pokusov}. pokus") } else { String::new() };
    match (z_klavesu, krok) {
        (true, KrokHdmi::Odpojeny) => None,
        (true, k) => Some(format!(
            "TV obrazovka: HDMI – výstup zistený znova pri klávese po odpojení ({}){edid}",
            if k == KrokHdmi::Znova {
                "iný televízor – udalosť pripojenia neprišla, kláves len prebudil"
            } else {
                "ten istý televízor"
            }
        )),
        (false, _) if pokusov > 1 => Some(format!("TV obrazovka: HDMI – pripojený{edid}")),
        (false, _) => None,
    }
}

/// H66: časť riadku merania o otvorení obrazovky – otvorenie karty (zisťovanie výstupov, EDID) a nastavenie obrazu.
fn popis_otvorenia(karta: std::time::Duration, nastavenie: Option<crate::kms::NastavenieObrazu>) -> String {
    let nastavenie = nastavenie.map_or_else(|| "bez nastavenia".to_string(), |n| n.popis());
    format!("karta {} ms · {nastavenie}", karta.as_millis())
}

/// H43 (6. 12. 2026): živé potvrdenie Domova pre poistku správcu systému. KLÍČ po tlačidle Domov (alebo po konci
/// prehrávania) pošle riadok `ZIJES`; Domov odpovie `ZIJEM`, až keď **má obrazovku a hlavná slučka čaká na vstup**
/// (vybavila, čo mala) – vlákno vstupu odpovie hneď, ak to tak je práve teraz, inak odpovie hlavná slučka pri
/// najbližšom čakaní alebo po otvorení obrazovky. Domov, ktorý obrazovku pustil prehrávaču a čaká na jeho koniec
/// (6. 12. 13:57 – prehrávač IPTV po chybe dekodéra čakal na ďalšiu úlohu), neodpovie a KLÍČ ho obnoví. Nič
/// periodické – len odpoveď na otázku (chladný systém).
struct Potvrdenie {
    /// otázka `ZIJES` čaká na odpoveď
    otazka: AtomicBool,
    /// otvorené obrazovky Domova (počas filmu 0 – obrazovku má prehrávač)
    obrazoviek: AtomicUsize,
    /// hlavná slučka práve čaká na vstup (`prijmi*`)
    caka_na_vstup: AtomicBool,
    /// **H343:** kedy hlavná slučka naposledy začala alebo skončila čakanie (ms od [`zaciatok_procesu`]) – tep
    /// procesu TV podľa toho pozná slučku, ktorá stojí mimo čakania
    bod_cakania_ms: AtomicU64,
}

impl Potvrdenie {
    const fn nove() -> Potvrdenie {
        Potvrdenie {
            otazka: AtomicBool::new(false),
            obrazoviek: AtomicUsize::new(0),
            caka_na_vstup: AtomicBool::new(false),
            bod_cakania_ms: AtomicU64::new(0),
        }
    }

    /// **H343:** odpoveď na tep správcu systému (`teraz_ms` od štartu procesu): slučka čaká na vstup? a vek posledného
    /// bodu čakania. Odpovedá vlákno vstupu – aj keď hlavná slučka stojí.
    fn tep(&self, teraz_ms: u64) -> String {
        crate::strazca_zivota::odpoved_tepu(
            self.caka_na_vstup.load(Ordering::SeqCst),
            teraz_ms.saturating_sub(self.bod_cakania_ms.load(Ordering::SeqCst)),
        )
    }

    /// **H343:** hlavná slučka prešla bodom čakania (začiatok alebo koniec `prijmi*`).
    fn bod_cakania(&self, teraz_ms: u64) {
        self.bod_cakania_ms.store(teraz_ms, Ordering::SeqCst);
    }

    /// Vlákno vstupu dostalo `ZIJES` – `true` = odpovedať hneď (slučka čaká na vstup a obrazovka je otvorená).
    fn otazka(&self) -> bool {
        self.otazka.store(true, Ordering::SeqCst);
        self.caka_na_vstup.load(Ordering::SeqCst) && self.skus()
    }

    /// Hlavná slučka začína čakať na vstup – `true` = odpovedať (čakajúca otázka a otvorená obrazovka).
    fn zacni_cakanie(&self) -> bool {
        self.bod_cakania(ms_od_zaciatku());
        self.caka_na_vstup.store(true, Ordering::SeqCst);
        self.skus()
    }

    fn skonci_cakanie(&self) {
        self.bod_cakania(ms_od_zaciatku());
        self.caka_na_vstup.store(false, Ordering::SeqCst);
    }

    /// Odpoveď najviac raz na otázku (vlákno vstupu aj hlavná slučka – `swap`).
    fn skus(&self) -> bool {
        self.obrazoviek.load(Ordering::SeqCst) > 0 && self.otazka.swap(false, Ordering::SeqCst)
    }
}

static POTVRDENIE: Potvrdenie = Potvrdenie::nove();

/// **H343:** milisekundy od prvého volania v tomto procese (monotónne hodiny) – čas bodov čakania pre tep.
fn ms_od_zaciatku() -> u64 {
    static ZACIATOK: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    ZACIATOK.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

/// H43: riadok odpovede pre správcu systému.
const ODPOVED_ZIJEM: &str = "ZIJEM";
/// H43: otázka správcu systému.
const OTAZKA_ZIJES: &str = "ZIJES";

/// H43: otvorená obrazovka Domova (počíta [`Potvrdenie::obrazoviek`]; zatvorenie pri zahodení `Obrazovka`).
struct ZivaObrazovka;

impl ZivaObrazovka {
    fn nova() -> ZivaObrazovka {
        POTVRDENIE.obrazoviek.fetch_add(1, Ordering::SeqCst);
        // H65: Domov má obrazovku – plagáty z karty do RAM vopred smú (pri pokoji a chlade)
        crate::plagaty::obrazovka(true);
        ZivaObrazovka
    }
}

impl Drop for ZivaObrazovka {
    fn drop(&mut self) {
        // H65: obrazovku má prehrávač (film) – z karty vopred nič, nech sa krabička venuje filmu
        if POTVRDENIE.obrazoviek.fetch_sub(1, Ordering::SeqCst) == 1 {
            crate::plagaty::obrazovka(false);
        }
    }
}

/// **H181 D1:** hrá film – akýkoľvek (S3, IPTV, LÝRA, aj hybrid): Domov nemá obrazovku (má ju prehrávač). Práca na
/// pozadí (zber Náhodného výberu S3) vtedy nejde – chladný systém. Pred prvou obrazovkou Domova tiež `true`.
pub(crate) fn hra_film() -> bool {
    POTVRDENIE.obrazoviek.load(Ordering::SeqCst) == 0
}

/// Plocha obrazovky TV v bodoch (obrazovky C kreslia 1920 × 1080 v mierke režimu).
const PLOCHA: (f32, f32) = (1920.0, 1080.0);

/// **H378:** KLÍČ odovzdáva obrazovku s obrazovkou štartu na televízore (CLOSEFB) – hodnota premennej
/// [`crate::start_obraz::PREMENNA_STARTU`] pre najbližší proces Domova ([`spusti_tv`]); `None` = bez nej.
static START_PRE_DOMOV: Mutex<Option<String>> = Mutex::new(None);

/// **H378:** (KLÍČ) obrazovka štartu ostala na televízore – Domov ju ukáže ako prvú; `None` = obrazovka bola čierna.
pub fn obraz_startu_pre_domov(v: Option<String>) {
    *START_PRE_DOMOV.lock().unwrap_or_else(|e| e.into_inner()) = v;
}

/// **H378:** (Domov) obrazovka štartu sa do buffra kreslí len pri prvom otvorení obrazovky procesu.
static START_POUZITY: AtomicBool = AtomicBool::new(false);

/// **H378:** (Domov) obrazovka štartu od KLÍČA – pri prvom otvorení obrazovky procesu, ak ju KLÍČ nechal na TV.
fn start_od_klica() -> Option<(crate::start_obraz::TextStartu, usize, Option<String>)> {
    if START_POUZITY.swap(true, Ordering::SeqCst) {
        return None;
    }
    let v = std::env::var(crate::start_obraz::PREMENNA_STARTU).ok()?;
    crate::start_obraz::z_premennej(&v)
}

/// **H378:** obrazovka štartu do buffra XRGB8888 (`w × h`, `riadok` bajtov) – pred ukázaním; iný formát nič.
pub(crate) fn kresli_start_do(
    pamat: &mut [u8],
    riadok: usize,
    w: u32,
    h: u32,
    format: u32,
    start: &(crate::start_obraz::TextStartu, usize, Option<String>),
) -> bool {
    if format != crate::kms::XRGB8888 {
        return false;
    }
    let (w, h) = (w as usize, h as usize);
    let p = crate::start_obraz::nakresli(
        w,
        h,
        start.0,
        start.2.as_deref(),
        start.1,
        crate::start_obraz::FAZY.len(),
        0,
    );
    prenes_do(pamat, riadok, w, h, &p, 0, 0);
    true
}

/// H49: nastaví režim `ri` s rozhraním podľa ostrosti (Domov v plnom rozlíšení do Full HD, pri 4K podľa voľby) –
/// keď ovládač zväčšenie roviny nedovolí (skúška nanečisto zlyhá), natívne 4K v mierke 2. Vráti nastavené rozhranie.
fn nastav_s_rozhranim(
    kms: &mut Kms,
    ri: usize,
    r: &crate::kms::Rezim,
    ostrost: OstrostRozhrania,
    kresli: &mut crate::kms::KresliPredUkazanim,
) -> std::io::Result<nt::Rozhranie> {
    let mut chyba = std::io::Error::other("bez pokusu");
    let ovladac = kms.ovladac();
    let meno = ovladac.as_deref().unwrap_or("?");
    for roz in nt::poradie_rozhrania(r, ostrost) {
        if roz.zvacsene {
            // ovládač, o ktorom vieme z kódu jadra, že zväčšenie nedovolí, sa ani neskúša
            let (src, dst) = ((roz.kreslenie.sirka, roz.kreslenie.vyska), (r.sirka as u32, r.vyska as u32));
            if ovladac.as_deref().and_then(|o| crate::kms::zvacsenie_roviny(o, src, dst)) == Some(false) {
                println!(
                    "TV obrazovka: ovládač {meno} rovinu nezväčší – rozhranie natívne {}×{}",
                    r.sirka, r.vyska
                );
                continue;
            }
        }
        match kms.nastav_s(ri, roz.kreslenie, kresli) {
            Ok(()) => return Ok(roz),
            Err(e) if roz.zvacsene => {
                println!(
                    "TV obrazovka: zväčšenie rozhrania rovinou ovládač {meno} nedovolil ({e}) – rozhranie natívne {}×{}",
                    r.sirka, r.vyska
                );
                chyba = e;
            }
            Err(e) => return Err(e),
        }
    }
    Err(chyba)
}

impl Obrazovka {
    /// Otvorí KMS a nastaví režim: potvrdený režim z Nastavení (H26), ak ho televízor ponúka a dá sa nastaviť, inak
    /// režim Domova – Full HD s najnižšou obnovou od 49 Hz (A8 – odozva ovládača).
    ///
    /// H66: keď CRTC beží v rovnakom režime (Domov po aplikácii, po filme v rovnakom režime, po hybride), `Kms::nastav`
    /// nastaví len rovinu – bez zmeny režimu; riadok `TV obrazovka …` hlási `karta N ms · modeset áno (dôvod)|nie ·
    /// commit M ms`.
    fn otvor() -> Result<Obrazovka, String> {
        Self::otvor_pre("")
    }

    /// **H225:** [`Obrazovka::otvor`] s dôvodom do riadku `TV obrazovka …` (` · hotplug`).
    fn otvor_pre(dovod: &str) -> Result<Obrazovka, String> {
        let zaciatok = std::time::Instant::now();
        let mut kms = Kms::otvor().map_err(|e| format!("obrazovka (KMS): {e}"))?;
        let karta = zaciatok.elapsed();
        // H378: KLÍČ nechal na TV obrazovku štartu – do nového buffra najprv ona (pred ukázaním), potom Domov
        let start = start_od_klica();
        let pred = start.as_ref().and_then(|_| kms.rezim_jadra());
        let mut predkreslene = false;
        let mut kresli = |pamat: &mut [u8], riadok: usize, w: u32, h: u32, f: u32| {
            if let Some(s) = start.as_ref() {
                predkreslene = kresli_start_do(pamat, riadok, w, h, f, s);
            }
        };
        let rezimy = kms.rezimy();
        let doska_4k = doska_4k();
        let ostrost = ostrost_tv();
        // H378 (2): vhodný režim, v ktorom CRTC už beží (obrazovka štartu, konzola jadra 1080p60), ostáva – bez zmeny
        // režimu (televízor by bol 1–5 s čierny)
        let predvoleny =
            crate::kms::rezim_domova_bez_zmeny(&rezimy, kms.rezim_crtc()).ok_or("televízor bez režimu")?;
        let ulozeny = REZIM_TV
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .and_then(|u| nt::vyber_ulozeny(&rezimy, &u, doska_4k))
            .filter(|&u| u != predvoleny);
        let mut ri = predvoleny;
        let mut odkial = "";
        let mut rozhranie = None;
        if let Some(u) = ulozeny {
            match nastav_s_rozhranim(&mut kms, u, &rezimy[u], ostrost, &mut kresli) {
                Ok(roz) => {
                    ri = u;
                    odkial = " (z Nastavení)";
                    rozhranie = Some(roz);
                }
                Err(e) => {
                    println!("TV obrazovka: režim z Nastavení {} sa nenastavil ({e})", rezimy[u].popis())
                }
            }
        }
        let rozhranie = match rozhranie {
            Some(roz) => roz,
            None => {
                let r = rezimy[ri];
                match nastav_s_rozhranim(&mut kms, ri, &r, ostrost, &mut kresli) {
                    Ok(roz) => roz,
                    Err(e) => {
                        // H139 (D5): široký režim Domova (2560 × 1080) sa nenastavil – záloha Full HD, nie chyba
                        let Some(z) = crate::kms::zaloha_rezimu_domov(&rezimy).filter(|&z| z != ri) else {
                            return Err(format!("režim {}: {e}", r.popis()));
                        };
                        let rz = rezimy[z];
                        println!(
                            "TV obrazovka: režim Domova {} sa nenastavil ({e}) – záloha {} (H139)",
                            r.popis(),
                            rz.popis()
                        );
                        let roz = nastav_s_rozhranim(&mut kms, z, &rz, ostrost, &mut kresli)
                            .map_err(|e| format!("režim {}: {e}", rz.popis()))?;
                        ri = z;
                        roz
                    }
                }
            }
        };
        let r = rezimy[ri];
        // H378: prevzatie obrazu od KLÍČA – zmena režimu áno/nie a či bol obrázok v buffri pred ukázaním
        // (H445: aj snímka rozhrania – musí byť tá istá ako snímka KLÍČA, súhrn `zmien_snimky`)
        if start.is_some() {
            let (p, n, kr, cas) =
                (pred.as_ref(), kms.posledne_nastavenie(), Some(rozhranie.kreslenie), zaciatok.elapsed());
            let riadok = crate::start_obraz::riadok_obrazu("domov", p, &r, n, kr, predkreslene, cas);
            println!("TV {riadok}");
            // obrázok štartu (až 8 MB) späť systému – Domov ho už nekreslí
            crate::start_obraz::uvolni();
        }
        let otvorenie = popis_otvorenia(karta, kms.posledne_nastavenie());
        let edid = kms.edid().unwrap_or_default();
        let (b21, b22) = (edid.get(21).copied().unwrap_or(0), edid.get(22).copied().unwrap_or(0));
        let plocha_okrajov = sirka_plochy(rozhranie.kreslenie.sirka, rozhranie.kreslenie.vyska);
        println!(
            "TV obrazovka {}{odkial} · EDID {b21}×{b22} cm{} · {} · {otvorenie} · {}{}",
            r.popis(),
            popis_rozmeru_edid(&edid),
            rozhranie.popis(&r),
            popis_okrajov(&edid, plocha_okrajov, r.preferovany),
            if dovod.is_empty() { String::new() } else { format!(" · {dovod}") }
        );
        // H229: zvuk televízora z EDID (CTA-861) – pri štarte Domova a pri inom televízore (hotplug H225), po filme
        // s tým istým televízorom nie
        if let Some(riadok) = novy_riadok_zvuku_edid(&edid) {
            println!("{riadok}");
        }
        // H83: iný televízor (EDID) alebo režim – profil schopností S3 sa overí znova
        if crate::s3::oznam_hdmi(&edid, &r.popis()) && crate::s3::generacia_hdmi() > 1 {
            println!("TV obrazovka: iný výstup HDMI (EDID alebo režim) – profil S3 sa overí znova (H83)");
        }
        // H62: pamäť Domova z obrazovky zatvorenej kvôli prehrávaniu – platí pre rovnakú mierku (rozmer plátna)
        let odlozena = ODLOZENA_PAMAT.with(|o| o.borrow_mut().take());
        // H70: pamäť Domova po prehrávaní sa neprevezme pri inej mierke – do záznamu (návrat by bol celé kreslenie)
        if let Some(p) = odlozena.as_ref().filter(|p| p.mierka != rozhranie.mierka) {
            println!("TV pamäť Domova: neprevzatá – iná mierka {} → {} (H70)", p.mierka, rozhranie.mierka);
        }
        let (pamat, po_prehravani) = PamatDomova::prevezmi(odlozena, rozhranie.mierka);
        let plocha = sirka_plochy(rozhranie.kreslenie.sirka, rozhranie.kreslenie.vyska);
        let o = Obrazovka {
            plocha,
            posun_x: 0,
            kms,
            mierka: rozhranie.mierka,
            doska_4k,
            rezimy,
            rezim: ri,
            edid,
            pamat,
            po_prehravani,
            domov_na_obrazovke: false,
            prenosov: 0,
            meno: "Domov",
            podklad_pocasia: None,
            platno_pocasia: None,
            posledny_domov: None,
            _ziva: ZivaObrazovka::nova(),
            otvorenie,
            stav_obrazu: StavObrazu::Zapnuty,
            setric: false,
            setric_rovina: None,
        };
        // H43: obrazovka je späť (po filme) – čakajúca otázka správcu systému dostane odpoveď
        if POTVRDENIE.skus() {
            println!("{ODPOVED_ZIJEM}");
        }
        Ok(o)
    }

    /// **H225:** po udalosti HDMI – zistí monitor znova ([`krok_hdmi`]); **H236:** cez [`SledovanieHdmi`] (čakanie na
    /// pripojenie, EDID po pripojení ešte raz).
    fn krok_hdmi(&self, s: &mut SledovanieHdmi) -> (KrokHdmi, u32) {
        s.zisti(&self.edid, || self.kms.zisti_vystup(), std::thread::sleep)
    }

    /// R8: stupnica písma podľa veľkosti televízora z EDID (bajty 21, 22 základného bloku) a veľkosti písma
    /// (vzdialenosť diváka – H26 z Nastavení).
    /// H130: s plochou podľa pomeru strán rozhrania (21 : 9 širšia – obrazovky s menu sa rozložia do celej šírky).
    /// H170: EDID 1.4 s pomerom strán namiesto rozmeru („79 × 0 cm“ – 02 pri vypnutom televízore) – rozmer
    /// z podrobného časovača, keď je hodnoverný (`MeraniaObrazovky::z_edid_bloku`).
    /// **H208:** s okrajmi podľa orezania televízora ([`Self::okraje`]).
    fn stupnica(&self, velkost: VelkostPisma) -> StupnicaTv {
        let o = self.okraje();
        *OKRAJE_OBRAZU.lock().unwrap_or_else(|e| e.into_inner()) = o;
        StupnicaTv::pre(&MeraniaObrazovky::z_edid_bloku(&self.edid, velkost))
            .na_plochu(self.plocha)
            .s_okrajmi(o)
    }

    /// **H208:** orezanie obrazu televízorom – z kalibrácie vlastníka (Nastavenia, telefón alebo PC, Zapisovač), inak
    /// podľa EDID (Video Capability Data Block: „vždy orezáva“ → bezpečná plocha ako do H208, inak žiadne).
    fn okraje(&self) -> OkrajeTv {
        let odporucany = self.rezimy.get(self.rezim).is_some_and(|r| r.preferovany);
        nt::okraje_ulozene().unwrap_or_else(|| OkrajeTv::z_edid(&self.edid, self.plocha, odporucany))
    }

    /// H26: nový režim obrazu (poradie v `rezimy`) – snímka podľa rozhrania (H49: pri 4K podľa ostrosti); pri chybe
    /// ostáva doterajší. Aj ten istý režim s inou ostrosťou (nová snímka KMS, režim sa nemení).
    fn nastav_rezim(&mut self, ri: usize) -> Result<(), String> {
        let r = *self.rezimy.get(ri).ok_or("neznámy režim")?;
        let roz = nastav_s_rozhranim(&mut self.kms, ri, &r, ostrost_tv(), &mut |_, _, _, _, _| {})
            .map_err(|e| e.to_string())?;
        // H66: rovnaký režim s inou ostrosťou = len nová snímka na rovine (modeset nie)
        let n = self.kms.posledne_nastavenie().map(|n| format!(" · {}", n.popis())).unwrap_or_default();
        println!("TV obrazovka {} · {}{n}", r.popis(), roz.popis(&r));
        // H83: nový režim – profil schopností S3 sa overí znova
        crate::s3::oznam_hdmi(&self.edid, &r.popis());
        self.rezim = ri;
        self.mierka = roz.mierka;
        self.plocha = sirka_plochy(roz.kreslenie.sirka, roz.kreslenie.vyska);
        self.posun_x = 0;
        // H62: nová snímka KMS – podklad aj obraz Domova z pamäte neplatia
        self.pamat = PamatDomova::nova(roz.mierka);
        self.po_prehravani = false;
        self.domov_na_obrazovke = false;
        self.podklad_pocasia = None;
        self.platno_pocasia = None;
        Ok(())
    }

    /// H26: obrazovka Nastavení (okno potvrdenia nového režimu kreslí obrazovka C – `PotvrdRezim`).
    fn kresli_nastavenia(&mut self, n: &NastaveniaSystemu, v: &Vzhlad) {
        self.meno = "Nastavenia";
        let k = n.kresli(v, self.mierka);
        self.prenes(&k);
    }

    /// Nakreslí celý Domov a prenesie ho do obrazového buffra (XRGB8888 – farby 0xRRGGBB sú v pamäti rovnako).
    fn kresli(&mut self, d: &Domov, v: &Vzhlad) {
        self.kresli_domov(d, v, None);
    }

    /// H27: Domov – len oblasť `oblast` (z `Akcia::Prekresli`, body), ak je v buffri Domov; inak celý.
    fn kresli_oblast(&mut self, d: &Domov, v: &Vzhlad, oblast: orchidea_tv::navigacia::Obdlznik) {
        self.kresli_domov(d, v, Some(oblast));
    }

    /// H27: Domov cez uložený podklad (`kreslenie::oblast` – výrez je bod po bode rovnaký ako celé kreslenie) a
    /// prenos len prekresleného obdĺžnika – na RPi 400 bolo celé kreslenie pri každom klávese ~1 s.
    ///
    /// H62: **návrat na Domov** (v buffri je iná obrazovka – S3, IPTV, Doplnky, Nastavenia, okno Počasia, nová snímka
    /// po filme): platný obraz z pamäte ide na obrazovku hneď (len prenos) a dokreslí sa len to, čo sa od neho zmenilo
    /// ([`PamatDomova::dokresli`]); riadok `TV návrat (Domov): obraz z pamäte N ms, dokreslenie M ms`. Aj Domov na
    /// obrazovke (`oblast` `None` – nové počasie, dlaždica, prebudenie) sa prekreslí len v zmenenej oblasti.
    fn kresli_domov(&mut self, d: &Domov, v: &Vzhlad, oblast: Option<orchidea_tv::navigacia::Obdlznik>) {
        let zaciatok = std::time::Instant::now();
        // H497: okno „Vypnúť?“ alebo podmenu Zdrojov je nová obrazovka
        let stopa = crate::ovladanie::brana::stopa((
            "domov",
            d.potvrdenie_vypnutia().is_some(),
            d.podmenu_zdrojov().is_some(),
        ));
        crate::ovladanie::brana::obrazovka(stopa);
        // H36: druh pohybu pre riadok merania odozvy (posun v rade, zmena radu, posun obrazovky)
        let teraz = (d.posun(), d.prvky().iter().find(|(p, _)| *p == d.zamerany()).map_or(0.0, |(_, r)| r.y));
        // H70: stav pamäte pred kreslením – do riadku pomalého kreslenia (návrat po prehrávaní 790–856 ms a pohyby
        // 220–320 ms namiesto 2–12 ms: neplatný obraz, nový podklad, alebo kusy kreslené znova?)
        let dovod = if self.domov_na_obrazovke { None } else { self.pamat.dovod_celeho(d, v) };
        let bez_podkladu = self.pamat.podklad.is_none();
        let po_prehravani = std::mem::take(&mut self.po_prehravani);
        let mut z_pamate = None;
        if !self.domov_na_obrazovke && self.pamat.plati(d, v) {
            // H62: obraz z pamäte hneď – riadok merania odozvy klávesu ho nazve „Domov, z pamäte“
            self.meno = "Domov, z pamäte";
            if let Some(ob) = self.pamat.obraz.take() {
                self.prenes_cele(&ob.platno);
                self.pamat.obraz = Some(ob);
            }
            self.domov_na_obrazovke = true;
            z_pamate = Some(std::time::Instant::now());
        } else {
            self.meno = druh_pohybu(self.domov_na_obrazovke && oblast.is_some(), self.posledny_domov, teraz);
        }
        self.posledny_domov = Some(teraz);
        // bez platného obrazu z pamäte (prvé kreslenie, iný jazyk, písmo, mierka) celý Domov
        let cela = orchidea_tv::navigacia::Obdlznik::novy(0.0, 0.0, PLOCHA.0, PLOCHA.1);
        let cele_kreslenie = !self.domov_na_obrazovke;
        let oblast = if self.domov_na_obrazovke { oblast } else { Some(cela) };
        let skladanie = std::time::Instant::now();
        let obdlzniky = self.pamat.dokresli(d, v, oblast);
        let prenos = std::time::Instant::now();
        let kusov = self.pamat.podklad.as_ref().map_or(0, |p| p.meranie().0);
        let pocet = obdlzniky.len();
        if let Some(ob) = self.pamat.obraz.take() {
            // H139 (D3 kontroly H138): celé kreslenie bez pamäte (štart, iný kľúč obrazu) – Domov v strede širšej
            // snímky a pásy čierne ako pri prenose z pamäte; dovtedy s posledným posunom (štart vľavo, po širokej
            // obrazovke S3/IPTV vľavo so zvyškom predošlej obrazovky vpravo)
            if cele_kreslenie {
                self.do_stredu(ob.platno.sirka);
            }
            for r in obdlzniky {
                self.prenes_obdlznik(&ob.platno, r);
            }
            self.pamat.obraz = Some(ob);
        }
        self.domov_na_obrazovke = true;
        // H70 (úloha 7 – jedno kreslenie 4270 ms o 20:35, úloha 6 – pomalé pohyby po prehrávaní): pomalé kreslenie
        // Domova rozpísané – čo trvalo
        let koniec = std::time::Instant::now();
        if koniec.saturating_duration_since(zaciatok) >= POMALE_KRESLENIE_DOMOVA {
            // takt jadra 0 – pri kreslení z pamäte kusov (0 kusov) by pomalosť bola od taktu (chlad po filme) [H]
            let takt = std::fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq")
                .ok()
                .and_then(|t| t.trim().parse::<u64>().ok());
            println!(
                "{}{}",
                riadok_pomaleho_kreslenia(
                    koniec.saturating_duration_since(zaciatok).as_millis(),
                    prenos.saturating_duration_since(skladanie).as_millis(),
                    koniec.saturating_duration_since(prenos).as_millis(),
                    pocet,
                    kusov,
                    bez_podkladu,
                    dovod,
                    po_prehravani,
                ),
                takt.map(|k| format!(" · takt jadra 0: {} MHz", k / 1000)).unwrap_or_default()
            );
        }
        if let Some(t) = z_pamate {
            let ms =
                |a: std::time::Instant, b: std::time::Instant| b.saturating_duration_since(a).as_millis();
            println!(
                "TV návrat (Domov): obraz z pamäte {} ms, dokreslenie {} ms{}",
                ms(zaciatok, t),
                ms(t, std::time::Instant::now()),
                if po_prehravani { " · po prehrávaní" } else { "" }
            );
        }
    }

    /// Okno výberu miesta pre Počasie nad Domovom (A14) – celé (otvorenie, prebudenie; H27: podklad znova).
    fn kresli_pocasie(&mut self, d: &Domov, v: &Vzhlad, w: &orchidea_tv::pocasie::OknoPocasia) {
        self.podklad_pocasia = None;
        self.kresli_pocasie_kluc(d, v, w);
    }

    /// H62 (žiadosť H57 bod 5): podklad okna Počasia – Domov bez počasia **zložený z uložených kusov** (H36; nie
    /// kreslený znova) a na ňom clona, tieň a plocha okna (C `podklad_pocasia_na`); bod po bode rovnaký ako
    /// `kreslenie::podklad_pocasia`. Pri inom pozadí ako farebnom (atmosféra) celé kreslenie C.
    fn novy_podklad_pocasia(&mut self, d: &Domov, v: &Vzhlad) -> orchidea_vzhlad::kreslic::Kreslic {
        if v.pozadie != orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne {
            return kreslenie::podklad_pocasia(d, v, self.mierka);
        }
        let k = self.pamat.domov_bez_pocasia(d, v);
        kreslenie::podklad_pocasia_na(k, d, v)
    }

    /// H27: okno Počasia po klávese v okne – obsah okna na uloženom podklade (Domov pod oknom sa nemenil).
    /// H57: na plátne z minulého kreslenia sa z podkladu obnoví len obdĺžnik okna a len ten ide na obrazovku –
    /// bod po bode rovnaké ako celé kreslenie (`okno_pocasia_len_obdlznik_h57`).
    fn kresli_pocasie_kluc(&mut self, d: &Domov, v: &Vzhlad, w: &orchidea_tv::pocasie::OknoPocasia) {
        self.meno = "Počasie";
        let n = self.kms_body();
        if let (Some(body), Some(mut k)) = (&self.podklad_pocasia, self.platno_pocasia.take())
            && body.len() == n
            && k.p.body.len() == n
        {
            let r = obdlznik_bodov(kreslenie::oblast_okna_pocasia(d), self.mierka, k.p.sirka, k.p.vyska);
            obnov_obdlznik(&mut k.p.body, body, k.p.sirka, r);
            let k = kreslenie::pocasie_na_podklade(k, d, v, w);
            self.domov_na_obrazovke = false;
            self.prenes_obdlznik(&k.p, r);
            self.platno_pocasia = Some(k);
            return;
        }
        let k = match &self.podklad_pocasia {
            Some(body) if body.len() == n => {
                let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(PLOCHA.0, PLOCHA.1, self.mierka, 0);
                k.p.body.copy_from_slice(body);
                k
            }
            _ => {
                let k = self.novy_podklad_pocasia(d, v);
                self.podklad_pocasia = Some(k.p.body.clone());
                k
            }
        };
        let k = kreslenie::pocasie_na_podklade(k, d, v, w);
        self.prenes(&k);
        self.platno_pocasia = Some(k);
    }

    /// H57: okno Počasia zavreté – podklad a plátno okna (spolu ~17 MB pri 1080p) sa uvoľnia.
    fn zavri_pocasie(&mut self) {
        self.podklad_pocasia = None;
        self.platno_pocasia = None;
    }

    /// Počet bodov plátna v mierke režimu (ako `Kreslic::novy` pre plochu TV).
    fn kms_body(&self) -> usize {
        ((PLOCHA.0 * self.mierka).round() as usize) * ((PLOCHA.1 * self.mierka).round() as usize)
    }

    /// A8 (4. 12. 2026): zapne, začierni alebo vypne obraz (obsah buffra ostáva); chyba ide do záznamu.
    fn stav(&mut self, s: StavObrazu) -> bool {
        match self.kms.stav_obrazu(s) {
            Ok(()) => {
                self.stav_obrazu = s;
                // H145: šetrič skončil čiernym alebo vypnutým obrazom – rovina už neukazuje buffer šetriča
                self.koniec_roviny_setrica();
                true
            }
            Err(e) => {
                println!("TV obraz: zmena na „{}“ sa nepodarila ({e})", slovo_obrazu(s));
                false
            }
        }
    }

    /// H70: stav roviny obrazu ([`Obrazovka::stav`]); H89, H94: počas šetriča (album, Nočná orchidea) „čierny“
    /// (rovina svieti so šetričom – [`obraz_slucky`]).
    fn obraz(&self) -> StavObrazu {
        obraz_slucky(self.setric, self.stav_obrazu)
    }

    /// H70: krok pre vstup `x` podľa stavu tejto obrazovky ([`krok_obrazu`]); H89, H94: počas šetriča ako pri
    /// čiernom obraze – kláves len prebudí, `OBRAZ zapnuty` prebudí, `OBRAZ vypnuty` vypne.
    fn krok_obrazu(&self, x: &Result<Vstup, impl Sized>) -> KrokObrazu {
        x.as_ref().map_or(KrokObrazu::Spracuj, |x| krok_obrazu(self.stav_obrazu, self.setric, x))
    }

    /// **H89:** obraz šetriča (album, H94 aj Nočná orchidea) do buffra (iné kreslenie počas šetriča do buffra nejde –
    /// [`Obrazovka::setric`]). H94: rovina bola vypnutá alebo čierna (napr. televízor sa zobudil z pohotovosti
    /// a správca systému poslal `OBRAZ setric` po `vypnuty`) – po prvom obraze šetriča sa zapne, inak by ho nebolo
    /// vidieť.
    ///
    /// **H145:** šetrič na menšej rovine ([`Obrazovka::zacni_setric`]) – plátno (mierka [`Obrazovka::mierka_setrica`])
    /// do buffra šetriča (RGB565 s rozptýlením 4 × 4); pri prvom obraze sa buffer šetriča dá na rovinu (len rovina,
    /// bez zmeny režimu; pri čiernom alebo vypnutom obraze ho to zapne) a riadok `SETRIC zaciatok`. Keď to jadro
    /// naostro neprijme, plátno ide do buffra Domova zväčšené (záloha); bez menšej roviny ako doteraz.
    fn prenes_setric(&mut self, k: &orchidea_vzhlad::kreslic::Kreslic) {
        self.meno = "Šetrič";
        let Some(mut r) = self.setric_rovina.take() else {
            self.prenes_setric_domov(k);
            return;
        };
        if r.na_mensej() {
            let zaciatok = std::time::Instant::now();
            if let Some((pamat, riadok, w, h, f)) = self.kms.pamat_setrica() {
                crate::setric_rovina::prenes(
                    &k.p.body, k.p.sirka, k.p.vyska, pamat, riadok, w as usize, h as usize, f,
                );
            }
            if !r.na_rovine {
                let pred = self.stav_obrazu;
                let t = std::time::Instant::now();
                match self.kms.ukaz_setric() {
                    Ok(()) => {
                        r.na_rovine = true;
                        self.stav_obrazu = StavObrazu::Zapnuty;
                        if pred != StavObrazu::Zapnuty {
                            println!("TV obraz: zapnutý pre šetrič");
                        }
                        println!("{}", r.riadok_zaciatku(Some(t.elapsed().as_millis() as u64)));
                        r.ohlaseny = true;
                    }
                    Err(e) => {
                        println!(
                            "TV šetrič: menšia rovina sa naostro nenastavila ({e}) – šetrič v buffri Domova"
                        );
                        let _ = self.kms.skry_setric();
                        r.zaloha("naostro_odmietnuta");
                    }
                }
            }
            if r.na_mensej() {
                self.prenosov += 1;
                self.zmeraj(zaciatok);
                self.setric_rovina = Some(r);
                return;
            }
        }
        if r.zalozna {
            // záloha: plátno šetriča (menšie) zväčšené do buffra Domova
            self.prenosov += 1;
            self.domov_na_obrazovke = false;
            let zaciatok = std::time::Instant::now();
            if let Some((pamat, riadok, w, h, _)) = self.kms.pamat() {
                crate::setric_rovina::prenes_zvacsene(
                    &k.p.body, k.p.sirka, k.p.vyska, r.nasobok, pamat, riadok, w as usize, h as usize,
                );
            }
            self.zmeraj(zaciatok);
            self.zapni_pre_setric();
        } else {
            self.prenes_setric_domov(k);
        }
        if !r.ohlaseny {
            println!("{}", r.riadok_zaciatku(None));
            r.ohlaseny = true;
        }
        self.setric_rovina = Some(r);
    }

    /// H89: šetrič do buffra Domova (ako doteraz – iný ovládač, menšia rovina nanečisto odmietnutá).
    fn prenes_setric_domov(&mut self, k: &orchidea_vzhlad::kreslic::Kreslic) {
        let s = std::mem::replace(&mut self.setric, false);
        self.prenes(k);
        self.setric = s;
        self.zapni_pre_setric();
    }

    /// H94: rovina bola čierna alebo vypnutá – po prvom obraze šetriča v buffri Domova sa zapne.
    fn zapni_pre_setric(&mut self) {
        if self.stav_obrazu != StavObrazu::Zapnuty && self.stav(StavObrazu::Zapnuty) {
            println!("TV obraz: zapnutý pre šetrič");
        }
    }

    /// **H145:** šetrič začína (album, Nočná orchidea): pre slučky čierny obraz ([`Obrazovka::setric`]) a buffer
    /// šetriča na menšej rovine – vybraný a vyskúšaný nanečisto (`setric_rovina::poradie_rovin`,
    /// `Kms::priprav_setric`); na obrazovku ide s prvým obrazom šetriča (album čaká na fotku, dovtedy ostáva Domov).
    /// Ovládač bez zväčšenia roviny alebo RGB565 (alebo nič prijaté) – šetrič ako doteraz v buffri Domova.
    fn zacni_setric(&mut self) {
        self.zacni_setric_s(false);
    }

    /// **H225:** `plne` – šetrič Filmy v plnom rozlíšení obrazovky (`setric_rovina::poradie_rovin_plnych`: buffer
    /// rozmeru režimu RGB565, najviac 1920 × 1080 – pri 4K zväčšený obvodom obrazu; inak buffer Domova); Nočná
    /// orchidea na menšej rovine ako doteraz (A 11. 12.: Album tiež v plnom rozlíšení). Iný buffer z predošlého šetriča (striedanie) sa najprv vráti.
    fn zacni_setric_s(&mut self, plne: bool) {
        use crate::setric_rovina as sr;
        self.setric = true;
        if let Some(r) = self.setric_rovina.as_ref() {
            if r.plne == plne {
                return;
            }
            // striedanie Filmy ↔ iný šetrič počas šetriča: rovina späť na Domov, potom nový buffer
            self.setric = false;
            self.koniec_roviny_setrica();
            self.setric = true;
        }
        let Some((_, _, w, h, f)) = self.kms.pamat() else { return };
        let hlavna = crate::kms::Kreslenie {
            sirka: w,
            vyska: h,
            bitov: if f == crate::kms::RGB565 { 16 } else { 32 },
        };
        let r = self.rezimy[self.rezim];
        let rezim = (u32::from(r.sirka), u32::from(r.vyska));
        let ovladac = self.kms.ovladac();
        let kandidati = if plne {
            sr::poradie_rovin_plnych(ovladac.as_deref(), &self.kms.formaty, (w, h), rezim)
        } else {
            sr::poradie_rovin(ovladac.as_deref(), &self.kms.formaty, (w, h), rezim)
        };
        let kms = &mut self.kms;
        let (mensia, dovod, odmietnute) =
            sr::vyber(kandidati, |k| kms.priprav_setric(k).map_err(|e| e.to_string()));
        for (k, e) in &odmietnute {
            println!("TV šetrič: rovina {} nanečisto odmietnutá ({e})", sr::rozmer_formatu(*k));
        }
        let mut rs = sr::RovinaSetrica::nova(mensia, hlavna, rezim, r.obnova, self.mierka, dovod);
        rs.plne = plne;
        self.setric_rovina = Some(rs);
    }

    /// **H145:** mierka kreslenia šetriča – na menšej rovine menšia (Domov 1 → 0,5: plátno 960 × 540), inak Domova.
    fn mierka_setrica(&self) -> f32 {
        self.setric_rovina.as_ref().map_or(self.mierka, |r| r.mierka)
    }

    /// **H89:** šetrič (album, H94 aj Nočná orchidea) skončil – v buffri nie je Domov (ďalšie kreslenie Domova celé
    /// alebo z pamäte).
    ///
    /// **H145:** na menšej rovine je v buffri Domova stále Domov spred šetriča – nakreslí sa doňho ako doteraz (pamäť
    /// Domova) a rovina sa naň vráti až potom ([`Obrazovka::zapni`] – Domov sa ukáže celý naraz), pri čiernom
    /// a vypnutom obraze zmenou stavu ([`Obrazovka::stav`]).
    fn koniec_setrica(&mut self) {
        self.setric = false;
        self.domov_na_obrazovke = false;
    }

    /// **H145:** šetrič skončil (`setric` už nie) – hlavná rovina späť na buffer Domova (bez zmeny režimu), buffer
    /// šetriča preč, riadok `SETRIC koniec` (ak bol šetrič na obrazovke). Pri čiernom a vypnutom obraze rovinu už
    /// vymenilo `Kms::stav_obrazu` – len sa zruší buffer. Počas šetriča nič.
    fn koniec_roviny_setrica(&mut self) {
        if self.setric {
            return;
        }
        let Some(r) = self.setric_rovina.take() else { return };
        let t = std::time::Instant::now();
        let vysledok = self.kms.skry_setric();
        if let Err(e) = &vysledok {
            // Domov ju vráti zapnutím obrazu (`Kms::stav_obrazu` – buffer Domova, aj so zmenou režimu)
            println!("TV šetrič: rovina sa na buffer Domova nevrátila ({e})");
        }
        let navrat = crate::setric_rovina::navrat(vysledok.as_ref().ok().copied(), self.stav_obrazu);
        if r.ohlaseny {
            println!("{}", r.riadok_konca(navrat, t.elapsed().as_millis() as u64));
        }
    }

    /// H89: rozmer plátna šetriča v obrazových bodoch (fotky albumu sa zmenšia naň už pri načítaní); H145: na menšej
    /// rovine 960 × 540.
    fn rozmer_setrica(&self) -> (usize, usize) {
        let m = self.mierka_setrica();
        ((PLOCHA.0 * m).round() as usize, (PLOCHA.1 * m).round() as usize)
    }

    /// H70: zapne obraz po prebudení (terajšia obrazovka je už nakreslená); `kláves` – prebudil ho kláves, ktorý sa
    /// nevykonal (do záznamu, nech je pri skúške jasné, prečo kláves nič neurobil).
    ///
    /// **H145:** po šetriči na menšej rovine najprv rovina späť na buffer Domova (Domov je v ňom už nakreslený).
    fn zapni(&mut self, klaves: bool) {
        self.koniec_roviny_setrica();
        crate::ovladanie::brana::zapnuta(klaves);
        if self.stav(StavObrazu::Zapnuty) {
            println!("TV obraz: zapnutý{}", if klaves { " (kláves len prebudil – H70)" } else { "" });
        }
    }

    /// Celá obrazovka (iná ako Domov cez podklad) do obrazového buffra.
    fn prenes(&mut self, k: &orchidea_vzhlad::kreslic::Kreslic) {
        self.domov_na_obrazovke = false;
        self.prenes_cele(&k.p);
    }

    /// **H130:** celé plátno obrazovky do buffra – užšie plátno (obrazovka 1920 bodov na ploche 21 : 9) v strede,
    /// pásy po bokoch čierne ([`Obrazovka::posun_x`]); pri 16 : 9 (plátno = snímka) ako doteraz.
    fn prenes_cele(&mut self, p: &orchidea_pismo::Platno) {
        self.do_stredu(p.sirka);
        self.prenes_body(p, 0, 0);
    }

    /// H130, H139 (D3): obrazovka široká `sirka` bodov v strede snímky – posun ([`Obrazovka::posun_x`]) a čierne pásy
    /// po bokoch; pri 16 : 9 (plátno = snímka) posun 0 a pásy nie sú.
    fn do_stredu(&mut self, sirka: usize) {
        self.posun_x = 0;
        if !self.setric
            && let Some((pamat, riadok, w, h, _)) = self.kms.pamat()
        {
            let (w, h) = (w as usize, h as usize);
            let posun = w.saturating_sub(sirka) / 2;
            if posun > 0 {
                vycisti_pasy(pamat, riadok, w, h, posun, posun + sirka);
            }
            self.posun_x = posun;
        }
    }

    /// Plátno `p` do obrazového buffra od bodu `x0`, `y0` (orezané na buffer; H130: + posun obrazovky v strede);
    /// H27: zapíše meranie odozvy, ak obraz odpovedá na kláves.
    fn prenes_body(&mut self, p: &orchidea_pismo::Platno, x0: usize, y0: usize) {
        // H89: počas šetriča album sa nič iné do buffra nekreslí (napr. nová dlaždica Domova)
        if self.setric {
            self.domov_na_obrazovke = false;
            return;
        }
        self.prenosov += 1;
        let zaciatok = std::time::Instant::now();
        let x0 = x0 + self.posun_x;
        if let Some((pamat, riadok, w, h, _)) = self.kms.pamat() {
            prenes_do(pamat, riadok, w as usize, h as usize, p, x0, y0);
        }
        self.zmeraj(zaciatok);
    }

    /// H57: z celého plátna `p` (rozmer obrazovky) len obdĺžnik `r` (body plátna `x0, y0, x1, y1`) na to isté miesto
    /// obrazového buffra – ovládače meson a vc4 čítajú buffer priamo (bez kópie v jadre), stačí zapísať zmenu.
    fn prenes_obdlznik(&mut self, p: &orchidea_pismo::Platno, r: (usize, usize, usize, usize)) {
        if self.setric {
            self.domov_na_obrazovke = false;
            return;
        }
        self.prenosov += 1;
        let zaciatok = std::time::Instant::now();
        let posun = self.posun_x;
        if let Some((pamat, riadok, w, h, _)) = self.kms.pamat() {
            prenes_obdlznik_do(pamat, riadok, w as usize, h as usize, p, r, posun);
        }
        self.zmeraj(zaciatok);
    }

    /// H27: riadok merania odozvy (ak obraz odpovedá na kláves) – prenos od `zaciatok` po teraz.
    fn zmeraj(&mut self, zaciatok: std::time::Instant) {
        let teraz = std::time::Instant::now();
        crate::ovladanie::brana::preneseny(self.meno, teraz);
        let riadok = odozva().obraz(self.meno, zaciatok, teraz);
        if let Some(r) = riadok {
            println!("{r}");
        }
    }

    /// H62: Domov končí kvôli aplikácii hybridu – posledný obraz Domova (ak je na obrazovke a zodpovedá stavu `d`)
    /// do `/run` ([`OBRAZ_PO_HYBRIDE`], RAM); nový proces Domova po hybride ho ukáže hneď po otvorení obrazovky.
    /// H67: aj keď správca systému zavrie vstup (obrazovka pre meranie pri nečinnosti) – `kto` = začiatok riadku.
    fn uloz_pre_hybrid(&self, d: &Domov, v: &Vzhlad, kto: &str) {
        let Some(ob) = self.pamat.obraz.as_ref() else { return };
        if !self.domov_na_obrazovke || ob.stav != StavDomova::z(d) || !self.pamat.plati(d, v) {
            return;
        }
        let z = std::time::Instant::now();
        match zapis_obraz(Path::new(OBRAZ_PO_HYBRIDE), &ob.kluc, &ob.platno) {
            Ok(true) => println!(
                "TV {kto}: obraz Domova v pamäti /run ({:.1} MB, {} ms)",
                (ob.platno.body.len() * 4) as f64 / 1e6,
                z.elapsed().as_millis()
            ),
            Ok(false) => println!("TV {kto}: obraz Domova väčší ako 1920×1080 – do /run sa neukladá"),
            Err(e) => println!("TV {kto}: obraz Domova do /run sa nezapísal ({e})"),
        }
    }

    /// H62: po hybride (nový proces Domova) obraz Domova z `/run` hneď na obrazovku, ak zodpovedá tejto obrazovke
    /// (mierka, jazyk, téma, veľkosť písma – `kluc`); súbor sa zmaže vždy. `true` = obraz je na obrazovke.
    fn obraz_po_hybride(&mut self, kluc: &KlucObrazu) -> bool {
        let Some(p) = citaj_obraz(Path::new(OBRAZ_PO_HYBRIDE), kluc) else { return false };
        self.meno = "Domov, z pamäte";
        self.prenes_cele(&p);
        true
    }
}

impl Drop for Obrazovka {
    /// H62: obrazovku dostane prehrávač (film, rádio) – pamäť Domova (podklad, kusy, posledný obraz) prevezme ďalšia
    /// otvorená obrazovka ([`Obrazovka::otvor`]), návrat po filme tak nekreslí Domov celý.
    fn drop(&mut self) {
        let p = std::mem::replace(&mut self.pamat, PamatDomova::nova(self.mierka));
        ODLOZENA_PAMAT.with(|o| *o.borrow_mut() = Some(p));
    }
}

thread_local! {
    /// H62: pamäť Domova zatvorenej obrazovky (obrazovky sa otvárajú a zatvárajú len v hlavnej slučke Domova).
    static ODLOZENA_PAMAT: std::cell::RefCell<Option<PamatDomova>> = const { std::cell::RefCell::new(None) };
}

/// H62 (7. 12. 2026 – vlastník: „pohyb po menu musí byť svižný a rýchly“, menu „ako formula 1“): pamäť Domova –
/// podklad s uloženými kusmi (H27, H36) a **posledný hotový obraz** Domova so stavom, ktorý ukazuje. Pri návrate na
/// Domov ide obraz z pamäte na obrazovku hneď a dokreslí sa len zmena ([`oblast_zmeny`] – hodiny, počasie,
/// zameranie; iný obsah celý). Iný režim, mierka, jazyk, téma alebo veľkosť písma ([`KlucObrazu`]) – obraz sa
/// zahodí a Domov sa nakreslí celý. Pamäť: obraz = jedno plátno (1080p 8,3 MB, 4K Ostrá 33 MB) navyše k podkladu
/// (dve plátna) a kusom (do 16 MB); nič sa nekreslí vopred ani periodicky.
struct PamatDomova {
    mierka: f32,
    /// rozmer plátna v mierke (body)
    sirka: usize,
    vyska: usize,
    podklad: Option<kreslenie::Podklad>,
    obraz: Option<ObrazDomova>,
}

/// H62: posledný hotový obraz Domova (plátno v mierke), od čoho závisí (`kluc`) a stav Domova, ktorý ukazuje.
struct ObrazDomova {
    platno: orchidea_pismo::Platno,
    kluc: KlucObrazu,
    stav: StavDomova,
}

/// H62: od čoho závisí celý obraz Domova – pri zmene sa obraz z pamäte zahodí (nie dokresľuje).
#[derive(Debug, Clone, Copy, PartialEq)]
struct KlucObrazu {
    sirka: usize,
    vyska: usize,
    mierka: f32,
    jazyk: orchidea_tv::texty::Jazyk,
    tema: &'static str,
    pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova,
    stupnica: StupnicaTv,
}

impl KlucObrazu {
    fn novy(v: &Vzhlad, stupnica: StupnicaTv, mierka: f32) -> KlucObrazu {
        KlucObrazu {
            sirka: (PLOCHA.0 * mierka).round() as usize,
            vyska: (PLOCHA.1 * mierka).round() as usize,
            mierka,
            jazyk: v.jazyk,
            tema: v.tema.meno,
            pozadie: v.pozadie,
            stupnica,
        }
    }
}

/// H62: stav Domova v obraze – čo sa môže zmeniť, kým je na obrazovke iná obrazovka. Verzia obsahu (C, H36) sa mení
/// s každou zmenou údajov okrem času, dátumu a počasia (tie majú vlastné položky) aj so stupnicou.
#[derive(Debug, Clone, PartialEq)]
struct StavDomova {
    verzia: u64,
    verzia_pocasia: u64,
    /// H394: plagáty radov Kinovne (prišiel plagát – len panel či rady, nie celý Domov)
    verzia_plagatov: u64,
    cas: Cas,
    datum: Datum,
    zamerany: orchidea_tv::PrvokDomova,
    posun: f32,
    potvrdenie: Option<bool>,
    /// H410: podmenu Zdrojov (zameraný zdroj) – ako okno „Vypnúť?“ celá obrazovka
    podmenu: Option<usize>,
    /// H410: posun radov plagátov (prvá viditeľná položka) – iný posun (napr. kláves Domov vráti rady na začiatok)
    /// = celá obrazovka; pri väčších plagátoch sa rady posúvajú častejšie
    posuny_radov: Vec<usize>,
}

impl StavDomova {
    fn z(d: &Domov) -> StavDomova {
        StavDomova {
            verzia: d.verzia(),
            verzia_pocasia: d.verzia_pocasia(),
            verzia_plagatov: d.verzia_plagatov(),
            cas: d.udaje().cas,
            datum: d.udaje().datum,
            zamerany: d.zamerany(),
            posun: d.posun(),
            potvrdenie: d.potvrdenie_vypnutia(),
            podmenu: d.podmenu_zdrojov(),
            posuny_radov: d.rady_plagatov().iter().map(|r| r.posun).collect(),
        }
    }
}

/// H70: kreslenie Domova od tejto dĺžky ide do záznamu rozpísané ([`riadok_pomaleho_kreslenia`]) – pohyb z pamäte
/// trvá 2–12 ms, celé kreslenie na 02 X96 okolo 800 ms.
const POMALE_KRESLENIE_DOMOVA: std::time::Duration = std::time::Duration::from_millis(150);

/// H70: riadok záznamu pomalého kreslenia Domova – celkom, skladanie (kreslenie kusov do obrazu v pamäti), prenos
/// do obrazového buffra, koľko kusov sa kreslilo znova (0 = všetko z pamäte kusov), či sa kreslil podklad, prečo
/// nie obraz z pamäte a či je to prvé kreslenie po prehrávaní.
#[allow(clippy::too_many_arguments)]
fn riadok_pomaleho_kreslenia(
    spolu_ms: u128,
    skladanie_ms: u128,
    prenos_ms: u128,
    obdlznikov: usize,
    kusov: usize,
    bez_podkladu: bool,
    dovod: Option<&str>,
    po_prehravani: bool,
) -> String {
    format!(
        "TV Domov: pomalé kreslenie {spolu_ms} ms – skladanie {skladanie_ms} ms (kusov kreslených {kusov}{}), \
         prenos {prenos_ms} ms ({obdlznikov} obdĺžnikov){}{} (H70)",
        if bez_podkladu { ", podklad nový" } else { "" },
        dovod.map(|d| format!(" · celé: {d}")).unwrap_or_default(),
        if po_prehravani { " · po prehrávaní" } else { "" }
    )
}

/// H62: oblasti Domova (body), ktoré sa od stavu `stary` zmenili – ako `Akcia::Prekresli` Domova C: hodiny
/// a dátum (Mozaika panel Dnes, po radoch hlavička, ak je na obrazovke), počasie (Mozaika prvok Počasie, po radoch
/// hlavička), zameranie (rozsah starého a nového prvku); iný obsah, posun obrazovky alebo okno „Vypnúť?“ celá
/// obrazovka. Prázdne = nič. Skúška `navrat_z_pamate_bod_po_bode_h62` overuje, že dokreslenie dá to isté ako celé
/// kreslenie.
fn oblast_zmeny(stary: &StavDomova, d: &Domov) -> Vec<orchidea_tv::navigacia::Obdlznik> {
    use orchidea_tv::navigacia::Obdlznik;
    let novy = StavDomova::z(d);
    if novy == *stary {
        return Vec::new();
    }
    let cela = vec![Obdlznik::novy(0.0, 0.0, PLOCHA.0, PLOCHA.1)];
    if novy.verzia != stary.verzia
        || novy.posun != stary.posun
        || novy.potvrdenie != stary.potvrdenie
        || novy.podmenu != stary.podmenu
        || novy.posuny_radov != stary.posuny_radov
    {
        return cela;
    }
    // po radoch: hlavička (hodiny, dátum, meniny, počasie) – kreslí sa len celá na obrazovke (posun 0)
    let hlavicka = |d: &Domov| match d.rozlozenie_riadkov() {
        None => None,
        Some(r) if d.posun() == 0.0 => {
            r.riadky.first().map(|&(_, dole)| Obdlznik::novy(0.0, 0.0, PLOCHA.0, dole))
        }
        Some(_) => None,
    };
    let index = |p: orchidea_tv::PrvokDomova| d.prvky().iter().position(|(q, _)| *q == p);
    let mut oblasti = Vec::new();
    if (novy.cas, novy.datum) != (stary.cas, stary.datum) {
        match d.rozlozenie_riadkov() {
            None => oblasti.push(d.panely()[orchidea_tv::domov::PANEL_DNES]),
            Some(_) => oblasti.extend(hlavicka(d)),
        }
    }
    // H394: nový plagát Kinovne – Mozaika dolné bloky (H410: Pokračovať v sledovaní a Novo pridané), po radoch celá
    // obrazovka (kusy z pamäte, nový len plagát)
    if novy.verzia_plagatov != stary.verzia_plagatov {
        match d.rozlozenie_riadkov() {
            None => oblasti.extend(d.panely()[orchidea_tv::domov::PRVY_BLOK..].iter().copied()),
            Some(_) => return cela,
        }
    }
    if novy.verzia_pocasia != stary.verzia_pocasia {
        match d.rozlozenie_riadkov() {
            None => match index(orchidea_tv::PrvokDomova::Pocasie) {
                Some(i) => oblasti.push(d.rozsah(i)),
                None => return cela,
            },
            Some(_) => oblasti.extend(hlavicka(d)),
        }
    }
    if novy.zamerany != stary.zamerany {
        for p in [stary.zamerany, novy.zamerany] {
            match index(p) {
                Some(i) => oblasti.push(d.rozsah(i)),
                None => return cela,
            }
        }
    }
    oblasti
}

/// H62: oblasti, ktoré sa prekrývajú, spojí do jednej (zjednotenie) – vzdialené ostanú zvlášť (po radoch hlavička
/// hore a zameraný prvok dole: jedno zjednotenie by bolo skoro celá obrazovka).
fn zluc_prekryvajuce(
    mut oblasti: Vec<orchidea_tv::navigacia::Obdlznik>,
) -> Vec<orchidea_tv::navigacia::Obdlznik> {
    let prekryva = |a: &orchidea_tv::navigacia::Obdlznik, b: &orchidea_tv::navigacia::Obdlznik| {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
    };
    let mut i = 0;
    while i < oblasti.len() {
        match (i + 1..oblasti.len()).find(|&j| prekryva(&oblasti[i], &oblasti[j])) {
            Some(j) => {
                let b = oblasti.swap_remove(j);
                oblasti[i] = zjednot(oblasti[i], b);
                // zjednotenie môže zasiahnuť aj skoršie – znova od začiatku
                i = 0;
            }
            None => i += 1,
        }
    }
    oblasti
}

/// H62: výrez `v` do plátna `ciel` od bodu `x0`, `y0` (orezané na plátno).
fn vloz_vyrez(ciel: &mut orchidea_pismo::Platno, v: &orchidea_pismo::Platno, x0: usize, y0: usize) {
    if x0 >= ciel.sirka || y0 >= ciel.vyska {
        return;
    }
    let sirka = v.sirka.min(ciel.sirka - x0);
    for y in 0..v.vyska.min(ciel.vyska - y0) {
        let z = (y0 + y) * ciel.sirka + x0;
        ciel.body[z..z + sirka].copy_from_slice(&v.body[y * v.sirka..y * v.sirka + sirka]);
    }
}

impl PamatDomova {
    /// Prázdna pamäť pre mierku `mierka` (nič nealokuje).
    fn nova(mierka: f32) -> PamatDomova {
        PamatDomova {
            mierka,
            sirka: (PLOCHA.0 * mierka).round() as usize,
            vyska: (PLOCHA.1 * mierka).round() as usize,
            podklad: None,
            obraz: None,
        }
    }

    /// Pamäť zatvorenej obrazovky pre novú s mierkou `mierka`: rovnaký rozmer plátna – prevezme sa (`true`), inak
    /// prázdna.
    fn prevezmi(odlozena: Option<PamatDomova>, mierka: f32) -> (PamatDomova, bool) {
        let nova = PamatDomova::nova(mierka);
        match odlozena {
            Some(p) if p.mierka == mierka && (p.sirka, p.vyska) == (nova.sirka, nova.vyska) => {
                let s_obrazom = p.obraz.is_some();
                (p, s_obrazom)
            }
            _ => (nova, false),
        }
    }

    /// H70: prečo sa Domov z pamäte nedá vziať ako je – obraz chýba, iný kľúč ([`KlucObrazu`]) alebo stav, pri ktorom
    /// dokreslenie zloží celú obrazovku ([`oblast_zmeny`]); `None` = obraz platí a dokreslí sa len zmena.
    fn dovod_celeho(&self, d: &Domov, v: &Vzhlad) -> Option<&'static str> {
        let Some(ob) = &self.obraz else { return Some("pamäť bez obrazu") };
        let k = KlucObrazu::novy(v, *d.stupnica(), self.mierka);
        let o = &ob.kluc;
        let s = StavDomova::z(d);
        Some(if (o.sirka, o.vyska, o.mierka) != (k.sirka, k.vyska, k.mierka) {
            "iný rozmer alebo mierka"
        } else if o.jazyk != k.jazyk {
            "iný jazyk"
        } else if o.tema != k.tema || o.pozadie != k.pozadie {
            "iná téma alebo pozadie"
        } else if o.stupnica != k.stupnica {
            "iná stupnica písma"
        } else if s.verzia != ob.stav.verzia {
            "iná verzia obsahu (údaje, dlaždica)"
        } else if s.posun != ob.stav.posun {
            "iný posun obrazovky"
        } else if s.potvrdenie != ob.stav.potvrdenie {
            "okno Vypnúť"
        } else {
            return None;
        })
    }

    /// Obraz z pamäte platí pre Domov `d` vo vzhľade `v` (rovnaký rozmer, jazyk, téma, pozadie, stupnica).
    fn plati(&self, d: &Domov, v: &Vzhlad) -> bool {
        self.obraz.as_ref().is_some_and(|o| o.kluc == KlucObrazu::novy(v, *d.stupnica(), self.mierka))
    }

    /// Zloží do obrazu v pamäti oblasti, ktoré sa od neho zmenili ([`oblast_zmeny`]), a `oblast` volajúceho (zmena
    /// zamerania); vráti obdĺžniky na prenos (body plátna: x0, y0, x1, y1). Neplatný obraz (iný [`KlucObrazu`]) sa
    /// zahodí a Domov sa zloží celý. Prázdne = obraz už ukazuje stav `d` (nič na prenos).
    fn dokresli(
        &mut self,
        d: &Domov,
        v: &Vzhlad,
        oblast: Option<orchidea_tv::navigacia::Obdlznik>,
    ) -> Vec<(usize, usize, usize, usize)> {
        let kluc = KlucObrazu::novy(v, *d.stupnica(), self.mierka);
        let cela = orchidea_tv::navigacia::Obdlznik::novy(0.0, 0.0, PLOCHA.0, PLOCHA.1);
        let oblasti = match &self.obraz {
            Some(ob) if ob.kluc == kluc => {
                let mut o = oblast_zmeny(&ob.stav, d);
                o.extend(oblast);
                zluc_prekryvajuce(o)
            }
            _ => {
                self.obraz = None;
                vec![cela]
            }
        };
        oblasti.into_iter().map(|o| self.zloz(d, v, kluc, o)).collect()
    }

    /// Jedna oblasť `o` (body) do obrazu v pamäti (bez obrazu – celé plátno sa ním stane); obdĺžnik v bodoch plátna.
    fn zloz(
        &mut self,
        d: &Domov,
        v: &Vzhlad,
        kluc: KlucObrazu,
        o: orchidea_tv::navigacia::Obdlznik,
    ) -> (usize, usize, usize, usize) {
        let mierka = self.mierka;
        let p = self.podklad.get_or_insert_with(|| kreslenie::podklad(d, v, mierka));
        let (r, vyrez) = kreslenie::oblast(d, v, p, o);
        let x0 = ((r.x * mierka).round().max(0.0) as usize).min(self.sirka);
        let y0 = ((r.y * mierka).round().max(0.0) as usize).min(self.vyska);
        let (x1, y1) = ((x0 + vyrez.sirka).min(self.sirka), (y0 + vyrez.vyska).min(self.vyska));
        let stav = StavDomova::z(d);
        match &mut self.obraz {
            Some(ob) => {
                vloz_vyrez(&mut ob.platno, &vyrez, x0, y0);
                ob.stav = stav;
            }
            // celé plátno (prvé kreslenie) – výrez sa stane obrazom v pamäti bez kópie
            None if (x0, y0, vyrez.sirka, vyrez.vyska) == (0, 0, self.sirka, self.vyska) => {
                self.obraz = Some(ObrazDomova { platno: vyrez, kluc, stav });
            }
            None => {
                let mut platno = orchidea_pismo::Platno::nove(self.sirka, self.vyska, 0);
                vloz_vyrez(&mut platno, &vyrez, x0, y0);
                // časť plátna by chýbala – obraz nesmie platiť pre návrat (len pre tento prenos; kľúč neplatný)
                let kluc = if (x0, y0, x1, y1) == (0, 0, self.sirka, self.vyska) {
                    kluc
                } else {
                    KlucObrazu { sirka: 0, ..kluc }
                };
                self.obraz = Some(ObrazDomova { platno, kluc, stav });
            }
        }
        (x0, y0, x1, y1)
    }

    /// H62: Domov bez počasia (pod oknom Počasia) celý – zložený z uložených kusov podkladu (obraz Domova v pamäti
    /// sa nemení); kreslič s plátnom celej obrazovky pre C `podklad_pocasia_na`.
    fn domov_bez_pocasia(&mut self, d: &Domov, v: &Vzhlad) -> orchidea_vzhlad::kreslic::Kreslic {
        let bez;
        let d = if d.udaje().pocasie == PocasieDomova::Bez {
            d
        } else {
            bez = kreslenie::bez_pocasia(d);
            &bez
        };
        let mierka = self.mierka;
        let p = self.podklad.get_or_insert_with(|| kreslenie::podklad(d, v, mierka));
        let cela = orchidea_tv::navigacia::Obdlznik::novy(0.0, 0.0, PLOCHA.0, PLOCHA.1);
        let (_, vyrez) = kreslenie::oblast(d, v, p, cela);
        // kreslič bez vlastného plátna (žiadna pamäť 8 MB navyše) – plátno je zložený Domov
        let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(0.0, 0.0, mierka, 0);
        k.p = vyrez;
        k
    }
}

/// H62: obraz Domova pre návrat po aplikácii hybridu – Domov skončí a po hybride sa spustí znova ako nový proces;
/// obraz je len v RAM (`/run` je tmpfs), nikam nejde a po prečítaní sa hneď zmaže.
const OBRAZ_PO_HYBRIDE: &str = "/run/sklenik/domov-obraz";
const HLAVICKA_OBRAZU: &str = "ORCHIDEA DOMOV H62";
/// H62: do `/run` najviac plátno 1920 × 1080 (8,3 MB) – pri 4K Ostrej (33 MB) sa neukladá: počas hybridu
/// potrebuje pamäť hybrid [H].
const NAJVIAC_BODOV_PO_HYBRIDE: usize = 1920 * 1080;

/// H62: obraz `p` s kľúčom `kluc` do súboru `cesta` (práva 0600, najprv dočasný súbor, potom premenovanie).
/// `Ok(false)` = obraz je väčší ako [`NAJVIAC_BODOV_PO_HYBRIDE`] (neukladá sa).
fn zapis_obraz(cesta: &Path, kluc: &KlucObrazu, p: &orchidea_pismo::Platno) -> std::io::Result<bool> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let _ = std::fs::remove_file(cesta);
    if p.body.len() > NAJVIAC_BODOV_PO_HYBRIDE {
        return Ok(false);
    }
    if let Some(r) = cesta.parent() {
        std::fs::create_dir_all(r)?;
    }
    let docasny = cesta.with_extension("novy");
    let subor =
        std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&docasny)?;
    let mut w = std::io::BufWriter::with_capacity(1 << 16, subor);
    write!(w, "{HLAVICKA_OBRAZU}\n{kluc:?}\n{} {}\n", p.sirka, p.vyska)?;
    let mut bajty = Vec::with_capacity(p.sirka * 4);
    for riadok in p.body.chunks(p.sirka.max(1)) {
        bajty.clear();
        bajty.extend(riadok.iter().flat_map(|b| b.to_le_bytes()));
        w.write_all(&bajty)?;
    }
    w.flush()?;
    drop(w);
    std::fs::rename(&docasny, cesta)?;
    Ok(true)
}

/// H62: obraz zo súboru `cesta`, ak má rovnaký kľúč `kluc` (rozmer, mierka, jazyk, téma, písmo – inak `None`);
/// súbor sa zmaže vždy (obraz sa ukáže najviac raz).
fn citaj_obraz(cesta: &Path, kluc: &KlucObrazu) -> Option<orchidea_pismo::Platno> {
    let data = std::fs::read(cesta).ok();
    let _ = std::fs::remove_file(cesta);
    let data = data?;
    let mut casti = data.splitn(4, |&b| b == b'\n');
    let (hlavicka, k, rozmer, body) = (casti.next()?, casti.next()?, casti.next()?, casti.next()?);
    if hlavicka != HLAVICKA_OBRAZU.as_bytes() || k != format!("{kluc:?}").as_bytes() {
        return None;
    }
    let rozmer = std::str::from_utf8(rozmer).ok()?;
    let (sirka, vyska) = rozmer.split_once(' ')?;
    let (sirka, vyska): (usize, usize) = (sirka.parse().ok()?, vyska.parse().ok()?);
    if (sirka, vyska) != (kluc.sirka, kluc.vyska) || body.len() != sirka * vyska * 4 {
        return None;
    }
    let mut p = orchidea_pismo::Platno::nove(sirka, vyska, 0);
    for (b, z) in p.body.iter_mut().zip(body.chunks_exact(4)) {
        *b = u32::from_le_bytes([z[0], z[1], z[2], z[3]]);
    }
    Some(p)
}

/// H57: obdĺžnik `o` (body 1920 × 1080) v bodoch plátna `sirka × vyska` v mierke `m` – zaokrúhlený von, orezaný na
/// plátno: (x0, y0, x1, y1).
fn obdlznik_bodov(
    o: orchidea_tv::navigacia::Obdlznik,
    m: f32,
    sirka: usize,
    vyska: usize,
) -> (usize, usize, usize, usize) {
    let x0 = ((o.x * m).floor().max(0.0) as usize).min(sirka);
    let y0 = ((o.y * m).floor().max(0.0) as usize).min(vyska);
    let x1 = (((o.x + o.w) * m).ceil().max(0.0) as usize).clamp(x0, sirka);
    let y1 = (((o.y + o.h) * m).ceil().max(0.0) as usize).clamp(y0, vyska);
    (x0, y0, x1, y1)
}

/// H57: obdĺžnik `r` (body plátna) z `zdroj` do `ciel` – obe celé plátna so šírkou `sirka`.
fn obnov_obdlznik(
    ciel: &mut [u32],
    zdroj: &[u32],
    sirka: usize,
    (x0, y0, x1, y1): (usize, usize, usize, usize),
) {
    for y in y0..y1 {
        let z = y * sirka;
        ciel[z + x0..z + x1].copy_from_slice(&zdroj[z + x0..z + x1]);
    }
}

/// H57: z plátna `p` len obdĺžnik `r` (body plátna) na to isté miesto pamäte XRGB8888 (`riadok` bajtov na riadok,
/// `w × h` bodov) – orezané na buffer; H130: posunuté o `posun` bodov (obrazovka v strede širšej snímky, inak 0).
fn prenes_obdlznik_do(
    pamat: &mut [u8],
    riadok: usize,
    w: usize,
    h: usize,
    p: &orchidea_pismo::Platno,
    (x0, y0, x1, y1): (usize, usize, usize, usize),
    posun: usize,
) {
    let x1 = x1.min(w.saturating_sub(posun)).min(p.sirka);
    let y1 = y1.min(h).min(p.vyska);
    if x0 >= x1 {
        return;
    }
    for y in y0..y1 {
        let zac = y * riadok + (x0 + posun) * 4;
        let Some(ciel) = pamat.get_mut(zac..zac + (x1 - x0) * 4) else { return };
        for (b, z) in ciel.chunks_exact_mut(4).zip(&p.body[y * p.sirka + x0..y * p.sirka + x1]) {
            b.copy_from_slice(&z.to_le_bytes());
        }
    }
}

/// H36: meno obrazovky v riadku merania podľa pohybu na Domove – `cast`: kreslí sa len oblasť (inak celý Domov);
/// `predtym` a `teraz`: posun obrazovky a riadok (y) zameraného prvku.
fn druh_pohybu(cast: bool, predtym: Option<(f32, f32)>, teraz: (f32, f32)) -> &'static str {
    match predtym {
        Some((posun, _)) if cast && posun != teraz.0 => "Domov, posun obrazovky",
        Some((_, y)) if cast && y != teraz.1 => "Domov, zmena radu",
        Some(_) if cast => "Domov, v rade",
        _ => "Domov",
    }
}

/// H57: najmenší obdĺžnik (body), ktorý obsahuje oba – oblasť niekoľkých zlúčených posunov zamerania na Domove.
fn zjednot(
    a: orchidea_tv::navigacia::Obdlznik,
    b: orchidea_tv::navigacia::Obdlznik,
) -> orchidea_tv::navigacia::Obdlznik {
    let (x0, y0) = (a.x.min(b.x), a.y.min(b.y));
    let (x1, y1) = ((a.x + a.w).max(b.x + b.w), (a.y + a.h).max(b.y + b.h));
    orchidea_tv::navigacia::Obdlznik::novy(x0, y0, x1 - x0, y1 - y0)
}

/// **H130:** čierne pásy po bokoch obrazovky v strede širšej snímky – stĺpce `0..od` a `po..w` pamäte XRGB8888.
fn vycisti_pasy(pamat: &mut [u8], riadok: usize, w: usize, h: usize, od: usize, po: usize) {
    let po = po.min(w);
    for y in 0..h {
        let zac = y * riadok;
        for (a, b) in [(0, od.min(w)), (po, w)] {
            if let Some(c) = pamat.get_mut(zac + a * 4..zac + b * 4) {
                c.fill(0);
            }
        }
    }
}

/// Plátno `p` (0xRRGGBB) do pamäte XRGB8888 (`riadok` bajtov na riadok, `w × h` bodov) od bodu `x0`, `y0`.
fn prenes_do(
    pamat: &mut [u8],
    riadok: usize,
    w: usize,
    h: usize,
    p: &orchidea_pismo::Platno,
    x0: usize,
    y0: usize,
) {
    if x0 >= w || y0 >= h {
        return;
    }
    let sirka = p.sirka.min(w - x0);
    for y in 0..p.vyska.min(h - y0) {
        let zac = (y0 + y) * riadok + x0 * 4;
        let Some(ciel) = pamat.get_mut(zac..zac + sirka * 4) else { return };
        for (b, z) in ciel.chunks_exact_mut(4).zip(&p.body[y * p.sirka..y * p.sirka + sirka]) {
            b.copy_from_slice(&z.to_le_bytes());
        }
    }
}

/// H96: kláves prijatý vláknom vstupu, ktorý slučka ešte nespracovala (v kanáli alebo odložený pri zlučovaní).
fn kluc_caka() -> bool {
    odozva().kluc_caka()
}

/// H27: slučka obrazovky vybrala z kanála správu – pri klávese začína meranie odozvy. H57: iná správa (sieť,
/// vlákno) po klávese bez obrazu sa poznačí (obraz čakal na údaje). **H497:** `false` = OK, ▶ alebo Späť stlačené skôr,
/// než človek videl terajšiu obrazovku – nevykoná sa (`ovladanie::brana`).
fn zaznac_vstup<E>(prijate: &Result<Vstup, E>) -> bool {
    use crate::ovladanie::brana;
    let teraz = std::time::Instant::now();
    match prijate {
        Ok(x @ (Vstup::Klaves(..) | Vstup::Tlacidlo(_))) => {
            let t = match x {
                Vstup::Tlacidlo(t) => Some(*t),
                Vstup::Klaves(kod, _) => ovladac::z_klavesu(*kod),
                _ => None,
            };
            let mut o = odozva();
            if !brana::pusti(t, o.prijate.front().copied(), o.prijate.len(), teraz) {
                o.prijate.pop_front();
                return false;
            }
            o.vybrany(teraz);
        }
        Ok(Vstup::Obraz(_) | Vstup::Setric | Vstup::Koniec) => {}
        Err(_) => brana::bez_klavesu(),
        Ok(x) => {
            brana::bez_klavesu();
            match x {
                Vstup::Prehravac(r) => brana::riadok_filmu(r),
                Vstup::PrehravacKoniec => brana::film_skoncil(),
                _ => {}
            }
            odozva().sprava(teraz);
        }
    }
    true
}

/// H497: súhrn ovládania (raz za 10 min, len keď sa stláčalo) – pri prebudení slučky, ktoré aj tak je.
fn suhrn_ovladania() {
    if let Some(r) = crate::ovladanie::brana::suhrn(std::time::Instant::now()) {
        println!("{r}");
    }
}

/// H57: správa odložená pri zlučovaní (plagáty H42, klávesy H57) – vybraná z kanála skôr, spracuje sa až teraz;
/// meranie odozvy klávesu začína až tu (pri odložení by prepísalo meranie klávesu, ktorý ešte čaká na obraz).
fn z_odlozenych(navyse: &mut Option<Vstup>) -> Option<Vstup> {
    let x: Result<Vstup, ()> = Ok(navyse.take()?);
    if zaznac_vstup(&x) { x.ok() } else { None }
}

/// H57: smerové tlačidlo – šípky a o stranu; pri podržaní sa opakuje (ovládač aj klávesnica), čakajúce sa zlúčia.
fn smerove(t: Tlacidlo) -> bool {
    matches!(
        t,
        Tlacidlo::Hore
            | Tlacidlo::Dole
            | Tlacidlo::Vlavo
            | Tlacidlo::Vpravo
            | Tlacidlo::StranaHore
            | Tlacidlo::StranaDole
    )
}

/// H57 (vlastník 7. 12.: „pohyb po menu musí byť svižný“): ďalší **už čakajúci** smerový kláves (tlačidlo
/// ovládača alebo šípka klávesnice) – volajúci ho vybaví bez kreslenia a nakreslí raz po celom rade. Podržaná
/// šípka tak nečaká na kreslenie každého medzikroku (denník 6. 12.: IPTV na 02 – 6 klávesov za sekundu, každý
/// ~175 ms kreslenia, posledný čakal 534 ms) a zameranie po pustení nebeží ďalej. Nečaká sa nič – len to, čo už je
/// v kanáli. Iná správa sa odloží do `navyse` (spracuje sa po kreslení) a vráti sa `None`. Volajúci sa nesmie
/// pýtať pri písaní textu (kláves je vtedy znak).
fn dalsi_smerovy(vstup: &mpsc::Receiver<Vstup>, navyse: &mut Option<Vstup>) -> Option<Tlacidlo> {
    if navyse.is_some() {
        return None;
    }
    let x = vyber_hned(vstup).ok()?;
    let t = match &x {
        Vstup::Tlacidlo(t) => Some(*t),
        Vstup::Klaves(kod, _) => ovladac::z_klavesu(*kod),
        _ => None,
    };
    match t {
        Some(t) if smerove(t) => {
            odozva().zluceny(std::time::Instant::now());
            crate::ovladanie::brana::zlucena();
            Some(t)
        }
        _ => {
            *navyse = Some(x);
            None
        }
    }
}

/// H57: ďalší čakajúci smerový kláves ako kláves obrazovky (pozri [`dalsi_smerovy`]).
fn dalsi_smerovy_kluc(vstup: &mpsc::Receiver<Vstup>, navyse: &mut Option<Vstup>) -> Option<Kluc> {
    dalsi_smerovy(vstup, navyse).and_then(kluc_domova)
}

/// H43: hlavná slučka začína čakať na vstup – odpoveď na čakajúcu otázku `ZIJES` (len s otvorenou obrazovkou).
fn zacni_cakanie() {
    if POTVRDENIE.zacni_cakanie() {
        println!("{ODPOVED_ZIJEM}");
    }
}

/// Správa z kanála slučky (čaká najviac `cakaj`) – H27: so zápisom začiatku merania odozvy.
fn prijmi_do(vstup: &mpsc::Receiver<Vstup>, cakaj: Duration) -> Result<Vstup, mpsc::RecvTimeoutError> {
    zacni_cakanie();
    let do_kedy = std::time::Instant::now() + cakaj;
    let r = loop {
        let r = vstup.recv_timeout(do_kedy.saturating_duration_since(std::time::Instant::now()));
        if zaznac_vstup(&r) {
            break r;
        }
    };
    POTVRDENIE.skonci_cakanie();
    suhrn_ovladania();
    // H70: obraz po časovači nie je odpoveď na kláves bez obrazu (`SledovanieOdozvy::casovac`)
    if matches!(r, Err(mpsc::RecvTimeoutError::Timeout)) {
        odozva().casovac();
    }
    r
}

/// Správa z kanála slučky (čaká bez obmedzenia) – H27: so zápisom začiatku merania odozvy.
fn prijmi(vstup: &mpsc::Receiver<Vstup>) -> Result<Vstup, mpsc::RecvError> {
    zacni_cakanie();
    let r = loop {
        let r = vstup.recv();
        if zaznac_vstup(&r) {
            break r;
        }
    };
    POTVRDENIE.skonci_cakanie();
    suhrn_ovladania();
    r
}

/// Správa z kanála slučky bez čakania – H27: so zápisom začiatku merania odozvy.
fn prijmi_hned(vstup: &mpsc::Receiver<Vstup>) -> Result<Vstup, mpsc::TryRecvError> {
    loop {
        let r = vyber_hned(vstup);
        if zaznac_vstup(&r) {
            return r;
        }
    }
}

/// H57: správa z kanála bez čakania a bez merania – pri zlučovaní (plagáty, klávesy); odložená správa sa zmeria
/// až pri spracovaní ([`z_odlozenych`]).
fn vyber_hned(vstup: &mpsc::Receiver<Vstup>) -> Result<Vstup, mpsc::TryRecvError> {
    zacni_cakanie();
    let r = vstup.try_recv();
    POTVRDENIE.skonci_cakanie();
    r
}

/// H42: plagáty, ktoré už čakajú v kanáli hneď za prvým (bez čakania) – relácia ich vloží všetky a obrazovka sa
/// prekreslí **raz** (predtým celé prekreslenie po každom plagáte, 26 ms na x86, X96 [H] 5–8× viac – pohyb čakal).
/// Prvá iná správa (kláves) sa vráti a spracuje hneď po kreslení (H57: meranie klávesu až vtedy – [`z_odlozenych`]).
fn dalsie_plagaty(
    vstup: &mpsc::Receiver<Vstup>,
    je_plagat: fn(&Vstup) -> bool,
) -> (Vec<Vstup>, Option<Vstup>) {
    let mut v = Vec::new();
    while v.len() < 64 {
        match vyber_hned(vstup) {
            Ok(x) if je_plagat(&x) => v.push(x),
            Ok(x) => return (v, Some(x)),
            Err(_) => break,
        }
    }
    (v, None)
}

fn je_plagat_s3(x: &Vstup) -> bool {
    matches!(x, Vstup::S3(crate::s3::SpravaS3::Obrazok(..)))
}

/// Údaje vlákna IPTV, ktoré len dopĺňajú obsah (plagáty, logá; H82: aj teraz/ďalej) – zlúčia sa do jedného kreslenia
/// a to sa odloží, kým vlastník stláča klávesy.
fn je_plagat_iptv(x: &Vstup) -> bool {
    use crate::iptv::SpravaIptv as S;
    matches!(x, Vstup::Iptv(S::VodPlagat(..) | S::VodPlagatDetailu(_) | S::Logo(..) | S::Program { .. }))
}

fn je_plagat_doplnkov(x: &Vstup) -> bool {
    matches!(x, Vstup::Doplnky(crate::doplnky_tv::SpravaVlakna::Plagat { .. }))
}

/// Poistka (skúška IPTV na 02, 6. 12. 13:57 – po chybe prehrávača čierna obrazovka a nefungoval ani Domov): prehrávač,
/// ktorý po Stop, Domov alebo chybe (`FILM_CHYBA`) neskončí do tohto času, relácia ukončí – zoznam staníc alebo
/// detail sa vráti a ovládač funguje.
const POISTKA_PREHRAVACA: Duration = Duration::from_secs(3);

/// Príjem v slučke prehrávača s termínom poistky: `Err(true)` = termín poistky prešiel, `Err(false)` = kanál zavretý.
fn prijmi_s_poistkou(
    vstup: &mpsc::Receiver<Vstup>,
    zastavit_od: Option<std::time::Instant>,
) -> Result<Vstup, bool> {
    match zastavit_od {
        Some(t) => match prijmi_do(
            vstup,
            (t + POISTKA_PREHRAVACA).saturating_duration_since(std::time::Instant::now()),
        ) {
            Ok(x) => Ok(x),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(true),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(false),
        },
        None => prijmi(vstup).map_err(|_| false),
    }
}

/// **H195, H196 D2:** poistka prehrávača v hostiteľovi – Stop, Domov, chyba alebo nový film spustí odpočet; po
/// [`POISTKA_PREHRAVACA`] SIGKILL, po ďalšom [`POISTKA_PREHRAVACA`] sa proces, ktorý ani potom neskončil (stav D –
/// zaseknuté volanie jadra), opustí. Opakované Stop/Domov odpočet nepredĺži; po SIGKILL ho už nič nevynuluje
/// (predtým každé Stop po poistke znova SIGKILL a opustenie o 3 s ďalej – pri stláčaní Stop nikdy).
#[derive(Debug, Default)]
struct PoistkaPrehravaca {
    zastavit_od: Option<std::time::Instant>,
    zabity_od: Option<std::time::Instant>,
}

/// Čo urobiť s prehrávačom po termíne poistky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KrokPoistky {
    Nic,
    /// SIGKILL
    Zabi,
    /// opustiť (stav D)
    Opusti,
}

impl PoistkaPrehravaca {
    /// Stop, Domov, chyba prehrávača, nový film: odpočet do SIGKILL (len prvý raz; po SIGKILL nič).
    fn zastav(&mut self, teraz: std::time::Instant) {
        if self.zabity_od.is_none() {
            self.zastavit_od.get_or_insert(teraz);
        }
    }

    /// Začiatok bežiaceho odpočtu (termín = začiatok + [`POISTKA_PREHRAVACA`]) – pre [`prijmi_s_poistkou`].
    fn od(&self) -> Option<std::time::Instant> {
        self.zastavit_od.or(self.zabity_od)
    }

    /// Termín poistky, ak beží.
    fn termin(&self) -> Option<std::time::Instant> {
        self.od().map(|t| t + POISTKA_PREHRAVACA)
    }

    fn krok(&mut self, teraz: std::time::Instant) -> KrokPoistky {
        match (self.zastavit_od, self.zabity_od) {
            (Some(t), _) if teraz >= t + POISTKA_PREHRAVACA => {
                self.zastavit_od = None;
                self.zabity_od.get_or_insert(teraz);
                KrokPoistky::Zabi
            }
            (None, Some(t)) if teraz >= t + POISTKA_PREHRAVACA => KrokPoistky::Opusti,
            _ => KrokPoistky::Nic,
        }
    }
}

/// **H196 D1:** výstup prehrávača po riadkoch do kanála slučky (`Vstup::Prehravac`, na konci
/// `Vstup::PrehravacKoniec`). Vráti príznak opustenia: po ňom vlákno nič nepošle – ani riadky, ani koniec (opustený
/// prehrávač, ktorý raz skončí, by inak ukončil slučku ďalšieho filmu či stanice a Domov by čakal na živý prehrávač).
fn citaj_vystup_prehravaca(
    vystup: impl std::io::Read + Send + 'static,
    tx: mpsc::Sender<Vstup>,
    meno: &str,
) -> std::io::Result<std::sync::Arc<AtomicBool>> {
    use std::io::BufRead;
    let opusteny = std::sync::Arc::new(AtomicBool::new(false));
    let o = std::sync::Arc::clone(&opusteny);
    // H497: OK, ktoré ešte čakalo v rade, film po prvej snímke nepozastaví (hudba LÝRY obrazovku nemení)
    if let "prehravac-s3" | "prehravac-prud" = meno {
        crate::ovladanie::brana::film_otvara(meno == "prehravac-prud");
    }
    std::thread::Builder::new().name(meno.into()).spawn(move || {
        for r in std::io::BufReader::new(vystup).lines().map_while(Result::ok) {
            // H205 D1: prehrávač stanice žiada obrazovku – zoznam staníc sa už nekreslí (riadok ide prednostne)
            if r.trim() == crate::prehravac_prud::RIADOK_ZIADOST_OBRAZOVKY {
                ZIADOST_OBRAZOVKY.store(true, Ordering::Relaxed);
            }
            if o.load(Ordering::Relaxed) || tx.send(Vstup::Prehravac(r)).is_err() {
                return;
            }
        }
        if !o.load(Ordering::Relaxed) {
            let _ = tx.send(Vstup::PrehravacKoniec);
        }
    })?;
    Ok(opusteny)
}

/// **H195:** riadok záznamu – prehrávač neskončil ani do [`POISTKA_PREHRAVACA`] po SIGKILL (proces v stave D:
/// zaseknuté volanie jadra, napr. ovládač dekodéra alebo obrazovky) – hostiteľ ho opustí a vráti obrazovku
/// (10. 12. 17:39 na 02: film stál, Domov čakal na prehrávač do reštartu napájaním).
fn riadok_opusteneho(kto: &str) -> String {
    format!(
        "TV {kto}: prehrávač neskončil ani {} s po SIGKILL (zaseknuté volanie jadra) – opustený, návrat (H195)",
        POISTKA_PREHRAVACA.as_secs()
    )
}

/// H195, H196 D7: riadok opustenia do záznamu aj do denníka na karte. **H198 N1:** hneď aj riadok pre správcu
/// systému `OPUSTENY_PREHRAVAC pid=<n>` – o reštarte rozhoduje správca (proces Domova môže hneď potom skončiť:
/// obrazovku drží opustený prehrávač, `Obrazovka::otvor` zlyhá, alebo ho zabije poistka H43).
fn zaznam_opusteneho(kto: &str, pid: u32) {
    let r = riadok_opusteneho(kto);
    println!("{r}");
    println!("{RIADOK_OPUSTENY} pid={pid}");
    do_dennika_karty(r);
}

/// **H198 N1:** riadok Domova pre správcu systému – prehrávač s týmto pid bol opustený (stav D po SIGKILL).
const RIADOK_OPUSTENY: &str = "OPUSTENY_PREHRAVAC";
/// **H196 D3 (rozhodnutie A 10. 12.):** opustený prehrávač, ktorý po takom čase ešte žije (stav D), drží kartu obrazu
/// (vlastník DRM), dekodér V4L2 aj zvuk – Domov obrazovku ani dekodér nedostane → riadený reštart (rozhoduje správca).
const LEHOTA_OPUSTENEHO: Duration = Duration::from_secs(10);

/// **H198 N1:** správca – opustené prehrávače (pid, kedy) z riadkov Domova; tie, ktoré už nežijú (`zije`), zabudne.
/// Vráti dôvod riadeného reštartu: niektorý žije [`LEHOTA_OPUSTENEHO`] po opustení, alebo žijú dva naraz (najviac 1).
/// Po rozhodnutí zoznam vyprázdni (žiadosť raz).
fn rozhodni_opustene(
    opustene: &mut Vec<(i32, Instant)>,
    teraz: Instant,
    zije: impl Fn(i32) -> bool,
) -> Option<String> {
    opustene.retain(|&(pid, _)| zije(pid));
    let dovod = if opustene.len() >= 2 {
        Some(format!("{} opustené prehrávače v stave D (zaseknuté volanie jadra)", opustene.len()))
    } else {
        opustene.iter().find(|(_, od)| teraz.saturating_duration_since(*od) >= LEHOTA_OPUSTENEHO).map(|(pid, od)| {
            format!(
                "opustený prehrávač (pid {pid}) je {} s po opustení stále v stave D – drží obrazovku, dekodér a zvuk",
                teraz.saturating_duration_since(*od).as_secs()
            )
        })
    };
    if dovod.is_some() {
        opustene.clear();
    }
    dovod
}

/// **H198 N1:** žije proces `pid` (je v `/proc`, nie zombie)?
pub fn proces_zije(pid: i32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|s| stav_a_skupina(&s))
        .is_some_and(|(stav, _)| stav != 'Z' && stav != 'X')
}

/// **H195:** pozbiera skončený proces prehrávača; opustený (stav D) vo vlastnom vlákne – slučka Domova naň nečaká.
/// Skončí → riadok s časom (o reštarte rozhoduje správca – H198 N1).
fn pozbieraj_prehravac(mut dieta: std::process::Child, opusteny: bool) {
    if !opusteny {
        let _ = dieta.wait();
        return;
    }
    let vlakno = std::thread::Builder::new().name("opusteny-prehravac".into()).spawn(move || {
        let od = std::time::Instant::now();
        let _ = dieta.wait();
        println!("TV: opustený prehrávač skončil {} ms po opustení (H196)", od.elapsed().as_millis());
    });
    if vlakno.is_err() {
        println!("TV: vlákno na opustený prehrávač sa nespustilo – ostane nepozbieraný");
    }
}

/// **H196 D7:** priečinok miestneho denníka na dátovom oddiele karty (bez neho `DENNIK/` na 1. oddiele).
const PRIECINOK_DENNIKA: &str = "ORCHIDEA/DENNIK";
const SUBOR_DENNIKA: &str = "PREHRAVAC.TXT";
/// **H196 D7:** najväčší denník – potom ide do `PREHRAVAC.1.TXT` (predošlý preč) a začne sa nový.
const NAJVIAC_DENNIKA: u64 = 256 << 10;
/// **H196 D7:** najviac riadkov za beh Domova (opakovaná chyba stanice nezaťaží kartu).
const NAJVIAC_RIADKOV_DENNIKA: usize = 64;
static RIADKOV_DENNIKA: AtomicUsize = AtomicUsize::new(0);

/// **H196 D7 (rozhodnutie A 10. 12.):** riadok aj do miestneho denníka na karte (`ORCHIDEA/DENNIK/PREHRAVAC.TXT`) –
/// zaseknutie, chyba prehrávača, opustenie a žiadosť o reštart sa prečítajú aj po vytiahnutí napájania, keď cesta
/// k zberaču stojí (10. 12. 17:39: z 02 neprišiel 9 min ani jeden riadok). Vo vlastnom vlákne (slučka nečaká na
/// kartu), čas v sekundách od 1. 1. 1970 a od štartu.
fn do_dennika_karty(riadok: String) {
    if RIADKOV_DENNIKA.fetch_add(1, Ordering::Relaxed) >= NAJVIAC_RIADKOV_DENNIKA {
        return;
    }
    let _ = std::thread::Builder::new().name("dennik-karty".into()).spawn(move || {
        let Some(d) = crate::s3::disk_karty() else { return };
        let Ok(o) = crate::s3::OddielKarty::spustacieho_disku(&d) else { return };
        let otv =
            if o.ma_datovy() { o.otvor_na_datovom(PRIECINOK_DENNIKA) } else { o.otvor_priecinok("DENNIK") };
        let Ok(otv) = otv else { return };
        let cesta = otv.priecinok().join(SUBOR_DENNIKA);
        if std::fs::metadata(&cesta).is_ok_and(|m| m.len() > NAJVIAC_DENNIKA) {
            let _ = std::fs::rename(&cesta, otv.priecinok().join("PREHRAVAC.1.TXT"));
        }
        let cas =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let hore = std::fs::read_to_string("/proc/uptime")
            .ok()
            .and_then(|t| t.split_whitespace().next().and_then(|s| s.parse::<f64>().ok()))
            .map_or(0, |s| s as u64);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&cesta) {
            use std::io::Write;
            let _ = f.write_all(format!("{cas} +{hore}s {riadok}\r\n").as_bytes());
            let _ = f.sync_all();
        }
    });
}

/// **H196 D7:** riadky prehrávača, ktoré idú aj do denníka na karte – zaseknutie slučky a chyba prehrávača.
fn riadok_do_dennika_karty(r: &str) -> bool {
    !r.contains("://") && (r.starts_with("FILM_ZASEKNUTIE ") || chyba_prehravaca(r))
}

/// Riadok prehrávača hlási chybu, po ktorej prehrávanie skončilo (`FILM_CHYBA …`). H51b: o fatálnosti rozhoduje
/// prehrávač – nefatálne (OSD, titulky, riadok od hostiteľa) píše ako `FILM_UPOZORNENIE …`, tie idú len do záznamu.
fn chyba_prehravaca(r: &str) -> bool {
    r.starts_with("FILM_CHYBA")
}

/// **H171:** chyba prehrávača stanice = server žiadosť odmietol (HTTP 4xx – `sieť: server odpovedal 400`, `sieť:
/// server adresu odmietol (403)` z `lyra_prud::http`) → kód; iná chyba (sieť, 5xx, dekodér) `None`.
fn stanica_odmietnuta(r: &str) -> Option<u16> {
    let t = r.strip_prefix("FILM_CHYBA")?;
    let kod = |z: &str| {
        let k: String = z.chars().take_while(char::is_ascii_digit).collect();
        k.parse::<u16>().ok().filter(|k| (400..500).contains(k))
    };
    t.split_once("server odpovedal ")
        .and_then(|(_, z)| kod(z))
        .or_else(|| t.split_once("server adresu odmietol (").and_then(|(_, z)| kod(z)))
}

/// `klic --tv` – Domov na obrazovke, kým ho správca systému nezastaví (koniec vstupu). Návratový kód 0 / 1.
pub fn prikaz() -> i32 {
    // H62: čas štartu procesu Domova (riadok `TV štart Domova` / návrat po hybride)
    let start = std::time::Instant::now();
    // H156 (nález H155 d3): panika ktoréhokoľvek vlákna Domova do denníka – stderr procesu nikam nevedie. Len meno
    // vlákna a miesto v kóde, nie text paniky (mohla by v ňom byť adresa či odpoveď servera)
    std::panic::set_hook(Box::new(|i| {
        let miesto = i.location().map(|m| format!("{}:{}", m.file(), m.line())).unwrap_or_default();
        println!("TV PANIKA vlákno {} – {miesto}", std::thread::current().name().unwrap_or("?"));
    }));
    // H17: vlákno služby sledovania pozretého (nastavenie od zberača na kartu, fronta hlásení) – hlásenia prehrávania
    // posiela hostiteľ prehrávača cez `pozrete::nahlas` (F/D)
    if !crate::pozrete::spusti_v_tv() {
        println!("sledovanie pozretého: karta s nastavením ORCHIDEA nie je – vlákno nebeží");
    }
    // H42: spoločná služba plagátov (S3, IPTV VOD, doplnky) – 3 vlákna s nízkou prioritou spia, kým nepríde
    // žiadosť; pamäť zmenšených plagátov na karte (`PLAGATY/`), bez karty len RAM
    let karta = crate::s3::disk_karty().and_then(|d| crate::s3::OddielKarty::spustacieho_disku(&d).ok());
    match &karta {
        None => println!("TV plagáty: karta s nastavením ORCHIDEA nie je – pamäť plagátov len v RAM"),
        // H60: plagáty a register titulov vždy na 2. oddiele (spoločný priečinok `ORCHIDEA/`); bez neho ako doteraz
        Some(o) if o.ma_datovy() => {
            println!(
                "TV plagáty: pamäť na 2. oddiele karty (ORCHIDEA/PAMAT/PLAGATY), register titulov ORCHIDEA/REGISTER"
            );
            crate::register_titulov::nastav_miesto(Box::new(crate::register_titulov::MiestoRegistra(
                o.clone(),
            )));
        }
        Some(_) => {
            println!("TV plagáty: karta bez 2. oddielu – pamäť PLAGATY/ na 1. oddiele, register len v pamäti")
        }
    }
    crate::plagaty::spusti_spolocnu(karta);
    // tlačidlá od správcu systému (a správy vlákna S3 – R434) v jednom kanáli
    let (tx, rx) = mpsc::channel::<Vstup>();
    let tx_s3 = tx.clone();
    let _ = std::thread::Builder::new().name("tlacidla".into()).spawn(move || {
        use std::io::BufRead;
        for r in std::io::stdin().lock().lines().map_while(Result::ok) {
            // H497: čas stlačenia od správcu systému (riadky bez neho sa nemenia)
            let (r, stlacene) =
                crate::ovladanie::oddel_cas(&r, crate::ovladanie::teraz_ms(), std::time::Instant::now());
            // H43: otázka poistky správcu systému – odpovie sa hneď len vtedy, keď slučka čaká a obrazovka je otvorená
            if r.trim() == OTAZKA_ZIJES {
                if POTVRDENIE.otazka() {
                    println!("{ODPOVED_ZIJEM}");
                }
                continue;
            }
            // H343: tep správcu systému – odpovie toto vlákno vždy (aj počas filmu a keď hlavná slučka pracuje)
            if r.trim() == crate::strazca_zivota::OTAZKA_TEPU {
                println!("{}", POTVRDENIE.tep(ms_od_zaciatku()));
                continue;
            }
            // H73: softvérová hlasitosť (KLÍČ: hlasitosť nejde cez CEC) – úroveň pre prehrávač hneď, aj počas filmu;
            // fronta C: správa slučke Domova (ukazovateľ hlasitosti, časovač vypnutia od správcu systému)
            if let Some(u) = fronta_c::vstup_z_riadku(r) {
                let _ = tx.send(u);
                continue;
            }
            // H162: nový balík `_domov` od zberača v `/run` – prevezme ho vlákno (karta), dlaždice sa prekreslia
            if r.trim() == crate::domov_zberaca::RIADOK_DOMOVU {
                domov_zberaca_vo_vlakne(false, tx.clone());
                continue;
            }
            // H70: tlačidlá ovládača TV okrem šípok, OK a číslic do záznamu s kódom CEC – ktorý kód posiela „Domov“
            // televízora (vlastník 7. 12. 21:10: Domov na ovládači TV nefungoval)
            if let Some(z) = popis_kodu_cec(r) {
                println!("{z}");
            }
            let Some(u) = vstup_z_riadku(r) else { continue };
            if matches!(u, Vstup::Klaves(..) | Vstup::Tlacidlo(_)) {
                odozva().prijaty(stlacene.unwrap_or_else(std::time::Instant::now));
                // H65: plagáty z karty do RAM vopred len pri pokoji – kláves ich preruší
                crate::plagaty::klaves();
            }
            if tx.send(u).is_err() {
                return;
            }
        }
        let _ = tx.send(Vstup::Koniec);
    });
    let kod = match beh(&rx, &tx_s3, start) {
        Ok(()) => 0,
        Err(e) => {
            println!("TV CHYBA {e}");
            1
        }
    };
    // H37: čítanie balíka aplikácie hybridu (oddiel karty pripojený) – zastaviť pred koncom procesu
    zastav_citanie_balika();
    // H156 (nález H155 D4): obnova tokenu S3, ktorá práve beží, dobehne a uloží (H163: najviac 2,5 s); zámok tokenov
    // sa drží do konca procesu – vlákno S3 novú obnovu nezačne (inak by po konci uprostred obnovy ostala na karte
    // značka a po štarte nové párovanie). Spolu s dopisom plagátov (≤ 2,4 s) pod lehotou konca pred hybridom (5 s).
    if VLAKNO_S3.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        let (zamok, riadok) = crate::s3::zamok_tokenov_pri_konci(KONIEC_ZAMOK_TOKENOV);
        if let Some(r) = riadok {
            println!("TV {r}");
        }
        // jadro zámok pustí až so zatvorením deskriptora pri konci procesu
        std::mem::forget(zamok);
    }
    // H149 d1: nezapísané plagáty na kartu (najviac 2 s) – inak sa po ďalšom štarte sťahujú znova
    crate::plagaty::dopis_pri_konci();
    // H73: čakajúca zmena hlasitosti na kartu
    crate::hlasitost::dokonci_domov();
    // H489: stav strážcu požiadaviek a rozpracovaná práca vlákna s kartou (koniec šetriča ukladá poradie obrázkov) –
    // inak by oddiel ostal po konci procesu pripojený
    crate::s3_strazca::uloz_do_run();
    if !crate::karta_pripojenie::zamkni_pri_konci(std::time::Duration::from_secs(2)) {
        println!("TV karta: koniec procesu s otvorenou kartou – zvyšok uprace ďalší proces (H489)");
    }
    kod
}

/// **H156 (nález H155 D4):** najdlhšie čakanie na dobeh obnovy tokenu S3 pri konci procesu Domova. **H163 (nález H159
/// d4):** 2,5 s (bolo 2 s) – obnova cez `https://` na novom spojení (TLS) k spiacemu PC; rozpočet 5 s − dopis plagátov
/// 2,4 s. Trvanie obnov ukáže riadok `S3: token obnovený (zdroj=server) – pod zámkom N ms`.
const KONIEC_ZAMOK_TOKENOV: std::time::Duration = std::time::Duration::from_millis(2500);

/// R434: spustí vlákno S3 – karta s nastavením ORCHIDEA (proces TV ju nájde sám), profil tejto krabičky, klient
/// cez sieť (`https://` s overením servera a časom zo siete – R435), správy do kanála slučky. **H153:** len cez
/// register procesu ([`jedine_vlakno_s3`]) – keď už vlákno beží (spustila ho skúška spojenia po štarte), vráti ho.
fn spusti_s3(odosli: &mpsc::Sender<Vstup>) -> Result<mpsc::Sender<crate::s3::PrikazS3>, String> {
    jedine_vlakno_s3(&VLAKNO_S3, crate::s3::vlakno_zije, || {
        let disk = crate::s3::disk_karty().ok_or("karta s nastavením ORCHIDEA nie je")?;
        let miesto = crate::s3::OddielKarty::spustacieho_disku(&disk).map_err(|e| format!("karta: {e}"))?;
        vlakno_s3_na(miesto, odosli).map_err(|e| format!("vlákno: {e}"))
    })
    .map(|(t, _)| t)
}

/// R434 + H71: vlákno S3 na oddieloch karty so spoločnou pamäťou domova procesu ([`pamat_s3`]).
fn vlakno_s3_na(
    miesto: crate::s3::OddielKarty,
    odosli: &mpsc::Sender<Vstup>,
) -> std::io::Result<mpsc::Sender<crate::s3::PrikazS3>> {
    // H163 (nález H159 d6): kanál slučky pre náhradu vlákna, ktoré skončí uprostred relácie ([`posli_s3`])
    let _ = ODOSLI_S3.set(odosli.clone());
    let tx = odosli.clone();
    crate::s3::spusti_vlakno_s_pamatou(
        miesto,
        Box::new(|m| {
            // H304: prepínač `hevc_10bit=nie` v SKLENIK.TXT vráti profil HEVC na 8 bitov
            // H305: prepínač `hevc_4k=nie` vráti profil HEVC na 1080p
            // H307: 4K s linkou 1000 Mb/s (`siet_4k`, H303) – strop toku nie z merania pri 100 Mb/s
            let n = nastavenie_karty();
            let (s, suhrn, strop) = crate::s3::profil_krabicky(
                m,
                n.novinka("hevc_10bit"),
                n.novinka("hevc_4k"),
                n.novinka("siet_4k"),
                // H309: prepínač `hdr=nie` vráti profil bez HDR (filmy HDR potom server odmietne ako doteraz)
                n.novinka("hdr"),
            );
            println!("TV {suhrn}");
            println!("TV {strop}");
            s
        }),
        Box::new(crate::s3::klient_siete),
        pamat_s3().clone(),
        Box::new(move |s| {
            let _ = tx.send(Vstup::S3(s));
        }),
    )
}

/// **H71:** pamäť domova servera S3 procesu TV – vlákno S3 do nej píše (obnova, predohrev), otvorenie S3 z nej
/// ukáže domov hneď ([`crate::s3::RelaciaS3::nova_z_pamate`]).
fn pamat_s3() -> &'static crate::s3::PamatDomovaS3 {
    static P: std::sync::OnceLock<crate::s3::PamatDomovaS3> = std::sync::OnceLock::new();
    P.get_or_init(Default::default)
}

/// **H153 (nález H151) – jediné vlákno S3 procesu Domova:** register pod jedným zámkom; vlákno spúšťa len
/// [`jedine_vlakno_s3`] – vlákno skúšky spojenia po štarte (H71: disk karty sa tak nehľadá pri kliknutí) aj otvorenie
/// S3 ([`spusti_s3`]); kto príde druhý, dostane to isté vlákno (skúška spojenia mu len pošle predohrev). Hlavná slučka
/// si ho vezme pri prvom použití ([`vlakno_s3_z_pozadia`]). Predtým (H71) skúška spojenia odložila svoje vlákno B
/// sem a otvorenie S3 skôr spustilo vlastné vlákno A; slučka si B už nikdy nevzala → B bežalo do konca procesu
/// s vlastným klientom a tými istými tokenmi z karty → A aj B obnovili obnovovací token naraz (H117 – pri 80 %
/// platnosti) → `refresh_token_reused` → tokeny na karte zmazané, nové párovanie.
static VLAKNO_S3: Mutex<Option<mpsc::Sender<crate::s3::PrikazS3>>> = Mutex::new(None);

/// **H163 (nález H159 d6):** kanál hlavnej slučky Domova (správy vlákna S3) – na spustenie náhradného vlákna S3 aj
/// tam, kde ho volajúci nemá ([`posli_s3`]).
static ODOSLI_S3: std::sync::OnceLock<mpsc::Sender<Vstup>> = std::sync::OnceLock::new();

/// **H163 (nález H159 d6):** príkaz relácie vláknu S3. Vlákno skončilo (panika) uprostred otvorenej relácie →
/// predtým sa príkazy ticho zahodili a S3 ostalo nemé, kým ho vlastník nezavrel a neotvoril znova; teraz sa vlákno
/// cez register nahradí ([`jedine_vlakno_s3`] – riadok do denníka) a príkaz ide novému. Miestnu kópiu slučky
/// vymení ďalšie [`vlakno_s3_z_pozadia`]; dovtedy každý príkaz nájde živé vlákno v registri (nové sa nespúšťa).
fn posli_s3(t: &mpsc::Sender<crate::s3::PrikazS3>, p: crate::s3::PrikazS3) {
    crate::ovladanie::brana::prikaz_s3(&p);
    let Err(mpsc::SendError(p)) = t.send(p) else { return };
    let Some(odosli) = ODOSLI_S3.get() else { return };
    match spusti_s3(odosli) {
        Ok(novy) => {
            let _ = novy.send(p);
        }
        Err(e) => println!("TV S3: náhrada vlákna S3 – {e}"),
    }
}

/// **H153:** vlákno S3 z registra procesu `r`; bez neho ho **pod zámkom registra** spustí `spusti` – najviac jedno
/// vlákno na proces (druhý volajúci počká na zámku a dostane to isté). Chyba spustenia sa nezapamätá (ďalší pokus
/// pri ďalšom otvorení). Vráti vlákno a `true`, ak ho spustilo toto volanie. **H156 (nález H155 d3):** vlákno, ktoré
/// už nežije (`zije` – po panike), sa nahradí novým (riadok do denníka); predtým register držal mŕtve vlákno a S3
/// do konca procesu neodpovedalo.
fn jedine_vlakno_s3<T: Clone>(
    r: &Mutex<Option<T>>,
    zije: impl Fn(&T) -> bool,
    spusti: impl FnOnce() -> Result<T, String>,
) -> Result<(T, bool), String> {
    let mut g = r.lock().unwrap_or_else(|e| e.into_inner());
    match g.as_ref() {
        Some(t) if zije(t) => return Ok((t.clone(), false)),
        Some(_) => {
            println!("TV S3: vlákno S3 skončilo (panika) – spúšťam nové");
            *g = None;
        }
        None => {}
    }
    let t = spusti()?;
    *g = Some(t.clone());
    Ok((t, true))
}

/// H71, H153: vlákno S3 procesu (spustené na pozadí alebo otvorením S3), ak ho slučka ešte nemá; nové nespúšťa.
/// H156 (nález H155 d3): vlákno, ktoré už nežije (panika), slučka zahodí – ďalšie otvorenie S3 spustí nové.
fn vlakno_s3_z_pozadia(s3_vlakno: &mut Option<mpsc::Sender<crate::s3::PrikazS3>>) {
    if s3_vlakno.as_ref().is_some_and(|t| !crate::s3::vlakno_zije(t)) {
        *s3_vlakno = None;
    }
    if s3_vlakno.is_none() {
        *s3_vlakno =
            VLAKNO_S3.lock().unwrap_or_else(|e| e.into_inner()).clone().filter(crate::s3::vlakno_zije);
    }
}

thread_local! {
    /// H71: obrazovka domova S3 (a jej obraz) z posledného zatvorenia – ďalšie otvorenie ju ukáže hneď (len hlavná
    /// slučka Domova otvára a zatvára reláciu S3).
    static ODLOZENY_S3: std::cell::RefCell<Option<crate::s3::OdlozenyDomovS3>> = const { std::cell::RefCell::new(None) };
}

// ---------------------------------------------------------------------------------------------------------------
// I4 (vlákno F): IPTV – Živá TV na Domove → obrazovky C, vlákno klienta `lyra-iptv`, prehrávač D (`--prud`)
// ---------------------------------------------------------------------------------------------------------------

/// I4: vlákno IPTV (raz za beh procesu) – nastavenia v `IPTV/` na karte.
fn spusti_iptv(odosli: &mpsc::Sender<Vstup>) -> Result<mpsc::Sender<crate::iptv::PrikazIptv>, String> {
    let disk = crate::s3::disk_karty().ok_or("karta s nastavením ORCHIDEA nie je")?;
    let miesto = crate::s3::OddielKarty::spustacieho_disku(&disk).map_err(|e| format!("karta: {e}"))?;
    let tx = odosli.clone();
    // H82: pamäť staníc (ORCHIDEA/PAMAT/IPTV na 2. oddiele) – Živá TV hneď, zoznam zo siete na pozadí
    crate::iptv::spusti_vlakno_s_pamatou(
        Box::new(crate::iptv::UlozenieIptv(crate::iptv::MiestoIptv(miesto.clone()))),
        Box::new(crate::iptv::PamatNaKarte(crate::iptv::MiestoIptv(miesto))),
        Box::new(crate::iptv::klient_siete),
        Box::new(move |s| {
            let _ = tx.send(Vstup::Iptv(s));
        }),
    )
    .map_err(|e| format!("vlákno: {e}"))
}

/// I4: poloha (ms) z riadku prehrávača `S3_PRIEBEH udalost=… poloha_ms=…` (VOD – hlásenie pozretého).
pub(crate) fn poloha_z_priebehu(r: &str) -> Option<u64> {
    let zvysok = r.strip_prefix("S3_PRIEBEH ")?;
    zvysok.split_whitespace().find_map(|x| x.strip_prefix("poloha_ms="))?.parse().ok()
}

/// I4: posun miestneho času (s) pre „teraz/ďalej“ zoznamu staníc – SEČ alebo SELČ ako hodiny Domova.
fn posun_miestneho_casu(unix_s: i64) -> i32 {
    let (_, c) = miestny_cas(unix_s);
    let miestne = i64::from(c.hodina) * 3600 + i64::from(c.minuta) * 60;
    let utc = unix_s.rem_euclid(86_400) / 60 * 60;
    (miestne - utc).rem_euclid(86_400) as i32
}

/// I4: ako skončila relácia nad Domovom (IPTV; H70 aj Doplnky).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KoniecRelacie {
    /// obrazovka sa zavrela (Späť, Zavrieť) – späť tam, odkiaľ sa otvorila (Domov alebo Nastavenia)
    Zatvorena,
    /// správca systému zavrel vstup
    KoniecVstupu,
    /// H70: tlačidlo Domov – na Domov KLÍČA aj vtedy, keď sa relácia otvorila z Nastavení
    Domov,
}

/// I4: relácia IPTV nad Domovom – vlastná slučka (minúta pre „teraz/ďalej“, klávesy, správy vlákna, prehrávač).
/// Obrazovku vráti (aj po prehrávaní nanovo otvorenú); ostatné vstupy odloží do `ine` pre Domov.
#[allow(clippy::too_many_arguments)]
fn relacia_iptv(
    mut o: Obrazovka,
    st: StupnicaTv,
    vstup: &mpsc::Receiver<Vstup>,
    odosli: &mpsc::Sender<Vstup>,
    vlakno: &mpsc::Sender<crate::iptv::PrikazIptv>,
    v: &Vzhlad,
    znaky: &mut crate::s3::VstupZnakov,
    ine: &mut Vec<Vstup>,
    // H26: z Nastavení → Zdroje IPTV – správa zdrojov C (b804e59): otvoriť, odobrať, pridať
    sprava_zdrojov: bool,
    mut cislica_domova: Option<u8>,
) -> Result<(Obrazovka, KoniecRelacie), String> {
    use crate::iptv::KrokIptv;
    o.meno = "IPTV";
    // H65: prvé viditeľné plagáty IPTV sú úvod (rozohriatie po štarte)
    crate::plagaty::otvorena("iptv");
    // H72: pri odchode z IPTV (každou cestou) riadok dávky plagátov hneď
    let _zatvorena = ZatvorenaPlagatom("iptv");
    let mut r = if sprava_zdrojov {
        let (mut r, _) = crate::iptv::RelaciaIptv::nova(st, o.mierka);
        for p in r.otvor_spravu_zdrojov().prikazy {
            let _ = vlakno.send(p);
        }
        println!("TV IPTV: otvorené (Nastavenia → Zdroje IPTV)");
        r
    } else {
        let (mut r, prikazy) = crate::iptv::RelaciaIptv::nova(st, o.mierka);
        for p in prikazy {
            let _ = vlakno.send(p);
        }
        // H253: voľba „Spustiť stanicu automaticky“ (karta – predvolené áno); H440: číslica z Domova 0 vždy, 1–9 nie
        skratky_domova::automaticky(&mut r, cislica_domova);
        r
    };
    let mut minuta = i64::MIN;
    // H42: správa vybratá spolu s plagátmi – spracuje sa hneď po ich kreslení
    let mut navyse: Option<Vstup> = None;
    // H82: kreslenie po údajoch (logá, plagáty, teraz/ďalej) sa odloží ako pri S3 (`termin_plagatov`): s ďalším
    // klávesom ide spolu, inak po pokoji od klávesu a najčastejšie raz za chvíľu – kláves nečaká za kreslením údajov
    let otvorene = std::time::Instant::now();
    let mut datove: Option<std::time::Instant> = None;
    // H120 (bod 24): odložené údaje kreslia len zmenené časti (karta s logom, riadok s programom, mriežka plagátov),
    // celé len keď to údaje potrebujú
    let mut datove_casti: Vec<orchidea_tv::navigacia::Obdlznik> = Vec::new();
    let mut datove_cele = false;
    let mut posledny_kluc = otvorene - Duration::from_secs(10);
    let mut posledne_datove = otvorene - Duration::from_secs(10);
    // H82: najdlhší čas, keď slučka nečakala na vstup (spracovanie a kreslenie) – blokovaný vstup; kategórie na
    // obrazovke (ms od otvorenia) a riadok načítania raz
    let blokovanie = BlokovanieIptv(otvorene, std::cell::Cell::new(Duration::ZERO));
    let mut kategorie_ms: Option<u128> = None;
    let mut nacitanie_vypisane = false;
    // H96: menu bez OK – termín náhľadu (po klávese), kláves od posledného spýtania relácie, čakanie skončilo
    // časovačom, náhľad v tomto kole (pokoj, prenosov pred ním) pre riadok merania
    let mut pokoj = PokojMenu::default();
    let mut kluc_bol = false;
    let mut po_casovaci = false;
    let mut nahlad: Option<(std::time::Instant, u64)> = None;
    // H237: po náhľade ešte jeden pokoj (položky Filmov a Seriálov v menu), najviac raz po klávese
    let mut druhy_pokoj = false;
    loop {
        let teraz_s = teraz_unix_ms().div_euclid(1000);
        let mut kroky = Vec::new();
        let mut zaciatok = std::time::Instant::now();
        let mut z_dat = false;
        if teraz_s.div_euclid(60) != minuta {
            minuta = teraz_s.div_euclid(60);
            kroky.push(r.minuta(teraz_s, posun_miestneho_casu(teraz_s)));
        }
        // H96: po klávese termín náhľadu z relácie (ďalší kláves ho posunie alebo zruší); po pokoji náhľad časti
        if std::mem::take(&mut kluc_bol) {
            pokoj.po_klavese(std::time::Instant::now(), r.potrebny_pokoj());
            druhy_pokoj = true;
        }
        if kroky.is_empty()
            && o.obraz() == StavObrazu::Zapnuty
            && let Some(t) = pokoj.nahlad(std::time::Instant::now(), po_casovaci)
            && r.potrebny_pokoj().is_some()
        {
            nahlad = Some((t, o.prenosov));
            kroky.push(r.pokoj());
            // H237: relácia chce ďalší pokoj (náhľad Filmov či Seriálov je, položky nie) – termín znova, raz
            if std::mem::take(&mut druhy_pokoj) {
                pokoj.po_klavese(std::time::Instant::now(), r.potrebny_pokoj());
            }
        }
        if kroky.is_empty() {
            // čaká do ďalšej minúty, alebo kým sa nevyberie rozpísané číslo stanice
            let mut cakaj = do_dalsej_minuty(teraz_unix_ms());
            if let Some(t) = r.termin() {
                cakaj = cakaj.min(t.saturating_duration_since(std::time::Instant::now()));
            }
            // H82: odložené kreslenie údajov
            if let Some(t) = datove {
                cakaj = cakaj.min(t.saturating_duration_since(std::time::Instant::now()));
            }
            // H96: náhľad menu po pokoji (pri zhasnutom obraze nie)
            if o.obraz() == StavObrazu::Zapnuty {
                cakaj = pokoj.cakaj(cakaj, std::time::Instant::now());
            }
            let prijate = match z_odlozenych(&mut navyse) {
                Some(x) => Ok(x),
                None => prijmi_do(vstup, cakaj),
            };
            po_casovaci = matches!(prijate, Err(mpsc::RecvTimeoutError::Timeout));
            zaciatok = std::time::Instant::now();
            let klaves = matches!(prijate, Ok(Vstup::Klaves(..) | Vstup::Tlacidlo(_)));
            if klaves {
                posledny_kluc = zaciatok;
            }
            z_dat = matches!(&prijate, Ok(x) if je_plagat_iptv(x));
            // H70: kláves pri zhasnutom obraze len prebudí (predtým sa v IPTV aj vykonal); H173: aj šetrič
            match o.krok_obrazu(&prijate) {
                KrokObrazu::Spracuj => {}
                KrokObrazu::Nic => continue,
                KrokObrazu::Prebud => {
                    if let Some(k) = r.kresli(v) {
                        o.prenes(&k);
                        r.vrat_kreslic(k);
                    }
                    o.zapni(klaves);
                    continue;
                }
                k @ (KrokObrazu::Zhasni(_) | KrokObrazu::Setric) => {
                    pokoj.zrus();
                    // H173: šetrič aj nad IPTV (predtým len čierny obraz po `zhasni=`); N3: zhasnutie do denníka
                    if k == KrokObrazu::Setric {
                        match setric_nad_relaciou(&mut o, st, v, vstup, "IPTV", false) {
                            KoniecSetrica::Prebud { klaves } => {
                                if let Some(k) = r.kresli(v) {
                                    o.prenes(&k);
                                    r.vrat_kreslic(k);
                                }
                                o.zapni(klaves);
                            }
                            KoniecSetrica::Zhasnuty => {}
                            KoniecSetrica::KoniecVstupu => {
                                let _ = vlakno.send(crate::iptv::PrikazIptv::Odchod);
                                return Ok((o, KoniecRelacie::KoniecVstupu));
                            }
                        }
                    } else {
                        zhasni_relaciu(&mut o, k.stav_zhasnutia(), "IPTV");
                    }
                    continue;
                }
            }
            // H96: kláves (aj zlúčené nižšie) – termín náhľadu sa nastaví po jeho spracovaní a kreslení
            kluc_bol |= klaves;
            // H70: Domov z ktorejkoľvek obrazovky IPTV (aj z písania, pridania zdroja, detailu VOD) – hostiteľ pred
            // obrazovkou: relácia sa zavrie celá a ide sa na Domov (aj keď sa otvorila z Nastavení)
            if prijate.as_ref().is_ok_and(je_domov) {
                let _ = vlakno.send(crate::iptv::PrikazIptv::Odchod);
                println!("TV IPTV: zatvorené – Domov");
                return Ok((o, KoniecRelacie::Domov));
            }
            let mut k = match prijate {
                Err(mpsc::RecvTimeoutError::Timeout) => vec![r.cas_vyprsal(std::time::Instant::now())],
                Err(mpsc::RecvTimeoutError::Disconnected) | Ok(Vstup::Koniec) => {
                    let _ = vlakno.send(crate::iptv::PrikazIptv::Odchod);
                    return Ok((o, KoniecRelacie::KoniecVstupu));
                }
                // H42: plagát – aj ďalšie čakajúce, jedno kreslenie
                Ok(x @ Vstup::Iptv(_)) if je_plagat_iptv(&x) => {
                    let (dalsie, ina) = dalsie_plagaty(vstup, je_plagat_iptv);
                    navyse = ina;
                    std::iter::once(x)
                        .chain(dalsie)
                        .filter_map(|x| match x {
                            Vstup::Iptv(s) => Some(r.sprava(s)),
                            _ => None,
                        })
                        .collect()
                }
                Ok(Vstup::Iptv(s)) => skratky_domova::sprava_iptv(&mut r, s, &mut cislica_domova),
                // H70: pri písaní aj tlačidlá ovládača IR (Späť, OK, číslice) – `klavesy_pri_pisani`
                Ok(Vstup::Klaves(kod, m)) if r.pise_text() => {
                    klavesy_pri_pisani(znaky, kod, m, std::time::Instant::now())
                        .into_iter()
                        .map(|k| r.kluc(k))
                        .collect()
                }
                Ok(Vstup::Klaves(kod, _)) => {
                    let k = kluc_klavesu(kod);
                    if matches!(k, Some(orchidea_tv::Kluc::Cislica(_))) {
                        hlas_prvu_cislicu(&r, true);
                    }
                    k.map(|k| r.kluc(k)).into_iter().collect()
                }
                Ok(Vstup::Tlacidlo(Tlacidlo::Cislo(c))) if r.pise_text() => {
                    znaky.cislica(c, std::time::Instant::now()).into_iter().map(|k| r.kluc(k)).collect()
                }
                // číslica mimo písania = číslo stanice (zoznam ju odovzdá relácii)
                Ok(Vstup::Tlacidlo(Tlacidlo::Cislo(c))) => {
                    hlas_prvu_cislicu(&r, false);
                    vec![r.kluc(orchidea_tv::Kluc::Cislica(c))]
                }
                Ok(Vstup::Tlacidlo(t)) => kluc_domova(t).map(|k| r.kluc(k)).into_iter().collect(),
                // vybavené vyššie (H70 – `krok_obrazu`)
                Ok(Vstup::Obraz(_) | Vstup::Setric) => Vec::new(),
                Ok(x) => {
                    ine.push(x);
                    Vec::new()
                }
            };
            // H57: čakajúce smerové klávesy (podržaná šípka) do toho istého kreslenia – kým krok len kreslí
            if klaves {
                while k.iter().all(|x| {
                    matches!(
                        x.krok,
                        KrokIptv::Nic | KrokIptv::Kresli | KrokIptv::KresliMenu | KrokIptv::KresliOblast(_)
                    )
                }) && !r.pise_text()
                    && let Some(kl) = dalsi_smerovy_kluc(vstup, &mut navyse)
                {
                    k.push(r.kluc(kl));
                }
            }
            kroky = k;
        }
        // H42: viac krokov (plagáty) – kreslí sa raz, po všetkých
        let mut kresli = false;
        // H57-4: len ľavé menu Živej TV (pohyb v ňom) – pás menu na uloženom obsahu
        let mut kresli_menu = false;
        // H57-3: len časti Živej TV alebo knižnice VOD (všetkých krokov)
        let mut oblast: Option<Vec<orchidea_tv::navigacia::Obdlznik>> = None;
        for krok in kroky {
            for z in &krok.zaznam {
                println!("TV {z}");
            }
            for p in krok.prikazy {
                let _ = vlakno.send(p);
            }
            match krok.krok {
                KrokIptv::Nic => {}
                KrokIptv::Kresli => kresli = true,
                KrokIptv::KresliMenu => kresli_menu = true,
                KrokIptv::KresliOblast(c) => oblast.get_or_insert_with(Vec::new).extend(c),
                KrokIptv::Zavriet => return Ok((o, KoniecRelacie::Zatvorena)),
                KrokIptv::Prehraj(u) => {
                    // A8: prehrávanie = činnosť pre správcu systému (nezhasína obraz ani televízor)
                    println!("PREHRAVANIE 1");
                    // H202: obrazovku (zoznam staníc) si prehrávač vypýta až s otvorenou stanicou
                    let (koniec, ostala) = prehraj_prud(&u, o, vstup, odosli, vlakno, &mut r, v, ine);
                    println!("PREHRAVANIE 0");
                    // H82: prehrávanie nie je blokovaný vstup
                    zaciatok = std::time::Instant::now();
                    // H202: stanica sa neotvorila (nevysiela) alebo rádio – obrazovka ostala, bez nového režimu
                    let o2 = match ostala {
                        Some(x) => x,
                        None => Obrazovka::otvor()?,
                    };
                    if koniec {
                        let _ = vlakno.send(crate::iptv::PrikazIptv::Odchod);
                        return Ok((o2, KoniecRelacie::KoniecVstupu));
                    }
                    o = o2;
                    // H70: Domov počas vysielania – po ňom na Domov (nie späť na zoznam staníc)
                    if domov_po_filme() {
                        let _ = vlakno.send(crate::iptv::PrikazIptv::Odchod);
                        println!("TV IPTV: zatvorené – Domov počas prehrávania");
                        return Ok((o, KoniecRelacie::Domov));
                    }
                    if let Some(k) = r.kresli(v) {
                        o.prenes(&k);
                        r.vrat_kreslic(k);
                    }
                }
                // VOD: film alebo diel v prehrávači S3 bez servera (D b978ca5) – posun, OSD, časová os
                KrokIptv::PrehrajVod(u, titul, cesta) => {
                    drop(o);
                    skratky_domova::zacni_film_iptv();
                    // pozreté (H17): štart hneď, koniec s percentami z poslednej polohy a dĺžky Xtream
                    let hlasit = titul.filter(|_| u.dlzka_ms.is_some_and(|d| d > 0));
                    if let Some(t) = &hlasit {
                        crate::pozrete::nahlas(t.clone(), lyra_pozrete::Akcia::Start, 0.0);
                    }
                    let (riadky_tx, riadky_rx) = mpsc::channel();
                    let mut ine_vod = Vec::new();
                    let mut titulky = Vec::new();
                    // H406: s poistkou HLS (najviac jeden beh navyše); úspešný pokus si vlákno zapamätá
                    // H413: zapamätaná cesta, ktorá zlyhala → jeden priamy beh a vlákno cestu zabudne
                    let (koniec, odlozene, zmena) = prehraj_vod_s_poistkou(
                        &u,
                        cesta,
                        vstup,
                        odosli,
                        Some(&riadky_tx),
                        &mut ine_vod,
                        &mut titulky,
                    );
                    if let Some(z) = zmena {
                        let _ = vlakno.send(crate::iptv::PrikazIptv::VodCesta(z));
                    }
                    println!("PREHRAVANIE 0");
                    zaciatok = std::time::Instant::now();
                    // H441: posledná poloha do pamäte polohy IPTV (vlákno) a hlásenie pozretého (H17)
                    crate::iptv::vod_poloha::po_filme(&riadky_rx, hlasit, u.dlzka_ms, vlakno);
                    for x in odlozene {
                        let _ = odosli.send(Vstup::S3(x));
                    }
                    // správy vlákna IPTV počas filmu (plagáty) do relácie, ostatné pre Domov
                    for x in ine_vod {
                        match x {
                            Vstup::Iptv(sprava) => {
                                let k = r.sprava(sprava);
                                for p in k.prikazy {
                                    let _ = vlakno.send(p);
                                }
                            }
                            x => ine.push(x),
                        }
                    }
                    let o2 = Obrazovka::otvor()?;
                    if koniec {
                        let _ = vlakno.send(crate::iptv::PrikazIptv::Odchod);
                        return Ok((o2, KoniecRelacie::KoniecVstupu));
                    }
                    o = o2;
                    // H70: Domov počas filmu VOD – po ňom na Domov (nie späť na detail)
                    if domov_po_filme() {
                        let _ = vlakno.send(crate::iptv::PrikazIptv::Odchod);
                        println!("TV IPTV: zatvorené – Domov počas prehrávania");
                        return Ok((o, KoniecRelacie::Domov));
                    }
                    if let Some(k) = r.kresli(v) {
                        o.prenes(&k);
                        r.vrat_kreslic(k);
                    }
                    kresli = false;
                }
            }
        }
        // H82: údaje bez klávesu (logá, plagáty, program) – kreslenie odložiť; obraz na televízore už nezodpovedá
        // obrazovke (výrezy klávesov ho nesmú vydávať za aktuálny)
        if z_dat && (kresli || oblast.is_some()) {
            // H120 (bod 24): údaje, ktoré menia len časti (logo, program, plagát), sa odložia ako časti
            match oblast.take() {
                Some(c) if !kresli => datove_casti.extend(c),
                _ => datove_cele = true,
            }
            kresli = false;
            r.obraz_neplatny();
            datove.get_or_insert_with(|| termin_plagatov(posledny_kluc, posledne_datove));
        }
        if let Some(t) = datove {
            // kláves medzitým: počkať na pokoj po ňom (pohyb má prednosť); H120: kláves, ktorý už čaká v rade,
            // ide pred kreslenie údajov
            let t = t.max(posledny_kluc + PLAGATY_PO_KLAVESE);
            if std::time::Instant::now() >= t && !kluc_caka() {
                datove = None;
                posledne_datove = std::time::Instant::now();
                if std::mem::take(&mut datove_cele) {
                    datove_casti.clear();
                    kresli = true;
                } else if datove_casti.len() > NAJVIAC_CASTI_UDAJOV {
                    // veľa častí (napr. všetky logá strany) – jeden obdĺžnik okolo nich, kreslenie bez menu
                    if let Some(o) = datove_casti.drain(..).reduce(|a, b| a.spoj(&b)) {
                        oblast.get_or_insert_with(Vec::new).push(o);
                    }
                } else {
                    oblast.get_or_insert_with(Vec::new).append(&mut datove_casti);
                }
            } else {
                datove = Some(t);
            }
        }
        // H57-3: oblasť len vtedy, keď nič iné nekreslí (menu aj oblasť naraz → celé)
        let casti = match &oblast {
            Some(c) if !kresli && !kresli_menu && !o.domov_na_obrazovke => r.kresli_casti(v, c),
            _ => None,
        };
        if oblast.is_some() && casti.is_none() {
            kresli = true;
        }
        if kresli {
            datove = None;
            datove_casti.clear();
            datove_cele = false;
            if let Some(k) = r.kresli(v) {
                o.prenes(&k);
                r.vrat_kreslic(k);
            }
        } else if let Some(casti) = casti {
            // meranie „TV vstup (IPTV, oblasť)“ – prenos len výrezov
            let meno = o.meno;
            o.meno = "IPTV, oblasť";
            for (c, p) in &casti {
                let x0 = (c.x * o.mierka).round().max(0.0) as usize;
                let y0 = (c.y * o.mierka).round().max(0.0) as usize;
                o.prenes_body(p, x0, y0);
            }
            o.domov_na_obrazovke = false;
            o.meno = meno;
        } else if kresli_menu {
            // meranie „TV vstup (IPTV, menu)“; bez uloženého pásu celé kreslenie
            if let Some((p, x0, y0)) = r.kresli_menu(v) {
                let meno = o.meno;
                o.meno = "IPTV, menu";
                o.prenes_body(p, x0, y0);
                o.domov_na_obrazovke = false;
                o.meno = meno;
            } else if let Some(k) = r.kresli(v) {
                datove = None;
                o.prenes(&k);
                r.vrat_kreslic(k);
            }
        }
        // H96: riadok merania náhľadu menu (pokoj → obraz)
        if let Some((t, n)) = nahlad.take() {
            println!("{}", riadok_nahladu("IPTV", t, o.prenosov != n));
        }
        // H82: blokovaný vstup (najdlhšie spracovanie a kreslenie) a riadok načítania, keď sú stanice na obrazovke
        blokovanie.1.set(blokovanie.1.get().max(zaciatok.elapsed()));
        if let Some((len_kategorie, n)) = r.vezmi_nacitanie() {
            let ms = otvorene.elapsed().as_millis();
            let kat = *kategorie_ms.get_or_insert(ms);
            if !len_kategorie && !nacitanie_vypisane {
                nacitanie_vypisane = true;
                println!(
                    "TV IPTV: načítanie – kategórie {kat} ms, stanice {ms} ms ({n}), blokovaný vstup {} ms",
                    blokovanie.1.get().as_millis()
                );
            }
        }
    }
}

/// H120 (bod 24): najviac častí odložených údajov (logá, program) kreslených zvlášť – viac sa spojí do jednej.
const NAJVIAC_CASTI_UDAJOV: usize = 8;

/// H120 (bod 23): prvá číslica čísla stanice – do záznamu, odkiaľ prišla (pri ďalšej skúške je vidieť, či číslice
/// ovládača TV cez CEC a ovládača X96 prichádzajú).
fn hlas_prvu_cislicu(r: &crate::iptv::RelaciaIptv, z_klavesu: bool) {
    if !r.pise_cislo() && r.cislica_je_stanica() {
        println!(
            "TV IPTV: číslo stanice – prvá číslica ({})",
            if z_klavesu { "ovládač IR / klávesnica" } else { "ovládač TV (CEC)" }
        );
    }
}

/// H82: pri odchode z IPTV (každou cestou) riadok s najdlhším blokovaným vstupom celej relácie.
struct BlokovanieIptv(std::time::Instant, std::cell::Cell<Duration>);

impl Drop for BlokovanieIptv {
    fn drop(&mut self) {
        println!(
            "TV IPTV: blokovaný vstup najviac {} ms (relácia {} s)",
            self.1.get().as_millis(),
            self.0.elapsed().as_secs()
        );
    }
}

/// **H205 D1:** prehrávač stanice si vypýtal obrazovku (riadok `PRUD_OBRAZOVKA` prečítaný z jeho výstupu) – zoznam
/// staníc sa vtedy už nekreslí, riadok ide prednostne (nastaví čítanie výstupu, zruší relácia pri vybavení).
static ZIADOST_OBRAZOVKY: AtomicBool = AtomicBool::new(false);

/// **H205 D2:** najväčšia správa, ktorú rúra zapíše naraz celú alebo vôbec (`PIPE_BUF` v Linuxe).
const ATOMICKY_ZAPIS: usize = 4096;

/// **H205 D2:** vstup prehrávača stanice. Správa (riadok, úloha, panel stanice) ide **celá alebo vôbec** a hostiteľ
/// nikdy nečaká: rúra je bez čakania (`O_NONBLOCK`); správa väčšia ako [`ATOMICKY_ZAPIS`] sa pošle, len keď sa do
/// rúry zmestí celá, inak sa zahodí (prehrávač nečíta – napr. zaseknutý v jadre, H195). Po Stop sa už nič
/// neposiela okrem odpovede na žiadosť o obrazovku. `Write` len zbiera bajty – pošle ich [`RuraPrehravaca::odosli`].
struct RuraPrehravaca<W: std::io::Write + std::os::fd::AsRawFd> {
    w: W,
    buf: Vec<u8>,
    zastavena: bool,
}

impl<W: std::io::Write + std::os::fd::AsRawFd> RuraPrehravaca<W> {
    fn nova(w: W) -> RuraPrehravaca<W> {
        if let Err(e) = sys::bez_cakania(w.as_raw_fd()) {
            println!("TV IPTV: vstup prehrávača bez čakania sa nenastavil: {e}");
        }
        RuraPrehravaca { w, buf: Vec::new(), zastavena: false }
    }

    /// Pošle nazbierané bajty ako jednu správu (`co` – do záznamu, keď sa zahodí); `false` = zahodená.
    fn odosli(&mut self, co: &str) -> bool {
        self.odosli_s(co, false)
    }

    fn odosli_s(&mut self, co: &str, aj_po_stope: bool) -> bool {
        let data = std::mem::take(&mut self.buf);
        if data.is_empty() {
            return true;
        }
        if self.zastavena && !aj_po_stope {
            println!("TV IPTV: prehrávač sa zastavuje – {co} sa mu neposiela");
            return false;
        }
        let zmesti = data.len() <= ATOMICKY_ZAPIS
            || sys::volne_v_rure(self.w.as_raw_fd()).is_ok_and(|v| v >= data.len());
        if !zmesti {
            println!("TV IPTV: prehrávač nečíta (rúra plná) – {co} zahodené ({} B)", data.len());
            return false;
        }
        match self.w.write_all(&data) {
            Ok(()) => true,
            Err(e) => {
                println!("TV IPTV: {co} sa prehrávaču nezapísal: {e}");
                false
            }
        }
    }

    /// Riadok ako jedna správa.
    fn riadok(&mut self, r: &str) -> bool {
        self.buf.clear();
        self.buf.extend_from_slice(r.as_bytes());
        self.buf.push(b'\n');
        let co = r.split_whitespace().next().unwrap_or("riadok").to_string();
        self.odosli(&co)
    }

    /// Stop – posledná správa (potom len odpoveď na žiadosť o obrazovku).
    fn stop(&mut self) {
        self.buf.clear();
        self.buf.extend_from_slice(ovladac::riadok(ovladac::Prikaz::Stop).as_bytes());
        self.buf.push(b'\n');
        self.odosli_s("Stop", true);
        self.zastavena = true;
    }

    /// H205 d2: odpoveď na žiadosť o obrazovku – aj po Stop (krátky riadok, bez čakania).
    fn odpoved(&mut self, r: &str) -> bool {
        self.buf.clear();
        self.buf.extend_from_slice(r.as_bytes());
        self.buf.push(b'\n');
        self.odosli_s(r, true)
    }
}

impl<W: std::io::Write + std::os::fd::AsRawFd> std::io::Write for RuraPrehravaca<W> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.buf.extend_from_slice(b);
        Ok(b.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// **H205 D1:** kreslenie zoznamu staníc na obrazovke relácie (otváranie stanice, rádio) odložené, kým v kanáli
/// nič nečaká – logá a program počas otvárania sa nakreslia spolu a len zmenené časti.
#[derive(Debug, Default)]
struct OdlozeneKreslenie {
    cele: bool,
    casti: Vec<orchidea_tv::navigacia::Obdlznik>,
}

impl OdlozeneKreslenie {
    fn pridaj(&mut self, k: &crate::iptv::KrokIptv) {
        match k {
            crate::iptv::KrokIptv::Kresli | crate::iptv::KrokIptv::KresliMenu => self.cele = true,
            crate::iptv::KrokIptv::KresliOblast(c) => self.casti.extend(c.iter().copied()),
            _ => {}
        }
    }

    fn je(&self) -> bool {
        self.cele || !self.casti.is_empty()
    }

    /// Nakreslí na obrazovku relácie: časti výrezmi, inak celý zoznam.
    fn nakresli(self, o: &mut Obrazovka, r: &mut crate::iptv::RelaciaIptv, v: &Vzhlad) {
        if !self.cele
            && !self.casti.is_empty()
            && let Some(casti) = r.kresli_casti(v, &self.casti)
        {
            for (c, pl) in &casti {
                let x0 = (c.x * o.mierka).round().max(0.0) as usize;
                let y0 = (c.y * o.mierka).round().max(0.0) as usize;
                o.prenes_body(pl, x0, y0);
            }
            return;
        }
        if self.je()
            && let Some(k) = r.kresli(v)
        {
            o.prenes(&k);
            r.vrat_kreslic(k);
        }
    }
}

/// H205 D1: čo urobiť pred čakaním na ďalšiu správu, keď je kreslenie odložené.
/// H223: správa nesie úlohu prehrávača S3 (`UlohaS3` – aj adresa pôvodného súboru) priamo – hodnota žije len
/// medzi prijatím a vybavením správy (jedna na zásobníku), krabica by pridala alokáciu ku každej správe.
#[allow(clippy::large_enum_variant)]
enum PredPrijatim {
    /// v kanáli čaká správa – vybaviť ju (kreslí sa až potom)
    Sprava(Vstup),
    /// kanál je prázdny – nakresliť
    Kreslit,
    /// nič nekresliť (nie je čo, alebo prehrávač žiada obrazovku) – čakať na správu
    Cakat,
}

/// H205 D1: najprv správy, ktoré už čakajú (aj žiadosť o obrazovku), potom kreslenie; keď prehrávač obrazovku
/// žiada (`ziadost`), nekreslí sa.
fn pred_prijatim(vstup: &mpsc::Receiver<Vstup>, odlozene: &OdlozeneKreslenie, ziadost: bool) -> PredPrijatim {
    if !odlozene.je() {
        return PredPrijatim::Cakat;
    }
    match vstup.try_recv() {
        Ok(x) => PredPrijatim::Sprava(x),
        Err(mpsc::TryRecvError::Empty) if !ziadost => PredPrijatim::Kreslit,
        Err(_) => PredPrijatim::Cakat,
    }
}

/// **H202:** na obrazovke relácie (zoznam staníc, kým si ju prehrávač nevypýta) „<meno> – Spúšťa sa…“ v paneli čísla –
/// prekreslí sa len panel.
fn ukaz_otvaranie(obraz: &mut Option<Obrazovka>, r: &mut crate::iptv::RelaciaIptv, v: &Vzhlad) {
    let (Some(o), Some(i)) = (obraz.as_mut(), r.prehravana) else { return };
    let Some(p) = r.stanica_sa_otvara(i, v.jazyk, std::time::Instant::now()) else { return };
    let Some(casti) = r.kresli_casti(v, &[p]) else { return };
    for (c, pl) in &casti {
        let x0 = (c.x * o.mierka).round().max(0.0) as usize;
        let y0 = (c.y * o.mierka).round().max(0.0) as usize;
        o.prenes_body(pl, x0, y0);
    }
}

/// **H202 (vlastník 10. 12. 19:59):** panel prehrávanej stanice (číslo, meno, logo, relácia) prehrávaču – ukáže ho
/// na ~3 s po prvej snímke (`prehravac_prud::STANICA_OSD`). Chyba zápisu len do záznamu (stanica hrá ďalej).
fn posli_panel_stanice(w: &mut RuraPrehravaca<std::process::ChildStdin>, r: &crate::iptv::RelaciaIptv) {
    posli_panel_stanice_s(w, r, None);
}

/// **H237 (vlastník 12. 12.: „logo stanice zobraz pri každej stanici“):** panel stanice bez loga – logo prehrávanej
/// stanice si vypýta (vlákno IPTV → služba log, z karty, inak zo siete); vráti stanicu a čas, aby sa po príchode loga
/// panel poslal znova (do [`LOGO_PANELA_DO`]).
fn vypytaj_logo_panela(
    vlakno: &mpsc::Sender<crate::iptv::PrikazIptv>,
    r: &mut crate::iptv::RelaciaIptv,
) -> Option<(usize, std::time::Instant)> {
    let p = r.ziadost_loga_panela()?;
    let _ = vlakno.send(p);
    Some((r.prehravana?, std::time::Instant::now()))
}

/// **H237:** logo, ktoré príde do tohto času od panela stanice, panel doplní (neskôr by ho znova ukázalo).
const LOGO_PANELA_DO: Duration = Duration::from_millis(2500);

/// H202: ako [`posli_panel_stanice`], s textom `oznam` namiesto relácie (☰ – pridaná do Obľúbených staníc).
fn posli_panel_stanice_s(
    w: &mut RuraPrehravaca<std::process::ChildStdin>,
    r: &crate::iptv::RelaciaIptv,
    oznam: Option<&str>,
) {
    let teraz =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let Some(mut p) = r.prehravana.and_then(|i| r.panel_stanice(i, teraz)) else { return };
    if let Some(t) = oznam {
        p.relacia = Some(t.to_string());
    }
    let logo = p.logo.as_ref().map_or_else(|| "bez loga".to_string(), |l| format!("logo {}×{}", l.w, l.h));
    // H205 D2: celý panel naraz alebo vôbec (zápis nečaká)
    if crate::prehravac_prud::zapis_panel_stanice(w, &p).is_ok() && w.odosli("panel stanice") {
        println!(
            "TV IPTV: panel stanice {} ({logo}, relácia {})",
            p.cislo,
            if p.relacia.is_some() { "áno" } else { "nie" }
        );
    }
}

/// I4: živá stanica v `klic --prehraj --prud` (D, I2). Úloha (adresa len na vstupe) ako prvá; CH+/CH− (aj
/// ▲/▼) pošle vláknu ďalšiu stanicu a jej úlohu tomu istému prehrávaču (prepnutie v procese, D). Späť, Stop
/// a Domov prehrávač zastavia. Rádio (D ffd7b36, riadok `PRUD_LEN_ZVUK`): prehrávač obrazovku neotvorí – relácia
/// ukáže zoznam staníc. **H202:** obrazovku `obraz` (zoznam staníc) relácia drží, kým si ju prehrávač nevypýta
/// (`PRUD_OBRAZOVKA` – stanica je otvorená a má obraz); stanica, ktorá sa neotvorí (nevysiela), obrazovku nezoberie.
/// Vráti `true`, ak správca systému zavrel vstup, a obrazovku, ak ju relácia ešte drží.
#[allow(clippy::too_many_arguments)]
fn prehraj_prud(
    uloha: &lyra_prud::UlohaPrudu,
    obraz: Obrazovka,
    vstup: &mpsc::Receiver<Vstup>,
    odosli: &mpsc::Sender<Vstup>,
    vlakno: &mpsc::Sender<crate::iptv::PrikazIptv>,
    r: &mut crate::iptv::RelaciaIptv,
    v: &Vzhlad,
    ine: &mut Vec<Vstup>,
) -> (bool, Option<Obrazovka>) {
    // obrazovka relácie (zoznam staníc) – H202: drží ju, kým si ju prehrávač nevypýta; pri rádiu ostáva
    let mut obraz_radia: Option<Obrazovka> = Some(obraz);
    use std::process::{Command, Stdio};
    let mut dieta = match Command::new("/proc/self/exe")
        .args(["--prehraj", "--prud"])
        // H26: jazyk OSD a karta zvuku z Nastavení na TV
        .envs(prostredie_prehravaca())
        // H202: obrazovku drží zoznam staníc, kým si ju prehrávač nevypýta
        .env(crate::prehravac_prud::PREMENNA_OBRAZOVKY, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(d) => d,
        Err(e) => {
            println!("TV IPTV: prehrávač sa nespustil: {e}");
            return (false, obraz_radia);
        }
    };
    let (Some(vstup_prehravaca), Some(vystup)) = (dieta.stdin.take(), dieta.stdout.take()) else {
        let _ = dieta.kill();
        let _ = dieta.wait();
        return (false, obraz_radia);
    };
    // H205 D2: vstup prehrávača bez čakania – správa celá alebo vôbec, Domov sa na plnej rúre nezasekne
    let mut vstup_prehravaca = RuraPrehravaca::nova(vstup_prehravaca);
    ZIADOST_OBRAZOVKY.store(false, Ordering::Relaxed);
    // H83: poradie jazykov zvuku z nastavení Domova (zapamätaný jazyk stanice má v prehrávači prednosť)
    let s_poradim = |u: &lyra_prud::UlohaPrudu| lyra_prud::UlohaPrudu {
        poradie_jazykov: crate::nastavenia_krabicky::poradie_jazykov_domova().zvuk,
        ..u.clone()
    };
    if let Err(e) = s_poradim(uloha).zapis(&mut vstup_prehravaca) {
        println!("TV IPTV: úloha pre prehrávač sa nezapísala: {e}");
        let _ = dieta.kill();
        let _ = dieta.wait();
        return (false, obraz_radia);
    }
    if !vstup_prehravaca.odosli("úloha") {
        let _ = dieta.kill();
        let _ = dieta.wait();
        return (false, obraz_radia);
    }
    println!("TV IPTV: prehrávač spustený ({uloha:?})");
    // H202: číslo, meno, logo a relácia stanice na chvíľu nad obrazom; H237: logo, ktoré zoznam ešte nemá, sa vypýta
    posli_panel_stanice(&mut vstup_prehravaca, r);
    let mut logo_panela = vypytaj_logo_panela(vlakno, r);
    // H421: nová stanica zo zoznamu – predošlá je tá, ktorá hrala pred ňou
    r.sleduj_stanicu();
    // H196 D1: čítanie s príznakom opustenia – oneskorený koniec opusteného prehrávača neukončí ďalšiu stanicu
    let Ok(citanie_opustene) = citaj_vystup_prehravaca(vystup, odosli.clone(), "prehravac-prud") else {
        let _ = dieta.kill();
        let _ = dieta.wait();
        return (false, obraz_radia);
    };
    // H120: stanica hrá – číslo hrajúcej stanice ju nespúšťa znova
    r.hra = true;
    // H202: kým sa stanica otvára, zoznam ostáva – v paneli čísla „<meno> – Spúšťa sa…“; OK vtedy nič nezastaví
    let mut otvara = true;
    ukaz_otvaranie(&mut obraz_radia, r, v);
    let mut koniec_vstupu = false;
    // poistka: od Stop/Späť/Domov alebo chyby prehrávača
    // H171: posledná stanica sa neotvorila – server ju odmietol (kód HTTP 4xx) → hlásenie v zozname
    let mut odmietnuta: Option<u16> = None;
    // poistka: Stop, chyba → po 3 s SIGKILL; H195: po ďalších 3 s opustiť (stav D); H196 D2: odpočet sa nepredlžuje
    let mut poistka_prehravaca = PoistkaPrehravaca::default();
    let mut opusteny = false;
    // H205 D1: kreslenie zoznamu na obrazovke relácie odložené, kým v kanáli nič nečaká
    let mut odlozene = OdlozeneKreslenie::default();
    // H205 D1: prehrávač nedostal obrazovku do svojho limitu – hlásenie v zozname
    let mut bez_obrazovky = false;
    loop {
        match poistka_prehravaca.krok(std::time::Instant::now()) {
            KrokPoistky::Zabi => {
                println!("TV IPTV: prehrávač neskončil do 3 s po Stop alebo chybe – ukončený (poistka)");
                let _ = dieta.kill();
            }
            KrokPoistky::Opusti => {
                citanie_opustene.store(true, Ordering::Relaxed);
                zaznam_opusteneho("IPTV", dieta.id());
                opusteny = true;
                break;
            }
            KrokPoistky::Nic => {}
        }
        // H205 D1: najprv správy, ktoré už čakajú (žiadosť o obrazovku prednostne), kreslí sa až pri prázdnom kanáli
        let mut predom = None;
        match pred_prijatim(vstup, &odlozene, ZIADOST_OBRAZOVKY.load(Ordering::Relaxed)) {
            PredPrijatim::Sprava(x) => predom = Some(x),
            PredPrijatim::Kreslit => {
                let k = std::mem::take(&mut odlozene);
                if let Some(o) = &mut obraz_radia {
                    k.nakresli(o, r, v);
                }
                continue;
            }
            PredPrijatim::Cakat => {}
        }
        // číslo stanice: čaká sa najviac do termínu výberu; poistka: najviac do jej termínu (kontrola hore)
        let poistka = poistka_prehravaca.termin();
        let prijate = match (predom, r.termin()) {
            (Some(x), _) => Ok(x),
            (None, termin) => match termin {
                Some(t) if poistka.is_none_or(|p| t <= p) => {
                    match prijmi_do(vstup, t.saturating_duration_since(std::time::Instant::now())) {
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            let k = r.cas_vyprsal(std::time::Instant::now());
                            // panel čísla nad obrazom skryť (D 80b046d); H120: číslo, ktoré nie je v zozname, ostane
                            // chvíľu s hlásením „nie je v zozname“
                            let _ = vstup_prehravaca.riadok(&lyra_prud::riadok_cisla(r.rozpisane_cislo()));
                            for z in k.zaznam {
                                println!("TV {z}");
                            }
                            for p in k.prikazy {
                                let _ = vlakno.send(p);
                            }
                            // H205 D1: zoznam na obrazovke relácie – kreslenie odložené (spolu s ďalšími správami)
                            if obraz_radia.is_some() {
                                odlozene.pridaj(&k.krok);
                            }
                            continue;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => Err(mpsc::RecvError),
                        Ok(x) => Ok(x),
                    }
                }
                _ => match prijmi_s_poistkou(vstup, poistka_prehravaca.od()) {
                    Err(true) => continue,
                    Err(false) => Err(mpsc::RecvError),
                    Ok(x) => Ok(x),
                },
            },
        };
        let z_klavesu = matches!(prijate, Ok(Vstup::Klaves(..)));
        let tlacidlo = match prijate {
            Ok(Vstup::Prehravac(riadok)) => {
                // adresy nikdy do záznamu (prehrávač ich podľa D nevypisuje – obrana navyše)
                if !riadok.contains("://") {
                    println!("TV {riadok}");
                }
                // H196 D7: zaseknutie a chyba aj do denníka na karte
                if riadok_do_dennika_karty(&riadok) {
                    do_dennika_karty(format!("TV IPTV {riadok}"));
                }
                // H202: stanica je otvorená a má obraz – prehrávač potrebuje obrazovku (zoznam staníc ju pustí)
                if riadok.trim() == crate::prehravac_prud::RIADOK_ZIADOST_OBRAZOVKY {
                    ZIADOST_OBRAZOVKY.store(false, Ordering::Relaxed);
                    // H205 d2: po Stop (Späť, Domov, chyba) si zoznam obrazovku nechá – prehrávač skončí bez karty
                    if vstup_prehravaca.zastavena {
                        let _ = vstup_prehravaca.odpoved(crate::prehravac_prud::RIADOK_OBRAZOVKA_NIE);
                        continue;
                    }
                    otvara = false;
                    let _ = r.skry_hlasenie();
                    obraz_radia = None;
                    odlozene = OdlozeneKreslenie::default();
                    let _ = vstup_prehravaca.odpoved(crate::prehravac_prud::RIADOK_OBRAZOVKA_VOLNA);
                    continue;
                }
                // H80: vlastník prepol jazyk zvuku – zapamätať pre stanicu (nastavenia IPTV na karte)
                if let (Some(j), Some(i)) = (lyra_prud::volba_zvuku::volba_z_riadku(&riadok), r.prehravana) {
                    let _ = vlakno.send(crate::iptv::PrikazIptv::JazykZvuku(i, j));
                }
                // chyba prehrávača: zastaviť a vrátiť zoznam staníc (poistka, ak neskončí sám)
                if chyba_prehravaca(&riadok) {
                    odmietnuta = stanica_odmietnuta(&riadok);
                    // H205 D1: prehrávač obrazovku nedostal (zoznam ju nepustil včas) – hlásenie v zozname
                    bez_obrazovky |= riadok.contains(crate::prehravac_prud::CHYBA_OBRAZOVKY);
                    vstup_prehravaca.stop();
                    poistka_prehravaca.zastav(std::time::Instant::now());
                }
                // rádio: obrazovku má relácia – zoznam staníc. H202: obrazovku relácia často ešte drží (stanica
                // sa otvárala bez nej) – len „Spúšťa sa…“ preč
                if riadok.trim() == "PRUD_LEN_ZVUK" {
                    otvara = false;
                    let hlasenie = r.skry_hlasenie();
                    match &mut obraz_radia {
                        Some(o) => {
                            if hlasenie.is_some()
                                && let Some(k) = r.kresli(v)
                            {
                                o.prenes(&k);
                                r.vrat_kreslic(k);
                            }
                        }
                        None => match Obrazovka::otvor() {
                            Ok(mut o) => {
                                o.meno = "IPTV";
                                if let Some(k) = r.kresli(v) {
                                    o.prenes(&k);
                                    r.vrat_kreslic(k);
                                }
                                obraz_radia = Some(o);
                            }
                            Err(e) => println!("TV IPTV: rádio – obrazovka sa neotvorila: {e}"),
                        },
                    }
                }
                continue;
            }
            Ok(Vstup::PrehravacKoniec) | Err(_) => break,
            Ok(Vstup::Koniec) => {
                koniec_vstupu = true;
                vstup_prehravaca.stop();
                poistka_prehravaca.zastav(std::time::Instant::now());
                continue;
            }
            // prepnutie stanice: úloha ďalšej stanice tomu istému prehrávaču. H202: obrazovku (rádio, zoznam staníc)
            // si prehrávač vypýta sám, keď ďalšia stanica bude mať obraz – dovtedy ostane zoznam
            Ok(Vstup::Iptv(crate::iptv::SpravaIptv::Uloha(u))) => {
                if let Err(e) = s_poradim(&u).zapis(&mut vstup_prehravaca) {
                    println!("TV IPTV: úloha prepnutia sa nezapísala: {e}");
                }
                vstup_prehravaca.odosli("úloha prepnutia");
                // H202: panel stanice po prepnutí (CH±, číslo); zoznam na obrazovke (rádio) – „Spúšťa sa…“
                posli_panel_stanice(&mut vstup_prehravaca, r);
                // H237: logo stanice mimo viditeľnej časti zoznamu – vypýtať, po príchode panel znova
                logo_panela = vypytaj_logo_panela(vlakno, r);
                if obraz_radia.is_some() {
                    otvara = true;
                    ukaz_otvaranie(&mut obraz_radia, r, v);
                }
                continue;
            }
            // program, logá a ostatné správy vlákna – do relácie (zoznam sa prekreslí po prehrávaní)
            Ok(Vstup::Iptv(sprava)) => {
                let logo = match &sprava {
                    crate::iptv::SpravaIptv::Logo(i, _) => Some(*i),
                    _ => None,
                };
                let k = r.sprava(sprava);
                // H237: prišlo logo stanice, ktorej panel ho nemal – panel znova (s logom), kým je na obrazovke
                if let (Some(i), Some((j, od))) = (logo, logo_panela)
                    && i == j
                {
                    logo_panela = None;
                    if od.elapsed() <= LOGO_PANELA_DO && r.prehravana == Some(i) {
                        posli_panel_stanice(&mut vstup_prehravaca, r);
                    }
                }
                for z in k.zaznam {
                    println!("TV {z}");
                }
                for p in k.prikazy {
                    let _ = vlakno.send(p);
                }
                // H205 D1: logo, program, stanice – na obrazovke relácie kreslenie odložené (len zmenené časti,
                // spolu s ďalšími správami; žiadosť o obrazovku má prednosť)
                if obraz_radia.is_some() {
                    odlozene.pridaj(&k.krok);
                }
                continue;
            }
            Ok(Vstup::Tlacidlo(t)) => t,
            Ok(Vstup::Klaves(k, _)) => match ovladac::z_klavesu(k) {
                Some(t) => t,
                None => continue,
            },
            Ok(x) => {
                ine.push(x);
                continue;
            }
        };
        // H421: predošlá stanica – zmena prehrávanej (CH±, číslo) od posledného tlačidla
        r.sleduj_stanicu();
        // H120 (bod 23): OK počas písania čísla stanice = stanica s týmto číslom hneď (nie zoznam staníc)
        let krok = match krok_zivej(tlacidlo) {
            KrokZivej::Zoznam if tlacidlo == Tlacidlo::Ok && r.pise_cislo() => {
                let k = r.potvrd_cislo();
                let _ = vstup_prehravaca.riadok(&lyra_prud::riadok_cisla(r.rozpisane_cislo()));
                for z in k.zaznam {
                    println!("TV {z}");
                }
                for p in k.prikazy {
                    let _ = vlakno.send(p);
                }
                continue;
            }
            KrokZivej::Cislica(c) => {
                if !r.pise_cislo() {
                    println!(
                        "TV IPTV: číslo stanice – prvá číslica počas vysielania ({})",
                        if z_klavesu { "ovládač IR / klávesnica" } else { "ovládač TV (CEC)" }
                    );
                }
                let k = r.cislica(c, std::time::Instant::now());
                // rozpísané číslo a meno stanice nad obrazom (panel C v rovine OSD prehrávača, D 80b046d)
                let _ = vstup_prehravaca.riadok(&lyra_prud::riadok_cisla(r.rozpisane_cislo()));
                for z in k.zaznam {
                    println!("TV {z}");
                }
                for p in k.prikazy {
                    let _ = vlakno.send(p);
                }
                // pri rádiu je rozpísané číslo v hlavičke zoznamu (H205 D1: kreslí sa pri prázdnom kanáli)
                if obraz_radia.is_some() {
                    odlozene.pridaj(&k.krok);
                }
                continue;
            }
            KrokZivej::Stanica(krok) => krok,
            // H202: OK počas otvárania stanice – zoznam už je na obrazovke, stanicu nezastaviť
            KrokZivej::Zoznam if tlacidlo == Tlacidlo::Ok && otvara => {
                println!("TV IPTV: OK počas otvárania stanice – nič (zoznam je na obrazovke)");
                continue;
            }
            KrokZivej::Zoznam | KrokZivej::Domov => {
                // H70: Domov – po vysielaní na Domov (relácia IPTV sa zavrie); OK (vlastník 7. 12.) – zoznam staníc
                if tlacidlo == Tlacidlo::Domov {
                    DOMOV_POCAS_FILMU.store(true, Ordering::Relaxed);
                }
                if tlacidlo == Tlacidlo::Ok {
                    println!("TV IPTV: OK počas vysielania – zoznam staníc (H70)");
                }
                vstup_prehravaca.stop();
                poistka_prehravaca.zastav(std::time::Instant::now());
                continue;
            }
            KrokZivej::Prehravacu(p) => {
                let _ = vstup_prehravaca.riadok(&ovladac::riadok(p));
                continue;
            }
            KrokZivej::Zvuk(k) => {
                // H80: prehrávač prepne zvuk bez prerušenia obrazu a ohlási `IPTV: zvuk <jazyk> (i/N)`
                println!(
                    "TV IPTV: zvuk – {} jazyk ({tlacidlo:?}, {})",
                    if k > 0 { "ďalší" } else { "predošlý" },
                    if z_klavesu { "ovládač IR / klávesnica" } else { "ovládač TV (CEC)" }
                );
                let _ = vstup_prehravaca.riadok(&lyra_prud::volba_zvuku::riadok_ziadosti(k));
                continue;
            }
            KrokZivej::Oblubena => {
                // H202: ☰ počas vysielania – stanica do Obľúbených staníc (alebo preč); panel stanice to povie
                if let Some((_, ano, k)) = r.prepni_oblubenu_prehravanej() {
                    for z in k.zaznam {
                        println!("TV {z}");
                    }
                    for p in k.prikazy {
                        let _ = vlakno.send(p);
                    }
                    let text = orchidea_tv::texty::text(
                        v.jazyk,
                        if ano { "iptv.stanica.pridana" } else { "iptv.stanica.odobrata" },
                    );
                    posli_panel_stanice_s(&mut vstup_prehravaca, r, Some(text));
                    // rádio (zoznam na obrazovke relácie): ★ v zozname hneď (H205 D1: pri prázdnom kanáli)
                    if obraz_radia.is_some() {
                        odlozene.pridaj(&crate::iptv::KrokIptv::Kresli);
                    }
                }
                continue;
            }
            KrokZivej::Panel => {
                // H421: Info – panel stanice znova (číslo, meno, logo, relácia)
                println!("TV IPTV: Info počas vysielania – panel stanice");
                posli_panel_stanice(&mut vstup_prehravaca, r);
                continue;
            }
            KrokZivej::PoslednaStanica => {
                // H421: Predošlá stanica – posledná pozeraná (prehrávač tej istej relácie, ako CH±)
                match r.predosla_stanica() {
                    Some(i) => {
                        println!(
                            "TV IPTV: prepnutie stanice – predošlá stanica ({})",
                            if z_klavesu { "ovládač IR / klávesnica" } else { "ovládač TV (CEC)" }
                        );
                        let _ = vlakno.send(crate::iptv::PrikazIptv::Prehraj(i));
                    }
                    None => println!("TV IPTV: predošlá stanica – iná ešte nehrala"),
                }
                continue;
            }
            KrokZivej::Nic => continue,
        };
        // H70: prepnutie do záznamu – odkiaľ prišlo (kláves IR/klávesnice alebo tlačidlo TV cez CEC); pri ďalšej skúške
        // je vidieť, či šípka ovládača X96 počas vysielania prišla
        match r.susedna(krok) {
            Some(i) => {
                println!(
                    "TV IPTV: prepnutie stanice {} ({tlacidlo:?}, {}) – bez zastavenia prehrávača",
                    if krok > 0 { "ďalšia" } else { "predošlá" },
                    if z_klavesu { "ovládač IR / klávesnica" } else { "ovládač TV (CEC)" }
                );
                r.prehravana = Some(i);
                let _ = vlakno.send(crate::iptv::PrikazIptv::Prehraj(i));
            }
            None => println!("TV IPTV: prepnutie stanice – zoznam staníc nie je (H70)"),
        }
    }
    drop(vstup_prehravaca);
    pozbieraj_prehravac(dieta, opusteny);
    r.hra = false;
    // H202: „Spúšťa sa…“ preč (stanica skončila, kým si vypýtala obrazovku); nevysielajúca dostane hlásenie nižšie
    let _ = r.skry_hlasenie();
    // H171: stanica nedostupná – server žiadosť odmietol; zoznam to povie (nie len návrat bez slova). H202: „Stanica
    // teraz nevysiela“ – a keď si prehrávač obrazovku nevypýtal, zoznam ostal na obrazovke (bez čiernej)
    if let (Some(kod), Some(i)) = (odmietnuta, r.prehravana) {
        println!(
            "TV IPTV: stanica nevysiela – server odmietol (HTTP {kod}), hlásenie v zozname{}",
            if obraz_radia.is_some() { " (zoznam ostal na obrazovke)" } else { "" }
        );
        let _ = r.stanica_nedostupna(i, v.jazyk, std::time::Instant::now());
        // H418: obsadený účet Xtream (iné zariadenie)? Vlákno overí účet a prípadne pošle presnejšie hlásenie
        let _ = vlakno.send(crate::iptv::PrikazIptv::OverUcet(i));
    } else if let (true, Some(i)) = (bez_obrazovky, r.prehravana) {
        // H205 D1: prehrávač obrazovku nedostal (stanica sa nespustila) – hlásenie, nie ticho
        println!("TV IPTV: stanica sa nespustila – prehrávač nedostal obrazovku, hlásenie v zozname");
        let _ = r.hlasenie_o_stanici(i, "iptv.stanica.nespustila", v.jazyk, std::time::Instant::now());
        let _ = vlakno.send(crate::iptv::PrikazIptv::OverUcet(i));
    }
    (koniec_vstupu, obraz_radia)
}

/// Server médií S3 (R434): vlákno siete (raz za beh procesu) a nová relácia – z dlaždice Domova (domov servera) alebo
/// z Nastavení → Server médií (`na_nastavenia` – rovno nastavenia S3). Bez adresy relácia otvorí zadanie adresy.
/// **H394:** `titul` – plagát Kinovne na Domove: rovno detail titulu (Späť z neho → Domov).
#[allow(clippy::too_many_arguments)]
fn otvor_s3(
    na_nastavenia: bool,
    titul: Option<(String, Option<bool>)>,
    odosli: &mpsc::Sender<Vstup>,
    s3_vlakno: &mut Option<mpsc::Sender<crate::s3::PrikazS3>>,
    s3: &mut Option<crate::s3::RelaciaS3>,
    o: &mut Obrazovka,
    d: &mut Domov,
    v: &Vzhlad,
    st: StupnicaTv,
) {
    // H71: rozpis otvorenia – vlákno (spustené už na pozadí?), relácia (obrazovka z pamäte), prvý obraz
    let zaciatok = std::time::Instant::now();
    vlakno_s3_z_pozadia(s3_vlakno);
    let na_pozadi = s3_vlakno.is_some();
    if s3_vlakno.is_none() {
        match spusti_s3(odosli) {
            Ok(t) => *s3_vlakno = Some(t),
            Err(e) => println!("TV S3: {e}"),
        }
    }
    if s3_vlakno.is_none() {
        return;
    }
    let po_vlakne = std::time::Instant::now();
    let (r, krok) = if na_nastavenia {
        let (r, prikazy) = crate::s3::RelaciaS3::nova_na_nastaveniach(st, o.mierka);
        let zaznam = vec!["S3: otvorené (Nastavenia)".into()];
        (r, crate::s3::VysledokS3 { krok: crate::s3::KrokS3::Nic, prikazy, zaznam })
    } else {
        // H71: domov servera hneď – obrazovka z minulého zatvorenia, inak z pamäte (RAM, karta); obnova na pozadí
        let odlozeny = ODLOZENY_S3.with(|x| x.borrow_mut().take());
        let (r, mut krok) = crate::s3::RelaciaS3::nova_z_pamate(st, o.mierka, pamat_s3().citaj(), odlozeny);
        krok.zaznam.insert(0, "S3: otvorené".into());
        (r, krok)
    };
    let z_pamate = krok.krok == crate::s3::KrokS3::Kresli;
    // H99: Filmy a Seriály z pamäte procesu (vlákno do nej píše, relácia z nej ukáže prvú stranu hneď)
    let mut r = r;
    r.pouzi_pamat_kniznic(pamat_s3().kniznice());
    // H394: plagát Kinovne na Domove – rovno detail titulu (súhrn z domova S3 v pamäti; jedno kreslenie – detail)
    let mut krok = krok;
    if let Some((id, prehrat)) = titul {
        let suhrn = pamat_s3().citaj().and_then(|u| u.domov.polozky.get(&id).cloned());
        let detail = match prehrat {
            Some(od_zaciatku) => r.prehraj_z_domova_tv(id, od_zaciatku, suhrn), // H440: hneď prehrať
            None => r.otvor_z_domova_tv(id, suhrn),
        };
        krok.prikazy.extend(detail.prikazy);
        krok.zaznam.extend(detail.zaznam);
        krok.krok = detail.krok;
    }
    *s3 = Some(r);
    let po_relacii = std::time::Instant::now();
    // H65: prvé viditeľné plagáty S3 (domov) sú úvod – rozohriatie po ďalšom štarte ich načíta najprv
    crate::plagaty::otvorena("s3");
    vykonaj_s3(krok, s3_vlakno.as_ref(), s3, o, d, v);
    let ms = |a: std::time::Instant, b: std::time::Instant| b.saturating_duration_since(a).as_millis();
    let teraz = std::time::Instant::now();
    // H71: riadok „TV S3: otvorenie z pamäte X ms“ – po obnove zo servera ešte raz s „obnova Y ms · zmien Z“
    if z_pamate && let Some(r) = s3.as_mut() {
        r.otvorene_za(ms(zaciatok, teraz));
    }
    println!(
        "TV S3: otvorenie {} {} ms (vlákno {} {} ms, relácia {} ms, obraz {} ms)",
        if z_pamate { "z pamäte" } else { "bez pamäte – obraz až po údajoch servera; príprava" },
        ms(zaciatok, teraz),
        if na_pozadi { "z pozadia" } else { "spustené teraz" },
        ms(zaciatok, po_vlakne),
        ms(po_vlakne, po_relacii),
        ms(po_relacii, teraz)
    );
}

/// H72: koniec relácie (IPTV, doplnky) pre službu plagátov – pri každom odchode z funkcie relácie (aj `?`).
struct ZatvorenaPlagatom(crate::plagaty::Skupina);

impl Drop for ZatvorenaPlagatom {
    fn drop(&mut self) {
        crate::plagaty::zatvorena(self.0);
    }
}

/// Skúška 6. 12. (vlastník: plagáty sa načítavajú dlho, „ťažko sa v tom pohybuje“): plagát neprekreslí obrazovku
/// S3 hneď – celá obrazovka trvá na 02 X96 270–300 ms a každý plagát by zdržal ďalší kláves. Odložené plagáty sa
/// nakreslia s nasledujúcim klávesom (jeho obraz ich už má), inak po [`PLAGATY_PO_KLAVESE`] od posledného klávesu,
/// najčastejšie raz za [`PLAGATY_NAJCASTEJSIE`].
const PLAGATY_PO_KLAVESE: std::time::Duration = std::time::Duration::from_millis(400);
const PLAGATY_NAJCASTEJSIE: std::time::Duration = std::time::Duration::from_millis(800);

/// Kedy smú odložené plagáty S3 na obrazovku (po poslednom klávese a poslednom kreslení plagátov).
fn termin_plagatov(posledny_vstup: std::time::Instant, posledne: std::time::Instant) -> std::time::Instant {
    (posledny_vstup + PLAGATY_PO_KLAVESE).max(posledne + PLAGATY_NAJCASTEJSIE)
}

/// **H96 – ľavé menu bez OK** (vlastník 7. 12. 21:01: „pri pohybe na Filmy/Domov/Seriály sa má kategória ukázať
/// sama“; C 745fcec): termín náhľadu časti ľavého menu v hostiteľovi (S3, IPTV, Doplnky). Po **každom** klávese sa
/// hostiteľ spýta relácie (`potrebny_pokoj`) a termín nastaví od klávesu alebo zruší – ďalší kláves ho tak posunie
/// (rýchly pohyb cez viac položiek nevyvolá náhľad pre každú). Slučka spí presne do termínu (ako odložené plagáty –
/// [`termin_plagatov`]); obrazovka časovač nemá (chladný systém).
#[derive(Debug, Default)]
struct PokojMenu(Option<std::time::Instant>);

impl PokojMenu {
    /// Po klávese (čas `kluc`): `Some(ms)` od relácie = nový termín, `None` = bez termínu.
    fn po_klavese(&mut self, kluc: std::time::Instant, ms: Option<u32>) {
        self.0 = ms.map(|ms| kluc + Duration::from_millis(u64::from(ms)));
    }

    fn termin(&self) -> Option<std::time::Instant> {
        self.0
    }

    /// Čakanie slučky skrátené na termín.
    fn cakaj(&self, cakaj: Duration, teraz: std::time::Instant) -> Duration {
        self.0.map_or(cakaj, |t| cakaj.min(t.saturating_duration_since(teraz)))
    }

    /// Termín uplynul – vráti ho (od neho sa meria obraz) a zruší; inak `None`.
    fn uplynul(&mut self, teraz: std::time::Instant) -> Option<std::time::Instant> {
        match self.0 {
            Some(t) if teraz >= t => self.0.take(),
            _ => None,
        }
    }

    /// Náhľad teraz? Termín uplynul a kláves nečaká na spracovanie – slučka mohla byť po termíne zaneprázdnená
    /// (správy siete) a kláves prijatý vláknom vstupu je ešte v kanáli. `po_casovaci` = čakanie skončilo časovačom
    /// (kanál bol prázdny – kláves určite nie; aj keby záznam prijatých klávesov nesedel).
    fn nahlad(&mut self, teraz: std::time::Instant, po_casovaci: bool) -> Option<std::time::Instant> {
        if !po_casovaci && kluc_caka() {
            return None;
        }
        self.uplynul(teraz)
    }

    fn zrus(&mut self) {
        self.0 = None;
    }
}

/// H96: riadok merania náhľadu menu – od pokoja (termín) po obraz v buffri; bez obrazu (časť čaká na údaje) len čas
/// spracovania.
fn riadok_nahladu(kto: &str, pokoj: std::time::Instant, obraz: bool) -> String {
    let ms = pokoj.elapsed().as_millis();
    if obraz {
        format!("TV vstup ({kto}, náhľad menu): pokoj → obraz {ms} ms")
    } else {
        format!("TV vstup ({kto}, náhľad menu): pokoj → bez obrazu ({ms} ms; čaká na údaje alebo bez zmeny)")
    }
}

/// R434: vykoná krok relácie S3 – riadky do záznamu, príkazy vláknu, kreslenie alebo návrat na Domov.
fn vykonaj_s3(
    v: crate::s3::VysledokS3,
    vlakno: Option<&mpsc::Sender<crate::s3::PrikazS3>>,
    relacia: &mut Option<crate::s3::RelaciaS3>,
    o: &mut Obrazovka,
    d: &mut Domov,
    vz: &Vzhlad,
) -> Option<lyra_prud::UlohaS3> {
    for z in v.zaznam {
        println!("TV {z}");
    }
    // H462: stav obrazovky pre robota na meranie (len keď klávesy dáva on)
    crate::s3::robot_obrazovka::po_kroku(relacia.as_ref());
    if let Some(s) = relacia.as_ref().and_then(|r| r.stopa()) {
        crate::ovladanie::brana::obrazovka(s); // H497: nová obrazovka pre staré OK a Späť
    }
    o.meno = "S3";
    if let Some(t) = vlakno {
        for p in v.prikazy {
            posli_s3(t, p);
        }
    }
    match v.krok {
        crate::s3::KrokS3::Nic => {}
        // H57: pohyb v ľavom menu – len pás menu na uloženom obsahu (meranie „TV vstup (S3, menu)“); keď ho
        // relácia nedá (prvé zameranie menu), celé kreslenie
        crate::s3::KrokS3::KresliMenu => {
            if let Some((p, x0, y0)) = relacia.as_mut().and_then(|r| r.kresli_menu(vz)) {
                o.meno = "S3, menu";
                o.prenes_body(p, x0, y0);
                o.domov_na_obrazovke = false;
            } else if let Some(r) = relacia.as_mut()
                && let Some(k) = r.kresli(vz)
            {
                o.prenes(&k);
                // H62: obraz na televízore si drží relácia (výrezy, návrat zo zásobníka)
                r.vrat_kreslic(k);
            }
        }
        crate::s3::KrokS3::Kresli => {
            if let Some(r) = relacia.as_mut()
                && let Some(k) = r.kresli(vz)
            {
                // H71: pohyb, ktorý kreslí celé – dôvod do riadku merania odozvy (posun radov, nová strana)
                if let Some(m) = r.vezmi_dovod_celeho() {
                    o.meno = m;
                }
                o.prenes(&k);
                r.vrat_kreslic(k);
            }
        }
        // H57-3: pohyb na domove a v knižnici – len zmenené časti (meranie „TV vstup (S3, oblasť)“); keď ich
        // relácia nedá alebo je na obraze ešte Domov TV, celé kreslenie
        crate::s3::KrokS3::KresliOblast { casti } => {
            let domov_tv = o.domov_na_obrazovke;
            let casti = if o.domov_na_obrazovke {
                None
            } else {
                relacia.as_mut().and_then(|r| r.kresli_casti(vz, &casti))
            };
            if let Some(casti) = casti {
                o.meno = "S3, oblasť";
                for (c, p) in &casti {
                    let x0 = (c.x * o.mierka).round().max(0.0) as usize;
                    let y0 = (c.y * o.mierka).round().max(0.0) as usize;
                    o.prenes_body(p, x0, y0);
                }
            } else if let Some(r) = relacia.as_mut()
                && let Some(k) = r.kresli(vz)
            {
                // H71: prečo výrez nešiel – do riadku merania odozvy
                let dovod = r.vezmi_dovod_celeho();
                o.meno =
                    if domov_tv { "S3, celé – Domov TV na obraze" } else { dovod.unwrap_or("S3, celé") };
                o.prenes(&k);
                // H62: obraz na televízore si drží relácia (výrezy, návrat zo zásobníka)
                r.vrat_kreslic(k);
            }
        }
        crate::s3::KrokS3::Zavriet => {
            // H71: obrazovka domova S3 (a jej obraz) pre ďalšie otvorenie
            if let Some(odlozeny) = relacia.as_mut().and_then(|r| r.odloz()) {
                ODLOZENY_S3.with(|x| *x.borrow_mut() = Some(odlozeny));
            }
            *relacia = None;
            // H301: pevný bod pre robota používateľa (a denník) – Domov so zameraním na S3 (H236)
            println!("TV S3: zatvorené");
            // H72: riadok dávky plagátov hneď (aj plagáty len z RAM)
            crate::plagaty::zatvorena("s3");
            // H394: rady Kinovne na Domove podľa pamäte (Pokračovať sa po filme zmení); zatvorenie zrušilo čakajúce
            // plagáty skupiny `s3` – Domov si chýbajúce vypýta znova (ďalšia udalosť slučky), tie z RAM má hneď
            let _ = obnov_kinovnu(d);
            d.zabudni_ziadosti_plagatov();
            let mut vlakno_plagatov = vlakno.cloned();
            let _ = plagaty_kinovne(d, &mut vlakno_plagatov, o.mierka);
            // H453: po filme prvý plagát Pokračovať v sledovaní (bez neho ostáva dlaždica S3)
            skratky_domova::po_zatvoreni_s3(d);
            o.kresli(d, vz);
        }
        // R437: film – obrazovku uvoľní a prehrávač spustí volajúci (`prehraj_s3`); H453: značka pre návrat
        crate::s3::KrokS3::Prehraj(u) => {
            skratky_domova::film_s3();
            return Some(*u);
        }
    }
    None
}

/// Riadok prehrávača S3 smie do záznamu? Úloha a adresy (`S3_ULOHA`, `S3_USEK`, `S3_ADRESA`) nikdy; ani riadok
/// s adresou (`://`) – obrana navyše, prehrávač ich podľa D nevypisuje. `S3_SIET` (každé 2 s) len vláknu –
/// do záznamu ide výsledok merania.
fn riadok_prehravaca_do_zaznamu(r: &str) -> bool {
    !r.contains("://")
        && !r.starts_with("S3_SIET ")
        && (!r.starts_with("S3_") || riadok_prehravaca_pre_vlakno(r))
}

/// Riadky prehrávača pre vlákno S3 (len čísla a id): priebeh, nová adresa, zmena stopy, ďalší diel (R437, R439),
/// meranie siete (S3-6 d).
fn riadok_prehravaca_pre_vlakno(r: &str) -> bool {
    r.starts_with("S3_PRIEBEH ")
        || r.starts_with("S3_SIET ")
        || r.starts_with("S3_NOVA_ADRESA ")
        || r.starts_with("S3_ZMENA ")
        // H478: aj predchádzajúci diel
        || matches!(r.trim(), "S3_DALSI" | "S3_PREDOSLY")
        // H322: verzia H.264 mimo rozsahu dekodéra – vlákno ukáže okno s ponukou inej verzie
        || r.starts_with(crate::rozsah_h264::RIADOK_S3)
}

/// **H168 (kontrola H178 d4):** nová úloha je ten istý film (zmena stopy, nová relácia HLS od polohy), nie ďalší
/// diel – rovnaký názov a podnázov pre OSD a rovnaká dĺžka (diel seriálu má iný podnázov „S1 E2 · …“).
fn ten_isty_film(stara: &lyra_prud::UlohaS3, nova: &lyra_prud::UlohaS3) -> bool {
    stara.dlzka_ms.is_some()
        && stara.dlzka_ms == nova.dlzka_ms
        && stara.popis.nazov == nova.popis.nazov
        && stara.popis.podnazov == nova.popis.podnazov
}

/// R447: súbor titulkov na vstup prehrávača (`S3_TITULKY_SUBOR`, D 684dec2); do záznamu id a dĺžka.
fn zapis_titulky_prehravacu(w: &mut dyn std::io::Write, t: &crate::s3::SuborTitulkov) {
    match lyra_prud::s3::zapis_titulky(w, &t.id, &t.bajty) {
        Ok(()) => println!("TV S3: titulky pre prehrávač ({t:?})"),
        Err(e) => println!("TV S3: titulky sa nezapísali ({t:?}): {e}"),
    }
}

/// R443 (prosba D #27 7411517527): tlačidlo pre prehrávač S3 ako surový riadok `CEC <kód>` – prehrávač ho sám
/// rozdelí medzi OSD a príkazy filmu (`tlacidlo_z_riadku`). Kód je prvý kód CEC (HDMI 1.4b, tabuľka 27), z ktorého
/// `ovladac::z_cec` vráti to isté tlačidlo; riadky `KLAVES` idú bez zmeny. Home / End (H41) v CEC nie sú – idú ako
/// `KLAVES` s kódom jadra (`ovladac::z_klavesu` vráti to isté tlačidlo).
fn riadok_tlacidla_pre_prehravac(t: Tlacidlo) -> String {
    let kod: u8 = match t {
        Tlacidlo::Zaciatok => return "KLAVES 102".into(),
        Tlacidlo::Koniec => return "KLAVES 107".into(),
        Tlacidlo::Ok => 0x00,
        Tlacidlo::Hore => 0x01,
        Tlacidlo::Dole => 0x02,
        Tlacidlo::Vlavo => 0x03,
        Tlacidlo::Vpravo => 0x04,
        Tlacidlo::Domov => 0x09,
        Tlacidlo::Ponuka => 0x0A,
        Tlacidlo::Spat => 0x0D,
        Tlacidlo::Cislo(c) => 0x20 + c.min(9),
        Tlacidlo::HlasitostHore => 0x41,
        Tlacidlo::HlasitostDole => 0x42,
        Tlacidlo::Ticho => 0x43,
        Tlacidlo::Prehraj => 0x44,
        Tlacidlo::Stop => 0x45,
        Tlacidlo::Pauza => 0x46,
        Tlacidlo::Dozadu => 0x48,
        Tlacidlo::Dopredu => 0x49,
        Tlacidlo::Dalsi => 0x4B,
        Tlacidlo::Predosly => 0x4C,
        Tlacidlo::PrehrajPauza => 0x61,
        Tlacidlo::StranaHore => 0x30,
        Tlacidlo::StranaDole => 0x31,
        Tlacidlo::Zvuk => 0x33,
        // H421: Titulky, Info, Predošlá stanica, farebné (HDMI 1.4b, tabuľka 27)
        Tlacidlo::PredoslaStanica => 0x32,
        Tlacidlo::Info => 0x35,
        Tlacidlo::Titulky => 0x51,
        Tlacidlo::Farba(ovladac::Farba::Modra) => 0x71,
        Tlacidlo::Farba(ovladac::Farba::Cervena) => 0x72,
        Tlacidlo::Farba(ovladac::Farba::Zelena) => 0x73,
        Tlacidlo::Farba(ovladac::Farba::Zlta) => 0x74,
    };
    format!("CEC {kod}")
}

/// **H215:** najdlhšie čakanie na úlohu ďalšieho dielu po `S3_DALSI`, keď prehrávač už skončil (plán servera).
const CAKANIE_DALSIEHO_DIELU: Duration = Duration::from_secs(20);

/// R437: film zo servera S3 – `klic --prehraj --s3` ako samostatný proces (ako A6). Úloha ide na jeho vstup **ako
/// prvá**, potom príkazy ovládača (`ovladac::riadok`); výstup chodí do kanála slučky (`Vstup::Prehravac`):
/// `S3_PRIEBEH` a `S3_NOVA_ADRESA` → vlákno S3, nová adresa prúdu → `S3_ADRESA` na vstup, `FILM…` do záznamu.
/// Vráti, či správca systému medzitým zavrel vstup (Domov potom skončí), správy S3 odložené počas filmu a úlohu
/// ďalšieho dielu (R439 – po `S3_DALSI` vlákno pošle novú úlohu, tento prehrávač sa zastaví a volajúci spustí nový);
/// počasie a stav obrazu (A8, A14) odloží do `ine` – po filme ich slučka dostane znova. **H222:** posledné – či
/// používateľ počas filmu (alebo čakania na ďalší diel) stlačil kláves (počítadlo dielov bez klávesu).
fn prehraj_s3(
    uloha: &lyra_prud::UlohaS3,
    vstup: &mpsc::Receiver<Vstup>,
    odosli: &mpsc::Sender<Vstup>,
    vlakno: Option<&mpsc::Sender<crate::s3::PrikazS3>>,
    ine: &mut Vec<Vstup>,
    // R447: na vstupe titulky pre tento prehrávač (hneď po úlohe), na výstupe titulky pre ďalší
    titulky: &mut Vec<crate::s3::SuborTitulkov>,
    // H168 (kontrola H178 d4): nová úloha toho istého filmu (zmena stopy) – režim obrazovky smie ostať
    ten_isty_film: bool,
) -> (bool, Vec<crate::s3::SpravaS3>, Option<lyra_prud::UlohaS3>, bool, BehS3) {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut odlozene = Vec::new();
    let koniec_filmu = |vlakno: Option<&mpsc::Sender<crate::s3::PrikazS3>>| {
        if let Some(t) = vlakno {
            let _ = t.send(crate::s3::PrikazS3::KoniecFilmu);
        }
    };
    let mut dieta = match Command::new("/proc/self/exe")
        .args(["--prehraj", "--s3"])
        // H26: jazyk OSD a karta zvuku z Nastavení na TV
        .envs(prostredie_prehravaca())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(d) => d,
        Err(e) => {
            println!("TV S3: prehrávač sa nespustil: {e}");
            koniec_filmu(vlakno);
            return (false, odlozene, None, false, BehS3::default());
        }
    };
    let (Some(mut vstup_prehravaca), Some(vystup)) = (dieta.stdin.take(), dieta.stdout.take()) else {
        let _ = dieta.kill();
        let _ = dieta.wait();
        koniec_filmu(vlakno);
        return (false, odlozene, None, false, BehS3::default());
    };
    // úloha ako prvá – pred akýmkoľvek príkazom ovládača (D)
    if let Err(e) = uloha.zapis(&mut vstup_prehravaca) {
        println!("TV S3: úloha pre prehrávač sa nezapísala: {e}");
        let _ = dieta.kill();
        let _ = dieta.wait();
        koniec_filmu(vlakno);
        return (false, odlozene, None, false, BehS3::default());
    }
    println!("TV S3: film – prehrávač spustený ({uloha:?})");
    // H51b (A 7476299056): ďalší diel, zmena stopy pri HLS – nový prehrávač otvára cez sieť; poistka KLÍČA po konci
    // predošlého (`FILM_VYSLEDOK … stav=ok`) počká na otvorenie (najviac 30 s + rezerva), nie len 20 s. Bez čakajúcej
    // otázky poistky riadok nič nerobí a do záznamu nejde.
    println!("TV {}", crate::prehravac_prud::riadok_otvarania());
    if ten_isty_film {
        let _ = writeln!(vstup_prehravaca, "{}", crate::kms::RIADOK_PONECHAJ_REZIM);
    }
    for t in titulky.drain(..) {
        zapis_titulky_prehravacu(&mut vstup_prehravaca, &t);
    }
    // H196 D1: čítanie s príznakom opustenia – oneskorený koniec opusteného prehrávača neukončí ďalší film
    let Ok(citanie_opustene) = citaj_vystup_prehravaca(vystup, odosli.clone(), "prehravac-s3") else {
        let _ = dieta.kill();
        let _ = dieta.wait();
        koniec_filmu(vlakno);
        return (false, odlozene, None, false, BehS3::default());
    };
    let mut koniec_vstupu = false;
    let mut dalsia: Option<lyra_prud::UlohaS3> = None;
    // H215: prehrávač poslal `S3_DALSI` (odpočet, koniec prúdu v závere dielu, tlačidlo) – vlákno žiada plán dielu
    let mut cakam_dalsi = false;
    // H221: používateľ film zastavil (Stop, Domov) – na úlohu ďalšieho dielu sa potom nečaká (`S3_DALSI` mohol
    // odísť v tej istej chvíli – odpočet dobehol, OK na Ďalší diel a hneď Stop)
    let mut zastavil = false;
    // H222: používateľ stlačil počas dielu kláves (ovládač, hlasitosť) – počítadlo dielov bez klávesu odznova
    let mut klaves = false;
    let posli = |w: &mut std::process::ChildStdin, p: ovladac::Prikaz| {
        let _ = writeln!(w, "{}", ovladac::riadok(p));
    };
    // poistka: od Stop, Domov alebo chyby prehrávača; H195: po SIGKILL ešte 3 s, potom opustiť (stav D)
    let mut poistka = PoistkaPrehravaca::default();
    let mut opusteny = false;
    // H325: tepelná brzda filmu 4K – z riadkov prehrávača (`FILM_4K`, `FILM_TEPLO`); `teplo_4k_brzda=nie` ju vypne.
    // H400: na S905X3 v režime používateľa vypnutá vždy (film človeka sa pod 90 °C pre teplo nebrzdí)
    let model = std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
    let mut beh = BehS3::default();
    let mut brzda = crate::teplo_4k::zapnuta(novinka_karty("teplo_4k_brzda"), obraz_u_pouzivatela(), &model)
        .then(crate::teplo_4k::Brzda4k::default);
    loop {
        let prijate = match prijmi_s_poistkou(vstup, poistka.od()) {
            Err(true) => match poistka.krok(std::time::Instant::now()) {
                KrokPoistky::Zabi => {
                    println!("TV S3: prehrávač neskončil do 3 s po Stop alebo chybe – ukončený (poistka)");
                    let _ = dieta.kill();
                    continue;
                }
                KrokPoistky::Opusti => {
                    citanie_opustene.store(true, Ordering::Relaxed);
                    zaznam_opusteneho("S3", dieta.id());
                    opusteny = true;
                    break;
                }
                KrokPoistky::Nic => continue,
            },
            Err(false) => Err(mpsc::RecvError),
            Ok(x) => Ok(x),
        };
        match prijate {
            Ok(Vstup::Prehravac(r)) => {
                if riadok_prehravaca_do_zaznamu(&r) {
                    println!("TV {r}");
                }
                // H196 D7: zaseknutie a chyba aj do denníka na karte
                if riadok_do_dennika_karty(&r) {
                    do_dennika_karty(format!("TV S3 {r}"));
                }
                if chyba_prehravaca(&r) {
                    posli(&mut vstup_prehravaca, ovladac::Prikaz::Stop);
                    poistka.zastav(std::time::Instant::now());
                    // H406: prvá chyba behu (poistka HLS filmu IPTV)
                    if beh.chyba.is_none() {
                        beh.chyba = Some(r.clone());
                    }
                }
                beh.hralo |= r.starts_with("FILM verzia=");
                // H325: film 4K trvalo nad prahom – zastaviť ako tlačidlom Stop (poloha sa uloží), ďalší diel sám
                // nepôjde; vlákno S3 pripraví okno detailu s ponukou FHD (príde po filme ako odložená správa)
                if let Some(z) = brzda.as_mut().and_then(|b| b.riadok(&r)) {
                    println!("TV {z}");
                    do_dennika_karty(format!("TV S3 {z}"));
                    if let Some(t) = vlakno {
                        let _ = t.send(crate::s3::PrikazS3::Teplo4kFilmu);
                    }
                    posli(&mut vstup_prehravaca, ovladac::Prikaz::Stop);
                    poistka.zastav(std::time::Instant::now());
                    zastavil = true;
                }
                if riadok_prehravaca_pre_vlakno(&r)
                    && let Some(t) = vlakno
                {
                    // H478: predchádzajúci diel Kinovne tiež (IPTV ho spustí vlákno IPTV po filme – nečaká sa)
                    cakam_dalsi |=
                        r.trim() == "S3_DALSI" || (r.trim() == "S3_PREDOSLY" && !uloha.bez_servera);
                    let _ = t.send(crate::s3::PrikazS3::Prehravac(r));
                }
            }
            Ok(Vstup::PrehravacKoniec) | Err(_) => break,
            // R443: surové klávesy – prehrávač ich rozdelí medzi OSD a príkazy (bez roviny OSD len príkazy)
            Ok(Vstup::Tlacidlo(t)) => {
                klaves = true;
                let _ = writeln!(vstup_prehravaca, "{}", riadok_tlacidla_pre_prehravac(t));
                // Domov a Stop film vždy zastavia – keď prehrávač neodpovedá, poistka
                if matches!(t, Tlacidlo::Domov | Tlacidlo::Stop) {
                    poistka.zastav(std::time::Instant::now());
                    zastavil = true;
                }
                // H70: Domov – po filme na Domov (nie späť na detail)
                if t == Tlacidlo::Domov {
                    DOMOV_POCAS_FILMU.store(true, Ordering::Relaxed);
                }
            }
            // H70: kláves Domov (Windows, Home Page, domček ovládača IR) ako tlačidlo Domov – film zastaví
            Ok(Vstup::Klaves(k, _)) if ovladac::z_klavesu(k) == Some(Tlacidlo::Domov) => {
                klaves = true;
                let _ = writeln!(vstup_prehravaca, "{}", riadok_tlacidla_pre_prehravac(Tlacidlo::Domov));
                poistka.zastav(std::time::Instant::now());
                DOMOV_POCAS_FILMU.store(true, Ordering::Relaxed);
                zastavil = true;
            }
            Ok(Vstup::Klaves(k, _)) => {
                klaves = true;
                let _ = writeln!(vstup_prehravaca, "KLAVES {k}");
            }
            Ok(Vstup::S3(crate::s3::SpravaS3::AdresaPrehravaca(a))) => {
                let _ = writeln!(vstup_prehravaca, "{}", lyra_prud::s3::riadok_adresy(a.ako_text()));
            }
            // R447: súbor titulkov – po novej úlohe patrí ďalšiemu prehrávaču, inak hneď tomuto
            Ok(Vstup::S3(crate::s3::SpravaS3::Titulky(t))) => {
                if dalsia.is_some() {
                    titulky.push(t);
                } else {
                    zapis_titulky_prehravacu(&mut vstup_prehravaca, &t);
                }
            }
            // R439: úloha ďalšieho dielu – tento prehrávač zastaviť, volajúci spustí nový proces
            // (R443: aj zmena stopy alebo nová adresa pri pláne HLS – nový prehrávač od polohy)
            Ok(Vstup::S3(crate::s3::SpravaS3::Film(u))) => {
                dalsia = Some(u);
                // H122: posledná snímka ostane na obrazovke, kým nový prehrávač neukáže prvú (bez čiernej)
                let _ = writeln!(vstup_prehravaca, "{}", crate::kms::RIADOK_PONECHAJ_OBRAZ);
                posli(&mut vstup_prehravaca, ovladac::Prikaz::Stop);
                poistka.zastav(std::time::Instant::now());
            }
            // H168: riadky vlákna S3 do denníka hneď (zmena stopy, titulky) – predtým až po filme a s časom konca
            // filmu (9. 12.: „zmena stopy“ z 20:49 v denníku o 20:54:52)
            Ok(Vstup::S3(crate::s3::SpravaS3::Zaznam(z))) => println!("TV {z}"),
            Ok(Vstup::S3(sprava)) => odlozene.push(sprava),
            Ok(
                x @ (Vstup::Pocasie(_)
                | Vstup::PocasieDomacnosti(..)
                | Vstup::KartaVolna
                | Vstup::Obraz(_)
                | Vstup::Setric
                | Vstup::Iptv(_)
                | Vstup::Doplnky(_)
                | Vstup::AplikaciaHybridu(_)
                | Vstup::Api(_)
                | Vstup::Album(_)
                | Vstup::DomovZberaca(_)
                | Vstup::Hdmi
                | Vstup::Otazka(_)
                | Vstup::Aktualizacia(_)
                | Vstup::FrontaC(fronta_c::SpravaC::Zruseny)),
            ) => ine.push(x),
            Ok(Vstup::FrontaC(_)) => {} // fronta C: počas filmu nie (OSD prehrávača – A)
            // správca systému zavrel vstup – film sa zastaví, Domov potom skončí
            Ok(Vstup::Koniec) => {
                koniec_vstupu = true;
                posli(&mut vstup_prehravaca, ovladac::Prikaz::Stop);
                poistka.zastav(std::time::Instant::now());
            }
        }
    }
    drop(vstup_prehravaca);
    // proces TV nie je správca systému – dieťa pozbiera sám (H195: opustené až vo vlákne, keď raz skončí)
    pozbieraj_prehravac(dieta, opusteny);
    // H215: prehrávač skončil hneď po `S3_DALSI` (odpočet ďalšieho dielu, koniec prúdu v závere dielu) a úloha
    // ďalšieho dielu ešte neprišla – počkať na ňu (vlákno žiada plán); „koniec filmu“ by vláknu zrušil nový diel
    // (HLS) a obrazovka by na chvíľu skočila do detailu. Stop, Domov či Späť čakanie skončia.
    if cakam_dalsi && zastavil && dalsia.is_none() {
        println!("TV S3: ďalší diel – film zastavený tlačidlom, nečakám");
    }
    if cakam_dalsi && dalsia.is_none() && !koniec_vstupu && !zastavil {
        let do_kedy = std::time::Instant::now() + CAKANIE_DALSIEHO_DIELU;
        loop {
            match prijmi_do(vstup, do_kedy.saturating_duration_since(std::time::Instant::now())) {
                Ok(Vstup::S3(crate::s3::SpravaS3::Film(u))) => {
                    dalsia = Some(u);
                    break;
                }
                Ok(Vstup::S3(crate::s3::SpravaS3::Zaznam(z))) => println!("TV {z}"),
                Ok(Vstup::S3(crate::s3::SpravaS3::Titulky(t))) => titulky.push(t),
                Ok(Vstup::S3(s @ crate::s3::SpravaS3::Chyba { .. })) => {
                    odlozene.push(s);
                    break;
                }
                Ok(Vstup::S3(sprava)) => odlozene.push(sprava),
                Ok(Vstup::Koniec) => {
                    koniec_vstupu = true;
                    break;
                }
                Ok(Vstup::Tlacidlo(t @ (Tlacidlo::Domov | Tlacidlo::Stop | Tlacidlo::Spat))) => {
                    println!("TV S3: ďalší diel – čakanie zrušené tlačidlom");
                    // H221: Domov ako počas filmu (H70) – na Domov, nie na detail
                    if t == Tlacidlo::Domov {
                        DOMOV_POCAS_FILMU.store(true, Ordering::Relaxed);
                    }
                    break;
                }
                // H221: kláves Domov (IR, klávesnica) ako tlačidlo Domov
                Ok(Vstup::Klaves(k, _)) if ovladac::z_klavesu(k) == Some(Tlacidlo::Domov) => {
                    println!("TV S3: ďalší diel – čakanie zrušené tlačidlom");
                    DOMOV_POCAS_FILMU.store(true, Ordering::Relaxed);
                    break;
                }
                // H222: kláves počas čakania – používateľ je pri televízore
                Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(..)) => klaves = true,
                Ok(Vstup::Prehravac(_) | Vstup::PrehravacKoniec) => {}
                Ok(x) => ine.push(x),
                Err(_) => {
                    println!("TV S3: ďalší diel – úloha neprišla do {} s", CAKANIE_DALSIEHO_DIELU.as_secs());
                    break;
                }
            }
        }
    }
    // pri ďalšom diele vlákno už drží nový film (starú reláciu HLS ukončilo samo) – koniec neposielať
    if dalsia.is_none() {
        koniec_filmu(vlakno);
    }
    (koniec_vstupu, odlozene, dalsia, klaves, beh)
}

/// **H406:** ako dopadol beh prehrávača S3 – prvá chyba, po ktorej skončil (`FILM_CHYBA …`), a či film začal hrať
/// (riadok `FILM verzia=…` po otvorení a nastavení obrazu). Hostiteľ filmu IPTV podľa toho skúsi poistku HLS
/// ([`lyra_prud::s3::poistka_vod`]) a úspešnú cestu zapamätá.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct BehS3 {
    chyba: Option<String>,
    hralo: bool,
}

/// **H406 – film alebo diel IPTV (Xtream VOD) s poistkou HLS:** prvý beh podľa úlohy; keď skončil pred prvou snímkou
/// nerozpoznaným kontajnerom (X96 24. 12.: `kontajner=?` po 0,6 s), **najviac jeden** beh navyše ako HLS (telo
/// `#EXTM3U` → tá istá adresa, inak prípona `.m3u8`). Pokus je v hostiteľovi, nie v prehrávači: nový proces dostane
/// úlohu HLS od začiatku, takže stav prehrávača odvodený z `hls` (OSD, strážca posunu, voľba zvuku, pretáčanie) je
/// správny – prepnutie uprostred otvárania by ovládanie priameho prúdu (`bez_pretacania`) muselo zadržať.
///
/// **H413 – spätná cesta:** so zapamätanou cestou servera (`cesta`) ide prvý beh rovno ňou
/// ([`lyra_prud::s3::prva_uloha_vod`]); keď skončí chybou pred prvou snímkou, **jeden** beh priamou úlohou `uloha`
/// (bez poistky) a vlákno cestu zabudne, či priamy beh hral, či nie ([`lyra_prud::s3::spatna_cesta_vod`]). Aj tak
/// najviac dva behy na film.
///
/// Vráti výsledok posledného behu a zmenu zapamätanej cesty pre vlákno IPTV (úspešný pokus alebo zabudnúť).
#[allow(clippy::too_many_arguments)]
fn prehraj_vod_s_poistkou(
    uloha: &lyra_prud::UlohaS3,
    cesta: Option<lyra_prud::s3::PokusVod>,
    vstup: &mpsc::Receiver<Vstup>,
    odosli: &mpsc::Sender<Vstup>,
    vlakno: Option<&mpsc::Sender<crate::s3::PrikazS3>>,
    ine: &mut Vec<Vstup>,
    titulky: &mut Vec<crate::s3::SuborTitulkov>,
) -> (bool, Vec<crate::s3::SpravaS3>, Option<lyra_prud::s3::ZmenaCestyVod>) {
    use lyra_prud::s3::ZmenaCestyVod;
    let (prva, cesta) = lyra_prud::s3::prva_uloha_vod(uloha, cesta);
    if let Some(c) = cesta {
        let z = format!("FILM_POKUS pokus={} zapamatana=ano hls=ano", c.slovo());
        println!("TV {z}");
        do_dennika_karty(format!("TV S3 {z}"));
    }
    let (koniec, mut odlozene, _, _, beh) = prehraj_s3(&prva, vstup, odosli, vlakno, ine, titulky, false);
    if let Some(c) = cesta {
        let Some(priama) = rozhodni_spatnu_cestu_vod(uloha, c, &beh, koniec) else {
            return (koniec, odlozene, None);
        };
        let z = format!("FILM_POKUS pokus=priamo zapamatana={} hls=nie", c.slovo());
        println!("TV {z}");
        do_dennika_karty(format!("TV S3 {z}"));
        let (koniec, mut odl, _, _, beh) = prehraj_s3(&priama, vstup, odosli, vlakno, ine, titulky, false);
        odlozene.append(&mut odl);
        let z =
            format!("FILM_POKUS pokus=priamo vysledok={} cesta={}=zabudnuta", vysledok_behu(&beh), c.slovo());
        println!("TV {z}");
        do_dennika_karty(format!("TV S3 {z}"));
        return (koniec, odlozene, Some(ZmenaCestyVod::Zabudni));
    }
    let Some((nova, pokus)) = rozhodni_poistku_vod(uloha, &beh, koniec) else {
        return (koniec, odlozene, None);
    };
    let z = format!("FILM_POKUS pokus={} hls=ano", pokus.slovo());
    println!("TV {z}");
    do_dennika_karty(format!("TV S3 {z}"));
    let (koniec, mut odl, _, _, beh) = prehraj_s3(&nova, vstup, odosli, vlakno, ine, titulky, false);
    odlozene.append(&mut odl);
    let z = format!("FILM_POKUS pokus={} vysledok={}", pokus.slovo(), vysledok_behu(&beh));
    println!("TV {z}");
    do_dennika_karty(format!("TV S3 {z}"));
    (koniec, odlozene, beh.hralo.then_some(ZmenaCestyVod::Zapamataj(pokus)))
}

/// Slovo do denníka podľa behu prehrávača (`hra|chyba|zastavene`).
fn vysledok_behu(beh: &BehS3) -> &'static str {
    if beh.hralo {
        "hra"
    } else if beh.chyba.is_some() {
        "chyba"
    } else {
        "zastavene"
    }
}

/// **H413:** spätná cesta sa skúsi, len keď beh zapamätanou cestou nehral, skončil chybou a vstup nie je zavretý;
/// Domov počas behu (H70) ju zruší (cesta potom ostane – nič o nej nevieme).
fn rozhodni_spatnu_cestu_vod(
    uloha: &lyra_prud::UlohaS3,
    cesta: lyra_prud::s3::PokusVod,
    beh: &BehS3,
    koniec_vstupu: bool,
) -> Option<lyra_prud::UlohaS3> {
    if koniec_vstupu || beh.hralo || DOMOV_POCAS_FILMU.load(Ordering::Relaxed) {
        return None;
    }
    lyra_prud::s3::spatna_cesta_vod(uloha, Some(cesta), beh.chyba.as_deref()?)
}

/// **H406:** poistka HLS sa skúsi, len keď prvý beh nehral, skončil chybou nerozpoznaného kontajnera a vstup nie je
/// zavretý; Domov počas prvého behu (H70) ju zruší.
fn rozhodni_poistku_vod(
    uloha: &lyra_prud::UlohaS3,
    beh: &BehS3,
    koniec_vstupu: bool,
) -> Option<(lyra_prud::UlohaS3, lyra_prud::s3::PokusVod)> {
    if koniec_vstupu || beh.hralo || DOMOV_POCAS_FILMU.load(Ordering::Relaxed) {
        return None;
    }
    lyra_prud::s3::poistka_vod(uloha, beh.chyba.as_deref()?)
}

/// **H212:** krabička robí výťah verejných tematických zoznamov (`vytah_verejnych_zoznamov=ano` v SKLENIK.TXT –
/// len krabička vlastníka; predvolene nie). Číta sa raz pri štarte vlákna S3.
pub(crate) fn vytah_verejnych_zapnuty() -> bool {
    nastavenie_karty().vytah_verejnych == Some(true)
}

/// Nastavenie zariadenia z karty (SKLENIK.TXT); karta nedostupná = predvolené nastavenie.
/// **H229:** voľba cesty zvuku `zvuk_vystup=` v SKLENIK.TXT (predvolené `automaticky`; H239: riadok Nastavení TV
/// „Priestorový zvuk do TV“). Číta ju aj proces prehrávača (`cesta_zvuku::volba`); voľba zmenená v tomto procese
/// platí hneď ([`ZVUK_VYSTUP_ZMENENY`]).
/// **H305:** `vystup_4k=ano` v SKLENIK.TXT – film 4K v režime 2160p (do 30 Hz), ak ho televízor ponúka; predvolene
/// (chýba alebo `nie`) 1080p a 4K obraz zmenší škálovač VPU.
pub(crate) fn vystup_4k_karty() -> bool {
    nastavenie_karty().vystup_4k == Some(true)
}

/// **H351:** voľba obnovy pri filme z SKLENIK.TXT (`obnova_filmu=`, `rezim=pouzivatel`) – [`crate::kms::volba_obnovy`]
/// – a skúška bez zvuku (`film_bez_zvuku=ano`).
pub(crate) fn obnova_filmu_karty(amlogic: bool) -> (sklenik_karta::ObnovaFilmu, &'static str, bool) {
    let n = nastavenie_karty();
    let (o, zdroj) = crate::kms::volba_obnovy(n.obnova_filmu, n.pouzivatel, amlogic);
    (o, zdroj, n.film_bez_zvuku == Some(true))
}

pub(crate) fn volba_zvuku_karty() -> sklenik_karta::ZvukVystup {
    if let Some(v) = *ZVUK_VYSTUP_ZMENENY.lock().unwrap_or_else(|e| e.into_inner()) {
        return v;
    }
    nastavenie_karty().zvuk_vystup.unwrap_or_default()
}

/// **H239:** voľba `zvuk_vystup` zmenená v Nastaveniach tohto procesu (zápis na kartu je hotový; ďalšie čítanie
/// karty by ju vrátilo tiež – toto je len skratka bez čítania karty).
static ZVUK_VYSTUP_ZMENENY: Mutex<Option<sklenik_karta::ZvukVystup>> = Mutex::new(None);

/// **H229:** EDID, pre ktorý tento proces naposledy zapísal riadok `TV zvuk EDID`.
static ZVUK_EDID: Mutex<Option<Vec<u8>>> = Mutex::new(None);

/// **H229:** riadok `TV zvuk EDID`, ak je EDID iný ako pri poslednom riadku (štart Domova, iný televízor po hotplug
/// H225); po filme s tým istým televízorom `None` – karta sa vtedy ani nečíta.
fn novy_riadok_zvuku_edid(edid: &[u8]) -> Option<String> {
    let mut posledny = ZVUK_EDID.lock().unwrap_or_else(|e| e.into_inner());
    if posledny.as_deref() == Some(edid) {
        return None;
    }
    *posledny = Some(edid.to_vec());
    Some(riadok_zvuku_edid(edid, volba_zvuku_karty()))
}

/// **H229 – zvukové schopnosti televízora z EDID** (CTA-861, Audio Data Block – krátke popisy zvuku: formát, kanály,
/// frekvencie, pri LPCM bity; rozbor `samomeranie::rozloz_zvuk_edid` – ten istý EDID ako stupnica a orezanie H208)
/// a čo s tým urobí automatika (`cesta_zvuku::plan_tv` – priechod, LPCM s viac kanálmi, stereo podľa voľby
/// `zvuk_vystup` a overenia). Napr. `TV zvuk EDID: LPCM 2 k. 32/44,1/48 kHz 16/20/24 b · AC-3 6 k. 48 kHz do 640
/// kb/s · E-AC-3 8 k. 48 kHz · zvuk_vystup=automaticky → stereo (priechod AC-3, E-AC-3 zatiaľ neoverené)`.
pub(crate) fn riadok_zvuku_edid(edid: &[u8], volba: sklenik_karta::ZvukVystup) -> String {
    let popis = crate::samomeranie::rozloz_zvuk_edid(edid)
        .map_or_else(|| "bez zvuku (EDID bez rozšírenia CTA-861)".to_string(), |z| z.popis());
    let tv = crate::zvuk::film::zvuk_z_edid(edid);
    format!("TV zvuk EDID: {popis} · {}", crate::cesta_zvuku::plan_tv(tv.as_ref(), volba))
}

/// **H300:** novinka zo SKLENIK.TXT pre procesy Domova a prehrávača (karta nedostupná = zapnutá).
pub(crate) fn novinka_karty(kluc: &str) -> bool {
    nastavenie_karty().novinka(kluc)
}

/// **H340:** obraz u používateľa (`rezim=pouzivatel` v SKLENIK.TXT) – prečíta sa raz za proces (mení sa len novým
/// obrazom).
pub(crate) fn obraz_u_pouzivatela() -> bool {
    static POUZIVATEL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *POUZIVATEL.get_or_init(|| nastavenie_karty().pouzivatel)
}

fn nastavenie_karty() -> sklenik_karta::NastavenieZariadenia {
    crate::s3::disk_karty()
        .and_then(|d| std::fs::File::open(format!("/dev/{d}")).ok())
        .and_then(|mut f| sklenik_karta::citaj_nastavenie(&mut f).ok())
        .map(|t| sklenik_karta::NastavenieZariadenia::z_textu(&t).0)
        .unwrap_or_default()
}

/// Jazyk Domova z nastavenia karty (`jazyk=` cs, sk, en – ako KLÍČ); bez nastavenia predvolený jazyk balíka `tv`.
/// Vlastník 3. 12. 2026 na 05 RPi 400: Domov bol po česky („Domáca síť“), hoci karta má `jazyk sk`.
/// Jazyk obrazovky z nastavenia karty (aj pre OSD prehrávača S3, D). H26: proces prehrávača spustený z Domova
/// dostane jazyk z Nastavení na TV v premennej prostredia (`KLIC_JAZYK`) – ten má prednosť.
pub fn jazyk_karty() -> orchidea_tv::texty::Jazyk {
    if let Ok(k) = std::env::var(crate::nastavenia_tv::PREMENNA_JAZYK)
        && !k.is_empty()
    {
        return jazyk_z_kodu(Some(&k));
    }
    jazyk_z_kodu(nastavenie_karty().jazyk.as_deref())
}

fn jazyk_z_kodu(kod: Option<&str>) -> orchidea_tv::texty::Jazyk {
    use orchidea_tv::texty::Jazyk;
    let kod = kod.map(str::trim).unwrap_or("");
    Jazyk::VSETKY.into_iter().find(|j| kod.eq_ignore_ascii_case(j.kod())).unwrap_or_default()
}

/// A16 (R9): kalendár mien z nastavenia karty (`kalendar_mien=` cz, sk, ziadny); bez voľby (alebo neznámy kód,
/// aj starý `en` – vráti sa aj popis do záznamu) predvolený podľa jazyka: cs → české, sk → slovenské, en → české.
fn kalendar_z_nastavenia(
    kod: Option<&str>,
    jazyk: orchidea_tv::texty::Jazyk,
) -> (KalendarMien, Option<String>) {
    // jazyk balíka `tv` (katalóg textov vlákna C) má rovnaké kódy ako jazyk lokalizácie
    let j = orchidea_lokalizacia::Jazyk::z_kodu(jazyk.kod()).unwrap_or_default();
    let volba = kod.and_then(KalendarMien::z_kodu);
    let neznamy = kod
        .filter(|_| volba.is_none())
        .map(|k| format!("neznámy kalendár mien „{k}“ – predvolený podľa jazyka"));
    (KalendarMien::zvoleny(volba, j), neznamy)
}

/// A8 (4. 12. 2026): obraz Domova späť – najprv čerstvé údaje (hodiny, zdroje, počasie) a celé prekreslenie (Domov,
/// okno Počasia alebo obrazovka S3), až potom zapnutie (staré hodiny nebliknú). Po tlačidle Vypnúť sa zameria
/// predvolený prvok (OK po prebudení neopakuje Vypnúť). Vráti minútu, ktorú Domov ukazuje.
#[allow(clippy::too_many_arguments)]
fn prebud(
    o: &mut Obrazovka,
    d: &mut Domov,
    v: &Vzhlad,
    okno: Option<&orchidea_tv::pocasie::OknoPocasia>,
    s3: &mut Option<crate::s3::RelaciaS3>,
    s3_vlakno: Option<&mpsc::Sender<crate::s3::PrikazS3>>,
    pocasie: &PocasieDomova,
    po_vypnuti: bool,
    klaves: bool,
) -> Cas {
    let u = udaje(pocasie.clone());
    let cas = u.cas;
    d.udalost(Udalost::Udaje(Box::new(u)));
    if po_vypnuti {
        d.udalost(Udalost::Kluc(Kluc::Domov));
        // H236: po tlačidle Vypnúť zameranie na dlaždicu S3 (nie predvolený prvok)
        zamer_s3(d);
    }
    if let Some(r) = s3.as_mut() {
        // R434: odpočet kódu párovania počas zhasnutého obrazu stál
        let krok = r.minuta(crate::s3::teraz_ms());
        vykonaj_s3(krok, s3_vlakno, s3, o, d, v);
    }
    match (s3.as_mut(), okno) {
        (Some(r), _) => {
            if let Some(k) = r.kresli(v) {
                o.prenes(&k);
            }
        }
        (None, Some(w)) => o.kresli_pocasie(d, v, w),
        (None, None) => o.kresli(d, v),
    }
    o.zapni(klaves);
    cas
}

// ---------------------------------------------------------------------------------------------------------------
// H26 (5. 12. 2026): Nastavenia systému na TV – obrazovka C, voľby na karte, bezpečná zmena rozlíšenia
// ---------------------------------------------------------------------------------------------------------------

/// Voľby Nastavení: uložené na karte (`DOMOV/nastavenia`) a záložné zo `SKLENIK.TXT` (jazyk, kalendár mien, meno
/// siete Wi-Fi – to len na obrazovku).
struct VolbyTv {
    ulozene: nt::UlozeneNastavenia,
    karta: Option<pd::KartaDomova>,
    jazyk_karty: Option<String>,
    kalendar_karty: Option<String>,
    wifi: Option<String>,
    /// H489: karta bola zaneprázdnená – voľby neprečítané alebo neuložené
    dlh: karta_znova::DlhKarty,
}

impl VolbyTv {
    fn nacitaj(nastavenie: &sklenik_karta::NastavenieZariadenia, karta: Option<pd::KartaDomova>) -> VolbyTv {
        let mut dlh = karta_znova::DlhKarty::default();
        let ulozene = match karta.as_ref().map(nt::citaj) {
            Some(Ok(u)) => {
                println!("TV nastavenia: {}", u.popis());
                u
            }
            Some(Err(e)) => {
                println!("TV nastavenia: karta sa nedá čítať ({e}) – zatiaľ predvolené, prečítajú sa neskôr");
                dlh.neprecitane = true;
                nt::UlozeneNastavenia::default()
            }
            None => {
                println!("TV nastavenia: karta nedostupná – voľby sa neuložia");
                nt::UlozeneNastavenia::default()
            }
        };
        // H89: šetrič obrazovky platí v celom procese (Domov pri nečinnosti, `/api/nastavenia`); H340: v obraze
        // u používateľa iné predvolené časy (nič uložené)
        nt::nastav_rezim_pouzivatela(nastavenie.pouzivatel);
        nt::nastav_setric(ulozene.setric);
        // H174, H201: vzhľad podľa obdobia tiež (Domov pri minúte, `/api/nastavenia`)
        nt::nastav_vzhlad(ulozene.vzhlad);
        // H208: okraje TV tiež (stupnica obrazoviek, `/api/nastavenia`)
        nt::nastav_okraje(ulozene.okraje_tv);
        let mut v = VolbyTv {
            ulozene,
            karta,
            jazyk_karty: nastavenie.jazyk.clone(),
            kalendar_karty: nastavenie.kalendar_mien.clone(),
            wifi: nastavenie.wifi.clone(),
            dlh,
        };
        v.pockaj_na_kartu();
        v
    }

    /// Jazyk: z Nastavení, inak `jazyk=` zo `SKLENIK.TXT`, inak predvolený.
    fn jazyk(&self) -> orchidea_tv::texty::Jazyk {
        self.ulozene.jazyk.unwrap_or_else(|| jazyk_z_kodu(self.jazyk_karty.as_deref()))
    }

    /// Uložená voľba kalendára (Nastavenia, inak `SKLENIK.TXT`); `None` = predvolený podľa jazyka.
    fn kalendar_volba(&self) -> Option<KalendarMien> {
        self.ulozene.kalendar_mien.or_else(|| self.kalendar_karty.as_deref().and_then(KalendarMien::z_kodu))
    }

    fn kalendar(&self) -> KalendarMien {
        KalendarMien::zvoleny(self.kalendar_volba(), self.jazyk())
    }

    fn velkost(&self) -> VelkostPisma {
        self.ulozene.velkost_pisma.unwrap_or(VelkostPisma::Bezne)
    }

    /// H174, H201: voľba vzhľadu podľa obdobia (nič uložené = Automaticky) – z procesu (aj zmena z telefónu
    /// alebo PC).
    fn vzhlad(&self) -> VolbaVzhladu {
        nt::vzhlad_ulozeny().or(self.ulozene.vzhlad).unwrap_or_default()
    }

    /// Voľby pre tento proces a pre prehrávač: kalendár Domova, režim pre `Obrazovka::otvor`, karta zvuku, jazyk OSD.
    fn uplatni(&self) {
        *KALENDAR_MIEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(self.kalendar());
        *REZIM_TV.lock().unwrap_or_else(|e| e.into_inner()) = self.ulozene.rezim;
        *OSTROST_TV.lock().unwrap_or_else(|e| e.into_inner()) = self.ulozene.ostrost_4k.unwrap_or_default();
        crate::zvuk::film::nastav_prednostny_vystup(self.ulozene.vystup_zvuku.clone());
        let mut p = vec![(nt::PREMENNA_JAZYK, self.jazyk().kod().to_string())];
        if let Some(z) = &self.ulozene.vystup_zvuku {
            p.push((nt::PREMENNA_VYSTUP, z.clone()));
        }
        *PROSTREDIE_PREHRAVACA.lock().unwrap_or_else(|e| e.into_inner()) = p;
        // H420: rozloženia klávesnice (USB aj obrazovková – jeden stav vo vlákne Domova); bez voľby podľa jazyka
        orchidea_tv::klavesnica::nastav_povolene(
            self.ulozene.klavesnica.as_deref().unwrap_or(&[]),
            self.jazyk(),
        );
        // H437: abecedná obrazovková klávesnica a písanie číslicami (prediktívne / viacnásobné stlačenie)
        orchidea_tv::pisanie::nastav_abecednu(self.ulozene.klavesnica_abecedna.unwrap_or(false));
        orchidea_tv::pisanie::nastav_prediktivne(self.ulozene.pisanie_prediktivne.unwrap_or(false));
    }

    /// Uloží voľby na kartu (oddiel pripojený len na čas zápisu); výsledok do záznamu.
    fn uloz(&mut self) {
        // H489: voľby na karte ešte nepoznáme – najprv ich prečítať, inak by ich prepísali predvolené
        if !self.docitaj() {
            return self.odloz_ulozenie("karta sa ešte neprečítala");
        }
        // H89: šetrič mohol medzitým prísť z telefónu alebo PC (`/api/nastavenia` – `nt::uloz_setric`) – neprepísať
        if let Some(s) = nt::setric_ulozeny() {
            self.ulozene.setric = Some(s);
        }
        // H174, H201: vzhľad podľa obdobia tiež
        if let Some(x) = nt::vzhlad_ulozeny() {
            self.ulozene.vzhlad = Some(x);
        }
        // H208: okraje TV – voľba procesu je jediný zdroj (aj návrat na automatické z telefónu alebo PC)
        self.ulozene.okraje_tv = nt::okraje_ulozene();
        match &self.karta {
            Some(k) => match nt::uloz(k, &self.ulozene) {
                Ok(()) => println!("TV nastavenia: uložené ({})", self.ulozene.popis()),
                Err(e) if crate::karta_pripojenie::je_zaneprazdnena(&e) => {
                    self.odloz_ulozenie(&e.to_string())
                }
                Err(e) => println!("TV nastavenia: neuložené ({e})"),
            },
            None => println!("TV nastavenia: karta nedostupná – voľba platí len do reštartu"),
        }
    }
}

/// Teplota a sieť – menia sa, kým je obrazovka otvorená.
fn zive_udaje(volby: &VolbyTv, u: &mut UdajeSystemu) {
    let s = nt::stav_siete(Path::new("/"), volby.wifi.as_deref());
    u.adresa_ip = s.rozhranie.as_deref().and_then(nt::adresa_ipv4).map(|a| a.to_string());
    u.pripojenie = s.pripojenie;
    u.teplota_c = nt::teplota(Path::new("/"));
}

/// Údaje pre obrazovku Nastavení, poradie režimov v KMS a mená kariet zvuku (podľa riadkov obrazovky).
fn udaje_systemu(volby: &VolbyTv, o: &Obrazovka) -> (UdajeSystemu, Vec<usize>, Vec<String>) {
    let z = nt::zoznam_rezimov(&o.rezimy, o.rezim, o.doska_4k);
    // H49: voľba ostrosti len keď doska zvládne 4K a televízor ho ponúka; H139 (d4): režimy 21 : 9 nad 1080 riadkov
    // len pri širokom televízore (TV 16 : 9 ich v zozname môže mať, na výber ich nedostane)
    let siroky = crate::kms::siroky_televizor(&o.rezimy);
    let ostrost_4k = (o.doska_4k
        && o.rezimy.iter().any(|r| nt::vhodny_rezim_4k(r) || (siroky && nt::vhodny_rezim_siroky(r))))
    .then(|| volby.ulozene.ostrost_4k.unwrap_or_default());
    let televizor = crate::samomeranie::rozloz_edid(&o.edid).and_then(|e| e.nazov);
    let (vystupy, karty) = nt::vystupy_zvuku(&crate::zvuk::zariadenia(), televizor.as_deref(), |m| {
        crate::linux::stav_portu_hdmi_vc4(m).is_none_or(|s| s == "connected")
    });
    // bez voľby prehrávač skúša najprv HDMI (`zvuk::film::najdi_vystup`)
    let vystup_zvuku = volby
        .ulozene
        .vystup_zvuku
        .as_ref()
        .and_then(|v| karty.iter().position(|k| k == v))
        .or_else(|| karty.iter().position(|k| k.to_lowercase().contains("hdmi")))
        .unwrap_or(0);
    let model = std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
    let mut u = UdajeSystemu {
        jazyk: volby.jazyk(),
        kalendar_mien: volby.kalendar_volba(),
        velkost_pisma: volby.velkost(),
        rezimy: z.rezimy,
        rezim: z.aktualny,
        ostrost_4k,
        televizor,
        vystupy_zvuku: vystupy,
        vystup_zvuku,
        verzia: crate::VERZIA.to_string(),
        krabicka: nt::krabicka(&model),
        setric: nt::setric(),
        vzhlad_obdobia: volby.vzhlad(),
        okraje_tv: o.okraje(),
        okraje_vlastne: nt::okraje_ulozene().is_some(),
        // H327: kópia systému len pod správcom systému (proces 1) – on drží automat klonu a pýta sa otázkami
        kopia_systemu: std::os::unix::process::parent_id() == 1,
        // H376, H382: vypnutie krabičky len pod správcom systému (proces 1) – ponuka vypnutia a pohotovosť sú jeho
        vypnut_krabicku: std::os::unix::process::parent_id() == 1,
        casovac: (std::os::unix::process::parent_id() == 1).then(fronta_c::volba_casovaca), // fronta C bod 7
        // H239: riadok „Priestorový zvuk do TV“ len keď televízor priechod AC-3 alebo E-AC-3 podľa EDID vie
        priestorovy_zvuk: crate::cesta_zvuku::tv_vie_priechod(
            crate::zvuk::film::zvuk_z_edid(&o.edid).as_ref(),
        )
        .then(|| crate::cesta_zvuku::priestorovy_zvuk(volba_zvuku_karty())),
        // H331: tretia voľba riadka – výslovný priechod (`zvuk_vystup=priechod`)
        priechod_vzdy: crate::cesta_zvuku::vzdy_priechod(volba_zvuku_karty()),
        // H240: stav balíkov šetriča s fotkami (len pri fotkách – karta sa inak nepripája)
        stav_balikov: nt::setric()
            .druh
            .balik()
            .and_then(|_| crate::setric_fotky_commons::stav_alebo_vysledok(volby.jazyk().kod())),
        // H241: výsledok importu súkromného balíka do Albumu (len počty; karta sa nepripája)
        stav_albumu: crate::album_sukromne::posledny_vysledok(),
        // H340: server médií hneď po štarte – s menom dlaždice S3
        s3_po_starte: volby.ulozene.s3_po_starte == Some(true),
        // H383: počet dní počasia na Domove (predvolené 3)
        dni_pocasia: dni_pocasia(volby),
        meno_s3: meno_dlazdice_s3(),
        // H357: hlásenia chýb – riadok len v obraze u používateľa; H364: platí len voľba na krabičke
        hlasenia_von: obraz_u_pouzivatela().then(|| nt::hlasenia_von(volby.ulozene.hlasenia_von)),
        // H409: kvalita filmov IPTV zo slotu karty (pri otvorení Nastavení; bez karty sa riadok neukáže)
        iptv_kvalita_4k: crate::nastavenia_krabicky::kvalita_iptv_domova(),
        // H441: pamätať polohu IPTV zo slotu karty (bez karty sa riadok neukáže)
        iptv_pamatat_polohu: crate::iptv::vod_poloha::pamatat_polohu_domova(),
        // H420: povolené rozloženia klávesnice (prázdne = podľa jazyka)
        klavesnica: volby.ulozene.klavesnica.clone().unwrap_or_default(),
        // H437: abecedná klávesnica, písanie číslicami
        klavesnica_abecedna: volby.ulozene.klavesnica_abecedna.unwrap_or(false),
        pisanie_prediktivne: volby.ulozene.pisanie_prediktivne.unwrap_or(false),
        ..UdajeSystemu::default()
    };
    // H68: API tokeny – len maska z procesu TV (celý kľúč obrazovka nikdy nedostane), meno služby z karty
    let api = crate::pozrete::stav_tokenov();
    u.api_tmdb = api.tmdb;
    u.api_sledovanie = api.sluzba;
    u.meno_sledovania = api.meno_sluzby;
    zive_udaje(volby, &mut u);
    (u, z.kms, karty)
}

/// Ako sa skončili Nastavenia.
enum KoniecNastaveni {
    /// Späť, Domov alebo Zavrieť
    Domov,
    /// správca systému zavrel vstup
    KoniecVstupu,
    /// otvoriť Zdroje IPTV (potom späť do Nastavení)
    ZdrojeIptv,
    /// H31: otvoriť Doplnky LÝRY (potom späť do Nastavení)
    Doplnky,
    /// vlastník 6. 12.: Server médií – Nastavenia sa zavrú, otvorí sa relácia S3 na nastaveniach S3
    ServerMedii,
    /// H68: API tokeny – zadanie z telefónu alebo PC (potom späť do Nastavení)
    ApiSparovanie,
    /// **H429:** prenos fotiek, hudby a videí z telefónu alebo PC; **H477:** aj Nahlásiť problém (potom späť do Nastavení)
    Prenos(prenos::ZTelefonu),
    /// H68: API token ovládačom (potom späť do Nastavení)
    ApiZadaj(orchidea_tv::api_tokeny::DruhApi),
}

/// H26: relácia Nastavení nad Domovom – vlastná slučka (klávesy, stav obrazu, obnova teploty a siete raz za 3 s,
/// lehota potvrdenia režimu). Ostatné vstupy (počasie, S3, IPTV) odloží do `ine` pre Domov. Zmenu jazyka a veľkosti
/// písma vráti cez `v` a `st`.
#[allow(clippy::too_many_arguments)]
fn relacia_nastaveni(
    o: &mut Obrazovka,
    n: &mut NastaveniaSystemu,
    volby: &mut VolbyTv,
    v: &mut Vzhlad,
    st: &mut StupnicaTv,
    vstup: &mpsc::Receiver<Vstup>,
    ine: &mut Vec<Vstup>,
) -> KoniecNastaveni {
    use std::time::Instant;
    // H174 (D1 kontroly H183): téma podľa dátumu a voľby aj tu – zmena z telefónu alebo PC (párovanie sa vracia
    // sem), polnoc hranice obdobia
    if let Some(r) = prepni_temu(v, volby.vzhlad()) {
        println!("{r}");
    }
    let (mut u, mut mapa, mut karty) = udaje_systemu(volby, o);
    n.udalost(UdalostSystemu::Udaje(Box::new(u.clone())));
    let mut potvrdenie: Option<nt::PotvrdenieRezimu> = None;
    // posledný odpočet poslaný oknu C (prekresľuje sa len pri zmene)
    let mut ohlasene_s: u32 = 0;
    let mut obnova = Instant::now() + nt::OBNOVA_ZIVYCH;
    // H57: správa vybratá pri zlučovaní klávesov – spracuje sa hneď po kreslení
    let mut navyse: Option<Vstup> = None;
    o.kresli_nastavenia(n, v);
    // nové údaje po zmene voľby alebo režimu → obrazovka (zameranie ostane) a celé prekreslenie
    macro_rules! obnov_udaje {
        () => {{
            // H130: nový režim s iným pomerom strán (21 : 9 ↔ 16 : 9) – stupnica s novou plochou pre obrazovky
            let nova = o.stupnica(volby.velkost());
            if nova != *st {
                *st = nova;
                n.udalost(UdalostSystemu::Stupnica(*st));
            }
            (u, mapa, karty) = udaje_systemu(volby, o);
            n.udalost(UdalostSystemu::Udaje(Box::new(u.clone())));
            o.kresli_nastavenia(n, v);
        }};
    }
    // pôvodný režim späť (Vrátiť, Späť, lehota, zhasnutie obrazu)
    macro_rules! vrat_rezim {
        ($p:expr, $dovod:expr) => {{
            let p: nt::PotvrdenieRezimu = $p;
            n.udalost(UdalostSystemu::PotvrdRezim(None));
            match o.nastav_rezim(p.povodny) {
                Ok(()) => println!("TV nastavenia: režim vrátený ({})", $dovod),
                Err(e) => println!("TV nastavenia: pôvodný režim sa nenastavil ({e})"),
            }
            obnov_udaje!();
        }};
    }
    loop {
        let prijate = if let Some(x) = z_odlozenych(&mut navyse) {
            Ok(x)
        } else if o.obraz() == StavObrazu::Zapnuty {
            let termin = potvrdenie.as_ref().map_or(obnova, |p| p.dalsi_tik(Instant::now()).min(obnova));
            prijmi_do(vstup, termin.saturating_duration_since(Instant::now()))
        } else {
            prijmi(vstup).map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        };
        // H70: kláves pri zhasnutom obraze ho len prebudí (ako na Domove); stav obrazu drží obrazovka; H173: aj šetrič
        match o.krok_obrazu(&prijate) {
            KrokObrazu::Spracuj => {}
            KrokObrazu::Nic => continue,
            KrokObrazu::Prebud => {
                o.kresli_nastavenia(n, v);
                o.zapni(matches!(prijate, Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(..))));
                continue;
            }
            k @ (KrokObrazu::Zhasni(_) | KrokObrazu::Setric) => {
                // nepotvrdený režim sa pri zhasnutí vráti (nikto ho nevidí)
                if let Some(p) = potvrdenie.take() {
                    vrat_rezim!(p, "obraz zhasína");
                }
                // H173: šetrič aj nad Nastaveniami (predtým len čierny obraz po `zhasni=`); N3: zhasnutie do denníka
                if k == KrokObrazu::Setric {
                    match setric_nad_relaciou(o, *st, v, vstup, "Nastavenia", false) {
                        KoniecSetrica::Prebud { klaves } => {
                            o.kresli_nastavenia(n, v);
                            o.zapni(klaves);
                        }
                        KoniecSetrica::Zhasnuty => {}
                        KoniecSetrica::KoniecVstupu => return KoniecNastaveni::KoniecVstupu,
                    }
                } else {
                    zhasni_relaciu(o, k.stav_zhasnutia(), "Nastavenia");
                }
                continue;
            }
        }
        let k = match prijate {
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let teraz = Instant::now();
                if let Some(p) = potvrdenie.take_if(|p| p.vyprsalo(teraz)) {
                    vrat_rezim!(p, "nepotvrdený do 15 s");
                } else if let Some(p) = potvrdenie.as_ref() {
                    let s = p.zostava_s(teraz);
                    if s != ohlasene_s {
                        ohlasene_s = s;
                        n.udalost(UdalostSystemu::PotvrdRezim(Some(s)));
                        o.kresli_nastavenia(n, v);
                    }
                }
                if teraz >= obnova {
                    obnova = teraz + nt::OBNOVA_ZIVYCH;
                    let mut nove = u.clone();
                    zive_udaje(volby, &mut nove);
                    // teplota na celé stupne (tak ju obrazovka ukazuje) – inak by sa prekresľovala zbytočne
                    let stupne = |t: Option<f32>| t.map(|t| t.round() as i32);
                    if (stupne(nove.teplota_c), &nove.pripojenie, &nove.adresa_ip)
                        != (stupne(u.teplota_c), &u.pripojenie, &u.adresa_ip)
                    {
                        u = nove;
                        // H208 (d6 kontroly H211): pri kalibrácii okrajov obrazovka nič nové neukazuje
                        if n.udalost(UdalostSystemu::Udaje(Box::new(u.clone()))).prekresli.is_some() {
                            o.kresli_nastavenia(n, v);
                        }
                    }
                }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) | Ok(Vstup::Koniec) => {
                return KoniecNastaveni::KoniecVstupu;
            }
            // vybavené vyššie (H70 – `krok_obrazu`)
            Ok(Vstup::Obraz(_) | Vstup::Setric) => continue,
            Ok(Vstup::Tlacidlo(t)) => match kluc_domova(t) {
                Some(k) => k,
                None => continue,
            },
            Ok(Vstup::Klaves(kod, _)) => match kluc_klavesu(kod) {
                Some(k) => k,
                None => continue,
            },
            Ok(x) => {
                ine.push(x);
                continue;
            }
        };
        // počas potvrdenia ide kláves do okna C (◀▶, OK, Späť → PonechajRezim / VratRezim); Domov alebo kláves po
        // lehote vráti pôvodný režim tu
        if let Some(p) = potvrdenie.take_if(|p| k == Kluc::Domov || p.vyprsalo(Instant::now())) {
            vrat_rezim!(p, if k == Kluc::Domov { "Domov" } else { "nepotvrdený do 15 s" });
            continue;
        }
        if k == Kluc::Domov {
            return KoniecNastaveni::Domov;
        }
        let mut odozva = n.udalost(UdalostSystemu::Kluc(k));
        // H57: čakajúce smerové klávesy (podržaná šípka) do toho istého kreslenia – kým kláves nie je príkaz
        let mut prekresli = odozva.prekresli.is_some();
        let mut klavesov = 1;
        while odozva.prikaz.is_none()
            && potvrdenie.is_none()
            && let Some(k2) = dalsi_smerovy_kluc(vstup, &mut navyse)
        {
            odozva = n.udalost(UdalostSystemu::Kluc(k2));
            prekresli |= odozva.prekresli.is_some();
            klavesov += 1;
        }
        let Some(prikaz) = odozva.prikaz else {
            if prekresli {
                o.kresli_nastavenia(n, v);
            }
            continue;
        };
        // príkaz po zlúčených pohyboch: pohyb nakresliť hneď (nie každá vetva príkazu kreslí)
        if klavesov > 1 && prekresli {
            o.kresli_nastavenia(n, v);
        }
        match prikaz {
            PrikazSystemu::Jazyk(j) => {
                volby.ulozene.jazyk = Some(j);
                v.jazyk = j;
                println!("TV nastavenia: jazyk {}", j.kod());
                volby.uloz();
                volby.uplatni();
                obnov_udaje!();
            }
            PrikazSystemu::KalendarMien(km) => {
                volby.ulozene.kalendar_mien = Some(km);
                println!("TV nastavenia: kalendár mien {}", km.kod());
                volby.uloz();
                volby.uplatni();
                obnov_udaje!();
            }
            PrikazSystemu::VelkostPisma(p) => {
                volby.ulozene.velkost_pisma = Some(p);
                *st = o.stupnica(p);
                println!("TV nastavenia: veľkosť písma {}", nt::kod_velkosti(p));
                volby.uloz();
                n.udalost(UdalostSystemu::Stupnica(*st));
                obnov_udaje!();
            }
            PrikazSystemu::Rezim(i) => {
                let Some(&novy) = mapa.get(i) else { continue };
                if novy == o.rezim {
                    obnov_udaje!();
                    continue;
                }
                let povodny = o.rezim;
                let popis = o.rezimy[novy].popis();
                match o.nastav_rezim(novy) {
                    Ok(()) => {
                        println!("TV nastavenia: režim {popis} – čaká na potvrdenie (15 s)");
                        potvrdenie = Some(nt::PotvrdenieRezimu::nove(povodny, novy, Instant::now()));
                    }
                    Err(e) => println!("TV nastavenia: režim {popis} sa nenastavil ({e})"),
                }
                obnov_udaje!();
                if potvrdenie.is_some() {
                    ohlasene_s = nt::LEHOTA_POTVRDENIA.as_secs() as u32;
                    n.udalost(UdalostSystemu::PotvrdRezim(Some(ohlasene_s)));
                    o.kresli_nastavenia(n, v);
                }
            }
            // H49: ostrosť rozhrania pri 4K – platí hneď (v 4K režime nová snímka KMS, režim ostáva) a uloží sa
            PrikazSystemu::Ostrost4k(ost) => {
                volby.ulozene.ostrost_4k = Some(ost);
                println!("TV nastavenia: ostrosť rozhrania pri 4K {}", nt::kod_ostrosti(ost));
                volby.uloz();
                volby.uplatni();
                let vyska = o.rezimy[o.rezim].vyska;
                if vyska > 1080
                    && potvrdenie.is_none()
                    && let Err(e) = o.nastav_rezim(o.rezim)
                {
                    println!("TV nastavenia: rozhranie sa nezmenilo ({e})");
                }
                obnov_udaje!();
            }
            PrikazSystemu::VystupZvuku(i) => {
                if let Some(karta) = karty.get(i) {
                    volby.ulozene.vystup_zvuku = Some(karta.clone());
                    println!("TV nastavenia: výstup zvuku {karta} (pri ďalšom prehrávaní)");
                    volby.uloz();
                    volby.uplatni();
                }
                obnov_udaje!();
            }
            // H239: priestorový zvuk do TV – `zvuk_vystup=` v SKLENIK.TXT, zapamätané zlyhania priechodu preč (platí
            // od ďalšieho filmu)
            // H331: tretia voľba „Vždy AC-3 do TV“ – `zvuk_vystup=priechod` (aj do televízora s 2 reproduktormi)
            p @ (PrikazSystemu::PriestorovyZvuk(_) | PrikazSystemu::PriestorovyZvukVzdy) => {
                let volba = match p {
                    PrikazSystemu::PriestorovyZvuk(auto) => crate::cesta_zvuku::volba_z_riadku(auto),
                    _ => sklenik_karta::ZvukVystup::Priechod,
                };
                match crate::nastavenia_krabicky::MiestaNastaveni::karty()
                    .ok_or_else(|| std::io::Error::other("karta nie je"))
                    .and_then(|m| crate::nastavenia_krabicky::uloz_zvuk_vystup(&m, volba))
                {
                    Ok(()) => {
                        *ZVUK_VYSTUP_ZMENENY.lock().unwrap_or_else(|e| e.into_inner()) = Some(volba);
                        println!(
                            "TV nastavenia: priestorový zvuk do TV zvuk_vystup={} (od ďalšieho filmu; zapamätané \
                             zlyhania priechodu zabudnuté)",
                            volba.kod()
                        );
                    }
                    Err(e) => println!("TV nastavenia: priestorový zvuk do TV sa neuložil ({e})"),
                }
                obnov_udaje!();
            }
            // H31: obrazovky doplnkov (C) v relácii doplnkov – potom späť do Nastavení
            PrikazSystemu::Doplnky => return KoniecNastaveni::Doplnky,
            // okno potvrdenia od C (f86fdf5, zameranie na Vrátiť od bbe75a8) – okno sa zavrie samo
            PrikazSystemu::PonechajRezim => {
                if let Some(p) = potvrdenie.take() {
                    let r = o.rezimy[p.novy];
                    volby.ulozene.rezim = Some(nt::UlozenyRezim::z_rezimu(&r));
                    println!("TV nastavenia: režim {} potvrdený", r.popis());
                    volby.uloz();
                    volby.uplatni();
                    obnov_udaje!();
                }
            }
            PrikazSystemu::VratRezim => {
                if let Some(p) = potvrdenie.take() {
                    vrat_rezim!(p, "vlastník");
                }
            }
            PrikazSystemu::ZdrojeIptv => return KoniecNastaveni::ZdrojeIptv,
            // C 6. 12.: riadok „Server médií“ v Nastaveniach → relácia S3 rovno na nastaveniach S3 (F)
            PrikazSystemu::ServerMedii => return KoniecNastaveni::ServerMedii,
            // H68: API tokeny
            PrikazSystemu::ApiSparovanie => return KoniecNastaveni::ApiSparovanie,
            // H429: okno prenosu z telefónu alebo PC
            PrikazSystemu::AlbumZTelefonu => return KoniecNastaveni::Prenos(prenos::ZTelefonu::Fotky),
            PrikazSystemu::NahlasitProblem => return KoniecNastaveni::Prenos(prenos::ZTelefonu::Problem),
            PrikazSystemu::ApiZadaj(d) => return KoniecNastaveni::ApiZadaj(d),
            PrikazSystemu::ApiOdober(d) => {
                use orchidea_tv::api_tokeny::DruhApi;
                use sklenik_korene::sledovanie::Zmena;
                let z = match d {
                    DruhApi::Tmdb => Zmena::Tmdb(None),
                    DruhApi::Sledovanie => Zmena::Sluzba(None),
                };
                let popis = z.popis();
                match crate::pozrete::zmen_v_krabicke(z) {
                    Ok(()) => println!("TV nastavenia: {popis}"),
                    Err(e) => println!("TV nastavenia: {popis} – nepodarilo sa ({e})"),
                }
                obnov_udaje!();
            }
            // H357: hlásenia chýb – voľba na krabičke (H360 posiela len s ňou); H364: po uložení riadok správcovi
            // systému – zruší pamäť súhlasu, platí hneď (vypnuté = nič viac neodíde)
            PrikazSystemu::HlaseniaVon(b) => {
                volby.ulozene.hlasenia_von = Some(b);
                println!("TV nastavenia: hlásenia chýb {}", nt::kod_ano_nie(b));
                volby.uloz();
                println!("{RIADOK_HLASENIA_ZMENA}");
            }
            // H420: rozloženia klávesnice – uložia sa a platia hneď (USB aj obrazovková klávesnica)
            PrikazSystemu::Klavesnica(z) => {
                let zoznam = z.ako_zoznam().to_vec();
                println!(
                    "TV nastavenia: klávesnica {}",
                    orchidea_lokalizacia::klavesnica::Rozlozenie::zoznam_na_text(&zoznam)
                );
                volby.ulozene.klavesnica = Some(zoznam).filter(|z| !z.is_empty());
                volby.uloz();
                volby.uplatni();
            }
            // H437: abecedná klávesnica a písanie číslicami – uložia sa a platia hneď
            PrikazSystemu::KlavesnicaAbecedna(b) => {
                println!("TV nastavenia: abecedná klávesnica {}", nt::kod_ano_nie(b));
                volby.ulozene.klavesnica_abecedna = Some(b);
                volby.uloz();
                volby.uplatni();
            }
            PrikazSystemu::PisanieCislicami(b) => {
                println!(
                    "TV nastavenia: písanie číslicami {}",
                    if b { "prediktívne" } else { "viacnásobné" }
                );
                volby.ulozene.pisanie_prediktivne = Some(b);
                volby.uloz();
                volby.uplatni();
            }
            // H383: počet dní počasia na Domove – uloží sa, Domov ho dostane po zatvorení Nastavení
            PrikazSystemu::DniPocasia(n) => fronta_c::dni_pocasia(volby, n),
            PrikazSystemu::CasovacVypnutia(c) => fronta_c::nastav_casovac(c), // fronta C bod 7 (u správcu)
            PrikazSystemu::Pomocnik if fronta_c::pomocnik(o, (n, v, st), vstup, ine) => {} // fronta C bod 3
            PrikazSystemu::Pomocnik => return KoniecNastaveni::Domov, // Domov v Pomocníkovi (koniec vstupu v `ine`)
            // H409, H441: voľby IPTV na karte (kvalita filmov, pamätať polohu, vymazať polohy) – `vod_poloha`; pri
            // chybe zápisu obnovené údaje ukážu voľbu, ktorá na karte je
            p @ (PrikazSystemu::IptvKvalita4k(_)
            | PrikazSystemu::IptvPamatatPolohu(_)
            | PrikazSystemu::IptvVymazatPolohy) => {
                if !crate::iptv::vod_poloha::prikaz_nastaveni(p) {
                    obnov_udaje!();
                }
            }
            // H340: server médií hneď po štarte – uloží sa, platí od ďalšieho štartu krabičky
            PrikazSystemu::S3PoStarte(b) => {
                volby.ulozene.s3_po_starte = Some(b);
                println!("TV nastavenia: S3 po štarte {}", nt::kod_ano_nie(b));
                volby.uloz();
            }
            // H89: šetrič obrazovky (druh, po, interval, prelínanie, hodiny) – uloží sa a platí od ďalšej nečinnosti
            PrikazSystemu::Setric(nove) => {
                volby.ulozene.setric = Some(nove);
                nt::nastav_setric(Some(nove));
                println!("TV nastavenia: {}", nt::popis_setrica(&nove));
                volby.uloz();
                // H173: nový čas šetriča platí hneď aj tu (správca dostane `SETRIC N` bez zatvorenia Nastavení)
                ohlas_setric();
                obnov_udaje!();
            }
            // H173: „Vyskúšať šetrič“ – šetrič hneď nad Nastaveniami, kláves ich vráti (nevykoná sa – H70)
            PrikazSystemu::SetricUkazka => {
                println!("TV nastavenia: vyskúšať šetrič ({})", nt::popis_setrica(&nt::setric()));
                match setric_nad_relaciou(o, *st, v, vstup, "Nastavenia", true) {
                    KoniecSetrica::Prebud { klaves } => {
                        o.kresli_nastavenia(n, v);
                        o.zapni(klaves);
                    }
                    KoniecSetrica::Zhasnuty => {}
                    KoniecSetrica::KoniecVstupu => return KoniecNastaveni::KoniecVstupu,
                }
            }
            // H240: balíky šetriča – import z USB (alebo karty) a export na USB; výsledok v riadku Balíky šetriča
            PrikazSystemu::SetricImport | PrikazSystemu::SetricExport => {
                let r = if prikaz == PrikazSystemu::SetricImport {
                    crate::setric_fotky_commons::importuj_z_usb()
                } else {
                    crate::setric_fotky_commons::exportuj_na_usb()
                };
                println!("TV nastavenia: šetrič – {r}");
                crate::setric_fotky_commons::ohlas_vysledok(r);
                obnov_udaje!();
            }
            // H241: súkromný balík zip do Albumu (ten istý výber USB) – do denníka len počty a čas
            PrikazSystemu::AlbumImport => {
                let r = crate::album_sukromne::importuj_z_usb();
                println!("TV nastavenia: {r}");
                crate::album_sukromne::ohlas_vysledok(r);
                obnov_udaje!();
            }
            // H174, H201: vzhľad podľa obdobia – uloží sa a platí hneď (nová téma – rámik, ozdoby; Nastavenia celé)
            PrikazSystemu::VzhladObdobia(volba) => {
                volby.ulozene.vzhlad = Some(volba);
                nt::nastav_vzhlad(Some(volba));
                volby.uloz();
                if let Some(r) = prepni_temu(v, volba) {
                    println!("{r}");
                }
                obnov_udaje!();
            }
            // H208: okraje TV z kalibrácie (alebo automaticky podľa EDID) – uloží sa a platí hneď (nová stupnica)
            PrikazSystemu::OkrajeTv(okraje) => {
                nt::nastav_okraje(okraje);
                volby.uloz();
                let platne = o.okraje();
                println!(
                    "TV nastavenia: okraje TV {} → {}×{} bodov",
                    okraje.map_or("automaticky".to_string(), |x| x.kod()),
                    platne.x,
                    platne.y
                );
                // nová stupnica (aj pre Nastavenia – hustá) a nové údaje
                obnov_udaje!();
            }
            // H327: žiadosť správcovi systému a späť na Domov – jeho otázka (panel H318) sa ukáže nad Domovom
            PrikazSystemu::KopiaSystemu => {
                println!("{RIADOK_KLON_ZIADOST}");
                return KoniecNastaveni::Domov;
            }
            // H376, H382: žiadosť o vypnutie krabičky a späť na Domov – ponuku vypnutia ukáže správca systému
            PrikazSystemu::VypnutKrabicku => {
                println!("{RIADOK_VYPNUT_KRABICKU}");
                return KoniecNastaveni::Domov;
            }
            PrikazSystemu::Zavriet => return KoniecNastaveni::Domov,
        }
    }
}

/// **H174, H201:** téma prostredia TV pre voľbu vzhľadu: varianta témy `zaklad` (bežnej aj s výzdobou – d1
/// kontroly H183: nie vždy Noc) s výzdobou podľa ročného obdobia a sviatku (`orchidea_lokalizacia::kalendar`), len
/// s časom zo siete ([`cas_setrica`], pred SNTP by bol 1. 1. 1970); pevná voľba vždy. Čas `unix_ms` a čas
/// zostavenia KLÍČA `zostavene_s` ako parametre (skúšky hraníc).
fn tema_prostredia(
    zaklad: &orchidea_vzhlad::Tema,
    volba: VolbaVzhladu,
    unix_ms: i64,
    zostavene_s: i64,
) -> &'static orchidea_vzhlad::Tema {
    let datum = cas_setrica(unix_ms, zostavene_s).map(|(d, _)| d);
    orchidea_tv::vzhlad_obdobia::tema(zaklad, volba, datum)
}

/// **H174, H201 (D1 kontroly H183):** voľba vzhľadu v procese TV – karta pri štarte, voľba na TV,
/// `/api/nastavenia`, `API-TOKENY.TXT` ([`nt::vzhlad_ulozeny`]; nič uložené = Automaticky).
fn volba_vzhladu() -> VolbaVzhladu {
    nt::vzhlad_ulozeny().unwrap_or_default()
}

/// **H174, H201:** riadok denníka o vzhľade (téma `t`, voľba, dátum – `None` = čas zo siete ešte nie je):
/// „TV vzhľad: Jarná orchidea (automaticky; od 21. 3. 2027 Veľká noc)“.
fn riadok_vzhladu(t: &orchidea_vzhlad::Tema, volba: VolbaVzhladu, datum: Option<Datum>) -> String {
    orchidea_tv::vzhlad_obdobia::riadok_dennika(t, volba, datum)
}

/// **H174:** vymení tému vo `v` podľa voľby a dátumu; pri zmene vráti riadok denníka (všetky pamäte kreslenia majú
/// tému v kľúči – ďalšie kreslenie je celé). D1 kontroly H183: volá sa pri minúte nad Domovom, pred prebudením,
/// na začiatku Nastavení (aj po zadaní z telefónu alebo PC), pred kreslením Domova po návrate z relácie a pri
/// voľbe v Nastaveniach; šetrič si tému vezme sám pri každej minúte ([`krok_nocnej`]).
fn prepni_temu(v: &mut Vzhlad, volba: VolbaVzhladu) -> Option<String> {
    prepni_temu_v(v, volba, teraz_unix_ms(), zostavene_s())
}

/// **H174:** [`prepni_temu`] s časom ako parametrom (skúšky).
fn prepni_temu_v(v: &mut Vzhlad, volba: VolbaVzhladu, unix_ms: i64, zostavene_s: i64) -> Option<String> {
    let t = tema_prostredia(v.tema, volba, unix_ms, zostavene_s);
    if t.meno == v.tema.meno {
        return None;
    }
    v.tema = t;
    Some(riadok_vzhladu(t, volba, cas_setrica(unix_ms, zostavene_s).map(|(d, _)| d)))
}

/// **H174 (D1 kontroly H183):** Domov celý s témou podľa dátumu a voľby – návrat z relácie (S3, IPTV, Doplnky,
/// Nastavenia, film), ktorá mohla trvať cez polnoc hranice obdobia.
fn kresli_domov_s_temou(o: &mut Obrazovka, d: &Domov, v: &mut Vzhlad) {
    if let Some(r) = prepni_temu(v, volba_vzhladu()) {
        println!("{r}");
    }
    o.kresli(d, v);
}

// ---------------------------------------------------------------------------------------------------------------
// H68 (A): API tokeny – zadanie z telefónu alebo PC (server v domácej sieti) a ovládačom
// ---------------------------------------------------------------------------------------------------------------

/// H68: kláves z ovládača alebo klávesnice (pri písaní textu znak – `znaky`); `None` = nič.
fn kluce_vstupu(x: &Vstup, pise: bool, znaky: Option<&mut crate::s3::VstupZnakov>) -> Vec<Kluc> {
    match (x, znaky) {
        (Vstup::Klaves(kod, m), Some(z)) if pise => z.klaves(*kod, *m).unwrap_or_default(),
        (Vstup::Klaves(kod, _), _) => kluc_klavesu(*kod).into_iter().collect(),
        (Vstup::Tlacidlo(Tlacidlo::Cislo(c)), Some(z)) if pise => z.cislica(*c, std::time::Instant::now()),
        (Vstup::Tlacidlo(t), _) => kluc_domova(*t).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// **H68:** Nastavenia → API tokeny → **Zadať z telefónu alebo PC**: server nastavení v domácej sieti
/// ([`crate::api_tokeny::spusti`]) len kým je obrazovka otvorená, jednorazový kód 10 min; po uložení sa server vypne.
/// Do záznamu len stav (nikdy adresa IP, kód ani tokeny). Vráti `true`, keď správca systému zavrel vstup.
fn relacia_sparovania(
    o: &mut Obrazovka,
    st: StupnicaTv,
    vstup: &mpsc::Receiver<Vstup>,
    odosli: &mpsc::Sender<Vstup>,
    v: &Vzhlad,
    ine: &mut Vec<Vstup>,
) -> bool {
    use crate::api_tokeny as at;
    use orchidea_tv::api_tokeny::{ObrazovkaSparovania, PrikazSparovania, StavSparovania, UdalostSparovania};
    use std::time::Instant;
    o.meno = "API tokeny – telefón alebo PC";
    let mut s = ObrazovkaSparovania::nova(st);
    let model = std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
    let meno = nt::krabicka(&model);
    let jazyk = v.jazyk;
    let spusti = |s: &mut ObrazovkaSparovania| -> Option<(at::ServerNastaveni, at::Kod)> {
        let ip = nt::stav_siete(Path::new("/"), None).rozhranie.and_then(|r| nt::adresa_ipv4(&r));
        let kod = at::Kod::novy(at::PLATNOST_KODU);
        let (Some(ip), Ok(kod)) = (ip, kod) else {
            println!("TV API tokeny: krabička nemá adresu v domácej sieti – stránka sa nespustila");
            s.udalost(UdalostSparovania::Stav(StavSparovania::BezSiete));
            return None;
        };
        let tx = odosli.clone();
        // H92: porty 80/8080, objavenie, lehota celej žiadosti, bez loopback; len spojenia na adresu, ktorú
        // ukazuje TV (nie cez iné rozhranie krabičky)
        let ns = at::NastavenieServera {
            adresa: Some(std::net::IpAddr::V4(ip)),
            ..at::NastavenieServera::prevadzka(meno.clone(), jazyk)
        };
        let posli = Box::new(move |u| {
            let _ = tx.send(Vstup::Api(SpravaApi::Server(u)));
        });
        // H79: všetky sekcie (API tokeny, S3, IPTV, počasie, doplnky, jazyky, Wi-Fi)
        let nastavenia = Box::new(crate::nastavenia_krabicky::NastaveniaKrabicky::v_prevadzke());
        match at::spusti(ns, kod.clone(), nastavenia, posli) {
            Ok(srv) => {
                println!(
                    "TV API tokeny: stránka v domácej sieti beží (port {}, objavenie {}) – kód platí {} min",
                    srv.port(),
                    if srv.port_objavenia().is_some() { "áno" } else { "nie" },
                    at::PLATNOST_KODU.as_secs() / 60
                );
                s.udalost(UdalostSparovania::Kod {
                    adresa: at::adresa_na_obrazovku(ip, srv.port()),
                    kod: kod.na_obrazovku(),
                    minut: kod.zostava_min(Instant::now()),
                });
                Some((srv, kod))
            }
            Err(e) => {
                println!("TV API tokeny: stránka v domácej sieti sa nespustila ({:?})", e.kind());
                s.udalost(UdalostSparovania::Stav(StavSparovania::BezSiete));
                None
            }
        }
    };
    let mut server = spusti(&mut s);
    o.prenes(&s.kresli(v, o.mierka));
    let meno = o.meno;
    loop {
        // budenie len pri zmene minúty odpočtu alebo konci platnosti kódu (chladný systém)
        let cakaj = server.as_ref().map_or(Duration::from_secs(3600), |(_, k)| {
            let z = k.zostava(Instant::now());
            let do_minuty = Duration::from_millis((z.as_millis() % 60_000) as u64);
            if do_minuty.is_zero() { z.min(Duration::from_secs(60)) } else { do_minuty }
        });
        let prijate = if o.obraz() == StavObrazu::Zapnuty {
            prijmi_do(vstup, cakaj.max(Duration::from_millis(20)))
        } else {
            prijmi(vstup).map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        };
        // H70: kláves pri zhasnutom obraze ho len prebudí; H173 (S1 kontroly H180): šetrič aj tu (predtým len čierny
        // obraz, hoci Domov už hlási `SETRIC N`), zhasnutie do denníka (N3)
        match o.krok_obrazu(&prijate) {
            KrokObrazu::Spracuj => {}
            KrokObrazu::Nic => continue,
            KrokObrazu::Prebud => {
                o.prenes(&s.kresli(v, o.mierka));
                o.zapni(matches!(prijate, Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(..))));
                continue;
            }
            KrokObrazu::Setric => {
                match setric_nad_relaciou(o, st, v, vstup, "API tokeny", false) {
                    KoniecSetrica::Prebud { klaves } => {
                        o.meno = meno;
                        o.prenes(&s.kresli(v, o.mierka));
                        o.zapni(klaves);
                    }
                    KoniecSetrica::Zhasnuty => {}
                    KoniecSetrica::KoniecVstupu => return true,
                }
                continue;
            }
            KrokObrazu::Zhasni(z) => {
                zhasni_relaciu(o, z, "API tokeny");
                continue;
            }
        }
        let odozva = match prijate {
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let teraz = Instant::now();
                match &server {
                    Some((_, k)) if k.vyprsal(teraz) => {
                        server = None;
                        println!("TV API tokeny: kód vypršal – stránka v domácej sieti vypnutá");
                        s.udalost(UdalostSparovania::Stav(StavSparovania::Vyprsal))
                    }
                    Some((_, k)) => s.udalost(UdalostSparovania::Minut(k.zostava_min(teraz))),
                    None => continue,
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) | Ok(Vstup::Koniec) => return true,
            Ok(Vstup::Api(SpravaApi::Server(u))) => {
                use crate::api_tokeny::UdalostServera as U;
                let stav = match u {
                    U::Prijate => StavSparovania::Overuje,
                    U::Odmietnute => StavSparovania::Caka,
                    U::ZlyKod(n) => StavSparovania::ZlyKod(n),
                    U::Ulozene | U::Zablokovane | U::Vyprsal => {
                        server = None;
                        println!("TV API tokeny: stránka v domácej sieti vypnutá ({u:?})");
                        match u {
                            U::Ulozene => StavSparovania::Ulozene,
                            U::Zablokovane => StavSparovania::Zablokovane,
                            _ => StavSparovania::Vyprsal,
                        }
                    }
                };
                s.udalost(UdalostSparovania::Stav(stav))
            }
            Ok(Vstup::Api(_)) => continue,
            // vybavené vyššie (H70 – `krok_obrazu`)
            Ok(Vstup::Obraz(_) | Vstup::Setric) => continue,
            Ok(x @ (Vstup::Tlacidlo(_) | Vstup::Klaves(..))) => {
                let k = kluce_vstupu(&x, false, None);
                match k.first() {
                    Some(Kluc::Domov) => return false,
                    Some(&k) => s.udalost(UdalostSparovania::Kluc(k)),
                    None => continue,
                }
            }
            Ok(x) => {
                ine.push(x);
                continue;
            }
        };
        match odozva.prikaz {
            Some(PrikazSparovania::Zavriet) => {
                drop(server);
                println!("TV API tokeny: zadanie z telefónu alebo PC zatvorené");
                return false;
            }
            Some(PrikazSparovania::NovyKod) => {
                // starý server (ak ešte beží) sa vypne skôr, než sa spustí nový (ten istý port)
                drop(server.take());
                server = spusti(&mut s);
                o.prenes(&s.kresli(v, o.mierka));
            }
            None if odozva.prekresli.is_some() => o.prenes(&s.kresli(v, o.mierka)),
            None => {}
        }
    }
}

/// **H68:** Nastavenia → TMDB / služba sledovania → **Zadať ovládačom** (obrazovka C `ZadanieApi`, klávesnica USB
/// aj číslice ovládača ako SMS): overenie a uloženie vo vlákne (ako zo stránky – [`crate::api_tokeny::TokenyKrabicky`]),
/// chyba sa ukáže pri poli. Vráti `true`, keď správca systému zavrel vstup.
#[allow(clippy::too_many_arguments)]
fn relacia_zadania_api(
    o: &mut Obrazovka,
    st: StupnicaTv,
    vstup: &mpsc::Receiver<Vstup>,
    odosli: &mpsc::Sender<Vstup>,
    v: &Vzhlad,
    znaky: &mut crate::s3::VstupZnakov,
    ine: &mut Vec<Vstup>,
    druh: orchidea_tv::api_tokeny::DruhApi,
) -> bool {
    use crate::api_tokeny as at;
    use crate::api_tokeny::Nastavenia;
    use orchidea_tv::api_tokeny::{OdozvaApi, PrikazApi, UdalostApi, ZadanieApi};
    o.meno = "API tokeny – ovládač";
    let mut z = ZadanieApi::nove(st, druh);
    o.prenes(&z.kresli(v, o.mierka));
    let mut uloha = 0u64;
    let meno = o.meno;
    loop {
        let prijate = prijmi(vstup);
        // H70: kláves pri zhasnutom obraze ho len prebudí; H173 (S1 kontroly H180): šetrič aj tu, zhasnutie do denníka
        match o.krok_obrazu(&prijate) {
            KrokObrazu::Spracuj => {}
            KrokObrazu::Nic => continue,
            KrokObrazu::Prebud => {
                o.prenes(&z.kresli(v, o.mierka));
                o.zapni(matches!(prijate, Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(..))));
                continue;
            }
            KrokObrazu::Setric => {
                match setric_nad_relaciou(o, st, v, vstup, "API tokeny", false) {
                    KoniecSetrica::Prebud { klaves } => {
                        o.meno = meno;
                        o.prenes(&z.kresli(v, o.mierka));
                        o.zapni(klaves);
                    }
                    KoniecSetrica::Zhasnuty => {}
                    KoniecSetrica::KoniecVstupu => return true,
                }
                continue;
            }
            KrokObrazu::Zhasni(s) => {
                zhasni_relaciu(o, s, "API tokeny");
                continue;
            }
        }
        let odozvy: Vec<OdozvaApi> = match prijate {
            Err(_) | Ok(Vstup::Koniec) => return true,
            Ok(Vstup::Api(SpravaApi::Ulozene(id, vysledok))) if id == uloha => match vysledok {
                Ok(r) => {
                    let stavy: Vec<String> =
                        r.iter().map(|x| at::text_vysledku(orchidea_tv::texty::Jazyk::Sk, x)).collect();
                    println!("TV API tokeny: ovládač – {}", stavy.join(", "));
                    return false;
                }
                Err(r) => {
                    let (pole, kl) = r
                        .iter()
                        .find_map(at::chyba_na_obrazovku)
                        .unwrap_or((0, "nastavenia.api.chyba.ulozenie"));
                    let stavy: Vec<String> =
                        r.iter().map(|x| at::text_vysledku(orchidea_tv::texty::Jazyk::Sk, x)).collect();
                    println!("TV API tokeny: ovládač – neuložené ({})", stavy.join(", "));
                    vec![z.udalost(UdalostApi::Chyba(pole, kl))]
                }
            },
            Ok(Vstup::Api(_)) => continue,
            // vybavené vyššie (H70 – `krok_obrazu`)
            Ok(Vstup::Obraz(_) | Vstup::Setric) => continue,
            Ok(x @ (Vstup::Tlacidlo(_) | Vstup::Klaves(..))) => {
                let k = kluce_vstupu(&x, z.pise_text(), Some(znaky));
                if k.contains(&Kluc::Domov) {
                    return false;
                }
                k.into_iter().map(|k| z.udalost(UdalostApi::Kluc(k))).collect()
            }
            Ok(x) => {
                ine.push(x);
                continue;
            }
        };
        let mut kresli = false;
        for odozva in odozvy {
            kresli |= odozva.prekresli.is_some();
            match odozva.prikaz {
                Some(PrikazApi::Uloz(zadane)) => {
                    uloha += 1;
                    let (id, tx) = (uloha, odosli.clone());
                    let ziadost = at::ziadost_z_obrazovky(&zadane);
                    let r = std::thread::Builder::new().name("api-tokeny".into()).spawn(move || {
                        let _ = crate::sys::nizka_priorita();
                        let r = at::TokenyKrabicky::v_prevadzke().uloz(&ziadost);
                        let _ = tx.send(Vstup::Api(SpravaApi::Ulozene(id, r)));
                    });
                    if r.is_err() {
                        let o2 = z.udalost(UdalostApi::Chyba(0, "nastavenia.api.chyba.ulozenie"));
                        kresli |= o2.prekresli.is_some();
                    }
                }
                // výsledok overenia sa zahodí (uložiť sa môže aj tak – ako pri zdroji IPTV)
                Some(PrikazApi::ZrusOverenie) => uloha += 1,
                Some(PrikazApi::Zavriet) => return false,
                None => {}
            }
        }
        if kresli {
            o.prenes(&z.kresli(v, o.mierka));
        }
    }
}

/// I4: vlákno IPTV (raz za beh procesu, až pri prvom otvorení Živej TV alebo Zdrojov IPTV).
fn vlakno_iptv(
    iptv: &mut Option<mpsc::Sender<crate::iptv::PrikazIptv>>,
    odosli: &mpsc::Sender<Vstup>,
) -> Option<mpsc::Sender<crate::iptv::PrikazIptv>> {
    if iptv.is_none() {
        match spusti_iptv(odosli) {
            Ok(t) => *iptv = Some(t),
            Err(e) => println!("TV IPTV: {e}"),
        }
    }
    iptv.clone()
}

// ---------------------------------------------------------------------------------------------------------------
// H31 (A): doplnky LÝRY – Nastavenia → Doplnky LÝRY → obrazovky C, vlákno doplnkov, prehrávač S3 bez servera (D)
// ---------------------------------------------------------------------------------------------------------------

/// H31: vlákno doplnkov (raz za beh procesu) – zbierka v `DOPLNKY/` na karte (R429), klient cez sieť KLÍČA.
fn vlakno_doplnkov(
    doplnky: &mut Option<mpsc::Sender<crate::doplnky_tv::PrikazVlakna>>,
    odosli: &mpsc::Sender<Vstup>,
) -> Option<mpsc::Sender<crate::doplnky_tv::PrikazVlakna>> {
    if doplnky.is_none() {
        let tx = odosli.clone();
        let spustene = crate::doplnky::karta().and_then(|m| {
            crate::doplnky_tv::spusti_vlakno(
                Box::new(crate::doplnky::SuborDoplnkov::nove(m)),
                Box::new(crate::doplnky_tv::prenos_siete),
                Box::new(move |s| {
                    let _ = tx.send(Vstup::Doplnky(s));
                }),
            )
            .map_err(|e| format!("vlákno: {e}"))
        });
        match spustene {
            Ok(t) => *doplnky = Some(t),
            Err(e) => println!("TV Doplnky: {e}"),
        }
    }
    doplnky.clone()
}

/// H31: relácia doplnkov nad Nastaveniami (H34: aj nad Domovom – `odkial` do záznamu) – vlastná slučka (klávesy,
/// správy vlákna doplnkov, stav obrazu, prehrávač). Bez udalosti nič nekreslí (chladný systém). Obrazovku vráti
/// (aj po prehrávaní nanovo otvorenú); ostatné vstupy odloží do `ine`. Vráti `true`, ak správca systému zavrel vstup.
#[allow(clippy::too_many_arguments)]
fn relacia_doplnkov(
    mut o: Obrazovka,
    st: StupnicaTv,
    vstup: &mpsc::Receiver<Vstup>,
    odosli: &mpsc::Sender<Vstup>,
    vlakno: &mpsc::Sender<crate::doplnky_tv::PrikazVlakna>,
    v: &Vzhlad,
    znaky: &mut crate::s3::VstupZnakov,
    ine: &mut Vec<Vstup>,
    odkial: &str,
) -> Result<(Obrazovka, KoniecRelacie), String> {
    use crate::doplnky_tv::{KrokDoplnkov, RelaciaDoplnkov};
    // H27: meno obrazovky v riadku merania odozvy „TV vstup (Doplnky): kláves → obraz …“
    o.meno = "Doplnky";
    // H53: ľavé menu Doplnkov – voľba ikony / názvy spoločná s S3 a IPTV (karta `DOMOV/MENU`)
    let (mut r, prikazy) = RelaciaDoplnkov::nova(st, o.mierka, v.jazyk, crate::s3::lave_menu_rozbalene());
    for p in prikazy {
        let _ = vlakno.send(p);
    }
    println!("TV Doplnky: otvorené ({odkial})");
    // H65: prvé viditeľné plagáty doplnkov sú úvod (rozohriatie po štarte)
    crate::plagaty::otvorena("doplnky");
    // H72: pri odchode z doplnkov (každou cestou) riadok dávky plagátov hneď
    let _zatvorena = ZatvorenaPlagatom("doplnky");
    // správy vlákna, ktoré prišli počas prehrávania – vybavia sa pred ďalším čakaním
    let mut odlozene: std::collections::VecDeque<crate::doplnky_tv::SpravaVlakna> = Default::default();
    // H42: správa vybratá spolu s plagátmi – spracuje sa hneď po ich kreslení
    let mut navyse: Option<Vstup> = None;
    // H96: menu bez OK – termín náhľadu (po klávese), kláves od posledného spýtania relácie, čakanie skončilo
    // časovačom, náhľad v tomto kole (pokoj, prenosov pred ním) pre riadok merania
    let mut pokoj = PokojMenu::default();
    let mut kluc_bol = false;
    let mut po_casovaci = false;
    let mut nahlad: Option<(std::time::Instant, u64)> = None;
    loop {
        // H96: po klávese termín náhľadu z relácie (ďalší kláves ho posunie alebo zruší)
        if std::mem::take(&mut kluc_bol) {
            pokoj.po_klavese(std::time::Instant::now(), r.potrebny_pokoj());
        }
        let kroky = if let Some(s) = odlozene.pop_front() {
            vec![r.sprava(s)]
        } else if o.obraz() == StavObrazu::Zapnuty
            && let Some(t) = pokoj.nahlad(std::time::Instant::now(), po_casovaci)
            && r.potrebny_pokoj().is_some()
        {
            // H96: pokoj po pohybe v ľavom menu – náhľad zameranej časti
            nahlad = Some((t, o.prenosov));
            vec![r.pokoj()]
        } else {
            // bez termínu náhľadu spánok bez časovača (prebudí ho kláves alebo správa)
            let prijate = match z_odlozenych(&mut navyse) {
                Some(x) => Ok(x),
                None => match pokoj.termin().filter(|_| o.obraz() == StavObrazu::Zapnuty) {
                    Some(_) => prijmi_do(vstup, pokoj.cakaj(Duration::MAX, std::time::Instant::now())),
                    None => prijmi(vstup).map_err(|_| mpsc::RecvTimeoutError::Disconnected),
                },
            };
            po_casovaci = matches!(prijate, Err(mpsc::RecvTimeoutError::Timeout));
            let klaves = matches!(prijate, Ok(Vstup::Klaves(..) | Vstup::Tlacidlo(_)));
            // H70: kláves pri zhasnutom obraze len prebudí (predtým sa v Doplnkoch aj vykonal); H173: aj šetrič
            match o.krok_obrazu(&prijate) {
                KrokObrazu::Spracuj => {}
                KrokObrazu::Nic => continue,
                KrokObrazu::Prebud => {
                    if let Some(k) = r.kresli(v) {
                        o.meno = "Doplnky";
                        o.prenes(&k);
                    }
                    o.zapni(klaves);
                    continue;
                }
                k @ (KrokObrazu::Zhasni(_) | KrokObrazu::Setric) => {
                    pokoj.zrus();
                    // H173: šetrič aj nad Doplnkami (predtým len čierny obraz po `zhasni=`); N3: zhasnutie do denníka
                    if k == KrokObrazu::Setric {
                        match setric_nad_relaciou(&mut o, st, v, vstup, "Doplnky", false) {
                            KoniecSetrica::Prebud { klaves } => {
                                if let Some(k) = r.kresli(v) {
                                    o.meno = "Doplnky";
                                    o.prenes(&k);
                                }
                                o.zapni(klaves);
                            }
                            KoniecSetrica::Zhasnuty => {}
                            KoniecSetrica::KoniecVstupu => return Ok((o, KoniecRelacie::KoniecVstupu)),
                        }
                    } else {
                        zhasni_relaciu(&mut o, k.stav_zhasnutia(), "Doplnky");
                    }
                    continue;
                }
            }
            // H70: Domov z ktorejkoľvek obrazovky Doplnkov (aj z písania a zoznamu prúdov) – hostiteľ pred obrazovkou
            if prijate.as_ref().is_ok_and(je_domov) {
                println!("TV Doplnky: zatvorené – Domov");
                return Ok((o, KoniecRelacie::Domov));
            }
            // H96: kláves (aj zlúčené nižšie) – termín náhľadu sa nastaví po jeho spracovaní a kreslení
            kluc_bol |= klaves;
            let mut k = match prijate {
                // H96: termín náhľadu – vybaví sa na začiatku slučky
                Err(mpsc::RecvTimeoutError::Timeout) => Vec::new(),
                Err(mpsc::RecvTimeoutError::Disconnected) | Ok(Vstup::Koniec) => {
                    return Ok((o, KoniecRelacie::KoniecVstupu));
                }
                // H42: plagát – aj ďalšie čakajúce, jedno kreslenie
                Ok(x @ Vstup::Doplnky(_)) if je_plagat_doplnkov(&x) => {
                    let (dalsie, ina) = dalsie_plagaty(vstup, je_plagat_doplnkov);
                    navyse = ina;
                    std::iter::once(x)
                        .chain(dalsie)
                        .filter_map(|x| match x {
                            Vstup::Doplnky(s) => Some(r.sprava(s)),
                            _ => None,
                        })
                        .collect()
                }
                Ok(Vstup::Doplnky(s)) => vec![r.sprava(s)],
                // H70: pri písaní aj tlačidlá ovládača IR (Späť, OK, číslice) – `klavesy_pri_pisani`
                Ok(Vstup::Klaves(kod, m)) if r.pise_text() => {
                    klavesy_pri_pisani(znaky, kod, m, std::time::Instant::now())
                        .into_iter()
                        .map(|k| r.kluc(k))
                        .collect()
                }
                Ok(Vstup::Klaves(kod, _)) => kluc_klavesu(kod).map(|k| r.kluc(k)).into_iter().collect(),
                Ok(Vstup::Tlacidlo(Tlacidlo::Cislo(c))) if r.pise_text() => {
                    znaky.cislica(c, std::time::Instant::now()).into_iter().map(|k| r.kluc(k)).collect()
                }
                Ok(Vstup::Tlacidlo(t)) => kluc_domova(t).map(|k| r.kluc(k)).into_iter().collect(),
                // vybavené vyššie (H70 – `krok_obrazu`)
                Ok(Vstup::Obraz(_) | Vstup::Setric) => Vec::new(),
                Ok(x) => {
                    ine.push(x);
                    Vec::new()
                }
            };
            // H57: čakajúce smerové klávesy (podržaná šípka) do toho istého kreslenia – kým krok len kreslí
            if klaves {
                while k.iter().all(|x| {
                    matches!(x.krok, KrokDoplnkov::Nic | KrokDoplnkov::Kresli | KrokDoplnkov::KresliMenu)
                }) && !r.pise_text()
                    && let Some(kl) = dalsi_smerovy_kluc(vstup, &mut navyse)
                {
                    k.push(r.kluc(kl));
                }
            }
            k
        };
        // H42: viac krokov (plagáty) – kreslí sa raz, po všetkých
        let mut kresli = false;
        // H53: len ľavé menu (pohyb v ňom) – pás menu na uloženom obsahu
        let mut kresli_menu = false;
        for krok in kroky {
            for z in &krok.zaznam {
                println!("TV {z}");
            }
            for p in krok.prikazy {
                let _ = vlakno.send(p);
            }
            match krok.krok {
                KrokDoplnkov::Nic => {}
                KrokDoplnkov::Kresli => kresli = true,
                KrokDoplnkov::KresliMenu => kresli_menu = true,
                KrokDoplnkov::Zavriet => {
                    println!("TV Doplnky: zatvorené");
                    return Ok((o, KoniecRelacie::Zatvorena));
                }
                // prúd z doplnku v prehrávači S3 bez servera (ako VOD IPTV – D b978ca5): posun, OSD, časová os
                KrokDoplnkov::Prehraj(u, pozrete) => {
                    drop(o);
                    println!("PREHRAVANIE 1");
                    // H34: pozreté ako VOD IPTV (H17) – štart hneď, koniec s percentami z poslednej polohy a dĺžky
                    // z podrobností doplnku; titul len z identifikátora doplnku (do záznamu nejde)
                    if let Some(p) = &pozrete {
                        crate::pozrete::nahlas(p.titul.clone(), lyra_pozrete::Akcia::Start, 0.0);
                    }
                    let (riadky_tx, riadky_rx) = mpsc::channel();
                    let mut ine_prud = Vec::new();
                    let mut titulky = Vec::new();
                    let (koniec, s3, _, _, _) =
                        prehraj_s3(&u, vstup, odosli, Some(&riadky_tx), &mut ine_prud, &mut titulky, false);
                    println!("PREHRAVANIE 0");
                    if let Some(p) = pozrete {
                        let riadky: Vec<String> = riadky_rx
                            .try_iter()
                            .filter_map(|x| match x {
                                crate::s3::PrikazS3::Prehravac(r) => Some(r),
                                _ => None,
                            })
                            .collect();
                        let percenta = crate::doplnky_tv::percenta_po_filme(
                            riadky.iter().map(String::as_str),
                            p.dlzka_ms,
                        );
                        if let Some(percenta) = percenta {
                            crate::pozrete::nahlas(p.titul, lyra_pozrete::Akcia::Stop, percenta);
                        }
                        println!(
                            "TV Doplnky: pozreté – {}",
                            percenta.map_or("bez polohy, koniec sa nehlási".into(), |x| format!(
                                "koniec {x:.0} %"
                            ))
                        );
                    }
                    for x in s3 {
                        let _ = odosli.send(Vstup::S3(x));
                    }
                    // správy vlákna doplnkov počas filmu do relácie, ostatné pre Domov
                    for x in ine_prud {
                        match x {
                            Vstup::Doplnky(s) => odlozene.push_back(s),
                            x => ine.push(x),
                        }
                    }
                    let o2 = Obrazovka::otvor()?;
                    if koniec {
                        return Ok((o2, KoniecRelacie::KoniecVstupu));
                    }
                    o = o2;
                    o.meno = "Doplnky";
                    // H70: Domov počas prúdu – po ňom na Domov (nie späť na zoznam prúdov)
                    if domov_po_filme() {
                        println!("TV Doplnky: zatvorené – Domov počas prehrávania");
                        return Ok((o, KoniecRelacie::Domov));
                    }
                    if let Some(k) = r.kresli(v) {
                        o.prenes(&k);
                    }
                    kresli = false;
                    kresli_menu = false;
                }
            }
        }
        // H53: pohyb v ľavom menu – len pás menu na uloženom obsahu (meranie „TV vstup (Doplnky, menu)“); prvé
        // zameranie menu a všetko ostatné celá obrazovka
        if kresli_menu
            && !kresli
            && let Some((p, x0, y0)) = r.kresli_menu(v)
        {
            o.meno = "Doplnky, menu";
            o.prenes_body(p, x0, y0);
            kresli_menu = false;
        }
        if (kresli || kresli_menu)
            && let Some(k) = r.kresli(v)
        {
            o.meno = "Doplnky";
            o.prenes(&k);
        }
        // H96: riadok merania náhľadu menu (pokoj → obraz)
        if let Some((t, n)) = nahlad.take() {
            println!("{}", riadok_nahladu("Doplnky", t, o.prenosov != n));
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// H89 (A, 8. 12. 2026): šetrič obrazovky – rodinný album (obrazovka C `orchidea_tv::album`, služba `setric_album`)
// ---------------------------------------------------------------------------------------------------------------

/// **H89:** bežiaci šetrič – rodinný album nad Domovom. Začne pri `OBRAZ setric` (H101; správca systému po
/// „Zapnúť po“ – `SETRIC`), fotky dáva vlákno albumu ([`crate::setric_album::SluzbaAlbumu`]); slučka sa budí len na ďalšiu
/// fotku (interval), na hodiny raz za minútu a počas prelínania na snímky – inak spí (chladný systém).
struct AlbumDomova {
    setric: orchidea_tv::album::SetricAlbum,
    interval: Duration,
    /// **H216:** „Obrázok každých“ ≥ 2 h – ďalší obrázok na hranici obdobia miestneho času (nie po intervale od
    /// začiatku šetriča); v tom istom období ten istý obrázok
    interval_s: u32,
    /// kedy požiadať o ďalšiu fotku (od prvej fotky)
    dalsia: Option<std::time::Instant>,
    /// ďalší snímok prelínania
    snimok: Option<std::time::Instant>,
    /// minúta na hodinách šetriča
    minuta: Option<Cas>,
    hodiny: bool,
}

impl AlbumDomova {
    fn novy(st: StupnicaTv, n: orchidea_tv::nastavenia::NastaveniaSetrica) -> AlbumDomova {
        AlbumDomova {
            setric: orchidea_tv::album::SetricAlbum::novy(st, n),
            // H216: „Automaticky podľa obdobia“ bez času zo siete – najviac týždeň
            interval: Duration::from_secs(u64::from(n.interval_s.clamp(5, 604_800))),
            interval_s: n.interval_s,
            dalsia: None,
            snimok: None,
            minuta: None,
            hodiny: n.hodiny,
        }
    }

    /// Najbližší čas, kedy treba niečo urobiť (`None` = len správa – fotka alebo kláves).
    fn termin(&self) -> Option<std::time::Instant> {
        let hodiny = self.hodiny.then(|| std::time::Instant::now() + do_dalsej_minuty(teraz_unix_ms()));
        [self.dalsia, self.snimok, hodiny].into_iter().flatten().min()
    }

    /// Udalosti v čase: žiadosť o ďalšiu fotku, snímok prelínania, hodiny; prekreslí, keď treba.
    fn krok(&mut self, o: &mut Obrazovka, v: &Vzhlad, sluzba: Option<&crate::setric_album::SluzbaAlbumu>) {
        use orchidea_tv::album::UdalostAlbumu;
        let teraz = std::time::Instant::now();
        let mut kresli = false;
        if self.dalsia.is_some_and(|t| teraz >= t) {
            // H216: dlhý interval – obrázok nového obdobia (ten istý aj po ďalšom spustení šetriča)
            let n = NastaveniaSetrica { interval_s: self.interval_s, ..NastaveniaSetrica::default() };
            let obdobie = obdobie_obrazka(&n, teraz_unix_ms());
            self.dalsia = Some(teraz + self.do_dalsej());
            if let Some(s) = sluzba {
                s.posli(match obdobie {
                    Some(o) => crate::setric_album::PrikazAlbumu::Obdobie(o),
                    None => crate::setric_album::PrikazAlbumu::Dalsia,
                });
            }
        }
        if self.snimok.is_some_and(|t| teraz >= t) {
            kresli |= self.setric.udalost(UdalostAlbumu::Snimok);
            self.snimok =
                self.setric.potrebny_snimok().map(|ms| teraz + Duration::from_millis(u64::from(ms)));
        }
        // H164: hodiny až s časom zo siete (pred SNTP 1. 1. 1970 – bez hodín, dátum fotky z Exif ostáva)
        if let Some((datum, cas)) = cas_setrica(teraz_unix_ms(), zostavene_s())
            && self.minuta != Some(cas)
        {
            self.minuta = Some(cas);
            // H238: dnešný dátum pod hodinami šetriča Filmy – s hodinami (jedno kreslenie za minútu)
            kresli |= self.setric.udalost(UdalostAlbumu::Den(datum));
            kresli |= self.setric.udalost(UdalostAlbumu::Cas { hodina: cas.hodina, minuta: cas.minuta });
        }
        if kresli {
            self.kresli(o, v);
        }
    }

    /// **H216:** kedy ďalší obrázok – krátky interval od teraz, dlhý (≥ 2 h) na hranici obdobia miestneho času
    /// (+ 1 s, aby už platilo nové obdobie); bez času zo siete po intervale. **H219:** najviac o hodinu – zvyšok je
    /// v miestnom čase a prechod SEČ → SELČ by hranicu posunul o hodinu neskôr (to isté obdobie služba nedekóduje
    /// znova – `setric_album` `Vlakno::obdobie`).
    fn do_dalsej(&self) -> Duration {
        if self.interval_s >= orchidea_tv::nastavenia::SETRIC_DLHY_INTERVAL_S
            && let Some(m) = miestne_s(teraz_unix_ms())
        {
            return Duration::from_secs(obdobie_a_zvysok(m, self.interval_s).1.clamp(1, 3600) as u64 + 1);
        }
        self.interval
    }

    /// Nová fotka z vlákna albumu.
    fn fotka(&mut self, o: &mut Obrazovka, v: &Vzhlad, f: Box<orchidea_tv::album::FotkaAlbumu>) {
        let teraz = std::time::Instant::now();
        if self.dalsia.is_none() {
            self.dalsia = Some(teraz + self.do_dalsej());
        }
        if self.setric.udalost(orchidea_tv::album::UdalostAlbumu::Fotka(f)) {
            self.kresli(o, v);
        }
        self.snimok = self.setric.potrebny_snimok().map(|ms| teraz + Duration::from_millis(u64::from(ms)));
    }

    /// Šetrič na obrazovku (bez fotky nič – ostáva Domov, kým fotka nepríde).
    fn kresli(&self, o: &mut Obrazovka, v: &Vzhlad) {
        if self.setric.ma_fotku() {
            // H145: v mierke šetriča (na menšej rovine 0,5 – plátno 960 × 540, fotka už zmenšená naň)
            let k = self.setric.kresli(v, o.mierka_setrica());
            o.prenes_setric(&k);
        }
    }
}

/// H89: vlákno albumu (pri prvom šetriči) – karta tohto procesu, teplota a cieľ strážcu; fotky idú do kanála slučky.
fn spusti_album(odosli: &mpsc::Sender<Vstup>) -> Option<crate::setric_album::SluzbaAlbumu> {
    let Some(karta) = pd::karta() else {
        println!("TV šetrič: album – karta nedostupná – Nočná orchidea");
        return None;
    };
    let tx = odosli.clone();
    match crate::setric_album::SluzbaAlbumu::spusti(
        Box::new(crate::setric_album::KartaAlbumu(karta.0)),
        crate::plagaty::Teplo::krabicky(),
        Box::new(move |m| {
            let _ = tx.send(Vstup::Album(m));
        }),
        Box::new(|r| println!("{r}")),
    ) {
        Ok(s) => Some(s),
        Err(e) => {
            println!("TV šetrič: album – vlákno sa nespustilo ({e})");
            None
        }
    }
}

/// **H225:** koľko bez klávesu pred sťahovaním na pozadí (fotky šetriča H240, pozadia z TMDB H483).
const POKOJ_ORIGINALOV: Duration = Duration::from_secs(120);

/// **H483 (vlastník 27. 12. 17:50: „krabička sama nesťahuje obrázky do šetričov, aby nebol príliš veľký nápor na
/// Kinovňu; ja pribalím všetko“):** originály pozadí z Kinovne v pokoji (H225) **vypnuté**; šetrič Filmy berie
/// pribalené pozadia a pozadia od zberača. Zberač z TMDB v krabičke len pri `setric_pozadia_sama=ano` v SKLENIK.TXT
/// (predvolené nie) – raz za minútu v Domove ho zapne (potom beží sám, aj v pohotovosti).
/// **H485:** krabička so zberačom (nie `rezim=pouzivatel`) si pozadia kopíruje zo zberača v domácej sieti – vlákno
/// klienta ([`crate::pozadia_zo_zberaca::zapni`]) raz za minútu, len v pokoji; bez zberača nič.
fn pozadia_v_pokoji() {
    static NASTAVENIE: std::sync::OnceLock<(bool, bool)> = std::sync::OnceLock::new();
    let (sama, zberac) = *NASTAVENIE.get_or_init(|| {
        let n = nastavenie_karty();
        (n.setric_pozadia_sama == Some(true), crate::pozadia_zo_zberaca::ma_zberac(&n))
    });
    fn smie() -> bool {
        let t = crate::plagaty::Teplo::krabicky();
        pokoj_na_stahovanie(crate::plagaty::pokoj(), hra_film(), (t.citaj)(), t.ciel)
    }
    if crate::setric_pozadia_tmdb::ZdrojPozadia::Tmdb.povoleny(sama) {
        crate::setric_pozadia_tmdb::zapni(katalog_pozadi, smie);
    }
    if crate::setric_pozadia_tmdb::ZdrojPozadia::Zberac.povoleny(sama) && zberac {
        crate::pozadia_zo_zberaca::zapni(katalog_pozadi, smie);
    }
}

/// **H216:** katalóg šetriča Filmy – domov S3 a strany knižnice v pamäti procesu (bez siete), adresy voči základu
/// posledného klienta S3.
fn katalog_filmov() -> Vec<crate::setric_filmy::Kandidat> {
    let mut p = Vec::new();
    if let Some(u) = pamat_s3().citaj() {
        p.extend(u.domov.polozky.into_values());
    }
    p.extend(pamat_s3().kniznice().polozky());
    crate::setric_filmy::kandidati(p, crate::s3::adresa_obrazka_bez_klienta)
}

/// **H483:** tituly pre pozadia z TMDB, kým vlákno S3 nezverejní uloženú knižnicu – domov a strany v pamäti.
fn katalog_pozadi() -> Vec<crate::setric_pozadia_tmdb::Titul> {
    let mut p = pamat_s3().kniznice().polozky();
    p.extend(pamat_s3().citaj().map(|u| u.domov.polozky.into_values()).into_iter().flatten());
    crate::setric_pozadia_tmdb::tituly(&p)
}

/// **H216:** vlákno šetriča Filmy zo servera médií (pri prvom použití) – obrázky len z pamäte plagátov na karte.
fn spusti_filmy(odosli: &mpsc::Sender<Vstup>) -> Option<crate::setric_album::SluzbaAlbumu> {
    let n = Box::new(katalog_pozadi);
    crate::setric_filmy::spusti_so_zdrojom(Box::new(katalog_filmov), n, odosli.clone(), Vstup::Album)
}

/// **H240:** vlákno šetriča s fotkami balíka `balik` (pri prvom použití) – obrázky len z karty.
fn spusti_fotky(odosli: &mpsc::Sender<Vstup>, balik: &str) -> Option<crate::setric_album::SluzbaAlbumu> {
    crate::setric_fotky_commons::spusti_so_zdrojom(balik, jazyk_karty().kod(), odosli.clone(), Vstup::Album)
}

/// **H240:** balíky, ktoré treba sťahovať pre zvolený šetrič (fotky, aj v striedaní).
fn baliky_setrica(n: &NastaveniaSetrica) -> Vec<String> {
    let druhy = if n.druh == DruhSetrica::Striedat { n.striedat.druhy() } else { vec![n.druh] };
    druhy.into_iter().filter_map(|d| d.balik().map(str::to_string)).collect()
}

/// **H386 (úloha A 23. 12.: „albumy šetriča sa majú na krabičke u používateľa naplniť samé, aj bez zberača“):**
/// v obraze u používateľa **všetky zabudované balíky** (Slovensko, Zem z vesmíru, Svetové maliarstvo, Slovenské
/// umenie) – najprv balíky zvoleného šetriča (naplnia sa skôr), potom ostatné; predvolený šetrič (Filmy) balík
/// nemá a albumy by inak ostali prázdne, kým si ich človek nevyberie.
fn baliky_pouzivatela(n: &NastaveniaSetrica) -> Vec<String> {
    let mut v = baliky_setrica(n);
    for b in sklenik_korene::setrice::baliky() {
        if !v.contains(&b.meno) {
            v.push(b.meno);
        }
    }
    v
}

/// **H240:** pokoj na sťahovanie fotiek – ako originály pozadí H225 (film nehrá, 2 min bez klávesu, pod stropom
/// strážcu).
fn pokoj_na_stahovanie(pokoj: Option<Duration>, film: bool, teplota: Option<f64>, ciel: f64) -> bool {
    !film
        && pokoj.is_some_and(|p| p >= POKOJ_ORIGINALOV)
        && teplota.is_some_and(|t| t < ciel + crate::setric_album::STROP_NAD_CIELOM)
}

/// **H335:** najmenší odstup pokynov službe fotiek.
const POKYN_FOTKAM_PO: Duration = Duration::from_secs(50);

/// **H240, H335:** pokyn službe fotiek (najviac raz za [`POKYN_FOTKAM_PO`]) – balíky
/// zvoleného šetriča a súhlas so sťahovaním **zo zdroja** (`domov` = obraz svieti a šetrič nebeží). Hotové obrázky
/// zo servera zberača si služba kopíruje sama aj počas šetriča a pri zhasnutom obraze – predtým dostala krok len
/// v Domove po 2 min bez klávesu a bez šetriča, čo pri šetriči po 1 min takmer nikdy nenastalo (19. 12.: na karte
/// 5 obrázkov). Pokoj, film a teplotu si služba overí pred každým krokom sama ([`pokoj_na_stahovanie`]).
///
/// **H386:** v obraze u používateľa ([`crate::setric_fotky_commons::RezimFotiek`]) všetky balíky
/// ([`baliky_pouzivatela`]) a zo zdroja aj počas šetriča a pri zhasnutom obraze pod cieľom strážcu
/// ([`crate::setric_fotky_commons::zdroj_smie`]); bez kľúča zberača sa služba zberača nepýta.
fn fotky_pokyn(
    sluzba: &mut Option<crate::setric_fotky_commons::SluzbaFotiek>,
    posledny: &mut Option<(std::time::Instant, Vec<String>)>,
    domov: bool,
    rezim: crate::setric_fotky_commons::RezimFotiek,
) {
    // slučka sa počas šetriča točí často (snímky prelínania) – nastavenia sa čítajú len raz za odstup
    let teraz = std::time::Instant::now();
    if posledny.as_ref().is_some_and(|(t, _)| teraz < *t + POKYN_FOTKAM_PO) {
        return;
    }
    let n = nt::setric();
    let baliky = if rezim.pouzivatel { baliky_pouzivatela(&n) } else { baliky_setrica(&n) };
    if sluzba.is_none() {
        if baliky.is_empty() {
            *posledny = Some((teraz, baliky));
            return;
        }
        *sluzba = crate::setric_fotky_commons::SluzbaFotiek::spusti(Box::new(|| {
            let t = crate::plagaty::Teplo::krabicky();
            pokoj_na_stahovanie(crate::plagaty::pokoj(), hra_film(), (t.citaj)(), t.ciel)
        }));
    }
    if let Some(s) = sluzba {
        // H386: teplota len pri obraze u používateľa (inak rozhoduje Domov ako doteraz)
        let zdroj = domov
            || (rezim.pouzivatel && {
                let t = crate::plagaty::Teplo::krabicky();
                crate::setric_fotky_commons::zdroj_smie(false, true, (t.citaj)(), t.ciel)
            });
        s.dopln(baliky.clone(), zdroj, rezim.zberac);
    }
    *posledny = Some((teraz, baliky));
}

// ---------------------------------------------------------------------------------------------------------------
// H94 (A, 8. 12. 2026): šetrič „Nočná orchidea“ (obrazovka C `kreslenie::setric`) a spoločné pravidlá šetriča
// (album aj Nočná orchidea – kedy začne, kedy sa obraz vypne, kláves ho ukončí)
// ---------------------------------------------------------------------------------------------------------------

/// **H94:** po koľkých minútach nečinnosti začne šetrič Domova – riadok `SETRIC N` pre správcu systému (0 = žiadny
/// šetrič: `zhasni=` a `vypni=` ako doteraz). Ako sa kombinuje „Zapnúť po“ so `zhasni=` zo `SKLENIK.TXT`:
/// - **šetrič uložený** (Nastavenia na TV, `/api/nastavenia`, Setup) → jeho „Zapnúť po“ – novšia výslovná voľba
///   vlastníka má prednosť pred `zhasni=` (album aj Nočná orchidea rovnako; tak už H89 pri albume);
/// - **nič uložené:** `zhasni=N` → Nočná orchidea po N min (výslovné nastavenie karty má prednosť pred predvoleným);
///   `zhasni=0` (nikdy nezhasnúť) → žiadny šetrič, obraz nezhasne ako doteraz; bez `zhasni=` → predvolené
///   [`NastaveniaSetrica::default`] – Nočná orchidea po 10 min (to isté ukazujú Nastavenia na TV).
///
/// Obraz sa potom vypne podľa `vypni=`, ale najskôr 30 min po začiatku šetriča
/// ([`crate::chlad::Zhasinanie::so_setricom`] – jedno pravidlo pre oba druhy); `vypni=0` = nikdy.
fn setric_po_min(ulozeny: Option<NastaveniaSetrica>, zhasni_min: Option<u32>) -> u16 {
    match (ulozeny, zhasni_min) {
        (Some(n), _) => n.po_min,
        (None, Some(m)) => u16::try_from(m).unwrap_or(u16::MAX),
        (None, None) => NastaveniaSetrica::default().po_min,
    }
}

/// **H173 (vlastník 9. 12., bod 44):** riadok `SETRIC N` pre správcu systému pri zmene (inak `None`) – šetrič platí na
/// **každej** obrazovke okrem filmu (film hlási `PREHRAVANIE 1` – činnosť). Predtým (H101, nález kontroly 2) nad S3,
/// oknom Počasia, IPTV, Doplnkami a Nastaveniami `SETRIC 0` → správca zhasínal podľa `zhasni=` (3 min) a čierna
/// obrazovka predbehla zvolený šetrič (02 X96, 9. 12. 22:03–22:09 v Nastaveniach). „Čierna obrazovka“ (`cierna`)
/// = `SETRIC N C` – správca dá po N min čierny obraz (nie šetrič) a vypne ho bez 30 min navyše.
fn riadok_setrica(ohlaseny: &mut Option<(u16, bool)>, setric_po: u16, cierna: bool) -> Option<String> {
    let stav = (setric_po, cierna && setric_po > 0);
    (*ohlaseny != Some(stav)).then(|| {
        *ohlaseny = Some(stav);
        if stav.1 {
            format!("{RIADOK_SETRIC} {setric_po} {RIADOK_SETRIC_CIERNA}")
        } else {
            format!("{RIADOK_SETRIC} {setric_po}")
        }
    })
}

/// **H173:** posledný riadok `SETRIC` (minúty, „Čierna obrazovka“) a `zhasni=` z karty.
type StavSetricaDomova = (Option<(u16, bool)>, Option<u32>);

thread_local! {
    /// **H173:** posledný riadok `SETRIC` (minúty, čierna obrazovka) a `zhasni=` z karty – Domov pošle zmenu správcovi
    /// aj z Nastavení hneď po uložení voľby ([`ohlas_setric`]).
    static SETRIC_DOMOVA: std::cell::Cell<StavSetricaDomova> =
        const { std::cell::Cell::new((None, None)) };
    /// **H173:** kanál slučky Domova – fotky albumu pre šetrič nad Nastaveniami, IPTV a Doplnkami
    /// ([`setric_nad_relaciou`]) a vrátenie odložených správ.
    static ODOSLI_DOMOVA: std::cell::RefCell<Option<mpsc::Sender<Vstup>>> = const { std::cell::RefCell::new(None) };
}

/// **H173:** „Zapnúť po“ (uložený šetrič, inak `zhasni=`, inak 10 min – [`setric_po_min`]); pri zmene riadok `SETRIC`
/// správcovi systému ([`riadok_setrica`]). Vráti minúty.
fn ohlas_setric() -> u16 {
    SETRIC_DOMOVA.with(|c| {
        let (mut ohlaseny, zhasni) = c.get();
        let po = setric_po_min(nt::setric_ulozeny(), zhasni);
        if let Some(r) = riadok_setrica(&mut ohlaseny, po, nt::setric().druh == DruhSetrica::Cierna) {
            println!("{r}");
        }
        c.set((ohlaseny, zhasni));
        po
    })
}

/// H94: odkiaľ je čas šetriča (do denníka – pri skúške je jasné, prečo začal vtedy).
fn zdroj_po_min(ulozeny: Option<NastaveniaSetrica>, zhasni_min: Option<u32>) -> &'static str {
    match (ulozeny, zhasni_min) {
        (Some(_), _) => "Zapnúť po",
        (None, Some(_)) => "zhasni= zo SKLENIK.TXT",
        (None, None) => "predvolené",
    }
}

/// **H94:** čo Domov urobí pri `OBRAZ setric|cierny|vypnuty` od správcu systému.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Zhasnutie {
    /// zvolený šetrič – ktorý, rozhodne **jeden spúšťač** [`spusti_setric`] (H191; predtým tu album alebo Nočná
    /// orchidea a výber ešte raz v slučke Domova)
    Setric,
    /// čierny alebo vypnutý obraz (bežiaci šetrič končí)
    Obraz(StavObrazu),
}

/// **H94:** `OBRAZ cierny` nad Domovom pri šetriči (`po_min` > 0) = šetrič zvoleného druhu; `nad_domovom = false`
/// čierny obraz (H173: slučka Domova ho už nepoužíva – šetrič aj nad S3 a oknom Počasia); bez šetriča (`zhasni=0`, nič
/// uložené) čierny ako doteraz; `OBRAZ vypnuty` = vypnutý; H173 „Čierna obrazovka“ čierny obraz.
///
/// **H101 (nález kontroly 1):** šetrič len pri `OBRAZ setric` ([`KrokObrazu::Setric`] – „čierny“ zo zhasínania pri
/// nečinnosti); `OBRAZ cierny` (ochrana pamäte DDR R164, skúška zvuku H67) vždy zhasne rovinu – predtým horúca pamäť
/// po minúte spustila šetrič, ktorý pamäť číta ďalej.
fn zhasnutie_domova(k: KrokObrazu, druh: DruhSetrica, po_min: u16, nad_domovom: bool) -> Option<Zhasnutie> {
    let c = StavObrazu::Cierny;
    Some(match (k, druh) {
        (KrokObrazu::Setric, _) if po_min == 0 || !nad_domovom => Zhasnutie::Obraz(c),
        // H173: „Čierna obrazovka“ – správca pošle `OBRAZ cierny` sám (`SETRIC N C`); keby predsa `setric`, čierny
        (KrokObrazu::Setric, DruhSetrica::Cierna) => Zhasnutie::Obraz(c),
        (KrokObrazu::Setric, _) => Zhasnutie::Setric,
        (KrokObrazu::Zhasni(s), _) => Zhasnutie::Obraz(s),
        _ => return None,
    })
}

/// **H164 (kontrola šetriča, bod 5):** miestny čas pre hodiny šetriča (Nočná orchidea, album) – len keď hodiny
/// krabičky už nastavil čas zo siete (SNTP): nie skorší než čas zostavenia KLÍČA, pri neznámom 1. 11. 2026
/// (`s3::cas_pre_overenie` – R435, to isté pravidlo ako overovanie `https://`). Inak `None` – šetrič hodiny, dátum
/// a meniny skryje (krabička bez hodín s batériou by pred SNTP ukázala 1. 1. 1970).
fn cas_setrica(unix_ms: i64, zostavene_s: i64) -> Option<(Datum, Cas)> {
    let s = unix_ms.div_euclid(1000);
    crate::s3::cas_pre_overenie(s, zostavene_s).map(|_| miestny_cas(s))
}

/// H164: čas zostavenia KLÍČA v s (0 = neznámy) – hranica [`cas_setrica`].
fn zostavene_s() -> i64 {
    crate::aktualizacia::cas() as i64
}

/// **H94:** bežiaci šetrič „Nočná orchidea“ nad Domovom (C `kreslenie::setric`: čierna plocha, tlmený kvet, hodiny,
/// dátum, meniny). Hodiny aj posun proti vypáleniu OLED (C `kreslenie::posun_setrica` – 9 polôh ±8 bodov, mení sa
/// **každú minútu**) sa menia raz za minútu: slučka sa budí len na celú minútu ([`do_dalsej_minuty`]) a kreslí len
/// pri novej minúte – inak spí (chladný systém). Do denníka len počty a časy.
struct NocnaOrchideaDomova {
    zaciatok: std::time::Instant,
    /// minúta (dátum a čas) na obrazovke šetriča; `None` = ešte nenakreslený
    na_obrazovke: Option<(Datum, Cas)>,
    prekresleni: u32,
    spolu: Duration,
    najdlhsie: Duration,
}

impl NocnaOrchideaDomova {
    fn novy() -> NocnaOrchideaDomova {
        NocnaOrchideaDomova {
            zaciatok: std::time::Instant::now(),
            na_obrazovke: None,
            prekresleni: 0,
            spolu: Duration::ZERO,
            najdlhsie: Duration::ZERO,
        }
    }

    /// Treba prekresliť – na obrazovke je iná minúta (hodiny a posun proti vypáleniu); v tej istej minúte nič.
    fn treba_kreslit(&self, datum: Datum, cas: Cas) -> bool {
        self.na_obrazovke != Some((datum, cas))
    }

    /// Prvé kreslenie alebo nový deň – dátum a meniny z celých údajov Domova (minúta Domova mení len čas a dátum).
    fn treba_udaje(&self, datum: Datum) -> bool {
        self.na_obrazovke.is_none_or(|(d, _)| d != datum)
    }

    fn nakreslene(&mut self, datum: Datum, cas: Cas, trvanie: Duration) {
        self.na_obrazovke = Some((datum, cas));
        self.prekresleni += 1;
        self.spolu += trvanie;
        self.najdlhsie = self.najdlhsie.max(trvanie);
    }

    /// Riadok denníka na konci šetriča (`preco` – kláves, správca systému, vypnutý obraz).
    fn koniec(&self, preco: &str) -> String {
        format!(
            "TV obraz: šetrič – nočná orchidea koniec ({preco}) po {} min, prekreslení {}, kreslenie priemer {} ms, \
             najdlhšie {} ms",
            self.zaciatok.elapsed().as_secs() / 60,
            self.prekresleni,
            (self.spolu / self.prekresleni.max(1)).as_millis(),
            self.najdlhsie.as_millis()
        )
    }
}

/// **H94:** krok šetriča Nočná orchidea: pri novej minúte čerstvý čas (pri prvom kreslení a o polnoci aj dátum
/// a meniny) do modelu Domova a celý šetrič do buffra; v tej istej minúte nič. Vráti čas kreslenia (`None` = nič).
fn krok_nocnej(
    n: &mut NocnaOrchideaDomova,
    o: &mut Obrazovka,
    d: &mut Domov,
    v: &Vzhlad,
    pocasie: &PocasieDomova,
) -> Option<Duration> {
    let (datum, cas) = miestny_cas(teraz_unix_ms().div_euclid(1000));
    if !n.treba_kreslit(datum, cas) {
        return None;
    }
    if n.treba_udaje(datum) {
        let _ = d.udalost(Udalost::Udaje(Box::new(udaje(pocasie.clone()))));
    }
    let _ = d.udalost(Udalost::Minuta(cas, datum));
    let t = std::time::Instant::now();
    // H164: pred časom zo siete bez hodín, dátumu a menín (len kvet s posunom proti vypáleniu)
    let znamy = cas_setrica(teraz_unix_ms(), zostavene_s()).is_some();
    // H174, H201 (D1 kontroly H183): téma podľa dátumu a voľby pri každej minúte šetriča (o polnoci hranice
    // obdobia iné častice – 8. 1. 0:00 namiesto vianočného snehu zimný)
    let tema = tema_prostredia(v.tema, volba_vzhladu(), teraz_unix_ms(), zostavene_s());
    let v = &Vzhlad { tema, ..*v };
    let k = kreslenie::setric_s_casom(d, v, o.mierka_setrica(), znamy);
    o.prenes_setric(&k);
    let trvanie = t.elapsed();
    n.nakreslene(datum, cas, trvanie);
    Some(trvanie)
}

/// **H94:** šetrič Nočná orchidea začína – rovina ostáva zapnutá so šetričom, pre slučky je obraz „čierny“
/// ([`obraz_slucky`]); prvý obraz hneď. `preco` – čas šetriča a jeho zdroj, alebo prečo nie album.
fn zacni_nocnu(
    o: &mut Obrazovka,
    d: &mut Domov,
    v: &Vzhlad,
    pocasie: &PocasieDomova,
    preco: &str,
) -> NocnaOrchideaDomova {
    let mut n = NocnaOrchideaDomova::novy();
    // H145: šetrič na menšej rovine (ak ovládač dovolí) – kreslí sa v menšej mierke
    o.zacni_setric();
    let t = krok_nocnej(&mut n, o, d, v, pocasie);
    println!(
        "TV obraz: šetrič – nočná orchidea ({preco}; kreslenie {} ms{})",
        t.unwrap_or_default().as_millis(),
        // H164: pri skúške je jasné, prečo na šetriči nie sú hodiny
        if cas_setrica(teraz_unix_ms(), zostavene_s()).is_none() {
            "; bez hodín – čas zo siete ešte nie je"
        } else {
            ""
        }
    );
    n
}

/// **H191 (krok 1 návrhu H185), H216:** čo spustí [`spusti_druh`] – jedno rozhodnutie pre Domov aj obrazovky
/// s vlastnou slučkou (obrázkový šetrič – album, filmy zo servera médií, neskôr obrázky zo siete – pribudne len tu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpustenieSetrica {
    /// obrázkový šetrič so službou ([`SluzbySetrica`]) – rodinný album alebo filmy zo servera médií
    Obrazky(DruhSetrica),
    /// Nočná orchidea; `nedostupny` – zvolený obrázkový šetrič, ktorého služba nebeží (karta, vlákno)
    NocnaOrchidea { nedostupny: Option<DruhSetrica> },
    /// „Čierna obrazovka“ – nič sa nekreslí (Domov: [`zhasnutie_domova`], relácia zhasne rovinu sama)
    Cierna,
}

/// H191, H216: druh (pri striedaní už vybraný – [`druh_striedania`]) a či beží jeho služba → čo sa spustí.
fn spustenie_setrica(druh: DruhSetrica, sluzba: bool) -> SpustenieSetrica {
    match druh {
        d if je_obrazkovy(d) && sluzba => SpustenieSetrica::Obrazky(druh),
        d if je_obrazkovy(d) => SpustenieSetrica::NocnaOrchidea { nedostupny: Some(druh) },
        // Striedať vyberie druh skôr ([`spusti_setric`]); keby predsa prišlo sem – Nočná orchidea
        DruhSetrica::NocnaOrchidea | DruhSetrica::Striedat => {
            SpustenieSetrica::NocnaOrchidea { nedostupny: None }
        }
        DruhSetrica::Cierna => SpustenieSetrica::Cierna,
        // obrázkový šetrič (album, filmy S3, H240 fotky) bez služby – zachytí ho už `je_obrazkovy` vyššie
        DruhSetrica::Album
        | DruhSetrica::FilmyS3
        | DruhSetrica::FotkySlovensko
        | DruhSetrica::FotkyZem
        | DruhSetrica::SvetoveMaliarstvo
        | DruhSetrica::SlovenskeUmenie => SpustenieSetrica::NocnaOrchidea { nedostupny: Some(druh) },
    }
}

/// **H240:** obrázkový šetrič so službou (album, filmy S3, fotky z voľných zdrojov).
fn je_obrazkovy(d: DruhSetrica) -> bool {
    matches!(d, DruhSetrica::Album | DruhSetrica::FilmyS3) || d.balik().is_some()
}

/// H216: meno obrázkového šetriča do denníka.
fn meno_setrica(d: DruhSetrica) -> &'static str {
    match d {
        DruhSetrica::Album => "rodinný album",
        DruhSetrica::FilmyS3 => "filmy S3",
        DruhSetrica::NocnaOrchidea => "nočná orchidea",
        DruhSetrica::Striedat => "striedanie",
        DruhSetrica::Cierna => "čierna obrazovka",
        DruhSetrica::FotkySlovensko => "fotky Slovensko",
        DruhSetrica::FotkyZem => "fotky Zem z vesmíru",
        DruhSetrica::SvetoveMaliarstvo => "svetové maliarstvo",
        DruhSetrica::SlovenskeUmenie => "slovenské umenie",
    }
}

/// **H216 – striedanie šetričov** (vlastník 9. 12., bod 41d): bežiace striedanie – nastavenia, poradie výberu,
/// obdobie (dlhý interval) a druhy vynechané v tomto šetriči (album bez fotiek, filmy bez pozadí v pamäti).
#[derive(Debug, Clone)]
struct Striedanie {
    n: NastaveniaSetrica,
    /// poradie výberu ([`druh_striedania`])
    k: u64,
    /// obdobie dlhého intervalu (≥ 2 h); `None` = krátky interval alebo čas zo siete ešte nie je
    obdobie: Option<i64>,
    vynechane: Vec<DruhSetrica>,
}

/// **H216:** služby obrázkových šetričov procesu – rodinný album (karta) a filmy zo servera médií (len pamäť
/// plagátov, sieť nikdy); každá sa spustí pri prvom použití a spí na kanáli. `beziaci` – ktorá práve dáva obrázky.
#[derive(Default)]
struct SluzbySetrica {
    album: Option<crate::setric_album::SluzbaAlbumu>,
    filmy: Option<crate::setric_album::SluzbaAlbumu>,
    /// **H240:** šetriče s fotkami z voľných zdrojov – podľa balíka (`DruhSetrica::balik`)
    fotky: std::collections::HashMap<&'static str, crate::setric_album::SluzbaAlbumu>,
    beziaci: Option<DruhSetrica>,
    striedanie: Option<Striedanie>,
    /// **H252:** nastavenia posledného obrázkového šetriča – fotky bez obrázkov prejdú na Filmy S3 (nie Orchideu)
    posledne_n: Option<NastaveniaSetrica>,
}

impl SluzbySetrica {
    /// Služba, ktorá práve dáva obrázky.
    fn beziaca(&self) -> Option<&crate::setric_album::SluzbaAlbumu> {
        match self.beziaci? {
            DruhSetrica::Album => self.album.as_ref(),
            DruhSetrica::FilmyS3 => self.filmy.as_ref(),
            d => d.balik().and_then(|b| self.fotky.get(b)),
        }
    }

    /// Služba druhu – pri prvom použití sa spustí (bez karty či vlákna `None`).
    fn sluzba(&mut self, druh: DruhSetrica) -> Option<&crate::setric_album::SluzbaAlbumu> {
        // H240: fotky z voľných zdrojov – služba balíka
        if let Some(b) = druh.balik() {
            if !self.fotky.contains_key(b)
                && let Some(s) = ODOSLI_DOMOVA.with(|t| t.borrow().as_ref().and_then(|o| spusti_fotky(o, b)))
            {
                self.fotky.insert(b, s);
            }
            return self.fotky.get(b);
        }
        let s = match druh {
            DruhSetrica::Album => &mut self.album,
            DruhSetrica::FilmyS3 => &mut self.filmy,
            _ => return None,
        };
        if s.is_none() {
            *s = ODOSLI_DOMOVA.with(|t| {
                t.borrow()
                    .as_ref()
                    .and_then(|o| if druh == DruhSetrica::Album { spusti_album(o) } else { spusti_filmy(o) })
            });
        }
        s.as_ref()
    }
}

/// **H216:** poradie spustení striedania v procese (krátky interval – pri každom spustení ďalší šetrič).
static SPUSTENI_STRIEDANIA: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// **H216:** miestny čas v sekundách od 1. 1. 1970 (SEČ/SELČ) – len s časom zo siete ([`cas_setrica`]).
fn miestne_s(unix_ms: i64) -> Option<i64> {
    let (d, c) = cas_setrica(unix_ms, zostavene_s())?;
    Some(
        dni_z_datumu(i32::from(d.rok), u32::from(d.mesiac), u32::from(d.den)) * 86_400
            + i64::from(c.hodina) * 3600
            + i64::from(c.minuta) * 60
            + unix_ms.div_euclid(1000).rem_euclid(60),
    )
}

/// **H216 (vlastník 9. 12., bod 41c – zmena po 2 h, 6 h, 12 h, dni, týždni):** obdobie dlhého intervalu v miestnom
/// čase a sekundy do jeho konca – 2/6/12 h od polnoci, deň od 0:00, týždeň od pondelka 0:00 (prechod SEČ/SELČ
/// posunie hranicu s miestnym časom).
fn obdobie_setrica(miestne_s: i64, interval_s: u32) -> (i64, i64) {
    let i = i64::from(interval_s.max(1));
    // 1. 1. 1970 bol štvrtok – týždeň od pondelka = o 3 dni ďalej
    let t = miestne_s + if interval_s == 604_800 { 3 * 86_400 } else { 0 };
    (t.div_euclid(i), i - t.rem_euclid(i))
}

/// **H216 (vlastník 10. 12.: „šetrič na automatiku – obrázky podľa ročného obdobia, menia sa súčasne so zmenou
/// VZHĽADU“):** obdobie vzhľadu – prvý deň terajšej výzdoby (Zimná, Vianočná, Jarná … orchidea – ten istý kalendár
/// ako vzhľad, `vzhlad_obdobia::vyzdoba_dna`) a sekundy do najbližšej zmeny (miestna polnoc dňa zmeny).
fn obdobie_vzhladu(miestne_s: i64) -> (i64, i64) {
    use orchidea_tv::vzhlad_obdobia::{najblizsia_zmena, vyzdoba_dna};
    let den = orchidea_lokalizacia::kalendar::Den::z_dni(miestne_s.div_euclid(86_400));
    let v = vyzdoba_dna(den);
    let mut zaciatok = den;
    for _ in 0..400 {
        let p = zaciatok.posun(-1);
        if vyzdoba_dna(p) != v {
            break;
        }
        zaciatok = p;
    }
    let (zmena, _) = najblizsia_zmena(den);
    (zaciatok.dni(), (zmena.dni() * 86_400 - miestne_s).max(1))
}

/// H216: obdobie a sekundy do jeho konca – „Automaticky podľa obdobia“ so vzhľadom, inak 2 h – 1 týždeň.
fn obdobie_a_zvysok(miestne_s: i64, interval_s: u32) -> (i64, i64) {
    if interval_s == orchidea_tv::nastavenia::SETRIC_INTERVAL_OBDOBIE {
        obdobie_vzhladu(miestne_s)
    } else {
        obdobie_setrica(miestne_s, interval_s)
    }
}

/// H216: obdobie obrázka pri dlhom intervale (to isté obdobie = ten istý obrázok aj po ďalšom spustení šetriča).
fn obdobie_obrazka(n: &NastaveniaSetrica, unix_ms: i64) -> Option<i64> {
    if n.interval_s < orchidea_tv::nastavenia::SETRIC_DLHY_INTERVAL_S {
        return None;
    }
    miestne_s(unix_ms).map(|m| obdobie_a_zvysok(m, n.interval_s).0)
}

/// **H216:** druh pri striedaní – zo sady (aspoň dva, inak všetky striedateľné) podľa poradia `k` (krátky interval:
/// poradie spustení; dlhý: číslo obdobia), od neho po kruhu prvý nevynechaný; všetko vynechané → Nočná orchidea.
fn druh_striedania(n: &NastaveniaSetrica, k: u64, vynechane: &[DruhSetrica]) -> DruhSetrica {
    let mut druhy = n.striedat.druhy();
    if druhy.len() < 2 {
        // H246 S6: predvolená sada (bez fotiek a umenia – tie spúšťajú sťahovanie)
        druhy = orchidea_tv::nastavenia::SadaSetricov::PREDVOLENA.druhy();
    }
    let i = (k % druhy.len() as u64) as usize;
    (0..druhy.len())
        .map(|j| druhy[(i + j) % druhy.len()])
        .find(|d| !vynechane.contains(d))
        .unwrap_or(DruhSetrica::NocnaOrchidea)
}

/// **H191 (krok 1 návrhu H185 – spoločný základ šetričov):** **jeden spúšťač** zvoleného šetriča pre slučku Domova
/// (`OBRAZ setric`) aj obrazovky s vlastnou slučkou ([`setric_nad_relaciou`] – Nastavenia vrátane „Vyskúšať šetrič“,
/// IPTV, Doplnky, API tokeny); predtým ten istý kód na dvoch miestach. **H216:** pri striedaní najprv vyberie druh
/// ([`druh_striedania`]; obrázkový šetrič bez služby sa vynechá), potom [`spusti_druh`]. `preco` – prečo šetrič
/// začal (do denníka). Vráti bežiaci obrázkový šetrič alebo Nočnú orchideu („Čierna obrazovka“ – nič).
#[allow(clippy::too_many_arguments)]
fn spusti_setric(
    n: NastaveniaSetrica,
    o: &mut Obrazovka,
    st: StupnicaTv,
    d: &mut Domov,
    v: &Vzhlad,
    pocasie: &PocasieDomova,
    sluzby: &mut SluzbySetrica,
    preco: &str,
) -> (Option<AlbumDomova>, Option<NocnaOrchideaDomova>) {
    sluzby.striedanie = None;
    sluzby.beziaci = None;
    if n.druh != DruhSetrica::Striedat {
        return spusti_druh(n.druh, n, o, st, d, v, pocasie, sluzby, preco);
    }
    let obdobie = obdobie_obrazka(&n, teraz_unix_ms());
    let k = obdobie.map_or_else(
        || SPUSTENI_STRIEDANIA.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        |o| o.rem_euclid(i64::from(u32::MAX)) as u64,
    );
    let mut s = Striedanie { n, k, obdobie, vynechane: Vec::new() };
    let druh = loop {
        let druh = druh_striedania(&n, k, &s.vynechane);
        if je_obrazkovy(druh) && sluzby.sluzba(druh).is_none() {
            s.vynechane.push(druh);
            continue;
        }
        break druh;
    };
    println!(
        "TV obraz: šetrič – striedanie ({}): {}{}",
        nt::kod_sady_setricov(n.striedat),
        meno_setrica(druh),
        if s.vynechane.is_empty() {
            String::new()
        } else {
            format!(
                " (vynechané – nedostupné: {})",
                s.vynechane.iter().map(|d| meno_setrica(*d)).collect::<Vec<_>>().join(", ")
            )
        }
    );
    sluzby.striedanie = Some(s);
    spusti_druh(druh, n, o, st, d, v, pocasie, sluzby, preco)
}

/// **H216:** spustí šetrič druhu `druh` (nie Striedať) – obrázkový (album, filmy S3) cez jeho službu: buffer šetriča
/// (menšia rovina H145) najprv – obrázky sa zmenšia na jeho plátno; pri dlhom intervale aj obdobie (ten istý obrázok
/// v tom istom období); bez služby Nočná orchidea.
#[allow(clippy::too_many_arguments)]
fn spusti_druh(
    druh: DruhSetrica,
    n: NastaveniaSetrica,
    o: &mut Obrazovka,
    st: StupnicaTv,
    d: &mut Domov,
    v: &Vzhlad,
    pocasie: &PocasieDomova,
    sluzby: &mut SluzbySetrica,
    preco: &str,
) -> (Option<AlbumDomova>, Option<NocnaOrchideaDomova>) {
    let je = sluzby.sluzba(druh).is_some();
    match spustenie_setrica(druh, je) {
        SpustenieSetrica::Obrazky(druh) => {
            // H145: buffer šetriča (menšia rovina) najprv – obrázky sa zmenšia na jeho plátno; H225: Filmy v plnom
            // rozlíšení obrazovky (pozadie filmu bodom na bod, nie 960 × 540 zväčšené obvodom obrazu); A 11. 12.
            // (vlastník: „aby sme sa nehanbili pred používateľmi“): aj Album – fotka sa dekóduje raz za interval
            // H240: aj fotky z voľných zdrojov (uložené 1920 × 1080)
            o.zacni_setric_s(je_obrazkovy(druh));
            let (w, h) = o.rozmer_setrica();
            let obdobie = obdobie_obrazka(&n, teraz_unix_ms());
            if let Some(sl) = sluzby.sluzba(druh) {
                sl.posli(crate::setric_album::PrikazAlbumu::Zacni { sirka: w, vyska: h, obdobie });
            }
            sluzby.beziaci = Some(druh);
            sluzby.posledne_n = Some(n);
            println!("TV obraz: šetrič – {} ({}; {preco})", meno_setrica(druh), nt::popis_setrica(&n));
            (Some(AlbumDomova::novy(st, n)), None)
        }
        SpustenieSetrica::NocnaOrchidea { nedostupny: Some(x) } => {
            (None, Some(zacni_nocnu(o, d, v, pocasie, &format!("{preco}, {} – nedostupné", meno_setrica(x)))))
        }
        SpustenieSetrica::NocnaOrchidea { nedostupny: None } => {
            (None, Some(zacni_nocnu(o, d, v, pocasie, preco)))
        }
        SpustenieSetrica::Cierna => (None, None),
    }
}

/// **H191:** správa vlákna obrázkového šetriča – jedno miesto pre Domov aj relácie: nový obrázok; H94 bez fotky na
/// karte Nočná orchidea (C `album`: „bez fotky hostiteľ ukáže šetrič Nočná orchidea“) – ten istý šetrič, čas
/// vypnutia obrazu od jeho začiatku sa nemení. **H216:** pri striedaní ďalší šetrič zo sady (tento sa v tomto
/// šetriči vynechá – album len ak sú fotky). Bez bežiaceho obrázkového šetriča nič (neskorá správa).
#[allow(clippy::too_many_arguments)]
fn sprava_albumu(
    sprava: crate::setric_album::SpravaAlbumu,
    album: &mut Option<AlbumDomova>,
    nocna: &mut Option<NocnaOrchideaDomova>,
    sluzby: &mut SluzbySetrica,
    o: &mut Obrazovka,
    st: StupnicaTv,
    d: &mut Domov,
    v: &Vzhlad,
    pocasie: &PocasieDomova,
) {
    match (album.as_mut(), sprava) {
        (Some(a), crate::setric_album::SpravaAlbumu::Fotka(f)) => a.fotka(o, v, f),
        (Some(_), crate::setric_album::SpravaAlbumu::Ziadna) => {
            *album = None;
            let bez = sluzby.beziaci.take();
            let dalsi = sluzby.striedanie.as_mut().map(|s| {
                s.vynechane.extend(bez);
                (druh_striedania(&s.n, s.k, &s.vynechane), s.n)
            });
            match dalsi {
                Some((druh, n)) => {
                    let preco = format!("striedanie – {} bez obrázkov", bez.map_or("?", meno_setrica));
                    (*album, *nocna) = spusti_druh(druh, n, o, st, d, v, pocasie, sluzby, &preco);
                }
                // H252 (vlastník 12. 12. 17:40 – „Fotky – Slovensko ukázal len Orchideu“): balík fotiek, ktorý ešte
                // nemá obrázky (sťahuje sa – zo servera zberača alebo zo zdroja), dovtedy dá Filmy S3; bez pozadí
                // filmov (Filmy pošlú tiež Žiadna) až potom Nočná orchidea
                None if bez.is_some_and(|b| b.balik().is_some())
                    && sluzby.sluzba(DruhSetrica::FilmyS3).is_some()
                    && sluzby.posledne_n.is_some() =>
                {
                    let n = sluzby.posledne_n.expect("overené vyššie");
                    let preco =
                        format!("{} sa pripravuje – zatiaľ filmy S3", bez.map_or("fotky", meno_setrica));
                    (*album, *nocna) =
                        spusti_druh(DruhSetrica::FilmyS3, n, o, st, d, v, pocasie, sluzby, &preco);
                }
                None => {
                    let preco = format!("{} bez obrázkov", bez.map_or("album", meno_setrica));
                    *nocna = Some(zacni_nocnu(o, d, v, pocasie, &preco));
                }
            }
        }
        (None, _) => {}
    }
}

/// **H216:** striedanie pri dlhom intervale (≥ 2 h) – na hranici obdobia iný šetrič zo sady (to isté obdobie = ten
/// istý šetrič aj po ďalšom spustení); rovina šetriča ostáva (bez bliknutia Domova).
#[allow(clippy::too_many_arguments)]
fn prestriedaj(
    album: &mut Option<AlbumDomova>,
    nocna: &mut Option<NocnaOrchideaDomova>,
    sluzby: &mut SluzbySetrica,
    o: &mut Obrazovka,
    st: StupnicaTv,
    d: &mut Domov,
    v: &Vzhlad,
    pocasie: &PocasieDomova,
) {
    let Some(s) = sluzby.striedanie.as_ref() else { return };
    let Some(stare) = s.obdobie else { return };
    let n = s.n;
    let Some(nove) = obdobie_obrazka(&n, teraz_unix_ms()) else { return };
    if nove == stare {
        return;
    }
    if album.take().is_some()
        && let Some(sl) = sluzby.beziaca()
    {
        sl.posli(crate::setric_album::PrikazAlbumu::Koniec);
    }
    if let Some(x) = nocna.take() {
        println!("{}", x.koniec("striedanie – nové obdobie"));
    }
    sluzby.beziaci = None;
    let k = nove.rem_euclid(i64::from(u32::MAX)) as u64;
    let druh = druh_striedania(&n, k, &[]);
    sluzby.striedanie = Some(Striedanie { n, k, obdobie: Some(nove), vynechane: Vec::new() });
    println!("TV obraz: šetrič – striedanie, nové obdobie: {}", meno_setrica(druh));
    (*album, *nocna) = spusti_druh(druh, n, o, st, d, v, pocasie, sluzby, "striedanie – nové obdobie");
}

/// **H191:** ako dlho môže slučka spať počas šetriča – album do ďalšej fotky, snímku prelínania alebo minúty hodín,
/// Nočná orchidea do celej minúty; `None` = šetrič nekreslí (Čierna obrazovka, žiadny šetrič).
fn cakanie_setrica(album: Option<&AlbumDomova>, nocna: bool) -> Option<Duration> {
    match album {
        Some(a) => {
            Some(a.termin().map_or(Duration::from_secs(3600), |t| {
                t.saturating_duration_since(std::time::Instant::now())
            }))
        }
        None if nocna => Some(do_dalsej_minuty(teraz_unix_ms())),
        None => None,
    }
}

/// **H466 (vlastník 26. 12.: „do šetiča, kde sa striedajú plagáty filmov, dať aktívny prvok – zájde na ten
/// film/seriál“):** OK na šetriči Filmy – id ukázaného titulu (iný kláves šetrič len zavrie, H70); len nad samotným
/// Domovom (`len_domov` – pod šetričom nie je Kinovňa ani okno Počasia).
fn titul_setrica(
    album: Option<&AlbumDomova>,
    prijate: &Result<Vstup, impl Sized>,
    len_domov: bool,
) -> Option<String> {
    let ok = matches!(prijate, Ok(Vstup::Tlacidlo(Tlacidlo::Ok)));
    album.filter(|_| ok && len_domov).and_then(|a| a.setric.id_titulu().map(str::to_owned))
}

/// **H466:** detail titulu zo šetriča Filmy po prebudení – ako plagát Kinovne na Domove (H394: Späť z detailu →
/// Domov). Id titulu nikdy do denníka (súkromie).
#[allow(clippy::too_many_arguments)]
fn otvor_titul_setrica(
    titul: Option<String>,
    odosli: &mpsc::Sender<Vstup>,
    s3_vlakno: &mut Option<mpsc::Sender<crate::s3::PrikazS3>>,
    s3: &mut Option<crate::s3::RelaciaS3>,
    o: &mut Obrazovka,
    d: &mut Domov,
    v: &Vzhlad,
    st: StupnicaTv,
) {
    let Some(id) = titul else { return };
    println!("TV šetrič: OK na obrázku filmu – detail titulu v Kinovni (H466)");
    otvor_s3(false, Some((id, None)), odosli, s3_vlakno, s3, o, d, v, st);
}

/// **H89, H94:** bežiaci šetrič (album alebo Nočná orchidea) končí – kláves (nevykoná sa, H70), `OBRAZ zapnuty` alebo
/// vypnutý obraz; riadok do denníka. V buffri potom nie je Domov (nakreslí sa celý).
fn skonci_setric(
    album: &mut Option<AlbumDomova>,
    nocna: &mut Option<NocnaOrchideaDomova>,
    sluzby: &mut SluzbySetrica,
    o: &mut Obrazovka,
    preco: &str,
) {
    if album.take().is_some() {
        if let Some(s) = sluzby.beziaca() {
            s.posli(crate::setric_album::PrikazAlbumu::Koniec);
        }
        println!("TV obraz: šetrič {} skončil ({preco})", sluzby.beziaci.map_or("album", meno_setrica));
    }
    // H216: striedanie a bežiaca služba končia so šetričom
    sluzby.beziaci = None;
    sluzby.striedanie = None;
    if let Some(n) = nocna.take() {
        println!("{}", n.koniec(preco));
        // H174 (d2 kontroly H183): stlmený kvet šetriča z pamäte preč (0,4 – 6,5 MB)
        kreslenie::zabudni_kvet_setrica();
    }
    if o.setric {
        o.koniec_setrica();
    }
}

/// **H173 (N3):** obrazovka s vlastnou slučkou (Nastavenia, IPTV, Doplnky, API tokeny) zhasla – riadok do denníka
/// (predtým tam zhasnutie nič nezapísalo a pri skúške nebolo vidno, kedy obraz zhasol).
fn zhasni_relaciu(o: &mut Obrazovka, s: StavObrazu, kde: &str) {
    if o.stav(s) {
        println!("TV obraz: {} ({kde})", if s == StavObrazu::Cierny { "čierny" } else { "vypnutý" });
    }
}

/// **H173:** ako skončil šetrič nad obrazovkou s vlastnou slučkou ([`setric_nad_relaciou`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KoniecSetrica {
    /// kláves (nevykonal sa – H70) alebo `OBRAZ zapnuty`: relácia nakreslí svoju obrazovku a zapne obraz
    Prebud { klaves: bool },
    /// `OBRAZ cierny|vypnuty` (alebo „Čierna obrazovka“) – rovina už zhasla
    Zhasnuty,
    /// správca systému zavrel vstup
    KoniecVstupu,
}

/// Najviac správ odložených počas šetriča nad reláciou (vrátia sa jej po prebudení; staršie nad limit preč).
const NAJVIAC_ODLOZENYCH: usize = 512;

/// **S6 kontroly H180:** kláves takto skoro po spustení „Vyskúšať šetrič“ je druhé stlačenie toho istého OK (ovládač
/// ho niekedy pošle dvakrát) – vyskúšanie neukončí.
const UKAZKA_BEZ_KLAVESU: Duration = Duration::from_millis(800);

/// **H173 (vlastník 9. 12., bod 44):** šetrič nad Nastaveniami, IPTV, Doplnkami a API tokenmi (S1 kontroly H180;
/// predtým tam len čierny obraz po `zhasni=` – H101) a riadok Nastavení „Vyskúšať šetrič“ (`ukazka`). Beží tu, kým
/// nepríde kláves, `OBRAZ zapnuty` alebo zhasnutie; obrazovka relácie ostáva v buffri Domova (šetrič na menšej rovine
/// – H145) a po prebudení ju relácia nakreslí znova (kláves sa nevykoná – H70). Ostatné správy sa po konci vrátia do
/// kanála slučky (relácia ich spracuje po svojom). Nočná orchidea z vlastného modelu Domova (čas, dátum, meniny),
/// album cez vlastnú službu albumu (bez fotiek Nočná orchidea), „Čierna obrazovka“ len zhasne rovinu (pri vyskúšaní
/// čaká na kláves tu). S6: kláves do [`UKAZKA_BEZ_KLAVESU`] po spustení vyskúšania sa ignoruje (dvojité OK).
fn setric_nad_relaciou(
    o: &mut Obrazovka,
    st: StupnicaTv,
    v: &Vzhlad,
    vstup: &mpsc::Receiver<Vstup>,
    kde: &str,
    ukazka: bool,
) -> KoniecSetrica {
    let zaciatok = std::time::Instant::now();
    let n = nt::setric();
    let po = ohlas_setric();
    let preco =
        if ukazka { format!("vyskúšanie – {kde}") } else { format!("po {po} min nečinnosti – {kde}") };
    let cierna = n.druh == DruhSetrica::Cierna;
    if cierna {
        if o.stav(StavObrazu::Cierny) {
            println!("TV obraz: čierny – šetrič Čierna obrazovka ({preco})");
        }
        // S6 kontroly H180: pri vyskúšaní čaká na kláves tu (druhé OK hneď po spustení sa ignoruje – nižšie)
        if !ukazka {
            return KoniecSetrica::Zhasnuty;
        }
    }
    let pocasie = PocasieDomova::Bez;
    let mut d = Domov::so_stupnicou(udaje(pocasie.clone()), st);
    // H191: jeden spúšťač s Domovom (služby obrázkových šetričov len na čas tohto šetriča)
    let mut sluzby = SluzbySetrica::default();
    let (mut album, mut nocna) = spusti_setric(n, o, st, &mut d, v, &pocasie, &mut sluzby, &preco);
    let mut odlozene: std::collections::VecDeque<Vstup> = std::collections::VecDeque::new();
    let koniec = loop {
        // H216: striedanie pri dlhom intervale – nové obdobie (H219: pred krokom šetriča – ako v slučke Domova)
        prestriedaj(&mut album, &mut nocna, &mut sluzby, o, st, &mut d, v, &pocasie);
        if let Some(a) = album.as_mut() {
            a.krok(o, v, sluzby.beziaca());
        }
        if let Some(x) = nocna.as_mut() {
            krok_nocnej(x, o, &mut d, v, &pocasie);
        }
        // Čierna obrazovka (vyskúšanie) – nič sa nekreslí, budí len vstup
        let cakaj = cakanie_setrica(album.as_ref(), nocna.is_some()).unwrap_or(Duration::from_secs(3600));
        let prijate = prijmi_do(vstup, cakaj);
        // počas šetriča je obraz pre slučky „čierny“: kláves a `OBRAZ zapnuty` prebudia, `OBRAZ setric` nič
        match o.krok_obrazu(&prijate) {
            KrokObrazu::Prebud => {
                let klaves = matches!(prijate, Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(..)));
                // S6 kontroly H180 (N2): ovládač niekedy pošle OK dvakrát – druhé stlačenie tesne po spustení
                // vyskúšania ho neukončí
                if ukazka && klaves && zaciatok.elapsed() < UKAZKA_BEZ_KLAVESU {
                    println!(
                        "TV obraz: kláves {} ms po spustení vyskúšania šetriča – ignorovaný (dvojité stlačenie)",
                        zaciatok.elapsed().as_millis()
                    );
                    continue;
                }
                break KoniecSetrica::Prebud { klaves };
            }
            KrokObrazu::Zhasni(s) => {
                let preco = if s == StavObrazu::Cierny { "čierny obraz" } else { "vypnutý obraz" };
                skonci_setric(&mut album, &mut nocna, &mut sluzby, o, preco);
                zhasni_relaciu(o, s, kde);
                break KoniecSetrica::Zhasnuty;
            }
            KrokObrazu::Nic | KrokObrazu::Setric => continue,
            KrokObrazu::Spracuj => {}
        }
        match prijate {
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) | Ok(Vstup::Koniec) => {
                break KoniecSetrica::KoniecVstupu;
            }
            Ok(Vstup::Album(sprava)) => {
                sprava_albumu(sprava, &mut album, &mut nocna, &mut sluzby, o, st, &mut d, v, &pocasie)
            }
            Ok(x) => {
                if odlozene.len() >= NAJVIAC_ODLOZENYCH {
                    odlozene.pop_front();
                }
                odlozene.push_back(x);
            }
        }
    };
    match koniec {
        KoniecSetrica::Prebud { klaves } => skonci_setric(
            &mut album,
            &mut nocna,
            &mut sluzby,
            o,
            if klaves { "kláves – nevykonal sa" } else { "obraz zapnutý správcom systému" },
        ),
        KoniecSetrica::KoniecVstupu => skonci_setric(&mut album, &mut nocna, &mut sluzby, o, "koniec vstupu"),
        KoniecSetrica::Zhasnuty => {}
    }
    // odložené správy späť do kanála slučky – relácia ich dostane v pôvodnom poradí za tými, čo už čakajú
    ODOSLI_DOMOVA.with(|t| {
        if let Some(t) = t.borrow().as_ref() {
            for x in odlozene {
                let _ = t.send(x);
            }
        }
    });
    koniec
}

fn beh(
    vstup: &mpsc::Receiver<Vstup>,
    odosli: &mpsc::Sender<Vstup>,
    start: std::time::Instant,
) -> Result<(), String> {
    let nastavenie = nastavenie_karty();
    // H173: `zhasni=` z karty pre riadok `SETRIC` (aj z Nastavení) a kanál slučky pre šetrič nad reláciami
    SETRIC_DOMOVA.with(|c| c.set((None, nastavenie.zhasni_min)));
    ODOSLI_DOMOVA.with(|t| *t.borrow_mut() = Some(odosli.clone()));
    // A14 (4. 12. 2026): počasie – voľba z karty (`DOMOV/`); služby sa vlákno `pocasie` pýta len pre zadané miesto
    let karta_domova = pd::karta();
    // H73: softvérová hlasitosť – úroveň z karty (vo vlákne) a jej ukladanie
    crate::hlasitost::spusti_domov(karta_domova.clone());
    // H26: voľby Nastavení na TV (`DOMOV/nastavenia`) – jazyk, kalendár, písmo, režim, zvuk; inak `SKLENIK.TXT`
    let mut volby = VolbyTv::nacitaj(&nastavenie, karta_domova.clone());
    volby.uplatni();
    let jazyk = volby.jazyk();
    // H174, H201: vzhľad podľa voľby a dátumu (pred časom zo siete bežný – prepne sa pri minúte)
    let (teraz, zostavene) = (teraz_unix_ms(), zostavene_s());
    let tema = tema_prostredia(orchidea_vzhlad::tema::TEMY[0], volby.vzhlad(), teraz, zostavene);
    println!("{}", riadok_vzhladu(tema, volby.vzhlad(), cas_setrica(teraz, zostavene).map(|(d, _)| d)));
    let mut v = Vzhlad { tema, pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne, jazyk };
    // A16 (R9): kalendár mien (H26: aj po zmene v Nastaveniach); neznámy kód zo `SKLENIK.TXT` do záznamu
    let (_, neznamy) = kalendar_z_nastavenia(nastavenie.kalendar_mien.as_deref(), jazyk);
    println!(
        "TV meniny: kalendár {}{}",
        volby.kalendar().kod(),
        neznamy
            .filter(|_| volby.ulozene.kalendar_mien.is_none())
            .map(|n| format!(" ({n})"))
            .unwrap_or_default()
    );
    let mut o = Obrazovka::otvor()?;
    let mut st = o.stupnica(volby.velkost());
    let obrazovka_po = start.elapsed();
    // H62: po hybride (Domov je nový proces) obraz Domova z `/run` hneď, kým sa Domov nakreslí celý; inak sa
    // prípadný starý súbor zmaže (obraz sa ukáže najviac raz)
    let po_hybride = std::env::args().any(|a| a == ARG_PO_HYBRIDE);
    // H67: po meraní pri nečinnosti (film A6, tepelný pokus) tiež obraz z `/run` – Domov ho uložil pri zavretí vstupu
    let po_merani = std::env::args().any(|a| a == ARG_Z_PAMATE);
    let obraz_run = if po_hybride || po_merani {
        let z = std::time::Instant::now();
        o.obraz_po_hybride(&KlucObrazu::novy(&v, st, o.mierka)).then(|| (z, std::time::Instant::now()))
    } else {
        let _ = std::fs::remove_file(OBRAZ_PO_HYBRIDE);
        None
    };
    // `None` = karta nedostupná, `Some(None)` = nič uložené (prvé spustenie)
    // H337: miesto domácnosti zo zberača (proces 1 ho dal do `/run`) – pri nezadanej voľbe (pri „Bez“ len raz, pri
    // predošlom mieste domácnosti po zmene na PC) sa uloží na kartu ešte pred prečítaním voľby: okno výberu sa
    // neotvorí a vlákno počasia sa hneď pýta
    let domacnost = crate::domov_zberaca::poloha_z_pamate(Path::new(crate::domov_zberaca::PRIJATE_POLOHA));
    // H339: bez miesta zo zberača – `POLOHA.TXT` zo Zapisovača na 1. oddiele kľúča (zberač s miestom má prednosť)
    let (domacnost, zdroj) = pd::domacnost_pri_starte(domacnost, || {
        let prvy = karta_domova.as_ref()?.0.oddiely.last()?.clone();
        pd::poloha_z_kluca(&crate::api_tokeny::KorenOddielu(crate::s3::OddielKarty { oddiely: vec![prvy] }))
    });
    let odtlacok = domacnost.as_ref().map(|d| d.1.clone());
    // H489: karta zaneprázdnená – voľbu prečíta vlákno počasia, keď sa uvoľní (`znova`)
    let (volba, znova) = karta_znova::volba_pocasia(karta_domova.as_ref(), domacnost, zdroj);
    if let (Some(_), Some(o)) = (karta_domova.as_ref(), odtlacok) {
        *ODTLACOK_POLOHY.lock().unwrap_or_else(|e| e.into_inner()) = o;
    }
    println!("TV počasie: {}", pd::popis_volby(volba.as_ref().map(Option::as_ref)));
    // H340: obraz u používateľa – pri štarte žiadne okno (počasie z POLOHA.TXT zo Zapisovača; bez nej sa miesto
    // vyberie až na dlaždici Počasia)
    let prve_spustenie = matches!(volba, Some(None)) && !nastavenie.pouzivatel && volby.docitaj();
    let miesto = match volba {
        Some(Some(VolbaPocasia::Miesto(m))) => Some(m),
        _ => None,
    };
    // A14 (žiadosť C): uložené miesto bez údajov = „čaká“ (nie výzva na nastavenie)
    let mut pocasie = miesto.as_ref().map_or(PocasieDomova::Bez, |m| PocasieDomova::Caka(m.obec.clone()));
    let tx_pocasie = odosli.clone();
    let pocasie_vlakno = match pd::spusti_vlakno(
        karta_domova,
        miesto,
        znova,
        Box::new(move |p| {
            let _ = tx_pocasie.send(Vstup::Pocasie(p));
        }),
    ) {
        Ok(t) => Some(t),
        Err(e) => {
            println!("TV počasie: vlákno sa nespustilo ({e})");
            None
        }
    };
    // H37: dlaždica aplikácie hybridu (S2) – meno a ikona z balíka na karte
    aplikacia_hybridu_pri_starte(jazyk.kod(), odosli);
    // H162: meno a ikona dlaždíc S2 a S3 zo zberača – z karty (a novší z `/run`) vo vlákne
    domov_zberaca_vo_vlakne(true, odosli.clone());
    let mut d = novy_domov(udaje(pocasie.clone()), st);
    // H383: počet dní počasia na Domove (Nastavenia, predvolené 3)
    d.nastav_dni_pocasia(dni_pocasia(&volby));
    d.nastav_vypnutie_spravcom(std::os::unix::process::parent_id() == 1); // H440: ponuka správcu systému
    if dlazdica_s2::je_dlazdica() {
        let _ = nastav_dlazdicu_hybridu(&mut d);
    }
    // H37: po návrate z aplikácie hybridu zameranie na jej dlaždicu
    if po_hybride {
        d.zamer(orchidea_tv::PrvokDomova::Aplikacia(Aplikacia::Doplnok));
    } else {
        // H236: pri štarte Domova zameranie na dlaždicu S3
        zamer_s3(&mut d);
    }
    // S3-6 (d, F – R434): server médií S3 – vlákno siete (raz za beh procesu) a relácia obrazoviek
    let mut s3_vlakno: Option<mpsc::Sender<crate::s3::PrikazS3>> = None;
    let mut s3: Option<crate::s3::RelaciaS3> = None;
    // vlastník 6. 12.: Nastavenia → Server médií – po zatvorení Nastavení otvoriť reláciu S3 na nastaveniach S3
    let mut s3_nastavenia = false;
    // R436: číslice ovládača a USB klávesnica → znaky pri písaní adresy servera
    let mut znaky = crate::s3::VstupZnakov::default();
    // I4 (F): vlákno IPTV (raz za beh procesu, až pri prvom otvorení Živej TV)
    let mut iptv_vlakno: Option<mpsc::Sender<crate::iptv::PrikazIptv>> = None;
    // H31 (A): vlákno doplnkov LÝRY (raz za beh procesu, až pri prvom otvorení Doplnkov LÝRY)
    let mut doplnky_vlakno: Option<mpsc::Sender<crate::doplnky_tv::PrikazVlakna>> = None;
    kresli_domov_s_temou(&mut o, &d, &mut v);
    // H62: čas štartu – po otvorenie obrazovky (KMS) a po prvý obraz Domova; po hybride obraz z `/run`
    // H66: na konci otvorenie karty, modeset áno (dôvod)|nie a čas commitu
    match obraz_run {
        Some((z, t)) => println!(
            "TV návrat (Domov): obraz z pamäte {} ms, dokreslenie {} ms · po {} (štart → obrazovka {} ms) · {}",
            t.saturating_duration_since(z).as_millis(),
            t.elapsed().as_millis(),
            if po_hybride { "hybride" } else { "meraní" },
            obrazovka_po.as_millis(),
            o.otvorenie
        ),
        // H67: po meraní bez obrazu v `/run` (Domov bol v Nastaveniach, S3, IPTV, doplnkoch, okne Počasia) – celý
        None if po_merani => println!(
            "TV návrat (Domov) po meraní: obraz v pamäti nebol – kreslený celý · obrazovka {} ms, prvý obraz {} ms · {}",
            obrazovka_po.as_millis(),
            start.elapsed().as_millis(),
            o.otvorenie
        ),
        None => println!(
            "TV štart Domova: obrazovka {} ms, prvý obraz {} ms · {}",
            obrazovka_po.as_millis(),
            start.elapsed().as_millis(),
            o.otvorenie
        ),
    }
    // H65: po prvom obraze Domova a 5 s pokoja raz z karty do RAM plagáty úvodu S3 (a ďalších obrazoviek)
    // a najnovšie použité – prvé otvorenie S3 bez čakania na kartu
    crate::plagaty::po_starte_domova();
    // A 3. 12. 2026: po štarte raz skúsi spojenie so serverom S3 (uložená, inak posledná neoverená adresa) – dôvod
    // chyby ide do záznamu bez adresy servera; vlastník nemusí nič stláčať ani mať zapojený televízor
    let tx_dlazdica = odosli.clone();
    let _ = std::thread::Builder::new().name("s3-skuska".into()).spawn(move || {
        let Some(disk) = crate::s3::disk_karty() else { return };
        let Ok(miesto) = crate::s3::OddielKarty::spustacieho_disku(&disk) else { return };
        crate::karta_pripojenie::pockaj_na_kartu(&miesto); // H489: prihlásenie S3 nie je „nič“, keď je karta zaneprázdnená
        // C 35cf3f7: voľba ľavého menu (ikony / ikony s názvami) – spoločná pre S3, IPTV a doplnky
        crate::s3::nacitaj_lave_menu(&miesto);
        // vlastník 6. 12.: meno a ikona dlaždice servera médií z karty (S3/APLIKACIA.TXT, S3/IKONA.PNG) – do
        // záznamu len či sú
        if let Ok(k) = crate::s3::dlazdica_z_karty(&miesto)
            && (k.meno.is_some() || k.ikona.is_some())
        {
            println!("TV S3: dlaždica z karty – meno {}, ikona {}", k.meno.is_some(), k.ikona.is_some());
            let _ = tx_dlazdica.send(Vstup::S3(crate::s3::SpravaS3::Dlazdica(k)));
        }
        let vytvor: crate::s3::VytvorKlienta = Box::new(crate::s3::klient_siete);
        if let Some(r) = crate::s3::skuska_spojenia(&miesto, &vytvor) {
            println!("TV {r}");
        }
        // H71: vlákno S3 hneď (spí na kanáli – hlavná slučka si ho prevezme) a po 5 s pokoja predohrev: domov
        // S3 z karty do RAM, zo servera v chlade – prvé kliknutie na Server médií bez čakania. H153: len cez register
        // procesu – keď vlastník otvoril S3 skôr, jeho vlákno dostane predohrev (nové sa nespustí – dve vlákna S3
        // by obnovili ten istý obnovovací token naraz)
        let spustene = jedine_vlakno_s3(&VLAKNO_S3, crate::s3::vlakno_zije, || {
            vlakno_s3_na(miesto, &tx_dlazdica).map_err(|e| format!("vlákno: {e}"))
        });
        let predohrev = match spustene {
            Ok((t, nove)) => {
                if !nove {
                    println!(
                        "TV S3: skúška spojenia – vlákno S3 už beží (otvorené skôr), predohrev dostane ono"
                    );
                }
                t
            }
            Err(e) => return println!("TV S3: {e}"),
        };
        loop {
            let pokoj = crate::plagaty::pokoj().unwrap_or(crate::plagaty::ROZOHRIATIE_PO);
            if pokoj >= crate::plagaty::ROZOHRIATIE_PO {
                break;
            }
            std::thread::sleep(crate::plagaty::ROZOHRIATIE_PO - pokoj);
        }
        let _ = predohrev.send(crate::s3::PrikazS3::Predohrev);
    });
    let mut minuta = d.udaje().cas;
    // A14: okno výberu miesta pre Počasie (kraj → obec z miestneho zoznamu) – miesto do záznamu ani von nejde
    // (súkromie); služba počasia až po zadaní miesta v okne. Pri prvom spustení (nič uložené) sa otvorí samo.
    let mut okno: Option<orchidea_tv::pocasie::OknoPocasia> = None;
    // H337: okno sa otvorilo samo (nič uložené) – miesto domácnosti zo zberača ho zavrie; otvorené používateľom nie
    let mut okno_samo = prve_spustenie;
    if prve_spustenie {
        // fronta C bod 2: najprv sprievodca prvým štartom (písmo, okraje TV, ovládač), potom okno výberu miesta
        okno = Some(fronta_c::prvy_start((&mut o, &mut d, &v, &mut st), &mut volby, (vstup, odosli)));
    }
    // A8 (4. 12. 2026): stav obrazu Domova – zhasína ho správca systému (nečinnosť) alebo tlačidlo Vypnúť; H70: stav
    // drží obrazovka (`o.obraz()`) – aj obrazovky nad Domovom (IPTV, Doplnky, Nastavenia) ho menia na tom istom mieste
    // obraz zhasol tlačidlom Vypnúť – po prebudení zameranie na predvolený prvok
    let mut po_vypnuti = false;
    // H42: správa vybratá spolu s plagátmi S3 – spracuje sa hneď po ich kreslení
    let mut navyse: Option<Vstup> = None;
    // skúška 6. 12.: odložené plagáty S3 (počet prenosov obrazovky pri poslednom), čas klávesu a kreslenia plagátov
    let mut s3_plagaty: Option<u64> = None;
    let mut posledny_vstup = std::time::Instant::now();
    let mut kreslenie_plagatov = std::time::Instant::now();
    // H96: menu bez OK v S3 – termín náhľadu (po klávese), kláves od posledného spýtania relácie, čakanie skončilo
    // časovačom
    let mut pokoj_s3 = PokojMenu::default();
    let mut kluc_s3 = false;
    let mut po_casovaci = false;
    // H89: šetrič – rodinný album (vlákno albumu sa spustí pri prvom šetriči); čo vie správca systému
    let mut album: Option<AlbumDomova> = None;
    // H216: služby obrázkových šetričov (album, filmy S3) a striedanie
    let mut sluzby_setrica = SluzbySetrica::default();
    // H94: šetrič „Nočná orchidea“ (C `kreslenie::setric`)
    let mut nocna: Option<NocnaOrchideaDomova> = None;
    // H236: výstup HDMI – čakanie na pripojenie po odpojení; vstup `Hdmi` vznikol z klávesu (kláves je v `navyse`)
    let mut hdmi = SledovanieHdmi::default();
    let mut hdmi_z_klavesu = false;
    // H236: kláves vrátený do `navyse` po zistení výstupu – už sa znova nezisťuje (inak dokola bez televízora)
    let mut kluc_po_hdmi = false;
    // H240: sťahovanie fotiek šetriča (vlákno sa spustí pri prvej žiadosti v pokoji)
    let mut fotky: Option<crate::setric_fotky_commons::SluzbaFotiek> = None;
    // H335: posledný pokyn službe fotiek (čas a balíky)
    let mut fotky_pokyn_cas: Option<(std::time::Instant, Vec<String>)> = None;
    // H386: obraz u používateľa a kľúč zberača (zo SKLENIK.TXT) – ako sa plnia balíky šetriča
    let rezim_fotiek = crate::setric_fotky_commons::RezimFotiek::z_nastavenia(&nastavenie);
    // H340: „Spustiť server médií hneď po štarte“ (Nastavenia, predvolene vypnuté) – S3 ako po OK na jeho dlaždici
    // (zameraná je od štartu Domova), raz za beh krabičky
    if s3_po_starte_raz(
        volby.ulozene.s3_po_starte == Some(true),
        po_hybride || po_merani,
        okno.is_some(),
        Path::new(ZNACKA_S3_PO_STARTE),
    ) {
        println!("TV S3: otvorené hneď po štarte (voľba Nastavení – H340)");
        otvor_s3(false, None, odosli, &mut s3_vlakno, &mut s3, &mut o, &mut d, &v, st);
    }
    let mut fc =
        fronta_c::na_starte(prve_spustenie, s3.is_none() && okno.is_none(), &mut volby, &mut o, &d, &v);
    loop {
        // H394: chýbajúce plagáty radov Kinovne – každý raz (z RAM hneď, ostatné služba plagátov cez vlákno S3); pri
        // udalosti Domova, bez časovača. Domov na obrazovke dostane len prekreslené plagáty.
        if s3.is_none()
            && okno.is_none()
            && let Some(oblast) = plagaty_kinovne(&mut d, &mut s3_vlakno, o.mierka)
            && o.obraz() == StavObrazu::Zapnuty
            && !o.setric
        {
            o.kresli_oblast(&d, &v, oblast);
        }
        // H89, H94: správca systému zhasína podľa šetriča (album aj Nočná orchidea po „Zapnúť po“, inak `zhasni=`
        // alebo predvolené – `setric_po_min`) – riadok pri štarte a pri zmene; H173: na každej obrazovke (aj nad S3
        // a oknom Počasia – predtým `SETRIC 0`)
        let setric_po = ohlas_setric();
        // H216: striedanie pri dlhom intervale – nové obdobie; H219: pred krokom šetriča (inak starý šetrič na
        // hranici ešte pýta obrázok nového obdobia – dekódovanie naprázdno a jeho fotka v novom šetriči)
        prestriedaj(&mut album, &mut nocna, &mut sluzby_setrica, &mut o, st, &mut d, &v, &pocasie);
        // H89: šetrič album – ďalšia fotka, snímok prelínania, hodiny
        if let Some(a) = album.as_mut() {
            a.krok(&mut o, &v, sluzby_setrica.beziaca());
        }
        // H94: šetrič Nočná orchidea – nová minúta (hodiny a posun proti vypáleniu), inak nič
        if let Some(n) = nocna.as_mut() {
            krok_nocnej(n, &mut o, &mut d, &v, &pocasie);
        }
        // H335: pokyn službe fotiek šetriča – kopírovanie zo zberača aj počas šetriča, zo zdroja v Domove; H386
        // v obraze u používateľa zo zdroja aj počas šetriča a pri zhasnutom obraze
        fotky_pokyn(
            &mut fotky,
            &mut fotky_pokyn_cas,
            o.obraz() == StavObrazu::Zapnuty && album.is_none() && nocna.is_none(),
            rezim_fotiek,
        );
        // hodiny raz za minútu (Domov nemá vlastný časovač – chladný systém); pri zhasnutom obraze nič – po
        // prebudení sa prekreslí celý Domov s čerstvými hodinami
        if o.obraz() == StavObrazu::Zapnuty {
            let (datum, cas) = miestny_cas(teraz_unix_ms().div_euclid(1000));
            if cas != minuta {
                minuta = cas;
                // H174, H201: o polnoci hranice obdobia (1. adventná nedeľa, 8. 1., rovnodennosti, sviatky) a po
                // čase zo siete iná téma – len nad Domovom (S3 a okno Počasia ju dostanú po návrate); Domov sa
                // potom nakreslí celý
                let nova_tema =
                    (s3.is_none() && okno.is_none()).then(|| prepni_temu(&mut v, volby.vzhlad())).flatten();
                // H208: nová stupnica (okraje TV z telefónu alebo PC – `/api/nastavenia`; d11 kontroly H211: len nad
                // Domovom, zmena počas S3 alebo IPTV platí po návrate na Domov) – Domov celý
                let nove_okraje = (s3.is_none() && okno.is_none())
                    .then(|| o.stupnica(volby.velkost()))
                    .filter(|nova| *nova != st)
                    .map(|nova| {
                        st = nova;
                        d.udalost(Udalost::Obrazovka(st));
                        format!(
                            "TV obrazovka: nová stupnica pri minúte – okraje TV {}×{} bodov",
                            st.okraje.x, st.okraje.y
                        )
                    });
                let nova_tema = match (nova_tema, nove_okraje) {
                    (Some(a), Some(b)) => Some(format!("{a}\n{b}")),
                    (a, b) => a.or(b),
                };
                // H483: pozadia šetriča Filmy z TMDB len pri `setric_pozadia_sama=ano` (z Kinovne nikdy); H485:
                // zo zberača v domácej sieti
                pozadia_v_pokoji();
                let zmena = d.udalost(Udalost::Minuta(cas, datum));
                let zmena = match nova_tema {
                    Some(r) => {
                        println!("{r}");
                        Akcia::Prekresli(orchidea_tv::navigacia::Obdlznik::novy(0.0, 0.0, 1920.0, 1080.0))
                    }
                    None => zmena,
                };
                // H27: Domov pod oknom Počasia sa zmenil – podklad okna pri ďalšom klávese znova
                o.podklad_pocasia = None;
                if let Some(r) = s3.as_mut() {
                    // R434: odpočet kódu párovania; Domov TV je pod obrazovkou S3 – nekreslí sa
                    let krok = r.minuta(crate::s3::teraz_ms());
                    vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &mut d, &v);
                } else if okno.is_none() {
                    // pod oknom Počasia je Domov za clonou (nie na čítanie) – hodiny sa prekreslia po zatvorení
                    // okna (predtým minúta prekreslila Domov cez otvorené okno); H27: len oblasť hodín
                    match zmena {
                        Akcia::Nic => {}
                        Akcia::Prekresli(oblast) => o.kresli_oblast(&d, &v, oblast),
                        _ => o.kresli(&d, &v),
                    }
                }
            }
        }
        // H96: menu bez OK – po klávese termín náhľadu z relácie S3 (ďalší kláves ho posunie alebo zruší); po pokoji
        // náhľad zameranej časti ľavého menu
        if std::mem::take(&mut kluc_s3) {
            pokoj_s3.po_klavese(std::time::Instant::now(), s3.as_ref().and_then(|r| r.potrebny_pokoj()));
        }
        if o.obraz() == StavObrazu::Zapnuty
            && let Some(t) = pokoj_s3.nahlad(std::time::Instant::now(), po_casovaci)
            && let Some(r) = s3.as_mut()
            && r.potrebny_pokoj().is_some()
        {
            let krok = r.pokoj();
            let n = o.prenosov;
            vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &mut d, &v);
            println!("{}", riadok_nahladu("S3", t, o.prenosov != n));
        }
        // A8 (4. 12. 2026): spánok do najbližšej celej minúty, tlačidla alebo správy; pri zhasnutom obraze bez
        // časovača (prebudí ho tlačidlo alebo správca systému)
        fc.po_kroku(&mut o, &d, &v); // fronta C: okno a panel znova navrch po prekreslení (pred spánkom)
        let prijate = if let Some(x) = z_odlozenych(&mut navyse) {
            Ok(x)
        } else if let Some(cakaj) = cakanie_setrica(album.as_ref(), nocna.is_some()) {
            // H89, H94: šetrič – album do ďalšej fotky, snímku prelínania alebo minúty hodín, Nočná orchidea do
            // ďalšej celej minúty (hodiny a posun proti vypáleniu)
            prijmi_do(vstup, cakaj)
        } else if o.obraz() == StavObrazu::Zapnuty {
            // R440: čakajúce hľadanie S3 (pauza v písaní) skráti spánok
            let mut cakaj = do_dalsej_minuty(teraz_unix_ms());
            if let Some(t) = s3.as_ref().and_then(|r| r.najblizsi_termin()) {
                cakaj = cakaj.min(t.saturating_duration_since(std::time::Instant::now()));
            }
            if s3_plagaty.is_some() {
                let t = termin_plagatov(posledny_vstup, kreslenie_plagatov);
                cakaj = cakaj.min(t.saturating_duration_since(std::time::Instant::now()));
            }
            // H96: náhľad menu po pokoji
            cakaj = pokoj_s3.cakaj(cakaj, std::time::Instant::now());
            cakaj = fc.cakaj(cakaj); // fronta C: sekundy upozornenia, skrytie hlasitosti
            prijmi_do(vstup, cakaj)
        } else {
            prijmi(vstup).map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        };
        po_casovaci = matches!(prijate, Err(mpsc::RecvTimeoutError::Timeout));
        // H236: Domov čaká na pripojenie HDMI (po „výstup odpojený“) – kláves alebo `OBRAZ zapnuty` najprv zistí výstup
        // znova (keby sa udalosť pri pripojení stratila); samotný kláves sa spracuje hneď potom (`navyse`)
        let po_hdmi = std::mem::take(&mut kluc_po_hdmi);
        let prijate = match prijate {
            Ok(x @ (Vstup::Tlacidlo(_) | Vstup::Klaves(..) | Vstup::Obraz(StavObrazu::Zapnuty)))
                if hdmi.caka() && navyse.is_none() && !po_hdmi =>
            {
                navyse = Some(x);
                hdmi_z_klavesu = true;
                Ok(Vstup::Hdmi)
            }
            x => x,
        };
        // A8: tlačidlo pri zhasnutom obraze Domov len prebudí – nevykoná sa (OK na „Vypnúť“ by inak vyplo znova);
        // H70: akýkoľvek kláves, aj nad S3 a v okne Počasia; `OBRAZ zapnuty` od správcu systému rovnako
        match o.krok_obrazu(&prijate) {
            KrokObrazu::Spracuj => {}
            KrokObrazu::Nic => continue,
            KrokObrazu::Prebud => {
                let klaves = matches!(prijate, Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(..)));
                let titul_setrica = titul_setrica(album.as_ref(), &prijate, s3.is_none() && okno.is_none()); // H466
                // H89, H94: šetrič (album, Nočná orchidea) končí – kláves sa nevykoná (H70), Domov sa nakreslí celý
                skonci_setric(
                    &mut album,
                    &mut nocna,
                    &mut sluzby_setrica,
                    &mut o,
                    if klaves { "kláves – nevykonal sa" } else { "obraz zapnutý správcom systému" },
                );
                // H174, H201 (D1 kontroly H183): po šetriči alebo zhasnutí (napr. cez polnoc hranice obdobia)
                // najprv téma
                if let Some(r) = prepni_temu(&mut v, volby.vzhlad()) {
                    println!("{r}");
                }
                // H236: po šetriči a zhasnutom obraze zameranie na dlaždicu S3 (aj pod S3 a oknom Počasia – platí po
                // ich zatvorení)
                zamer_s3(&mut d);
                minuta = prebud(
                    &mut o,
                    &mut d,
                    &v,
                    okno.as_ref(),
                    &mut s3,
                    s3_vlakno.as_ref(),
                    &pocasie,
                    std::mem::take(&mut po_vypnuti),
                    klaves,
                );
                otvor_titul_setrica(titul_setrica, odosli, &mut s3_vlakno, &mut s3, &mut o, &mut d, &v, st);
                continue;
            }
            k @ (KrokObrazu::Zhasni(_) | KrokObrazu::Setric) => {
                // H96: náhľad menu po zhasnutí nie
                pokoj_s3.zrus();
                // H89, H94: šetrič namiesto čierneho obrazu – rodinný album alebo Nočná orchidea; H173: aj nad S3
                // a oknom Počasia (prebudenie ich nakreslí – `prebud`); bežiaci šetrič tu nie je (`OBRAZ setric` pri
                // ňom = `KrokObrazu::Nic`); H101: šetrič len pri `OBRAZ setric`; `OBRAZ cierny` (R164 – horúca
                // pamäť) bežiaci šetrič ukončí
                let n = nt::setric();
                let Some(z) = zhasnutie_domova(k, n.druh, setric_po, true) else {
                    continue;
                };
                if z == Zhasnutie::Setric {
                    // H191: jeden spúšťač s obrazovkami s vlastnou slučkou (`setric_nad_relaciou`); služba albumu sa
                    // spustí pri prvom albume a ostáva (bez karty alebo vlákna Nočná orchidea)
                    let preco = format!(
                        "po {setric_po} min nečinnosti – {}",
                        zdroj_po_min(nt::setric_ulozeny(), nastavenie.zhasni_min)
                    );
                    (album, nocna) =
                        spusti_setric(n, &mut o, st, &mut d, &v, &pocasie, &mut sluzby_setrica, &preco);
                    continue;
                }
                // vypnutý obraz (nečinnosť, televízor zaspal) – šetrič končí; H101: aj čierny (`OBRAZ cierny` –
                // ochrana pamäte R164) – rovina zhasne, pamäť sa nečíta
                let Zhasnutie::Obraz(s) = z else { continue };
                let preco = if s == StavObrazu::Cierny { "čierny obraz" } else { "vypnutý obraz" };
                skonci_setric(&mut album, &mut nocna, &mut sluzby_setrica, &mut o, preco);
                if o.stav(s) {
                    println!("TV obraz: {}", if s == StavObrazu::Cierny { "čierny" } else { "vypnutý" });
                }
                continue;
            }
        }
        if matches!(prijate, Ok(Vstup::Tlacidlo(_) | Vstup::Klaves(..))) {
            posledny_vstup = std::time::Instant::now();
            kluc_s3 = true;
        }
        let prijate = fc.filtruj_kluc(prijate, (&mut o, &d, &mut v), (&mut okno, &mut okno_samo));
        let prijate = match prijate {
            // R436: pri písaní adresy servera je kláves znak, inak bežné tlačidlo
            Ok(Vstup::Klaves(kod, m)) => match s3.as_mut() {
                // H70: aj tlačidlá ovládača IR (Späť `KEY_BACK`, OK, číslice) – `klavesy_pri_pisani`
                Some(r) if r.pise_text() => {
                    for k in klavesy_pri_pisani(&mut znaky, kod, m, std::time::Instant::now()) {
                        let Some(r) = s3.as_mut() else { break };
                        let krok = r.kluc(k);
                        vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &mut d, &v);
                    }
                    continue;
                }
                _ => match ovladac::z_klavesu(kod) {
                    Some(t) => Ok(Vstup::Tlacidlo(t)),
                    // H41: písmeno mimo písania – skok na písmeno v zoznamoch S3 a v okne Počasia (`tv::zoznam`)
                    None => {
                        if let Some(k) = pismeno_klavesu(kod) {
                            if let Some(r) = s3.as_mut() {
                                let krok = r.kluc(k);
                                vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &mut d, &v);
                            } else if let Some(w) = okno.as_mut()
                                && w.kluc(k) == orchidea_tv::pocasie::VysledokOkna::Prekresli
                            {
                                o.kresli_pocasie_kluc(&d, &v, w);
                            }
                        }
                        continue;
                    }
                },
            },
            // R436: číslica ovládača pri písaní adresy – ako v SMS
            Ok(Vstup::Tlacidlo(Tlacidlo::Cislo(c))) if s3.as_ref().is_some_and(|r| r.pise_text()) => {
                for k in znaky.cislica(c, std::time::Instant::now()) {
                    if let Some(r) = s3.as_mut() {
                        let krok = r.kluc(k);
                        vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &mut d, &v);
                    }
                }
                continue;
            }
            // R440: mimo písania číslica v zoznamoch S3 (skok na písmeno ako na klávesnici telefónu)
            Ok(Vstup::Tlacidlo(Tlacidlo::Cislo(c))) if s3.is_some() => {
                if let Some(r) = s3.as_mut() {
                    let krok = r.kluc(orchidea_tv::Kluc::Cislica(c));
                    vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &mut d, &v);
                }
                continue;
            }
            x => x,
        };
        match prijate {
            // A8 (4. 12. 2026): správca systému zhasína a rozsvecuje obraz ako stavovú obrazovku – vybavené vyššie
            // (H70 – `krok_obrazu`)
            Ok(Vstup::Obraz(_) | Vstup::Setric) => {}
            Ok(Vstup::FrontaC(c)) => fc.sprava(c, &mut o, &v, d.stupnica()), // hlasitosť, časovač vypnutia
            // A14 (4. 12. 2026): nové počasie – Domov sa prekreslí len pri zmene, pri zapnutom obraze a keď je navrchu
            // (pod oknom Počasia ani pod S3 nie je počasie vidieť – nakreslí sa po zatvorení)
            Ok(Vstup::Pocasie(p)) => {
                // bez údajov (napr. nové miesto) ostane obec ako „čaká“
                let p = match (p, &pocasie) {
                    (Some(u), _) => PocasieDomova::Udaje(u),
                    (None, PocasieDomova::Udaje(u)) => PocasieDomova::Caka(u.obec.clone()),
                    (None, ine) => ine.clone(),
                };
                if p != pocasie {
                    pocasie = p;
                    let zmena = d.udalost(Udalost::Udaje(Box::new(udaje(pocasie.clone())))) != Akcia::Nic;
                    o.podklad_pocasia = None;
                    if zmena && o.obraz() == StavObrazu::Zapnuty && s3.is_none() && okno.is_none() {
                        kresli_domov_s_temou(&mut o, &d, &mut v);
                    }
                }
            }
            Ok(Vstup::KartaVolna) => {
                let volno = s3.is_none() && okno.is_none() && o.obraz() == StavObrazu::Zapnuty && !o.setric;
                karta_znova::karta_volna(&mut volby, (&mut o, &mut d, &mut v, &mut st), &pocasie, volno);
            }
            // H337: miesto domácnosti zo zberača – vlákno počasia ho uloží na kartu (so značkou) a hneď sa pýta; Domov
            // ukáže obec ako „čaká“; okno výberu, ktoré sa otvorilo samo, sa zavrie (miesto je zadané)
            Ok(Vstup::PocasieDomacnosti(m, odtlacok)) => {
                let Some(t) = pocasie_vlakno.as_ref() else { continue };
                pocasie = PocasieDomova::Caka(m.obec.clone());
                let _ = t.send(PrikazPocasia::Domacnost(m, odtlacok));
                let zmena = d.udalost(Udalost::Udaje(Box::new(udaje(pocasie.clone())))) != Akcia::Nic;
                o.podklad_pocasia = None;
                let zavri = okno.is_some() && std::mem::take(&mut okno_samo);
                if zavri {
                    println!("TV počasie: okno výberu zatvorené – miesto domácnosti zo zberača");
                    okno = None;
                    o.zavri_pocasie();
                    // H236: návrat z okna Počasia – zameranie na dlaždicu S3
                    zamer_s3(&mut d);
                }
                if (zmena || zavri) && o.obraz() == StavObrazu::Zapnuty && s3.is_none() && okno.is_none() {
                    kresli_domov_s_temou(&mut o, &d, &mut v);
                }
            }
            // H37: meno a ikona aplikácie hybridu z balíka – Domov sa prekreslí, keď je navrchu (dlaždica sa môže
            // aj objaviť alebo zmiznúť – nové údaje, potom meno a ikona ako pri dlaždici servera médií)
            // H68: neskorá správa obrazovky API tokenov (obrazovka je už zatvorená) – nič; H453: aj výsledok kontroly
            Ok(Vstup::Api(_) | Vstup::Aktualizacia(_)) => {}
            // H89: fotka šetriča album; H94: bez fotky na karte šetrič Nočná orchidea (H191: to isté miesto ako
            // šetrič nad reláciami – `sprava_albumu`)
            Ok(Vstup::Album(sprava)) => sprava_albumu(
                sprava,
                &mut album,
                &mut nocna,
                &mut sluzby_setrica,
                &mut o,
                st,
                &mut d,
                &v,
                &pocasie,
            ),
            Ok(Vstup::AplikaciaHybridu(a)) => {
                *APLIKACIA_HYBRIDU.lock().unwrap_or_else(|e| e.into_inner()) = a;
                let _ = d.udalost(Udalost::Udaje(Box::new(udaje(pocasie.clone()))));
                let _ = nastav_dlazdicu_hybridu(&mut d);
                o.podklad_pocasia = None;
                if o.obraz() == StavObrazu::Zapnuty && s3.is_none() && okno.is_none() {
                    kresli_domov_s_temou(&mut o, &d, &mut v);
                }
            }
            // vlastník 6. 12.: vlastné meno a ikona dlaždice servera médií (z karty) – Domov ich nakreslí hneď
            // H162: zberač (`_domov` na PC) má prednosť po poliach
            Ok(Vstup::S3(crate::s3::SpravaS3::Dlazdica(k))) => {
                *KARTA_S3.lock().unwrap_or_else(|e| e.into_inner()) = Some(k);
                let _ = nastav_dlazdicu_s3(&mut d);
                if s3.is_none() && okno.is_none() {
                    kresli_domov_s_temou(&mut o, &d, &mut v);
                }
            }
            // H225 (skúška 11. 12. na 02: kábel HDMI z umelého monitora na TV počas behu – obrovské ikony, pomohol
            // až reštart): iný televízor – obrazovka znova (EDID, režim, stupnica a okraje H208), Domov alebo S3
            // a okno Počasia prekreslené; šetrič končí; bez reštartu a bez časovača (len udalosť jadra)
            Ok(Vstup::Hdmi) => {
                let (krok, pokusov) = o.krok_hdmi(&mut hdmi);
                // H236: kláves počas čakania na pripojenie najprv zistil výstup – pri novom televízore len prebudí
                // (obrazovka je nová a zapnutá – OK by inak spustil, čo je zamerané), inak sa spracuje
                let z_klavesu = std::mem::take(&mut hdmi_z_klavesu);
                if z_klavesu
                    && krok == KrokHdmi::Znova
                    && matches!(navyse, Some(Vstup::Tlacidlo(_) | Vstup::Klaves(..)))
                {
                    navyse = None;
                }
                kluc_po_hdmi = z_klavesu && navyse.is_some();
                if let Some(r) = riadok_hdmi_znova(krok, pokusov, z_klavesu) {
                    println!("{r}");
                }
                if krok == KrokHdmi::Znova {
                    skonci_setric(&mut album, &mut nocna, &mut sluzby_setrica, &mut o, "zmena HDMI");
                    pokoj_s3.zrus();
                    drop(o);
                    o = Obrazovka::otvor_pre("hotplug")?;
                }
                // aj ten istý televízor, ak stupnica Domova nesedí (obrazovka otvorená znova po filme s iným TV)
                let nova = o.stupnica(volby.velkost());
                if krok == KrokHdmi::Znova || (krok == KrokHdmi::TenIsty && nova != st) {
                    skonci_setric(&mut album, &mut nocna, &mut sluzby_setrica, &mut o, "zmena HDMI");
                    st = nova;
                    d.udalost(Udalost::Obrazovka(st));
                    o.podklad_pocasia = None;
                    minuta = prebud(
                        &mut o,
                        &mut d,
                        &v,
                        okno.as_ref(),
                        &mut s3,
                        s3_vlakno.as_ref(),
                        &pocasie,
                        false,
                        false,
                    );
                    println!(
                        "TV obrazovka: HDMI – nová stupnica (okraje TV {}×{} bodov) bez reštartu",
                        st.okraje.x, st.okraje.y
                    );
                } else if z_klavesu {
                    // H236: riadok už bol (`riadok_hdmi_znova`) – pri každom klávese bez televízora nie znova
                } else if krok == KrokHdmi::Odpojeny {
                    println!("TV obrazovka: HDMI – výstup odpojený (čaká sa na pripojenie)");
                } else {
                    println!("TV obrazovka: HDMI – ten istý televízor (EDID bez zmeny)");
                }
            }
            // H318: otázka správcu systému (klon karty) – panel nad Domovom, kým ho KLÍČ nezavrie; zavretie
            // otázky, ktorá sa neukazuje, nič
            Ok(Vstup::Otazka(r)) => {
                if let Some(crate::otazka::RiadokOtazky::Otazka(q)) = crate::otazka::z_riadku(&r) {
                    let mut ine = Vec::new();
                    // H364: odpoveď na otázku hlásení chýb uloží Domov na kartu (slot nastavení ako Nastavenia) skôr,
                    // než riadok `ODPOVED` dostane správca systému; Späť nič neuloží
                    let mut uloz_volbu = |q: &crate::otazka::PrijataOtazka, slovo: &str| {
                        if let Some(b) = crate::hlasenia_von::volba_suhlasu(&q.druh, slovo) {
                            volby.ulozene.hlasenia_von = Some(b);
                            println!(
                                "TV otázka: hlásenia chýb {} – voľba na krabičke (H364)",
                                nt::kod_ano_nie(b)
                            );
                            volby.uloz();
                        }
                    };
                    if otazka::relacia_otazky(&mut o, st, vstup, &v, q, &mut ine, &mut uloz_volbu) {
                        return Ok(());
                    }
                    kresli_domov_s_temou(&mut o, &d, &mut v);
                    for x in ine {
                        let _ = odosli.send(x);
                    }
                }
            }
            // H162: meno a ikona dlaždíc S2 a S3 zo zberača – pri zmene počas behu sa dlaždice prekreslia bez reštartu
            // (ikona sa dekóduje raz v `nastav_dlazdicu`); S2 len keď je jej dlaždica (hybrid a balík na karte, H242 aj
            // S2 nastavené v `_domov/S2`)
            Ok(Vstup::DomovZberaca(n)) => {
                let nove = n.dlazdice;
                // H242: dlaždica S2 aj bez hybridu na karte, keď je S2 nastavené v `_domov/S2`
                let zmena_s2 = dlazdica_s2::nastav(dlazdica_s2::nastavene(nove.as_ref()));
                if zmena_s2 {
                    let _ = d.udalost(Udalost::Udaje(Box::new(udaje(pocasie.clone()))));
                }
                let zmena = {
                    let mut z = DLAZDICE_ZBERACA.lock().unwrap_or_else(|e| e.into_inner());
                    let zmena = *z != nove;
                    *z = nove;
                    zmena
                };
                if zmena {
                    let _ = nastav_dlazdicu_s3(&mut d);
                    if dlazdica_s2::je_dlazdica() {
                        let _ = nastav_dlazdicu_hybridu(&mut d);
                    }
                }
                // H250: aj keď sa zmenila len dlaždica S2 (Domov po hybride so starým `/run/sklenik/domov-s2` a prázdny
                // balík – dlaždice zberača bez zmeny), inak by obraz ostal so starým rozložením
                if (zmena || zmena_s2) && o.obraz() == StavObrazu::Zapnuty && s3.is_none() && okno.is_none() {
                    kresli_domov_s_temou(&mut o, &d, &mut v);
                }
            }
            Ok(Vstup::S3(sprava)) => {
                // H71: bez relácie (predohrev domova S3 na pozadí) – len riadky do záznamu
                if s3.is_none()
                    && let crate::s3::SpravaS3::Zaznam(z) = &sprava
                {
                    println!("TV {z}");
                }
                // H394: bez relácie – plagát pre rad Kinovne na Domove (len plagát na obrazovke sa prekreslí), alebo
                // vlákno S3 zmenilo pamäť domova (predohrev z karty, obnova zo servera, domov po filme) – rady znova
                // (zmena = celý Domov)
                if s3.is_none() {
                    let domov_viditelny = okno.is_none() && o.obraz() == StavObrazu::Zapnuty && !o.setric;
                    match sprava {
                        crate::s3::SpravaS3::Obrazok(ref id, ref p) => {
                            // aj ďalšie čakajúce plagáty naraz – jedno kreslenie zjednotenej oblasti (H42)
                            let mut oblast = match d.nastav_plagat(id, p.clone()) {
                                Akcia::Prekresli(o) => Some(o),
                                _ => None,
                            };
                            let (dalsie, ina) = dalsie_plagaty(vstup, je_plagat_s3);
                            navyse = ina;
                            for x in dalsie {
                                if let Vstup::S3(crate::s3::SpravaS3::Obrazok(id, p)) = x
                                    && let Akcia::Prekresli(o) = d.nastav_plagat(&id, p)
                                {
                                    oblast = Some(oblast.map_or(o, |a| zjednot(a, o)));
                                }
                            }
                            if let Some(oblast) = oblast.filter(|_| domov_viditelny) {
                                o.kresli_oblast(&d, &v, oblast);
                            }
                        }
                        _ => {
                            if obnov_kinovnu(&mut d) != Akcia::Nic && domov_viditelny {
                                kresli_domov_s_temou(&mut o, &d, &mut v);
                            }
                        }
                    }
                }
                if let Some(r) = s3.as_mut() {
                    let plagat = matches!(sprava, crate::s3::SpravaS3::Obrazok(..));
                    let mut krok = r.sprava(sprava);
                    // H42: plagát – aj ďalšie čakajúce naraz do relácie (jeden krok)
                    if plagat {
                        let (dalsie, ina) = dalsie_plagaty(vstup, je_plagat_s3);
                        navyse = ina;
                        for x in dalsie {
                            if let Vstup::S3(s) = x {
                                krok.pridaj(r.sprava(s));
                            }
                        }
                    }
                    // H72: plagáty domova a knižnice menia len svoje karty – výrezy hneď (na x86 karta 0,7 ms proti
                    // 30 ms celého kreslenia; 02 celé 150–210 ms). Celé kreslenie len keď výrez nejde (menu, Domov TV
                    // na obraze) alebo keď už čaká odložené celé – potom ako doteraz (odklad nižšie)
                    if plagat && let crate::s3::KrokS3::KresliOblast { casti } = &krok.krok {
                        let vyrezy = if s3_plagaty.is_none() && !o.domov_na_obrazovke {
                            r.kresli_casti(&v, casti)
                        } else {
                            None
                        };
                        match vyrezy {
                            Some(c) => {
                                o.meno = "S3, plagáty";
                                for (c, p) in &c {
                                    let x0 = (c.x * o.mierka).round().max(0.0) as usize;
                                    let y0 = (c.y * o.mierka).round().max(0.0) as usize;
                                    o.prenes_body(p, x0, y0);
                                }
                                krok.krok = crate::s3::KrokS3::Nic;
                            }
                            None => krok.krok = crate::s3::KrokS3::Kresli,
                        }
                    }
                    // skúška 6. 12.: plagát – kreslenie odložiť (kláves má prednosť), najčastejšie raz za 800 ms
                    if plagat && matches!(krok.krok, crate::s3::KrokS3::Kresli) {
                        let teraz = std::time::Instant::now();
                        if teraz >= termin_plagatov(posledny_vstup, kreslenie_plagatov) {
                            kreslenie_plagatov = teraz;
                            s3_plagaty = None;
                        } else {
                            krok.krok = crate::s3::KrokS3::Nic;
                            s3_plagaty = Some(o.prenosov);
                        }
                    }
                    // R437: film zo servera – obrazovku uvoľniť, prehrávač, potom detail späť
                    if let Some(uloha) = vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &mut d, &v) {
                        drop(o);
                        // A8 (4. 12. 2026): film = činnosť pre správcu systému (nezhasína obraz ani televízor)
                        println!("PREHRAVANIE 1");
                        let mut ine = Vec::new();
                        let mut uloha = uloha;
                        let mut odlozene = Vec::new();
                        let mut titulky = Vec::new();
                        let mut ten_isty = false;
                        // H222: diely za sebou bez klávesu (Seriály: Inteligentne – po 5 otázka „Pozeráš ešte?“);
                        // len v RAM – nový film či seriál z detailu začína od nuly
                        let mut pocitadlo = orchidea_tv::s3::PocitadloDielov::default();
                        let koniec_vstupu = loop {
                            uloha.pozeras_este = uloha.dalsi_diel
                                && uloha.dalsi_automaticky
                                && pocitadlo.otazka(crate::s3::volby_s3_procesu().serialy());
                            if uloha.pozeras_este {
                                println!(
                                    "TV S3: {}. diel za sebou bez klávesu – na konci otázka „Pozeráš ešte?“",
                                    pocitadlo.dielov() + 1
                                );
                            }
                            let (k, mut odl, dalsia, klaves, _) = prehraj_s3(
                                &uloha,
                                vstup,
                                odosli,
                                s3_vlakno.as_ref(),
                                &mut ine,
                                &mut titulky,
                                ten_isty,
                            );
                            odlozene.append(&mut odl);
                            match dalsia {
                                // R439: ďalší diel – nový proces prehrávača (H70: nie po tlačidle Domov)
                                Some(u) if !k && !DOMOV_POCAS_FILMU.load(Ordering::Relaxed) => {
                                    // H168: aj zmena stopy (HLS, iný kodek zvuku) a nový plán strážcu posunu
                                    ten_isty = ten_isty_film(&uloha, &u);
                                    pocitadlo.po_prehravaci(!ten_isty, klaves);
                                    println!(
                                        "TV S3: nová úloha ({}) – nový prehrávač",
                                        if ten_isty {
                                            "ten istý film – zmena stopy"
                                        } else {
                                            "ďalší diel"
                                        }
                                    );
                                    uloha = u;
                                }
                                _ => break k,
                            }
                        };
                        println!("PREHRAVANIE 0");
                        if koniec_vstupu {
                            return Ok(());
                        }
                        o = Obrazovka::otvor()?;
                        // H70: Domov počas filmu – po ňom relácia S3 zavretá a Domov (nie detail)
                        let domov = domov_po_filme();
                        if let Some(r) = s3.as_mut() {
                            let mut krok = r.po_filme();
                            if domov {
                                println!("TV S3: Domov počas prehrávania – na Domov");
                                krok = r.kluc(Kluc::Domov);
                            }
                            vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &mut d, &v);
                        } else {
                            kresli_domov_s_temou(&mut o, &d, &mut v);
                        }
                        for sprava in odlozene {
                            if let Some(r) = s3.as_mut() {
                                let krok = r.sprava(sprava);
                                vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &mut d, &v);
                            }
                        }
                        // počasie a stav obrazu z času filmu – znova do slučky
                        for x in ine {
                            let _ = odosli.send(x);
                        }
                    }
                }
            }
            // R437: výstup prehrávača mimo filmu (oneskorený riadok) – nič
            Ok(Vstup::Prehravac(_) | Vstup::PrehravacKoniec) => {}
            Ok(Vstup::Tlacidlo(t)) => {
                // H440: ▶ a Info majú na samotnom Domove vlastný kláves (S3 a okno Počasia ▶ ako OK, Info nie)
                let k_domova = skratky_domova::kluc_len_domova(t).filter(|_| s3.is_none() && okno.is_none());
                let Some(k) = kluc_domova(t).or(k_domova) else { continue };
                if let Some(r) = s3.as_mut() {
                    let mut krok = r.kluc(k);
                    // H57: čakajúce smerové klávesy do toho istého kreslenia – kým krok len kreslí
                    while matches!(
                        krok.krok,
                        crate::s3::KrokS3::Nic
                            | crate::s3::KrokS3::Kresli
                            | crate::s3::KrokS3::KresliMenu
                            | crate::s3::KrokS3::KresliOblast { .. }
                    ) && !r.pise_text()
                        && let Some(k2) = dalsi_smerovy_kluc(vstup, &mut navyse)
                    {
                        krok.pridaj(r.kluc(k2));
                        posledny_vstup = std::time::Instant::now();
                    }
                    // H57-3: odložené plagáty (skúška 6. 12.) prídu s ďalším klávesom – výrezy by ich mimo častí
                    // nenakreslili a časovač by ich potom vynechal (obrazovka sa kreslila)
                    if s3_plagaty.is_some() && matches!(krok.krok, crate::s3::KrokS3::KresliOblast { .. }) {
                        krok.krok = crate::s3::KrokS3::Kresli;
                    }
                    vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &mut d, &v);
                    continue;
                }
                // H70: Domov v okne Počasia – okno sa zavrie bez voľby (nič sa neuloží) a je Domov
                if okno.is_some() && k == Kluc::Domov {
                    println!("TV počasie: okno zatvorené (Domov)");
                    okno = None;
                    o.zavri_pocasie();
                    // H236: návrat z okna Počasia – zameranie na dlaždicu S3
                    zamer_s3(&mut d);
                    kresli_domov_s_temou(&mut o, &d, &mut v);
                    continue;
                }
                if let Some(w) = okno.as_mut() {
                    use orchidea_tv::pocasie::VysledokOkna;
                    // H57: čakajúce smerové klávesy v okne – jedno kreslenie po celom rade
                    let mut vysledok = w.kluc(k);
                    let mut prekresli = false;
                    loop {
                        match vysledok {
                            VysledokOkna::Nic => {}
                            VysledokOkna::Prekresli => prekresli = true,
                            _ => break,
                        }
                        let Some(k2) = dalsi_smerovy_kluc(vstup, &mut navyse) else { break };
                        vysledok = w.kluc(k2);
                    }
                    if prekresli && matches!(vysledok, VysledokOkna::Nic | VysledokOkna::Prekresli) {
                        vysledok = VysledokOkna::Prekresli;
                    }
                    match vysledok {
                        VysledokOkna::Nic => {}
                        // H27: len obsah okna na uloženom podklade
                        VysledokOkna::Prekresli => o.kresli_pocasie_kluc(&d, &v, w),
                        VysledokOkna::Zadane { kraj, obec } => {
                            let kraj_obce = &w.kraje()[kraj];
                            // A14 (4. 12. 2026): miesto so súradnicami 0,1° → vlákno `pocasie` (uloží ho na kartu a
                            // hneď sa pýta služby); staré počasie (iné miesto) zmizne
                            let miesto = kraj_obce.obce.get(obec).and_then(|ob| {
                                let (sirka, dlzka) = suradnice(&kraj_obce.kraj, ob)?;
                                pd::MiestoPocasia::nove(
                                    &kraj_obce.kraj,
                                    ob,
                                    f64::from(sirka),
                                    f64::from(dlzka),
                                )
                            });
                            println!(
                                "TV počasie: miesto zadané ({})",
                                if miesto.is_some() { "súradnice 0,1°" } else { "bez súradníc" }
                            );
                            if let (Some(m), Some(t)) = (miesto, pocasie_vlakno.as_ref()) {
                                pocasie = PocasieDomova::Caka(m.obec.clone());
                                let _ = t.send(PrikazPocasia::Volba(VolbaPocasia::Miesto(m)));
                                d.udalost(Udalost::Udaje(Box::new(udaje(pocasie.clone()))));
                            }
                            okno = None;
                            o.zavri_pocasie();
                            // H236: návrat z okna Počasia – zameranie na dlaždicu S3
                            zamer_s3(&mut d);
                            kresli_domov_s_temou(&mut o, &d, &mut v);
                        }
                        VysledokOkna::BezPocasia => {
                            println!("TV počasie: bez počasia");
                            // A14 (4. 12. 2026): uloží sa „bez“ – okno sa pri ďalšom štarte neotvorí samo
                            if let Some(t) = pocasie_vlakno.as_ref() {
                                let _ = t.send(PrikazPocasia::Volba(VolbaPocasia::Bez));
                            }
                            pocasie = PocasieDomova::Bez;
                            d.udalost(Udalost::Udaje(Box::new(udaje(pocasie.clone()))));
                            okno = None;
                            o.zavri_pocasie();
                            // H236: návrat z okna Počasia – zameranie na dlaždicu S3
                            zamer_s3(&mut d);
                            kresli_domov_s_temou(&mut o, &d, &mut v);
                        }
                    }
                    continue;
                }
                let zamerany_pred = d.zamerany();
                let robot = k == Kluc::Domov && crate::s3_strazca::robot_merania();
                let mut akcia = kluc_domova_tv(&mut d, k_domova.unwrap_or(k), robot);
                // H70 (vlastník 7. 12.: „občas musím dvakrát kliknúť“): kláves bez odozvy na Domove do záznamu –
                // šípka na okraji, Späť, číslica … (pri ďalšej skúške je vidieť, či prišiel a na ktorom prvku)
                if akcia == Akcia::Nic {
                    println!("TV Domov: kláves {k:?} na {:?} – bez pohybu (H70)", d.zamerany());
                }
                // H57: čakajúce smerové klávesy (podržaná šípka) – zameranie sa posunie celým radom a oblasť sa
                // nakreslí raz (zjednotenie oblastí z H27/H36); iná akcia v rade sa vybaví potom
                if let Akcia::Prekresli(prva) = akcia {
                    let mut oblast = prva;
                    akcia = Akcia::Nic;
                    while let Some(k2) = dalsi_smerovy_kluc(vstup, &mut navyse) {
                        match d.udalost(Udalost::Kluc(k2)) {
                            Akcia::Nic => {}
                            Akcia::Prekresli(dalsia) => oblast = zjednot(oblast, dalsia),
                            a => {
                                akcia = a;
                                break;
                            }
                        }
                    }
                    o.kresli_oblast(&d, &v, oblast);
                }
                // H71: zameranie prišlo na dlaždicu Server médií – predohrev domova S3 (vlákno: z karty do RAM, zo
                // servera najviac raz za 5 min a len v chlade) – kliknutie potom bez čakania
                let server_medii = orchidea_tv::PrvokDomova::Aplikacia(Aplikacia::MedialnyServer);
                if d.zamerany() == server_medii && zamerany_pred != server_medii {
                    vlakno_s3_z_pozadia(&mut s3_vlakno);
                    if let Some(t) = s3_vlakno.as_ref() {
                        let _ = t.send(crate::s3::PrikazS3::Predohrev);
                    }
                }
                match akcia {
                    Akcia::Nic => {}
                    Akcia::OtvorZdroj(DruhZdroja::UsbKluc) => {
                        match filmy_na_usb() {
                            Ok(f) => {
                                drop(o);
                                // A8 (4. 12. 2026): film = činnosť pre správcu systému (nezhasína)
                                println!("PREHRAVANIE 1");
                                let mut ine = Vec::new();
                                let koniec_vstupu = prehraj_film(&f[0], vstup, &mut ine);
                                println!("PREHRAVANIE 0");
                                let _ = sys::odpoj(USB);
                                if koniec_vstupu {
                                    return Ok(());
                                }
                                o = Obrazovka::otvor()?;
                                for x in ine {
                                    let _ = odosli.send(x);
                                }
                            }
                            Err(e) if usb_bez_filmu(&mut o, st, vstup, &v, odosli, &e) => return Ok(()),
                            Err(_) => {}
                        }
                        d.udalost(Udalost::Udaje(Box::new(udaje(pocasie.clone()))));
                        // H236: návrat z filmu – zameranie na dlaždicu S3
                        zamer_s3(&mut d);
                        kresli_domov_s_temou(&mut o, &d, &mut v);
                    }
                    // I4 (F): Živá TV = IPTV – vlastná slučka obrazoviek C a prehrávača D, potom Domov späť; H440: číslica
                    a @ (Akcia::Spusti(Aplikacia::ZivaTv) | Akcia::ZivaStanica(_)) => {
                        let c = skratky_domova::cislica_zivej(a);
                        if let Some(t) = vlakno_iptv(&mut iptv_vlakno, odosli) {
                            let mut ine = Vec::new();
                            let (o2, koniec) =
                                relacia_iptv(o, st, vstup, odosli, &t, &v, &mut znaky, &mut ine, false, c)?;
                            o = o2;
                            if matches!(koniec, KoniecRelacie::KoniecVstupu) {
                                return Ok(());
                            }
                            for x in ine {
                                let _ = odosli.send(x);
                            }
                        }
                        // H236: návrat z podokna – dlaždica S3; H453: po filme IPTV prvý plagát Pokračovať
                        skratky_domova::po_iptv(&mut d);
                        kresli_domov_s_temou(&mut o, &d, &mut v);
                    }
                    // H34 (A): Filmy a seriály = doplnky LÝRY (prehľad, pri prázdnej zbierke správa), potom Domov späť
                    Akcia::Spusti(Aplikacia::FilmySerialy) => {
                        if let Some(t) = vlakno_doplnkov(&mut doplnky_vlakno, odosli) {
                            let mut ine = Vec::new();
                            let (o2, koniec) = relacia_doplnkov(
                                o,
                                st,
                                vstup,
                                odosli,
                                &t,
                                &v,
                                &mut znaky,
                                &mut ine,
                                "Domov → Filmy a seriály",
                            )?;
                            o = o2;
                            if koniec == KoniecRelacie::KoniecVstupu {
                                return Ok(());
                            }
                            for x in ine {
                                let _ = odosli.send(x);
                            }
                        }
                        // H236: návrat z podokna – zameranie na dlaždicu S3
                        zamer_s3(&mut d);
                        kresli_domov_s_temou(&mut o, &d, &mut v);
                    }
                    // R434: server médií S3 – dlaždica na Domove (vlastník 6. 12.; prvé spustenie = zadanie adresy) aj
                    // skratka Zdroje → Domáca sieť
                    a @ (Akcia::Spusti(Aplikacia::MedialnyServer)
                    | Akcia::OtvorZdroj(DruhZdroja::DomacaSiet)) => {
                        if matches!(a, Akcia::OtvorZdroj(_)) {
                            println!("TV S3: otvárané zo Zdrojov (Domáca sieť)");
                        }
                        // H236: Domov pod S3 so zameraním na dlaždicu S3 – po zatvorení S3 (aj tlačidlom Domov počas
                        // filmu) je zameraná ona, aj keď sa S3 otvorilo zo Zdrojov
                        zamer_s3(&mut d);
                        otvor_s3(false, None, odosli, &mut s3_vlakno, &mut s3, &mut o, &mut d, &v, st);
                    }
                    // H394 (vlastník 23. 12. 20:04): plagát Kinovne na Domove (Pokračovať v sledovaní, Novo pridané)
                    // – detail titulu v Kinovni, „Pokračovať“ zamerané; Späť z detailu → Domov (H236: na dlaždicu S3)
                    // H440: OK či ▶ na Pokračovať hneď pokračuje, ▶ na Novo pridané od začiatku (`skratky_domova`)
                    a @ (Akcia::Pokracuj(_)
                    | Akcia::OtvorNovinku(_)
                    | Akcia::PokracujHned(_)
                    | Akcia::PrehrajNovinku(_)) => {
                        if let Some(titul) = skratky_domova::titul_plagatu(&d, a) {
                            zamer_s3(&mut d);
                            let (s3v, s3r) = (&mut s3_vlakno, &mut s3);
                            otvor_s3(false, Some(titul), odosli, s3v, s3r, &mut o, &mut d, &v, st);
                        }
                    }
                    // H440: dlaždica Vypnúť pod správcom systému – tá istá ponuka ako tlačidlo napájania a Nastavenia
                    Akcia::PonukaVypnutia => println!("{}", skratky_domova::RIADOK_VYPNUT_KRABICKU_DOMOV),
                    // A8 (4. 12. 2026): obraz hneď vypnúť; správca systému potom ako po nečinnosti – televízor do
                    // pohotovosti cez CEC podľa `cec=`; prebudí ho ľubovoľné tlačidlo
                    Akcia::Vypnut => {
                        println!("VYPNUT");
                        if o.stav(StavObrazu::Vypnuty) {
                            println!("TV obraz: vypnutý (Vypnúť)");
                            po_vypnuti = true;
                        }
                    }
                    // H26: Domov → Systém → Nastavenia (obrazovka C); Zdroje IPTV a späť do Nastavení
                    Akcia::Spusti(Aplikacia::Nastavenia) => {
                        println!("TV nastavenia: otvorené");
                        let mut n = NastaveniaSystemu::nove(st, UdajeSystemu::default());
                        let mut ine = Vec::new();
                        loop {
                            match relacia_nastaveni(
                                &mut o, &mut n, &mut volby, &mut v, &mut st, vstup, &mut ine,
                            ) {
                                KoniecNastaveni::KoniecVstupu => return Ok(()),
                                KoniecNastaveni::Domov => break,
                                KoniecNastaveni::ServerMedii => {
                                    s3_nastavenia = true;
                                    break;
                                }
                                // H68: API tokeny – z telefónu alebo PC, ovládačom; potom späť do Nastavení
                                KoniecNastaveni::ApiSparovanie => {
                                    if relacia_sparovania(&mut o, st, vstup, odosli, &v, &mut ine) {
                                        return Ok(());
                                    }
                                    // H83: adresa S3 zadaná z telefónu alebo PC – vlákno S3 pri inej adrese
                                    // zahodí klienta a pamäť domova S3 (tá istá adresa = nič)
                                    // (obrazovka domova S3 z minulého otvorenia by mohla byť zo starého servera)
                                    ODLOZENY_S3.with(|x| x.borrow_mut().take());
                                    // H83: poradie jazykov sa pri ďalšom filme alebo stanici prečíta z karty
                                    crate::nastavenia_krabicky::zabudni_poradie_jazykov();
                                    vlakno_s3_z_pozadia(&mut s3_vlakno);
                                    if let Some(t) = s3_vlakno.as_ref() {
                                        let _ = t.send(crate::s3::PrikazS3::ZmenaNastaveni);
                                    }
                                    // H79: obec počasia zadaná z telefónu alebo PC – vlákno počasia ju dostane
                                    // hneď (len pri zmene obce; jedno čítanie karty)
                                    let obec = match &pocasie {
                                        PocasieDomova::Caka(o) => Some(o.clone()),
                                        PocasieDomova::Udaje(u) => Some(u.obec.clone()),
                                        PocasieDomova::Bez => None,
                                    };
                                    if let (Some(t), Some(Ok(Some(VolbaPocasia::Miesto(m))))) =
                                        (pocasie_vlakno.as_ref(), pd::karta().map(|k| pd::citaj(&k)))
                                        && obec.as_deref() != Some(m.obec.as_str())
                                    {
                                        println!("TV počasie: miesto zadané z telefónu alebo PC");
                                        pocasie = PocasieDomova::Caka(m.obec.clone());
                                        let _ = t.send(PrikazPocasia::Volba(VolbaPocasia::Miesto(m)));
                                        d.udalost(Udalost::Udaje(Box::new(udaje(pocasie.clone()))));
                                    }
                                }
                                // H429: prenos z telefónu alebo PC; potom späť do Nastavení
                                KoniecNastaveni::Prenos(druh) => {
                                    if prenos::relacia(druh, &mut o, st, vstup, odosli, &v, &mut ine) {
                                        return Ok(());
                                    }
                                }
                                KoniecNastaveni::ApiZadaj(druh) => {
                                    if relacia_zadania_api(
                                        &mut o, st, vstup, odosli, &v, &mut znaky, &mut ine, druh,
                                    ) {
                                        return Ok(());
                                    }
                                }
                                KoniecNastaveni::ZdrojeIptv => {
                                    let Some(t) = vlakno_iptv(&mut iptv_vlakno, odosli) else { continue };
                                    let (o2, koniec) = relacia_iptv(
                                        o, st, vstup, odosli, &t, &v, &mut znaky, &mut ine, true, None,
                                    )?;
                                    o = o2;
                                    match koniec {
                                        KoniecRelacie::KoniecVstupu => return Ok(()),
                                        // H70: Domov z IPTV otvorenej z Nastavení – na Domov, nie späť do Nastavení
                                        KoniecRelacie::Domov => break,
                                        KoniecRelacie::Zatvorena => {}
                                    }
                                }
                                // H31: Nastavenia → Doplnky LÝRY (obrazovky C), potom späť do Nastavení
                                KoniecNastaveni::Doplnky => {
                                    let Some(t) = vlakno_doplnkov(&mut doplnky_vlakno, odosli) else {
                                        continue;
                                    };
                                    let (o2, koniec) = relacia_doplnkov(
                                        o,
                                        st,
                                        vstup,
                                        odosli,
                                        &t,
                                        &v,
                                        &mut znaky,
                                        &mut ine,
                                        "Nastavenia → Doplnky LÝRY",
                                    )?;
                                    o = o2;
                                    match koniec {
                                        KoniecRelacie::KoniecVstupu => return Ok(()),
                                        // H70: Domov z Doplnkov otvorených z Nastavení – na Domov
                                        KoniecRelacie::Domov => break,
                                        KoniecRelacie::Zatvorena => {}
                                    }
                                }
                            }
                        }
                        println!("TV nastavenia: zatvorené");
                        // H383: počet dní počasia (Nastavenia → Počasie na Domove) platí hneď
                        d.nastav_dni_pocasia(dni_pocasia(&volby));
                        // jazyk (cez `v`), kalendár (meniny) a veľkosť písma platia hneď aj na Domove
                        d.udalost(Udalost::Obrazovka(st));
                        d.udalost(Udalost::Udaje(Box::new(udaje(pocasie.clone()))));
                        // H236: návrat z podokna – zameranie na dlaždicu S3
                        zamer_s3(&mut d);
                        kresli_domov_s_temou(&mut o, &d, &mut v);
                        for x in ine {
                            let _ = odosli.send(x);
                        }
                        // vlastník 6. 12.: Nastavenia → Server médií – relácia S3 na nastaveniach S3
                        if std::mem::take(&mut s3_nastavenia) {
                            otvor_s3(true, None, odosli, &mut s3_vlakno, &mut s3, &mut o, &mut d, &v, st);
                        }
                    }
                    // H27: len zmenená oblasť (zameranie) – nie celý Domov pri každom klávese
                    Akcia::Prekresli(oblast) => o.kresli_oblast(&d, &v, oblast),
                    Akcia::Pocasie => fc.pocasie(&mut o, &d, &v, (&mut okno, &mut okno_samo)), // fronta C bod 5
                    // H37: dlaždica aplikácie hybridu – správca systému spustí hybrid (Domov skončí a uvoľní obrazovku,
                    // po konci aplikácie ho správca systému spustí znova)
                    Akcia::Spusti(Aplikacia::Doplnok) if je_aplikacia_hybridu() => {
                        println!("TV aplikácia hybridu: spúšťam (Domov sa po jej konci vráti)");
                        // H62: obraz Domova do `/run` – nový Domov po hybride ho ukáže hneď
                        o.uloz_pre_hybrid(&d, &v, "aplikácia hybridu");
                        println!("{RIADOK_HYBRID} {}", volby.jazyk().kod());
                        return Ok(());
                    }
                    // H242: dlaždica S2 (nastavená v `_domov/S2`) bez aplikácie na karte – oznam, čo treba urobiť
                    Akcia::Spusti(Aplikacia::Doplnok) => {
                        let mut ine = Vec::new();
                        if dlazdica_s2::relacia_oznamu(&mut o, st, vstup, &v, &mut ine) {
                            return Ok(());
                        }
                        kresli_domov_s_temou(&mut o, &d, &mut v);
                        for x in ine {
                            let _ = odosli.send(x);
                        }
                    }
                    // H410 (posudok Fable 25. 12.): dlaždice, ktoré ešte nič neotvárajú (Všetky, Pridať modul), nie sú
                    // tiché – krátky oznam, potom Domov späť; H439: LÝRA už otvára Moje médiá (H424, vetva nižšie)
                    a @ (Akcia::VsetkyAplikacie | Akcia::PridatModul) => {
                        let druh = match a {
                            Akcia::VsetkyAplikacie => orchidea_tv::oznam::DruhOznamu::VsetkyAplikacie,
                            _ => orchidea_tv::oznam::DruhOznamu::PridatModul,
                        };
                        println!("TV Domov: dlaždica {a:?} – oznam (H410)");
                        let mut ine = Vec::new();
                        if dlazdica_s2::relacia_oznamu_druhu(&mut o, st, vstup, &v, &mut ine, druh) {
                            return Ok(());
                        }
                        kresli_domov_s_temou(&mut o, &d, &mut v);
                        for x in ine {
                            let _ = odosli.send(x);
                        }
                    }
                    // H242: Domov → Systém → Stav krabičky (štatistiky a graf teploty)
                    Akcia::Spusti(Aplikacia::StavKrabicky) => {
                        let mut ine = Vec::new();
                        if stav_krabicky::relacia_stavu(&mut o, st, vstup, &v, &volby, &mut ine) {
                            return Ok(());
                        }
                        kresli_domov_s_temou(&mut o, &d, &mut v);
                        for x in ine {
                            let _ = odosli.send(x);
                        }
                    }
                    // H424: LÝRA – Moje médiá (vlastné fotky, videá a hudba z USB, karty a krabičky), potom Domov späť
                    Akcia::Spusti(Aplikacia::Lyra) => {
                        let mut ine = Vec::new();
                        let (o2, koniec) = lyra_media::relacia_lyry(o, st, vstup, odosli, &v, &mut ine)?;
                        o = o2;
                        if koniec == KoniecRelacie::KoniecVstupu {
                            return Ok(());
                        }
                        for x in ine {
                            let _ = odosli.send(x);
                        }
                        kresli_domov_s_temou(&mut o, &d, &mut v);
                    }
                    a => {
                        println!("TV akcia {a:?} – zatiaľ nie je (A8 ďalej)");
                        kresli_domov_s_temou(&mut o, &d, &mut v);
                    }
                }
            }
            // H67: správca systému zavrel vstup (obrazovka pre meranie pri nečinnosti) – obraz Domova do `/run`, ďalší
            // Domov (`--z-pamate`) ho ukáže hneď
            Ok(Vstup::Koniec) => {
                o.uloz_pre_hybrid(&d, &v, "koniec Domova");
                return Ok(());
            }
            // I4: správa vlákna IPTV po zatvorení Živej TV (napr. „stav uložený“) – len do záznamu
            Ok(Vstup::Iptv(crate::iptv::SpravaIptv::Zaznam(z))) => println!("TV {z}"),
            Ok(Vstup::Iptv(_)) => {}
            // H31: správa vlákna doplnkov po zatvorení obrazoviek doplnkov – len do záznamu
            Ok(Vstup::Doplnky(crate::doplnky_tv::SpravaVlakna::Zaznam(z))) => println!("TV {z}"),
            Ok(Vstup::Doplnky(_)) => {}
            // premenený vyššie
            Ok(Vstup::Klaves(..)) => {}
            // minúta – vybaví sa na začiatku slučky; R440: termín relácie S3 (hľadanie po pauze v písaní)
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Some(r) = s3.as_mut() {
                    let krok = r.termin(std::time::Instant::now());
                    vykonaj_s3(krok, s3_vlakno.as_ref(), &mut s3, &mut o, &mut d, &v);
                }
                // odložené plagáty S3: nakresliť, ak sa od posledného plagátu obrazovka nekreslila (kláves)
                if let Some(n) = s3_plagaty
                    && std::time::Instant::now() >= termin_plagatov(posledny_vstup, kreslenie_plagatov)
                {
                    s3_plagaty = None;
                    kreslenie_plagatov = std::time::Instant::now();
                    if o.prenosov == n
                        && let Some(r) = s3.as_mut()
                        && let Some(k) = r.kresli(&v)
                    {
                        o.prenes(&k);
                        r.vrat_kreslic(k);
                    }
                }
            }
            // správca systému zavrel vstup – koniec Domova (obrazovku si vezme späť)
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

/// Prehrá film (obrazovku má na ten čas prehrávač); tlačidlá → príkazy prehrávača. Počasie a stav obrazu (A8, A14)
/// odloží do `ine` – po filme ich slučka dostane znova.
/// Vráti `true`, ak správca systému počas filmu zavrel vstup (Domov potom skončí).
fn prehraj_film(subor: &Path, tlacidla: &mpsc::Receiver<Vstup>, ine: &mut Vec<Vstup>) -> bool {
    println!("TV film {}", subor.file_name().map(|m| m.to_string_lossy()).unwrap_or_default());
    let koniec = std::cell::Cell::new(false);
    let mut prikazy = || loop {
        match prijmi_hned(tlacidla) {
            Ok(Vstup::Tlacidlo(t)) => {
                if let Some(p) = ovladac::prikaz_filmu(t) {
                    return Some(p);
                }
            }
            Ok(Vstup::Klaves(kod, _)) => {
                if let Some(p) = ovladac::z_klavesu(kod).and_then(ovladac::prikaz_filmu) {
                    return Some(p);
                }
            }
            // počas filmu z USB relácia S3 nebeží – správa sa zahodí
            Ok(Vstup::S3(_) | Vstup::Prehravac(_) | Vstup::PrehravacKoniec) => {}
            Ok(
                x @ (Vstup::Pocasie(_)
                | Vstup::PocasieDomacnosti(..)
                | Vstup::KartaVolna
                | Vstup::Obraz(_)
                | Vstup::Setric
                | Vstup::Iptv(_)
                | Vstup::Doplnky(_)
                | Vstup::AplikaciaHybridu(_)
                | Vstup::Api(_)
                | Vstup::Album(_)
                | Vstup::DomovZberaca(_)
                | Vstup::Hdmi
                | Vstup::Otazka(_)
                | Vstup::Aktualizacia(_)
                | Vstup::FrontaC(fronta_c::SpravaC::Zruseny)),
            ) => ine.push(x),
            Ok(Vstup::FrontaC(_)) => {} // fronta C: počas filmu nie (OSD prehrávača – A)
            // ako predtým: film dobehne, Domov potom skončí
            Ok(Vstup::Koniec) => koniec.set(true),
            Err(_) => return None,
        }
    };
    // hlásenie pozretého (A, H17): štart, pauza a stop s percentami; nerozpoznaný titul (domáce video) sa nehlási
    let mut pozrete = HlaseniePozreteho::novy(subor);
    let (v, r) = crate::prehravac::prehraj_s_kolom(
        subor,
        None,
        &|riadok| println!("{riadok}"),
        &mut prikazy,
        &mut |p| pozrete.kolo(p),
    );
    pozrete.koniec();
    let stav = match r {
        Ok(()) => "ok",
        Err(e) => {
            println!("FILM_CHYBA {e}");
            "chyba"
        }
    };
    println!("{}", v.riadok(stav));
    koniec.get()
}

/// Hlásenie pozretého pri filme z karty alebo USB (H17): štart pri prvom kole, pauza a pokračovanie pri zmene stavu,
/// stop na konci; percentá z polohy a dĺžky súboru. Bez rozpoznaného titulu sa nehlási nič.
struct HlaseniePozreteho {
    titul: Option<crate::pozrete::Titul>,
    /// posledný nahlásený stav: `None` = ešte nič, `Some(pauza)`
    pauza: Option<bool>,
    percenta: f64,
}

impl HlaseniePozreteho {
    fn novy(subor: &Path) -> HlaseniePozreteho {
        let meno = subor.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default();
        HlaseniePozreteho { titul: crate::pozrete::Titul::zo_suboru(&meno), pauza: None, percenta: 0.0 }
    }

    fn kolo(&mut self, p: &orchidea_media::prehravanie::Prehravanie) {
        let Some(titul) = self.titul.as_ref() else { return };
        let st = p.stav(crate::sys::monotonny_ns());
        if let (Some(cas), Some(dlzka)) = (st.cas_ns, p.info().trvanie_ns.filter(|d| *d > 0)) {
            self.percenta = (cas as f64 * 100.0 / dlzka as f64).clamp(0.0, 100.0);
        }
        if self.pauza != Some(st.pauza) {
            self.pauza = Some(st.pauza);
            let akcia = if st.pauza { lyra_pozrete::Akcia::Pauza } else { lyra_pozrete::Akcia::Start };
            crate::pozrete::nahlas(titul.clone(), akcia, self.percenta);
        }
    }

    fn koniec(self) {
        // stop len po štarte (film sa nemusel ani otvoriť)
        if let (Some(titul), Some(_)) = (self.titul, self.pauza) {
            crate::pozrete::nahlas(titul, lyra_pozrete::Akcia::Stop, self.percenta);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Riadenie Domova z hlavnej slučky správcu systému (KLÍČ): `domov=ano` v SKLENIK.TXT – H67 (7. 12. 2026): hneď po
// štarte (po HYBRID.TXT), meranie až pri nečinnosti (`odklad_merania`); KLÍČ uvoľní obrazovku a spustí `klic --tv`;
// tlačidlá CEC a IR mu posiela riadkami. Film A6 a tepelný pokus pri nečinnosti: Domov dostane koniec vstupu, uloží
// obraz do `/run` a skončí; po meraní (alebo po klávese) znova s obrazom z pamäte (`--z-pamate`).
// Pri páde ho spustí znova po pauze z pamäte pádov ([`PametPadov`], H302): 10 s, pri ďalších pádoch do 10 min
// dvojnásobok až 5 min; Domov sa nevzdá navždy.
// A8 (4. 12. 2026): Domov dostáva aj stav obrazu (`OBRAZ …` – zhasínanie ako stavová obrazovka) a hlási `VYPNUT`
// (tlačidlo Vypnúť) a `PREHRAVANIE 1|0` (film = činnosť); tieto riadky nejdú do záznamu.
// ---------------------------------------------------------------------------------------------------------------

use crate::prehravac::Krok;
use std::time::Instant;

/// **H302 (K1 H292b):** pády Domova sa počítajú v okne 10 min (Erlang OTP `period`; staršie sa zabudnú).
const OKNO_PADOV: Duration = Duration::from_secs(600);
/// **H302:** prvá pauza po páde (ako doteraz 10 s) – ďalší pád do [`OKNO_PADOV`] ju zdvojnásobí.
const PAUZA_PO_PADE_MIN: Duration = Duration::from_secs(10);
/// **H302:** najdlhšia pauza po páde (Kubernetes CrashLoopBackOff) – krabička v slučke pádov nehreje
/// (najviac 1 štart Domova za 5 min), ale Domov sa nikdy nevzdá navždy.
const PAUZA_PO_PADE_MAX: Duration = Duration::from_secs(300);

/// **H302 (K1 H292b):** pamäť pádov Domova s časovým oknom. Predtým 5 pádov za celý beh = Domov ostal vypnutý až
/// do tlačidla Domov (aj keď boli pády dni od seba). Teraz: pauza 10 s, každý ďalší pád do 10 min od
/// predošlého ju zdvojnásobí (20, 40, 80, 160 s, najviac 5 min); 10 min bez pádu = znova 10 s.
#[derive(Debug, Default)]
struct PametPadov {
    /// časy pádov v posledných [`OKNO_PADOV`]
    pady: std::collections::VecDeque<Instant>,
    /// pauza po poslednom páde (`None` = ešte nespadol, alebo pamäť vymazaná)
    pauza: Option<Duration>,
    /// pádov od štartu krabičky (len do denníka)
    spolu: u32,
}

impl PametPadov {
    /// Pád v čase `teraz` – vráti pauzu pred ďalším štartom a počet pádov v okne.
    fn pad(&mut self, teraz: Instant) -> (Duration, usize) {
        let predosly = self.pady.back().copied();
        self.pady.retain(|t| teraz.saturating_duration_since(*t) < OKNO_PADOV);
        let pauza = match (predosly, self.pauza) {
            // predošlý pád do 10 min – pauza dvojnásobná (najviac 5 min)
            (Some(t), Some(p)) if teraz.saturating_duration_since(t) < OKNO_PADOV => {
                (p * 2).min(PAUZA_PO_PADE_MAX)
            }
            _ => PAUZA_PO_PADE_MIN,
        };
        self.pady.push_back(teraz);
        self.pauza = Some(pauza);
        self.spolu = self.spolu.saturating_add(1);
        (pauza, self.pady.len())
    }

    /// Tlačidlo Domov po pádoch – vlastník chce Domov hneď, pamäť sa vymaže (počet od štartu ostáva).
    fn zabudni(&mut self) {
        self.pady.clear();
        self.pauza = None;
    }
}

/// **H302:** riadok denníka o páde Domova – `n` od štartu, `v_okne` za 10 min, pauza pred ďalším štartom.
fn riadok_padu(n: u32, v_okne: usize, pauza: Duration) -> String {
    format!(
        "TV (A8): Domov skončil n={n} v_okne={v_okne} pauza_s={} – znova po pauze (H302)",
        pauza.as_secs()
    )
}

/// H43: lehota odpovede `ZIJEM` po tlačidle Domov (alebo podržanom Späť), keď Domov nehrá film.
const LEHOTA_TLACIDLA: Duration = Duration::from_secs(3);
/// H43: lehota po tlačidle počas filmu – prehrávač sa zastaví a Domov znova otvorí obrazovku (nastavenie režimu).
const LEHOTA_TLACIDLA_FILM: Duration = Duration::from_secs(6);
/// H43: lehota po `FILM_VYSLEDOK … stav=chyba` – prehrávač skončil chybou, Domov má do 5 s začať kresliť.
const LEHOTA_PO_CHYBE: Duration = Duration::from_secs(5);
/// H43: lehota po `FILM_VYSLEDOK … stav=ok` – zastavenie alebo prepnutie stanice (otvorenie ďalšej ide cez sieť).
const LEHOTA_PO_FILME: Duration = Duration::from_secs(20);
/// H51b: rezerva nad lehotou otvárania stanice po `FILM_OTVARA najviac_s=<n>` (n najviac 30 s – prehrávač prúdu
/// otváranie potom vzdá chybou) – pomalá stanica Domov neobnoví, zaseknutý Domov najneskôr po 35 s.
const REZERVA_OTVARANIA: Duration = Duration::from_secs(5);
/// H43: prvé sekundy po spustení Domova (načítanie, prvé otvorenie obrazovky) – tlačidlo nemá kratšiu lehotu.
const ROZBEH_DOMOVA: Duration = Duration::from_secs(10);
/// H43: po SIGTERM (a po SIGKILL) čaká KLÍČ na koniec procesov Domova najviac toľko.
const LEHOTA_SIGNALU: Duration = Duration::from_secs(2);
/// H43: ako často sa počas ukončovania pozrie, či procesy skončili.
const KONTROLA_UKONCENIA: Duration = Duration::from_millis(250);
/// H48: Domov po riadku `HYBRID` končí sám (zastaví čítanie balíka, zatvorí obrazovku) – keby do 5 s neskončil,
/// KLÍČ jeho skupinu procesov ukončí (ako poistka H43) a hybrid sa spustí po nej.
const LEHOTA_KONCA_PRED_HYBRIDOM: Duration = Duration::from_secs(5);
/// H43: Domov po obnove znova o 2 s (príčina je známa – nie je to pád, ktorý by sa mohol hneď opakovať).
const OBNOVA_PO_POISTKE: Duration = Duration::from_secs(2);
/// Domov skončil – obrazovka sa vezme späť po tejto chvíli (jadro ju uvoľní až po zavretí všetkých jeho súborov).
const KONIEC_DOMOVA: Duration = Duration::from_millis(500);

#[derive(Default)]
enum FazaTv {
    #[default]
    Caka,
    Uvolnena,
    Bezi {
        riadky: mpsc::Receiver<String>,
        vstup: std::process::ChildStdin,
        /// H43: číslo procesu Domova = číslo jeho skupiny procesov (aj prehrávač)
        pid: i32,
        poistka: PoistkaDomova,
    },
    /// H43: Domov neodpovedal – KLÍČ ukončuje jeho skupinu procesov (SIGTERM, po 2 s SIGKILL)
    Ukoncuje {
        skupina: i32,
        ukoncenie: Ukoncenie,
    },
    Konci {
        od: Instant,
        skupina: i32,
    },
    Vzdane,
    /// H67: Domov odovzdáva obrazovku meraniu pri nečinnosti (film A6, tepelný pokus) – vstup je zatvorený, Domov
    /// uloží obraz do `/run` (H62) a skončí sám; keby do [`LEHOTA_KONCA_PRED_HYBRIDOM`] neskončil, KLÍČ ho ukončí
    Odovzdava {
        riadky: mpsc::Receiver<String>,
        pid: i32,
        od: Instant,
    },
}

/// H43: jedna otázka poistky – od kedy a do kedy má prísť `ZIJEM`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Otazka {
    od: Instant,
    do_: Instant,
}

/// H43 (6. 12. 2026): poistka Domova v správcovi systému – stavový automat s časom zvonka (skúšky s falošným časom).
///
/// - **Tlačidlo Domov** (aj podržané Späť) počas behu Domova: KLÍČ pošle `ZIJES`; bez `ZIJEM` do 3 s (počas filmu
///   6 s, v prvých 10 s po spustení Domova až do ich konca) Domov neodpovedá.
/// - **Strážca prehrávača:** po riadku `FILM_VYSLEDOK` KLÍČ pošle `ZIJES`; bez `ZIJEM` do 5 s po chybe (20 s po
///   bežnom konci – prepnutie stanice otvára ďalšiu cez sieť) a bez nového filmu (`FILM verzia=`) Domov nekreslí.
///   H51b: po `FILM_OTVARA najviac_s=<n>` (prepnutie stanice) až n + 5 s, najviac 35 s.
#[derive(Debug)]
struct PoistkaDomova {
    spusteny: Instant,
    tlacidlo: Option<Otazka>,
    film: Option<Otazka>,
    /// **H343:** tep procesu TV – pravidelná otázka aj bez tlačidla (zamrznutý Domov sa obnoví sám)
    tep: crate::strazca_zivota::TepTv,
}

/// H43: Domov neodpovedal – koľko sekúnd a na čo.
#[derive(Debug, PartialEq, Eq)]
struct Zlyhanie {
    sekund: u64,
    dovod: &'static str,
}

impl PoistkaDomova {
    fn nova(spusteny: Instant) -> PoistkaDomova {
        PoistkaDomova {
            spusteny,
            tlacidlo: None,
            film: None,
            tep: crate::strazca_zivota::TepTv::novy(spusteny),
        }
    }

    /// Tlačidlo Domov alebo podržané Späť: `true` = poslať Domovu `ZIJES` (nová otázka; čakajúca sa nepredlžuje).
    fn tlacidlo(&mut self, teraz: Instant, prehrava: bool) -> bool {
        if self.tlacidlo.is_some() {
            return false;
        }
        let lehota = if prehrava { LEHOTA_TLACIDLA_FILM } else { LEHOTA_TLACIDLA };
        let do_ = (teraz + lehota).max(self.spusteny + ROZBEH_DOMOVA);
        self.tlacidlo = Some(Otazka { od: teraz, do_ });
        true
    }

    /// Riadok Domova (aj preposlaný riadok prehrávača `TV …`): `true` = poslať Domovu `ZIJES`.
    fn riadok(&mut self, r: &str, teraz: Instant) -> bool {
        let r = r.trim();
        // H343: odpoveď na tep – znak života procesu TV (otázku poistky H43 nemení)
        if self.tep.odpoved(r, teraz) {
            return false;
        }
        let r = r.strip_prefix("TV ").unwrap_or(r);
        if r == ODPOVED_ZIJEM {
            self.tlacidlo = None;
            self.film = None;
            false
        } else if r.starts_with("FILM verzia=") {
            // ďalší film alebo stanica začala hrať – obrazovku má prehrávač
            self.film = None;
            false
        } else if r.starts_with("FILM_VYSLEDOK ") {
            let lehota = if r.contains(" stav=chyba") { LEHOTA_PO_CHYBE } else { LEHOTA_PO_FILME };
            self.film = Some(Otazka { od: teraz, do_: teraz + lehota });
            true
        } else if let Some(z) = r.strip_prefix("FILM_OTVARA ") {
            // H51b: prehrávač otvára ďalšiu stanicu (prepnutie) – čakajúca otázka po konci prehrávania počká na
            // otvorenie (najviac `OTVORENIE` prúdu) a rezervu; bez čakajúcej otázky nič
            if let Some(o) = self.film.as_mut() {
                let najviac = z
                    .split_whitespace()
                    .find_map(|p| p.strip_prefix("najviac_s="))
                    .and_then(|n| n.parse().ok())
                    .map_or(Duration::ZERO, Duration::from_secs)
                    .min(crate::prehravac_prud::OTVORENIE);
                o.do_ = o.do_.max(teraz + najviac + REZERVA_OTVARANIA);
            }
            false
        } else {
            false
        }
    }

    /// Uplynula lehota niektorej otázky? Potom poistka zabudne obe (obnova je jedna).
    fn krok(&mut self, teraz: Instant) -> Option<Zlyhanie> {
        let otazky = [(self.tlacidlo, "tlačidlo Domov"), (self.film, "po konci prehrávania")];
        let (o, dovod) =
            otazky.into_iter().find_map(|(o, d)| o.filter(|o| teraz >= o.do_).map(|o| (o, d)))?;
        self.tlacidlo = None;
        self.film = None;
        Some(Zlyhanie { sekund: teraz.saturating_duration_since(o.od).as_secs(), dovod })
    }

    /// Najbližší termín (hlavná slučka KLÍČA sa vtedy prebudí) – len keď sa čaká na odpoveď.
    fn termin(&self) -> Option<Instant> {
        [self.tlacidlo, self.film].into_iter().flatten().map(|o| o.do_).min()
    }

    /// **H343:** termín poistky alebo tepu (ďalšia otázka raz za 10 s, lehota odpovede) – čo je skôr.
    fn termin_s_tepom(&self) -> Instant {
        let tep = self.tep.termin();
        self.termin().map_or(tep, |t| t.min(tep))
    }
}

/// H43: krok ukončenia skupiny procesov Domova.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KrokUkoncenia {
    /// poslať signál celej skupine
    Signal(i32),
    Cakaj,
    /// všetky procesy skupiny skončili
    Skoncila,
    /// proces neskončil ani po SIGKILL (stav D – zaseknuté volanie jadra) – opustí sa, nečaká sa naň
    Opustena,
}

/// H43: ukončenie skupiny procesov Domova – SIGTERM, po 2 s SIGKILL, po ďalších 2 s opustiť (proces v stave D
/// SIGKILL dostane, ale skončí až po návrate z jadra – KLÍČ naň nečaká donekonečna).
#[derive(Debug)]
struct Ukoncenie {
    od: Instant,
    zabita: bool,
}

impl Ukoncenie {
    /// Začiatok: prvý je SIGTERM (volajúci ho pošle hneď).
    fn zacni(teraz: Instant) -> (Ukoncenie, KrokUkoncenia) {
        (Ukoncenie { od: teraz, zabita: false }, KrokUkoncenia::Signal(crate::sys::SIGTERM))
    }

    /// `zije` = v skupine je ešte živý proces (nie zombie).
    fn krok(&mut self, teraz: Instant, zije: bool) -> KrokUkoncenia {
        if !zije {
            KrokUkoncenia::Skoncila
        } else if teraz.saturating_duration_since(self.od) < LEHOTA_SIGNALU {
            KrokUkoncenia::Cakaj
        } else if !self.zabita {
            self.zabita = true;
            self.od = teraz;
            KrokUkoncenia::Signal(crate::sys::SIGKILL)
        } else {
            KrokUkoncenia::Opustena
        }
    }
}

/// H43: stav a skupina procesu z riadku `/proc/<pid>/stat` (meno v zátvorkách môže mať medzery aj zátvorky).
fn stav_a_skupina(stat: &str) -> Option<(char, i32)> {
    let zvysok = &stat[stat.rfind(')')? + 1..];
    let mut polia = zvysok.split_whitespace();
    let stav = polia.next()?.chars().next()?;
    let _rodic = polia.next()?;
    Some((stav, polia.next()?.parse().ok()?))
}

/// H43: stavy živých procesov skupiny `skupina` (bez zombie) – prázdne = skupina skončila.
fn zive_v_skupine(skupina: i32) -> Vec<char> {
    let Ok(d) = std::fs::read_dir("/proc") else { return Vec::new() };
    d.flatten()
        .filter(|e| e.file_name().to_str().is_some_and(|m| m.bytes().all(|b| b.is_ascii_digit())))
        .filter_map(|e| std::fs::read_to_string(e.path().join("stat")).ok())
        .filter_map(|s| stav_a_skupina(&s))
        .filter(|&(stav, g)| g == skupina && stav != 'Z' && stav != 'X')
        .map(|(stav, _)| stav)
        .collect()
}

/// H43: signál celej skupine procesov Domova (záporné číslo = skupina).
fn signal_skupine(skupina: i32, signal: i32) {
    if skupina > 1 {
        let _ = crate::sys::posli_signal(-skupina, signal);
    }
}

/// Domov TV riadený z hlavnej slučky.
#[derive(Default)]
pub struct RiadenieTv {
    faza: FazaTv,
    /// H302: pamäť pádov s oknom 10 min (predtým počet pokusov za celý beh)
    pady: PametPadov,
    dalsi_pokus: Option<Instant>,
    /// A8 (4. 12. 2026): stav obrazu, ktorý bežiaci Domov naposledy dostal – posiela sa len zmena; H101: slovo
    /// riadku `OBRAZ` ([`slovo_pokynu`] – aj `setric`)
    obraz: Option<&'static str>,
    /// Domov poslal `VYPNUT` – vyberie ho hlavná slučka ([`RiadenieTv::vezmi_vypnut`])
    vypnut: bool,
    /// **H198 N1:** opustené prehrávače (pid, kedy) z riadkov Domova `OPUSTENY_PREHRAVAC` – rozhoduje
    /// [`RiadenieTv::restart_po_opusteni`] (aj keď Domov medzitým skončil)
    opustene: Vec<(i32, Instant)>,
    /// Domov prehráva film (`PREHRAVANIE 1` … `PREHRAVANIE 0`)
    prehrava: bool,
    /// H43: riadky záznamu mimo kroku (tlačidlo Domov po vzdaní) – vyberie ich najbližší krok
    hlasenia: Vec<String>,
    /// H37: Domov poslal `HYBRID <jazyk>` a končí (kedy) – po jeho konci spustiť hybrid ([`RiadenieTv::vezmi_hybrid`]);
    /// H48: medzitým poistka H43 nič nepýta (Domov končí zámerne), po [`LEHOTA_KONCA_PRED_HYBRIDOM`] ho KLÍČ ukončí
    hybrid: Option<(String, Instant)>,
    /// H37: hybrid hotový – Domov po ňom spustiť bez čakania so zameraním na dlaždicu aplikácie
    po_hybride: bool,
    /// H37: žiadosť o hybrid pre hlavnú slučku (Domov už skončil, obrazovka je voľná)
    hybrid_pre_slucku: Option<String>,
    /// H67: Domov končí kvôli meraniu pri nečinnosti (nie pád) – `Some(true)` = obrazovku potom dostane KLÍČ
    /// (tepelný pokus), `Some(false)` = prehrávač skúšky A6
    meranie: Option<bool>,
    /// H67: ďalší Domov po meraní – obraz Domova z `/run` hneď po otvorení obrazovky (`--z-pamate`, H62)
    po_merani: bool,
    /// H67: Domov už bežal (pri štarte sa stavová obrazovka KLÍČA neukáže, kým Domov nenabehne)
    bezal: bool,
    /// **H89, H94:** Domov má šetrič (rodinný album alebo Nočná orchidea) po toľkých minútach (`SETRIC`) –
    /// zhasínanie podľa neho
    setric: Option<u16>,
    /// **H173:** šetrič „Čierna obrazovka“ (`SETRIC N C`) – po N min čierny obraz (`OBRAZ cierny`, nič sa nekreslí)
    setric_cierna: bool,
    /// **H287:** udalosti predchladenia z Domova (detail filmu, odložená práca) – vyberie ich hlavná slučka
    /// ([`RiadenieTv::vezmi_predchladenie`]); bez obmedzenia rastu nie – najviac [`NAJVIAC_UDALOSTI_PREDCHLADENIA`]
    predchladenie: Vec<crate::predchladenie::Udalost>,
    /// **H301:** riadky Domova pre robota používateľa (len pri `robot=ano`; najviac [`NAJVIAC_RIADKOV_ROBOTA`])
    pre_robota: Option<Vec<String>>,
    /// **H318:** odpovede Domova na otázky správcu systému (`ODPOVED …`) – vyberie ich hlavná slučka
    /// ([`RiadenieTv::vezmi_odpovede`]); najviac [`NAJVIAC_ODPOVEDI`]
    odpovede: Vec<String>,
    /// **H327:** Domov poslal žiadosť o kópiu systému z Nastavení ([`RIADOK_KLON_ZIADOST`])
    klon_ziadost: bool,
    /// **H376:** Domov poslal žiadosť o vypnutie krabičky z Nastavení ([`RIADOK_VYPNUT_KRABICKU`]); H440: aj dlaždica
    vypnut_krabicku: Option<crate::vypnutie::Odkial>,
    /// **H453:** Stav krabičky → Skontrolovať teraz (`aktualizacia_pouzivatel::rucna::RIADOK_ZIADOST`); H470: aj
    /// Nainštalovať teraz (`hned::RIADOK_INSTALUJ` – má prednosť)
    kontrola_aktualizacie: Option<Ziadost>,
    /// **Fronta C bod 7:** príkazy časovača vypnutia od Domova (`CASOVAC …`) – [`RiadenieTv::vezmi_casovac`]
    casovac: Vec<orchidea_tv::casovac::PrikazCasovaca>,
    /// **H343:** obnovy Domova tepom v okne 10 min (stupňovanie na riadený reštart krabičky)
    eskalacia: crate::strazca_zivota::Eskalacia,
    /// **H343:** dôvod riadeného reštartu po opakovaných obnovách – vyberie ho hlavná slučka cez
    /// [`RiadenieTv::restart_po_opusteni`] (tá istá cesta ako opustený prehrávač H198)
    restart_tepom: Option<String>,
    /// **H497:** budík od Domova a klávesy, ktoré nemal kto prijať
    ovladanie: spustenie::OvladanieDomova,
}

/// **H327:** riadok Domova „človek v Nastaveniach zvolil Kópiu systému“ – správca systému urobí prehľad diskov
/// a ponúkne kópiu (alebo povie, prečo nie). Sám nič nezapisuje.
const RIADOK_KLON_ZIADOST: &str = "KLON_ZIADOST";

/// **H376, H382:** riadok Domova „človek v Nastaveniach zvolil Vypnúť krabičku“ – správca systému ukáže tú istú ponuku
/// ako tlačidlo napájania (Vypnúť = pohotovosť · Reštartovať · Vypnúť obraz · Späť).
const RIADOK_VYPNUT_KRABICKU: &str = "VYPNUT_KRABICKU";

/// **H364:** riadok Domova „voľba hlásení chýb v Nastaveniach uložená“ – správca systému zruší pamäť súhlasu
/// (`hlasenia_von::zabudni_suhlas`), nová voľba platí hneď.
const RIADOK_HLASENIA_ZMENA: &str = "HLASENIA_VON_ZMENA";

/// **H318:** najviac toľko nevybratých odpovedí na otázky (vyberá ich každý krok hlavnej slučky).
const NAJVIAC_ODPOVEDI: usize = 64;

/// **H301:** najviac toľko nevybratých riadkov pre robota (vyberá ich každý krok hlavnej slučky).
const NAJVIAC_RIADKOV_ROBOTA: usize = 256;

/// **H287:** najviac toľko nevybratých udalostí predchladenia (Domov ich posiela raz za epizódu a druh).
const NAJVIAC_UDALOSTI_PREDCHLADENIA: usize = 64;

/// H37: riadok Domova „spusti aplikáciu hybridu“ (`HYBRID <kód jazyka Domova>`) – Domov potom sám skončí.
const RIADOK_HYBRID: &str = "HYBRID";
/// **H89, H94:** riadok Domova pre správcu systému – šetrič po N minútach (`SETRIC N`, 0 = žiadny – `zhasni=`
/// a `vypni=` ako doteraz; [`setric_po_min`]): „čierny“ obraz z nečinnosti (`OBRAZ setric` – H101) je potom
/// šetrič v Domove – rodinný album alebo Nočná orchidea ([`crate::chlad::Zhasinanie::so_setricom`]).
const RIADOK_SETRIC: &str = "SETRIC";
/// **H173:** značka „Čierna obrazovka“ za minútami (`SETRIC N C`) – správca dá čierny obraz, nie šetrič.
const RIADOK_SETRIC_CIERNA: &str = "C";
/// H37: argument `klic --tv` po návrate z hybridu – zameranie na dlaždicu aplikácie.
const ARG_PO_HYBRIDE: &str = "--po-hybride";
/// H67: argument `klic --tv` po meraní pri nečinnosti – obraz Domova z `/run` hneď (H62), bez zmeny zamerania.
const ARG_Z_PAMATE: &str = "--z-pamate";

/// A8 (4. 12. 2026): riadok výstupu procesu Domova pre správcu systému.
#[derive(Debug, PartialEq, Eq)]
enum RiadokDomova<'a> {
    /// tlačidlo Vypnúť
    Vypnut,
    /// film začal (`true`) alebo skončil
    Prehravanie(bool),
    /// H43: odpoveď na `ZIJES` (nejde do záznamu)
    Zijem,
    /// H51b: znamenie prehrávača pre poistku (`TV FILM_OTVARA …`) – nejde do záznamu
    LenPoistke,
    /// H37: dlaždica aplikácie hybridu – Domov končí, spustiť hybrid (jazyk Domova)
    Hybrid(&'a str),
    /// H89, H94: šetrič (album alebo Nočná orchidea) po N minútach nečinnosti (`SETRIC N`; 0 = žiadny šetrič); H173:
    /// `true` = „Čierna obrazovka“ (`SETRIC N C`)
    Setric(u16, bool),
    /// **H198 N1:** Domov opustil prehrávač (`OPUSTENY_PREHRAVAC pid=<n>`) – stav D po SIGKILL
    Opusteny(i32),
    /// **H287:** predchladenie – otvorený detail filmu alebo odložená práca (nejde priamo do záznamu, súhrn píše
    /// správca v riadkoch `PREDCHLADENIE`)
    Predchladenie(crate::predchladenie::Udalost),
    /// **H318:** odpoveď na otázku správcu systému (`ODPOVED id=… volba=…`)
    Odpoved(&'a str),
    /// **H327:** žiadosť o kópiu systému z Nastavení ([`RIADOK_KLON_ZIADOST`])
    KlonZiadost,
    /// **H376:** žiadosť o vypnutie krabičky z Nastavení ([`RIADOK_VYPNUT_KRABICKU`]); H440: aj dlaždica Vypnúť
    VypnutKrabicku(crate::vypnutie::Odkial),
    /// **H453:** Stav krabičky → Skontrolovať teraz; H470: Nainštalovať teraz
    KontrolaAktualizacie(Ziadost),
    /// **Fronta C bod 7:** časovač vypnutia – voľba z Nastavení alebo OK na upozornení (`orchidea_tv::casovac`)
    Casovac(orchidea_tv::casovac::PrikazCasovaca),
    /// **H364:** voľba hlásení chýb v Nastaveniach uložená ([`RIADOK_HLASENIA_ZMENA`])
    ZmenaHlaseni,
    /// **H477:** na kľúči je nové hlásenie problému (`problem_hlasenie::RIADOK_NOVE`) – správca ho doručí
    Problem,
    /// ostatné – do záznamu
    Zaznam(&'a str),
}

/// **H164 (kontrola šetriča, bod 7):** riadok denníka pri zmene šetriča od Domova (`SETRIC N`; `None` = 0 – bez
/// šetriča, `zhasni=0`) – predtým sa `SETRIC` do denníka nedostal a pri skúške nebolo vidno, prečo obraz zhasol vtedy.
/// Bez zmeny nič (Domov ho posiela len pri zmene). H173: (minúty, „Čierna obrazovka“).
fn zmena_setrica(stary: (Option<u16>, bool), novy: (Option<u16>, bool)) -> Option<String> {
    (stary != novy).then(|| match novy {
        (Some(n), false) => format!("TV (A8): šetrič po {n} min nečinnosti (SETRIC {n})"),
        (Some(n), true) => {
            format!("TV (A8): šetrič Čierna obrazovka – čierny obraz po {n} min nečinnosti (SETRIC {n} C)")
        }
        (None, _) => "TV (A8): šetrič nie – zhasínanie podľa zhasni= a vypni= (SETRIC 0)".to_string(),
    })
}

/// `SETRIC N` / H173 `SETRIC N C` → (minúty, „Čierna obrazovka“); iný riadok (aj `SETRIC zaciatok …`) `None`.
fn setric_z_riadku(t: &str) -> Option<(u16, bool)> {
    let n = t.strip_prefix(RIADOK_SETRIC)?.strip_prefix(' ')?.trim();
    let (n, cierna) = match n.strip_suffix(RIADOK_SETRIC_CIERNA) {
        Some(m) if m.ends_with(' ') => (m.trim(), true),
        _ => (n, false),
    };
    n.parse::<u16>().ok().map(|n| (n, cierna))
}

fn riadok_domova(r: &str) -> RiadokDomova<'_> {
    match r.trim() {
        "VYPNUT" => RiadokDomova::Vypnut,
        RIADOK_KLON_ZIADOST => RiadokDomova::KlonZiadost,
        RIADOK_VYPNUT_KRABICKU => RiadokDomova::VypnutKrabicku(crate::vypnutie::Odkial::Nastavenia),
        skratky_domova::RIADOK_VYPNUT_KRABICKU_DOMOV => {
            RiadokDomova::VypnutKrabicku(crate::vypnutie::Odkial::Dlazdica)
        }
        RIADOK_HLASENIA_ZMENA => RiadokDomova::ZmenaHlaseni,
        crate::problem_hlasenie::RIADOK_NOVE => RiadokDomova::Problem,
        crate::aktualizacia_pouzivatel::rucna::RIADOK_ZIADOST => {
            RiadokDomova::KontrolaAktualizacie(Ziadost::Kontrola)
        }
        crate::aktualizacia_pouzivatel::hned::RIADOK_INSTALUJ => {
            RiadokDomova::KontrolaAktualizacie(Ziadost::Instalacia)
        }
        t if let Some(p) = orchidea_tv::casovac::prikaz_z_riadku(t) => RiadokDomova::Casovac(p),
        ODPOVED_ZIJEM => RiadokDomova::Zijem,
        "PREHRAVANIE 1" => RiadokDomova::Prehravanie(true),
        "PREHRAVANIE 0" => RiadokDomova::Prehravanie(false),
        t if t.starts_with("TV FILM_OTVARA ") => RiadokDomova::LenPoistke,
        // H343: odpoveď na tep – nejde do záznamu
        t if crate::strazca_zivota::je_odpoved_tepu(t) => RiadokDomova::LenPoistke,
        t if let Some(u) = crate::predchladenie::udalost_z_riadku(t) => RiadokDomova::Predchladenie(u),
        t if crate::otazka::odpoved_z_riadku(t).is_some() => RiadokDomova::Odpoved(t),
        t if let Some((n, cierna)) = setric_z_riadku(t) => RiadokDomova::Setric(n, cierna),
        t if let Some(pid) = t
            .strip_prefix(RIADOK_OPUSTENY)
            .and_then(|d| d.strip_prefix(" pid="))
            .and_then(|n| n.trim().parse::<i32>().ok())
            .filter(|&n| n > 1) =>
        {
            RiadokDomova::Opusteny(pid)
        }
        t => match t.strip_prefix(RIADOK_HYBRID).and_then(|j| j.strip_prefix(' ')) {
            Some(j) if !j.trim().is_empty() => RiadokDomova::Hybrid(j.trim()),
            _ => RiadokDomova::Zaznam(r),
        },
    }
}

/// A8 (4. 12. 2026): riadok záznamu po tlačidle Vypnúť – čo urobí CEC podľa `cec=` (televízor uspí len vtedy, keď
/// ukazuje krabičku – `Cec::obraz_vypnuty`).
pub fn popis_vypnutia(rezim: Option<crate::cec::Rezim>) -> &'static str {
    use crate::cec::Rezim;
    match rezim {
        Some(Rezim::Vsetko) => "Vypnúť – obraz zhasnutý, TV do pohotovosti cez CEC (ak ukazuje krabičku)",
        Some(Rezim::LenZapni) => "Vypnúť – obraz zhasnutý, TV sa cez CEC neuspáva (cec=zapni)",
        Some(Rezim::Nic) | None => "Vypnúť – obraz zhasnutý (bez CEC)",
    }
}

impl RiadenieTv {
    pub fn nove() -> RiadenieTv {
        RiadenieTv::default()
    }

    /// **H301:** riadky Domova zbierať pre robota používateľa (`true`) alebo nie.
    pub fn pre_robota(&mut self, zapnuty: bool) {
        if zapnuty != self.pre_robota.is_some() {
            self.pre_robota = zapnuty.then(Vec::new);
        }
    }

    fn pre_robota_riadok(&mut self, r: &str) {
        if let Some(v) = self.pre_robota.as_mut()
            && v.len() < NAJVIAC_RIADKOV_ROBOTA
        {
            v.push(r.to_string());
        }
    }

    /// **H301:** nové riadky Domova pre robota.
    pub fn vezmi_pre_robota(&mut self) -> Vec<String> {
        self.pre_robota.as_mut().map(std::mem::take).unwrap_or_default()
    }

    /// **H301:** Domov beží a ovládač patrí jemu (nie hybrid, meranie, obnova) – robot smie stláčať.
    pub fn domov_pre_robota(&self) -> bool {
        matches!(self.faza, FazaTv::Bezi { .. }) && self.hybrid.is_none() && self.meranie.is_none()
    }

    /// **H328:** pády Domova od štartu KLÍČA (posudok zdravia skúšanej verzie).
    pub fn pady_domova(&self) -> u32 {
        self.pady.spolu
    }

    /// **H301:** obraz Domova svieti (nie čierny, šetrič ani vypnutý) – inak prvé tlačidlo len prebudí.
    pub fn obraz_zapnuty(&self) -> bool {
        self.obraz.is_none_or(|s| s == slovo_obrazu(StavObrazu::Zapnuty))
    }

    /// Obrazovka patrí Domovu.
    pub fn bezi(&self) -> bool {
        matches!(
            self.faza,
            FazaTv::Uvolnena
                | FazaTv::Bezi { .. }
                | FazaTv::Ukoncuje { .. }
                | FazaTv::Konci { .. }
                | FazaTv::Odovzdava { .. }
        )
    }

    /// H67: Domov sa vzdal – ostáva stavová obrazovka KLÍČA (H302: len keď sa nedá spustiť, po pádoch nie).
    pub fn vzdany(&self) -> bool {
        matches!(self.faza, FazaTv::Vzdane)
    }

    /// H67: Domov od štartu krabičky už raz bežal.
    pub fn bezal(&self) -> bool {
        self.bezal
    }

    /// H67: meranie pri nečinnosti potrebuje obrazovku (film A6, tepelný pokus) – Domov zavretím vstupu dostane koniec,
    /// uloží obraz do `/run` (H62) a skončí; nie je to pád. Po meraní (alebo po klávese) ho hlavná slučka spustí znova
    /// s obrazom z pamäte. `obrazovka_klicu` = po konci Domova obrazovku otvorí KLÍČ (tepelný pokus). Inak nič
    /// (Domov nebeží, končí kvôli hybridu alebo už odovzdáva).
    pub fn odovzdaj_meraniu(&mut self, obrazovka_klicu: bool) {
        if self.hybrid.is_some() || self.meranie.is_some() {
            return;
        }
        self.faza = match std::mem::take(&mut self.faza) {
            FazaTv::Bezi { riadky, vstup, pid, .. } => {
                // koniec vstupu = `Koniec` v slučke Domova (aj v Nastaveniach, S3, IPTV, doplnkoch)
                drop(vstup);
                self.prehrava = false;
                self.meranie = Some(obrazovka_klicu);
                self.hlasenia.push(format!(
                    "TV (A8): Domov odovzdáva obrazovku meraniu pri nečinnosti ({}) – H67",
                    if obrazovka_klicu { "tepelný pokus" } else { "skúška prehrávania A6" }
                ));
                FazaTv::Odovzdava { riadky, pid, od: Instant::now() }
            }
            f => f,
        };
        // H109: Domov odovzdáva obrazovku – šetrič nikto nekreslí, zhasínanie ako bez neho
        self.zabudni_setric_bez_domova();
    }

    /// Jeden krok: `smie` = `domov=ano`, TV krabička, meranie, skúšky, skúška prehrávania a hybrid sú za nami.
    pub fn krok(&mut self, smie: bool) -> (Krok, Vec<String>) {
        self.ovladanie.pred_citanim(); // H497: zazvonenie Domova vybrať pred čítaním jeho riadkov
        let mut h = std::mem::take(&mut self.hlasenia);
        let faza = std::mem::take(&mut self.faza);
        let (faza, krok) = match faza {
            FazaTv::Caka if !smie || self.dalsi_pokus.is_some_and(|t| Instant::now() < t) => {
                (FazaTv::Caka, Krok::Nic)
            }
            FazaTv::Caka => {
                h.push("TV (A8): domovská obrazovka – obrazovku preberá Domov".into());
                (FazaTv::Uvolnena, Krok::UvolniObrazovku)
            }
            FazaTv::Uvolnena => {
                match spustenie::spusti_tv(
                    std::mem::take(&mut self.po_hybride),
                    std::mem::take(&mut self.po_merani),
                ) {
                    Ok((riadky, vstup, pid, budik)) => {
                        self.ovladanie.novy_domov(budik);
                        // H301: nový Domov má zameranie na S3 (H236) – pevný bod pre robota
                        self.pre_robota_riadok(crate::hyfa::DOMOV_START);
                        // nový proces Domova – stav obrazu dostane znova
                        self.obraz = None;
                        self.bezal = true;
                        let poistka = PoistkaDomova::nova(Instant::now());
                        (FazaTv::Bezi { riadky, vstup, pid, poistka }, Krok::Nic)
                    }
                    Err(e) => {
                        h.push(format!("TV (A8): Domov sa nespustil – {e}"));
                        (FazaTv::Vzdane, Krok::ObnovObrazovku)
                    }
                }
            }
            FazaTv::Bezi { riadky, mut vstup, pid, mut poistka } => {
                let teraz = Instant::now();
                let mut koniec = false;
                let mut opytat = false;
                let mut tep_otazka = false;
                loop {
                    match riadky.try_recv() {
                        Ok(r) => {
                            opytat |= poistka.riadok(&r, teraz);
                            if crate::hyfa::riadok_pre_hyfu(&r) {
                                self.pre_robota_riadok(&r);
                            }
                            match riadok_domova(&r) {
                                RiadokDomova::Vypnut => self.vypnut = true,
                                RiadokDomova::Prehravanie(p) => self.prehrava = p,
                                RiadokDomova::Zijem | RiadokDomova::LenPoistke => {}
                                RiadokDomova::Hybrid(j) => self.hybrid = Some((j.to_string(), teraz)),
                                RiadokDomova::Setric(n, cierna) => {
                                    // H164: zmena do denníka – pri skúške vidno, po koľkých minútach príde šetrič
                                    let novy = ((n > 0).then_some(n), cierna && n > 0);
                                    h.extend(zmena_setrica((self.setric, self.setric_cierna), novy));
                                    (self.setric, self.setric_cierna) = novy;
                                }
                                RiadokDomova::Opusteny(pid) => {
                                    h.push(format!(
                                        "TV (A8): opustený prehrávač pid {pid} – správca sleduje, či do {} s skončí",
                                        LEHOTA_OPUSTENEHO.as_secs()
                                    ));
                                    self.opustene.push((pid, teraz));
                                }
                                RiadokDomova::Predchladenie(u) => {
                                    if self.predchladenie.len() < NAJVIAC_UDALOSTI_PREDCHLADENIA {
                                        self.predchladenie.push(u);
                                    }
                                }
                                RiadokDomova::KlonZiadost => {
                                    h.push("TV (H327): žiadosť o kópiu systému z Nastavení".into());
                                    self.klon_ziadost = true;
                                }
                                RiadokDomova::KontrolaAktualizacie(z) => {
                                    self.kontrola_aktualizacie = self.kontrola_aktualizacie.max(Some(z))
                                }
                                RiadokDomova::Casovac(p) => self.casovac.push(p),
                                RiadokDomova::VypnutKrabicku(odkial) => {
                                    h.push(format!("TV (H376): žiadosť o vypnutie {}", odkial.popis()));
                                    self.vypnut_krabicku = Some(odkial);
                                }
                                RiadokDomova::ZmenaHlaseni => {
                                    h.push(
                                        "TV (H364): voľba hlásení chýb v Nastaveniach – platí hneď".into(),
                                    );
                                    crate::hlasenia_von::zabudni_suhlas();
                                }
                                RiadokDomova::Problem => crate::problem_hlasenie::dorucit_na_pozadi(),
                                RiadokDomova::Odpoved(r) => {
                                    h.push(format!("TV (H318): {r}"));
                                    if self.odpovede.len() < NAJVIAC_ODPOVEDI {
                                        self.odpovede.push(r.to_string());
                                    }
                                }
                                RiadokDomova::Zaznam(r) => h.push(format!("TV (A8): {r}")),
                            }
                        }
                        Err(mpsc::TryRecvError::Empty) => break,
                        Err(mpsc::TryRecvError::Disconnected) => {
                            koniec = true;
                            break;
                        }
                    }
                }
                // H48: Domov poslal `HYBRID` a končí zámerne – poistka H43 sa nepýta; keby neskončil včas (zaseknuté
                // ukončenie), KLÍČ jeho skupinu ukončí ako pri poistke a hybrid sa spustí po nej
                let hybrid_neskoncil = self
                    .hybrid
                    .as_ref()
                    .map(|(_, od)| teraz.saturating_duration_since(*od) >= LEHOTA_KONCA_PRED_HYBRIDOM);
                if koniec {
                    self.prehrava = false;
                    (FazaTv::Konci { od: Instant::now(), skupina: pid }, Krok::Nic)
                } else if hybrid_neskoncil == Some(true) {
                    h.push(format!(
                        "TV (A8): Domov po žiadosti o aplikáciu hybridu neskončil do {} s – ukončujem",
                        LEHOTA_KONCA_PRED_HYBRIDOM.as_secs()
                    ));
                    self.prehrava = false;
                    drop(vstup);
                    drop(riadky);
                    let (ukoncenie, prvy) = Ukoncenie::zacni(teraz);
                    if let KrokUkoncenia::Signal(s) = prvy {
                        signal_skupine(pid, s);
                    }
                    (FazaTv::Ukoncuje { skupina: pid, ukoncenie }, Krok::Nic)
                } else if hybrid_neskoncil.is_some() {
                    (FazaTv::Bezi { riadky, vstup, pid, poistka }, Krok::Nic)
                } else if let Some(z) = poistka.krok(teraz).or_else(|| {
                    // H343: tep – až po vybratí riadkov (odpoveď, ktorá čakala v rúre, sa neráta ako chýbajúca)
                    match poistka.tep.krok(teraz) {
                        crate::strazca_zivota::KrokTepu::Zlyhanie(z) => {
                            let d = format!("{} {} s", z.dovod, z.sekund);
                            // tretia obnova tepom za 10 min – obnova Domova nepomáha, riadený reštart krabičky
                            if let Some(dovod) = self.eskalacia.obnova(teraz, &d) {
                                self.restart_tepom = Some(dovod);
                            }
                            Some(Zlyhanie { sekund: z.sekund, dovod: z.dovod })
                        }
                        crate::strazca_zivota::KrokTepu::Opytaj => {
                            tep_otazka = true;
                            None
                        }
                        crate::strazca_zivota::KrokTepu::Nic => None,
                    }
                }) {
                    // H43: Domov neodpovedal – celá skupina (Domov aj prehrávač) sa ukončí, Domov sa spustí znova
                    h.push(format!("TV (A8): Domov neodpovedal {} s – obnovujem ({})", z.sekund, z.dovod));
                    self.prehrava = false;
                    drop(vstup);
                    drop(riadky);
                    let (ukoncenie, prvy) = Ukoncenie::zacni(teraz);
                    if let KrokUkoncenia::Signal(s) = prvy {
                        signal_skupine(pid, s);
                    }
                    (FazaTv::Ukoncuje { skupina: pid, ukoncenie }, Krok::Nic)
                } else {
                    use std::io::Write;
                    if opytat {
                        let _ = writeln!(vstup, "{OTAZKA_ZIJES}");
                    }
                    if tep_otazka {
                        let _ = writeln!(vstup, "{}", crate::strazca_zivota::OTAZKA_TEPU);
                    }
                    (FazaTv::Bezi { riadky, vstup, pid, poistka }, Krok::Nic)
                }
            }
            FazaTv::Ukoncuje { skupina, mut ukoncenie } => {
                let zive = zive_v_skupine(skupina);
                match ukoncenie.krok(Instant::now(), !zive.is_empty()) {
                    KrokUkoncenia::Cakaj => (FazaTv::Ukoncuje { skupina, ukoncenie }, Krok::Nic),
                    KrokUkoncenia::Signal(s) => {
                        h.push(format!(
                            "TV (A8): Domov neskončil do {} s – SIGKILL",
                            LEHOTA_SIGNALU.as_secs()
                        ));
                        signal_skupine(skupina, s);
                        (FazaTv::Ukoncuje { skupina, ukoncenie }, Krok::Nic)
                    }
                    k => {
                        if k == KrokUkoncenia::Opustena {
                            let stavy: String = zive.iter().collect();
                            h.push(format!(
                                "TV (A8): procesy Domova neskončili ani po SIGKILL (stav {stavy}) – opúšťam ich"
                            ));
                            // H343: opustené procesy Domova sa rátajú ako neúspešná obnova
                            if let Some(dovod) = self.eskalacia.obnova(
                                Instant::now(),
                                &format!("procesy Domova neskončili ani po SIGKILL, stav {stavy}"),
                            ) {
                                self.restart_tepom = Some(dovod);
                            }
                        }
                        crate::karta_pripojenie::uprac_po_domove(); // H489
                        // H48: Domov končil kvôli aplikácii hybridu – hybrid sa spustí (Domov až po ňom)
                        if self.odovzdaj_hybridu(&mut h) {
                            (FazaTv::Caka, Krok::ObnovObrazovku)
                        } else if let Some(krok) = self.odovzdaj_meraniu_hotove(&mut h) {
                            // H67: obrazovka pre meranie (Domov po ňom alebo po klávese znova, z pamäte)
                            (FazaTv::Caka, krok)
                        } else {
                            h.push(format!("TV (A8): Domov znova o {} s", OBNOVA_PO_POISTKE.as_secs()));
                            self.dalsi_pokus = Some(Instant::now() + OBNOVA_PO_POISTKE);
                            (FazaTv::Caka, Krok::ObnovObrazovku)
                        }
                    }
                }
            }
            FazaTv::Odovzdava { riadky, pid, od } => {
                // H67: Domov po zatvorení vstupu ukladá obraz a končí – riadky ešte do záznamu
                let teraz = Instant::now();
                let mut koniec = false;
                loop {
                    match riadky.try_recv() {
                        Ok(r) => {
                            if let RiadokDomova::Zaznam(r) = riadok_domova(&r) {
                                h.push(format!("TV (A8): {r}"));
                            }
                        }
                        Err(mpsc::TryRecvError::Empty) => break,
                        Err(mpsc::TryRecvError::Disconnected) => {
                            koniec = true;
                            break;
                        }
                    }
                }
                if koniec {
                    (FazaTv::Konci { od: teraz, skupina: pid }, Krok::Nic)
                } else if teraz.saturating_duration_since(od) >= LEHOTA_KONCA_PRED_HYBRIDOM {
                    h.push(format!(
                        "TV (A8): Domov po odovzdaní obrazovky meraniu neskončil do {} s – ukončujem",
                        LEHOTA_KONCA_PRED_HYBRIDOM.as_secs()
                    ));
                    drop(riadky);
                    let (ukoncenie, prvy) = Ukoncenie::zacni(teraz);
                    if let KrokUkoncenia::Signal(s) = prvy {
                        signal_skupine(pid, s);
                    }
                    (FazaTv::Ukoncuje { skupina: pid, ukoncenie }, Krok::Nic)
                } else {
                    (FazaTv::Odovzdava { riadky, pid, od }, Krok::Nic)
                }
            }
            FazaTv::Konci { od, skupina } if od.elapsed() < KONIEC_DOMOVA => {
                (FazaTv::Konci { od, skupina }, Krok::Nic)
            }
            FazaTv::Konci { skupina, .. } => {
                // H43: po skončení Domova nesmie ostať jeho prehrávač (držal by obrazovku aj dekodér)
                let zive = zive_v_skupine(skupina);
                if !zive.is_empty() {
                    signal_skupine(skupina, crate::sys::SIGKILL);
                    h.push(format!("TV (A8): po Domove ostali jeho procesy ({}) – SIGKILL", zive.len()));
                }
                crate::karta_pripojenie::uprac_po_domove(); // H489
                // H37: Domov skončil kvôli aplikácii hybridu – nie pád; stavová obrazovka ukáže prípravu hybridu
                if self.odovzdaj_hybridu(&mut h) {
                    (FazaTv::Caka, Krok::ObnovObrazovku)
                } else if let Some(krok) = self.odovzdaj_meraniu_hotove(&mut h) {
                    // H67: Domov skončil kvôli meraniu – nie pád (počet pokusov sa nemení)
                    (FazaTv::Caka, krok)
                } else {
                    // H302: pád – pauza z pamäte pádov (10 s … 5 min), Domov sa nevzdá navždy
                    let (pauza, v_okne) = self.pady.pad(Instant::now());
                    h.push(riadok_padu(self.pady.spolu, v_okne, pauza));
                    self.dalsi_pokus = Some(Instant::now() + pauza);
                    (FazaTv::Caka, Krok::ObnovObrazovku)
                }
            }
            FazaTv::Vzdane => (FazaTv::Vzdane, Krok::Nic),
        };
        self.faza = faza;
        self.zabudni_setric_bez_domova();
        (krok, h)
    }

    /// **H109 (nález kontroly H108 3):** šetrič (`SETRIC N`) platí len pre bežiaci Domov – keď Domov nebeží (skončil,
    /// ukončuje sa, odovzdáva obrazovku meraniu, čaká na nový pokus alebo sa vzdal), šetrič nikto
    /// nekreslí, tak zhasínanie ide podľa `zhasni=` a `vypni=` (chladný systém; predtým čierny až po „Zapnúť po“
    /// a vypnutý najskôr 30 min po ňom aj nad stavovou obrazovkou KLÍČA). Nový Domov šetrič ohlási znova
    /// (`riadok_setrica` – prvý riadok po štarte).
    fn zabudni_setric_bez_domova(&mut self) {
        if !matches!(self.faza, FazaTv::Bezi { .. }) {
            self.setric = None;
            self.setric_cierna = false;
        }
    }

    /// H43: tlačidlo ovládača pre poistku (ide aj do KLÍČA, nielen Domovu) – Domov (nie opakovanie pri podržaní)
    /// alebo podržané Späť (opakovanie). Bežiaci Domov dostane `ZIJES`; vzdaný Domov sa spustí znova;
    /// H302: Domov čakajúci po páde (pauza až 5 min) sa spustí hneď.
    pub fn tlacidlo_poistky(&mut self, t: Option<Tlacidlo>, opakovanie: bool) {
        if !matches!((t, opakovanie), (Some(Tlacidlo::Domov), false) | (Some(Tlacidlo::Spat), true)) {
            return;
        }
        match &mut self.faza {
            // H48: Domov po `HYBRID` končí zámerne – otázka `ZIJES` by nemala odpoveď (nie je to zaseknutie)
            FazaTv::Bezi { .. } if self.hybrid.is_some() => {}
            FazaTv::Bezi { vstup, poistka, .. } => {
                if poistka.tlacidlo(Instant::now(), self.prehrava) {
                    use std::io::Write;
                    let _ = writeln!(vstup, "{OTAZKA_ZIJES}");
                }
            }
            FazaTv::Vzdane => {
                self.pady.zabudni();
                self.dalsi_pokus = None;
                self.faza = FazaTv::Caka;
                self.hlasenia.push("TV (A8): tlačidlo Domov – Domov sa spúšťa znova".into());
            }
            // H302: Domov čaká po páde (pauza až 5 min) – tlačidlo Domov ho spustí hneď
            FazaTv::Caka if self.dalsi_pokus.is_some_and(|t| t > Instant::now()) => {
                self.pady.zabudni();
                self.dalsi_pokus = None;
                self.hlasenia
                    .push("TV (A8): tlačidlo Domov – Domov sa spúšťa hneď (bez pauzy po páde)".into());
            }
            _ => {}
        }
    }

    /// H43: kedy sa má hlavná slučka KLÍČA prebudiť kvôli poistke (lehota odpovede, ukončovanie procesov), H51 aj
    /// kvôli novému štartu Domova; `None` = nič sa nečaká (bez periodického budenia).
    pub fn termin(&self) -> Option<Instant> {
        // H198 N1: opustený prehrávač – pozrieť sa raz za sekundu
        let opusteny = (!self.opustene.is_empty()).then(|| Instant::now() + Duration::from_secs(1));
        let faza = self.termin_fazy();
        match (faza, opusteny) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn termin_fazy(&self) -> Option<Instant> {
        match &self.faza {
            // H48: Domov končí kvôli hybridu – prebudiť sa po lehote konca
            FazaTv::Bezi { .. } if let Some((_, od)) = &self.hybrid => Some(*od + LEHOTA_KONCA_PRED_HYBRIDOM),
            FazaTv::Bezi { poistka, .. } => Some(poistka.termin_s_tepom()),
            FazaTv::Ukoncuje { .. } => Some(Instant::now() + KONTROLA_UKONCENIA),
            // H67: Domov odovzdáva obrazovku meraniu – koniec procesu a uvoľnenie obrazovky načas
            FazaTv::Odovzdava { .. } => Some(Instant::now() + KONTROLA_UKONCENIA),
            FazaTv::Konci { od, .. } => Some(*od + KONIEC_DOMOVA),
            // H51: Domov znova po obnove (2 s) alebo po páde (10 s) načas – hlavná slučka v pokoji spí až 4 s
            // (05 RPi 400, 6. 12.: „Domov znova o 2 s“ 16:39:50, Domov až 16:39:54)
            FazaTv::Caka => self.dalsi_pokus.filter(|t| *t > Instant::now()),
            // H51: obrazovka je uvoľnená – Domov sa spustí v najbližšom kroku hneď, nie až po ďalšom tiku slučky
            FazaTv::Uvolnena => Some(Instant::now()),
            _ => None,
        }
    }

    /// H73: krok softvérovej hlasitosti (`HLASITOST hore|dole|ticho`) – Domov zmení úroveň prehrávača. `false` =
    /// Domov nebeží (hlasitosť sa nezmení).
    pub fn hlasitost(&mut self, k: crate::hlasitost::Krok) -> bool {
        let bezi = matches!(self.faza, FazaTv::Bezi { .. });
        self.posli(&crate::hlasitost::riadok_domovu(k));
        bezi
    }

    /// A8 (4. 12. 2026): stav obrazu podľa nečinnosti (aj po Vypnúť) pre bežiaci Domov – `OBRAZ …`, len pri zmene.
    ///
    /// **H101 (nález kontroly 1):** `setric` – „čierny“ prišiel zo zhasínania pri nečinnosti
    /// ([`crate::chlad::cierny_je_setric`]) a Domov hlásil šetrič (`SETRIC N`, N > 0) → `OBRAZ setric` (Domov ukáže
    /// šetrič); inak `OBRAZ cierny` – rovina zhasne (ochrana pamäte DDR R164, skúška zvuku H67).
    pub fn obraz(&mut self, s: StavObrazu, setric: bool) {
        // H173: „Čierna obrazovka“ – čierny obraz, nie šetrič
        let slovo = slovo_pokynu(s, setric && self.setric.is_some() && !self.setric_cierna);
        if matches!(self.faza, FazaTv::Bezi { .. }) && self.obraz != Some(slovo) {
            self.obraz = Some(slovo);
            self.posli(&format!("OBRAZ {slovo}"));
        }
    }

    /// **H89, H94:** zhasínanie TV so šetričom Domova: „čierny“ obraz = šetrič (rodinný album alebo Nočná orchidea)
    /// po minútach z riadku `SETRIC` ([`crate::chlad::Zhasinanie::so_setricom`] – vypnutý najskôr 30 min po začiatku
    /// šetriča); bez šetriča (`SETRIC 0`) `zhasni=` a `vypni=` ako doteraz. H109: šetrič len pri bežiacom Domove
    /// ([`RiadenieTv::zabudni_setric_bez_domova`]).
    pub fn zhasinanie(&self, z: crate::chlad::Zhasinanie) -> crate::chlad::Zhasinanie {
        // H173: „Čierna obrazovka“ – čierny po „Zapnúť po“, vypnutý podľa `vypni=` bez 30 min navyše
        if self.setric_cierna { z.len_cierny(self.setric) } else { z.so_setricom(self.setric) }
    }

    /// **H173 (N1):** na televízore je šetrič Domova (posledný `OBRAZ setric`) alebo čierny obraz šetriča „Čierna
    /// obrazovka“ – meranie pri nečinnosti (skúška A6) obrazovku nedostane, kým obraz nezhasne alebo sa nevypne.
    pub fn setric_na_obrazovke(&self) -> bool {
        let cierny = slovo_obrazu(StavObrazu::Cierny);
        matches!(self.faza, FazaTv::Bezi { .. })
            && match self.obraz {
                Some(s) if s == SLOVO_SETRIC => true,
                Some(s) => s == cierny && self.setric_cierna && self.setric.is_some(),
                None => false,
            }
    }

    /// **H162:** nový balík `_domov` od zberača v `/run` – bežiacemu Domovu riadok `DOMOV_ZBERAC` (existujúca rúra,
    /// žiadny časovač); Domov, ktorý nebeží, si balík prečíta pri štarte.
    pub fn domov_zo_zberaca(&mut self) {
        self.posli(crate::domov_zberaca::RIADOK_DOMOVU);
    }

    /// **H225:** zmena výstupu obrazu (udalosť jadra DRM `HOTPLUG=1`) – bežiacemu Domovu riadok [`RIADOK_HDMI`]
    /// (existujúca rúra); Domov znova zistí televízor (EDID), režim a stupnicu.
    pub fn hdmi_hotplug(&mut self) {
        self.posli(RIADOK_HDMI);
    }

    /// **H318:** otázka správcu systému pre bežiaci Domov (`OTAZKA …`, `OTAZKA_ZAVRI …`); `false` = Domov nebeží.
    pub fn otazka(&mut self, riadok: &str) -> bool {
        let bezi = matches!(self.faza, FazaTv::Bezi { .. });
        self.posli(riadok);
        bezi
    }

    /// **H318:** odpovede Domova na otázky od posledného volania.
    pub fn vezmi_odpovede(&mut self) -> Vec<String> {
        std::mem::take(&mut self.odpovede)
    }

    /// **H327:** Domov poslal žiadosť o kópiu systému z Nastavení od posledného volania.
    pub fn vezmi_klon_ziadost(&mut self) -> bool {
        std::mem::take(&mut self.klon_ziadost)
    }

    /// **H376:** Domov poslal žiadosť o vypnutie krabičky z Nastavení od posledného volania (H440: aj dlaždica).
    pub fn vezmi_vypnut_krabicku(&mut self) -> Option<crate::vypnutie::Odkial> {
        // H462: robot na meranie „stlačil napájanie“ – tá istá ponuka ako z Nastavení (kurzor na Vypnúť)
        std::mem::take(&mut self.vypnut_krabicku).or_else(|| {
            crate::robot_meranie::vezmi_napajanie().then_some(crate::vypnutie::Odkial::Nastavenia)
        })
    }

    /// **Fronta C bod 7:** príkazy časovača vypnutia od Domova od posledného volania (riadky Domovu: `otazka`).
    pub fn vezmi_casovac(&mut self) -> Vec<orchidea_tv::casovac::PrikazCasovaca> {
        std::mem::take(&mut self.casovac)
    }

    /// **H453:** Domov poslal „Skontrolovať teraz“ od posledného volania; výsledok mu ide [`Self::vysledok_aktualizacie`].
    pub fn vezmi_kontrolu_aktualizacie(&mut self) -> Option<Ziadost> {
        std::mem::take(&mut self.kontrola_aktualizacie)
    }

    /// **H453:** výsledok ručnej kontroly aktualizácie pre Domov (`AKTUALIZACIA_VYSLEDOK <slovo>`).
    pub fn vysledok_aktualizacie(&mut self, riadok: &str) {
        self.posli(riadok);
    }

    /// A8 (4. 12. 2026): Domov poslal `VYPNUT` od posledného volania.
    pub fn vezmi_vypnut(&mut self) -> bool {
        std::mem::take(&mut self.vypnut)
    }

    /// **H287:** udalosti predchladenia z Domova od posledného výberu (detail filmu, odložená práca na pozadí).
    pub fn vezmi_predchladenie(&mut self) -> Vec<crate::predchladenie::Udalost> {
        std::mem::take(&mut self.predchladenie)
    }

    /// **H198 N1:** treba riadený reštart pre opustený prehrávač? Hlavná slučka volá každé kolo (`zije` – stav
    /// procesu v `/proc`); dôvod raz.
    pub fn restart_po_opusteni(&mut self, teraz: Instant, zije: impl Fn(i32) -> bool) -> Option<String> {
        // H343: obnova Domova tepom opakovane nepomohla – dôvod raz
        if let Some(d) = self.restart_tepom.take() {
            return Some(d);
        }
        if self.opustene.is_empty() {
            return None;
        }
        rozhodni_opustene(&mut self.opustene, teraz, zije)
    }

    /// H37/H48: Domov skončil (sám alebo ukončený) po žiadosti `HYBRID` – žiadosť pre hlavnú slučku, Domov po
    /// hybride so zameraním na dlaždicu; nie je to pád (počet pokusov sa nemení). `false` = žiadosť nebola.
    fn odovzdaj_hybridu(&mut self, h: &mut Vec<String>) -> bool {
        let Some((jazyk, _)) = self.hybrid.take() else { return false };
        self.hybrid_pre_slucku = Some(jazyk);
        self.po_hybride = true;
        self.dalsi_pokus = None;
        h.push("TV (A8): Domov odovzdal obrazovku aplikácii hybridu (H37)".into());
        true
    }

    /// H67: Domov skončil kvôli meraniu pri nečinnosti – ďalší Domov s obrazom z `/run`, nie je to pád (počet pokusov
    /// sa nemení, bez čakania). Vráti krok pre obrazovku KLÍČA (`ObnovObrazovku` pri tepelnom pokuse), `None` =
    /// Domov neodovzdával.
    fn odovzdaj_meraniu_hotove(&mut self, h: &mut Vec<String>) -> Option<Krok> {
        let obrazovka_klicu = self.meranie.take()?;
        self.po_merani = true;
        self.dalsi_pokus = None;
        h.push(
            "TV (A8): Domov skončil – obrazovka pre meranie pri nečinnosti (H67); po ňom Domov z pamäte"
                .into(),
        );
        Some(if obrazovka_klicu { Krok::ObnovObrazovku } else { Krok::Nic })
    }

    /// H37: Domov skončil kvôli dlaždici aplikácie hybridu – kód jazyka Domova pre [`crate::hybrid::Riadenie`]
    /// (`spusti_z_domova`); po konci hybridu sa Domov spustí znova sám (`hybrid.hotovo()`).
    pub fn vezmi_hybrid(&mut self) -> Option<String> {
        self.hybrid_pre_slucku.take()
    }

    /// A8 (4. 12. 2026): Domov prehráva film – pre správcu systému činnosť (nezhasína obraz ani televízor).
    pub fn prehrava(&self) -> bool {
        self.prehrava && matches!(self.faza, FazaTv::Bezi { .. })
    }

    /// **H137:** PID bežiaceho procesu Domova (čas procesora do riadku `DOMOV_POKOJ`); `None` = Domov nebeží.
    pub fn pid(&self) -> Option<i32> {
        match &self.faza {
            FazaTv::Bezi { pid, .. } => Some(*pid),
            _ => None,
        }
    }

    /// **H137:** čo je na obrazovke Domova podľa posledného `OBRAZ` (riadok `DOMOV_POKOJ`): `domov`, `setric`,
    /// `cierny`, `vypnuty`.
    pub fn obraz_slovo(&self) -> &'static str {
        // slová riadku `OBRAZ`: zapnuty, cierny, vypnuty, setric
        match self.obraz {
            Some(s) if s != slovo_obrazu(StavObrazu::Zapnuty) => s,
            _ => "domov",
        }
    }

    fn posli(&mut self, r: &str) {
        use std::io::Write;
        if let FazaTv::Bezi { vstup, .. } = &mut self.faza {
            let _ = writeln!(vstup, "{r}");
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// **H208 (d7 kontroly H211):** prehrávač spustený z Domova dostane okraje TV, ktoré platili pre Domov
    /// (`KLIC_OKRAJE_TV` – OSD, titulky a číslo stanice v tej istej ploche).
    #[test]
    fn h208_prostredie_prehravaca_s_okrajmi() {
        let o = OkrajeTv { x: 44, y: 20 };
        *OKRAJE_OBRAZU.lock().unwrap_or_else(|e| e.into_inner()) = o;
        let p = prostredie_prehravaca();
        let v = p.iter().find(|(k, _)| *k == nt::PREMENNA_OKRAJE).map(|(_, v)| v.as_str());
        assert_eq!(v, Some("44,20"));
        assert_eq!(nt::stupnica_z_premennej(v).okraje, o);
        *OKRAJE_OBRAZU.lock().unwrap_or_else(|e| e.into_inner()) = OkrajeTv::ZIADNE;
    }

    /// **H168 (kontrola H178 d4):** režim obrazovky predošlého prehrávača smie ostať len pri tom istom filme (zmena
    /// stopy) – ďalší diel seriálu (iný podnázov) nie.
    #[test]
    fn h168_ten_isty_film_nie_dalsi_diel() {
        let u = |podnazov: &str, dlzka: u64| {
            let t = format!(
                "S3_ULOHA verzia=1 hls=1 dlzka_ms={dlzka} pokracovat_ms=- posun_prudu_ms=- dalsi=1\n\
                 S3_NAZOV nazov=Seri%C3%A1l podnazov={podnazov}\nS3_ADRESA http://a/b.m3u8?sig=x\nS3_KONIEC\n"
            );
            lyra_prud::UlohaS3::citaj(&mut std::io::Cursor::new(t.into_bytes())).unwrap()
        };
        assert!(ten_isty_film(&u("S1%20E1", 1_000), &u("S1%20E1", 1_000)), "zmena stopy");
        assert!(!ten_isty_film(&u("S1%20E1", 1_000), &u("S1%20E2", 1_000)), "ďalší diel");
        assert!(!ten_isty_film(&u("S1%20E1", 1_000), &u("S1%20E1", 2_000)), "iná dĺžka");
    }

    /// **H162:** dlaždica servera médií (S3) po poliach – zberač > karta `S3/…` > katalóg; zmena balíka zberača
    /// prekreslí dlaždicu (nové meno, Domov vráti prekreslenie), „nič“ vráti kartu, bez karty katalóg.
    #[test]
    fn h162_dlazdica_s3_prednost_zberaca_po_poliach() {
        use crate::domov_zberaca::{DlazdiceZberaca, Pole};
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
        let mut d = Domov::so_stupnicou(udaje(PocasieDomova::Bez), st);
        *KARTA_S3.lock().unwrap() =
            Some(crate::s3::DlazdicaKarty { meno: Some("Karta".into()), ikona: None });
        *DLAZDICE_ZBERACA.lock().unwrap() = Some(DlazdiceZberaca {
            s3: Pole { meno: Some("Kino".into()), ikona: None },
            ..Default::default()
        });
        assert!(matches!(nastav_dlazdicu_s3(&mut d), Akcia::Prekresli(_)));
        assert_eq!(d.vlastne_meno(Aplikacia::MedialnyServer), Some("Kino"));
        // vlastník zmenil meno na PC
        *DLAZDICE_ZBERACA.lock().unwrap() = Some(DlazdiceZberaca {
            s3: Pole { meno: Some("Moja aplikácia".into()), ikona: None },
            ..Default::default()
        });
        assert!(matches!(nastav_dlazdicu_s3(&mut d), Akcia::Prekresli(_)));
        assert_eq!(d.vlastne_meno(Aplikacia::MedialnyServer), Some("Moja aplikácia"));
        // „nič“ zo zberača → karta; bez karty → katalóg (žiadne vlastné meno)
        *DLAZDICE_ZBERACA.lock().unwrap() = None;
        let _ = nastav_dlazdicu_s3(&mut d);
        assert_eq!(d.vlastne_meno(Aplikacia::MedialnyServer), Some("Karta"));
        *KARTA_S3.lock().unwrap() = None;
        let _ = nastav_dlazdicu_s3(&mut d);
        assert_eq!(d.vlastne_meno(Aplikacia::MedialnyServer), None);
        // bez karty aj zberača: názov z textov a ikona z programu
        assert_eq!(d.meno_aplikacie(orchidea_tv::texty::Jazyk::Sk, Aplikacia::MedialnyServer), "Kinovna");
        assert!(d.ikona_aplikacie(Aplikacia::MedialnyServer).is_some());
    }

    /// **H162:** riadok správcu systému `DOMOV_ZBERAC` nie je tlačidlo (vstup slučky nevznikne – spracuje ho vlákno).
    #[test]
    fn h162_riadok_domov_zberac_nie_je_tlacidlo() {
        assert!(vstup_z_riadku(crate::domov_zberaca::RIADOK_DOMOVU).is_none());
        let mut r = RiadenieTv::nove();
        r.domov_zo_zberaca(); // Domov nebeží – nič sa nestane
        assert!(!r.bezi());
    }

    /// **H153 (nález H151):** register vlákna S3 – dvaja súčasne (skúška spojenia po štarte a otvorenie S3) spustia
    /// najviac jedno vlákno; druhý dostane to isté (správy idú do jedného kanála). Chyba spustenia sa nezapamätá.
    #[test]
    fn h153_jedine_vlakno_s3_na_proces() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::{Arc, Barrier};
        let register: Arc<Mutex<Option<mpsc::Sender<u32>>>> = Arc::new(Mutex::new(None));
        let spustenych = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = mpsc::channel::<u32>();
        let start = Arc::new(Barrier::new(2));
        let vlakna: Vec<_> = (0..2u32)
            .map(|i| {
                let (r, n, tx, b) = (register.clone(), spustenych.clone(), tx.clone(), start.clone());
                std::thread::spawn(move || {
                    b.wait();
                    let (t, nove) = jedine_vlakno_s3(
                        &*r,
                        |_| true,
                        || {
                            n.fetch_add(1, Ordering::SeqCst);
                            // spúšťanie trvá (karta, vlákno) – druhý medzitým príde
                            std::thread::sleep(Duration::from_millis(100));
                            Ok(tx)
                        },
                    )
                    .unwrap();
                    t.send(i).unwrap();
                    nove
                })
            })
            .collect();
        let nove: Vec<bool> = vlakna.into_iter().map(|v| v.join().unwrap()).collect();
        assert_eq!(spustenych.load(Ordering::SeqCst), 1, "jedno vlákno S3 na proces");
        assert_eq!(nove.iter().filter(|n| **n).count(), 1, "{nove:?}");
        drop(tx);
        let mut prislo: Vec<u32> = rx.try_iter().collect();
        prislo.sort();
        assert_eq!(prislo, [0, 1], "obaja posielajú do toho istého vlákna");
        // ďalší (hlavná slučka po čase) – to isté vlákno, nič nové
        let (_, nove) = jedine_vlakno_s3(&*register, |_| true, || panic!("nové vlákno S3 navyše")).unwrap();
        assert!(!nove);
        // chyba spustenia sa nezapamätá
        let prazdny: Mutex<Option<mpsc::Sender<u32>>> = Mutex::new(None);
        assert!(jedine_vlakno_s3(&prazdny, |_| true, || Err("karta".into())).is_err());
        let (t2, _r2) = mpsc::channel::<u32>();
        assert!(jedine_vlakno_s3(&prazdny, |_| true, || Ok(t2)).unwrap().1);
    }

    /// **H156 (nález H155 d3):** vlákno S3 spadlo (panika) – register drží jeho `Sender`, ale prijímač je preč. Pred
    /// H156 ho [`jedine_vlakno_s3`] vrátil ďalej (S3 do konca procesu neodpovedalo); teraz sa nahradí novým a
    /// riadok o panike je v zázname vlákna.
    #[test]
    fn h156_mrtve_vlakno_s3_sa_nahradi() {
        let d = std::env::temp_dir().join(format!("h156-panika-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let m = crate::s3::Priecinok(d.clone());
        crate::s3::uloz_adresu_servera(&m, "http://10.0.0.5:8096").unwrap();
        let (stx, srx) = mpsc::channel::<crate::s3::SpravaS3>();
        // klient sa nedá vytvoriť bez paniky – vlákno spadne pri prvom príkaze, ktorý ho potrebuje
        let tx = crate::s3::spusti_vlakno(
            m.clone(),
            Box::new(|_: &crate::s3::Priecinok| lyra_s3::Schopnosti::nove()),
            Box::new(|_, _, _| panic!("skúška H156 – panika vlákna S3")),
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        assert!(crate::s3::vlakno_zije(&tx));
        let register = Mutex::new(Some(tx.clone()));
        tx.send(crate::s3::PrikazS3::Domov).unwrap();
        let mut zaznam = Vec::new();
        while let Ok(s) = srx.recv_timeout(Duration::from_secs(10)) {
            if let crate::s3::SpravaS3::Zaznam(z) = s {
                zaznam.push(z);
            }
        }
        assert!(zaznam.iter().any(|z| z == crate::s3::PANIKA_VLAKNA_S3), "{zaznam:?}");
        // CI 9. 12. (emulovaný Cortex-A53): uzáver so `stx` sa pri rozvíjaní paniky zahodí skôr ako prijímač príkazov
        // – kanál záznamu je už zavretý, ale vlákno ešte „žije“; počkať najviac 5 s na koniec rozvíjania
        let koniec = std::time::Instant::now() + Duration::from_secs(5);
        while crate::s3::vlakno_zije(&tx) && std::time::Instant::now() < koniec {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!crate::s3::vlakno_zije(&tx), "vlákno po panike skončilo");
        let (novy, _r) = mpsc::channel::<crate::s3::PrikazS3>();
        let (t, nove) = jedine_vlakno_s3(&register, crate::s3::vlakno_zije, || Ok(novy)).unwrap();
        assert!(nove, "mŕtve vlákno nahradené novým");
        assert!(crate::s3::vlakno_zije(&t));
        let (t2, nove2) = jedine_vlakno_s3(&register, crate::s3::vlakno_zije, || panic!("navyše")).unwrap();
        assert!(!nove2 && crate::s3::vlakno_zije(&t2));
        let mut s3_vlakno = Some(tx);
        // slučka zahodí mŕtve vlákno (zaregistrované nové si vezme až z ozajstného registra procesu)
        vlakno_s3_z_pozadia(&mut s3_vlakno);
        assert!(s3_vlakno.as_ref().is_none_or(crate::s3::vlakno_zije));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn poloha_vod_z_riadku() {
        assert_eq!(poloha_z_priebehu("S3_PRIEBEH udalost=stop poloha_ms=123456"), Some(123_456));
        assert_eq!(poloha_z_priebehu("S3_ZMENA poloha_ms=5"), None);
        assert_eq!(poloha_z_priebehu("S3_PRIEBEH udalost=start"), None);
    }

    #[test]
    fn posun_casu_pre_iptv() {
        // 5. 12. 2026 12:00 UTC – SEČ (+1 h); 1. 7. 2026 12:00 UTC – SELČ (+2 h)
        assert_eq!(posun_miestneho_casu(1_796_472_000), 3600);
        assert_eq!(posun_miestneho_casu(1_782_907_200), 7200);
    }

    #[test]
    fn tlacidla_pre_prehravac_s3() {
        use Tlacidlo::*;
        let mut vsetky = vec![
            Hore,
            Dole,
            Vlavo,
            Vpravo,
            Ok,
            Spat,
            Domov,
            Ponuka,
            Prehraj,
            Pauza,
            PrehrajPauza,
            Stop,
            Dopredu,
            Dozadu,
            Dalsi,
            Predosly,
            HlasitostHore,
            HlasitostDole,
            Ticho,
            StranaHore,
            StranaDole,
            Zaciatok,
            Koniec,
            Zvuk,
            Titulky,
            Info,
            PredoslaStanica,
        ];
        vsetky.extend((0..=9).map(Cislo));
        vsetky.extend(
            [ovladac::Farba::Cervena, ovladac::Farba::Zelena, ovladac::Farba::Zlta, ovladac::Farba::Modra]
                .map(Farba),
        );
        for t in vsetky {
            let r = riadok_tlacidla_pre_prehravac(t);
            assert_eq!(tlacidlo_z_riadku(&r), Some(t), "{r}");
        }
        assert_eq!(riadok_tlacidla_pre_prehravac(Ok), "CEC 0");
    }

    #[test]
    fn miestny_cas_sec_a_selc() {
        // 29. 11. 2026 09:52 SEČ = 08:52 UTC (nedeľa)
        let (d, c) = miestny_cas(1_795_942_320);
        assert_eq!((d.rok, d.mesiac, d.den, d.den_v_tyzdni), (2026, 11, 29, 7));
        assert_eq!((c.hodina, c.minuta), (9, 52));
        // letný čas 2026: od 29. 3. 1:00 UTC do 25. 10. 1:00 UTC
        let (d, c) = miestny_cas(1_774_746_000); // 29. 3. 2026 1:00 UTC → 3:00 SELČ
        assert_eq!((d.mesiac, d.den, c.hodina), (3, 29, 3));
        let (_, c) = miestny_cas(1_774_745_999); // sekundu pred zmenou → 1:59 SEČ
        assert_eq!((c.hodina, c.minuta), (1, 59));
        let (d, c) = miestny_cas(1_792_890_000); // 25. 10. 2026 1:00 UTC → 2:00 SEČ
        assert_eq!((d.mesiac, d.den, c.hodina), (10, 25, 2));
        // prestupný deň a polnoc
        let (d, c) = miestny_cas(1_709_164_800 - 3600); // 29. 2. 2024 0:00 SEČ
        assert_eq!((d.rok, d.mesiac, d.den, c.hodina, c.minuta), (2024, 2, 29, 0, 0));
        for dni in [-1i64, 0, 1, 59, 365, 10_957, 20_786] {
            let (r, m, d) = datum_z_dni(dni);
            assert_eq!(dni_z_datumu(r, m, d), dni);
        }
    }

    /// **H406:** poistka HLS filmu IPTV – len po chybe nerozpoznaného kontajnera v behu, ktorý nehral; zavretý vstup
    /// ju zruší; druhý beh (HLS) už poistku nedá – najviac jeden pokus na film.
    #[test]
    fn h406_rozhodnutie_poistky_vod() {
        let u = lyra_prud::UlohaS3 {
            adresa: "http://tv.test/movie/ja/x/42.mkv".into(),
            hls: false,
            dlzka_ms: None,
            pokracovat_ms: None,
            posun_prudu_ms: None,
            useky: Vec::new(),
            dalsi_diel: false,
            popis: lyra_prud::PopisUlohy::default(),
            velkost_titulkov: 1,
            inteligentne_titulky: true,
            dalsi_automaticky: true,
            pozeras_este: false,
            predosly_diel: false,
            adresa_suboru: None,
            bez_servera: true,
            vyber: lyra_prud::VyberBezServera::default(),
        };
        let chyba = format!(
            "FILM_CHYBA S3: S3: chýba: {} (druh=hls zaciatok=234558544d33550a dlzka=nie) – x",
            lyra_prud::s3::NEZNAMY_KONTAJNER
        );
        let beh = BehS3 { chyba: Some(chyba.clone()), hralo: false };
        let (n, p) = rozhodni_poistku_vod(&u, &beh, false).expect("poistka");
        assert_eq!(p, lyra_prud::s3::PokusVod::ObsahHls);
        assert!(n.hls);
        assert_eq!(rozhodni_poistku_vod(&n, &beh, false), None, "druhý beh – už nie");
        assert_eq!(rozhodni_poistku_vod(&u, &beh, true), None, "vstup zavretý");
        assert_eq!(
            rozhodni_poistku_vod(&u, &BehS3 { chyba: Some(chyba), hralo: true }, false),
            None,
            "hralo"
        );
        assert_eq!(rozhodni_poistku_vod(&u, &BehS3::default(), false), None, "bez chyby (Stop)");
        let iny = BehS3 { chyba: Some("FILM_CHYBA S3: sieť: server odpovedal 404".into()), hralo: false };
        assert_eq!(rozhodni_poistku_vod(&u, &iny, false), None, "iná chyba");
    }

    /// **H413:** spätná cesta zapamätanej poistky – po chybe behu zapamätanou cestou jeden priamy beh (tá istá
    /// priama úloha); hralo, zastavené bez chyby a zavretý vstup nič. Slová denníka výsledku.
    #[test]
    fn h413_rozhodnutie_spatnej_cesty_vod() {
        use lyra_prud::s3::PokusVod;
        let u = lyra_prud::UlohaS3 {
            adresa: "http://tv.test/movie/meno/heslo/42.mkv".into(),
            hls: false,
            dlzka_ms: None,
            pokracovat_ms: None,
            posun_prudu_ms: None,
            useky: Vec::new(),
            dalsi_diel: false,
            popis: lyra_prud::PopisUlohy::default(),
            velkost_titulkov: 1,
            inteligentne_titulky: true,
            dalsi_automaticky: true,
            pozeras_este: false,
            predosly_diel: false,
            adresa_suboru: None,
            bez_servera: true,
            vyber: lyra_prud::VyberBezServera::default(),
        };
        let chyba = BehS3 { chyba: Some("FILM_CHYBA S3: sieť: server odpovedal 404".into()), hralo: false };
        let p = rozhodni_spatnu_cestu_vod(&u, PokusVod::PriponaM3u8, &chyba, false).expect("priamy beh");
        assert_eq!(p, u);
        assert_eq!(rozhodni_spatnu_cestu_vod(&u, PokusVod::ObsahHls, &chyba, true), None, "vstup zavretý");
        let hralo = BehS3 { chyba: None, hralo: true };
        assert_eq!(rozhodni_spatnu_cestu_vod(&u, PokusVod::PriponaM3u8, &hralo, false), None, "hralo");
        assert_eq!(
            rozhodni_spatnu_cestu_vod(&u, PokusVod::PriponaM3u8, &BehS3::default(), false),
            None,
            "bez chyby (Stop)"
        );
        assert_eq!(vysledok_behu(&hralo), "hra");
        assert_eq!(vysledok_behu(&chyba), "chyba");
        assert_eq!(vysledok_behu(&BehS3::default()), "zastavene");
    }

    #[test]
    fn poistka_prehravaca() {
        assert!(chyba_prehravaca("FILM_CHYBA dekodér: Invalid argument (os error 22)"));
        assert!(!chyba_prehravaca("FILM_ZVUK kodek=aac ramcov=0"));
        // H171: stanica odmietnutá serverom (4xx) – kód; iné chyby nie
        assert_eq!(
            stanica_odmietnuta("FILM_CHYBA prúd: vstup a výstup: sieť: server odpovedal 400"),
            Some(400)
        );
        assert_eq!(stanica_odmietnuta("FILM_CHYBA prúd: sieť: server adresu odmietol (403)"), Some(403));
        assert_eq!(stanica_odmietnuta("FILM_CHYBA prúd: vstup a výstup: sieť: server odpovedal 503"), None);
        assert_eq!(stanica_odmietnuta("FILM_CHYBA prúd: otvorenie trvá dlhšie ako 30 s"), None);
        assert_eq!(stanica_odmietnuta("FILM_UPOZORNENIE sieť: server odpovedal 404"), None);
        // H51b: nefatálne chyby prehrávača film nezastavia – len do záznamu
        for r in
            ["FILM_UPOZORNENIE OSD: Permission denied (os error 13)", "FILM_UPOZORNENIE titulky: zlý súbor"]
        {
            assert!(!chyba_prehravaca(r) && riadok_prehravaca_do_zaznamu(r), "{r}");
        }
        // termín poistky: bez Stop sa čaká bez obmedzenia, po Stop najviac POISTKA_PREHRAVACA
        let (tx, rx) = mpsc::channel::<Vstup>();
        let t0 = Instant::now() - POISTKA_PREHRAVACA;
        assert_eq!(prijmi_s_poistkou(&rx, Some(t0)).err(), Some(true));
        tx.send(Vstup::Koniec).unwrap();
        assert!(matches!(prijmi_s_poistkou(&rx, None), Ok(Vstup::Koniec)));
        drop(tx);
        assert_eq!(prijmi_s_poistkou(&rx, None).err(), Some(false));
    }

    /// **H196 D2:** poistka – SIGKILL 3 s po prvom Stop (ďalšie Stop odpočet nepredĺžia), opustenie 3 s po SIGKILL;
    /// Stop alebo Domov po SIGKILL opustenie neodložia (predtým nové SIGKILL a opustenie o 3 s ďalej).
    #[test]
    fn h196_poistka_prehravaca_nepredlzuje() {
        let t0 = Instant::now();
        let s = |ms: u64| t0 + Duration::from_millis(ms);
        let mut p = PoistkaPrehravaca::default();
        assert_eq!((p.od(), p.termin(), p.krok(s(60_000))), (None, None, KrokPoistky::Nic), "bez Stop nič");
        p.zastav(s(0));
        p.zastav(s(2_000));
        assert_eq!(p.termin(), Some(s(3_000)));
        assert_eq!(p.krok(s(2_999)), KrokPoistky::Nic);
        assert_eq!(p.krok(s(3_000)), KrokPoistky::Zabi);
        // vlastník stláča Stop pri zamrznutom obraze
        p.zastav(s(5_000));
        p.zastav(s(5_900));
        assert_eq!(p.od(), Some(s(3_000)));
        assert_eq!(p.krok(s(5_999)), KrokPoistky::Nic);
        assert_eq!(p.krok(s(6_000)), KrokPoistky::Opusti);
        assert_eq!(p.krok(s(9_000)), KrokPoistky::Opusti);
    }

    /// **H196 D1:** po opustení čítacie vlákno nič nepošle – ani riadok, ani koniec (opustený prehrávač, ktorý raz
    /// skončí, neukončí ďalší film); bez opustenia riadky a koniec ako doteraz.
    #[test]
    fn h196_citanie_opusteneho_mlci() {
        struct Rura(mpsc::Receiver<Vec<u8>>);
        impl std::io::Read for Rura {
            fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
                // blokuje ako rúra zaseknutého procesu; zatvorená = koniec
                let Ok(d) = self.0.recv() else { return Ok(0) };
                b[..d.len()].copy_from_slice(&d);
                Ok(d.len())
            }
        }
        let (tx, rx) = mpsc::channel::<Vstup>();
        let (zapis, rura) = mpsc::channel::<Vec<u8>>();
        let opusteny = citaj_vystup_prehravaca(Rura(rura), tx.clone(), "skuska-citania").unwrap();
        zapis.send(b"FILM_TEPLO cast=usek\n".to_vec()).unwrap();
        assert!(
            matches!(rx.recv_timeout(Duration::from_secs(5)), Ok(Vstup::Prehravac(r)) if r == "FILM_TEPLO cast=usek")
        );
        opusteny.store(true, Ordering::Relaxed);
        // proces v stave D sa raz vráti: posledný riadok a koniec výstupu
        zapis.send(b"FILM_VYSLEDOK stav=chyba\n".to_vec()).unwrap();
        drop(zapis);
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "nič po opustení");
        // bez opustenia koniec ako doteraz
        let (zapis, rura) = mpsc::channel::<Vec<u8>>();
        let _ = citaj_vystup_prehravaca(Rura(rura), tx, "skuska-citania").unwrap();
        drop(zapis);
        assert!(matches!(rx.recv_timeout(Duration::from_secs(5)), Ok(Vstup::PrehravacKoniec)));
    }

    /// **H196 D3, D7:** riadený reštart – opustený prehrávač živý 10 s po opustení alebo druhý opustený naraz; riadok
    /// Domova `OPUSTENY_PREHRAVAC pid=` – rozhoduje správca (H198 N1); do denníka na karte len zaseknutie a chyba.
    #[test]
    fn h196_restart_po_opusteni_a_dennik_karty() {
        // H198 N1: rozhoduje správca – živý 10 s po opustení, alebo dva živé naraz; skončený sa zabudne
        let t0 = Instant::now();
        let s = |n: u64| t0 + Duration::from_secs(n);
        let mut o = vec![(4321, t0)];
        assert_eq!(rozhodni_opustene(&mut o, s(9), |_| true), None);
        let d = rozhodni_opustene(&mut o, s(10), |_| true).expect("reštart");
        assert!(d.contains("pid 4321") && d.contains("10 s"), "{d}");
        assert!(o.is_empty(), "žiadosť raz");
        let mut o = vec![(4321, t0)];
        assert_eq!(rozhodni_opustene(&mut o, s(5), |_| false), None);
        assert!(o.is_empty(), "skončil – zabudnutý");
        assert_eq!(rozhodni_opustene(&mut o, s(60), |_| true), None);
        let mut o = vec![(4321, t0), (4400, s(3))];
        assert!(rozhodni_opustene(&mut o, s(4), |_| true).is_some_and(|d| d.starts_with("2 opustené")));
        let mut o = vec![(4321, t0), (4400, s(3))];
        assert_eq!(rozhodni_opustene(&mut o, s(4), |p| p == 4400), None, "prvý skončil – len jeden");
        // riadok Domova a správca (aj keď Domov po riadku skončí – riadky z kanála sa prečítajú pred koncom)
        assert_eq!(riadok_domova("OPUSTENY_PREHRAVAC pid=4321\r"), RiadokDomova::Opusteny(4321));
        for r in ["OPUSTENY_PREHRAVAC pid=1", "OPUSTENY_PREHRAVAC pid=x", "OPUSTENY_PREHRAVACpid=5"] {
            assert!(matches!(riadok_domova(r), RiadokDomova::Zaznam(_)), "{r}");
        }
        let mut r = RiadenieTv { opustene: vec![(4321, t0)], ..RiadenieTv::default() };
        assert!(r.termin().is_some_and(|t| t <= Instant::now() + Duration::from_secs(1)));
        assert_eq!(r.restart_po_opusteni(s(2), |_| true), None);
        assert!(r.restart_po_opusteni(s(11), |_| true).is_some());
        assert_eq!(r.restart_po_opusteni(s(12), |_| true), None);
        assert!(proces_zije(std::process::id() as i32));
        assert!(!proces_zije(i32::MAX));
        assert!(riadok_do_dennika_karty("FILM_ZASEKNUTIE etapa=kopia bez_pokroku_ms=3001 stav=stoji"));
        assert!(riadok_do_dennika_karty(
            "FILM_CHYBA prehrávač stojí 8 s (etapa kopia) – ukončený strážcom slučky"
        ));
        assert!(!riadok_do_dennika_karty("FILM_CHYBA sieť: https://server/x"), "adresy nikdy");
        assert!(!riadok_do_dennika_karty("FILM_TEPLO cast=usek"));
    }

    #[test]
    fn plagaty_s3_po_klavese() {
        let t0 = Instant::now();
        let ms = std::time::Duration::from_millis;
        // kláves práve stlačený → plagáty až o 400 ms; plagáty práve kreslené → najskôr o 800 ms
        assert_eq!(termin_plagatov(t0, t0 - ms(5000)), t0 + ms(400));
        assert_eq!(termin_plagatov(t0 - ms(5000), t0), t0 + ms(800));
    }

    /// H96: termín náhľadu ľavého menu v hostiteľovi – po každom klávese z relácie, ďalší kláves ho posunie alebo
    /// zruší; náhľad až po 300 ms bez klávesu (rýchly pohyb ho medzi klávesmi nevyvolá); slučka spí presne do
    /// termínu, bez termínu sa nebudí kvôli nemu; zhasnutie termín zruší.
    #[test]
    fn h96_termin_pokoja_menu() {
        let t0 = Instant::now();
        let ms = std::time::Duration::from_millis;
        let minuta = ms(60_000);
        let mut p = PokojMenu::default();
        assert_eq!((p.termin(), p.cakaj(minuta, t0)), (None, minuta), "bez termínu spánok do minúty");
        // rýchly pohyb – klávesy po 100 ms: termín sa posúva, náhľad medzi nimi nie
        for i in 0..3 {
            p.po_klavese(t0 + ms(100 * i), Some(300));
            assert_eq!(p.nahlad(t0 + ms(100 * i + 99), true), None);
        }
        assert_eq!(p.termin(), Some(t0 + ms(500)));
        assert_eq!(p.cakaj(minuta, t0 + ms(250)), ms(250), "slučka spí presne do termínu");
        assert_eq!(p.cakaj(ms(100), t0 + ms(250)), ms(100), "skorší termín (minúta, plagáty) ostáva");
        assert_eq!(p.nahlad(t0 + ms(499), true), None);
        assert_eq!(p.nahlad(t0 + ms(500), true), Some(t0 + ms(500)), "po 300 ms pokoja");
        assert_eq!((p.termin(), p.cakaj(minuta, t0 + ms(600))), (None, minuta), "raz – potom bez budenia");
        // kláves bez pokoja (dolná skupina, obsah, ▶) termín zruší
        p.po_klavese(t0, Some(300));
        p.po_klavese(t0 + ms(100), None);
        assert_eq!(p.nahlad(t0 + ms(10_000), true), None);
        p.po_klavese(t0, Some(300));
        p.zrus();
        assert_eq!(p.termin(), None, "zhasnutý obraz");
        assert!(riadok_nahladu("S3", t0, true).starts_with("TV vstup (S3, náhľad menu): pokoj → obraz "));
    }

    /// H96: hostiteľ S3 s reláciou – klávesy v menu každých 100 ms (Filmy, Seriály, Moje zoznamy) nevyvolajú náhľad
    /// ani žiadosť servera; po 300 ms pokoja jeden náhľad poslednej časti (zameranie ostáva v menu); dolná skupina
    /// bez termínu; ▶ po náhľade do obsahu bez ďalšieho termínu.
    #[test]
    fn h96_s3_rychly_pohyb_jeden_nahlad() {
        use orchidea_tv::Kluc;
        let t0 = Instant::now();
        let ms = std::time::Duration::from_millis;
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, VelkostPisma::Bezne));
        let (mut r, _) = crate::s3::RelaciaS3::nova(st, 1.0);
        let domov = lyra_s3::typy::rozober_domov(
            br#"{"blocks":[{"id":"b1","type":"row","item_ids":["m1"]}],
                "items":{"m1":{"id":"m1","kind":"movie","title":"A","images":{"poster":"/i/1"}}}}"#,
        )
        .unwrap();
        r.sprava(crate::s3::SpravaS3::Domov(orchidea_tv::s3::UdalostDomovaS3::Udaje(Box::new(domov))));
        let mut p = PokojMenu::default();
        // hostiteľ: kláves → relácia → termín z relácie
        let kluc = |r: &mut crate::s3::RelaciaS3, p: &mut PokojMenu, k: Kluc, t: Instant| {
            let v = r.kluc(k);
            p.po_klavese(t, r.potrebny_pokoj());
            v
        };
        // H190: Ponuka na karte Domova S3 = Obľúbené – ľavé menu ◀
        kluc(&mut r, &mut p, Kluc::Vlavo, t0);
        assert_eq!(p.termin(), None, "menu na otvorenej časti");
        for i in 1..=3 {
            let v = kluc(&mut r, &mut p, Kluc::Dole, t0 + ms(100 * i));
            assert!(v.prikazy.is_empty(), "pohyb bez siete: {:?}", v.prikazy);
            assert_eq!(p.nahlad(t0 + ms(100 * i + 99), true), None, "bez pokoja náhľad nie");
        }
        let t = p.nahlad(t0 + ms(600), true).expect("náhľad po pokoji");
        assert_eq!(t, t0 + ms(600));
        let v = r.pokoj();
        assert_eq!(v.prikazy, vec![crate::s3::PrikazS3::Zoznamy], "len posledná časť (Moje zoznamy)");
        assert!(r.potrebny_pokoj().is_none() && p.termin().is_none());
        // H172: Obľúbené a Náhodný výber majú náhľad (termín); Filtre, Hľadať a dolná skupina bez termínu
        for i in 0..3 {
            kluc(&mut r, &mut p, Kluc::Dole, t0 + ms(700 + i));
            assert_eq!(p.termin().is_some(), i < 2, "{i}");
        }
        // späť na Filmy a ▶ – náhľad a do obsahu, termín zrušený
        for i in 0..5 {
            kluc(&mut r, &mut p, Kluc::Hore, t0 + ms(800 + i));
        }
        assert!(p.termin().is_some());
        let v = kluc(&mut r, &mut p, Kluc::Vpravo, t0 + ms(900));
        assert!(v.prikazy.iter().any(|x| matches!(x, crate::s3::PrikazS3::Polozky(_))), "{:?}", v.prikazy);
        assert_eq!(p.termin(), None, "zameranie v obsahu");
    }

    #[test]
    fn riadky_prehravaca_s3_do_zaznamu() {
        assert!(riadok_prehravaca_do_zaznamu("FILM subor=s3 sirka=1920"));
        assert!(riadok_prehravaca_do_zaznamu("S3_PRIEBEH udalost=start poloha_ms=1000"));
        assert!(riadok_prehravaca_do_zaznamu("S3_NOVA_ADRESA poloha_ms=60000"));
        assert!(!riadok_prehravaca_do_zaznamu("S3_ADRESA https://s/x?sig=1"));
        assert!(!riadok_prehravaca_do_zaznamu("S3_ULOHA verzia=1 hls=0"));
        assert!(!riadok_prehravaca_do_zaznamu("FILM_CHYBA spojenie s https://s/x"));
        // R439
        assert!(riadok_prehravaca_do_zaznamu("S3_ZMENA poloha_ms=1 zvuk=2 titulky=-"));
        assert!(riadok_prehravaca_pre_vlakno("S3_DALSI") && !riadok_prehravaca_pre_vlakno("S3_ADRESA x"));
        assert!(riadok_prehravaca_pre_vlakno("S3_PREDOSLY"), "H478");
        assert!(!riadok_prehravaca_pre_vlakno("FILM subor=s3"));
        // S3-6 (d): meranie siete len vláknu
        assert!(riadok_prehravaca_pre_vlakno("S3_SIET cas_ms=2000 bajtov=1048576 volne=1"));
        assert!(!riadok_prehravaca_do_zaznamu("S3_SIET cas_ms=2000 bajtov=1048576 volne=1"));
    }

    /// H36: druh pohybu na Domove v riadku merania – posun v rade, zmena radu, posun obrazovky; celé kreslenie
    /// (prvý obraz, iná obrazovka predtým) je len „Domov“.
    #[test]
    fn druh_pohybu_h36() {
        assert_eq!(druh_pohybu(false, None, (0.0, 400.0)), "Domov");
        assert_eq!(druh_pohybu(false, Some((0.0, 400.0)), (0.0, 500.0)), "Domov");
        assert_eq!(druh_pohybu(true, None, (0.0, 400.0)), "Domov");
        assert_eq!(druh_pohybu(true, Some((0.0, 400.0)), (0.0, 400.0)), "Domov, v rade");
        assert_eq!(druh_pohybu(true, Some((0.0, 400.0)), (0.0, 600.0)), "Domov, zmena radu");
        assert_eq!(druh_pohybu(true, Some((0.0, 400.0)), (214.8, 600.0)), "Domov, posun obrazovky");
    }

    /// H27: meranie odozvy s falošným časom – časti sedia, riadok pri pomalom a pri každom 10. obraze, kláves
    /// bez obrazu sa nemeria.
    #[test]
    fn meranie_odozvy_h27() {
        let t0 = Instant::now();
        let ms = |x: u64| t0 + Duration::from_millis(x);
        let mut s = SledovanieOdozvy::default();
        // bez klávesu žiadny riadok (minúta, správa siete)
        assert_eq!(s.obraz("Domov", ms(0), ms(5)), None);
        s.prijaty(ms(0));
        s.vybrany(ms(40));
        let r = s.obraz("Domov", ms(240), ms(250)).expect("pomalé – riadok");
        assert_eq!(
            r,
            "TV vstup (Domov): kláves → obraz 250 ms (čítanie 40 ms, kreslenie 200 ms, prenos 10 ms)"
        );
        // druhý obraz po tom istom klávese už nie je odozva
        assert_eq!(s.obraz("Domov", ms(260), ms(270)), None);
        // rýchle klávesy: riadok až pri 10. obraze
        let mut riadky = Vec::new();
        for i in 1..=9u64 {
            let t = 1000 * i;
            s.prijaty(ms(t));
            s.vybrany(ms(t + 1));
            riadky.extend(s.obraz("Nastavenia", ms(t + 20), ms(t + 22)));
        }
        assert_eq!(
            riadky,
            vec![
                "TV vstup (Nastavenia): kláves → obraz 22 ms (čítanie 1 ms, kreslenie 19 ms, prenos 2 ms)"
                    .to_string()
            ]
        );
        // kláves bez obrazu (okraj zoznamu) a neskorší obraz z iného dôvodu sa nemeria
        s.prijaty(ms(20_000));
        s.vybrany(ms(20_000));
        assert_eq!(s.obraz("Domov", ms(26_000), ms(26_001)), None);
        // dva klávesy vo fronte: druhý čakal, kým sa vybavil prvý
        s.prijaty(ms(30_000));
        s.prijaty(ms(30_010));
        s.vybrany(ms(30_001));
        assert_eq!(s.obraz("Počasie", ms(30_100), ms(30_105)), None, "105 ms – rýchly");
        s.vybrany(ms(30_105));
        let r = s.obraz("Počasie", ms(30_300), ms(30_310)).expect("pomalé");
        assert!(r.contains("obraz 300 ms (čítanie 95 ms, kreslenie 195 ms, prenos 10 ms)"), "{r}");
        // fronta nerastie donekonečna
        for i in 0..100 {
            s.prijaty(ms(40_000 + i));
        }
        assert_eq!(s.prijate.len(), 64);
    }

    /// H57: zlúčené klávesy – meria sa od najstaršieho klávesu bez obrazu, počet za zátvorkou; obraz po údajoch zo
    /// siete to povie; začiatok riadku ostáva ako v H27.
    #[test]
    fn meranie_zlucenych_klavesov_h57() {
        let t0 = Instant::now();
        let ms = |x: u64| t0 + Duration::from_millis(x);
        let mut s = SledovanieOdozvy::default();
        // tri klávesy prišli počas kreslenia predošlého obrazu – vybavené naraz, jedno kreslenie
        s.prijaty(ms(0));
        s.prijaty(ms(100));
        s.prijaty(ms(200));
        s.vybrany(ms(250));
        s.zluceny(ms(251));
        s.zluceny(ms(252));
        assert!(s.prijate.is_empty());
        let r = s.obraz("IPTV", ms(430), ms(433)).expect("pomalé");
        assert_eq!(
            r,
            "TV vstup (IPTV): kláves → obraz 433 ms (čítanie 250 ms, kreslenie 180 ms, prenos 3 ms) · zlúčených \
             klávesov 3"
        );
        // ďalší obraz už nie je odozva; nový kláves meria znova od 1
        assert_eq!(s.obraz("IPTV", ms(500), ms(503)), None);
        s.prijaty(ms(1000));
        s.vybrany(ms(1000));
        let r = s.obraz("IPTV", ms(1180), ms(1183)).unwrap();
        assert!(!r.contains("zlúčených"), "{r}");
        // zlúčenie bez vybraného klávesu (odložený kláves) začne meranie
        s.prijaty(ms(2000));
        s.zluceny(ms(2010));
        assert_eq!(s.vybrany, Some((ms(2000), ms(2010))));
        let _ = s.obraz("S3", ms(2020), ms(2021));
        // OK otvorí domov servera: obraz až po správe zo siete – čakanie na údaje v riadku
        s.prijaty(ms(3000));
        s.vybrany(ms(3001));
        s.sprava(ms(3900));
        let r = s.obraz("S3", ms(3901), ms(4300)).unwrap();
        assert!(r.starts_with(
            "TV vstup (S3): kláves → obraz 1300 ms (čítanie 1 ms, kreslenie 900 ms, prenos 399 ms)"
        ));
        assert!(r.ends_with(" · údaje po 899 ms"), "{r}");
        // správa bez čakajúceho klávesu nič nemení
        s.sprava(ms(5000));
        assert_eq!(s.udaje, None);
    }

    /// H57: zo zásobníka kanála sa berú len čakajúce smerové klávesy (tlačidlá aj šípky klávesnice); prvá iná správa
    /// sa odloží a ďalšie ostanú v kanáli; odložený kláves sa zmeria až pri spracovaní.
    #[test]
    fn zlucenie_smerovych_klavesov_h57() {
        let (tx, rx) = mpsc::channel();
        for x in [
            Vstup::Tlacidlo(Tlacidlo::Dole),
            Vstup::Klaves(108, 0), // KEY_DOWN
            Vstup::Tlacidlo(Tlacidlo::StranaDole),
            Vstup::Tlacidlo(Tlacidlo::Ok),
            Vstup::Tlacidlo(Tlacidlo::Dole),
        ] {
            tx.send(x).unwrap();
        }
        let mut navyse = None;
        assert_eq!(dalsi_smerovy_kluc(&rx, &mut navyse), Some(Kluc::Dole));
        assert_eq!(dalsi_smerovy_kluc(&rx, &mut navyse), Some(Kluc::Dole));
        assert_eq!(dalsi_smerovy_kluc(&rx, &mut navyse), Some(Kluc::StranaDole));
        // OK sa odloží, za ním už nič (poradie klávesov ostáva)
        assert_eq!(dalsi_smerovy_kluc(&rx, &mut navyse), None);
        assert!(matches!(navyse, Some(Vstup::Tlacidlo(Tlacidlo::Ok))));
        assert_eq!(dalsi_smerovy_kluc(&rx, &mut navyse), None);
        assert!(matches!(z_odlozenych(&mut navyse), Some(Vstup::Tlacidlo(Tlacidlo::Ok))));
        assert!(navyse.is_none());
        assert_eq!(dalsi_smerovy_kluc(&rx, &mut navyse), Some(Kluc::Dole));
        // prázdny kanál – nič sa nečaká
        let t = Instant::now();
        assert_eq!(dalsi_smerovy_kluc(&rx, &mut navyse), None);
        assert!(navyse.is_none() && t.elapsed() < Duration::from_millis(100));
        // správa siete sa odloží (spracuje sa po kreslení)
        tx.send(Vstup::Pocasie(None)).unwrap();
        assert_eq!(dalsi_smerovy_kluc(&rx, &mut navyse), None);
        assert!(matches!(navyse, Some(Vstup::Pocasie(None))));
        assert!(smerove(Tlacidlo::Vlavo) && !smerove(Tlacidlo::Spat) && !smerove(Tlacidlo::Cislo(1)));
    }

    /// H57: zlúčené posuny zamerania na Domove – jedna oblasť (zjednotenie) na obrazovke je bod po bode rovnaká ako
    /// celé kreslenie po poslednom klávese (720p, 1080p, 4K na x86-64; 4 veľkosti písma – Mozaika aj po radoch).
    #[test]
    fn zlucene_posuny_domova_h57() {
        let v = Vzhlad {
            tema: orchidea_vzhlad::tema::TEMY[0],
            pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
            jazyk: orchidea_tv::texty::Jazyk::Sk,
        };
        let mut rezimy = vec![2.0 / 3.0, 1.0];
        if cfg!(target_arch = "x86_64") {
            rezimy.push(2.0);
        }
        for mierka in rezimy {
            for vp in VelkostPisma::VSETKY {
                let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
                let mut d = Domov::so_stupnicou(udaje(PocasieDomova::Bez), st);
                let mut p = kreslenie::podklad(&d, &v, mierka);
                let cela = orchidea_tv::navigacia::Obdlznik::novy(0.0, 0.0, PLOCHA.0, PLOCHA.1);
                let (_, prvy) = kreslenie::oblast(&d, &v, &mut p, cela);
                let (sirka, vyska) = (prvy.sirka, prvy.vyska);
                let mut tv = prvy.body;
                let mut radov = 0;
                // rady klávesov (podržaná šípka): vpravo cez rad, dole cez rady (aj posun obrazovky), späť hore
                for rad in
                    [&[Kluc::Vpravo; 3][..], &[Kluc::Dole; 4][..], &[Kluc::Hore, Kluc::Vlavo, Kluc::Hore][..]]
                {
                    let meno = format!("mierka {mierka} {vp:?} {rad:?}");
                    let mut oblast: Option<orchidea_tv::navigacia::Obdlznik> = None;
                    for kl in rad {
                        match d.udalost(Udalost::Kluc(*kl)) {
                            Akcia::Nic => {}
                            Akcia::Prekresli(o) => oblast = Some(oblast.map_or(o, |a| zjednot(a, o))),
                            a => panic!("{meno}: {a:?}"),
                        }
                    }
                    let Some(oblast) = oblast else { continue };
                    let (r, vyrez) = kreslenie::oblast(&d, &v, &mut p, oblast);
                    let x0 = (r.x * mierka).round().max(0.0) as usize;
                    let y0 = (r.y * mierka).round().max(0.0) as usize;
                    let mut pamat = vec![0u8; sirka * vyska * 4];
                    for (i, b) in tv.iter().enumerate() {
                        pamat[i * 4..i * 4 + 4].copy_from_slice(&b.to_le_bytes());
                    }
                    prenes_do(&mut pamat, sirka * 4, sirka, vyska, &vyrez, x0, y0);
                    for (i, b) in tv.iter_mut().enumerate() {
                        *b = u32::from_le_bytes(pamat[i * 4..i * 4 + 4].try_into().unwrap());
                    }
                    let cele = kreslenie::domov(&d, &v, mierka).p.body;
                    let rozdiel = tv.iter().zip(cele.iter()).filter(|(a, b)| a != b).count();
                    assert_eq!(rozdiel, 0, "{meno}: {rozdiel} bodov iných ako celé kreslenie");
                    radov += 1;
                }
                assert!(radov >= 2, "mierka {mierka} {vp:?}: zlúčených radov {radov}");
            }
        }
    }

    /// H57: meranie pred/po na x86 (len ručne: `cargo test --release -p sklenik-klic -- --ignored --nocapture
    /// h57_cas_pred_po`) – medián z 15 po zahriatí, 1080p, Bežné písmo. Prenos do „obrazového buffra“ v RAM (na
    /// krabičke je buffer v pamäti s kombinovaným zápisom – pomer sa líši, poradie nie).
    #[test]
    #[ignore]
    fn h57_cas_pred_po() {
        let median = |f: &mut dyn FnMut()| {
            f();
            let mut t: Vec<f64> = (0..15)
                .map(|_| {
                    let z = Instant::now();
                    f();
                    z.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            t.sort_by(f64::total_cmp);
            t[7]
        };
        let v = Vzhlad {
            tema: orchidea_vzhlad::tema::TEMY[0],
            pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
            jazyk: orchidea_tv::texty::Jazyk::Sk,
        };
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
        let (sirka, vyska) = (1920usize, 1080usize);
        let mut buffer = vec![0u8; sirka * vyska * 4];
        // 1) kláves v okne Počasia: predtým nové plátno + kópia celého podkladu + celý prenos; teraz obdĺžnik okna
        let d = Domov::so_stupnicou(udaje(PocasieDomova::Bez), st);
        let podklad = kreslenie::podklad_pocasia(&d, &v, 1.0).p.body;
        let mut w = orchidea_tv::pocasie::OknoPocasia::nove(kraje_obce(v.jazyk), false);
        w.kluc(Kluc::Ok);
        let pred = median(&mut || {
            let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(PLOCHA.0, PLOCHA.1, 1.0, 0);
            k.p.body.copy_from_slice(&podklad);
            let k = kreslenie::pocasie_na_podklade(k, &d, &v, &w);
            prenes_do(&mut buffer, sirka * 4, sirka, vyska, &k.p, 0, 0);
        });
        let mut k = Some(orchidea_vzhlad::kreslic::Kreslic::novy(PLOCHA.0, PLOCHA.1, 1.0, 0));
        let r = obdlznik_bodov(kreslenie::oblast_okna_pocasia(&d), 1.0, sirka, vyska);
        let po = median(&mut || {
            let mut x = k.take().unwrap();
            obnov_obdlznik(&mut x.p.body, &podklad, sirka, r);
            let x = kreslenie::pocasie_na_podklade(x, &d, &v, &w);
            prenes_obdlznik_do(&mut buffer, sirka * 4, sirka, vyska, &x.p, r, 0);
            k = Some(x);
        });
        println!(
            "Počasie, kláves v okne: predtým {pred:.1} ms, teraz {po:.1} ms (okno {}×{} bodov)",
            r.2 - r.0,
            r.3 - r.1
        );
        // 2) pohyb v ľavom menu S3: celé kreslenie + prenos; pás (H53: obsah + celé menu); pás s podložkami z pamäte
        let domov = lyra_s3::typy::rozober_domov(
            br#"{"blocks":[{"id":"b1","type":"row","item_ids":["m1","m2","m3"]},
                {"id":"b2","type":"row","layout":"poster","item_ids":["m2","m3"]}],
                "items":{"m1":{"id":"m1","kind":"movie","title":"Alfa","images":{"poster":"/i/1"}},
                         "m2":{"id":"m2","kind":"movie","title":"Beta","images":{"poster":"/i/2"}},
                         "m3":{"id":"m3","kind":"series","title":"Gama","images":{"poster":"/i/3"}}}}"#,
        )
        .unwrap();
        let (mut r3, _) = crate::s3::RelaciaS3::nova(st, 1.0);
        r3.sprava(crate::s3::SpravaS3::Domov(orchidea_tv::s3::UdalostDomovaS3::Udaje(Box::new(domov))));
        r3.kluc(Kluc::Vlavo);
        let mut smer = Kluc::Hore;
        let cele = median(&mut || {
            let k = r3.kresli(&v).unwrap();
            prenes_do(&mut buffer, sirka * 4, sirka, vyska, &k.p, 0, 0);
        });
        let menu = orchidea_tv::s3::menu_s3(st, orchidea_tv::s3::PolozkaNavigacie::Domov, true);
        let k = r3.kresli(&v).unwrap();
        // H53 kreslil pri každom pohybe obsah + celé menu (podložky s tieňom aj položky) na plátno pásu
        let mut stary = None;
        let pas_h53 = median(&mut || {
            let mut p = crate::pas_menu::PasMenu::z_obrazovky(&k, menu.oblast(), stary.take()).unwrap();
            let (x, x0, y0) = p.kresli(&menu, &v).unwrap();
            prenes_do(&mut buffer, sirka * 4, sirka, vyska, x, x0, y0);
            stary = Some(p);
        });
        let pas = median(&mut || {
            smer = if smer == Kluc::Dole { Kluc::Hore } else { Kluc::Dole };
            assert_eq!(r3.kluc(smer).krok, crate::s3::KrokS3::KresliMenu);
            let (x, x0, y0) = r3.kresli_menu(&v).unwrap();
            prenes_do(&mut buffer, sirka * 4, sirka, vyska, x, x0, y0);
        });
        println!(
            "S3, pohyb v ľavom menu: celé {cele:.1} ms, pás H53 (obsah + celé menu) {pas_h53:.1} ms, pás H57 \
             (podložky z pamäte) {pas:.1} ms"
        );
        // 3) Domov: tri posuny zamerania – tri oblasti (predtým) a jedna zjednotená (H57)
        let mut d = Domov::so_stupnicou(udaje(PocasieDomova::Bez), st);
        let mut p = kreslenie::podklad(&d, &v, 1.0);
        let cela = orchidea_tv::navigacia::Obdlznik::novy(0.0, 0.0, PLOCHA.0, PLOCHA.1);
        let _ = kreslenie::oblast(&d, &v, &mut p, cela);
        let mut tam = true;
        let mut tri = |zjednotit: bool| {
            let kl = if tam { Kluc::Vpravo } else { Kluc::Vlavo };
            tam = !tam;
            let mut oblasti = Vec::new();
            for _ in 0..3 {
                if let Akcia::Prekresli(o) = d.udalost(Udalost::Kluc(kl)) {
                    oblasti.push(o);
                }
            }
            if zjednotit && let Some(&a) = oblasti.first() {
                oblasti = vec![oblasti.iter().fold(a, |x, &y| zjednot(x, y))];
            }
            for o in oblasti {
                let (r, x) = kreslenie::oblast(&d, &v, &mut p, o);
                prenes_do(&mut buffer, sirka * 4, sirka, vyska, &x, r.x as usize, r.y as usize);
            }
        };
        let pred = median(&mut || tri(false));
        let po = median(&mut || tri(true));
        println!("Domov, tri posuny zamerania: tri oblasti {pred:.1} ms, jedna zjednotená {po:.1} ms");
    }

    /// H57: oblasť zlúčených posunov zamerania na Domove obsahuje všetky.
    #[test]
    fn zjednotenie_oblasti_h57() {
        use orchidea_tv::navigacia::Obdlznik;
        let o = zjednot(Obdlznik::novy(100.0, 200.0, 50.0, 40.0), Obdlznik::novy(300.0, 150.0, 20.0, 20.0));
        assert_eq!((o.x, o.y, o.w, o.h), (100.0, 150.0, 220.0, 90.0));
        let o = zjednot(o, Obdlznik::novy(120.0, 160.0, 10.0, 10.0));
        assert_eq!((o.x, o.y, o.w, o.h), (100.0, 150.0, 220.0, 90.0));
    }

    /// H57: prenos obdĺžnika z celého plátna – len obdĺžnik na tom istom mieste, orezaný na buffer.
    #[test]
    fn prenos_obdlznika_h57() {
        let (w, h, riadok) = (6usize, 4usize, 32usize);
        let mut pamat = vec![0u8; riadok * h];
        let mut p = orchidea_pismo::Platno::nove(6, 4, 0);
        for (i, b) in p.body.iter_mut().enumerate() {
            *b = 0x100 + i as u32;
        }
        prenes_obdlznik_do(&mut pamat, riadok, w, h, &p, (2, 1, 4, 3), 0);
        let bod = |pamat: &[u8], x: usize, y: usize| {
            u32::from_le_bytes(pamat[y * riadok + x * 4..y * riadok + x * 4 + 4].try_into().unwrap())
        };
        for y in 0..h {
            for x in 0..w {
                let ocakavany =
                    if (2..4).contains(&x) && (1..3).contains(&y) { 0x100 + (y * 6 + x) as u32 } else { 0 };
                assert_eq!(bod(&pamat, x, y), ocakavany, "{x},{y}");
            }
        }
        // za okrajom orezané, prázdny nič
        prenes_obdlznik_do(&mut pamat, riadok, w, h, &p, (5, 3, 9, 9), 0);
        assert_eq!(bod(&pamat, 5, 3), 0x100 + 23);
        prenes_obdlznik_do(&mut pamat, riadok, w, h, &p, (4, 0, 4, 4), 0);
        assert_eq!(bod(&pamat, 4, 0), 0);
        // obdĺžnik okna v bodoch plátna – zaokrúhlený von, orezaný
        use orchidea_tv::navigacia::Obdlznik;
        assert_eq!(
            obdlznik_bodov(Obdlznik::novy(10.5, 20.2, 100.0, 50.0), 1.0, 1920, 1080),
            (10, 20, 111, 71)
        );
        assert_eq!(
            obdlznik_bodov(Obdlznik::novy(-5.0, 0.0, 3000.0, 2000.0), 2.0 / 3.0, 1280, 720),
            (0, 0, 1280, 720)
        );
    }

    /// H57: okno Počasia – na plátne z minulého kreslenia sa z podkladu obnoví len obdĺžnik okna a len ten ide na
    /// obrazovku; obrazovka je po každom klávese bod po bode rovnaká ako celé okno na podklade (= celé kreslenie,
    /// `okno_pocasia_na_podklade_h27`). 720p, 1080p (4K na x86-64), 4 veľkosti písma, jeden aj dva kroky.
    #[test]
    fn okno_pocasia_len_obdlznik_h57() {
        let v = Vzhlad {
            tema: orchidea_vzhlad::tema::TEMY[0],
            pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
            jazyk: orchidea_tv::texty::Jazyk::Sk,
        };
        let mut rezimy = vec![2.0 / 3.0, 1.0];
        if cfg!(target_arch = "x86_64") {
            rezimy.push(2.0);
        }
        for mierka in rezimy {
            for vp in VelkostPisma::VSETKY {
                let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
                let d = Domov::so_stupnicou(udaje(PocasieDomova::Bez), st);
                let podklad = kreslenie::podklad_pocasia(&d, &v, mierka).p.body;
                for dva_kroky in [false, true] {
                    let meno = format!("mierka {mierka} {vp:?} dva kroky {dva_kroky}");
                    let mut w = orchidea_tv::pocasie::OknoPocasia::nove(kraje_obce(v.jazyk), dva_kroky);
                    // prvé kreslenie celé (ako `kresli_pocasie`)
                    let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(PLOCHA.0, PLOCHA.1, mierka, 0);
                    k.p.body.copy_from_slice(&podklad);
                    let mut k = kreslenie::pocasie_na_podklade(k, &d, &v, &w);
                    let mut tv = k.p.body.clone();
                    let (sirka, vyska) = (k.p.sirka, k.p.vyska);
                    let r = obdlznik_bodov(kreslenie::oblast_okna_pocasia(&d), mierka, sirka, vyska);
                    assert!((r.2 - r.0) * (r.3 - r.1) < sirka * vyska, "{meno}: okno menšie ako obrazovka");
                    for kl in [
                        Kluc::Ok,
                        Kluc::Dole,
                        Kluc::Dole,
                        Kluc::StranaDole,
                        Kluc::Vpravo,
                        Kluc::Dole,
                        Kluc::Hore,
                    ] {
                        if w.kluc(kl) != orchidea_tv::pocasie::VysledokOkna::Prekresli {
                            continue;
                        }
                        obnov_obdlznik(&mut k.p.body, &podklad, sirka, r);
                        k = kreslenie::pocasie_na_podklade(k, &d, &v, &w);
                        let mut pamat = vec![0u8; sirka * vyska * 4];
                        prenes_obdlznik_do(&mut pamat, sirka * 4, sirka, vyska, &k.p, r, 0);
                        for y in r.1..r.3 {
                            for x in r.0..r.2 {
                                let i = y * sirka + x;
                                tv[i] = u32::from_le_bytes(pamat[i * 4..i * 4 + 4].try_into().unwrap());
                            }
                        }
                        let mut cele = orchidea_vzhlad::kreslic::Kreslic::novy(PLOCHA.0, PLOCHA.1, mierka, 0);
                        cele.p.body.copy_from_slice(&podklad);
                        let cele = kreslenie::pocasie_na_podklade(cele, &d, &v, &w).p.body;
                        let rozdiel = tv.iter().zip(cele.iter()).filter(|(a, b)| a != b).count();
                        assert_eq!(rozdiel, 0, "{meno} {kl:?}: {rozdiel} bodov iných ako celé kreslenie");
                    }
                }
            }
        }
    }

    /// H27: okno Počasia po klávese na podklade z pamäte (ako `kresli_pocasie_kluc`) je bod po bode rovnaké ako
    /// celé okno.
    #[test]
    fn okno_pocasia_na_podklade_h27() {
        let v = Vzhlad {
            tema: orchidea_vzhlad::tema::TEMY[0],
            pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
            jazyk: orchidea_tv::texty::Jazyk::Sk,
        };
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, VelkostPisma::Bezne));
        let d = Domov::so_stupnicou(udaje(PocasieDomova::Bez), st);
        let mierka = 0.5;
        let podklad = kreslenie::podklad_pocasia(&d, &v, mierka).p.body;
        let mut w = orchidea_tv::pocasie::OknoPocasia::nove(kraje_obce(v.jazyk), false);
        for kl in [Kluc::Ok, Kluc::Dole, Kluc::Dole, Kluc::Vpravo, Kluc::Dole] {
            let _ = w.kluc(kl);
            let mut k = orchidea_vzhlad::kreslic::Kreslic::novy(PLOCHA.0, PLOCHA.1, mierka, 0);
            k.p.body.copy_from_slice(&podklad);
            let rychle = kreslenie::pocasie_na_podklade(k, &d, &v, &w);
            let cele = kreslenie::prve_spustenie_pocasia(&d, &v, mierka, &w);
            assert!(rychle.p == cele.p, "po {kl:?}");
        }
    }

    /// H27: prenos výrezu do obrazového buffra – len obdĺžnik na svojom mieste, orezaný na buffer.
    #[test]
    fn prenos_vyrezu_h27() {
        let (w, h, riadok) = (8usize, 4usize, 40usize);
        let mut pamat = vec![0u8; riadok * h];
        let mut p = orchidea_pismo::Platno::nove(3, 2, 0);
        p.body.copy_from_slice(&[0x010203, 0x040506, 0x070809, 0x0A0B0C, 0x0D0E0F, 0x101112]);
        prenes_do(&mut pamat, riadok, w, h, &p, 2, 1);
        fn bod(pamat: &[u8], riadok: usize, x: usize, y: usize) -> u32 {
            u32::from_le_bytes(pamat[y * riadok + x * 4..y * riadok + x * 4 + 4].try_into().unwrap())
        }
        assert_eq!(bod(&pamat, riadok, 2, 1), 0x010203);
        assert_eq!(bod(&pamat, riadok, 4, 1), 0x070809);
        assert_eq!(bod(&pamat, riadok, 3, 2), 0x0D0E0F);
        assert_eq!(bod(&pamat, riadok, 1, 1), 0);
        assert_eq!(bod(&pamat, riadok, 5, 1), 0);
        assert_eq!(bod(&pamat, riadok, 2, 3), 0);
        // za okrajom buffra sa oreže, mimo neho nič
        prenes_do(&mut pamat, riadok, w, h, &p, 6, 3);
        assert_eq!(bod(&pamat, riadok, 6, 3), 0x010203);
        assert_eq!(bod(&pamat, riadok, 7, 3), 0x040506);
        prenes_do(&mut pamat, riadok, w, h, &p, 8, 0);
        prenes_do(&mut pamat, riadok, w, h, &p, 0, 4);
        assert!(pamat[riadok * 3 + 8 * 4..].iter().all(|&b| b == 0), "výplň riadku za šírkou");
    }

    #[test]
    fn vstup_klaves_r436() {
        // kláves ostáva kódom (pri písaní adresy znak), CEC je tlačidlo
        assert!(matches!(vstup_z_riadku("KLAVES 30"), Some(Vstup::Klaves(30, 0))));
        assert!(matches!(vstup_z_riadku("CEC 33"), Some(Vstup::Tlacidlo(Tlacidlo::Cislo(1)))));
        assert!(vstup_z_riadku("KLAVES x").is_none() && vstup_z_riadku("INE 1").is_none());
    }

    #[test]
    fn minuta_zarovnana_na_hodiny() {
        // 4. 12. 2026 10:30:15,250 UTC → do 10:31:00 je 44,75 s (+ 20 ms)
        let t = 1_796_380_215_250;
        assert_eq!(do_dalsej_minuty(t), Duration::from_millis(44_770));
        // presne na začiatku minúty – celá ďalšia minúta
        assert_eq!(do_dalsej_minuty(1_796_380_200_000), Duration::from_millis(60_020));
        assert_eq!(do_dalsej_minuty(1_796_380_259_999), Duration::from_millis(21));
        // po prebudení už platí nová minúta
        let po = t + do_dalsej_minuty(t).as_millis() as i64;
        assert_ne!(miestny_cas(t / 1000).1, miestny_cas(po / 1000).1);
    }

    #[test]
    fn stav_obrazu_v_riadkoch_a8() {
        for s in [StavObrazu::Zapnuty, StavObrazu::Cierny, StavObrazu::Vypnuty] {
            let r = format!("OBRAZ {}", slovo_obrazu(s));
            assert!(matches!(vstup_z_riadku(&r), Some(Vstup::Obraz(x)) if x == s), "{r}");
        }
        assert!(vstup_z_riadku("OBRAZ zhasnuty").is_none());
        assert_eq!(riadok_domova("VYPNUT"), RiadokDomova::Vypnut);
        assert_eq!(riadok_domova("KLON_ZIADOST"), RiadokDomova::KlonZiadost);
        assert!(matches!(riadok_domova("KLON_ZIADOST x"), RiadokDomova::Zaznam(_)));
        // H376: žiadosť o vypnutie krabičky z Nastavení
        use crate::vypnutie::Odkial;
        assert_eq!(riadok_domova("VYPNUT_KRABICKU"), RiadokDomova::VypnutKrabicku(Odkial::Nastavenia));
        assert_eq!(riadok_domova("VYPNUT_KRABICKU_DOMOV"), RiadokDomova::VypnutKrabicku(Odkial::Dlazdica));
        assert!(matches!(riadok_domova("VYPNUT_KRABICKU x"), RiadokDomova::Zaznam(_)));
        // H364: voľba hlásení v Nastaveniach – správca zruší pamäť súhlasu
        assert_eq!(riadok_domova("HLASENIA_VON_ZMENA"), RiadokDomova::ZmenaHlaseni);
        assert_eq!(riadok_domova(RIADOK_HLASENIA_ZMENA), RiadokDomova::ZmenaHlaseni);
        // H318: odpoveď na otázku správcu systému; otázka od KLÍČA je vstup Domova
        assert_eq!(
            riadok_domova("ODPOVED id=3 volba=overit"),
            RiadokDomova::Odpoved("ODPOVED id=3 volba=overit")
        );
        assert_eq!(
            riadok_domova("ODPOVED id=x volba=overit"),
            RiadokDomova::Zaznam("ODPOVED id=x volba=overit")
        );
        assert!(matches!(vstup_z_riadku("OTAZKA id=1 druh=klon_najdeny"), Some(Vstup::Otazka(_))));
        assert!(matches!(vstup_z_riadku("OTAZKA_ZAVRI id=1"), Some(Vstup::Otazka(_))));
        assert_eq!(riadok_domova("PREHRAVANIE 1\r"), RiadokDomova::Prehravanie(true));
        assert_eq!(riadok_domova("PREHRAVANIE 0"), RiadokDomova::Prehravanie(false));
        // H287: predchladenie – udalosť pre správcu, nie riadok záznamu
        use crate::predchladenie::{Druh, Udalost};
        assert_eq!(riadok_domova("PREDCHLADENIE detail"), RiadokDomova::Predchladenie(Udalost::Detail));
        assert_eq!(
            riadok_domova("PREDCHLADENIE odklad vytah"),
            RiadokDomova::Predchladenie(Udalost::Odklad(Druh::Vytah))
        );
        assert!(matches!(riadok_domova("PREDCHLADENIE koniec dovod=film"), RiadokDomova::Zaznam(_)));
        // H89, H94: šetrič (album aj Nočná orchidea) – nejde do záznamu
        assert_eq!(riadok_domova("SETRIC 10\r"), RiadokDomova::Setric(10, false));
        assert_eq!(riadok_domova("SETRIC 0"), RiadokDomova::Setric(0, false));
        // H173: „Čierna obrazovka“
        assert_eq!(riadok_domova("SETRIC 5 C"), RiadokDomova::Setric(5, true));
        assert!(matches!(riadok_domova("SETRIC 5C"), RiadokDomova::Zaznam(_)));
        assert_eq!(riadok_domova("SETRIC x"), RiadokDomova::Zaznam("SETRIC x"));
        assert_eq!(riadok_domova("SETRIC_ALBUM 10"), RiadokDomova::Zaznam("SETRIC_ALBUM 10"));
        // H145: riadky denníka šetriča na menšej rovine nie sú príkaz `SETRIC N` – idú do záznamu
        let z = "SETRIC zaciatok rovina=960x540:RG16 skalovanie=ano mbs=52 dovod_zaloha=- commit_ms=18";
        assert_eq!(riadok_domova(z), RiadokDomova::Zaznam(z));
        let k = "SETRIC koniec rovina=1920x1080:XR24 skalovanie=nie mbs=415 setric=960x540:RG16 navrat=bez_modesetu \
                 navrat_ms=17 trvanie_min=14 dovod_zaloha=-";
        assert_eq!(riadok_domova(k), RiadokDomova::Zaznam(k));
        assert_eq!(
            riadok_domova("TV počasie: údaje obnovené (3 dni)"),
            RiadokDomova::Zaznam("TV počasie: údaje obnovené (3 dni)")
        );
        use crate::cec::Rezim;
        assert!(popis_vypnutia(Some(Rezim::Vsetko)).contains("do pohotovosti cez CEC"));
        assert!(popis_vypnutia(Some(Rezim::LenZapni)).contains("neuspáva"));
        assert_eq!(popis_vypnutia(None), popis_vypnutia(Some(Rezim::Nic)));
    }

    #[test]
    fn riadenie_tv_bez_procesu_nic_neposiela() {
        let mut r = RiadenieTv::nove();
        r.obraz(StavObrazu::Vypnuty, false);
        assert_eq!(r.obraz, None, "Domov nebeží – stav sa neposiela ani nepamätá");
        assert!(!r.vezmi_vypnut() && !r.prehrava());
        assert_eq!(r.vezmi_hybrid(), None);
    }

    /// H37/H48: falošný Domov – `cat` vo vlastnej skupine procesov (ako Domov po H43), len kvôli rúre vstupu.
    fn falosny_domov() -> (std::process::Child, RiadenieTv, mpsc::Sender<String>) {
        use std::os::unix::process::CommandExt;
        let mut dieta = std::process::Command::new("cat")
            .process_group(0)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let vstup = dieta.stdin.take().unwrap();
        let pid = dieta.id() as i32;
        let (tx, riadky) = mpsc::channel();
        let mut r = RiadenieTv::nove();
        r.faza = FazaTv::Bezi { riadky, vstup, pid, poistka: PoistkaDomova::nova(Instant::now()) };
        (dieta, r, tx)
    }

    /// H37: Domov → hybrid → Domov na strane riadenia Domova – riadok `HYBRID sk`, Domov skončí: nie pád (žiadny
    /// pokus ani čakanie 10 s), stavová obrazovka (príprava hybridu), žiadosť pre hlavnú slučku; Domov po hybride
    /// so zameraním na dlaždicu aplikácie. H48: kým Domov končí, poistka H43 sa nepýta (`ZIJES`).
    #[test]
    fn riadenie_tv_odovzda_obrazovku_hybridu() {
        assert_eq!(riadok_domova("HYBRID sk"), RiadokDomova::Hybrid("sk"));
        assert_eq!(riadok_domova("HYBRID"), RiadokDomova::Zaznam("HYBRID"));
        assert_eq!(riadok_domova("HYBRIDNY obraz"), RiadokDomova::Zaznam("HYBRIDNY obraz"));
        let (mut dieta, mut r, tx) = falosny_domov();
        tx.send("TV aplikácia hybridu: spúšťam".to_string()).unwrap();
        tx.send(format!("{RIADOK_HYBRID} sk")).unwrap();
        let (k, h) = r.krok(true);
        assert_eq!(k, Krok::Nic);
        assert_eq!(h, ["TV (A8): TV aplikácia hybridu: spúšťam"]);
        // Domov končí zámerne: tlačidlo Domov nevyvolá otázku poistky, termín je koniec lehoty pred hybridom
        r.tlacidlo_poistky(Some(Tlacidlo::Domov), false);
        assert!(matches!(&r.faza, FazaTv::Bezi { poistka, .. } if poistka.termin().is_none()));
        assert!(r.termin().is_some_and(|t| t > Instant::now() + Duration::from_secs(4)));
        let _ = dieta.kill();
        let _ = dieta.wait();
        drop(tx); // Domov skončil
        assert_eq!(r.krok(true).0, Krok::Nic);
        assert!(r.bezi(), "Domov ešte končí (0,5 s)");
        assert_eq!(r.vezmi_hybrid(), None, "obrazovka ešte nie je voľná");
        if let FazaTv::Konci { od, .. } = &mut r.faza {
            *od -= Duration::from_secs(1);
        }
        let (k, h) = r.krok(true);
        assert_eq!(k, Krok::ObnovObrazovku);
        assert_eq!(h, ["TV (A8): Domov odovzdal obrazovku aplikácii hybridu (H37)"]);
        assert_eq!((r.pady.spolu, r.dalsi_pokus), (0, None), "nie pád Domova");
        assert!(!r.bezi() && r.po_hybride);
        assert_eq!(r.vezmi_hybrid().as_deref(), Some("sk"));
        assert_eq!(r.vezmi_hybrid(), None);
        // hybrid beží (smie = false) – Domov čaká, poistka nič nečaká; po hybride (smie) uvoľní obrazovku
        assert_eq!(r.krok(false), (Krok::Nic, Vec::new()));
        assert_eq!(r.termin(), None);
        assert_eq!(r.krok(true).0, Krok::UvolniObrazovku);
    }

    /// H48: Domov po `HYBRID` neskončil do 5 s – KLÍČ ukončí jeho skupinu procesov (SIGTERM ako poistka H43) a
    /// hybrid sa spustí po nej (nie obnova Domova o 2 s ani pád).
    #[test]
    fn riadenie_tv_hybrid_domov_neskoncil() {
        let (mut dieta, mut r, tx) = falosny_domov();
        tx.send(format!("{RIADOK_HYBRID} cs")).unwrap();
        assert_eq!(r.krok(true).0, Krok::Nic);
        if let Some((_, od)) = &mut r.hybrid {
            *od -= LEHOTA_KONCA_PRED_HYBRIDOM + Duration::from_millis(10);
        }
        let (k, h) = r.krok(true);
        assert_eq!(k, Krok::Nic);
        assert!(h.iter().any(|t| t.contains("neskončil do 5 s")), "{h:?}");
        assert!(matches!(r.faza, FazaTv::Ukoncuje { .. }));
        let _ = dieta.wait(); // SIGTERM skupine – `cat` skončí
        let (k, h) = r.krok(true);
        assert_eq!(k, Krok::ObnovObrazovku);
        assert!(h.iter().any(|t| t.contains("aplikácii hybridu")), "{h:?}");
        assert_eq!((r.pady.spolu, r.dalsi_pokus), (0, None));
        assert_eq!(r.vezmi_hybrid().as_deref(), Some("cs"));
        drop(tx);
    }

    /// H67: obrazovka pre meranie pri nečinnosti (skúška A6) – Domov dostane koniec vstupu, uloží obraz a skončí sám:
    /// nie pád (žiadny pokus ani čakanie 10 s), KLÍČ obrazovku neotvára (vezme ju prehrávač skúšky); kým skúška beží
    /// (smie = false), Domov čaká, potom (alebo po klávese) hneď – s obrazom z pamäte (`--z-pamate`).
    #[test]
    fn h67_domov_odovzda_obrazovku_meraniu() {
        let (mut dieta, mut r, tx) = falosny_domov();
        r.odovzdaj_meraniu(false);
        assert!(matches!(r.faza, FazaTv::Odovzdava { .. }) && r.bezi() && !r.prehrava());
        r.tlacidlo_poistky(Some(Tlacidlo::Domov), false);
        assert!(r.termin().is_some(), "koniec Domova sa sleduje načas");
        let (k, h) = r.krok(true);
        assert_eq!(k, Krok::Nic);
        assert!(h.iter().any(|t| t.contains("odovzdáva obrazovku meraniu")), "{h:?}");
        let _ = dieta.wait(); // vstup zatvorený – `cat` skončí sám
        tx.send("TV koniec Domova: obraz Domova v pamäti /run (8.3 MB, 12 ms)".to_string()).unwrap();
        drop(tx); // Domov skončil
        let (k, h) = r.krok(true);
        assert_eq!(k, Krok::Nic);
        assert_eq!(h, ["TV (A8): TV koniec Domova: obraz Domova v pamäti /run (8.3 MB, 12 ms)"]);
        assert!(r.bezi(), "Domov ešte končí (0,5 s)");
        if let FazaTv::Konci { od, .. } = &mut r.faza {
            *od -= Duration::from_secs(1);
        }
        let (k, h) = r.krok(false);
        assert_eq!(k, Krok::Nic, "obrazovku vezme prehrávač skúšky – KLÍČ ju neotvára");
        assert!(h.iter().any(|t| t.contains("obrazovka pre meranie")), "{h:?}");
        assert_eq!((r.pady.spolu, r.dalsi_pokus), (0, None), "nie pád Domova");
        assert!(!r.bezi() && r.po_merani && r.meranie.is_none());
        assert_eq!(r.krok(false), (Krok::Nic, Vec::new()), "skúška beží – Domov čaká");
        assert_eq!(r.krok(true).0, Krok::UvolniObrazovku, "po skúške (alebo klávese) Domov hneď");
    }

    /// H67: Domov po zatvorení vstupu neskončil do 5 s – KLÍČ ukončí jeho skupinu (ako H48); pri tepelnom pokuse
    /// potom obrazovku otvorí KLÍČ (fázy menia obraz). Nie pád.
    #[test]
    fn h67_domov_neskoncil_pred_meranim() {
        let (mut dieta, mut r, tx) = falosny_domov();
        r.odovzdaj_meraniu(true);
        r.odovzdaj_meraniu(false); // druhá žiadosť nič nemení
        if let FazaTv::Odovzdava { od, .. } = &mut r.faza {
            *od -= LEHOTA_KONCA_PRED_HYBRIDOM + Duration::from_millis(10);
        }
        let (k, h) = r.krok(true);
        assert_eq!(k, Krok::Nic);
        assert!(h.iter().any(|t| t.contains("neskončil do 5 s")), "{h:?}");
        assert!(matches!(r.faza, FazaTv::Ukoncuje { .. }));
        let _ = dieta.wait();
        let (k, h) = r.krok(true);
        assert_eq!(k, Krok::ObnovObrazovku, "tepelný pokus – obrazovku otvorí KLÍČ");
        assert!(h.iter().any(|t| t.contains("obrazovka pre meranie")), "{h:?}");
        assert_eq!((r.pady.spolu, r.dalsi_pokus), (0, None));
        assert!(r.po_merani);
        drop(tx);
    }

    /// H43: falošný čas – Domov spustený dávno (po rozbehu).
    fn poistka_po_rozbehu() -> (PoistkaDomova, Instant) {
        let t0 = Instant::now() + Duration::from_secs(3600);
        (PoistkaDomova::nova(t0 - Duration::from_secs(60)), t0)
    }

    #[test]
    fn poistka_domov_neodpoveda_obnova_h43() {
        let (mut p, t0) = poistka_po_rozbehu();
        let s = |ms: u64| t0 + Duration::from_millis(ms);
        assert!(p.tlacidlo(t0, false), "prvé tlačidlo – otázka ZIJES");
        assert!(!p.tlacidlo(s(1000), false), "ďalšie tlačidlo lehotu nepredĺži ani sa nepýta znova");
        assert_eq!(p.termin(), Some(s(3000)));
        // riadky prehrávača ani záznamu odpoveďou nie sú
        assert!(!p.riadok("TV IPTV: program", s(1500)));
        assert_eq!(p.krok(s(2999)), None);
        assert_eq!(p.krok(s(3000)), Some(Zlyhanie { sekund: 3, dovod: "tlačidlo Domov" }));
        assert_eq!(p.krok(s(9000)), None, "obnova je jedna");
        assert_eq!(p.termin(), None, "bez otázky žiadne budenie");
    }

    #[test]
    fn poistka_domov_odpovie_nic_h43() {
        let (mut p, t0) = poistka_po_rozbehu();
        assert!(p.tlacidlo(t0, false));
        assert!(!p.riadok("ZIJEM", t0 + Duration::from_millis(40)));
        assert_eq!(p.krok(t0 + Duration::from_secs(60)), None);
        assert_eq!(p.termin(), None);
        // počas filmu dlhšia lehota (zastavenie prehrávača, nový režim obrazovky)
        assert!(p.tlacidlo(t0, true));
        assert_eq!(p.krok(t0 + Duration::from_millis(5999)), None);
        assert_eq!(
            p.krok(t0 + Duration::from_secs(6)),
            Some(Zlyhanie { sekund: 6, dovod: "tlačidlo Domov" })
        );
    }

    #[test]
    fn poistka_rozbeh_domova_h43() {
        let t0 = Instant::now();
        let mut p = PoistkaDomova::nova(t0);
        assert!(p.tlacidlo(t0 + Duration::from_secs(1), false));
        assert_eq!(p.termin(), Some(t0 + ROZBEH_DOMOVA), "pri rozbehu Domova najskôr po 10 s");
        assert_eq!(p.krok(t0 + Duration::from_secs(5)), None);
        assert!(p.krok(t0 + ROZBEH_DOMOVA).is_some());
    }

    #[test]
    fn strazca_prehravaca_po_chybe_h43() {
        // 6. 12. 13:57 (02): chyba dekodéra, výsledok, potom ani riadok
        let (mut p, t0) = poistka_po_rozbehu();
        let s = |ms: u64| t0 + Duration::from_millis(ms);
        assert!(!p.riadok("TV FILM_CHYBA dekodér: Invalid argument (os error 22)", t0));
        assert!(p.riadok("TV FILM_VYSLEDOK cas_s=52.0 prvy_obraz_ms=900 paketov=1 stav=chyba", t0), "ZIJES");
        assert_eq!(p.krok(s(4999)), None);
        assert_eq!(p.krok(s(5000)), Some(Zlyhanie { sekund: 5, dovod: "po konci prehrávania" }));
        // Domov po filme kreslí – odpovie
        assert!(p.riadok("FILM_VYSLEDOK cas_s=1.0 stav=chyba", t0));
        assert!(!p.riadok("ZIJEM", s(800)));
        assert_eq!(p.krok(s(60_000)), None);
    }

    #[test]
    fn strazca_prehravaca_prepnutie_stanice_h43() {
        let (mut p, t0) = poistka_po_rozbehu();
        let s = |ms: u64| t0 + Duration::from_millis(ms);
        // bežný koniec (prepnutie stanice) – ďalšia sa otvára cez sieť, lehota 20 s
        assert!(p.riadok("TV FILM_VYSLEDOK cas_s=300.0 stav=ok", t0));
        assert_eq!(p.krok(s(19_999)), None);
        assert!(!p.riadok("TV FILM verzia=1 subor=prud kontajner=TS", s(4000)), "ďalšia stanica hrá");
        assert_eq!(p.krok(s(60_000)), None);
        // bez novej stanice a bez odpovede – obnova po 20 s
        assert!(p.riadok("TV FILM_VYSLEDOK cas_s=10.0 stav=ok", t0));
        assert_eq!(p.krok(s(20_000)), Some(Zlyhanie { sekund: 20, dovod: "po konci prehrávania" }));
    }

    /// H51b: prepnutie stanice – prehrávač po `FILM_VYSLEDOK … stav=ok` otvára ďalšiu (`FILM_OTVARA`, najviac 30 s):
    /// pomalá stanica (otvorená po 28 s) Domov neobnoví; zaseknutý Domov sa obnoví najneskôr po 35 s.
    #[test]
    fn strazca_prehravaca_pomala_stanica_h51b() {
        let (mut p, t0) = poistka_po_rozbehu();
        let s = |ms: u64| t0 + Duration::from_millis(ms);
        let otvara = format!("TV {}", crate::prehravac_prud::riadok_otvarania());
        // pomalá stanica: otvorená po 28 s (predtým obnova po 20 s)
        assert!(p.riadok("TV FILM_VYSLEDOK cas_s=300.0 stav=ok", t0));
        assert!(!p.riadok(&otvara, s(10)), "znamenie otvárania – bez otázky ZIJES");
        assert_eq!(p.krok(s(20_000)), None);
        assert_eq!(p.krok(s(34_000)), None);
        assert!(!p.riadok("TV FILM verzia=1 subor=prud kontajner=MPEG-TS", s(28_000)), "stanica hrá");
        assert_eq!(p.krok(s(120_000)), None);
        // stanica sa neotvorila a Domov neodpovedá – obnova po 35 s (otvorenie 30 s + rezerva 5 s)
        assert!(p.riadok("TV FILM_VYSLEDOK cas_s=40.0 stav=ok", t0));
        assert!(!p.riadok(&otvara, s(10)));
        assert_eq!(p.krok(s(35_009)), None);
        assert_eq!(p.krok(s(35_010)), Some(Zlyhanie { sekund: 35, dovod: "po konci prehrávania" }));
        // väčšie číslo než otváranie prúdu sa oreže (najviac 35 s); bez čakajúcej otázky znamenie nič nezmení
        assert!(p.riadok("TV FILM_VYSLEDOK cas_s=40.0 stav=ok", t0));
        assert!(!p.riadok("TV FILM_OTVARA najviac_s=600", t0));
        assert_eq!(p.krok(s(35_000)), Some(Zlyhanie { sekund: 35, dovod: "po konci prehrávania" }));
        assert!(!p.riadok(&otvara, t0));
        assert_eq!(p.termin(), None, "bez otázky sa nečaká");
        // do záznamu nejde
        assert_eq!(riadok_domova(&otvara), RiadokDomova::LenPoistke);
    }

    /// H51: po obnove (2 s) alebo páde (10 s) sa hlavná slučka KLÍČA prebudí na nový štart Domova; prešlý termín
    /// ju nebudí naprázdno.
    #[test]
    fn termin_noveho_startu_domova_h51() {
        let mut r = RiadenieTv::nove();
        assert_eq!(r.termin(), None, "nič sa nečaká");
        let t = Instant::now() + OBNOVA_PO_POISTKE;
        r.dalsi_pokus = Some(t);
        assert_eq!(r.termin(), Some(t));
        r.dalsi_pokus = Instant::now().checked_sub(Duration::from_millis(5));
        assert_eq!(r.termin(), None, "termín prešiel");
        // obrazovka uvoľnená – Domov sa spúšťa v najbližšom kroku
        r.faza = FazaTv::Uvolnena;
        assert!(r.termin().is_some_and(|t| t <= Instant::now()));
    }

    /// **H343:** tep procesu TV v riadení Domova – zdravý Domov dostane otázku `TEP` a jeho odpoveď nejde do záznamu;
    /// Domov, ktorý neodpovie na dve otázky po sebe, KLÍČ ukončí (SIGTERM skupine) a spustí znova o 2 s; tretia
    /// obnova tepom za 10 min dá dôvod riadeného reštartu krabičky (cesta opusteného prehrávača H198).
    #[test]
    fn h343_tep_obnovi_zamrznuty_domov() {
        use crate::strazca_zivota::{KrokTepu, LEHOTA_TEPU, OTAZKA_TEPU, TepTv, odpoved_tepu};
        assert_eq!(
            riadok_domova(&odpoved_tepu(true, 12)),
            RiadokDomova::LenPoistke,
            "odpoveď nejde do záznamu"
        );
        assert_eq!(riadok_domova(OTAZKA_TEPU), RiadokDomova::Zaznam(OTAZKA_TEPU));
        // zdravý Domov: po rozbehu otázka, odpoveď zo vstupného vlákna, nič do záznamu, Domov beží ďalej
        let (mut dieta, mut r, tx) = falosny_domov();
        let stary = Instant::now() - Duration::from_secs(300);
        if let FazaTv::Bezi { poistka, .. } = &mut r.faza {
            *poistka = PoistkaDomova::nova(stary);
        }
        assert_eq!(r.krok(true), (Krok::Nic, Vec::new()), "otázka tepu nie je riadok záznamu");
        assert!(r.termin().is_some_and(|t| t <= Instant::now() + LEHOTA_TEPU), "lehota odpovede budí slučku");
        tx.send(odpoved_tepu(true, 3)).unwrap();
        tx.send("TV Domov: kláves".to_string()).unwrap();
        let (k, h) = r.krok(true);
        assert_eq!((k, h), (Krok::Nic, vec!["TV (A8): TV Domov: kláves".to_string()]));
        assert!(matches!(r.faza, FazaTv::Bezi { .. }));
        // odpoveď na tep nie je odpoveďou poistky H43 (čakajúca otázka tlačidla ostáva)
        let mut p = PoistkaDomova::nova(stary);
        assert!(p.tlacidlo(Instant::now(), false));
        assert!(!p.riadok(&odpoved_tepu(true, 3), Instant::now()));
        assert!(p.tlacidlo.is_some() && p.termin().is_some());
        // zamrznutý Domov: jedna otázka už ostala bez odpovede, druhá práve vypršala
        let teraz = Instant::now();
        let zamrznuty = |od: Instant| {
            let mut tep = TepTv::novy(stary);
            assert_eq!(tep.krok(od), KrokTepu::Opytaj);
            assert_eq!(tep.krok(od + LEHOTA_TEPU), KrokTepu::Nic);
            assert_eq!(tep.krok(od + Duration::from_secs(10)), KrokTepu::Opytaj);
            tep
        };
        if let FazaTv::Bezi { poistka, .. } = &mut r.faza {
            poistka.tep = zamrznuty(teraz - Duration::from_secs(16));
        }
        let (k, h) = r.krok(true);
        assert_eq!(k, Krok::Nic);
        assert!(
            h.iter().any(|t| t.contains("Domov neodpovedal") && t.contains("tep H343: proces TV neodpovedá")),
            "{h:?}"
        );
        assert!(matches!(r.faza, FazaTv::Ukoncuje { .. }) && !r.prehrava());
        let _ = dieta.wait(); // SIGTERM skupine – `cat` skončí
        let (k, h) = r.krok(true);
        assert_eq!(k, Krok::ObnovObrazovku);
        assert!(h.iter().any(|t| t.contains("Domov znova o 2 s")), "{h:?}");
        assert_eq!(r.pady.spolu, 0, "obnova tepom nie je pád Domova");
        assert_eq!(
            r.restart_po_opusteni(Instant::now(), |_| true),
            None,
            "prvá obnova – bez reštartu krabičky"
        );
        drop(tx);
        // druhá a tretia obnova v okne 10 min – dôvod riadeného reštartu raz
        for i in 2..=3 {
            let (mut dieta, mut dalsi, tx) = falosny_domov();
            dalsi.eskalacia = std::mem::take(&mut r.eskalacia);
            if let FazaTv::Bezi { poistka, .. } = &mut dalsi.faza {
                *poistka = PoistkaDomova::nova(stary);
                poistka.tep = zamrznuty(Instant::now() - Duration::from_secs(16));
            }
            let (_, h) = dalsi.krok(true);
            assert!(h.iter().any(|t| t.contains("tep H343")), "{i}: {h:?}");
            let _ = dieta.wait();
            let d = dalsi.restart_po_opusteni(Instant::now(), |_| true);
            if i < 3 {
                assert_eq!(d, None, "druhá obnova – ešte nie");
            } else {
                let d = d.expect("tretia obnova za 10 min – riadený reštart");
                assert!(d.contains("strážca života (H343)") && d.contains("3×"), "{d}");
                assert_eq!(dalsi.restart_po_opusteni(Instant::now(), |_| true), None, "dôvod len raz");
            }
            r.eskalacia = std::mem::take(&mut dalsi.eskalacia);
            drop(tx);
        }
    }

    /// **H343:** odpoveď Domova na tep – slučka čakajúca na vstup (pokoj aj film) hlási `caka=1`; mimo čakania vek
    /// posledného bodu čakania (začiatok aj koniec `prijmi*` ho posúva).
    #[test]
    fn h343_odpoved_domova_na_tep() {
        let p = Potvrdenie::nove();
        assert_eq!(p.tep(5_000), "TEP_ZIJEM caka=0 vek_ms=5000", "slučka ešte nečakala – vek od štartu");
        p.bod_cakania(6_000);
        p.caka_na_vstup.store(true, Ordering::SeqCst);
        assert_eq!(p.tep(3_600_000), "TEP_ZIJEM caka=1 vek_ms=3594000", "čaká (film, pokoj) – zdravá");
        p.bod_cakania(3_600_100);
        p.caka_na_vstup.store(false, Ordering::SeqCst);
        assert_eq!(p.tep(3_600_250), "TEP_ZIJEM caka=0 vek_ms=150", "pracuje 150 ms");
        assert_eq!(p.tep(3_700_100), "TEP_ZIJEM caka=0 vek_ms=100000", "stojí 100 s");
        assert_eq!(p.tep(0), "TEP_ZIJEM caka=0 vek_ms=0", "hodiny nejdú dozadu – bez pretečenia");
        // skutočné body čakania posúvajú čas
        let p = Potvrdenie::nove();
        p.zacni_cakanie();
        assert!(p.caka_na_vstup.load(Ordering::SeqCst));
        p.skonci_cakanie();
        let (caka, vek) = crate::strazca_zivota::rozbor_odpovede(&p.tep(ms_od_zaciatku())).unwrap();
        assert!(!caka && vek < 60_000, "{vek}");
    }

    #[test]
    fn poradie_ukoncenia_procesov_h43() {
        let t0 = Instant::now();
        let s = |ms: u64| t0 + Duration::from_millis(ms);
        let (mut u, prvy) = Ukoncenie::zacni(t0);
        assert_eq!(prvy, KrokUkoncenia::Signal(crate::sys::SIGTERM), "najprv SIGTERM");
        assert_eq!(u.krok(s(1000), true), KrokUkoncenia::Cakaj);
        assert_eq!(u.krok(s(2000), true), KrokUkoncenia::Signal(crate::sys::SIGKILL), "po 2 s SIGKILL");
        assert_eq!(u.krok(s(3000), true), KrokUkoncenia::Cakaj);
        assert_eq!(u.krok(s(4000), true), KrokUkoncenia::Opustena, "stav D – nečaká sa donekonečna");
        // skupina skončila po SIGTERM
        let (mut u, _) = Ukoncenie::zacni(t0);
        assert_eq!(u.krok(s(300), false), KrokUkoncenia::Skoncila);
    }

    #[test]
    fn stav_procesu_zo_stat_h43() {
        assert_eq!(stav_a_skupina("4321 (klic) S 1 4321 4321 0 -1 4194560"), Some(('S', 4321)));
        assert_eq!(stav_a_skupina("77 (a) b (c)) D 4321 4321 4321 0"), Some(('D', 4321)));
        assert_eq!(stav_a_skupina("77 (klic) Z"), None);
        assert_eq!(stav_a_skupina(""), None);
    }

    #[test]
    fn skupina_procesov_skonci_po_signale_h43() {
        use std::os::unix::process::CommandExt;
        let Ok(mut d) = std::process::Command::new("sleep").arg("30").process_group(0).spawn() else {
            return;
        };
        let pid = d.id() as i32;
        assert_eq!(zive_v_skupine(pid).len(), 1);
        signal_skupine(pid, crate::sys::SIGTERM);
        let _ = d.wait();
        assert!(zive_v_skupine(pid).is_empty());
    }

    #[test]
    fn zive_potvrdenie_domova_h43() {
        let p = Potvrdenie::nove();
        // Domov čaká na koniec prehrávača bez obrazovky (13:57) – neodpovie, ani keď čaká na vstup
        assert!(!p.zacni_cakanie());
        assert!(!p.otazka());
        assert!(!p.zacni_cakanie());
        p.skonci_cakanie();
        // obrazovka späť (po filme) – odpoveď práve raz
        p.obrazoviek.store(1, Ordering::SeqCst);
        assert!(p.skus());
        assert!(!p.skus() && !p.zacni_cakanie());
        // slučka čaká s obrazovkou – vlákno vstupu odpovie hneď
        assert!(p.otazka());
        p.skonci_cakanie();
        // slučka práve kreslí – odpovie až pri ďalšom čakaní
        assert!(!p.otazka());
        assert!(p.zacni_cakanie());
        assert_eq!(riadok_domova(ODPOVED_ZIJEM), RiadokDomova::Zijem);
    }

    /// **H302 (K1):** pamäť pádov – pauza 10 → 20 → 40 … najviac 5 min, 10 min bez pádu = znova 10 s; 5 pádov
    /// za 1 min Domov nevypne natrvalo, 5 pádov po 3 h má vždy 10 s.
    #[test]
    fn h302_pamat_padov_s_oknom() {
        let t0 = Instant::now();
        let s = Duration::from_secs;
        let mut p = PametPadov::default();
        let pauzy: Vec<u64> = (0..8).map(|i| p.pad(t0 + s(i * 12)).0.as_secs()).collect();
        assert_eq!(pauzy, [10, 20, 40, 80, 160, 300, 300, 300]);
        assert_eq!((p.spolu, p.pady.len()), (8, 8));
        // 10 min bez pádu – pauza znova 10 s, staré pády zabudnuté
        let (pauza, v_okne) = p.pad(t0 + s(7 * 12 + 600));
        assert_eq!((pauza.as_secs(), v_okne, p.spolu), (10, 1, 9));
        // 5 pádov po 3 h – vždy 10 s
        let mut p = PametPadov::default();
        for i in 0..5 {
            assert_eq!(p.pad(t0 + s(i * 3 * 3600)), (s(10), 1));
        }
        // tlačidlo Domov vymaže pamäť (počet od štartu ostáva)
        p.pad(t0 + s(4 * 3 * 3600 + 5));
        p.zabudni();
        assert_eq!((p.pad(t0 + s(4 * 3 * 3600 + 9)).0, p.spolu), (s(10), 7));
        assert_eq!(
            riadok_padu(3, 2, s(40)),
            "TV (A8): Domov skončil n=3 v_okne=2 pauza_s=40 – znova po pauze (H302)"
        );
    }

    /// **H302:** Domov čaká po páde (pauza) – tlačidlo Domov ho spustí hneď; bez pauzy nič.
    #[test]
    fn h302_tlacidlo_pocas_pauzy() {
        let mut r = RiadenieTv::nove();
        r.pady.pad(Instant::now());
        r.dalsi_pokus = Some(Instant::now() + Duration::from_secs(300));
        r.tlacidlo_poistky(Some(Tlacidlo::Ok), false);
        assert!(r.dalsi_pokus.is_some(), "OK nie");
        r.tlacidlo_poistky(Some(Tlacidlo::Domov), false);
        assert!(matches!(r.faza, FazaTv::Caka) && r.dalsi_pokus.is_none() && r.pady.pauza.is_none());
        assert_eq!(r.hlasenia.len(), 1);
    }

    #[test]
    fn tlacidla_poistky_h43() {
        let mut r = RiadenieTv::nove();
        r.tlacidlo_poistky(Some(Tlacidlo::Domov), false);
        assert!(matches!(r.faza, FazaTv::Caka) && r.hlasenia.is_empty(), "Domov nebeží – nič");
        r.faza = FazaTv::Vzdane;
        r.tlacidlo_poistky(Some(Tlacidlo::Spat), false);
        r.tlacidlo_poistky(Some(Tlacidlo::Domov), true);
        r.tlacidlo_poistky(Some(Tlacidlo::Ok), false);
        assert!(matches!(r.faza, FazaTv::Vzdane), "krátke Späť, podržaný Domov ani OK nie");
        r.tlacidlo_poistky(Some(Tlacidlo::Spat), true);
        assert!(matches!(r.faza, FazaTv::Caka) && r.hlasenia.len() == 1);
        assert_eq!(r.termin(), None);
    }

    /// **H109 (nález kontroly H108 3):** `SETRIC N` platí len kým Domov beží. Domov skončil (pád) a čaká na nový
    /// pokus – šetrič nikto nekreslí, správca zhasína podľa `zhasni=`, `vypni=` (predvolené čierny po 3 min, vypnutý
    /// po 10 min; predtým ostali 10 a 40 min z posledného `SETRIC`). Rovnako pri odovzdaní obrazovky meraniu.
    #[test]
    fn h109_setric_len_pri_beziacom_domove() {
        let bez = crate::chlad::Zhasinanie::pre_tv(None, None);
        let casy = |r: &RiadenieTv| {
            let z = r.zhasinanie(bez);
            (z.cierny_po_s, z.vypnuty_po_s)
        };
        let (so_setricom, bez_setrica) = ((Some(600), Some(2400)), (Some(180), Some(600)));
        // Domov ohlási šetrič po 10 min, potom spadne a (piaty pád) sa vzdá
        let (mut dieta, mut r, tx) = falosny_domov();
        tx.send(format!("{RIADOK_SETRIC} 10")).unwrap();
        assert_eq!(r.krok(true).0, Krok::Nic);
        assert_eq!(casy(&r), so_setricom, "Domov beží so šetričom");
        let _ = dieta.kill();
        let _ = dieta.wait();
        drop(tx);
        r.krok(true);
        assert!(matches!(r.faza, FazaTv::Konci { .. }));
        assert_eq!(casy(&r), bez_setrica, "Domov skončil – šetrič nikto nekreslí");
        if let FazaTv::Konci { od, .. } = &mut r.faza {
            *od -= Duration::from_secs(1);
        }
        let (krok, h) = r.krok(true);
        assert_eq!(krok, Krok::ObnovObrazovku);
        // H302: po páde čaká na nový pokus (pamäť pádov), nevzdá sa
        assert!(!r.vzdany() && matches!(r.faza, FazaTv::Caka) && r.dalsi_pokus.is_some());
        assert_eq!(h, ["TV (A8): Domov skončil n=1 v_okne=1 pauza_s=10 – znova po pauze (H302)"]);
        assert_eq!(casy(&r), bez_setrica, "Domov čaká po páde – zhasínanie ako bez šetriča");
        // odovzdanie obrazovky meraniu pri nečinnosti
        let (mut dieta, mut r, tx) = falosny_domov();
        tx.send(format!("{RIADOK_SETRIC} 15")).unwrap();
        r.krok(true);
        assert_eq!(casy(&r).0, Some(900));
        r.odovzdaj_meraniu(false);
        assert_eq!(casy(&r), bez_setrica, "obrazovku má meranie – šetrič nie");
        let _ = dieta.wait();
        drop(tx);
    }

    #[test]
    fn jazyk_domova_z_nastavenia() {
        use orchidea_tv::texty::Jazyk;
        assert_eq!(jazyk_z_kodu(Some("sk")), Jazyk::Sk);
        assert_eq!(jazyk_z_kodu(Some(" EN ")), Jazyk::En);
        assert_eq!(jazyk_z_kodu(Some("de")), Jazyk::default());
        assert_eq!(jazyk_z_kodu(None), Jazyk::default());
    }

    #[test]
    fn kalendar_mien_z_nastavenia_a16() {
        use orchidea_tv::texty::Jazyk;
        // predvolený podľa jazyka; voľbu používateľa jazyk neprepíše (R9, vlastník 28. 11. 2026)
        assert_eq!(kalendar_z_nastavenia(None, Jazyk::Cs), (KalendarMien::CeskePrednostne, None));
        assert_eq!(kalendar_z_nastavenia(None, Jazyk::Sk), (KalendarMien::SlovenskePrednostne, None));
        assert_eq!(kalendar_z_nastavenia(None, Jazyk::En), (KalendarMien::CeskePrednostne, None));
        // anglické podoby mien sa nepoužívajú (vlastník 5. 12. 2026) – starý kód „en“ je neznámy
        assert!(kalendar_z_nastavenia(Some("en"), Jazyk::Sk).1.is_some_and(|n| n.contains("„en“")));
        assert_eq!(kalendar_z_nastavenia(Some("cz"), Jazyk::Sk).0, KalendarMien::CeskePrednostne);
        assert_eq!(kalendar_z_nastavenia(Some("žiadny"), Jazyk::En).0, KalendarMien::Ziadny);
        let (k, n) = kalendar_z_nastavenia(Some("nemecky"), Jazyk::Sk);
        assert_eq!(k, KalendarMien::SlovenskePrednostne);
        assert!(n.is_some_and(|n| n.contains("nemecky")));
    }

    #[test]
    fn meniny_domova_podla_kalendara_a16() {
        use orchidea_tv::texty::Jazyk;
        // skúšobné tabuľky (nie skutočný kalendár)
        let t = TabulkyMien { cz: "11-30\tOndřej\n", sk: "# SK\n11-30\tOndrej|Andrej\n" };
        let d = Datum { rok: 2026, mesiac: 11, den: 30, den_v_tyzdni: 1 };
        let m = |k: &str, v: &[&str]| Meniny {
            krajina: k.into(),
            mena: v.iter().map(|s| s.to_string()).collect(),
        };
        assert_eq!(
            meniny_domova(&t, d, KalendarMien::CeskePrednostne),
            vec![m("CZ", &["Ondřej"]), m("SK", &["Ondrej", "Andrej"])]
        );
        assert_eq!(
            meniny_domova(&t, d, KalendarMien::SlovenskePrednostne),
            vec![m("SK", &["Ondrej", "Andrej"]), m("CZ", &["Ondřej"])]
        );
        assert!(meniny_domova(&t, d, KalendarMien::Ziadny).is_empty());
        // riadok Domova (vlákno C) z týchto údajov
        let r = orchidea_tv::texty::meniny(Jazyk::Cs, &meniny_domova(&t, d, KalendarMien::CeskePrednostne));
        assert_eq!(r.as_deref(), Some("Svátek: Ondřej · SK Ondrej, Andrej"));
        let d2 = Datum { mesiac: 12, den: 1, ..d };
        assert!(meniny_domova(&t, d2, KalendarMien::CeskePrednostne).is_empty());
    }

    #[test]
    fn tlacidla_pre_domov() {
        assert_eq!(tlacidlo_z_riadku("CEC 1"), Some(Tlacidlo::Hore));
        assert_eq!(tlacidlo_z_riadku("KLAVES 28"), Some(Tlacidlo::Ok));
        assert_eq!(tlacidlo_z_riadku("KLAVES x"), None);
        assert_eq!(tlacidlo_z_riadku("INE 1"), None);
        assert_eq!(kluc_domova(Tlacidlo::Hore), Some(Kluc::Hore));
        assert_eq!(kluc_domova(Tlacidlo::Ok), Some(Kluc::Ok));
        assert_eq!(kluc_domova(Tlacidlo::Ponuka), Some(Kluc::Ponuka));
        assert_eq!(kluc_domova(Tlacidlo::HlasitostHore), None);
        // H41: číslica ovládača = skok ako na telefóne; písmeno z klávesnice = znak (aj Q/A/Z/M – rozloženie US)
        assert_eq!(kluc_domova(Tlacidlo::Cislo(7)), Some(Kluc::Cislica(7)));
        use orchidea_lokalizacia::klavesnica::Rozlozenie as Rz;
        orchidea_tv::klavesnica::nastav_povolene(&[Rz::En], orchidea_tv::texty::Jazyk::Sk);
        for (kod, z) in [(16, 'q'), (30, 'a'), (44, 'z'), (50, 'm'), (25, 'p'), (38, 'l')] {
            assert_eq!(kluc_klavesu(kod), Some(Kluc::Znak(z)), "kláves {kod}");
        }
        // H420: slovenské rozloženie – Z a Y vymenené; kláves „ô“ (písmeno mimo a – z) skok nie je
        orchidea_tv::klavesnica::nastav_povolene(&[Rz::Sk], orchidea_tv::texty::Jazyk::Sk);
        assert_eq!(kluc_klavesu(44), Some(Kluc::Znak('y')));
        assert_eq!(kluc_klavesu(21), Some(Kluc::Znak('z')));
        assert_eq!(pismeno_klavesu(39), None, "ô");
        orchidea_tv::klavesnica::zabudni();
        assert_eq!(kluc_klavesu(103), Some(Kluc::Hore), "šípky ostávajú");
        assert_eq!(kluc_klavesu(57), Some(Kluc::Ok), "medzerník ako doteraz (Prehrať/Pauza = OK)");
        assert_eq!(kluc_klavesu(42), None, "Shift nič");
        assert_eq!(kluc_klavesu(115), None, "hlasitosť nie je kláves obrazovky");
    }

    /// H41 (vlastník 6. 12.): klávesnica a ovládač → kláves obrazoviek TV – Home / End = prvá / posledná položka,
    /// Page Up / Page Down a CH± = o stranu, Domov z klávesnice kláves Windows (a Home Page), z ovládača Root Menu.
    #[test]
    fn strana_zaciatok_koniec_domov_h41() {
        let k = |r: &str| tlacidlo_z_riadku(r).and_then(kluc_domova);
        assert_eq!(k("KLAVES 102"), Some(Kluc::Zaciatok), "KEY_HOME");
        assert_eq!(k("KLAVES 107"), Some(Kluc::Koniec), "KEY_END");
        assert_eq!(k("KLAVES 104"), Some(Kluc::StranaHore), "KEY_PAGEUP");
        assert_eq!(k("KLAVES 109"), Some(Kluc::StranaDole), "KEY_PAGEDOWN");
        assert_eq!(k("KLAVES 402"), Some(Kluc::StranaHore), "KEY_CHANNELUP");
        assert_eq!(k("KLAVES 403"), Some(Kluc::StranaDole), "KEY_CHANNELDOWN");
        assert_eq!(k("KLAVES 125"), Some(Kluc::Domov), "KEY_LEFTMETA");
        assert_eq!(k("KLAVES 126"), Some(Kluc::Domov), "KEY_RIGHTMETA");
        assert_eq!(k("KLAVES 172"), Some(Kluc::Domov), "KEY_HOMEPAGE");
        assert_eq!(k(&format!("CEC {}", 0x09)), Some(Kluc::Domov), "CEC Root Menu");
        assert_eq!(k(&format!("CEC {}", 0x30)), Some(Kluc::StranaHore), "CEC Channel Up");
        assert_eq!(k(&format!("CEC {}", 0x31)), Some(Kluc::StranaDole), "CEC Channel Down");
        // počas filmu nič nové: Home / End a strana nie sú príkazy filmu (stanice IPTV prepína `prehraj_prud`)
        for t in [Tlacidlo::Zaciatok, Tlacidlo::Koniec, Tlacidlo::StranaHore, Tlacidlo::StranaDole] {
            assert_eq!(ovladac::prikaz_filmu(t), None, "{t:?}");
        }
        // Domov z kláves Windows zastaví film ako doteraz Home
        assert_eq!(ovladac::z_klavesu(125).and_then(ovladac::prikaz_filmu), Some(ovladac::Prikaz::Stop));
    }

    #[test]
    fn abeceda_a_kraje() {
        let mut m =
            vec!["Žilina", "Chrudim", "Hronec", "Čadca", "Cerová", "Adamov", "Ábelová", "Ihľany", "Ďurkov"];
        m.sort_by_cached_key(|o| kluc_abecedy(o));
        assert_eq!(
            m,
            vec!["Ábelová", "Adamov", "Cerová", "Čadca", "Ďurkov", "Hronec", "Chrudim", "Ihľany", "Žilina"]
        );
        let data = "# hlavička\nCZ\tZlínský kraj\tZlín\t49.2\t17.7\nSK\tŽilinský kraj\tŽilina\t49.2\t18.7\n\
                    CZ\tJihomoravský kraj\tBrno\t49.2\t16.6\nCZ\tJihomoravský kraj\tAdamov\t49.3\t16.7\n";
        let k = kraje_obce_z(data, orchidea_tv::texty::Jazyk::Cs);
        let mena: Vec<&str> = k.iter().map(|k| k.kraj.as_str()).collect();
        assert_eq!(mena, vec!["Jihomoravský kraj", "Zlínský kraj", "Žilinský kraj"]);
        assert_eq!(k[0].obce, vec!["Adamov", "Brno"]);
        let k = kraje_obce_z(data, orchidea_tv::texty::Jazyk::Sk);
        assert_eq!(k[0].kraj, "Žilinský kraj", "po slovensky najprv slovenské kraje");
    }

    #[test]
    fn zoznam_obci_v_programe() {
        let k = kraje_obce(orchidea_tv::texty::Jazyk::Cs);
        assert_eq!(k.len(), 22, "8 krajov SK a 14 krajov CZ (s Prahou)");
        let obci: usize = k.iter().map(|k| k.obce.len()).sum();
        assert!((8_000..10_000).contains(&obci), "{obci} obcí");
        assert!(k.iter().any(|k| k.obce.iter().any(|o| o == "Praha")));
        let (lat, lon) = suradnice("Bratislavský kraj", "Bratislava")
            .or(suradnice("Bratislavský kraj", "Petržalka"))
            .unwrap();
        assert!((47.9..48.4).contains(&lat) && (16.9..17.3).contains(&lon));
    }

    #[test]
    fn filmy_v_priecinku() {
        let zaklad = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
        let d = zaklad.join(format!("orchidea-tv-filmy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for m in ["b.MKV", "a.mp4", "c.txt", ".skryty.mkv", "z.ts"] {
            std::fs::write(d.join(m), b"x").unwrap();
        }
        let f: Vec<String> =
            filmy(&d).iter().map(|p| p.file_name().unwrap().to_string_lossy().into()).collect();
        assert_eq!(f, vec!["a.mp4", "b.MKV", "z.ts"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// H62: vzhľad Domova v skúškach.
    fn vzhlad_h62(jazyk: orchidea_tv::texty::Jazyk) -> Vzhlad<'static> {
        Vzhlad {
            tema: orchidea_vzhlad::tema::TEMY[0],
            pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
            jazyk,
        }
    }

    /// H62: mierky skúšok – 720p, 1080p, na x86-64 aj 4K (Ostrá, mierka 2).
    fn mierky_h62() -> Vec<f32> {
        let mut m = vec![2.0 / 3.0, 1.0];
        if cfg!(target_arch = "x86_64") {
            m.push(2.0);
        }
        m
    }

    /// H62: „obrazovka“ skúšky (pamäť XRGB8888 ako buffer KMS) – kreslenie Domova v rovnakom poradí ako
    /// `Obrazovka::kresli_domov`: pri návrate najprv obraz z pamäte, potom dokreslenie. Vráti, či šiel obraz z pamäte,
    /// a dokreslený obdĺžnik.
    fn kresli_na_tv_h62(
        tv: &mut [u8],
        pamat: &mut PamatDomova,
        d: &Domov,
        v: &Vzhlad,
        oblast: Option<orchidea_tv::navigacia::Obdlznik>,
        na_obrazovke: bool,
    ) -> (bool, Vec<(usize, usize, usize, usize)>) {
        let (w, h) = (pamat.sirka, pamat.vyska);
        let navrat = !na_obrazovke && pamat.plati(d, v);
        if navrat {
            prenes_do(tv, w * 4, w, h, &pamat.obraz.as_ref().unwrap().platno, 0, 0);
        }
        let cela = orchidea_tv::navigacia::Obdlznik::novy(0.0, 0.0, PLOCHA.0, PLOCHA.1);
        let oblast = if na_obrazovke || navrat { oblast } else { Some(cela) };
        let r = pamat.dokresli(d, v, oblast);
        for &o in &r {
            prenes_obdlznik_do(tv, w * 4, w, h, &pamat.obraz.as_ref().unwrap().platno, o, 0);
        }
        (navrat, r)
    }

    /// H62: body „obrazovky“ skúšky proti celému kresleniu Domova – počet iných bodov.
    fn rozdiel_h62(tv: &[u8], d: &Domov, v: &Vzhlad, mierka: f32) -> usize {
        let cele = kreslenie::domov(d, v, mierka).p.body;
        assert_eq!(tv.len(), cele.len() * 4);
        tv.chunks_exact(4)
            .zip(&cele)
            .filter(|(b, c)| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) != **c)
            .count()
    }

    /// **H394:** rady Kinovne na Domove – plagáty prídu, keď je Domov na obrazovke (len ich oblasť) aj keď nie je
    /// (okno Počasia, šetrič – návrat z obrazu v pamäti dokreslí len panel, resp. obrazovku z kusov), posun radu
    /// šípkami: obraz je vždy bod po bode celé kreslenie. Mozaika aj po radoch (vymyslené tituly a obrázky).
    #[test]
    fn h394_plagaty_kinovne_bod_po_bode() {
        use orchidea_tv::PrvokDomova;
        use orchidea_tv::udalosti::TitulDomova;
        let v = vzhlad_h62(orchidea_tv::texty::Jazyk::Sk);
        let t = |id: String, priebeh: Option<f32>| TitulDomova {
            id: id.clone(),
            nazov: format!("Titul {id}"),
            podnazov: Some("2026".into()),
            priebeh,
            zamknute: id == "p2",
            dostupne: true,
        };
        let plagat = |i: usize, w: usize| {
            let h = w * 3 / 2;
            orchidea_tv::s3::Plagat {
                body: (0..w * h)
                    .map(|b| ((b as u32).wrapping_mul(2654435761) ^ (i as u32 * 77)) & 0xFF_FFFF)
                    .collect(),
                w,
                h,
            }
        };
        for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
            let mut d = Domov::so_stupnicou(udaje(PocasieDomova::Bez), st);
            let pokracovanie: Vec<_> = (1..=4).map(|i| t(format!("p{i}"), Some(0.25 * i as f32))).collect();
            let novinky: Vec<_> = (1..=14).map(|i| t(format!("n{i}"), None)).collect();
            assert!(matches!(d.nastav_kinovnu(pokracovanie, novinky), Akcia::Prekresli(_)));
            let mut pamat = PamatDomova::nova(1.0);
            let mut tv = vec![0u8; pamat.sirka * pamat.vyska * 4];
            kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, false);
            let w = (d.sirka_plagatu()).ceil() as usize;
            let mut ids = d.chybajuce_plagaty();
            assert!(!ids.is_empty(), "{vp:?}: plagáty sa majú žiadať");
            // polovica plagátov s Domovom na obrazovke – len ich oblasť
            let druha = ids.split_off(ids.len() / 2);
            for (i, id) in ids.iter().enumerate() {
                if let Akcia::Prekresli(o) = d.nastav_plagat(id, plagat(i, w)) {
                    kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, Some(o), true);
                }
            }
            assert_eq!(rozdiel_h62(&tv, &d, &v, 1.0), 0, "{vp:?}: plagáty na obrazovke");
            // druhá polovica, keď Domov nie je na obrazovke (iná obrazovka v buffri) – návrat z pamäte
            for (i, id) in druha.iter().enumerate() {
                let _ = d.nastav_plagat(id, plagat(i + 20, w));
            }
            tv.fill(0);
            let (z_pamate, _) = kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, false);
            assert!(z_pamate, "{vp:?}: návrat z obrazu v pamäti");
            assert_eq!(rozdiel_h62(&tv, &d, &v, 1.0), 0, "{vp:?}: návrat po plagátoch mimo obrazovky");
            // posun radu šípkami (Novo pridané až na koniec a späť)
            let _ = d.zamer(PrvokDomova::Novinka(0));
            kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, true);
            for k in [Kluc::Vpravo; 16].into_iter().chain([Kluc::Vlavo; 16]) {
                if let Akcia::Prekresli(o) = d.udalost(Udalost::Kluc(k)) {
                    kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, Some(o), true);
                    for id in d.chybajuce_plagaty() {
                        if let Akcia::Prekresli(o) = d.nastav_plagat(&id, plagat(7, w)) {
                            kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, Some(o), true);
                        }
                    }
                    assert_eq!(rozdiel_h62(&tv, &d, &v, 1.0), 0, "{vp:?}: po {k:?} na {:?}", d.zamerany());
                }
            }
        }
    }

    /// **H394:** prechod zamerania z radu plagátov na iný prvok a späť (hore, dole, vľavo, vpravo z prvého aj
    /// posledného plagátu) je bod po bode celé kreslenie – na Cortex-A53 viedla šípka vpravo z posledného plagátu na
    /// Vypnúť a nechala 188 bodov starého obrazu.
    #[test]
    fn h394_prechod_z_radu_plagatov_bod_po_bode() {
        use orchidea_tv::PrvokDomova;
        use orchidea_tv::udalosti::TitulDomova;
        let v = vzhlad_h62(orchidea_tv::texty::Jazyk::Sk);
        let t = |id: String, priebeh: Option<f32>| TitulDomova {
            id: id.clone(),
            nazov: format!("Titul {id}"),
            podnazov: Some("2026".into()),
            priebeh,
            zamknute: false,
            dostupne: true,
        };
        for vp in [VelkostPisma::Bezne, VelkostPisma::Najvacsie] {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
            let mut d = Domov::so_stupnicou(udaje(PocasieDomova::Bez), st);
            let pokracovanie: Vec<_> = (1..=2).map(|i| t(format!("p{i}"), Some(0.3))).collect();
            let novinky: Vec<_> = (1..=3).map(|i| t(format!("n{i}"), None)).collect();
            let _ = d.nastav_kinovnu(pokracovanie, novinky);
            let mut pamat = PamatDomova::nova(1.0);
            let mut tv = vec![0u8; pamat.sirka * pamat.vyska * 4];
            for start in [PrvokDomova::Pokracovat(0), PrvokDomova::Novinka(2)] {
                for k in [Kluc::Vpravo, Kluc::Vlavo, Kluc::Hore, Kluc::Dole] {
                    let _ = d.udalost(Udalost::Kluc(Kluc::Domov));
                    let _ = d.zamer(start);
                    kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, true);
                    assert_eq!(rozdiel_h62(&tv, &d, &v, 1.0), 0, "{vp:?}: začiatok {start:?}");
                    for _ in 0..4 {
                        let pred = d.zamerany();
                        if let Akcia::Prekresli(o) = d.udalost(Udalost::Kluc(k)) {
                            kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, Some(o), true);
                            assert_eq!(
                                rozdiel_h62(&tv, &d, &v, 1.0),
                                0,
                                "{vp:?}: {k:?} z {pred:?} na {:?}",
                                d.zamerany()
                            );
                        }
                    }
                }
            }
        }
    }

    /// **H394/H376:** zameranie Vypnúť z každého prvku Domova (4 veľkosti písma, s radmi Kinovne aj bez) je bod po
    /// bode celé kreslenie – rozsah Vypnúť vpravo nepokrýval okraj rámika zamerania (4 stĺpce, 188 bodov; CI 24. 12.).
    #[test]
    fn h394_vypnut_z_kazdeho_prvku_bod_po_bode() {
        use orchidea_tv::PrvokDomova;
        let v = vzhlad_h62(orchidea_tv::texty::Jazyk::Sk);
        for vp in VelkostPisma::VSETKY {
            let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
            for s_kinovnou in [false, true] {
                let mut d = Domov::so_stupnicou(udaje(PocasieDomova::Bez), st);
                if s_kinovnou {
                    let t = |id: &str| orchidea_tv::udalosti::TitulDomova {
                        id: id.into(),
                        nazov: id.into(),
                        podnazov: None,
                        priebeh: None,
                        zamknute: false,
                        dostupne: true,
                    };
                    let _ = d.nastav_kinovnu(vec![t("p1")], vec![t("n1")]);
                }
                let mut pamat = PamatDomova::nova(1.0);
                let mut tv = vec![0u8; pamat.sirka * pamat.vyska * 4];
                let prvky: Vec<PrvokDomova> = d.prvky().iter().map(|(p, _)| *p).collect();
                for p in prvky {
                    if p == PrvokDomova::System(Aplikacia::Vypnut) {
                        continue;
                    }
                    if let Akcia::Prekresli(o) = d.zamer(p) {
                        kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, Some(o), true);
                    } else {
                        kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, true);
                    }
                    assert_eq!(rozdiel_h62(&tv, &d, &v, 1.0), 0, "{vp:?} {s_kinovnou}: na {p:?}");
                    if let Akcia::Prekresli(o) = d.zamer(PrvokDomova::System(Aplikacia::Vypnut)) {
                        kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, Some(o), true);
                        assert_eq!(
                            rozdiel_h62(&tv, &d, &v, 1.0),
                            0,
                            "{vp:?} {s_kinovnou}: z {p:?} na Vypnúť"
                        );
                    }
                }
            }
        }
    }

    /// **H404 (vlastník 24. 12. 10:24–10:30):** dva rady plagátov pod sebou (v Mozaike Pokračovať v sledovaní hore,
    /// Novo pridané pod ním; po radoch rad pod nadpisom skupiny) – pri 4 veľkostiach písma, bez orezania aj
    /// s orezaním televízora (32 bodov – Mozaika ešte ostáva; 48 – po radoch), s oboma skupinami aj bez každej: z
    /// prvého a posledného celého plagátu každého radu dve stlačenia každej šípky (▲▼ medzi radmi a do susedných
    /// panelov, ◀▶ posun radu a von z neho), potom na Vypnúť a späť na plagát; plagát prichádza aj počas pohybu.
    /// Obraz na „obrazovke“ je po každom kroku bod po bode celé kreslenie (žiadne zvyšky starého obrazu – 23.–24. 12.
    /// bola stará oblasť pri Vypnúť o 16 bodov užšia).
    #[test]
    fn h404_dva_rady_plagatov_bod_po_bode() {
        use orchidea_tv::PrvokDomova;
        use orchidea_tv::udalosti::TitulDomova;
        use orchidea_vzhlad::miery::OkrajeTv;
        let v = vzhlad_h62(orchidea_tv::texty::Jazyk::Sk);
        let t = |id: String, priebeh: Option<f32>| TitulDomova {
            id: id.clone(),
            nazov: format!("Titul s dlhším názvom {id}"),
            podnazov: Some("S01E02".into()),
            priebeh,
            zamknute: id == "p2",
            dostupne: id != "n3",
        };
        let plagat = |i: usize, w: usize| {
            let h = w * 3 / 2;
            orchidea_tv::s3::Plagat {
                body: (0..w * h)
                    .map(|b| ((b as u32).wrapping_mul(2654435761) ^ (i as u32 * 131)) & 0xFF_FFFF)
                    .collect(),
                w,
                h,
            }
        };
        let okraje: &[OkrajeTv] = if cfg!(target_arch = "x86_64") {
            &[OkrajeTv::ZIADNE, OkrajeTv { x: 32, y: 32 }, OkrajeTv { x: 48, y: 48 }]
        } else {
            &[OkrajeTv::ZIADNE, OkrajeTv { x: 32, y: 32 }]
        };
        let mut krokov = 0;
        for vp in VelkostPisma::VSETKY {
            for &ok in okraje {
                let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp)).s_okrajmi(ok);
                for (pokracovanie, novinky) in [(5, 14), (0, 14), (5, 0)] {
                    let meno = format!("{vp:?} {ok:?} {pokracovanie}+{novinky}");
                    let mut d = Domov::so_stupnicou(udaje(PocasieDomova::Bez), st);
                    let p: Vec<_> =
                        (1..=pokracovanie).map(|i| t(format!("p{i}"), Some(0.2 * i as f32))).collect();
                    let n: Vec<_> = (1..=novinky).map(|i| t(format!("n{i}"), None)).collect();
                    let _ = d.nastav_kinovnu(p, n);
                    let rady = usize::from(pokracovanie > 0) + usize::from(novinky > 0);
                    assert_eq!(d.rady_plagatov().len(), rady, "{meno}: rad pre každú neprázdnu skupinu");
                    let w = d.sirka_plagatu().ceil() as usize;
                    let mut pamat = PamatDomova::nova(1.0);
                    let mut tv = vec![0u8; pamat.sirka * pamat.vyska * 4];
                    kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, false);
                    // časť plagátov hneď (z pamäte plagátov), ostatné počas pohybu
                    let mut ids = d.chybajuce_plagaty();
                    let neskor = ids.split_off(ids.len() / 2);
                    for (i, id) in ids.iter().enumerate() {
                        let _ = d.nastav_plagat(id, plagat(i, w));
                    }
                    kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, false);
                    let mut neskor = neskor.into_iter();
                    // prvý a posledný celý plagát každého radu
                    let mut starty = Vec::new();
                    for rad in d.rady_plagatov() {
                        let cele: Vec<usize> = (0..rad.polozky.len()).filter(|&i| rad.cela(i)).collect();
                        starty
                            .extend([rad.polozky[cele[0]], rad.polozky[*cele.last().expect("celý plagát")]]);
                    }
                    for start in starty {
                        for k in [Kluc::Hore, Kluc::Dole, Kluc::Vlavo, Kluc::Vpravo] {
                            let _ = d.udalost(Udalost::Kluc(Kluc::Domov));
                            let _ = d.zamer(start);
                            kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, true);
                            assert_eq!(rozdiel_h62(&tv, &d, &v, 1.0), 0, "{meno}: začiatok {start:?}");
                            for _ in 0..2 {
                                let pred = d.zamerany();
                                let a = d.udalost(Udalost::Kluc(k));
                                if let Akcia::Prekresli(o) = a {
                                    kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, Some(o), true);
                                }
                                krokov += 1;
                                assert_eq!(
                                    rozdiel_h62(&tv, &d, &v, 1.0),
                                    0,
                                    "{meno}: {k:?} z {pred:?} na {:?}",
                                    d.zamerany()
                                );
                                // ▲▼ z plagátu: po radoch do susedného radu plagátov, ak je (H410: v Mozaike sú rady
                                // vedľa seba v dvoch blokoch – ▲▼ podľa polohy)
                                let po_radoch = d.rozlozenie_riadkov().is_some();
                                if let (Some((r, _)), Kluc::Hore | Kluc::Dole) =
                                    (d.plagat_v_rade(pred).filter(|_| rady == 2 && po_radoch), k)
                                {
                                    let ciel = if k == Kluc::Dole { r + 1 } else { r.wrapping_sub(1) };
                                    if ciel < 2 {
                                        assert_eq!(
                                            d.plagat_v_rade(d.zamerany()).map(|x| x.0),
                                            Some(ciel),
                                            "{meno}: {k:?} z {pred:?} do susedného radu"
                                        );
                                    }
                                }
                                // ◀▶ z plagátu po radoch nikdy do iného radu plagátov (H410: v Mozaike z konca radu do
                                // bloku vedľa)
                                if let (Some((r, _)), Kluc::Vlavo | Kluc::Vpravo) =
                                    (d.plagat_v_rade(pred).filter(|_| po_radoch), k)
                                    && let Some((q, _)) = d.plagat_v_rade(d.zamerany())
                                {
                                    assert_eq!(q, r, "{meno}: {k:?} z {pred:?} do iného radu");
                                }
                                // plagát prichádza počas pohybu (len jeho oblasť)
                                if let Some(id) = neskor.next()
                                    && let Akcia::Prekresli(o) = d.nastav_plagat(&id, plagat(40, w))
                                {
                                    kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, Some(o), true);
                                    assert_eq!(rozdiel_h62(&tv, &d, &v, 1.0), 0, "{meno}: plagát {id}");
                                }
                            }
                            // na Vypnúť a späť na plagát
                            for ciel in [PrvokDomova::System(Aplikacia::Vypnut), start] {
                                if let Akcia::Prekresli(o) = d.zamer(ciel) {
                                    kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, Some(o), true);
                                }
                                assert_eq!(rozdiel_h62(&tv, &d, &v, 1.0), 0, "{meno}: na {ciel:?}");
                            }
                        }
                    }
                }
            }
        }
        assert!(krokov >= 4 * 2 * 3 * 2 * 4 * 2, "málo krokov: {krokov}");
    }

    /// **H410 (vlastník 24. 12. 22:39 – prestavba Domova):** prechody medzi všetkými prvkami Domova – Aplikácie
    /// s ikonami Zdroje a Vypnúť, Počasie, plagáty oboch dolných blokov – a podmenu Zdrojov (otvorenie, pohyb,
    /// zatvorenie Späť aj otvorením zdroja), okno „Vypnúť?“; 4 veľkosti písma, orezanie televízora 0, 32 a 48 bodov,
    /// s plagátmi oboch skupín, len jednej (jeden blok cez celú šírku) aj bez nich, Štedrý deň (Dnes so štyrmi
    /// riadkami pri vianočnej téme). Obraz na „obrazovke“ je po každom kroku bod po bode celé kreslenie.
    #[test]
    fn h410_prechody_prvkov_a_podmenu_bod_po_bode() {
        use orchidea_tv::PrvokDomova;
        use orchidea_tv::udalosti::{Meniny, TitulDomova};
        use orchidea_vzhlad::miery::OkrajeTv;
        let t = |id: String| TitulDomova {
            id: id.clone(),
            nazov: format!("Titul s dlhším názvom {id}"),
            podnazov: Some("2026".into()),
            priebeh: id.starts_with('p').then_some(0.4),
            zamknute: false,
            dostupne: true,
        };
        // orezanie 48 bodov = po radoch – to isté ako väčšie písmo (skúška H404 ho má); Štedrý deň (štyri riadky Dnes)
        // pri bežnom písme – skúška kreslí celý Domov po každom kroku, nech je v CI rozumne rýchla
        let okraje: &[OkrajeTv] = if cfg!(target_arch = "x86_64") {
            &[OkrajeTv::ZIADNE, OkrajeTv { x: 32, y: 32 }]
        } else {
            &[OkrajeTv::ZIADNE]
        };
        let mut krokov = 0;
        let pisma = [
            (VelkostPisma::Bezne, false),
            (VelkostPisma::Bezne, true),
            (VelkostPisma::Mensie, false),
            (VelkostPisma::Vacsie, false),
            (VelkostPisma::Najvacsie, false),
        ];
        for (vp, vianoce) in pisma {
            let v = Vzhlad {
                tema: if vianoce {
                    &orchidea_vzhlad::tema::NOC_VIANOCE
                } else {
                    orchidea_vzhlad::tema::TEMY[0]
                },
                ..vzhlad_h62(orchidea_tv::texty::Jazyk::En)
            };
            for &ok in okraje {
                let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, vp)).s_okrajmi(ok);
                for (pokracovanie, novinky) in [(3, 9), (0, 9), (0, 0)] {
                    let meno = format!("{vp:?} {ok:?} {pokracovanie}+{novinky} vianoce {vianoce}");
                    let mut u = udaje(PocasieDomova::Bez);
                    u.zdroje = vec![
                        (DruhZdroja::UsbKluc, true),
                        (DruhZdroja::Karta, false),
                        (DruhZdroja::Stiahnute, true),
                    ];
                    if vianoce {
                        u.datum = Datum { rok: 2026, mesiac: 12, den: 24, den_v_tyzdni: 4 };
                        let m = |k: &str, v: &[&str]| Meniny {
                            krajina: k.into(),
                            mena: v.iter().map(|s| s.to_string()).collect(),
                        };
                        u.meniny = vec![m("CZ", &["Adam a Eva"]), m("SK", &["Adam", "Eva"])];
                    }
                    let mut d = Domov::so_stupnicou(u, st);
                    let p: Vec<_> = (1..=pokracovanie).map(|i| t(format!("p{i}"))).collect();
                    let n: Vec<_> = (1..=novinky).map(|i| t(format!("n{i}"))).collect();
                    let _ = d.nastav_kinovnu(p, n);
                    let mut pamat = PamatDomova::nova(1.0);
                    let mut tv = vec![0u8; pamat.sirka * pamat.vyska * 4];
                    kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, false);
                    assert_eq!(rozdiel_h62(&tv, &d, &v, 1.0), 0, "{meno}: začiatok");
                    let mut krok =
                        |d: &mut Domov, tv: &mut Vec<u8>, pamat: &mut PamatDomova, a: Akcia, co: &str| {
                            if let Akcia::Prekresli(o) = a {
                                kresli_na_tv_h62(tv, pamat, d, &v, Some(o), true);
                            }
                            krokov += 1;
                            assert_eq!(rozdiel_h62(tv, d, &v, 1.0), 0, "{meno}: {co} na {:?}", d.zamerany());
                        };
                    let prvky: Vec<PrvokDomova> = d.prvky().iter().map(|(p, _)| *p).collect();
                    // z každého prvku každou šípkou (a späť na prvok)
                    for p in &prvky {
                        for k in [Kluc::Hore, Kluc::Dole, Kluc::Vlavo, Kluc::Vpravo] {
                            let a = d.zamer(*p);
                            krok(&mut d, &mut tv, &mut pamat, a, &format!("na {p:?}"));
                            let a = d.udalost(Udalost::Kluc(k));
                            krok(&mut d, &mut tv, &mut pamat, a, &format!("{k:?} z {p:?}"));
                        }
                    }
                    // podmenu Zdrojov: otvoriť, ▼▲ (nepripojená Karta sa preskočí), Späť; znova a OK na zdroji
                    let a = d.zamer(PrvokDomova::Zdroje);
                    krok(&mut d, &mut tv, &mut pamat, a, "na Zdroje");
                    for k in [Kluc::Ok, Kluc::Dole, Kluc::Dole, Kluc::Hore, Kluc::Vlavo, Kluc::Spat, Kluc::Ok]
                    {
                        let a = d.udalost(Udalost::Kluc(k));
                        krok(&mut d, &mut tv, &mut pamat, a, &format!("podmenu {k:?}"));
                    }
                    assert_eq!(d.podmenu_zdrojov(), Some(0), "{meno}: podmenu otvorené na USB");
                    assert_eq!(d.udalost(Udalost::Kluc(Kluc::Ok)), Akcia::OtvorZdroj(DruhZdroja::UsbKluc));
                    // hostiteľ po zdroji kreslí Domov celý (návrat z obrazu v pamäti neplatí – iná obrazovka)
                    kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, false);
                    assert_eq!(rozdiel_h62(&tv, &d, &v, 1.0), 0, "{meno}: po zdroji");
                    // Vypnúť: okno a zrušenie
                    let a = d.zamer(PrvokDomova::System(Aplikacia::Vypnut));
                    krok(&mut d, &mut tv, &mut pamat, a, "na Vypnúť");
                    for k in [Kluc::Ok, Kluc::Vlavo, Kluc::Spat] {
                        let a = d.udalost(Udalost::Kluc(k));
                        krok(&mut d, &mut tv, &mut pamat, a, &format!("Vypnúť {k:?}"));
                    }
                }
            }
        }
        assert!(krokov > 500, "málo krokov: {krokov}");
    }

    /// H62: návrat na Domov – obraz z pamäte a dokreslenie len zmenenej oblasti (minúta, počasie, zameranie, spolu)
    /// je bod po bode rovnaký ako celé kreslenie; nový obsah (dlaždica) a posun obrazovky celé. 720p, 1080p (4K na
    /// x86-64), 4 veľkosti písma – Mozaika aj po radoch.
    #[test]
    fn navrat_z_pamate_bod_po_bode_h62() {
        use orchidea_tv::PrvokDomova;
        let v = vzhlad_h62(orchidea_tv::texty::Jazyk::Sk);
        let pocasie = PocasieDomova::Udaje(Pocasie {
            obec: "Banská Bystrica".into(),
            teplota_c: -3,
            stav: orchidea_vzhlad::prvky_tv::StavPocasia::Polojasno,
            predpoved: (1..=3)
                .map(|i| orchidea_tv::udalosti::DenPredpovede {
                    den_v_tyzdni: i,
                    stav: orchidea_vzhlad::prvky_tv::StavPocasia::Zamracene,
                    max_c: 2,
                    min_c: -5,
                    kod: None,
                })
                .collect(),
            // H238: bohatšie počasie (pocitová, vietor, zrážky, hodiny)
            pocitova_c: Some(-7),
            vietor_kmh: Some(20),
            zrazky_mm: Some(0.0),
            hodiny: Vec::new(),
            kod: None,
            je_den: None,
            vychod: None,
            zapad: None,
        });
        for mierka in mierky_h62() {
            for vp in VelkostPisma::VSETKY {
                let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
                let mut d = Domov::so_stupnicou(udaje(PocasieDomova::Bez), st);
                let mut pamat = PamatDomova::nova(mierka);
                let mut tv = vec![0u8; pamat.sirka * pamat.vyska * 4];
                let plocha = pamat.sirka * pamat.vyska;
                let (z, r) = kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, false);
                assert!(!z && r == vec![(0, 0, pamat.sirka, pamat.vyska)], "prvé kreslenie celé");
                assert_eq!(rozdiel_h62(&tv, &d, &v, mierka), 0, "mierka {mierka} {vp:?}: prvé kreslenie");
                let mut minuta = 0u8;
                // (meno, zmena Domova, očakávaná oblasť menšia ako obrazovka)
                type Zmena = fn(&mut Domov, &PocasieDomova, &mut u8);
                let zmeny: [(&str, Zmena, bool); 7] = [
                    ("minúta", |d, _, m| minuta_h62(d, m), true),
                    ("počasie", |d, p, _| pocasie_h62(d, p.clone()), true),
                    ("bez počasia", |d, _, _| pocasie_h62(d, PocasieDomova::Bez), true),
                    ("zameranie", |d, _, _| zamer_h62(d, PrvokDomova::Pocasie), true),
                    (
                        "minúta, počasie a zameranie",
                        |d, p, m| {
                            minuta_h62(d, m);
                            pocasie_h62(d, p.clone());
                            zamer_h62(d, PrvokDomova::Aplikacia(Aplikacia::ZivaTv));
                        },
                        true,
                    ),
                    (
                        "dlaždica (nový obsah)",
                        |d, _, _| {
                            let _ = d.nastav_dlazdicu(Aplikacia::MedialnyServer, Some("Server"), None);
                        },
                        false,
                    ),
                    ("nič", |_, _, _| {}, true),
                ];
                for (meno, zmen, mala) in zmeny {
                    let meno = format!("mierka {mierka} {vp:?} {meno}");
                    // na obrazovke iná obrazovka (S3, IPTV …), medzitým zmena Domova
                    tv.fill(0x5A);
                    let posun = d.posun();
                    zmen(&mut d, &pocasie, &mut minuta);
                    let (z, r) = kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, false);
                    assert!(z, "{meno}: obraz z pamäte");
                    let rozdiel = rozdiel_h62(&tv, &d, &v, mierka);
                    assert_eq!(rozdiel, 0, "{meno}: {rozdiel} bodov iných ako celé kreslenie");
                    let dokreslene: usize = r.iter().map(|(x0, y0, x1, y1)| (x1 - x0) * (y1 - y0)).sum();
                    // posun obrazovky (po radoch, zameranie mimo obrazovky) – celá, inak len zmena
                    if mala && d.posun() == posun {
                        assert!(
                            dokreslene < plocha / 2,
                            "{meno}: dokreslených {dokreslene} z {plocha} bodov"
                        );
                    } else {
                        assert_eq!(dokreslene, plocha, "{meno}: nový obsah celý");
                    }
                }
                // Domov na obrazovke: pohyb (oblasť od Domova) a nové počasie bez oblasti – len zmena
                for kl in [Kluc::Vpravo, Kluc::Dole, Kluc::Dole, Kluc::Dole, Kluc::Hore, Kluc::Vlavo] {
                    let oblast = match d.udalost(Udalost::Kluc(kl)) {
                        Akcia::Prekresli(o) => Some(o),
                        _ => None,
                    };
                    kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, oblast, true);
                    let rozdiel = rozdiel_h62(&tv, &d, &v, mierka);
                    assert_eq!(rozdiel, 0, "mierka {mierka} {vp:?} {kl:?}: {rozdiel} bodov");
                }
                pocasie_h62(&mut d, PocasieDomova::Caka("Žilina".into()));
                minuta_h62(&mut d, &mut minuta);
                kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, true);
                assert_eq!(rozdiel_h62(&tv, &d, &v, mierka), 0, "mierka {mierka} {vp:?}: počasie na Domove");
                // po posune obrazovky (po radoch) návrat celý, ale správny
                tv.fill(0);
                minuta_h62(&mut d, &mut minuta);
                kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, false);
                assert_eq!(rozdiel_h62(&tv, &d, &v, mierka), 0, "mierka {mierka} {vp:?}: návrat po pohybe");
            }
        }
    }

    /// H62: prekrývajúce sa oblasti sa spoja (aj cez tretiu), vzdialené ostanú zvlášť.
    #[test]
    fn zlucenie_oblasti_h62() {
        use orchidea_tv::navigacia::Obdlznik;
        let o = |x, y, w, h| Obdlznik::novy(x, y, w, h);
        let v = zluc_prekryvajuce(vec![
            o(0.0, 0.0, 100.0, 50.0),
            o(500.0, 800.0, 50.0, 50.0),
            o(90.0, 40.0, 20.0, 20.0),
        ]);
        assert_eq!(v, vec![o(0.0, 0.0, 110.0, 60.0), o(500.0, 800.0, 50.0, 50.0)]);
        // C prekrýva A aj B až po spojení – jedna
        let v = zluc_prekryvajuce(vec![
            o(0.0, 0.0, 10.0, 10.0),
            o(20.0, 0.0, 10.0, 10.0),
            o(5.0, 5.0, 20.0, 2.0),
        ]);
        assert_eq!(v, vec![o(0.0, 0.0, 30.0, 10.0)]);
        assert!(zluc_prekryvajuce(Vec::new()).is_empty());
    }

    /// H62: ďalšia minúta na Domove (ako slučka – `Udalost::Minuta`).
    fn minuta_h62(d: &mut Domov, m: &mut u8) {
        *m = (*m + 1) % 60;
        let datum = d.udaje().datum;
        let _ = d.udalost(Udalost::Minuta(Cas { hodina: 21, minuta: *m }, datum));
    }

    /// H62: nové počasie (ako slučka – údaje Domova s rovnakým časom).
    fn pocasie_h62(d: &mut Domov, p: PocasieDomova) {
        let mut u = d.udaje().clone();
        u.pocasie = p;
        let _ = d.udalost(Udalost::Udaje(Box::new(u)));
    }

    /// H62: zameranie prvku (ako po návrate z hybridu alebo tlačidlo Domov po prebudení).
    fn zamer_h62(d: &mut Domov, p: orchidea_tv::PrvokDomova) {
        let _ = d.zamer(p);
    }

    /// H62: obraz z pamäte sa zahodí pri inom jazyku, téme, veľkosti písma (stupnici) a mierke – Domov sa nakreslí
    /// celý a správne; pamäť zatvorenej obrazovky prevezme len obrazovka s rovnakou mierkou.
    #[test]
    fn pamat_sa_zahodi_pri_zmene_h62() {
        use orchidea_tv::texty::Jazyk;
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
        let mut d = Domov::so_stupnicou(udaje(PocasieDomova::Bez), st);
        let mut v = vzhlad_h62(Jazyk::Sk);
        let mut pamat = PamatDomova::nova(1.0);
        let mut tv = vec![0u8; pamat.sirka * pamat.vyska * 4];
        kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, false);
        assert!(pamat.plati(&d, &v));
        let cele = vec![(0, 0, pamat.sirka, pamat.vyska)];
        // jazyk
        v.jazyk = Jazyk::En;
        assert!(!pamat.plati(&d, &v), "iný jazyk");
        tv.fill(0);
        assert_eq!(kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, false), (false, cele.clone()));
        assert_eq!(rozdiel_h62(&tv, &d, &v, 1.0), 0, "jazyk");
        // téma
        v.tema = orchidea_vzhlad::tema::TEMY[1];
        assert!(!pamat.plati(&d, &v), "iná téma");
        tv.fill(0);
        assert_eq!(kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, false), (false, cele.clone()));
        assert_eq!(rozdiel_h62(&tv, &d, &v, 1.0), 0, "téma");
        // veľkosť písma (stupnica)
        let st2 = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Najvacsie));
        let _ = d.udalost(Udalost::Obrazovka(st2));
        assert!(!pamat.plati(&d, &v), "iná veľkosť písma");
        tv.fill(0);
        assert_eq!(kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, false), (false, cele.clone()));
        assert_eq!(rozdiel_h62(&tv, &d, &v, 1.0), 0, "veľkosť písma");
        assert!(pamat.plati(&d, &v));
        // mierka (iný režim, 4K Ostrá) – zatvorená obrazovka: pamäť len pre rovnakú mierku
        let (p, s_obrazom) = PamatDomova::prevezmi(Some(pamat), 2.0);
        assert!(!s_obrazom && p.obraz.is_none() && p.podklad.is_none() && p.sirka == 3840, "iná mierka");
        let mut pamat = PamatDomova::nova(1.0);
        kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, false);
        let (p, s_obrazom) = PamatDomova::prevezmi(Some(pamat), 1.0);
        assert!(s_obrazom && p.plati(&d, &v) && p.podklad.is_some(), "rovnaká mierka – prevezme sa");
        let (p, s_obrazom) = PamatDomova::prevezmi(None, 2.0 / 3.0);
        assert!(!s_obrazom && (p.sirka, p.vyska) == (1280, 720));
    }

    /// H62: okno Počasia na Domove zloženom z uložených kusov (C `podklad_pocasia_na`) je bod po bode rovnaké ako
    /// podklad kreslený celý (`kreslenie::podklad_pocasia`) – bez počasia aj s ním, zameranie na Počasí; obraz
    /// Domova v pamäti sa nezmení. 720p, 1080p (4K na x86-64), 4 veľkosti písma.
    #[test]
    fn okno_pocasia_z_kusov_h62() {
        let v = vzhlad_h62(orchidea_tv::texty::Jazyk::Sk);
        for mierka in mierky_h62() {
            for vp in VelkostPisma::VSETKY {
                let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, vp));
                let mut d = Domov::so_stupnicou(udaje(PocasieDomova::Bez), st);
                let _ = d.zamer(orchidea_tv::PrvokDomova::Pocasie);
                let mut pamat = PamatDomova::nova(mierka);
                let mut tv = vec![0u8; pamat.sirka * pamat.vyska * 4];
                kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, false);
                for p in [PocasieDomova::Bez, PocasieDomova::Caka("Trenčín".into()), PocasieDomova::Bez] {
                    pocasie_h62(&mut d, p.clone());
                    kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, true);
                    let obraz = pamat.obraz.as_ref().unwrap().platno.clone();
                    let k = kreslenie::podklad_pocasia_na(pamat.domov_bez_pocasia(&d, &v), &d, &v);
                    let cele = kreslenie::podklad_pocasia(&d, &v, mierka);
                    assert!(k.p == cele.p, "mierka {mierka} {vp:?} {p:?}: podklad okna z kusov");
                    assert!(pamat.obraz.as_ref().unwrap().platno == obraz, "obraz Domova v pamäti ostal");
                    // návrat z okna – obraz z pamäte platí
                    tv.fill(0);
                    let (z, _) = kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, false);
                    assert!(
                        z && rozdiel_h62(&tv, &d, &v, mierka) == 0,
                        "mierka {mierka} {vp:?}: návrat z okna"
                    );
                }
            }
        }
    }

    /// H62: obraz Domova pre návrat po hybride – zápis a čítanie (rovnaký obraz, súbor sa po prečítaní zmaže), iný
    /// kľúč (jazyk, mierka) nič neukáže, 4K sa neukladá.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn obraz_po_hybride_h62() {
        use orchidea_tv::texty::Jazyk;
        let priecinok = std::env::temp_dir().join(format!("orchidea-h62-{}", std::process::id()));
        let cesta = priecinok.join("domov-obraz");
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
        let v = vzhlad_h62(Jazyk::Sk);
        let kluc = KlucObrazu::novy(&v, st, 2.0 / 3.0);
        let mut p = orchidea_pismo::Platno::nove(kluc.sirka, kluc.vyska, 0);
        for (i, b) in p.body.iter_mut().enumerate() {
            *b = (i as u32).wrapping_mul(2_654_435_761) & 0xFF_FFFF;
        }
        assert!(zapis_obraz(&cesta, &kluc, &p).unwrap());
        assert_eq!(citaj_obraz(&cesta, &kluc), Some(p.clone()));
        assert!(!cesta.exists(), "po prečítaní zmazaný");
        assert_eq!(citaj_obraz(&cesta, &kluc), None, "druhý raz nič");
        // iný jazyk – nič, súbor zmazaný
        zapis_obraz(&cesta, &kluc, &p).unwrap();
        assert_eq!(citaj_obraz(&cesta, &KlucObrazu::novy(&vzhlad_h62(Jazyk::Cs), st, 2.0 / 3.0)), None);
        assert!(!cesta.exists());
        // iná mierka – nič
        zapis_obraz(&cesta, &kluc, &p).unwrap();
        assert_eq!(citaj_obraz(&cesta, &KlucObrazu::novy(&v, st, 1.0)), None);
        // 4K Ostrá (33 MB) sa do /run neukladá
        let kluc4 = KlucObrazu::novy(&v, st, 2.0);
        let p4 = orchidea_pismo::Platno::nove(kluc4.sirka, kluc4.vyska, 0);
        assert!(!zapis_obraz(&cesta, &kluc4, &p4).unwrap());
        assert!(!cesta.exists());
        let _ = std::fs::remove_dir_all(&priecinok);
    }

    /// H62: meranie pred/po na x86 (len ručne: `cargo test -p sklenik-klic -- --ignored --nocapture h62_cas_pred_po`,
    /// profil skúšok opt-level 2) – medián z 9 po zahriatí, 1080p, Bežné písmo. Prenos do „obrazového buffra“ v RAM.
    #[test]
    #[ignore]
    fn h62_cas_pred_po() {
        let median = |f: &mut dyn FnMut()| {
            f();
            let mut t: Vec<f64> = (0..9)
                .map(|_| {
                    let z = Instant::now();
                    f();
                    z.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            t.sort_by(f64::total_cmp);
            t[4]
        };
        let v = vzhlad_h62(orchidea_tv::texty::Jazyk::Sk);
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
        let (w, h) = (1920usize, 1080usize);
        let mut tv = vec![0u8; w * h * 4];
        let cela = orchidea_tv::navigacia::Obdlznik::novy(0.0, 0.0, PLOCHA.0, PLOCHA.1);
        let mut d = Domov::so_stupnicou(udaje(PocasieDomova::Bez), st);
        let mut m = 0u8;
        // 1) návrat po filme: predtým nová obrazovka = podklad aj kusy znova; teraz obraz z pamäte + minúta
        let pred_film = median(&mut || {
            minuta_h62(&mut d, &mut m);
            let mut p = kreslenie::podklad(&d, &v, 1.0);
            let (_, x) = kreslenie::oblast(&d, &v, &mut p, cela);
            prenes_do(&mut tv, w * 4, w, h, &x, 0, 0);
        });
        // 2) návrat zo S3, IPTV, Nastavení: predtým celý Domov z uložených kusov; teraz obraz z pamäte + minúta
        let mut p = kreslenie::podklad(&d, &v, 1.0);
        let pred_kusy = median(&mut || {
            minuta_h62(&mut d, &mut m);
            let (_, x) = kreslenie::oblast(&d, &v, &mut p, cela);
            prenes_do(&mut tv, w * 4, w, h, &x, 0, 0);
        });
        // 3) návrat po nových údajoch (počasie, prebudenie, Nastavenia): pred opravou verzie C (H62) sa zahodili
        //    všetky kusy – ako nová verzia obsahu
        let pred_udaje = median(&mut || {
            minuta_h62(&mut d, &mut m);
            let _ = d.nastav_dlazdicu(Aplikacia::MedialnyServer, None, None);
            let (_, x) = kreslenie::oblast(&d, &v, &mut p, cela);
            prenes_do(&mut tv, w * 4, w, h, &x, 0, 0);
        });
        let mut pamat = PamatDomova::nova(1.0);
        kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, false);
        let (mut obraz, mut dokreslenie) = (Vec::new(), Vec::new());
        let po = median(&mut || {
            minuta_h62(&mut d, &mut m);
            let z = Instant::now();
            prenes_do(&mut tv, w * 4, w, h, &pamat.obraz.as_ref().unwrap().platno, 0, 0);
            let t = Instant::now();
            for r in pamat.dokresli(&d, &v, None) {
                prenes_obdlznik_do(&mut tv, w * 4, w, h, &pamat.obraz.as_ref().unwrap().platno, r, 0);
            }
            obraz.push((t - z).as_secs_f64() * 1000.0);
            dokreslenie.push(t.elapsed().as_secs_f64() * 1000.0);
        });
        let med = |mut x: Vec<f64>| {
            x.sort_by(f64::total_cmp);
            x[x.len() / 2]
        };
        let (obraz, dokreslenie) = (med(obraz), med(dokreslenie));
        let po_pocasi = median(&mut || {
            let p = if matches!(d.udaje().pocasie, PocasieDomova::Bez) {
                PocasieDomova::Caka("Obec".into())
            } else {
                PocasieDomova::Bez
            };
            pocasie_h62(&mut d, p);
            prenes_do(&mut tv, w * 4, w, h, &pamat.obraz.as_ref().unwrap().platno, 0, 0);
            for r in pamat.dokresli(&d, &v, None) {
                prenes_obdlznik_do(&mut tv, w * 4, w, h, &pamat.obraz.as_ref().unwrap().platno, r, 0);
            }
        });
        println!(
            "Návrat na Domov (1080p, minúta medzitým): po filme predtým {pred_film:.1} ms, z kusov predtým \
             {pred_kusy:.1} ms, po nových údajoch predtým {pred_udaje:.1} ms; teraz {po:.1} ms (obraz z pamäte \
             {obraz:.1} ms, dokreslenie {dokreslenie:.1} ms), po novom počasí {po_pocasi:.1} ms"
        );
        // 3) otvorenie okna Počasia: predtým podklad okna kreslený celý; teraz Domov z kusov + clona, tieň, plocha
        let _ = d.zamer(orchidea_tv::PrvokDomova::Pocasie);
        kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, true);
        let w0 = orchidea_tv::pocasie::OknoPocasia::nove(kraje_obce(v.jazyk), false);
        let pred_okno = median(&mut || {
            let k = kreslenie::podklad_pocasia(&d, &v, 1.0);
            let k = kreslenie::pocasie_na_podklade(k, &d, &v, &w0);
            prenes_do(&mut tv, w * 4, w, h, &k.p, 0, 0);
        });
        let po_okno = median(&mut || {
            let k = kreslenie::podklad_pocasia_na(pamat.domov_bez_pocasia(&d, &v), &d, &v);
            let k = kreslenie::pocasie_na_podklade(k, &d, &v, &w0);
            prenes_do(&mut tv, w * 4, w, h, &k.p, 0, 0);
        });
        println!("Otvorenie okna Počasia: predtým {pred_okno:.1} ms, teraz {po_okno:.1} ms");
    }

    /// H70 (vlastník 7. 12. 20:48): **akýkoľvek** kláves pri čiernom alebo vypnutom obraze len prebudí – šípky,
    /// číslice, OK, farebné a neznáme kódy, Domov, Späť, klávesy klávesnice; po prebudení (obraz svieti) sa klávesy
    /// spracujú. `OBRAZ zapnuty` prebudí len zhasnutý obraz; stav, ktorý platí, je „nič“.
    #[test]
    fn h70_kazdy_klaves_len_prebudi() {
        let mut vstupy: Vec<Vstup> = [
            Tlacidlo::Hore,
            Tlacidlo::Dole,
            Tlacidlo::Vlavo,
            Tlacidlo::Vpravo,
            Tlacidlo::Ok,
            Tlacidlo::Spat,
            Tlacidlo::Domov,
            Tlacidlo::Ponuka,
            Tlacidlo::Cislo(0),
            Tlacidlo::Cislo(7),
            Tlacidlo::HlasitostHore,
            Tlacidlo::Ticho,
            Tlacidlo::StranaHore,
            Tlacidlo::Zaciatok,
        ]
        .into_iter()
        .map(Vstup::Tlacidlo)
        .collect();
        // šípky, OK, Späť a domček X96, číslice IR, písmeno a Enter klávesnice, neznámy kód (farebné tlačidlo)
        for kod in [103u16, 108, 105, 106, 0x160, 158, 172, 102, 0x205, 30, 28, 0x18e, 9999] {
            vstupy.push(Vstup::Klaves(kod, 0));
        }
        for x in &vstupy {
            for zhasnuty in [StavObrazu::Cierny, StavObrazu::Vypnuty] {
                assert_eq!(krok_obrazu(zhasnuty, false, x), KrokObrazu::Prebud, "{zhasnuty:?}");
            }
            assert_eq!(krok_obrazu(StavObrazu::Zapnuty, false, x), KrokObrazu::Spracuj);
        }
        assert_eq!(
            krok_obrazu(StavObrazu::Cierny, false, &Vstup::Obraz(StavObrazu::Zapnuty)),
            KrokObrazu::Prebud
        );
        assert_eq!(
            krok_obrazu(StavObrazu::Zapnuty, false, &Vstup::Obraz(StavObrazu::Zapnuty)),
            KrokObrazu::Nic
        );
        assert_eq!(
            krok_obrazu(StavObrazu::Zapnuty, false, &Vstup::Obraz(StavObrazu::Cierny)),
            KrokObrazu::Zhasni(StavObrazu::Cierny)
        );
        assert_eq!(
            krok_obrazu(StavObrazu::Cierny, false, &Vstup::Obraz(StavObrazu::Vypnuty)),
            KrokObrazu::Zhasni(StavObrazu::Vypnuty)
        );
        assert_eq!(
            krok_obrazu(StavObrazu::Vypnuty, false, &Vstup::Obraz(StavObrazu::Vypnuty)),
            KrokObrazu::Nic
        );
        // iné správy (sieť, počasie) pri zhasnutom obraze obraz nebudia
        assert_eq!(krok_obrazu(StavObrazu::Cierny, false, &Vstup::Pocasie(None)), KrokObrazu::Spracuj);
        assert_eq!(krok_obrazu(StavObrazu::Cierny, false, &Vstup::Koniec), KrokObrazu::Spracuj);
        // postupnosť ako na skúške: zhasne, kláves prebudí (nevykoná sa), potom `OBRAZ zapnuty` od správcu systému
        // už nič, ďalší kláves sa spracuje; stav drží jedno miesto (obrazovka), nie každá slučka zvlášť
        let mut stav = StavObrazu::Zapnuty;
        let mut vykonane = 0;
        for x in [
            Vstup::Obraz(StavObrazu::Cierny),
            Vstup::Klaves(108, 0),
            Vstup::Obraz(StavObrazu::Zapnuty),
            Vstup::Klaves(108, 0),
            Vstup::Obraz(StavObrazu::Vypnuty),
            Vstup::Tlacidlo(Tlacidlo::Spat),
            Vstup::Tlacidlo(Tlacidlo::Spat),
        ] {
            match krok_obrazu(stav, false, &x) {
                KrokObrazu::Spracuj => vykonane += 1,
                KrokObrazu::Prebud => stav = StavObrazu::Zapnuty,
                KrokObrazu::Zhasni(s) => stav = s,
                KrokObrazu::Nic => {}
                KrokObrazu::Setric => panic!("`OBRAZ setric` tu nie je"),
            }
        }
        assert_eq!((stav, vykonane), (StavObrazu::Zapnuty, 2), "prebúdzajúce klávesy sa nevykonali");
    }

    /// H70 (vlastník 7. 12. 21:01): pri písaní (Hľadať, adresa) tlačidlá ovládača X96 – Späť `KEY_BACK`, OK `KEY_OK`,
    /// číslice `KEY_NUMERIC_*` ako v SMS – a klávesnica: znak, Backspace maže, šípky, Enter.
    #[test]
    fn h70_klavesy_ovladaca_pri_pisani() {
        use orchidea_tv::Kluc;
        let mut z = crate::s3::VstupZnakov::default();
        let t = std::time::Instant::now();
        // H420: anglické rozloženie (rad číslic = číslice)
        orchidea_tv::klavesnica::nastav_povolene(
            &[orchidea_lokalizacia::klavesnica::Rozlozenie::En],
            orchidea_tv::texty::Jazyk::En,
        );
        let mut k = |kod: u16| klavesy_pri_pisani(&mut z, kod, 0, t);
        assert_eq!(k(158), vec![Kluc::Spat], "KEY_BACK – Späť ovládača X96 (rc-x96max 0x119)");
        assert_eq!(k(174), vec![Kluc::Spat], "KEY_EXIT");
        assert_eq!(k(1), vec![Kluc::Spat], "KEY_ESC");
        assert_eq!(k(0x160), vec![Kluc::Ok], "KEY_OK – OK ovládača X96");
        assert_eq!(k(28), vec![Kluc::Ok], "KEY_ENTER");
        assert_eq!(k(14), vec![Kluc::Zmaz], "KEY_BACKSPACE – klávesnica aj „Del“ ovládača X96 maže znak");
        assert_eq!(k(105), vec![Kluc::Vlavo]);
        assert_eq!(k(172), vec![Kluc::Domov], "KEY_HOMEPAGE (aj domček IR – KLÍČ ho prekladá)");
        assert_eq!(k(0x192), vec![Kluc::StranaHore], "CH+");
        assert_eq!(k(30), vec![Kluc::Znak('a')]);
        assert_eq!(k(2), vec![Kluc::Znak('1')], "číslica klávesnice je znak");
        assert_eq!(k(113), Vec::<Kluc>::new(), "Ticho pri písaní nič");
        // číslice ovládača IR: H437 – pole dostane číslicu (písanie ako na telefóne robí pole – T9)
        assert_eq!(k(0x205), vec![Kluc::Cislica(5)]);
        assert_eq!(k(0x205), vec![Kluc::Cislica(5)]);
        assert_eq!(k(0x200), vec![Kluc::Cislica(0)]);
        orchidea_tv::klavesnica::zabudni();
    }

    /// **H420:** USB klávesnica do poľa podľa zvoleného rozloženia – riadky `KLAVES <kód> <modifikátory>` od KLÍČA
    /// (stav Shift, AltGr, Caps Lock pred stlačením) → vstup slučky → klávesy poľa: slovenské QWERTZ, mŕtvy kláves
    /// (Shift + ´ = ˇ, potom c = č), AltGr + V = @, Caps Lock, ľavý Alt + Shift prepne na EN (pole dostane
    /// `Kluc::Rozlozenie`, obrazovková klávesnica ho vidí – spoločný stav), tlačidlá ovládača ako doteraz.
    #[test]
    fn h420_klavesnica_cez_klic_do_pola() {
        use orchidea_lokalizacia::klavesnica::{Modifikatory as M, Rozlozenie as Rz, kody};
        use orchidea_tv::Kluc;
        orchidea_tv::klavesnica::nastav_povolene(&[Rz::Sk, Rz::En], orchidea_tv::texty::Jazyk::Sk);
        let mut z = crate::s3::VstupZnakov::default();
        let t = std::time::Instant::now();
        let mut napis = |riadky: &[String]| -> Vec<Kluc> {
            riadky
                .iter()
                .flat_map(|r| match vstup_z_riadku(r) {
                    Some(Vstup::Klaves(kod, m)) => klavesy_pri_pisani(&mut z, kod, m, t),
                    x => panic!("{r}: {:?}", x.is_some()),
                })
                .collect()
        };
        let text = |v: &[Kluc]| -> String {
            v.iter().map(|k| if let Kluc::Znak(c) = k { *c } else { '¤' }).collect()
        };
        let r = |kod: u16, m: u8| riadok_klavesu(kod, m);
        // z (kláves Y na SK), ľ (rad číslic), Shift + 2 = 2
        let v = napis(&[r(kody::Y, 0), r(kody::K2, 0), r(kody::LEFTSHIFT, 0), r(kody::K2, M::SHIFT_L)]);
        assert_eq!(text(&v), "zľ2");
        // mŕtvy kláves: Shift + ´ = ˇ (nič sa nenapíše), potom c → č; ´ + a → á; ˇ + 1 → ˇ1
        assert_eq!(napis(&[r(kody::EQUAL, M::SHIFT_L)]), vec![], "znamienko čaká");
        assert_eq!(text(&napis(&[r(kody::C, 0)])), "č");
        assert_eq!(text(&napis(&[r(kody::EQUAL, 0), r(kody::A, 0)])), "á");
        assert_eq!(text(&napis(&[r(kody::EQUAL, M::SHIFT_L), r(kody::K1, M::SHIFT_L)])), "ˇ1");
        // AltGr + V = @; Caps Lock (stav od KLÍČA) – veľké písmeno, so Shiftom malé
        assert_eq!(text(&napis(&[r(kody::V, M::ALTGR)])), "@");
        assert_eq!(text(&napis(&[r(kody::A, M::CAPS), r(kody::A, M::CAPS | M::SHIFT_L)])), "Aa");
        // Ctrl + písmeno nepíše
        assert_eq!(napis(&[r(kody::A, M::CTRL_L)]), vec![]);
        // ľavý Alt + ľavý Shift → EN; obrazovková klávesnica (Kinovňa) ukáže QWERTY a EN na medzerníku
        let v = napis(&[r(kody::LEFTALT, 0), r(kody::LEFTSHIFT, M::ALT_L)]);
        assert_eq!(v, vec![Kluc::Rozlozenie]);
        assert_eq!(orchidea_tv::klavesnica::rozlozenie(orchidea_tv::texty::Jazyk::Sk), Rz::En);
        assert_eq!(text(&napis(&[r(kody::Y, 0), r(kody::K2, 0)])), "y2");
        // kláves 🌐 na obrazovke → USB klávesnica znova slovensky
        orchidea_tv::klavesnica::dalsie_rozlozenie(orchidea_tv::texty::Jazyk::Sk);
        assert_eq!(text(&napis(&[r(kody::Y, 0)])), "z");
        // klávesy poľa a ovládača ako doteraz; desatinný kláves klávesnice čísel = bodka (adresy IP)
        assert_eq!(
            napis(&[r(14, 0), r(28, 0), r(1, 0), r(105, 0)]),
            vec![Kluc::Zmaz, Kluc::Ok, Kluc::Spat, Kluc::Vlavo]
        );
        assert_eq!(
            napis(&[r(kody::KPDOT, 0), r(102, 0), r(107, 0)]),
            vec![Kluc::Znak('.'), Kluc::Zaciatok, Kluc::Koniec]
        );
        assert_eq!(napis(&[r(158, 0), r(0x160, 0)]), vec![Kluc::Spat, Kluc::Ok], "Späť a OK ovládača X96");
        // riadok bez stavu (staršie) a neplatný stav
        assert!(matches!(vstup_z_riadku("KLAVES 30"), Some(Vstup::Klaves(30, 0))));
        assert!(matches!(vstup_z_riadku("KLAVES 30 65"), Some(Vstup::Klaves(30, 65))));
        assert!(vstup_z_riadku("KLAVES 30 128").is_none() && vstup_z_riadku("KLAVES 30 1 2").is_none());
        assert_eq!(tlacidlo_z_riadku("KLAVES 28 1"), Some(Tlacidlo::Ok), "prehrávač a OSD stav nepotrebujú");
        assert_eq!(riadok_klavesu(30, 0), "KLAVES 30");
        assert_eq!(riadok_klavesu(30, 1), "KLAVES 30 1");
        orchidea_tv::klavesnica::zabudni();
    }

    /// H70: tlačidlo Domov – CEC Root Menu, `KEY_HOMEPAGE`, klávesy Windows; domček ovládača X96 (`KEY_HOME`
    /// z prijímača IR – `sys::kod_ir` → `KEY_HOMEPAGE`); `KEY_HOME` z klávesnice ostáva „prvá položka“ (H41).
    /// H70 (vlastník 7. 12. 21:40): počas živej stanice ovládač X96 (kódy `KEY_*` cez KLÍČ) aj TV (CEC) rovnako –
    /// ▲ ďalšia, ▼ predošlá stanica, OK zoznam staníc, Späť zoznam, Domov na Domov, ◀ ▶ nič (posun v živom HLS nie),
    /// ⏯ pauza; ⏭ ⏮ ovládača X96 (`KEY_NEXT`, `KEY_PREVIOUS`) ďalšia / predošlá.
    #[test]
    fn h70_zive_vysielanie_ovladac_x96_aj_tv() {
        let z_riadku = |r: &str| krok_zivej(tlacidlo_z_riadku(r).unwrap_or_else(|| panic!("{r}")));
        for (x96, cec, krok) in [
            ("KLAVES 103", "CEC 1", KrokZivej::Stanica(1)),
            ("KLAVES 108", "CEC 2", KrokZivej::Stanica(-1)),
            ("KLAVES 352", "CEC 0", KrokZivej::Zoznam),
            ("KLAVES 158", "CEC 13", KrokZivej::Zoznam),
            ("KLAVES 172", "CEC 9", KrokZivej::Domov),
            // H80: ◀ ▶ = predošlý / ďalší jazyk zvuku
            ("KLAVES 105", "CEC 3", KrokZivej::Zvuk(-1)),
            ("KLAVES 106", "CEC 4", KrokZivej::Zvuk(1)),
            // H80: tlačidlo výberu zvuku – KEY_LANGUAGE (0x170), CEC Sound Select (0x33)
            ("KLAVES 368", "CEC 51", KrokZivej::Zvuk(1)),
            ("KLAVES 164", "CEC 97", KrokZivej::Prehravacu(ovladac::Prikaz::PauzaAleboPokracuj)),
            ("KLAVES 407", "CEC 48", KrokZivej::Stanica(1)),
            ("KLAVES 412", "CEC 49", KrokZivej::Stanica(-1)),
            ("KLAVES 517", "CEC 37", KrokZivej::Cislica(5)),
            // H421: žltá = ďalší jazyk zvuku, Info = panel stanice, Predošlá stanica; Titulky a ostatné farby nič
            ("KLAVES 400", "CEC 116", KrokZivej::Zvuk(1)),
            ("KLAVES 358", "CEC 53", KrokZivej::Panel),
            ("KLAVES 405", "CEC 50", KrokZivej::PoslednaStanica),
            ("KLAVES 370", "CEC 81", KrokZivej::Nic),
            ("KLAVES 398", "CEC 114", KrokZivej::Nic),
            ("KLAVES 399", "CEC 115", KrokZivej::Nic),
            ("KLAVES 401", "CEC 113", KrokZivej::Nic),
        ] {
            assert_eq!(z_riadku(x96), krok, "{x96}");
            assert_eq!(z_riadku(cec), krok, "{cec}");
        }
        // domček ovládača X96 (KEY_HOME z prijímača IR – KLÍČ ho posiela ako KEY_HOMEPAGE)
        assert_eq!(krok_zivej(ovladac::z_klavesu(crate::sys::kod_ir(102)).unwrap()), KrokZivej::Domov);
    }

    /// H70: riadok pomalého kreslenia Domova – čo trvalo (skladanie, prenos, kusy, podklad) a prečo nie z pamäte.
    #[test]
    fn h70_riadok_pomaleho_kreslenia() {
        let r = riadok_pomaleho_kreslenia(812, 790, 22, 1, 31, true, Some("pamäť bez obrazu"), true);
        assert_eq!(
            r,
            "TV Domov: pomalé kreslenie 812 ms – skladanie 790 ms (kusov kreslených 31, podklad nový), prenos 22 ms \
             (1 obdĺžnikov) · celé: pamäť bez obrazu · po prehrávaní (H70)"
        );
        let r = riadok_pomaleho_kreslenia(240, 230, 10, 2, 2, false, None, false);
        assert!(r.ends_with("(kusov kreslených 2), prenos 10 ms (2 obdĺžnikov) (H70)"), "{r}");
        let d = Domov::so_stupnicou(udaje(PocasieDomova::Bez), StupnicaTv::REFERENCNA);
        let v = vzhlad_h62(orchidea_tv::texty::Jazyk::Sk);
        assert_eq!(PamatDomova::nova(1.0).dovod_celeho(&d, &v), Some("pamäť bez obrazu"));
    }

    #[test]
    fn h70_tlacidlo_domov() {
        for r in ["CEC 9", "KLAVES 172", "KLAVES 125", "KLAVES 126"] {
            assert!(vstup_z_riadku(r).as_ref().is_some_and(je_domov), "{r}");
        }
        let ir = crate::sys::kod_ir(102);
        assert!(je_domov(&Vstup::Klaves(ir, 0)), "domček X96");
        for r in ["KLAVES 102", "CEC 13", "KLAVES 158", "CEC 11", "KLAVES 108"] {
            assert!(!vstup_z_riadku(r).as_ref().is_some_and(je_domov), "{r}");
        }
        assert!(!je_domov(&Vstup::Obraz(StavObrazu::Zapnuty)));
        // záznam kódov CEC: Domov a Ponuka áno, šípky nie, neznámy kód „nič“
        assert_eq!(popis_kodu_cec("CEC 9").as_deref(), Some("TV vstup (CEC): kód 0x09 → Domov"));
        assert_eq!(popis_kodu_cec("CEC 11").as_deref(), Some("TV vstup (CEC): kód 0x0B → Ponuka"));
        // H421: červené tlačidlo (F2) rozpoznané; F5 nie
        assert_eq!(popis_kodu_cec("CEC 114").as_deref(), Some("TV vstup (CEC): kód 0x72 → Farba(Cervena)"));
        assert_eq!(popis_kodu_cec("CEC 117").as_deref(), Some("TV vstup (CEC): kód 0x75 → nič"));
        assert_eq!(popis_kodu_cec("CEC 1"), None);
        assert_eq!(popis_kodu_cec("KLAVES 9"), None);
    }

    /// H70: kláves bez obrazu (šípka na okraji, Späť na Domove) a potom časovač (minúta) – meranie sa zahodí, obraz
    /// hodín ho neuzavrie (denník 7. 12. 20:35:00 „kláves → obraz 4270 ms“). Kláves, ktorý čaká na údaje zo siete,
    /// ostane merať.
    #[test]
    fn h70_meranie_klavesu_bez_obrazu() {
        let t0 = std::time::Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let mut s = SledovanieOdozvy::default();
        s.prijaty(ms(0));
        s.vybrany(ms(0));
        // nič sa nekreslilo, o 4,27 s minúta: časovač, potom prekreslenie hodín
        s.casovac();
        assert_eq!(
            s.obraz("Domov, v rade", ms(4270), ms(4270)),
            None,
            "obraz hodín nie je odpoveď na kláves"
        );
        // kláves s obrazom hneď – meria sa
        s.prijaty(ms(5000));
        s.vybrany(ms(5000));
        let r = s.obraz("Domov, v rade", ms(5001), ms(5200));
        assert!(r.is_some_and(|r| r.contains("200 ms")));
        // kláves, ktorý čaká na údaje (S3), časovač medzitým – meranie ostáva
        s.prijaty(ms(6000));
        s.vybrany(ms(6000));
        s.sprava(ms(6100));
        s.casovac();
        let r = s.obraz("S3", ms(6900), ms(6905)).expect("pomalý obraz po údajoch");
        assert!(r.contains("905 ms") && r.contains("údaje po 100 ms"), "{r}");
    }

    /// H70 (vlastník 7. 12.: „občas musím dvakrát kliknúť … najčastejšie na ikonu v rade pod“): z LÝRY každá šípka
    /// a z cieľa ďalšia (všetky postupnosti dĺžky 2) – Mozaika aj po radoch (4 veľkosti písma), s dlaždicou
    /// aplikácie hybridu, vlastnou dlaždicou servera médií a USB kľúčom aj bez nich. Každá šípka, ktorá má v smere
    /// prvok, sa naň presunie **na jedno stlačenie** (`Akcia::Prekresli`), bez prvku nič; obraz po dokreslení oblasti
    /// je bod po bode celé kreslenie (zameranie na obrazovke = zameranie modelu – nikdy „neviditeľný“ krok).
    #[test]
    fn h70_z_lyry_kazda_sipka_jeden_krok_bod_po_bode() {
        use orchidea_tv::navigacia::{Smer, dalsi};
        use orchidea_tv::{Kluc, PrvokDomova};
        let v = vzhlad_h62(orchidea_tv::texty::Jazyk::Sk);
        let lyra = PrvokDomova::Aplikacia(Aplikacia::Lyra);
        let smery = [
            (Kluc::Hore, Smer::Hore),
            (Kluc::Dole, Smer::Dole),
            (Kluc::Vlavo, Smer::Vlavo),
            (Kluc::Vpravo, Smer::Vpravo),
        ];
        // ikona PNG ako z karty (`S3/IKONA.PNG`) – priehľadný kruh 64 × 64
        let ikona = {
            use orchidea_formaty::obraz::{Model, Obraz, Vzorky};
            let mut b = Vec::with_capacity(64 * 64 * 4);
            for y in 0..64i32 {
                for x in 0..64i32 {
                    let vnutri = (x - 32) * (x - 32) + (y - 32) * (y - 32) < 400;
                    b.extend_from_slice(&[0xF0, 0xB0, 0x20, if vnutri { 255 } else { 0 }]);
                }
            }
            let o = Obraz::novy(64, 64, Model::Rgb, true, Vzorky::U8(b)).ok();
            o.and_then(|o| orchidea_formaty::png::zapis(&o, &Default::default()).ok())
        };
        for vp in VelkostPisma::VSETKY {
            for plne in [false, true] {
                let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(79, 0, vp));
                let mut u = udaje(PocasieDomova::Bez);
                u.pokracovanie.clear();
                if plne {
                    crate::aplikacia_hybridu::zarad_dlazdicu(&mut u.aplikacie);
                    u.zdroje = vec![
                        (DruhZdroja::UsbKluc, true),
                        (DruhZdroja::Karta, false),
                        (DruhZdroja::DomacaSiet, true),
                    ];
                }
                let mut d = Domov::so_stupnicou(u, st);
                if plne {
                    let _ = d.nastav_dlazdicu(Aplikacia::MedialnyServer, Some("Kinovna"), ikona.as_deref());
                    let _ = d.nastav_dlazdicu(Aplikacia::Doplnok, Some("Aplikácia"), None);
                }
                let mut pamat = PamatDomova::nova(1.0);
                let mut tv = vec![0u8; pamat.sirka * pamat.vyska * 4];
                for (k1, s1) in smery {
                    for (k2, s2) in smery {
                        let _ = d.zamer(lyra);
                        kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, None, false);
                        for (k, s) in [(k1, s1), (k2, s2)] {
                            let meno =
                                format!("{vp:?} plné {plne} {k1:?}+{k2:?} krok {k:?} z {:?}", d.zamerany());
                            let obd: Vec<_> = d.prvky().iter().map(|(_, o)| *o).collect();
                            let i = d.prvky().iter().position(|(p, _)| *p == d.zamerany()).unwrap();
                            let ciel = dalsi(&obd, i, s).map(|j| d.prvky()[j].0);
                            match (d.udalost(Udalost::Kluc(k)), ciel) {
                                (Akcia::Prekresli(o), Some(c)) => {
                                    assert_eq!(d.zamerany(), c, "{meno}");
                                    kresli_na_tv_h62(&mut tv, &mut pamat, &d, &v, Some(o), true);
                                    assert_eq!(rozdiel_h62(&tv, &d, &v, 1.0), 0, "{meno}: obraz ≠ model");
                                }
                                (Akcia::Nic, None) => {}
                                (a, c) => panic!("{meno}: akcia {a:?}, prvok v smere {c:?}"),
                            }
                        }
                    }
                }
            }
        }
    }

    // -----------------------------------------------------------------------------------------------------------
    // H94: šetrič „Nočná orchidea“ a spoločné pravidlá šetriča
    // -----------------------------------------------------------------------------------------------------------

    fn nocna(po_min: u16) -> NastaveniaSetrica {
        NastaveniaSetrica { druh: DruhSetrica::NocnaOrchidea, po_min, ..NastaveniaSetrica::default() }
    }

    fn album(po_min: u16) -> NastaveniaSetrica {
        NastaveniaSetrica { druh: DruhSetrica::Album, po_min, ..NastaveniaSetrica::default() }
    }

    /// Zhasínanie u správcu systému tak, ako ho nastaví riadok Domova `SETRIC N` (cez [`riadok_domova`]).
    fn zhasinanie_spravcu(
        ulozeny: Option<NastaveniaSetrica>,
        zhasni: Option<u32>,
        vypni: Option<u32>,
    ) -> crate::chlad::Zhasinanie {
        let mut r = RiadenieTv::default();
        let riadok = format!("{RIADOK_SETRIC} {}", setric_po_min(ulozeny, zhasni));
        match riadok_domova(&riadok) {
            RiadokDomova::Setric(n, cierna) => (r.setric, r.setric_cierna) = ((n > 0).then_some(n), cierna),
            x => panic!("{riadok}: {x:?}"),
        }
        r.zhasinanie(crate::chlad::Zhasinanie::pre_tv(zhasni, vypni))
    }

    /// (uložený šetrič, `zhasni=`, `vypni=`) → (šetrič po s, vypnutý po s, zdroj času)
    type Pripad =
        (Option<NastaveniaSetrica>, Option<u32>, Option<u32>, Option<u64>, Option<u64>, &'static str);

    /// H94: ako sa kombinuje „Zapnúť po“ (uložený šetrič) so `zhasni=` a `vypni=` zo `SKLENIK.TXT` – kedy začne
    /// šetrič („čierny“ u správcu systému) a kedy sa obraz vypne (najskôr 30 min po začiatku šetriča, `vypni=0`
    /// nikdy); bez šetriča (`zhasni=0`, nič uložené) ako doteraz.
    #[test]
    fn h94_setric_po_case_a_zhasni() {
        // H238: predvolený druh Filmy (bez pozadí Nočná orchidea) – časy „Zapnúť po“ od druhu nezávisia
        assert_eq!(NastaveniaSetrica::default().druh, DruhSetrica::FilmyS3);
        let pripady: [Pripad; 9] = [
            // nič uložené, nič v SKLENIK.TXT: predvolené – Nočná orchidea po 10 min, vypnutý po 40 min (predtým
            // čierny po 3 a vypnutý po 10 min)
            (None, None, None, Some(600), Some(2400), "predvolené"),
            // nič uložené, zhasni=5: Nočná orchidea po 5 min (zhasni= má prednosť pred predvoleným)
            (None, Some(5), None, Some(300), Some(2100), "zhasni= zo SKLENIK.TXT"),
            (None, Some(5), Some(120), Some(300), Some(7200), "zhasni= zo SKLENIK.TXT"),
            // nič uložené, zhasni=0 (nikdy): žiadny šetrič, ako doteraz (vypnutý podľa vypni=)
            (None, Some(0), None, None, Some(600), "zhasni= zo SKLENIK.TXT"),
            (None, Some(0), Some(0), None, None, "zhasni= zo SKLENIK.TXT"),
            // uložený šetrič: „Zapnúť po“ má prednosť pred zhasni= (aj pred zhasni=0)
            (Some(nocna(15)), Some(3), Some(120), Some(900), Some(7200), "Zapnúť po"),
            (Some(nocna(5)), Some(0), None, Some(300), Some(2100), "Zapnúť po"),
            (Some(nocna(60)), None, None, Some(3600), Some(5400), "Zapnúť po"),
            // album rovnako (jedna spoločná funkcia); vypni=0 = nikdy
            (Some(album(10)), None, Some(0), Some(600), None, "Zapnúť po"),
        ];
        for (ulozeny, zhasni, vypni, cierny, vypnuty, zdroj) in pripady {
            let z = zhasinanie_spravcu(ulozeny, zhasni, vypni);
            assert_eq!(
                (z.cierny_po_s, z.vypnuty_po_s),
                (cierny, vypnuty),
                "{ulozeny:?} {zhasni:?} {vypni:?}"
            );
            assert_eq!(zdroj_po_min(ulozeny, zhasni), zdroj);
        }
        assert_eq!(setric_po_min(None, Some(100_000)), u16::MAX, "veľké číslo sa nepreteká");
    }

    /// H101: vstup Domova z riadku `OBRAZ …`, ako ho pošle správca systému ([`RiadenieTv::obraz`] – [`slovo_pokynu`]).
    fn od_spravcu(s: StavObrazu, setric: bool) -> Vstup {
        vstup_z_riadku(&format!("OBRAZ {}", slovo_pokynu(s, setric))).expect("riadok OBRAZ")
    }

    /// H94, H101: slučka Domova (Nočná orchidea po `po` min) nad pokynmi správcu systému (čas, stav, smie byť šetrič)
    /// – čo Domov ukázal a kedy (stav roviny a šetrič ako `Obrazovka`: šetrič svieti na zapnutej rovine).
    fn domov_po_pokynoch(
        po: u16,
        pokyny: impl Iterator<Item = (u64, StavObrazu, bool)>,
    ) -> Vec<(u64, &'static str)> {
        let mut ukazane = Vec::new();
        let mut setric = false;
        let mut stav = StavObrazu::Zapnuty;
        for (t, s, smie) in pokyny {
            let k = krok_obrazu(stav, setric, &od_spravcu(s, smie));
            match k {
                KrokObrazu::Nic => {}
                KrokObrazu::Prebud => {
                    (setric, stav) = (false, StavObrazu::Zapnuty);
                    ukazane.push((t, "zapnuty"));
                }
                KrokObrazu::Zhasni(_) | KrokObrazu::Setric => {
                    match zhasnutie_domova(k, DruhSetrica::NocnaOrchidea, po, true) {
                        Some(Zhasnutie::Setric) => {
                            // šetrič zapne rovinu pri prvom obraze (`prenes_setric`)
                            (setric, stav) = (true, StavObrazu::Zapnuty);
                            ukazane.push((t, "nočná orchidea"));
                        }
                        Some(Zhasnutie::Obraz(s)) => {
                            (setric, stav) = (false, s);
                            ukazane.push((t, slovo_obrazu(s)));
                        }
                        x => panic!("{t} s: {x:?}"),
                    }
                }
                KrokObrazu::Spracuj => panic!("{t} s: {k:?}"),
            }
        }
        ukazane
    }

    /// H94: zapnutie po čase – správca systému pošle `OBRAZ setric` (H101; predtým `OBRAZ cierny`) po „Zapnúť po“,
    /// Domov nad sebou ukáže Nočnú orchideu (zvolený album album; nad S3 a oknom Počasia čierny obraz); `OBRAZ vypnuty`
    /// po 30 min šetrič ukončí.
    #[test]
    fn h94_nocna_orchidea_zapne_po_case() {
        let z = zhasinanie_spravcu(None, None, None);
        let po = setric_po_min(None, None);
        let pokyny = (0..3000).step_by(30).map(|t| (t, z.stav(t), z.stav(t) == StavObrazu::Cierny));
        assert_eq!(domov_po_pokynoch(po, pokyny), [(600, "nočná orchidea"), (2400, "vypnuty")]);
        // nad S3 a oknom Počasia čierny obraz; album pri zvolenom albume; bez šetriča (zhasni=0) čierny
        let (cierny, setric) = (StavObrazu::Cierny, KrokObrazu::Setric);
        let obraz = |s| Some(Zhasnutie::Obraz(s));
        assert_eq!(zhasnutie_domova(setric, DruhSetrica::NocnaOrchidea, 10, false), obraz(cierny));
        assert_eq!(zhasnutie_domova(setric, DruhSetrica::Album, 10, true), Some(Zhasnutie::Setric));
        assert_eq!(zhasnutie_domova(setric, DruhSetrica::Album, 10, false), obraz(cierny));
        assert_eq!(zhasnutie_domova(setric, DruhSetrica::NocnaOrchidea, 0, true), obraz(cierny));
        let vypnuty = StavObrazu::Vypnuty;
        for druh in [DruhSetrica::NocnaOrchidea, DruhSetrica::Album] {
            assert_eq!(zhasnutie_domova(KrokObrazu::Zhasni(vypnuty), druh, 10, true), obraz(vypnuty));
            // H101: `OBRAZ cierny` (ochrana pamäte R164) nad Domovom – čierny obraz, nie šetrič
            assert_eq!(zhasnutie_domova(KrokObrazu::Zhasni(cierny), druh, 10, true), obraz(cierny));
        }
        assert_eq!(zhasnutie_domova(KrokObrazu::Nic, DruhSetrica::Album, 10, true), None);
    }

    /// **H191 (krok 1 návrhu H185), H216:** jeden spúšťač – pre každý druh šetriča ([`DruhSetrica::VSETKY`]) jedno
    /// rozhodnutie: nad Domovom `OBRAZ setric` → šetrič (okrem Čiernej obrazovky – čierny obraz), čo sa spustí, určí
    /// [`spustenie_setrica`] (obrázkový bez služby → Nočná orchidea s dôvodom v denníku). V kóde (bez skúšok) sa
    /// obrázkový šetrič, buffer šetriča a žiadosť o prvý obrázok spúšťajú **len** v [`spusti_druh`], služby len
    /// v [`SluzbySetrica::sluzba`] a Nočná orchidea len v [`spusti_druh`] a pri albume bez fotiek bez striedania
    /// ([`sprava_albumu`]) – nový druh šetriča sa nedá napísať dvakrát nepozorovane.
    #[test]
    fn h191_jeden_spustac_setrica() {
        use SpustenieSetrica as S;
        for druh in DruhSetrica::VSETKY {
            let z = zhasnutie_domova(KrokObrazu::Setric, druh, 5, true);
            let cakane = if druh == DruhSetrica::Cierna {
                Zhasnutie::Obraz(StavObrazu::Cierny)
            } else {
                Zhasnutie::Setric
            };
            assert_eq!(z, Some(cakane), "{druh:?}");
            for sluzba in [false, true] {
                // H240: aj fotky z voľných zdrojov
                let c = match (druh, sluzba) {
                    (
                        DruhSetrica::Album
                        | DruhSetrica::FilmyS3
                        | DruhSetrica::FotkySlovensko
                        | DruhSetrica::FotkyZem
                        | DruhSetrica::SvetoveMaliarstvo
                        | DruhSetrica::SlovenskeUmenie,
                        true,
                    ) => S::Obrazky(druh),
                    (
                        DruhSetrica::Album
                        | DruhSetrica::FilmyS3
                        | DruhSetrica::FotkySlovensko
                        | DruhSetrica::FotkyZem
                        | DruhSetrica::SvetoveMaliarstvo
                        | DruhSetrica::SlovenskeUmenie,
                        false,
                    ) => S::NocnaOrchidea { nedostupny: Some(druh) },
                    (DruhSetrica::NocnaOrchidea | DruhSetrica::Striedat, _) => {
                        S::NocnaOrchidea { nedostupny: None }
                    }
                    (DruhSetrica::Cierna, _) => S::Cierna,
                };
                assert_eq!(spustenie_setrica(druh, sluzba), c, "{druh:?} služba {sluzba}");
            }
        }
        // zdroj bez skúšok: každé volanie spúšťania šetriča leží v jedinej funkcii
        let zdroj = include_str!("tv_obrazovka.rs");
        let kod = &zdroj[..zdroj.find("#[cfg(test)]\nmod skusky {").expect("skúšky")];
        // meno funkcie (aj metódy), v ktorej leží bajt `i`
        let funkcia = |i: usize| {
            kod[..i]
                .lines()
                .rev()
                .find_map(|r| {
                    let r = r.trim_start();
                    let r = r.strip_prefix("pub(crate) ").or_else(|| r.strip_prefix("pub ")).unwrap_or(r);
                    r.strip_prefix("fn ").map(|f| f.split(['(', '<']).next().unwrap_or("").trim().to_string())
                })
                .expect("funkcia")
        };
        let mut volania: Vec<(String, String)> = Vec::new();
        for vzor in [
            "AlbumDomova::novy(",
            "PrikazAlbumu::Zacni",
            "spusti_album(",
            "spusti_filmy(",
            "spusti_fotky(",
            "zacni_nocnu(",
        ] {
            for (i, _) in kod.match_indices(vzor) {
                if kod[..i].ends_with("fn ") {
                    continue;
                }
                volania.push((vzor.to_string(), funkcia(i)));
            }
        }
        for (vzor, f) in &volania {
            let smie: &[&str] = match vzor.as_str() {
                "zacni_nocnu(" => &["spusti_druh", "sprava_albumu"],
                "spusti_album(" | "spusti_filmy(" | "spusti_fotky(" => &["sluzba"],
                _ => &["spusti_druh"],
            };
            assert!(smie.contains(&f.as_str()), "{vzor} v {f} – šetrič sa spúšťa len v spusti_druh");
        }
        assert!(volania.iter().any(|(v, f)| v == "AlbumDomova::novy(" && f == "spusti_druh"), "{volania:?}");
        // spúšťač volajú slučka Domova (`beh`) aj obrazovky s vlastnou slučkou – nikto iný; druh spúšťa len on,
        // striedanie (ďalší šetrič, nové obdobie)
        let volajuci = |meno: &str| {
            let mut v: Vec<String> = kod
                .match_indices(meno)
                .filter(|(i, _)| !kod[..*i].ends_with("fn "))
                .map(|(i, _)| funkcia(i))
                .collect();
            v.sort();
            v.dedup();
            v
        };
        assert_eq!(volajuci("spusti_setric("), ["beh", "setric_nad_relaciou"]);
        assert_eq!(volajuci("spusti_druh("), ["prestriedaj", "sprava_albumu", "spusti_setric"]);
    }

    /// **H225 – prepnutie HDMI počas behu** (skúška 11. 12. na 02: umelý monitor → TV, obrovské ikony, pomohol až
    /// reštart): riadok správcu systému `HDMI hotplug` → vstup; odpojený výstup – nič (čaká sa na pripojenie); iný
    /// EDID – obrazovka znova; ten istý – nič. Stupnica z EDID umelého monitora (79 × 0 cm, rozmer z DTD 34 × 20 cm)
    /// a televízora (95 × 54 cm) je iná – Domov ju po udalosti prepočíta (simulovaná zmena EDID).
    #[test]
    fn h229_zvuk_edid_riadok() {
        // EDID: základný blok + CTA-861 s krátkymi popismi zvuku – LPCM 2 k. 32/44,1/48 kHz 16/20/24 b, AC-3 6 k.
        // 48 kHz do 640 kb/s, E-AC-3 8 k. 48 kHz (bajt 3 – profil 0), DTS 6 k. 48 kHz
        let mut d = vec![0u8; 256];
        d[..8].copy_from_slice(&[0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0]);
        let mut c = vec![0x02, 0x03, 0, 0x40];
        c.extend([
            (1 << 5) | 12,
            (1 << 3) | 1,
            0b111,
            0b111,
            (2 << 3) | 5,
            0b100,
            80,
            (10 << 3) | 7,
            0b100,
            0,
        ]);
        c.extend([(7 << 3) | 5, 0b100, 192]);
        c[2] = c.len() as u8;
        c.resize(127, 0);
        let sucet = c.iter().fold(0u8, |a, &x| a.wrapping_add(x));
        c.push(0u8.wrapping_sub(sucet));
        d[128..].copy_from_slice(&c);
        let zaklad = "TV zvuk EDID: LPCM 2 k. 32/44,1/48 kHz 16/20/24 b · AC-3 6 k. 48 kHz do 640 kb/s · E-AC-3 8 k. \
                      48 kHz · DTS 6 k. 48 kHz do 1536 kb/s · bez bloku HDMI (DVI?)";
        use sklenik_karta::ZvukVystup;
        let a = riadok_zvuku_edid(&d, ZvukVystup::Automaticky);
        assert!(a.starts_with(&format!("{zaklad} · zvuk_vystup=automaticky → ")), "{a}");
        // H331: EDID bez bloku reproduktorov = najviac 2 reproduktory – automatika Dolby neposiela
        assert!(a.ends_with("→ stereo (H331: televízor hlási najviac 2 reproduktory – Dolby dekóduje krabička; priechod len voľbou zvuk_vystup=priechod)"), "{a}");
        assert!(riadok_zvuku_edid(&d, ZvukVystup::Priechod).contains("→ priechod AC-3, E-AC-3, inak stereo"));
        // zostava s viac reproduktormi (blok Speaker Allocation: FL/FR, LFE, FC, RL/RR) – priechod
        let mut zostava = d.clone();
        let koniec = zostava[130] as usize;
        zostava.splice(128 + koniec..128 + koniec + 4, [(4 << 5) | 3, 0x0F, 0, 0]);
        zostava[130] += 4;
        let sucet = zostava[128..255].iter().fold(0u8, |a, &x| a.wrapping_add(x));
        zostava[255] = 0u8.wrapping_sub(sucet);
        let a = riadok_zvuku_edid(&zostava, ZvukVystup::Automaticky);
        assert!(a.contains("reproduktory FL/FR LFE FC RL/RR"), "{a}");
        assert!(a.contains("zvuk_vystup=automaticky → priechod AC-3, E-AC-3, inak stereo"), "{a}");
        assert_eq!(
            riadok_zvuku_edid(&d, ZvukVystup::Stereo),
            format!("{zaklad} · zvuk_vystup=stereo → stereo (priechod AC-3, E-AC-3 vypnuté voľbou)")
        );
        // monitor bez rozšírenia CTA (len základný blok) – bez zvuku, stereo
        assert_eq!(
            riadok_zvuku_edid(&d[..128], ZvukVystup::Automaticky),
            "TV zvuk EDID: bez zvuku (EDID bez rozšírenia CTA-861) · zvuk_vystup=automaticky → stereo"
        );
        // ten istý EDID druhýkrát (návrat z filmu) – bez riadku; iný (hotplug) – riadok
        let mut iny = d.clone();
        iny[0x80 + 4 + 1] = (1 << 3) | 5; // LPCM 6 k.
        let s = iny[128..255].iter().fold(0u8, |a, &x| a.wrapping_add(x));
        iny[255] = 0u8.wrapping_sub(s);
        *ZVUK_EDID.lock().unwrap() = Some(d.clone());
        assert_eq!(novy_riadok_zvuku_edid(&d), None);
        assert!(novy_riadok_zvuku_edid(&iny).is_some_and(|r| r.starts_with("TV zvuk EDID: LPCM 6 k.")));
        assert_eq!(novy_riadok_zvuku_edid(&iny), None);
    }

    #[test]
    fn h225_hdmi_hotplug_novy_edid() {
        assert!(matches!(vstup_z_riadku(RIADOK_HDMI), Some(Vstup::Hdmi)));
        assert!(vstup_z_riadku("HDMI iné").is_none());
        let edid = |b21: u8, b22: u8| {
            let mut e = vec![0u8; 128];
            e[..8].copy_from_slice(&[0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0]);
            e[18] = 1;
            e[19] = 4;
            e[21] = b21;
            e[22] = b22;
            let sucet = e[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            e[127] = 0u8.wrapping_sub(sucet);
            e
        };
        let (umely, tv) = (edid(79, 0), edid(95, 54));
        assert_eq!(krok_hdmi(&umely, false, None), KrokHdmi::Odpojeny);
        assert_eq!(krok_hdmi(&umely, true, Some(&tv)), KrokHdmi::Znova);
        assert_eq!(krok_hdmi(&tv, true, Some(&tv)), KrokHdmi::TenIsty);
        assert_eq!(krok_hdmi(&tv, true, None), KrokHdmi::Znova, "monitor bez EDID");
        assert_eq!(krok_hdmi(&[], true, None), KrokHdmi::TenIsty);
        let st = |e: &[u8]| StupnicaTv::pre(&MeraniaObrazovky::z_edid_bloku(e, VelkostPisma::Bezne));
        assert_ne!(st(&umely), st(&tv), "umelý monitor a televízor – iná stupnica");
    }

    /// **H236 – odpojenie → čakanie → pripojenie iného EDID** (skúška 12. 12. na 02 X96 Max Plus: „výstup odpojený“
    /// 08:00:46, po zapojení do TV žiadny riadok, ikony v stupnici umelého monitora): po odpojení Domov čaká;
    /// pripojenie (udalosť alebo kláves) zistí výstup znova – televízor s iným EDID = obrazovka a stupnica znova;
    /// EDID hneď po pripojení ešte nie je → ďalší pokus po 300 ms (nie záložné režimy jadra bez EDID).
    #[test]
    fn h236_hdmi_odpojenie_cakanie_pripojenie() {
        let edid = |b21: u8, b22: u8| {
            let mut e = vec![0u8; 128];
            e[..8].copy_from_slice(&[0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0]);
            e[18] = 1;
            e[19] = 4;
            e[21] = b21;
            e[22] = b22;
            let sucet = e[..127].iter().fold(0u8, |a, &b| a.wrapping_add(b));
            e[127] = 0u8.wrapping_sub(sucet);
            e
        };
        let (umely, tv) = (edid(79, 0), edid(95, 54));
        // jadro: odpojený, potom pripojený bez EDID (DDC ešte nie), potom televízor
        let mut vystup = vec![(false, None), (true, None), (true, Some(tv.clone()))].into_iter();
        let mut cakania = Vec::new();
        let mut s = SledovanieHdmi::default();
        let mut zisti = |s: &mut SledovanieHdmi, stary: &[u8]| {
            s.zisti(stary, || vystup.next().unwrap_or((false, None)), |d| cakania.push(d))
        };
        assert!(!s.caka());
        assert_eq!(zisti(&mut s, &umely), (KrokHdmi::Odpojeny, 1), "odpojenie");
        assert!(s.caka(), "čaká sa na pripojenie");
        assert_eq!(zisti(&mut s, &umely), (KrokHdmi::Znova, 2), "pripojenie – EDID na 2. pokus");
        assert!(!s.caka());
        assert_eq!(cakania, [ODSTUP_EDID]);
        // monitor bez EDID ani po 3 pokusoch – obrazovka znova (záložné režimy), nečaká sa donekonečna
        let mut s = SledovanieHdmi::default();
        let mut n = 0;
        let r = s.zisti(
            &tv,
            || {
                n += 1;
                (true, None)
            },
            |_| {},
        );
        assert_eq!((r, n), ((KrokHdmi::Znova, POKUSY_EDID), POKUSY_EDID));
        // ten istý televízor po odpojení – nič (jadro obnoví režim samo), čakanie končí
        let mut s = SledovanieHdmi { odpojeny: true };
        assert_eq!(s.zisti(&tv, || (true, Some(tv.clone())), |_| {}), (KrokHdmi::TenIsty, 1));
        assert!(!s.caka());
        // riadky denníka: kláves bez televízora nič, kláves s novým televízorom áno, EDID na 2. pokus áno
        assert_eq!(riadok_hdmi_znova(KrokHdmi::Odpojeny, 1, true), None);
        assert!(
            riadok_hdmi_znova(KrokHdmi::Znova, 1, true).is_some_and(|r| r.contains("kláves len prebudil"))
        );
        assert!(riadok_hdmi_znova(KrokHdmi::Znova, 2, false).is_some_and(|r| r.contains("EDID na 2. pokus")));
        assert_eq!(riadok_hdmi_znova(KrokHdmi::TenIsty, 1, false), None);
        // iný EDID = iná stupnica (umelý monitor „79 × 0 cm“ → televízor 95 × 54 cm)
        let st = |e: &[u8]| StupnicaTv::pre(&MeraniaObrazovky::z_edid_bloku(e, VelkostPisma::Bezne));
        assert_ne!(st(&umely), st(&tv));
    }

    /// **H236** (vlastník 12. 12.: „pri návrate z akéhokoľvek podokna kurzor na S3“): zameranie na dlaždicu S3 – zo
    /// zamerania inde (Počasie, Nastavenia, zdroj); bez dlaždice S3 ostáva doterajšie. Zdroj: slučka Domova volá
    /// `zamer_s3` pri štarte a pred každým návratom (Nastavenia, Živá TV, Filmy a seriály, film z USB, otvorenie S3,
    /// prebudenie po šetriči, tri zatvorenia okna Počasia) a prebudenie po tlačidle Vypnúť po predvolenom prvku.
    #[test]
    fn h236_zameranie_na_s3_po_navrate() {
        use orchidea_tv::PrvokDomova as P;
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne));
        let s3 = P::Aplikacia(Aplikacia::MedialnyServer);
        let u = udaje(PocasieDomova::Bez);
        assert!(u.aplikacie.contains(&Aplikacia::MedialnyServer), "S3 je medzi aplikáciami Domova");
        let mut d = Domov::so_stupnicou(u.clone(), st);
        for ine in [P::Pocasie, P::System(Aplikacia::Vypnut), P::Zdroje, P::Aplikacia(Aplikacia::ZivaTv)] {
            d.zamer(ine);
            zamer_s3(&mut d);
            assert_eq!(d.zamerany(), s3, "z {ine:?}");
        }
        assert_eq!(zamer_s3(&mut d), Akcia::Nic, "už zameraná – bez prekreslenia");
        // po Vypnúť: kláves Domov (predvolený prvok), potom S3
        d.udalost(Udalost::Kluc(Kluc::Domov));
        zamer_s3(&mut d);
        assert_eq!(d.zamerany(), s3);
        // bez dlaždice S3 – doterajšie zameranie
        let mut bez = u;
        bez.aplikacie.retain(|a| *a != Aplikacia::MedialnyServer);
        let mut d = Domov::so_stupnicou(bez, st);
        let pred = d.zamerany();
        assert_eq!(zamer_s3(&mut d), Akcia::Nic);
        assert_eq!(d.zamerany(), pred);
        // zdroj slučky Domova: štart a všetky návraty
        let zdroj = include_str!("tv_obrazovka.rs");
        let kod = &zdroj[..zdroj.find("#[cfg(test)]\nmod skusky {").expect("skúšky")];
        let telo = |f: &str| {
            let z = kod.find(&format!("\nfn {f}(")).expect("funkcia");
            let k = kod[z + 1..].find("\nfn ").map_or(kod.len(), |k| z + 1 + k);
            &kod[z..k]
        };
        // H337: +1 – okno Počasia zatvorené samo po mieste domácnosti zo zberača; H394: +1 – plagát Kinovne na Domove
        // (detail titulu – po Späť na dlaždicu S3); H453: −1 – Živá TV cez `skratky_domova::po_iptv` (bez filmu S3)
        assert_eq!(telo("beh").matches("zamer_s3(&mut d);").count(), 11, "štart a návraty v slučke Domova");
        assert!(
            telo("prebud").contains("Kluc::Domov));\n        // H236"),
            "po Vypnúť S3 po predvolenom prvku"
        );
    }

    /// **H240:** balíky na sťahovanie podľa šetriča (aj v striedaní) a pokoj – ako originály pozadí H225.
    #[test]
    fn h240_baliky_a_pokoj_na_stahovanie() {
        use orchidea_tv::nastavenia::SadaSetricov;
        let n = |druh, striedat| NastaveniaSetrica { druh, striedat, ..NastaveniaSetrica::default() };
        assert_eq!(baliky_setrica(&n(DruhSetrica::FotkySlovensko, SadaSetricov::VSETKY)), ["slovensko"]);
        assert_eq!(
            baliky_setrica(&n(DruhSetrica::Striedat, SadaSetricov::VSETKY)),
            ["slovensko", "zem-z-vesmiru", "svetove-maliarstvo", "slovenske-umenie"],
            "striedanie – obe fotky a H241 obe umenia"
        );
        assert_eq!(
            baliky_setrica(&n(DruhSetrica::SvetoveMaliarstvo, SadaSetricov(7))),
            ["svetove-maliarstvo"]
        );
        assert_eq!(
            baliky_setrica(&n(DruhSetrica::Striedat, SadaSetricov(96))),
            ["svetove-maliarstvo", "slovenske-umenie"]
        );
        assert!(baliky_setrica(&n(DruhSetrica::Striedat, SadaSetricov(7))).is_empty(), "sada bez fotiek");
        assert!(baliky_setrica(&n(DruhSetrica::Album, SadaSetricov::VSETKY)).is_empty());
        let dve = Some(Duration::from_secs(150));
        assert!(pokoj_na_stahovanie(dve, false, Some(62.0), 55.0));
        assert!(!pokoj_na_stahovanie(dve, false, Some(65.0), 55.0), "nad stropom (cieľ + 10 °C)");
        assert!(!pokoj_na_stahovanie(dve, true, Some(50.0), 55.0), "film");
        assert!(
            !pokoj_na_stahovanie(Some(Duration::from_secs(60)), false, Some(50.0), 55.0),
            "kláves pred 1 min"
        );
        assert!(!pokoj_na_stahovanie(dve, false, None, 55.0), "teplota neznáma");
        assert_eq!(meno_setrica(DruhSetrica::FotkyZem), "fotky Zem z vesmíru");
        assert_eq!(meno_setrica(DruhSetrica::SlovenskeUmenie), "slovenské umenie");
    }

    /// **H386:** v obraze u používateľa sa plnia všetky štyri albumy – aj pri predvolenom šetriči Filmy (bez
    /// balíka) a Nočnej orchidei; balíky zvoleného šetriča vpredu, každý raz.
    #[test]
    fn h386_baliky_u_pouzivatela() {
        use orchidea_tv::nastavenia::SadaSetricov;
        let n = |druh, striedat| NastaveniaSetrica { druh, striedat, ..NastaveniaSetrica::default() };
        let vsetky = ["slovensko", "zem-z-vesmiru", "svetove-maliarstvo", "slovenske-umenie"];
        assert_eq!(
            baliky_pouzivatela(&NastaveniaSetrica::default()),
            vsetky,
            "predvolené Filmy – všetky albumy"
        );
        assert_eq!(baliky_pouzivatela(&n(DruhSetrica::NocnaOrchidea, SadaSetricov::VSETKY)), vsetky);
        assert_eq!(
            baliky_pouzivatela(&n(DruhSetrica::SlovenskeUmenie, SadaSetricov::VSETKY)),
            ["slovenske-umenie", "slovensko", "zem-z-vesmiru", "svetove-maliarstvo"],
            "zvolený šetrič prvý"
        );
        assert_eq!(
            baliky_pouzivatela(&n(DruhSetrica::Striedat, SadaSetricov(96))),
            ["svetove-maliarstvo", "slovenske-umenie", "slovensko", "zem-z-vesmiru"]
        );
        // mimo režimu používateľa ako doteraz – len zvolený šetrič
        assert!(baliky_setrica(&NastaveniaSetrica::default()).is_empty());
    }

    #[test]
    fn h216_obdobia_a_striedanie() {
        use orchidea_tv::nastavenia::SadaSetricov;
        // pondelok 8. 12. 2025 0:00 miestneho času (dni od 1. 1. 1970)
        let pondelok = dni_z_datumu(2025, 12, 8) * 86_400;
        assert_eq!((dni_z_datumu(2025, 12, 8) + 3).rem_euclid(7), 0, "8. 12. 2025 je pondelok");
        for (interval, h) in [(7_200u32, 2i64), (21_600, 6), (43_200, 12), (86_400, 24)] {
            let (o, zvysok) = obdobie_setrica(pondelok + 3600 * h - 1, interval);
            assert_eq!(zvysok, 1, "{h} h – sekunda pred hranicou");
            assert_eq!(obdobie_setrica(pondelok + 3600 * h, interval).0, o + 1, "{h} h – nové obdobie");
            assert_eq!(obdobie_setrica(pondelok, interval).1, 3600 * h, "{h} h od polnoci");
        }
        // týždeň od pondelka 0:00: nedeľa 23:59:59 je ešte starý týždeň
        let t = 604_800;
        assert_eq!(obdobie_setrica(pondelok, t).1, 604_800);
        assert_eq!(obdobie_setrica(pondelok - 1, t).0 + 1, obdobie_setrica(pondelok, t).0);
        assert_eq!(obdobie_setrica(pondelok + 6 * 86_400 + 86_399, t).0, obdobie_setrica(pondelok, t).0);
        // striedanie
        // H246 S6: predvolená sada je Orchidea · Album · Filmy; tu sada všetkých (aj fotky a umenie)
        let predvolene = NastaveniaSetrica { druh: DruhSetrica::Striedat, ..NastaveniaSetrica::default() };
        assert_eq!(
            (0..4).map(|k| druh_striedania(&predvolene, k, &[])).collect::<Vec<_>>(),
            [
                DruhSetrica::NocnaOrchidea,
                DruhSetrica::Album,
                DruhSetrica::FilmyS3,
                DruhSetrica::NocnaOrchidea
            ]
        );
        let n = NastaveniaSetrica { striedat: SadaSetricov::VSETKY, ..predvolene };
        let po_rade: Vec<DruhSetrica> = (0..6).map(|k| druh_striedania(&n, k, &[])).collect();
        // H240: predvolená sada aj s fotkami (Slovensko, Zem z vesmíru); H241 aj umenie
        use DruhSetrica::{
            Album, FilmyS3, FotkySlovensko, FotkyZem, NocnaOrchidea, SlovenskeUmenie, SvetoveMaliarstvo,
        };
        assert_eq!(po_rade, [NocnaOrchidea, Album, FilmyS3, FotkySlovensko, FotkyZem, SvetoveMaliarstvo]);
        assert_eq!(druh_striedania(&n, 1, &[Album]), FilmyS3, "album bez fotiek – ďalší");
        assert_eq!(druh_striedania(&n, 3, &[FotkySlovensko]), FotkyZem, "fotky bez obrázkov – ďalší");
        assert_eq!(druh_striedania(&n, 6, &[SlovenskeUmenie]), NocnaOrchidea, "po kruhu");
        let bez_nocnej = NastaveniaSetrica { striedat: SadaSetricov(6), ..n };
        assert_eq!(druh_striedania(&bez_nocnej, 0, &[Album, FilmyS3]), NocnaOrchidea, "všetko vynechané");
        assert_eq!(druh_striedania(&bez_nocnej, 3, &[]), FilmyS3);
        // „Automaticky podľa obdobia“ – zmena v tej istej chvíli ako vzhľad (ten istý kalendár): 30. 11. 2025 je
        // 1. adventná nedeľa (Vianočná orchidea od 0:00), 8. 1. 2026 späť Zimná
        let advent = dni_z_datumu(2025, 11, 30) * 86_400;
        let (o1, zvysok) = obdobie_vzhladu(advent - 1);
        assert_eq!(zvysok, 1, "sekunda pred zmenou vzhľadu");
        let (o2, _) = obdobie_vzhladu(advent);
        assert_eq!(o2, advent / 86_400, "nové obdobie od dňa zmeny");
        assert_ne!(o1, o2);
        assert_eq!(obdobie_vzhladu(advent + 5 * 86_400).0, o2, "celé obdobie to isté");
        assert_eq!(obdobie_vzhladu(dni_z_datumu(2026, 1, 7) * 86_400 + 86_399).1, 1, "7. 1. 23:59:59");
        for d in [dni_z_datumu(2025, 12, 1), dni_z_datumu(2026, 3, 1), dni_z_datumu(2026, 7, 15)] {
            let den = orchidea_lokalizacia::kalendar::Den::z_dni(d);
            let (o, zv) = obdobie_vzhladu(d * 86_400 + 3600);
            let zmena = orchidea_tv::vzhlad_obdobia::najblizsia_zmena(den).0;
            assert_eq!(zv, zmena.dni() * 86_400 - (d * 86_400 + 3600), "zmena s vzhľadom");
            assert_eq!(obdobie_vzhladu(zmena.dni() * 86_400 - 1).0, o, "to isté obdobie do zmeny");
        }
        // sada s jedným druhom (z poškodeného súboru) – všetky
        let jeden = NastaveniaSetrica { striedat: SadaSetricov(2), ..n };
        assert_eq!(druh_striedania(&jeden, 2, &[]), FilmyS3);
    }

    /// **H173 (vlastník 9. 12., bod 44 – predtým H101 nález 2):** šetrič platí na každej obrazovke okrem filmu – Domov
    /// hlási `SETRIC N` aj nad S3, oknom Počasia, IPTV, Doplnkami a Nastaveniami (predtým `SETRIC 0` → čierny po
    /// `zhasni=` 3 min, kým šetrič mal prísť po 5 min); „Čierna obrazovka“ `SETRIC N C` – správca dá po N min čierny
    /// obraz (nie šetrič), vypnutý podľa `vypni=` bez 30 min navyše. Riadok len pri zmene.
    #[test]
    fn h173_setric_na_kazdej_obrazovke_a_cierna() {
        let mut r = RiadenieTv::default();
        let mut ohlaseny = None;
        let prijmi = |riadok: Option<String>, r: &mut RiadenieTv| {
            if let Some(riadok) = riadok {
                match riadok_domova(&riadok) {
                    RiadokDomova::Setric(n, c) => (r.setric, r.setric_cierna) = ((n > 0).then_some(n), c),
                    x => panic!("{riadok}: {x:?}"),
                }
            }
        };
        let po = setric_po_min(None, None);
        prijmi(riadok_setrica(&mut ohlaseny, po, false), &mut r);
        let z = r.zhasinanie(crate::chlad::Zhasinanie::pre_tv(Some(3), None));
        assert_eq!((z.cierny_po_s, z.vypnuty_po_s), (Some(600), Some(2400)), "zhasni=3 nepredbehne šetrič");
        // Domov ten istý riadok neopakuje (S3, Nastavenia … – žiadny `SETRIC 0`)
        assert_eq!(riadok_setrica(&mut ohlaseny, po, false), None, "bez zmeny žiadny riadok");
        // „Zapnúť po“ 5 min z Nastavení – platí hneď
        assert_eq!(riadok_setrica(&mut ohlaseny, 5, false).as_deref(), Some("SETRIC 5"));
        // Čierna obrazovka po 1 min: čierny po 60 s, vypnutý podľa vypni= (10 min), nie šetrič
        let riadok = riadok_setrica(&mut ohlaseny, 1, true);
        assert_eq!(riadok.as_deref(), Some("SETRIC 1 C"));
        prijmi(riadok, &mut r);
        let z = r.zhasinanie(crate::chlad::Zhasinanie::pre_tv(None, None));
        assert_eq!((z.cierny_po_s, z.vypnuty_po_s), (Some(60), Some(600)));
        // N1: bežiaci Domov – „Čierna obrazovka“ je `OBRAZ cierny` (nie `setric`), aj tak šetrič na obrazovke
        let (mut dieta, mut d, _tx) = falosny_domov();
        (d.setric, d.setric_cierna) = (r.setric, r.setric_cierna);
        d.obraz(StavObrazu::Cierny, true);
        assert_eq!(d.obraz_slovo(), "cierny", "Čierna obrazovka – `OBRAZ cierny`, nie `setric`");
        assert!(d.setric_na_obrazovke(), "N1: čierna obrazovka šetriča – skúška A6 počká");
        d.obraz(StavObrazu::Vypnuty, false);
        assert!(!d.setric_na_obrazovke(), "vypnutý obraz – skúška A6 smie");
        // šetrič (obraz) – `OBRAZ setric`
        (d.setric, d.setric_cierna) = (Some(5), false);
        d.obraz(StavObrazu::Cierny, true);
        assert!(d.obraz_slovo() == "setric" && d.setric_na_obrazovke());
        d.obraz(StavObrazu::Cierny, false);
        assert!(!d.setric_na_obrazovke(), "čierny bez šetriča (R164, strop 2 h) – skúška A6 smie");
        let _ = dieta.kill();
        let _ = dieta.wait();
        // bez šetriča (zhasni=0, nič uložené) `SETRIC 0` aj pri Čiernej obrazovke bez značky
        assert_eq!(riadok_setrica(&mut ohlaseny, 0, true).as_deref(), Some("SETRIC 0"));
    }

    /// **D1 kontroly H180:** „Čierna obrazovka“ pri `vypni=0` – obraz je čierny navždy, ale po strope 2 h (Q2) to už
    /// nie je šetrič: skúška A6 a tepelný pokus pri nečinnosti smú obrazovku prevziať (predtým čakali navždy a meranie
    /// pri nečinnosti nedobehlo) – rovnako ako pri Nočnej orchidei. Ako `linux.rs`: `setric_na_tv` = šetrič na
    /// obrazovke, televízor nespí a strop ešte nie je.
    #[test]
    fn h180_d1_cierna_pri_vypni_0_strop_2_h() {
        let (mut dieta, mut d, _tx) = falosny_domov();
        for cierna in [false, true] {
            (d.setric, d.setric_cierna) = (Some(10), cierna);
            let z = d.zhasinanie(crate::chlad::Zhasinanie::pre_tv(None, Some(0)));
            let smie: Vec<(String, bool)> = [600, 7_800, 36_000, 864_000]
                .into_iter()
                .map(|n| {
                    let stav = z.stav(n);
                    d.obraz(stav, stav == StavObrazu::Cierny && !z.po_strope_setrica(n));
                    let setric_na_tv = d.setric_na_obrazovke() && !z.po_strope_setrica(n);
                    (d.obraz_slovo().to_string(), !setric_na_tv)
                })
                .collect();
            let slovo = if cierna { "cierny" } else { "setric" };
            assert_eq!(
                smie,
                [(slovo, false), ("cierny", true), ("cierny", true), ("cierny", true)]
                    .map(|(s, b)| (s.to_string(), b))
                    .to_vec(),
                "Čierna obrazovka: {cierna}"
            );
        }
        let _ = dieta.kill();
        let _ = dieta.wait();
    }

    /// **H101 (nález kontroly 1):** horúca pamäť DDR (R164) – správca systému po minúte pokoja pošle `OBRAZ cierny`;
    /// Domov zhasne rovinu (predtým nad Domovom spustil šetrič – rovina svietila a pamäť sa čítala ďalej). Kým ochrana
    /// trvá, šetrič nezačne ani po „Zapnúť po“; po ochrane `OBRAZ setric` šetrič spustí a ďalšia ochrana ho ukončí.
    #[test]
    fn h101_ochrana_pamate_zhasne_rovinu_nie_setric() {
        let z = zhasinanie_spravcu(None, None, None);
        let cierny = StavObrazu::Cierny;
        // (čas, ochrana pamäte) – ako `linux.rs`: R164 začierni po minúte pokoja, šetrič len bez ochrany
        let pokyny =
            [(30, false), (60, true), (600, true), (900, false), (1000, true), (1100, true), (1200, false)]
                .into_iter()
                .map(|(t, chran): (u64, bool)| {
                    let s =
                        if chran && z.stav(t) == StavObrazu::Zapnuty && t >= 60 { cierny } else { z.stav(t) };
                    (t, s, s == cierny && z.stav(t) == cierny && !chran)
                });
        assert_eq!(
            domov_po_pokynoch(10, pokyny),
            [(60, "cierny"), (900, "nočná orchidea"), (1000, "cierny"), (1200, "nočná orchidea")]
        );
        // riadky: `OBRAZ cierny` ostáva čierny, šetrič má vlastné slovo
        assert!(matches!(od_spravcu(cierny, false), Vstup::Obraz(StavObrazu::Cierny)));
        assert!(matches!(od_spravcu(cierny, true), Vstup::Setric));
        assert!(matches!(od_spravcu(StavObrazu::Vypnuty, true), Vstup::Obraz(StavObrazu::Vypnuty)));
        // obrazovky bez šetriča (IPTV, Doplnky, Nastavenia): `OBRAZ setric` = čierny obraz
        assert_eq!(KrokObrazu::Setric.stav_zhasnutia(), cierny);
        assert_eq!(KrokObrazu::Zhasni(StavObrazu::Vypnuty).stav_zhasnutia(), StavObrazu::Vypnuty);
        assert_eq!(krok_obrazu(cierny, false, &Vstup::Setric), KrokObrazu::Setric, "po ochrane šetrič");
        assert_eq!(krok_obrazu(StavObrazu::Zapnuty, true, &Vstup::Setric), KrokObrazu::Nic, "šetrič už beží");
    }

    /// **H164 (kontrola šetriča, bod 5):** hodiny šetriča (Nočná orchidea, album) len s časom zo siete – 1. 1. 1970
    /// (krabička bez hodín s batériou pred SNTP) ani čas pred zostavením KLÍČA nie; potom miestny čas ako Domov
    /// (SEČ v zime, SELČ v lete); pri neznámom čase zostavenia hranica 1. 11. 2026.
    #[test]
    fn h164_cas_setrica_len_po_case_zo_siete() {
        let zostavene = 1_796_083_200; // 1. 12. 2026 0:00 UTC
        assert_eq!(cas_setrica(0, zostavene), None, "1. 1. 1970");
        assert_eq!(cas_setrica(0, 0), None, "1. 1. 1970, zostavenie neznáme");
        assert_eq!(cas_setrica(3_600_000 * 5, 0), None);
        assert_eq!(cas_setrica((zostavene - 60) * 1000, zostavene), None, "pred zostavením");
        // 9. 12. 2026 14:30 UTC = 15:30 SEČ
        let t = 1_796_826_600;
        let (datum, cas) = cas_setrica(t * 1000, zostavene).expect("čas zo siete");
        assert_eq!((datum.rok, datum.mesiac, datum.den, cas.hodina, cas.minuta), (2026, 12, 9, 15, 30));
        assert_eq!(
            cas_setrica(t * 1000, 0),
            Some(miestny_cas(t)),
            "neznáme zostavenie – hranica 1. 11. 2026"
        );
        // 1. 7. 2026 10:00 UTC = 12:00 SELČ (zostavenie neznáme – pred 1. 11. 2026 nie)
        assert_eq!(cas_setrica(1_782_900_000_000, 0), None);
        let (_, leto) = cas_setrica(1_782_900_000_000, 1_782_000_000).expect("po zostavení");
        assert_eq!((leto.hodina, leto.minuta), (12, 0));
    }

    /// **H164 (kontrola šetriča, bod 7):** `SETRIC N` od Domova do denníka len pri zmene – začiatok (po N min), nad
    /// Nastaveniami `SETRIC 0`, návrat do Domova znova N; ten istý stav nič.
    #[test]
    fn h164_zmena_setrica_do_dennika() {
        let (nic, n10) = ((None, false), (Some(10), false));
        assert_eq!(
            zmena_setrica(nic, n10).as_deref(),
            Some("TV (A8): šetrič po 10 min nečinnosti (SETRIC 10)")
        );
        assert_eq!(zmena_setrica(n10, n10), None);
        assert_eq!(
            zmena_setrica(n10, nic).as_deref(),
            Some("TV (A8): šetrič nie – zhasínanie podľa zhasni= a vypni= (SETRIC 0)")
        );
        assert_eq!(zmena_setrica(nic, nic), None);
        assert!(zmena_setrica(nic, (Some(5), false)).is_some_and(|r| !r.contains("SETRIC zaciatok")));
        // H173: Čierna obrazovka
        assert_eq!(
            zmena_setrica(n10, (Some(10), true)).as_deref(),
            Some("TV (A8): šetrič Čierna obrazovka – čierny obraz po 10 min nečinnosti (SETRIC 10 C)")
        );
        // riadok od Domova sa rozpozná ako doteraz (aj `SETRIC zaciatok …` H145 ostáva záznamom)
        assert_eq!(riadok_domova("SETRIC 15"), RiadokDomova::Setric(15, false));
        assert!(matches!(riadok_domova("SETRIC zaciatok rovina=960x540:RG16"), RiadokDomova::Zaznam(_)));
    }

    /// H94: Nočná orchidea sa prekreslí len raz za minútu (hodiny a posun proti vypáleniu OLED – C ho mení každú
    /// minútu), aj keď slučku medzitým prebudia iné správy; slučka sa budí na celú minútu; o polnoci nový dátum.
    #[test]
    fn h94_nocna_orchidea_prekresli_raz_za_minutu() {
        let mut n = NocnaOrchideaDomova::novy();
        let mut t_ms: i64 = 1_796_764_407_500; // 8. 12. 2026 22:13:27,5 SEČ
        let koniec = t_ms + 60 * 60_000;
        let (mut budenia, mut celych_udajov, mut posuny) = (0, 0, Vec::new());
        let mut i = 0u64;
        while t_ms < koniec {
            budenia += 1;
            let (datum, cas) = miestny_cas(t_ms.div_euclid(1000));
            if n.treba_kreslit(datum, cas) {
                celych_udajov += usize::from(n.treba_udaje(datum));
                n.nakreslene(datum, cas, Duration::from_millis(40));
                posuny.push(kreslenie::posun_setrica(cas));
            }
            // spánok do celej minúty; každé tretie budenie skôr (počasie, sieť – iná správa pre slučku)
            let spanok = do_dalsej_minuty(t_ms);
            assert!(spanok > Duration::ZERO && spanok <= Duration::from_millis(60_020));
            i += 1;
            t_ms +=
                if i.is_multiple_of(3) { (spanok.as_millis() / 2) as i64 } else { spanok.as_millis() as i64 };
        }
        assert_eq!(n.prekresleni, 61, "prvý obraz a potom raz za minútu");
        assert!(budenia <= 2 * 61, "slučka spí do celej minúty: budení {budenia}");
        assert_eq!(celych_udajov, 1, "celé údaje (meniny) len pri prvom obraze");
        // posun proti vypáleniu: každá minúta iná poloha (z 9), po 9 minútach dookola
        assert!(posuny.windows(2).all(|w| w[0] != w[1]), "{posuny:?}");
        assert_eq!(posuny[0], posuny[9]);
        assert!(n.koniec("kláves – nevykonal sa").starts_with(
            "TV obraz: šetrič – nočná orchidea koniec (kláves – nevykonal sa) po 0 min, prekreslení 61, \
             kreslenie priemer 40 ms, najdlhšie 40 ms"
        ));
        // polnoc: nový dátum – meniny z celých údajov Domova
        let mut n = NocnaOrchideaDomova::novy();
        let (mut t_ms, mut celych_udajov) = (1_796_770_710_000_i64, 0); // 8. 12. 2026 23:58:30 SEČ
        for _ in 0..4 {
            let (datum, cas) = miestny_cas(t_ms.div_euclid(1000));
            if n.treba_kreslit(datum, cas) {
                celych_udajov += usize::from(n.treba_udaje(datum));
                n.nakreslene(datum, cas, Duration::ZERO);
            }
            t_ms += do_dalsej_minuty(t_ms).as_millis() as i64;
        }
        assert_eq!((n.prekresleni, celych_udajov), (4, 2), "prvý obraz a polnoc");
        assert_eq!(n.na_obrazovke.map(|(d, c)| (d.den, c.hodina, c.minuta)), Some((9, 0, 1)));
    }

    /// H94: počas šetriča (Nočná orchidea aj album) ľubovoľný kláves šetrič ukončí a **nevykoná sa** (H70);
    /// `OBRAZ zapnuty` ho ukončí, `OBRAZ setric` nič (H101; `OBRAZ cierny` ho ukončí a zhasne rovinu), `OBRAZ vypnuty`
    /// vypne; iné správy šetrič neukončia.
    #[test]
    fn h94_klaves_ukonci_setric_bez_vykonania() {
        assert_eq!(obraz_slucky(true, StavObrazu::Zapnuty), StavObrazu::Cierny);
        for s in [StavObrazu::Zapnuty, StavObrazu::Cierny, StavObrazu::Vypnuty] {
            assert_eq!(obraz_slucky(false, s), s, "bez šetriča stav roviny");
        }
        let mut klavesy: Vec<Vstup> = [
            Tlacidlo::Ok,
            Tlacidlo::Spat,
            Tlacidlo::Domov,
            Tlacidlo::Cislo(5),
            Tlacidlo::Ponuka,
            Tlacidlo::Ticho,
        ]
        .into_iter()
        .map(Vstup::Tlacidlo)
        .collect();
        klavesy.extend([103u16, 28, 30, 0x18e, 9999].map(|k| Vstup::Klaves(k, 0)));
        for (i, x) in klavesy.iter().enumerate() {
            assert_eq!(krok_obrazu(StavObrazu::Zapnuty, true, x), KrokObrazu::Prebud, "kláves {i}");
        }
        assert_eq!(
            krok_obrazu(StavObrazu::Zapnuty, true, &Vstup::Obraz(StavObrazu::Zapnuty)),
            KrokObrazu::Prebud
        );
        assert_eq!(krok_obrazu(StavObrazu::Zapnuty, true, &Vstup::Setric), KrokObrazu::Nic);
        assert_eq!(
            krok_obrazu(StavObrazu::Zapnuty, true, &Vstup::Obraz(StavObrazu::Cierny)),
            KrokObrazu::Zhasni(StavObrazu::Cierny),
            "H101: `OBRAZ cierny` počas šetriča – šetrič končí, rovina zhasne"
        );
        assert_eq!(
            krok_obrazu(StavObrazu::Zapnuty, true, &Vstup::Obraz(StavObrazu::Vypnuty)),
            KrokObrazu::Zhasni(StavObrazu::Vypnuty)
        );
        assert_eq!(krok_obrazu(StavObrazu::Zapnuty, true, &Vstup::Pocasie(None)), KrokObrazu::Spracuj);
    }

    /// H94: meranie kreslenia Nočnej orchidey (C `kreslenie::setric`) v 1080p a v polovičnom rozlíšení – len ručne
    /// (`klic h94_meranie --ignored --nocapture`; na krabičke čas v riadku `TV obraz: šetrič – nočná orchidea`).
    #[test]
    #[ignore = "meranie – len ručne"]
    fn h94_meranie_kreslenia_nocnej_orchidey() {
        let v = Vzhlad {
            tema: orchidea_vzhlad::tema::TEMY[0],
            pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
            jazyk: orchidea_tv::texty::Jazyk::Sk,
        };
        let d = Domov::so_stupnicou(udaje(PocasieDomova::Bez), StupnicaTv::REFERENCNA);
        for mierka in [1.0f32, 0.5] {
            let mut casy = Vec::new();
            for _ in 0..5 {
                let t = std::time::Instant::now();
                let k = kreslenie::setric(&d, &v, mierka);
                casy.push(t.elapsed().as_millis());
                assert!(k.p.body.iter().any(|b| *b != 0), "kvet a hodiny");
            }
            println!("H94 meranie: Nočná orchidea mierka {mierka}: {casy:?} ms");
        }
    }

    /// **H145:** Nočná orchidea v mierke šetriča na menšej rovine (0,5 – plátno 960 × 540) proti referencii – celé
    /// kreslenie v mierke 1 zmenšené 2 × 2 priemerom: rovnaké rozloženie (ťažisko svetlých bodov – kvet, hodiny,
    /// dátum, meniny – do 2 bodov), rovnaký jas (do 10 %) a po prenose do RGB565 s rozptýlením rovnaký priemer.
    #[test]
    fn h145_nocna_orchidea_v_mierke_setrica_proti_referencii() {
        let v = Vzhlad {
            tema: orchidea_vzhlad::tema::TEMY[0],
            pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
            jazyk: orchidea_tv::texty::Jazyk::Sk,
        };
        let d = Domov::so_stupnicou(udaje(PocasieDomova::Bez), StupnicaTv::REFERENCNA);
        let male = kreslenie::setric(&d, &v, 0.5);
        let velke = kreslenie::setric(&d, &v, 1.0);
        assert_eq!((male.p.sirka, male.p.vyska), (960, 540));
        assert_eq!((velke.p.sirka, velke.p.vyska), (1920, 1080));
        let jas = |f: u32| f64::from(((f >> 16) & 0xFF) + ((f >> 8) & 0xFF) + (f & 0xFF)) / 3.0;
        // referencia: veľké plátno zmenšené 2 × 2 priemerom jasu
        let referencia: Vec<f64> = (0..540 * 960)
            .map(|i| {
                let (x, y) = (2 * (i % 960), 2 * (i / 960));
                [(0, 0), (1, 0), (0, 1), (1, 1)]
                    .iter()
                    .map(|(dx, dy)| jas(velke.p.body[(y + dy) * 1920 + x + dx]))
                    .sum::<f64>()
                    / 4.0
            })
            .collect();
        let maly_jas: Vec<f64> = male.p.body.iter().map(|&f| jas(f)).collect();
        let tazisko = |j: &[f64]| {
            let (mut s, mut sx, mut sy) = (0.0, 0.0, 0.0);
            for (i, &b) in j.iter().enumerate() {
                s += b;
                sx += b * (i % 960) as f64;
                sy += b * (i / 960) as f64;
            }
            (s, sx / s.max(1.0), sy / s.max(1.0))
        };
        let (sm, xm, ym) = tazisko(&maly_jas);
        let (sr, xr, yr) = tazisko(&referencia);
        assert!(sm > 0.0 && sr > 0.0, "kvet a hodiny");
        assert!((sm / sr - 1.0).abs() < 0.10, "jas {sm} proti {sr}");
        // H461 (písmo STONKA, návrh Večernice): svetlé písmo má krytie^0,7 – tenké ťahy textu v mierke 0,5 vydajú
        // viac svetla ako zmenšená referencia (jas +1 %), ťažisko sa posunie k textu vľavo (merané 26. 12.:
        // x −3,8 až −4,6 podľa času na hodinách; bez zosilnenia −0,3) – rozloženie je rovnaké
        assert!((xm - xr).abs() < 6.0 && (ym - yr).abs() < 2.0, "ťažisko ({xm}, {ym}) proti ({xr}, {yr})");
        // prenos do buffra šetriča 960 × 540 RGB565 (riadok ako hlúpy buffer meson – 1920 B): priemerný jas ostáva
        let (w, h, riadok) = (960usize, 540usize, 1920usize);
        let mut pamat = vec![0u8; riadok * h];
        crate::setric_rovina::prenes(&male.p.body, 960, 540, &mut pamat, riadok, w, h, crate::kms::RGB565);
        let jas565 = |b: u16| {
            let (r, g, m) = (u32::from(b >> 11) & 31, u32::from(b >> 5) & 63, u32::from(b) & 31);
            (f64::from(r) * 255.0 / 31.0 + f64::from(g) * 255.0 / 63.0 + f64::from(m) * 255.0 / 31.0) / 3.0
        };
        let s565: f64 = pamat.chunks_exact(2).map(|c| jas565(u16::from_le_bytes([c[0], c[1]]))).sum();
        assert!((s565 / sm - 1.0).abs() < 0.02, "RGB565 {s565} proti plátnu {sm}");
    }
}

/// **H174, H201 (D1 kontroly H183):** výmena témy na hraniciach obdobia a po voľbe – s pevným časom (miestna
/// polnoc SEČ = 23:00 UTC, SELČ = 22:00 UTC).
#[cfg(test)]
mod skusky_h174 {
    use super::*;
    use VolbaVzhladu as V;
    use orchidea_lokalizacia::kalendar::Den;
    use orchidea_vzhlad::tema::{NOC, NOC_VIANOCE, POLNOC, POLNOC_VIANOCE, Vyzdoba, s_vyzdobou};

    fn vzhlad(t: &'static orchidea_vzhlad::Tema) -> Vzhlad<'static> {
        Vzhlad {
            tema: t,
            pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
            jazyk: Default::default(),
        }
    }

    /// Čas Unix v ms miestnej polnoci dňa (`letny` = SELČ).
    fn polnoc(rok: i32, mesiac: u8, den: u8, letny: bool) -> i64 {
        (Den::novy(rok, mesiac, den).dni() * 86_400 - if letny { 7200 } else { 3600 }) * 1000
    }

    /// Hranica 8. januára 0:00 SEČ (7. 1. 23:00 UTC): o sekundu skôr ešte vianočná, potom zimná (aj keď krabička
    /// spala v šetriči – `prebud` volá `prepni_temu`); 1. adventná nedeľa 29. 11. 2026 0:00 SEČ: z jesennej
    /// vianočná.
    #[test]
    fn h174_hranice_obdobia() {
        let s = |unix_s: i64| unix_s * 1000;
        let zima = s_vyzdobou(&NOC, Vyzdoba::Zima);
        let mut v = vzhlad(&NOC_VIANOCE);
        assert_eq!(prepni_temu_v(&mut v, V::Automaticky, s(1_799_362_799), 0), None, "7. 1. 23:59:59 SEČ");
        assert_eq!(v.tema, &NOC_VIANOCE);
        let r = prepni_temu_v(&mut v, V::Automaticky, s(1_799_362_800), 0).expect("8. 1. 0:00 SEČ");
        assert!(r.contains("Zimná orchidea (automaticky; od 11. 2. 2027 Valentín)"), "{r}");
        assert_eq!(v.tema, zima);
        let mut v = vzhlad(s_vyzdobou(&NOC, Vyzdoba::Jesen));
        assert_eq!(prepni_temu_v(&mut v, V::Automaticky, s(1_795_906_799), 0), None, "28. 11. 23:59:59 SEČ");
        let r = prepni_temu_v(&mut v, V::Automaticky, s(1_795_906_800), 0).expect("29. 11. 0:00 SEČ");
        assert!(r.contains("Vianočná orchidea (automaticky; od 8. 1. 2027 Zimná orchidea)"), "{r}");
        assert_eq!(v.tema, &NOC_VIANOCE);
        // čas pred časom zo siete (pred zostavením KLÍČA) – bežná téma
        let r = prepni_temu_v(&mut v, V::Automaticky, s(1_798_113_600), 1_800_000_000).expect("čas neznámy");
        assert!(r.contains("čas zo siete ešte nie je"), "{r}");
        assert_eq!(v.tema, &NOC);
    }

    /// **H201:** všetky hranice 2027 o miestnej polnoci (zima → Valentín → zima → MDŽ → zima → jar → Veľká noc →
    /// jar → leto → jeseň → Vianoce): sekundu pred polnocou stará výzdoba, o polnoci nová – aj po šetriči
    /// (`prepni_temu` pri prebudení) a pri minúte nad Domovom.
    #[test]
    fn h201_hranice_vsetkych_obdobi_2027() {
        let mut v = vzhlad(s_vyzdobou(&POLNOC, Vyzdoba::Zima));
        for (m, d, letny, nova) in [
            (2, 11, false, Vyzdoba::Valentin),
            (2, 17, false, Vyzdoba::Zima),
            (3, 6, false, Vyzdoba::Mdz),
            (3, 10, false, Vyzdoba::Zima),
            (3, 20, false, Vyzdoba::Jar),
            (3, 21, false, Vyzdoba::VelkaNoc),
            (3, 30, true, Vyzdoba::Jar),
            (6, 21, true, Vyzdoba::Leto),
            (9, 23, true, Vyzdoba::Jesen),
            (11, 28, false, Vyzdoba::Vianoce),
        ] {
            let t = polnoc(2027, m, d, letny);
            let stara = v.tema;
            assert_eq!(prepni_temu_v(&mut v, V::Automaticky, t - 1000, 0), None, "{d}. {m}. pred polnocou");
            assert_eq!(v.tema, stara);
            let r =
                prepni_temu_v(&mut v, V::Automaticky, t, 0).unwrap_or_else(|| panic!("{d}. {m}. o polnoci"));
            assert_eq!(v.tema.vyzdoba, nova, "{d}. {m}.: {r}");
            assert_eq!(v.tema.okolie, POLNOC.okolie, "{d}. {m}.: základ Polnoc ostáva");
            assert!(r.starts_with("TV vzhľad: ") && r.contains("automaticky; od "), "{r}");
        }
        // šetrič a Domov po prebudení: tá istá téma pri tom istom čase (žiadne preblikávanie)
        let t = polnoc(2027, 6, 21, true) + 3_600_000;
        assert_eq!(tema_prostredia(v.tema, V::Automaticky, t, 0).vyzdoba, Vyzdoba::Leto);
    }

    /// Voľba Bežný (bývalé „Nikdy“, aj z telefónu alebo PC – statická voľba procesu, ktorú Nastavenia prečítajú pri
    /// otvorení) vymení tému hneď: rámik zamerania je fialový; pevná voľba (Vianoce = bývalé „Vždy“, Leto) platí aj
    /// bez času. Základ je terajšia téma, nie vždy Noc (d1).
    #[test]
    fn h174_nikdy_a_vzdy_hned_a_zaklad_temy() {
        let vianoce = 1_798_113_600_000; // 24. 12. 2026
        let mut v = vzhlad(&NOC_VIANOCE);
        let r = prepni_temu_v(&mut v, V::Bezny, vianoce, 0).expect("Bežný");
        assert_eq!(r, "TV vzhľad: Bežný (pevne bezny)");
        assert_eq!(v.tema.zameranie, NOC.zameranie, "fialový rámik");
        let r = prepni_temu_v(&mut v, V::Vianoce, 0, 0).expect("Vianoce aj bez času");
        assert!(r.contains("Vianočná orchidea (pevne vianoce)"), "{r}");
        let r = prepni_temu_v(&mut v, V::Leto, 0, 0).expect("Leto aj bez času");
        assert!(r.contains("Letná orchidea (pevne leto)"), "{r}");
        let mut p = vzhlad(&POLNOC_VIANOCE);
        prepni_temu_v(&mut p, V::Bezny, vianoce, 0);
        assert_eq!(p.tema, &POLNOC, "z vianočnej Polnoci bežná Polnoc, nie Noc");
        assert_eq!(tema_prostredia(&POLNOC, V::Automaticky, vianoce, 0), &POLNOC_VIANOCE);
    }

    /// **H201:** miestny čas KLÍČA a spoločného kalendára sa zhodujú (SEČ, SELČ, prechody letného času).
    #[test]
    fn h201_miestny_cas_ako_kalendar() {
        let mut t = 1_767_225_600; // 1. 1. 2026 0:00 UTC
        while t < 1_830_297_600 {
            let (d, c) = miestny_cas(t);
            let (k, h, m) = orchidea_lokalizacia::kalendar::miestny_cas(t);
            assert_eq!(
                (i32::from(d.rok), d.mesiac, d.den, c.hodina, c.minuta),
                (k.rok, k.mesiac, k.den, h, m),
                "{t}"
            );
            assert_eq!(d.den_v_tyzdni, k.den_v_tyzdni(), "{t}");
            t += 37 * 60;
        }
    }
}

/// **H205** (kontrola H202): vstup prehrávača stanice bez čakania a zoznam staníc počas otvárania stanice.
#[cfg(test)]
mod skusky_h205; // H453: v `tv_obrazovka/skusky_h205.rs` (strážca veľkosti H423)

//! Režim **`klic --prehraj --s3`** – film zo servera médií S3 v prehrávači filmu (A6), prúd D (S3-2, `lyra-prud`).
//!
//! - **Úloha len štandardným vstupom** (žiadosť A #23 7381612980): proces Domova (`klic --tv`, F) zapíše
//!   [`UlohaS3`] na vstup prehrávača – podpísaná adresa nie je v argumentoch (`/proc/<pid>/cmdline`) ani v zázname.
//!   Za úlohou ide na ten istý vstup bežné ovládanie a pri obnove adresy riadok `S3_ADRESA`.
//! - **Zdroj zo siete vo vlákne** (`lyra_prud::otvor_ulohu`): priamy prúd `Range` alebo HLS; slučka prehrávača
//!   nečaká na sieť (prázdna fronta = jadro čaká na údaje). Vyrovnávacia pamäť podľa pamäte dosky.
//! - **HTTPS:** overenie servera koreňmi Mozilly s časom systému (KLÍČ ho nastaví zo SNTP); bez platného času sa
//!   `https://` neotvorí (A, #27 7385010692) – radšej chyba ako overenie bez času.
//! - **Výstup len čísla:** `S3_PRIEBEH udalost=… poloha_ms=…` (Domov z neho urobí hlásenie serveru) a pri vypršaní
//!   adresy `S3_NOVA_ADRESA poloha_ms=…`.
//! - **OSD (C, `OsdS3`) na rovine nad videom (A20, `Kms::zobraz_osd`):** klávesy ovládača (`CEC <kód>`,
//!   `KLAVES <kód>` od hostiteľa) idú do OSD – šípky, OK a Späť; tlačidlá prehrávania (Prehrať, Pauza, Stop,
//!   pretáčanie) idú rovno do prehrávača. Zmena zvuku alebo titulkov → `S3_ZMENA poloha_ms=… zvuk=… titulky=…`,
//!   ďalší diel → `S3_DALSI` a koniec. **H215 (Seriály: Inteligentne):** na konci dielu odpočet 10 s v OSD (Späť,
//!   Stop zruší, OK = hneď), prúd skončený v závere dielu bez zastavenia → `S3_DALSI` po konci. **H222:** úloha
//!   s `S3_OTAZKA 1` (5. diel za sebou bez klávesu) – namiesto odpočtu otázka „Pozeráš ešte?“ (OK = ďalší diel,
//!   Späť = koniec, bez odpovede ďalší diel sám nie); ktorýkoľvek kláves počas dielu ju zruší. Keď karta rovinu OSD nemá, klávesy ostanú príkazmi bez OSD. Rovina sa
//!   vypne hneď, keď OSD zmizne a nie sú titulky (chladný systém).
//! - **Kreslenie roviny (H84, `RovinaArgb`):** trvalá pamäť roviny, prekreslí sa len zmenený výrez (riadok času,
//!   panel, titulky) a pozadie OSD (clona a panel) sa len kopíruje; do KMS ide len ten výrez. Bez novej pamäte
//!   v slučke – rovina vznikne raz na začiatku filmu (prvé kolo s OSD).
//! - **Kreslenie po pásoch (H87):** veľkú zmenu (otvorenie a zatvorenie zoznamu stôp, prvé zobrazenie OSD s pozadím)
//!   kreslí kolo slučky len [`ROZPOCET_KOLA`] (pásy po [`RIADKOV_PASU`] riadkov), zvyšok v ďalších kolách – snímky a
//!   obnovenie displeja medzitým idú ďalej. Do KMS ide až celá zmena naraz (žiadny polovičný panel na obrazovke).
//! - **Titulky (C, `TitulkyS3`) na tej istej rovine** (R446): súbor vybranej stopy pošle hostiteľ na vstup
//!   (`S3_TITULKY_SUBOR`, adresa ostáva u neho); prehrávač ho ukáže, len kým je stopa vybraná, veľkosť z úlohy
//!   (`S3_VELKOST_TITULKOV`). Čas titulkom ide len pri ich ďalšej zmene alebo po posune (bez časovača).
//! - **H193 – titulky priamo zo súboru** (vlastník 10. 12. 17:57: „prehrávač musí vedieť prehrávať akýkoľvek typ
//!   titulkov priamo zo súboru … nič neextrahovať“; 02, 17:55: vložené titulky ťahal server – 20 s bez odpovede,
//!   potom 13,8 s): pri priamom prúde vloženú stopu servera `emb_<súbor>_<index>` číta prehrávač z prehrávaného
//!   kontajnera (Matroska/WebM, MP4, MPEG-TS) – text SubRip, WebVTT, ASS/SSA, MP4 `tx3g`/`wvtt` (udalosti
//!   z paketov, `orchidea_media::titulky::pakety`) aj PGS; zapnutie a prepnutie hneď (zásoba posledných paketov
//!   všetkých stôp v jadre), po posune sa obnovia. Hostiteľ sa to dozvie z `S3_ZMENA … titulky_zdroj=subor` (nič
//!   nesťahuje); stopu bez dekodéra (VobSub, DVB) prehrávač vypýta súborom servera (`titulky_zdroj=server`). HLS
//!   (server prekladá, súbor prehrávač nemá) ako doteraz. Externé titulky súborom od hostiteľa – kým neprídu,
//!   nič (14. 12.: hlásenie „Titulky sa pripravujú…“ zrušené na pokyn vlastníka; voľba ostáva). Po zmene zvuku automatika ([`titulky_k_zvuku`]):
//!   cudzí zvuk → plné CZ → SK → EN → jazyk zvuku, zvuk CZ/SK → len vynútené; ručná voľba platí do ďalšej zmeny
//!   zvuku. Denník: `FILM_TITULKY_VOLBA udalost=start|volba|auto zdroj=subor|server …` a `udalost=prvy_titulok
//!   po_ms=…` (čas do prvého titulku na obrazovke).
//! - **H223 – titulky zo súboru aj pri HLS** (vlastník 11. 12. na 02: „Titulky sa musia prehrávať priamo zo súboru
//!   … neextrahovať ich mimo súbora“; denník 20:08–20:18: plán `audio_transcode` kvôli E-AC-3, vložené titulky ťahal
//!   server – „Titulky sa pripravujú…“ 2,9 s, raz 39 s): úloha HLS má adresu pôvodného súboru (`S3_SUBOR`) a vložená
//!   textová stopa, ktorú server dá aj súborom (znak `u`), sa číta z pôvodného súboru po rozsahoch – vlákno
//!   „lyra-titulky“ ([`lyra_prud::CitanieTitulkov`]: index kontajnera, len pakety titulkovej stopy po dávkach, posun
//!   z pamäte). Bez hlásenia „pripravujú sa“ – titulok sa ukáže, keď je načítaný. Čas = čas filmu (čas súboru − začiatok
//!   jeho osi), ako poloha prúdu HLS (`stream_offset_ms` + čas prúdu). Zlyhanie (kodek bez dekodéra, index stopu
//!   nepokrýva, sieť) → `FILM_TITULKY_VOLBA udalost=zlyhanie zdroj=subor dovod=…` a záloha: súbor od servera
//!   (`S3_ZMENA … titulky_zdroj=server`). Denník: `FILM_TITULKY_SUBOR udalost=otvorene …` (čas otvorenia, počet
//!   paketov), `FILM_TITULKY_VOLBA … zdroj=subor` a `udalost=prvy_titulok zdroj=subor po_ms=…`.
//! - **H119 – pretáčanie počas hrania** (vlastník 8. 12. 20:35 na 02: „počas posúvania sa prehrávanie zastaví a
//!   stojí“, „držanie berie ako jedno stlačenie“, „OK – čierna obrazovka“): ◀ ▶ pri skrytom OSD alebo so zameraním
//!   na časovej osi a ⏪ ⏩ ⏮ ⏭ vždy idú do **zberača pretáčania** ([`Pretacanie`]) – film hrá ďalej (obraz aj zvuk),
//!   OSD sa ukáže so zameraním na časovej osi a ukazuje zbieraný cieľ (bod a bublina s časom – `OsdS3::pretacanie`),
//!   krok rastie (10 s, 30 s, 1 min, 2 min, 5 min; podržaná ◀ ▶ = opakovanie, KLÍČ ho počas filmu posiela po
//!   200 ms ako ⏪ ⏩) a posun (`PosunNa`) ide raz, [`crate::pretacanie::POKOJ`] po poslednom stlačení. OK počas
//!   zbierania = posun hneď a po pauze aj Prehrať; Späť zbieranie zruší. Predtým ◀ ▶ pri skrytom OSD = hneď celý posun pri
//!   každom stlačení (reštart dekodéra, nová požiadavka HLS – film „stál“, zvuk „cvakal“). OSD otvorené klávesom OK,
//!   ◀ ▶ má zameranie na časovej osi (OK = Prehrať/Pozastaviť), ▼ = pás tlačidiel (Zvuk, Titulky, Kapitoly).
//! - **H421 – rýchla zmena zvuku a titulkov** (posudok Fable 25. 12., bod 4: zvuk 6 stlačení, titulky 7, tlačidlo
//!   zvuku vo filme nič): ▲ a žlté tlačidlo otvoria okno **Zvuk a titulky** (`OsdS3`, zvuk ▲ ▼ OK, titulky ▲ ▶ ▼ OK),
//!   tlačidlo Titulky rovno stĺpec titulkov, tlačidlo zvuku prepne na ďalšiu stopu (ako pri živej stanici – okno ju
//!   na chvíľu ukáže), Info ukáže či skryje panel ([`udalost_tlacidla`]). Červené, zelené a modré zatiaľ nič.
//!   Riadok `FILM_OSD` píše aj tieto tlačidlá a zoznam s riadkom (`po=zvuk:1`, `po=zvuk_titulky:titulky2`).
//! - **H119 – strážca posunu** ([`StrazPosunu`]): keď po posune do 3 s (H126: HLS 6 s; čas do prvých údajov ide do
//!   denníka – `FILM_POSUN_UDAJE`) z prúdu neprišiel ani jeden paket obrazu,
//!   riadok `FILM_POSUN_ZLYHAL` a jeden ďalší pokus – HLS: `S3_NOVA_ADRESA poloha_ms=<cieľ>` (hostiteľ vypýta nový
//!   plán od cieľa a spustí nový prehrávač – server začne prekladať od cieľa), priamy prúd: posun znova. Príčina
//!   ([F] denník + [H]): posun o +320 s za úsek, ktorý server ešte nepreložil (rastúci zoznam HLS) – vlákno HLS čakalo
//!   na zoznam až 60 s (`VolbyHls::cakanie_na_segment`), obraz čierny, potom chyba a koniec filmu (`chybnych=1`).
//! - **H168 – zvuková stopa priameho prúdu** (vlastník 9. 12. na 02, bod 13: film MKV, zvuk CZ → FR v OSD nič
//!   neurobil – denník 20:49:19, 20:49:57, 20:52:20 `S3_ZMENA zvuk=2`, prehrávač dostal len novú adresu toho istého
//!   súboru; bod 27: zmena zvuku epizódy = čierna – plán prešiel z priameho prúdu na prekladanie HLS s iným režimom
//!   obrazovky): kontajner priameho prúdu je obalený voľbou zvuku (`lyra_prud::volba_zvuku::JedenZvuk`) so stopou,
//!   ktorú úloha označila. Zmena zvuku v OSD: stopa s rovnakým kodekom a parametrami → prepne prehrávač sám
//!   (voľba v kontajneri + posun na tú istú polohu, `S3_ZMENA … prehravac=1`, riadok `FILM_ZVUK_VOLBA`), inak
//!   hostiteľ (nový prehrávač so stopou z toho istého súboru, alebo nový plán servera, keď ju prehrávač nedekóduje).
//! - **H349 – iná zvuková stopa bez nového prehrávača** (vlastník 21. 12.: Android na X96 pri CZ AC-3 5.1 → SK 2.0
//!   stojí ¼ s, u nás nový prehrávač 2–4 s): stopa s iným kodekom, počtom kanálov či konfiguráciou – jadro vymení
//!   dekodér zvuku (`Prehravanie::vymen_zvuk`), len keď výstup zvuku ostáva rovnaký (napr. stereo 48 kHz pri zmiešaní
//!   do stereo), potom voľba v kontajneri a posun ako pri rovnakom kodeku; riadok `FILM_ZVUK_VOLBA
//!   udalost=prepnute_bez_restartu`, kontrola súladu `udalost=odchylka_pred|odchylka` (10 s po prepnutí; nad
//!   200 ms `S3_ZMENA … restart=1` – nový prehrávač). Inak (iný výstup – napr. priechod ↔ PCM, iná frekvencia; DTS) ako doteraz
//!   hostiteľ. Novinka `zvuk_bez_restartu` v SKLENIK.TXT (predvolene zapnutá, `zvuk_bez_restartu=nie` = ako pred H349).
//! - **H408 – film bez servera (film a diel IPTV) cez HLS** (vlastník 24. 12. na X96: „film ide ale zvuk nie“,
//!   „v prehrávači nevidím prepínanie ani informácie o zvuku“, obraz 1280 × 720, hoci poskytovateľ dáva viac): úloha
//!   bez servera nemá plán stôp – zvuk a variant vyberá prehrávač sám. Voľba zvuku (`VolbaZvuku`) platí aj pri HLS:
//!   zvukové vydanie hlavného zoznamu podľa jazykov krabičky (`S3_PORADIE_JAZYKOV`), `DEFAULT=YES`, poradia, zvuk
//!   v segmentoch podľa jazyka len zo stôp, ktoré prehrávač zahrá. OSD ponúka zvuk z kontajnera
//!   ([`FilmS3::zvuk_bez_planu`]) a prepína ho v prehrávači. Variant = najvyšší, ktorý krabička dekóduje, v strope
//!   voľby „Kvalita filmov“ (`S3_KVALITA_4K`; riadok `FILM_VARIANT` píše kontajner HLS). Riadok denníka raz za film:
//!   `FILM_ZVUK vyber=<vydanie|vo_variante|stopa|jediny|ziadny> ponuknutych=<n> vybrate=<i|-> jazyk=<kód|->
//!   dovod=<slovo> neotvorenych=<n> kodek=<meno|-> kanaly=<n|-> vystup=<stereo|lpcm<n>|priechod|->
//!   segmenty=<ts|fmp4|aac|ec3|mp3|?|-> hra=<ano|nie> [chyba=<text>]` – bez adries a mien. **H408b:** `segmenty` =
//!   typ segmentov zvukového vydania HLS, `chyba` aj dôvod prvého vydania, ktoré sa neotvorilo.
//! - **H450 – titulky filmu IPTV z vydaní HLS** (skúška 25. 12.: titulky nikde, hoci server ich ponúka): vydania
//!   `EXT-X-MEDIA:TYPE=SUBTITLES` vybraného variantu ([`lyra_prud::titulky_hls`]) sú v ponuke titulkov OSD ako
//!   `hls_titulky:<poradie>` (jazyk, meno, vynútené, pre nepočujúcich). Predvolene vypnuté; zapnú sa len vynútené
//!   v jazyku zvuku, a keď to určuje nastavenie (Inteligentný výber titulkov) pri cudzom zvuku plné v jazyku
//!   krabičky (sk → sk, cs; cs → cs, sk; en → en). Udalosti WebVTT idú do tej istej cesty ako vnútorná textová
//!   stopa (čas osi kontajnera → čas filmu). Sťahovanie je vo vlastnom vlákne, film nečaká. Raz za film (koniec)
//!   riadok `FILM_TITULKY_HLS ponuknutych=<n> vybrate=<i|-> jazyk=<kód|-> segmenty=<n> chyby=<n> vynutene=<ano|nie>
//!   druh=<segmenty|subor|-> udalosti=<n>` – bez adries a mien.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use lyra_prud::s3::{
    HlasenieS3, RIADOK_DALSI, UlohaS3, otvor_ulohu_so_zvukom, riadok_novej_adresy, riadok_priebehu,
    riadok_zmeny_v,
};
use lyra_prud::{
    CitanieTitulkov, FrontaZvuku, NEDOVOLUJE_PRETACANIE, OtvaracHttp, Ovladanie, SpravaTitulkov,
    TitulkoveVydanie, VolbaTitulkovHls, VolbaZvuku, VolbyHls, VolbyTitulkovSuboru, VolbyVlakna, ZasahFronty,
    predvoleny_rozpocet,
};
use orchidea_media::kontajner::{Kontajner, Posun};
use orchidea_media::prehravanie::Prehravanie;
use orchidea_siet::tls::Overovac;
use orchidea_tv::Kluc;
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::s3::{
    OdpocetOsd, OsdS3, PrikazOsd, RovinaArgb, TitulkyS3, UdalostOsd, UdalostTitulkov, VelkostTitulkov,
    ZonaOsd,
};

use orchidea_vzhlad::kreslic::Kreslic;

use crate::kms::Kms;
use crate::ovladac::{KROK_POSUNU_NS, Prikaz, Tlacidlo};
use crate::pretacanie::{CasovaOs, Pretacanie, StrazPosunu};

/// Najneskôr takto dlho po štarte musí byť kontajner otvorený (prvá požiadavka, hlavička).
const OTVORENIE: Duration = Duration::from_secs(60);
/// Ako často sa pozrieť na stav prehrávania (hlásenie, adresa) – stačí 4× za sekundu.
const KOLO: Duration = Duration::from_millis(250);
/// **H381:** hláška „zdroj nedovoľuje pretáčanie“ do denníka najviac raz za toľko (podržané ⏩ ju neopakuje).
const HLASKA_PRETACANIA: Duration = Duration::from_secs(5);
/// Najskorší čas, ktorý sa považuje za nastavený zo SNTP (1. 1. 2026 0:00 UTC).
const NAJSKORSI_CAS: i64 = 1_767_225_600;

/// Overenie servera pre `https://` (korene Mozilly, čas systému); `http://` overenie nepotrebuje.
pub(crate) fn overenie(adresa: &str) -> Result<Option<Arc<dyn Overovac + Send + Sync>>, String> {
    if !adresa.starts_with("https://") {
        return Ok(None);
    }
    let teraz = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    if teraz < NAJSKORSI_CAS {
        return Err("čas systému nie je nastavený (SNTP) – server HTTPS sa bez času neoveruje".into());
    }
    let (o, _) = orchidea_siet::x509::Overenie::mozilla(teraz);
    Ok(Some(Arc::new(o)))
}

/// Rozmery roviny OSD (body návrhu C).
const OSD_W: u32 = 1920;
const OSD_H: u32 = 1080;

/// Stav OSD: obrazovka C, či je rovina zapnutá, vybraný zvuk a titulky (pre `S3_ZMENA`) a titulky na rovine.
struct StavOsd {
    osd: OsdS3,
    vzhlad: Vzhlad<'static>,
    zapnute: bool,
    zvuk: Option<u32>,
    titulky: Option<String>,
    tit: TitulkyS3,
    /// titulky majú niečo na obrazovke
    tit_viditelne: bool,
    /// súbor vybranej stopy je v `tit`
    tit_nacitane: bool,
    /// mediálny čas (ms) z posledného kola a ďalšej zmeny titulkov
    tit_cas: Option<u64>,
    tit_zmena: Option<u64>,
    /// PGS: index ďalšieho segmentu na podanie (`None` = nájsť podľa polohy)
    pgs_index: Option<usize>,
    /// H84: trvalá rovina (kreslí sa len zmenený výrez, bez novej pamäte) – od prvého zobrazenia do konca filmu
    rovina: Option<RovinaArgb>,
    /// H84: výrez nakreslený do roviny, ktorý ešte nešiel do KMS (rovina bola vypnutá) – pošle sa pri zapnutí
    neodoslane: Option<(u32, u32, u32, u32)>,
    /// H87: zvyšok zmeny, ktorý sa do roviny ešte nenakreslil (veľká zmena sa kreslí po pásoch vo viacerých kolách)
    /// a odkedy čaká
    dlh: Option<(u32, u32, u32, u32)>,
    dlh_od: Option<Instant>,
    /// **H194:** kedy sa skryté OSD ukázalo klávesom – do riadku `FILM_OSD zobrazene po_ms=` pri odoslaní do KMS
    zobrazenie_od: Option<Instant>,
}

/// H87: najviac toľko obrazových riadkov roviny v jednom páse kreslenia (1/17 výšky 1080p). x86 (`h87_meranie_x86`,
/// `H87_PAS`): 64 riadkov – najdlhší pás prvého zobrazenia OSD 1,8 ms (120 riadkov 2,7 ms, naraz 8,6 ms), pásy
/// spolu toľko ako naraz; menej ako 64 už najdlhší pás neskráti.
const RIADKOV_PASU: usize = 64;
/// H87: čas kreslenia roviny v jednom kole slučky – po ňom sa zvyšok zmeny nakreslí v ďalších kolách (najmenej jeden
/// pás za kolo). Obnovenie displeja pri 60 Hz je 16,7 ms a slučka potrebuje čas aj na snímky a zvuk.
const ROZPOCET_KOLA: Duration = Duration::from_millis(6);
/// H87: zvyšok zmeny nečaká dlhšie – potom sa dokreslí celý v jednom kole (OSD nezamrzne ani pri zmene v každom
/// kole).
const NAJDLHSI_DLH: Duration = Duration::from_millis(200);

impl StavOsd {
    /// H87: nakreslí zmenu `zmena` (výrez v obrazových bodoch roviny) spolu so zvyškom z minulých kôl do trvalej
    /// roviny po pásoch ([`RovinaArgb::prekresli_cast`]), kým neminie `rozpocet` (najmenej jeden pás); nakreslené
    /// pridá k `neodoslane`, nenakreslené odloží do `dlh`. Pozadie OSD (clona a panel) rovina drží odložené, kreslí
    /// sa len popredie; najprv OSD, potom titulky (clona OSD by ich stmavila).
    fn kresli_zmenu(&mut self, zmena: Option<(u32, u32, u32, u32)>, rozpocet: Duration) {
        let mut zmena = zmena.filter(|z| z.2 > 0 && z.3 > 0);
        if let Some(d) = self.dlh.take() {
            zjednot_px(&mut zmena, d);
        }
        let (Some(z), Some(rovina)) = (zmena, self.rovina.as_mut()) else {
            self.dlh_od = None;
            return;
        };
        let teraz = Instant::now();
        let dlh_od = *self.dlh_od.get_or_insert(teraz);
        let rozpocet = if teraz.duration_since(dlh_od) >= NAJDLHSI_DLH { Duration::MAX } else { rozpocet };
        let (osd, tit, vzhlad) = (&self.osd, &self.tit, &self.vzhlad);
        let pozadie = |k: &mut Kreslic| osd.kresli_pozadie(k, vzhlad);
        let oblast = osd.oblast_pozadia().map(|o| (o, &pozadie as &dyn Fn(&mut Kreslic)));
        let mut zvysok = Some((z.0 as usize, z.1 as usize, z.2 as usize, z.3 as usize));
        while let Some(v) = zvysok {
            let c = rovina.prekresli_cast(v, RIADKOV_PASU, oblast, |k| {
                osd.kresli_popredie(k, vzhlad);
                tit.kresli_do(k, vzhlad);
            });
            if let Some(n) = c.nakreslene {
                zjednot_px(&mut self.neodoslane, (n.0 as u32, n.1 as u32, n.2 as u32, n.3 as u32));
            }
            zvysok = c.zvysok;
            if teraz.elapsed() >= rozpocet {
                break;
            }
        }
        self.dlh = zvysok.map(|v| (v.0 as u32, v.1 as u32, v.2 as u32, v.3 as u32));
        if self.dlh.is_none() {
            self.dlh_od = None;
        }
    }
}

/// Súbor titulkov od hostiteľa (`S3_TITULKY_SUBOR`), už rozložený.
#[derive(Debug, Clone)]
pub struct SuborTitulkov {
    pub id: String,
    pub obsah: ObsahTitulkov,
}

/// Obsah súboru titulkov: textové (WebVTT, SRT, ASS) alebo obrazové PGS zo súboru SUP.
#[derive(Debug, Clone)]
pub enum ObsahTitulkov {
    Text(Box<orchidea_media::titulky::Titulky>),
    Pgs(Vec<SegmentPgs>),
}

/// Segment PGS zo súboru SUP (čas zobrazenia v ms).
#[derive(Debug, Clone)]
pub struct SegmentPgs {
    pub pts_ms: u64,
    pub druh: u8,
    pub data: Vec<u8>,
}

/// Súbor SUP (PGS): začína značkou „PG“; rozdelí sa na segmenty (C, `orchidea_formaty::pgs`). Inak textové titulky.
pub fn obsah_suboru(subor: &[u8]) -> Result<ObsahTitulkov, String> {
    if subor.starts_with(b"PG") {
        let segmenty = orchidea_formaty::pgs::segmenty_sup(subor).map_err(|e| e.to_string())?;
        return Ok(ObsahTitulkov::Pgs(
            segmenty
                .into_iter()
                .map(|s| SegmentPgs {
                    pts_ms: u64::from(s.pts_90k) / 90,
                    druh: s.druh,
                    data: s.data.to_vec(),
                })
                .collect(),
        ));
    }
    orchidea_media::titulky::rozober(subor)
        .map(|t| ObsahTitulkov::Text(Box::new(t)))
        .map_err(|e| e.to_string())
}

/// Predpona id vnútornej stopy titulkov kontajnera (dohoda s C, #23): `kontajner:<index stopy>`.
const KONTAJNER: &str = "kontajner:";

/// Index stopy kontajnera z id `kontajner:<index>`.
fn index_kontajnera(id: Option<&str>) -> Option<usize> {
    id?.strip_prefix(KONTAJNER)?.parse().ok()
}

/// **H450:** predpona id titulkov z vydania HLS (`EXT-X-MEDIA:TYPE=SUBTITLES`): `hls_titulky:<poradie vydania>`.
const HLS_TITULKY: &str = "hls_titulky:";

/// **H450:** poradie vydania titulkov HLS z id `hls_titulky:<poradie>`.
fn index_hls_titulkov(id: Option<&str>) -> Option<usize> {
    id?.strip_prefix(HLS_TITULKY)?.parse().ok()
}

/// Id titulkov pre hostiteľa (`S3_ZMENA`): vnútornú stopu kontajnera rieši prehrávač sám – hostiteľ by pre ňu
/// pýtal nový plán (napálenie titulkov serverom), preto ide ako „bez titulkov“. **H450:** rovnako titulky z vydania
/// HLS (sťahuje ich prehrávač).
fn titulky_pre_hostitela(id: Option<&str>) -> Option<&str> {
    id.filter(|i| !i.starts_with(KONTAJNER) && !i.starts_with(HLS_TITULKY))
}

/// **H450:** vydania titulkov HLS ako stopy titulkov OSD (`hls_titulky:<poradie>`, meno, jazyk, vynútené; pre
/// nepočujúcich z `CHARACTERISTICS` alebo podľa mena).
fn titulky_hls_do_osd(vydania: &[TitulkoveVydanie]) -> Vec<orchidea_tv::s3::StopaTitulkovOsd> {
    vydania
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let meno = v.meno.to_lowercase();
            orchidea_tv::s3::StopaTitulkovOsd {
                id: format!("{HLS_TITULKY}{i}"),
                nazov: Some(v.meno.clone()),
                jazyk: v.jazyk.clone(),
                sdh: v.pre_nepocujucich
                    || meno.contains("sdh")
                    || meno.contains("neslyš")
                    || meno.contains("nepočuj"),
                vynutene: v.vynutene
                    || meno.contains("forced")
                    || meno.contains("vynúten")
                    || meno.contains("vynucen"),
            }
        })
        .collect()
}

/// **H450 – predvolené titulky HLS pri štarte filmu** (úloha H450): predvolene vypnuté; **vynútené v jazyku zvuku**
/// áno. Plné titulky len keď to určuje nastavenie (`inteligentne` – Inteligentný výber titulkov) a zvuk je cudzí:
/// jazyk podľa jazyka krabičky (sk → sk, potom cs; cs → cs, potom sk; en → en), radšej bez SDH. Zvuk v jednom z tých
/// jazykov alebo neznámy jazyk zvuku = len vynútené. `None` = vypnuté.
fn predvolene_titulky_hls(
    stopy: &[orchidea_tv::s3::StopaTitulkovOsd],
    jazyk_zvuku: Option<&str>,
    inteligentne: bool,
    jazyk_krabicky: &str,
) -> Option<usize> {
    let zvuk = jazyk_stopy(jazyk_zvuku)?;
    let jazyk = |t: &orchidea_tv::s3::StopaTitulkovOsd| jazyk_stopy(t.jazyk.as_deref());
    if let Some(i) = stopy.iter().position(|t| t.vynutene && jazyk(t).as_deref() == Some(zvuk.as_str())) {
        return Some(i);
    }
    if !inteligentne {
        return None;
    }
    let poradie: &[&str] = match jazyk_krabicky {
        "sk" => &["sk", "cs"],
        "cs" => &["cs", "sk"],
        "en" => &["en"],
        _ => &[],
    };
    if poradie.contains(&zvuk.as_str()) {
        return None;
    }
    poradie.iter().find_map(|j| {
        [false, true].into_iter().find_map(|sdh| {
            stopy.iter().position(|t| !t.vynutene && t.sdh == sdh && jazyk(t).as_deref() == Some(*j))
        })
    })
}

/// Pakety bloku PGS (Matroska `S_HDMV/PGS`, MPEG-TS 0x90 – segmenty bez značky „PG“) → segmenty do zoradeného
/// zoznamu (čas zobrazenia z času paketu v ms osi média).
fn pridaj_pakety_pgs(
    seg: &mut Vec<SegmentPgs>,
    pakety: Vec<orchidea_media::prehravanie::PaketTitulkov>,
    ms: impl Fn(i64) -> u64,
) {
    for p in pakety {
        let Some(pts_ns) = p.pts_ns else { continue };
        let pts_ms = ms(pts_ns);
        let Ok(casti) = orchidea_formaty::pgs::segmenty_bloku(&p.data) else { continue };
        let i = seg.partition_point(|x| x.pts_ms <= pts_ms);
        let nove: Vec<SegmentPgs> =
            casti.into_iter().map(|(druh, data)| SegmentPgs { pts_ms, druh, data: data.to_vec() }).collect();
        seg.splice(i..i, nove);
    }
}

/// **H193:** kodeky titulkov, ktoré prehrávač číta z kontajnera sám: text UTF-8 (SubRip, WebVTT, MP4 `tx3g` a
/// `wvtt`), ASS/SSA a obrazové PGS. VobSub a DVB dekodér nemajú – tie dodá server súborom.
fn citatelne_z_kontajnera(k: &orchidea_media::Kodek) -> bool {
    use orchidea_media::Kodek;
    matches!(k, Kodek::TextUtf8 | Kodek::Ass | Kodek::Pgs)
}

/// **H193, H223:** prázdny obsah vnútornej stopy podľa kodeku: PGS segmenty, ASS s hlavičkou (štýly z
/// `CodecPrivate`), inak text (SubRip, WebVTT, MP4 `tx3g`/`wvtt`).
fn obsah_podla_kodeku(kodek: &orchidea_media::Kodek, konfiguracia: &[u8]) -> ObsahTitulkov {
    use orchidea_media::titulky::{FormatTitulkov, Titulky, ass};
    match kodek {
        orchidea_media::Kodek::Pgs => ObsahTitulkov::Pgs(Vec::new()),
        orchidea_media::Kodek::Ass => {
            let h = ass::rozober_hlavicku(&String::from_utf8_lossy(konfiguracia));
            ObsahTitulkov::Text(Box::new(Titulky::prazdne(FormatTitulkov::Ass, Some(h))))
        }
        _ => ObsahTitulkov::Text(Box::new(Titulky::prazdne(FormatTitulkov::Srt, None))),
    }
}

/// **H223:** dôvod do riadku denníka (kľúč=hodnota) – medzery na `_`, najviac 120 znakov. A (súkromie): chyba siete
/// môže niesť adresu súboru S3 s podpisom alebo kľúčom (`neplatná adresa „…“`) – text sa utne pred adresou.
fn dovod_do_riadku(d: &str) -> String {
    let rez = ["„", "://", "http", "?"].iter().filter_map(|z| d.find(z)).min();
    let d = match rez {
        Some(i) => format!("{}…", d[..i].trim_end()),
        None => d.to_string(),
    };
    d.split_whitespace().collect::<Vec<_>>().join("_").chars().take(120).collect()
}

#[cfg(test)]
mod skusky_dovodu {
    /// A: adresa súboru S3 (podpis, kľúč) sa do denníka nedostane
    #[test]
    fn dovod_bez_adresy() {
        let d = super::dovod_do_riadku("sieť (neplatná adresa „https://server/a?api_key=tajne“)");
        assert!(!d.contains("tajne") && !d.contains("server"), "{d}");
        assert_eq!(super::dovod_do_riadku("stopa nie je v súbore"), "stopa_nie_je_v_súbore");
    }
}

/// **H193:** index prúdu servera z id vloženej stopy `emb_<súbor>_<index>` (index = poradie stopy v súbore).
fn index_prudu_vlozenych(id: &str) -> Option<usize> {
    id.strip_prefix("emb_")?.rsplit_once('_')?.1.parse().ok()
}

/// **H193:** index stopy kontajnera `n` pre jadro (`Prehravanie::stopy`): obal voľby zvuku (`JedenZvuk`, H168)
/// zlúči zvukové stopy do jednej na mieste prvej – `zvukove` = ich indexy v kontajneri (vzostupne; prázdne =
/// kontajner nie je obalený). Zvuková stopa = `None`.
fn index_jadra(n: usize, zvukove: &[usize]) -> Option<usize> {
    if zvukove.is_empty() {
        return Some(n);
    }
    if zvukove.contains(&n) {
        return None;
    }
    let pred = zvukove.iter().filter(|&&a| a < n).count();
    Some(n - pred + usize::from(pred > 0))
}

/// Základný jazyk stopy (`ces` → `cs`); neurčený (`und`, `mul`, `zxx`, prázdny) = `None`.
fn jazyk_stopy(j: Option<&str>) -> Option<String> {
    j.map(lyra_prud::volba_zvuku::zakladny_jazyk)
        .filter(|j| !j.is_empty() && !matches!(j.as_str(), "und" | "mul" | "zxx"))
}

/// Vnútorné stopy titulkov kontajnera, ktoré plán nemá (`pokryte` = indexy jadra stôp plánu), ako stopy titulkov
/// OSD (`kontajner:<index>`, názov s kodekom). **H193:** aj textové (predtým len PGS); vynútené a SDH podľa mena.
/// **H199:** vynútené a SDH najprv podľa príznakov kontajnera (Matroska `FlagForced`, `FlagHearingImpaired`).
fn stopy_kontajnera_navyse(
    stopy: &[orchidea_media::Stopa],
    pokryte: &[usize],
    titulky: &mut Vec<orchidea_tv::s3::StopaTitulkovOsd>,
) {
    for (i, st) in stopy.iter().enumerate() {
        let id = format!("{KONTAJNER}{i}");
        if st.druh != orchidea_media::DruhStopy::Titulky
            || !citatelne_z_kontajnera(&st.kodek)
            || pokryte.contains(&i)
            || titulky.iter().any(|t| t.id == id)
        {
            continue;
        }
        let kodek = match st.kodek {
            orchidea_media::Kodek::Pgs => "PGS",
            orchidea_media::Kodek::Ass => "ASS",
            _ => "text",
        };
        let meno = st.meno.as_deref().unwrap_or("").to_lowercase();
        titulky.push(orchidea_tv::s3::StopaTitulkovOsd {
            id,
            nazov: Some(st.meno.as_deref().map_or_else(|| kodek.to_string(), |m| format!("{m} ({kodek})"))),
            jazyk: st.jazyk.clone(),
            // H199 (kontrola H197 d3): najprv príznaky kontajnera (Matroska `FlagHearingImpaired`, `FlagForced`),
            // meno len ako záloha
            sdh: st.pre_nepocujucich
                || meno.contains("sdh")
                || meno.contains("neslyš")
                || meno.contains("nepočuj"),
            vynutene: st.vynutena
                || meno.contains("forced")
                || meno.contains("vynúten")
                || meno.contains("vynucen"),
        });
    }
}

/// **H193 (vlastník 10. 12. 17:57–18:03):** titulky po zmene zvuku – „pri zmene jazyka na iný ako CZ/SK sa hneď
/// zapnú plné titulky CZ alebo SK (v tomto poradí)“, „keď sa znovu prepne do CZ – vypnú sa CZ titulky a zapnú sa
/// iba CZ vynútené (alebo SK, ak CZ nie sú)“:
/// - zvuk nie je CZ ani SK → plné (nie vynútené, radšej bez SDH) **CZ → SK → EN → jazyk zvuku**, potom stopa bez
///   jazyka (\[H\] H168), inak vynútené v jazyku zvuku, inak vypnuté;
/// - zvuk CZ alebo SK → len vynútené v jazyku zvuku → CZ → SK, potom vynútené bez jazyka, inak vypnuté.
///
/// `Some(nové)` (`None` vnútri = vypnúť); `None` = jazyk zvuku nevedno – titulky ostávajú.
fn titulky_k_zvuku(
    jazyk_zvuku: Option<&str>,
    stopy: &[orchidea_tv::s3::StopaTitulkovOsd],
) -> Option<Option<String>> {
    let zvuk = jazyk_stopy(jazyk_zvuku)?;
    let najdi = |j: &str, vynutene: bool| {
        [false, true].into_iter().find_map(|sdh| {
            stopy.iter().find(|t| {
                t.vynutene == vynutene
                    && t.sdh == sdh
                    && jazyk_stopy(t.jazyk.as_deref()).as_deref() == Some(j)
            })
        })
    };
    let bez_jazyka = |vynutene: bool| {
        stopy.iter().find(|t| t.vynutene == vynutene && jazyk_stopy(t.jazyk.as_deref()).is_none())
    };
    let t = if zvuk == "cs" || zvuk == "sk" {
        [zvuk.as_str(), "cs", "sk"].into_iter().find_map(|j| najdi(j, true)).or_else(|| bez_jazyka(true))
    } else {
        ["cs", "sk", "en", zvuk.as_str()]
            .into_iter()
            .find_map(|j| najdi(j, false))
            .or_else(|| bez_jazyka(false))
            .or_else(|| najdi(&zvuk, true))
    };
    Some(t.map(|t| t.id.clone()))
}

/// **H193:** udalosti textovej stopy kontajnera, ktoré skončili skôr ako toľko pred polohou, sa zahodia.
const PAMAT_TEXTU_MS: u64 = 30_000;

/// **H193:** riadok `S3_ZMENA` s pôvodom titulkov pre hostiteľa: `titulky_zdroj=subor` (prehrávač ich číta
/// z kontajnera – nič nesťahovať), `server` (súbor od hostiteľa).
fn riadok_zmeny_titulkov(
    poloha_ms: u64,
    zvuk: Option<u32>,
    titulky: Option<&str>,
    v_prehravaci: bool,
    zdroj: Option<&str>,
) -> String {
    let titulky = titulky_pre_hostitela(titulky);
    let r = riadok_zmeny_v(poloha_ms, zvuk, titulky, v_prehravaci);
    match (titulky, zdroj) {
        (Some(_), Some(z)) => format!("{r} titulky_zdroj={z}"),
        _ => r,
    }
}

/// PGS sa podáva najviac toľko dopredu (rad obrázkov v `TitulkyS3` je obmedzený).
const PGS_DOPREDU_MS: u64 = 2000;
/// Po načítaní alebo posune sa začne o toľko skôr (zobrazenie mohlo začať pred polohou).
const PGS_SPAT_MS: u64 = 10_000;

/// Obdĺžnik roviny (body 1920 × 1080) zjednotený s doterajšou zmenou.
fn zjednot(zmena: &mut Option<(u32, u32, u32, u32)>, r: orchidea_tv::navigacia::Obdlznik) {
    let x = r.x.max(0.0).floor() as u32;
    let y = r.y.max(0.0).floor() as u32;
    let (x2, y2) = (((r.x + r.w).ceil() as u32).min(OSD_W), ((r.y + r.h).ceil() as u32).min(OSD_H));
    zjednot_px(zmena, (x.min(OSD_W), y.min(OSD_H), x2.saturating_sub(x), y2.saturating_sub(y)));
}

/// Výrez (x, y, šírka, výška) zjednotený s doterajšou zmenou.
fn zjednot_px(zmena: &mut Option<(u32, u32, u32, u32)>, novy: (u32, u32, u32, u32)) {
    *zmena = Some(match *zmena {
        None => novy,
        Some((a, b, w, v)) => {
            let (ax2, by2) = ((a + w).max(novy.0 + novy.2), (b + v).max(novy.1 + novy.3));
            let (ax, by) = (a.min(novy.0), b.min(novy.1));
            (ax, by, ax2 - ax, by2 - by)
        }
    });
}

/// **H194:** zameranie OSD do riadku denníka `FILM_OSD`: `skryte`, `os`, `tlacidla:<tlačidlo>`, `zvuk:<riadok>` …
fn popis_zamerania(osd: &OsdS3) -> String {
    if !osd.viditelne() {
        return "skryte".into();
    }
    match osd.zameranie() {
        (ZonaOsd::Os, _) => "os".into(),
        (ZonaOsd::Tlacidla, t) => format!("tlacidla:{}", format!("{t:?}").to_lowercase()),
        // H421: okno Zvuk a titulky – stĺpec a riadok (`zvuk_titulky:titulky2`)
        (ZonaOsd::ZvukTitulky, _) => {
            let (tit, r) = osd.zameranie_zt();
            format!("zvuk_titulky:{}{r}", if tit { "titulky" } else { "zvuk" })
        }
        // H421: zoznam s riadkom (`zvuk:1`) – ako píše H194 a čaká HYFA (krok zvuku); predtým bez riadku
        (z, _) => format!("{}:{}", format!("{z:?}").to_lowercase(), osd.riadok_zoznamu()),
    }
}

/// **H421:** tlačidlo ovládača → udalosť okna Zvuk a titulky v OSD: zvuk (ďalšia stopa), Titulky, Info a žlté.
/// Červené, zelené a modré zatiaľ nič.
fn udalost_tlacidla(t: Tlacidlo) -> Option<UdalostOsd> {
    Some(match t {
        Tlacidlo::Zvuk => UdalostOsd::DalsiZvuk,
        Tlacidlo::Titulky => UdalostOsd::Titulky,
        Tlacidlo::Info => UdalostOsd::Info,
        Tlacidlo::Farba(crate::ovladac::Farba::Zlta) => UdalostOsd::ZvukATitulky,
        _ => return None,
    })
}

/// Kláves ovládača → kláves OSD (navigácia); tlačidlá prehrávania idú rovno do prehrávača.
fn kluc_osd(t: Tlacidlo) -> Option<Kluc> {
    Some(match t {
        Tlacidlo::Hore => Kluc::Hore,
        Tlacidlo::Dole => Kluc::Dole,
        Tlacidlo::Vlavo => Kluc::Vlavo,
        Tlacidlo::Vpravo => Kluc::Vpravo,
        Tlacidlo::Ok => Kluc::Ok,
        Tlacidlo::Spat => Kluc::Spat,
        Tlacidlo::Ponuka => Kluc::Ponuka,
        _ => return None,
    })
}

/// **H119:** krok pretáčania (ns, záporný = dozadu) pre tlačidlo, alebo `None` (tlačidlo patrí OSD či je iný príkaz):
/// ◀ ▶ pri skrytom OSD alebo so zameraním na časovej osi (inak sú pohybom v OSD), ⏪ ⏩ ⏮ ⏭ vždy – okrem ⏪ ⏩
/// z podržanej ◀ ▶ pri OSD mimo časovej osi (H126, [`FilmS3::drzanie_mimo_osi`]).
fn krok_pretacania(t: Tlacidlo, osd: &OsdS3) -> Option<i64> {
    match t {
        Tlacidlo::Vlavo | Tlacidlo::Vpravo => (!osd.viditelne() || osd.zameranie().0 == ZonaOsd::Os)
            .then_some(if t == Tlacidlo::Vpravo { KROK_POSUNU_NS } else { -KROK_POSUNU_NS }),
        _ if kluc_osd(t).is_some() => None,
        _ => match crate::ovladac::prikaz_filmu(t) {
            Some(Prikaz::Posun(o)) => Some(o),
            _ => None,
        },
    }
}

/// **H126 (nález H125 bod 1):** ako dlho po ◀ ▶ (pohyb v OSD mimo časovej osi) je ⏪ ⏩ toho istého smeru ešte
/// opakovaním podržanej šípky – KLÍČ ho počas filmu posiela po 200 ms (`ovladac::MEDZERA_OPAKOVANIA_FILMU`), prvé
/// opakovanie jadro (rc-core, klávesnica) či televízor (CEC) pošle 125–500 ms po stlačení. Každé zahodené opakovanie
/// okno predĺži (držanie ľubovoľne dlho). Skutočné ⏪ ⏩ neskôr pretáča ako doteraz.
const DRZANIE_V_OSD: Duration = Duration::from_secs(1);

/// **H119:** riadok denníka zozbieraného pretáčania (cieľ v osi kontajnera a v čase filmu).
fn riadok_pretacania(ciel_ns: i64, stlaceni: u32, h: &HlasenieS3) -> String {
    format!(
        "FILM_PRETACANIE stlaceni={stlaceni} ciel_ms={} poloha_filmu_ms={}",
        ciel_ns / 1_000_000,
        h.poloha_ms(ciel_ns)
    )
}

/// Posun z OSD (cieľ v čase filmu, ms) → príkaz slučky: H105 (nález 5 H103) presný cieľ v osi kontajnera
/// ([`Prikaz::PosunNa`]) – hneď a presne, nie cez zberač pretáčania (predtým `Posun(rozdiel)`: kapitola alebo
/// „Preskočiť“ bližšie ako 10 s posunuli o 10 s a až po 800 ms; bez bežiacich hodín sa posun zahodil). H107: cieľ
/// v osi kontajnera = začiatok osi + (čas filmu − `stream_offset_ms`) – [`HlasenieS3::cas_ns`].
fn prikaz_posunu_osd(h: &HlasenieS3, ms: u64) -> Prikaz {
    Prikaz::PosunNa(h.cas_ns(ms))
}

/// **H349:** ako prepnúť zvukovú stopu priameho prúdu v tom istom prehrávači.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VymenaZvuku {
    /// rovnaký kodek, parametre aj konfigurácia – dekodér ostáva (H168)
    Netreba,
    /// iný kodek, kanály či konfigurácia – nový dekodér zvuku v jadre (`Prehravanie::vymen_zvuk`)
    Dekoder,
    /// v tomto prehrávači nie (dôvod do denníka) – hostiteľ spustí nový prehrávač
    Nejde(&'static str),
}

/// **H349:** rozhodnutie pre prepnutie zo stopy `a` na `b`: zhoda (H168, kontrola H178 D1) → [`VymenaZvuku::Netreba`];
/// inak s povolenou výmenou (`zvuk_bez_restartu`) a kodekom, ktorý dekóduje náš dekodér, [`VymenaZvuku::Dekoder`];
/// stopa, ktorú náš dekodér nevie (DTS, TrueHD), alebo vypnutá novinka → [`VymenaZvuku::Nejde`] ako doteraz.
fn rozhodni_vymenu(a: &orchidea_media::Stopa, b: &orchidea_media::Stopa, povolena: bool) -> VymenaZvuku {
    if lyra_prud::volba_zvuku::zhodny_zvuk_suboru(a, b) {
        VymenaZvuku::Netreba
    } else if !povolena {
        VymenaZvuku::Nejde("iny_kodek_alebo_konfiguracia")
    } else if !lyra_prud::volba_zvuku::dekodovatelny_zvuk(&b.kodek) {
        VymenaZvuku::Nejde("kodek_bez_dekodera")
    } else if a.zakladna != b.zakladna {
        VymenaZvuku::Nejde("ina_casova_zakladna")
    } else {
        VymenaZvuku::Dekoder
    }
}

/// **H349:** od výmeny dekodéra zvuku sa odchýlka obrazu od hodín zvuku meria od tohto času …
const ODCHYLKA_OD: Duration = Duration::from_secs(1);
/// … do tohto času (riadok `FILM_ZVUK_VOLBA udalost=odchylka … odchylka_ms=`; posudok Fable: 10 s po prepnutí).
const ODCHYLKA_DO: Duration = Duration::from_secs(10);
/// **H349:** väčšia priemerná odchýlka → nový prehrávač ako pred H349 (`S3_ZMENA … restart=1`).
const ODCHYLKA_NAJVIAC_NS: i64 = 200_000_000;

/// **H349 (doplnok vlákna A – Android na X96 po prepnutí na E-AC-3 5.1 zvuk ~4 s za obrazom a oneskorenie sa
/// hromadilo):** kontrola súladu po výmene dekodéra zvuku. Hodiny sa po výmene ukotvia odznova (posun na tú istú
/// polohu: fronta zvuku, zariadenie ALSA aj hodiny od prvého bloku nového zvuku) – tu sa overí, že obraz ide
/// s hodinami zvuku: priemer odchýlky nástupu snímok od hodín (pts − hodiny, `StatistikaSynchronizacie`) v okne
/// 1–10 s po výmene. Pauza okno začne odznova. Hodiny zo zvuku (poloha zariadenia − jeho oneskorenie) ďalej strážia
/// skoky nad `SKOK_NS` (100 ms) ako doteraz – počet skokov v okne ide do denníka (`skokov=`).
#[derive(Debug, Clone, Copy)]
struct KontrolaVymeny {
    od: Instant,
    /// súčet odchýlok a počet zobrazených snímok na začiatku okna
    zaklad: Option<(i128, u64)>,
}

impl KontrolaVymeny {
    fn nova(teraz: Instant) -> KontrolaVymeny {
        KontrolaVymeny { od: teraz, zaklad: None }
    }

    /// `Some(odchýlka v ns)` po konci okna 1–10 s (`Some(None)` = žiadna snímka – nedá sa povedať), inak `None`.
    fn kolo(
        &mut self,
        teraz: Instant,
        s: &orchidea_media::hodiny::StatistikaSynchronizacie,
        pauza: bool,
    ) -> Option<Option<i64>> {
        if pauza {
            *self = KontrolaVymeny::nova(teraz);
            return None;
        }
        let uplynulo = teraz.saturating_duration_since(self.od);
        let Some((sucet, snimok)) = self.zaklad else {
            if uplynulo >= ODCHYLKA_OD {
                self.zaklad = Some((s.sucet_odchylok_ns, s.zobrazenych));
            }
            return None;
        };
        if uplynulo < ODCHYLKA_DO {
            return None;
        }
        let n = s.zobrazenych.saturating_sub(snimok);
        Some((n > 0).then(|| ((s.sucet_odchylok_ns - sucet) / n as i128) as i64))
    }
}

/// **H168:** riadok denníka voľby zvukovej stopy priameho prúdu: `FILM_ZVUK_VOLBA udalost=<start|prepni|nejde>
/// stopa=2/3 jazyk=fr kodek=AC-3 kanaly=6` (len čísla, jazyk a kodek – bez mien stôp).
fn riadok_volby_zvuku(stopy: &[(usize, orchidea_media::Stopa)], i: usize, udalost: &str) -> String {
    let s = stopy.get(i).map(|x| &x.1);
    format!(
        "FILM_ZVUK_VOLBA udalost={udalost} stopa={}/{} jazyk={} kodek={} kanaly={}",
        i + 1,
        stopy.len(),
        s.and_then(|s| s.jazyk.as_deref())
            .map(lyra_prud::volba_zvuku::zakladny_jazyk)
            .filter(|j| !j.is_empty())
            .unwrap_or_else(|| "-".into()),
        // kontrola H178 d2: meno kodeku bez medzier („PCM 16 b“, „MPEG audio vrstva 2“) – riadok kľúč=hodnota
        s.map_or_else(|| "-".into(), |s| s.kodek.meno().split_whitespace().collect::<Vec<_>>().join("_")),
        s.and_then(|s| s.zvuk).map_or_else(|| "-".into(), |z| z.kanalov.to_string())
    )
}

/// **H408:** hranice výberu variantu HLS pre film bez servera – profil tejto krabičky (dekodéry podľa V4L2 ako pre
/// server S3) a voľba „Kvalita filmov“ z úlohy.
fn hranice_filmu(u: &UlohaS3) -> orchidea_media::hls::HraniceFilmu {
    crate::s3::hranice_filmu_krabicky(
        u.vyber.kvalita_4k,
        crate::tv_obrazovka::novinka_karty("hevc_10bit"),
        crate::tv_obrazovka::novinka_karty("hevc_4k"),
    )
}

/// **H451:** vydanie do riadka `FILM_ZVUK_PREPNUTIE` – `<poradie>/<počet>:<jazyk>` (bez mien a adries), `-` = nevedno.
fn popis_vydania(v: &[lyra_prud::ZvukoveVydanie], i: Option<usize>) -> String {
    match i {
        Some(i) => {
            format!("{}/{}:{}", i + 1, v.len(), v.get(i).and_then(|x| x.jazyk.as_deref()).unwrap_or("-"))
        }
        None => "-".into(),
    }
}

/// **H408:** meno kodeku zvuku pre OSD (ako ho píše plán servera – `aac`, `ac3`, `eac3` …); `None` = OSD kodek
/// neukáže.
fn meno_kodeku_zvuku(k: &orchidea_media::Kodek) -> Option<&'static str> {
    use orchidea_media::Kodek as K;
    Some(match k {
        K::Aac | K::AacLatm => "aac",
        K::Ac3 => "ac3",
        K::Eac3 => "eac3",
        K::Dts => "dts",
        K::TrueHd => "truehd",
        K::Flac => "flac",
        K::Opus => "opus",
        K::Vorbis => "vorbis",
        K::MpegAudio { vrstva: 3 } => "mp3",
        K::MpegAudio { .. } => "mp2",
        K::Pcm(_) => "pcm",
        _ => return None,
    })
}

/// **H408 (X96 24. 12.: film IPTV bez zvuku a čierna skrinka o zvuku nič):** riadok denníka raz za film – čo sa
/// pri otvorení vybralo za zvuk a či ho jadro hrá:
/// `FILM_ZVUK vyber=<vydanie|vo_variante|stopa|jediny|ziadny> ponuknutych=<n> vybrate=<poradie od 1|-> jazyk=<kód|->
/// dovod=<jazyk|predvolene|prve|zaloha|skupina_zoznamu|neotvorene|plan|-> neotvorenych=<n> kodek=<meno|->
/// kanaly=<n|-> vystup=<stereo|lpcm<n>|priechod|-> segmenty=<ts|fmp4|aac|ec3|mp3|?|-> hra=<ano|nie>
/// [chyba=<text>]`. `vyber` – kontajner bez servera
/// ([`lyra_prud::VyberZvuku`]), inak stopy kontajnera, ako ich dostalo jadro; `vystup` – kam jadro zvuk posiela
/// ([`crate::cesta_zvuku::cesta`]: stereo PCM, LPCM s viac kanálmi, priechod do televízora – ten pri televízore,
/// ktorý formát nehrá, mlčí; pole sa nevolá `cesta`, podľa neho nástroje poznajú riadok `FILM_ZVUK cesta=…` z H229).
/// Len počty, jazyk, kodek a výstup – žiadne mená stôp ani adresy.
fn riadok_vyberu_zvuku(
    vyber: Option<&lyra_prud::VyberZvuku>,
    volba: Option<&VolbaZvuku>,
    p: &Prehravanie,
) -> String {
    let info = p.info();
    let stopa = info.zvuk.as_ref().and_then(|z| p.stopy().get(z.stopa));
    let zvukovych = p.stopy().iter().filter(|s| s.druh == orchidea_media::DruhStopy::Zvuk).count();
    let hra = info.zvuk.as_ref().map(|z| HrajuciZvuk {
        kodek: z.kodek.meno(),
        kanalov: stopa.and_then(|s| s.zvuk).map(|x| x.kanalov),
        jazyk: stopa.and_then(|s| s.jazyk.clone()),
        vystup: crate::cesta_zvuku::cesta(z),
    });
    // H408b: typ segmentov zvukového vydania HLS a prvé vydanie, ktoré sa neotvorilo (dôvod bez adries)
    let neotvorene = volba.and_then(|v| v.neotvorene());
    let vydanie = VydanieHls {
        segmenty: volba.and_then(|v| v.segmenty()).or(neotvorene.as_ref().map(|x| x.1)),
        neotvorene: neotvorene.as_ref().map(|x| x.0.as_str()),
    };
    riadok_zvuku_filmu(vyber, zvukovych, hra.as_ref(), info.chyba_zvuku.as_deref(), &vydanie)
}

/// **H408b (X96 24. 12.: `FILM_ZVUK … dovod=neotvorene neotvorenych=4` bez dôvodu):** čo kontajner HLS vie
/// o zvukovom vydaní – typ segmentov (`ts`, `fmp4`, `aac`, `ec3`, `mp3`, `?`) a dôvod prvého vydania, ktoré sa
/// neotvorilo.
#[derive(Default)]
struct VydanieHls<'a> {
    segmenty: Option<&'a str>,
    neotvorene: Option<&'a str>,
}

/// H408: zvuk, ktorý jadro hrá – pre [`riadok_zvuku_filmu`].
struct HrajuciZvuk {
    kodek: String,
    kanalov: Option<u8>,
    jazyk: Option<String>,
    /// `stereo`, `lpcm<n>` alebo `priechod` ([`crate::cesta_zvuku::cesta`])
    vystup: String,
}

/// H408: riadok `FILM_ZVUK vyber=…` z výberu kontajnera, počtu zvukových stôp jadra, hrajúceho zvuku a chyby zvuku.
fn riadok_zvuku_filmu(
    vyber: Option<&lyra_prud::VyberZvuku>,
    zvukovych: usize,
    hra: Option<&HrajuciZvuk>,
    chyba: Option<&str>,
    vydanie: &VydanieHls,
) -> String {
    let jazyk_stopy = hra
        .and_then(|h| h.jazyk.as_deref())
        .map(lyra_prud::volba_zvuku::zakladny_jazyk)
        .filter(|j| !j.is_empty());
    let (druh, ponuknutych, poradie, jazyk, dovod, neotvorenych) = match vyber {
        Some(v) => (
            v.druh.slovo(),
            v.ponuknutych,
            v.poradie,
            v.jazyk.clone().or(jazyk_stopy),
            v.dovod,
            v.neotvorenych,
        ),
        None => match zvukovych {
            0 => ("ziadny", 0, None, None, "-", 0),
            1 => ("jediny", 1, Some(0), jazyk_stopy, "-", 0),
            n => ("stopa", n, None, jazyk_stopy, "plan", 0),
        },
    };
    let pomlcka = || "-".to_string();
    let mut r = format!(
        "FILM_ZVUK vyber={druh} ponuknutych={ponuknutych} vybrate={} jazyk={} dovod={dovod} \
         neotvorenych={neotvorenych} kodek={} kanaly={} vystup={} segmenty={} hra={}",
        poradie.map_or_else(pomlcka, |i| (i + 1).to_string()),
        jazyk.unwrap_or_else(pomlcka),
        // meno kodeku bez medzier („MPEG audio vrstva 2“) – riadok kľúč=hodnota
        hra.map_or_else(pomlcka, |h| h.kodek.split_whitespace().collect::<Vec<_>>().join("_")),
        hra.and_then(|h| h.kanalov).map_or_else(pomlcka, |k| k.to_string()),
        hra.map_or("-", |h| h.vystup.as_str()),
        vydanie.segmenty.unwrap_or("-"),
        if hra.is_some() { "ano" } else { "nie" },
    );
    // H408b: dôvod prvého neotvoreného vydania (aj keď potom hrá záložné), inak dôvod jadra, keď zvuk nehrá
    // (najviac 72 znakov – čierna skrinka ukladá riadok do 240 znakov a dôvod je na jeho konci)
    if let Some(c) = vydanie.neotvorene.or(chyba.filter(|_| hra.is_none())) {
        r.push_str(&format!(" chyba={}", dovod_do_riadku(c).chars().take(72).collect::<String>()));
    }
    r
}

/// Stav filmu S3 v prehrávači: otvorenie zdroja, hlásenie priebehu, obnova adresy, OSD.
pub struct FilmS3 {
    uloha: UlohaS3,
    overenie: Option<Arc<dyn Overovac + Send + Sync>>,
    hlasenie: RefCell<HlasenieS3>,
    ovladanie: RefCell<Option<Ovladanie>>,
    adresy: Receiver<String>,
    posunov: Cell<u64>,
    cas: Cell<Option<i64>>,
    kolo: Cell<Option<Instant>>,
    ohlasena_adresa: Cell<bool>,
    /// klávesy ovládača od hostiteľa
    tlacidla: Receiver<Tlacidlo>,
    /// príkazy pre slučku prehrávača (z OSD alebo z kláves bez OSD)
    prikazy: RefCell<VecDeque<Prikaz>>,
    osd: RefCell<Option<StavOsd>>,
    /// karta rovinu OSD nemá (skúsilo sa) – klávesy ostanú príkazmi
    bez_osd: Cell<bool>,
    /// H449: zoznam zvuku OSD už je (pri vzniku OSD alebo doplnený neskôr)
    zvuk_osd_doplneny: Cell<bool>,
    /// kapitoly súboru (Matroska) pre OSD
    kapitoly: RefCell<Vec<orchidea_media::Kapitola>>,
    /// súbory titulkov od hostiteľa a posledný prijatý
    subory_titulkov: Receiver<SuborTitulkov>,
    subor_titulkov: RefCell<Option<SuborTitulkov>>,
    /// vnútorná stopa titulkov kontajnera (`kontajner:<index>`, H193 aj `emb_…` priameho prúdu): udalosti textu
    /// alebo segmenty PGS z paketov a počet posunov pri poslednom kole
    vnutorne_titulky: RefCell<Option<SuborTitulkov>>,
    posunov_titulkov: Cell<u64>,
    /// **H193:** odkedy sa čaká na súbor titulkov od hostiteľa (hlásenie „Titulky sa pripravujú…“)
    cakanie_suboru: Cell<Option<Instant>>,
    /// **H223:** HLS – čítanie vloženej textovej stopy z pôvodného súboru (vlákno „lyra-titulky“); ostáva aj po
    /// vypnutí titulkov (opätovné zapnutie bez nového sťahovania), nahradí ho len iná stopa súboru
    citanie_suboru: RefCell<Option<CitanieTitulkov>>,
    /// **H223:** kodek a konfigurácia stopy pôvodného súboru (index prúdu servera) po jej otvorení
    kodek_suboru: RefCell<Option<(usize, orchidea_media::Kodek, Vec<u8>)>>,
    /// **H223:** stopy pôvodného súboru, ktorých čítanie zlyhalo – ďalej súbor od servera (záloha)
    zlyhane_subory: RefCell<Vec<usize>>,
    /// **H193:** voľba titulkov čaká na prvý titulok na obrazovke: (odkedy, zdroj) – denník
    prvy_titulok: Cell<Option<(Instant, &'static str)>>,
    /// H119: zberač pretáčania (◀ ▶ a ⏪ ⏩ ⏮ ⏭) – film hrá ďalej, posun až po pokoji
    pret: RefCell<Pretacanie>,
    /// H119: strážca posunu – bez údajov z prúdu do 3 s (H126: HLS 6 s) → nový plán od cieľa (HLS) alebo posun znova
    straz_posunu: RefCell<StrazPosunu>,
    /// H119: počet posunov slučky pri poslednom kole strážcu a či ďalší posun je pokus strážcu (nie nový posun)
    posunov_straze: Cell<u64>,
    pokus_straze: Cell<bool>,
    /// H119: cieľ posledného posunu (ns, os kontajnera) – OSD ho ukazuje, kým po posune nebežia hodiny
    ciel_posunu: Cell<Option<i64>>,
    /// H381: kedy naposledy išla do denníka hláška „zdroj nedovoľuje pretáčanie“
    hlaska_pretacania: Cell<Option<Instant>>,
    /// H119: fronta kontajnera vo vlákne a stopy obrazu – prišli po posune údaje?
    zasah: RefCell<Option<(ZasahFronty, Vec<usize>)>>,
    /// H126: posledná ◀ ▶ (smer `true` = ▶) pohybom v OSD mimo časovej osi, alebo jej zahodené opakovanie, a kedy
    drzanie: Cell<Option<(bool, Instant)>>,
    /// **H168:** voľba zvukovej stopy priameho prúdu (kontajner vo vlákne obalený `JedenZvuk`) – zmena zvuku v OSD
    /// prepne stopu v prehrávači; HLS podľa plánu servera: `None` (zvuk dáva plán). **H408:** bez servera aj pri HLS
    /// (zvukové vydania zoznamu alebo stopy v segmentoch)
    volba_zvuku: Option<Arc<VolbaZvuku>>,
    /// **H215:** film zastavil používateľ (Stop, Domov, Späť) alebo Ďalší diel – po konci prúdu ďalší diel sám nie
    zastavene: Cell<bool>,
    /// **H222:** na konci dielu otázka „Pozeráš ešte?“ namiesto odpočtu (úloha `S3_OTAZKA 1`, 5. diel bez klávesu) –
    /// kým platí, ďalší diel sám nepôjde; ktorýkoľvek kláves počas dielu ju zruší
    otazka: Cell<bool>,
    /// **H303:** žiadosť Domova o gigabit pre tento film a stav zásobníka pre poistku KLÍČA ([`crate::siet_4k`]) a
    /// kedy sa naposledy zapísal
    siet: RefCell<crate::siet_4k::SietFilmu>,
    siet_zapis: Cell<Option<Instant>>,
    /// **H349:** kontrola súladu obrazu a zvuku po prepnutí stopy výmenou dekodéra (a stopa do denníka)
    kontrola_vymeny: RefCell<Option<(KontrolaVymeny, String, Option<u64>)>>,
    /// **H408:** riadok `FILM_ZVUK vyber=…` tohto filmu je v denníku (raz za film, v prvom kole slučky)
    zvuk_ohlaseny: Cell<bool>,
    /// **H451:** prebiehajúce prepnutie vydania HLS: (kedy, z ktorého, na ktoré) – riadok `FILM_ZVUK_PREPNUTIE`
    prepnutie_zvuku: Cell<Option<(Instant, Option<usize>, usize)>>,
    /// **H451:** výmena dekodéra pre vydanie HLS s iným kodekom – čaká sa, kým kontajner nové vydanie pustí
    vymena_hls: RefCell<Option<VymenaHls>>,
    /// H451: stopa, ktorú jadro práve dekóduje (po výmene dekodéra; `None` = stopa z otvorenia)
    stopa_zvuku: RefCell<Option<orchidea_media::Stopa>>,
    /// H451: hláška pre OSD (kľúč textu) a skutočný kodek a kanály hrajúceho vydania – OSD ich prevezme v kole OSD
    hlaska_osd: Cell<Option<&'static str>>,
    oprava_osd: RefCell<Option<OpravaZvukuOsd>>,
    /// **H450:** titulky z vydaní HLS – len film bez servera cez HLS (film a diel IPTV)
    titulky_hls: Option<Arc<VolbaTitulkovHls>>,
    /// **H450:** vydania titulkov HLS sú v ponuke OSD
    titulky_hls_v_osd: Cell<bool>,
    /// **H450:** predvolené titulky HLS už rozhodnuté (alebo ich človek zvolil sám) – automatika ich už nemení
    titulky_hls_rozhodnute: Cell<bool>,
    /// **H450:** odkedy OSD čaká na jazyk zvuku pre predvolené titulky HLS
    titulky_hls_od: Cell<Option<Instant>>,
}

/// **H451:** skutočný druh hrajúceho vydania pre OSD – (prúd = poradie vydania, kodek, kanály).
type OpravaZvukuOsd = (u32, Option<String>, Option<u32>);

/// **H451:** výmena dekodéra jadra pre zvukové vydanie HLS s iným kodekom (AAC ↔ E-AC-3) – vydanie `i`, doterajšia
/// stopa (návrat, keď prepnutie neprejde) a nová.
#[derive(Debug, Clone)]
struct VymenaHls {
    i: usize,
    stara: orchidea_media::Stopa,
    nova: orchidea_media::Stopa,
}

impl FilmS3 {
    /// `adresy` = nové podpísané adresy zo štandardného vstupu (riadky `S3_ADRESA`), `tlacidla` = klávesy
    /// ovládača (riadky `CEC`/`KLAVES`), `titulky` = súbory titulkov (`S3_TITULKY_SUBOR`).
    pub fn novy(
        uloha: UlohaS3,
        adresy: Receiver<String>,
        tlacidla: Receiver<Tlacidlo>,
        titulky: Receiver<SuborTitulkov>,
    ) -> Result<FilmS3, String> {
        let uloha_hls = uloha.hls;
        Ok(FilmS3 {
            subory_titulkov: titulky,
            subor_titulkov: RefCell::new(None),
            vnutorne_titulky: RefCell::new(None),
            posunov_titulkov: Cell::new(0),
            cakanie_suboru: Cell::new(None),
            citanie_suboru: RefCell::new(None),
            kodek_suboru: RefCell::new(None),
            zlyhane_subory: RefCell::new(Vec::new()),
            prvy_titulok: Cell::new(None),
            pret: RefCell::new(Pretacanie::default()),
            // H126: HLS S3 – server prekladá od cieľa, dlhšia lehota pred novým plánom
            straz_posunu: RefCell::new(StrazPosunu::s_lehotou(if uloha.hls {
                StrazPosunu::LEHOTA_HLS
            } else {
                StrazPosunu::LEHOTA
            })),
            posunov_straze: Cell::new(0),
            pokus_straze: Cell::new(false),
            ciel_posunu: Cell::new(None),
            hlaska_pretacania: Cell::new(None),
            zasah: RefCell::new(None),
            drzanie: Cell::new(None),
            tlacidla,
            prikazy: RefCell::new(VecDeque::new()),
            osd: RefCell::new(None),
            bez_osd: Cell::new(false),
            zvuk_osd_doplneny: Cell::new(false),
            kapitoly: RefCell::new(Vec::new()),
            overenie: overenie(&uloha.adresa)?,
            hlasenie: RefCell::new(HlasenieS3::z_ulohy(&uloha)),
            ovladanie: RefCell::new(None),
            adresy,
            posunov: Cell::new(0),
            cas: Cell::new(None),
            kolo: Cell::new(None),
            ohlasena_adresa: Cell::new(false),
            // H408: bez servera (film a diel IPTV) aj pri HLS – plán stôp nie je, zvuk vyberá prehrávač podľa poradia
            // jazykov krabičky (ako živá stanica, H83)
            volba_zvuku: (!uloha_hls || uloha.bez_servera).then(|| {
                let v = if uloha.bez_servera {
                    VolbaZvuku::s_poradim(None, &uloha.vyber.poradie_jazykov)
                } else {
                    VolbaZvuku::nova(None)
                };
                // H349: iná zvuková stopa (kodek, kanály) výmenou dekodéra v tom istom prehrávači – `zvuk_bez_restartu`
                if crate::tv_obrazovka::novinka_karty("zvuk_bez_restartu") {
                    v.povol_vymenu_dekodera();
                }
                v
            }),
            zastavene: Cell::new(false),
            otazka: Cell::new(uloha.pozeras_este),
            siet: RefCell::new(siet_filmu()),
            siet_zapis: Cell::new(None),
            kontrola_vymeny: RefCell::new(None),
            zvuk_ohlaseny: Cell::new(false),
            prepnutie_zvuku: Cell::new(None),
            vymena_hls: RefCell::new(None),
            stopa_zvuku: RefCell::new(None),
            hlaska_osd: Cell::new(None),
            oprava_osd: RefCell::new(None),
            // H450: film bez servera cez HLS – titulky z vydaní zoznamu (sťahuje prehrávač, nie hostiteľ)
            // (skúšky: prvá požiadavka hneď – v prehrávači až po odklade, štart filmu má prednosť)
            titulky_hls: (uloha_hls && uloha.bez_servera).then(|| {
                if cfg!(test) {
                    VolbaTitulkovHls::s_odkladom(Duration::from_millis(20))
                } else {
                    VolbaTitulkovHls::nova()
                }
            }),
            titulky_hls_v_osd: Cell::new(false),
            titulky_hls_rozhodnute: Cell::new(false),
            titulky_hls_od: Cell::new(None),
            uloha,
        })
    }

    /// **H148:** plán HLS – posun začína segmentom (riadok `FILM_BRANA zdroj=segment`), inak priamy prúd (index).
    pub fn hls(&self) -> bool {
        self.uloha.hls
    }

    /// Otvorí kontajner (vo vlákne `lyra-prud`; tu sa čaká na hlavičku) a posunie ho na pokračovanie (`resume_ms`).
    pub fn otvor(&self) -> Result<Box<dyn Kontajner>, String> {
        // H303: film s tokom nad 60 Mb/s – KLÍČ práve zapína gigabit; prúd sa otvorí až po dohodnutí linky (výpadok
        // linky pri prepnutí nie uprostred filmu)
        if self.siet.borrow().gigabit {
            pockaj_na_gigabit();
        }
        let volby = VolbyVlakna { najviac_bajtov: predvoleny_rozpocet(), ..VolbyVlakna::default() };
        // H168: priamy prúd – zvuková stopa podľa úlohy (plán servera alebo voľba v OSD) a prepínanie za behu
        let mut o = otvor_ulohu_so_zvukom(
            &self.uloha,
            self.overenie.clone(),
            volby,
            // H168: HLS servera – riadky o zvukových vydaniach do denníka (počty a jazyky, bez adries): overí sa,
            // či prekladaný prúd ponúka viac zvukov (prepnutie bez nového plánu ako IPTV, bod 35)
            VolbyHls {
                hlasenie: Some(Arc::new(|r: &str| println!("{r}"))),
                // H408: film bez servera cez HLS – najvyšší variant, ktorý krabička dekóduje, v strope voľby
                // „Kvalita filmov“ (predvolene Full HD); plán servera S3 variant nevyberá (zoznam má jeden)
                film: (self.uloha.hls && self.uloha.bez_servera).then(|| hranice_filmu(&self.uloha)),
                // H450: titulky z vydaní HLS (vydania a sťahovač po otvorení, sťahovanie až na voľbu)
                titulky: self.titulky_hls.clone(),
                ..VolbyHls::default()
            },
            self.volba_zvuku.clone(),
        )
        .map_err(|e| format!("S3: {e}"))?;
        let zaciatok = Instant::now();
        let mut k = loop {
            if let Some(r) = o.otvaranie.hotove() {
                // H381: aj keď otvorenie zlyhalo – riadok o zdroji (stav prvej odpovede, Range) pred FILM_CHYBA; H395:
                // aj pri prvej odpovedi bez dĺžky (`dlzka=nie chunked=ano|nie`) – predtým tu chýbal (ovládanie nevzniklo)
                if let Some(z) = o.riadok_zdroja() {
                    println!("{z}");
                }
                break r.map_err(|e| format!("S3: {e}"))?;
            }
            if zaciatok.elapsed() >= OTVORENIE {
                if let Some(z) = o.riadok_zdroja() {
                    println!("{z}");
                }
                // H169: kontajner, požiadavky a prečítané MB – riadok FILM pri tom nie je
                return Err(format!(
                    "S3: otvorenie trvá dlhšie ako {} s ({})",
                    OTVORENIE.as_secs(),
                    o.opis_otvarania()
                ));
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        *self.ovladanie.borrow_mut() = o.ovladanie().cloned();
        *self.kapitoly.borrow_mut() = k.kapitoly().to_vec();
        // H119: stopy obrazu a fronta vlákna – strážca posunu z nej vidí, či po posune prišli údaje
        let obraz: Vec<usize> = k
            .stopy()
            .iter()
            .enumerate()
            .filter(|(_, s)| s.druh == orchidea_media::stopa::DruhStopy::Video)
            .map(|(i, _)| i)
            .collect();
        *self.zasah.borrow_mut() = Some((k.zasah_fronty(), obraz));
        // H168: zvuk priameho prúdu – fronta vlákna pre prepnutie stopy za behu; do denníka počet stôp a hrajúca
        if let Some(v) = &self.volba_zvuku {
            v.nastav_frontu(Arc::new(k.zasah_fronty()));
            let st = v.stopy_kontajnera();
            if let Some(i) = v.aktualne().filter(|_| st.len() >= 2) {
                println!("{}", riadok_volby_zvuku(&st, i, "start"));
            }
        }
        // H107: poloha pre server a OSD je čas filmu – MPEG-TS a HLS z TS nezačínajú PTS 0 (začiatok osi kontajnera)
        self.hlasenie.borrow_mut().nastav_zaciatok_osi(k.zaciatok_ns());
        if let Some(ciel) = self.hlasenie.borrow().pokracovanie_ns() {
            if self.bez_pretacania() {
                // H381: server bez Range – pokračovanie by bol skok cez celý film; hrá sa od začiatku
                println!("FILM_UPOZORNENIE pokračovanie: {NEDOVOLUJE_PRETACANIE} – film hrá od začiatku");
            } else {
                k.posun(ciel, Posun::KlucovyPred).map_err(|e| format!("S3: pokračovanie: {e}"))?;
            }
        }
        Ok(Box::new(k))
    }

    /// **H381:** priamy prúd zo servera, ktorý nečíta od pozície (`Range` nevie – niektoré filmy IPTV) – film hrá
    /// postupne, pretáčanie nejde. **H395:** aj zo servera, ktorý neposlal dĺžku súboru (200 po kúskoch alebo do
    /// zatvorenia spojenia), kým ju nepozná.
    pub fn bez_pretacania(&self) -> bool {
        self.ovladanie.borrow().as_ref().is_some_and(Ovladanie::bez_pretacania)
    }

    /// **H381:** posun (OSD, tlačidlá, hostiteľ) v zdroji bez pretáčania sa zahodí – `true` = zahodený; do denníka
    /// jasná hláška (najviac raz za [`HLASKA_PRETACANIA`]), film hrá ďalej. Posun by inak skončil chybou a koncom filmu.
    pub fn odmietni_posun(&self, p: Option<&Prikaz>) -> bool {
        if !matches!(p, Some(Prikaz::Posun(_) | Prikaz::PosunNa(_))) || !self.bez_pretacania() {
            return false;
        }
        self.ciel_posunu.set(None);
        let teraz = Instant::now();
        if self
            .hlaska_pretacania
            .get()
            .is_none_or(|t| teraz.saturating_duration_since(t) >= HLASKA_PRETACANIA)
        {
            self.hlaska_pretacania.set(Some(teraz));
            println!("FILM_UPOZORNENIE pretáčanie: {NEDOVOLUJE_PRETACANIE} – film hrá ďalej");
        }
        true
    }

    /// Ďalší príkaz pre slučku prehrávača (z OSD alebo kláves bez OSD).
    pub fn prikaz(&self) -> Option<Prikaz> {
        let p = self.prikazy.borrow_mut().pop_front();
        if p == Some(Prikaz::Stop) {
            self.oznac_zastavenie();
        }
        p
    }

    /// **H215:** film zastavil hostiteľ alebo používateľ (Stop zo vstupu) – po konci ďalší diel sám nie.
    pub fn oznac_zastavenie(&self) {
        self.zastavene.set(true);
        if let Some(s) = self.osd.borrow_mut().as_mut() {
            s.osd.zrus_odpocet();
        }
    }

    /// **H215 (Seriály: Inteligentne):** prúd dielu skončil sám (nikto ho nezastavil, odpočet nezrušený ani hotový)
    /// v závere dielu – záverečné titulky alebo posledných 30 s ([`HlasenieS3::dalsi_diel`]) – ďalší diel sám
    /// (riadok `S3_DALSI`). Aj bez OSD (karta bez roviny nad videom).
    pub fn dalsi_po_konci(&self) -> bool {
        if !self.uloha.dalsi_diel || !self.uloha.dalsi_automaticky || self.zastavene.get() {
            return false;
        }
        // H222: otázka „Pozeráš ešte?“ čaká alebo je na obrazovke bez odpovede – ďalší diel sám nie
        if self.otazka.get() {
            return false;
        }
        let odpocet = self.osd.borrow().as_ref().and_then(|s| s.osd.odpocet());
        if matches!(odpocet, Some(OdpocetOsd::Zruseny | OdpocetOsd::Hotovy | OdpocetOsd::Otazka)) {
            return false;
        }
        self.cas.get().is_some_and(|c| self.hlasenie.borrow().dalsi_diel(c).is_some())
    }

    /// Volá slučka prehrávača v každom kole (s počtom posunov): klávesy a OSD hneď, hlásenie najviac 4× za
    /// sekundu.
    pub fn kolo(&self, p: &mut Prehravanie, posunov: u64, kms: Option<&mut Kms>) {
        self.kolo_pretacania(p, posunov);
        match kms {
            Some(kms) => self.kolo_osd(p, posunov, kms),
            // bez obrazovky (len zvuk): klávesy sú príkazy filmu
            None => self.prikazy_bez_osd(p, self.tlacidla.try_iter().collect()),
        }
        self.kolo_hlasenia(p, posunov);
        self.kolo_vymeny(p);
        self.kolo_siete();
        self.kolo_dekodera_hls(p);
        self.kolo_volby_zvuku(p);
    }

    /// **H408:** úloha bez servera, ktorá zvukové stopy neuvádza (film a diel IPTV) – zvuk ponúka a prepína
    /// prehrávač z kontajnera, `prud` v OSD je poradie vydania voľby ([`FilmS3::zvuk_bez_planu`]).
    fn bez_planu_zvuku(&self) -> bool {
        self.uloha.bez_servera && self.uloha.popis.zvuk.is_empty()
    }

    /// Jazyk zvuku `prud` z OSD: z plánu servera (úloha), bez plánu (H408) z vydania voľby.
    fn jazyk_zvuku(&self, prud: u32) -> Option<String> {
        if self.bez_planu_zvuku() {
            return self.volba_zvuku.as_ref()?.vydania().get(prud as usize)?.jazyk.clone();
        }
        self.uloha.popis.zvuk.iter().find(|s| s.id == prud.to_string()).and_then(|s| s.jazyk.clone())
    }

    /// **H408 (vlastník 24. 12.: „v prehrávači nevidím prepínanie ani informácie o zvuku“):** zvuk pre OSD pri
    /// prehrávaní bez plánu servera – zvukové vydania HLS alebo stopy kontajnera z voľby zvuku (jazyk, meno, kanály;
    /// kodek zo stopy kontajnera, pri vydaniach HLS kodek hrajúcej stopy), `prud` = poradie vydania. Jediný zvuk =
    /// jeden riadok; tlačidlo zvuku OSD ukazuje až pri dvoch stopách (ako pri filme servera S3 – `OsdS3::tlacidla`).
    /// `None` = úloha stopy má (plán servera) alebo film zvuk nehrá.
    fn zvuk_bez_planu(
        &self,
        p: &Prehravanie,
    ) -> Option<(Vec<orchidea_tv::s3::StopaZvukuOsd>, Option<usize>)> {
        use orchidea_tv::s3::StopaZvukuOsd;
        if !self.bez_planu_zvuku() {
            return None;
        }
        let hra = p.info().zvuk.as_ref()?;
        let stopa = p.stopy().get(hra.stopa);
        let v = self.volba_zvuku.as_ref()?;
        let (vydania, stopy) = (v.vydania(), v.stopy_kontajnera());
        if vydania.len() < 2 {
            let z = StopaZvukuOsd {
                prud: Some(0),
                nazov: stopa.and_then(|s| s.meno.clone()),
                jazyk: stopa.and_then(|s| s.jazyk.clone()),
                kodek: meno_kodeku_zvuku(&hra.kodek).map(str::to_string),
                kanaly: stopa.and_then(|s| s.zvuk).map(|z| u32::from(z.kanalov)),
                komentar: false,
            };
            return Some((vec![z], Some(0)));
        }
        // H451: vydania HLS – kodek a kanály hrajúceho zo stopy jadra, ostatné len kanály zo zoznamu (kodek vydania
        // zoznam neuvádza; predtým mali všetky kodek hrajúceho)
        let aktualne = v.aktualne();
        let hrajuca = self.stopa_zvuku.borrow().clone().or_else(|| stopa.cloned());
        let zvuk = vydania
            .iter()
            .enumerate()
            .map(|(i, x)| {
                let hra_toto = stopy.is_empty() && Some(i) == aktualne;
                let kodek = match stopy.get(i) {
                    Some(s) => Some(&s.1.kodek),
                    None => hra_toto.then_some(&hra.kodek),
                };
                let kanaly = hrajuca
                    .as_ref()
                    .filter(|_| hra_toto)
                    .and_then(|s| s.zvuk)
                    .map(|z| u32::from(z.kanalov))
                    .or(x.kanalov);
                StopaZvukuOsd {
                    prud: Some(i as u32),
                    nazov: x.meno.clone(),
                    jazyk: x.jazyk.clone(),
                    kodek: kodek.and_then(meno_kodeku_zvuku).map(str::to_string),
                    kanaly,
                    komentar: false,
                }
            })
            .collect();
        Some((zvuk, v.aktualne()))
    }

    /// **H408:** výber zvuku pre riadok `FILM_ZVUK`: čo zapísal kontajner bez servera ([`VolbaZvuku::vyber`]); pri
    /// pláne servera a súbore s viacerými stopami (H168 – stopy sú zlúčené do jednej) stopa plánu z voľby.
    fn vyber_zvuku_do_dennika(&self) -> Option<lyra_prud::VyberZvuku> {
        let v = self.volba_zvuku.as_ref()?;
        v.vyber().or_else(|| {
            let vydania = v.vydania();
            (vydania.len() >= 2).then(|| lyra_prud::VyberZvuku {
                druh: lyra_prud::DruhVyberu::Stopa,
                ponuknutych: vydania.len(),
                poradie: v.aktualne(),
                jazyk: v.aktualne().and_then(|i| vydania.get(i)).and_then(|x| x.jazyk.clone()),
                dovod: "plan",
                neotvorenych: 0,
            })
        })
    }

    /// Hlásenia voľby zvuku z kontajnera vo vlákne a (H408) raz za film riadok `FILM_ZVUK vyber=…`.
    fn kolo_volby_zvuku(&self, p: &Prehravanie) {
        if !self.zvuk_ohlaseny.replace(true) {
            let vyber = self.vyber_zvuku_do_dennika();
            println!("{}", riadok_vyberu_zvuku(vyber.as_ref(), self.volba_zvuku.as_deref(), p));
        }
        let Some(v) = &self.volba_zvuku else { return };
        // H168: prepnutie zvukovej stopy kontajnerom vo vlákne (hotové, iný kodek) do denníka
        for r in v.hlasenia() {
            println!("FILM_ZVUK_VOLBA udalost=kontajner {r}");
        }
        if !self.bez_planu_zvuku() {
            return;
        }
        // H408: prepnutie vydania HLS sa nepodarilo (zoznam sa neotvoril, iný kodek) – OSD označí vydanie, ktoré hrá
        let (neuspech, znova) = (v.neuspech(), v.znova());
        if (neuspech.is_some() || znova.is_some())
            && let Some(a) = v.aktualne()
        {
            println!("FILM_ZVUK_VOLBA udalost=ostava vydanie={}/{}", a + 1, v.vydania().len());
            if let Some(s) = self.osd.borrow_mut().as_mut() {
                s.zvuk = Some(a as u32);
                s.osd.nastav_zvuk(s.zvuk);
            }
        }
        // H451: výsledok prepnutia do denníka a čiernej skrinky; neúspech povie OSD jednou vetou (hrá pôvodný)
        let Some((od, z, na)) = self.prepnutie_zvuku.get() else { return };
        let vysledok = if neuspech == Some(na) {
            "nepodarilo"
        } else if znova == Some(na) {
            "nejde"
        } else if v.aktualne() == Some(na) && v.prebieha().is_none() {
            "hotovo"
        } else if v.prebieha().is_some_and(|x| x != na) {
            "nahradene"
        } else if v.prebieha().is_none() && v.ciel() != Some(na) {
            // späť na hrajúce počas otvárania (H114 `Zrus`)
            "zrusene"
        } else {
            return;
        };
        self.prepnutie_zvuku.set(None);
        let vydania = v.vydania();
        let kodek =
            (vysledok == "hotovo").then(|| self.stopa_zvuku.borrow().as_ref().map(|s| s.kodek.clone()));
        let kodek = kodek.map(|k| k.or_else(|| p.info().zvuk.as_ref().map(|z| z.kodek.clone())));
        let kanaly = (vysledok == "hotovo")
            .then(|| self.stopa_zvuku.borrow().as_ref().and_then(|s| s.zvuk).map(|z| z.kanalov))
            .flatten();
        // dôvod neúspechu (text kontajnera bez adries) – len pri nepodarilo/nejde
        let dovod = v.dovod_neuspechu().filter(|_| matches!(vysledok, "nepodarilo" | "nejde"));
        println!(
            "FILM_ZVUK_PREPNUTIE z={} na={} ms={} vysledok={vysledok} kodek={} kanaly={}{}",
            popis_vydania(&vydania, z),
            popis_vydania(&vydania, Some(na)),
            od.elapsed().as_millis(),
            kodek.flatten().map_or_else(|| "-".to_string(), |k| k.meno().replace(' ', "_")),
            kanaly.map_or_else(|| "-".to_string(), |k| k.to_string()),
            dovod.map(|d| format!(" dovod={}", d.replace(' ', "_"))).unwrap_or_default()
        );
        match vysledok {
            "nepodarilo" | "nejde" => self.hlaska_osd.set(Some("s3.osd.zvuk_neprepnuty")),
            "hotovo" => {
                // skutočný kodek a kanály hrajúceho vydania do OSD (tlačidlo „Zvuk: … · E-AC-3 5.1“)
                let s = self.stopa_zvuku.borrow().clone();
                let kodek = s.as_ref().map(|s| &s.kodek).or_else(|| p.info().zvuk.as_ref().map(|z| &z.kodek));
                let kanaly =
                    s.as_ref().and_then(|s| s.zvuk).map(|z| u32::from(z.kanalov)).or(vydania[na].kanalov);
                *self.oprava_osd.borrow_mut() =
                    Some((na as u32, kodek.and_then(meno_kodeku_zvuku).map(str::to_string), kanaly));
            }
            _ => {}
        }
    }

    /// **H451 – výmena dekodéra pre zvukové vydanie HLS s iným kodekom** (vlastník 25. 12.: „čeština AAC“ →
    /// „čeština E-AC-3“ sa neprepla – kontajner hlásil „iný kodek“ a prepnutie zahodil). Kontajner nové vydanie
    /// otvorí a požiada o dekodér ([`VolbaZvuku::treba_dekoder`]); jadro vymení dekodér
    /// (`Prehravanie::vymen_zvuk_s` – výstup zvuku sa nemení, E-AC-3 sa dekóduje a zmieša do doterajšieho výstupu)
    /// a pakety zvuku zahadzuje, kým kontajner nevyhodí starý zvuk z fronty a nepovie „hotovo“ – potom ich znova
    /// prijíma. Prepnutie, ktoré neprejde (zlyhanie, iná žiadosť, posun), vráti doterajší dekodér.
    fn kolo_dekodera_hls(&self, p: &mut Prehravanie) {
        let Some(v) = &self.volba_zvuku else { return };
        let cakajuca = self.vymena_hls.borrow().clone();
        if let Some(x) = cakajuca {
            if v.aktualne() == Some(x.i) && v.prebieha() != Some(x.i) {
                p.prijimaj_zvuk();
                println!(
                    "FILM_ZVUK_VOLBA udalost=dekoder_hotovo vydanie={}/{} kodek={}",
                    x.i + 1,
                    v.vydania().len(),
                    x.nova.kodek.meno().replace(' ', "_")
                );
                *self.stopa_zvuku.borrow_mut() = Some(x.nova);
                *self.vymena_hls.borrow_mut() = None;
            } else if v.prebieha() != Some(x.i) {
                let r = p.vymen_zvuk_s(&x.stara, true);
                p.prijimaj_zvuk();
                println!(
                    "FILM_ZVUK_VOLBA udalost=dekoder_spat vydanie={}/{} ok={}",
                    x.i + 1,
                    v.vydania().len(),
                    if r.is_ok() { "ano" } else { "nie" }
                );
                *self.vymena_hls.borrow_mut() = None;
            }
        }
        let Some((i, nova)) = v.treba_dekoder() else { return };
        let stara = self
            .stopa_zvuku
            .borrow()
            .clone()
            .or_else(|| p.info().zvuk.as_ref().and_then(|z| p.stopy().get(z.stopa).cloned()));
        let r = match &stara {
            Some(_) => p.vymen_zvuk_s(&nova, true),
            None => Err("bez_zvuku".to_string()),
        };
        println!(
            "FILM_ZVUK_VOLBA udalost=dekoder vydanie={}/{} kodek={} kanaly={} ok={}{}",
            i + 1,
            v.vydania().len(),
            nova.kodek.meno().replace(' ', "_"),
            nova.zvuk.map_or(0, |z| z.kanalov),
            if r.is_ok() { "ano" } else { "nie" },
            r.as_ref().err().map(|e| format!(" dovod={}", e.replace(' ', "_"))).unwrap_or_default()
        );
        if let (Ok(()), Some(stara)) = (&r, stara) {
            *self.vymena_hls.borrow_mut() = Some(VymenaHls { i, stara, nova });
        }
        v.dekoder_vymeneny(i, r);
    }

    /// **H408:** film bez servera cez HLS so samostatnými zvukovými vydaniami – vydanie `i` prepne kontajner sám
    /// (H80: nový zvukový zoznam od polohy prehrávania, obraz sa nezastaví, bez posunu). Výsledok príde v hláseniach
    /// voľby (`FILM_ZVUK_VOLBA udalost=kontajner …`); neúspech vráti značku v OSD ([`FilmS3::kolo_volby_zvuku`]).
    fn prepni_vydanie_hls(&self, v: &VolbaZvuku, i: usize) -> bool {
        let vydania = v.vydania();
        if i >= vydania.len() {
            println!("FILM_ZVUK_VOLBA udalost=nie_je vydanie={} vydani={}", i + 1, vydania.len());
            return false;
        }
        if v.ciel() == Some(i) {
            return true;
        }
        println!(
            "FILM_ZVUK_VOLBA udalost=prepni_vydanie vydanie={}/{} jazyk={}",
            i + 1,
            vydania.len(),
            vydania[i].jazyk.as_deref().unwrap_or("-")
        );
        // H451: predošlé prepnutie, ktoré ešte nedobehlo, nahradí toto (riadok `vysledok=nahradene`)
        if let Some((od, z, na)) = self.prepnutie_zvuku.take() {
            println!(
                "FILM_ZVUK_PREPNUTIE z={} na={} ms={} vysledok=nahradene kodek=-",
                popis_vydania(&vydania, z),
                popis_vydania(&vydania, Some(na)),
                od.elapsed().as_millis()
            );
        }
        self.prepnutie_zvuku.set(Some((Instant::now(), v.aktualne(), i)));
        v.prepni(i)
    }

    /// **H168 (vlastník 9. 12., bod 13 – zmena zvuku CZ → FR počas filmu MKV nič neurobila; bod 27 – zmena zvuku
    /// s čiernou obrazovkou):** zvuk `prud` (index prúdu servera) priameho prúdu prepne prehrávač sám – súbor má
    /// všetky zvukové stopy, nová podpísaná adresa od servera (predtým `S3_ADRESA` po novom pláne) zvuk nemenila.
    /// Stopa sa vyberie v kontajneri (`JedenZvuk`, ako zvuk stanice IPTV – H80) a film sa posunie na tú istú polohu:
    /// jadro aj fronta vlákna majú zvuk starej stopy dopredu (pri filme stovky MiB, rezerva `JedenZvuk` 2 MiB) –
    /// po posune ide od polohy už len nová stopa; obraz stojí ako pri pretáčaní (kópia snímky H148, bez čiernej),
    /// bez nového procesu a bez nového plánu (server by mohol prejsť na prekladanie HLS s iným režimom obrazovky).
    /// `false` = prehrávač stopu neprepol (HLS, stopa nie je v kontajneri, iný kodek či parametre, ktoré jadro
    /// nevie vymeniť) – rozhodne hostiteľ (nový prehrávač so stopou, alebo nový plán).
    ///
    /// **H349 (vlastník 21. 12.: Android na X96 pri CZ AC-3 5.1 → SK 2.0 → CZ 5.1 stojí ¼ s, u nás nový prehrávač
    /// 2–4 s):** iný kodek, počet kanálov či konfigurácia – s novinkou `zvuk_bez_restartu`
    /// ([`VolbaZvuku::vymena_dekodera`]) najprv `vymena` (jadro: `Prehravanie::vymen_zvuk` – nový dekodér zvuku, len
    /// keď výstup zvuku ostáva rovnaký), potom žiadosť kontajneru a posun ako pri rovnakom kodeku; riadok
    /// `FILM_ZVUK_VOLBA udalost=prepnute_bez_restartu`.
    /// Zlyhanie výmeny → `udalost=nejde dovod=…` a `false` (hostiteľ: nový prehrávač ako doteraz) – jadro ostáva
    /// nezmenené (výmena sa robí celá alebo vôbec).
    fn prepni_zvuk(
        &self,
        prud: u32,
        h: &HlasenieS3,
        poloha_ms: u64,
        vymena: &mut dyn FnMut(&orchidea_media::Stopa) -> Result<(), String>,
    ) -> bool {
        let Some(v) = &self.volba_zvuku else { return false };
        let stopy = v.stopy_kontajnera();
        let vydanie = if self.bez_planu_zvuku() {
            // H408: bez plánu je `prud` poradie vydania voľby; HLS so samostatnými vydaniami prepne kontajner sám
            if stopy.is_empty() {
                return self.prepni_vydanie_hls(v, prud as usize);
            }
            Some(prud as usize).filter(|&i| i < stopy.len())
        } else {
            lyra_prud::s3::vydanie_pre_prud(&stopy, prud, self.jazyk_zvuku(prud).as_deref())
        };
        let Some(i) = vydanie else {
            println!("FILM_ZVUK_VOLBA udalost=nie_je prud={prud} zvukovych_stop={}", stopy.len());
            return false;
        };
        let aktualne = v.ciel();
        if aktualne == Some(i) {
            return true;
        }
        // kontrola H178 D1: aj tá istá konfigurácia kodeku (AAC LC ↔ HE-AAC, OpusHead) – inak nový dekodér (H349)
        // alebo nový prehrávač
        let rozhodnutie = match aktualne.and_then(|a| stopy.get(a)) {
            Some(a) => rozhodni_vymenu(&a.1, &stopy[i].1, v.vymena_dekodera()),
            None => VymenaZvuku::Netreba,
        };
        if i >= v.vydania().len() {
            return false;
        }
        let udalost = match rozhodnutie {
            VymenaZvuku::Netreba => "prepni",
            VymenaZvuku::Nejde(dovod) => {
                println!("{} dovod={dovod}", riadok_volby_zvuku(&stopy, i, "nejde"));
                return false;
            }
            VymenaZvuku::Dekoder => {
                if let Err(e) = vymena(&stopy[i].1) {
                    println!(
                        "{} dovod=vymena_{}",
                        riadok_volby_zvuku(&stopy, i, "nejde"),
                        e.replace(' ', "_")
                    );
                    return false;
                }
                "prepnute_bez_restartu"
            }
        };
        if !v.prepni(i) {
            // (nenastane – index je overený vyššie) jadro späť na hrajúcu stopu a posun, aby zvuk nemlčal
            if rozhodnutie == VymenaZvuku::Dekoder {
                if let Some(a) = aktualne.and_then(|a| stopy.get(a)) {
                    let _ = vymena(&a.1);
                }
                if let Prikaz::PosunNa(c) = prikaz_posunu_osd(h, poloha_ms) {
                    self.posun_na(c);
                }
            }
            return false;
        }
        println!("{} posun_ms={poloha_ms}", riadok_volby_zvuku(&stopy, i, udalost));
        // H349: po výmene dekodéra kontrola súladu (iné prepnutie kontrolu nahradí, rovnaký kodek ju zruší)
        *self.kontrola_vymeny.borrow_mut() = (rozhodnutie == VymenaZvuku::Dekoder).then(|| {
            let r = riadok_volby_zvuku(&stopy, i, "odchylka");
            (KontrolaVymeny::nova(Instant::now()), r, None)
        });
        if let Prikaz::PosunNa(c) = prikaz_posunu_osd(h, poloha_ms) {
            self.posun_na(c);
        }
        true
    }

    /// **H349:** pri prepnutí riadok `FILM_ZVUK_VOLBA udalost=odchylka_pred … odchylka_ms=` (priemer pts − hodiny od
    /// posledného posunu, skoky hodín), 10 s po prepnutí stopy výmenou dekodéra `udalost=odchylka … odchylka_ms=
    /// skokov=` (priemer v okne 1–10 s, skoky hodín od prepnutia); nad [`ODCHYLKA_NAJVIAC_NS`] doterajší postup – hostiteľovi
    /// `S3_ZMENA … restart=1` (nový prehrávač s tou istou stopou) a `udalost=odchylka_restart`.
    fn kolo_vymeny(&self, p: &Prehravanie) {
        let mut k = self.kontrola_vymeny.borrow_mut();
        let Some((kontrola, riadok, skokov)) = k.as_mut() else { return };
        let st = p.stav(crate::sys::monotonny_ns());
        // prvé kolo po prepnutí (posun ešte nebol) – stav pred prepnutím
        let skokov = *skokov.get_or_insert_with(|| {
            println!(
                "{} odchylka_ms={} skokov={}",
                riadok.replace("udalost=odchylka", "udalost=odchylka_pred"),
                st.synchronizacia.priemerna_odchylka_ns() / 1_000_000,
                st.skokov_hodin
            );
            st.skokov_hodin
        });
        let Some(odchylka) = kontrola.kolo(Instant::now(), &st.synchronizacia, st.pauza) else { return };
        let riadok = std::mem::take(riadok);
        *k = None;
        drop(k);
        let Some(o) = odchylka else {
            println!("{riadok} odchylka_ms=- skokov={} snimok=0", st.skokov_hodin.saturating_sub(skokov));
            return;
        };
        println!("{riadok} odchylka_ms={} skokov={}", o / 1_000_000, st.skokov_hodin.saturating_sub(skokov));
        if o.abs() <= ODCHYLKA_NAJVIAC_NS {
            return;
        }
        println!(
            "{} dovod=nad_{}_ms",
            riadok.replace("udalost=odchylka", "udalost=odchylka_restart"),
            ODCHYLKA_NAJVIAC_NS / 1_000_000
        );
        let poloha = self.hlasenie.borrow().poloha_ms(self.cas.get().unwrap_or(0));
        let osd = self.osd.borrow();
        let (zvuk, titulky, zdroj) = match osd.as_ref() {
            Some(s) => (s.zvuk, s.titulky.clone(), self.zdroj_titulkov(s)),
            None => (None, None, None),
        };
        if zvuk.is_some() {
            println!("{} restart=1", riadok_zmeny_titulkov(poloha, zvuk, titulky.as_deref(), false, zdroj));
        }
    }

    /// **H119:** zberač pretáčania (posun po pokoji) a strážca posunu – v každom kole slučky.
    fn kolo_pretacania(&self, p: &Prehravanie, posunov: u64) {
        for r in self.pretacanie_v(p, posunov, Instant::now()) {
            println!("{r}");
        }
    }

    /// [`FilmS3::kolo_pretacania`] v čase `teraz` (skúšky) – vráti riadky denníka.
    fn pretacanie_v(&self, p: &Prehravanie, posunov: u64, teraz: Instant) -> Vec<String> {
        let mut riadky = Vec::new();
        let st = p.stav(crate::sys::monotonny_ns());
        self.pret.borrow_mut().poloha(st.cas_ns);
        // hodiny po posune bežia – OSD už ukazuje skutočnú polohu
        if st.cas_ns.is_some() {
            self.ciel_posunu.set(None);
        }
        let hotovy = self.pret.borrow_mut().hotovy(teraz);
        if let Some((ciel, stlaceni)) = hotovy {
            riadky.push(riadok_pretacania(ciel, stlaceni, &self.hlasenie.borrow()));
            self.posun_na(ciel);
        }
        // strážca: posun slučky (aj iný ako z OSD) – čaká sa na prvé údaje z prúdu
        let mut straz = self.straz_posunu.borrow_mut();
        if self.posunov_straze.replace(posunov) != posunov {
            if !self.pokus_straze.replace(false) {
                let ciel = self.ciel_posunu.get().or(self.cas.get()).unwrap_or(0);
                straz.posun(ciel, teraz);
            }
            return riadky;
        }
        if !straz.caka() {
            return riadky;
        }
        if st.cas_ns.is_some() || self.udaje_po_posune() {
            // H126: čas od posunu po prvé údaje do denníka (meranie lehoty strážcu)
            riadky.extend(straz.udaje(teraz).map(|u| u.riadok()));
            return riadky;
        }
        let Some(z) = straz.kontrola(teraz) else { return riadky };
        if !z.znova {
            riadky.push(z.riadok("vzdane"));
        } else if self.uloha.hls && !self.uloha.bez_servera {
            // HLS: server prekladá od cieľa len v novej relácii – hostiteľ vypýta plán od cieľa a spustí nový
            // prehrávač (R443); tento čaká, kým ho hostiteľ zastaví. H406: HLS bez servera S3 (film IPTV) – nový plán
            // nikto nedá (čakanie by trvalo do Stop), posun sa skúsi znova v tom istom prúde (vetva nižšie)
            riadky.push(z.riadok("novy_plan"));
            riadky.push(riadok_novej_adresy(self.hlasenie.borrow().poloha_ms(z.ciel_ns)));
        } else {
            riadky.push(z.riadok("posun_znova"));
            self.pokus_straze.set(true);
            self.prikazy.borrow_mut().push_back(Prikaz::PosunNa(z.ciel_ns));
        }
        riadky
    }

    /// Tlačidlá bez OSD → príkazy filmu; H119: pretáčanie (◀ ▶ ⏪ ⏩ …) do zberača tohto filmu – posun po pokoji
    /// s cieľom, ktorý pozná aj strážca posunu (nový plán HLS od cieľa, nie od starej polohy).
    fn prikazy_bez_osd(&self, p: &Prehravanie, tlacidla: Vec<Tlacidlo>) {
        // H222: kláves = používateľ je pri televízore – otázka „Pozeráš ešte?“ nebude
        if !tlacidla.is_empty() {
            self.otazka.set(false);
        }
        let os = CasovaOs::z_info(p.info());
        for tl in tlacidla {
            match crate::ovladac::prikaz_filmu(tl) {
                Some(Prikaz::Posun(krok)) => {
                    self.pret.borrow_mut().stlacenie(krok, Instant::now(), os);
                }
                Some(pr) => self.prikazy.borrow_mut().push_back(pr),
                None => {}
            }
        }
    }

    /// **H126 (nález H125 bod 1):** je tlačidlo opakovaním podržanej ◀ ▶ pri viditeľnom OSD mimo časovej osi (pás
    /// tlačidiel, zoznam stôp)? KLÍČ podržanú ◀ ▶ počas filmu posiela ako ⏪ ⏩ (H119 – IPTV ich ignoruje) a hostiteľ
    /// ich odovzdá ako tlačidlo, ktoré sa od ⏪ ⏩ ovládača nelíši. ⏪ ⏩ toho istého smeru do [`DRZANIE_V_OSD`] po ◀ ▶
    /// (alebo po predošlom zahodenom opakovaní) je preto držanie – `true` = nič (predtým zameranie skočilo na časovú
    /// os a film sa posunul, hoci šípka bola pohybom po tlačidlách). ◀ ▶ na osi a pri skrytom OSD pretáča ďalej.
    fn drzanie_mimo_osi(&self, tl: Tlacidlo, osd: &OsdS3, teraz: Instant) -> bool {
        let smer = match tl {
            Tlacidlo::Vlavo | Tlacidlo::Dozadu => false,
            Tlacidlo::Vpravo | Tlacidlo::Dopredu => true,
            _ => return false,
        };
        if !osd.viditelne() || osd.zameranie().0 == ZonaOsd::Os {
            self.drzanie.set(None);
            return false;
        }
        if matches!(tl, Tlacidlo::Vlavo | Tlacidlo::Vpravo) {
            self.drzanie.set(Some((smer, teraz)));
            return false;
        }
        let drzi = self
            .drzanie
            .get()
            .is_some_and(|(s, t)| s == smer && teraz.saturating_duration_since(t) <= DRZANIE_V_OSD);
        self.drzanie.set(drzi.then_some((smer, teraz)));
        drzi
    }

    /// H119: prišiel od posledného posunu z prúdu aspoň jeden paket obrazu? (Film bez obrazu: áno.)
    fn udaje_po_posune(&self) -> bool {
        self.zasah.borrow().as_ref().is_none_or(|(z, obraz)| obraz.is_empty() || z.poloha(obraz).is_some())
    }

    /// H119: posun na cieľ (ns, os kontajnera) z OSD alebo zo zberača – zberač zabudne sériu, OSD a hlásenie
    /// ukazujú cieľ, kým po posune nebežia hodiny.
    fn posun_na(&self, ciel: i64) {
        self.pret.borrow_mut().posunute(ciel);
        self.ciel_posunu.set(Some(ciel));
        self.cas.set(Some(ciel));
        self.prikazy.borrow_mut().push_back(Prikaz::PosunNa(ciel));
    }

    /// OSD: klávesy, stav prehrávania, prekreslenie zmeneného obdĺžnika na rovine nad videom.
    fn kolo_osd(&self, p: &mut Prehravanie, posunov: u64, kms: &mut Kms) {
        let tlacidla: Vec<Tlacidlo> = self.tlacidla.try_iter().collect();
        // H222: ktorýkoľvek kláves (šípky, OK, pauza, pretáčanie, hlasitosť) – na konci dielu odpočet, nie otázka
        if !tlacidla.is_empty() {
            self.otazka.set(false);
        }
        let mut stav = self.osd.borrow_mut();
        if stav.is_none() && !self.bez_osd.get() && kms.osd_mozne() {
            let tema = orchidea_vzhlad::tema::TEMY[0];
            let vzhlad = Vzhlad {
                tema,
                pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
                jazyk: crate::tv_obrazovka::jazyk_karty(),
            };
            let mut udaje = udaje_osd(&self.uloha);
            // H408: bez plánu servera (film a diel IPTV) – zvuk na výber z kontajnera (vydania HLS, stopy súboru)
            if let Some((zvuk, vybrany)) = self.zvuk_bez_planu(p) {
                udaje.zvuk = zvuk;
                udaje.zvuk_vybrany = vybrany;
                self.zvuk_osd_doplneny.set(true);
            }
            // H222: kláves už pred prvým OSD
            udaje.pozeras_este &= self.otazka.get();
            // kapitoly zo súboru (MKV), ak plán servera nedal svoje (F)
            if udaje.kapitoly.is_empty() {
                let h = self.hlasenie.borrow();
                udaje.kapitoly = self
                    .kapitoly
                    .borrow()
                    .iter()
                    .map(|k| orchidea_tv::s3::KapitolaOsd {
                        od_ms: h.poloha_ms(k.od_ns),
                        nazov: k.nazov.clone(),
                    })
                    .collect();
            }
            // H193: stopy plánu, ktoré prehrávač číta z kontajnera, sa v zozname neopakujú
            let pokryte: Vec<usize> =
                udaje.titulky.iter().filter_map(|t| self.stopa_titulkov(p, Some(&t.id))).collect();
            stopy_kontajnera_navyse(p.stopy(), &pokryte, &mut udaje.titulky);
            // H450: titulky z vydaní HLS (film IPTV) a predvolené – len keď plán nič nevybral
            self.titulky_hls_do_udajov(p, &mut udaje);
            let zvuk = udaje.zvuk_vybrany.and_then(|i| udaje.zvuk.get(i)).and_then(|z| z.prud);
            let titulky = udaje.titulky_vybrane.and_then(|i| udaje.titulky.get(i)).map(|t| t.id.clone());
            // H208: OSD a titulky v ploche s okrajmi TV, ktoré platia v Domove (premenná od procesu TV)
            let st = crate::nastavenia_tv::stupnica_prehravaca();
            let osd = OsdS3::z_udajov(st, udaje);
            let mut tit = TitulkyS3::nove(st);
            let velkost = VelkostTitulkov::VSETKY[usize::from(self.uloha.velkost_titulkov.min(2))];
            tit.udalost(UdalostTitulkov::Velkost(velkost));
            *stav = Some(StavOsd {
                osd,
                vzhlad,
                zapnute: false,
                zvuk,
                titulky,
                tit,
                tit_viditelne: false,
                tit_nacitane: false,
                tit_cas: None,
                tit_zmena: None,
                pgs_index: None,
                // H84: pamäť roviny hneď na začiatku filmu (prvé kolo), nie až pri prvom OSD či titulku uprostred
                rovina: Some(RovinaArgb::nova(1.0)),
                neodoslane: None,
                dlh: None,
                dlh_od: None,
                zobrazenie_od: None,
            });
            // H193: titulky úlohy hneď od začiatku – vložené zo súboru; vloženú stopu bez dekodéra priameho prúdu
            // vypýta od servera (HLS: hostiteľ ich rieši ako doteraz – súbor servera alebo vpálenie v pláne)
            if let Some(s) = stav.as_mut() {
                let id = s.titulky.clone();
                let zdroj = self.zvol_titulky(p, s, id, "start");
                // H223: HLS – vložená textová stopa so súborom servera: hostiteľ ju sťahuje len na žiadosť (záloha,
                // keď ju prehrávač zo súboru čítať nemôže)
                let u =
                    s.titulky.as_deref().and_then(|t| self.uloha.popis.titulky.iter().find(|x| x.id == t));
                if (!self.uloha.hls || u.is_some_and(|u| u.subor_servera))
                    && zdroj == Some("server")
                    && s.titulky.as_deref().is_some_and(|t| t.starts_with("emb_"))
                {
                    println!(
                        "{}",
                        riadok_zmeny_titulkov(
                            self.uloha.pokracovat_ms.unwrap_or(0),
                            s.zvuk,
                            s.titulky.as_deref(),
                            false,
                            zdroj
                        )
                    );
                }
            }
        }
        self.prijmi_subory_titulkov(stav.as_mut());
        let Some(s) = stav.as_mut() else {
            // bez OSD: tlačidlá → príkazy filmu
            self.prikazy_bez_osd(p, tlacidla);
            return;
        };
        // H449: zvuk vydania HLS sa rozbehol až po vzniku OSD – doplniť zoznam zvuku (inak by tlačidlo chýbalo celý film)
        if !self.zvuk_osd_doplneny.get()
            && let Some((zvuk, vybrany)) = self.zvuk_bez_planu(p)
        {
            self.zvuk_osd_doplneny.set(true);
            let prud = vybrany.and_then(|i| zvuk.get(i)).and_then(|z| z.prud);
            let n = zvuk.len();
            if s.osd.dopln_zvuk(zvuk, vybrany) {
                s.zvuk = prud;
                println!("FILM_OSD zvuk={n} doplnene=ano (H449)");
            }
        }
        // H450: titulky HLS – doplniť do OSD a predvolené zvoliť, keď je jazyk zvuku známy
        self.kolo_titulkov_hls(p, s);
        if !self.otazka.get() {
            s.osd.klaves_pouzivatela();
        }
        let otazka_pred = s.osd.odpocet() == Some(OdpocetOsd::Otazka);
        let (mut zmena, pauza) = self.klavesy_osd(p, posunov, s, tlacidla, Instant::now());
        // H451: skutočný druh hrajúceho vydania a hláška o neúspešnom prepnutí zvuku
        if let Some((prud, kodek, kanaly)) = self.oprava_osd.borrow_mut().take()
            && let Some(o) = s.osd.oprav_zvuk(Some(prud), kodek, kanaly)
        {
            zjednot(&mut zmena, o);
        }
        if let Some(kl) = self.hlaska_osd.take()
            && let Some(o) = s.osd.ukaz_hlasku(kl)
        {
            zjednot(&mut zmena, o);
        }
        // H222: otázka na obrazovke (do denníka) – ďalší diel sám nepôjde, kým nepríde OK; Späť = Skončiť
        if !otazka_pred && s.osd.odpocet() == Some(OdpocetOsd::Otazka) {
            println!("FILM_OSD otazka=pozeras_este dielov_bez_klavesu={}", orchidea_tv::s3::DIELOV_DO_OTAZKY);
        }
        if Self::kresli_a_posli(s, pauza, zmena, kms) {
            *stav = None;
            self.bez_osd.set(true);
        }
    }

    /// Súbory titulkov od hostiteľa: drží sa posledný (hostiteľ posiela len vybranú stopu). **H193:** súbor čakanej
    /// stopy prišiel – hlásenie „pripravujú sa“ preč, do denníka čas od voľby.
    fn prijmi_subory_titulkov(&self, stav: Option<&mut StavOsd>) {
        let Some(n) = self.subory_titulkov.try_iter().last() else { return };
        if let Some(s) = stav {
            s.tit_nacitane = false;
            if s.titulky.as_deref() == Some(n.id.as_str())
                && let Some(t0) = self.cakanie_suboru.take()
            {
                println!(
                    "FILM_TITULKY_VOLBA udalost=subor_od_servera zdroj=server po_ms={}",
                    t0.elapsed().as_millis()
                );
            }
        }
        *self.subor_titulkov.borrow_mut() = Some(n);
    }

    /// Klávesy a stav prehrávania pre OSD a titulky (bez kreslenia) v čase `teraz` – vráti zmenený výrez roviny a či
    /// je pauza.
    fn klavesy_osd(
        &self,
        p: &mut Prehravanie,
        posunov: u64,
        s: &mut StavOsd,
        tlacidla: Vec<Tlacidlo>,
        teraz: Instant,
    ) -> (Option<(u32, u32, u32, u32)>, bool) {
        let t = crate::sys::monotonny_ns();
        let st = p.stav(t);
        let h = self.hlasenie.borrow();
        // H119: po posune, kým hodiny nebežia, je poloha cieľ posunu (nie stará poloha pred ním)
        let cas_ns = self.ciel_posunu.get().or(st.cas_ns).or(self.cas.get());
        let poloha_ms = cas_ns.map_or(0, |c| h.poloha_ms(c));
        // vnútorná stopa: pakety prečítané kontajnerom → segmenty PGS alebo udalosti textu (H193)
        self.pakety_vnutornych(p, posunov, s, poloha_ms, &h);
        // dĺžka z úlohy; bez nej (VOD bez servera S3, F) z kontajnera – pri HLS bez posunu prúdu
        let dlzka_ms = self.uloha.dlzka_ms.or_else(|| {
            p.info()
                .trvanie_ns
                .filter(|d| *d > 0)
                .map(|d| (d / 1_000_000) as u64 + self.uloha.posun_prudu_ms.unwrap_or(0))
        });
        let dlzka_ms = dlzka_ms.unwrap_or(0);
        let mut zmena: Option<(u32, u32, u32, u32)> = None;
        // H194 (vlastník 10. 12. 17:35, 17:50): rozlíšenie hrajúceho videa v OSD („1080p“) – podľa rozmeru zo
        // skutočného prúdu (kontajner, SPS); prekreslí sa len pri zmene
        let rozmer = p.info().video.as_ref().and_then(|v| v.parametre.as_ref()).map(|v| (v.sirka, v.vyska));
        if let Some(r) = s.osd.nastav_obraz(rozmer) {
            zjednot(&mut zmena, r);
        }
        let mut udalosti = vec![
            UdalostOsd::Stav { poloha_ms, dlzka_ms, pauza: st.pauza },
            UdalostOsd::Cas((t / 1_000_000).max(0) as u64),
        ];
        let os = CasovaOs::z_info(p.info());
        // H126 (nález H125 bod 3): zberač po pokoji posunul ešte pred klávesmi tohto kola (`pretacanie_v`) – cieľ
        // z osi OSD preč hneď, nie až po klávesoch: OK by inak na osi poslal druhý posun na ten istý cieľ a po pauze
        // by Prehrať nešlo
        self.ciel_osd_po_pretacani(s, &mut zmena);
        for tl in tlacidla {
            // H126: ◀ ▶ ⏪ ⏩ závisia od zamerania OSD – skoršie udalosti (stav, čas, skoršie klávesy dávky) najprv
            if matches!(tl, Tlacidlo::Vlavo | Tlacidlo::Vpravo | Tlacidlo::Dozadu | Tlacidlo::Dopredu) {
                for u in udalosti.drain(..) {
                    self.odozva_osd(p, s, u, &h, poloha_ms, &mut zmena);
                }
            }
            // H126: podržaná ◀ ▶ na páse tlačidiel alebo v zozname nepretáča
            if self.drzanie_mimo_osi(tl, &s.osd, teraz) {
                continue;
            }
            // H119: pretáčanie do zberača (film hrá ďalej); OSD ukáže časovú os so zameraním a zbieraný cieľ
            if let Some(krok) = krok_pretacania(tl, &s.osd) {
                // udalosti pred klávesom najprv (stav, čas, skoršie klávesy), aby zameranie sedelo
                for u in udalosti.drain(..) {
                    self.odozva_osd(p, s, u, &h, poloha_ms, &mut zmena);
                }
                let ciel = self.pret.borrow_mut().stlacenie(krok, teraz, os);
                if let Some(r) = ciel.and_then(|c| s.osd.pretacanie(Some(h.poloha_ms(c)))) {
                    zjednot(&mut zmena, r);
                }
                continue;
            }
            // H119: OK (Prehrať/Pauza) počas zbierania = posun hneď na cieľ a po pauze aj Prehrať (vlastník 8. 12.:
            // pauza, posun, OK → čierna); Späť zbieranie zruší (ako výber na osi v OSD)
            let na_osi = !s.osd.viditelne() || s.osd.zameranie().0 == ZonaOsd::Os;
            if self.pret.borrow().ciel().is_some()
                && (matches!(tl, Tlacidlo::PrehrajPauza | Tlacidlo::Prehraj)
                    || na_osi && matches!(tl, Tlacidlo::Ok | Tlacidlo::Spat))
            {
                for u in udalosti.drain(..) {
                    self.odozva_osd(p, s, u, &h, poloha_ms, &mut zmena);
                }
                // zozbieraný cieľ sa vezme vždy – pri Späť bez posunu (zrušené)
                let hned = self.pret.borrow_mut().hned();
                if let Some((ciel, stlaceni)) = hned.filter(|_| tl != Tlacidlo::Spat) {
                    println!("{}", riadok_pretacania(ciel, stlaceni, &h));
                    self.posun_na(ciel);
                    if st.pauza {
                        self.prikazy.borrow_mut().push_back(Prikaz::Pokracuj);
                    }
                }
                continue;
            }
            // H215: Stop a Domov zrušia odpočet ďalšieho dielu (film končí)
            if matches!(tl, Tlacidlo::Stop | Tlacidlo::Domov) {
                s.osd.zrus_odpocet();
            }
            match (kluc_osd(tl), udalost_tlacidla(tl)) {
                (Some(k), _) => udalosti.push(UdalostOsd::Kluc(k)),
                // H421: zvuk, Titulky, Info, žlté – okno Zvuk a titulky (panel) v OSD
                (None, Some(u)) => udalosti.push(u),
                (None, None) => self.prikazy.borrow_mut().extend(crate::ovladac::prikaz_filmu(tl)),
            }
        }
        for u in udalosti {
            self.odozva_osd(p, s, u, &h, poloha_ms, &mut zmena);
        }
        // H119: zozbierané pretáčanie sa posunulo alebo zrušilo – cieľ z osi OSD preč
        self.ciel_osd_po_pretacani(s, &mut zmena);
        drop(h);
        self.kolo_titulkov(s, poloha_ms, &mut zmena);
        (zmena, st.pauza)
    }

    /// H119: zberač pretáčania nemá cieľ (posunul sa alebo zrušil) – cieľ z osi OSD preč (bod a bublina s časom).
    fn ciel_osd_po_pretacani(&self, s: &mut StavOsd, zmena: &mut Option<(u32, u32, u32, u32)>) {
        if self.pret.borrow().ciel().is_none()
            && s.osd.ciel_ms().is_some()
            && let Some(r) = s.osd.pretacanie(None)
        {
            zjednot(zmena, r);
        }
    }

    /// Zvuk zvolený v OSD. H168: priamy prúd – stopu prepne prehrávač sám (hostiteľ nový plán nežiada), inak
    /// hostiteľ. H193: titulky k novému zvuku hneď (ručná voľba titulkov platí len do ďalšej zmeny zvuku) – pri
    /// inteligentnom výbere titulkov v nastaveniach (predvolený).
    /// **H199 (kontrola H197 D3):** len keď sa zvuk naozaj zmenil – OSD pošle `PrikazOsd::Zvuk` pri každom OK
    /// v zozname zvuku; OK na tej istej stope (napr. pozrieť druh zvuku) nemení titulky zvolené ručne, prehrávač
    /// stopu neprepína a hostiteľ nový plán nežiada. `Some(riadok S3_ZMENA)`, `None` = zvuk bez zmeny.
    fn zmena_zvuku(
        &self,
        p: &mut Prehravanie,
        s: &mut StavOsd,
        z: Option<u32>,
        h: &HlasenieS3,
        poloha_ms: u64,
    ) -> Option<String> {
        if z == s.zvuk {
            return None;
        }
        let v_prehravaci = z.is_some_and(|z| self.prepni_zvuk(z, h, poloha_ms, &mut |s| p.vymen_zvuk(s)));
        // H408: bez plánu servera (film a diel IPTV) nový prehrávač s vybranou stopou nikto nespustí – hostiteľ plán
        // stôp nemá. Čo prehrávač sám neprepol (iný výstup zvuku, stopa nie je), ostáva: OSD späť na zvuk, ktorý hrá.
        if !v_prehravaci && self.bez_planu_zvuku() {
            println!("FILM_ZVUK_VOLBA udalost=ostava dovod=prehravac_neprepol");
            s.osd.nastav_zvuk(s.zvuk);
            return None;
        }
        s.zvuk = z;
        if self.uloha.inteligentne_titulky {
            self.titulky_po_zmene_zvuku(p, s);
        }
        Some(riadok_zmeny_titulkov(
            poloha_ms,
            s.zvuk,
            s.titulky.as_deref(),
            v_prehravaci,
            self.zdroj_titulkov(s),
        ))
    }

    /// Udalosť pre OSD a jej odozva: prekreslenie a príkaz prehrávaču.
    fn odozva_osd(
        &self,
        p: &mut Prehravanie,
        s: &mut StavOsd,
        u: UdalostOsd,
        h: &HlasenieS3,
        poloha_ms: u64,
        zmena: &mut Option<(u32, u32, u32, u32)>,
    ) {
        // H194 (vlastník 10. 12. 17:52 na 02: „spodná časť sa ukáže až po 2× šípka dole“): každý kláves OSD do
        // denníka – zameranie pred ním a po ňom (`FILM_OSD kluc=dole pred=skryte po=tlacidla:prehratpauza`)
        // H421: aj tlačidlá okna Zvuk a titulky (`kluc=zvukatitulky`, `dalsizvuk`, `titulky`, `info`)
        let kluc = match &u {
            UdalostOsd::Kluc(k) => Some((format!("{k:?}").to_lowercase(), popis_zamerania(&s.osd))),
            UdalostOsd::Stav { .. } | UdalostOsd::Cas(_) => None,
            u => Some((format!("{u:?}").to_lowercase(), popis_zamerania(&s.osd))),
        };
        let o = s.osd.udalost(u);
        if let Some(r) = o.prekresli {
            zjednot(zmena, r);
        }
        if let Some((k, pred)) = kluc {
            println!("FILM_OSD kluc={k} pred={pred} po={}", popis_zamerania(&s.osd));
            if pred == "skryte" && s.osd.viditelne() {
                s.zobrazenie_od = Some(Instant::now());
            }
        }
        {
            match o.prikaz {
                None => {}
                Some(PrikazOsd::PauzaPrepni) => {
                    self.prikazy.borrow_mut().push_back(Prikaz::PauzaAleboPokracuj)
                }
                Some(PrikazOsd::Posun(ms)) => {
                    // H105: presný cieľ hneď; H119: zozbierané pretáčanie preč, OSD ukazuje cieľ
                    if let Prikaz::PosunNa(c) = prikaz_posunu_osd(h, ms) {
                        self.posun_na(c);
                    }
                }
                Some(PrikazOsd::Zvuk(z)) => {
                    if let Some(r) = self.zmena_zvuku(p, s, z, h, poloha_ms) {
                        println!("{r}");
                    }
                }
                Some(PrikazOsd::Titulky(id)) => {
                    // H450: človek zvolil sám – automatika titulkov HLS ich už nemení
                    self.titulky_hls_rozhodnute.set(true);
                    // staré titulky preč hneď; nové ukáže vnútorná stopa kontajnera alebo súbor od hostiteľa
                    let zdroj = self.zvol_titulky(p, s, id, "volba");
                    println!(
                        "{}",
                        riadok_zmeny_titulkov(poloha_ms, s.zvuk, s.titulky.as_deref(), false, zdroj)
                    );
                }
                Some(PrikazOsd::DalsiDiel) => {
                    println!("{RIADOK_DALSI}");
                    self.prikazy.borrow_mut().push_back(Prikaz::Stop);
                }
                Some(PrikazOsd::Koniec) => self.prikazy.borrow_mut().push_back(Prikaz::Stop),
            }
        }
    }

    /// Kreslenie zmeny do roviny OSD a odoslanie do KMS (H84, H87). `true` = karta rovinu nad videom nemá – ďalej
    /// bez OSD.
    fn kresli_a_posli(
        s: &mut StavOsd,
        pauza: bool,
        zmena: Option<(u32, u32, u32, u32)>,
        kms: &mut Kms,
    ) -> bool {
        // H84 – kreslenie len pri zmene a len zmenený výrez do trvalej roviny (bez novej pamäte v slučke); pamäť roviny
        // ostáva zhodná s obrazom aj pri vypnutej rovine. Nová rovina je celá priehľadná – to zodpovedá obrazu bez OSD
        // a titulkov, preto ani na začiatku netreba kresliť celú, len zmenu.
        let viditelna = s.osd.viditelne() || s.tit_viditelne;
        if s.rovina.is_none() && viditelna {
            s.rovina = Some(RovinaArgb::nova(1.0));
        }
        // H87: veľká zmena (otvorenie zoznamu stôp, prvé zobrazenie OSD) po pásoch – najviac `ROZPOCET_KOLA` za kolo,
        // zvyšok v ďalších kolách (slučka medzitým obslúži snímky a obnovenie displeja); pri pauze nie je čo zmeškať
        // (a kolá chodia len raz za 100 ms) – celá zmena naraz
        s.kresli_zmenu(zmena, if pauza { Duration::MAX } else { ROZPOCET_KOLA });
        // rovina bez OSD aj titulkov sa vypne (číta pamäť stále – chladný systém)
        if !viditelna {
            if s.zapnute {
                if let Err(e) = kms.skry_osd() {
                    println!("FILM_UPOZORNENIE OSD: {e}"); // H51b: film hrá ďalej
                }
                s.zapnute = false;
            }
            return false;
        }
        // H87: kým sa zmena dokresľuje po pásoch, do KMS nejde nič – obrazovka ukazuje celý predošlý stav (nie
        // polovicu panela) a nový ide naraz
        if s.dlh.is_some() {
            return false;
        }
        // do KMS len nakreslený výrez (pri zapnutí aj to, čo sa nakreslilo počas vypnutej roviny)
        let z = match s.neodoslane.take() {
            Some(z) => z,
            None if !s.zapnute => (0, 0, OSD_W, OSD_H),
            None => return false,
        };
        if let Some(rovina) = s.rovina.as_ref() {
            match kms.zobraz_osd(rovina.bajty(), OSD_W, OSD_H, z) {
                Ok(()) => {
                    s.zapnute = true;
                    // H194: od klávesu po odoslanie celého panela do KMS (pásy H87 a dĺžka kola slučky)
                    if let Some(t) = s.zobrazenie_od.take() {
                        println!("FILM_OSD zobrazene po_ms={}", t.elapsed().as_millis());
                    }
                }
                Err(e) => {
                    // karta rovinu nad videom nemá: ďalej bez OSD
                    println!("FILM_UPOZORNENIE OSD: {e}"); // H51b: film hrá ďalej
                    return true;
                }
            }
        }
        false
    }

    /// **H193:** index stopy titulkov pre jadro (`Prehravanie::stopy`) zo zvoleného id, ak ju prehrávač číta
    /// z kontajnera sám: `kontajner:<index jadra>` (stopa navyše) alebo pri priamom prúde vložená stopa servera
    /// `emb_<súbor>_<index>` – index prúdu servera je poradie stopy v súbore (ako zvuk, H168) a jazyk stopy súboru
    /// musí sedieť s jazykom plánu (ak ho majú oba); inak jediná čitateľná stopa v jazyku plánu. HLS (server
    /// prekladá, súbor prehrávač nemá) = `None` – titulky dodá server ako doteraz.
    fn stopa_titulkov(&self, p: &Prehravanie, id: Option<&str>) -> Option<usize> {
        let id = id?;
        let stopy = p.stopy();
        let citatelna = |i: usize| {
            stopy.get(i).is_some_and(|s| {
                s.druh == orchidea_media::DruhStopy::Titulky && citatelne_z_kontajnera(&s.kodek)
            })
        };
        if let Some(i) = index_kontajnera(Some(id)) {
            return citatelna(i).then_some(i);
        }
        if self.uloha.hls {
            return None;
        }
        let n = index_prudu_vlozenych(id)?;
        let zvukove: Vec<usize> = self
            .volba_zvuku
            .as_ref()
            .map(|v| v.stopy_kontajnera().into_iter().map(|(i, _)| i).collect())
            .unwrap_or_default();
        let planu = jazyk_stopy(
            self.uloha.popis.titulky.iter().find(|t| t.id == id).and_then(|t| t.jazyk.as_deref()),
        );
        let jazyk = |i: usize| jazyk_stopy(stopy[i].jazyk.as_deref());
        let sedi = |i: usize| match (&planu, jazyk(i)) {
            (Some(a), Some(b)) => *a == b,
            _ => true,
        };
        if let Some(i) = index_jadra(n, &zvukove).filter(|&i| i < stopy.len() && sedi(i)) {
            if citatelna(i) {
                return Some(i);
            }
            // H199 (kontrola H197 D1): index sedí na stopu titulkov v jazyku plánu, ktorú prehrávač nevie dekódovať
            // (VobSub, DVB) – titulky od servera (`titulky_zdroj=server`), nie potichu iná textová stopa v tom istom
            // jazyku (vynútené VobSub by sa ukázali ako plné SubRip); náhrada podľa jazyka len pri nesúlade indexov
            if stopy.get(i).is_some_and(|s| s.druh == orchidea_media::DruhStopy::Titulky) {
                return None;
            }
        }
        let planu = planu?;
        let mut rovnake = (0..stopy.len()).filter(|&i| citatelna(i) && jazyk(i).as_ref() == Some(&planu));
        let prva = rovnake.next()?;
        rovnake.next().is_none().then_some(prva)
    }

    /// Vnútorná stopa titulkov kontajnera ([`FilmS3::stopa_titulkov`]): `Prehravanie` odkladá jej pakety (H193:
    /// aj tie, ktoré kontajner prečítal pred voľbou – titulok sa ukáže hneď) a udalosti textu či segmenty PGS sa
    /// zbierajú od prázdneho zoznamu; inak sa odkladanie vypne. `true` = titulky idú zo súboru.
    fn vyber_vnutorne(&self, p: &mut Prehravanie, id: Option<&str>) -> bool {
        // H450: vydanie titulkov HLS – udalosti dodá vlákno sťahovania (prázdny zoznam, plní sa v kole)
        if let Some(t) = &self.titulky_hls {
            let i = index_hls_titulkov(id);
            t.vyber(i);
            if let (Some(_), Some(id)) = (i, id) {
                p.vyber_titulky(None);
                use orchidea_media::titulky::{FormatTitulkov, Titulky};
                let obsah = ObsahTitulkov::Text(Box::new(Titulky::prazdne(FormatTitulkov::WebVtt, None)));
                *self.vnutorne_titulky.borrow_mut() = Some(SuborTitulkov { id: id.to_string(), obsah });
                return true;
            }
        }
        let index = self.stopa_titulkov(p, id);
        let mut v = self.vnutorne_titulky.borrow_mut();
        match (index, id) {
            (Some(i), Some(id)) if p.vyber_titulky(Some(i)) => {
                let st = &p.stopy()[i];
                // hlavička ASS (štýly) z `CodecPrivate` (Matroska `S_TEXT/ASS`)
                let obsah = obsah_podla_kodeku(&st.kodek, &st.konfiguracia);
                *v = Some(SuborTitulkov { id: id.to_string(), obsah });
                true
            }
            _ => {
                p.vyber_titulky(None);
                // H223: HLS – vložená textová stopa z pôvodného súboru (vlákno „lyra-titulky“)
                match (self.stopa_suboru(id), id) {
                    (Some(n), Some(id)) if self.spusti_citanie(n) => {
                        let obsah = match self.kodek_suboru.borrow().as_ref() {
                            Some((k, kodek, konf)) if *k == n => obsah_podla_kodeku(kodek, konf),
                            _ => obsah_podla_kodeku(&orchidea_media::Kodek::TextUtf8, &[]),
                        };
                        *v = Some(SuborTitulkov { id: id.to_string(), obsah });
                        true
                    }
                    _ => {
                        *v = None;
                        false
                    }
                }
            }
        }
    }

    /// **H223:** stopa pôvodného súboru (index prúdu servera) pre titulky `id`: len HLS s adresou súboru
    /// (`S3_SUBOR`), vložená textová stopa, ktorú server dá aj súborom (znak `u` – nevpaľuje ju, záloha je
    /// možná), a jej čítanie ešte nezlyhalo.
    fn stopa_suboru(&self, id: Option<&str>) -> Option<usize> {
        let id = id?;
        if !self.uloha.hls || self.uloha.adresa_suboru.is_none() {
            return None;
        }
        let t = self.uloha.popis.titulky.iter().find(|t| t.id == id)?;
        let n = index_prudu_vlozenych(id).filter(|_| t.subor_servera)?;
        (!self.zlyhane_subory.borrow().contains(&n)).then_some(n)
    }

    /// **H223:** poloha filmu (ms) pre čítanie titulkov zo súboru: hrajúci čas, inak pokračovanie úlohy.
    fn poloha_filmu_ms(&self) -> u64 {
        match self.cas.get() {
            Some(c) => self.hlasenie.borrow().poloha_ms(c),
            None => self.uloha.pokracovat_ms.or(self.uloha.posun_prudu_ms).unwrap_or(0),
        }
    }

    /// **H223:** spustí čítanie stopy `n` pôvodného súboru (tá istá stopa: len posun – načítané pakety okolo
    /// polohy znova, bez siete). `false` = adresa sa nedá otvoriť (záloha od servera).
    fn spusti_citanie(&self, n: usize) -> bool {
        let poloha = self.poloha_filmu_ms();
        let mut c = self.citanie_suboru.borrow_mut();
        if let Some(c) = c.as_ref().filter(|c| c.stopa() == n) {
            c.posun(poloha);
            return true;
        }
        let Some(a) = self.uloha.adresa_suboru.as_deref() else { return false };
        match OtvaracHttp::novy(a, self.overenie.clone()) {
            Ok(o) => {
                *c = Some(CitanieTitulkov::spusti(Arc::new(o), n, poloha, VolbyTitulkovSuboru::default()));
                true
            }
            // A: chyba rozboru adresy nesie celú adresu (aj podpis alebo kľúč servera) – do denníka len druh chyby
            Err(_) => {
                println!(
                    "FILM_TITULKY_VOLBA udalost=zlyhanie zdroj=subor stopa={} dovod=adresa_neplatna zaloha=server",
                    n + 1
                );
                self.zlyhane_subory.borrow_mut().push(n);
                false
            }
        }
    }

    /// **H223:** správy vlákna „lyra-titulky“ (kolo titulkov): otvorenie (kodek → obsah stopy), pakety → udalosti
    /// textu či segmenty PGS v čase filmu, chyba → záloha od servera. Vláknu poloha a posun.
    fn titulky_zo_suboru(&self, s: &mut StavOsd, poloha_ms: u64, posun: bool) {
        let (n, spravy) = {
            let c = self.citanie_suboru.borrow();
            let Some(c) = c.as_ref() else { return };
            (c.stopa(), c.spravy())
        };
        let zvolena = |s: &StavOsd| {
            s.titulky.as_deref().and_then(index_prudu_vlozenych) == Some(n)
                && self
                    .vnutorne_titulky
                    .borrow()
                    .as_ref()
                    .is_some_and(|v| Some(v.id.as_str()) == s.titulky.as_deref())
        };
        let mut zvolena_teraz = zvolena(s);
        for m in spravy {
            match m {
                SpravaTitulkov::Stopa { kodek, konfiguracia, paketov, po_ms, bajtov } => {
                    println!(
                        "FILM_TITULKY_SUBOR udalost=otvorene stopa={} kodek={} paketov={paketov} po_ms={po_ms} kB={}",
                        n + 1,
                        kodek.meno().split_whitespace().collect::<Vec<_>>().join("_"),
                        bajtov.div_ceil(1024)
                    );
                    // obrazové PGS pri HLS server vpaľuje – zo súboru len text (VobSub, DVB bez dekodéra)
                    if !citatelne_z_kontajnera(&kodek) || kodek == orchidea_media::Kodek::Pgs {
                        return self.zlyhanie_suboru(s, n, "kodek bez dekodéra", poloha_ms, zvolena_teraz);
                    }
                    if zvolena_teraz && let Some(v) = self.vnutorne_titulky.borrow_mut().as_mut() {
                        v.obsah = obsah_podla_kodeku(&kodek, &konfiguracia);
                        s.tit_nacitane = false;
                    }
                    *self.kodek_suboru.borrow_mut() = Some((n, kodek, konfiguracia));
                }
                SpravaTitulkov::Pakety(pk) if zvolena_teraz => {
                    use orchidea_media::titulky::pakety::{koniec_udalosti, udalost_paketu};
                    let mut v = self.vnutorne_titulky.borrow_mut();
                    match v.as_mut().map(|v| &mut v.obsah) {
                        Some(ObsahTitulkov::Pgs(seg)) => {
                            pridaj_pakety_pgs(seg, pk, |ns| (ns.max(0) / 1_000_000) as u64);
                            s.pgs_index = None;
                        }
                        Some(ObsahTitulkov::Text(t)) => {
                            let mut nove = false;
                            for p in pk {
                                let Some(od_ns) = p.pts_ns else { continue };
                                let do_ns = koniec_udalosti(od_ns, p.trvanie_ns);
                                if let Some(u) = udalost_paketu(t.ass.as_ref(), &p.data, od_ns, do_ns) {
                                    nove |= t.vloz(u);
                                }
                            }
                            if nove {
                                t.zahod_skoncene(
                                    (poloha_ms.saturating_sub(PAMAT_TEXTU_MS) as i64)
                                        .saturating_mul(1_000_000),
                                );
                                s.tit_nacitane = false;
                            }
                        }
                        None => {}
                    }
                }
                // nezvolená stopa: pakety sa pošlú znova pri opätovnej voľbe (posun)
                SpravaTitulkov::Pakety(_) => {}
                SpravaTitulkov::Chyba(d) => return self.zlyhanie_suboru(s, n, &d, poloha_ms, zvolena_teraz),
            }
            zvolena_teraz = zvolena(s);
        }
        if zvolena_teraz && let Some(c) = self.citanie_suboru.borrow().as_ref() {
            if posun { c.posun(poloha_ms) } else { c.poloha(poloha_ms) }
        }
    }

    /// **H223:** čítanie stopy `n` pôvodného súboru zlyhalo – do denníka prečo; zvolená stopa → súbor od servera
    /// (`S3_ZMENA … titulky_zdroj=server`, hostiteľ ho stiahne), ďalšie voľby tej stopy rovno od servera.
    fn zlyhanie_suboru(&self, s: &mut StavOsd, n: usize, dovod: &str, poloha_ms: u64, zvolena: bool) {
        println!(
            "FILM_TITULKY_VOLBA udalost=zlyhanie zdroj=subor stopa={} dovod={} zaloha=server",
            n + 1,
            dovod_do_riadku(dovod)
        );
        *self.citanie_suboru.borrow_mut() = None;
        self.zlyhane_subory.borrow_mut().push(n);
        if !zvolena {
            return;
        }
        *self.vnutorne_titulky.borrow_mut() = None;
        s.tit_nacitane = false;
        let mame = self
            .subor_titulkov
            .borrow()
            .as_ref()
            .is_some_and(|x| s.titulky.as_deref() == Some(x.id.as_str()));
        self.cakanie_suboru.set((!mame).then(Instant::now));
        self.prvy_titulok.set(Some((Instant::now(), "server")));
        println!("{}", riadok_zmeny_titulkov(poloha_ms, s.zvuk, s.titulky.as_deref(), false, Some("server")));
    }

    /// **H193:** pakety vnútornej stopy z jadra → segmenty PGS (po posune od nových paketov) alebo udalosti textu
    /// (zoradené, bez dvojitých po posune; staršie ako [`PAMAT_TEXTU_MS`] pred polohou preč). Nové udalosti textu =
    /// titulky na rovine sa obnovia (len zmenený výrez – kreslenie len pri zmene).
    fn pakety_vnutornych(
        &self,
        p: &mut Prehravanie,
        posunov: u64,
        s: &mut StavOsd,
        poloha_ms: u64,
        h: &HlasenieS3,
    ) {
        use orchidea_media::titulky::pakety::{koniec_udalosti, udalost_paketu};
        let posun = self.posunov_titulkov.replace(posunov) != posunov;
        // H223: HLS – pakety z pôvodného súboru (vlákno „lyra-titulky“), čas filmu
        self.titulky_zo_suboru(s, poloha_ms, posun);
        // H450: udalosti z vydania titulkov HLS (vlákno „lyra-tit-hls“), čas osi kontajnera → čas filmu
        self.titulky_z_hls(s, poloha_ms, h);
        let mut v = self.vnutorne_titulky.borrow_mut();
        match v.as_mut().map(|v| &mut v.obsah) {
            Some(ObsahTitulkov::Pgs(seg)) => {
                if posun {
                    seg.clear();
                    s.pgs_index = None;
                }
                pridaj_pakety_pgs(seg, p.pakety_titulkov(), |ns| h.poloha_ms(ns));
                // pamäť: segmenty staršie ako 2 min pred polohou preč
                if seg.len() > 4000 {
                    seg.retain(|x| x.pts_ms + 120_000 >= poloha_ms);
                    s.pgs_index = None;
                }
            }
            Some(ObsahTitulkov::Text(t)) => {
                let mut nove = false;
                for pk in p.pakety_titulkov() {
                    let Some(pts) = pk.pts_ns else { continue };
                    // čas filmu (ms osi S3) – ako poloha, ktorú dostávajú titulky
                    let od_ns = (h.poloha_ms(pts) as i64).saturating_mul(1_000_000);
                    let do_ns = koniec_udalosti(od_ns, pk.trvanie_ns);
                    if let Some(u) = udalost_paketu(t.ass.as_ref(), &pk.data, od_ns, do_ns) {
                        nove |= t.vloz(u);
                    }
                }
                if nove {
                    t.zahod_skoncene(
                        (poloha_ms.saturating_sub(PAMAT_TEXTU_MS) as i64).saturating_mul(1_000_000),
                    );
                    s.tit_nacitane = false;
                }
            }
            None => {}
        }
    }

    /// **H193:** odkiaľ idú zvolené titulky: `subor` (kontajner), `server` (súbor od hostiteľa), `None` = vypnuté.
    fn zdroj_titulkov(&self, s: &StavOsd) -> Option<&'static str> {
        let id = s.titulky.as_deref()?;
        Some(if self.vnutorne_titulky.borrow().as_ref().is_some_and(|v| v.id == id) {
            "subor"
        } else {
            "server"
        })
    }

    /// **H193:** zvolí titulky `id` (OSD, automatika, štart): vnútorná stopa kontajnera, inak súbor od hostiteľa
    /// (čaká sa s hlásením „Titulky sa pripravujú…“, voľba ostáva). Riadok `FILM_TITULKY_VOLBA udalost=…
    /// zdroj=subor|server`; čas do prvého titulku ohlási `udalost=prvy_titulok`. Vráti zdroj pre hostiteľa.
    fn zvol_titulky(
        &self,
        p: &mut Prehravanie,
        s: &mut StavOsd,
        id: Option<String>,
        udalost: &str,
    ) -> Option<&'static str> {
        s.titulky = id;
        // staré titulky preč hneď
        s.tit_nacitane = false;
        s.pgs_index = None;
        self.vyber_vnutorne(p, s.titulky.as_deref());
        let zdroj = self.zdroj_titulkov(s);
        let mame_subor = self
            .subor_titulkov
            .borrow()
            .as_ref()
            .is_some_and(|n| s.titulky.as_deref() == Some(n.id.as_str()));
        self.cakanie_suboru.set((zdroj == Some("server") && !mame_subor).then(Instant::now));
        self.prvy_titulok.set(zdroj.map(|z| (Instant::now(), z)));
        // do denníka druh stopy, kodek a jazyk (bez id servera a mien)
        let stopa = self
            .vnutorne_titulky
            .borrow()
            .as_ref()
            .and_then(|_| p.titulky_zvolene())
            .and_then(|i| p.stopy().get(i).map(|st| (i, st.clone())));
        let jazyk = stopa
            .as_ref()
            .and_then(|(_, st)| st.jazyk.clone())
            .or_else(|| {
                let id = s.titulky.as_deref()?;
                s.osd.stopy_titulkov().iter().find(|t| t.id == id)?.jazyk.clone()
            })
            .map(|j| lyra_prud::volba_zvuku::zakladny_jazyk(&j))
            .filter(|j| !j.is_empty())
            .unwrap_or_else(|| "-".into());
        // H223: stopa pôvodného súboru (HLS) – poradie v súbore a formát servera
        let subor = (zdroj == Some("subor") && stopa.is_none())
            .then(|| s.titulky.as_deref().and_then(index_prudu_vlozenych))
            .flatten()
            .map(|n| {
                let kodek = s
                    .titulky
                    .as_deref()
                    .and_then(|t| self.uloha.popis.titulky.iter().find(|x| x.id == t))
                    .and_then(|x| x.kodek.clone())
                    .unwrap_or_else(|| "-".into());
                (format!("{}/subor", n + 1), dovod_do_riadku(&kodek))
            });
        println!(
            "FILM_TITULKY_VOLBA udalost={udalost} titulky={} zdroj={} stopa={} kodek={} jazyk={jazyk}",
            match s.titulky.as_deref() {
                None => "vypnute",
                Some(i) if i.starts_with(KONTAJNER) => "kontajner",
                Some(i) if i.starts_with(HLS_TITULKY) => "hls",
                Some(i) if i.starts_with("emb_") => "vlozene",
                Some(_) => "externe",
            },
            zdroj.unwrap_or("-"),
            stopa.as_ref().map_or_else(
                || subor.as_ref().map_or_else(|| "-".into(), |x| x.0.clone()),
                |(i, _)| format!("{}/{}", i + 1, p.stopy().len())
            ),
            stopa.as_ref().map_or_else(
                || subor.as_ref().map_or_else(|| "-".into(), |x| x.1.clone()),
                |(_, st)| st.kodek.meno().split_whitespace().collect::<Vec<_>>().join("_")
            ),
        );
        zdroj
    }

    /// **H450:** jazyk zvuku bez plánu servera: vybraté zvukové vydanie HLS, inak hrajúca stopa.
    fn jazyk_zvuku_bez_planu(&self, p: &Prehravanie) -> Option<String> {
        let v = self.volba_zvuku.as_ref()?;
        if let Some(j) = v.aktualne().and_then(|i| v.vydania().get(i).and_then(|x| x.jazyk.clone())) {
            return Some(j);
        }
        let hra = p.info().zvuk.as_ref()?;
        p.stopy().get(hra.stopa)?.jazyk.clone()
    }

    /// **H450:** vydania titulkov HLS do údajov nového OSD a predvolené titulky, ak je jazyk zvuku už známy a plán
    /// nič nevybral (inak ich rozhodne [`FilmS3::kolo_titulkov_hls`]).
    fn titulky_hls_do_udajov(&self, p: &Prehravanie, udaje: &mut orchidea_tv::s3::UdajeOsd) {
        let Some(t) = &self.titulky_hls else { return };
        let vydania = t.vydania();
        if vydania.is_empty() {
            return;
        }
        let n0 = udaje.titulky.len();
        udaje.titulky.extend(titulky_hls_do_osd(&vydania));
        self.titulky_hls_v_osd.set(true);
        let jazyk = udaje
            .zvuk_vybrany
            .and_then(|i| udaje.zvuk.get(i))
            .and_then(|z| z.jazyk.clone())
            .or_else(|| self.jazyk_zvuku_bez_planu(p));
        if udaje.titulky_vybrane.is_none() && jazyk_stopy(jazyk.as_deref()).is_some() {
            self.titulky_hls_rozhodnute.set(true);
            udaje.titulky_vybrane =
                self.predvolene_hls(&udaje.titulky[n0..], jazyk.as_deref()).map(|i| n0 + i);
        }
    }

    /// **H450:** predvolené titulky HLS ([`predvolene_titulky_hls`]) – nastavenie úlohy a jazyk krabičky.
    fn predvolene_hls(
        &self,
        stopy: &[orchidea_tv::s3::StopaTitulkovOsd],
        jazyk_zvuku: Option<&str>,
    ) -> Option<usize> {
        let krabica = match crate::tv_obrazovka::jazyk_karty() {
            orchidea_tv::texty::Jazyk::Sk => "sk",
            orchidea_tv::texty::Jazyk::En => "en",
            _ => "cs",
        };
        let i = predvolene_titulky_hls(stopy, jazyk_zvuku, self.uloha.inteligentne_titulky, krabica);
        println!(
            "FILM_TITULKY_VOLBA udalost=predvolene_hls zvuk={} krabica={krabica} inteligentne={} vybrate={}",
            jazyk_stopy(jazyk_zvuku).unwrap_or_else(|| "-".into()),
            if self.uloha.inteligentne_titulky { "ano" } else { "nie" },
            i.map_or("-".to_string(), |i| (i + 1).to_string())
        );
        i
    }

    /// **H450:** titulky HLS v kole OSD: vydania, ktoré kontajner poznal až po vzniku OSD, do ponuky; predvolené,
    /// keď je jazyk zvuku známy (najdlhšie 15 s – potom ostanú vypnuté), len ak človek ešte nič nezvolil.
    fn kolo_titulkov_hls(&self, p: &mut Prehravanie, s: &mut StavOsd) {
        let Some(t) = &self.titulky_hls else { return };
        if !self.titulky_hls_v_osd.get() {
            let vydania = t.vydania();
            if vydania.is_empty() {
                return;
            }
            self.titulky_hls_v_osd.set(true);
            let n = vydania.len();
            if s.osd.dopln_titulky(titulky_hls_do_osd(&vydania)) {
                println!("FILM_OSD titulky_hls={n} doplnene=ano (H450)");
            }
        }
        if self.titulky_hls_rozhodnute.get() {
            return;
        }
        let od = *self.titulky_hls_od.get().get_or_insert_with(Instant::now);
        self.titulky_hls_od.set(Some(od));
        let jazyk = s.zvuk.and_then(|z| self.jazyk_zvuku(z)).or_else(|| self.jazyk_zvuku_bez_planu(p));
        if jazyk_stopy(jazyk.as_deref()).is_none() && od.elapsed() < Duration::from_secs(15) {
            return;
        }
        self.titulky_hls_rozhodnute.set(true);
        if s.titulky.is_some() {
            return;
        }
        let stopy: Vec<_> = s.osd.stopy_titulkov().to_vec();
        let hls: Vec<_> = stopy.iter().filter(|x| x.id.starts_with(HLS_TITULKY)).cloned().collect();
        let Some(i) = self.predvolene_hls(&hls, jazyk.as_deref()) else { return };
        let id = hls[i].id.clone();
        s.osd.nastav_titulky(Some(&id));
        self.zvol_titulky(p, s, Some(id), "auto");
    }

    /// **H450:** nové udalosti zvoleného vydania titulkov HLS → zoznam textu (čas filmu ako poloha); vláknu poloha
    /// prehrávania (os kontajnera). Udalosti sa nezahadzujú – celý film je malý, posun späť ich má hneď.
    fn titulky_z_hls(&self, s: &mut StavOsd, poloha_ms: u64, h: &HlasenieS3) {
        let Some(t) = &self.titulky_hls else { return };
        let mut v = self.vnutorne_titulky.borrow_mut();
        let Some(SuborTitulkov { id, obsah: ObsahTitulkov::Text(tit) }) = v.as_mut() else { return };
        if index_hls_titulkov(Some(id)).is_none() {
            return;
        }
        t.poloha(h.cas_ns(poloha_ms));
        let na_film = |ns: i64| {
            let zvysok = ns.saturating_sub(h.cas_ns(h.poloha_ms(ns))).clamp(0, 999_999);
            (h.poloha_ms(ns) as i64).saturating_mul(1_000_000).saturating_add(zvysok)
        };
        let mut nove = false;
        for mut u in t.nove_udalosti() {
            (u.od_ns, u.do_ns) = (na_film(u.od_ns), na_film(u.do_ns));
            nove |= tit.vloz(u);
        }
        if nove {
            s.tit_nacitane = false;
        }
    }

    /// **H193:** automatika titulkov po zmene zvuku ([`titulky_k_zvuku`]) – zvolí ich hneď a označí v zozname OSD.
    fn titulky_po_zmene_zvuku(&self, p: &mut Prehravanie, s: &mut StavOsd) {
        let jazyk = s.zvuk.and_then(|z| self.jazyk_zvuku(z));
        let Some(nove) = titulky_k_zvuku(jazyk.as_deref(), s.osd.stopy_titulkov()) else { return };
        if nove == s.titulky {
            return;
        }
        s.osd.nastav_titulky(nove.as_deref());
        self.zvol_titulky(p, s, nove, "auto");
    }

    /// Titulky: súbor vybranej stopy, poloha nad OSD a čas – len pri ďalšej zmene alebo po posune.
    fn kolo_titulkov(&self, s: &mut StavOsd, poloha_ms: u64, zmena: &mut Option<(u32, u32, u32, u32)>) {
        let mut udalosti = Vec::new();
        // vnútorná stopa kontajnera (`kontajner:<index>`, H193 aj vložená `emb_…`), alebo súbor od hostiteľa
        let zdroj = if self.zdroj_titulkov(s) == Some("subor") {
            &self.vnutorne_titulky
        } else {
            &self.subor_titulkov
        };
        let subor = zdroj.borrow();
        let vybrany = subor.as_ref().filter(|n| s.titulky.as_deref() == Some(n.id.as_str()));
        let pgs = match vybrany.map(|n| &n.obsah) {
            Some(ObsahTitulkov::Pgs(seg)) => Some(seg.as_slice()),
            _ => None,
        };
        if !s.tit_nacitane {
            s.tit_nacitane = true;
            match vybrany.map(|n| &n.obsah) {
                Some(ObsahTitulkov::Text(t)) => {
                    udalosti.push(UdalostTitulkov::ObrazoveTitulky(false));
                    udalosti.push(UdalostTitulkov::Nove(Some(t.clone())));
                }
                Some(ObsahTitulkov::Pgs(_)) => {
                    udalosti.push(UdalostTitulkov::Nove(None));
                    udalosti.push(UdalostTitulkov::ObrazoveTitulky(true));
                }
                None => {
                    // 14. 12. (vlastník 13. 12.: hlásenie „Titulky sa pripravujú…“ preč): súbor od hostiteľa ešte
                    // neprišiel – nič sa nekreslí, titulky sa ukážu, keď súbor príde (voľba ostáva zapnutá)
                    udalosti.push(UdalostTitulkov::Nove(None));
                    udalosti.push(UdalostTitulkov::ObrazoveTitulky(false));
                }
            }
            (s.tit_cas, s.tit_zmena, s.pgs_index) = (None, None, None);
        }
        udalosti.push(UdalostTitulkov::Osd(s.osd.horny_okraj()));
        let posun = s.tit_cas.is_none_or(|c| poloha_ms < c || poloha_ms > c + 2000);
        if let Some(seg) = pgs {
            // PGS: po posune vymazať rad a začať pred polohou; segmenty podávať najviac PGS_DOPREDU_MS dopredu
            if posun && s.tit_cas.is_some() {
                udalosti.push(UdalostTitulkov::ObrazoveTitulky(true));
                s.pgs_index = None;
            }
            let mut i = s.pgs_index.unwrap_or_else(|| {
                seg.iter().position(|x| x.pts_ms + PGS_SPAT_MS >= poloha_ms).unwrap_or(seg.len())
            });
            while let Some(x) = seg.get(i).filter(|x| x.pts_ms <= poloha_ms + PGS_DOPREDU_MS) {
                udalosti.push(UdalostTitulkov::SegmentPgs {
                    druh: x.druh,
                    data: x.data.clone(),
                    pts_ms: x.pts_ms,
                });
                i += 1;
            }
            s.pgs_index = Some(i);
        }
        if posun || s.tit_zmena.is_some_and(|z| poloha_ms >= z) {
            udalosti.push(UdalostTitulkov::Cas(poloha_ms));
        }
        let mut zmenene = false;
        for u in udalosti {
            let cas = matches!(u, UdalostTitulkov::Cas(_));
            if let Some(r) = s.tit.udalost(u) {
                zjednot(zmena, r);
                zmenene = true;
            }
            if cas {
                s.tit_zmena = s.tit.dalsia_zmena_ms();
            }
        }
        if zmenene {
            s.tit_viditelne = !s.tit.text_na_obrazovke().is_empty()
                || s.tit.pgs().is_some_and(|p| !p.zobrazene().is_empty());
            // H193: čas od voľby po prvý titulok na obrazovke (nie hlásenie „pripravujú sa“)
            if s.tit_viditelne
                && self.cakanie_suboru.get().is_none()
                && let Some((t0, z)) = self.prvy_titulok.take()
            {
                println!(
                    "FILM_TITULKY_VOLBA udalost=prvy_titulok zdroj={z} po_ms={}",
                    t0.elapsed().as_millis()
                );
            }
        }
        // posledná poloha: skok späť alebo o viac ako 2 s dopredu medzi kolami = posun
        s.tit_cas = Some(poloha_ms);
    }

    fn kolo_hlasenia(&self, p: &Prehravanie, posunov: u64) {
        let teraz = Instant::now();
        if self.kolo.get().is_some_and(|k| teraz.duration_since(k) < KOLO) && posunov == self.posunov.get() {
            return;
        }
        self.kolo.set(Some(teraz));
        let st = p.stav(crate::sys::monotonny_ns());
        if st.cas_ns.is_some() {
            self.cas.set(st.cas_ns);
        }
        let mut h = self.hlasenie.borrow_mut();
        let hlasenie = if posunov != self.posunov.get() {
            self.posunov.set(posunov);
            st.cas_ns.and_then(|c| h.posun(c, teraz))
        } else {
            h.tik(st.cas_ns, st.pauza, teraz)
        };
        if let Some(pr) = hlasenie {
            println!("{}", riadok_priebehu(&pr));
        }
        // vypršaná adresa priameho prúdu: Domov vypýta nový plán od tejto polohy a pošle S3_ADRESA
        if let Some(ovl) = self.ovladanie.borrow().as_ref() {
            if ovl.treba_novu_adresu() && !self.ohlasena_adresa.get() {
                self.ohlasena_adresa.set(true);
                println!("{}", riadok_novej_adresy(h.poloha_ms(self.cas.get().unwrap_or(0))));
            }
            while let Ok(a) = self.adresy.try_recv() {
                match OtvaracHttp::novy(&a, self.overenie.clone()) {
                    Ok(o) => {
                        ovl.vymen(Arc::new(o));
                        self.ohlasena_adresa.set(false);
                    }
                    Err(e) => println!("FILM_UPOZORNENIE S3: nová adresa: {e}"), // H51b: hrá sa so starou
                }
            }
        }
    }

    /// Koniec prehrávania (aj zastavenie) – hlásenie `stop` s poslednou polohou.
    /// **H303:** stav zásobníka (ms filmu vo fronte vlákna prúdu) pre poistku KLÍČA – raz za
    /// [`crate::siet_4k::OBNOVA`], kým súbor patrí tomuto filmu.
    fn kolo_siete(&self) {
        if self.siet_zapis.get().is_some_and(|t| t.elapsed() < crate::siet_4k::OBNOVA) {
            return;
        }
        self.siet_zapis.set(Some(Instant::now()));
        let dopredu = self.zasah.borrow().as_ref().and_then(|(z, _)| z.stav().dopredu_ns);
        let mut s = self.siet.borrow_mut();
        s.dopredu_ms = dopredu.map(|ns| (ns.max(0) / 1_000_000) as u64);
        if s.film != 0 && !crate::siet_4k::obnov_v(std::path::Path::new(crate::siet_4k::SUBOR), &s) {
            // súbor má už ďalší film – tento prehrávač doň viac nepíše
            s.film = 0;
        }
    }

    pub fn koniec(&self) {
        // H303: po filme žiadosť preč – KLÍČ hneď vráti linku na 100 Mb/s
        let film = self.siet.borrow().film;
        if film != 0 {
            crate::siet_4k::zmaz_v(std::path::Path::new(crate::siet_4k::SUBOR), film);
        }
        let c = self.cas.get().unwrap_or(0);
        if let Some(pr) = self.hlasenie.borrow_mut().koniec(c, Instant::now()) {
            println!("{}", riadok_priebehu(&pr));
        }
        // H450: raz za film – čo sa ponúklo a vybralo z titulkov HLS (bez adries a mien)
        if let Some(t) = &self.titulky_hls {
            println!("{}", t.statistika().riadok());
        }
    }
}

/// Vlastné zapisovače pre skúšky: Matroska a MP4 (H193 – titulky v syntetických súboroch), MPEG-TS (H107 – prúdy
/// s časovou osou od 10 h).
#[cfg(test)]
#[path = "../../../media/tests/spolocne/mod.rs"]
mod mkv_skusobny;
#[cfg(test)]
use mkv_skusobny::ts as ts_skusobny;

/// **H303:** žiadosť Domova pre tento film (čerstvá – zapísaná pri pláne); bez nej vlastná značka bez gigabitu (stav
/// zásobníka pre poistku KLÍČA). V skúškach nič (`film` 0 – súbor sa nepíše).
fn siet_filmu() -> crate::siet_4k::SietFilmu {
    if cfg!(test) {
        return crate::siet_4k::SietFilmu::default();
    }
    match crate::siet_4k::citaj_v(std::path::Path::new(crate::siet_4k::SUBOR)) {
        Some((z, vek)) if vek < crate::siet_4k::ZIADOST_PRED_FILMOM => z,
        _ => crate::siet_4k::SietFilmu {
            film: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |d| d.as_nanos() as u64),
            ..crate::siet_4k::SietFilmu::default()
        },
    }
}

/// **H303:** pred otvorením prúdu počká, kým KLÍČ prepne linku na gigabit (najviac
/// [`crate::siet_4k::CAKANIE_NAJDLHSIE`]; keď sa linka za [`crate::siet_4k::CAKANIE_BEZ_ZMENY`] nepohne, hneď ďalej).
/// Riadok `SIET_FILM_4K udalost=cakanie …` s časom a výsledkom.
fn pockaj_na_gigabit() {
    let zaciatok = Instant::now();
    let mut c = crate::siet_4k::Cakanie::default();
    let koren = std::path::Path::new("/sys/class/net");
    if !crate::siet_4k::drotove_zapnute(koren) {
        println!("SIET_FILM_4K udalost=cakanie vysledok=bez_kabla po_ms=0 (H303)");
        return;
    }
    let koniec = loop {
        let r = crate::chlad::rychlost_linky(koren);
        if let Some(k) = c.krok(zaciatok.elapsed(), r) {
            break (k, r);
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    println!(
        "SIET_FILM_4K udalost=cakanie vysledok={} linka_mbs={} po_ms={} (H303)",
        koniec.0.text(),
        koniec.1.map_or("-".to_string(), |r| r.to_string()),
        zaciatok.elapsed().as_millis()
    );
}

/// Údaje OSD (C, `UdajeOsd`) z úlohy – samostatný proces prehrávača plán servera nemá, len úlohu na vstupe.
pub fn udaje_osd(u: &UlohaS3) -> orchidea_tv::s3::UdajeOsd {
    use orchidea_tv::s3::{StopaTitulkovOsd, StopaZvukuOsd, UdajeOsd};
    let p = &u.popis;
    let zvuk: Vec<StopaZvukuOsd> = p
        .zvuk
        .iter()
        .map(|s| StopaZvukuOsd {
            prud: s.id.parse().ok(),
            nazov: s.nazov.clone(),
            jazyk: s.jazyk.clone(),
            kodek: s.kodek.clone(),
            kanaly: s.kanaly,
            komentar: s.komentar,
        })
        .collect();
    let titulky: Vec<StopaTitulkovOsd> = p
        .titulky
        .iter()
        .map(|s| StopaTitulkovOsd {
            id: s.id.clone(),
            nazov: s.nazov.clone(),
            jazyk: s.jazyk.clone(),
            sdh: s.sdh,
            vynutene: s.vynutene,
        })
        .collect();
    UdajeOsd {
        nazov: p.nazov.clone().unwrap_or_default(),
        podnazov: p.podnazov.clone(),
        dlzka_ms: u.dlzka_ms.unwrap_or(0),
        poloha_ms: u.pokracovat_ms.unwrap_or(0),
        useky: u.useky.clone(),
        dalsi_diel: u.dalsi_diel,
        // H215: odpočet ďalšieho dielu (Seriály: Inteligentne)
        dalsi_automaticky: u.dalsi_automaticky,
        // H222: otázka „Pozeráš ešte?“ namiesto odpočtu (5. diel za sebou bez klávesu)
        pozeras_este: u.pozeras_este,
        zvuk,
        zvuk_vybrany: p.zvuk.iter().position(|s| s.vybrana),
        titulky,
        titulky_vybrane: p.titulky.iter().position(|s| s.vybrana),
        kapitoly: Vec::new(),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    /// Surový AAC (ADTS, 44,1 kHz) – rámce s náhodným obsahom; kontajner ich rozpozná, dekódovať netreba.
    fn adts(ramcov: usize) -> Vec<u8> {
        let mut x = 7u32;
        let mut d = Vec::new();
        for _ in 0..ramcov {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let n = 150 + (x >> 20) as usize % 300;
            let mut v = vec![(x >> 8) as u8; n];
            v[..7].copy_from_slice(&[
                0xFF,
                0xF1,
                (1 << 6) | (4 << 2),
                (2 << 6) | ((n >> 11) as u8 & 3),
                (n >> 3) as u8,
                ((n as u8 & 7) << 5) | 0x1F,
                0xFC,
            ]);
            d.extend_from_slice(&v);
        }
        d
    }

    /// Malý server HTTP/1.1 s `Range` (len na skúšku) – vráti port.
    fn server(data: Vec<u8>) -> u16 {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let data = Arc::new(data);
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let d = data.clone();
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut od = 0usize;
                    loop {
                        let mut riadok = String::new();
                        if r.read_line(&mut riadok).unwrap_or(0) == 0 || riadok.trim().is_empty() {
                            break;
                        }
                        if let Some(v) = riadok.to_ascii_lowercase().strip_prefix("range: bytes=") {
                            od = v.trim().trim_end_matches('-').parse().unwrap_or(0);
                        }
                    }
                    let mut s = s;
                    let _ = write!(
                        s,
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {od}-{}/{}\r\nContent-Length: {}\r\n\
                         Connection: close\r\n\r\n",
                        d.len() - 1,
                        d.len(),
                        d.len() - od
                    );
                    let _ = s.write_all(&d[od..]);
                });
            }
        });
        port
    }

    #[test]
    fn film_zo_siete_od_pokracovania() {
        let port = server(adts(500));
        let uloha = format!(
            "S3_ULOHA verzia=1 hls=0 dlzka_ms=11600 pokracovat_ms=5000 posun_prudu_ms=- dalsi=0\n\
             S3_ADRESA http://127.0.0.1:{port}/api/v1/stream/1?uid=1&exp=9&sig=podpis\nS3_KONIEC\n"
        );
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(uloha.into_bytes())).unwrap();
        let (_tx, rx) = std::sync::mpsc::channel();
        let film = FilmS3::novy(u, rx, std::sync::mpsc::channel().1, std::sync::mpsc::channel().1).unwrap();
        assert!(film.overenie.is_none(), "http:// bez overenia");
        let mut k = film.otvor().unwrap();
        assert!(film.ovladanie.borrow().is_some(), "priamy prúd má ovládanie adresy");
        let zaciatok = Instant::now();
        let p = loop {
            if let Some(p) = k.dalsi_paket().unwrap() {
                break p;
            }
            assert!(zaciatok.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(1));
        };
        let t = orchidea_media::cas::na_ns(p.pts.unwrap(), k.stopy()[0].zakladna).unwrap();
        assert!((2_000_000_000..=5_100_000_000).contains(&t), "pokračovanie od ~5 s, prvý paket {t} ns");
        // H107: os od 0 (ADTS, MKV, MP4) – poloha pre server a OSD bez zmeny
        assert_eq!(k.zaciatok_ns(), None);
        assert_eq!(film.hlasenie.borrow().poloha_ms(t), (t / 1_000_000) as u64);
    }

    /// **H381 (filmy IPTV 23. 12. [F]: `S3: priamy prúd bez čítania od pozície (stav 200)`):** server, ktorý `Range`
    /// nevie (vždy 200 s celým súborom). MP4 s `moov` na konci (6 MB, mimo okna čítačky) sa otvorí postupným čítaním,
    /// film hrá od začiatku (pokračovanie by bol skok), posun z OSD aj od hostiteľa sa zahodí s hláškou – nie koniec
    /// filmu chybou. Pauza a iné príkazy idú ďalej.
    #[test]
    fn h381_server_bez_range_film_hra_bez_pretacania() {
        use mkv_skusobny::mp4::{StopaMp4, avc1, subor};
        let v = (0..25 * 20u32).map(|k| (vec![(k % 251) as u8; 12_000], 512, 0, k % 25 == 0)).collect();
        let data = Arc::new(subor(
            &[StopaMp4 {
                id: 1,
                video: true,
                mierka: 12800,
                vzorky: v,
                vzoriek_v_kusku: 5,
                uprava: None,
                zaznam: avc1(),
            }],
            true,
            false,
            false,
        ));
        assert!(data.len() > 5 << 20);
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let d = data.clone();
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    loop {
                        let mut riadok = String::new();
                        if r.read_line(&mut riadok).unwrap_or(0) == 0 || riadok.trim().is_empty() {
                            break;
                        }
                    }
                    let mut s = s;
                    let _ = write!(
                        s,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: none\r\nConnection: close\r\n\r\n",
                        d.len()
                    );
                    let _ = s.write_all(&d);
                });
            }
        });
        let uloha = format!(
            "S3_ULOHA verzia=1 hls=0 dlzka_ms=20000 pokracovat_ms=12000 posun_prudu_ms=- dalsi=0\n\
             S3_ADRESA http://127.0.0.1:{port}/movie/meno/heslo/7.mp4\nS3_KONIEC\n"
        );
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(uloha.into_bytes())).unwrap();
        let (_tx, rx) = std::sync::mpsc::channel();
        let film = FilmS3::novy(u, rx, std::sync::mpsc::channel().1, std::sync::mpsc::channel().1).unwrap();
        let mut k = film.otvor().unwrap();
        assert!(film.bez_pretacania(), "server bez Range – len postupne");
        assert!(prvy_cas(k.as_mut()) < SEK, "pokračovanie preskočené – film od začiatku");
        assert!(film.odmietni_posun(Some(&Prikaz::PosunNa(15 * SEK))));
        assert!(film.odmietni_posun(Some(&Prikaz::Posun(KROK_POSUNU_NS))));
        assert!(!film.odmietni_posun(Some(&Prikaz::Pauza)));
        assert!(!film.odmietni_posun(None));
    }

    /// **H395 (filmy IPTV 23. 12. [F]: `S3: priamy prúd bez dĺžky súboru a bez čítania od pozície (stav 200,
    /// accept_ranges=-)`, `paketov=0`):** server pošle 200 po kúskoch (`Transfer-Encoding: chunked`) bez dĺžky a bez
    /// `Accept-Ranges`, `Range` nevie. MP4 s `moov` na začiatku (6 MB) cez presmerovanie 302 sa otvorí a hrá od
    /// začiatku (pokračovanie sa preskočí), posun z OSD aj od hostiteľa sa zahodí s hláškou – film hrá ďalej.
    #[test]
    fn h395_server_bez_dlzky_po_kuskoch_film_hra() {
        use mkv_skusobny::mp4::{StopaMp4, avc1, subor};
        let v = (0..25 * 20u32).map(|k| (vec![(k % 251) as u8; 12_000], 512, 0, k % 25 == 0)).collect();
        let data = Arc::new(subor(
            &[StopaMp4 {
                id: 1,
                video: true,
                mierka: 12800,
                vzorky: v,
                vzoriek_v_kusku: 5,
                uprava: None,
                zaznam: avc1(),
            }],
            false,
            false,
            false,
        ));
        assert!(data.len() > 5 << 20);
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let d = data.clone();
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut prvy = String::new();
                    loop {
                        let mut riadok = String::new();
                        if r.read_line(&mut riadok).unwrap_or(0) == 0 || riadok.trim().is_empty() {
                            break;
                        }
                        if prvy.is_empty() {
                            prvy = riadok;
                        }
                    }
                    let mut s = s;
                    // Xtream: /movie/… → 302 na server s filmom
                    if prvy.contains(" /movie/") {
                        let _ = write!(
                            s,
                            "HTTP/1.1 302 Found\r\nLocation: /cdn/7.mp4?token=t\r\nContent-Length: 0\r\nConnection: \
                             close\r\n\r\n"
                        );
                        return;
                    }
                    let _ = write!(
                        s,
                        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n"
                    );
                    for kus in d.chunks(40_000) {
                        let _ = write!(s, "{:x}\r\n", kus.len());
                        let _ = s.write_all(kus);
                        let _ = s.write_all(b"\r\n");
                    }
                    let _ = s.write_all(b"0\r\n\r\n");
                });
            }
        });
        let uloha = format!(
            "S3_ULOHA verzia=1 hls=0 dlzka_ms=20000 pokracovat_ms=12000 posun_prudu_ms=- dalsi=0\n\
             S3_ADRESA http://127.0.0.1:{port}/movie/meno/heslo/7.mp4\nS3_KONIEC\n"
        );
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(uloha.into_bytes())).unwrap();
        let (_tx, rx) = std::sync::mpsc::channel();
        let film = FilmS3::novy(u, rx, std::sync::mpsc::channel().1, std::sync::mpsc::channel().1).unwrap();
        let mut k = film.otvor().unwrap();
        assert!(film.bez_pretacania(), "server bez dĺžky – len postupne");
        assert!(prvy_cas(k.as_mut()) < SEK, "pokračovanie preskočené – film od začiatku");
        assert!(film.odmietni_posun(Some(&Prikaz::PosunNa(15 * SEK))));
        assert!(film.odmietni_posun(Some(&Prikaz::Posun(KROK_POSUNU_NS))));
        assert!(!film.odmietni_posun(Some(&Prikaz::Pauza)));
        // film hrá do konca: všetky snímky (500)
        let zaciatok = Instant::now();
        let mut pakety = 1;
        loop {
            match k.dalsi_paket().unwrap() {
                Some(_) => pakety += 1,
                None if k.caka_na_udaje() => {
                    assert!(zaciatok.elapsed() < Duration::from_secs(30), "čítanie sa zaseklo");
                    std::thread::sleep(Duration::from_millis(1));
                }
                None => break,
            }
        }
        assert_eq!(pakety, 500);
    }

    /// Prvý paket kontajnera (čaká na sieť) a jeho čas v osi kontajnera (ns).
    fn prvy_cas(k: &mut dyn Kontajner) -> i64 {
        let zaciatok = Instant::now();
        let p = loop {
            if let Some(p) = k.dalsi_paket().unwrap() {
                break p;
            }
            assert!(zaciatok.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(1));
        };
        orchidea_media::cas::na_ns(p.pts.or(p.dts).unwrap(), k.stopy()[p.stopa].zakladna).unwrap()
    }

    /// H107: 10 h + 1,4 s (FFmpeg) v tikoch 90 kHz – začiatok osi skúšobných prúdov MPEG-TS.
    const OS_10_H: u64 = 36_000 * 90_000 + 126_000;
    const SEK: i64 = 1_000_000_000;

    /// Segment HLS `k` (2 s): MPEG-TS, H.264 25 snímok/s, IDR každú sekundu, čas od [`OS_10_H`].
    fn segment_ts(k: u64) -> Vec<u8> {
        let mut z = ts_skusobny::Zapisovac::novy(188);
        z.pat(&[(1, 0x1000)]);
        z.pmt(0x1000, 1, &[], &[(0x1B, 0x100, vec![])]);
        for s in 0..50u64 {
            let t = OS_10_H + (k * 50 + s) * 3600;
            let idr = s % 25 == 0;
            z.pes(0x100, 0xE0, Some(t), Some(t), idr, &ts_skusobny::h264(idr, 300, s as u8), false);
        }
        z.data
    }

    /// Server HTTP/1.1 so súbormi podľa cesty (bez otázky; iná cesta 404) – len na skúšku, vráti port.
    fn server_suborov(subory: Vec<(String, Vec<u8>)>) -> u16 {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let subory = Arc::new(subory);
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let subory = subory.clone();
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut cesta: Option<String> = None;
                    loop {
                        let mut riadok = String::new();
                        if r.read_line(&mut riadok).unwrap_or(0) == 0 || riadok.trim().is_empty() {
                            break;
                        }
                        cesta.get_or_insert_with(|| {
                            let c = riadok.split(' ').nth(1).unwrap_or("/");
                            c.split('?').next().unwrap_or(c).to_string()
                        });
                    }
                    let mut s = s;
                    match subory.iter().find(|(c, _)| Some(c) == cesta.as_ref()) {
                        Some((_, d)) => {
                            let _ = write!(
                                s,
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                d.len()
                            );
                            let _ = s.write_all(d);
                        }
                        None => {
                            let _ = s.write_all(
                                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            );
                        }
                    }
                });
            }
        });
        port
    }

    /// H107: HLS z MPEG-TS s PTS od 10 h a `stream_offset_ms` 1 h (prekódovanie od polohy): pokračovanie, čas OSD,
    /// `S3_PRIEBEH`, posun na kapitolu z OSD a `S3_ZMENA` sú v čase filmu. Predtým: poloha 1 h + 10 h, pokračovanie
    /// aj kapitola (cieľ 5 s a 9,5 s v osi od 0 – pred začiatkom osi) skočili na začiatok prúdu.
    #[test]
    fn h107_hls_ts_od_10_h_cas_filmu() {
        use crate::pretacanie::{CasovaOs, Pretacanie};
        let z = orchidea_media::cas::na_ns(OS_10_H as i64, orchidea_media::cas::zakladna_90k()).unwrap();
        let mut medialny = String::from(
            "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n\
             #EXT-X-PLAYLIST-TYPE:VOD\n",
        );
        let mut subory = Vec::new();
        for k in 0..6u64 {
            medialny.push_str(&format!("#EXTINF:2.000,\nseg{k}.ts\n"));
            subory.push((format!("/api/v1/hls/r1/seg{k}.ts"), segment_ts(k)));
        }
        medialny.push_str("#EXT-X-ENDLIST\n");
        subory.push(("/api/v1/hls/r1/media.m3u8".into(), medialny.into_bytes()));
        subory.push((
            "/api/v1/hls/r1/master.m3u8".into(),
            b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=2000000\nmedia.m3u8\n".to_vec(),
        ));
        let port = server_suborov(subory);
        // film 1 h 12 s, prúd prekódovaný od 1 h, pokračovať od 1 h 5 s
        let uloha = format!(
            "S3_ULOHA verzia=1 hls=1 dlzka_ms=3612000 pokracovat_ms=3605000 posun_prudu_ms=3600000 dalsi=0\n\
             S3_ADRESA http://127.0.0.1:{port}/api/v1/hls/r1/master.m3u8?uid=1&exp=9&sig=podpis\nS3_KONIEC\n"
        );
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(uloha.into_bytes())).unwrap();
        let film = FilmS3::novy(
            u,
            std::sync::mpsc::channel().1,
            std::sync::mpsc::channel().1,
            std::sync::mpsc::channel().1,
        )
        .unwrap();
        let mut k = film.otvor().unwrap();
        assert_eq!(k.zaciatok_ns(), Some(z), "os kontajnera od 10 h + 1,4 s");
        // pokračovanie 5 s od začiatku prúdu → segment 4–6 s, kľúčová snímka na 4 s
        let t = prvy_cas(&mut *k);
        assert_eq!(t, z + 4 * SEK, "pokračovanie v osi kontajnera");
        let mut h = film.hlasenie.borrow_mut();
        assert_eq!(h.poloha_ms(t), 3_604_000, "čas OSD = čas filmu");
        let a = h.tik(Some(t), false, Instant::now()).unwrap();
        assert_eq!(riadok_priebehu(&a), "S3_PRIEBEH udalost=start poloha_ms=3604000");
        // kapitola z OSD na 1 h 9,5 s → presný cieľ v osi kontajnera → kľúčová snímka na 8 s prúdu
        let os = CasovaOs { zaciatok_ns: k.zaciatok_ns().unwrap_or(0), trvanie_ns: k.trvanie_ns() };
        assert_eq!(os.trvanie_ns, Some(12 * SEK), "trvanie prúdu = dĺžka − stream_offset_ms");
        let mut pret = Pretacanie::default();
        pret.poloha(Some(t));
        let (ciel, _) = pret.prikaz(prikaz_posunu_osd(&h, 3_609_500), Instant::now(), os).unwrap();
        assert_eq!(ciel, z + 9_500_000_000);
        k.posun(ciel, Posun::KlucovyPred).unwrap();
        let t2 = prvy_cas(&mut *k);
        assert_eq!(t2, z + 8 * SEK);
        let b = h.posun(t2, Instant::now()).unwrap();
        assert_eq!(riadok_priebehu(&b), "S3_PRIEBEH udalost=seek poloha_ms=3608000");
        // zmena stopy a koniec: hostiteľ dostane čas filmu (nový plán od tejto polohy, pokračovanie servera)
        assert_eq!(
            lyra_prud::s3::riadok_zmeny(h.poloha_ms(t2), Some(2), None),
            "S3_ZMENA poloha_ms=3608000 zvuk=2 titulky=-"
        );
        assert_eq!(
            riadok_priebehu(&h.koniec(t2 + SEK, Instant::now()).unwrap()),
            "S3_PRIEBEH udalost=stop poloha_ms=3609000"
        );
    }

    /// H107: priamy prúd MPEG-TS s PTS od 10 h (bez `stream_offset_ms`): pokračovanie aj poloha v čase filmu.
    #[test]
    fn h107_priamy_ts_od_10_h() {
        let (d, _) = ts_skusobny::typicky(188, 12, OS_10_H);
        let port = server(d);
        let uloha = format!(
            "S3_ULOHA verzia=1 hls=0 dlzka_ms=12000 pokracovat_ms=5000 posun_prudu_ms=- dalsi=0\n\
             S3_ADRESA http://127.0.0.1:{port}/api/v1/stream/1?uid=1&exp=9&sig=podpis\nS3_KONIEC\n"
        );
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(uloha.into_bytes())).unwrap();
        let film = FilmS3::novy(
            u,
            std::sync::mpsc::channel().1,
            std::sync::mpsc::channel().1,
            std::sync::mpsc::channel().1,
        )
        .unwrap();
        let mut k = film.otvor().unwrap();
        // začiatok osi = PTS prvej snímky (DTS + 1 snímka)
        let z =
            orchidea_media::cas::na_ns(OS_10_H as i64 + 3600, orchidea_media::cas::zakladna_90k()).unwrap();
        assert_eq!(k.zaciatok_ns(), Some(z));
        let t = prvy_cas(&mut *k);
        assert!(
            (z + 4 * SEK..=z + 5_100_000_000).contains(&t),
            "pokračovanie od ~5 s osi, prvý paket {t} ns"
        );
        let h = film.hlasenie.borrow();
        assert!((4_000..=5_100).contains(&h.poloha_ms(t)), "poloha {} ms", h.poloha_ms(t));
        assert_eq!(h.cas_ns(1_000), z + SEK);
    }

    #[test]
    fn https_len_s_casom() {
        assert!(overenie("http://a/b").unwrap().is_none());
        // čas systému v CI je nastavený – overenie sa vytvorí
        assert!(overenie("https://a/b").unwrap().is_some());
    }

    /// Titulky (R446): súbor vybranej stopy sa ukáže v čase udalosti, zmizne po nej, iná stopa ho nezobrazí,
    /// čas ide titulkom len pri zmene alebo po posune.
    #[test]
    fn titulky_vybranej_stopy() {
        let t = "S3_ULOHA verzia=1 hls=0 dlzka_ms=60000 pokracovat_ms=- posun_prudu_ms=- dalsi=0\n\
                 S3_VELKOST_TITULKOV 2\n\
                 S3_TITULKY id=ext_1 jazyk=ces nazov=- znaky=v\n\
                 S3_TITULKY id=ext_2 jazyk=eng nazov=- znaky=-\n\
                 S3_ADRESA http://a/b?sig=x\nS3_KONIEC\n";
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(t.as_bytes().to_vec())).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let film =
            FilmS3::novy(u.clone(), std::sync::mpsc::channel().1, std::sync::mpsc::channel().1, rx).unwrap();
        let srt = b"1\n00:00:01,000 --> 00:00:02,000\nAhoj svet\n\n2\n00:00:05,000 --> 00:00:06,000\nDruhy\n";
        let subor = |id: &str| SuborTitulkov { id: id.into(), obsah: obsah_suboru(srt).unwrap() };
        let st = orchidea_vzhlad::miery::StupnicaTv::REFERENCNA;
        let udaje = udaje_osd(&u);
        let titulky = udaje.titulky_vybrane.and_then(|i| udaje.titulky.get(i)).map(|t| t.id.clone());
        assert_eq!(titulky.as_deref(), Some("ext_1"));
        let mut s = StavOsd {
            osd: OsdS3::z_udajov(st, udaje),
            vzhlad: Vzhlad {
                tema: orchidea_vzhlad::tema::TEMY[0],
                pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
                jazyk: orchidea_tv::texty::Jazyk::Sk,
            },
            zapnute: false,
            zvuk: None,
            titulky,
            tit: TitulkyS3::nove(st),
            tit_viditelne: false,
            tit_nacitane: false,
            tit_cas: None,
            tit_zmena: None,
            pgs_index: None,
            rovina: None,
            neodoslane: None,
            dlh: None,
            dlh_od: None,
            zobrazenie_od: None,
        };
        tx.send(subor("ext_1")).unwrap();
        *film.subor_titulkov.borrow_mut() = film.subory_titulkov.try_iter().last();
        let kolo = |s: &mut StavOsd, ms: u64| {
            let mut zmena = None;
            film.kolo_titulkov(s, ms, &mut zmena);
            zmena
        };
        assert!(kolo(&mut s, 500).is_none() && !s.tit_viditelne, "pred prvou udalosťou nič");
        assert_eq!(s.tit_zmena, Some(1000));
        assert!(kolo(&mut s, 1200).is_some() && s.tit_viditelne);
        assert_eq!(s.tit.text_na_obrazovke(), ["Ahoj svet"]);
        assert!(kolo(&mut s, 1300).is_none(), "bez zmeny sa nekreslí");
        assert!(kolo(&mut s, 2100).is_some() && !s.tit_viditelne, "po udalosti zmizne");
        // posun späť (skok) → znova zobrazené
        assert!(kolo(&mut s, 1500).is_some() && s.tit_viditelne);
        // iná stopa: staré titulky preč, súbor ext_1 sa neukáže
        (s.titulky, s.tit_nacitane) = (Some("ext_2".into()), false);
        assert!(kolo(&mut s, 1600).is_some() && !s.tit_viditelne);
        // prišiel súbor ext_2 → ukáže sa
        *film.subor_titulkov.borrow_mut() = Some(subor("ext_2"));
        s.tit_nacitane = false;
        assert!(kolo(&mut s, 5500).is_some() && s.tit.text_na_obrazovke() == ["Druhy"]);
    }

    /// PGS zo súboru SUP: rozpozná sa podľa „PG“, zapnú sa obrazové titulky a segmenty idú najviac 2 s dopredu;
    /// po posune späť sa rad vymaže a podáva sa znova od 10 s pred polohou.
    /// Vnútorné titulky PGS kontajnera (`kontajner:<index>`, dohoda s C): id, hostiteľovi „bez titulkov“, stopy do
    /// zoznamu OSD bez duplicít a pakety blokov PGS → zoradené segmenty.
    #[test]
    fn vnutorne_titulky_pgs() {
        use orchidea_media::prehravanie::PaketTitulkov;
        assert_eq!(index_kontajnera(Some("kontajner:3")), Some(3));
        assert_eq!(index_kontajnera(Some("ext_1")), None);
        assert_eq!(index_kontajnera(Some("kontajner:x")), None);
        assert_eq!(titulky_pre_hostitela(Some("kontajner:3")), None);
        assert_eq!(titulky_pre_hostitela(Some("ext_1")), Some("ext_1"));
        let zl = orchidea_media::cas::zakladna_90k();
        let mut pgs = orchidea_media::Stopa::nova(4, orchidea_media::Kodek::Pgs, zl);
        pgs.jazyk = Some("ces".into());
        let stopy = vec![orchidea_media::Stopa::nova(1, orchidea_media::Kodek::Hevc, zl), pgs];
        let mut titulky = vec![orchidea_tv::s3::StopaTitulkovOsd {
            id: "ext_1".into(),
            nazov: None,
            jazyk: Some("eng".into()),
            sdh: false,
            vynutene: false,
        }];
        stopy_kontajnera_navyse(&stopy, &[], &mut titulky);
        stopy_kontajnera_navyse(&stopy, &[], &mut titulky);
        assert_eq!(titulky.len(), 2);
        assert_eq!((titulky[1].id.as_str(), titulky[1].nazov.as_deref()), ("kontajner:1", Some("PGS")));
        assert_eq!(titulky[1].jazyk.as_deref(), Some("ces"));
        // blok = 2 segmenty (PCS 0x16, END 0x80); druhý blok skôr → zaradí sa pred prvý
        let blok = |a: u8| vec![0x16, 0, 2, a, a, 0x80, 0, 0];
        let mut seg = Vec::new();
        let pakety = vec![
            PaketTitulkov { pts_ns: Some(5_000_000_000), trvanie_ns: None, data: blok(1) },
            PaketTitulkov { pts_ns: Some(2_000_000_000), trvanie_ns: None, data: blok(2) },
            PaketTitulkov { pts_ns: None, trvanie_ns: None, data: blok(3) },
            PaketTitulkov { pts_ns: Some(1_000_000_000), trvanie_ns: None, data: vec![0x16, 0, 9] },
        ];
        pridaj_pakety_pgs(&mut seg, pakety, |ns| 100 + (ns / 1_000_000) as u64);
        let v: Vec<(u64, u8)> = seg.iter().map(|x| (x.pts_ms, x.druh)).collect();
        assert_eq!(v, [(2100, 0x16), (2100, 0x80), (5100, 0x16), (5100, 0x80)]);
        assert_eq!(seg[0].data, [2, 2]);
    }

    #[test]
    fn pgs_zo_suboru_sup() {
        // SUP: segmenty END (0x80, bez dát) každú sekundu – PG, PTS (90 kHz), DTS, druh, veľkosť
        let mut sup = Vec::new();
        for i in 0..30u32 {
            sup.extend_from_slice(b"PG");
            sup.extend_from_slice(&(i * 90_000).to_be_bytes());
            sup.extend_from_slice(&0u32.to_be_bytes());
            sup.push(0x80);
            sup.extend_from_slice(&0u16.to_be_bytes());
        }
        let obsah = obsah_suboru(&sup).unwrap();
        assert!(matches!(&obsah, ObsahTitulkov::Pgs(v) if v.len() == 30 && v[3].pts_ms == 3000));
        assert!(matches!(obsah_suboru(b"WEBVTT\n\n").unwrap(), ObsahTitulkov::Text(_)));
        let t = "S3_ULOHA verzia=1 hls=0 dlzka_ms=60000 pokracovat_ms=- posun_prudu_ms=- dalsi=0\n\
                 S3_TITULKY id=pgs_1 jazyk=ces nazov=- znaky=v\n\
                 S3_ADRESA http://a/b?sig=x\nS3_KONIEC\n";
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(t.as_bytes().to_vec())).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let film =
            FilmS3::novy(u.clone(), std::sync::mpsc::channel().1, std::sync::mpsc::channel().1, rx).unwrap();
        let st = orchidea_vzhlad::miery::StupnicaTv::REFERENCNA;
        let udaje = udaje_osd(&u);
        let titulky = udaje.titulky_vybrane.and_then(|i| udaje.titulky.get(i)).map(|t| t.id.clone());
        let mut s = StavOsd {
            osd: OsdS3::z_udajov(st, udaje),
            vzhlad: Vzhlad {
                tema: orchidea_vzhlad::tema::TEMY[0],
                pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
                jazyk: orchidea_tv::texty::Jazyk::Sk,
            },
            zapnute: false,
            zvuk: None,
            titulky,
            tit: TitulkyS3::nove(st),
            tit_viditelne: false,
            tit_nacitane: false,
            tit_cas: None,
            tit_zmena: None,
            pgs_index: None,
            rovina: None,
            neodoslane: None,
            dlh: None,
            dlh_od: None,
            zobrazenie_od: None,
        };
        tx.send(SuborTitulkov { id: "pgs_1".into(), obsah }).unwrap();
        *film.subor_titulkov.borrow_mut() = film.subory_titulkov.try_iter().last();
        let mut zmena = None;
        film.kolo_titulkov(&mut s, 15_000, &mut zmena);
        assert!(s.tit.pgs().is_some(), "obrazové titulky zapnuté");
        // od 5 s (10 s späť) po 17 s (2 s dopredu) → segmenty 5 … 17
        assert_eq!(s.pgs_index, Some(18));
        film.kolo_titulkov(&mut s, 16_000, &mut zmena);
        assert_eq!(s.pgs_index, Some(19));
        // posun späť na 3 s → od 0 s po 5 s
        film.kolo_titulkov(&mut s, 3_000, &mut zmena);
        assert_eq!(s.pgs_index, Some(6));
    }

    /// H87: veľká zmena (prvé zobrazenie OSD s pozadím) sa pri nulovom rozpočte kreslí po jednom páse za kolo;
    /// kým zvyšok čaká, do KMS nejde nič; po dokreslení je rovina bod po bode rovnaká ako celé kreslenie a výrez pre
    /// KMS pokrýva celú zmenu. Zvyšok nečaká dlhšie ako `NAJDLHSI_DLH`.
    #[test]
    fn h87_zmena_po_pasoch() {
        let t = "S3_ULOHA verzia=1 hls=0 dlzka_ms=5400000 pokracovat_ms=- posun_prudu_ms=- dalsi=0\n\
                 S3_NAZOV nazov=Film podnazov=S1%20E2\n\
                 S3_ZVUK index=2 jazyk=slk nazov=- kodek=ac3 kanaly=6 znaky=v\n\
                 S3_ZVUK index=3 jazyk=eng nazov=- kodek=- kanaly=- znaky=-\n\
                 S3_ADRESA http://a/b?sig=x\nS3_KONIEC\n";
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(t.as_bytes().to_vec())).unwrap();
        let st = orchidea_vzhlad::miery::StupnicaTv::REFERENCNA;
        let mut s = StavOsd {
            osd: OsdS3::z_udajov(st, udaje_osd(&u)),
            vzhlad: Vzhlad {
                tema: orchidea_vzhlad::tema::TEMY[0],
                pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
                jazyk: orchidea_tv::texty::Jazyk::Sk,
            },
            zapnute: false,
            zvuk: None,
            titulky: None,
            tit: TitulkyS3::nove(st),
            tit_viditelne: false,
            tit_nacitane: false,
            tit_cas: None,
            tit_zmena: None,
            pgs_index: None,
            rovina: Some(RovinaArgb::nova(1.0)),
            neodoslane: None,
            dlh: None,
            dlh_od: None,
            zobrazenie_od: None,
        };
        let porovnaj = |s: &StavOsd| {
            let cela = orchidea_tv::s3::argb_roviny(1.0, |k| {
                if s.osd.viditelne() {
                    s.osd.kresli_do(k, &s.vzhlad);
                }
            });
            let r = s.rovina.as_ref().unwrap();
            (0..cela.len()).filter(|&i| r.bod(i % 1920, i / 1920) != cela[i]).count()
        };
        let mut zmena = None;
        // zobrazenie OSD a hneď otvorenie zoznamu zvuku (Zvuk je 2 vpravo od Prehrať)
        for k in [Kluc::Dole, Kluc::Vpravo, Kluc::Vpravo] {
            if let Some(r) = s.osd.udalost(UdalostOsd::Kluc(k)).prekresli {
                zjednot(&mut zmena, r);
            }
        }
        s.kresli_zmenu(zmena, Duration::ZERO);
        let prvy = s.neodoslane.expect("prvý pás");
        assert_eq!(prvy.3 as usize, RIADKOV_PASU, "jeden pás za kolo");
        assert!(s.dlh.is_some() && s.dlh_od.is_some(), "zvyšok čaká");
        // počas dokresľovania príde ďalšia zmena (otvorenie zoznamu)
        let mut zmena = None;
        zjednot(&mut zmena, s.osd.udalost(UdalostOsd::Kluc(Kluc::Ok)).prekresli.expect("zoznam"));
        let mut kol = 1;
        s.kresli_zmenu(zmena, Duration::ZERO);
        while s.dlh.is_some() {
            s.kresli_zmenu(None, Duration::ZERO);
            kol += 1;
            assert!(kol < 50);
        }
        assert!(kol >= 3, "po pásoch ({kol} kôl)");
        assert_eq!(s.dlh_od, None);
        assert_eq!(porovnaj(&s), 0, "rovina po dokreslení");
        let z = s.neodoslane.take().expect("výrez pre KMS");
        assert!(z.1 <= prvy.1 && z.1 + z.3 >= 1080 - 60, "výrez pre KMS pokrýva celú zmenu: {z:?}");
        // zvyšok čaká dlhšie ako NAJDLHSI_DLH → dokreslí sa naraz
        let mut zmena = None;
        zjednot(&mut zmena, s.osd.udalost(UdalostOsd::Kluc(Kluc::Spat)).prekresli.expect("zatvorenie"));
        s.kresli_zmenu(zmena, Duration::ZERO);
        assert!(s.dlh.is_some());
        s.dlh_od = Some(Instant::now() - NAJDLHSI_DLH);
        s.kresli_zmenu(None, Duration::ZERO);
        assert_eq!((s.dlh, s.dlh_od), (None, None), "dokreslené naraz");
        assert_eq!(porovnaj(&s), 0, "rovina po zatvorení zoznamu");
    }

    /// H105 (nález 5 H103): posun z OSD (kapitola 3 s od polohy, HLS od `stream_offset` 60 s) – slučka sa posunie
    /// hneď presne na cieľ; predtým `Posun(+3 s)` cez zberač pretáčania → 10 s a až po pokoji 800 ms.
    #[test]
    fn h105_posun_z_osd_presne_a_hned() {
        use crate::pretacanie::{CasovaOs, POKOJ, Pretacanie};
        let t = "S3_ULOHA verzia=1 hls=1 dlzka_ms=5400000 pokracovat_ms=- posun_prudu_ms=60000 dalsi=0\n\
                 S3_ADRESA http://a/b.m3u8?sig=x\nS3_KONIEC\n";
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(t.as_bytes().to_vec())).unwrap();
        let h = HlasenieS3::z_ulohy(&u);
        let s = 1_000_000_000i64;
        let os = CasovaOs { zaciatok_ns: 0, trvanie_ns: Some(5340 * s) };
        let mut pret = Pretacanie::default();
        // poloha kontajnera 100 s = 160 s médií; kapitola na 163 s
        pret.poloha(Some(100 * s));
        assert_eq!(h.poloha_ms(100 * s), 160_000);
        let t0 = Instant::now();
        let pr = prikaz_posunu_osd(&h, 163_000);
        assert_eq!(pret.prikaz(pr, t0, os), Some((103 * s, 0)), "{pr:?}");
        assert_eq!(pret.hotovy(t0 + POKOJ), None);
        // aj bez polohy (hodiny po predošlom posune ešte nebežia) – cieľ nezávisí od aktuálneho času
        let mut pret = Pretacanie::default();
        assert_eq!(pret.prikaz(prikaz_posunu_osd(&h, 70_000), t0, os), Some((10 * s, 0)));
    }

    #[test]
    fn udaje_osd_z_ulohy() {
        let t = "S3_ULOHA verzia=1 hls=0 dlzka_ms=5400000 pokracovat_ms=60000 posun_prudu_ms=- dalsi=1\n\
                 S3_USEK druh=intro od_ms=0 do_ms=30000\n\
                 S3_NAZOV nazov=Film podnazov=S1%20E2\n\
                 S3_ZVUK index=2 jazyk=slk nazov=- kodek=ac3 kanaly=6 znaky=v\n\
                 S3_ZVUK index=3 jazyk=eng nazov=Koment%C3%A1r kodek=- kanaly=- znaky=k\n\
                 S3_TITULKY id=ext_1 jazyk=ces nazov=- znaky=s\n\
                 S3_ADRESA http://a/b?sig=x\nS3_KONIEC\n";
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(t.as_bytes().to_vec())).unwrap();
        let d = udaje_osd(&u);
        assert_eq!((d.nazov.as_str(), d.podnazov.as_deref()), ("Film", Some("S1 E2")));
        assert_eq!((d.dlzka_ms, d.poloha_ms, d.dalsi_diel, d.useky.len()), (5_400_000, 60_000, true, 1));
        assert_eq!(d.zvuk.iter().map(|z| z.prud).collect::<Vec<_>>(), [Some(2), Some(3)]);
        assert_eq!(
            (d.zvuk[0].kanaly, d.zvuk[1].komentar, d.zvuk[1].nazov.as_deref()),
            (Some(6), true, Some("Komentár"))
        );
        assert_eq!((d.zvuk_vybrany, d.titulky_vybrane), (Some(0), None));
        assert!(d.titulky[0].sdh && d.titulky[0].id == "ext_1");
        // OSD C sa z údajov zostaví (stupnica 1080p)
        let _ = orchidea_tv::s3::OsdS3::z_udajov(orchidea_vzhlad::miery::StupnicaTv::REFERENCNA, d);
    }

    /// H119: server HLS (len skúška) – hlavný zoznam, mediálny zoznam s `segmentov` segmentami po 2 s (MPEG-TS,
    /// [`segment_ts`]) a segmenty `seg<k>.ts` podľa čísla; `koniec` = `EXT-X-ENDLIST` (VOD), inak rastúci zoznam
    /// (server ešte prekladá – posun za posledný segment nedá nič). Vráti port.
    fn server_hls(segmentov: u64, koniec: bool) -> u16 {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let mut medialny =
            String::from("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n");
        medialny.push_str(if koniec { "#EXT-X-PLAYLIST-TYPE:VOD\n" } else { "#EXT-X-PLAYLIST-TYPE:EVENT\n" });
        for k in 0..segmentov {
            medialny.push_str(&format!("#EXTINF:2.000,\nseg{k}.ts\n"));
        }
        if koniec {
            medialny.push_str("#EXT-X-ENDLIST\n");
        }
        let medialny = Arc::new(medialny);
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let medialny = medialny.clone();
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut cesta = String::new();
                    loop {
                        let mut riadok = String::new();
                        if r.read_line(&mut riadok).unwrap_or(0) == 0 || riadok.trim().is_empty() {
                            break;
                        }
                        if cesta.is_empty() {
                            let c = riadok.split(' ').nth(1).unwrap_or("/");
                            cesta = c.split('?').next().unwrap_or(c).to_string();
                        }
                    }
                    let telo: Option<Vec<u8>> = match cesta.rsplit('/').next().unwrap_or("") {
                        "master.m3u8" => {
                            Some(b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=2000000\nmedia.m3u8\n".to_vec())
                        }
                        "media.m3u8" => Some(medialny.as_bytes().to_vec()),
                        m => m
                            .strip_prefix("seg")
                            .and_then(|m| m.strip_suffix(".ts"))
                            .and_then(|k| k.parse::<u64>().ok())
                            .filter(|&k| k < segmentov)
                            .map(segment_ts),
                    };
                    let mut s = s;
                    match telo {
                        Some(d) => {
                            let _ = write!(
                                s,
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                d.len()
                            );
                            let _ = s.write_all(&d);
                        }
                        None => {
                            let _ = s.write_all(
                                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            );
                        }
                    }
                });
            }
        });
        port
    }

    /// H119: film S3 (HLS zo [`server_hls`], dĺžka `dlzka_ms`), jadro prehrávania bez zvuku (simulácia slučky
    /// prehrávača bez hardvéru) a OSD na rovine – ako v `kolo_osd`.
    fn film_hls(segmentov: u64, koniec: bool) -> (FilmS3, Prehravanie, StavOsd) {
        film_hls_s(segmentov, koniec, false)
    }

    /// H406: `bez_servera` – úloha HLS bez servera S3 (film IPTV, riadok `S3_BEZ_SERVERA 1`).
    fn film_hls_s(segmentov: u64, koniec: bool, bez_servera: bool) -> (FilmS3, Prehravanie, StavOsd) {
        let port = server_hls(segmentov, koniec);
        let uloha = format!(
            "S3_ULOHA verzia=1 hls=1 dlzka_ms={} pokracovat_ms=- posun_prudu_ms=- dalsi=0\n\
             S3_NAZOV nazov=Film podnazov=-\n{}\
             S3_ADRESA http://127.0.0.1:{port}/api/v1/hls/r1/master.m3u8?uid=1&exp=9&sig=podpis\nS3_KONIEC\n",
            segmentov * 2000,
            if bez_servera { "S3_BEZ_SERVERA 1\n" } else { "" }
        );
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(uloha.into_bytes())).unwrap();
        let film = FilmS3::novy(
            u.clone(),
            std::sync::mpsc::channel().1,
            std::sync::mpsc::channel().1,
            std::sync::mpsc::channel().1,
        )
        .unwrap();
        let k = film.otvor().unwrap();
        let bez_zvuku = orchidea_media::r5::SchopnostiHdmi {
            formaty: Vec::new(),
            max_kanalov: 0,
            frekvencie: Vec::new(),
            max_bitov: 0,
            priechod_ac3: false,
            priechod_eac3: false,
            oneskorenie_tv_ns: None,
        };
        let p = Prehravanie::otvor(k, &bez_zvuku, &orchidea_media::prehravanie::VolbyPrehravania::default())
            .unwrap();
        let st = orchidea_vzhlad::miery::StupnicaTv::REFERENCNA;
        let s = StavOsd {
            osd: OsdS3::z_udajov(st, udaje_osd(&u)),
            vzhlad: Vzhlad {
                tema: orchidea_vzhlad::tema::TEMY[0],
                pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
                jazyk: orchidea_tv::texty::Jazyk::Sk,
            },
            zapnute: false,
            zvuk: None,
            titulky: None,
            tit: TitulkyS3::nove(st),
            tit_viditelne: false,
            tit_nacitane: false,
            tit_cas: None,
            tit_zmena: None,
            pgs_index: None,
            rovina: None,
            neodoslane: None,
            dlh: None,
            dlh_od: None,
            zobrazenie_od: None,
        };
        (film, p, s)
    }

    /// Prvý paket videa jadra prehrávania (čaká na sieť najviac `najviac`) – čas v osi kontajnera (ns).
    fn prvy_paket_videa(p: &mut Prehravanie, najviac: Duration) -> Option<i64> {
        let od = Instant::now();
        while od.elapsed() < najviac {
            if let Some(pv) = p.dalsi_paket_videa().unwrap() {
                return pv.pts_ns;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        None
    }

    /// **H119 (vlastník 8. 12., bod 9 a 10):** držanie ▶ 2 s (opakovanie po 200 ms) pri skrytom OSD – OSD sa ukáže so
    /// zameraním na časovej osi, cieľ na osi rastie súvisle a zrýchľuje (10 s → 30 s → 1 min); film medzitým hrá
    /// (žiadny posun ani pauza, jadro dáva ďalšie snímky) a po pustení ide **jeden** posun (po pokoji 800 ms) –
    /// prvá snímka od cieľa do 2 s. Predtým: každé stlačenie = celý posun (film stál, „cvakanie“ zvuku), držanie
    /// = jedno stlačenie.
    #[test]
    fn h119_drzanie_2_s_film_hra_a_jeden_posun() {
        use crate::pretacanie::POKOJ;
        let (film, mut p, mut s) = film_hls(1800, true);
        let z = p.info().zaciatok_ns.unwrap_or(0);
        assert!(prvy_paket_videa(&mut p, Duration::from_secs(10)).is_some(), "film hrá");
        // poloha 10 s – zberač ju pozná z kola slučky (hodiny)
        film.pret.borrow_mut().poloha(Some(z + 10 * SEK));
        assert!(!s.osd.viditelne());
        let t0 = Instant::now();
        let mut ciele = Vec::new();
        for i in 0..=10u64 {
            let t = t0 + Duration::from_millis(200 * i);
            assert!(film.pretacanie_v(&p, 0, t).is_empty(), "počas držania žiadny posun");
            let (zmena, pauza) = film.klavesy_osd(&mut p, 0, &mut s, vec![Tlacidlo::Vpravo], t);
            assert!(!pauza);
            assert!(zmena.is_some(), "OSD sa prekreslí (cieľ na osi)");
            assert!(s.osd.viditelne());
            assert_eq!(s.osd.zameranie().0, ZonaOsd::Os, "zameranie na časovej osi");
            ciele.push(s.osd.ciel_ms().expect("zbieraný cieľ na osi"));
            assert!(film.prikazy.borrow().is_empty(), "film hrá ďalej – žiadny posun ani pauza");
        }
        // súvislé kroky so zrýchľovaním: 5× 10 s, potom 30 s, na konci 1 min
        let kroky: Vec<u64> = ciele.windows(2).map(|w| w[1] - w[0]).collect();
        assert_eq!(ciele[0], 20_000, "{ciele:?}");
        assert_eq!(kroky, [10_000, 10_000, 10_000, 10_000, 30_000, 30_000, 30_000, 30_000, 30_000, 60_000]);
        // obraz ide aj počas zbierania – jadro dáva ďalšie pakety videa (nie od cieľa)
        let t_obraz = prvy_paket_videa(&mut p, Duration::from_secs(10)).expect("snímky počas zbierania");
        assert!(t_obraz < z + 20 * SEK, "pakety pokračujú od začiatku, nie od cieľa: {t_obraz}");
        // pustenie: posun až po pokoji, raz
        let t_koniec = t0 + Duration::from_millis(2000);
        assert!(film.pretacanie_v(&p, 0, t_koniec + POKOJ - Duration::from_millis(1)).is_empty());
        let riadky = film.pretacanie_v(&p, 0, t_koniec + POKOJ);
        let ciel_ms = *ciele.last().unwrap();
        let ciel = z + ciel_ms as i64 * 1_000_000;
        assert_eq!(
            riadky,
            [format!("FILM_PRETACANIE stlaceni=11 ciel_ms={} poloha_filmu_ms={ciel_ms}", ciel / 1_000_000)]
        );
        assert_eq!(film.prikazy.borrow_mut().drain(..).collect::<Vec<_>>(), [Prikaz::PosunNa(ciel)]);
        assert!(film.pretacanie_v(&p, 0, t_koniec + 2 * POKOJ).is_empty(), "jeden posun");
        // OSD: cieľ z osi preč, poloha = cieľ, kým po posune nebežia hodiny
        film.klavesy_osd(&mut p, 0, &mut s, Vec::new(), t_koniec + POKOJ);
        assert_eq!(s.osd.ciel_ms(), None);
        // slučka posunie (ako `prehraj_hw`): prvá snímka od cieľa do 2 s
        p.posun(ciel, Posun::Presny).unwrap();
        let od = Instant::now();
        let t1 = prvy_paket_videa(&mut p, Duration::from_secs(2)).expect("obraz do 2 s po posune");
        assert!(od.elapsed() < Duration::from_secs(2));
        assert!((ciel - 2 * SEK..=ciel).contains(&t1), "od kľúčovej snímky pred cieľom: {t1} (cieľ {ciel})");
        // strážca posunu: údaje prišli – žiadne zlyhanie, len meranie (H126)
        assert!(film.pretacanie_v(&p, 1, Instant::now()).is_empty());
        let r = film.pretacanie_v(&p, 1, Instant::now() + Duration::from_secs(10));
        assert!(r.len() == 1 && r[0].starts_with("FILM_POSUN_UDAJE "), "{r:?}");
        assert!(film.pretacanie_v(&p, 1, Instant::now() + Duration::from_secs(20)).is_empty());
    }

    /// **H119 (vlastník 8. 12. 20:34: pauza, posun z OSD, OK → čierna):** počas pauzy ◀ ◀ (OSD so zameraním na
    /// osi) a OK → posun hneď na cieľ a Prehrať (nie až po pokoji, nie pauza znova); obraz od cieľa do 2 s.
    #[test]
    fn h119_pauza_posun_ok() {
        let (film, mut p, mut s) = film_hls(300, true);
        let z = p.info().zaciatok_ns.unwrap_or(0);
        assert!(prvy_paket_videa(&mut p, Duration::from_secs(10)).is_some());
        film.pret.borrow_mut().poloha(Some(z + 100 * SEK));
        p.pauza(crate::sys::monotonny_ns());
        let t0 = Instant::now();
        film.klavesy_osd(&mut p, 0, &mut s, vec![Tlacidlo::Vlavo, Tlacidlo::Vlavo], t0);
        assert_eq!((s.osd.zameranie().0, s.osd.ciel_ms()), (ZonaOsd::Os, Some(80_000)));
        assert!(film.prikazy.borrow().is_empty());
        let (_, pauza) =
            film.klavesy_osd(&mut p, 0, &mut s, vec![Tlacidlo::Ok], t0 + Duration::from_millis(300));
        assert!(pauza);
        let ciel = z + 80 * SEK;
        assert_eq!(
            film.prikazy.borrow_mut().drain(..).collect::<Vec<_>>(),
            [Prikaz::PosunNa(ciel), Prikaz::Pokracuj],
            "OK = posun hneď a Prehrať"
        );
        assert!(
            film.pretacanie_v(&p, 0, t0 + Duration::from_secs(5)).is_empty(),
            "zberač prázdny – nič znova"
        );
        film.klavesy_osd(&mut p, 0, &mut s, Vec::new(), t0 + Duration::from_millis(400));
        assert_eq!(s.osd.ciel_ms(), None, "bublina cieľa preč");
        p.posun(ciel, Posun::Presny).unwrap();
        p.pokracuj(crate::sys::monotonny_ns());
        let od = Instant::now();
        let t1 = prvy_paket_videa(&mut p, Duration::from_secs(2)).expect("obraz do 2 s");
        assert!(od.elapsed() < Duration::from_secs(2));
        assert!((ciel - 2 * SEK..=ciel).contains(&t1), "{t1}");
        // bez zbierania je OK pauza/prehrať (OSD na osi)
        film.klavesy_osd(&mut p, 0, &mut s, vec![Tlacidlo::Ok], t0 + Duration::from_secs(1));
        assert_eq!(film.prikazy.borrow_mut().drain(..).collect::<Vec<_>>(), [Prikaz::PauzaAleboPokracuj]);
        // Späť počas zbierania zruší cieľ (žiadny posun)
        film.pret.borrow_mut().poloha(Some(ciel));
        film.klavesy_osd(
            &mut p,
            0,
            &mut s,
            vec![Tlacidlo::Vpravo, Tlacidlo::Spat],
            t0 + Duration::from_secs(2),
        );
        assert!(film.prikazy.borrow().is_empty());
        assert!(film.pretacanie_v(&p, 0, t0 + Duration::from_secs(10)).is_empty());
        assert_eq!(s.osd.ciel_ms(), None);
    }

    /// **H126 (nález H125 bod 1):** OSD na páse tlačidiel (▼), ◀ na „Späť 10 s“ a ďalej podržaná – KLÍČ opakovanie
    /// počas filmu posiela ako ⏪ po 200 ms. Zameranie ostane na tlačidle, žiadny zbieraný cieľ ani posun (predtým
    /// zameranie skočilo na časovú os, cieľ 90 → 60 s a po pokoji `FILM_PRETACANIE stlaceni=4`). To isté v zozname
    /// stôp nie je treba – ◀ ho zatvorí na pás tlačidiel. Skutočné ⏪ po pustení (o 2 s) pretáča ako doteraz.
    #[test]
    fn h126_podrzana_sipka_na_pase_tlacidiel() {
        use crate::pretacanie::POKOJ;
        use orchidea_tv::s3::TlacidloOsd;
        let (film, mut p, mut s) = film_hls(300, true);
        let z = p.info().zaciatok_ns.unwrap_or(0);
        assert!(prvy_paket_videa(&mut p, Duration::from_secs(10)).is_some());
        film.pret.borrow_mut().poloha(Some(z + 100 * SEK));
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        film.klavesy_osd(&mut p, 0, &mut s, vec![Tlacidlo::Dole], t0);
        film.klavesy_osd(&mut p, 0, &mut s, vec![Tlacidlo::Vlavo], t0 + ms(300));
        assert_eq!(s.osd.zameranie(), (ZonaOsd::Tlacidla, TlacidloOsd::Spat10));
        let mut t = t0 + ms(300);
        for _ in 0..4 {
            t += ms(200);
            film.klavesy_osd(&mut p, 0, &mut s, vec![Tlacidlo::Dozadu], t);
            assert_eq!(s.osd.zameranie(), (ZonaOsd::Tlacidla, TlacidloOsd::Spat10), "zameranie ostáva");
            assert_eq!(s.osd.ciel_ms(), None, "žiadny cieľ na osi");
        }
        assert_eq!(film.pret.borrow().ciel(), None, "zberač prázdny");
        assert!(film.pretacanie_v(&p, 0, t + POKOJ).is_empty(), "žiadny posun po pokoji");
        assert!(film.prikazy.borrow().is_empty());
        // skutočné ⏪ po pustení: os a krok 10 s
        t += ms(2000);
        film.klavesy_osd(&mut p, 0, &mut s, vec![Tlacidlo::Dozadu], t);
        assert_eq!(
            (s.osd.zameranie().0, s.osd.ciel_ms()),
            (ZonaOsd::Os, Some(90_000)),
            "skutočné ⏪ pretáča"
        );
        // na časovej osi podržaná ◀ (⏪) pretáča ďalej
        film.klavesy_osd(&mut p, 0, &mut s, vec![Tlacidlo::Dozadu], t + ms(200));
        assert_eq!(s.osd.ciel_ms(), Some(80_000));
        let r = film.pretacanie_v(&p, 0, t + ms(200) + POKOJ);
        assert_eq!(r.len(), 1, "{r:?}");
        assert!(r[0].starts_with("FILM_PRETACANIE stlaceni=2 "), "{r:?}");
    }

    /// **H126 (nález H125 bod 3):** pauza, ◀ ◀ (cieľ 80 s na osi), zberač po pokoji posunie a v tom istom kole príde
    /// OK → jeden posun a Prehrať (predtým OK na osi s ešte nezmazaným cieľom = druhý `PosunNa` a pauza ostala).
    #[test]
    fn h126_ok_v_kole_posunu_po_pokoji() {
        use crate::pretacanie::POKOJ;
        let (film, mut p, mut s) = film_hls(300, true);
        let z = p.info().zaciatok_ns.unwrap_or(0);
        assert!(prvy_paket_videa(&mut p, Duration::from_secs(10)).is_some());
        film.pret.borrow_mut().poloha(Some(z + 100 * SEK));
        p.pauza(crate::sys::monotonny_ns());
        let t0 = Instant::now();
        film.klavesy_osd(&mut p, 0, &mut s, vec![Tlacidlo::Vlavo, Tlacidlo::Vlavo], t0);
        assert_eq!((s.osd.zameranie().0, s.osd.ciel_ms()), (ZonaOsd::Os, Some(80_000)));
        // kolo slučky: najprv zberač (pokoj uplynul – posun), potom klávesy OSD s OK
        assert_eq!(film.pretacanie_v(&p, 0, t0 + POKOJ).len(), 1);
        let (_, pauza) = film.klavesy_osd(&mut p, 0, &mut s, vec![Tlacidlo::Ok], t0 + POKOJ);
        assert!(pauza);
        assert_eq!(
            film.prikazy.borrow_mut().drain(..).collect::<Vec<_>>(),
            [Prikaz::PosunNa(z + 80 * SEK), Prikaz::PauzaAleboPokracuj],
            "jeden posun a Prehrať"
        );
        assert_eq!(s.osd.ciel_ms(), None);
    }

    /// **H119 – strážca posunu, veľký skok v HLS** (02 X96 8. 12. 20:34:48: posun o +320 s v rastúcom zozname S3 →
    /// 63 s čierna, žiadny paket): posun v rámci zoznamu dá údaje (strážca mlčí); posun za posledný segment do 3 s
    /// nič → `FILM_POSUN_ZLYHAL … riesenie=novy_plan` a `S3_NOVA_ADRESA` s cieľom (hostiteľ spustí nový plán od
    /// cieľa – server začne prekladať odtiaľ); keď ani potom nič, strážca sa vzdá (žiadne nekonečné opakovanie).
    /// H126: lehota HLS 6 s, čas do prvých údajov ide do denníka.
    #[test]
    fn h119_velky_skok_hls_straz() {
        let (film, mut p, _s) = film_hls(5, false);
        let z = p.info().zaciatok_ns.unwrap_or(0);
        assert!(prvy_paket_videa(&mut p, Duration::from_secs(10)).is_some());
        // posun v rámci zoznamu (6 s) – údaje prídu
        film.posun_na(z + 6 * SEK);
        film.prikazy.borrow_mut().clear();
        p.posun(z + 6 * SEK, Posun::Presny).unwrap();
        let t0 = Instant::now();
        assert!(film.pretacanie_v(&p, 1, t0).is_empty(), "strážca začal");
        let od = Instant::now();
        while !film.udaje_po_posune() && od.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(film.udaje_po_posune(), "údaje po posune v rámci zoznamu");
        // H126: strážca nehlási zlyhanie, len čas do prvých údajov (meranie)
        assert_eq!(
            film.pretacanie_v(&p, 1, t0 + Duration::from_secs(4)),
            [format!("FILM_POSUN_UDAJE ciel_ms={} pokus=0 cakanie_ms=4000", (z + 6 * SEK) / 1_000_000)]
        );
        // veľký skok: +100 s za posledný segment (server ešte neprekladal)
        let ciel = z + 106 * SEK;
        film.posun_na(ciel);
        film.prikazy.borrow_mut().clear();
        p.posun(ciel, Posun::Presny).unwrap();
        let t0 = Instant::now();
        assert!(film.pretacanie_v(&p, 2, t0).is_empty());
        // H126 (nález H125 bod 5): HLS – po 3 s ešte nie (server prekladá od cieľa 3–6 s), nový plán až po 6 s
        assert!(film.pretacanie_v(&p, 2, t0 + Duration::from_secs(3)).is_empty(), "HLS: 3 s ešte čaká");
        assert!(film.pretacanie_v(&p, 2, t0 + Duration::from_millis(5900)).is_empty());
        let ms = ciel / 1_000_000;
        assert_eq!(
            film.pretacanie_v(&p, 2, t0 + Duration::from_secs(6)),
            [
                format!("FILM_POSUN_ZLYHAL ciel_ms={ms} pokus=0 cakanie_ms=6000 riesenie=novy_plan"),
                "S3_NOVA_ADRESA poloha_ms=106000".to_string()
            ]
        );
        assert_eq!(
            film.pretacanie_v(&p, 2, t0 + Duration::from_secs(12)),
            [format!("FILM_POSUN_ZLYHAL ciel_ms={ms} pokus=1 cakanie_ms=6000 riesenie=vzdane")]
        );
        assert!(film.pretacanie_v(&p, 2, t0 + Duration::from_secs(60)).is_empty(), "vzdal sa");
        // OSD a hlásenie ukazujú cieľ (nie starú polohu), kým nebežia hodiny
        assert_eq!(film.ciel_posunu.get(), Some(ciel));
    }

    /// **H406 – HLS bez servera S3 (film IPTV):** posun za posledný segment nedá údaje → strážca **neposiela**
    /// `S3_NOVA_ADRESA` (nový plán by nikto nedal a prehrávač by čakal do Stop), ale skúsi posun ešte raz v tom istom
    /// prúde (`riesenie=posun_znova`); potom sa vzdá – žiadne čakanie ani opakovanie dookola.
    #[test]
    fn h406_hls_bez_servera_posun_bez_noveho_planu() {
        let (film, mut p, _s) = film_hls_s(5, false, true);
        assert!(film.uloha.bez_servera, "riadok S3_BEZ_SERVERA");
        let z = p.info().zaciatok_ns.unwrap_or(0);
        assert!(prvy_paket_videa(&mut p, Duration::from_secs(10)).is_some());
        let ciel = z + 106 * SEK;
        film.posun_na(ciel);
        film.prikazy.borrow_mut().clear();
        p.posun(ciel, Posun::Presny).unwrap();
        let t0 = Instant::now();
        assert!(film.pretacanie_v(&p, 1, t0).is_empty());
        let ms = ciel / 1_000_000;
        let r = film.pretacanie_v(&p, 1, t0 + Duration::from_secs(6));
        assert_eq!(
            r,
            [format!("FILM_POSUN_ZLYHAL ciel_ms={ms} pokus=0 cakanie_ms=6000 riesenie=posun_znova")]
        );
        assert!(!r.iter().any(|x| x.starts_with("S3_NOVA_ADRESA")), "bez servera nový plán nie");
        assert_eq!(film.prikazy.borrow_mut().pop_front(), Some(Prikaz::PosunNa(ciel)), "posun znova");
        // posun znova (slučka ho vykoná – počítadlo posunov +1) tiež nič – strážca sa vzdá 6 s po druhom pokuse
        assert!(film.pretacanie_v(&p, 2, t0 + Duration::from_secs(7)).is_empty());
        assert_eq!(
            film.pretacanie_v(&p, 2, t0 + Duration::from_secs(12)),
            [format!("FILM_POSUN_ZLYHAL ciel_ms={ms} pokus=1 cakanie_ms=6000 riesenie=vzdane")]
        );
        assert!(film.pretacanie_v(&p, 2, t0 + Duration::from_secs(60)).is_empty(), "vzdal sa");
    }

    /// **H168:** MPEG-TS so zvukmi AAC česky (výplň 0xC5), AAC francúzsky (0xF4) a AC-3 anglicky – ako súbor
    /// filmu S3 s viacerými zvukovými stopami (index prúdu servera = poradie stopy: obraz 0, zvuky 1, 2, 3).
    fn ts_tri_zvuky(sekund: u64) -> Vec<u8> {
        let jazyk = |j: &[u8; 3]| vec![0x0A, 4, j[0], j[1], j[2], 0];
        let zac: u64 = 900_000;
        let mut z = ts_skusobny::Zapisovac::novy(188);
        z.pat(&[(1, 0x1000)]);
        z.pmt(
            0x1000,
            1,
            &[],
            &[
                (0x1B, 0x100, vec![]),
                (0x0F, 0x101, jazyk(b"ces")),
                (0x0F, 0x102, jazyk(b"fre")),
                (0x81, 0x103, jazyk(b"eng")),
            ],
        );
        let (mut aac, mut ac3) = (0u64, 0u64);
        for s in 0..25 * sekund {
            let t = zac + s * 3600;
            let idr = s % 25 == 0;
            z.pes(0x100, 0xE0, Some(t), Some(t), idr, &ts_skusobny::h264(idr, 300, s as u8), false);
            while zac + aac * 1920 <= t + 3600 {
                let ta = zac + aac * 1920;
                z.pes(0x101, 0xC0, Some(ta), None, true, &ts_skusobny::adts(200, 0xC5), true);
                z.pes(0x102, 0xC1, Some(ta), None, true, &ts_skusobny::adts(200, 0xF4), true);
                aac += 1;
            }
            while zac + ac3 * 2880 <= t + 3600 {
                z.pes(0x103, 0xBD, Some(zac + ac3 * 2880), None, true, &ts_skusobny::ac3(0xE7), true);
                ac3 += 1;
            }
        }
        z.data
    }

    /// **H168 (vlastník 9. 12., bod 13 – počas filmu MKV zmena zvuku CZ → FR nič neurobila, hral ďalej CZ):**
    /// priamy prúd začne zvukovou stopou, ktorú úloha označila (predtým jadro vzalo predvolenú stopu súboru a voľba
    /// sa nikde neuplatnila); zmena zvuku v OSD prepne stopu v prehrávači (voľba kontajnera + posun na polohu – bez
    /// nového plánu a procesu). Stopa s iným kodekom (jadro má jeden dekodér) a stopa, ktorá v súbore nie je →
    /// `false` (rozhodne hostiteľ).
    #[test]
    fn h168_zvuk_priameho_prudu_v_prehravaci() {
        let port = server(ts_tri_zvuky(8));
        let uloha = format!(
            "S3_ULOHA verzia=1 hls=0 dlzka_ms=8000 pokracovat_ms=- posun_prudu_ms=- dalsi=0\n\
             S3_ZVUK index=1 jazyk=cze nazov=- kodek=aac kanaly=2 znaky=-\n\
             S3_ZVUK index=2 jazyk=fre nazov=- kodek=aac kanaly=2 znaky=v\n\
             S3_ZVUK index=3 jazyk=eng nazov=- kodek=ac3 kanaly=2 znaky=-\n\
             S3_ADRESA http://127.0.0.1:{port}/api/v1/stream/1?uid=1&exp=9&sig=podpis\nS3_KONIEC\n"
        );
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(uloha.into_bytes())).unwrap();
        let film = FilmS3::novy(
            u,
            std::sync::mpsc::channel().1,
            std::sync::mpsc::channel().1,
            std::sync::mpsc::channel().1,
        )
        .unwrap();
        let mut k = film.otvor().unwrap();
        let v = film.volba_zvuku.clone().expect("priamy prúd má voľbu zvuku");
        assert_eq!(v.stopy_kontajnera().iter().map(|x| x.0).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(v.aktualne(), Some(1), "začína francúzskou (vybraná v úlohe), nie prvou");
        let zvuk = k.stopy().iter().position(|s| s.druh == orchidea_media::stopa::DruhStopy::Zvuk).unwrap();
        assert_eq!(k.stopy().iter().filter(|s| s.druh == orchidea_media::stopa::DruhStopy::Zvuk).count(), 1);
        let mut zvukovych = 0;
        let od = Instant::now();
        while zvukovych < 20 && od.elapsed() < Duration::from_secs(20) {
            let Some(pk) = k.dalsi_paket().unwrap() else {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            };
            if pk.stopa == zvuk {
                assert_eq!(pk.data[199], 0xF4, "francúzsky zvuk");
                zvukovych += 1;
            }
        }
        assert_eq!(zvukovych, 20);
        // OSD: česky (AAC ako francúzština) – prepne prehrávač a posunie sa na polohu
        let h = film.hlasenie.borrow();
        let mut bez_vymeny = |_: &orchidea_media::Stopa| -> Result<(), String> { panic!("rovnaký kodek") };
        assert!(film.prepni_zvuk(1, &h, 3000, &mut bez_vymeny));
        assert_eq!(v.ciel(), Some(0), "žiadosť pre kontajner");
        let Some(Prikaz::PosunNa(ciel)) = film.prikaz() else { panic!("posun na tú istú polohu") };
        assert_eq!(h.poloha_ms(ciel), 3000);
        // tá istá stopa znova – nič
        assert!(film.prepni_zvuk(1, &h, 3000, &mut bez_vymeny));
        assert!(film.prikaz().is_none());
        // anglicky AC-3: iný kodek – H349: jadro dekodér vymeniť nevedelo (iný výstup) → hostiteľ (nový prehrávač)
        let mut vymeny = Vec::new();
        let mut nejde = |s: &orchidea_media::Stopa| -> Result<(), String> {
            vymeny.push(s.kodek.clone());
            Err("iny_vystup".into())
        };
        assert!(!film.prepni_zvuk(3, &h, 3000, &mut nejde));
        assert_eq!(vymeny, [orchidea_media::Kodek::Ac3]);
        assert!(film.prikaz().is_none());
        assert_eq!(v.ciel(), Some(0), "kontajner žiadosť o AC-3 nedostal");
        // stopa, ktorá v súbore nie je
        assert!(!film.prepni_zvuk(9, &h, 3000, &mut bez_vymeny));
        drop(h);
        // slučka prehrávača posunie (ako po OSD) – kontajner zoberie žiadosť, od polohy len český zvuk
        k.posun(ciel, Posun::KlucovyPred).unwrap();
        let mut ceskych = 0;
        let od = Instant::now();
        while ceskych < 20 && od.elapsed() < Duration::from_secs(20) {
            let Some(pk) = k.dalsi_paket().unwrap() else {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            };
            if pk.stopa == zvuk && pk.data[199] == 0xC5 {
                ceskych += 1;
            }
        }
        assert_eq!(ceskych, 20, "po prepnutí český zvuk");
        assert_eq!(v.aktualne(), Some(0));
        assert!(v.hlasenia().iter().any(|r| r.contains("zvuk prepnutý na cs")), "riadok do denníka");
        // H349: anglicky AC-3 – jadro dekodér vymenilo → prepne prehrávač sám (kontajner + posun), od polohy AC-3
        assert!(v.vymena_dekodera(), "novinka zvuk_bez_restartu predvolene zapnutá");
        let h = film.hlasenie.borrow();
        let mut vymeny = Vec::new();
        let mut ide = |s: &orchidea_media::Stopa| -> Result<(), String> {
            vymeny.push(s.kodek.clone());
            Ok(())
        };
        assert!(film.prepni_zvuk(3, &h, 3000, &mut ide));
        assert_eq!(vymeny, [orchidea_media::Kodek::Ac3]);
        assert_eq!(v.ciel(), Some(2));
        let Some(Prikaz::PosunNa(ciel)) = film.prikaz() else { panic!("posun na tú istú polohu") };
        drop(h);
        k.posun(ciel, Posun::KlucovyPred).unwrap();
        let (mut ac3, mut ine) = (0, 0);
        let od = Instant::now();
        while ac3 < 10 && od.elapsed() < Duration::from_secs(20) {
            let Some(pk) = k.dalsi_paket().unwrap() else {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            };
            if pk.stopa == zvuk {
                if pk.data[..2] == [0x0B, 0x77] { ac3 += 1 } else { ine += 1 }
            }
        }
        assert_eq!((ac3, ine), (10, 0), "po posune len AC-3");
        assert_eq!(v.aktualne(), Some(2));
    }

    /// **H349:** kontrola súladu po výmene dekodéra – okno 1–5 s, priemer pts − hodiny len zo snímok v okne;
    /// pauza okno začne odznova; bez snímok v okne `Some(None)`.
    #[test]
    fn h349_kontrola_suladu_po_vymene() {
        use orchidea_media::hodiny::StatistikaSynchronizacie as S;
        let t0 = Instant::now();
        let s = |sucet: i128, zobrazenych: u64| S { sucet_odchylok_ns: sucet, zobrazenych, ..S::default() };
        let mut k = KontrolaVymeny::nova(t0);
        // pred oknom: veľká odchýlka (pred posunom) sa nepočíta
        assert_eq!(k.kolo(t0 + Duration::from_millis(500), &s(-4_000_000_000, 10), false), None);
        assert_eq!(k.kolo(t0 + Duration::from_secs(1), &s(-4_000_000_000, 10), false), None);
        assert_eq!(k.kolo(t0 + Duration::from_secs(3), &s(-3_000_000_000, 60), false), None);
        // 100 snímok po 3 ms
        let o = k.kolo(t0 + Duration::from_secs(10), &s(-4_000_000_000 + 300_000_000, 110), false);
        assert_eq!(o, Some(Some(3_000_000)));
        // oneskorenie 4 s (ako Android) – nad prahom
        let mut k = KontrolaVymeny::nova(t0);
        k.kolo(t0 + Duration::from_secs(1), &s(0, 0), false);
        let o = k.kolo(t0 + Duration::from_secs(10), &s(-400_000_000_000, 100), false).unwrap().unwrap();
        assert!(o.abs() > ODCHYLKA_NAJVIAC_NS);
        // pauza: okno odznova; bez snímok `Some(None)`
        let mut k = KontrolaVymeny::nova(t0);
        assert_eq!(k.kolo(t0 + Duration::from_secs(4), &s(0, 0), true), None);
        assert_eq!(k.kolo(t0 + Duration::from_secs(5), &s(0, 0), false), None);
        assert_eq!(k.kolo(t0 + Duration::from_secs(13), &s(0, 0), false), None);
        assert_eq!(k.kolo(t0 + Duration::from_secs(14), &s(0, 0), false), Some(None));
    }

    /// **H349:** rozhodnutie o prepnutí zvukovej stopy – rovnaký kodek bez výmeny (H168), iný kodek či počet
    /// kanálov výmenou dekodéra (len s novinkou), DTS (náš dekodér nevie) a iná časová základňa → nový prehrávač.
    #[test]
    fn h349_rozhodnutie_vymeny_zvuku() {
        use orchidea_media::Kodek;
        use orchidea_media::stopa::ParametreZvuku;
        use orchidea_media::zvuk::RozlozenieKanalov;
        let ms = orchidea_jadro::Zlomok::novy(1, 1000).unwrap();
        let stopa = |kodek, kanalov, rozlozenie| {
            let mut s = orchidea_media::Stopa::nova(2, kodek, ms);
            s.zvuk = Some(ParametreZvuku { frekvencia: 48_000, kanalov, rozlozenie, bitov: None });
            s
        };
        let cz = stopa(Kodek::Ac3, 6, RozlozenieKanalov::S5_1);
        let sk = stopa(Kodek::Ac3, 2, RozlozenieKanalov::STEREO);
        let en = stopa(Kodek::Aac, 2, RozlozenieKanalov::STEREO);
        let dts = stopa(Kodek::Dts, 6, RozlozenieKanalov::S5_1);
        assert_eq!(rozhodni_vymenu(&cz, &cz.clone(), true), VymenaZvuku::Netreba);
        assert_eq!(rozhodni_vymenu(&cz, &cz.clone(), false), VymenaZvuku::Netreba);
        assert_eq!(rozhodni_vymenu(&cz, &sk, true), VymenaZvuku::Dekoder, "AC-3 5.1 → 2.0");
        assert_eq!(rozhodni_vymenu(&sk, &cz, true), VymenaZvuku::Dekoder, "späť 5.1");
        assert_eq!(rozhodni_vymenu(&cz, &en, true), VymenaZvuku::Dekoder, "AC-3 → AAC");
        assert_eq!(rozhodni_vymenu(&cz, &sk, false), VymenaZvuku::Nejde("iny_kodek_alebo_konfiguracia"));
        assert_eq!(rozhodni_vymenu(&cz, &dts, true), VymenaZvuku::Nejde("kodek_bez_dekodera"));
        let mut ina = en.clone();
        ina.zakladna = orchidea_jadro::Zlomok::novy(1, 48_000).unwrap();
        assert_eq!(rozhodni_vymenu(&cz, &ina, true), VymenaZvuku::Nejde("ina_casova_zakladna"));
        // HE-AAC v tej istej stope inou konfiguráciou (kontrola H178 D1) – nový dekodér, nie ten istý
        let mut he = en.clone();
        he.konfiguracia = vec![0x2B, 0x92, 0x08, 0x00];
        assert_eq!(rozhodni_vymenu(&en, &he, true), VymenaZvuku::Dekoder);
    }

    /// **H119 – žiadny starý zvuk po posune** (falošný priamy prúd S3 MPEG-TS s obrazom a zvukom AAC): po posune
    /// z 2 s na 40 s nepríde ani jeden paket zvuku ani obrazu spred cieľa (fronta vlákna sa zahodí celá); prehrávač
    /// ďalej zariadenie vyprázdni (`PrudZvuku::zahod` – DROP a PREPARE, H118) a čakajúci blok zabudne.
    #[test]
    fn h119_po_posune_ziadny_stary_zvuk() {
        let (d, _) = ts_skusobny::typicky(188, 60, OS_10_H);
        let port = server(d);
        let uloha = format!(
            "S3_ULOHA verzia=1 hls=0 dlzka_ms=60000 pokracovat_ms=- posun_prudu_ms=- dalsi=0\n\
             S3_ADRESA http://127.0.0.1:{port}/api/v1/stream/1?uid=1&exp=9&sig=podpis\nS3_KONIEC\n"
        );
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(uloha.into_bytes())).unwrap();
        let film = FilmS3::novy(
            u,
            std::sync::mpsc::channel().1,
            std::sync::mpsc::channel().1,
            std::sync::mpsc::channel().1,
        )
        .unwrap();
        let mut k = film.otvor().unwrap();
        let z = k.zaciatok_ns().unwrap_or(0);
        let zvuk =
            k.stopy().iter().position(|s| s.druh == orchidea_media::stopa::DruhStopy::Zvuk).expect("zvuk");
        // pár paketov zo začiatku (aj zvuk)
        let mut zvukovych = 0;
        for _ in 0..40 {
            prvy_cas(&mut *k);
        }
        let ciel = z + 40 * SEK;
        let t = k.posun(ciel, Posun::KlucovyPred).unwrap();
        assert!(t <= ciel);
        let od = Instant::now();
        let mut paketov = 0;
        while paketov < 200 && od.elapsed() < Duration::from_secs(20) {
            let Some(pk) = k.dalsi_paket().unwrap() else {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            };
            let cas =
                orchidea_media::cas::na_ns(pk.pts.or(pk.dts).unwrap(), k.stopy()[pk.stopa].zakladna).unwrap();
            assert!(
                cas >= z + 30 * SEK,
                "paket spred posunu: stopa {} čas {} ms",
                pk.stopa,
                (cas - z) / 1_000_000
            );
            if pk.stopa == zvuk {
                zvukovych += 1;
            }
            paketov += 1;
        }
        assert!(paketov == 200 && zvukovych > 0, "po posune ide obraz aj zvuk ({paketov}, {zvukovych})");
    }

    // ------------------------------------------------------------------------------------------------ H193

    /// Snímka H.264 v tvare AVCC (4 B dĺžka + jednotka NAL: IDR alebo iný rez) – obsah rezu je výplň.
    fn nal_avcc(idr: bool, x: u8) -> Vec<u8> {
        let mut v = vec![0, 0, 0, 8, if idr { 0x65 } else { 0x41 }];
        v.extend_from_slice(&[0x88, x, x, x, x, x, x]);
        v
    }

    /// Blok s trvaním (Matroska `BlockGroup`: `Block` + `BlockDuration`, ms) – textové titulky.
    fn blok_s_trvanim(stopa: u64, rel: i16, trvanie: u64, data: &[u8]) -> Vec<u8> {
        use mkv_skusobny::{prvok, spoj, telo_bloku, uint};
        prvok(0xA0, &spoj(&[prvok(0xA1, &telo_bloku(stopa, rel, 0, &[data])), uint(0x9B, trvanie)]))
    }

    /// Blok PGS (Matroska `S_HDMV/PGS`): segmenty PCS a END bez obrázka (stačí na podanie segmentov).
    fn blok_pgs(a: u8) -> Vec<u8> {
        let mut pcs = vec![0x07, 0x80, 0x04, 0x38, 0x10, 0, a, 0x80, 0, 0, 0];
        pcs.truncate(11);
        let mut b = vec![0x16];
        b.extend_from_slice(&(pcs.len() as u16).to_be_bytes());
        b.extend_from_slice(&pcs);
        b.extend_from_slice(&[0x80, 0, 0]);
        b
    }

    /// **H193:** syntetický film MKV (6 s): obraz H.264, zvuky FLAC česky a anglicky, titulky SubRip česky
    /// (1,0–2,5 s „Ahoj svet“ kurzívou, 4,0–5,0 s „Druhý titulok“), ASS slovensky (1,2–2,2 s „Dobrý deň“) a PGS
    /// anglicky (2,0 s a 4,5 s). Index prúdu servera = poradie stopy (obraz 0, zvuky 1 a 2, titulky 3, 4, 5).
    fn mkv_s_titulkami() -> Vec<u8> {
        use mkv_skusobny::*;
        let avcc = vec![1u8, 0x64, 0, 0x28, 0xFF, 0xE1, 0, 4, 0x67, 0x64, 0, 0x28, 1, 0, 3, 0x68, 0xEE, 0x3C];
        let ass_hlavicka = "[Script Info]\nScriptType: v4.00+\nPlayResY: 720\n\n[V4+ Styles]\n\
                            Format: Name, Fontname, Fontsize, Bold, Italic\nStyle: Default,Arial,40,0,0\n\n\
                            [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";
        let hlavicka = spoj(&[
            info(1_000_000, 6000.0),
            stopy(&[
                stopa(1, 1, "V_MPEG4/ISO/AVC", &[prvok(0x63A2, &avcc), video(320, 240)]),
                stopa(2, 2, "A_FLAC", &[zvuk(48000.0, 2), text(0x22B59C, "cze")]),
                stopa(3, 2, "A_FLAC", &[zvuk(48000.0, 2), text(0x22B59C, "eng")]),
                stopa(4, 0x11, "S_TEXT/UTF8", &[text(0x22B59C, "cze")]),
                stopa(
                    5,
                    0x11,
                    "S_TEXT/ASS",
                    &[text(0x22B59C, "slo"), prvok(0x63A2, ass_hlavicka.as_bytes())],
                ),
                stopa(6, 0x11, "S_HDMV/PGS", &[text(0x22B59C, "eng")]),
            ]),
        ]);
        let mut zhluky = Vec::new();
        let mut polohy = Vec::new();
        let mut poloha = hlavicka.len() as u64;
        for z in 0..6u64 {
            let mut bloky = Vec::new();
            for k in 0..25i64 {
                let t = (k * 40) as i16;
                bloky.push(simple(1, t, k == 0, &nal_avcc(k == 0, (z * 25 + k as u64) as u8)));
                bloky.push(simple(2, t, true, &[0xC5, k as u8]));
                bloky.push(simple(3, t, true, &[0xE5, k as u8]));
                let ms = z as i64 * 1000 + k * 40;
                match ms {
                    1000 => bloky.push(blok_s_trvanim(4, t, 1500, "<i>Ahoj</i> svet".as_bytes())),
                    1200 => {
                        bloky.push(blok_s_trvanim(5, t, 1000, "1,0,Default,,0,0,0,,Dobrý deň".as_bytes()))
                    }
                    2000 => bloky.push(simple(6, t, true, &blok_pgs(1))),
                    4000 => bloky.push(blok_s_trvanim(4, t, 1000, "Druhý titulok".as_bytes())),
                    4480 => bloky.push(simple(6, t, true, &blok_pgs(2))),
                    _ => {}
                }
            }
            let zh = zhluk(z * 1000, &bloky);
            polohy.push(poloha);
            poloha += zh.len() as u64;
            zhluky.push(zh);
        }
        let mut obsah = hlavicka;
        obsah.extend(spoj(&zhluky));
        let body: Vec<_> = polohy.iter().enumerate().map(|(i, &p)| (i as u64 * 1000, 1, p)).collect();
        obsah.extend(cues(&body));
        spoj(&[ebml("matroska"), segment(&obsah)])
    }

    /// Stav OSD pre skúšky titulkov (ako v `kolo_osd`): stopy úlohy a stopy kontajnera navyše.
    fn stav_osd_titulkov(film: &FilmS3, p: &Prehravanie) -> StavOsd {
        let st = orchidea_vzhlad::miery::StupnicaTv::REFERENCNA;
        let mut udaje = udaje_osd(&film.uloha);
        let pokryte: Vec<usize> =
            udaje.titulky.iter().filter_map(|t| film.stopa_titulkov(p, Some(&t.id))).collect();
        stopy_kontajnera_navyse(p.stopy(), &pokryte, &mut udaje.titulky);
        StavOsd {
            zvuk: udaje.zvuk_vybrany.and_then(|i| udaje.zvuk.get(i)).and_then(|z| z.prud),
            osd: OsdS3::z_udajov(st, udaje),
            vzhlad: Vzhlad {
                tema: orchidea_vzhlad::tema::TEMY[0],
                pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
                jazyk: orchidea_tv::texty::Jazyk::Sk,
            },
            zapnute: false,
            titulky: None,
            tit: TitulkyS3::nove(st),
            tit_viditelne: false,
            tit_nacitane: false,
            tit_cas: None,
            tit_zmena: None,
            pgs_index: None,
            rovina: None,
            neodoslane: None,
            dlh: None,
            dlh_od: None,
            zobrazenie_od: None,
        }
    }

    /// Jadro prečíta kontajner (zo siete) až po čas `do_ms` obrazu – titulky po ceste sa odložia.
    fn citaj_po(p: &mut Prehravanie, do_ms: i64) {
        let od = Instant::now();
        loop {
            assert!(od.elapsed() < Duration::from_secs(20), "kontajner sa nečíta");
            match p.dalsi_paket_videa() {
                Ok(Some(pk)) => {
                    let t = pk.pts_ns.unwrap_or(0) / 1_000_000;
                    if t >= do_ms {
                        return;
                    }
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(2)),
                Err(e) => panic!("{e}"),
            }
        }
    }

    /// Kolo titulkov v čase `ms` (pakety vnútornej stopy + titulky na rovine) – text na obrazovke.
    fn titulky_v(film: &FilmS3, p: &mut Prehravanie, s: &mut StavOsd, posunov: u64, ms: u64) -> Vec<String> {
        let h = film.hlasenie.borrow();
        film.pakety_vnutornych(p, posunov, s, ms, &h);
        drop(h);
        let mut zmena = None;
        film.kolo_titulkov(s, ms, &mut zmena);
        s.tit.text_na_obrazovke()
    }

    /// **H193 (vlastník 10. 12.: „prehrávač musí vedieť prehrávať akýkoľvek typ titulkov priamo zo súboru – nič
    /// neextrahovať“; 02, 17:55: server neodpovedal 20 s):** film MKV priamo (Range) – vložené titulky SubRip, ASS
    /// a PGS idú z prehrávaného súboru bez servera (žiadny súbor od hostiteľa, `titulky_zdroj=subor`); stopa servera
    /// `emb_…_<index>` = stopa súboru aj s obalom voľby zvuku (dve zvukové stopy zlúčené); prepnutie stopy hneď
    /// (pakety prečítané pred voľbou zo zásoby); po posune sa titulky obnovia.
    #[test]
    fn h193_vlozene_titulky_mkv_zo_suboru_bez_servera() {
        let port = server(mkv_s_titulkami());
        let uloha = format!(
            "S3_ULOHA verzia=1 hls=0 dlzka_ms=6000 pokracovat_ms=- posun_prudu_ms=- dalsi=0\n\
             S3_ZVUK index=1 jazyk=cze nazov=- kodek=flac kanaly=2 znaky=v\n\
             S3_ZVUK index=2 jazyk=eng nazov=- kodek=flac kanaly=2 znaky=-\n\
             S3_TITULKY id=emb_f_3 jazyk=cze nazov=- znaky=-\n\
             S3_TITULKY id=emb_f_4 jazyk=slo nazov=- znaky=-\n\
             S3_TITULKY id=emb_f_5 jazyk=eng nazov=- znaky=-\n\
             S3_ADRESA http://127.0.0.1:{port}/api/v1/stream/1?uid=1&exp=9&sig=podpis\nS3_KONIEC\n"
        );
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(uloha.into_bytes())).unwrap();
        // hostiteľ nič nepošle (server neodpovedá) – kanál súborov titulkov ostane prázdny
        let (_tx, rx) = std::sync::mpsc::channel();
        let film = FilmS3::novy(u, std::sync::mpsc::channel().1, std::sync::mpsc::channel().1, rx).unwrap();
        let k = film.otvor().unwrap();
        let bez_zvuku = orchidea_media::r5::SchopnostiHdmi::default();
        let mut p =
            Prehravanie::otvor(k, &bez_zvuku, &orchidea_media::prehravanie::VolbyPrehravania::default())
                .unwrap();
        // obal voľby zvuku: [obraz, zvuk, titulky 3, 4, 5] → jadro 2, 3, 4
        assert_eq!(p.stopy().len(), 5, "dve zvukové stopy zlúčené");
        assert_eq!(film.stopa_titulkov(&p, Some("emb_f_3")), Some(2));
        assert_eq!(film.stopa_titulkov(&p, Some("emb_f_4")), Some(3));
        assert_eq!(film.stopa_titulkov(&p, Some("emb_f_5")), Some(4));
        assert_eq!(film.stopa_titulkov(&p, Some("emb_f_1")), None, "zvuková stopa nie");
        assert_eq!(film.stopa_titulkov(&p, Some("ext_9")), None, "externé idú od hostiteľa");
        let mut s = stav_osd_titulkov(&film, &p);
        assert_eq!(s.osd.stopy_titulkov().len(), 3, "stopy servera pokryté – žiadne „kontajner:“ navyše");
        // zapnutie SubRip česky pri 0,5 s – zo súboru
        citaj_po(&mut p, 400);
        let zdroj = film.zvol_titulky(&mut p, &mut s, Some("emb_f_3".into()), "volba");
        assert_eq!(zdroj, Some("subor"));
        assert!(film.cakanie_suboru.get().is_none(), "nečaká sa na server");
        assert_eq!(
            riadok_zmeny_titulkov(500, s.zvuk, s.titulky.as_deref(), false, zdroj),
            "S3_ZMENA poloha_ms=500 zvuk=1 titulky=emb_f_3 titulky_zdroj=subor"
        );
        assert!(titulky_v(&film, &mut p, &mut s, 0, 500).is_empty());
        citaj_po(&mut p, 1300);
        assert_eq!(titulky_v(&film, &mut p, &mut s, 0, 1300), ["Ahoj svet"], "titulok bez servera");
        assert!(film.subor_titulkov.borrow().is_none(), "nič od hostiteľa");
        assert!(film.prvy_titulok.get().is_none(), "čas do prvého titulku ohlásený");
        // prepnutie na ASS slovensky pri 1,4 s – paket z 1,2 s už prečítaný (zásoba) → hneď
        film.zvol_titulky(&mut p, &mut s, Some("emb_f_4".into()), "volba");
        assert_eq!(titulky_v(&film, &mut p, &mut s, 0, 1400), ["Dobrý deň"], "ASS hneď po prepnutí");
        assert!(titulky_v(&film, &mut p, &mut s, 0, 2300).is_empty(), "po konci udalosti nič");
        // PGS anglicky – obrazové titulky zapnuté, segmenty zo súboru
        citaj_po(&mut p, 1900);
        film.zvol_titulky(&mut p, &mut s, Some("emb_f_5".into()), "volba");
        citaj_po(&mut p, 2600);
        titulky_v(&film, &mut p, &mut s, 0, 2100);
        assert!(s.tit.pgs().is_some(), "PGS zo súboru");
        assert!(
            matches!(&film.vnutorne_titulky.borrow().as_ref().unwrap().obsah, ObsahTitulkov::Pgs(v) if v.len() == 2)
        );
        // späť SubRip a posun na 3,5 s: titulky sa obnovia z paketov po posune
        film.zvol_titulky(&mut p, &mut s, Some("emb_f_3".into()), "volba");
        p.posun(3_500_000_000, Posun::KlucovyPred).unwrap();
        citaj_po(&mut p, 4300);
        assert_eq!(titulky_v(&film, &mut p, &mut s, 1, 4200), ["Druhý titulok"], "po posune");
        // vypnuté
        assert_eq!(film.zvol_titulky(&mut p, &mut s, None, "volba"), None);
        assert!(titulky_v(&film, &mut p, &mut s, 1, 4300).is_empty());
    }

    // ------------------------------------------------------------------------------------------------ H223

    /// **H223:** pôvodný súbor MKV filmu `sekund` s pre HLS: obraz, titulky SubRip česky (stopa 1: „S<n>“ od
    /// n × 5 s + 0,5 s na 2 s) a ASS slovensky (stopa 2: „A<n>“ od n × 5 s + 1 s na 1,5 s); `SeekHead` a `Cues` aj
    /// pre titulky s `CueRelativePosition` (ako mkvmerge).
    fn povodny_mkv(sekund: u64) -> Vec<u8> {
        use mkv_skusobny::*;
        let ass_hlavicka = "[Script Info]\nScriptType: v4.00+\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize\n\
                            Style: Default,Arial,40\n\n[Events]\n";
        let hlavicka = spoj(&[
            info(1_000_000, sekund as f64 * 1000.0),
            stopy(&[
                stopa(1, 1, "V_MPEG4/ISO/AVC", &[video(320, 240)]),
                stopa(2, 0x11, "S_TEXT/UTF8", &[text(0x22B59C, "cze")]),
                stopa(
                    3,
                    0x11,
                    "S_TEXT/ASS",
                    &[text(0x22B59C, "slo"), prvok(0x63A2, ass_hlavicka.as_bytes())],
                ),
            ]),
        ]);
        let mut dlzka_sh = seek_head(&[(0x1C53BB6B, 0)]).len();
        loop {
            let mut obsah = hlavicka.clone();
            let mut body: Vec<(u64, u64, u64, Option<u64>)> = Vec::new();
            for z in 0..sekund {
                let p = (dlzka_sh + obsah.len()) as u64;
                let mut c = vec![uint(0xE7, z * 1000), simple(1, 0, true, &vec![z as u8; 16 << 10])];
                body.push((z * 1000, 1, p, None));
                if z % 5 == 0 {
                    let n = z / 5;
                    let rel = c.iter().map(Vec::len).sum::<usize>() as u64;
                    c.push(blok_s_trvanim(2, 500, 2000, format!("S{n}").as_bytes()));
                    body.push((z * 1000 + 500, 2, p, Some(rel)));
                    let rel = c.iter().map(Vec::len).sum::<usize>() as u64;
                    let a = format!("{n},0,Default,,0,0,0,,A{n}");
                    c.push(blok_s_trvanim(3, 1000, 1500, a.as_bytes()));
                    body.push((z * 1000 + 1000, 3, p, Some(rel)));
                }
                obsah.extend(prvok(0x1F43B675, &spoj(&c)));
            }
            let sh = seek_head(&[(0x1C53BB6B, (dlzka_sh + obsah.len()) as u64)]);
            if sh.len() != dlzka_sh {
                dlzka_sh = sh.len();
                continue;
            }
            let b: Vec<Vec<u8>> = body
                .iter()
                .map(|&(c, st, p, r)| {
                    let mut poz = vec![uint(0xF7, st), uint(0xF1, p)];
                    poz.extend(r.map(|r| uint(0xF0, r)));
                    prvok(0xBB, &spoj(&[uint(0xB3, c), prvok(0xB7, &spoj(&poz))]))
                })
                .collect();
            obsah.extend(prvok(0x1C53BB6B, &spoj(&b)));
            let mut d = sh;
            d.extend(obsah);
            return spoj(&[ebml("matroska"), segment(&d)]);
        }
    }

    /// **H223:** skúšobný server pôvodného súboru s rozsahmi (`bytes=od-` aj `bytes=od-po`, RFC 9110 §14); počíta
    /// požiadavky; `chyba` = každá požiadavka 404.
    fn server_rozsahov(
        data: Vec<u8>,
    ) -> (u16, Arc<std::sync::atomic::AtomicUsize>, Arc<std::sync::atomic::AtomicBool>) {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let (data, poziadavky, chyba) =
            (Arc::new(data), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
        let (p2, c2) = (poziadavky.clone(), chyba.clone());
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let (d, p, c) = (data.clone(), p2.clone(), c2.clone());
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut s = s;
                    loop {
                        let (mut od, mut po) = (0usize, d.len() - 1);
                        let mut riadok = String::new();
                        if r.read_line(&mut riadok).unwrap_or(0) == 0 {
                            return;
                        }
                        loop {
                            let mut h = String::new();
                            if r.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                                break;
                            }
                            if let Some(v) = h.to_ascii_lowercase().strip_prefix("range: bytes=") {
                                let (a, b) = v.trim().split_once('-').unwrap_or(("0", ""));
                                od = a.parse().unwrap_or(0);
                                po = b.parse().unwrap_or(d.len() - 1).min(d.len() - 1);
                            }
                        }
                        p.fetch_add(1, Ordering::Relaxed);
                        if c.load(Ordering::Relaxed) {
                            let _ = write!(s, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                            continue;
                        }
                        let _ = write!(
                            s,
                            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {od}-{po}/{}\r\n\
                             Content-Length: {}\r\n\r\n",
                            d.len(),
                            po + 1 - od
                        );
                        if s.write_all(&d[od..=po]).is_err() {
                            return;
                        }
                    }
                });
            }
        });
        (port, poziadavky, chyba)
    }

    /// Úloha HLS s adresou pôvodného súboru: titulky SubRip (`emb_f_1`, vybrané) a ASS (`emb_f_2`) so súborom
    /// servera (`u`), pokračovanie od 20 s.
    fn uloha_hls_so_suborom(port: u16) -> UlohaS3 {
        let uloha = format!(
            "S3_ULOHA verzia=1 hls=1 dlzka_ms=600000 pokracovat_ms=20000 posun_prudu_ms=20000 dalsi=0\n\
             S3_TITULKY id=emb_f_1 jazyk=cze nazov=- kodek=subrip znaky=vu\n\
             S3_TITULKY id=emb_f_2 jazyk=slo nazov=- kodek=ass znaky=u\n\
             S3_ADRESA http://127.0.0.1:9/hls/master.m3u8\n\
             S3_SUBOR http://127.0.0.1:{port}/api/v1/stream/1?dl=1&sig=podpis\nS3_KONIEC\n"
        );
        UlohaS3::citaj(&mut std::io::Cursor::new(uloha.into_bytes())).unwrap()
    }

    /// Prúd HLS v skúške: kontajner bez titulkov z pamäte (titulky idú len z pôvodného súboru).
    fn prud_bez_titulkov() -> Prehravanie {
        let (d, _) = mkv_skusobny::typicky(3, true);
        let k = orchidea_media::kontajner::otvor(
            orchidea_media::zdroj::PametovyZdroj::novy(d),
            orchidea_media::limity::Limity::default(),
        )
        .unwrap();
        let bez_zvuku = orchidea_media::r5::SchopnostiHdmi::default();
        Prehravanie::otvor(k, &bez_zvuku, &orchidea_media::prehravanie::VolbyPrehravania::default()).unwrap()
    }

    /// Kolá titulkov v čase `ms` (po `posunov` posunoch), kým text nie je `cakany` (najviac 10 s).
    fn cakaj_titulok(
        film: &FilmS3,
        p: &mut Prehravanie,
        s: &mut StavOsd,
        posunov: u64,
        ms: u64,
        cakany: &[&str],
    ) {
        let od = Instant::now();
        loop {
            let t = titulky_v(film, p, s, posunov, ms);
            if t == cakany {
                return;
            }
            assert!(od.elapsed() < Duration::from_secs(10), "pri {ms} ms čakané {cakany:?}, je {t:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// **H223 (vlastník 11. 12. na 02: „Titulky sa musia prehrávať priamo zo súboru … neextrahovať ich mimo
    /// súbora“; denník 20:08–20:18: HLS kvôli E-AC-3, vložené titulky od servera, „Titulky sa pripravujú“ 2,9–39 s):**
    /// plán HLS s adresou pôvodného súboru – vložené SubRip a ASS z pôvodného MKV po rozsahoch (vlákno
    /// „lyra-titulky“), bez hlásenia „pripravujú sa“ a bez súboru od hostiteľa; pokračovanie od 20 s (čas filmu),
    /// pretáčanie v načítanom okne (5 min) bez nového sťahovania, za okno dočíta; prepnutie na ASS. Film 10 min
    /// (~10 MiB) – mimo prvého okna čítačky (4 MiB).
    #[test]
    fn h223_hls_titulky_z_povodneho_suboru() {
        let (port, poziadavky, _) = server_rozsahov(povodny_mkv(600));
        let (_tx, rx) = std::sync::mpsc::channel();
        let film = FilmS3::novy(
            uloha_hls_so_suborom(port),
            std::sync::mpsc::channel().1,
            std::sync::mpsc::channel().1,
            rx,
        )
        .unwrap();
        let mut p = prud_bez_titulkov();
        let mut s = stav_osd_titulkov(&film, &p);
        assert_eq!(film.stopa_titulkov(&p, Some("emb_f_1")), None, "prúd HLS stopu nemá");
        assert_eq!(film.stopa_suboru(Some("emb_f_1")), Some(1));
        let zdroj = film.zvol_titulky(&mut p, &mut s, Some("emb_f_1".into()), "start");
        assert_eq!(zdroj, Some("subor"), "zo súboru, nie od servera");
        assert!(film.cakanie_suboru.get().is_none(), "bez „Titulky sa pripravujú…“");
        assert_eq!(
            riadok_zmeny_titulkov(20_000, s.zvuk, s.titulky.as_deref(), false, zdroj),
            "S3_ZMENA poloha_ms=20000 zvuk=- titulky=emb_f_1 titulky_zdroj=subor",
            "hostiteľ nič nesťahuje"
        );
        assert!(titulky_v(&film, &mut p, &mut s, 0, 20_000).is_empty(), "žiadne hlásenie");
        cakaj_titulok(&film, &mut p, &mut s, 0, 20_600, &["S4"]);
        assert!(film.prvy_titulok.get().is_none(), "čas do prvého titulku ohlásený (zdroj=subor)");
        assert!(film.subor_titulkov.borrow().is_none(), "nič od hostiteľa");
        assert!(titulky_v(&film, &mut p, &mut s, 0, 22_600).is_empty(), "po trvaní (BlockDuration) nič");
        // pretáčanie späť na 15,6 s: okno [5,6 s; 315,6 s] je načítané (od 20 s: 10 s – 320 s, dávky po 24 paketov
        // s pokojom; počká sa, kým vlákno nespí) – načítané idú z pamäte vlákna, zo siete najviac okraj okna
        // (nové čítanie celej stopy by bolo 2 požiadavky × 62 paketov)
        let od = Instant::now();
        loop {
            let a = poziadavky.load(std::sync::atomic::Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(700));
            if poziadavky.load(std::sync::atomic::Ordering::Relaxed) == a {
                break;
            }
            assert!(od.elapsed() < Duration::from_secs(15), "okno sa nenačítalo");
        }
        let pred = poziadavky.load(std::sync::atomic::Ordering::Relaxed);
        cakaj_titulok(&film, &mut p, &mut s, 1, 15_600, &["S3"]);
        std::thread::sleep(Duration::from_millis(300));
        let c = film.citanie_suboru.borrow().as_ref().unwrap().statistika();
        let po = poziadavky.load(std::sync::atomic::Ordering::Relaxed);
        assert!(po <= pred + 4, "bez opakovaného sťahovania: {pred} → {po} ({c:?})");
        // za okno na 400,6 s – dočíta sa zo siete
        cakaj_titulok(&film, &mut p, &mut s, 2, 400_600, &["S80"]);
        assert!(poziadavky.load(std::sync::atomic::Ordering::Relaxed) > pred);
        // späť na 20,6 s – z pamäte vlákna
        cakaj_titulok(&film, &mut p, &mut s, 3, 20_600, &["S4"]);
        // ASS slovensky (iná stopa súboru) – hlavička z CodecPrivate, čas
        let zdroj = film.zvol_titulky(&mut p, &mut s, Some("emb_f_2".into()), "volba");
        assert_eq!(zdroj, Some("subor"));
        cakaj_titulok(&film, &mut p, &mut s, 3, 1_100, &["A0"]);
        cakaj_titulok(&film, &mut p, &mut s, 3, 6_100, &["A1"]);
        // vypnuté a znova SubRip: nové vlákno pre stopu 1
        assert_eq!(film.zvol_titulky(&mut p, &mut s, None, "volba"), None);
        assert!(titulky_v(&film, &mut p, &mut s, 3, 6_200).is_empty());
        film.zvol_titulky(&mut p, &mut s, Some("emb_f_1".into()), "volba");
        cakaj_titulok(&film, &mut p, &mut s, 3, 10_600, &["S2"]);
    }

    /// **H223:** čítanie pôvodného súboru zlyhá (server 404) → denník prečo a záloha: súbor od servera
    /// (`titulky_zdroj=server`, „Titulky sa pripravujú…“ ako doteraz), ďalšia voľba tej stopy rovno od servera;
    /// súbor od hostiteľa sa ukáže. Bez adresy súboru (priamy plán, starý hostiteľ) – ako doteraz.
    #[test]
    fn h223_zlyhanie_suboru_zaloha_od_servera() {
        let (port, _, chyba) = server_rozsahov(povodny_mkv(20));
        chyba.store(true, std::sync::atomic::Ordering::Relaxed);
        let (tx, rx) = std::sync::mpsc::channel();
        let film = FilmS3::novy(
            uloha_hls_so_suborom(port),
            std::sync::mpsc::channel().1,
            std::sync::mpsc::channel().1,
            rx,
        )
        .unwrap();
        let mut p = prud_bez_titulkov();
        let mut s = stav_osd_titulkov(&film, &p);
        assert_eq!(film.zvol_titulky(&mut p, &mut s, Some("emb_f_1".into()), "start"), Some("subor"));
        let od = Instant::now();
        while film.zlyhane_subory.borrow().is_empty() {
            assert!(od.elapsed() < Duration::from_secs(10), "chyba neprišla");
            titulky_v(&film, &mut p, &mut s, 0, 20_000);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(*film.zlyhane_subory.borrow(), [1]);
        assert_eq!(film.zdroj_titulkov(&s), Some("server"), "záloha od servera");
        assert!(film.cakanie_suboru.get().is_some());
        assert!(titulky_v(&film, &mut p, &mut s, 0, 20_100).is_empty(), "14. 12.: bez hlásenia");
        assert_eq!(film.stopa_suboru(Some("emb_f_1")), None, "ďalšia voľba rovno od servera");
        // hostiteľ pošle súbor servera
        tx.send(SuborTitulkov {
            id: "emb_f_1".into(),
            obsah: obsah_suboru(b"1\n00:00:20,500 --> 00:00:22,500\nZo servera\n").unwrap(),
        })
        .unwrap();
        film.prijmi_subory_titulkov(Some(&mut s));
        assert_eq!(titulky_v(&film, &mut p, &mut s, 0, 20_600), ["Zo servera"]);
        // bez S3_SUBOR (starý hostiteľ): HLS ako doteraz – súbor od servera
        let mut u = uloha_hls_so_suborom(port);
        u.adresa_suboru = None;
        let film = FilmS3::novy(
            u,
            std::sync::mpsc::channel().1,
            std::sync::mpsc::channel().1,
            std::sync::mpsc::channel().1,
        )
        .unwrap();
        let mut s = stav_osd_titulkov(&film, &p);
        assert_eq!(film.zvol_titulky(&mut p, &mut s, Some("emb_f_1".into()), "start"), Some("server"));
        assert!(film.citanie_suboru.borrow().is_none());
    }

    /// **H193:** MP4 (`tx3g`, ISO/IEC 14496-17) z pamäte – textová stopa kontajnera so vzorkami s trvaním (prázdna
    /// vzorka = medzera), id servera `emb_…_1`.
    #[test]
    fn h193_vlozene_titulky_mp4_tx3g() {
        use mkv_skusobny::mp4::{StopaMp4, avc1, subor};
        let tx3g = |t: &str| {
            let mut v = (t.len() as u16).to_be_bytes().to_vec();
            v.extend_from_slice(t.as_bytes());
            v
        };
        let obraz: Vec<_> =
            (0..75u32).map(|k| (nal_avcc(k % 25 == 0, k as u8), 40, 0, k % 25 == 0)).collect();
        let text =
            vec![(tx3g(""), 1000, 0, true), (tx3g("Titulok MP4"), 1500, 0, true), (tx3g(""), 500, 0, true)];
        let mut d = subor(
            &[
                StopaMp4 {
                    id: 1,
                    video: true,
                    mierka: 1000,
                    vzorky: obraz,
                    vzoriek_v_kusku: 5,
                    uprava: None,
                    zaznam: avc1(),
                },
                StopaMp4 {
                    id: 2,
                    video: false,
                    mierka: 1000,
                    vzorky: text,
                    vzoriek_v_kusku: 1,
                    uprava: None,
                    zaznam: (*b"tx3g", vec![0u8; 46]),
                },
            ],
            false,
            false,
            false,
        );
        // zapisovač pozná len obraz a zvuk – obsluha stopy textu (`hdlr` „sbtl“)
        let i = d.windows(4).position(|w| w == b"soun").unwrap();
        d[i..i + 4].copy_from_slice(b"sbtl");
        let k = orchidea_media::kontajner::otvor(
            orchidea_media::zdroj::PametovyZdroj::novy(d),
            orchidea_media::limity::Limity::default(),
        )
        .unwrap();
        assert_eq!(k.stopy()[1].kodek, orchidea_media::Kodek::TextUtf8);
        let uloha = "S3_ULOHA verzia=1 hls=0 dlzka_ms=3000 pokracovat_ms=- posun_prudu_ms=- dalsi=0\n\
                     S3_TITULKY id=emb_f_1 jazyk=cze nazov=- znaky=-\n\
                     S3_ADRESA http://127.0.0.1:9/x\nS3_KONIEC\n";
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(uloha.as_bytes().to_vec())).unwrap();
        let film = FilmS3::novy(
            u,
            std::sync::mpsc::channel().1,
            std::sync::mpsc::channel().1,
            std::sync::mpsc::channel().1,
        )
        .unwrap();
        let bez_zvuku = orchidea_media::r5::SchopnostiHdmi::default();
        let mut p =
            Prehravanie::otvor(k, &bez_zvuku, &orchidea_media::prehravanie::VolbyPrehravania::default())
                .unwrap();
        let mut s = stav_osd_titulkov(&film, &p);
        assert_eq!(film.zvol_titulky(&mut p, &mut s, Some("emb_f_1".into()), "start"), Some("subor"));
        citaj_po(&mut p, 2000);
        assert!(titulky_v(&film, &mut p, &mut s, 0, 900).is_empty());
        assert_eq!(titulky_v(&film, &mut p, &mut s, 0, 1200), ["Titulok MP4"]);
        assert!(titulky_v(&film, &mut p, &mut s, 0, 2600).is_empty(), "po trvaní vzorky nič");
    }

    fn stopa_tit(
        id: &str,
        jazyk: Option<&str>,
        sdh: bool,
        vynutene: bool,
    ) -> orchidea_tv::s3::StopaTitulkovOsd {
        orchidea_tv::s3::StopaTitulkovOsd {
            id: id.into(),
            nazov: None,
            jazyk: jazyk.map(Into::into),
            sdh,
            vynutene,
        }
    }

    /// **H193 (vlastník 10. 12. 17:57–18:03):** zvuk nie CZ/SK → plné CZ, inak SK, inak EN → jazyk zvuku (radšej
    /// bez SDH); zvuk CZ/SK → len vynútené CZ, inak SK, inak nič; jazyk zvuku nevedno → nič sa nemení.
    #[test]
    fn h193_automatika_titulkov_k_zvuku() {
        let stopy = [
            stopa_tit("cz_sdh", Some("cze"), true, false),
            stopa_tit("cz", Some("ces"), false, false),
            stopa_tit("cz_n", Some("cze"), false, true),
            stopa_tit("sk", Some("slk"), false, false),
            stopa_tit("sk_n", Some("slo"), false, true),
            stopa_tit("en", Some("eng"), false, false),
            stopa_tit("fr", Some("fre"), false, false),
        ];
        let id = |j: Option<&str>, st: &[orchidea_tv::s3::StopaTitulkovOsd]| titulky_k_zvuku(j, st);
        assert_eq!(id(Some("eng"), &stopy), Some(Some("cz".into())), "cudzí zvuk → plné CZ bez SDH");
        assert_eq!(id(Some("fre"), &stopy[3..]), Some(Some("sk".into())), "bez CZ → SK");
        assert_eq!(id(Some("fre"), &stopy[5..]), Some(Some("en".into())), "bez CZ/SK → EN");
        assert_eq!(id(Some("fre"), &stopy[6..]), Some(Some("fr".into())), "potom jazyk zvuku");
        assert_eq!(id(Some("cze"), &stopy), Some(Some("cz_n".into())), "CZ zvuk → len vynútené CZ");
        assert_eq!(id(Some("slk"), &stopy), Some(Some("sk_n".into())), "SK zvuk → vynútené SK");
        assert_eq!(id(Some("cs"), &stopy[3..]), Some(Some("sk_n".into())), "CZ zvuk bez vynútených CZ → SK");
        assert_eq!(id(Some("cs"), &stopy[..2]), Some(None), "bez vynútených → vypnuté");
        assert_eq!(id(Some("ger"), &stopy[..1]), Some(Some("cz_sdh".into())), "SDH, keď iné CZ nie sú");
        assert_eq!(id(None, &stopy), None, "jazyk zvuku nevedno");
        assert_eq!(id(Some("und"), &stopy), None);
    }

    /// **H193:** zmena zvuku počas filmu: anglický → hneď plné CZ (zo súboru) a značka v OSD; český → len vynútené
    /// CZ (externé – súbor od hostiteľa: „Titulky sa pripravujú…“, voľba ostáva, kým súbor nepríde); ručná voľba
    /// platí do ďalšej zmeny zvuku.
    #[test]
    fn h193_automatika_pri_zmene_zvuku_a_externe_so_zdrzanim() {
        let port = server(mkv_s_titulkami());
        let uloha = format!(
            "S3_ULOHA verzia=1 hls=0 dlzka_ms=6000 pokracovat_ms=- posun_prudu_ms=- dalsi=0\n\
             S3_ZVUK index=1 jazyk=cze nazov=- kodek=flac kanaly=2 znaky=v\n\
             S3_ZVUK index=2 jazyk=eng nazov=- kodek=flac kanaly=2 znaky=-\n\
             S3_TITULKY id=emb_f_3 jazyk=cze nazov=- znaky=-\n\
             S3_TITULKY id=ext_9 jazyk=cze nazov=- znaky=n\n\
             S3_TITULKY id=emb_f_5 jazyk=eng nazov=- znaky=-\n\
             S3_ADRESA http://127.0.0.1:{port}/api/v1/stream/1?uid=1&exp=9&sig=podpis\nS3_KONIEC\n"
        );
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(uloha.into_bytes())).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let film = FilmS3::novy(u, std::sync::mpsc::channel().1, std::sync::mpsc::channel().1, rx).unwrap();
        let k = film.otvor().unwrap();
        let bez_zvuku = orchidea_media::r5::SchopnostiHdmi::default();
        let mut p =
            Prehravanie::otvor(k, &bez_zvuku, &orchidea_media::prehravanie::VolbyPrehravania::default())
                .unwrap();
        let mut s = stav_osd_titulkov(&film, &p);
        // ASS slovensky (stopa súboru navyše, `kontajner:3`) ponúknutá v OSD
        assert!(s.osd.stopy_titulkov().iter().any(|t| t.id == "kontajner:3"));
        citaj_po(&mut p, 1300);
        // zvuk → anglický: hneď plné CZ zo súboru
        s.zvuk = Some(2);
        film.titulky_po_zmene_zvuku(&mut p, &mut s);
        assert_eq!(s.titulky.as_deref(), Some("emb_f_3"));
        assert_eq!(film.zdroj_titulkov(&s), Some("subor"));
        assert_eq!(titulky_v(&film, &mut p, &mut s, 0, 1300), ["Ahoj svet"]);
        // ručná voľba (ASS) ostáva, kým sa zvuk nezmení
        film.zvol_titulky(&mut p, &mut s, Some("kontajner:3".into()), "volba");
        assert_eq!(titulky_v(&film, &mut p, &mut s, 0, 1400), ["Dobrý deň"]);
        // zvuk → český: len vynútené CZ (externé) – čaká sa na súbor s hlásením
        s.zvuk = Some(1);
        film.titulky_po_zmene_zvuku(&mut p, &mut s);
        assert_eq!(s.titulky.as_deref(), Some("ext_9"));
        assert_eq!(film.zdroj_titulkov(&s), Some("server"));
        assert!(film.cakanie_suboru.get().is_some());
        // 14. 12.: bez hlásenia „Titulky sa pripravujú…“ (vlastník 13. 12.)
        assert!(titulky_v(&film, &mut p, &mut s, 0, 1500).is_empty());
        assert_eq!(s.titulky.as_deref(), Some("ext_9"), "voľba ostáva zapnutá");
        // súbor prišiel neskôr (server meškal) – hlásenie preč, titulky zo súboru
        let srt = b"1\n00:00:01,000 --> 00:00:03,000\nVynutene\n";
        tx.send(SuborTitulkov { id: "ext_9".into(), obsah: obsah_suboru(srt).unwrap() }).unwrap();
        film.prijmi_subory_titulkov(Some(&mut s));
        assert!(film.cakanie_suboru.get().is_none());
        assert_eq!(titulky_v(&film, &mut p, &mut s, 0, 1600), ["Vynutene"]);
        // iná voľba bez súboru – nič sa nekreslí, voľba ostáva
        film.zvol_titulky(&mut p, &mut s, Some("ext_8".into()), "volba");
        assert!(titulky_v(&film, &mut p, &mut s, 0, 1700).is_empty());
        assert_eq!(s.titulky.as_deref(), Some("ext_8"));
    }

    /// **H193:** index stopy pre jadro pri obale voľby zvuku (zvukové stopy zlúčené do jednej na mieste prvej) a id
    /// vloženej stopy servera.
    #[test]
    fn h193_index_jadra_a_id_vlozenej() {
        assert_eq!(index_jadra(3, &[]), Some(3));
        assert_eq!(index_jadra(3, &[1, 2]), Some(2));
        assert_eq!(index_jadra(0, &[1, 2]), Some(0));
        assert_eq!(index_jadra(5, &[1, 3]), Some(4));
        assert_eq!(index_jadra(2, &[1, 3]), Some(2));
        assert_eq!(index_jadra(1, &[1, 3]), None);
        assert_eq!(index_prudu_vlozenych("emb_01a2_3"), Some(3));
        assert_eq!(index_prudu_vlozenych("emb_3"), None);
        assert_eq!(index_prudu_vlozenych("ext_3"), None);
        assert_eq!(
            riadok_zmeny_titulkov(5, Some(1), Some("kontajner:2"), true, Some("subor")),
            "S3_ZMENA poloha_ms=5 zvuk=1 titulky=- prehravac=1"
        );
        assert_eq!(
            riadok_zmeny_titulkov(5, None, Some("emb_a_4"), false, Some("server")),
            "S3_ZMENA poloha_ms=5 zvuk=- titulky=emb_a_4 titulky_zdroj=server"
        );
    }

    /// **H199 (kontrola H197 D1):** MKV [H264, FLAC cze, VobSub cze, SubRip cze] – VobSub prehrávač nevie dekódovať.
    fn mkv_vobsub_a_srt() -> Vec<u8> {
        use mkv_skusobny::*;
        let avcc = vec![1u8, 0x64, 0, 0x28, 0xFF, 0xE1, 0, 4, 0x67, 0x64, 0, 0x28, 1, 0, 3, 0x68, 0xEE, 0x3C];
        let hlavicka = spoj(&[
            info(1_000_000, 2000.0),
            stopy(&[
                stopa(1, 1, "V_MPEG4/ISO/AVC", &[prvok(0x63A2, &avcc), video(320, 240)]),
                stopa(2, 2, "A_FLAC", &[zvuk(48000.0, 2), text(0x22B59C, "cze")]),
                stopa(3, 0x11, "S_VOBSUB", &[text(0x22B59C, "cze")]),
                stopa(4, 0x11, "S_TEXT/UTF8", &[text(0x22B59C, "cze")]),
            ]),
        ]);
        let mut zhluky = Vec::new();
        let mut polohy = Vec::new();
        let mut poloha = hlavicka.len() as u64;
        for z in 0..2u64 {
            let mut bloky = Vec::new();
            for k in 0..25i64 {
                let t = (k * 40) as i16;
                bloky.push(simple(1, t, k == 0, &nal_avcc(k == 0, (z * 25 + k as u64) as u8)));
                bloky.push(simple(2, t, true, &[0xC5, k as u8]));
                if z == 0 && k == 10 {
                    bloky.push(blok_s_trvanim(4, t, 1500, "Plné titulky".as_bytes()));
                }
            }
            let zh = zhluk(z * 1000, &bloky);
            polohy.push(poloha);
            poloha += zh.len() as u64;
            zhluky.push(zh);
        }
        let mut obsah = hlavicka;
        obsah.extend(spoj(&zhluky));
        let body: Vec<_> = polohy.iter().enumerate().map(|(i, &p)| (i as u64 * 1000, 1, p)).collect();
        obsah.extend(cues(&body));
        spoj(&[ebml("matroska"), segment(&obsah)])
    }

    /// **H199 (kontrola H197 D1):** stopa servera `emb_…_<n>` sedí na VobSub v jazyku plánu, ktorú prehrávač nevie
    /// dekódovať → titulky od servera (`titulky_zdroj=server`), nie potichu SubRip v tom istom jazyku (vynútené
    /// VobSub by sa ukázali ako plné SubRip). Index mimo stôp ani zvuková stopa nič nerozbijú.
    #[test]
    fn h199_vobsub_a_srt_rovnaky_jazyk() {
        let port = server(mkv_vobsub_a_srt());
        let uloha = format!(
            "S3_ULOHA verzia=1 hls=0 dlzka_ms=2000 pokracovat_ms=- posun_prudu_ms=- dalsi=0\n\
             S3_ZVUK index=1 jazyk=cze nazov=- kodek=flac kanaly=2 znaky=v\n\
             S3_TITULKY id=emb_f_2 jazyk=cze nazov=- znaky=n\n\
             S3_TITULKY id=emb_f_3 jazyk=cze nazov=- znaky=-\n\
             S3_ADRESA http://127.0.0.1:{port}/api/v1/stream/1?uid=1&exp=9&sig=podpis\nS3_KONIEC\n"
        );
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(uloha.into_bytes())).unwrap();
        let (_tx, rx) = std::sync::mpsc::channel();
        let film = FilmS3::novy(u, std::sync::mpsc::channel().1, std::sync::mpsc::channel().1, rx).unwrap();
        let k = film.otvor().unwrap();
        let bez_zvuku = orchidea_media::r5::SchopnostiHdmi::default();
        let mut p =
            Prehravanie::otvor(k, &bez_zvuku, &orchidea_media::prehravanie::VolbyPrehravania::default())
                .unwrap();
        assert_eq!(p.stopy().len(), 4);
        assert_eq!(p.stopy()[2].kodek, orchidea_media::Kodek::VobSub);
        assert_eq!(film.stopa_titulkov(&p, Some("emb_f_2")), None, "VobSub bez dekodéra – od servera");
        assert_eq!(film.stopa_titulkov(&p, Some("emb_f_3")), Some(3), "SubRip zo súboru");
        assert_eq!(film.stopa_titulkov(&p, Some("emb_f_1")), None, "zvuková stopa nie");
        assert_eq!(
            film.stopa_titulkov(&p, Some("emb_f_9")),
            None,
            "index mimo stôp (jediná CZ by bola SubRip, ale tá má vlastnú stopu servera)"
        );
        let mut s = stav_osd_titulkov(&film, &p);
        citaj_po(&mut p, 300);
        assert_eq!(film.zvol_titulky(&mut p, &mut s, Some("emb_f_2".into()), "volba"), Some("server"));
        assert!(film.vnutorne_titulky.borrow().is_none(), "nič zo súboru");
        assert!(film.cakanie_suboru.get().is_some(), "čaká sa na súbor servera");
        assert_eq!(film.zvol_titulky(&mut p, &mut s, Some("emb_f_3".into()), "volba"), Some("subor"));
        citaj_po(&mut p, 600);
        assert_eq!(titulky_v(&film, &mut p, &mut s, 0, 600), ["Plné titulky"]);
    }

    /// **H199 (kontrola H197 D3):** OK v zozname zvuku na tej istej stope nič nemení – titulky zvolené ručne
    /// ostávajú, žiadny riadok `S3_ZMENA` (hostiteľ nový plán nežiada); zmena zvuku automatiku spustí.
    #[test]
    fn h199_ok_na_tom_istom_zvuku_nemeni_titulky() {
        let port = server(mkv_s_titulkami());
        let uloha = format!(
            "S3_ULOHA verzia=1 hls=0 dlzka_ms=6000 pokracovat_ms=- posun_prudu_ms=- dalsi=0\n\
             S3_ZVUK index=1 jazyk=cze nazov=- kodek=flac kanaly=2 znaky=v\n\
             S3_ZVUK index=2 jazyk=eng nazov=- kodek=flac kanaly=2 znaky=-\n\
             S3_TITULKY id=emb_f_3 jazyk=cze nazov=- znaky=-\n\
             S3_TITULKY id=emb_f_5 jazyk=eng nazov=- znaky=-\n\
             S3_ADRESA http://127.0.0.1:{port}/api/v1/stream/1?uid=1&exp=9&sig=podpis\nS3_KONIEC\n"
        );
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(uloha.into_bytes())).unwrap();
        let h = HlasenieS3::z_ulohy(&u);
        let (_tx, rx) = std::sync::mpsc::channel();
        let film = FilmS3::novy(u, std::sync::mpsc::channel().1, std::sync::mpsc::channel().1, rx).unwrap();
        let k = film.otvor().unwrap();
        let bez_zvuku = orchidea_media::r5::SchopnostiHdmi::default();
        let mut p =
            Prehravanie::otvor(k, &bez_zvuku, &orchidea_media::prehravanie::VolbyPrehravania::default())
                .unwrap();
        let mut s = stav_osd_titulkov(&film, &p);
        citaj_po(&mut p, 1300);
        assert_eq!(s.zvuk, Some(1));
        // český zvuk, vlastník ručne zapne plné CZ titulky
        film.zvol_titulky(&mut p, &mut s, Some("emb_f_3".into()), "volba");
        // OK na tej istej českej stope (pozrieť druh zvuku): nič sa nemení
        assert_eq!(film.zmena_zvuku(&mut p, &mut s, Some(1), &h, 1300), None);
        assert_eq!(s.titulky.as_deref(), Some("emb_f_3"), "ručná voľba ostáva");
        assert_eq!(titulky_v(&film, &mut p, &mut s, 0, 1300), ["Ahoj svet"]);
        // zmena na anglický zvuk: automatika (plné CZ) a riadok pre hostiteľa
        let r = film.zmena_zvuku(&mut p, &mut s, Some(2), &h, 1300).expect("zmena zvuku");
        assert!(r.starts_with("S3_ZMENA poloha_ms=1300 zvuk=2 titulky=emb_f_3"), "{r}");
        assert_eq!(s.zvuk, Some(2));
        // späť na český: len vynútené CZ – žiadne nie sú → vypnuté
        let r = film.zmena_zvuku(&mut p, &mut s, Some(1), &h, 1300).expect("zmena zvuku");
        assert!(r.starts_with("S3_ZMENA poloha_ms=1300 zvuk=1 titulky=-"), "{r}");
        assert_eq!(s.titulky, None);
    }

    /// **H199 (kontrola H197 d3):** stopy kontajnera navyše – vynútené a SDH najprv podľa príznakov kontajnera
    /// (Matroska `FlagForced`, `FlagHearingImpaired`), meno len ako záloha.
    #[test]
    fn h199_vynutene_a_sdh_podla_priznakov_kontajnera() {
        use orchidea_media::{Kodek, Stopa};
        let zl = orchidea_media::cas::zakladna_90k();
        let titulky = |vynutena: bool, nepocujuci: bool, meno: Option<&str>| {
            let mut t = Stopa::nova(2, Kodek::TextUtf8, zl);
            t.druh = orchidea_media::DruhStopy::Titulky;
            (t.vynutena, t.pre_nepocujucich, t.meno) = (vynutena, nepocujuci, meno.map(str::to_string));
            t
        };
        let stopy = vec![
            Stopa::nova(1, Kodek::Hevc, zl),
            titulky(true, false, None),
            titulky(false, true, Some("Čeština")),
            titulky(false, false, Some("Forced")),
            titulky(false, false, None),
        ];
        let mut t = Vec::new();
        stopy_kontajnera_navyse(&stopy, &[], &mut t);
        let v: Vec<(bool, bool)> = t.iter().map(|x| (x.vynutene, x.sdh)).collect();
        assert_eq!(v, [(true, false), (false, true), (true, false), (false, false)]);
    }

    /// H408: segment `k` filmu (1 s): obraz H.264 a zvukové stopy AAC (PID, jazyk ISO 639-2, výplň rámcov) v tom
    /// istom MPEG-TS; bez stôp zvuku len obraz, bez obrazu (`obraz = false`) len zvuk (zvukové vydanie).
    fn h408_segment(k: u64, obraz: bool, zvuky: &[(u16, &str, u8)]) -> Vec<u8> {
        let zac: u64 = 900_000;
        let mut z = ts_skusobny::Zapisovac::novy(188);
        z.pat(&[(1, 0x1000)]);
        let mut toky: Vec<(u8, u16, Vec<u8>)> = Vec::new();
        if obraz {
            toky.push((0x1B, 0x100, vec![]));
        }
        for (pid, jazyk, _) in zvuky {
            let j = jazyk.as_bytes();
            toky.push((0x0F, *pid, vec![0x0A, 4, j[0], j[1], j[2], 0]));
        }
        z.pmt(0x1000, 1, &[], &toky);
        let mut ramec = (k * 48_000).div_ceil(1024);
        let koniec = ((k + 1) * 48_000).div_ceil(1024);
        for s in 0..25 {
            let t = zac + (k * 25 + s) * 3600;
            if obraz {
                z.pes(0x100, 0xE0, Some(t), Some(t), s == 0, &ts_skusobny::h264(s == 0, 300, s as u8), false);
            }
            while ramec < koniec && zac + ramec * 1920 < t + 3600 {
                for (pid, _, v) in zvuky {
                    z.pes(
                        *pid,
                        0xC0,
                        Some(zac + ramec * 1920),
                        None,
                        true,
                        &ts_skusobny::adts(200, *v),
                        true,
                    );
                }
                ramec += 1;
            }
        }
        z.data
    }

    /// H408: mediálny zoznam VOD so 4 segmentmi po 1 s (`<predpona><k>.ts`).
    fn h408_medialny(predpona: &str) -> Vec<u8> {
        let mut t = String::from(
            "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n",
        );
        for k in 0..4 {
            t += &format!("#EXTINF:1.000,\n{predpona}{k}.ts\n");
        }
        (t + "#EXT-X-ENDLIST\n").into_bytes()
    }

    /// H408: film IPTV bez servera cez HLS z adresy `/movie/m/h/7.m3u8` skúšobného servera s poradím jazykov
    /// krabičky – ako ho dostane proces prehrávača na vstupe.
    fn h408_film(port: u16, jazyky: &str) -> FilmS3 {
        let uloha = format!(
            "S3_ULOHA verzia=1 hls=1 dlzka_ms=4000 pokracovat_ms=- posun_prudu_ms=- dalsi=0\n\
             S3_NAZOV nazov=Film podnazov=-\nS3_ADRESA http://127.0.0.1:{port}/movie/m/h/7.m3u8\n\
             S3_BEZ_SERVERA 1\nS3_PORADIE_JAZYKOV jazyky={jazyky}\nS3_KONIEC\n"
        );
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(uloha.into_bytes())).unwrap();
        assert!(u.hls && u.bez_servera && !u.vyber.kvalita_4k);
        FilmS3::novy(
            u,
            std::sync::mpsc::channel().1,
            std::sync::mpsc::channel().1,
            std::sync::mpsc::channel().1,
        )
        .unwrap()
    }

    /// H408: stav OSD filmu bez plánu servera (ako v `kolo_osd`) – zvuk na výber z kontajnera.
    fn h408_stav_osd(film: &FilmS3, p: &Prehravanie) -> StavOsd {
        let mut s = stav_osd_titulkov(film, p);
        let mut udaje = udaje_osd(&film.uloha);
        if let Some((zvuk, vybrany)) = film.zvuk_bez_planu(p) {
            udaje.zvuk = zvuk;
            udaje.zvuk_vybrany = vybrany;
        }
        s.zvuk = udaje.zvuk_vybrany.and_then(|i| udaje.zvuk.get(i)).and_then(|z| z.prud);
        s.osd = OsdS3::z_udajov(orchidea_vzhlad::miery::StupnicaTv::REFERENCNA, udaje);
        s
    }

    /// Televízor so stereo LPCM (ako 02 X96) – jadro otvorí zvuk vlastným dekodérom.
    fn h408_tv_stereo() -> orchidea_media::r5::SchopnostiHdmi {
        use orchidea_media::r5::FormatVzoriekHdmi;
        orchidea_media::r5::SchopnostiHdmi {
            formaty: vec![FormatVzoriekHdmi::S32Le, FormatVzoriekHdmi::S16Le],
            max_kanalov: 2,
            frekvencie: vec![44_100, 48_000],
            max_bitov: 24,
            priechod_ac3: false,
            priechod_eac3: false,
            oneskorenie_tv_ns: None,
        }
    }

    /// **H408 (vlastník 24. 12. na X96: „film ide ale zvuk nie“, „v prehrávači nevidím prepínanie ani informácie
    /// o zvuku“):** film IPTV bez servera cez HLS – hlavný zoznam so zvukovými vydaniami en (`DEFAULT=YES`) a cs,
    /// variant len s obrazom. Prehrávač má voľbu zvuku aj pri HLS, jadro hrá zvuk vydania podľa jazykov krabičky
    /// (cs), OSD ponúka obe vydania s označeným hrajúcim, riadok `FILM_ZVUK` hovorí, čo sa vybralo, a zmena
    /// v OSD ide kontajneru (bez posunu, bez nového plánu). Predtým: voľba zvuku pri HLS nebola, OSD zvuk
    /// neukazovalo a o zvuku nebol v denníku ani riadok.
    #[test]
    fn h408_film_iptv_hls_vydania_v_osd_a_dennik() {
        let hlavny = "#EXTM3U\n#EXT-X-VERSION:4\n\
            #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",LANGUAGE=\"en\",NAME=\"English\",DEFAULT=YES,CHANNELS=\"2\",URI=\"en/index.m3u8\"\n\
            #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",LANGUAGE=\"cs\",NAME=\"Cesky\",DEFAULT=NO,CHANNELS=\"2\",URI=\"cs/index.m3u8\"\n\
            #EXT-X-STREAM-INF:BANDWIDTH=2500000,RESOLUTION=1280x720,CODECS=\"avc1.64001f,mp4a.40.2\",AUDIO=\"a\"\n\
            obraz/index.m3u8\n";
        let koren = "/movie/m/h/";
        let mut subory = vec![
            (format!("{koren}7.m3u8"), hlavny.as_bytes().to_vec()),
            (format!("{koren}obraz/index.m3u8"), h408_medialny("o")),
            (format!("{koren}en/index.m3u8"), h408_medialny("z")),
            (format!("{koren}cs/index.m3u8"), h408_medialny("z")),
        ];
        for k in 0..4 {
            subory.push((format!("{koren}obraz/o{k}.ts"), h408_segment(k, true, &[])));
            subory.push((format!("{koren}en/z{k}.ts"), h408_segment(k, false, &[(0x101, "eng", 0xE7)])));
            subory.push((format!("{koren}cs/z{k}.ts"), h408_segment(k, false, &[(0x101, "cze", 0xC5)])));
        }
        let film = h408_film(server_suborov(subory), "cs,sk,en,povodny");
        let v = film.volba_zvuku.clone().expect("bez servera má voľbu zvuku aj pri HLS");
        assert_eq!(v.poradie(), ["cs", "sk", "en", "povodny"]);
        let k = film.otvor().unwrap();
        let p = Prehravanie::otvor(
            k,
            &h408_tv_stereo(),
            &orchidea_media::prehravanie::VolbyPrehravania::default(),
        )
        .unwrap();
        assert_eq!(p.info().zvuk.as_ref().map(|z| z.kodek.clone()), Some(orchidea_media::Kodek::Aac));
        // OSD: dve vydania, označené české (hrá)
        let (zvuk, vybrany) = film.zvuk_bez_planu(&p).expect("zvuk pre OSD");
        let riadky: Vec<_> =
            zvuk.iter().map(|z| (z.prud, z.jazyk.as_deref(), z.kodek.as_deref(), z.kanaly)).collect();
        // H451: kodek len hrajúceho vydania (zoznam kodek vydania neuvádza – predtým mali všetky kodek hrajúceho)
        assert_eq!(
            riadky,
            [(Some(0), Some("en"), None, Some(2)), (Some(1), Some("cs"), Some("aac"), Some(2))]
        );
        assert_eq!(vybrany, Some(1));
        assert_eq!(
            riadok_vyberu_zvuku(film.vyber_zvuku_do_dennika().as_ref(), film.volba_zvuku.as_deref(), &p),
            "FILM_ZVUK vyber=vydanie ponuknutych=2 vybrate=2 jazyk=cs dovod=jazyk neotvorenych=0 kodek=AAC \
             kanaly=2 vystup=stereo segmenty=ts hra=ano"
        );
        // zmena v OSD na angličtinu: žiadosť kontajneru (prepne vydanie sám), bez posunu a výmeny dekodéra
        let h = HlasenieS3::z_ulohy(&film.uloha);
        let mut bez_vymeny =
            |_: &orchidea_media::Stopa| -> Result<(), String> { panic!("vydanie HLS dekodér nemení") };
        assert_eq!(
            (film.jazyk_zvuku(0).as_deref(), film.jazyk_zvuku(1).as_deref()),
            (Some("en"), Some("cs"))
        );
        assert!(film.prepni_zvuk(1, &h, 1000, &mut bez_vymeny), "hrajúce vydanie – nič");
        assert_eq!(v.ciel(), Some(1));
        assert!(film.prepni_zvuk(0, &h, 1000, &mut bez_vymeny));
        assert_eq!(v.ciel(), Some(0), "žiadosť o vydanie en");
        assert!(film.prikazy.borrow().is_empty(), "bez posunu");
        assert!(!film.prepni_zvuk(5, &h, 1000, &mut bez_vymeny), "vydanie, ktoré nie je");
    }

    /// **H408:** film IPTV bez servera cez HLS so zvukom v segmentoch (mediálny zoznam, MPEG-TS s dvoma stopami AAC
    /// – česká a anglická): stopa podľa jazykov krabičky (tu angličtina prvá), jadro dostane jednu zvukovú stopu,
    /// OSD ponúka obe a zmena v OSD prepne stopu v prehrávači s posunom na tú istú polohu (ako H168). Film s jedinou
    /// stopou: OSD dostane jeden zvuk (tlačidlo zvuku ukazuje až pri dvoch – ako pri S3).
    #[test]
    fn h408_film_iptv_hls_stopy_v_segmentoch() {
        let koren = "/movie/m/h/";
        let film_so_stopami = |zvuky: &'static [(u16, &'static str, u8)], jazyky: &str| {
            let mut subory = vec![(format!("{koren}7.m3u8"), h408_medialny("s"))];
            for k in 0..4 {
                subory.push((format!("{koren}s{k}.ts"), h408_segment(k, true, zvuky)));
            }
            let film = h408_film(server_suborov(subory), jazyky);
            let k = film.otvor().unwrap();
            let p = Prehravanie::otvor(
                k,
                &h408_tv_stereo(),
                &orchidea_media::prehravanie::VolbyPrehravania::default(),
            )
            .unwrap();
            (film, p)
        };
        let (film, mut p) = film_so_stopami(&[(0x101, "cze", 0xC5), (0x102, "eng", 0xE7)], "en,povodny");
        let v = film.volba_zvuku.clone().unwrap();
        assert_eq!(p.stopy().iter().filter(|s| s.druh == orchidea_media::DruhStopy::Zvuk).count(), 1);
        let (zvuk, vybrany) = film.zvuk_bez_planu(&p).unwrap();
        let riadky: Vec<_> = zvuk.iter().map(|z| (z.prud, z.jazyk.as_deref(), z.kodek.as_deref())).collect();
        assert_eq!(riadky, [(Some(0), Some("cs"), Some("aac")), (Some(1), Some("en"), Some("aac"))]);
        assert_eq!(vybrany, Some(1));
        assert_eq!(
            riadok_vyberu_zvuku(film.vyber_zvuku_do_dennika().as_ref(), film.volba_zvuku.as_deref(), &p),
            "FILM_ZVUK vyber=stopa ponuknutych=2 vybrate=2 jazyk=en dovod=jazyk neotvorenych=0 kodek=AAC kanaly=2 \
             vystup=stereo segmenty=- hra=ano"
        );
        // zmena v OSD na češtinu: voľba v kontajneri a posun na tú istú polohu
        let h = HlasenieS3::z_ulohy(&film.uloha);
        let mut bez_vymeny = |_: &orchidea_media::Stopa| -> Result<(), String> {
            panic!("rovnaký kodek – dekodér ostáva")
        };
        assert!(film.prepni_zvuk(0, &h, 1500, &mut bez_vymeny));
        assert_eq!(v.ciel(), Some(0));
        assert!(
            matches!(film.prikazy.borrow().front(), Some(Prikaz::PosunNa(_))),
            "posun na polohu po prepnutí stopy"
        );
        assert!(!film.prepni_zvuk(2, &h, 1500, &mut bez_vymeny), "stopa, ktorá nie je");
        // voľba z OSD, ktorú prehrávač neprepne: hostiteľ filmu IPTV plán stôp nemá (nový prehrávač so stopou
        // nespustí) – OSD ostáva pri zvuku, ktorý hrá, hostiteľovi nejde nič
        let mut s = h408_stav_osd(&film, &p);
        assert_eq!(s.zvuk, Some(1), "OSD označuje hrajúcu angličtinu");
        assert_eq!(film.zmena_zvuku(&mut p, &mut s, Some(2), &h, 1500), None);
        assert_eq!(s.zvuk, Some(1));
        // voľba češtiny v OSD: stopu prepol prehrávač (`prehravac=1`)
        let r = film.zmena_zvuku(&mut p, &mut s, Some(0), &h, 1500).expect("zmena zvuku");
        assert!(r.starts_with("S3_ZMENA poloha_ms=1500 zvuk=0 ") && r.ends_with(" prehravac=1"), "{r}");
        assert_eq!(s.zvuk, Some(0));
        // jediná stopa: OSD dostane jeden zvuk – nie je čo prepínať (tlačidlo zvuku je až pri dvoch stopách)
        let (film, p) = film_so_stopami(&[(0x101, "slk", 0xC5)], "cs,sk,en,povodny");
        let (zvuk, vybrany) = film.zvuk_bez_planu(&p).unwrap();
        assert_eq!(zvuk.len(), 1);
        assert_eq!(
            (zvuk[0].prud, zvuk[0].jazyk.as_deref(), zvuk[0].kodek.as_deref()),
            (Some(0), Some("slk"), Some("aac"))
        );
        assert_eq!(vybrany, Some(0));
        assert_eq!(
            riadok_vyberu_zvuku(film.vyber_zvuku_do_dennika().as_ref(), film.volba_zvuku.as_deref(), &p),
            "FILM_ZVUK vyber=stopa ponuknutych=1 vybrate=1 jazyk=sk dovod=jazyk neotvorenych=0 kodek=AAC kanaly=2 \
             vystup=stereo segmenty=- hra=ano"
        );
    }

    /// **H408:** riadok `FILM_ZVUK vyber=…` – film bez zvuku (s dôvodom jadra bez adries), záložná stopa, vydania,
    /// ktoré sa neotvorili, jediná stopa a plán servera; meno kodeku bez medzier.
    #[test]
    fn h408_riadok_zvuku_filmu() {
        use lyra_prud::{DruhVyberu, VyberZvuku};
        let hra = |kodek: &str, kanalov: u8, jazyk: Option<&str>, vystup: &str| HrajuciZvuk {
            kodek: kodek.into(),
            kanalov: Some(kanalov),
            jazyk: jazyk.map(str::to_string),
            vystup: vystup.into(),
        };
        assert_eq!(
            riadok_zvuku_filmu(None, 0, None, None, &VydanieHls::default()),
            "FILM_ZVUK vyber=ziadny ponuknutych=0 vybrate=- jazyk=- dovod=- neotvorenych=0 kodek=- kanaly=- vystup=- \
             segmenty=- hra=nie"
        );
        // zvuková stopa je, jadro ju nehrá – dôvod jadra, adresa v ňom sa utne
        let v = VyberZvuku {
            druh: DruhVyberu::Stopa,
            ponuknutych: 1,
            poradie: Some(0),
            jazyk: None,
            dovod: "prve",
            neotvorenych: 0,
        };
        assert_eq!(
            riadok_zvuku_filmu(
                Some(&v),
                1,
                None,
                Some("stopa AAC: chýba: stopa nemá parametre zvuku"),
                &VydanieHls::default()
            ),
            "FILM_ZVUK vyber=stopa ponuknutych=1 vybrate=1 jazyk=- dovod=prve neotvorenych=0 kodek=- kanaly=- \
             vystup=- segmenty=- hra=nie chyba=stopa_AAC:_chýba:_stopa_nemá_parametre_zvuku"
        );
        let r = riadok_zvuku_filmu(
            Some(&v),
            1,
            None,
            Some("zvuk http://server/tajne?kluc=1 nejde"),
            &VydanieHls::default(),
        );
        assert!(r.ends_with("hra=nie chyba=zvuk…") && !r.contains("tajne"), "{r}");
        // záložná stopa (prvá česká je DTS): jazyk z výberu, kodek hrajúcej stopy
        let v =
            VyberZvuku { ponuknutych: 3, poradie: Some(1), jazyk: Some("en".into()), dovod: "zaloha", ..v };
        assert_eq!(
            riadok_zvuku_filmu(
                Some(&v),
                1,
                Some(&hra("MPEG audio vrstva 2", 2, Some("eng"), "stereo")),
                None,
                &VydanieHls::default()
            ),
            "FILM_ZVUK vyber=stopa ponuknutych=3 vybrate=2 jazyk=en dovod=zaloha neotvorenych=0 \
             kodek=MPEG_audio_vrstva_2 kanaly=2 vystup=stereo segmenty=- hra=ano"
        );
        // vydania HLS sa neotvorili a variant zvuk nemá
        let v = VyberZvuku {
            druh: DruhVyberu::Vydanie,
            ponuknutych: 3,
            poradie: None,
            jazyk: None,
            dovod: "neotvorene",
            neotvorenych: 3,
        };
        assert_eq!(
            riadok_zvuku_filmu(Some(&v), 0, None, None, &VydanieHls::default()),
            "FILM_ZVUK vyber=vydanie ponuknutych=3 vybrate=- jazyk=- dovod=neotvorene neotvorenych=3 kodek=- \
             kanaly=- vystup=- segmenty=- hra=nie"
        );
        // H408b: to isté s dôvodom prvého neotvoreného vydania a typom segmentov – adresa z chyby siete sa utne
        let neotvorene = VydanieHls {
            segmenty: Some("ec3"),
            neotvorene: Some("chýba: živý prúd vo formáte E-AC-3 zatiaľ nie je podporovaný"),
        };
        assert_eq!(
            riadok_zvuku_filmu(Some(&v), 0, None, None, &neotvorene),
            "FILM_ZVUK vyber=vydanie ponuknutych=3 vybrate=- jazyk=- dovod=neotvorene neotvorenych=3 kodek=- \
             kanaly=- vystup=- segmenty=ec3 hra=nie \
             chyba=chýba:_živý_prúd_vo_formáte_E-AC-3_zatiaľ_nie_je_podporovaný"
        );
        let siet = VydanieHls {
            segmenty: Some("?"),
            neotvorene: Some("sieť: server odpovedal 403 http://h/tajne"),
        };
        let r = riadok_zvuku_filmu(Some(&v), 0, None, Some("iná chyba jadra"), &siet);
        assert!(
            r.ends_with(" segmenty=? hra=nie chyba=sieť:_server_odpovedal_403…") && !r.contains("tajne"),
            "{r}"
        );
        // záložné vydanie hrá: dôvod prvého neotvoreného ostáva v riadku
        let zaloha = VyberZvuku {
            poradie: Some(1),
            jazyk: Some("en".into()),
            dovod: "zaloha",
            neotvorenych: 1,
            ..v.clone()
        };
        let fmp4 = VydanieHls { segmenty: Some("fmp4"), neotvorene: Some("sieť: server odpovedal 404") };
        assert_eq!(
            riadok_zvuku_filmu(Some(&zaloha), 1, Some(&hra("AAC", 2, None, "stereo")), None, &fmp4),
            "FILM_ZVUK vyber=vydanie ponuknutych=3 vybrate=2 jazyk=en dovod=zaloha neotvorenych=1 kodek=AAC \
             kanaly=2 vystup=stereo segmenty=fmp4 hra=ano chyba=sieť:_server_odpovedal_404"
        );
        // bez výberu kontajnera (plán servera): jediná stopa, viac stôp
        assert_eq!(
            riadok_zvuku_filmu(
                None,
                1,
                Some(&hra("AC-3", 6, Some("ces"), "priechod")),
                None,
                &VydanieHls::default()
            ),
            "FILM_ZVUK vyber=jediny ponuknutych=1 vybrate=1 jazyk=cs dovod=- neotvorenych=0 kodek=AC-3 kanaly=6 \
             vystup=priechod segmenty=- hra=ano"
        );
        assert_eq!(
            riadok_zvuku_filmu(
                None,
                3,
                Some(&hra("E-AC-3", 6, Some("fre"), "lpcm6")),
                None,
                &VydanieHls::default()
            ),
            "FILM_ZVUK vyber=stopa ponuknutych=3 vybrate=- jazyk=fr dovod=plan neotvorenych=0 kodek=E-AC-3 \
             kanaly=6 vystup=lpcm6 segmenty=- hra=ano"
        );
        // mená kodekov pre OSD
        use orchidea_media::Kodek;
        assert_eq!(meno_kodeku_zvuku(&Kodek::AacLatm), Some("aac"));
        assert_eq!(meno_kodeku_zvuku(&Kodek::MpegAudio { vrstva: 2 }), Some("mp2"));
        assert_eq!(meno_kodeku_zvuku(&Kodek::H264), None);
    }

    /// **H450:** predvolené titulky HLS – vypnuté; vynútené v jazyku zvuku; plné v jazyku krabičky len pri cudzom
    /// zvuku a zapnutom Inteligentnom výbere titulkov; neznámy jazyk zvuku = nič.
    #[test]
    fn h450_predvolene_titulky_hls() {
        let t = |jazyk: &str, vynutene: bool, sdh: bool| orchidea_tv::s3::StopaTitulkovOsd {
            id: String::new(),
            nazov: None,
            jazyk: Some(jazyk.into()),
            sdh,
            vynutene,
        };
        let stopy = [
            t("cze", false, false),
            t("cze", true, false),
            t("slk", false, true),
            t("slk", false, false),
            t("en", false, false),
        ];
        // český zvuk: vynútené české
        assert_eq!(predvolene_titulky_hls(&stopy, Some("cs"), true, "sk"), Some(1));
        assert_eq!(
            predvolene_titulky_hls(&stopy, Some("ces"), false, "sk"),
            Some(1),
            "vynútené aj bez nastavenia"
        );
        // slovenský zvuk: vynútené slovenské nie sú → vypnuté (domáci jazyk)
        assert_eq!(predvolene_titulky_hls(&stopy, Some("sk"), true, "sk"), None);
        // anglický zvuk, krabica sk: plné SK bez SDH → potom CS
        assert_eq!(predvolene_titulky_hls(&stopy, Some("en"), true, "sk"), Some(3));
        assert_eq!(predvolene_titulky_hls(&stopy[..2], Some("en"), true, "sk"), Some(0), "sk nie sú → cs");
        assert_eq!(predvolene_titulky_hls(&stopy, Some("en"), true, "cs"), Some(0));
        // nastavenie nevyberá → vypnuté
        assert_eq!(predvolene_titulky_hls(&stopy, Some("en"), false, "sk"), None);
        // nemecký zvuk, krabica en: anglické
        assert_eq!(predvolene_titulky_hls(&stopy, Some("de"), true, "en"), Some(4));
        // neznámy jazyk zvuku
        assert_eq!(predvolene_titulky_hls(&stopy, None, true, "sk"), None);
        assert_eq!(predvolene_titulky_hls(&stopy, Some("und"), true, "sk"), None);
        // hostiteľ titulky HLS nedostane (sťahuje ich prehrávač)
        assert_eq!(titulky_pre_hostitela(Some("hls_titulky:2")), None);
        assert_eq!(index_hls_titulkov(Some("hls_titulky:2")), Some(2));
        assert_eq!(index_hls_titulkov(Some("kontajner:2")), None);
    }

    /// **H450 (skúška 25. 12., 02 X96: titulky v 7 filmoch IPTV nikde, hoci server ich ponúka):** film IPTV bez
    /// servera cez HLS s vydaniami titulkov – čeština v segmentoch WebVTT s `X-TIMESTAMP-MAP` s posunom (LOCAL 5 s ↔
    /// MPEG-2 15 s), vynútená čeština, angličtina jedným súborom. OSD ich ponúka, pri českom zvuku sa predvolene
    /// zapnú vynútené české, voľba plných českých ukáže titulok v správnom čase filmu, riadok denníka raz za film.
    #[test]
    fn h450_film_iptv_titulky_hls_v_osd_a_na_obrazovke() {
        let hlavny = "#EXTM3U\n#EXT-X-VERSION:4\n\
            #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",LANGUAGE=\"cs\",NAME=\"Cesky\",DEFAULT=YES,CHANNELS=\"2\",URI=\"cs/index.m3u8\"\n\
            #EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"t\",LANGUAGE=\"cze\",NAME=\"Čeština\",URI=\"tit/cs.m3u8\"\n\
            #EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"t\",LANGUAGE=\"cze\",NAME=\"Čeština (vynútené)\",FORCED=YES,URI=\"tit/csf.m3u8\"\n\
            #EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"t\",LANGUAGE=\"en\",NAME=\"English\",URI=\"tit/en.vtt\"\n\
            #EXT-X-STREAM-INF:BANDWIDTH=2500000,RESOLUTION=1280x720,CODECS=\"avc1.64001f,mp4a.40.2\",AUDIO=\"a\",SUBTITLES=\"t\"\n\
            obraz/index.m3u8\n";
        let koren = "/movie/m/h/";
        let mut subory = vec![
            (format!("{koren}7.m3u8"), hlavny.as_bytes().to_vec()),
            (format!("{koren}obraz/index.m3u8"), h408_medialny("o")),
            (format!("{koren}cs/index.m3u8"), h408_medialny("z")),
            (
                format!("{koren}tit/cs.m3u8"),
                b"#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:2,\nc0.vtt\n#EXTINF:2,\nc1.vtt\n#EXT-X-ENDLIST\n".to_vec(),
            ),
            (
                format!("{koren}tit/c0.vtt"),
                b"WEBVTT\nX-TIMESTAMP-MAP=LOCAL:00:00:05.000,MPEGTS:1350000\n\n00:00:00.500 --> 00:00:01.500\nAhoj\n"
                    .to_vec(),
            ),
            (
                format!("{koren}tit/c1.vtt"),
                b"WEBVTT\nX-TIMESTAMP-MAP=LOCAL:00:00:05.000,MPEGTS:1350000\n\n00:00:02.500 --> 00:00:03.500\nSvet\n"
                    .to_vec(),
            ),
            (
                format!("{koren}tit/csf.m3u8"),
                b"#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4,\nf0.vtt\n#EXT-X-ENDLIST\n".to_vec(),
            ),
            (format!("{koren}tit/f0.vtt"), b"WEBVTT\n\n00:00:12.000 --> 00:00:13.000\nNapis\n".to_vec()),
            (format!("{koren}tit/en.vtt"), b"WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello\n".to_vec()),
        ];
        for k in 0..4 {
            subory.push((format!("{koren}obraz/o{k}.ts"), h408_segment(k, true, &[])));
            subory.push((format!("{koren}cs/z{k}.ts"), h408_segment(k, false, &[(0x101, "cze", 0xC5)])));
        }
        let film = h408_film(server_suborov(subory), "cs,sk,en,povodny");
        let k = film.otvor().unwrap();
        let mut p = Prehravanie::otvor(
            k,
            &h408_tv_stereo(),
            &orchidea_media::prehravanie::VolbyPrehravania::default(),
        )
        .unwrap();
        let t = film.titulky_hls.clone().expect("film IPTV cez HLS má titulky HLS");
        assert_eq!(t.vydania().len(), 3);
        // OSD ako v `kolo_osd`: titulky HLS v ponuke, predvolené vynútené české (zvuk cs)
        let mut s = h408_stav_osd(&film, &p);
        let mut udaje = udaje_osd(&film.uloha);
        if let Some((zvuk, vybrany)) = film.zvuk_bez_planu(&p) {
            udaje.zvuk = zvuk;
            udaje.zvuk_vybrany = vybrany;
        }
        film.titulky_hls_do_udajov(&p, &mut udaje);
        let ponuka: Vec<_> =
            udaje.titulky.iter().map(|x| (x.id.as_str(), x.jazyk.as_deref(), x.vynutene)).collect();
        assert_eq!(
            ponuka,
            [
                ("hls_titulky:0", Some("cze"), false),
                ("hls_titulky:1", Some("cze"), true),
                ("hls_titulky:2", Some("en"), false)
            ]
        );
        assert_eq!(udaje.titulky_vybrane, Some(1), "vynútené v jazyku zvuku");
        let vybrane = udaje.titulky_vybrane.map(|i| udaje.titulky[i].id.clone());
        s.osd = OsdS3::z_udajov(orchidea_vzhlad::miery::StupnicaTv::REFERENCNA, udaje);
        assert!(s.osd.tlacidla().contains(&orchidea_tv::s3::TlacidloOsd::Titulky));
        assert_eq!(film.zvol_titulky(&mut p, &mut s, vybrane, "start"), Some("subor"));
        assert_eq!(t.vybrate(), Some(1));
        // vynútené: MPEG-2 12 s (bez mapy) = film 2 s
        let cakaj = |p: &mut Prehravanie, s: &mut StavOsd, ms: u64| {
            let od = Instant::now();
            loop {
                let v = titulky_v(&film, p, s, 0, ms);
                if !v.is_empty() || od.elapsed() > Duration::from_secs(5) {
                    return v;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        assert_eq!(cakaj(&mut p, &mut s, 2500), ["Napis"]);
        // človek zvolí plné české: titulok „Ahoj“ v čase filmu 0,5–1,5 s, „Svet“ 2,5–3,5 s (mapa s posunom)
        film.zvol_titulky(&mut p, &mut s, Some("hls_titulky:0".into()), "volba");
        assert_eq!(cakaj(&mut p, &mut s, 1000), ["Ahoj"]);
        assert!(titulky_v(&film, &mut p, &mut s, 0, 1600).is_empty());
        assert_eq!(cakaj(&mut p, &mut s, 3000), ["Svet"]);
        // posun späť: titulok je hneď (udalosti sa nezahadzujú)
        assert_eq!(titulky_v(&film, &mut p, &mut s, 1, 600), ["Ahoj"]);
        // vypnúť
        film.zvol_titulky(&mut p, &mut s, None, "volba");
        assert_eq!(t.vybrate(), None);
        assert!(titulky_v(&film, &mut p, &mut s, 1, 1000).is_empty());
        let r = t.statistika().riadok();
        assert!(r.starts_with("FILM_TITULKY_HLS ponuknutych=3 vybrate=1 jazyk=cs segmenty=3 chyby=0"), "{r}");
        assert!(crate::cierna_skrinka::je_dolezity(&format!("TV {r}")), "riadok ide do čiernej skrinky");
    }
}

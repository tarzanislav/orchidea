//! **HLS na požiadanie s posunom** (RFC 8216) – plán S3 `remux` a `audio_transcode`: hlavný zoznam → mediálny
//! zoznam → inicializácia (`EXT-X-MAP`, `init.mp4`) a segmenty (fMP4 `seg_*.m4s` alebo MPEG-TS) za sebou do
//! živého zdroja ([`ZivyZdroj`]) a čítačky [`kontajner::otvor_zivy`] (D5).
//!
//! Na rozdiel od živého prúdu D5 sa dá **posúvať**: posun nájde segment, ktorý obsahuje cieľ (podľa súčtu
//! `EXTINF`), a začne odznova – nový živý zdroj s inicializáciou a týmto segmentom. Časy paketov fMP4 sú z `tfdt`
//! (časová os celého prúdu), takže sedia aj po posune.
//!
//! - **Rastúci zoznam** (`EXT-X-PLAYLIST-TYPE:EVENT` bez `EXT-X-ENDLIST` – server ešte prekladá): keď segmenty
//!   dôjdu, zoznam sa načíta znova (RFC 8216 §6.3.4: po cieľovom trvaní, bez zmeny po polovici) a kým nepribudnú,
//!   [`Kontajner::caka_na_udaje`] = `true` (nič nečaká naprázdno).
//! - **Živý zoznam s posuvným oknom** (IPTV, bez `EXT-X-PLAYLIST-TYPE`; H47): zmena sa pozná aj podľa
//!   `EXT-X-MEDIA-SEQUENCE` a posledného segmentu (počet segmentov ostáva rovnaký); keď okno ušlo za segmenty, ktoré
//!   sme ešte nestiahli, pokračuje sa najstarším v okne ako nespojitosťou.
//! - **Posun za vygenerovaný úsek**: volanie [`VolbyHls::posun_mimo`] (S3: `POST /hls/{id}/seek`), potom sa čaká,
//!   kým zoznam cieľ nedosiahne (najviac [`VolbyHls::cakanie_na_segment`]).
//! - **Výber variantu** z hlavného zoznamu podľa schopností krabičky (`orchidea_media::hls::vyber_variant`).
//! - **Šifrovanie `METHOD=AES-128`** (§5.2): kľúč 16 B z URI (pamätá sa posledný), IV z atribútu alebo číslo
//!   segmentu (Media Sequence Number, 128 b big-endian); segment sa dešifruje po kúskoch (AES-CBC,
//!   `orchidea_kryptografia`), posledný blok až na konci (výplň PKCS #7). **Kľúč, IV ani adresa kľúča sa nikde
//!   nevypíšu.** Inicializácia `EXT-X-MAP` sa berie ako nešifrovaná \[H\]. `SAMPLE-AES` a iný `KEYFORMAT` než
//!   `identity` → chyba, nie ticho zlé prehrávanie.
//!
//! - **H52 – krátky výpadok siete:** zlyhané stiahnutie zoznamu alebo segmentu zopakuje klient
//!   ([`crate::http::KlientHttp`], 0,5 s, 1 s, 2 s, 4 s); prerušené telo segmentu (`TeloSegmentu`) sa stiahne
//!   znova od posledného bajtu (`EXT-X-BYTERANGE` cez `Range`, inak celé s preskočením toho, čo už prešlo – segment
//!   sa podľa RFC 8216 §3 nemení) a zoznam celý ([`VolbyHls::opakovani`], [`VolbyHls::prvy_odstup`]). Až potom
//!   chyba. Po dlhšom výpadku živého zoznamu pokračuje aktuálne okno ako nespojitosť (H47).
//! - **H75 – živý prúd nikdy neskončí sám** ([`VolbyHls::zivy_bez_konca`]): zoznam bez `EXT-X-ENDLIST` (IPTV)
//!   po chybe siete alebo servera neskončí – skúša znova donekonečna s odstupom 0,5 s, 1 s, 2 s, 4 s a potom stále
//!   4 s (čítačka dostáva „čakám na údaje“; H104: vlákno medzi pokusmi spí na budík `vlakno::budik`). Pri každom
//!   pokuse sa najprv znova stiahne mediálny zoznam; ak segment z okna vypadol (404/410 alebo číslo pod
//!   `EXT-X-MEDIA-SEQUENCE`), skočí sa na živý okraj (RFC 8216 §6.3.3 – segment aspoň tri cieľové trvania od
//!   konca) ako nespojitosťou – čítačka nadviaže časovú os. Koniec len zvonka (Stop, prepnutie stanice =
//!   zahodenie kontajnera). Každý pokus sa ohlási ([`VolbyHls::hlasenie_obnovy`], riadok `FILM_OBNOVA`; H104:
//!   prehrávač ich riedi – [`RiedenieObnovy`]). Zoznam s `EXT-X-ENDLIST` (VOD, S3) má limit ako doteraz.
//! - **H104 – chladne:** po Stop sa už neopakuje ani nečaká (opakovanie klienta, prerušené telo, čakanie na
//!   zoznam); na živom okraji vlákno spí do ďalšieho načítania zoznamu (budík), nie po 20 ms.
//!
//! - **H75 – zvuk v samostatnom vydaní** (`EXT-X-MEDIA:TYPE=AUDIO` s `URI`, RFC 8216 §4.3.4.1, príklad §8.6):
//!   variant so skupinou zvuku (`AUDIO="…"`), ktorej vybraté vydanie má vlastný mediálny zoznam, sa otvorí
//!   dvakrát – obraz z variantu a zvuk z vydania, každý so svojím sťahovaním (rovnaké opakovanie a skok na okraj
//!   ako obraz). Pakety sa spoja podľa času (PTS/DTS → ns) do jedného prúdu; zvukové stopy idú za stopami variantu.
//!   **H104:** zvuk vo variante (napr. en bez `URI` v tom istom MPEG-TS) sa vtedy vynechá – stopy aj pakety; stopa
//!   vydania dostane jazyk a predvolenosť z `LANGUAGE` a `DEFAULT` (inak jadro vyberie prvý zvuk = zlý jazyk).
//!   Jazyk: cs → sk → en, potom `DEFAULT=YES`, potom prvé ([`vyber_zvuk`]); pri otvorení riadok
//!   `HLS: zvukových vydaní N (jazyky cs,en,…), vybraté <jazyk>`. Chyba zvuku obraz nezastaví. Ostatné jazyky sa
//!   nesťahujú (ďalšie spojenie a dekódovanie navyše – chladná krabička).
//! - **H104 – obraz nečaká na zvuk:** zvuk, ktorý čaká na ďalší pokus obnovy, sa nečíta (obraz ide ďalej sám) a
//!   kontajner nikdy nespí – čas pokusu dostane vlákno ako budík. Živý samostatný zvuk sťahuje bez opakovania
//!   klienta ([`Stahovac::stiahni_raz`]) – jeho opakovanie (0,5 + 1 + 2 + 4 s) by v spoločnom vlákne zastavilo aj
//!   obraz; chybu rieši obnova s odstupom.
//! - **H80 – prepnutie zvukového vydania za behu** ([`VolbyHls::volba_zvuku`], [`crate::volba_zvuku`]): zoznam
//!   vydaní skupiny s vlastným zoznamom ide prehrávaču; na žiadosť sa zistí poloha prehrávania zvuku T (fronta
//!   vlákna), otvorí sa nový zvukový zoznam od segmentu, v ktorom je T (rovnaké číslo segmentu – Media Sequence
//!   Number; VOD podľa času; živý zoznam s iným číslovaním – rovnaká vzdialenosť od konca zoznamu), a ak má nový zvuk rovnaký kodek a parametre, starý zvuk sa zahodí
//!   (z fronty aj sťahovanie) a nový nadviaže: pakety s časom do T sa zahodia, časová os sa zladí ako pri štarte
//!   (prvý paket voči začiatku segmentu). Obraz sa nezastaví. Jazyk pri otvorení: zapamätaný jazyk stanice, potom
//!   cs → sk → en.
//! - **H106 – živý samostatný zvuk vo vlastnom vlákne** ([`crate::zvuk_vlakno`]): pri živom prúde (variant bez
//!   `EXT-X-ENDLIST`, [`VolbyHls::zivy_bez_konca`]) sa zvukové vydanie sťahuje vo vlákne „lyra-zvuk“ s ohraničenou
//!   frontou ([`VolbyHls::fronta_zvuku`]) – visiace spojenie zvuku (TCP prijme a nič nepošle) už nezastaví obraz.
//!   Otvára sa súbežne s obrazom; keď sa do [`VolbyHls::cakanie_na_zvuk`] po obraze neotvorí, hrá len obraz.
//!   Spájanie podľa času ostáva: obraz smie predbehnúť zvuk o 2 s (`PREDSTIH_NS`); keď zvuk z vlákna nejde dlhšie ako
//!   [`CAKANIE_NA_ZVUK`] (prázdna fronta), obraz ide ďalej sám a zvuk sa pripojí, keď príde. Zmena jazyka otvorí
//!   nové vydanie v novom vlákne (spájanie počas toho najviac [`PAUZA_PREPNUTIA`] stojí, aby nový zvuk nadviazal
//!   na polohu žiadosti – obraz má zásobu vo fronte vlákna); po otvorení sa vymení, staré vlákno sa zastaví.
//!   Posun = nové vlákno. VOD (S3) má zvuk v tom istom vlákne ako doteraz.
//! - **H122 – Packed Audio s časom zo značky ID3** (RFC 8216 §3.4): zvukové vydanie v tvare ADTS/MP3 má na začiatku
//!   každého segmentu značku ID3 s rámcom PRIV `com.apple.streaming.transportStreamTimestamp` (33-bitový PTS
//!   MPEG-2 prvej vzorky – os obrazu MPEG-TS). Značka sa zo segmentu vyberie (čítačka ADTS ju brala ako poškodenie:
//!   nespojitosť a reset dekodéra zvuku pri každom segmente) a pakety segmentu dostanú čas na osi obrazu. Predtým
//!   čítačka počítala čas od nuly pri každom otvorení – spájanie len odhadovalo os podľa prvých paketov (02 X96:
//!   „časy zvuku a obrazu sa líšia o 91656 s“) a po zmene jazyka zostal starý posun, hoci nové vydanie začalo od
//!   nuly v inom segmente: zvuk o desiatky sekúnd mimo, hladovanie (`zvuk nejde 1000 ms`) až minútu. Bez značky:
//!   nové vydanie sa zladí na začiatok toho istého segmentu (doterajší posun len do 1 s). Podávanie segmentov
//!   čítačke po kusoch (nie všetky segmenty po živý okraj naraz) – nový jazyk naskočí o 0,5–1 s skôr.
//!
//! - **H171 – základ relatívnych adries po presmerovaní** (RFC 8216 §4.1, RFC 3986 §5.1.3): zoznam, ktorý prišiel
//!   po presmerovaní (Xtream: `…/live/…/N.m3u8` → 302 na iný server alebo cestu s dočasným tokenom), skladá
//!   relatívne adresy segmentov, variantov a vydaní k adrese, z ktorej naozaj prišiel ([`Stahovac::stiahni_s_adresou`]);
//!   predtým k pôvodnej – segment na zlom mieste a `server odpovedal 400` (02 X96 9. 12., stanica 23, 4×).
//!
//! - **H408 – film bez servera (film a diel IPTV) cez HLS** (X96 24. 12.: film hral 1280 × 720 bez zvuku):
//!   - variant hlavného zoznamu = najvyšší, ktorý krabička dekóduje, v strope voľby „Kvalita filmov“
//!     ([`VolbyHls::film`], `orchidea_media::hls::vyber_variant_filmu`; riadok `FILM_VARIANT`). Živé stanice a plán
//!     S3 vyberajú ako doteraz (`vyber_variant`);
//!   - vybraté zvukové vydanie sa neotvorilo → ďalšie vydania skupiny (najviac 3; nie pri živom prúde – tam ostáva
//!     jeden pokus). Variant bez skupiny zvuku, ktorý sám zvuk nemá → vydanie zo zoznamu;
//!   - MPEG-TS, v ktorého prvom mebibajte nie je rámec zvuku, sa pri otvorení dočíta (do 4 MiB prvého segmentu) –
//!     stopa bez parametrov by hrala bez zvuku (`otvor_od`);
//!   - čo sa vybralo (počty, jazyk, dôvod), drží voľba zvuku ([`VolbaZvuku::vyber`]) pre riadok `FILM_ZVUK vyber=…`.
//! - **H408b (X96 24. 12. s H408: `FILM_ZVUK … dovod=neotvorene neotvorenych=4`, kodeky `mp4a.40.5,ec-3`):**
//!   - balený zvuk (RFC 8216 §3.4) aj v AC-3 / E-AC-3 (`.ac3`, `.ec3` so značkou ID3) – čítačka surového AC-3 má
//!     živý režim (`orchidea_media::ac3_subor`); predtým „živý prúd vo formáte E-AC-3 zatiaľ nie je podporovaný“;
//!   - každé neotvorené vydanie má riadok `HLS: zvukové vydanie i/n sa neotvorilo (segmenty <typ>): <dôvod>`
//!     (bez adries – [`dovod_bez_adries`]) a prvý dôvod s typom segmentov ide do voľby zvuku
//!     ([`VolbaZvuku::neotvorene`], [`VolbaZvuku::segmenty`]) pre `FILM_ZVUK … segmenty= chyba=`.
//!
//! - **H446, A Fable 206 (X96 25. 12.: `HLS: zvukové vydanie i/4 sa neotvorilo (segmenty fmp4): … server odpovedal
//!   206`):** server poskytovateľa dáva segmenty zvuku so stavom 206 aj na požiadavku bez `Range` – klient ich číta
//!   podľa `Content-Range` (celé telo, zvyšok po častiach dočíta; [`crate::http`]). Keď to server pri otváraní robí,
//!   ide do záznamu riadok `HLS: server odpovedá 206 aj bez Range (…)` a pri zvukovom vydaní
//!   `HLS: zvukové vydanie i/n – server odpovedá 206 aj bez Range: zvuk …; obraz …×` (len počty – [`riadok_206`]).
//!
//! Všetko beží vo vlákne [`crate::vlakno`] – sťahovanie smie čakať na sieť. Adresy sa nikde nevypíšu.
//!
//! Hypotézy o S3 (\[H\], overí skúšobné pripojenie vlastníka): či adresy segmentov v zozname nesú podpis
//! (inak [`VolbyHls::doplnit_otazku`]), či server po `seek` len doplní segmenty do toho istého zoznamu.

use std::io::{ErrorKind, Read};
use std::sync::Arc;
use std::time::{Duration, Instant};

use orchidea_jadro::{Chyba, Vysledok};
use orchidea_kryptografia::aes::{DesifrovanieCbc, bez_vyplne_pkcs7};
use orchidea_media::cas::{Rozbalenie33, na_ns, z_ns};
use orchidea_media::hls::{
    self, DruhVydania, Hls, Inicializacia, MedialnyZoznam, MoznostiPrehravania, Sifrovanie, Vydanie,
};
use orchidea_media::kontajner::{self, FormatKontajnera, Kontajner, Posun};
use orchidea_media::stopa::DruhStopy;
use orchidea_media::zivy::ZivyZdroj;
use orchidea_media::{Limity, Paket, Stopa};

use crate::volba_zvuku::{self, VolbaZvuku, Ziadost, ZvukoveVydanie, zakladny_jazyk};
use crate::zvuk_vlakno::ZvukVoVlakne;

/// Stiahnutie celého zdroja (zoznam, inicializácia, segment) – sieť ([`crate::http::KlientHttp`]) alebo skúšky.
pub trait Stahovac: Send + Sync {
    /// GET úplnej adresy; `rozsah` = (dĺžka, posun) z `EXT-X-BYTERANGE`. Chybový stav servera je chyba.
    fn stiahni(&self, adresa: &str, rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>>;

    /// **H104:** ako [`Stahovac::stiahni`], ale bez vlastného opakovania po dočasnej chybe (jeden pokus) – živý
    /// samostatný zvuk má opakovanie v obnove ([`VolbyHls::zivy_bez_konca`]); opakovanie klienta (0,5 + 1 + 2 + 4 s)
    /// by v spoločnom vlákne zastavilo aj obraz. Predvolene to isté ako `stiahni`.
    fn stiahni_raz(&self, adresa: &str, rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        self.stiahni(adresa, rozsah)
    }

    /// **H171:** ako [`Stahovac::stiahni`] (`raz` = [`Stahovac::stiahni_raz`]) a navyše adresa, z ktorej telo naozaj
    /// prišlo po presmerovaniach (`None` = tá istá, alebo sťahovač to nevie). Je to **základ relatívnych adries**
    /// zoznamu (RFC 8216 §4.1 → RFC 3986 §5.1.3: základ je adresa, z ktorej sa zdroj naozaj stiahol). Predvolene
    /// `None`.
    fn stiahni_s_adresou(
        &self,
        adresa: &str,
        rozsah: Option<(u64, u64)>,
        raz: bool,
    ) -> Vysledok<(Box<dyn Read + Send>, Option<String>)> {
        let t = if raz { self.stiahni_raz(adresa, rozsah)? } else { self.stiahni(adresa, rozsah)? };
        Ok((t, None))
    }
}

/// H104: sťahovač živého samostatného zvuku – každé stiahnutie jeden pokus ([`Stahovac::stiahni_raz`]).
struct JedenPokus(Arc<dyn Stahovac>);

impl Stahovac for JedenPokus {
    fn stiahni(&self, adresa: &str, rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        self.0.stiahni_raz(adresa, rozsah)
    }

    fn stiahni_s_adresou(
        &self,
        adresa: &str,
        rozsah: Option<(u64, u64)>,
        _raz: bool,
    ) -> Vysledok<(Box<dyn Read + Send>, Option<String>)> {
        self.0.stiahni_s_adresou(adresa, rozsah, true)
    }
}

/// Posun za vygenerovaný úsek – cieľ v ms časovej osi prúdu HLS.
pub type PosunMimo = Arc<dyn Fn(i64) -> Vysledok<()> + Send + Sync>;

/// Nastavenie.
#[derive(Clone)]
pub struct VolbyHls {
    /// schopnosti krabičky na výber variantu
    pub moznosti: MoznostiPrehravania,
    /// trvanie z plánu (S3 `duration_ms`) – rastúci zoznam ho ešte nevie
    pub trvanie_ns: Option<i64>,
    /// okno živého zdroja (B)
    pub okno: usize,
    /// najdlhšie čakanie na segment po posune za vygenerovaný úsek
    pub cakanie_na_segment: Duration,
    /// adresám segmentov bez otázky pridať otázku adresy zoznamu (podpis) – \[H\] S3
    pub doplnit_otazku: bool,
    pub posun_mimo: Option<PosunMimo>,
    /// H490: rastúci zoznam začať prvým segmentom, nie pri konci – server pripravil prúd od miesta, ktoré sa vypýtalo
    pub od_prveho: bool,
    /// H493: kým server nepripraví prvý segment, na zoznam sa pýtať čoraz redšie (od 0,5 s po
    /// [`NAJREDSIE_PRAZDNY`]); `false` = stále po 0,5 s
    pub prazdny_redsie: bool,
    /// H52: koľkokrát stiahnuť znova prerušené telo zoznamu alebo segmentu
    pub opakovani: u32,
    /// H52: odstup pred prvým opakovaním (ďalšie dvojnásobné, najviac 8-násobok)
    pub prvy_odstup: Duration,
    /// H75: živý zoznam (bez `EXT-X-ENDLIST`) po chybe siete skúša znova donekonečna (odstupy od
    /// [`VolbyHls::prvy_odstup`] do 8-násobku, potom stále 8-násobok); `false` = chyba ukončí prúd (S3 – rastúci
    /// zoznam prekladu)
    pub zivy_bez_konca: bool,
    /// H75: hlásenie každého pokusu o obnovu živého prúdu (prehrávač ho zapíše ako `FILM_OBNOVA`)
    pub hlasenie_obnovy: Option<HlasenieObnovy>,
    /// H75: ďalšie riadky do záznamu prehrávača (napr. `HLS: zvukových vydaní …`) – len počty a jazyky, nikdy
    /// adresy
    pub hlasenie: Option<Hlasenie>,
    /// H80: voľba zvukového vydania za behu (zoznam vydaní, žiadosť o prepnutie, zapamätaný jazyk)
    pub volba_zvuku: Option<Arc<VolbaZvuku>>,
    /// H106: rozpočet fronty paketov živého samostatného zvuku vo vlastnom vlákne (B)
    pub fronta_zvuku: usize,
    /// H106: najdlhšie čakanie na otvorenie živého samostatného zvuku (po otvorení obrazu; aj pri zmene jazyka) –
    /// potom len obraz (pri zmene jazyka hrá doterajší)
    pub cakanie_na_zvuk: Duration,
    /// **H408:** film bez servera (film a diel IPTV) – variant hlavného zoznamu sa vyberie ako **najvyšší, ktorý
    /// krabička dekóduje**, v strope voľby „Kvalita filmov“ ([`hls::vyber_variant_filmu`]) a do záznamu ide riadok
    /// `FILM_VARIANT`. `None` (živé stanice, plán S3) = doterajší výber podľa [`VolbyHls::moznosti`].
    pub film: Option<hls::HraniceFilmu>,
    /// **H408b:** zoznamy rozoberať zhovievavo (`orchidea_media::hls::rozober_zhovievavo`) – formálna chyba zoznamu,
    /// s ktorou bežné prehrávače hrajú, ho nezhodí. Vždy pri filme bez servera ([`VolbyHls::film`]) a pri zoznamoch
    /// zvukových vydaní; inak (živé stanice, plán S3) prísne ako doteraz.
    pub zhovievavy_rozbor: bool,
    /// **H450:** titulky z vydaní HLS (`EXT-X-MEDIA:TYPE=SUBTITLES`) – po otvorení dostane vydania vybraného variantu,
    /// sťahovač a začiatok osi ([`crate::titulky_hls`]); sťahuje až na voľbu prehrávača, vo vlastnom vlákne.
    pub titulky: Option<Arc<crate::titulky_hls::VolbaTitulkovHls>>,
    /// Pri otvorení dostane `EXT-X-PROGRAM-DATE-TIME` prvého segmentu (archív stanice: je to žiadaný čas?).
    pub cas_programu: Option<Hlasenie>,
}

/// H75: riadok do záznamu prehrávača.
pub type Hlasenie = Arc<dyn Fn(&str) + Send + Sync>;

/// H75: jeden pokus o obnovu živého prúdu po chybe siete – len počty (bez adresy).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Obnova {
    /// poradie pokusu od posledného úspešne stiahnutého segmentu (od 1)
    pub pokus: u32,
    /// koľko sa pred pokusom čakalo (ms)
    pub cakanie_ms: u64,
    /// segment vypadol z okna – skok na živý okraj (nespojitosť)
    pub skok_na_okraj: bool,
    /// **H114 (H112 nález 2):** pokus samostatného zvukového vydania (`EXT-X-MEDIA`), nie obrazu – obraz aj zvuk
    /// počítajú pokusy každý sám, zberač ich nesmie miešať
    pub zvuk: bool,
}

impl Obnova {
    /// Riadok záznamu prehrávača: `FILM_OBNOVA pokus=N cakanie_ms=… skok_na_okraj=ano|nie prud=obraz|zvuk`.
    pub fn riadok(&self) -> String {
        format!(
            "FILM_OBNOVA pokus={} cakanie_ms={} skok_na_okraj={} prud={}",
            self.pokus,
            self.cakanie_ms,
            if self.skok_na_okraj { "ano" } else { "nie" },
            if self.zvuk { "zvuk" } else { "obraz" }
        )
    }
}

/// H75: volanie pri každom pokuse o obnovu (z vlákna sťahovania).
pub type HlasenieObnovy = Arc<dyn Fn(&Obnova) + Send + Sync>;

/// **H104:** po pokuse č. 10 najviac jeden riadok `FILM_OBNOVA` za tento čas.
pub const RIEDENIE_OBNOVY: Duration = Duration::from_secs(60);

/// **H104 – riedenie riadkov `FILM_OBNOVA`** (chladná krabička, menej riadkov denníka): trvalý výpadok skúša každé
/// 4 s donekonečna – do záznamu ide 1., 2., 5. a 10. pokus, potom najviac raz za [`RIEDENIE_OBNOVY`] (~64 riadkov
/// za hodinu namiesto ~900). Nový výpadok (počítadlo pokusov od 1) začína odznova. Číslo pokusu v riadku ukazuje,
/// koľko ich medzitým bolo. Pokusy samé (a počítadlo siete `FILM_SIET`) sa nemenia. **H108 nález 4:** pokus so
/// skokom na živý okraj (`skok_na_okraj=ano`) sa zapíše vždy. **H114:** obraz a samostatný zvuk ([`Obnova::zvuk`])
/// sa riedia každý sám – pokus jedného nezahladí riadok druhého.
#[derive(Debug, Default)]
pub struct RiedenieObnovy {
    /// posledný zapísaný riadok: [obraz, zvuk]
    posledny: std::sync::Mutex<[Option<Instant>; 2]>,
}

impl RiedenieObnovy {
    /// Zapísať tento pokus do záznamu?
    pub fn zapisat(&self, o: &Obnova) -> bool {
        self.zapisat_v(o, Instant::now())
    }

    /// Ako [`RiedenieObnovy::zapisat`] v čase `teraz` (skúšky).
    pub fn zapisat_v(&self, o: &Obnova, teraz: Instant) -> bool {
        let mut v = self.posledny.lock().unwrap_or_else(|e| e.into_inner());
        let p = &mut v[usize::from(o.zvuk)];
        let zapisat = match o.pokus {
            // H108 nález 4: skok na živý okraj vždy (zberač z neho počíta skoky)
            _ if o.skok_na_okraj => true,
            1 | 2 | 5 | 10 => true,
            0..10 => false,
            _ => p.is_none_or(|t| teraz.saturating_duration_since(t) >= RIEDENIE_OBNOVY),
        };
        if zapisat {
            *p = Some(teraz);
        }
        zapisat
    }
}

impl std::fmt::Debug for VolbyHls {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "VolbyHls(trvanie {:?}, okno {} B, čakanie {:?}, otázka {}, posun mimo {}, opakovaní {}, živý bez \
             konca {})",
            self.trvanie_ns,
            self.okno,
            self.cakanie_na_segment,
            self.doplnit_otazku,
            self.posun_mimo.is_some(),
            self.opakovani,
            self.zivy_bez_konca
        )
    }
}

impl Default for VolbyHls {
    fn default() -> Self {
        VolbyHls {
            moznosti: MoznostiPrehravania::default(),
            trvanie_ns: None,
            okno: 8 << 20,
            cakanie_na_segment: Duration::from_secs(60),
            doplnit_otazku: false,
            posun_mimo: None,
            od_prveho: false,
            prazdny_redsie: false,
            opakovani: 4,
            prvy_odstup: Duration::from_millis(500),
            zivy_bez_konca: true,
            hlasenie_obnovy: None,
            hlasenie: None,
            volba_zvuku: None,
            fronta_zvuku: 1 << 20,
            cakanie_na_zvuk: Duration::from_secs(6),
            film: None,
            zhovievavy_rozbor: false,
            titulky: None,
            cas_programu: None,
        }
    }
}

/// Najdlhší odstup otázok na zoznam, ktorý ešte nemá segmenty ([`VolbyHls::prazdny_redsie`]).
const NAJREDSIE_PRAZDNY: Duration = Duration::from_secs(2);
/// Najväčší zoznam (B).
const NAJVIAC_ZOZNAM: usize = 4 << 20;
/// Najväčšia inicializácia (B).
const NAJVIAC_INICIALIZACIA: usize = 4 << 20;
/// Kus čítania segmentu.
const KUS: usize = 64 << 10;
/// Čítačka sa otvorí, keď je v okne aspoň toľko (alebo celý prvý segment).
const NA_OTVORENIE: usize = 1 << 20;

fn chyba_io(e: std::io::Error) -> Chyba {
    Chyba::VstupVystup(format!("sieť: {e}"))
}

/// **H131 (nález H129 d3, len diagnostika):** chyba zoznamu alebo segmentu je telo do konca spojenia bez
/// close_notify (TLS – `orchidea_siet::http::TeloBezCloseNotify`, text z [`chyba_io`]); HLS ostáva prísne.
fn bez_close_notify(e: &Chyba) -> bool {
    e.to_string().contains("bez close_notify")
}

/// H75: server segment (alebo zoznam) už nemá – 404 Not Found, 410 Gone (RFC 9110 §15.5.5, §15.5.11). Chyby
/// klienta ([`crate::http::KlientHttp`]) nesú len stav, nie adresu.
fn mimo_okna(e: &Chyba) -> bool {
    let t = e.to_string();
    ["(404)", "(410)", " 404", " 410"].iter().any(|k| t.contains(k))
}

/// H52: opakovanie po prerušenom tele (zoznam, segment) – odstupy `prvy`, 2×, 4×, 8× …
#[derive(Debug, Clone, Copy)]
struct Opakovanie {
    pokusov: u32,
    prvy: Duration,
    /// H408b: zoznamy rozoberať zhovievavo ([`VolbyHls::zhovievavy_rozbor`]) – ide s nastavením sťahovania tam,
    /// kde sa zoznam načítava
    zhovievavo: bool,
}

impl Opakovanie {
    fn z(v: &VolbyHls) -> Opakovanie {
        Opakovanie {
            pokusov: v.opakovani,
            prvy: v.prvy_odstup,
            zhovievavo: v.zhovievavy_rozbor || v.film.is_some(),
        }
    }

    /// Odstup pred `n`-tým opakovaním (od 1); `None` = pokusy minuté.
    fn odstup(&self, n: u32) -> Option<Duration> {
        (1..=self.pokusov).contains(&n).then(|| self.prvy * (1 << (n - 1).min(3)))
    }

    /// Opakovanie č. `n`: do počítadla siete a chladne počkať. H104: vo vlákne „lyra-prud“ po Stop alebo
    /// prepnutí stanice (`vlakno::zastavene`) už nie – `false` (chyba hneď, nič sa nesťahuje súbežne s novou stanicou).
    fn pockaj(&self, n: u32) -> bool {
        let Some(d) = self.odstup(n) else { return false };
        if crate::vlakno::zastavene() {
            return false;
        }
        orchidea_siet::odolnost::zapocitaj_opakovanie();
        crate::vlakno::spi(d)
    }
}

fn stiahni_cele(
    st: &dyn Stahovac,
    adresa: &str,
    rozsah: Option<(u64, u64)>,
    najviac: usize,
    op: Opakovanie,
) -> Vysledok<Vec<u8>> {
    stiahni_cele_s_adresou(st, adresa, rozsah, najviac, op).map(|(v, _)| v)
}

/// Ako [`stiahni_cele`] a navyše adresa po presmerovaniach (H171 – [`Stahovac::stiahni_s_adresou`]).
fn stiahni_cele_s_adresou(
    st: &dyn Stahovac,
    adresa: &str,
    rozsah: Option<(u64, u64)>,
    najviac: usize,
    op: Opakovanie,
) -> Vysledok<(Vec<u8>, Option<String>)> {
    let mut zlyhani = 0;
    loop {
        let mut v = Vec::new();
        let (telo, kde) = st.stiahni_s_adresou(adresa, rozsah, false)?;
        match telo.take(najviac as u64 + 1).read_to_end(&mut v) {
            Ok(_) if v.len() > najviac => {
                return Err(Chyba::Limit(format!("HLS: zdroj má viac ako {najviac} B")));
            }
            Ok(_) => return Ok((v, kde)),
            // H52: telo prerušené – celé znova (zoznam a kľúč sú malé)
            Err(e) if orchidea_siet::odolnost::docasna_io(&e) => {
                zlyhani += 1;
                if !op.pockaj(zlyhani) {
                    return Err(chyba_io(e));
                }
            }
            Err(e) => return Err(chyba_io(e)),
        }
    }
}

/// Zoznam HLS (hlavný alebo mediálny). **H171:** relatívne adresy (varianty, vydania, segmenty, kľúče, `EXT-X-MAP`)
/// sa skladajú k adrese, z ktorej zoznam **naozaj prišiel** po presmerovaniach (RFC 8216 §4.1, RFC 3986 §5.1.3) –
/// server IPTV (Xtream) presmeruje `…/live/…/N.m3u8` na iný server alebo cestu s dočasným tokenom a zoznam má
/// segmenty relatívne k nej; predtým sa skladali k pôvodnej adrese → segment na zlom serveri (400/404). Ďalšie
/// načítanie živého zoznamu ide znova z pôvodnej adresy (nové presmerovanie – nový token).
fn nacitaj_zoznam(st: &dyn Stahovac, adresa: &str, op: Opakovanie) -> Vysledok<Hls> {
    let (b, kde) = stiahni_cele_s_adresou(st, adresa, None, NAJVIAC_ZOZNAM, op)?;
    let text = orchidea_media::m3u::dekoduj(&b)?.text;
    let zaklad = kde.as_deref().unwrap_or(adresa);
    // H408b: film bez servera a zvukové vydania – formálna chyba zoznamu nesmie znamenať film bez zvuku
    let r = if op.zhovievavo { hls::rozober_zhovievavo(&text, zaklad) } else { hls::rozober(&text, zaklad) };
    // A Fable zvuk: server namiesto zoznamu poslal niečo iné (stránku chyby, JSON, prázdne telo) – do dôvodu
    // hrubý druh a najviac 8 B tela (nič o človeku; bez adries)
    r.map_err(|e| match e {
        Chyba::PoskodeneData(t) if t.contains("#EXTM3U") => Chyba::PoskodeneData(format!(
            "HLS: namiesto zoznamu prišlo iné telo ({} bajtov={})",
            crate::s3::podpis_zaciatku(&b),
            b.len()
        )),
        e => e,
    })
}

/// **A Fable zvuk – film bez servera sťahuje po jednom** (poskytovatelia IPTV dovoľujú účtu jedno súbežné
/// sledovanie; druhé súbežné spojenie niektoré panely berú ako druhé zariadenie a odmietnu ho alebo pošlú náhradný
/// obsah). Obraz a samostatné zvukové vydanie mali doteraz každý svoje otvorené telo segmentu naraz – \[F\] dve
/// spojenia súčasne od prvej sekundy filmu (skúška `fable_film_stahuje_po_jednom`). Tento obal pred každou novou
/// požiadavkou **dočíta rozpracované telo do pamäte** (najviac [`NAJVIAC_DOCITANIA`]; zvyšok jedného segmentu) –
/// spojenie sa vráti do bazéna a ďalšia požiadavka ide po ňom. Naraz je teda otvorené najviac jedno telo
/// a spravidla jedno spojenie TCP. Väčší zvyšok sa nedočíta (ostáva súbežné – ako doteraz).
///
/// **H456 (posudok Fable N3):** titulky HLS sťahuje iné vlákno („lyra-tit-hls“) tým istým obalom. Medzi
/// dočítaním a novou požiadavkou nebol spoločný zámok – požiadavka na titulky a na segment filmu mohli bežať
/// súčasne (dve spojenia naraz; účet IPTV často dovolí len jedno). Teraz zámok poradia ([`PoJednom::poradie`])
/// drží dočítanie, požiadavku aj obalenie tela – dve požiadavky HTTP na ten istý zdroj nikdy nebežia naraz.
struct PoJednom {
    st: Arc<dyn Stahovac>,
    otvorene: std::sync::Mutex<std::sync::Weak<std::sync::Mutex<Rozpracovane>>>,
    /// H456: zámok poradia – dočítanie + požiadavka + obal jednej požiadavky naraz (aj z viacerých vlákien)
    poradie: std::sync::Mutex<()>,
}

/// Najviac bajtov rozpracovaného tela, ktoré [`PoJednom`] dočíta do pamäte (segment 4K ≈ 20–40 MB).
const NAJVIAC_DOCITANIA: usize = 96 << 20;

struct Rozpracovane {
    vnutri: Option<Box<dyn Read + Send>>,
    zasoba: Vec<u8>,
    od: usize,
    chyba: Option<std::io::Error>,
}

struct TeloPoJednom(Arc<std::sync::Mutex<Rozpracovane>>);

impl Read for TeloPoJednom {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut r = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if r.od < r.zasoba.len() {
            let n = buf.len().min(r.zasoba.len() - r.od);
            buf[..n].copy_from_slice(&r.zasoba[r.od..r.od + n]);
            r.od += n;
            if r.od == r.zasoba.len() {
                r.zasoba = Vec::new();
                r.od = 0;
            }
            return Ok(n);
        }
        if let Some(e) = r.chyba.take() {
            return Err(e);
        }
        let Some(v) = r.vnutri.as_mut() else { return Ok(0) };
        let n = v.read(buf)?;
        if n == 0 && !buf.is_empty() {
            r.vnutri = None;
        }
        Ok(n)
    }
}

impl PoJednom {
    fn novy(st: Arc<dyn Stahovac>) -> PoJednom {
        PoJednom { st, otvorene: std::sync::Mutex::default(), poradie: std::sync::Mutex::default() }
    }

    /// H456: zámok poradia (otrávený zámok nevadí – chráni len poradie).
    fn v_poradi(&self) -> std::sync::MutexGuard<'_, ()> {
        self.poradie.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Dočíta rozpracované telo (ak je) do pamäte – jeho spojenie je potom voľné.
    fn docitaj(&self) {
        let Some(r) = self.otvorene.lock().unwrap_or_else(|e| e.into_inner()).upgrade() else { return };
        let mut r = r.lock().unwrap_or_else(|e| e.into_inner());
        let Some(mut v) = r.vnutri.take() else { return };
        let od = r.od;
        r.zasoba.drain(..od);
        r.od = 0;
        let mut kus = vec![0u8; KUS];
        loop {
            if r.zasoba.len() > NAJVIAC_DOCITANIA {
                // priveľký zvyšok – ostáva otvorené (súbežne ako doteraz)
                r.vnutri = Some(v);
                return;
            }
            match v.read(&mut kus) {
                Ok(0) => return,
                Ok(n) => r.zasoba.extend_from_slice(&kus[..n]),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => {
                    // chybu dostane čitateľ tela po zásobe (opakovanie rieši [`TeloSegmentu`])
                    r.chyba = Some(e);
                    return;
                }
            }
        }
    }

    fn obal(&self, telo: Box<dyn Read + Send>) -> Box<dyn Read + Send> {
        let r = Arc::new(std::sync::Mutex::new(Rozpracovane {
            vnutri: Some(telo),
            zasoba: Vec::new(),
            od: 0,
            chyba: None,
        }));
        *self.otvorene.lock().unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(&r);
        Box::new(TeloPoJednom(r))
    }
}

impl Stahovac for PoJednom {
    fn stiahni(&self, adresa: &str, rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        let _g = self.v_poradi();
        self.docitaj();
        self.st.stiahni(adresa, rozsah).map(|t| self.obal(t))
    }

    fn stiahni_raz(&self, adresa: &str, rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        let _g = self.v_poradi();
        self.docitaj();
        self.st.stiahni_raz(adresa, rozsah).map(|t| self.obal(t))
    }

    fn stiahni_s_adresou(
        &self,
        adresa: &str,
        rozsah: Option<(u64, u64)>,
        raz: bool,
    ) -> Vysledok<(Box<dyn Read + Send>, Option<String>)> {
        let _g = self.v_poradi();
        self.docitaj();
        self.st.stiahni_s_adresou(adresa, rozsah, raz).map(|(t, kde)| (self.obal(t), kde))
    }
}

/// H52: telo segmentu, ktoré po prerušení spojenia (reset, čas vypršal, telo kratšie ako `Content-Length`)
/// stiahne zvyšok znova: s rozsahom (`EXT-X-BYTERANGE`) od posledného bajtu, inak celý segment a preskočí, čo už
/// prešlo (segment sa nemení – RFC 8216 §3). Pod dešifrovaním AES-128 – to dostane bajty bez medzery.
struct TeloSegmentu {
    st: Arc<dyn Stahovac>,
    /// adresa segmentu (s podpisom – nikdy do výpisu)
    adresa: String,
    rozsah: Option<(u64, u64)>,
    telo: Option<Box<dyn Read + Send>>,
    precitane: u64,
    zlyhani: u32,
    op: Opakovanie,
}

impl TeloSegmentu {
    /// Rozsah zvyšku a koľko bajtov preskočiť v novom tele.
    fn zvysok(&self) -> (Option<(u64, u64)>, u64) {
        match self.rozsah {
            Some((d, p)) => (Some((d.saturating_sub(self.precitane), p + self.precitane)), 0),
            None => (None, self.precitane),
        }
    }
}

impl Read for TeloSegmentu {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        loop {
            let chyba = match self.telo.as_mut() {
                Some(t) => match t.read(buf) {
                    Ok(n) => {
                        self.precitane += n as u64;
                        if n > 0 {
                            self.zlyhani = 0;
                        }
                        return Ok(n);
                    }
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(e) if orchidea_siet::odolnost::docasna_io(&e) => e,
                    Err(e) => return Err(e),
                },
                None => {
                    let (rozsah, preskocit) = self.zvysok();
                    if rozsah.is_some_and(|(d, _)| d == 0) {
                        return Ok(0);
                    }
                    // stiahnutie samo opakuje dočasné chyby (KlientHttp) – jeho chyba je konečná
                    let mut t = self
                        .st
                        .stiahni(&self.adresa, rozsah)
                        .map_err(|e| std::io::Error::other(e.to_string()))?;
                    match std::io::copy(&mut (&mut t).take(preskocit), &mut std::io::sink()) {
                        Ok(n) if n == preskocit => {
                            self.telo = Some(t);
                            continue;
                        }
                        Ok(_) => std::io::Error::new(
                            ErrorKind::UnexpectedEof,
                            "segment kratší ako pred prerušením",
                        ),
                        Err(e) if orchidea_siet::odolnost::docasna_io(&e) => e,
                        Err(e) => return Err(e),
                    }
                }
            };
            self.telo = None;
            self.zlyhani += 1;
            if !self.op.pockaj(self.zlyhani) {
                return Err(chyba);
            }
        }
    }
}

fn s_otazkou(otazka: Option<&str>, adresa: &str) -> String {
    match otazka {
        Some(q) if !adresa.contains('?') => format!("{adresa}?{q}"),
        _ => adresa.to_string(),
    }
}

/// H75: o koľko smie jeden prúd (obraz/zvuk) predbehnúť druhý, ktorý práve čaká na segment (ns).
const PREDSTIH_NS: i64 = 2_000_000_000;
/// **H106:** obraz čaká na zvuk z vlákna (prázdna fronta, zvuk nie je v obnove) najviac toľko – potom ide sám
/// (visiace spojenie zvuku), zvuk sa pripojí, keď príde.
pub const CAKANIE_NA_ZVUK: Duration = Duration::from_secs(1);
/// **H106:** pri zmene jazyka spájanie najviac toľko stojí (nový zvuk nadviaže na polohu žiadosti); potom hrá
/// starý zvuk ďalej, kým sa nový neotvorí.
pub const PAUZA_PREPNUTIA: Duration = Duration::from_secs(1);

/// H75: väčší rozdiel prvých časov obrazu a zvuku = iná časová os (napr. zvuk ADTS bez času zo značky ID3,
/// RFC 8216 §3.4, začína nulou; PTS obrazu MPEG-TS býva hodiny) – zvuk sa posunie na začiatok obrazu (ns). Bežný
/// rozdiel živých zoznamov je najviac pár segmentov.
const INA_OS_NS: i64 = 60_000_000_000;
/// **H148:** na začiatku (štart, posun) sa zahodí samostatný zvuk, ktorý je pred prvým paketom obrazu o viac ako
/// toto (ns, ~ jeden rámec AAC). IPTV stanica 52 (02 X96, 8. 12. 21:12 a 21:15): 13,9 s bez obrazu, zvuk hral
/// (`blokov_zvuku`), brána sa otvorila bez jediného zahodeného paketu a jadro potom držalo snímky obrazu (čas pred
/// hodinami zo zvuku) – \[H\] zvukové vydanie začínalo o ~14 s skôr ako obraz (iný začiatok živého okna zvuku
/// a obrazu, RFC 8216 §6.3.3) a spájanie podľa času púšťalo najprv celý ten zvuk. Zvuk pred obrazom sa bez obrazu
/// nedá prehrať synchrónne – obraz má začať hneď, zvuk sa pripojí od času prvej snímky.
const ZVUK_PRED_OBRAZOM_NS: i64 = 25_000_000;
/// H148: najviac paketov zvuku zahodených v jednom volaní (zvyšok v ďalšom – slučka jadra sa nezastaví).
const NAJVIAC_ZAHODENIA_ZVUKU: u32 = 4096;
/// **H122:** doterajší posun času zvuku platí aj pre nové vydanie, len keď prvý paket nového sedí na začiatok toho
/// istého segmentu takto presne (ns) – inak má nové vydanie inú os (zvuk ADTS bez času začína od nuly).
const ZLADENIE_NS: i64 = 1_000_000_000;

/// **H131 (nález H129 d4):** ponechať doterajší posun času zvuku pre nové vydanie (`s_posunom` = prvý paket
/// nového s doterajším posunom)? Len pri presnom `ref_ns` (začiatok toho istého segmentu) a keď sedí najviac
/// o [`ZLADENIE_NS`]. Pri inom číslovaní (`presne = false` – rovnaká vzdialenosť od konca) vždy nový posun na
/// začiatok segmentu: predtým tolerancia 60 s – zvuk bez času zo značky ID3 začína od nuly, takže do minúty od
/// štartu stanice ostal posunutý o čas od štartu (pakety do polohy prehrávania sa zahadzovali).
fn ponechat_posun(s_posunom: Option<i64>, ref_ns: i64, presne: bool) -> bool {
    presne && s_posunom.is_some_and(|t| t.saturating_sub(ref_ns).saturating_abs() <= ZLADENIE_NS)
}

/// Zvukové vydania skupiny (indexy do `vydania`).
fn zvukove(vydania: &[Vydanie], skupina: &str) -> Vec<usize> {
    (0..vydania.len())
        .filter(|&i| vydania[i].druh == DruhVydania::Zvuk && vydania[i].skupina == skupina)
        .collect()
}

/// H75: zvukové vydanie pre skupinu variantu (`AUDIO="…"`): jazyk cs → sk → en (v rámci jazyka `DEFAULT=YES`,
/// potom `AUTOSELECT=YES`, potom prvé – komentár až za hlavným zvukom), inak `DEFAULT=YES`, inak prvé. Index do
/// `vydania`; vydanie bez adresy (`URI`) je súčasťou variantu.
pub fn vyber_zvuk(vydania: &[Vydanie], skupina: &str) -> Option<usize> {
    vyber_zvuk_s(vydania, skupina, None)
}

/// H80: ako [`vyber_zvuk`], ale najprv `preferovany` jazyk (zapamätaný pre stanicu).
pub fn vyber_zvuk_s(vydania: &[Vydanie], skupina: &str, preferovany: Option<&str>) -> Option<usize> {
    vyber_zvuk_poradie(vydania, skupina, preferovany, &volba_zvuku::predvolene_poradie())
}

/// **H83:** ako [`vyber_zvuk_s`], ale s poradím jazykov z nastavení Domova (`povodny` = `DEFAULT=YES`, inak prvé).
pub fn vyber_zvuk_poradie(
    vydania: &[Vydanie],
    skupina: &str,
    preferovany: Option<&str>,
    poradie: &[String],
) -> Option<usize> {
    vyber_zvuk_s_dovodom(vydania, skupina, preferovany, poradie).map(|x| x.0)
}

/// **H408:** ako [`vyber_zvuk_poradie`] a navyše dôvod výberu – `jazyk` (zapamätaný jazyk alebo jazyk poradia),
/// `predvolene` (`DEFAULT=YES`) alebo `prve` – do riadka denníka `FILM_ZVUK`.
pub fn vyber_zvuk_s_dovodom(
    vydania: &[Vydanie],
    skupina: &str,
    preferovany: Option<&str>,
    poradie: &[String],
) -> Option<(usize, &'static str)> {
    let v = zvukove(vydania, skupina);
    let pref = preferovany.map(zakladny_jazyk).filter(|j| !j.is_empty());
    for j in pref.iter().chain(poradie).map(String::as_str) {
        if j == volba_zvuku::POVODNY {
            break;
        }
        let mut kandidati = v
            .iter()
            .copied()
            .filter(|&i| vydania[i].jazyk.as_deref().is_some_and(|x| zakladny_jazyk(x) == j));
        let prvy = kandidati.next();
        let najlepsi = prvy
            .into_iter()
            .chain(kandidati)
            .max_by_key(|&i| (vydania[i].predvolene, vydania[i].automaticky, std::cmp::Reverse(i)));
        if let Some(i) = najlepsi {
            return Some((i, "jazyk"));
        }
    }
    v.iter()
        .copied()
        .find(|&i| vydania[i].predvolene)
        .map(|i| (i, "predvolene"))
        .or_else(|| v.first().map(|&i| (i, "prve")))
}

/// **H408:** skupina zvukových vydaní pre variant, ktorý skupinu neuvádza (`EXT-X-STREAM-INF` bez `AUDIO=`, alebo so
/// skupinou, ktorú zoznam nemá – proti RFC 8216 §4.3.4.2, ale zoznam zvukové vydania so zoznamom má): skupina
/// prvého vydania s `DEFAULT=YES` a adresou, inak prvého vydania s adresou. Použije sa, len keď variant sám zvuk
/// nemá (inak by film hral bez zvuku).
fn skupina_zoznamu(vydania: &[Vydanie]) -> Option<&str> {
    let so_zoznamom = |v: &&Vydanie| v.druh == DruhVydania::Zvuk && v.adresa.is_some();
    vydania
        .iter()
        .filter(so_zoznamom)
        .find(|v| v.predvolene)
        .or_else(|| vydania.iter().find(so_zoznamom))
        .map(|v| v.skupina.as_str())
}

/// **H408:** zvukové vydania pre vybraný variant – skupina, výber a poradie pokusov o otvorenie.
struct ZvukZoznamu {
    /// vydania skupiny (aj bez adresy – zvuk vo variante)
    skupina: Vec<Vydanie>,
    /// vybraté vydanie (index do `skupina`) podľa jazyka, `DEFAULT=YES`, poradia – [`vyber_zvuk_s_dovodom`]
    vybrate: Option<usize>,
    dovod: &'static str,
    /// skupinu uvádza variant (`AUDIO=`); `false` = vzatá zo zoznamu ([`skupina_zoznamu`])
    z_variantu: bool,
    /// riadok záznamu `HLS: zvukových vydaní …` ([`riadok_zvuku`])
    riadok: String,
    /// H408b: zmiešaná skupina (stereo aj viackanálové vydania) pri filme bez servera – najprv stereo
    stereo: bool,
}

/// **H408b:** odstupy opakovania, keď server zvukové vydanie filmu odmietol stavom, ktorým panely IPTV hlásia
/// obmedzenie účtu ([`odmietnute`]) – až potom ďalšie vydanie.
const ODSTUPY_ODMIETNUTIA: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)];

/// **A Fable zvuk:** stav HTTP z textu chyby klienta – „server odpovedal N“ aj „server adresu odmietol (N)“
/// (tak hlási 401, 403 a 410 skutočný klient [`crate::http::KlientHttp`]).
fn stav_chyby(e: &Chyba) -> Option<u16> {
    let t = e.to_string();
    ["server odpovedal ", "server adresu odmietol ("].iter().find_map(|z| {
        let stav: String = t.split(z).nth(1)?.chars().take_while(char::is_ascii_digit).collect();
        stav.parse().ok()
    })
}

/// **H408b:** server požiadavku odmietol stavom 403, 429, 458, 509 alebo 551 (panely Xtream nimi hlásia prekročený
/// počet spojení účtu alebo dočasné odmietnutie) – o chvíľu to môže prejsť. **A Fable zvuk:** stav 403 skutočný
/// klient hlási textom „server adresu odmietol (403)“ – predtým sa nerozpoznal a opakovanie pri ňom nikdy nebolo
/// (skúšobný server H408b hlásil „server odpovedal 458“).
fn odmietnute(e: &Chyba) -> bool {
    matches!(stav_chyby(e), Some(403 | 429 | 458 | 509 | 551))
}

/// **A Fable zvuk:** otázka adresy (`?…` bez fragmentu), ak ju má.
fn otazka_adresy(a: &str) -> Option<&str> {
    a.split('#').next()?.split_once('?').map(|(_, q)| q).filter(|q| !q.is_empty())
}

/// **H408:** koľko ďalších vydaní sa skúsi, keď sa vybraté neotvorí (každý pokus = zoznam a prvý segment).
const NAJVIAC_ZALOH_ZVUKU: usize = 3;

impl ZvukZoznamu {
    fn novy(
        vydania: &[Vydanie],
        skupina: &str,
        z_variantu: bool,
        preferovany: Option<&str>,
        poradie: &[String],
    ) -> ZvukZoznamu {
        let indexy = zvukove(vydania, skupina);
        let v = vyber_zvuk_s_dovodom(vydania, skupina, preferovany, poradie);
        ZvukZoznamu {
            skupina: indexy.iter().map(|&i| vydania[i].clone()).collect(),
            vybrate: v.and_then(|(z, _)| indexy.iter().position(|&i| i == z)),
            dovod: v.map_or("prve", |x| x.1),
            z_variantu,
            riadok: riadok_zvuku(vydania, skupina, v.map(|x| x.0)),
            stereo: false,
        }
    }

    /// **H408b – film bez servera, zmiešaná skupina** (RFC 8216 §4.3.4.1.1 dovoľuje v jednej skupine vydania rôznych
    /// kodekov; X96 24. 12.: HE-AAC aj E-AC-3 v jednej skupine, kodek vydania zo zoznamu nevidno): keď má skupina
    /// stereo aj viackanálové vydania (`CHANNELS`), prvé sa skúsi stereo vydanie toho istého jazyka (spravidla AAC –
    /// hrá na každom televízore) a záložné vydania idú stereo pred viackanálovými. Viackanálové si človek zvolí
    /// v prehrávači. Skupina len jedného druhu ostáva bez zmeny.
    fn stereo_prve(mut self) -> ZvukZoznamu {
        let viac = |v: &Vydanie| v.kanalov.is_some_and(|k| k > 2);
        if !(self.skupina.iter().any(viac) && self.skupina.iter().any(|v| !viac(v))) {
            return self;
        }
        self.stereo = true;
        if let Some(i) = self.vybrate.filter(|&i| viac(&self.skupina[i])) {
            let jazyk = self.jazyk(i);
            let stereo = (0..self.skupina.len()).find(|&n| {
                !viac(&self.skupina[n]) && self.skupina[n].adresa.is_some() && self.jazyk(n) == jazyk
            });
            if stereo.is_some() {
                self.vybrate = stereo;
            }
        }
        self
    }

    /// Vydanie, ktoré si človek vybral: poradie medzi vydaniami s vlastným zoznamom.
    fn vyber_vydanie(&mut self, n: usize) {
        if let Some(i) = (0..self.skupina.len()).filter(|&i| self.skupina[i].adresa.is_some()).nth(n) {
            (self.vybrate, self.dovod) = (Some(i), "volba");
        }
    }

    /// Vybraté vydanie má vlastný zoznam (`URI`) – jeho index.
    fn vybrate_so_zoznamom(&self) -> Option<usize> {
        self.vybrate.filter(|&i| self.skupina[i].adresa.is_some())
    }

    /// Vydania na pokus o otvorenie (indexy do `skupina`, len s adresou) v poradí: vybraté, potom záložné –
    /// `DEFAULT=YES`, `AUTOSELECT=YES`, poradie v zozname (najviac [`NAJVIAC_ZALOH_ZVUKU`]). `variant_ma_zvuk` = otvorený
    /// variant má zvukovú stopu: vydanie bez adresy (zvuk vo variante) potom nič neotvára a skupina, ktorú variant
    /// neuvádza, sa nepoužije.
    fn pokusy(&self, variant_ma_zvuk: bool) -> Vec<usize> {
        let Some(vybrate) = self.vybrate else { return Vec::new() };
        let vo_variante = self.skupina[vybrate].adresa.is_none();
        if variant_ma_zvuk && (vo_variante || !self.z_variantu) {
            return Vec::new();
        }
        let mut zalohy: Vec<usize> =
            (0..self.skupina.len()).filter(|&i| i != vybrate && self.skupina[i].adresa.is_some()).collect();
        // H408b: v zmiešanej skupine filmu stereo pred viackanálovými
        let viac = |i: usize| self.stereo && self.skupina[i].kanalov.is_some_and(|k| k > 2);
        zalohy.sort_by_key(|&i| (viac(i), !self.skupina[i].predvolene, !self.skupina[i].automaticky, i));
        zalohy.truncate(NAJVIAC_ZALOH_ZVUKU);
        (!vo_variante).then_some(vybrate).into_iter().chain(zalohy).collect()
    }

    fn jazyk(&self, i: usize) -> Option<String> {
        self.skupina[i].jazyk.as_deref().map(zakladny_jazyk).filter(|j| !j.is_empty())
    }
}

/// **H408:** položka `CODECS` do záznamu. Text je zo zoznamu (zo siete): prejde len tvar RFC 6381 – kód z 2 až 4
/// znakov a časti za bodkou (písmená, číslice, pomlčka), najviac 24 znakov; čokoľvek iné je „?“ (nie orezané – do
/// záznamu sa nesmie dostať ani kúsok adresy či mena).
fn kodek_do_zaznamu(k: &str) -> &str {
    let kod = k.split('.').next().unwrap_or_default();
    let tvar = (2..=4).contains(&kod.len())
        && k.len() <= 24
        && k.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
    if tvar { k } else { "?" }
}

/// **H408:** riadok záznamu o výbere variantu filmu – `FILM_VARIANT variantov=<n> vybraty=<poradie> rozlisenie=<š>x<v>|?
/// tok_kbs=<n> kodeky=<CODECS|-> strop=<š>x<v> dovod=<v_hraniciach|nad_hranicou|najnizsi_tok> zvuk_skupina=<ano|nie>`
/// (len čísla a kodeky zo zoznamu – najviac 4, [`kodek_do_zaznamu`] – bez adries a mien).
pub fn riadok_variantu(
    h: &hls::HlavnyZoznam,
    i: usize,
    hranice: &hls::HraniceFilmu,
    dovod: hls::DovodVariantu,
) -> String {
    let v = &h.varianty[i];
    let kodeky = v.kodeky.iter().take(4).map(|k| kodek_do_zaznamu(k)).collect::<Vec<_>>().join(",");
    format!(
        "FILM_VARIANT variantov={} vybraty={} rozlisenie={} tok_kbs={} kodeky={} strop={}x{} dovod={} \
         zvuk_skupina={} (H408)",
        h.varianty.iter().filter(|x| !x.len_kluce).count(),
        h.varianty[..i].iter().filter(|x| !x.len_kluce).count() + 1,
        v.rozlisenie.map_or("?".into(), |(a, b)| format!("{a}x{b}")),
        v.sirka_pasma / 1000,
        if kodeky.is_empty() { "-" } else { &kodeky },
        hranice.strop.0,
        hranice.strop.1,
        dovod.slovo(),
        if v.zvuk.is_some() { "ano" } else { "nie" },
    )
}

/// H75: riadok záznamu `HLS: zvukových vydaní N (jazyky cs,en,…), vybraté <jazyk>` (len jazyky, nie mená ani
/// adresy; neznámy jazyk = `?`, zvuk vo variante = `(vo variante)`).
pub fn riadok_zvuku(vydania: &[Vydanie], skupina: &str, vybrate: Option<usize>) -> String {
    let jazyk = |i: usize| {
        vydania[i]
            .jazyk
            .as_deref()
            .map(zakladny_jazyk)
            .filter(|j| !j.is_empty())
            .unwrap_or_else(|| "?".into())
    };
    let v = zvukove(vydania, skupina);
    let jazyky: Vec<String> = v.iter().map(|&i| jazyk(i)).collect();
    let vybrate = match vybrate {
        Some(i) if vydania[i].adresa.is_some() => jazyk(i),
        Some(i) => format!("{} (vo variante)", jazyk(i)),
        None => "-".into(),
    };
    format!("HLS: zvukových vydaní {} (jazyky {}), vybraté {vybrate}", v.len(), jazyky.join(","))
}

/// Čas paketu v ns (PTS, inak DTS).
fn cas_paketu(stopy: &[Stopa], p: &Paket) -> Option<i64> {
    na_ns(p.pts.or(p.dts)?, stopy.get(p.stopa)?.zakladna)
}

/// Začiatky segmentov (ns od začiatku zoznamu).
fn zaciatky(z: &MedialnyZoznam) -> Vec<i64> {
    let mut t = 0i64;
    z.segmenty
        .iter()
        .map(|s| {
            let a = t;
            t = t.saturating_add(s.trvanie_ns.min(i64::MAX as u64) as i64);
            a
        })
        .collect()
}

/// Čo urobilo jedno podanie.
enum Podanie {
    /// do okna pribudlo n bajtov
    Pridane(usize),
    /// stiahnutie pokročilo (ďalší kus, inicializácia, nový segment)
    Pokrok,
    /// okno je plné – najprv nech číta čítačka
    Plne,
    /// zoznam nemá ďalší segment
    Nic,
    /// ďalší segment má inú inicializáciu – treba novú čítačku
    NovaInicializacia,
    /// **H152 (nález H150 D1):** hľadanie kľúča pri posune – segment [`Podavac::zastav_za`] je celý v okne, ďalší sa
    /// nesťahuje
    Zastavene,
}

/// Podávanie inicializácie a segmentov do živého zdroja.
/// Segment AES-128 (RFC 8216 §5.2): dešifrovanie CBC po kúskoch; posledný blok šifry sa drží, kým čítanie
/// neskončí – až potom sa z neho odstráni výplň PKCS #7.
struct Desifrovany {
    vnutri: Box<dyn Read + Send>,
    cbc: DesifrovanieCbc,
    sifra: Vec<u8>,
    von: Vec<u8>,
    od: usize,
    koniec: bool,
}

impl Desifrovany {
    fn nove(vnutri: Box<dyn Read + Send>, kluc: &[u8; 16], iv: &[u8; 16]) -> Desifrovany {
        let cbc = DesifrovanieCbc::nove(kluc, iv).expect("kľúč AES-128 má 16 B");
        Desifrovany { vnutri, cbc, sifra: Vec::new(), von: Vec::new(), od: 0, koniec: false }
    }
}

fn zle_sifrovanie(co: &str) -> std::io::Error {
    std::io::Error::new(ErrorKind::InvalidData, format!("HLS AES-128: {co}"))
}

impl Read for Desifrovany {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        while self.od >= self.von.len() {
            if self.koniec {
                return Ok(0);
            }
            let zaciatok = self.sifra.len();
            self.sifra.resize(zaciatok + KUS, 0);
            let n = loop {
                match self.vnutri.read(&mut self.sifra[zaciatok..]) {
                    Ok(n) => break n,
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Err(e) => {
                        self.sifra.truncate(zaciatok);
                        return Err(e);
                    }
                }
            };
            self.sifra.truncate(zaciatok + n);
            let hotovych = if n == 0 {
                self.koniec = true;
                if self.sifra.is_empty() || !self.sifra.len().is_multiple_of(16) {
                    return Err(zle_sifrovanie("segment nie je násobok 16 B"));
                }
                self.sifra.len()
            } else {
                // posledný celý blok (a neúplný zvyšok) počká na ďalší kúsok alebo koniec
                (self.sifra.len() / 16).saturating_sub(1) * 16
            };
            let mut blok: Vec<u8> = self.sifra.drain(..hotovych).collect();
            self.cbc.desifruj(&mut blok).map_err(|_| zle_sifrovanie("dĺžka"))?;
            if self.koniec {
                let n = bez_vyplne_pkcs7(&blok).map_err(|_| zle_sifrovanie("výplň PKCS #7"))?;
                blok.truncate(n);
            }
            self.von = blok;
            self.od = 0;
        }
        let n = buf.len().min(self.von.len() - self.od);
        buf[..n].copy_from_slice(&self.von[self.od..self.od + n]);
        self.od += n;
        Ok(n)
    }
}

/// IV segmentu: z `EXT-X-KEY`, inak číslo segmentu ako 128-bitové číslo big-endian (RFC 8216 §5.2).
fn iv_segmentu(iv: Option<[u8; 16]>, cislo: u64) -> [u8; 16] {
    iv.unwrap_or_else(|| u128::from(cislo).to_be_bytes())
}

struct Podavac {
    /// posledný kľúč AES-128: adresa a 16 B (nikdy do výpisu)
    kluc: Option<(String, [u8; 16])>,
    zivy: Arc<ZivyZdroj>,
    citany: Option<Box<dyn Read + Send>>,
    kus: Vec<u8>,
    kus_od: usize,
    /// číslo (Media Sequence Number) ďalšieho segmentu
    dalsi: u64,
    prvy: u64,
    init: Option<Inicializacia>,
    op: Opakovanie,
    /// H80: začiatky segmentov v živom zdroji – (číslo segmentu, poloha prvého bajtu) – na čas segmentu paketu
    hranice: std::collections::VecDeque<(u64, u64)>,
    /// H122: začiatok práve sťahovaného segmentu (číslo, bajty), kým sa nezistí značka ID3 Packed Audio
    hlava: Option<(u64, Vec<u8>)>,
    /// H122: (číslo segmentu, čas prvej vzorky zo značky ID3 v tikoch 90 kHz) – Packed Audio
    casy_id3: std::collections::VecDeque<(u64, u64)>,
    /// **H152 (nález H150 D1):** hľadanie kľúča pri posune – segment za týmto číslom sa nezačne sťahovať; koniec
    /// segmentu zistí čítačka (dôjdu jej údaje), nie prvý paket ďalšieho segmentu
    zastav_za: Option<u64>,
    /// **A Fable 206:** číslo segmentu, ktorého požiadavka zlyhala (telo sa nezačalo čítať; [`Podavac::dalsi`] naň
    /// stále ukazuje) – obnova zvuku filmu ho vynechá ([`KontajnerHls::obnov_zvuk_filmu`])
    nestiahnuty: Option<u64>,
    /// **A Fable 206:** inicializácia (`EXT-X-MAP`) je ISO BMFF (začína boxom) – každý segment potom musí začínať
    /// boxom ([`zacina_boxom`]); iné telo (stránka chyby so stavom 200) do okna nejde
    fmp4: bool,
    /// **H451:** inicializácia vydania stiahnutá vopred ([`ZvukVopred`]) – použije sa namiesto sťahovania
    init_vopred: Option<(Inicializacia, Vec<u8>)>,
    /// H451: bajty poslednej inicializácie (len malej – do [`NAJVIAC_INIT_VOPRED`]) – pri prepnutí na iné vydanie
    /// ostanú v [`KontajnerHls::vopred_zvuku`] na návrat
    init_bajty: Option<Vec<u8>>,
}

/// H80: koľko začiatkov segmentov si podávač pamätá.
const NAJVIAC_HRANIC: usize = 64;

impl Podavac {
    fn novy(okno: usize, od: u64, op: Opakovanie) -> Podavac {
        Podavac {
            kluc: None,
            zivy: ZivyZdroj::novy(okno),
            citany: None,
            kus: Vec::new(),
            kus_od: 0,
            dalsi: od,
            prvy: od,
            init: None,
            op,
            hranice: std::collections::VecDeque::new(),
            hlava: None,
            casy_id3: std::collections::VecDeque::new(),
            zastav_za: None,
            nestiahnuty: None,
            fmp4: false,
            init_vopred: None,
            init_bajty: None,
        }
    }

    /// H152: segment [`Podavac::zastav_za`] je celý v okne (aj posledný kus) – ďalší sa nesťahuje.
    fn zastaveny(&self) -> bool {
        self.zastav_za.is_some_and(|c| self.dalsi > c)
            && self.citany.is_none()
            && self.kus_od >= self.kus.len()
    }

    /// H80: číslo segmentu, z ktorého je bajt `pozicia` živého zdroja.
    fn segment_polohy(&self, pozicia: u64) -> Option<u64> {
        self.hranice.iter().rev().find(|(_, b)| *b <= pozicia).map(|(c, _)| *c)
    }

    /// Segment so zadaným číslom.
    fn segment(z: &MedialnyZoznam, cislo: u64) -> Option<&hls::Segment> {
        let i = cislo.checked_sub(z.segmenty.first()?.cislo)?;
        z.segmenty.get(usize::try_from(i).ok()?)
    }

    /// Prvý segment je celý v okne.
    fn prvy_hotovy(&self) -> bool {
        self.dalsi > self.prvy && self.citany.is_none() && self.kus_od >= self.kus.len()
    }

    fn podaj(
        &mut self,
        st: &Arc<dyn Stahovac>,
        z: &MedialnyZoznam,
        otazka: Option<&str>,
    ) -> Vysledok<Podanie> {
        if self.kus_od < self.kus.len() {
            let n = self.zivy.pridaj(&self.kus[self.kus_od..]);
            self.kus_od += n;
            return Ok(if n == 0 { Podanie::Plne } else { Podanie::Pridane(n) });
        }
        if let Some(r) = self.citany.as_mut() {
            self.kus.resize(KUS, 0);
            let n = loop {
                match r.read(&mut self.kus) {
                    Ok(n) => break n,
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Err(e) => return Err(chyba_io(e)),
                }
            };
            self.kus.truncate(n);
            self.kus_od = 0;
            if n == 0 {
                self.citany = None;
            }
            // H122: začiatok segmentu – značka ID3 Packed Audio (čas prvej vzorky) von z toku
            if self.hlava.is_some() {
                self.hlava_segmentu(n == 0)?;
            }
            return Ok(Podanie::Pokrok);
        }
        // H152: hľadanie kľúča pri posune – za segmentom so zastavením nič ďalšie
        if self.zastaveny() {
            return Ok(Podanie::Zastavene);
        }
        // H47: živý zoznam ušiel – segmenty, ktoré sme ešte nestiahli, z neho už zmizli (prehrávanie zaostalo
        // alebo zoznam sa dlho nenačítal) → pokračovať najstarším, ktorý v ňom je, ako nespojitosťou (inak by
        // `segment` navždy vracal `None` a prúd by stál)
        if let Some(prvy) = z.segmenty.first().map(|s| s.cislo)
            && self.dalsi < prvy
        {
            self.dalsi = prvy;
            self.zivy.nespojitost();
        }
        let Some(seg) = Podavac::segment(z, self.dalsi) else { return Ok(Podanie::Nic) };
        let desifrovanie = match &seg.sifrovanie {
            None => None,
            Some(Sifrovanie::Aes128 { adresa, iv, format }) if format == "identity" => {
                let a = s_otazkou(otazka, adresa);
                let kluc = match &self.kluc {
                    Some((k, kluc)) if *k == a => *kluc,
                    _ => {
                        let b = stiahni_cele(&**st, &a, None, 16, self.op)?;
                        let kluc: [u8; 16] = b
                            .try_into()
                            .map_err(|_| Chyba::PoskodeneData("HLS: kľúč AES-128 nemá 16 B".into()))?;
                        self.kluc = Some((a, kluc));
                        kluc
                    }
                };
                Some((kluc, iv_segmentu(*iv, seg.cislo)))
            }
            Some(_) => {
                return Err(Chyba::Chybajuce(
                    "HLS: šifrovanie SAMPLE-AES alebo iný KEYFORMAT LÝRA neprehrá (len AES-128)".into(),
                ));
            }
        };
        if seg.inicializacia.is_some() && seg.inicializacia != self.init {
            if self.init.is_some() {
                return Ok(Podanie::NovaInicializacia);
            }
            if let Some(i) = &seg.inicializacia {
                // H451: inicializácia stiahnutá vopred (prepnutie zvuku bez požiadavky navyše)
                self.kus = match self.init_vopred.take() {
                    Some((x, b)) if x == *i => b,
                    _ => stiahni_cele(
                        &**st,
                        &s_otazkou(otazka, &i.adresa),
                        i.rozsah,
                        NAJVIAC_INICIALIZACIA,
                        self.op,
                    )?,
                };
                self.init_bajty = (self.kus.len() <= NAJVIAC_INIT_VOPRED).then(|| self.kus.clone());
                self.kus_od = 0;
                // A Fable 206: inicializácia fMP4 (nie PAT/PMT MPEG-TS) – segmenty sa kontrolujú na začiatok boxom
                self.fmp4 = zacina_boxom(&self.kus);
            }
            self.init = seg.inicializacia.clone();
            return Ok(Podanie::Pokrok);
        }
        if seg.nespojitost && self.dalsi > self.prvy {
            self.zivy.nespojitost();
        }
        let adresa = s_otazkou(otazka, &seg.adresa);
        let telo = match st.stiahni(&adresa, seg.rozsah) {
            Ok(t) => t,
            Err(e) => {
                self.nestiahnuty = Some(seg.cislo);
                return Err(e);
            }
        };
        let telo: Box<dyn Read + Send> = Box::new(TeloSegmentu {
            st: st.clone(),
            adresa,
            rozsah: seg.rozsah,
            telo: Some(telo),
            precitane: 0,
            zlyhani: 0,
            op: self.op,
        });
        self.citany = Some(match desifrovanie {
            Some((kluc, iv)) => Box::new(Desifrovany::nove(telo, &kluc, &iv)),
            None => telo,
        });
        // H80: segment začína tu (predošlé bajty sú celé v okne – `kus` je prázdny)
        self.hranice.push_back((seg.cislo, self.zivy.prijatych()));
        if self.hranice.len() > NAJVIAC_HRANIC {
            self.hranice.pop_front();
        }
        // H122: prvé bajty segmentu sa najprv pozrú (značka ID3 Packed Audio)
        self.hlava = Some((seg.cislo, Vec::new()));
        self.dalsi += 1;
        Ok(Podanie::Pokrok)
    }

    /// **H122 – Packed Audio (RFC 8216 §3.4):** segment zvuku AAC (ADTS), MP3, AC-3 začína značkou ID3 s rámcom
    /// PRIV `com.apple.streaming.transportStreamTimestamp` – 33-bitový PTS MPEG-2 (90 kHz) prvej vzorky segmentu.
    /// Prvé bajty segmentu sa zbierajú, kým sa nezistí, či značka je a aká je dlhá; čas sa zapamätá pre segment
    /// a **značka nejde do okna** – čítačka ADTS by ju brala ako poškodenie (nespojitosť a reset dekodéra zvuku pri
    /// každom segmente). Bez značky (MPEG-TS, fMP4) idú bajty ďalej bez zmeny.
    ///
    /// **A Fable 206 – segment fMP4, ktorý nezačína boxom, je chyba.** \[F\] Server namiesto segmentu poslal so stavom
    /// 200 stránku chyby (HTML, JSON, text): čítačka fMP4 prvé 4 bajty vzala ako veľkosť boxu (≈ 1 GB), „preskočila“
    /// doň všetky ďalšie segmenty a prúd **potichu skončil** – zvuk zmĺkol do konca filmu bez riadka v zázname
    /// (MPEG-TS a balený zvuk také telo preskočia samy). Po inicializácii ISO BMFF ([`Podavac::fmp4`]) sa preto prvých
    /// 8 bajtov segmentu overí ([`zacina_boxom`]); iné telo do okna nejde a je chybou s hrubým druhom tela (bez
    /// adries) – živý prúd pokračuje ďalším segmentom (obnova H75), zvuk filmu tiež
    /// ([`KontajnerHls::obnov_zvuk_filmu`]), obraz filmu skončí chybou so zrozumiteľným dôvodom.
    fn hlava_segmentu(&mut self, koniec_segmentu: bool) -> Vysledok<()> {
        let Some((cislo, mut h)) = self.hlava.take() else { return Ok(()) };
        h.extend_from_slice(&self.kus);
        self.kus.clear();
        let rozhodnute = match dlzka_id3(&h) {
            // ešte nevedno (málo bajtov)
            None if h.len() < 10 && h.starts_with(&b"ID3"[..h.len().min(3)]) && !koniec_segmentu => None,
            // A Fable 206: na posúdenie prvého boxu fMP4 treba 8 bajtov
            None if self.fmp4 && h.len() < 8 && !koniec_segmentu => None,
            None => Some(0),
            Some(d) if d > NAJVIAC_ID3 => Some(0),
            Some(d) if h.len() >= d => {
                if let Some(t) = cas_z_id3(&h[..d]) {
                    self.casy_id3.push_back((cislo, t));
                    if self.casy_id3.len() > NAJVIAC_HRANIC {
                        self.casy_id3.pop_front();
                    }
                }
                Some(d)
            }
            Some(_) if koniec_segmentu => Some(0),
            Some(_) => None,
        };
        if self.fmp4 && rozhodnute == Some(0) && h.len() >= 8 && !zacina_boxom(&h) {
            return Err(Chyba::PoskodeneData(format!(
                "HLS: segment fMP4 nezačína boxom ({} bajtov≥{})",
                crate::s3::podpis_zaciatku(&h[..h.len().min(64)]),
                h.len()
            )));
        }
        match rozhodnute {
            Some(od) => {
                self.kus = h.split_off(od.min(h.len()));
                self.kus_od = 0;
            }
            None => self.hlava = Some((cislo, h)),
        }
        Ok(())
    }

    /// H122: čas prvej vzorky segmentu `cislo` zo značky ID3 (tiky 90 kHz, 33 bitov).
    fn cas_id3(&self, cislo: u64) -> Option<u64> {
        self.casy_id3.iter().rev().find(|(c, _)| *c == cislo).map(|(_, t)| *t)
    }
}

/// **A Fable 206:** začína `h` hlavičkou boxu ISO BMFF (ISO/IEC 14496-12 §4.2)? Veľkosť 1 (64-bitová za typom) alebo
/// 8 B až 512 MiB a typ zo štyroch písmen, číslic alebo medzier ASCII (`styp`, `moof`, `sidx`, `emsg`, `prft`, `ftyp`,
/// `mdat`, `free`, `uuid` …). Text (stránka chyby, JSON – každý tlačiteľný prvý bajt dáva „veľkosť“ ≥ 512 MiB),
/// paket MPEG-TS (0x47…) ani nuly ním nie sú. Menej ako 8 bajtov = nie.
fn zacina_boxom(h: &[u8]) -> bool {
    let Some(&[a, b, c, d, t0, t1, t2, t3]) = h.first_chunk::<8>() else { return false };
    let v = u32::from_be_bytes([a, b, c, d]);
    (v == 1 || (8..512 << 20).contains(&v))
        && [t0, t1, t2, t3].iter().all(|x| x.is_ascii_alphanumeric() || *x == b' ')
}

/// H122: najdlhšia značka ID3 na začiatku segmentu, ktorá sa ešte zbiera (dlhšia ide do okna bez zmeny).
const NAJVIAC_ID3: usize = 64 << 10;

/// Vlastník rámca PRIV s časom Packed Audio (RFC 8216 §3.4).
const VLASTNIK_CASU: &[u8] = b"com.apple.streaming.transportStreamTimestamp";

/// Číslo „synchsafe“ (ID3v2.4 §6.2): 4 bajty po 7 bitoch.
fn synchsafe(b: &[u8]) -> Option<usize> {
    (b.len() >= 4 && b[..4].iter().all(|x| x & 0x80 == 0))
        .then(|| b[..4].iter().fold(0usize, |a, &x| (a << 7) | usize::from(x)))
}

/// H122: celková dĺžka značky ID3v2 na začiatku `h` (hlavička 10 B + telo + päta 10 B, ID3v2.4 §3.1, §3.4);
/// `None` = `h` nezačína značkou alebo je kratšie ako hlavička.
fn dlzka_id3(h: &[u8]) -> Option<usize> {
    if h.len() < 10 || &h[..3] != b"ID3" || h[3] == 0xFF || h[4] == 0xFF {
        return None;
    }
    let telo = synchsafe(&h[6..10])?;
    Some(10 + telo + if h[5] & 0x10 != 0 { 10 } else { 0 })
}

/// Odstránenie nesynchronizácie (ID3v2.4 §6.1): `FF 00` → `FF`.
fn bez_nesynchronizacie(d: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(d.len());
    let mut i = 0;
    while i < d.len() {
        v.push(d[i]);
        i += if d[i] == 0xFF && d.get(i + 1) == Some(&0) { 2 } else { 1 };
    }
    v
}

/// **H122:** čas z rámca PRIV `com.apple.streaming.transportStreamTimestamp` celej značky ID3v2.3/2.4 `z`
/// (RFC 8216 §3.4: 8 B big-endian, horných 31 bitov nula – 33-bitový PTS MPEG-2 v tikoch 90 kHz). Rámce ID3v2.3
/// §3.3 a ID3v2.4 §4 (veľkosť v 2.4 „synchsafe“, rozšírená hlavička, nesynchronizácia, indikátor dĺžky);
/// komprimovaný alebo šifrovaný rámec sa preskočí.
fn cas_z_id3(z: &[u8]) -> Option<u64> {
    let verzia = *z.get(3)?;
    if !(3..=4).contains(&verzia) {
        return None;
    }
    // H131 (nález H129 d6): krátky vstup (4–5 B) bez paniky
    let priznaky = *z.get(5)?;
    let telo = z.get(10..10 + synchsafe(z.get(6..10)?)?)?;
    // ID3v2.3: nesynchronizácia platí pre celú značku (aj hlavičky rámcov)
    let telo = if verzia == 3 && priznaky & 0x80 != 0 { bez_nesynchronizacie(telo) } else { telo.to_vec() };
    let mut i = 0usize;
    if priznaky & 0x40 != 0 {
        // rozšírená hlavička: 2.4 dĺžka vrátane seba (synchsafe), 2.3 dĺžka bez 4 B dĺžky
        let d = telo.get(..4)?;
        // checked_add: na 32-bitových cieľoch (ARMv6/ARMv7, WASM) by 0xFFFFFFFF + 4 pretieklo
        i = if verzia == 4 {
            synchsafe(d)?
        } else {
            (u32::from_be_bytes(d.try_into().ok()?) as usize).checked_add(4)?
        };
    }
    while i < telo.len() && telo.len() - i >= 10 && telo[i] != 0 {
        let id = &telo[i..i + 4];
        let d = &telo[i + 4..i + 8];
        let velkost =
            if verzia == 4 { synchsafe(d)? } else { u32::from_be_bytes(d.try_into().ok()?) as usize };
        let format = telo[i + 9];
        let koniec = (i + 10).checked_add(velkost)?;
        let udaje = telo.get(i + 10..koniec)?;
        i = koniec;
        if id != b"PRIV" {
            continue;
        }
        // 2.4: komprimovaný (0x08) alebo šifrovaný (0x04) rámec nie; 2.3: 0x80 a 0x40
        let (kompr, sifr) = if verzia == 4 { (0x08, 0x04) } else { (0x80, 0x40) };
        if format & (kompr | sifr) != 0 {
            continue;
        }
        let mut udaje = if verzia == 4 && (format & 0x02 != 0 || priznaky & 0x80 != 0) {
            bez_nesynchronizacie(udaje)
        } else {
            udaje.to_vec()
        };
        // 2.4: indikátor dĺžky údajov (4 B synchsafe pred údajmi)
        if verzia == 4 && format & 0x01 != 0 {
            udaje = udaje.get(4..)?.to_vec();
        }
        let Some(nula) = udaje.iter().position(|&b| b == 0) else { continue };
        if &udaje[..nula] != VLASTNIK_CASU {
            continue;
        }
        let t: [u8; 8] = udaje.get(nula + 1..nula + 9)?.try_into().ok()?;
        return Some(u64::from_be_bytes(t) & ((1 << 33) - 1));
    }
    None
}

/// Prúd HLS ako kontajner s posunom.
pub struct KontajnerHls {
    st: Arc<dyn Stahovac>,
    /// adresa mediálneho zoznamu (s podpisom – nikdy do výpisov)
    adresa: String,
    otazka: Option<String>,
    zoznam: MedialnyZoznam,
    zaciatky: Vec<i64>,
    volby: VolbyHls,
    p: Podavac,
    k: Box<dyn Kontajner>,
    stopy: Vec<Stopa>,
    zaciatok_ns: Option<i64>,
    caka: bool,
    dalsie_nacitanie: Option<Instant>,
    /// H75: živý prúd po chybe – čas ďalšieho pokusu o obnovu
    obnova_o: Option<Instant>,
    /// H75: čakanie pred týmto pokusom (do hlásenia)
    obnova_cakanie: Duration,
    /// H75: pokusov od posledných bajtov segmentu (odstup 1×, 2×, 4×, potom stále 8× prvého)
    pokusov_obnovy: u32,
    /// H75: posledná chyba bola 404/410 – segment už server nemá
    obnova_mimo_okna: bool,
    /// **H131 (nález H129 d3):** chyby obnovy s telom bez close_notify (TLS) – riadok pri zatvorení
    bez_close_notify: u32,
    /// H75: samostatné zvukové vydanie (vlastný mediálny zoznam a sťahovanie); H106: živé vo vlastnom vlákne
    zvuk: Option<Zvuk>,
    /// H75: index prvej zvukovej stopy v [`KontajnerHls::stopy`]
    zvuk_od: usize,
    /// H104: stopa variantu → stopa spojeného prúdu (`None` = zvuk vo variante, vynechaný pri samostatnom vydaní)
    mapa_variantu: Option<Vec<Option<usize>>>,
    /// H75: paket čakajúci na spojenie podľa času – 0 obraz (variant), 1 zvuk
    spoj_cakajuci: [Option<Paket>; 2],
    spoj_skonceny: [bool; 2],
    /// čas posledného odovzdaného paketu každého prúdu (ns)
    spoj_posledny: [Option<i64>; 2],
    spoj_caka: bool,
    /// H75: časové osi obrazu a zvuku porovnané (prvé pakety); posun času zvuku v tikoch jeho stopy
    spoj_zladene: bool,
    zvuk_posun: Option<i64>,
    /// H80: zvukové vydania skupiny s vlastným zoznamom (na prepnutie) a práve hrajúce
    vydania_zvuku: Vec<Vydanie>,
    zvuk_index: Option<usize>,
    /// H80: (číslo segmentu zvuku, čas jeho prvého paketu v ns) – na nájdenie segmentu pri prepnutí
    zvuk_segmenty: std::collections::VecDeque<(u64, i64)>,
    /// H80: po prepnutí – pakety nového zvuku s časom do tohto (ns) sa zahodia (už zneli v starom jazyku)
    zvuk_prah: Option<i64>,
    /// H80: po prepnutí – prvý paket nového zvuku sa zladí s týmto časom (ns); H122: `true` = začiatok toho istého
    /// segmentu (presné), `false` = poloha prehrávania (odhad)
    zvuk_zladit_s: Option<(i64, bool)>,
    /// H106: odkedy obraz čaká na zvuk z vlákna (prázdna fronta)
    zvuk_caka_od: Option<Instant>,
    /// H106: obraz ide sám (zvuk z vlákna nejde) – ohlásené do záznamu, pri návrate zvuku sa ohlási jeho čas
    zvuk_sam: bool,
    /// H106: zmena jazyka živého zvuku – nové vydanie sa otvára vo vlákne
    prepinanie: Option<Prepinanie>,
    /// H106: zoznam sa od poslednej otázky zmenil ([`KontajnerHls::zoznam_zmeneny`])
    zoznam_zmena: bool,
    /// H108 nález 2: vydanie skončilo chybou – hrá zvuk vo variante (index jeho stopy vo variante)
    zvuk_variantu: Option<usize>,
    /// **H122:** Packed Audio – (segment, posun času paketov v tikoch stopy) zo značky ID3 segmentu
    id3_posun: Option<(u64, i64)>,
    /// H122: rozbalenie 33-bitových časov zo značiek ID3
    id3_rozbalenie: Rozbalenie33,
    /// **H148:** pakety samostatného zvuku zahodené na začiatku (štart, posun), lebo sú pred prvým paketom obrazu
    /// (počet, prvý a posledný čas v ns) – ohlási sa raz pri prvom pakete obrazu
    zvuk_pred_obrazom: (u64, Option<i64>, Option<i64>),
    /// **H148:** pakety variantu prečítané pri posune (hľadanie kľúčovej snímky v segmente) – idú von prvé
    vratene: std::collections::VecDeque<Paket>,
    /// **H152 (nález H150 D1):** posuny za sebou, pri ktorých hľadanie kľúča nenašlo v segmentoch ani jeden kľúčový
    /// paket obrazu (kľúče sa v prúde nerozoznávajú) – od [`POSUNOV_BEZ_KLUCA`] sa už nehľadá; **H158:** vynuluje
    /// ho aj kľúčový paket obrazu pri prehrávaní ([`Kontajner::dalsi_paket`])
    posunov_bez_kluca: u8,
    /// **A Fable 206:** koľkokrát zvukové vydanie filmu po chybe segmentu pokračovalo ďalším segmentom
    /// ([`KontajnerHls::obnov_zvuk_filmu`], najviac [`NAJVIAC_OBNOV_ZVUKU`])
    obnov_zvuku: u8,
    /// A Fable 206: prvý paket zvuku po obnove nesie `prerusenie` (dekodér sa vyprázdni – medzi segmentmi je diera)
    zvuk_po_obnove: bool,
    /// **H451:** zoznamy a inicializácie zvukových vydaní stiahnuté vopred (index = [`KontajnerHls::vydania_zvuku`])
    vopred_zvuku: Vec<Option<ZvukVopred>>,
    /// H451: vydania, ktorých zoznam sa už skúsil stiahnuť vopred (raz za film)
    vopred_skusene: Vec<bool>,
    /// A Fable D zvuk: koniec posledného sťahovania vopred (odstup [`VOPRED_ODSTUP`])
    vopred_naposledy: Option<Instant>,
    /// H451: nové vydanie s iným kodekom čaká na výmenu dekodéra v prehrávači
    cakajuci_zvuk: Option<CakajuciZvuk>,
    /// **H451:** hrajúce vydanie má inú časovú základňu ako stopa z otvorenia (jadro a fronta vlákna rátajú podľa
    /// nej) – časy jeho paketov sa prepočítajú z tejto (vlastnej) na základňu stopy
    zvuk_mierka: Option<orchidea_jadro::Zlomok>,
}

/// **A Fable 206:** koľkokrát za film smie zvukové vydanie po chybe segmentu pokračovať ďalším segmentom – potom
/// končí ako doteraz (zvuk vo variante alebo len obraz).
const NAJVIAC_OBNOV_ZVUKU: u8 = 6;

/// **H451 (vlastník 25. 12.: prvé prepnutie jazyka filmu 15–60 s):** zoznam zvukového vydania a jeho inicializácia
/// stiahnuté vopred – prepnutie jazyka potom stiahne len prvý segment nového zvuku (o dve požiadavky menej).
#[derive(Clone)]
struct ZvukVopred {
    zoznam: MedialnyZoznam,
    init: Option<(Inicializacia, Vec<u8>)>,
}

/// H451: zoznamy ostatných zvukových vydaní filmu sa sťahujú (po jednom, raz za film), až keď obraz prečítal toľko
/// od začiatku (ns) – štart filmu má prednosť. Zoznam a inicializácia sú malé (kB); nič sa nesťahuje trvalo.
const VOPRED_PO_NS: i64 = 8_000_000_000;
/// **A Fable D zvuk:** sťahovanie vopred beží vo vlákne, ktoré číta obraz aj zvuk – kým trvá, do fronty nič
/// nepribúda. Film s 12 vydaniami = 22 požiadaviek za sebou hneď po prvých 8 s obrazu (pri pokračovaní od polohy
/// hneď po prvom pakete); pomalý server alebo jedno visiace vydanie by zastavili film, ktorý človek ani neprepína.
/// Preto vopred len so zásobou vo fronte vlákna aspoň toľko (ns pred polohou prehrávania), …
const VOPRED_ZASOBA_NS: i64 = 30_000_000_000;
/// … najviac jedno vydanie za toľko, a po prvej chybe alebo pomalom vydaní (nad [`VOPRED_NAJDLHSIE`]) už žiadne
/// (ostatné sa stiahnu až pri prepnutí, ako pred H451).
const VOPRED_ODSTUP: Duration = Duration::from_secs(2);
const VOPRED_NAJDLHSIE: Duration = Duration::from_secs(3);
/// H451: najväčšia inicializácia, ktorá sa drží v pamäti na prepnutie zvuku a na posun.
const NAJVIAC_INIT_VOPRED: usize = 64 << 10;
/// H451: najdlhšie čakanie na výmenu dekodéra prehrávačom – potom hrá doterajší zvuk.
const CAKANIE_NA_DEKODER: Duration = Duration::from_secs(10);
/// H451: toľko sa na odpoveď prehrávača čaká hneď pri prepnutí (vo vlákne sťahovania); potom pri každom pakete.
const CAKANIE_NA_DEKODER_HNED: Duration = Duration::from_millis(750);

/// **H451:** nové vydanie s iným kodekom (AAC → E-AC-3) je otvorené a čaká, kým prehrávač vymení dekodér zvuku
/// ([`VolbaZvuku::treba_dekoder`]); dovtedy hrá doterajší zvuk.
struct CakajuciZvuk {
    i: usize,
    novy: Box<KontajnerHls>,
    /// stopa nového zvuku pre jadro (číslo stopy doterajšej, jazyk z vydania)
    stopa: Stopa,
    seg: Option<(u64, i64)>,
    t: Option<i64>,
    popis: String,
    od: Instant,
}

/// H75/H106: samostatné zvukové vydanie.
enum Zvuk {
    /// VOD (S3) a rastúci zoznam: v tom istom vlákne ako obraz (ako doteraz)
    Priamo(Box<KontajnerHls>),
    /// živý prúd: vo vlastnom vlákne „lyra-zvuk“
    Vlakno(ZvukVoVlakne),
}

/// H106: zmena jazyka živého zvuku – nové vydanie `i` sa otvára vo vlastnom vlákne.
struct Prepinanie {
    i: usize,
    z: ZvukVoVlakne,
    popis: String,
    /// segment starého zvuku pri žiadosti (číslo, čas začiatku ns)
    seg: Option<(u64, i64)>,
    od: Instant,
}

impl std::fmt::Debug for KontajnerHls {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "KontajnerHls({} segmentov, ďalší {}, koniec zoznamu {}, {:?})",
            self.zoznam.segmenty.len(),
            self.p.dalsi,
            self.zoznam.koniec,
            self.k.format()
        )
    }
}

/// Otvorí prúd HLS (hlavný alebo mediálny zoznam) od začiatku (alebo od `EXT-X-START`). H75: variant so
/// samostatným zvukovým vydaním dostane aj jeho zvuk.
///
/// **H408 (X96 24. 12.: film IPTV cez HLS hral obraz 1280 × 720 bez zvuku):**
/// - film bez servera ([`VolbyHls::film`]): variant = najvyšší, ktorý krabička dekóduje, v strope voľby (riadok
///   `FILM_VARIANT`); živé stanice a plán S3 ako doteraz;
/// - vybraté zvukové vydanie sa neotvorilo → skúsia sa ďalšie vydania skupiny (`DEFAULT=YES`, `AUTOSELECT=YES`,
///   poradie; nie pri živom prúde – tam ostáva jeden pokus, prepnutie stanice nesmie čakať);
/// - variant skupinu zvuku neuvádza (alebo zoznam tvrdí „zvuk vo variante“) a sám zvuk nemá → vydanie zo zoznamu
///   ([`skupina_zoznamu`]) namiesto filmu bez zvuku;
/// - čo sa vybralo, ide do voľby zvuku ([`VolbaZvuku::vyber`]) – prehrávač z toho píše riadok `FILM_ZVUK`.
pub fn otvor(st: Arc<dyn Stahovac>, adresa: &str, volby: VolbyHls) -> Vysledok<KontajnerHls> {
    let otazka = if volby.doplnit_otazku {
        adresa.split_once('?').map(|(_, q)| q.split('#').next().unwrap_or_default().to_string())
    } else {
        None
    };
    let op = Opakovanie::z(&volby);
    // A Fable zvuk: film bez servera sťahuje po jednom (účet IPTV = jedno sledovanie; obraz a zvukové vydanie
    // nikdy dve otvorené telá naraz)
    let st: Arc<dyn Stahovac> = if volby.film.is_some() { Arc::new(PoJednom::novy(st)) } else { st };
    let povodna = adresa.to_string();
    // A Fable 206: odpovede 206 na požiadavky bez `Range` počas otvárania (počty tohto vlákna)
    let pocty_pred = crate::http::pocty_206();
    // H75, H408: zvukové vydania hlavného zoznamu pre vybraný variant
    let mut zvuk_zoznamu: Option<ZvukZoznamu> = None;
    // H450: vydania titulkov vybraného variantu
    let mut titulky_variantu = Vec::new();
    let pref = volby.volba_zvuku.as_ref().and_then(|v| v.preferovany().map(str::to_string));
    // H83: poradie jazykov z nastavení Domova (bez voľby predvolené)
    let poradie =
        volby.volba_zvuku.as_ref().map_or_else(volba_zvuku::predvolene_poradie, |v| v.poradie().to_vec());
    let (adresa, zoznam) = match nacitaj_zoznam(&*st, adresa, op)? {
        Hls::Medialny(m) => (adresa.to_string(), m),
        Hls::Hlavny(h) => {
            let bez_variantu = || Chyba::Chybajuce("HLS: hlavný zoznam nemá variant".into());
            let i = match &volby.film {
                // H408: film bez servera – najvyšší variant, ktorý krabička dekóduje
                Some(hranice) => {
                    let (i, dovod) = hls::vyber_variant_filmu(&h, hranice).ok_or_else(bez_variantu)?;
                    hlas_text(&volby, &riadok_variantu(&h, i, hranice, dovod));
                    i
                }
                None => hls::vyber_variant(&h, &volby.moznosti).ok_or_else(bez_variantu)?,
            };
            titulky_variantu =
                crate::titulky_hls::vydania_variantu(&h.vydania, h.varianty[i].titulky.as_deref());
            if !titulky_variantu.is_empty() {
                let jazyky: Vec<String> = titulky_variantu
                    .iter()
                    .map(|t| {
                        let j = t.jazyk.as_deref().map(zakladny_jazyk).unwrap_or_default();
                        let j: String = j.chars().filter(char::is_ascii_alphanumeric).take(8).collect();
                        let j = if j.is_empty() { "-".to_string() } else { j };
                        if t.vynutene { format!("{j}:vynutene") } else { j }
                    })
                    .collect();
                hlas_text(
                    &volby,
                    &format!(
                        "HLS: titulkových vydaní {} (jazyky {})",
                        titulky_variantu.len(),
                        jazyky.join(",")
                    ),
                );
            }
            let skupina_variantu = h.varianty[i].zvuk.as_deref();
            if let Some(g) = skupina_variantu {
                let z = vyber_zvuk_poradie(&h.vydania, g, pref.as_deref(), &poradie);
                hlas_text(&volby, &riadok_zvuku(&h.vydania, g, z));
            }
            // H408: variant bez skupiny (alebo so skupinou, ktorú zoznam nemá) – skupina zo zoznamu, použije sa
            // len keď variant sám zvuk nemá
            let pre_film = |zz: ZvukZoznamu| if volby.film.is_some() { zz.stereo_prve() } else { zz };
            zvuk_zoznamu = match skupina_variantu.filter(|g| !zvukove(&h.vydania, g).is_empty()) {
                Some(g) => Some(pre_film(ZvukZoznamu::novy(&h.vydania, g, true, pref.as_deref(), &poradie))),
                None => skupina_zoznamu(&h.vydania)
                    .map(|g| pre_film(ZvukZoznamu::novy(&h.vydania, g, false, pref.as_deref(), &poradie))),
            };
            let a = s_otazkou(otazka.as_deref(), &h.varianty[i].adresa);
            match nacitaj_zoznam(&*st, &a, op)? {
                Hls::Medialny(m) => (a, m),
                Hls::Hlavny(_) => {
                    return Err(Chyba::PoskodeneData("HLS: variant odkazuje na hlavný zoznam".into()));
                }
            }
        }
    };
    if let (Some(zz), Some(n)) = (&mut zvuk_zoznamu, volby.volba_zvuku.as_ref().and_then(|v| v.ziadane())) {
        zz.vyber_vydanie(n);
    }
    if let (Some(h), Some(t)) =
        (&volby.cas_programu, zoznam.segmenty.first().and_then(|s| s.cas_programu.as_deref()))
    {
        h(t);
    }
    // H106: živý prúd – zvuk vo vlastnom vlákne, otvára sa súbežne s obrazom
    let zivy = volby.zivy_bez_konca && !zoznam.koniec;
    let adresa_vydania =
        |zz: &ZvukZoznamu, j: usize| zz.skupina[j].adresa.as_deref().map(|a| s_otazkou(otazka.as_deref(), a));
    // vybraté vydanie skupiny variantu so zoznamom – prvý pokus (živé sa otvára už teraz)
    let vopred = zvuk_zoznamu
        .as_ref()
        .filter(|zz| zz.z_variantu)
        .and_then(|zz| zz.vybrate_so_zoznamom().and_then(|j| adresa_vydania(zz, j)));
    // (vlákno sa nedá spustiť – WASI – zvuk ako doteraz v tomto vlákne)
    let mut vo_vlakne = match &vopred {
        Some(a) if zivy => spusti_zvuk(&st, a.clone(), otazka.clone(), &volby, |_| None).ok(),
        _ => None,
    };
    let mut s = KontajnerHls::novy(st.clone(), adresa, otazka.clone(), zoznam, volby.clone())?;
    s.stopy = s.k.stopy().to_vec();
    s.zaciatok_ns = s.k.zaciatok_ns();
    // H450: titulky HLS – vydania, sťahovač filmu (po jednom) a začiatok osi; sťahuje sa až na voľbu
    if let Some(t) = &volby.titulky {
        t.nastav(titulky_variantu, st.clone(), s.zaciatok_ns.unwrap_or(0), volby.hlasenie.clone());
        // H456 (Fable N3): titulky idú tým istým spojením ako film – požiadavka len so zásobou fronty filmu (fronta
        // vlákna z voľby zvuku; bez nej – skúšky, nástroje – ako doteraz)
        t.nastav_zasobu(volby.volba_zvuku.clone().map(|v| -> crate::titulky_hls::SmieSietovat {
            Arc::new(move || v.fronta().is_none_or(|f| f.ma_zasobu(crate::titulky_hls::ZASOBA_NS)))
        }));
    }
    // A Fable 206: zoznamy a začiatok obrazu
    let pocty_obrazu = crate::http::pocty_206().od(&pocty_pred);
    if let Some(r) = riadok_206(&pocty_obrazu) {
        hlas_text(&volby, &format!("HLS: server odpovedá 206 aj bez Range ({r})"));
    }
    let variant_ma_zvuk = s.stopy.iter().any(|t| t.druh == DruhStopy::Zvuk);
    let pokusy = zvuk_zoznamu.as_ref().map(|zz| zz.pokusy(variant_ma_zvuk)).unwrap_or_default();
    if let Some(zz) = zvuk_zoznamu.as_ref().filter(|zz| !zz.z_variantu && !pokusy.is_empty()) {
        hlas_text(&volby, "HLS: variant neuvádza skupinu zvuku a zvuk nemá – vydanie zo zoznamu (H408)");
        hlas_text(&volby, &zz.riadok);
    }
    // otvorené vydanie: zvuk, jeho stopy a index do skupiny
    let mut otvorene: Option<(Zvuk, Vec<Stopa>, usize)> = None;
    let mut neotvorenych = 0usize;
    for (n, &j) in pokusy.iter().enumerate() {
        let Some(a) = zvuk_zoznamu.as_ref().and_then(|zz| adresa_vydania(zz, j)) else { continue };
        if let Some(v) = &volby.volba_zvuku {
            v.nastav_segmenty(None);
        }
        let pocty_pred = crate::http::pocty_206();
        // živý prúd vo vlastnom vlákne (prvý pokus už beží); vlákno sa nedá spustiť – v tomto vlákne
        let vlakno = match vo_vlakne.take() {
            Some(v) => Some(v),
            None if zivy => spusti_zvuk(&st, a.clone(), otazka.clone(), &volby, |_| None).ok(),
            None => None,
        };
        let r = match vlakno {
            Some(mut v) => match v.cakaj_na_otvorenie(volby.cakanie_na_zvuk) {
                Some(Ok(o)) => Ok((Zvuk::Vlakno(v), o.stopy)),
                Some(Err(e)) => Err(e),
                None => {
                    hlas_text(
                        &volby,
                        &format!(
                            "HLS: zvukové vydanie neodpovedá ({} ms po obraze) – len obraz",
                            volby.cakanie_na_zvuk.as_millis()
                        ),
                    );
                    Err(Chyba::VstupVystup("HLS: zvuk neodpovedá".into()))
                }
            },
            None => {
                let mut r = otvor_zvuk(st.clone(), a.clone(), otazka.clone(), &volby);
                // H408b: server vydanie odmietol (obmedzenie účtu panela IPTV) – krátko počkať a skúsiť to isté
                // vydanie znova, až potom ďalšie
                for cakanie in ODSTUPY_ODMIETNUTIA {
                    if !r.as_ref().is_err_and(odmietnute) || !crate::vlakno::spi(cakanie) {
                        break;
                    }
                    hlas_text(
                        &volby,
                        &format!(
                            "HLS: zvukové vydanie {}/{} server odmietol – znova po {} s",
                            n + 1,
                            pokusy.len(),
                            cakanie.as_secs()
                        ),
                    );
                    r = otvor_zvuk(st.clone(), a.clone(), otazka.clone(), &volby);
                }
                // A Fable zvuk: server vydanie odmieta (4xx) a jeho adresa nemá otázku, hoci adresa variantu alebo
                // filmu ju má (token relácie – zoznam ho dal riadkom s adresou, nie atribútu `URI="…"`) → to isté
                // vydanie s touto otázkou, aj pre jeho segmenty bez otázky
                if r.as_ref().is_err_and(|e| stav_chyby(e).is_some_and(|s| (400..500).contains(&s)))
                    && otazka_adresy(&a).is_none()
                {
                    let mut skusene: Vec<&str> = Vec::new();
                    for q in [otazka_adresy(&s.adresa), otazka_adresy(&povodna)].into_iter().flatten() {
                        if skusene.contains(&q) {
                            continue;
                        }
                        skusene.push(q);
                        if let Ok(z) = otvor_zvuk(st.clone(), format!("{a}?{q}"), Some(q.to_string()), &volby)
                        {
                            hlas_text(
                                &volby,
                                &format!(
                                    "HLS: zvukové vydanie {}/{} otvorené s otázkou adresy {} (server ho bez nej \
                                     odmietol)",
                                    n + 1,
                                    pokusy.len(),
                                    if skusene.len() == 1 { "variantu" } else { "filmu" }
                                ),
                            );
                            r = Ok(z);
                            break;
                        }
                    }
                }
                r.map(|z| {
                    let stopy = z.stopy.clone();
                    (Zvuk::Priamo(Box::new(z)), stopy)
                })
            }
        };
        // A Fable 206: zoznam, inicializácia a prvý segment vydania so stavom 206 bez `Range` – do záznamu (značka
        // „HLS: zvukové vydanie“ ide aj do čiernej skrinky), či sa vydanie otvorilo alebo nie
        if let Some(r) = riadok_206(&crate::http::pocty_206().od(&pocty_pred)) {
            hlas_text(
                &volby,
                &format!(
                    "HLS: zvukové vydanie {}/{} – server odpovedá 206 aj bez Range: zvuk {r}; obraz {}×",
                    n + 1,
                    pokusy.len(),
                    pocty_obrazu.spolu()
                ),
            );
        }
        match r {
            Ok((z, stopy)) => {
                // H408b: typ segmentov z otvoreného kontajnera, keď ho zoznam nepovedal (prípona, `EXT-X-MAP`)
                if let (Some(v), Zvuk::Priamo(k)) = (&volby.volba_zvuku, &z)
                    && v.segmenty().is_none_or(|t| t == "?")
                {
                    v.nastav_segmenty(Some(typ_kontajnera(&k.k.format())));
                }
                if n > 0 {
                    hlas_text(
                        &volby,
                        &format!(
                            "HLS: zvukové vydanie sa neotvorilo ({neotvorenych}×) – hrá záložné vydanie"
                        ),
                    );
                }
                otvorene = Some((z, stopy, j));
                break;
            }
            Err(e) => {
                neotvorenych += 1;
                // H408b: prečo sa vydanie neotvorilo – do záznamu (bez adries) aj do voľby pre riadok `FILM_ZVUK`
                let typ = volby.volba_zvuku.as_ref().and_then(|v| v.segmenty()).unwrap_or("?");
                let dovod = dovod_bez_adries(&e);
                hlas_text(
                    &volby,
                    &format!(
                        "HLS: zvukové vydanie {}/{} sa neotvorilo (segmenty {typ}): {dovod}",
                        n + 1,
                        pokusy.len()
                    ),
                );
                if let Some(v) = &volby.volba_zvuku {
                    v.nastav_neotvorene(dovod);
                }
                // živý prúd: jeden pokus ako doteraz (prepnutie stanice nečaká na ďalšie vydania)
                if zivy {
                    break;
                }
            }
        }
    }
    // H408: čo sa vybralo – pre riadok `FILM_ZVUK` prehrávača (len počty a jazyk)
    if let (Some(v), Some(zz)) = (&volby.volba_zvuku, &zvuk_zoznamu) {
        let ponuknutych = zz.skupina.len();
        let vyber = match (&otvorene, zz.vybrate) {
            (Some((_, _, j)), _) => Some(volba_zvuku::VyberZvuku {
                druh: volba_zvuku::DruhVyberu::Vydanie,
                ponuknutych,
                poradie: Some(*j),
                jazyk: zz.jazyk(*j),
                dovod: match (neotvorenych, zz.z_variantu) {
                    (1.., _) => "zaloha",
                    (0, false) => "skupina_zoznamu",
                    (0, true) => zz.dovod,
                },
                neotvorenych,
            }),
            // vydania sa neotvorili – hrá zvuk vo variante (ak ho variant má), inak film bez zvuku
            (None, _) if !pokusy.is_empty() => Some(volba_zvuku::VyberZvuku {
                druh: if variant_ma_zvuk {
                    volba_zvuku::DruhVyberu::VoVariante
                } else {
                    volba_zvuku::DruhVyberu::Vydanie
                },
                ponuknutych,
                poradie: None,
                jazyk: None,
                dovod: if variant_ma_zvuk { "zaloha" } else { "neotvorene" },
                neotvorenych,
            }),
            // vybraté vydanie je zvuk vo variante (bez adresy)
            (None, Some(j)) if zz.z_variantu && variant_ma_zvuk => Some(volba_zvuku::VyberZvuku {
                druh: volba_zvuku::DruhVyberu::VoVariante,
                ponuknutych,
                poradie: Some(j),
                jazyk: zz.jazyk(j),
                dovod: zz.dovod,
                neotvorenych: 0,
            }),
            _ => None,
        };
        if let Some(x) = vyber {
            v.nastav_vyber(x);
        }
    }
    match (otvorene, zvuk_zoznamu) {
        (Some((z, stopy_zvuku, j)), Some(zz)) => {
            // H104: vybraté vydanie s vlastným zoznamom (jazyk a `DEFAULT` pre jeho stopu)
            let vybrate = &zz.skupina[j];
            // H80: vydania s vlastným zoznamom – na prepnutie za behu
            let vydania_zvuku: Vec<Vydanie> =
                zz.skupina.iter().filter(|x| x.adresa.is_some()).cloned().collect();
            let zvuk_index = vydania_zvuku.iter().position(|x| x == vybrate);
            // H104: zvuk vo variante (vydanie bez `URI`, RFC 8216 §4.3.4.2.1 – napr. en v tom istom MPEG-TS) sa
            // pri samostatnom vydaní nepoužije: jeho stopy aj pakety von, inak by jadro hralo prvý zvuk (zlý
            // jazyk) a vybraté vydanie by sa sťahovalo zbytočne
            let mapa: Vec<Option<usize>> = {
                let mut n = 0;
                s.stopy
                    .iter()
                    .map(|t| {
                        (t.druh != DruhStopy::Zvuk).then(|| {
                            n += 1;
                            n - 1
                        })
                    })
                    .collect()
            };
            let vynechane = mapa.iter().filter(|m| m.is_none()).count();
            if vynechane > 0 {
                s.stopy.retain(|t| t.druh != DruhStopy::Zvuk);
                s.mapa_variantu = Some(mapa);
                hlas_text(
                    &volby,
                    &format!("HLS: zvuk vo variante vynechaný ({vynechane}) – hrá vybraté vydanie"),
                );
            }
            s.zvuk_od = s.stopy.len();
            for t in &stopy_zvuku {
                // obraz aj zvuk fMP4 mávajú obe `track_id` 1 – číslo stopy v spojenom prúde musí byť jedinečné
                let mut t = t.clone();
                while s.stopy.iter().any(|x| x.cislo == t.cislo) {
                    t.cislo = t.cislo.saturating_add(1 << 16);
                }
                // H104: jazyk a predvolenosť stopy z vydania (`LANGUAGE`, `DEFAULT`) – segment ich nenesie
                if t.druh == DruhStopy::Zvuk {
                    if let Some(j) = vybrate.jazyk.as_deref().map(str::trim).filter(|j| !j.is_empty()) {
                        t.jazyk = Some(j.to_string());
                    }
                    t.predvolena = vybrate.predvolene;
                }
                s.stopy.push(t);
            }
            s.zvuk = Some(z);
            if let Some(v) = &volby.volba_zvuku
                && vydania_zvuku.len() >= 2
            {
                v.nastav_vydania(vydania_zvuku.iter().map(zvukove_vydanie).collect(), zvuk_index);
            }
            s.vydania_zvuku = vydania_zvuku;
            s.zvuk_index = zvuk_index;
        }
        // obraz bez zvuku je lepší ako nič (chyba bez adresy)
        (None, _) if !pokusy.is_empty() => {
            hlas_text(&volby, "HLS: zvukové vydanie sa neotvorilo – len obraz")
        }
        _ => {}
    }
    Ok(s)
}

/// **H408b:** typ segmentov mediálneho zoznamu podľa toho, čo zoznam hovorí – `fmp4` (`EXT-X-MAP` alebo prípona
/// `.m4s`, `.mp4`, `.m4a`, `.cmfa`), `ts`, `aac` (balený ADTS), `ec3` (balený AC-3 / E-AC-3), `mp3`; inak `?`.
/// Z adresy sa berie len prípona cesty (bez otázky) – nič z nej nejde do záznamu.
fn typ_segmentov(m: &MedialnyZoznam) -> &'static str {
    let Some(s) = m.segmenty.first() else { return "?" };
    if s.inicializacia.is_some() {
        return "fmp4";
    }
    let cesta = s.adresa.split(['?', '#']).next().unwrap_or_default();
    let meno = cesta.rsplit('/').next().unwrap_or_default();
    match meno.rsplit_once('.').map(|(_, p)| p.to_ascii_lowercase()).as_deref() {
        Some("ts" | "m2ts") => "ts",
        Some("m4s" | "mp4" | "m4a" | "m4v" | "cmfa" | "cmfv" | "m4f") => "fmp4",
        Some("aac" | "adts") => "aac",
        Some("ec3" | "eac3" | "ac3") => "ec3",
        Some("mp3") => "mp3",
        _ => "?",
    }
}

/// **H408b:** text chyby do záznamu – utne sa pred čímkoľvek, čo môže byť adresa (chyba siete ju vie niesť aj
/// s menom a heslom poskytovateľa), najviac 160 znakov.
fn dovod_bez_adries(e: &Chyba) -> String {
    let t = e.to_string();
    // kontrola Fable 24. 12.: aj pred prvou lomkou – relatívna cesta zoznamu (napr. /hls/<meno>/<heslo>/…) nesmie do denníka
    let rez = ["„", "://", "http", "?", "@", "/"].iter().filter_map(|z| t.find(z)).min();
    let t = match rez {
        Some(i) => format!("{}…", t[..i].trim_end()),
        None => t,
    };
    t.chars().take(160).collect()
}

/// H122, **H408b:** balený zvuk HLS (RFC 8216 §3.4 – AAC v ADTS, MP3, AC-3 a E-AC-3): formát časy nemá, čas dáva
/// značka ID3 na začiatku segmentu.
fn baleny_zvuk(f: &FormatKontajnera) -> bool {
    matches!(f, FormatKontajnera::Adts | FormatKontajnera::MpegAudio | FormatKontajnera::Ac3 { .. })
}

/// H408b: typ segmentov podľa otvoreného kontajnera (keď zoznam typ nepovedal).
fn typ_kontajnera(f: &FormatKontajnera) -> &'static str {
    match f {
        FormatKontajnera::MpegTs { .. } => "ts",
        FormatKontajnera::Mp4 | FormatKontajnera::QuickTime => "fmp4",
        FormatKontajnera::Adts => "aac",
        FormatKontajnera::Ac3 { .. } => "ec3",
        FormatKontajnera::MpegAudio => "mp3",
        _ => "?",
    }
}

/// H75: zvukové vydanie – mediálny zoznam s vlastným sťahovaním (bez posunu za vygenerovaný úsek – ten patrí
/// variantu).
fn otvor_zvuk(
    st: Arc<dyn Stahovac>,
    adresa: String,
    otazka: Option<String>,
    volby: &VolbyHls,
) -> Vysledok<KontajnerHls> {
    otvor_zvuk_od(st, adresa, otazka, volby, |_| None)
}

/// H80: zvukové vydanie od segmentu, ktorý vyberie `od` zo zoznamu (`None` = ako pri štarte).
fn otvor_zvuk_od(
    st: Arc<dyn Stahovac>,
    adresa: String,
    otazka: Option<String>,
    volby: &VolbyHls,
    od: impl FnOnce(&MedialnyZoznam) -> Option<u64>,
) -> Vysledok<KontajnerHls> {
    otvor_zvuk_vopred(st, adresa, otazka, volby, None, od)
}

/// **H451:** zoznam zvukového vydania (zhovievavo – odmietnutý zoznam = film či stanica bez zvuku).
fn zoznam_zvuku(st: &dyn Stahovac, adresa: &str, volby: &VolbyHls) -> Vysledok<MedialnyZoznam> {
    let op = Opakovanie { zhovievavo: true, ..Opakovanie::z(volby) };
    match nacitaj_zoznam(st, adresa, op)? {
        Hls::Medialny(m) => Ok(m),
        Hls::Hlavny(_) => Err(Chyba::PoskodeneData("HLS: zvukové vydanie je hlavný zoznam".into())),
    }
}

/// **H451:** ako [`otvor_zvuk_od`], so zoznamom a inicializáciou stiahnutými vopred (`vopred`; `None` = stiahnuť).
fn otvor_zvuk_vopred(
    st: Arc<dyn Stahovac>,
    adresa: String,
    otazka: Option<String>,
    volby: &VolbyHls,
    vopred: Option<ZvukVopred>,
    od: impl FnOnce(&MedialnyZoznam) -> Option<u64>,
) -> Vysledok<KontajnerHls> {
    let (m, init) = match vopred {
        Some(v) => (v.zoznam, v.init),
        None => (zoznam_zvuku(&*st, &adresa, volby)?, None),
    };
    // H408b: typ segmentov vydania pre riadok `FILM_ZVUK` (aj keď sa vydanie potom neotvorí)
    if let Some(v) = &volby.volba_zvuku {
        v.nastav_segmenty(Some(typ_segmentov(&m)));
    }
    // H114 (H112 nález 2): pokusy obnovy zvuku sa hlásia ako zvuk (`prud=zvuk`) – obraz počíta svoje
    let hlasenie_obnovy = volby
        .hlasenie_obnovy
        .clone()
        .map(|h| -> HlasenieObnovy { Arc::new(move |o: &Obnova| h(&Obnova { zvuk: true, ..*o })) });
    let volby = VolbyHls {
        posun_mimo: None,
        volba_zvuku: None,
        hlasenie_obnovy,
        zhovievavy_rozbor: true,
        ..volby.clone()
    };
    let zivy = volby.zivy_bez_konca && !m.koniec;
    let cislo = od(&m);
    // H108 nález 1: otvorenie (prvý segment, kľúč AES, inicializácia, čakanie na prázdny zoznam) s opakovaním
    // klienta – jedna 503 na prvý segment inak nechala stanicu celú reláciu bez zvuku. H106: živý zvuk sa otvára
    // vo vlastnom vlákne, opakovanie obraz nezastaví.
    let mut z = KontajnerHls::novy_od(st.clone(), adresa, otazka, m, volby, cislo, init)?;
    z.stopy = z.k.stopy().to_vec();
    z.zaciatok_ns = z.k.zaciatok_ns();
    // H122: Packed Audio – začiatok na osi zo značky ID3 prvého segmentu (čítačka počíta od nuly)
    if baleny_zvuk(&z.k.format())
        && let Some(t) = z.p.cas_id3(z.p.prvy)
    {
        z.zaciatok_ns = i64::try_from(i128::from(t) * 100_000 / 9).ok();
    }
    // H104: až po otvorení živý zvuk – každé ďalšie stiahnutie jeden pokus, bez opakovania tela; chybu rieši
    // obnova s odstupom
    if zivy {
        z.volby.opakovani = 0;
        z.p.op = Opakovanie::z(&z.volby);
        z.st = Arc::new(JedenPokus(st));
    }
    Ok(z)
}

/// **H106:** živé zvukové vydanie vo vlastnom vlákne; `od` vyberie prvý segment zo zoznamu (ako
/// [`otvor_zvuk_od`]).
fn spusti_zvuk(
    st: &Arc<dyn Stahovac>,
    adresa: String,
    otazka: Option<String>,
    volby: &VolbyHls,
    od: impl FnOnce(&MedialnyZoznam) -> Option<u64> + Send + 'static,
) -> Vysledok<ZvukVoVlakne> {
    let (st, a, v) = (st.clone(), adresa.clone(), volby.clone());
    ZvukVoVlakne::spusti(move || otvor_zvuk_od(st, a, otazka, &v, od), adresa, volby.fronta_zvuku)
}

/// H80: segment nového zvukového zoznamu `m` pri zmene jazyka – ten istý (číslo segmentu `seg` starého zvuku), VOD
/// podľa času `t`, živý s iným číslovaním rovnaká vzdialenosť od konca zoznamu (`od_konca` ns), inak prvý.
fn segment_prepnutia(
    m: &MedialnyZoznam,
    seg: Option<(u64, i64)>,
    t: Option<i64>,
    zaciatok: i64,
    od_konca: Option<u64>,
) -> Option<u64> {
    if let Some((c, _)) = seg
        && Podavac::segment(m, c).is_some()
    {
        return Some(c);
    }
    if m.koniec
        && let Some(t) = t
    {
        let z = zaciatky(m);
        let k = z.partition_point(|&x| x <= t.saturating_sub(zaciatok)).saturating_sub(1);
        return m.segmenty.get(k).map(|s| s.cislo);
    }
    let d = od_konca?;
    let mut sucet = 0u64;
    for s in m.segmenty.iter().rev() {
        sucet = sucet.saturating_add(s.trvanie_ns);
        if sucet + 1_000_000 >= d {
            return Some(s.cislo);
        }
    }
    m.segmenty.first().map(|s| s.cislo)
}

/// H80: vydanie HLS → položka zoznamu pre prehrávač (bez adresy).
fn zvukove_vydanie(v: &Vydanie) -> ZvukoveVydanie {
    ZvukoveVydanie {
        jazyk: v.jazyk.as_deref().map(zakladny_jazyk).filter(|j| !j.is_empty()),
        meno: Some(v.meno.clone()).filter(|m| !m.is_empty()),
        kanalov: v.kanalov,
        predvolene: v.predvolene,
    }
}

/// **A Fable 206:** počty odpovedí 206 na požiadavky bez `Range` do riadka záznamu – `<n>×: celé <a>, bez
/// Content-Range <b>, po častiach <c>, od iného bajtu <d>, dočítaní <e>` ([`crate::http::Pocty206`]); `None` = server
/// to nerobil. H448: na konci `, celé podľa obsahu <f>` a `, ignoruje Range <g>`, len keď nie sú 0.
pub fn riadok_206(p: &crate::http::Pocty206) -> Option<String> {
    (p.spolu() > 0 || p.docitani > 0).then(|| {
        format!(
            "{}×: celé {}, bez Content-Range {}, po častiach {}, od iného bajtu {}, dočítaní {}",
            p.spolu(),
            p.cele,
            p.bez_pola,
            p.casti,
            p.od_ineho,
            p.docitani
        ) + &navyse_206(p)
    })
}

/// H448: počty prijatia celého tela podľa obsahu a serverov, ktoré `Range` ignorujú (len nenulové – riadok bez nich
/// ostáva ako pred H448).
fn navyse_206(p: &crate::http::Pocty206) -> String {
    let mut r = String::new();
    if p.obsah > 0 {
        r += &format!(", celé podľa obsahu {}", p.obsah);
    }
    if p.ignoruje > 0 {
        r += &format!(", ignoruje Range {}", p.ignoruje);
    }
    r
}

fn hlas_text(volby: &VolbyHls, riadok: &str) {
    if let Some(h) = &volby.hlasenie {
        h(riadok);
    }
}

impl KontajnerHls {
    fn novy(
        st: Arc<dyn Stahovac>,
        adresa: String,
        otazka: Option<String>,
        zoznam: MedialnyZoznam,
        volby: VolbyHls,
    ) -> Vysledok<KontajnerHls> {
        Self::novy_od(st, adresa, otazka, zoznam, volby, None, None)
    }

    /// Ako [`KontajnerHls::novy`], od segmentu s číslom `od` (H80 – prepnutie zvuku), ak ho zoznam má; H451: `init` =
    /// inicializácia stiahnutá vopred.
    fn novy_od(
        st: Arc<dyn Stahovac>,
        adresa: String,
        otazka: Option<String>,
        zoznam: MedialnyZoznam,
        volby: VolbyHls,
        od: Option<u64>,
        init: Option<(Inicializacia, Vec<u8>)>,
    ) -> Vysledok<KontajnerHls> {
        let mut zoznam = zoznam;
        // rastúci zoznam ešte bez segmentov: počkať, kým server prvý vygeneruje
        let do_kedy = Instant::now() + volby.cakanie_na_segment;
        let mut odstup = Duration::from_millis(500);
        while zoznam.segmenty.is_empty() && !zoznam.koniec {
            if Instant::now() >= do_kedy || !crate::vlakno::spi(odstup) {
                return Err(Chyba::VstupVystup("HLS: zoznam je stále prázdny".into()));
            }
            if volby.prazdny_redsie {
                odstup = (odstup * 3 / 2).min(NAJREDSIE_PRAZDNY);
            }
            match nacitaj_zoznam(&*st, &adresa, Opakovanie::z(&volby))? {
                Hls::Medialny(m) => zoznam = m,
                Hls::Hlavny(_) => return Err(Chyba::PoskodeneData("HLS: zoznam sa zmenil na hlavný".into())),
            }
        }
        let zaciatok = volby.od_prveho.then(|| zoznam.segmenty.first().map(|s| s.cislo)).flatten();
        let prvy = od
            .or(zaciatok)
            .filter(|&c| Podavac::segment(&zoznam, c).is_some())
            .or_else(|| zoznam.segmenty.get(zoznam.prvy_segment()).map(|s| s.cislo))
            .ok_or_else(|| Chyba::Chybajuce("HLS: zoznam nemá segmenty".into()))?;
        let (p, k) = otvor_od(&st, &zoznam, otazka.as_deref(), &volby, prvy, init)?;
        Ok(KontajnerHls {
            st,
            adresa,
            otazka,
            zaciatky: zaciatky(&zoznam),
            zoznam,
            volby,
            p,
            k,
            stopy: Vec::new(),
            zaciatok_ns: None,
            caka: false,
            dalsie_nacitanie: None,
            obnova_o: None,
            obnova_cakanie: Duration::ZERO,
            pokusov_obnovy: 0,
            obnova_mimo_okna: false,
            bez_close_notify: 0,
            zvuk: None,
            zvuk_od: 0,
            mapa_variantu: None,
            spoj_cakajuci: [None, None],
            spoj_skonceny: [false, false],
            spoj_posledny: [None, None],
            spoj_caka: false,
            spoj_zladene: false,
            zvuk_posun: None,
            vydania_zvuku: Vec::new(),
            zvuk_index: None,
            zvuk_segmenty: std::collections::VecDeque::new(),
            zvuk_prah: None,
            zvuk_zladit_s: None,
            zvuk_caka_od: None,
            zvuk_sam: false,
            prepinanie: None,
            zoznam_zmena: true,
            zvuk_variantu: None,
            id3_posun: None,
            id3_rozbalenie: Rozbalenie33::nove(),
            zvuk_pred_obrazom: (0, None, None),
            vratene: std::collections::VecDeque::new(),
            posunov_bez_kluca: 0,
            obnov_zvuku: 0,
            zvuk_po_obnove: false,
            vopred_zvuku: Vec::new(),
            vopred_skusene: Vec::new(),
            vopred_naposledy: None,
            cakajuci_zvuk: None,
            zvuk_mierka: None,
        })
    }

    /// Znova načíta rastúci zoznam (najskôr v čase podľa RFC 8216 §6.3.4); `true` = zmenil sa.
    fn obnov_zoznam(&mut self, hned: bool) -> Vysledok<bool> {
        let teraz = Instant::now();
        if !hned && self.dalsie_nacitanie.is_some_and(|t| teraz < t) {
            return Ok(false);
        }
        let z = match nacitaj_zoznam(&*self.st, &self.adresa, Opakovanie::z(&self.volby))? {
            Hls::Medialny(m) => m,
            Hls::Hlavny(_) => return Err(Chyba::PoskodeneData("HLS: zoznam sa zmenil na hlavný".into())),
        };
        // H47 (A, 6. 12. 2026): živý zoznam s posuvným oknom (IPTV) má stále rovnaký počet segmentov – mení sa
        // `EXT-X-MEDIA-SEQUENCE` a posledný segment. Porovnanie len počtu zmenu nevidelo, zoznam ostal prvý
        // a prehrávanie sa zaseklo po jeho segmentoch (krabice 02 a 05: vždy 749 paketov = 3 × 10 s bez
        // posledného, ktorý čítačka MPEG-TS odovzdá až so začiatkom ďalšieho).
        let posledny = |m: &MedialnyZoznam| m.segmenty.last().map(|s| s.cislo);
        let zmena = z.segmenty.len() != self.zoznam.segmenty.len()
            || z.koniec != self.zoznam.koniec
            || z.prve_cislo != self.zoznam.prve_cislo
            || posledny(&z) != posledny(&self.zoznam);
        let ciel = Duration::from_secs(z.cielove_trvanie_s.max(1));
        self.dalsie_nacitanie = Some(teraz + if zmena { ciel } else { ciel / 2 });
        if zmena {
            self.zaciatky = zaciatky(&z);
            self.zoznam = z;
            self.zoznam_zmena = true;
        }
        Ok(zmena)
    }

    /// **H106:** naplnenie fronty živého samostatného zvuku vo vlákne (bajty, pakety); `None` = zvuk nie je vo
    /// vlákne (VOD, rastúci zoznam S3, bez samostatného zvuku).
    pub fn naplnenie_zvuku(&self) -> Option<(usize, usize)> {
        match &self.zvuk {
            Some(Zvuk::Vlakno(v)) => Some(v.naplnenie()),
            _ => None,
        }
    }

    /// H106: číslo prvého segmentu (od otvorenia alebo posunu).
    pub(crate) fn prvy_segment(&self) -> u64 {
        self.p.prvy
    }

    /// H106: číslo segmentu, z ktorého je paket (H80).
    pub(crate) fn segment_paketu(&self, p: &Paket) -> Option<u64> {
        self.p.segment_polohy(p.pozicia)
    }

    /// H106: živý prúd čaká na ďalší pokus obnovy po chybe.
    pub(crate) fn v_obnove(&self) -> bool {
        self.obnova_o.is_some()
    }

    /// H106: zoznam sa zmenil od poslednej otázky (prvá otázka `true`).
    pub(crate) fn zoznam_zmeneny(&mut self) -> bool {
        std::mem::take(&mut self.zoznam_zmena)
    }

    /// H106: (číslo, trvanie ns) segmentov aktuálneho zoznamu.
    pub(crate) fn segmenty_zoznamu(&self) -> Vec<(u64, u64)> {
        self.zoznam.segmenty.iter().map(|s| (s.cislo, s.trvanie_ns)).collect()
    }

    /// Celkové trvanie známeho zoznamu (ns).
    fn zname_trvanie(&self) -> i64 {
        let n = self.zoznam.segmenty.len();
        n.checked_sub(1).map_or(0, |i| {
            self.zaciatky[i].saturating_add(self.zoznam.segmenty[i].trvanie_ns.min(i64::MAX as u64) as i64)
        })
    }

    /// Index segmentu s časom `t` (ns od začiatku zoznamu).
    fn index_v_case(&self, t: i64) -> usize {
        self.zaciatky.partition_point(|&z| z <= t).saturating_sub(1)
    }

    /// Nová čítačka od segmentu s indexom `i`.
    fn prestav(&mut self, i: usize) -> Vysledok<()> {
        let cislo = self.zoznam.segmenty.get(i).map(|s| s.cislo).ok_or_else(|| {
            Chyba::MimoRozsahu(format!("HLS: segment {i} nie je v zozname ({})", self.zoznam.segmenty.len()))
        })?;
        // H451: inicializácia sa pri posune nesťahuje znova (tá istá `EXT-X-MAP`) – o jednu požiadavku menej za prúd
        let init = self.p.init.clone().zip(self.p.init_bajty.clone());
        // H451: rozpracované telo starého segmentu preč ešte pred novou požiadavkou – inak by ho obal po jednom
        // ([`PoJednom`]) najprv celé dočítal (pri posune zbytočné MB); spojenie sa zavrie a nové sa otvorí
        self.p.citany = None;
        let (p, k) = otvor_od(&self.st, &self.zoznam, self.otazka.as_deref(), &self.volby, cislo, init)?;
        self.p = p;
        self.k = k;
        self.caka = false;
        self.vratene.clear();
        // H122: nová čítačka Packed Audio počíta čas znova od nuly – posun zo značky sa zistí znova
        self.id3_posun = None;
        Ok(())
    }

    /// Čítačka čaká na bajty – podať ďalší kus (najviac [`KUS`]), kým sa okno nenaplní alebo segmenty nedôjdu.
    /// Vráti (pridané bajty, pokrok). **H122:** po prvom pridanom kuse späť k čítačke – predtým sa podávalo, kým
    /// sa okno nenaplnilo, t. j. všetky segmenty až po živý okraj (pri štarte stanice aj pri zmene jazyka niekoľko
    /// segmentov za sebou), a čítačka dostala ďalšie pakety až potom (zvuk nového jazyka o 0,5–1 s neskôr).
    fn podavaj(&mut self) -> Vysledok<(usize, bool)> {
        let mut pridane = 0usize;
        let mut pokrok = false;
        loop {
            match self.p.podaj(&self.st, &self.zoznam, self.otazka.as_deref())? {
                Podanie::Pridane(n) => {
                    pridane += n;
                    break;
                }
                Podanie::Pokrok => pokrok = true,
                Podanie::Plne | Podanie::Zastavene => break,
                Podanie::NovaInicializacia => {
                    // iná inicializácia (napr. iné rozlíšenie) – nová čítačka od tohto segmentu, časy z tfdt
                    let dalsi = self.p.dalsi;
                    let i = self.zoznam.segmenty.iter().position(|x| x.cislo == dalsi);
                    self.prestav(i.unwrap_or(self.zoznam.segmenty.len()))?;
                    pokrok = true;
                    break;
                }
                Podanie::Nic if self.zoznam.koniec => {
                    if !self.p.zivy.skonceny() {
                        self.p.zivy.ukonci();
                        pokrok = true;
                    }
                    break;
                }
                Podanie::Nic => {
                    if self.obnov_zoznam(false)? {
                        pokrok = true;
                        continue;
                    }
                    break;
                }
            }
        }
        Ok((pridane, pokrok))
    }

    /// H75: živý zoznam, ktorý po chybe nekončí.
    fn bez_konca(&self) -> bool {
        self.volby.zivy_bez_konca && !self.zoznam.koniec
    }

    /// H75: chyba živého prúdu – naplánuje ďalší pokus (odstup 1×, 2×, 4×, potom stále 8× prvého). Rozpracovaný
    /// segment sa zahodí; ďalšie bajty začnú nespojitosťou (čítačka nadviaže časovú os).
    fn zacni_obnovu(&mut self, e: &Chyba) {
        self.pokusov_obnovy = self.pokusov_obnovy.saturating_add(1);
        // H131 (nález H129 d3): počet tiel bez close_notify – riadok raz za stanicu (pri zatvorení)
        self.bez_close_notify = self.bez_close_notify.saturating_add(u32::from(bez_close_notify(e)));
        self.obnova_mimo_okna |= mimo_okna(e);
        let d = self.volby.prvy_odstup * (1u32 << (self.pokusov_obnovy - 1).min(3));
        self.obnova_cakanie = d;
        self.obnova_o = Some(Instant::now() + d);
        // nedočítaný kus (pri chybe čítania aj nevyplnený) sa nesmie dostať do okna
        self.p.kus.clear();
        self.p.kus_od = 0;
        self.p.hlava = None;
        if self.p.citany.take().is_some() {
            self.p.zivy.nespojitost();
        }
    }

    /// H75: pokus o obnovu; `false` = ešte čakať, `true` = podávať. H104: kontajner sám nespí (obraz a zvuk sú
    /// v jednom vlákne – spánok kvôli zvuku by zastavil aj obraz); čas pokusu ohlási vláknu ako budík
    /// ([`crate::vlakno::budik`]) – vlákno spí, len keď nemá paket ani jeden prúd.
    fn skus_obnovu(&mut self) -> bool {
        let Some(o) = self.obnova_o else { return true };
        if Instant::now() < o {
            crate::vlakno::budik(o);
            return false;
        }
        self.obnova_o = None;
        orchidea_siet::odolnost::zapocitaj_opakovanie();
        let mut hlasenie = Obnova {
            pokus: self.pokusov_obnovy,
            cakanie_ms: self.obnova_cakanie.as_millis().min(u128::from(u64::MAX)) as u64,
            skok_na_okraj: false,
            zvuk: false,
        };
        // pri každom pokuse najprv znova mediálny zoznam (okno sa medzitým posunulo)
        if let Err(e) = self.obnov_zoznam(true) {
            self.hlas(&hlasenie);
            self.zacni_obnovu(&e);
            return false;
        }
        let z = &self.zoznam;
        let (prvy, posledny) = match (z.segmenty.first(), z.segmenty.last()) {
            (Some(a), Some(b)) => (a.cislo, b.cislo),
            _ => {
                self.hlas(&hlasenie);
                return true;
            }
        };
        let dalsi = self.p.dalsi;
        // segment vypadol z okna (alebo server začal číslovať znova) → živý okraj (RFC 8216 §6.3.3)
        let ciel = if dalsi < prvy || dalsi > posledny.saturating_add(1) {
            Some(zivy_okraj(z).unwrap_or(prvy))
        } else if self.obnova_mimo_okna {
            // 404/410 na segment, ktorý zoznam ešte uvádza: aspoň okraj, inak ďalší za chýbajúcim
            Some(zivy_okraj(z).unwrap_or(prvy).max(dalsi.saturating_add(1)))
        } else {
            None
        };
        self.obnova_mimo_okna = false;
        if let Some(c) = ciel {
            self.p.dalsi = c;
            self.p.zivy.nespojitost();
            hlasenie.skok_na_okraj = true;
        }
        self.hlas(&hlasenie);
        true
    }

    fn hlas(&self, o: &Obnova) {
        if let Some(h) = &self.volby.hlasenie_obnovy {
            h(o);
        }
    }
}

/// H75: číslo segmentu na živom okraji – posledný, ktorý začína aspoň tri cieľové trvania pred koncom zoznamu
/// (RFC 8216 §6.3.3; `EXT-X-START` sa tu neberie – ide o návrat k živému vysielaniu).
fn zivy_okraj(z: &MedialnyZoznam) -> Option<u64> {
    let rezerva = z.cielove_trvanie_s.max(1).saturating_mul(3_000_000_000);
    let mut do_konca = 0u64;
    for s in z.segmenty.iter().rev() {
        do_konca = do_konca.saturating_add(s.trvanie_ns);
        if do_konca >= rezerva {
            return Some(s.cislo);
        }
    }
    z.segmenty.first().map(|s| s.cislo)
}

/// **H408:** zvuková stopa, na ktorú má prehrávač dekodér, ešte nemá parametre (frekvencia, kanály) – čítačka
/// MPEG-TS ich berie z prvého rámca stopy a v doteraz podaných bajtoch žiadny nebol. Bez parametrov jadro dekodér
/// zvuku nevytvorí (`stopa nemá parametre zvuku`) a film by hral celý bez zvuku.
fn zvuk_bez_parametrov(stopy: &[Stopa]) -> bool {
    stopy
        .iter()
        .any(|s| s.druh == DruhStopy::Zvuk && s.zvuk.is_none() && volba_zvuku::dekodovatelny_zvuk(&s.kodek))
}

/// **H408:** najviac bajtov prvého segmentu, ktoré sa pri otvorení podajú, kým zvuková stopa MPEG-TS nemá parametre
/// (toľko prejde aj skúšobné čítanie čítačky MPEG-TS).
const NA_OTVORENIE_ZVUKU: usize = 4 << 20;

/// Podá inicializáciu a prvý segment (alebo aspoň 1 MiB) a otvorí čítačku.
///
/// **H408 (film IPTV cez HLS bez zvuku – jedna z ciest k tichu v kóde):** MPEG-TS, v ktorého prvom 1 MiB nie je ani
/// jeden rámec zvuku (obraz s vysokým tokom, zvuk v segmente až za obrazom), sa otvoril so zvukovou stopou bez
/// parametrov. Teraz sa v takom prípade podá viac z prvého segmentu (2 MiB, 4 MiB, najviac celý segment alebo
/// [`NA_OTVORENIE_ZVUKU`]) a čítačka sa otvorí znova – nič sa nestiahne dvakrát (bajty sú v okne, čítačka pri
/// otvorení nič neuvoľňuje).
fn otvor_od(
    st: &Arc<dyn Stahovac>,
    z: &MedialnyZoznam,
    otazka: Option<&str>,
    volby: &VolbyHls,
    cislo: u64,
    init: Option<(Inicializacia, Vec<u8>)>,
) -> Vysledok<(Podavac, Box<dyn Kontajner>)> {
    let mut p = Podavac::novy(volby.okno, cislo, Opakovanie::z(volby));
    p.init_vopred = init;
    let mut ciel = NA_OTVORENIE.min(volby.okno);
    loop {
        // viac sa podať nedá (okno je plné, zoznam nemá ďalší segment, iná inicializácia)
        let mut koniec_podavania = false;
        while !p.prvy_hotovy() && p.zivy.v_okne() < ciel {
            match p.podaj(st, z, otazka)? {
                Podanie::Pridane(_) | Podanie::Pokrok => {}
                Podanie::Nic if p.dalsi == p.prvy => {
                    return Err(Chyba::MimoRozsahu(format!("HLS: segment {cislo} nie je v zozname")));
                }
                Podanie::Plne | Podanie::NovaInicializacia | Podanie::Zastavene | Podanie::Nic => {
                    koniec_podavania = true;
                    break;
                }
            }
        }
        if p.prvy_hotovy() && z.koniec && Podavac::segment(z, p.dalsi).is_none() {
            p.zivy.ukonci();
        }
        let k = kontajner::otvor_zivy(p.zivy.clone(), Limity::default()).map_err(|e| match e {
            // A Fable zvuk: čo server namiesto segmentu poslal (hrubý druh a najviac 8 B – bez adries)
            Chyba::PoskodeneData(t) if t.contains("neznámy formát") => {
                let mut d = [0u8; 64];
                let od = orchidea_media::ZdrojBajtov::dlzka(&p.zivy).saturating_sub(p.zivy.v_okne() as u64);
                let n = orchidea_media::ZdrojBajtov::citaj_na(&p.zivy, od, &mut d).unwrap_or(0);
                Chyba::PoskodeneData(format!(
                    "HLS: segment má neznámy formát ({} bajtov={})",
                    crate::s3::podpis_zaciatku(&d[..n]),
                    p.zivy.v_okne()
                ))
            }
            e => e,
        })?;
        let strop = NA_OTVORENIE_ZVUKU.min(volby.okno);
        let znova = matches!(k.format(), FormatKontajnera::MpegTs { .. })
            && zvuk_bez_parametrov(k.stopy())
            && !p.prvy_hotovy()
            && !koniec_podavania
            && ciel < strop;
        if !znova {
            return Ok((p, k));
        }
        drop(k);
        ciel = ciel.saturating_mul(2).min(strop);
    }
}

/// **H131 (nález H129 d3, len diagnostika):** pri zatvorení stanice riadok denníka s počtom chýb obnovy, ktorých
/// telo skončilo bez close_notify (TLS) – raz za stanicu (obraz, samostatný zvuk zvlášť), len keď nejaké boli;
/// HLS ostáva prísne.
impl Drop for KontajnerHls {
    fn drop(&mut self) {
        if self.bez_close_notify > 0 {
            let r = format!(
                "HLS: telo bez close_notify (TLS) {}× – zoznam alebo segment odmietnutý, obnova",
                self.bez_close_notify
            );
            hlas_text(&self.volby, &r);
        }
    }
}

impl Kontajner for KontajnerHls {
    fn format(&self) -> FormatKontajnera {
        self.k.format()
    }

    fn stopy(&self) -> &[Stopa] {
        &self.stopy
    }

    fn trvanie_ns(&self) -> Option<i64> {
        self.volby.trvanie_ns.or_else(|| self.zoznam.koniec.then(|| self.zname_trvanie()))
    }

    fn zaciatok_ns(&self) -> Option<i64> {
        self.zaciatok_ns
    }

    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
        let p = if self.zvuk.is_none() { self.dalsi_vlastny()? } else { self.dalsi_spojeny()? };
        // **H158 (nález H157 d2):** kľúčový paket obrazu pri prehrávaní – prúd kľúče rozoznáva (len dlhá GOP, dva
        // posuny ich v okne hľadania nenašli) → pri ďalšom posune sa znova hľadá. Prúd bez rozpoznaných kľúčov
        // (H152 – MPEG-TS s obrazmi I bez IDR a SEI) ostane bez hľadania.
        if self.posunov_bez_kluca > 0
            && let Some(p) = &p
            && p.klucovy
            && self.stopy.get(p.stopa).is_some_and(|s| s.druh == orchidea_media::stopa::DruhStopy::Video)
        {
            self.posunov_bez_kluca = 0;
        }
        Ok(p)
    }

    fn caka_na_udaje(&self) -> bool {
        if self.zvuk.is_some() { self.spoj_caka } else { self.caka }
    }

    fn posun(&mut self, ciel_ns: i64, sposob: Posun) -> Vysledok<i64> {
        // **H451 (vlastník 25. 12.: pretáčanie filmu IPTV ide, ale pomaly):** film (VOD) so samostatným zvukom –
        // zvuk sa posunie **pred** obrazom (na segment s cieľom). Sťahuje sa po jednom ([`PoJednom`]): pri poradí
        // obraz → zvuk sa pred požiadavkou na zvuk musel dočítať celý segment obrazu (MB) a až potom prišiel prvý
        // paket zvuku; teraz malý segment zvuku a hneď obraz, ktorého pakety idú, kým sa segment ešte sťahuje.
        let zvuk_vopred = self.volby.film.is_some()
            && self.zoznam.koniec
            && self.zvuk_variantu.is_none()
            && matches!(&self.zvuk, Some(Zvuk::Priamo(z)) if z.zoznam.koniec);
        let mut zvuk_vopred_chyba = None;
        if zvuk_vopred && let Some(Zvuk::Priamo(z)) = self.zvuk.as_mut() {
            zvuk_vopred_chyba = z.posun(ciel_ns, sposob).err();
        }
        let t = self.posun_vlastny(ciel_ns, sposob)?;
        self.zvuk_segmenty.clear();
        self.zvuk_prah = None;
        self.zvuk_zladit_s = None;
        self.spoj_cakajuci = [None, None];
        self.spoj_posledny = [None, None];
        self.zvuk_pred_obrazom = (0, None, None);
        // H108 nález 2: hrá zvuk vo variante (vydanie skončilo chybou) – vydanie sa už neposúva
        let zvuk_variantu = self.zvuk_variantu.is_some();
        self.spoj_skonceny = [false, self.zvuk.is_none() || zvuk_variantu];
        self.spoj_caka = false;
        self.zvuk_caka_od = None;
        self.zvuk_sam = false;
        // H114: otváranie iného jazyka sa posunom zahodí – voľba to musí vedieť (◀ ▶ počíta od hrajúceho, OSD
        // sa vráti na skutočný jazyk)
        if let Some(p) = self.prepinanie.take()
            && let Some(v) = &self.volby.volba_zvuku
        {
            v.nepodarilo(p.i, format!("HLS: prepnutie na {} zrušené posunom – hrá doterajší", p.popis));
        }
        // H451: vydanie s iným kodekom, ktoré čakalo na výmenu dekodéra – tiež
        if let Some(c) = self.cakajuci_zvuk.take()
            && let Some(v) = &self.volby.volba_zvuku
        {
            v.zrus_dekoder();
            v.nepodarilo(c.i, format!("HLS: prepnutie na {} zrušené posunom – hrá doterajší", c.popis));
        }
        let mut neposunute = false;
        match self.zvuk.as_mut().filter(|_| !zvuk_variantu) {
            Some(Zvuk::Priamo(z)) => {
                // zvuk sa neposunul – obraz ide ďalej sám (alebo so zvukom vo variante)
                let r = match zvuk_vopred {
                    true => zvuk_vopred_chyba.map_or(Ok(t), Err),
                    false => z.posun(t, sposob),
                };
                if let Err(e) = r {
                    neposunute = true;
                    // A Fable 206: prečo – do záznamu (bez adries; značka čiernej skrinky)
                    hlas_text(
                        &self.volby,
                        &format!("HLS: zvukové vydanie sa neposunulo: {}", dovod_bez_adries(&e)),
                    );
                }
            }
            Some(Zvuk::Vlakno(v)) => {
                // H106: nové vlákno zvuku od cieľa (staré sa zastaví – nič nečaká na jeho sieť)
                let (st, a, o, vol) =
                    (self.st.clone(), v.adresa.clone(), self.otazka.clone(), self.volby.clone());
                let r = ZvukVoVlakne::spusti(
                    move || {
                        let mut z = otvor_zvuk(st, a, o, &vol)?;
                        z.posun(t, sposob)?;
                        Ok(z)
                    },
                    v.adresa.clone(),
                    self.volby.fronta_zvuku,
                );
                match r {
                    Ok(mut n) => {
                        n.stopy = std::mem::take(&mut v.stopy);
                        *v = n;
                    }
                    Err(_) => neposunute = true,
                }
            }
            None => {}
        }
        if neposunute {
            self.spoj_skonceny[1] = true;
            self.zvuk_variantu_namiesto_vydania("sa neposunulo");
        }
        Ok(t)
    }
}

impl KontajnerHls {
    /// Ďalší paket variantu (bez samostatného zvuku).
    fn dalsi_vlastny(&mut self) -> Vysledok<Option<Paket>> {
        self.caka = false;
        // H148: pakety prečítané pri posune (hľadanie kľúčovej snímky) najprv
        if let Some(p) = self.vratene.pop_front() {
            return Ok(Some(p));
        }
        loop {
            if let Some(mut p) = self.k.dalsi_paket()? {
                self.cas_zo_znacky(&mut p);
                return Ok(Some(p));
            }
            if !self.k.caka_na_udaje() {
                return Ok(None);
            }
            // H106: zastavené vlákno (Stop, prepnutie stanice, výmena zvuku) už nič nesťahuje
            if crate::vlakno::zastavene() {
                self.caka = true;
                return Ok(None);
            }
            // H75: živý prúd po chybe – najprv čakanie na ďalší pokus, potom zoznam znova (prípadne skok na okraj)
            if self.obnova_o.is_some() {
                if !self.skus_obnovu() {
                    self.caka = true;
                    return Ok(None);
                }
                continue;
            }
            let (pridane, pokrok) = match self.podavaj() {
                Ok(v) => v,
                Err(e) if self.bez_konca() => {
                    self.zacni_obnovu(&e);
                    continue;
                }
                Err(e) => return Err(e),
            };
            if pridane > 0 {
                self.pokusov_obnovy = 0;
            }
            if pridane > 0 || pokrok {
                continue;
            }
            // H152 (nález H150 D1): hľadanie kľúča – segment je dočítaný a ďalší sa nesťahuje (koniec segmentu)
            if self.p.zastaveny() {
                return Ok(None);
            }
            if self.p.zivy.volne() == 0 {
                return Err(Chyba::Limit(format!(
                    "HLS: okno {} B je plné a čítačka stále čaká – zväčšiť okno",
                    self.volby.okno
                )));
            }
            // rastúci zoznam bez nových segmentov – vlákno sa spýta znova o chvíľu; H104: až v čase ďalšieho
            // načítania zoznamu (RFC 8216 §6.3.4), nie každých 20 ms
            if let Some(t) = self.dalsie_nacitanie {
                crate::vlakno::budik(t);
            }
            self.caka = true;
            return Ok(None);
        }
    }

    /// **H122 – čas Packed Audio zo značky ID3** (RFC 8216 §3.4): čítačka ADTS a MPEG audio počíta čas od nuly
    /// (formát časy nemá) – každé otvorenie, posun aj iné zvukové vydanie (zmena jazyka) tak malo inú os a spájanie
    /// s obrazom ju len odhadovalo (prvé pakety, presnosť ~ segment; pri zmene jazyka až desiatky sekúnd – zvuk
    /// hladoval). Prvý paket každého segmentu so značkou dostane čas zo značky (33-bitový PTS MPEG-2 – tá istá os
    /// ako obraz MPEG-TS), ďalšie pakety ten istý posun. Segment bez značky pokračuje posunom predošlého.
    fn cas_zo_znacky(&mut self, p: &mut Paket) {
        if !baleny_zvuk(&self.k.format()) {
            return;
        }
        let seg = self.p.segment_polohy(p.pozicia);
        if let Some(seg) = seg
            && self.id3_posun.is_none_or(|(s, _)| s != seg)
        {
            let novy = self.p.cas_id3(seg).and_then(|t| {
                let t = self.id3_rozbalenie.rozbal(t);
                let zakladna = self.k.stopy().get(p.stopa)?.zakladna;
                let ns = i64::try_from(i128::from(t) * 100_000 / 9).ok()?;
                Some(z_ns(ns, zakladna)? - p.pts?)
            });
            let d = novy.or(self.id3_posun.map(|(_, d)| d));
            self.id3_posun = d.map(|d| (seg, d));
        }
        if let Some((_, d)) = self.id3_posun {
            p.pts = p.pts.map(|t| t.saturating_add(d));
            p.dts = p.dts.map(|t| t.saturating_add(d));
        }
    }

    /// H75: prúd `i` (0 obraz, 1 zvuk) nemá paket – druhý smie ísť ďalej, ak `i` skončil, obnovuje spojenie po
    /// chybe, alebo kým druhý nepredbehne posledný čas `i` o viac ako [`PREDSTIH_NS`].
    fn moze_bez(&self, i: usize) -> bool {
        if self.spoj_skonceny[i] {
            return true;
        }
        let v_obnove = match (i, &self.zvuk) {
            (0, _) => self.obnova_o.is_some(),
            (_, Some(Zvuk::Priamo(z))) => z.obnova_o.is_some(),
            // H106: zvuk z vlákna v obnove, alebo nejde dlhšie ako CAKANIE_NA_ZVUK (visiace spojenie)
            (_, Some(Zvuk::Vlakno(v))) => {
                v.v_obnove() || self.zvuk_caka_od.is_some_and(|t| t.elapsed() >= CAKANIE_NA_ZVUK)
            }
            (_, None) => false,
        };
        if v_obnove {
            return true;
        }
        let druhy = self.spoj_cakajuci[1 - i].as_ref().and_then(|p| cas_paketu(&self.stopy, p));
        match (druhy, self.spoj_posledny[i]) {
            (Some(t), Some(posledny)) => t <= posledny.saturating_add(PREDSTIH_NS),
            (None, _) => true,
            (Some(_), None) => false,
        }
    }

    /// **H148:** na začiatku (od otvorenia alebo posunu ešte nič neodišlo) čaká paket zvuku, ktorý je pred prvým
    /// paketom obrazu o viac ako [`ZVUK_PRED_OBRAZOM_NS`] → jeho čas (ns; zahodiť), inak `None`. **H152 (nález H150
    /// d7):** porovnáva sa len s paketom **stopy obrazu** – čakajúci paket variantu môže byť aj titulky alebo údaje
    /// (s neskorším časom by sa zahodil zvuk, ktorý k obrazu patrí).
    fn zvuk_pred_obrazom(&self) -> Option<i64> {
        if self.spoj_posledny != [None, None] || self.spoj_skonceny[0] {
            return None;
        }
        let cas = |i: usize| self.spoj_cakajuci[i].as_ref().and_then(|p| cas_paketu(&self.stopy, p));
        let prvy = self.spoj_cakajuci[0].as_ref()?;
        if self.stopy.get(prvy.stopa).is_none_or(|s| s.druh != DruhStopy::Video) {
            return None;
        }
        let (obraz, zvuk) = (cas(0)?, cas(1)?);
        (zvuk < obraz.saturating_sub(ZVUK_PRED_OBRAZOM_NS)).then_some(zvuk)
    }

    /// H75: obraz a samostatný zvuk spojené podľa času (menší čas prvý).
    fn dalsi_spojeny(&mut self) -> Vysledok<Option<Paket>> {
        // H80: žiadosť prehrávača o iné zvukové vydanie
        if let Some(v) = self.volby.volba_zvuku.clone()
            && let Some(z) = v.ziadost()
        {
            match z {
                Ziadost::Prepni(i) if matches!(self.zvuk, Some(Zvuk::Vlakno(_))) => {
                    self.zacni_prepnutie(&v, i)
                }
                Ziadost::Prepni(i) => self.prepni_zvuk(&v, i),
                // H114: späť na hrajúci jazyk počas otvárania iného – otváranie preč (jeho vlákno sa zastaví);
                // H451: aj vydanie, ktoré čakalo na výmenu dekodéra
                Ziadost::Zrus => {
                    self.prepinanie = None;
                    self.zrus_cakajuci(&v);
                }
            }
        }
        // H451: prehrávač vymenil dekodér (alebo nie) – dokončiť prepnutie na vydanie s iným kodekom
        if self.cakajuci_zvuk.is_some()
            && let Some(v) = self.volby.volba_zvuku.clone()
        {
            self.dokonci_vymenu(&v);
        }
        // H451: zoznamy ostatných vydaní vopred (film, raz, po jednom)
        self.nacitaj_vopred();
        // H106: nové vydanie sa otvorilo (alebo nie) – dokončiť prepnutie
        if self.prepinanie.is_some()
            && let Some(v) = self.volby.volba_zvuku.clone()
        {
            self.dokonci_prepnutie(&v);
        }
        // H106: kým sa nové vydanie otvára (najviac PAUZA_PREPNUTIA), spájanie stojí – nový zvuk nadviaže na polohu
        // žiadosti bez straty a bez súbehu (obraz má zásobu vo fronte vlákna „lyra-prud“); potom ide ďalej so
        // starým zvukom, kým sa nový neotvorí
        if let Some(p) = &self.prepinanie
            && p.od.elapsed() < PAUZA_PREPNUTIA
        {
            crate::vlakno::budik(p.od + PAUZA_PREPNUTIA);
            self.spoj_caka = true;
            return Ok(None);
        }
        self.spoj_caka = false;
        while self.spoj_cakajuci[0].is_none() && !self.spoj_skonceny[0] {
            match self.dalsi_vlastny()? {
                Some(mut p) => {
                    // H104: zvuk vo variante pri samostatnom vydaní von, ostatné stopy na nové miesto
                    if let Some(m) = &self.mapa_variantu {
                        match m.get(p.stopa).copied().flatten() {
                            Some(j) => p.stopa = j,
                            None => continue,
                        }
                    }
                    self.spoj_cakajuci[0] = Some(p);
                }
                None => {
                    self.spoj_skonceny[0] = !self.caka;
                    break;
                }
            }
        }
        let od = self.zvuk_od;
        let mut zahodenych_teraz = 0u32;
        // H148: cyklus len pre zahodenie zvuku pred prvým paketom obrazu (inak jeden prechod ako doteraz)
        loop {
            while self.spoj_cakajuci[1].is_none() && !self.spoj_skonceny[1] {
                let (r, seg, caka) = match self.zvuk.as_mut() {
                    None => break,
                    Some(Zvuk::Priamo(z)) => {
                        // H104: zvuk čaká na ďalší pokus obnovy – nečítať ho (obraz nesmie čakať na zvuk;
                        // `moze_bez(1)` pustí obraz ďalej), len budík na čas pokusu
                        if let Some(o) = z.obnova_o
                            && Instant::now() < o
                        {
                            crate::vlakno::budik(o);
                            break;
                        }
                        let r = z.dalsi_paket();
                        let (seg, caka) = match &r {
                            Ok(Some(p)) => (z.p.segment_polohy(p.pozicia), false),
                            Ok(None) => (None, z.caka_na_udaje()),
                            Err(_) => (None, false),
                        };
                        (r, seg, caka)
                    }
                    Some(Zvuk::Vlakno(v)) => match v.dalsi() {
                        Ok(Some((p, seg))) => (Ok(Some(p)), seg, false),
                        Ok(None) => (Ok(None), None, !v.skonceny()),
                        Err(e) => (Err(e), None, false),
                    },
                };
                match r {
                    Ok(Some(mut p)) => {
                        if let Some(t) = self.zvuk_caka_od.take()
                            && std::mem::take(&mut self.zvuk_sam)
                        {
                            hlas_text(
                                &self.volby,
                                &format!("HLS: zvuk sa pripojil po {} ms", t.elapsed().as_millis()),
                            );
                        }
                        p.stopa += od;
                        // H451: vydanie s inou časovou základňou – časy na základňu stopy pre jadro
                        if let (Some(vlastna), Some(ciel)) =
                            (self.zvuk_mierka, self.stopy.get(p.stopa).map(|s| s.zakladna))
                        {
                            let prepocet =
                                |t: i64| na_ns(t, vlastna).and_then(|n| z_ns(n, ciel)).unwrap_or(t);
                            p.pts = p.pts.map(prepocet);
                            p.dts = p.dts.map(prepocet);
                            p.trvanie = p.trvanie.map(prepocet);
                        }
                        if std::mem::take(&mut self.zvuk_po_obnove) {
                            p.prerusenie = true;
                        }
                        if let Some((s, presne)) = self.zvuk_zladit_s.take() {
                            self.zlad_novy_zvuk(&p, s, presne);
                        }
                        if let Some(d) = self.zvuk_posun {
                            p.pts = p.pts.map(|t| t.saturating_add(d));
                            p.dts = p.dts.map(|t| t.saturating_add(d));
                        }
                        let t = cas_paketu(&self.stopy, &p);
                        // H80: čas začiatku segmentu zvuku (na nájdenie segmentu pri prepnutí)
                        if let (Some(c), Some(t)) = (seg, t)
                            && self.zvuk_segmenty.back().is_none_or(|(x, _)| *x != c)
                        {
                            self.zvuk_segmenty.push_back((c, t));
                            if self.zvuk_segmenty.len() > NAJVIAC_HRANIC {
                                self.zvuk_segmenty.pop_front();
                            }
                        }
                        // H80: po prepnutí – čo už znelo v starom jazyku, preč
                        if let (Some(prah), Some(t)) = (self.zvuk_prah, t) {
                            if t <= prah {
                                continue;
                            }
                            self.zvuk_prah = None;
                        }
                        self.spoj_cakajuci[1] = Some(p);
                    }
                    Ok(None) => self.spoj_skonceny[1] = !caka,
                    Err(e) => {
                        // chyba zvuku (VOD, poškodené údaje) obraz nezastaví
                        // A Fable 206: prečo – do záznamu (bez adries; značka čiernej skrinky). Dovtedy sa dôvod
                        // zahodil: zvuk uprostred filmu zmĺkol a záznam nepovedal prečo.
                        hlas_text(
                            &self.volby,
                            &format!("HLS: zvukové vydanie – chyba segmentu: {}", dovod_bez_adries(&e)),
                        );
                        // A Fable 206: film – chybný segment sa vynechá a zvuk pokračuje ďalším
                        if self.obnov_zvuk_filmu() {
                            continue;
                        }
                        self.spoj_skonceny[1] = true;
                        self.zvuk_variantu_namiesto_vydania("skončilo chybou");
                    }
                }
                break;
            }
            if !self.spoj_zladene {
                self.zlad_casy();
            }
            if zahodenych_teraz < NAJVIAC_ZAHODENIA_ZVUKU
                && let Some(t) = self.zvuk_pred_obrazom()
            {
                let z = &mut self.zvuk_pred_obrazom;
                z.0 += 1;
                z.1 = z.1.or(Some(t));
                z.2 = Some(t);
                self.spoj_cakajuci[1] = None;
                zahodenych_teraz += 1;
                continue;
            }
            break;
        }
        let cas = |p: &Option<Paket>| p.as_ref().and_then(|p| cas_paketu(&self.stopy, p));
        let vyber = match (&self.spoj_cakajuci[0], &self.spoj_cakajuci[1]) {
            (Some(_), Some(_)) => match (cas(&self.spoj_cakajuci[0]), cas(&self.spoj_cakajuci[1])) {
                (Some(a), Some(b)) if b < a => Some(1),
                _ => Some(0),
            },
            (Some(_), None) => self.moze_bez(1).then_some(0),
            (None, Some(_)) => self.moze_bez(0).then_some(1),
            (None, None) => None,
        };
        // H106: obraz ide sám, lebo zvuk z vlákna nejde (visiace spojenie) – raz do záznamu
        if vyber == Some(0)
            && self.spoj_cakajuci[1].is_none()
            && !self.spoj_skonceny[1]
            && !self.zvuk_sam
            && self.zvuk_caka_od.is_some_and(|t| t.elapsed() >= CAKANIE_NA_ZVUK)
        {
            self.zvuk_sam = true;
            hlas_text(
                &self.volby,
                &format!("HLS: zvuk nejde {} ms – obraz ide sám", CAKANIE_NA_ZVUK.as_millis()),
            );
        }
        if let Some(i) = vyber {
            let p = self.spoj_cakajuci[i].take();
            // H148: prvý paket obrazu po zahodení zvuku pred ním – raz do záznamu
            if i == 0
                && self.spoj_posledny[0].is_none()
                && let (n @ 1.., Some(a), Some(b)) = std::mem::take(&mut self.zvuk_pred_obrazom)
            {
                let o = cas(&p).unwrap_or(b);
                hlas_text(
                    &self.volby,
                    &format!(
                        "HLS_ZVUK_PRED_OBRAZOM zahodenych={n} zvuk_ms={} obraz_ms={} rozdiel_ms={}",
                        a / 1_000_000,
                        o / 1_000_000,
                        o.saturating_sub(a) / 1_000_000
                    ),
                );
            }
            if let Some(t) = cas(&p) {
                self.spoj_posledny[i] = Some(t);
            }
            return Ok(p);
        }
        if self.spoj_skonceny[0] && self.spoj_skonceny[1] {
            return Ok(None);
        }
        // H106: na zvuk z vlákna sa čaká – vlákno zvuku zobudí toto vlákno, keď príde; obraz najviac
        // CAKANIE_NA_ZVUK (potom `moze_bez(1)` pustí obraz samého)
        if let Some(Zvuk::Vlakno(v)) = &self.zvuk
            && self.spoj_cakajuci[1].is_none()
            && !self.spoj_skonceny[1]
        {
            v.rodic_caka();
            if self.spoj_cakajuci[0].is_some() {
                let od = *self.zvuk_caka_od.get_or_insert_with(Instant::now);
                crate::vlakno::budik(od + CAKANIE_NA_ZVUK);
            }
        }
        self.spoj_caka = true;
        Ok(None)
    }

    /// **A Fable 206 – film: zvukové vydanie po chybe segmentu pokračuje ďalším segmentom.** \[F\] Jediný segment
    /// zvuku, ktorý server nedal (404, chyba po opakovaniach klienta) alebo ktorého údaje čítačka odmietla, ukončil
    /// zvuk do konca filmu – variant filmu IPTV vlastný zvuk nemá (H108 má náhradu len pre zvuk vo variante) a
    /// pomohol až posun. Pri filme bez servera ([`VolbyHls::film`]) sa teraz otvorí nová čítačka vydania od
    /// prvého segmentu, ktorý sa ešte nezačal sťahovať (segment, ktorého požiadavka zlyhala, sa vynechá); keď sa
    /// neotvorí ani ten, skúsi sa ďalší. Najviac [`NAJVIAC_OBNOV_ZVUKU`] obnov za film – potom ako doteraz. Časy
    /// paketov sú z kontajnera (fMP4 `tfdt`, MPEG-TS) alebo zo značky ID3 baleného zvuku, takže zvuk sedí s obrazom
    /// aj po diere; balený zvuk bez značky (čítačka počíta od nuly) sa neobnovuje. Prvý paket po obnove nesie
    /// `prerusenie`. `true` = zvuk pokračuje.
    fn obnov_zvuk_filmu(&mut self) -> bool {
        if self.volby.film.is_none() || crate::vlakno::zastavene() {
            return false;
        }
        let Some(Zvuk::Priamo(z)) = self.zvuk.as_mut() else { return false };
        if !z.zoznam.koniec || (baleny_zvuk(&z.k.format()) && z.id3_posun.is_none()) {
            return false;
        }
        let mut dalsi = z.p.nestiahnuty.take().map_or(z.p.dalsi, |c| c.saturating_add(1));
        while self.obnov_zvuku < NAJVIAC_OBNOV_ZVUKU {
            // za posledným segmentom už nie je čím pokračovať
            let Some(i) = z.zoznam.segmenty.iter().position(|s| s.cislo == dalsi) else { return false };
            self.obnov_zvuku += 1;
            match z.prestav(i) {
                Ok(()) => {
                    self.zvuk_po_obnove = true;
                    hlas_text(
                        &self.volby,
                        &format!(
                            "HLS: zvukové vydanie pokračuje od segmentu {} zo {} (obnova {} zo {})",
                            i + 1,
                            z.zoznam.segmenty.len(),
                            self.obnov_zvuku,
                            NAJVIAC_OBNOV_ZVUKU
                        ),
                    );
                    return true;
                }
                Err(e) => {
                    hlas_text(
                        &self.volby,
                        &format!("HLS: zvukové vydanie – chyba segmentu: {}", dovod_bez_adries(&e)),
                    );
                    dalsi = dalsi.saturating_add(1);
                }
            }
        }
        false
    }

    /// **H108 nález 2:** samostatné vydanie skončilo chybou alebo sa neposunulo – zvuk vo variante, ktorý sa pri ňom
    /// vynechal (H104), sa vráti na stopu vydania, ak má rovnaký kodek a parametre (jadro má jeden dekodér); inak len
    /// obraz. Do záznamu riadok `HLS: zvukové vydanie <co> – …`.
    fn zvuk_variantu_namiesto_vydania(&mut self, co: &str) {
        let ciel = self.zvuk_od;
        let najdene = match (&self.mapa_variantu, self.stopy.get(ciel)) {
            (Some(m), Some(vydanie)) => {
                let variant = self.k.stopy();
                (0..m.len().min(variant.len())).find(|&i| {
                    m[i].is_none()
                        && variant[i].druh == DruhStopy::Zvuk
                        && volba_zvuku::zhodny_zvuk(&variant[i], vydanie)
                })
            }
            _ => None,
        };
        let riadok = match (najdene, self.mapa_variantu.as_mut()) {
            (Some(i), Some(m)) => {
                m[i] = Some(ciel);
                self.zvuk_variantu = Some(i);
                format!("HLS: zvukové vydanie {co} – hrá zvuk vo variante")
            }
            (None, Some(_)) => {
                format!("HLS: zvukové vydanie {co} – zvuk vo variante má iný kodek, len obraz")
            }
            _ => format!("HLS: zvukové vydanie {co} – len obraz"),
        };
        hlas_text(&self.volby, &riadok);
    }

    /// H108 nález 2: nové vydanie po zmene jazyka – zvuk vo variante znova von.
    fn bez_zvuku_variantu(&mut self) {
        if let Some(i) = self.zvuk_variantu.take()
            && let Some(m) = self.mapa_variantu.as_mut()
            && let Some(x) = m.get_mut(i)
        {
            *x = None;
        }
    }

    /// H75: prvé pakety obrazu a zvuku – ak sa ich časy líšia o viac ako [`INA_OS_NS`], zvuk má inú časovú os
    /// (\[H\]: zvuk ADTS/MP3 v segmentoch bez času zo značky ID3 PRIV, RFC 8216 §3.4 – čítačka ho zatiaľ neberie)
    /// a jeho časy sa posunú na začiatok obrazu (presnosť ~ jeden segment). Inak sa nemení nič.
    fn zlad_casy(&mut self) {
        if self.spoj_skonceny[0] || self.spoj_skonceny[1] {
            self.spoj_zladene = true;
            return;
        }
        let cas = |i: usize| self.spoj_cakajuci[i].as_ref().and_then(|p| cas_paketu(&self.stopy, p));
        let (Some(obraz), Some(zvuk)) = (cas(0), cas(1)) else { return };
        self.spoj_zladene = true;
        let rozdiel = obraz.saturating_sub(zvuk);
        if rozdiel.saturating_abs() <= INA_OS_NS {
            return;
        }
        let Some(p) = self.spoj_cakajuci[1].as_mut() else { return };
        let Some(d) = self.stopy.get(p.stopa).and_then(|t| z_ns(rozdiel, t.zakladna)) else { return };
        p.pts = p.pts.map(|t| t.saturating_add(d));
        p.dts = p.dts.map(|t| t.saturating_add(d));
        self.zvuk_posun = Some(d);
        hlas_text(
            &self.volby,
            &format!(
                "HLS: časy zvuku a obrazu sa líšia o {} s – zvuk posunutý na začiatok obrazu",
                rozdiel / 1_000_000_000
            ),
        );
    }

    /// H80: prepnutie na zvukové vydanie `i` za behu. Poloha prehrávania zvuku T (fronta vlákna, inak posledný
    /// odovzdaný paket) → segment starého zvuku, v ktorom je T → nový zoznam od segmentu s tým istým číslom (VOD:
    /// podľa času, živý s iným číslovaním: rovnaká vzdialenosť od konca zoznamu, inak živý okraj). Nový zvuk s iným kodekom alebo parametrami sa nepoužije (jadro má jeden
    /// dekodér) – prehrávač stanicu otvorí znova ([`VolbaZvuku::znova`]). Chyba otvorenia: hrá doterajší zvuk.
    fn prepni_zvuk(&mut self, v: &Arc<VolbaZvuku>, i: usize) {
        // H451: iné vydanie, ktoré čakalo na výmenu dekodéra, preč
        self.zrus_cakajuci(v);
        let popisy = v.vydania();
        let popis = volba_zvuku::popis(&popisy, i);
        // H104: každý neúspech ohlásiť voľbe – prehrávač vráti OSD na skutočný jazyk
        let a = self.vydania_zvuku.get(i).and_then(|x| x.adresa.clone());
        let Some(a) = a.filter(|_| matches!(self.zvuk, Some(Zvuk::Priamo(_)))) else {
            v.nepodarilo(i, format!("HLS: zvuk {popis} nie je – hrá doterajší"));
            return;
        };
        let adresa = s_otazkou(self.otazka.as_deref(), &a);
        let stopy_zvuku: Vec<usize> = (self.zvuk_od..self.stopy.len()).collect();
        let fronta = v.fronta();
        let t = fronta.as_ref().and_then(|f| f.poloha(&stopy_zvuku)).or(self.spoj_posledny[1]);
        // **H451 (vlastník 25. 12.: po prepnutí jazyka ~30 s ticho, potom zvuk už vôbec; 25 % vynechaných snímok):**
        // segment so začiatkom pred polohou prehrávania – len zo zapamätaných začiatkov ([`NAJVIAC_HRANIC`]). Pri
        // veľkej fronte (128–256 MiB = minúty filmu dopredu) je poloha pred najstarším zapamätaným začiatkom; predtým
        // sa vtedy vzal ten najstarší – nový zvuk začal desiatky sekúnd až minúty za polohou (ticho, obraz bez zvuku
        // vynechával snímky) a každé ďalšie prepnutie ešte ďalej. Teraz nič – film (VOD) nájde segment podľa času.
        let seg = match t {
            Some(t) => self.zvuk_segmenty.iter().rev().find(|(_, z)| *z <= t).copied(),
            None => self.zvuk_segmenty.front().copied(),
        };
        let zaciatok = self.zaciatok_ns.unwrap_or(0);
        // živý zoznam s iným číslovaním segmentov: rovnaká vzdialenosť od konca zoznamu
        let od_konca = seg.and_then(|(c, _)| {
            let Some(Zvuk::Priamo(z)) = &self.zvuk else { return None };
            let z = &z.zoznam;
            let i = z.segmenty.iter().position(|s| s.cislo == c)?;
            Some(z.segmenty[i..].iter().map(|s| s.trvanie_ns).sum::<u64>())
        });
        let od = move |m: &MedialnyZoznam| segment_prepnutia(m, seg, t, zaciatok, od_konca);
        // H451: zoznam a inicializácia stiahnuté vopred – ak s nimi vydanie nejde (zastaraný podpis), ešte raz načisto
        let vopred = self.vopred_zvuku.get_mut(i).and_then(Option::take);
        let s_vopred = vopred.is_some();
        // H451: odpovede 206 bez Range pri otváraní nového vydania – do záznamu (značka čiernej skrinky)
        let pocty_pred = crate::http::pocty_206();
        let mut novy =
            otvor_zvuk_vopred(self.st.clone(), adresa.clone(), self.otazka.clone(), &self.volby, vopred, od);
        if s_vopred && novy.is_err() {
            novy = otvor_zvuk_od(self.st.clone(), adresa, self.otazka.clone(), &self.volby, od);
        }
        if let Some(r) = riadok_206(&crate::http::pocty_206().od(&pocty_pred)) {
            hlas_text(
                &self.volby,
                &format!(
                    "HLS: zvukové vydanie {}/{} (prepnutie) – server odpovedá 206 aj bez Range: {r}",
                    i + 1,
                    popisy.len()
                ),
            );
        }
        let novy = match novy {
            Ok(z) => z,
            Err(e) => {
                v.nepodarilo(
                    i,
                    format!("HLS: zvuk {popis} sa neotvoril ({}) – hrá doterajší", dovod_bez_adries(&e)),
                );
                return;
            }
        };
        let stare = &self.stopy[self.zvuk_od..];
        if novy.stopy.len() != stare.len()
            || !novy.stopy.iter().zip(stare).all(|(a, b)| volba_zvuku::zhodny_zvuk(a, b))
        {
            // H451: film – prehrávač vymení dekodér zvuku (AAC → E-AC-3), doterajší zvuk hrá, kým neodpovie
            if let Some(stopa) = self.stopa_na_vymenu(v, &novy, i) {
                v.ziadaj_dekoder(
                    i,
                    stopa.clone(),
                    format!(
                        "HLS: zvuk {popis} má iný kodek ({} → {}) – čaká sa na výmenu dekodéra",
                        stare.first().map_or_else(|| "?".to_string(), |s| s.kodek.meno()),
                        stopa.kodek.meno()
                    ),
                );
                self.cakajuci_zvuk =
                    Some(CakajuciZvuk { i, novy: Box::new(novy), stopa, seg, t, popis, od: Instant::now() });
                // prehrávač odpovedá v najbližšom kole slučky – chvíľu počkať tu, inak by odpoveď čakala, kým
                // vlákno dočíta ďalší segment obrazu (fronta má zásobu na desiatky sekúnd)
                let do_kedy = Instant::now() + CAKANIE_NA_DEKODER_HNED;
                while self.cakajuci_zvuk.is_some() && Instant::now() < do_kedy {
                    if !crate::vlakno::spi(Duration::from_millis(5)) {
                        break;
                    }
                    self.dokonci_vymenu(v);
                }
                return;
            }
            v.nejde(i, format!("HLS: zvuk {popis} má iný kodek alebo parametre – stanica sa otvorí znova"));
            return;
        }
        self.nastav_novy_zvuk(v, i, novy, seg, t, &popis, None);
    }

    /// **H451:** stopa nového vydania pre výmenu dekodéra v prehrávači – len film bez servera s povolenou výmenou
    /// ([`VolbaZvuku::vymena_dekodera`]), jedna zvuková stopa, ktorú vlastný dekodér zahrá; číslo stopy ostáva
    /// doterajšie, jazyk a predvolenosť z vydania. `None` = ako doteraz (`nejde`).
    fn stopa_na_vymenu(&self, v: &VolbaZvuku, novy: &KontajnerHls, i: usize) -> Option<Stopa> {
        if self.volby.film.is_none() || !v.vymena_dekodera() {
            return None;
        }
        let ([n], [stara]) = (&novy.stopy[..], &self.stopy[self.zvuk_od..]) else { return None };
        if !volba_zvuku::hratelny_zvuk(n) {
            return None;
        }
        let mut s = n.clone();
        s.cislo = stara.cislo;
        // časy paketov sa prepočítajú na základňu doterajšej stopy ([`KontajnerHls::zvuk_mierka`])
        s.zakladna = stara.zakladna;
        let vydanie = self.vydania_zvuku.get(i);
        if let Some(j) = vydanie.and_then(|x| x.jazyk.as_deref()).map(str::trim).filter(|j| !j.is_empty()) {
            s.jazyk = Some(j.to_string());
        }
        s.predvolena = vydanie.is_some_and(|x| x.predvolene);
        Some(s)
    }

    /// **H451:** odpoveď prehrávača na výmenu dekodéra – `Ok` = nové vydanie začne hrať (ako pri rovnakom kodeku),
    /// `Err` alebo nič do [`CAKANIE_NA_DEKODER`] = nové vydanie preč, hrá doterajšie (`nepodarilo` – OSD to povie).
    fn dokonci_vymenu(&mut self, v: &Arc<VolbaZvuku>) {
        let Some(c) = &self.cakajuci_zvuk else { return };
        let r = match v.odpoved_dekodera() {
            Some((i, r)) if i == c.i => r,
            _ if c.od.elapsed() < CAKANIE_NA_DEKODER => {
                crate::vlakno::budik(c.od + CAKANIE_NA_DEKODER);
                return;
            }
            _ => Err("prehrávač neodpovedal".into()),
        };
        let Some(c) = self.cakajuci_zvuk.take() else { return };
        match r {
            Ok(()) => self.nastav_novy_zvuk(v, c.i, *c.novy, c.seg, c.t, &c.popis, Some(c.stopa)),
            Err(e) => {
                v.zrus_dekoder();
                v.nepodarilo(c.i, format!("HLS: zvuk {} – dekodér nejde ({e}) – hrá doterajší", c.popis));
            }
        }
    }

    /// H451: vydanie, ktoré čakalo na výmenu dekodéra, sa zahodí (iná žiadosť, návrat na hrajúce).
    fn zrus_cakajuci(&mut self, v: &VolbaZvuku) {
        if let Some(c) = self.cakajuci_zvuk.take() {
            v.zrus_dekoder();
            hlas_text(&self.volby, &format!("HLS: výmena dekodéra pre zvuk {} zrušená", c.popis));
        }
    }

    /// H80: nové vydanie `i` (otvorené od segmentu polohy prehrávania) hrá – starý zvuk z fronty preč, nový od
    /// polohy prehrávania. **H451:** `stopa` = nová stopa zvuku po výmene dekodéra (iný kodek); zoznam
    /// a inicializácia doterajšieho vydania ostanú na návrat ([`KontajnerHls::vopred_zvuku`]).
    #[allow(clippy::too_many_arguments)]
    fn nastav_novy_zvuk(
        &mut self,
        v: &Arc<VolbaZvuku>,
        i: usize,
        novy: KontajnerHls,
        seg: Option<(u64, i64)>,
        t: Option<i64>,
        popis: &str,
        stopa: Option<Stopa>,
    ) {
        if let (Some(a), Some(Zvuk::Priamo(z))) = (self.zvuk_index, &self.zvuk)
            && a != i
            && a < self.vydania_zvuku.len()
        {
            self.vopred_zvuku.resize(self.vydania_zvuku.len(), None);
            if self.vopred_zvuku[a].is_none() {
                let init = z.p.init.clone().zip(z.p.init_bajty.clone());
                self.vopred_zvuku[a] = Some(ZvukVopred { zoznam: z.zoznam.clone(), init });
            }
        }
        // až teraz: starý zvuk z fronty preč (poloha sa medzitým mohla posunúť – berie sa nová)
        let stopy_zvuku: Vec<usize> = (self.zvuk_od..self.stopy.len()).collect();
        let t = v.fronta().as_ref().and_then(|f| f.vymen_stopy(&stopy_zvuku)).or(t);
        let cislo = novy.p.prvy;
        let zladit = seg.filter(|(c, _)| *c == cislo).map(|(_, z)| (z, true)).or(t.map(|t| (t, false)));
        let kodek = stopa.as_ref().map(|s| format!(", kodek {}", s.kodek.meno())).unwrap_or_default();
        // H451: vlastná časová základňa nového vydania, ak je iná ako základňa stopy pre jadro
        let vlastna = novy.stopy.first().map(|s| s.zakladna);
        let ciel =
            stopa.as_ref().map(|s| s.zakladna).or_else(|| self.stopy.get(self.zvuk_od).map(|s| s.zakladna));
        self.zvuk_mierka = vlastna.filter(|v| Some(*v) != ciel);
        if let Some(s) = stopa
            && let Some(x) = self.stopy.get_mut(self.zvuk_od)
        {
            *x = s;
        }
        self.zvuk = Some(Zvuk::Priamo(Box::new(novy)));
        self.bez_zvuku_variantu();
        self.zvuk_index = Some(i);
        self.spoj_cakajuci[1] = None;
        self.spoj_skonceny[1] = false;
        self.spoj_posledny[1] = t;
        self.zvuk_prah = t;
        self.zvuk_zladit_s = zladit;
        self.zvuk_segmenty.clear();
        let zaciatok = self.zaciatok_ns.unwrap_or(0);
        v.hotovo(
            i,
            format!(
                "HLS: zvuk prepnutý na {popis}, segment {cislo}, od {} ms{kodek}",
                t.map_or(-1, |t| t.saturating_sub(zaciatok) / 1_000_000)
            ),
        );
    }

    /// **H451:** film so samostatnými zvukovými vydaniami – zoznam a inicializáciu jedného ďalšieho vydania stiahnuť
    /// vopred (raz za film, po jednom na volanie, až po [`VOPRED_PO_NS`] obrazu; počas prepínania nie). Sťahuje sa
    /// tým istým obalom po jednom ([`PoJednom`]) – žiadne spojenie navyše; chyba = vydanie sa pri prepnutí stiahne
    /// ako doteraz.
    fn nacitaj_vopred(&mut self) {
        let n = self.vydania_zvuku.len();
        if self.volby.film.is_none()
            || n < 2
            || self.cakajuci_zvuk.is_some()
            || !matches!(self.zvuk, Some(Zvuk::Priamo(_)))
            || self.vopred_skusene.len() == n && self.vopred_skusene.iter().all(|&x| x)
        {
            return;
        }
        let zaciatok = self.zaciatok_ns.unwrap_or(0);
        if self.spoj_posledny[0].is_none_or(|t| t.saturating_sub(zaciatok) < VOPRED_PO_NS) {
            return;
        }
        // A Fable D zvuk: len so zásobou pred polohou prehrávania a s odstupom (fronta vlákna „lyra-prud“; bez nej –
        // kontajner bez vlákna v skúškach a nástrojoch – ako doteraz)
        let fronta = self.volby.volba_zvuku.as_ref().and_then(|v| v.fronta());
        if let Some(f) = &fronta {
            if self.vopred_naposledy.is_some_and(|t| t.elapsed() < VOPRED_ODSTUP) {
                return;
            }
            let vsetky: Vec<usize> = (0..self.stopy.len()).collect();
            let zasoba = f.poloha(&vsetky).zip(self.spoj_posledny[0]).map(|(p, t)| t.saturating_sub(p));
            if zasoba.is_none_or(|z| z < VOPRED_ZASOBA_NS) {
                return;
            }
        }
        self.vopred_skusene.resize(n, false);
        self.vopred_zvuku.resize(n, None);
        let Some(j) = (0..n).find(|&j| !self.vopred_skusene[j] && Some(j) != self.zvuk_index) else {
            self.vopred_skusene.iter_mut().for_each(|x| *x = true);
            return;
        };
        self.vopred_skusene[j] = true;
        if self.vopred_zvuku[j].is_some() {
            return;
        }
        let Some(a) = self.vydania_zvuku[j].adresa.as_deref().map(|a| s_otazkou(self.otazka.as_deref(), a))
        else {
            return;
        };
        let op = Opakovanie::z(&self.volby);
        let od = Instant::now();
        let r = zoznam_zvuku(&*self.st, &a, &self.volby).map(|zoznam| {
            let init = zoznam.segmenty.first().and_then(|s| s.inicializacia.clone()).and_then(|i| {
                let b = stiahni_cele(
                    &*self.st,
                    &s_otazkou(self.otazka.as_deref(), &i.adresa),
                    i.rozsah,
                    NAJVIAC_INIT_VOPRED,
                    op,
                );
                b.ok().map(|b| (i, b))
            });
            ZvukVopred { zoznam, init }
        });
        let riadok = match &r {
            Ok(x) => format!(
                "HLS: vopred zvuk {}/{n}: zoznam {} segmentov, inicializácia {} B",
                j + 1,
                x.zoznam.segmenty.len(),
                x.init.as_ref().map_or(0, |i| i.1.len())
            ),
            Err(e) => format!("HLS: vopred zvuk {}/{n} nejde: {}", j + 1, dovod_bez_adries(e)),
        };
        hlas_text(&self.volby, &riadok);
        // A Fable D zvuk: chyba alebo pomalé vydanie – ďalšie vopred už nie (film má prednosť)
        if fronta.is_some() && (r.is_err() || od.elapsed() > VOPRED_NAJDLHSIE) {
            self.vopred_skusene.iter_mut().for_each(|x| *x = true);
            hlas_text(
                &self.volby,
                "HLS: vopred zvuk – ďalšie vydania až pri prepnutí (chyba alebo pomalý server)",
            );
        }
        self.vopred_naposledy = Some(Instant::now());
        self.vopred_zvuku[j] = r.ok();
    }

    /// **H106:** zmena jazyka živého zvuku z vlákna – nové vydanie `i` sa začne otvárať vo vlastnom vlákne od
    /// segmentu polohy prehrávania (ako [`KontajnerHls::prepni_zvuk`]); obraz ani doterajší zvuk nečakajú na jeho
    /// sieť. Dokončí [`KontajnerHls::dokonci_prepnutie`]. Ďalšia žiadosť počas otvárania nahradí túto;
    /// H114: žiadosť o hrajúci jazyk ju zruší, o ten istý ju nereštartuje ([`VolbaZvuku::prebieha`]).
    fn zacni_prepnutie(&mut self, v: &Arc<VolbaZvuku>, i: usize) {
        let popisy = v.vydania();
        let popis = volba_zvuku::popis(&popisy, i);
        // predošlé otváranie (iný jazyk) sa zahodí – jeho vlákno sa zastaví (H114: aj keď toto nové nepôjde –
        // hrá doterajší, ako ukáže OSD po neúspechu)
        self.prepinanie = None;
        let Some(Zvuk::Vlakno(stary)) = &self.zvuk else {
            v.nepodarilo(i, format!("HLS: zvuk {popis} nie je – hrá doterajší"));
            return;
        };
        let Some(a) = self.vydania_zvuku.get(i).and_then(|x| x.adresa.clone()) else {
            v.nepodarilo(i, format!("HLS: zvuk {popis} nie je – hrá doterajší"));
            return;
        };
        let adresa = s_otazkou(self.otazka.as_deref(), &a);
        let stopy_zvuku: Vec<usize> = (self.zvuk_od..self.stopy.len()).collect();
        let t = v.fronta().as_ref().and_then(|f| f.poloha(&stopy_zvuku)).or(self.spoj_posledny[1]);
        let seg = t
            .and_then(|t| self.zvuk_segmenty.iter().rev().find(|(_, z)| *z <= t).copied())
            .or_else(|| self.zvuk_segmenty.front().copied());
        let zaciatok = self.zaciatok_ns.unwrap_or(0);
        let od_konca = seg.and_then(|(c, _)| {
            let z = stary.zoznam();
            let i = z.iter().position(|s| s.0 == c)?;
            Some(z[i..].iter().map(|s| s.1).sum::<u64>())
        });
        let od = move |m: &MedialnyZoznam| segment_prepnutia(m, seg, t, zaciatok, od_konca);
        match spusti_zvuk(&self.st, adresa, self.otazka.clone(), &self.volby, od) {
            Ok(z) => self.prepinanie = Some(Prepinanie { i, z, popis, seg, od: Instant::now() }),
            Err(_) => v.nepodarilo(i, format!("HLS: zvuk {popis} sa neotvoril – hrá doterajší")),
        }
    }

    /// **H106:** nové vydanie z [`KontajnerHls::zacni_prepnutie`] sa otvorilo → s rovnakým kodekom a parametrami sa
    /// vymení (starý zvuk z fronty preč, nový od polohy prehrávania – ako H80), inak prehrávač otvorí stanicu
    /// znova; neotvorilo sa (chyba alebo nič do [`VolbyHls::cakanie_na_zvuk`]) → hrá doterajší.
    fn dokonci_prepnutie(&mut self, v: &Arc<VolbaZvuku>) {
        let Some(p) = self.prepinanie.as_mut() else { return };
        let o = match p.z.otvorene() {
            Some(o) => o,
            None if p.od.elapsed() < self.volby.cakanie_na_zvuk => {
                crate::vlakno::budik(p.od + self.volby.cakanie_na_zvuk);
                return;
            }
            None => Err(Chyba::VstupVystup("HLS: zvuk neodpovedá".into())),
        };
        let Some(p) = self.prepinanie.take() else { return };
        let o = match o {
            Ok(o) => o,
            Err(_) => {
                v.nepodarilo(p.i, format!("HLS: zvuk {} sa neotvoril – hrá doterajší", p.popis));
                return;
            }
        };
        let stare = &self.stopy[self.zvuk_od..];
        if o.stopy.len() != stare.len()
            || !o.stopy.iter().zip(stare).all(|(a, b)| volba_zvuku::zhodny_zvuk(a, b))
        {
            v.nejde(
                p.i,
                format!("HLS: zvuk {} má iný kodek alebo parametre – stanica sa otvorí znova", p.popis),
            );
            return;
        }
        // až teraz: starý zvuk z fronty preč (poloha sa medzitým mohla posunúť – berie sa nová)
        let stopy_zvuku: Vec<usize> = (self.zvuk_od..self.stopy.len()).collect();
        let t = v.fronta().as_ref().and_then(|f| f.vymen_stopy(&stopy_zvuku)).or(self.spoj_posledny[1]);
        let cislo = o.prvy;
        let zladit = p.seg.filter(|(c, _)| *c == cislo).map(|(_, z)| (z, true)).or(t.map(|t| (t, false)));
        // starý zvuk (aj visiaci) sa zahodí – jeho vlákno sa zastaví, nikto naň nečaká
        self.zvuk = Some(Zvuk::Vlakno(p.z));
        self.bez_zvuku_variantu();
        self.zvuk_index = Some(p.i);
        self.spoj_cakajuci[1] = None;
        self.spoj_skonceny[1] = false;
        self.spoj_posledny[1] = t;
        self.zvuk_prah = t;
        self.zvuk_zladit_s = zladit;
        self.zvuk_segmenty.clear();
        self.zvuk_caka_od = None;
        self.zvuk_sam = false;
        let zaciatok = self.zaciatok_ns.unwrap_or(0);
        v.hotovo(
            p.i,
            format!(
                "HLS: zvuk prepnutý na {}, segment {cislo}, od {} ms",
                p.popis,
                t.map_or(-1, |t| t.saturating_sub(zaciatok) / 1_000_000)
            ),
        );
    }

    /// H80: prvý paket nového zvuku (čas bez posunu) voči začiatku segmentu na časovej osi `ref_ns` – ako pri
    /// štarte ([`KontajnerHls::zlad_casy`]). **H122:** najprv vlastný čas paketu, ak sedí (MPEG-TS na osi obrazu,
    /// Packed Audio s časom zo značky ID3); potom doterajší posun, ak sedí – pri presnom `ref_ns` (začiatok toho
    /// istého segmentu) najviac o [`ZLADENIE_NS`]; inak nový posun na `ref_ns`. Predtým doterajší posun stačilo, keď
    /// sedel na 60 s: zvuk ADTS bez času začína pri každom otvorení od nuly, takže po zmene jazyka bol nový zvuk
    /// posunutý o celý čas od štartu stanice (02 X96, 8. 12. 21:28: „od 24746 ms“) – pakety do polohy prehrávania
    /// sa zahadzovali desiatky sekúnd a zvuk potom nesedel s obrazom.
    fn zlad_novy_zvuk(&mut self, p: &Paket, ref_ns: i64, presne: bool) {
        let Some(a0) = cas_paketu(&self.stopy, p) else { return };
        let Some(zakladna) = self.stopy.get(p.stopa).map(|s| s.zakladna) else { return };
        if a0.saturating_sub(ref_ns).saturating_abs() <= INA_OS_NS {
            self.zvuk_posun = None;
            return;
        }
        let s_posunom = self.zvuk_posun.and_then(|d| na_ns(d, zakladna)).map(|d| a0.saturating_add(d));
        if ponechat_posun(s_posunom, ref_ns, presne) {
            return;
        }
        self.zvuk_posun = z_ns(ref_ns.saturating_sub(a0), zakladna);
        hlas_text(&self.volby, "HLS: nový zvuk má inú časovú os – posunutý na začiatok segmentu");
    }

    fn posun_vlastny(&mut self, ciel_ns: i64, _sposob: Posun) -> Vysledok<i64> {
        let posun = self.zaciatok_ns.unwrap_or(0);
        let ciel = ciel_ns.saturating_sub(posun).max(0);
        if ciel >= self.zname_trvanie() && !self.zoznam.koniec {
            // za vygenerovaným úsekom: server začne prekladať od cieľa, zoznam dorastie
            if let Some(f) = &self.volby.posun_mimo {
                f(ciel / 1_000_000)?;
            }
            let do_kedy = Instant::now() + self.volby.cakanie_na_segment;
            while ciel >= self.zname_trvanie() && !self.zoznam.koniec {
                if Instant::now() >= do_kedy {
                    return Err(Chyba::VstupVystup(
                        "HLS: server nevygeneroval segment pre cieľ posunu".into(),
                    ));
                }
                if !self.obnov_zoznam(true)?
                    && !crate::vlakno::spi(Duration::from_secs(self.zoznam.cielove_trvanie_s.max(1)) / 2)
                {
                    return Err(Chyba::VstupVystup("HLS: posun prerušený (Stop)".into()));
                }
            }
        }
        let i = self.index_v_case(ciel).min(self.zoznam.segmenty.len().saturating_sub(1));
        let i = self.prestav_s_klucom(i, ciel_ns)?;
        Ok(self.zaciatky.get(i).copied().unwrap_or(0).saturating_add(posun))
    }

    /// **H148 – posun od kľúčovej snímky pred cieľom:** nová čítačka od segmentu `i` (obsahuje cieľ). Segment sa
    /// číta od začiatku (nie od stredu); keď jeho prvý kľúčový paket obrazu (fMP4 `trun` –
    /// `sample_is_non_sync_sample` 0, ISO/IEC 14496-12 §8.8.3.1; MPEG-TS IDR alebo SEI bodu obnovy) je až za cieľom
    /// alebo v segmente nie je,
    /// začne sa o segment skôr (najviac [`SEGMENTOV_SPAT`]) – dekodér má kľúč pred cieľom a snímky do cieľa sa
    /// dekódujú a nezobrazia (presný posun), namiesto čakania na kľúč za cieľom. Segmenty, ktoré začínajú kľúčom
    /// (bežne; RFC 8216 §4.3.5.1 `EXT-X-INDEPENDENT-SEGMENTS`), stoja len prvý paket obrazu (ten ostane vo fronte).
    /// Chyba pri hľadaní = od segmentu `i` ako doteraz (brána dekodéra počká na kľúč). Vráti index segmentu.
    ///
    /// **H152 (nález H150 D1 – posun bez rozpoznaného kľúča stiahol 10 segmentov namiesto 1):** koniec segmentu
    /// zistí čítačka (podávač ďalší segment počas hľadania nezačne sťahovať – [`Podavac::zastav_za`]); po
    /// [`SEGMENTOV_BEZ_KLUCA`] segmentoch bez kľúča sa hľadanie vzdá (od segmentu s cieľom, brána počká na kľúč);
    /// hľadanie prečíta najviac [`NAJVIAC_HLADANIA_B`] bajtov; prúd, v ktorom [`POSUNOV_BEZ_KLUCA`] posunov za
    /// sebou nenašlo ani jeden kľúč (napr. MPEG-TS s H.264 s obrazmi I bez IDR a bez SEI), ďalej nehľadá.
    fn prestav_s_klucom(&mut self, i: usize, ciel_ns: i64) -> Vysledok<usize> {
        if self.posunov_bez_kluca >= POSUNOV_BEZ_KLUCA {
            self.prestav(i)?;
            return Ok(i);
        }
        let mut j = i;
        let mut bez_kluca = 0usize;
        let mut kluc_videny = false;
        let mut rozpocet = NAJVIAC_HLADANIA_B;
        loop {
            if j == i {
                self.prestav(j)?;
            } else if self.prestav(j).is_err() {
                // nález H150: skorší segment nejde (404, sieť, mimo živého okna) – od segmentu s cieľom ako pred H148,
                // brána počká na kľúč; posun nesmie skončiť chybou, keď segment s cieľom ide
                self.prestav(i)?;
                return Ok(i);
            }
            let r = self.kluc_v_segmente(j, ciel_ns, &mut rozpocet);
            if matches!(r, Ok(KlucSegmentu::PredCielom | KlucSegmentu::ZaCielom)) {
                kluc_videny = true;
                self.posunov_bez_kluca = 0;
            }
            match r {
                Ok(KlucSegmentu::PredCielom | KlucSegmentu::Nevedno) => return Ok(j),
                Ok(KlucSegmentu::ZaCielom) if j > 0 && i - j < SEGMENTOV_SPAT => j -= 1,
                Ok(KlucSegmentu::Ziadny)
                    if j > 0 && i - j < SEGMENTOV_SPAT && bez_kluca + 1 < SEGMENTOV_BEZ_KLUCA =>
                {
                    bez_kluca += 1;
                    j -= 1
                }
                Ok(_) | Err(_) => {
                    if matches!(r, Ok(KlucSegmentu::Ziadny)) && !kluc_videny {
                        self.posunov_bez_kluca = self.posunov_bez_kluca.saturating_add(1);
                    }
                    if j != i || self.vratene.is_empty() {
                        self.prestav(i)?;
                    }
                    return Ok(i);
                }
            }
        }
    }

    /// H148: pakety segmentu `j` (práve otvoreného) do prvého kľúčového paketu obrazu – ostanú vo fronte
    /// [`KontajnerHls::vratene`]. **H152:** podávač počas hľadania nezačne sťahovať ďalší segment (koniec segmentu
    /// = čítačke dôjdu údaje); `rozpocet` = bajty, ktoré hľadanie ešte smie prečítať.
    fn kluc_v_segmente(&mut self, j: usize, ciel_ns: i64, rozpocet: &mut usize) -> Vysledok<KlucSegmentu> {
        let Some(cislo) = self.zoznam.segmenty.get(j).map(|s| s.cislo) else {
            return Ok(KlucSegmentu::Nevedno);
        };
        self.p.zastav_za = Some(cislo);
        let r = self.kluc_v_segmente_do(cislo, ciel_ns, rozpocet);
        self.p.zastav_za = None;
        r
    }

    fn kluc_v_segmente_do(
        &mut self,
        cislo: u64,
        ciel_ns: i64,
        rozpocet: &mut usize,
    ) -> Vysledok<KlucSegmentu> {
        let obraz: Vec<usize> = self
            .k
            .stopy()
            .iter()
            .enumerate()
            .filter(|(_, s)| s.druh == orchidea_media::stopa::DruhStopy::Video)
            .map(|(i, _)| i)
            .collect();
        if obraz.is_empty() {
            return Ok(KlucSegmentu::Nevedno);
        }
        let mut vratene = std::collections::VecDeque::new();
        let mut bajtov = 0usize;
        let vysledok = loop {
            // nález H150 d6: vrátené pakety ohraničené aj bajtmi (4K: segment desiatky MB mimo okna čítača)
            if vratene.len() >= NAJVIAC_VRATENYCH || bajtov >= NAJVIAC_VRATENYCH_B {
                break KlucSegmentu::Nevedno;
            }
            if bajtov >= *rozpocet {
                break KlucSegmentu::Rozpocet;
            }
            let Some(p) = self.dalsi_vlastny()? else {
                // rastúci zoznam ešte bez ďalších údajov – nevedno, ostane sa; koniec segmentu (H152) alebo prúdu
                break if self.caka { KlucSegmentu::Nevedno } else { KlucSegmentu::Ziadny };
            };
            if self.p.segment_polohy(p.pozicia).is_some_and(|c| c > cislo) {
                vratene.push_back(p);
                break KlucSegmentu::Ziadny;
            }
            let kluc = obraz.contains(&p.stopa) && p.klucovy;
            let cas = cas_paketu(self.k.stopy(), &p);
            bajtov = bajtov.saturating_add(p.data.len());
            vratene.push_back(p);
            if kluc {
                break match cas {
                    Some(t) if t > ciel_ns => KlucSegmentu::ZaCielom,
                    _ => KlucSegmentu::PredCielom,
                };
            }
        };
        *rozpocet = rozpocet.saturating_sub(bajtov);
        self.vratene = vratene;
        Ok(vysledok)
    }
}

/// H148: kľúčový paket obrazu v segmente (pri posune).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KlucSegmentu {
    /// kľúč s časom ≤ cieľ – odtiaľto
    PredCielom,
    /// prvý kľúč segmentu je až za cieľom
    ZaCielom,
    /// segment kľúč nemá
    Ziadny,
    /// nedá sa zistiť (bez obrazu, rastúci zoznam bez údajov, priveľa paketov)
    Nevedno,
    /// H152: hľadanie minulo [`NAJVIAC_HLADANIA_B`] – od segmentu s cieľom
    Rozpocet,
}

/// H148: najviac segmentov späť pri hľadaní kľúčovej snímky pred cieľom posunu.
const SEGMENTOV_SPAT: usize = 4;
/// H148: najviac paketov prečítaných pri hľadaní kľúča v jednom segmente (potom sa ostane – brána počká).
const NAJVIAC_VRATENYCH: usize = 8192;
/// **H152 (nález H150 d6):** najviac bajtov paketov prečítaných pri hľadaní kľúča v jednom segmente – držia sa mimo
/// okna čítača (4K HEVC: segment 6 s ≈ 20–40 MB).
const NAJVIAC_VRATENYCH_B: usize = 16 << 20;
/// **H152 (nález H150 D1):** najviac bajtov, ktoré hľadanie kľúča pri jednom posune prečíta (všetky segmenty) –
/// potom od segmentu s cieľom (brána počká na kľúč).
const NAJVIAC_HLADANIA_B: usize = 24 << 20;
/// **H152 (nález H150 D1):** po toľkých segmentoch bez kľúča sa hľadanie vzdá (od segmentu s cieľom).
const SEGMENTOV_BEZ_KLUCA: usize = 2;
/// **H152 (nález H150 D1):** po toľkých posunoch za sebou bez jediného rozpoznaného kľúča sa v prúde už nehľadá.
const POSUNOV_BEZ_KLUCA: u8 = 2;

#[cfg(test)]
mod skusky {
    use super::*;

    fn zoznam(t: &str) -> MedialnyZoznam {
        match hls::rozober(t, "https://s3.priklad/hls/1/index.m3u8").unwrap() {
            Hls::Medialny(m) => m,
            Hls::Hlavny(_) => panic!(),
        }
    }

    #[test]
    fn casy_segmentov() {
        let z = zoznam(
            "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXT-X-MEDIA-SEQUENCE:7\n#EXTINF:6.0,\na.m4s\n#EXTINF:5.5,\nb.m4s\n\
             #EXTINF:6,\nc.m4s\n#EXT-X-ENDLIST\n",
        );
        assert_eq!(zaciatky(&z), vec![0, 6_000_000_000, 11_500_000_000]);
        assert_eq!(
            Podavac::segment(&z, 8).map(|s| s.adresa.as_str()),
            Some("https://s3.priklad/hls/1/b.m4s")
        );
        assert!(Podavac::segment(&z, 6).is_none());
        assert!(Podavac::segment(&z, 10).is_none());
    }

    /// A Fable 206: hlavička boxu ISO BMFF na začiatku segmentu fMP4 – skutočné boxy áno; stránka chyby, JSON, text,
    /// paket MPEG-TS, nuly a krátky začiatok nie.
    #[test]
    fn fable_zacina_boxom() {
        for (h, je) in [
            (&b"\0\0\0\x18stypmsdh"[..], true),
            (b"\0\0\x02\x9cmoof\0\0\0\x10", true),
            (b"\0\0\0\x1cftypiso6", true),
            (b"\0\0\0\x2csidx\0\0\0\0", true),
            // 64-bitová veľkosť (1) a box `free`, `uuid`, `emsg`, `prft`
            (b"\0\0\0\x01mdat\0\0\0\0", true),
            (b"\0\0\0\x08free", true),
            (b"\0\0\0\x30uuid\xa5\xd4", true),
            (b"\0\0\0\x58emsg\x01", true),
            (b"\0\0\0\x20prft\x01", true),
            (b"<html><body>", false),
            (b"<!DOCTYPE html>", false),
            (b"{\"error\":\"x\"}", false),
            (b"404 Not Found", false),
            (b"Max connections reached", false),
            (b"#EXTM3U\n#EXT-X", false),
            (b"\x47\x40\x11\x10\0\x42\xf0\x25", false),
            (b"ID3\x04\0\0\0\0\0\x3f", false),
            (b"\xff\xf1\x4c\x80\x19\x1f\xfc\x21", false),
            (&[0u8; 16], false),
            (b"\0\0\0\x07styp", false),
            (b"\0\0\0\x18sty", false),
            (b"", false),
        ] {
            assert_eq!(zacina_boxom(h), je, "{h:02x?}");
        }
    }

    #[test]
    fn otazka_sa_doplni_len_adrese_bez_otazky() {
        assert_eq!(s_otazkou(Some("sig=1"), "https://a/b.m4s"), "https://a/b.m4s?sig=1");
        assert_eq!(s_otazkou(Some("sig=1"), "https://a/b.m4s?x=2"), "https://a/b.m4s?x=2");
        assert_eq!(s_otazkou(None, "https://a/b.m4s"), "https://a/b.m4s");
    }

    /// Čítačka po `n` bajtoch (sieť dáva segment po kúskoch).
    struct PoKuskoch(std::io::Cursor<Vec<u8>>, usize);

    impl Read for PoKuskoch {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = buf.len().min(self.1);
            self.0.read(&mut buf[..n])
        }
    }

    #[test]
    fn desifrovanie_po_kuskoch() {
        let (kluc, iv) = ([7u8; 16], iv_segmentu(None, 0x0102));
        assert_eq!(iv[14..], [1, 2]);
        let aes = orchidea_kryptografia::aes::Aes::novy(&kluc).unwrap();
        for dlzka in [0usize, 1, 15, 16, 17, 100_000] {
            let otvoreny: Vec<u8> = (0..dlzka).map(|i| (i * 7 % 251) as u8).collect();
            // šifra: CBC s výplňou PKCS #7
            let mut v = otvoreny.clone();
            let n = 16 - dlzka % 16;
            v.extend(std::iter::repeat_n(n as u8, n));
            let mut p = iv;
            for kus in v.chunks_exact_mut(16) {
                let mut b: [u8; 16] = std::array::from_fn(|i| kus[i] ^ p[i]);
                aes.blok(&mut b);
                kus.copy_from_slice(&b);
                p = b;
            }
            for kus in [1usize, 7, 16, 4096] {
                let citac = PoKuskoch(std::io::Cursor::new(v.clone()), kus);
                let mut d = Desifrovany::nove(Box::new(citac), &kluc, &iv);
                let mut von = Vec::new();
                d.read_to_end(&mut von).unwrap();
                assert_eq!(von, otvoreny, "dĺžka {dlzka}, kúsky po {kus} B");
            }
        }
        // orezaný segment (nie násobok 16 B) a prázdny segment sú chyba
        let mut d = Desifrovany::nove(Box::new(std::io::Cursor::new(vec![0u8; 20])), &kluc, &iv);
        assert!(d.read_to_end(&mut Vec::new()).is_err());
        let mut d = Desifrovany::nove(Box::new(std::io::Cursor::new(Vec::new())), &kluc, &iv);
        assert!(d.read_to_end(&mut Vec::new()).is_err());
    }

    /// Značka ID3 s rámcom PRIV času Packed Audio: verzia, príznaky značky, formát rámca, údaje rámca.
    fn znacka(verzia: u8, priznaky: u8, format: u8, udaje: &[u8]) -> Vec<u8> {
        let n = udaje.len();
        let mut r = b"PRIV".to_vec();
        if verzia == 4 {
            r.extend_from_slice(&[
                (n >> 21) as u8 & 0x7F,
                (n >> 14) as u8 & 0x7F,
                (n >> 7) as u8 & 0x7F,
                n as u8 & 0x7F,
            ]);
        } else {
            r.extend_from_slice(&(n as u32).to_be_bytes());
        }
        r.extend_from_slice(&[0, format]);
        r.extend_from_slice(udaje);
        let m = r.len();
        let mut z = vec![b'I', b'D', b'3', verzia, 0, priznaky];
        z.extend_from_slice(&[
            (m >> 21) as u8 & 0x7F,
            (m >> 14) as u8 & 0x7F,
            (m >> 7) as u8 & 0x7F,
            m as u8 & 0x7F,
        ]);
        z.extend_from_slice(&r);
        z
    }

    fn priv_casu(t: u64) -> Vec<u8> {
        let mut u = VLASTNIK_CASU.to_vec();
        u.push(0);
        u.extend_from_slice(&t.to_be_bytes());
        u
    }

    /// H122: čas Packed Audio (RFC 8216 §3.4) z ID3v2.4 aj v2.3, s indikátorom dĺžky, nesynchronizáciou; iný
    /// vlastník, komprimovaný rámec a skrátená značka nie.
    #[test]
    fn h122_cas_zo_znacky_id3() {
        let t = (1u64 << 32) + 0x1234_5678;
        let z = znacka(4, 0, 0, &priv_casu(t));
        assert_eq!(dlzka_id3(&z), Some(z.len()));
        assert_eq!(cas_z_id3(&z), Some(t));
        assert_eq!(cas_z_id3(&znacka(3, 0, 0, &priv_casu(t))), Some(t));
        // horné bity nad 33 sa ignorujú
        assert_eq!(cas_z_id3(&znacka(4, 0, 0, &priv_casu(t | 1 << 40))), Some(t));
        // indikátor dĺžky (2.4): 4 B pred údajmi
        let mut u = vec![0, 0, 0, 53];
        u.extend_from_slice(&priv_casu(t));
        assert_eq!(cas_z_id3(&znacka(4, 0, 0x01, &u)), Some(t));
        // nesynchronizácia rámca: FF 00 → FF
        let s = 0xFFu64 << 8;
        let u: Vec<u8> =
            priv_casu(s).iter().flat_map(|&b| if b == 0xFF { vec![0xFF, 0] } else { vec![b] }).collect();
        assert_eq!(cas_z_id3(&znacka(4, 0, 0x02, &u)), Some(s));
        // iný vlastník, komprimovaný rámec, iná verzia, skrátené
        let mut ine = b"com.example.cas".to_vec();
        ine.push(0);
        ine.extend_from_slice(&t.to_be_bytes());
        assert_eq!(cas_z_id3(&znacka(4, 0, 0, &ine)), None);
        assert_eq!(cas_z_id3(&znacka(4, 0, 0x08, &priv_casu(t))), None);
        assert_eq!(cas_z_id3(&znacka(2, 0, 0, &priv_casu(t))), None);
        assert_eq!(cas_z_id3(&z[..z.len() - 3]), None);
        assert_eq!(dlzka_id3(&z[..9]), None);
        assert_eq!(dlzka_id3(b"\x47\x40\x00\x10\x00\x00\x00\x00\x00\x00"), None);
    }

    fn hlavny(t: &str) -> hls::HlavnyZoznam {
        match hls::rozober(t, "https://s3.priklad/film/hlavny.m3u8").unwrap() {
            Hls::Hlavny(h) => h,
            Hls::Medialny(_) => panic!(),
        }
    }

    fn jazyky(j: &[&str]) -> Vec<String> {
        j.iter().map(|x| x.to_string()).collect()
    }

    /// Skupina `a`: hu, en (`DEFAULT`, `AUTOSELECT`), cs (`AUTOSELECT`), de, pl – všetky s vlastným zoznamom;
    /// skupina `b`: sk vo variante (bez `URI`) a en so zoznamom.
    const H408_VYDANIA: &str = "#EXTM3U\n\
        #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"1\",LANGUAGE=\"hu\",URI=\"hu.m3u8\"\n\
        #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"2\",LANGUAGE=\"en\",DEFAULT=YES,AUTOSELECT=YES,URI=\"en.m3u8\"\n\
        #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"3\",LANGUAGE=\"cs-CZ\",AUTOSELECT=YES,URI=\"cs.m3u8\"\n\
        #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"4\",LANGUAGE=\"de\",URI=\"de.m3u8\"\n\
        #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"5\",LANGUAGE=\"pl\",URI=\"pl.m3u8\"\n\
        #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"b\",NAME=\"6\",LANGUAGE=\"sk\"\n\
        #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"b\",NAME=\"7\",LANGUAGE=\"en\",URI=\"b-en.m3u8\"\n\
        #EXT-X-STREAM-INF:BANDWIDTH=2000000,RESOLUTION=1280x720,AUDIO=\"a\"\nv.m3u8\n";

    /// H408: výber vydania s dôvodom do riadka `FILM_ZVUK` – jazyk poradia (aj zapamätaný), `DEFAULT=YES`, prvé;
    /// `povodny` hľadanie jazyka ukončí; skupina bez vydaní nič.
    #[test]
    fn h408_vydanie_s_dovodom() {
        let h = hlavny(H408_VYDANIA);
        let v = |pref: Option<&str>, poradie: &[&str]| {
            vyber_zvuk_s_dovodom(&h.vydania, "a", pref, &jazyky(poradie))
                .map(|(i, d)| (h.vydania[i].meno.clone(), d))
        };
        assert_eq!(v(None, &["cs", "sk", "en", "povodny"]), Some(("3".into(), "jazyk")));
        assert_eq!(v(None, &["sk", "en", "povodny"]), Some(("2".into(), "jazyk")));
        assert_eq!(v(Some("hu"), &["cs", "povodny"]), Some(("1".into(), "jazyk")));
        // jazyk poradia skupina nemá → `DEFAULT=YES`
        assert_eq!(v(None, &["sk", "povodny"]), Some(("2".into(), "predvolene")));
        // `povodny` pred jazykom: pôvodný zvuk má prednosť pred cs
        assert_eq!(v(None, &["povodny", "cs"]), Some(("2".into(), "predvolene")));
        // skupina bez `DEFAULT=YES` → prvé vydanie
        let bez = hlavny(&H408_VYDANIA.replace("DEFAULT=YES,", ""));
        let prve = vyber_zvuk_s_dovodom(&bez.vydania, "a", None, &jazyky(&["sk", "povodny"]));
        assert_eq!(prve.map(|(i, d)| (bez.vydania[i].meno.as_str(), d)), Some(("1", "prve")));
        // poradie bez dôvodu dáva to isté vydanie (doterajšie volanie živých staníc)
        assert_eq!(
            vyber_zvuk_poradie(&h.vydania, "a", None, &jazyky(&["cs", "povodny"])),
            vyber_zvuk_s_dovodom(&h.vydania, "a", None, &jazyky(&["cs", "povodny"])).map(|x| x.0)
        );
        assert_eq!(vyber_zvuk_s_dovodom(&h.vydania, "nie je", None, &jazyky(&["cs"])), None);
    }

    /// H408: poradie pokusov o otvorenie – vybraté vydanie, potom záložné (`DEFAULT=YES`, `AUTOSELECT=YES`, poradie
    /// v zozname, najviac tri); zvuk vo variante nič neotvára, kým ho variant naozaj má.
    #[test]
    fn h408_pokusy_o_vydanie() {
        let h = hlavny(H408_VYDANIA);
        let mena = |zz: &ZvukZoznamu, ma_zvuk: bool| -> Vec<String> {
            zz.pokusy(ma_zvuk).into_iter().map(|i| zz.skupina[i].meno.clone()).collect()
        };
        // skupina variantu, vybraté cs: záložné en (predvolené), hu, de – pl je už štvrté, neskúša sa
        let a = ZvukZoznamu::novy(&h.vydania, "a", true, None, &jazyky(&["cs", "povodny"]));
        assert_eq!((a.skupina.len(), a.vybrate, a.dovod), (5, Some(2), "jazyk"));
        assert_eq!(a.vybrate_so_zoznamom(), Some(2));
        assert_eq!(a.jazyk(2).as_deref(), Some("cs"));
        assert_eq!(mena(&a, false), ["3", "2", "1", "4"]);
        // variant má vlastný zvuk – vybraté vydanie skupiny variantu sa otvára aj tak (H104: správny jazyk)
        assert_eq!(mena(&a, true), ["3", "2", "1", "4"]);
        assert_eq!(a.riadok, "HLS: zvukových vydaní 5 (jazyky hu,en,cs,de,pl), vybraté cs");
        // tá istá skupina vzatá zo zoznamu (variant ju neuvádza): len keď variant zvuk nemá
        let zo_zoznamu = ZvukZoznamu::novy(&h.vydania, "a", false, None, &jazyky(&["povodny"]));
        assert_eq!((zo_zoznamu.vybrate, zo_zoznamu.dovod), (Some(1), "predvolene"));
        assert_eq!(mena(&zo_zoznamu, false), ["2", "3", "1", "4"]);
        assert!(zo_zoznamu.pokusy(true).is_empty());
        // vybraté vydanie je zvuk vo variante (bez `URI`): nič sa neotvára; variant zvuk nemá → záložné so zoznamom
        let b = ZvukZoznamu::novy(&h.vydania, "b", true, None, &jazyky(&["sk", "povodny"]));
        assert_eq!((b.vybrate, b.vybrate_so_zoznamom()), (Some(0), None));
        assert!(b.pokusy(true).is_empty());
        assert_eq!(mena(&b, false), ["7"]);
        // skupina bez vydaní: žiadny pokus
        let nic = ZvukZoznamu::novy(&h.vydania, "nie je", true, None, &jazyky(&["cs"]));
        assert_eq!((nic.skupina.len(), nic.vybrate), (0, None));
        assert!(nic.pokusy(false).is_empty());
    }

    /// **H408b:** film bez servera so zmiešanou skupinou (stereo aj 5.1 – HE-AAC a E-AC-3 v jednej skupine): prvé
    /// sa skúsi stereo vydanie vybratého jazyka, záložné stereo pred viackanálovými; skupina jedného druhu bez zmeny.
    /// Stavy, ktorými panel IPTV odmieta (obmedzenie účtu), sa opakujú – iné chyby nie.
    #[test]
    fn h408b_stereo_prve_a_odmietnutie() {
        let zmiesany = "#EXTM3U\n\
            #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"1\",LANGUAGE=\"cs\",DEFAULT=YES,CHANNELS=\"6\",URI=\"1.m3u8\"\n\
            #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"2\",LANGUAGE=\"cs\",CHANNELS=\"2\",URI=\"2.m3u8\"\n\
            #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"3\",LANGUAGE=\"en\",CHANNELS=\"16/JOC\",URI=\"3.m3u8\"\n\
            #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"4\",LANGUAGE=\"en\",CHANNELS=\"2\",URI=\"4.m3u8\"\n\
            #EXT-X-STREAM-INF:BANDWIDTH=2739000,CODECS=\"avc1.640028,mp4a.40.5,ec-3\",AUDIO=\"a\"\nv.m3u8\n";
        let h = hlavny(zmiesany);
        let mena = |zz: &ZvukZoznamu| -> Vec<String> {
            zz.pokusy(false).into_iter().map(|i| zz.skupina[i].meno.clone()).collect()
        };
        let zz = ZvukZoznamu::novy(&h.vydania, "a", true, None, &jazyky(&["cs", "povodny"]));
        assert_eq!(mena(&zz), ["1", "2", "3", "4"], "živá stanica: ako doteraz");
        let zz = zz.stereo_prve();
        assert_eq!(mena(&zz), ["2", "4", "1", "3"], "film: stereo vybratého jazyka, potom stereo, potom 5.1");
        // jazyk, ktorý stereo vydanie nemá, ostáva pri svojom viackanálovom
        let bez =
            hlavny(&zmiesany.replace("LANGUAGE=\"cs\",CHANNELS=\"2\"", "LANGUAGE=\"hu\",CHANNELS=\"2\""));
        let zz = ZvukZoznamu::novy(&bez.vydania, "a", true, None, &jazyky(&["cs", "povodny"])).stereo_prve();
        assert_eq!(mena(&zz), ["1", "2", "4", "3"]);
        // skupina jedného druhu: bez zmeny
        let len_stereo = hlavny(&zmiesany.replace("CHANNELS=\"6\"", "CHANNELS=\"2\"").replace("16/JOC", "2"));
        let zz = ZvukZoznamu::novy(&len_stereo.vydania, "a", true, None, &jazyky(&["cs", "povodny"]))
            .stereo_prve();
        assert!(!zz.stereo);
        assert_eq!(mena(&zz), ["1", "2", "3", "4"]);
        for (text, ano) in [
            ("sieť: server odpovedal 458", true),
            ("sieť: server odpovedal 403 po presmerovaní", true),
            ("sieť: server odpovedal 551", true),
            ("sieť: server odpovedal 404", false),
            ("sieť: server odpovedal 4031", false),
            ("HLS: zoznam nemá segmenty", false),
        ] {
            assert_eq!(odmietnute(&Chyba::VstupVystup(text.into())), ano, "{text}");
        }
    }

    /// H408: skupina pre variant, ktorý ju neuvádza – vydanie s `DEFAULT=YES` a adresou, inak prvé s adresou;
    /// vydania bez adresy a titulky sa nerátajú.
    #[test]
    fn h408_skupina_zo_zoznamu() {
        assert_eq!(skupina_zoznamu(&hlavny(H408_VYDANIA).vydania), Some("a"));
        let h = hlavny(
            "#EXTM3U\n\
             #EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID=\"t\",NAME=\"1\",LANGUAGE=\"cs\",DEFAULT=YES,URI=\"t.m3u8\"\n\
             #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"b\",NAME=\"2\",LANGUAGE=\"sk\",DEFAULT=YES\n\
             #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"c\",NAME=\"3\",LANGUAGE=\"en\",URI=\"en.m3u8\"\n\
             #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"d\",NAME=\"4\",LANGUAGE=\"cs\",DEFAULT=YES,URI=\"cs.m3u8\"\n\
             #EXT-X-STREAM-INF:BANDWIDTH=2000000\nv.m3u8\n",
        );
        assert_eq!(skupina_zoznamu(&h.vydania), Some("d"));
        assert_eq!(skupina_zoznamu(&h.vydania[..3]), Some("c"));
        assert_eq!(skupina_zoznamu(&h.vydania[..2]), None);
        assert_eq!(skupina_zoznamu(&[]), None);
    }

    /// H408: riadok `FILM_VARIANT` – len čísla a kodeky (text `CODECS` očistený a skrátený), varianty len
    /// s kľúčovými snímkami sa do počtu ani do poradia nerátajú.
    #[test]
    fn h408_riadok_variantu() {
        let h = hlavny(
            "#EXTM3U\n\
             #EXT-X-I-FRAME-STREAM-INF:BANDWIDTH=90000,RESOLUTION=1920x1080,CODECS=\"avc1.640028\",URI=\"i.m3u8\"\n\
             #EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=854x480,CODECS=\"avc1.4d401e,mp4a.40.2\"\n480.m3u8\n\
             #EXT-X-STREAM-INF:BANDWIDTH=6000999,RESOLUTION=1920x1080,CODECS=\"avc1.640028,mp4a.40.2\",AUDIO=\"a\"\n\
             1080.m3u8\n\
             #EXT-X-STREAM-INF:BANDWIDTH=2500000\nbez.m3u8\n\
             #EXT-X-STREAM-INF:BANDWIDTH=100,CODECS=\"x://meno:heslo@h/c?d=1 e,ec-3\"\nzle.m3u8\n",
        );
        let hranice = hls::HraniceFilmu { strop: (1920, 1080), ..Default::default() };
        let i = |a: &str| h.varianty.iter().position(|v| v.adresa.ends_with(a)).unwrap();
        assert_eq!(
            riadok_variantu(&h, i("1080.m3u8"), &hranice, hls::DovodVariantu::VHraniciach),
            "FILM_VARIANT variantov=4 vybraty=2 rozlisenie=1920x1080 tok_kbs=6000 kodeky=avc1.640028,mp4a.40.2 \
             strop=1920x1080 dovod=v_hraniciach zvuk_skupina=ano (H408)"
        );
        assert_eq!(
            riadok_variantu(&h, i("bez.m3u8"), &hranice, hls::DovodVariantu::NajnizsiTok),
            "FILM_VARIANT variantov=4 vybraty=3 rozlisenie=? tok_kbs=2500 kodeky=- strop=1920x1080 \
             dovod=najnizsi_tok zvuk_skupina=nie (H408)"
        );
        // text `CODECS` je zo siete: položka, ktorá nemá tvar kodeku, ide do záznamu ako „?“ – nič z nej
        let r = riadok_variantu(&h, i("zle.m3u8"), &hranice, hls::DovodVariantu::NadHranicou);
        assert!(r.contains(" kodeky=?,ec-3 strop="), "{r}");
        assert!(!r.contains("meno") && !r.contains("heslo") && !r.contains('@') && !r.contains('/'), "{r}");
        // dlhý text, dlhý kód a priveľa položiek
        let dlhe = "a".repeat(300);
        let h2 = hlavny(&format!(
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1,CODECS=\"{dlhe},tajne.1,hvc1.2.4.L150.B0,dvh1.08.06,a.b,opus,flac\"\n\
             v.m3u8\n"
        ));
        let r = riadok_variantu(&h2, 0, &hranice, hls::DovodVariantu::NajnizsiTok);
        assert!(r.contains(" kodeky=?,?,hvc1.2.4.L150.B0,dvh1.08.06 strop="), "{r}");
    }

    /// H408: zvuková stopa bez parametrov, na ktorú máme dekodér, žiada viac údajov pri otvorení; stopa
    /// s parametrami, obraz ani zvuk bez dekodéra (DTS) nie.
    #[test]
    fn h408_zvuk_bez_parametrov() {
        use orchidea_media::Kodek;
        let stopa = |kodek, parametre: bool| Stopa {
            zvuk: parametre.then_some(orchidea_media::ParametreZvuku {
                frekvencia: 48_000,
                kanalov: 2,
                rozlozenie: orchidea_media::zvuk::RozlozenieKanalov::STEREO,
                bitov: None,
            }),
            ..Stopa::nova(1, kodek, orchidea_jadro::Zlomok::novy(1, 90_000).unwrap())
        };
        assert!(zvuk_bez_parametrov(&[stopa(Kodek::H264, false), stopa(Kodek::Aac, false)]));
        assert!(zvuk_bez_parametrov(&[
            stopa(Kodek::Aac, true),
            stopa(Kodek::MpegAudio { vrstva: 0 }, false)
        ]));
        assert!(!zvuk_bez_parametrov(&[stopa(Kodek::H264, false), stopa(Kodek::Aac, true)]));
        assert!(!zvuk_bez_parametrov(&[stopa(Kodek::Dts, false)]));
        assert!(!zvuk_bez_parametrov(&[stopa(Kodek::H264, false)]));
        assert!(!zvuk_bez_parametrov(&[]));
    }
}

#[cfg(test)]
mod skusky_h129 {
    use super::*;

    fn znacka_v24(t: u64) -> Vec<u8> {
        let mut u = VLASTNIK_CASU.to_vec();
        u.push(0);
        u.extend_from_slice(&t.to_be_bytes());
        let n = u.len();
        let mut r = b"PRIV".to_vec();
        r.extend_from_slice(&[0, 0, (n >> 7) as u8 & 0x7F, n as u8 & 0x7F, 0, 0]);
        r.extend_from_slice(&u);
        let m = r.len();
        let mut z = b"ID3\x04\x00\x00".to_vec();
        z.extend_from_slice(&[0, 0, (m >> 7) as u8 & 0x7F, m as u8 & 0x7F]);
        z.extend_from_slice(&r);
        z
    }

    /// Segment podaný po kusoch `krok` B ako `podaj` (čítanie → `hlava_segmentu`) – čo ide do okna a čas.
    fn podaj_po_kusoch(seg: &[u8], krok: usize) -> (Vec<u8>, Option<u64>) {
        let mut p = Podavac::novy(1 << 20, 7, Opakovanie::z(&VolbyHls::default()));
        p.hlava = Some((7, Vec::new()));
        let mut von = Vec::new();
        let mut i = 0;
        loop {
            let n = krok.min(seg.len() - i);
            p.kus = seg[i..i + n].to_vec();
            p.kus_od = 0;
            i += n;
            if p.hlava.is_some() {
                p.hlava_segmentu(n == 0).unwrap();
            }
            von.extend_from_slice(&p.kus[p.kus_od..]);
            p.kus.clear();
            if n == 0 {
                break;
            }
        }
        assert!(p.hlava.is_none(), "hlava ostala po konci segmentu");
        (von, p.cas_id3(7))
    }

    /// H129: značka ID3 rozdelená na ľubovoľné kusy (1 B, cez hlavičku 10 B, cez hranicu značky, 64 KiB), skrátená
    /// značka na konci segmentu, segment MPEG-TS a „ID“ bez značky.
    #[test]
    fn h129_id3_na_hranici_kusov() {
        let t = (1u64 << 32) + 0x0ABC_DEF0;
        let z = znacka_v24(t);
        let mut seg = z.clone();
        seg.extend_from_slice(&[0xFF, 0xF1, 0x50, 0x80, 1, 2, 3, 4, 5]);
        for krok in [1usize, 2, 3, 9, 10, 11, z.len() - 1, z.len(), z.len() + 1, 64 << 10] {
            let (von, cas) = podaj_po_kusoch(&seg, krok);
            assert_eq!(von, &seg[z.len()..], "kus {krok}");
            assert_eq!(cas, Some(t), "kus {krok}");
        }
        // skrátená značka (segment skončil skôr) – bajty idú ďalej bez zmeny, čas nie
        for krok in [1usize, 5, 64 << 10] {
            let skratena = &z[..z.len() - 3];
            let (von, cas) = podaj_po_kusoch(skratena, krok);
            assert_eq!((von.as_slice(), cas), (skratena, None), "kus {krok}");
        }
        // MPEG-TS a „ID“ bez značky
        let ts = [0x47u8, 0x40, 0x00, 0x10, 0, 0, 0, 0, 0, 0, 0, 0];
        let id = b"IDX-nie-je-znacka".to_vec();
        for krok in [1usize, 2, 64 << 10] {
            assert_eq!(podaj_po_kusoch(&ts, krok), (ts.to_vec(), None));
            assert_eq!(podaj_po_kusoch(&id, krok), (id.clone(), None));
            // len 2 B „ID“ a koniec
            assert_eq!(podaj_po_kusoch(b"ID", krok), (b"ID".to_vec(), None));
        }
        // prázdny segment
        assert_eq!(podaj_po_kusoch(&[], 1), (Vec::new(), None));
    }

    /// H129: chybná veľkosť v hlavičke ID3 (bajt s horným bitom – nie synchsafe) – bajty idú ďalej, nič nepadne.
    #[test]
    fn h129_id3_zla_velkost() {
        let mut z = znacka_v24(5);
        z[6] = 0x80;
        let (von, cas) = podaj_po_kusoch(&z, 3);
        assert_eq!((von, cas), (z.clone(), None));
        // obrovská veľkosť rámca ID3v2.3 a rozšírená hlavička s 0xFFFFFFFF – žiadny pád ani pretečenie
        let mut v23 = b"ID3\x03\x00\x40\x00\x00\x00\x20".to_vec();
        v23.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
        v23.extend_from_slice(&[0u8; 28]);
        assert_eq!(cas_z_id3(&v23), None);
        let mut r23 = b"ID3\x03\x00\x00\x00\x00\x00\x20PRIV\xFF\xFF\xFF\xF0\x00\x00".to_vec();
        r23.extend_from_slice(&[0u8; 22]);
        assert_eq!(cas_z_id3(&r23), None);
    }

    /// H131 (nález H129 d6): krátka značka (4–5 B s verziou 3 alebo 4) – žiadny čas, žiadna panika.
    #[test]
    fn h131_cas_z_id3_kratky_vstup() {
        for z in [&b"ID3\x04"[..], b"ID3\x03\x00", b"ID3\x04\x00", b"ID3", b""] {
            assert_eq!(cas_z_id3(z), None, "{z:?}");
        }
    }

    /// H131 (nález H129 d3): chyba čítania – telo bez close_notify sa spozná (počíta sa pre riadok denníka).
    #[test]
    fn h131_chyba_bez_close_notify() {
        let e =
            std::io::Error::new(std::io::ErrorKind::UnexpectedEof, orchidea_siet::http::TeloBezCloseNotify);
        assert!(bez_close_notify(&chyba_io(e)));
        let e = std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "koniec");
        assert!(!bez_close_notify(&chyba_io(e)));
        assert!(!bez_close_notify(&Chyba::VstupVystup("HLS: segment (404)".into())));
    }

    /// H131 (nález H129 d4): nové vydanie zvuku bez času zo značky ID3 – pri inom číslovaní (`presne = false`)
    /// vždy nový posun na začiatok segmentu (aj keď doterajší sedí do 60 s); pri presnom len do `ZLADENIE_NS`.
    #[test]
    fn h131_zladenie_noveho_zvuku_bez_id3() {
        let s = 1_000_000_000i64;
        let r = 3600 * s;
        // 30 s po štarte stanice: nová čítačka od nuly, doterajší posun → 30 s pred začiatkom segmentu
        assert!(!ponechat_posun(Some(r - 30 * s), r, false), "iné číslovanie – nový posun");
        assert!(!ponechat_posun(Some(r - s / 2), r, false), "iné číslovanie – vždy nový posun");
        assert!(ponechat_posun(Some(r - s / 2), r, true));
        assert!(ponechat_posun(Some(r + s), r, true));
        assert!(!ponechat_posun(Some(r - 2 * s), r, true));
        assert!(!ponechat_posun(None, r, true));
        assert!(!ponechat_posun(Some(i64::MIN), i64::MAX, true), "bez pretečenia");
    }
}

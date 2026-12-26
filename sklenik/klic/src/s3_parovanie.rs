//! **H214 – párovanie verejných tematických zoznamov s knižnicou servera S3** (vlastník 11. 12. 08:28–09:03; zoznamy
//! [`orchidea_tv::s3::tematicke::VerejnyZoznam`] zabudované v systéme – [`crate::s3_tematicke`]). Každá krabička
//! spojí tituly verejných zoznamov so **svojou** knižnicou servera S3 a ľavé menu S3 ukáže len zoznamy, ktoré v nej
//! majú aspoň jeden titul.
//!
//! - **Ktoré zoznamy:** len zapnuté a neskryté s titulmi, ktorých obdobie **dnes** platí
//!   ([`orchidea_tv::s3::tematicke::v_obdobi`]) – mimo obdobia sa nič nepáruje (chladný systém).
//! - **Knižnica:** všetky filmy a seriály servera po stranách po [`STRANA`] (`GET /items?kind=…` – ako index Moje
//!   zoznamy), ku každej položke externé označenia zo súhrnu, ak ich server v zozname dáva
//!   (`lyra_s3::Klient::polozky_s_oznaceniami`).
//! - **Párovanie** (`Parovanie::najdi_v`): podľa **TMDB a druhu** (film a seriál majú v TMDB oddelené číslovanie),
//!   záloha **IMDb**, posledná záloha **názov a rok** (názov alebo pôvodný názov bez diakritiky, rok presne, inak ±1)
//!   – len keď sa označenia nevylučujú (iné TMDB = iný titul).
//! - **Označenia z detailu** (`GET /items/{id}` – **\[F denník 02\]** `tmdb_id`, `imdb_id`): keď ich súhrn nemá, krabička
//!   sa **postupne** pýta na detail položiek, ktoré môžu byť titulom zoznamu – najprv rovnaký názov, potom rovnaký druh
//!   a rok ±1 (iný jazyk názvov na inom serveri) – najviac [`NAJVIAC_DETAILOV_ZA_DEN`] za deň; odpovede sa pamätajú na
//!   karte (slot [`SLOT`]: id S3 → TMDB, IMDb) – ďalšie dni sa pýta len na nové položky.
//! - **Chladný systém:** jedna žiadosť najviac raz za [`TEMPO`] (H380: strany knižnice pri prvom párovaní
//!   [`TEMPO_PRVE`]); nehrá film; strany knižnice po [`POKOJ_KNIZNICE`] od posledného príkazu a klávesu (H380: prvé
//!   párovanie bez pokoja), detaily po [`crate::s3_verejne::POKOJ`] (ako výťah H212). **H379:** teplota párovanie
//!   zoznamov nebrzdí (len JSON zo siete; krabičku chráni tepelná poistka systému H357). Hotové párovanie → ďalšie
//!   najskôr o polnoci (jedno za deň) alebo pri iných zoznamoch v období.
//! - **Súkromie:** do denníka len počty – nikdy názvy titulov ani id; `Debug` bez obsahu.
//! - **H224 – označenia celej knižnice** (filter Krajina pôvodu v Náhodnom výbere – server S3 v zozname TMDB ani IMDb
//!   neposiela, krajinu zo zberača tak dostali len tituly s otvoreným detailom): po párovaní (aj bez zoznamov
//!   v období) sa tým istým tempom, v pokoji, bez filmu a pod stropom strážcu (H380 K5 – ostáva len tu) krabička
//!   pýta na detail **všetkých** filmov
//!   a seriálov knižnice bez známych označení – spolu s párovaním najviac [`NAJVIAC_DETAILOV_ZA_DEN`] za deň; pamäť
//!   je tá istá (slot [`SLOT`]), deň dokončenia riadok `hotovo=` (H252; denný limit `limit=`). Označenia (aj zapamätané) idú vláknu
//!   ([`PoKroku::oznacenia`]) – žiadosť krajín pôvodu zberaču (H217, `s3_krajiny`).
//! - **H237 (vlastník 12. 12.: „krajinu má zatiaľ 16 z 3199 titulov“; denník 02 X96 Max Plus):** po chybe siete sa
//!   párovanie ani doplnenie **nevzdáva na celý deň** – ďalší pokus o [`ODKLAD_PO_VYPADKU`] (najviac 6× za hodinu);
//!   teplotná brána vlákna je **strop strážcu** (65 °C na TV krabičke – len JSON zo siete, žiadne dekódovanie), nie
//!   cieľ (Domov na X96 má 56–63 °C, pod cieľom by sa nepýtalo nikdy) – od H379/H380 len pre doplnenie označení
//!   celej knižnice. **Server S3 označenia v zozname knižnice
//!   neposiela** a parameter polí zoznam nemá (`GET /items`: kind, q, genre, person, year, resolution, hdr, atmos,
//!   audio_lang, subtitle_lang, sort, order, limit, cursor – \[F kód S3, H172\]; denník 02 12. 12. 01:30:52:
//!   „položiek 10200, s označeniami v súhrne 0“) – ostáva detail (`GET /items/{id}`); keby ich novší server
//!   v súhrne poslal, detail sa pre takú položku nepýta (súhrn má prednosť).
//!
//! - **H380 – predbežný výsledok** (čierna skrinka kľúča u používateľa 23. 12.: zoznamy sa neukázali ani po 10 min):
//!   výsledok vznikal až po **všetkých** detailoch – server TMDB ani IMDb v zozname neposiela, čerstvý kľúč nemá
//!   pamäť označení a v režime používateľa nie je zberač, detailov je tak prakticky celá knižnica (~10 000 × 1/s
//!   v pokoji = hodiny). Teraz ide relácii **predbežný výsledok hneď po poslednej strane knižnice** (párovanie podľa
//!   názvu a roku, kde označenia ešte nie sú – `Parovanie::najdi_v`) a počas detailov **priebežný** po
//!   [`PRIEBEZNE_PO_ZHODACH`] nových zhodách; na kartu ide až konečný výsledok. Výsledok sa zostaví cez index
//!   knižnice (`IndexKniznice`) – jeden prechod knižnice, nie prechod pre každý titul. Slot na karte má riadok
//!   `server=` (odtlačok adresy servera – [`sklenik_korene::oznacenia_s3::kluc_servera`]); pamäť iného servera sa
//!   nepoužije ([`Parovanie::nacitaj_pre_server`]).
//!
//! - **H392 – názvy hneď, položky z označení** (vlastník 23. 12. 19:38–19:40 na X96 s obrazom pre používateľa H384:
//!   párovanie 7 s, verejné zoznamy až **1 min 45 s** po spárovaní – výsledok vznikal až po všetkých stranách
//!   knižnice): menu ukáže názvy zoznamov v období hneď (aj prázdne – [`Sparovane::hlada`]; relácia –
//!   `s3_tematicke`), prvý krok párovania (bez žiadosti na server) dá relácii **rýchly výsledok** z pamäte označení
//!   (S3 id ↔ TMDB/IMDb – karta, obraz pre používateľa, zberač; `IndexOznaceni`), počas strán knižnice priebežný
//!   (po novej pamäti označení a po [`PRIEBEZNE_PO_STRANACH`] stranách) a po celej knižnici ako doteraz (H380 –
//!   položka, ktorá v knižnici už nie je, vypadne; prázdny zoznam sa skryje). Zoznamy posledného výsledku po celej
//!   knižnici (karta, včera) rýchly výsledok nemení; na kartu ide len výsledok po celej knižnici.
//!
//! Táto časť je čistá (bez siete, karty a hodín) – vlákno S3 ju volá z `s3.rs` cez [`ZdrojKniznice`].

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use lyra_s3::{DruhPolozky, Oznacenia, SuhrnPolozky};
use orchidea_lokalizacia::kalendar::Den;
use orchidea_tv::s3::tematicke as tz;

pub use crate::s3_verejne::ChybaZdroja;

/// Najviac jedna žiadosť na server S3 za tento čas.
pub const TEMPO: Duration = Duration::from_secs(1);
/// Pokoj pred stranou knižnice – od posledného príkazu relácie aj klávesu ovládača (H380: nie pri prvom párovaní).
pub const POKOJ_KNIZNICE: Duration = Duration::from_secs(15);
/// **H380:** tempo prvého párovania (v ľavom menu ešte nie je ani jeden verejný zoznam) – knižnica ~10 000 titulov
/// (≈ 55 strán) za ~15 s namiesto ~1 min; len JSON zo siete.
pub const TEMPO_PRVE: Duration = Duration::from_millis(250);
/// **H380:** krabička ešte nie je spárovaná so serverom S3 – párovanie zoznamov sa pozrie znova o toľko (len pamäť
/// procesu, bez siete a bez chyby).
pub const NESPAROVANE_ZNOVA: Duration = Duration::from_secs(3);
/// **H380 (posudok B1):** S3 nie je nastavené alebo klient nejde (napr. adresa servera ešte neprišla od KLÍČA pri
/// prvom štarte) – znova o toľko (do H380 10 min); len karta, bez siete a bez riadku.
pub const BEZ_KLIENTA_ZNOVA: Duration = Duration::from_secs(10);
/// **H380 (posudok B4):** čas zo siete ešte nie je (prvé sekundy po štarte) – znova o toľko (do H380 10 min); len
/// hodiny procesu, bez siete.
pub const BEZ_CASU_ZNOVA: Duration = Duration::from_secs(10);
/// **H380 (posudok B2):** počas detailov sa výsledok pošle relácii znova po toľkých nových zhodách (detail priniesol
/// TMDB či IMDb titulu zoznamu) – tituly s iným názvom na serveri pribúdajú v menu priebežne, nie až po celej knižnici.
pub const PRIEBEZNE_PO_ZHODACH: usize = 20;
/// **H392 (vlastník 23. 12. 19:40 – „ak by náhodou používateľ zašiel skôr na ten zoznam, tak nech sa to priebežne
/// tam aktualizuje“):** kým sa niektorý zoznam ešte hľadá, rýchly výsledok (pamäť označení a doteraz načítané
/// strany knižnice) znova po toľkých stranách knižnice (~2000 položiek) – len keď sa zmenil.
pub const PRIEBEZNE_PO_STRANACH: usize = 10;
/// Strana knižnice.
pub const STRANA: u32 = 200;
/// **H248 (nález H243 S2):** najviac filmov knižnice – strop **zvlášť** pre filmy a pre seriály. Do H248 bol jeden
/// strop 10 000 pre filmy a seriály spolu: filmy ho naplnili (50 strán po 200) a zo seriálov sa načítala len prvá
/// strana (denník 02 12. 12.: „položiek 10200“) – seriály nad 200 a filmy nad 10 000 sa nikdy nepárovali ani
/// nedopĺňali (krajiny pôvodu).
pub const NAJVIAC_FILMOV: usize = 20_000;
/// **H248:** najviac seriálov knižnice (seriály sa načítajú celé až do tohto stropu).
pub const NAJVIAC_SERIALOV: usize = 20_000;
/// Najviac detailov (otázok na označenia) za deň. **H237:** 1500 → 12 000 – server S3 čísla TMDB a IMDb v zozname
/// neposiela (denník 02 12. 12.: knižnica 10 200 položiek, v súhrne 0 s označeniami), pri 1500 za deň by krajiny
/// pôvodu celej knižnice trvali 7 dní; tempo ostáva 1 žiadosť za sekundu len v pokoji (2 min bez klávesu), pod stropom
/// strážcu a bez filmu – celá knižnica za ~3 h nečinnosti, ďalšie dni len nové položky.
pub const NAJVIAC_DETAILOV_ZA_DEN: usize = 12_000;
/// **H460 (autor servera 26. 12.: z krabičky 18 528 požiadaviek na `/items` za 24 h):** v prevádzke sa na detaily
/// automaticky **nepýta vôbec** – párovanie len podľa názvu a roku a pamäte označení (karta, spoločná pamäť cez
/// zberač); detail ide na server len na akciu človeka. [`NAJVIAC_DETAILOV_ZA_DEN`] ostáva pre skúšky tempa.
pub const AUTOMATICKYCH_DETAILOV_ZA_DEN: usize = 0;
/// Odklad po prvej chybe servera (krátky výpadok – napr. jedna odpoveď po čase).
pub const ODKLAD_PO_CHYBE: Duration = Duration::from_secs(60);
/// **H237 (denník 02 X96 Max Plus 12. 12. 01:54 – „párovanie vzdané po 5 chybách servera (sieť nedostupná), znova
/// zajtra“):** po druhej a ďalšej chybe za sebou sa párovanie a dopĺňanie označení **nevzdáva na celý deň** – ďalší
/// pokus o 10 min, teda najviac 6 pokusov za hodinu (odklad servera `Retry-After` dlhší platí).
pub const ODKLAD_PO_VYPADKU: Duration = Duration::from_secs(600);
/// **H237:** pokusov za hodinu pri výpadku (riadok do denníka pri 1. a 2. chybe, potom raz za hodinu).
pub const POKUSOV_ZA_HODINU: u32 = 6;
/// Slot v pamäti S3 na karte: deň a kľúč posledného párovania, výsledok (id položiek) a pamäť označení.
pub const SLOT: &str = "verejne-parovanie";
/// **H248:** 1 MiB → 3 MiB (riadok pamäte ~64 B – 40 000 položiek ~2,6 MB; do H248 sa do slotu zmestilo ~16 000,
/// najstaršie sa orezali – H226).
pub const NAJVIAC_BAJTOV_SLOTU: usize = 3 << 20;
/// **H268 (vlastník 14. 12.: „všeobecné zoznamy sa načítavajú dlhšie ako Filmy a Seriály“, prvé otvorenie 6–7 s):**
/// súhrny titulov verejných zoznamov (názov, rok, plagát, popis) na karte – po reštarte procesu sa zoznam ukáže
/// hneď z karty, nie po jednom detaile zo servera (až [`crate::s3`] `NAJVIAC_DOPLNENYCH_SUHRNOV` žiadostí).
pub const SLOT_SUHRNOV: &str = "verejne-suhrny";
/// Najviac bajtov slotu súhrnov (stovky titulov s popisom deja ≈ stovky kB).
pub const NAJVIAC_BAJTOV_SUHRNOV: usize = 2 << 20;
/// Najviac položiek v pamäti označení. **H248:** 20 000 → 40 000 (filmy a seriály po 20 000 – inak by sa označenia
/// položiek nad 20 000 nikdy nezapamätali a detail by sa pýtal každý deň znova).
pub const NAJVIAC_V_PAMATI: usize = 40_000;
/// **H224:** pri doplnení označení celej knižnice sa pamäť zapíše na kartu po každých toľkých detailoch. **H237:**
/// 100 → 500 pri vyššom dennom limite (menej zápisov na kartu; reštart stratí najviac 500 detailov).
pub const ZAPIS_DOPLNENIA_PO: usize = 500;

/// Server S3 pre párovanie (v prevádzke `lyra_s3::Klient`; chyba = krátky druh bez adresy a odklad servera).
pub trait ZdrojKniznice {
    /// Strana knižnice (filter s druhom, limitom a kurzorom) a označenia položiek zo súhrnu (v poradí položiek).
    fn strana(
        &mut self,
        f: &lyra_s3::FilterPoloziek,
    ) -> Result<(lyra_s3::StranaPoloziek, Vec<Oznacenia>), ChybaZdroja>;
    /// Súhrn a označenia položky z detailu.
    fn detail(&mut self, id: &str) -> Result<(SuhrnPolozky, Oznacenia), ChybaZdroja>;
}

/// **Kľúč cieľov** – odtlačok (FNV-1a, 64 bitov) mien a titulov zoznamov na spárovanie: iné zoznamy v období či iný
/// obsah po aktualizácii = párovanie znova.
pub fn kluc_cielov(ciele: &[tz::VerejnyZoznam]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut pridaj = |t: &str| {
        for b in t.bytes().chain([0x1f]) {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for z in ciele {
        pridaj(&z.meno);
        for t in &z.tituly {
            pridaj(t.druh.text());
            pridaj(&t.tmdb.map_or(String::new(), |n| n.to_string()));
            pridaj(t.imdb.as_deref().unwrap_or(""));
            pridaj(&t.nazov);
            pridaj(&t.rok.map_or(String::new(), |r| r.to_string()));
        }
    }
    h
}

/// **Výsledok párovania:** pre každý zoznam (meno) id položiek knižnice v poradí zoznamu. `Debug` len počty.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Sparovane {
    /// deň párovania (dni od 1970)
    pub den: i64,
    /// [`kluc_cielov`] zoznamov, ktoré sa párovali
    pub kluc: u64,
    pub zoznamy: Vec<(String, Vec<String>)>,
    /// **H392:** zoznamy, ktoré sa **ešte hľadajú** – knižnica ešte nie je celá (rýchly výsledok z označení a priebežný
    /// počas strán knižnice – [`Parovanie::krok`]): v ľavom menu sú aj prázdne a ich mriežka ukáže „Načítavam…“.
    /// Prázdne = výsledok po celej knižnici (prázdny zoznam sa skryje). Na kartu sa taký výsledok nezapisuje.
    pub hlada: Vec<String>,
}

impl std::fmt::Debug for Sparovane {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Sparovane({})", self.popis())
    }
}

impl Sparovane {
    /// Počet titulov zoznamu `meno` v knižnici (`None` = zoznam sa nepároval).
    pub fn pocet(&self, meno: &str) -> Option<usize> {
        self.zoznamy.iter().find(|(m, _)| m == meno).map(|(_, v)| v.len())
    }

    /// Id položiek zoznamu `meno`.
    pub fn polozky(&self, meno: &str) -> Option<&[String]> {
        self.zoznamy.iter().find(|(m, _)| m == meno).map(|(_, v)| v.as_slice())
    }

    /// **H392:** zoznam `meno` sa ešte hľadá (knižnica ešte nie je celá – [`Self::hlada`]).
    pub fn hlada_sa(&self, meno: &str) -> bool {
        self.hlada.iter().any(|m| m == meno)
    }

    /// „zoznamov 2, v knižnici 14“ (H392: „…, hľadá sa 1“) – bez mien.
    pub fn popis(&self) -> String {
        format!(
            "zoznamov {}, v knižnici {}{}",
            self.zoznamy.len(),
            self.zoznamy.iter().map(|(_, v)| v.len()).sum::<usize>(),
            if self.hlada.is_empty() { String::new() } else { format!(", hľadá sa {}", self.hlada.len()) }
        )
    }
}

/// Záznam pamäte označení: označenia z detailu a deň otázky (dni od 1970).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Zapamatane {
    oznacenia: Oznacenia,
    den: i64,
}

/// Položka knižnice: súhrn, seriál?, označenia zo súhrnu a kľúče názvu.
#[derive(Clone)]
struct Polozka {
    suhrn: SuhrnPolozky,
    serial: bool,
    oznacenia: Oznacenia,
    kluce: Vec<String>,
}

/// Fáza párovania.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Faza {
    /// dnešné párovanie je hotové alebo ešte nezačalo
    Necinny,
    /// ďalší krok: strana knižnice (seriály?, kurzor)
    Kniznica(bool, Option<String>),
    /// ďalší krok: detail položky `rad[i]`
    Detaily(usize),
    /// **H224:** ďalší krok: detail položky `rad_doplnenia[i]` (označenia celej knižnice)
    Doplnenie(usize),
}

/// Čo vlákno urobí po kroku.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PoKroku {
    /// riadky do denníka (len počty)
    pub riadky: Vec<String>,
    /// nový výsledok pre reláciu
    pub vysledok: Option<Sparovane>,
    /// pamäť na kartu (text slotu)
    pub pamat: Option<String>,
    /// **H224:** známe označenia položiek knižnice (id, seriál?, označenia) – pre krajiny pôvodu zo zberača
    pub oznacenia: Vec<(String, bool, Oznacenia)>,
    /// **H380:** `vysledok` je predbežný či priebežný (detaily ešte bežia) – relácii áno, na kartu nie
    pub predbezny: bool,
}

/// **Stav párovania** vo vlákne S3 (pamäť procesu). `Debug` len počty.
pub struct Parovanie {
    faza: Faza,
    /// zoznamy na spárovanie (meno, tituly) a ich kľúč
    ciele: Vec<(String, Vec<tz::TitulVerejny>)>,
    kluc: u64,
    kniznica: Vec<Polozka>,
    /// položky knižnice na otázku o detail (indexy do `kniznica`)
    rad: Vec<usize>,
    /// **H224:** položky knižnice bez známych označení na doplnenie (indexy do `kniznica`)
    rad_doplnenia: Vec<usize>,
    /// **H224:** deň (dni od 1970), keď sa dokončilo doplnenie označení celej knižnice. **H252:** len naozaj
    /// dokončené (na karte riadok `hotovo=`); starý riadok `dopln=` sa nečíta – staršie verzie ho zapísali aj pri
    /// dennom limite 1500 a pri vzdaní po chybách siete (denník 02 X96 Max Plus 12. 12. 01:54 „párovanie vzdané …
    /// znova zajtra“) → po aktualizácii na 748545d o 15:22 sa celý deň na nič nepýtalo (0 žiadostí do 15:55).
    doplnene_den: Option<i64>,
    /// **H252:** deň, keď doplnenie zastavil denný limit [`NAJVIAC_DETAILOV_ZA_DEN`] (na karte `limit=`) – znova zajtra.
    limit_den: Option<i64>,
    pamat: HashMap<String, Zapamatane>,
    /// pamäť z karty už načítaná
    pub(crate) nacitane: bool,
    /// posledný výsledok (z karty alebo dnešný)
    vysledok: Option<Sparovane>,
    /// súhrny spárovaných položiek (na obrazovku – pamäť procesu; **H268** aj na karte, slot [`SLOT_SUHRNOV`])
    suhrny: HashMap<String, SuhrnPolozky>,
    /// **H268:** odtlačok súhrnov na karte (zapisuje sa len pri zmene)
    pub(crate) suhrny_na_karte: Option<u64>,
    detailov: usize,
    s_oznaceniami: usize,
    /// **H380:** nové zhody detailov s titulmi zoznamov od posledného (pred)výsledku
    nove_zhody: usize,
    chyb: u32,
    /// odklad po chybe – vlákno ho premení na čas
    pub(crate) odklad: Option<Duration>,
    /// **H252:** spoločná pamäť označení cez zberač (výsledky detailov ostatných krabičiek)
    pub(crate) zdielanie: Zdielanie,
    /// **H252:** rozdelenie práce – poradie doplnenia podľa odtlačku id s týmto semienkom (každá krabička iné poradie;
    /// 0 = poradie knižnice – skúšky)
    pub(crate) semienko: u64,
    /// **H380:** kľúč servera S3 (odtlačok adresy), ktorému patrí pamäť – riadok `server=` na karte
    pub(crate) server: Option<String>,
    /// **H392:** posledný výsledok po celej knižnici na začiatku tohto párovania (z karty, včerajší) – jeho zoznamy
    /// rýchly výsledok nemení (pri dennom párovaní obsah neskáče), hľadajú sa len ostatné; na kartu ide on, kým je
    /// výsledok len rýchly
    zaklad: Option<Sparovane>,
    /// **H392:** strán knižnice v tomto párovaní (rýchly výsledok po [`PRIEBEZNE_PO_STRANACH`])
    stran: usize,
    /// **H392:** pamäť označení sa počas párovania zmenila (obraz pre používateľa H384, zberač H252) – rýchly
    /// výsledok znova po najbližšej strane knižnice
    pamat_zmenena: bool,
    /// **H392:** čas od spárovania so serverom S3 (`true`) či od štartu vlákna S3 (`false`) do riadkov denníka
    /// s výsledkom – nastaví ho vlákno pred krokom (táto časť hodiny nemá)
    pub(crate) cas: Option<(Duration, bool)>,
    /// **H460:** najviac automatických detailov za deň (v prevádzke [`AUTOMATICKYCH_DETAILOV_ZA_DEN`] = 0)
    pub(crate) limit_detailov: usize,
}

/// **H252 – spoločná pamäť označení S3 cez zberač** ([`sklenik_korene::oznacenia_s3`]): výsledky vlastných detailov
/// na odoslanie, posun v spoločnom súbore a čas poslednej výmeny. Výmena s odstupom ([`ZDIELANIE_KAZDYCH`], pri
/// nových výsledkoch [`ZDIELANIE_PO_NOVYCH`] alebo dávke [`ZDIELANIE_DAVKA`]); súbor pre proces 1 je vždy najviac jeden.
#[derive(Default)]
pub struct Zdielanie {
    /// kľúč servera S3 (odtlačok adresy), ku ktorému patrí `od`
    pub kluc: Option<String>,
    pub od: u64,
    pub na_poslanie: Vec<sklenik_korene::oznacenia_s3::OznacenieS3>,
    pub posledna: Option<std::time::Instant>,
    /// posledná odpoveď bola plná (pokračovať hneď ďalšou výmenou)
    pub dalsia_hned: bool,
}

/// **H252:** výmena spoločnej pamäte bez nových výsledkov (ťahať výsledky ostatných krabičiek).
pub const ZDIELANIE_KAZDYCH: Duration = Duration::from_secs(10 * 60);
/// **H254:** doplnenie hotové a nič nečaká – výmena (ťahanie výsledkov iných krabičiek) len raz za toľko.
pub const ZDIELANIE_HOTOVE: Duration = Duration::from_secs(45 * 60);
/// **H252:** s novými výsledkami najskôr po tomto čase od poslednej výmeny…
pub const ZDIELANIE_PO_NOVYCH: Duration = Duration::from_secs(60);
/// **H252:** …alebo hneď pri toľkých nových výsledkoch.
pub const ZDIELANIE_DAVKA: usize = 200;

impl std::fmt::Debug for Parovanie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Parovanie({:?}, zoznamov {}, knižnica {}, v pamäti {}, rad {})",
            self.faza,
            self.ciele.len(),
            self.kniznica.len(),
            self.pamat.len(),
            self.rad.len()
        )
    }
}

impl Default for Parovanie {
    fn default() -> Self {
        Parovanie {
            faza: Faza::Necinny,
            ciele: Vec::new(),
            kluc: 0,
            kniznica: Vec::new(),
            rad: Vec::new(),
            rad_doplnenia: Vec::new(),
            doplnene_den: None,
            limit_den: None,
            pamat: HashMap::new(),
            nacitane: false,
            vysledok: None,
            suhrny: HashMap::new(),
            suhrny_na_karte: None,
            detailov: 0,
            s_oznaceniami: 0,
            nove_zhody: 0,
            chyb: 0,
            odklad: None,
            zdielanie: Zdielanie::default(),
            semienko: 0,
            server: None,
            zaklad: None,
            stran: 0,
            pamat_zmenena: false,
            cas: None,
            limit_detailov: if cfg!(test) { NAJVIAC_DETAILOV_ZA_DEN } else { AUTOMATICKYCH_DETAILOV_ZA_DEN },
        }
    }
}

/// Zhoda označení titulu a položky: `Some(true)` = spoločné označenie sa zhoduje, `Some(false)` = spoločné
/// označenie je iné (iný titul), `None` = spoločné označenie nie je.
fn zhoda_id(t: &tz::TitulVerejny, o: &Oznacenia) -> Option<bool> {
    if let (Some(a), Some(b)) = (t.tmdb, o.tmdb) {
        return Some(a == b);
    }
    if let (Some(a), Some(b)) = (t.imdb.as_deref(), o.imdb.as_deref()) {
        return Some(a == b);
    }
    None
}

/// Rok titulu a položky je zlučiteľný: oba známe ±1 (databázy sa v roku niekedy líšia), inak áno.
fn rok_sedi(a: Option<u32>, b: Option<u32>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.abs_diff(b) <= 1,
        _ => true,
    }
}

impl Parovanie {
    /// Pamäť z karty (text slotu; `None` = nič alebo sa nedá čítať): výsledok posledného párovania a pamäť označení.
    pub fn nacitaj(&mut self, text: Option<&str>) {
        if let Some(t) = text {
            let (v, p) = pamat_z_textu(t);
            if self.vysledok.is_none() {
                self.vysledok = v;
            }
            self.pamat = p;
            // H392: nová pamäť označení počas párovania (obraz pre používateľa H384) – rýchly výsledok znova
            self.pamat_zmenena |= self.bezi();
            if self.doplnene_den.is_none() {
                self.doplnene_den = den_riadku(t, "hotovo=");
            }
            if self.limit_den.is_none() {
                self.limit_den = den_riadku(t, "limit=");
            }
            // H252: posun v spoločnej pamäti označení (`zdiel=<kľúč>:<od>`)
            if self.zdielanie.kluc.is_none()
                && let Some((k, od)) =
                    t.lines().find_map(|r| r.strip_prefix("zdiel=")).and_then(|z| z.split_once(':'))
                && sklenik_korene::oznacenia_s3::platny_kluc(k)
            {
                self.zdielanie.kluc = Some(k.to_string());
                self.zdielanie.od = od.trim().parse().unwrap_or(0);
            }
        }
        self.nacitane = true;
    }

    /// **H380 (kontrola – [F] sloty `verejne-parovanie` a `verejne-suhrny` sa pri zmene servera z karty nemažú):**
    /// pamäť z karty len keď patrí serveru `server` (riadok `server=`; slot staršej verzie bez neho sa použije ako
    /// doteraz, bez známeho servera tiež). `true` = pamäť je z iného servera – nepoužila sa.
    pub fn nacitaj_pre_server(&mut self, text: Option<&str>, server: Option<&str>) -> bool {
        let na_karte = text.and_then(|t| riadok_slotu(t, "server="));
        let iny = matches!((na_karte, server), (Some(a), Some(b)) if a != b);
        self.nacitaj(if iny { None } else { text });
        if self.server.is_none() {
            self.server = server.map(str::to_string);
        }
        iny
    }

    /// **H380:** fáza doplnenia označení celej knižnice (H224) – len ona ostáva pod teplotnou bránou vlákna.
    pub fn pri_doplneni(&self) -> bool {
        matches!(self.faza, Faza::Doplnenie(_))
    }

    /// Skúšky: fáza doplnenia označení (teplotná brána vlákna).
    #[cfg(test)]
    pub(crate) fn skusobne_doplnenie(&mut self) {
        self.faza = Faza::Doplnenie(0);
    }

    /// Posledný výsledok (z karty alebo dnešný).
    pub fn vysledok(&self) -> Option<&Sparovane> {
        self.vysledok.as_ref()
    }

    /// Súhrn spárovanej položky (z dnešnej knižnice alebo detailu).
    pub fn suhrn(&self, id: &str) -> Option<&SuhrnPolozky> {
        self.suhrny.get(id)
    }

    /// Súhrn položky dodatočne (detail na žiadosť obrazovky).
    pub fn pridaj_suhrn(&mut self, s: SuhrnPolozky) {
        self.suhrny.insert(s.id.clone(), s);
    }

    /// **H268:** súhrny titulov posledného výsledku (každá položka raz, v poradí zoznamov) – na kartu.
    pub fn suhrny_vysledku(&self) -> Vec<SuhrnPolozky> {
        let mut videne = HashSet::new();
        self.vysledok
            .iter()
            .flat_map(|v| v.zoznamy.iter().flat_map(|(_, ids)| ids.iter()))
            .filter(|id| videne.insert(id.as_str()))
            .filter_map(|id| self.suhrny.get(id).cloned())
            .collect()
    }

    /// Bežiace párovanie (nie je hotové)?
    pub fn bezi(&self) -> bool {
        self.faza != Faza::Necinny
    }

    /// **H392:** v ľavom menu sa niečo **hľadá** – výsledok po celej knižnici ešte nie je (ani z karty), je len rýchly
    /// (zoznamy z označení či z časti knižnice), alebo v ňom chýba niektorý zoznam z `ciele` (nové obdobie, nová
    /// verzia zoznamov). Vlákno vtedy páruje tempom prvého párovania a bez čakania na pokoj ovládača (H380) a Hýfa
    /// s filmom počká (H338). Do H392 len „výsledok ešte nie je“.
    pub fn hlada_sa(&self, ciele: &[tz::VerejnyZoznam]) -> bool {
        match &self.vysledok {
            None => true,
            Some(v) => !v.hlada.is_empty() || ciele.iter().any(|z| v.pocet(&z.meno).is_none()),
        }
    }

    /// Fáza detailov (vlákno čaká na dlhší pokoj)? **H224:** aj doplnenie označení celej knižnice.
    pub fn pri_detailoch(&self) -> bool {
        matches!(self.faza, Faza::Detaily(_) | Faza::Doplnenie(_))
    }

    /// Treba dnes (`dnes`) párovať zoznamy s kľúčom `kluc`? Bežiace párovanie, alebo dnešné s týmito zoznamami
    /// ešte nebolo. **H224:** alebo dnes ešte nebolo doplnenie označení celej knižnice.
    pub fn treba(&self, dnes: Den, kluc: u64) -> bool {
        self.bezi()
            || self.treba_doplnit(dnes)
            || self.vysledok.as_ref().is_none_or(|v| v.den != dnes.dni() || v.kluc != kluc)
    }

    /// **H224:** dnes ešte nebolo doplnenie označení celej knižnice.
    pub fn treba_doplnit(&self, dnes: Den) -> bool {
        self.doplnene_den != Some(dnes.dni()) && self.limit_den != Some(dnes.dni())
    }

    /// **H224:** beží doplnenie označení celej knižnice (strany knižnice alebo detaily)?
    pub fn doplna(&self) -> bool {
        self.bezi()
    }

    /// **H224:** zapamätané označenia všetkých položiek (id → označenia) – pre krajiny pôvodu.
    pub fn zapamatane(&self) -> impl Iterator<Item = (&String, &Oznacenia)> {
        self.pamat.iter().map(|(id, z)| (id, &z.oznacenia))
    }

    /// **H380 (posudok B1/N2):** krabička sa práve spárovala so serverom S3 – chyby a odklad z času pred spárovaním
    /// preč (ďalší krok hneď; prvá chyba potom znova len minútový odklad, nie 10 min).
    pub fn znova_hned(&mut self) {
        self.chyb = 0;
        self.odklad = None;
    }

    /// Iný server alebo odhlásenie – výsledok aj pamäť označení preč (id patria starému serveru).
    pub fn zabudni(&mut self) {
        let nacitane = self.nacitane;
        *self = Parovanie::default();
        self.nacitane = nacitane;
    }

    /// **Jeden krok** (najviac jedna žiadosť na server). `ciele` = zoznamy na spárovanie (v období), `dnes` = miestny
    /// deň. Vlákno pred krokom overí pokoj a tempo; po kroku pošle výsledok relácii a pamäť na kartu.
    pub fn krok(&mut self, zdroj: &mut dyn ZdrojKniznice, ciele: &[tz::VerejnyZoznam], dnes: Den) -> PoKroku {
        let mut po = PoKroku::default();
        self.odklad = None;
        let kluc = kluc_cielov(ciele);
        if self.faza == Faza::Necinny {
            if !self.treba(dnes, kluc) {
                return po;
            }
            self.zacni(ciele, kluc);
            // H226: limit za deň aj po reštarte procesu – detaily, na ktoré sa krabička dnes už pýtala (pamäť z karty)
            self.detailov = self.pamat.values().filter(|z| z.den == dnes.dni()).count();
            po.riadky.push(format!(
                "S3: verejné zoznamy – párovanie s knižnicou začína: zoznamov {}, titulov {}, v pamäti označení {}",
                self.ciele.len(),
                self.ciele.iter().map(|(_, t)| t.len()).sum::<usize>(),
                self.pamat.len()
            ));
            // H392 (vlastník 23. 12. 19:40): položky zoznamov, ktoré sa hľadajú, hneď z pamäte označení – tento krok
            // bez žiadosti na server (strany knižnice od ďalšieho kroku)
            if self.rychly_vysledok(dnes, &mut po, true) {
                return po;
            }
        }
        let r = match self.faza.clone() {
            Faza::Necinny => Ok(()),
            Faza::Kniznica(serial, kurzor) => {
                let f = lyra_s3::FilterPoloziek {
                    druh: Some(if serial { "series" } else { "movie" }.into()),
                    limit: Some(STRANA),
                    kurzor,
                    ..Default::default()
                };
                let mut kniznica_hotova = false;
                let r = zdroj.strana(&f).map(|(s, o)| {
                    for (p, o) in s
                        .polozky
                        .into_iter()
                        .zip(o.into_iter().chain(std::iter::repeat_with(Default::default)))
                    {
                        self.pridaj(p, o);
                    }
                    // H248: strop zvlášť pre filmy a pre seriály (do H248 spolu – seriály len prvá strana)
                    let (pocet, strop) = self.pocet_druhu(serial);
                    self.faza = match s.dalsi_kurzor {
                        Some(k) if pocet < strop => Faza::Kniznica(serial, Some(k)),
                        _ if !serial => Faza::Kniznica(true, None),
                        _ => {
                            self.rad = self.rad_detailov();
                            // H224: známe označenia knižnice (zo súhrnu aj zapamätané) – krajiny pôvodu zo zberača
                            po.oznacenia = self
                                .kniznica
                                .iter()
                                .filter_map(|p| Some((p.suhrn.id.clone(), p.serial, self.zname(p)?)))
                                .filter(|(_, _, o)| !o.ziadne())
                                .collect();
                            let (filmov, strop_filmov) = self.pocet_druhu(false);
                            let (serialov, strop_serialov) = self.pocet_druhu(true);
                            let strop = |n: usize, s: usize| if n >= s { " – strop" } else { "" };
                            po.riadky.push(format!(
                                "S3: verejné zoznamy – knižnica: položiek {} (filmov {filmov}{}, seriálov \
                                 {serialov}{}), s označeniami v súhrne {}, detailov na otázku {}",
                                self.kniznica.len(),
                                strop(filmov, strop_filmov),
                                strop(serialov, strop_serialov),
                                self.s_oznaceniami,
                                self.rad.len()
                            ));
                            kniznica_hotova = true;
                            Faza::Detaily(0)
                        }
                    };
                });
                // H380: knižnica je celá – výsledok relácii hneď (podľa názvu a roku, kde označenia ešte nie sú);
                // bez detailov na otázku rovno konečný
                self.stran += usize::from(r.is_ok());
                if kniznica_hotova {
                    if self.rad.is_empty() {
                        self.dokonci(dnes, 0, &mut po);
                    } else {
                        self.predbezny(dnes, &mut po, true);
                    }
                } else if r.is_ok()
                    && (self.pamat_zmenena || self.stran.is_multiple_of(PRIEBEZNE_PO_STRANACH))
                {
                    // H392: kým sa zoznam hľadá, priebežne aj počas strán knižnice (a hneď po novej pamäti označení)
                    self.rychly_vysledok(dnes, &mut po, false);
                }
                r
            }
            Faza::Detaily(j) => match self.rad.get(j).copied() {
                Some(i) if self.detailov < self.limit_detailov => {
                    let id = self.kniznica[i].suhrn.id.clone();
                    match zdroj.detail(&id) {
                        Ok((_, o)) => {
                            self.detailov += 1;
                            let zhoda = self.zhoda_s_cielmi(self.kniznica[i].serial, &o);
                            self.zapamataj(i, id, o, dnes, &mut po);
                            self.faza = Faza::Detaily(j + 1);
                            // H380: priebežný výsledok po PRIEBEZNE_PO_ZHODACH nových zhodách (nie po každej)
                            self.nove_zhody += usize::from(zhoda);
                            if self.nove_zhody >= PRIEBEZNE_PO_ZHODACH {
                                self.predbezny(dnes, &mut po, false);
                            }
                            Ok(())
                        }
                        // položka medzičasom zo servera zmizla – ďalšia
                        Err(e) if e.druh == "nenájdené" => {
                            self.faza = Faza::Detaily(j + 1);
                            Ok(())
                        }
                        // H237: párovanie sa už nevzdáva – stále chybná položka (osamotená chyba) sa preskočí ako pri
                        // doplnení (H226), inak by zastavila párovanie natrvalo; pri výpadku siete ostáva
                        Err(e) => {
                            if self.chyb == 0 {
                                self.faza = Faza::Detaily(j + 1);
                            }
                            Err(e)
                        }
                    }
                }
                ostava => {
                    let zvysok = if ostava.is_some() { self.rad.len() - j } else { 0 };
                    self.dokonci(dnes, zvysok, &mut po);
                    Ok(())
                }
            },
            // H224: označenia celej knižnice – detail ďalšej položky bez nich
            // H252: položky, ktoré medzitým priniesla spoločná pamäť (iná krabička sa už spýtala), sa preskočia bez
            // žiadosti
            Faza::Doplnenie(j0) => {
                let mut j = j0;
                while self
                    .rad_doplnenia
                    .get(j)
                    .is_some_and(|&i| self.pamat.contains_key(&self.kniznica[i].suhrn.id))
                {
                    j += 1;
                }
                self.faza = Faza::Doplnenie(j);
                match self.rad_doplnenia.get(j).copied() {
                    Some(i) if self.detailov < self.limit_detailov => {
                        let id = self.kniznica[i].suhrn.id.clone();
                        match zdroj.detail(&id) {
                            Ok((_, o)) => {
                                self.detailov += 1;
                                self.zapamataj(i, id, o, dnes, &mut po);
                                self.faza = Faza::Doplnenie(j + 1);
                                // priebežne na kartu (reštart uprostred neprepíše, čo sa už zistilo)
                                if (j + 1) % ZAPIS_DOPLNENIA_PO == 0 {
                                    po.pamat = Some(self.pamat_na_text());
                                }
                                Ok(())
                            }
                            Err(e) if e.druh == "nenájdené" => {
                                self.faza = Faza::Doplnenie(j + 1);
                                Ok(())
                            }
                            // H226: chyba – položku preskočiť (zajtra znova), inak by jedna stále chybná položka zastavila
                            // doplnenie každý deň na tom istom mieste. H237: len prvá chyba za sebou (osamotená chyba =
                            // chyba položky); pri výpadku siete sa ďalšie položky nepreskakujú (pokus o 10 min tou istou)
                            Err(e) => {
                                if self.chyb == 0 {
                                    self.faza = Faza::Doplnenie(j + 1);
                                }
                                Err(e)
                            }
                        }
                    }
                    ostava => {
                        let zvysok = if ostava.is_some() { self.rad_doplnenia.len() - j } else { 0 };
                        self.dokonci_doplnenie(dnes, zvysok, &mut po);
                        Ok(())
                    }
                }
            }
        };
        match r {
            Ok(()) => self.chyb = 0,
            // H237: nevzdáva sa – po prvej chybe o minútu, po ďalších za sebou o 10 min (najviac 6× za hodinu);
            // fáza ostáva (strana knižnice či detail sa skúsi znova), denný limit detailov platí ďalej
            Err(e) => {
                self.chyb = self.chyb.saturating_add(1);
                let zaklad = if self.chyb == 1 { ODKLAD_PO_CHYBE } else { ODKLAD_PO_VYPADKU };
                let d = zaklad.max(e.opakovat_po.unwrap_or_default());
                self.odklad = Some(d);
                if self.chyb <= 2 || (self.chyb - 2).is_multiple_of(POKUSOV_ZA_HODINU) {
                    po.riadky.push(format!(
                        "S3: verejné zoznamy – párovanie: chyba servera ({}), chýb za sebou {}, ďalší pokus o {} s",
                        e.druh,
                        self.chyb,
                        d.as_secs()
                    ));
                }
            }
        }
        po
    }

    /// **H248:** načítaných položiek druhu (seriály / filmy) a jeho strop.
    fn pocet_druhu(&self, serial: bool) -> (usize, usize) {
        let n = self.kniznica.iter().filter(|p| p.serial == serial).count();
        (n, if serial { NAJVIAC_SERIALOV } else { NAJVIAC_FILMOV })
    }

    fn zacni(&mut self, ciele: &[tz::VerejnyZoznam], kluc: u64) {
        self.faza = Faza::Kniznica(false, None);
        // H392: zoznamy posledného výsledku po celej knižnici ostanú, kým nie je nová celá knižnica
        self.zaklad = self.vysledok.clone().filter(|v| v.hlada.is_empty());
        self.stran = 0;
        self.pamat_zmenena = false;
        self.ciele = ciele.iter().map(|z| (z.meno.clone(), z.tituly.clone())).collect();
        self.kluc = kluc;
        // H251: aj kapacita preč (pri 40 000 položkách desiatky MB, `clear` by ju držal)
        self.kniznica = Vec::new();
        self.rad.clear();
        self.rad_doplnenia.clear();
        self.detailov = 0;
        self.s_oznaceniami = 0;
        self.nove_zhody = 0;
        self.chyb = 0;
    }

    fn pridaj(&mut self, p: SuhrnPolozky, o: Oznacenia) {
        let serial = match p.druh {
            DruhPolozky::Film => false,
            DruhPolozky::Serial => true,
            _ => return,
        };
        // strany sa môžu prekryť – tá istá položka raz
        if self.kniznica.iter().rev().take(2 * STRANA as usize).any(|x| x.suhrn.id == p.id) {
            return;
        }
        let mut kluce = vec![crate::s3::kluc_nazvu(&p.nazov)];
        if let Some(k) = p.povodny_nazov.as_deref().map(crate::s3::kluc_nazvu)
            && !kluce.contains(&k)
        {
            kluce.push(k);
        }
        kluce.retain(|k| !k.is_empty());
        self.s_oznaceniami += usize::from(!o.ziadne());
        self.kniznica.push(Polozka { suhrn: p, serial, oznacenia: o, kluce });
    }

    /// Známe označenia položky: zo súhrnu doplnené z pamäte detailov; `None` = nevedno (súhrn bez nich a detail ešte
    /// nebol).
    fn zname(&self, p: &Polozka) -> Option<Oznacenia> {
        let mut o = p.oznacenia.clone();
        match self.pamat.get(&p.suhrn.id) {
            Some(z) => {
                o.doplni(z.oznacenia.clone());
                Some(o)
            }
            None if !o.ziadne() => Some(o),
            None => None,
        }
    }

    /// Položky s rovnakým druhom a kľúčom názvu titulu a zlučiteľným rokom – najprv rok presne. **H380:** v prevádzke
    /// `podla_nazvu_v` (index); táto podoba ostáva ako vzor pre skúšku zhody.
    #[cfg(test)]
    fn podla_nazvu(&self, t: &tz::TitulVerejny) -> Vec<usize> {
        let serial = t.druh == tz::DruhTitulu::Serial;
        let k = crate::s3::kluc_nazvu(&t.nazov);
        if k.is_empty() {
            return Vec::new();
        }
        let mut v: Vec<usize> = (0..self.kniznica.len())
            .filter(|&i| {
                let p = &self.kniznica[i];
                p.serial == serial && p.kluce.contains(&k) && rok_sedi(t.rok, p.suhrn.rok)
            })
            .collect();
        v.sort_by_key(|&i| u8::from(self.kniznica[i].suhrn.rok != t.rok));
        v
    }

    /// **Položka knižnice pre titul** (index): TMDB a druh, potom IMDb, nakoniec názov a rok (ak sa označenia
    /// nevylučujú). **H380:** v prevádzke `najdi_v` (index); táto podoba ostáva ako vzor pre skúšku zhody.
    #[cfg(test)]
    fn najdi(&self, t: &tz::TitulVerejny) -> Option<usize> {
        let serial = t.druh == tz::DruhTitulu::Serial;
        if t.tmdb.is_some() || t.imdb.is_some() {
            let podla = |tmdb: bool| {
                (0..self.kniznica.len()).find(|&i| {
                    let p = &self.kniznica[i];
                    p.serial == serial
                        && self.zname(p).is_some_and(|o| {
                            if tmdb {
                                t.tmdb.is_some() && o.tmdb == t.tmdb
                            } else {
                                t.imdb.is_some() && o.imdb == t.imdb
                            }
                        })
                })
            };
            if let Some(i) = podla(true).or_else(|| podla(false)) {
                return Some(i);
            }
        }
        self.podla_nazvu(t)
            .into_iter()
            .find(|&i| self.zname(&self.kniznica[i]).is_none_or(|o| zhoda_id(t, &o) != Some(false)))
    }

    /// **H380:** položka knižnice pre titul cez index knižnice: TMDB a druh, potom IMDb, nakoniec názov a rok (ak sa
    /// označenia nevylučujú) – rovnaký výsledok ako prechod celej knižnice pred H380 (skúška `h380_index_ako_najdi`).
    fn najdi_v(&self, t: &tz::TitulVerejny, ix: &IndexKniznice) -> Option<usize> {
        self.podla_oznaceni_v(t, ix).or_else(|| self.podla_nazvu_bez_rozporu_v(t, ix))
    }

    /// **H392:** položka knižnice pre titul len podľa označení – TMDB a druh, potom IMDb a druh (index).
    fn podla_oznaceni_v(&self, t: &tz::TitulVerejny, ix: &IndexKniznice) -> Option<usize> {
        let serial = t.druh == tz::DruhTitulu::Serial;
        let podla_tmdb = t.tmdb.and_then(|n| ix.tmdb.get(&(serial, n)).copied());
        podla_tmdb.or_else(|| t.imdb.as_ref().and_then(|m| ix.imdb.get(&(serial, m.clone())).copied()))
    }

    /// **H392:** položka knižnice pre titul podľa názvu a roku, ak sa jej známe označenia s titulom nevylučujú.
    fn podla_nazvu_bez_rozporu_v(&self, t: &tz::TitulVerejny, ix: &IndexKniznice) -> Option<usize> {
        self.podla_nazvu_v(t, ix)
            .into_iter()
            .find(|&i| ix.zname[i].as_ref().is_none_or(|o| zhoda_id(t, o) != Some(false)))
    }

    /// **H380:** položky s rovnakým druhom a kľúčom názvu titulu a zlučiteľným rokom – najprv rok presne (index).
    fn podla_nazvu_v(&self, t: &tz::TitulVerejny, ix: &IndexKniznice) -> Vec<usize> {
        let serial = t.druh == tz::DruhTitulu::Serial;
        let k = crate::s3::kluc_nazvu(&t.nazov);
        if k.is_empty() {
            return Vec::new();
        }
        let mut v: Vec<usize> = ix
            .nazvy
            .get(&(serial, k))
            .into_iter()
            .flatten()
            .copied()
            .filter(|&i| rok_sedi(t.rok, self.kniznica[i].suhrn.rok))
            .collect();
        v.sort_by_key(|&i| u8::from(self.kniznica[i].suhrn.rok != t.rok));
        v
    }

    /// **H380:** detail položky (seriál?, označenia) patrí titulu niektorého zoznamu (TMDB či IMDb a druh)?
    fn zhoda_s_cielmi(&self, serial: bool, o: &Oznacenia) -> bool {
        !o.ziadne()
            && self.ciele.iter().flat_map(|(_, t)| t).any(|t| {
                (t.druh == tz::DruhTitulu::Serial) == serial
                    && ((t.tmdb.is_some() && t.tmdb == o.tmdb) || (t.imdb.is_some() && t.imdb == o.imdb))
            })
    }

    /// **Výsledok teraz** (z knižnice a známych označení): každý zoznam – id v poradí titulov, každá položka raz;
    /// súhrny spárovaných položiek a počty (titulov, podľa TMDB či IMDb, podľa názvu a roku). H380: cez index.
    fn zostav(&self, dnes: Den) -> (Sparovane, HashMap<String, SuhrnPolozky>, (usize, usize, usize)) {
        let ix = IndexKniznice::novy(self);
        let mut v = Sparovane { den: dnes.dni(), kluc: self.kluc, zoznamy: Vec::new(), hlada: Vec::new() };
        let (mut tmdb, mut nazov, mut titulov) = (0, 0, 0);
        let mut suhrny = HashMap::new();
        for (meno, tituly) in &self.ciele {
            let mut ids: Vec<String> = Vec::new();
            for t in tituly {
                titulov += 1;
                let Some(i) = self.najdi_v(t, &ix) else { continue };
                let p = &self.kniznica[i];
                match ix.zname[i].as_ref().and_then(|o| zhoda_id(t, o)) {
                    Some(true) => tmdb += 1,
                    _ => nazov += 1,
                }
                if !ids.contains(&p.suhrn.id) {
                    ids.push(p.suhrn.id.clone());
                    suhrny.insert(p.suhrn.id.clone(), p.suhrn.clone());
                }
            }
            v.zoznamy.push((meno.clone(), ids));
        }
        (v, suhrny, (titulov, tmdb, nazov))
    }

    /// **H392 – rýchly výsledok** bez čakania na celú knižnicu: zoznamy zo [`Self::zaklad`] ostávajú, ako sú; ostatné
    /// sa **hľadajú** – každý titul: položka načítanej časti knižnice podľa TMDB či IMDb a druhu, inak položka
    /// z pamäte označení ([`IndexOznaceni`] – ešte nenačítaná; overí ju až celá knižnica, zmazaná z knižnice potom
    /// vypadne), inak podľa názvu a roku v načítanej časti knižnice. `None` = nič sa nehľadá. Vráti aj súhrny
    /// položiek z knižnice a koľko položiek je z pamäte označení.
    fn rychly(&self, dnes: Den) -> Option<(Sparovane, Vec<SuhrnPolozky>, usize)> {
        let zaklad = self.zaklad.as_ref();
        if !self.ciele.iter().any(|(m, _)| zaklad.is_none_or(|z| z.pocet(m).is_none())) {
            return None;
        }
        let ix = IndexKniznice::novy(self);
        let v_kniznici: HashSet<&str> = self.kniznica.iter().map(|p| p.suhrn.id.as_str()).collect();
        let io = IndexOznaceni::novy(&self.pamat, &v_kniznici);
        let mut v = Sparovane { den: dnes.dni(), kluc: self.kluc, ..Default::default() };
        let (mut suhrny, mut z_oznaceni) = (Vec::new(), 0);
        for (meno, tituly) in &self.ciele {
            if let Some(ids) = zaklad.and_then(|z| z.polozky(meno)) {
                v.zoznamy.push((meno.clone(), ids.to_vec()));
                continue;
            }
            v.hlada.push(meno.clone());
            let mut ids: Vec<String> = Vec::new();
            for t in tituly {
                let (id, polozka) = if let Some(i) = self.podla_oznaceni_v(t, &ix) {
                    (self.kniznica[i].suhrn.id.clone(), Some(i))
                } else if let Some(id) = io.najdi(t, &self.suhrny) {
                    (id.to_string(), None)
                } else if let Some(i) = self.podla_nazvu_bez_rozporu_v(t, &ix) {
                    (self.kniznica[i].suhrn.id.clone(), Some(i))
                } else {
                    continue;
                };
                if ids.contains(&id) {
                    continue;
                }
                match polozka {
                    Some(i) => suhrny.push(self.kniznica[i].suhrn.clone()),
                    None => z_oznaceni += 1,
                }
                ids.push(id);
            }
            v.zoznamy.push((meno.clone(), ids));
        }
        Some((v, suhrny, z_oznaceni))
    }

    /// **H392 (vlastník 23. 12. 19:40: „Názvy zoznamov nech ukáže hneď a potom tam priradí jednotlivé položky“):**
    /// rýchly výsledok ([`Self::rychly`]) relácii – `zaciatok` = hneď po začiatku párovania (riadok do denníka vždy,
    /// aj bez položiek), inak priebežne počas strán knižnice. Pošle sa len zmenený a len keď niečo ukáže (prázdne
    /// hľadané zoznamy ukáže menu aj bez neho); na kartu nie. `true` = poslaný. Do denníka len počty.
    fn rychly_vysledok(&mut self, dnes: Den, po: &mut PoKroku, zaciatok: bool) -> bool {
        self.pamat_zmenena = false;
        let Some((v, suhrny, z_oznaceni)) = self.rychly(dnes) else { return false };
        let poloziek: usize = v.zoznamy.iter().filter(|(m, _)| v.hlada_sa(m)).map(|(_, ids)| ids.len()).sum();
        if zaciatok {
            po.riadky.push(format!(
                "S3: verejné zoznamy – názvy {} hneď (hľadá sa {}); z označení {z_oznaceni} položiek{}",
                v.zoznamy.len(),
                v.hlada.len(),
                self.text_casu()
            ));
        }
        let uz_rychly = self.vysledok.as_ref().is_some_and(|x| !x.hlada.is_empty());
        if (poloziek == 0 && !uz_rychly) || self.vysledok.as_ref() == Some(&v) {
            return false;
        }
        if !zaciatok {
            po.riadky.push(format!(
                "S3: verejné zoznamy – priebežne počas knižnice: položiek {poloziek} (z označení {z_oznaceni}), strán \
                 {}{}",
                self.stran,
                self.text_casu()
            ));
        }
        for s in suhrny {
            self.suhrny.insert(s.id.clone(), s);
        }
        self.vysledok = Some(v.clone());
        po.vysledok = Some(v);
        po.predbezny = true;
        true
    }

    /// **H392:** „ za 812 ms od spárovania“ – čas od vlákna ([`Self::cas`]); bez neho nič.
    fn text_casu(&self) -> String {
        match self.cas {
            Some((d, true)) => format!(" za {} ms od spárovania", d.as_millis()),
            Some((d, false)) => format!(" za {} ms od štartu", d.as_millis()),
            None => String::new(),
        }
    }

    /// **H380 (posudok B2/N1):** predbežný (`prvy` – hneď po poslednej strane knižnice) či priebežný (počas detailov)
    /// výsledok relácii; fáza ostáva (detaily dobehnú v pokoji), na kartu nič – kartu zapíše až [`Self::dokonci`].
    /// Priebežný sa nepošle, keď sa výsledok nezmenil. Do denníka len počty.
    fn predbezny(&mut self, dnes: Den, po: &mut PoKroku, prvy: bool) {
        self.nove_zhody = 0;
        let (v, suhrny, _) = self.zostav(dnes);
        if !prvy && self.vysledok.as_ref() == Some(&v) {
            return;
        }
        let s_titulmi = v.zoznamy.iter().filter(|(_, ids)| !ids.is_empty()).count();
        let titulov: usize = v.zoznamy.iter().map(|(_, ids)| ids.len()).sum();
        po.riadky.push(if prvy {
            format!(
                "S3: verejné zoznamy – predbežný výsledok: zoznamov {s_titulmi}, titulov {titulov} (detailov na \
                 otázku {}, dobehnú v pokoji){}",
                self.rad.len(),
                self.text_casu()
            )
        } else {
            format!("S3: verejné zoznamy – priebežný výsledok: zoznamov {s_titulmi}, titulov {titulov}")
        });
        self.suhrny = suhrny;
        self.vysledok = Some(v.clone());
        po.vysledok = Some(v);
        po.predbezny = true;
    }

    /// Položky na otázku o detail: titul s označeniami, ktorý sa podľa známych označení nenašiel – najprv položky
    /// s rovnakým názvom, potom rovnakého druhu s rokom ±1 (iný jazyk názvov); len položky bez známych označení.
    /// **H380:** cez index knižnice (do H380 prechod celej knižnice pre každý titul – pri ~900 tituloch a ~10 000
    /// položkách desiatky miliónov otázok na pamäť označení hneď po poslednej strane knižnice).
    fn rad_detailov(&self) -> Vec<usize> {
        let ix = IndexKniznice::novy(self);
        let mut rad: Vec<usize> = Vec::new();
        let mut v_rade: HashSet<usize> = HashSet::new();
        let tituly: Vec<&tz::TitulVerejny> = self
            .ciele
            .iter()
            .flat_map(|(_, t)| t)
            .filter(|t| t.tmdb.is_some() || t.imdb.is_some())
            .filter(|t| self.najdi_v(t, &ix).is_none_or(|i| ix.zname[i].is_none()))
            .collect();
        for t in &tituly {
            for i in self.podla_nazvu_v(t, &ix) {
                if ix.zname[i].is_none() && v_rade.insert(i) {
                    rad.push(i);
                }
            }
        }
        for t in &tituly {
            let serial = t.druh == tz::DruhTitulu::Serial;
            let Some(r) = t.rok else { continue };
            // položky druhu s rokom ±1 v poradí knižnice
            let mut v: Vec<usize> = (r.saturating_sub(1)..=r.saturating_add(1))
                .filter_map(|x| ix.roky.get(&(serial, x)))
                .flatten()
                .copied()
                .collect();
            v.sort_unstable();
            for i in v {
                if ix.zname[i].is_none() && v_rade.insert(i) {
                    rad.push(i);
                }
            }
        }
        rad
    }

    /// Koniec: výsledok (každý zoznam – id v poradí titulov, každá položka raz), súhrny do pamäte, riadky denníka.
    fn dokonci(&mut self, dnes: Den, nedokoncene: usize, po: &mut PoKroku) {
        let (v, suhrny, (titulov, tmdb, nazov)) = self.zostav(dnes);
        self.nove_zhody = 0;
        po.predbezny = false;
        po.riadky.push(format!(
            "S3: verejné zoznamy – párovanie hotové: zoznamov {}, titulov {titulov}, v knižnici {} (podľa TMDB či IMDb \
             {tmdb}, podľa názvu a roku {nazov}), detailov {}{}",
            v.zoznamy.len(),
            tmdb + nazov,
            self.detailov,
            if nedokoncene > 0 { format!(" (ďalších {nedokoncene} zajtra – limit za deň)") } else { String::new() }
        ) + &self.text_casu());
        self.suhrny = suhrny;
        self.vysledok = Some(v.clone());
        self.zaklad = None;
        po.vysledok = Some(v);
        self.faza = Faza::Necinny;
        self.rad.clear();
        // H224: potom označenia celej knižnice (položky bez nich), ak dnes ešte neboli
        if self.treba_doplnit(dnes) {
            self.rad_doplnenia =
                (0..self.kniznica.len()).filter(|&i| self.zname(&self.kniznica[i]).is_none()).collect();
            // H252: rozdelenie práce – každá krabička ide knižnicou v inom poradí (odtlačok id so semienkom), spoločná
            // pamäť jej potom preskočí, čo už zistili iné
            if self.semienko != 0 {
                let s = self.semienko;
                let kn = &self.kniznica;
                self.rad_doplnenia.sort_by_cached_key(|&i| odtlacok_id(&kn[i].suhrn.id, s));
            }
            po.riadky.push(format!(
                "S3: knižnica – označenia TMDB a IMDb: známe {}, na doplnenie {} (najviac {} detailov za deň, v pokoji)",
                self.kniznica.len() - self.rad_doplnenia.len(),
                self.rad_doplnenia.len(),
                self.limit_detailov
            ));
            if !self.rad_doplnenia.is_empty() && self.detailov < self.limit_detailov {
                self.faza = Faza::Doplnenie(0);
                po.pamat = Some(self.pamat_na_text());
                return;
            }
            let zvysok = self.rad_doplnenia.len();
            return self.dokonci_doplnenie(dnes, zvysok, po);
        }
        self.kniznica = Vec::new();
        po.pamat = Some(self.pamat_na_text());
    }

    /// **H224:** zapamätá označenia z detailu položky `kniznica[i]` (id `id`) a dá ich vláknu (krajiny pôvodu).
    fn zapamataj(&mut self, i: usize, id: String, o: Oznacenia, dnes: Den, po: &mut PoKroku) {
        // H252: výsledok (aj „server S3 čísla nemá“) ostatným krabičkám cez zberač
        if self.zdielanie.na_poslanie.len() < sklenik_korene::oznacenia_s3::NAJVIAC_NOVYCH * 4 {
            self.zdielanie.na_poslanie.push(sklenik_korene::oznacenia_s3::OznacenieS3 {
                id: id.clone(),
                druh: if self.kniznica[i].serial {
                    sklenik_korene::krajiny::Druh::Serial
                } else {
                    sklenik_korene::krajiny::Druh::Film
                },
                tmdb: o.tmdb,
                imdb: o.imdb.clone(),
            });
        }
        if !o.ziadne() {
            po.oznacenia.push((id.clone(), self.kniznica[i].serial, o.clone()));
        }
        if self.pamat.len() < NAJVIAC_V_PAMATI || self.pamat.contains_key(&id) {
            self.pamat.insert(id, Zapamatane { oznacenia: o, den: dnes.dni() });
        }
    }

    /// **H224:** koniec doplnenia označení celej knižnice (aj pri dennom limite – `zvysok` položiek zajtra).
    fn dokonci_doplnenie(&mut self, dnes: Den, zvysok: usize, po: &mut PoKroku) {
        let so = self.kniznica.iter().filter(|p| self.zname(p).is_some_and(|o| !o.ziadne())).count();
        po.riadky.push(format!(
            "S3: knižnica – označenia TMDB a IMDb doplnené: s označeniami {so} z {}, detailov dnes {}{}",
            self.kniznica.len(),
            self.detailov,
            if zvysok > 0 {
                format!(" (ďalších {zvysok} zajtra – limit za deň)")
            } else {
                String::new()
            }
        ));
        // H252: dokončené len bez zvyšku; denný limit zvlášť (zajtra pokračuje s tými, čo ostali)
        if zvysok == 0 {
            self.doplnene_den = Some(dnes.dni());
        } else {
            self.limit_den = Some(dnes.dni());
        }
        self.faza = Faza::Necinny;
        self.kniznica = Vec::new();
        self.rad_doplnenia.clear();
        po.pamat = Some(self.pamat_na_text());
    }

    /// Text slotu na kartu: `v1`, výsledok (`den=`, `kluc=`, `z=<meno>` a id po tabulátoroch) a pamäť označení
    /// (`o=<id>`, TMDB, IMDb, deň).
    fn pamat_na_text(&self) -> String {
        let mut s = String::from("v1\n");
        // H380: server, ktorému pamäť patrí (staršia verzia riadok preskočí)
        if let Some(k) = &self.server {
            s += &format!("server={k}\n");
        }
        // H224: deň dokončenia doplnenia označení celej knižnice (staršia verzia riadok preskočí)
        if let Some(d) = self.doplnene_den {
            s += &format!("hotovo={d}\n");
        }
        if let Some(d) = self.limit_den {
            s += &format!("limit={d}\n");
        }
        if let Some(k) = &self.zdielanie.kluc {
            s += &format!("zdiel={k}:{}\n", self.zdielanie.od);
        }
        // H392: rýchly výsledok (zoznamy sa ešte hľadajú) na kartu nie – ostane posledný po celej knižnici
        if let Some(v) = self.vysledok.as_ref().filter(|v| v.hlada.is_empty()).or(self.zaklad.as_ref()) {
            s += &format!("den={}\nkluc={:016x}\n", v.den, v.kluc);
            for (m, ids) in &v.zoznamy {
                s += &format!("z={m}");
                for id in ids {
                    s += &format!("\t{id}");
                }
                s.push('\n');
            }
        }
        let mut p: Vec<(&String, &Zapamatane)> = self.pamat.iter().collect();
        p.sort_by(|a, b| b.1.den.cmp(&a.1.den).then(a.0.cmp(b.0)));
        for (id, z) in p.into_iter().take(NAJVIAC_V_PAMATI) {
            let r = format!(
                "o={id}\t{}\t{}\t{}\n",
                z.oznacenia.tmdb.map_or("-".into(), |n| n.to_string()),
                z.oznacenia.imdb.as_deref().unwrap_or("-"),
                z.den
            );
            // H226: pamäť celej knižnice (až 20 000 riadkov) sa do slotu nemusí zmestiť – najstaršie preč, inak by
            // zápis zlyhal vždy (priveľa údajov pre slot)
            if s.len() + r.len() > NAJVIAC_BAJTOV_SLOTU {
                break;
            }
            s += &r;
        }
        s
    }
}

/// **H380:** index knižnice pre výsledok – známe označenia každej položky a prvá položka podľa (druh, TMDB) a (druh,
/// IMDb), položky podľa (druh, kľúč názvu) vzostupne. Zostaví sa jedným prechodom knižnice; hľadanie titulu
/// (`Parovanie::najdi_v`) potom neprechádza celú knižnicu pre každý titul (predbežný a priebežný výsledok počas
/// detailov – chladný systém).
struct IndexKniznice {
    zname: Vec<Option<Oznacenia>>,
    tmdb: HashMap<(bool, u64), usize>,
    imdb: HashMap<(bool, String), usize>,
    nazvy: HashMap<(bool, String), Vec<usize>>,
    /// položky podľa (druh, rok) vzostupne – rad detailov (rok ±1)
    roky: HashMap<(bool, u32), Vec<usize>>,
}

impl IndexKniznice {
    fn novy(p: &Parovanie) -> IndexKniznice {
        let mut ix = IndexKniznice {
            zname: Vec::with_capacity(p.kniznica.len()),
            tmdb: HashMap::new(),
            imdb: HashMap::new(),
            nazvy: HashMap::new(),
            roky: HashMap::new(),
        };
        for (i, x) in p.kniznica.iter().enumerate() {
            let o = p.zname(x);
            if let Some(o) = &o {
                if let Some(n) = o.tmdb {
                    ix.tmdb.entry((x.serial, n)).or_insert(i);
                }
                if let Some(m) = &o.imdb {
                    ix.imdb.entry((x.serial, m.clone())).or_insert(i);
                }
            }
            for k in &x.kluce {
                ix.nazvy.entry((x.serial, k.clone())).or_default().push(i);
            }
            if let Some(r) = x.suhrn.rok {
                ix.roky.entry((x.serial, r)).or_default().push(i);
            }
            ix.zname.push(o);
        }
        ix
    }
}

/// **H392:** index pamäte označení (S3 id → TMDB, IMDb – z karty, z obrazu pre používateľa H384, zo zberača H252) pre
/// rýchly výsledok – len položky, ktoré v načítanej časti knižnice ešte nie sú: IMDb → id, TMDB → (id, IMDb); id
/// vzostupne (pamäť je `HashMap` – výsledok vždy ten istý). Pamäť druh (film či seriál) nepozná a TMDB má pre filmy
/// a seriály **oddelené číslovanie**: zhoda podľa TMDB platí, len keď sa IMDb nevylučuje a je jediná (alebo jediná
/// so známym druhom zo súhrnu); celá knižnica ju potom overí (H380 – `Parovanie::zostav`).
struct IndexOznaceni<'a> {
    imdb: HashMap<&'a str, Vec<&'a str>>,
    tmdb: HashMap<u64, Vec<(&'a str, Option<&'a str>)>>,
}

impl<'a> IndexOznaceni<'a> {
    fn novy(pamat: &'a HashMap<String, Zapamatane>, v_kniznici: &HashSet<&str>) -> IndexOznaceni<'a> {
        let mut ix = IndexOznaceni { imdb: HashMap::new(), tmdb: HashMap::new() };
        for (id, z) in pamat {
            if v_kniznici.contains(id.as_str()) {
                continue;
            }
            let o = &z.oznacenia;
            if let Some(m) = o.imdb.as_deref() {
                ix.imdb.entry(m).or_default().push(id.as_str());
            }
            if let Some(n) = o.tmdb {
                ix.tmdb.entry(n).or_default().push((id.as_str(), o.imdb.as_deref()));
            }
        }
        for v in ix.imdb.values_mut() {
            v.sort_unstable();
        }
        for v in ix.tmdb.values_mut() {
            v.sort_unstable();
        }
        ix
    }

    /// S3 id titulu `t`: podľa IMDb (jednoznačné aj medzi filmami a seriálmi), inak podľa TMDB (viď opis typu). Druh
    /// zo súhrnu `suhrny` (karta H268, detail), keď je známy – iný druh nie je on.
    fn najdi(&self, t: &tz::TitulVerejny, suhrny: &HashMap<String, SuhrnPolozky>) -> Option<&'a str> {
        let serial = t.druh == tz::DruhTitulu::Serial;
        let sedi = |id: &str| {
            suhrny.get(id).map(|s| match s.druh {
                DruhPolozky::Film => !serial,
                DruhPolozky::Serial => serial,
                _ => false,
            })
        };
        if let Some(m) = t.imdb.as_deref()
            && let Some(id) =
                self.imdb.get(m).into_iter().flatten().copied().find(|id| sedi(id) != Some(false))
        {
            return Some(id);
        }
        let n = t.tmdb?;
        let kandidati: Vec<(&'a str, Option<bool>)> = self
            .tmdb
            .get(&n)
            .into_iter()
            .flatten()
            .filter(|(_, imdb)| t.imdb.is_none() || imdb.is_none())
            .map(|&(id, _)| (id, sedi(id)))
            .filter(|&(_, s)| s != Some(false))
            .collect();
        // so známym druhom prvý; inak len jediný (film a seriál s tým istým číslom TMDB – nevedno, počká na knižnicu)
        if let Some(&(id, _)) = kandidati.iter().find(|&&(_, s)| s == Some(true)) {
            return Some(id);
        }
        match kandidati.as_slice() {
            [(id, None)] => Some(id),
            _ => None,
        }
    }
}

/// **H252:** odtlačok id položky so semienkom krabičky (FNV-1a) – poradie doplnenia.
fn odtlacok_id(id: &str, semienko: u64) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ semienko;
    for b in id.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

impl Parovanie {
    /// **H252:** treba teraz výmenu spoločnej pamäte (kľúč `kluc` = server S3)? Iný server → posun od začiatku.
    pub fn ziadost_zdielania(&mut self, kluc: &str, teraz: std::time::Instant) -> Option<Vec<u8>> {
        use sklenik_korene::oznacenia_s3 as ko;
        let interval = self.interval_bez_novych();
        let z = &mut self.zdielanie;
        if z.kluc.as_deref() != Some(kluc) {
            z.kluc = Some(kluc.to_string());
            z.od = 0;
            z.posledna = None;
        }
        let od_poslednej = z.posledna.map(|t| teraz.saturating_duration_since(t));
        let treba = match od_poslednej {
            None => true,
            Some(_) if z.dalsia_hned => true,
            Some(d) if z.na_poslanie.len() >= ZDIELANIE_DAVKA => d >= Duration::from_secs(5),
            Some(d) if !z.na_poslanie.is_empty() => d >= ZDIELANIE_PO_NOVYCH,
            Some(d) => d >= interval,
        };
        if !treba {
            return None;
        }
        z.posledna = Some(teraz);
        z.dalsia_hned = false;
        let n = z.na_poslanie.len().min(ko::NAJVIAC_NOVYCH);
        let nove: Vec<ko::OznacenieS3> = z.na_poslanie.drain(..n).collect();
        Some(ko::ziadost_do_bajtov(&ko::Ziadost { kluc: kluc.to_string(), od: z.od, nove }))
    }

    /// **H254:** výmena bez vlastných nových výsledkov – počas doplnenia [`ZDIELANIE_KAZDYCH`], inak
    /// [`ZDIELANIE_HOTOVE`] (chlad – výmena budí sieť).
    fn interval_bez_novych(&self) -> Duration {
        if self.bezi() { ZDIELANIE_KAZDYCH } else { ZDIELANIE_HOTOVE }
    }

    /// **H252:** o koľko zobudiť vlákno na výmenu (`None` = netreba, napr. bez kľúča).
    pub fn budenie_zdielania(&self, teraz: std::time::Instant) -> Option<Duration> {
        let z = &self.zdielanie;
        z.kluc.as_ref()?;
        let Some(t) = z.posledna else { return Some(Duration::ZERO) };
        let po = if z.dalsia_hned {
            Duration::ZERO
        } else if z.na_poslanie.len() >= ZDIELANIE_DAVKA {
            Duration::from_secs(5)
        } else if !z.na_poslanie.is_empty() {
            ZDIELANIE_PO_NOVYCH
        } else {
            self.interval_bez_novych()
        };
        Some(po.saturating_sub(teraz.saturating_duration_since(t)))
    }

    /// **H252:** odpoveď zberača – výsledky ostatných krabičiek do pamäte (nie do denného limitu: deň 0). Vráti
    /// (nových položiek, označenia pre krajiny pôvodu); `None` = neplatná odpoveď.
    #[allow(clippy::type_complexity)]
    pub fn prijmi_zdielane(&mut self, d: &[u8]) -> Option<(usize, Vec<(String, bool, Oznacenia)>)> {
        use sklenik_korene::oznacenia_s3 as ko;
        let (dalej, v) = ko::odpoved_z_bajtov(d)?;
        let plna = dalej > self.zdielanie.od && !v.is_empty();
        self.zdielanie.od = dalej;
        self.zdielanie.dalsia_hned = plna && d.len() > ko::NAJVIAC_BAJTOV / 2;
        let mut nove = 0;
        let mut pre_krajiny = Vec::new();
        for o in v {
            let oz = Oznacenia { tmdb: o.tmdb, imdb: o.imdb };
            let serial = o.druh == sklenik_korene::krajiny::Druh::Serial;
            let plna = self.pamat.len() >= NAJVIAC_V_PAMATI;
            match self.pamat.get_mut(&o.id) {
                Some(z) => z.oznacenia.doplni(oz.clone()),
                None if !plna => {
                    nove += 1;
                    self.pamat.insert(o.id.clone(), Zapamatane { oznacenia: oz.clone(), den: 0 });
                }
                None => continue,
            }
            if !oz.ziadne() {
                pre_krajiny.push((o.id, serial, oz));
            }
        }
        // H392: nové označenia počas párovania – rýchly výsledok znova
        self.pamat_zmenena |= nove > 0 && self.bezi();
        Some((nove, pre_krajiny))
    }

    /// **H252:** pamäť na kartu (po výmene so zberačom).
    pub fn text_pamate(&self) -> String {
        self.pamat_na_text()
    }
}

/// **H224/H252:** deň z riadku `kluc` slotu (`hotovo=` dokončenie doplnenia, `limit=` denný limit); iná verzia alebo
/// nič → `None`. Starý riadok `dopln=` sa nečíta (H252 – nerozlišoval dokončenie od limitu a vzdania).
fn den_riadku(t: &str, kluc: &str) -> Option<i64> {
    let mut riadky = t.lines();
    if riadky.next() != Some("v1") {
        return None;
    }
    riadky.find_map(|r| r.strip_prefix(kluc)).and_then(|d| d.trim().parse::<i64>().ok())
}

/// **H380:** hodnota riadku `kluc` slotu (`server=` – platný kľúč servera); iná verzia alebo nič → `None`.
fn riadok_slotu<'a>(t: &'a str, kluc: &str) -> Option<&'a str> {
    let mut riadky = t.lines();
    if riadky.next() != Some("v1") {
        return None;
    }
    riadky
        .find_map(|r| r.strip_prefix(kluc))
        .map(str::trim)
        .filter(|k| sklenik_korene::oznacenia_s3::platny_kluc(k))
}

/// Platné id na karte: neprázdne, bez riadiacich znakov.
fn platne_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 200 && !id.chars().any(char::is_control)
}

/// Text slotu → výsledok a pamäť označení (poškodené riadky sa vynechajú; iná verzia = nič).
fn pamat_z_textu(t: &str) -> (Option<Sparovane>, HashMap<String, Zapamatane>) {
    let mut riadky = t.lines();
    if riadky.next() != Some("v1") {
        return (None, HashMap::new());
    }
    let (mut den, mut kluc, mut zoznamy) = (None, None, Vec::new());
    let mut m = HashMap::new();
    for r in riadky {
        if let Some(d) = r.strip_prefix("den=") {
            den = d.trim().parse::<i64>().ok();
        } else if let Some(k) = r.strip_prefix("kluc=") {
            kluc = u64::from_str_radix(k.trim(), 16).ok();
        } else if let Some(z) = r.strip_prefix("z=") {
            let mut c = z.split('\t');
            let Some(meno) = c.next().filter(|m| tz::platne_meno(m)) else { continue };
            let ids: Vec<String> = c.filter(|i| platne_id(i)).map(str::to_string).collect();
            zoznamy.push((meno.to_string(), ids));
        } else if let Some(o) = r.strip_prefix("o=") {
            let p: Vec<&str> = o.split('\t').collect();
            let [id, tmdb, imdb, d] = p.as_slice() else { continue };
            let Ok(d) = d.trim().parse::<i64>() else { continue };
            if !platne_id(id) || m.len() >= NAJVIAC_V_PAMATI {
                continue;
            }
            let tmdb = tmdb.parse::<u64>().ok().filter(|&n| n > 0);
            let imdb =
                (imdb.starts_with("tt") && imdb.len() <= 12 && imdb[2..].bytes().all(|b| b.is_ascii_digit()))
                    .then(|| imdb.to_string());
            m.insert(id.to_string(), Zapamatane { oznacenia: Oznacenia { tmdb, imdb }, den: d });
        }
    }
    let v = match (den, kluc) {
        (Some(den), Some(kluc)) => Some(Sparovane { den, kluc, zoznamy, hlada: Vec::new() }),
        _ => None,
    };
    (v, m)
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Skúšobný server S3: strany knižnice (súhrny bez označení alebo s nimi), detaily; žiadosti a chyby.
    #[derive(Default)]
    struct Server {
        filmy: Vec<String>,
        serialy: Vec<String>,
        detaily: HashMap<String, String>,
        ziadosti: Vec<String>,
        chyb: u32,
        /// **H237:** chyby siete pri detailoch (výpadok počas doplnenia)
        chyb_detailu: u32,
        /// **H237:** odklad servera pri chybe (`Retry-After`)
        retry_po: Option<Duration>,
        /// **H248:** položiek na stranu (0 = dve – skúška kurzora)
        na_stranu: usize,
    }

    impl ZdrojKniznice for Server {
        fn strana(
            &mut self,
            f: &lyra_s3::FilterPoloziek,
        ) -> Result<(lyra_s3::StranaPoloziek, Vec<Oznacenia>), ChybaZdroja> {
            let druh = f.druh.clone().unwrap_or_default();
            self.ziadosti.push(format!("strana {druh} {}", f.kurzor.as_deref().unwrap_or("-")));
            if self.chyb > 0 {
                self.chyb -= 1;
                return Err(ChybaZdroja { druh: "sieť".into(), opakovat_po: self.retry_po });
            }
            let polozky = if druh == "series" { &self.serialy } else { &self.filmy };
            // dve položky na stranu – skúška kurzora
            let od: usize = f.kurzor.as_deref().map_or(0, |k| k.parse().unwrap());
            let n = if self.na_stranu == 0 { 2 } else { self.na_stranu };
            let cast: Vec<&String> = polozky.iter().skip(od).take(n).collect();
            let dalsi = (od + n < polozky.len()).then(|| (od + n).to_string());
            let telo = format!(
                r#"{{"items":[{}]{}}}"#,
                cast.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(","),
                dalsi.map_or(String::new(), |d| format!(r#","next_cursor":"{d}""#))
            );
            lyra_s3::typy::rozober_stranu_s_oznaceniami(telo.as_bytes())
                .map(|(s, o, _)| (s, o))
                .map_err(|_| ChybaZdroja { druh: "odpoveď".into(), opakovat_po: None })
        }
        fn detail(&mut self, id: &str) -> Result<(SuhrnPolozky, Oznacenia), ChybaZdroja> {
            self.ziadosti.push(format!("detail {id}"));
            if self.chyb_detailu > 0 {
                self.chyb_detailu -= 1;
                return Err(ChybaZdroja { druh: "sieť".into(), opakovat_po: None });
            }
            match self.detaily.get(id) {
                Some(t) => lyra_s3::typy::rozober_oznacenia_detailu(t.as_bytes())
                    .map(|(s, o, _)| (s, o))
                    .map_err(|_| ChybaZdroja { druh: "odpoveď".into(), opakovat_po: None }),
                None => Err(ChybaZdroja { druh: "nenájdené".into(), opakovat_po: None }),
            }
        }
    }

    fn polozka(id: &str, druh: &str, nazov: &str, rok: u32, ids: &str) -> String {
        format!(r#"{{"id":"{id}","kind":"{druh}","title":"{nazov}","year":{rok}{ids}}}"#)
    }

    /// Vymyslené skúšobné verejné zoznamy (verejne známe tituly).
    fn ciele() -> Vec<tz::VerejnyZoznam> {
        tz::verejne_z_textov("ZIMA | Zima | 1.12.–jar-1\nVIANOCE | Vianoce | advent–8.1.\n", |m| match m {
            "ZIMA" => Some(
                "# Zima – odporúčania ORCHIDEA\n\
                 film | tmdb:771 | imdb:tt0099785 | Sám doma | 1990\n\
                 serial | tmdb:1399 | imdb:- | Hra o tróny | 2011\n\
                 film | tmdb:109445 | imdb:- | Ľadové kráľovstvo | 2013\n\
                 film | tmdb:- | imdb:- | Vianočná rozprávka | 1999\n\
                 film | tmdb:5 | imdb:- | Chýba v knižnici | 2001\n",
            ),
            "VIANOCE" => Some("film | tmdb:771 | imdb:- | Sám doma | 1990\n"),
            _ => None,
        })
        .viditelne()
    }

    /// Knižnica: film s TMDB v súhrne, seriál len s IMDb v detaile pod iným názvom, film s iným názvom (iný jazyk)
    /// a TMDB len v detaile, rovnomenný film s iným TMDB (nie je to on), rozprávka bez označení (názov a rok).
    fn server() -> Server {
        let mut s = Server {
            filmy: vec![
                polozka("m1", "movie", "Sám doma", 1990, r#","tmdb_id":771"#),
                polozka("m2", "movie", "Frozen", 2013, ""),
                polozka("m3", "movie", "Chýba v knižnici", 2001, ""),
                polozka("m4", "movie", "Vianočná rozprávka", 1998, ""),
                polozka("m5", "movie", "Iný film", 1980, ""),
            ],
            serialy: vec![polozka("s1", "series", "Game of Thrones", 2011, "")],
            ..Default::default()
        };
        for (id, t) in [
            ("m2", r#"{"id":"m2","kind":"movie","title":"Frozen","tmdb_id":109445}"#),
            ("m3", r#"{"id":"m3","kind":"movie","title":"Chýba v knižnici","tmdb_id":999}"#),
            ("m4", r#"{"id":"m4","kind":"movie","title":"Vianočná rozprávka"}"#),
            ("s1", r#"{"id":"s1","kind":"series","title":"Game of Thrones","tmdb_id":1399}"#),
        ] {
            s.detaily.insert(id.into(), t.into());
        }
        s
    }

    /// **H224:** kroky, kým párovanie aj doplnenie označení celej knižnice nie sú hotové.
    fn do_konca(p: &mut Parovanie, s: &mut Server, ciele: &[tz::VerejnyZoznam], den: Den) -> Vec<PoKroku> {
        let mut kroky = Vec::new();
        for _ in 0..200 {
            kroky.push(p.krok(s, ciele, den));
            if !p.bezi() {
                break;
            }
        }
        kroky
    }

    /// **H248 (nález H243 S2 – denník 02 „položiek 10200“):** strop knižnice zvlášť pre filmy a pre seriály – filmy
    /// nad strop sa ďalej nepýtajú, seriály sa potom načítajú **celé** (do H248 spoločný strop: po filmoch len prvá
    /// strana seriálov); riadok denníka s počtom filmov a seriálov a so stropom, bez id a názvov.
    #[test]
    fn h248_strop_zvlast_filmy_a_serialy() {
        let den = Den::novy(2026, 12, 12);
        let filmy: Vec<String> = (0..NAJVIAC_FILMOV + 1000)
            .map(|i| polozka(&format!("f{i}"), "movie", "Film", 2000, ""))
            .collect();
        let serialy: Vec<String> =
            (0..1500).map(|i| polozka(&format!("s{i}"), "series", "Serial", 2001, "")).collect();
        let mut s = Server { filmy, serialy, na_stranu: 1000, ..Default::default() };
        let mut p = Parovanie::default();
        p.nacitaj(None);
        let mut riadky = Vec::new();
        for _ in 0..100 {
            riadky.extend(p.krok(&mut s, &[], den).riadky);
            if !matches!(p.faza, Faza::Kniznica(..)) {
                break;
            }
        }
        let strany: Vec<&String> = s.ziadosti.iter().filter(|z| z.starts_with("strana")).collect();
        assert_eq!(strany.iter().filter(|z| z.starts_with("strana movie")).count(), 20, "filmy po strop");
        assert_eq!(strany.iter().filter(|z| z.starts_with("strana series")).count(), 2, "seriály celé");
        assert_eq!(p.pocet_druhu(false), (NAJVIAC_FILMOV, NAJVIAC_FILMOV));
        assert_eq!(p.pocet_druhu(true), (1500, NAJVIAC_SERIALOV));
        let r = riadky.iter().find(|r| r.contains("knižnica: položiek")).expect("riadok knižnice");
        assert!(r.contains("položiek 21500 (filmov 20000 – strop, seriálov 1500)"), "{r}");
        assert!(!r.contains("f1") && !r.contains("Film"), "{r}");
        // pamäť označení a slot: 40 000 položiek sa zmestí (id ~36 znakov)
        let mut t = String::from("v1\n");
        for i in 0..NAJVIAC_V_PAMATI {
            t += &format!("o={i:036}\t{}\ttt{i:07}\t{}\n", i + 1, den.dni());
        }
        let mut p = Parovanie::default();
        p.nacitaj(Some(&t));
        let text = p.pamat_na_text();
        assert!(text.len() <= NAJVIAC_BAJTOV_SLOTU, "{}", text.len());
        assert_eq!(text.lines().filter(|r| r.starts_with("o=")).count(), NAJVIAC_V_PAMATI);
    }

    /// **H224:** označenia celej knižnice aj bez zoznamov v období: detaily len položiek bez označení (súhrn ani
    /// pamäť), označenia vláknu (aj zo súhrnu – druh a čísla), deň dokončenia na karte (ďalší proces v ten istý deň
    /// nič), denník bez názvov a id; nový deň len strany a nové položky.
    #[test]
    fn h224_oznacenia_celej_kniznice() {
        let den = Den::novy(2026, 12, 11);
        let mut s = Server {
            filmy: vec![
                polozka("m1", "movie", "Sám doma", 1990, r#","tmdb_id":771"#),
                polozka("m2", "movie", "Frozen", 2013, ""),
                polozka("m5", "movie", "Iný film", 1980, ""),
            ],
            serialy: vec![polozka("s1", "series", "Game of Thrones", 2011, "")],
            ..Default::default()
        };
        s.detaily
            .insert("m2".into(), r#"{"id":"m2","kind":"movie","title":"Frozen","tmdb_id":109445}"#.into());
        s.detaily.insert(
            "s1".into(),
            r#"{"id":"s1","kind":"series","title":"Game","imdb_id":"tt0944947"}"#.into(),
        );
        let mut p = Parovanie::default();
        p.nacitaj(None);
        assert!(p.treba(den, kluc_cielov(&[])) && p.treba_doplnit(den));
        let kroky = do_konca(&mut p, &mut s, &[], den);
        assert_eq!(
            s.ziadosti,
            ["strana movie -", "strana movie 2", "strana series -", "detail m2", "detail m5", "detail s1"],
            "{kroky:?}"
        );
        let mut ozn: Vec<(String, bool, Option<u64>, Option<String>)> = kroky
            .iter()
            .flat_map(|k| k.oznacenia.iter())
            .map(|(id, serial, o)| (id.clone(), *serial, o.tmdb, o.imdb.clone()))
            .collect();
        ozn.sort();
        assert_eq!(
            ozn,
            [
                ("m1".to_string(), false, Some(771), None),
                ("m2".to_string(), false, Some(109_445), None),
                ("s1".to_string(), true, None, Some("tt0944947".to_string()))
            ]
        );
        let riadky: Vec<&String> = kroky.iter().flat_map(|k| &k.riadky).collect();
        assert!(
            riadky
                .iter()
                .any(|r| r.contains("označenia TMDB a IMDb doplnené: s označeniami 3 z 4, detailov dnes 2")),
            "{riadky:?}"
        );
        for r in &riadky {
            for zakazane in ["Frozen", "m2", "771", "tt0944947"] {
                assert!(!r.contains(zakazane), "{zakazane} v {r}");
            }
        }
        assert!(!p.treba(den, kluc_cielov(&[])) && !p.bezi());
        let pamat = kroky.iter().rev().find_map(|k| k.pamat.clone()).unwrap();
        assert!(pamat.contains(&format!("hotovo={}\n", den.dni())), "{pamat}");
        // nový proces v ten istý deň – nič; zapamätané označenia pre krajiny
        let mut p2 = Parovanie::default();
        p2.nacitaj(Some(&pamat));
        assert!(!p2.treba(den, kluc_cielov(&[])));
        assert_eq!(p2.zapamatane().filter(|(_, o)| !o.ziadne()).count(), 2, "z detailov m2 a s1");
        // nový deň: strany, detail len položky, ktorú server nepoznal (m5), a novej (m6)
        s.filmy.push(polozka("m6", "movie", "Nový", 2026, ""));
        s.ziadosti.clear();
        let _ = do_konca(&mut p2, &mut s, &[], den.posun(1));
        let detaily: Vec<&String> = s.ziadosti.iter().filter(|z| z.starts_with("detail")).collect();
        assert_eq!(detaily, ["detail m5", "detail m6"]);
    }

    /// **H226:** položka so stálou chybou servera doplnenie nezastaví (preskočí sa); denný limit detailov platí aj
    /// po reštarte procesu (detaily dnes z pamäte na karte); text pamäte celej knižnice sa zmestí do slotu.
    #[test]
    fn h226_chybna_polozka_limit_po_restarte_slot() {
        let den = Den::novy(2026, 12, 11);
        let mut s = Server {
            filmy: vec![polozka("m1", "movie", "A", 1990, ""), polozka("m2", "movie", "B", 1991, "")],
            ..Default::default()
        };
        s.detaily.insert("m1".into(), "{zle".into());
        s.detaily.insert("m2".into(), r#"{"id":"m2","kind":"movie","title":"B","tmdb_id":2}"#.into());
        let mut p = Parovanie::default();
        p.nacitaj(None);
        let _ = do_konca(&mut p, &mut s, &[], den);
        let detaily: Vec<&String> = s.ziadosti.iter().filter(|z| z.starts_with("detail")).collect();
        assert_eq!(detaily, ["detail m1", "detail m2"]);
        // reštart v ten istý deň: na limit detailov sa dnes už pýtal – ďalší detail až zajtra
        let mut t = String::from("v1\n");
        for i in 0..NAJVIAC_DETAILOV_ZA_DEN {
            t += &format!("o=x{i}\t{}\t-\t{}\n", i + 1, den.dni());
        }
        let mut p = Parovanie::default();
        p.nacitaj(Some(&t));
        s.ziadosti.clear();
        let _ = do_konca(&mut p, &mut s, &[], den);
        assert!(!s.ziadosti.iter().any(|z| z.starts_with("detail")), "{:?}", s.ziadosti);
        assert!(!p.treba(den, kluc_cielov(&[])) && p.treba(den.posun(1), kluc_cielov(&[])));
        // 20 000 dlhých id – viac ako slot: najstaršie preč, zápis nezlyhá
        let mut t = String::from("v1\n");
        for i in 0..NAJVIAC_V_PAMATI {
            t += &format!("o={i:060}\t{}\ttt{i:07}\t{}\n", i + 1, den.dni() - (i % 50) as i64);
        }
        let mut p = Parovanie::default();
        p.nacitaj(Some(&t));
        let text = p.pamat_na_text();
        assert!(text.len() <= NAJVIAC_BAJTOV_SLOTU && text.lines().count() > 10_000, "{}", text.len());
    }

    fn cele(p: &mut Parovanie, s: &mut Server, ciele: &[tz::VerejnyZoznam], den: Den) -> Vec<PoKroku> {
        let mut kroky = Vec::new();
        for _ in 0..60 {
            let po = p.krok(s, ciele, den);
            let koniec = po.pamat.is_some();
            kroky.push(po);
            if koniec {
                break;
            }
        }
        kroky
    }

    /// Celé párovanie: knižnica po stranách (filmy, potom seriály), detaily len položiek bez označení, ktoré môžu byť
    /// titulom s označeniami (najprv rovnaký názov, potom druh a rok; titul bez označení nie – rozprávka sa páruje
    /// podľa názvu a roku bez detailu); TMDB podľa druhu, iný názov (jazyk) cez TMDB z detailu,
    /// rovnomenný titul s iným TMDB nie, titul bez označení podľa názvu a roku ±1; denník bez názvov a id; pamäť na
    /// karte → ďalší deň bez detailov.
    #[test]
    fn h214_parovanie_tmdb_imdb_nazov_a_pamat() {
        let c = ciele();
        let den = Den::novy(2026, 12, 11);
        let mut s = server();
        let mut p = Parovanie::default();
        p.nacitaj(None);
        assert!(p.treba(den, kluc_cielov(&c)));
        let kroky = cele(&mut p, &mut s, &c, den);
        assert_eq!(
            s.ziadosti,
            [
                "strana movie -",
                "strana movie 2",
                "strana movie 4",
                "strana series -",
                "detail m3",
                "detail s1",
                "detail m2"
            ],
            "{kroky:?}"
        );
        let v = kroky.last().unwrap().vysledok.clone().expect("výsledok");
        assert_eq!(v.polozky("ZIMA").unwrap(), ["m1", "s1", "m2", "m4"]);
        assert_eq!(v.polozky("VIANOCE").unwrap(), ["m1"]);
        assert_eq!((v.pocet("ZIMA"), v.pocet("JAR")), (Some(4), None));
        assert_eq!(p.suhrn("m2").map(|x| x.nazov.as_str()), Some("Frozen"));
        let riadky: Vec<&String> = kroky.iter().flat_map(|k| &k.riadky).collect();
        let hotovo = riadky.iter().find(|r| r.contains("párovanie hotové")).unwrap();
        assert!(
            hotovo.contains(
                "zoznamov 2, titulov 6, v knižnici 5 (podľa TMDB či IMDb 4, podľa názvu a roku 1), detailov 3"
            ),
            "{hotovo}"
        );
        for r in &riadky {
            for zakazane in ["Sám", "Frozen", "Hra", "m1", "771", "ZIMA"] {
                assert!(!r.contains(zakazane), "{zakazane} v {r}");
            }
        }
        assert!(!format!("{p:?} {v:?}").contains("m1"));
        // H224: potom označenia celej knižnice – položky bez nich (m4 párovanie nepotrebovalo, m5 server nepozná)
        s.ziadosti.clear();
        let dopln = do_konca(&mut p, &mut s, &c, den);
        assert_eq!(s.ziadosti, ["detail m4", "detail m5"], "{dopln:?}");
        let kroky = dopln;
        // ten istý deň a tie isté zoznamy – nič
        s.ziadosti.clear();
        assert_eq!(p.krok(&mut s, &c, den), PoKroku::default());
        assert!(s.ziadosti.is_empty() && !p.treba(den, kluc_cielov(&c)));
        // pamäť na karte → nový proces: výsledok hneď, ďalší deň len strany (detaily z pamäte)
        let pamat = kroky.last().unwrap().pamat.clone().unwrap();
        assert!(!pamat.contains("Sám") && pamat.starts_with("v1\nhotovo="), "{pamat}");
        let mut p2 = Parovanie::default();
        p2.nacitaj(Some(&pamat));
        assert_eq!(p2.vysledok(), Some(&v));
        assert!(!p2.treba(den, kluc_cielov(&c)) && p2.treba(den.posun(1), kluc_cielov(&c)));
        let mut s2 = server();
        let k2 = cele(&mut p2, &mut s2, &c, den.posun(1));
        assert!(s2.ziadosti.iter().all(|z| z.starts_with("strana")), "{:?}", s2.ziadosti);
        assert_eq!(k2.last().unwrap().vysledok.as_ref().unwrap().zoznamy, v.zoznamy);
        // iné zoznamy v období (iný kľúč) – párovanie znova v ten istý deň
        let jeden = &c[..1];
        assert!(p2.treba(den.posun(1), kluc_cielov(jeden)));
        // iný server – všetko preč
        p2.zabudni();
        assert!(p2.vysledok().is_none() && p2.nacitane);
    }

    /// **H380 (čierna skrinka kľúča u používateľa 23. 12.: zoznamy sa neukázali ani po 10 min; posudok B2/N1):** čerstvý
    /// kľúč (bez pamäte označení) – výsledok ide relácii **hneď po poslednej strane knižnice** (podľa názvu a roku,
    /// kde označenia ešte nie sú), nie až po všetkých detailoch; na kartu nič, fáza detailov ostáva; konečný výsledok
    /// po detailoch ako doteraz (rovnomenný titul s iným TMDB z predbežného vypadne) a až ten na kartu. Denník len
    /// počty.
    #[test]
    fn h380_predbezny_vysledok_po_kniznici() {
        let c = ciele();
        let den = Den::novy(2026, 12, 23);
        let mut s = server();
        let mut p = Parovanie::default();
        p.nacitaj(None);
        let mut kroky = Vec::new();
        let predbezny = loop {
            let po = p.krok(&mut s, &c, den);
            let v = po.vysledok.clone();
            let (pred, pamat) = (po.predbezny, po.pamat.is_some());
            kroky.push(po);
            if let Some(v) = v {
                assert!(pred && !pamat, "predbežný – na kartu nie");
                break v;
            }
            assert!(kroky.len() < 10, "{kroky:?}");
        };
        assert_eq!(s.ziadosti.len(), 4, "hneď po poslednej strane knižnice: {:?}", s.ziadosti);
        assert!(s.ziadosti.iter().all(|z| z.starts_with("strana")));
        assert!(p.bezi() && p.pri_detailoch(), "detaily dobehnú v pokoji");
        // podľa TMDB zo súhrnu (m1), podľa názvu a roku ±1 (m4) a predbežne aj rovnomenný m3 (TMDB 999 až z detailu)
        assert_eq!(predbezny.polozky("ZIMA").unwrap(), ["m1", "m4", "m3"]);
        assert_eq!(predbezny.polozky("VIANOCE").unwrap(), ["m1"]);
        assert_eq!(p.vysledok(), Some(&predbezny));
        assert_eq!(p.suhrn("m4").map(|x| x.nazov.as_str()), Some("Vianočná rozprávka"));
        let riadky: Vec<&String> = kroky.iter().flat_map(|k| &k.riadky).collect();
        assert!(riadky.iter().any(|r| r.contains("párovanie s knižnicou začína")), "{riadky:?}");
        assert!(
            riadky
                .iter()
                .any(|r| r.contains("predbežný výsledok: zoznamov 2, titulov 4 (detailov na otázku 3")),
            "{riadky:?}"
        );
        // detaily → konečný výsledok (ako H214) a pamäť na kartu
        let kroky = cele(&mut p, &mut s, &c, den);
        let v = kroky.last().unwrap().vysledok.clone().expect("konečný výsledok");
        assert!(!kroky.last().unwrap().predbezny);
        assert_eq!(v.polozky("ZIMA").unwrap(), ["m1", "s1", "m2", "m4"]);
        let pamat = kroky.last().unwrap().pamat.clone().unwrap();
        assert!(pamat.contains("z=ZIMA\tm1\ts1\tm2\tm4"), "{pamat}");
        let riadky: Vec<&String> = kroky.iter().flat_map(|k| &k.riadky).collect();
        assert!(riadky.iter().any(|r| r.contains("párovanie hotové")), "{riadky:?}");
        for r in &riadky {
            for zakazane in ["Sám", "Frozen", "m1", "771", "ZIMA"] {
                assert!(!r.contains(zakazane), "{zakazane} v {r}");
            }
        }
        // pamäť z karty už pozná všetko – ďalší deň bez detailov a hneď konečný (žiadny predbežný)
        let mut p2 = Parovanie::default();
        p2.nacitaj(Some(&pamat));
        let mut s2 = server();
        let k2 = cele(&mut p2, &mut s2, &c, den.posun(1));
        assert!(k2.iter().all(|k| !k.predbezny), "{k2:?}");
        assert_eq!(k2.last().unwrap().vysledok.as_ref().unwrap().zoznamy, v.zoznamy);
    }

    /// **H380 (posudok B2):** počas detailov priebežný výsledok po [`PRIEBEZNE_PO_ZHODACH`] nových zhodách – tituly
    /// s iným názvom na serveri (iný jazyk, TMDB len v detaile) pribúdajú v menu, nie až po celej knižnici; na kartu až
    /// konečný.
    #[test]
    fn h380_priebezny_vysledok_pocas_detailov() {
        let n = PRIEBEZNE_PO_ZHODACH + 5;
        let titulov: String =
            (1..=n).map(|i| format!("film | tmdb:{i} | imdb:- | Film číslo {i} | 2000\n")).collect();
        let c = tz::verejne_z_textov("ZLATY | Zlatý | stále\n", |_| Some(titulov.as_str())).viditelne();
        assert_eq!(c.len(), 1);
        let mut s = Server {
            filmy: (1..=n)
                .map(|i| polozka(&format!("m{i}"), "movie", &format!("Movie {i}"), 2000, ""))
                .collect(),
            na_stranu: 10,
            ..Default::default()
        };
        for i in 1..=n {
            s.detaily.insert(
                format!("m{i}"),
                format!(r#"{{"id":"m{i}","kind":"movie","title":"Movie {i}","tmdb_id":{i}}}"#),
            );
        }
        let den = Den::novy(2026, 12, 23);
        let mut p = Parovanie::default();
        p.nacitaj(None);
        let kroky = cele(&mut p, &mut s, &c, den);
        let vysledky: Vec<(usize, bool, bool)> = kroky
            .iter()
            .filter_map(|k| Some((k.vysledok.as_ref()?.pocet("ZLATY")?, k.predbezny, k.pamat.is_some())))
            .collect();
        assert_eq!(
            vysledky,
            [(0, true, false), (PRIEBEZNE_PO_ZHODACH, true, false), (n, false, true)],
            "predbežný (názvy iné – nič), priebežný po {PRIEBEZNE_PO_ZHODACH} zhodách, konečný"
        );
        let riadky: Vec<&String> = kroky.iter().flat_map(|k| &k.riadky).collect();
        assert!(
            riadky
                .iter()
                .any(|r| r
                    .contains(&format!("priebežný výsledok: zoznamov 1, titulov {PRIEBEZNE_PO_ZHODACH}"))),
            "{riadky:?}"
        );
    }

    /// **H380:** výsledok cez index knižnice je ten istý ako hľadanie prechodom celej knižnice (vzor pred H380) – aj rad
    /// detailov: pseudonáhodná knižnica (názvy, roky, druhy, označenia zo súhrnu aj z pamäte, rovnomenné tituly).
    #[test]
    fn h380_index_ako_najdi() {
        let mut x: u64 = 0x2545_f491_4f6c_dd1d;
        let mut nahoda = |n: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x % n
        };
        let nazvy = ["Alfa", "Beta", "Gama", "Delta", "Sám doma", "Ľad"];
        let mut tituly = String::new();
        for _ in 0..120 {
            let druh = if nahoda(4) == 0 { "serial" } else { "film" };
            let tmdb = if nahoda(3) == 0 { "-".to_string() } else { (nahoda(30) + 1).to_string() };
            let imdb = if nahoda(3) == 0 { format!("tt{:07}", nahoda(30) + 1) } else { "-".to_string() };
            let nazov = nazvy[nahoda(nazvy.len() as u64) as usize];
            tituly += &format!("{druh} | tmdb:{tmdb} | imdb:{imdb} | {nazov} | {}\n", 1989 + nahoda(8));
        }
        let c = tz::verejne_z_textov("ZLATY | Zlatý | stále\n", |_| Some(tituly.as_str())).viditelne();
        let mut p = Parovanie::default();
        p.zacni(&c, kluc_cielov(&c));
        assert!(p.ciele[0].1.len() > 50, "{}", p.ciele[0].1.len());
        for i in 0..400 {
            let serial = nahoda(4) == 0;
            let nazov = nazvy[nahoda(nazvy.len() as u64) as usize];
            let rok = 1990 + nahoda(6) as u32;
            let ids = match nahoda(5) {
                0 => format!(r#","tmdb_id":{}"#, nahoda(30) + 1),
                1 => format!(r#","imdb_id":"tt{:07}""#, nahoda(30) + 1),
                _ => String::new(),
            };
            let t = polozka(&format!("x{i}"), if serial { "series" } else { "movie" }, nazov, rok, &ids);
            let (st, o, _) =
                lyra_s3::typy::rozober_stranu_s_oznaceniami(format!(r#"{{"items":[{t}]}}"#).as_bytes())
                    .unwrap();
            for (sp, o) in st.polozky.into_iter().zip(o) {
                p.pridaj(sp, o);
            }
            if nahoda(6) == 0 {
                let o = Oznacenia { tmdb: Some(nahoda(30) + 1), imdb: None };
                p.pamat.insert(format!("x{i}"), Zapamatane { oznacenia: o, den: 1 });
            }
        }
        assert_eq!(p.kniznica.len(), 400);
        let ix = IndexKniznice::novy(&p);
        let mut najdene = 0;
        for t in &p.ciele[0].1 {
            assert_eq!(p.najdi_v(t, &ix), p.najdi(t), "{t:?}");
            najdene += usize::from(p.najdi(t).is_some());
        }
        assert!(najdene > 50, "{najdene}");
        let rad = p.rad_detailov();
        assert!(!rad.is_empty());
        assert_eq!(rad, rad_detailov_vzor(&p));
    }

    /// Rad detailov pred H380 (prechod celej knižnice pre každý titul) – vzor pre [`h380_index_ako_najdi`].
    fn rad_detailov_vzor(p: &Parovanie) -> Vec<usize> {
        let mut rad: Vec<usize> = Vec::new();
        let mut v_rade: HashSet<usize> = HashSet::new();
        let tituly: Vec<&tz::TitulVerejny> = p
            .ciele
            .iter()
            .flat_map(|(_, t)| t)
            .filter(|t| t.tmdb.is_some() || t.imdb.is_some())
            .filter(|t| p.najdi(t).is_none_or(|i| p.zname(&p.kniznica[i]).is_none()))
            .collect();
        for t in &tituly {
            for i in p.podla_nazvu(t) {
                if p.zname(&p.kniznica[i]).is_none() && v_rade.insert(i) {
                    rad.push(i);
                }
            }
        }
        for t in &tituly {
            let serial = t.druh == tz::DruhTitulu::Serial;
            let Some(r) = t.rok else { continue };
            for (i, x) in p.kniznica.iter().enumerate() {
                if x.serial == serial
                    && x.suhrn.rok.is_some_and(|y| y.abs_diff(r) <= 1)
                    && p.zname(x).is_none()
                    && v_rade.insert(i)
                {
                    rad.push(i);
                }
            }
        }
        rad
    }

    /// **H380 (nález vlákna A 23. 12. 12:41 – slot zo staršej krabičky bez stálych zoznamov):** v decembri sú v cieľoch
    /// aj stále zoznamy ZLATÝ FOND CZ/SK a ROZPRÁVKY (zabudované súbory); výsledok z karty s iným kľúčom cieľov (len
    /// sezónne zoznamy) je hneď k dispozícii a párovanie beží znova v ten istý deň – výsledok hneď po knižnici už má
    /// aj stály zoznam (nie až o polnoci).
    #[test]
    fn h380_stale_zoznamy_v_cieloch_a_zmeneny_kluc() {
        let den = Den::novy(2026, 12, 23);
        let mena: Vec<String> =
            crate::s3_tematicke::ciele(Some(den), &Default::default()).into_iter().map(|z| z.meno).collect();
        for m in ["VIANOCE-CZ-SK", "VIANOCE", "ZIMA", "ZLATY-FOND-CZ-SK", "ROZPRAVKY"] {
            assert!(mena.iter().any(|x| x == m), "{m} v cieľoch: {mena:?}");
        }
        let vsetky = crate::s3_tematicke::ciele(Some(den), &Default::default());
        let sezonne: Vec<tz::VerejnyZoznam> =
            vsetky.iter().filter(|z| z.obdobie != tz::ObdobieZoznamu::Stale).cloned().collect();
        assert_ne!(kluc_cielov(&vsetky), kluc_cielov(&sezonne), "stále zoznamy menia kľúč cieľov");
        // karta: dnešný výsledok len so sezónnym zoznamom (iný kľúč) – hneď v pamäti, párovanie znova
        let c = tz::verejne_z_textov("ZIMA | Zima | 1.12.–jar-1\nZLATY | Zlatý | stále\n", |m| match m {
            "ZIMA" => Some("film | tmdb:771 | imdb:- | Sám doma | 1990\n"),
            _ => Some("film | tmdb:- | imdb:- | Vianočná rozprávka | 1998\n"),
        })
        .viditelne();
        let karta = format!(
            "v1\nhotovo={d}\nden={d}\nkluc={:016x}\nz=ZIMA\tm1\no=m1\t771\t-\t{d}\n",
            kluc_cielov(&c[..1]),
            d = den.dni()
        );
        let mut p = Parovanie::default();
        p.nacitaj(Some(&karta));
        let stary = p.vysledok().cloned().expect("výsledok z karty hneď");
        assert_eq!((stary.pocet("ZIMA"), stary.pocet("ZLATY")), (Some(1), None));
        assert!(p.treba(den, kluc_cielov(&c)), "iný kľúč cieľov – párovanie znova v ten istý deň");
        let mut s = server();
        let kroky = cele(&mut p, &mut s, &c, den);
        let v = kroky.iter().find_map(|k| k.vysledok.clone()).expect("výsledok");
        assert_eq!(v.polozky("ZLATY").unwrap(), ["m4"], "stály zoznam podľa názvu a roku");
        assert_eq!(v.polozky("ZIMA").unwrap(), ["m1"]);
        assert!(s.ziadosti.iter().all(|z| z.starts_with("strana")), "označenia z karty – bez detailov");
    }
    /// **H252 – dve krabičky s tým istým serverom S3:** A doplní označenia a pošle výsledky (aj „bez čísel“), zberač
    /// ich dá B – B sa na tie položky detailom nepýta; posun `zdiel=` na karte; semienko mení poradie doplnenia.
    #[test]
    fn h252_spolocna_pamat_nic_dvakrat() {
        use sklenik_korene::oznacenia_s3 as ko;
        let den = Den::novy(2026, 12, 12);
        let kluc = ko::kluc_servera("https://s3.doma");
        let mut a = Parovanie::default();
        let mut sa = server();
        do_konca(&mut a, &mut sa, &[], den);
        let detaily_a: Vec<String> =
            sa.ziadosti.iter().filter(|z| z.starts_with("detail")).cloned().collect();
        assert!(!detaily_a.is_empty());
        let t0 = std::time::Instant::now();
        let z = ko::ziadost_z_bajtov(&a.ziadost_zdielania(&kluc, t0).unwrap()).unwrap();
        // každý zodpovedaný detail ide ostatným (položka, ktorú server S3 už nepozná, nie)
        assert_eq!(z.nove.len(), a.pamat.values().filter(|x| x.den == den.dni()).count());
        assert!(!z.nove.is_empty());
        assert!(a.ziadost_zdielania(&kluc, t0 + Duration::from_secs(30)).is_none(), "odstup");
        // H254: doplnenie hotové, nič nečaká – ťahanie až po 45 min
        assert!(a.ziadost_zdielania(&kluc, t0 + ZDIELANIE_KAZDYCH).is_none(), "hotové – nie po 10 min");
        assert!(a.ziadost_zdielania(&kluc, t0 + ZDIELANIE_HOTOVE).is_some(), "ťahanie po 45 min");
        // zberač: súbor a odpoveď pre B od začiatku
        let subor: String = z.nove.iter().map(|o| ko::riadok_suboru(&kluc, o, "2026-12-12")).collect();
        let (dalej, v) = ko::odpoved_zo_suboru(subor.as_bytes(), &kluc, 0);
        let mut b = Parovanie { semienko: 12345, ..Default::default() };
        assert!(b.ziadost_zdielania(&kluc, t0).is_some(), "prvá výmena hneď");
        let (nove, _) = b.prijmi_zdielane(&ko::odpoved_do_bajtov(dalej, &v)).unwrap();
        assert_eq!(nove, z.nove.len());
        let mut sb = server();
        do_konca(&mut b, &mut sb, &[], den);
        let detaily_b = sb.ziadosti.iter().filter(|x| x.starts_with("detail")).count();
        assert_eq!(
            detaily_b,
            detaily_a.len() - z.nove.len(),
            "B sa pýta len na to, čo A nezistila: {:?}",
            sb.ziadosti
        );
        assert!(b.text_pamate().contains(&format!("zdiel={kluc}:{dalej}")));
        // prijaté označenia sa nepočítajú do denného limitu (deň 0)
        assert_eq!(b.pamat.values().filter(|z| z.den == den.dni()).count(), 0);
    }

    /// **H252:** starý riadok `dopln=` (staršia verzia ho písala aj pri limite a vzdaní) doplnenie dnes nezastaví;
    /// `hotovo=` áno, `limit=` tiež (len v ten deň).
    #[test]
    fn h252_stary_riadok_dopln_nezastavi() {
        let den = Den::novy(2026, 12, 12);
        let mut p = Parovanie::default();
        p.nacitaj(Some(&format!("v1\ndopln={}\n", den.dni())));
        assert!(p.treba_doplnit(den), "starý dopln= sa nečíta");
        let mut p = Parovanie::default();
        p.nacitaj(Some(&format!("v1\nhotovo={}\n", den.dni())));
        assert!(!p.treba_doplnit(den));
        let mut p = Parovanie::default();
        p.nacitaj(Some(&format!("v1\nlimit={}\n", den.dni())));
        assert!(!p.treba_doplnit(den) && p.treba_doplnit(Den::novy(2026, 12, 13)));
        // denný limit sa zapíše ako limit=, nie hotovo=
        let mut p = Parovanie::default();
        let mut po = PoKroku::default();
        p.dokonci_doplnenie(den, 5, &mut po);
        let t = po.pamat.unwrap();
        assert!(t.contains(&format!("limit={}", den.dni())) && !t.contains("hotovo="), "{t}");
    }

    /// **H237** (denník 02 X96 Max Plus 12. 12. 01:54 – „párovanie vzdané po 5 chybách servera (sieť nedostupná),
    /// znova zajtra“): po prvej chybe pokus o minútu, po ďalších za sebou o 10 min (najviac 6× za hodinu), dlhší
    /// odklad servera platí; párovanie sa **nevzdáva** – po návrate siete pokračuje v ten istý deň; do denníka 1. a 2.
    /// chyba, potom raz za hodinu.
    #[test]
    fn h237_chyba_siete_nevzdava() {
        let c = ciele();
        let den = Den::novy(2026, 12, 11);
        let mut s = server();
        s.chyb = 2;
        let mut p = Parovanie::default();
        let po = p.krok(&mut s, &c, den);
        assert_eq!(p.odklad, Some(ODKLAD_PO_CHYBE));
        assert!(
            po.riadky.iter().any(|r| r.contains("chyba servera (sieť), chýb za sebou 1, ďalší pokus o 60 s")),
            "{po:?}"
        );
        let po = p.krok(&mut s, &c, den);
        assert_eq!(p.odklad, Some(ODKLAD_PO_VYPADKU));
        assert!(po.riadky.iter().any(|r| r.contains("chýb za sebou 2, ďalší pokus o 600 s")), "{po:?}");
        p.krok(&mut s, &c, den);
        assert_eq!((p.odklad, p.chyb), (None, 0));
        // dlhý výpadok (8 h = 48 pokusov): nevzdá sa, fáza ostáva, riadky len 1., 2. a raz za hodinu
        let mut s = server();
        s.chyb = 48;
        let mut p = Parovanie::default();
        let mut riadkov = 0;
        for _ in 0..48 {
            let po = p.krok(&mut s, &c, den);
            riadkov += po.riadky.iter().filter(|r| r.contains("chyba servera")).count();
            assert!(po.pamat.is_none() && po.vysledok.is_none(), "{po:?}");
            assert!(p.odklad.is_some_and(|d| d <= ODKLAD_PO_VYPADKU));
        }
        assert!(p.bezi() && p.treba(den, kluc_cielov(&c)));
        assert_eq!(riadkov, 2 + 46 / POKUSOV_ZA_HODINU as usize, "1., 2. a potom raz za hodinu");
        assert!(ODKLAD_PO_VYPADKU * POKUSOV_ZA_HODINU <= Duration::from_secs(3600), "najviac 6× za hodinu");
        // odklad servera (Retry-After) dlhší ako 10 min platí
        let mut sr = server();
        sr.retry_po = Some(Duration::from_secs(1800));
        sr.chyb = 1;
        let mut p2 = Parovanie::default();
        p2.krok(&mut sr, &c, den);
        assert_eq!(p2.odklad, Some(Duration::from_secs(1800)));
        // sieť späť – párovanie dokončí ešte v ten istý deň
        let kroky = cele(&mut p, &mut s, &c, den);
        let v = kroky.last().unwrap().vysledok.clone().expect("výsledok v ten istý deň");
        assert_eq!(v.polozky("ZIMA").unwrap(), ["m1", "s1", "m2", "m4"]);
        assert!(!kroky.iter().flat_map(|k| &k.riadky).any(|r| r.contains("vzdané")));
    }

    /// **H237:** výpadok siete počas doplnenia označení: osamotená chyba preskočí položku (H226 – stále chybná
    /// položka nezastaví doplnenie), ďalšie chyby za sebou nie – tá istá položka sa skúsi znova po odklade.
    #[test]
    fn h237_vypadok_pri_doplneni_nepreskakuje() {
        let den = Den::novy(2026, 12, 11);
        let mut s = Server {
            filmy: vec![
                polozka("m1", "movie", "A", 1990, ""),
                polozka("m2", "movie", "B", 1991, ""),
                polozka("m3", "movie", "C", 1992, ""),
            ],
            ..Default::default()
        };
        for (id, n) in [("m1", 1), ("m2", 2), ("m3", 3)] {
            s.detaily
                .insert(id.into(), format!(r#"{{"id":"{id}","kind":"movie","title":"X","tmdb_id":{n}}}"#));
        }
        s.chyb_detailu = 3;
        let mut p = Parovanie::default();
        p.nacitaj(None);
        let _ = do_konca(&mut p, &mut s, &[], den);
        let detaily: Vec<&String> = s.ziadosti.iter().filter(|z| z.starts_with("detail")).collect();
        assert_eq!(detaily, ["detail m1", "detail m2", "detail m2", "detail m2", "detail m3"]);
        assert_eq!(p.zapamatane().filter(|(_, o)| !o.ziadne()).count(), 2, "m1 zajtra");
        assert!(!p.bezi() && p.treba(den.posun(1), kluc_cielov(&[])));
    }

    /// **H380 (kontrola – [F] pri zmene servera ostanú sloty na karte):** pamäť nesie riadok `server=`; iný server ju
    /// nepoužije (výsledok aj pamäť označení preč), ten istý áno, slot staršej verzie bez riadku ako doteraz.
    #[test]
    fn h380_pamat_len_pre_svoj_server() {
        let den = Den::novy(2026, 12, 23);
        let a = sklenik_korene::oznacenia_s3::kluc_servera("http://10.0.0.5:8096");
        let b = sklenik_korene::oznacenia_s3::kluc_servera("http://10.0.0.6:8096");
        let mut p = Parovanie { server: Some(a.clone()), ..Default::default() };
        p.vysledok = Some(Sparovane {
            den: den.dni(),
            kluc: 7,
            zoznamy: vec![("ZIMA".into(), vec!["m1".into()])],
            ..Default::default()
        });
        p.pamat
            .insert("m1".into(), Zapamatane { oznacenia: Oznacenia { tmdb: Some(771), imdb: None }, den: 1 });
        let t = p.pamat_na_text();
        assert!(t.starts_with(&format!("v1\nserver={a}\n")), "{t}");
        let mut iny = Parovanie::default();
        assert!(iny.nacitaj_pre_server(Some(&t), Some(&b)), "iný server");
        assert!(iny.vysledok().is_none() && iny.zapamatane().count() == 0 && iny.nacitane);
        assert_eq!(iny.server.as_deref(), Some(b.as_str()));
        let mut ten = Parovanie::default();
        assert!(!ten.nacitaj_pre_server(Some(&t), Some(&a)));
        assert_eq!(ten.vysledok().and_then(|v| v.pocet("ZIMA")), Some(1));
        assert_eq!(ten.zapamatane().count(), 1);
        // staršia verzia (bez riadku server=) a neznámy server – ako doteraz
        let stary = t.replace(&format!("server={a}\n"), "");
        let mut st = Parovanie::default();
        assert!(!st.nacitaj_pre_server(Some(&stary), Some(&b)));
        assert!(st.vysledok().is_some());
        let mut bez = Parovanie::default();
        assert!(!bez.nacitaj_pre_server(Some(&t), None));
        assert!(bez.vysledok().is_some());
    }

    #[test]
    fn h214_pamat_na_karte_odolna() {
        let (v, m) = pamat_z_textu(
            "v1\nden=20433\nkluc=00000000000000ff\nz=ZIMA\ta\tb\nz=zle meno\tx\no=a\t771\ttt0099785\t20433\n\
             o=b\t-\t-\t20400\no=\tx\ty\t1\nzly\n",
        );
        let v = v.unwrap();
        assert_eq!((v.den, v.kluc, v.zoznamy.len(), v.pocet("ZIMA")), (20433, 255, 1, Some(2)));
        assert_eq!((m.len(), m["a"].oznacenia.tmdb), (2, Some(771)));
        assert!(m["b"].oznacenia.ziadne());
        assert_eq!(pamat_z_textu("v2\nden=1\nkluc=1\n").0, None, "iná verzia");
        assert_eq!(pamat_z_textu("v1\nz=ZIMA\ta\n").0, None, "bez dňa a kľúča");
    }

    /// **H392 (vlastník 23. 12. 19:38–19:40 – X96, obraz pre používateľa s označeniami H384: zoznamy až 1 min 45 s po
    /// spárovaní):** položky zoznamov hneď z pamäte označení – prvý krok bez žiadosti na server, výsledok relácii
    /// (zoznamy sa ešte hľadajú, na kartu nie); TMDB 5 je v pamäti dvakrát (film aj seriál – druh pamäť nepozná) –
    /// nevedno, počká na knižnicu. Po celej knižnici položka, ktorá v knižnici už nie je (x9), vypadne; konečný
    /// výsledok ako doteraz (H214). Denník len počty a čas.
    #[test]
    fn h392_polozky_z_oznaceni_pred_stranami_kniznice() {
        let c = ciele();
        let den = Den::novy(2026, 12, 23);
        let mut s = server();
        let mut p = Parovanie::default();
        p.nacitaj(Some(
            "v1\no=m1\t771\ttt0099785\t0\no=s1\t1399\t-\t0\no=x9\t109445\t-\t0\no=fz\t5\t-\t0\no=sz\t5\t-\t0\n",
        ));
        assert!(p.hlada_sa(&c), "výsledok ešte nie je");
        p.cas = Some((Duration::from_millis(812), true));
        let po = p.krok(&mut s, &c, den);
        assert!(s.ziadosti.is_empty(), "položky z označení bez žiadosti: {:?}", s.ziadosti);
        let v = po.vysledok.clone().expect("rýchly výsledok hneď");
        assert!(po.predbezny && po.pamat.is_none(), "rýchly – na kartu nie");
        assert_eq!(v.polozky("ZIMA").unwrap(), ["m1", "s1", "x9"]);
        assert_eq!(v.polozky("VIANOCE").unwrap(), ["m1"]);
        assert_eq!(v.hlada, ["ZIMA", "VIANOCE"]);
        assert!(p.hlada_sa(&c) && p.bezi());
        let r = po.riadky.iter().find(|r| r.contains("hneď")).expect("riadok názvov");
        assert!(
            r.contains("názvy 2 hneď (hľadá sa 2); z označení 4 položiek za 812 ms od spárovania"),
            "{r}"
        );
        for zakazane in ["m1", "771", "ZIMA", "Sám"] {
            assert!(!po.riadky.iter().any(|r| r.contains(zakazane)), "{zakazane} v {:?}", po.riadky);
        }
        assert!(!format!("{v:?}").contains("m1") && format!("{v:?}").contains("hľadá sa 2"));
        assert!(!p.text_pamate().contains("z=ZIMA"), "rýchly výsledok na kartu nie");
        // strany knižnice → výsledok po celej knižnici: x9 vypadol, m4 a m3 podľa názvu a roku; nič sa nehľadá
        let kroky = cele(&mut p, &mut s, &c, den);
        assert_eq!(
            s.ziadosti[..4],
            ["strana movie -", "strana movie 2", "strana movie 4", "strana series -"]
        );
        let po_kniznici = kroky.iter().find_map(|k| k.vysledok.clone()).expect("po knižnici");
        assert!(po_kniznici.hlada.is_empty());
        assert_eq!(po_kniznici.polozky("ZIMA").unwrap(), ["m1", "s1", "m4", "m3"]);
        assert!(!p.hlada_sa(&c));
        let posledny = kroky.last().unwrap();
        assert_eq!(posledny.vysledok.as_ref().unwrap().polozky("ZIMA").unwrap(), ["m1", "s1", "m2", "m4"]);
        assert!(posledny.pamat.as_ref().unwrap().contains("z=ZIMA\tm1\ts1\tm2\tm4"), "konečný na kartu");
        let riadky: Vec<&String> = kroky.iter().flat_map(|k| &k.riadky).collect();
        assert!(
            riadky.iter().any(|r| r.contains("predbežný výsledok") && r.contains("ms od spárovania")),
            "{riadky:?}"
        );
    }

    /// **H392 (vlastník 23. 12. 19:40: „…nech sa to priebežne tam aktualizuje“):** kým sa zoznam hľadá, výsledok aj
    /// počas strán knižnice – hneď po novej pamäti označení (obraz pre používateľa prevzatý počas párovania) a po
    /// [`PRIEBEZNE_PO_STRANACH`] stranách (titul podľa názvu z načítanej časti knižnice), len zmenený; potom po celej
    /// knižnici (nič sa nehľadá).
    #[test]
    fn h392_priebezne_pocas_stran_a_nova_pamat() {
        let c = tz::verejne_z_textov("ZLATY | Zlatý | stále\n", |_| {
            Some("film | tmdb:- | imdb:- | Alfa | 2000\nfilm | tmdb:42 | imdb:- | Beta | 2000\n")
        })
        .viditelne();
        let mut filmy: Vec<String> =
            (0..24).map(|i| polozka(&format!("x{i}"), "movie", &format!("Iný {i}"), 1980, "")).collect();
        filmy.insert(14, polozka("alfa", "movie", "Alfa", 2000, ""));
        filmy.push(polozka("b42", "movie", "Beta po anglicky", 2000, ""));
        let mut s = Server { filmy, na_stranu: 1, ..Default::default() };
        let den = Den::novy(2026, 12, 23);
        let mut p = Parovanie::default();
        p.nacitaj(None);
        let (mut vysledky, mut riadky) = (Vec::new(), Vec::new());
        for krok in 0..80 {
            if krok == 3 {
                // H384: údaje z obrazu pre používateľa prevzaté počas párovania – nová pamäť označení
                let t = p.text_pamate() + "o=b42\t42\t-\t0\n";
                p.nacitaj(Some(&t));
            }
            let po = p.krok(&mut s, &c, den);
            riadky.extend(po.riadky.clone());
            if let Some(v) = &po.vysledok {
                vysledky.push((s.ziadosti.len(), v.polozky("ZLATY").unwrap().join(","), !v.hlada.is_empty()));
            }
            if po.pamat.is_some() {
                break;
            }
        }
        assert_eq!(
            vysledky,
            [
                (4, "b42".to_string(), true),
                (20, "alfa,b42".to_string(), true),
                (27, "alfa,b42".to_string(), false)
            ],
            "{riadky:?}"
        );
        assert!(riadky.iter().any(|r| r.contains("názvy 1 hneď (hľadá sa 1); z označení 0 položiek")));
        assert!(
            riadky.iter().any(|r| r.contains("priebežne počas knižnice: položiek 1 (z označení 1), strán 4"))
        );
        assert!(
            riadky
                .iter()
                .any(|r| r.contains("priebežne počas knižnice: položiek 2 (z označení 1), strán 20"))
        );
    }

    /// **H392:** denné párovanie – zoznamy z posledného výsledku po celej knižnici sa nemenia (obsah otvoreného zoznamu
    /// neskáče), rýchly výsledok len pre nový zoznam (tu stály zo staršej verzie bez neho); keď nič nové nie je, prvý
    /// krok ide rovno na stranu knižnice ako doteraz.
    #[test]
    fn h392_denne_parovanie_zoznamy_z_karty_bez_zmeny() {
        let c = tz::verejne_z_textov("ZIMA | Zima | 1.12.–jar-1\nZLATY | Zlatý | stále\n", |m| match m {
            "ZIMA" => Some("film | tmdb:771 | imdb:- | Sám doma | 1990\n"),
            _ => Some("film | tmdb:109445 | imdb:- | Ľadové kráľovstvo | 2013\n"),
        })
        .viditelne();
        let den = Den::novy(2026, 12, 23);
        let karta = format!(
            "v1\nden={}\nkluc={:016x}\nz=ZIMA\tm1\no=m1\t771\t-\t1\no=m2\t109445\t-\t1\n",
            den.dni() - 1,
            kluc_cielov(&c[..1])
        );
        let mut p = Parovanie::default();
        p.nacitaj(Some(&karta));
        assert!(p.hlada_sa(&c), "Zlatý vo výsledku nie je – hľadá sa");
        let mut s = server();
        let po = p.krok(&mut s, &c, den);
        assert!(s.ziadosti.is_empty());
        let v = po.vysledok.expect("rýchly");
        assert_eq!(v.polozky("ZIMA").unwrap(), ["m1"], "Zima z posledného výsledku bez zmeny");
        assert_eq!(v.polozky("ZLATY").unwrap(), ["m2"], "Zlatý z pamäte označení");
        assert_eq!(v.hlada, ["ZLATY"], "Zima z posledného výsledku – nehľadá sa");
        assert!(
            p.text_pamate().contains("z=ZIMA\tm1\n") && !p.text_pamate().contains("z=ZLATY"),
            "na karte starý"
        );
        let kroky = cele(&mut p, &mut s, &c, den);
        let v = kroky.last().unwrap().vysledok.clone().unwrap();
        assert_eq!(v.polozky("ZLATY").unwrap(), ["m2"]);
        assert!(v.hlada.is_empty() && !p.hlada_sa(&c));
        // ďalší deň – oba zoznamy vo výsledku: bez rýchleho výsledku, prvý krok rovno strana knižnice
        let mut p2 = Parovanie::default();
        p2.nacitaj(Some(kroky.last().unwrap().pamat.as_ref().unwrap()));
        let mut s2 = server();
        let po = p2.krok(&mut s2, &c, den.posun(1));
        assert_eq!(s2.ziadosti, ["strana movie -"]);
        assert!(po.vysledok.is_none() && !po.riadky.iter().any(|r| r.contains("hneď")));
    }

    /// **H392:** pamäť označení druh nepozná a TMDB má pre filmy a seriály oddelené číslovanie: IMDb rozhodne vždy;
    /// TMDB len keď je jediná zhoda, alebo jediná so známym druhom (súhrn z karty či detailu); dva neznáme (film aj
    /// seriál s tým istým číslom) – nevedno. Položky už v načítanej časti knižnice index nemá (overí ich knižnica).
    #[test]
    fn h392_index_oznaceni_druh_a_dvojznacnost() {
        let o = |tmdb: Option<u64>, imdb: Option<&str>| Zapamatane {
            oznacenia: Oznacenia { tmdb, imdb: imdb.map(str::to_string) },
            den: 0,
        };
        let pamat: HashMap<String, Zapamatane> = [
            ("f603", o(Some(603), Some("tt0133093"))),
            ("s603", o(Some(603), None)),
            ("f7", o(Some(7), None)),
            ("s7", o(Some(7), None)),
            ("k1", o(Some(11), None)),
        ]
        .into_iter()
        .map(|(id, z)| (id.to_string(), z))
        .collect();
        let mut suhrny = HashMap::new();
        let (st, _, _) = lyra_s3::typy::rozober_stranu_s_oznaceniami(
            br#"{"items":[{"id":"s7","kind":"series","title":"S","year":2000}]}"#,
        )
        .unwrap();
        for x in st.polozky {
            suhrny.insert(x.id.clone(), x);
        }
        let t = |r: &str| tz::titul_z_riadku(r).unwrap().unwrap();
        let v_kniznici: HashSet<&str> = ["k1"].into_iter().collect();
        let ix = IndexOznaceni::novy(&pamat, &v_kniznici);
        assert_eq!(
            ix.najdi(&t("film | tmdb:603 | imdb:tt0133093 | M | 1999"), &suhrny),
            Some("f603"),
            "IMDb"
        );
        assert_eq!(
            ix.najdi(&t("film | tmdb:603 | imdb:- | M | 1999"), &suhrny),
            None,
            "dva neznáme – nevedno"
        );
        assert_eq!(
            ix.najdi(&t("film | tmdb:7 | imdb:- | A | 2000"), &suhrny),
            Some("f7"),
            "seriál podľa súhrnu nie"
        );
        assert_eq!(ix.najdi(&t("serial | tmdb:7 | imdb:- | S | 2000"), &suhrny), Some("s7"), "známy druh");
        assert_eq!(
            ix.najdi(&t("film | tmdb:11 | imdb:- | K | 2000"), &suhrny),
            None,
            "už v knižnici – overí knižnica"
        );
        assert_eq!(ix.najdi(&t("film | tmdb:- | imdb:- | M | 1999"), &suhrny), None, "bez označení nič");
    }
}

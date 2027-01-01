//! **Nastavenia systému** TV krabičky (A #22 7439640333): **Jazyk a oblasť** (jazyk prostredia, kalendár mien,
//! ukážka formátu dátumu a čísel), **Obraz** (režim – rozlíšenie a obnovovanie zo zoznamu od hostiteľa, veľkosť
//! písma, televízor), **Zvuk** (výstup), **Sieť** (pripojenie a adresa – len informácia), **Zdroje** (doplnky LÝRY,
//! zdroje IPTV – otvoria ich obrazovky) a **O systéme** (verzia, krabička, teplota procesora).
//!
//! Obrazovka nič neukladá: vráti príkaz ([`PrikazSystemu`]), hostiteľ (KLÍČ) ho uloží na kartu alebo vykoná (režim
//! obrazu cez KMS, výstup zvuku) a pošle nové údaje ([`UdalostSystemu::Udaje`]); zmenu veľkosti písma oznámi novou
//! stupnicou ([`UdalostSystemu::Stupnica`]), zmenu jazyka novým `Vzhlad` pri kreslení.
//!
//! Pohyb ako v nastaveniach servera médií S3: hore a dole po riadkoch (nadpisy skupín sa preskakujú, obrazovka sa
//! posúva), OK otvorí výber vpravo (šípky, OK vyberie, Späť alebo ◀ zavrie) alebo otvorí obrazovku zdroja; riadky
//! s informáciou sa dajú zamerať (aby sa k nim dalo posunúť), OK na nich nič nerobí. Späť zavrie nastavenia.
//!
//! **Potvrdenie rozlíšenia** (A #22 7440591009): po zmene režimu hostiteľ pošle [`UdalostSystemu::PotvrdRezim`]
//! s počtom sekúnd do návratu (každú sekundu nové číslo – obrazovka nemá časovač) a obrazovka ukáže okno
//! „Ponechať toto rozlíšenie?“ – **predvolene je zamerané Vrátiť** (pri čiernej obrazovke náhodné OK nesmie
//! potvrdiť; A 7441147745), ◀▶ prepína; OK na Ponechať vráti [`PrikazSystemu::PonechajRezim`], OK na Vrátiť alebo
//! Späť [`PrikazSystemu::VratRezim`]; keď čas vyprší, vráti režim hostiteľ a okno zavrie (`PotvrdRezim(None)`).
//!
//! **API tokeny** (H68, vlákno A – vlastník 7. 12. 19:06): skupina s riadkami **Zadať z telefónu alebo PC** (otvorí
//! obrazovku spárovania – [`crate::api_tokeny::ObrazovkaSparovania`]), **TMDB** a **služba sledovania** (meno z karty
//! od hostiteľa, inak „Služba sledovania“) so stavom „zadaný (…posledné 4 znaky)“ / „nezadaný“; OK otvorí výber
//! Zadať ovládačom / Odobrať. Pod skupinou poznámka o troch spôsoboch zadania (telefón alebo PC, súbor na karte,
//! zberač). Celý kľúč ani token obrazovka nikdy nemá – len masku od hostiteľa.
//!
//! **H170** (vlastník 9. 12. na 02, bod 38: „písmo o 1/3 menšie, všetko príliš veľké; čo najviac nastavení na
//! obrazovku; prázdne pruhy vľavo/vpravo/hore/dole = mrhanie priestorom; nastavenia môžu byť v 2 stĺpcoch“):
//! obrazovka má **vlastnú hustú stupnicu** ([`StupnicaTv::husta`] – písmo a rozloženie × 2/3, veľkosť písma
//! používateľa ju mení ako ostatné obrazovky), okraje po **bezpečnú plochu akcie** (3,5 %) a skupiny v **dvoch
//! stĺpcoch**, keď je stĺpec dosť široký ([`NastaveniaSystemu::stlpcov`]) – skupina sa nedelí, stĺpce sú vyvážené
//! (najnižší vyšší stĺpec), poradie po stĺpcoch. Hore a dole idú po riadkoch v tomto poradí (z konca prvého stĺpca
//! na začiatok druhého), ◀ ▶ prejdú do susedného stĺpca na najbližší riadok. Výber hodnoty sa otvorí **na mieste
//! druhého stĺpca** (ten sa medzitým nekreslí); pri jednom stĺpci vpravo ako doteraz.
//!
//! **Priestorový zvuk do TV** (H239, skupina Zvuk): **Automaticky** – AC-3 a E-AC-3 idú do televízora priechodom
//! (IEC 61937), keď ho televízor podľa EDID vie, inak náš dekodér a stereo; **Len stereo** – vždy náš dekodér
//! a stereo (televízor, ktorý tok prijme a hrá ticho – krabička to nezistí). Riadok s jednoriadkovou poznámkou len
//! keď ho hostiteľ ponúkne ([`UdajeSystemu::priestorovy_zvuk`] – televízor priechod podľa EDID vie); hostiteľ voľbu
//! uloží ako `zvuk_vystup=` v SKLENIK.TXT ([`PrikazSystemu::PriestorovyZvuk`]).
//!
//! **Vyrovnanie hlasitosti filmov** (H504, skupina Zvuk): Vypnuté · Automaticky · Vždy; hudba v LÝRE má svoje. Keď
//! smie ísť AC-3 priamo do televízora, poznámka povie, že ten sa nevyrovnáva.
//!
//! **Ostrosť rozhrania pri 4K** (H49, vlastník 6. 12. 16:47 – rozhranie dynamické pre FHD aj 4K): riadok v skupine
//! Obraz, len keď ho hostiteľ ponúkne ([`UdajeSystemu::ostrost_4k`] – doska zvládne 4K a televízor ho ponúka).
//! **Úsporná (1080p)** – rozhranie sa kreslí v 1920 × 1080 a na 3840 × 2160 ho zväčší obvod obrazu (4× menej bodov
//! na kreslenie aj čítanie z pamäte – chladnejšie); **Ostrá (4K)** – kreslí sa v plnom rozlíšení (mierka 2).
//!
//! **Kvalita filmov IPTV** (H409, vlastník 24. 12.: film IPTV „predvolene najviac FHD, voľbu 4K si zapne
//! používateľ“): riadok v skupine Zdroje pod Zdrojmi IPTV – **Full HD (predvolené) / 4K, ak je k dispozícii** (H408),
//! len keď ho hostiteľ ponúkne ([`UdajeSystemu::iptv_kvalita_4k`] – karta je); hostiteľ voľbu zapíše do slotu karty
//! `IPTV/kvalita`, z ktorého číta prehrávač filmov IPTV aj webová stránka nastavení. Voľba „Spustiť stanicu
//! automaticky“ (H253) sem nepribudla: ďalší riadok by sa na 02 pri bežnom písme nezmestil bez posunu (H174).
//!
//! **Pamätať polohu IPTV** (H441, vlastník 25. 12. 4:12: „daj nastavenie do IPTV nastavení, že sa to dá vypnúť, toto
//! by teraz bolo zapnuté“): v Základných v skupine Filmy a televízia pod Kvalitou filmov IPTV – **Zapnuté
//! (predvolené) / Vypnuté** a úkon **Vymazať zapamätané polohy** (voľba ostane). Len keď ho hostiteľ ponúkne
//! ([`UdajeSystemu::iptv_pamatat_polohu`] – karta je); vlastná pamäť IPTV, nie Pokračovať servera médií.
//!
//! **H422 – Základné a Rozšírené nastavenia** (bod 7 posudku Fable 25. 12.: husté dve kolóny písmom 16–18 bodov,
//! bežné voľby pomiešané s odbornými): obrazovka má dve stránky ([`StrankaSystemu`]).
//! - **Základné** (to, čo potrebuje rodina) – v **bežnej stupnici obrazoviek TV** (text [`StupnicaTv::text`] – pri
//!   referenčnom televízore 18,5′, nad hranicou čitateľnosti 16′; nadpisy skupín a poznámky popis 15,9′), nie
//!   v hustej: Jazyk a oblasť (jazyk, kalendár mien), Obraz (veľkosť písma, okraje TV, vzhľad obdobia, počasie na
//!   Domove), Zvuk (výstup, keď je na výber, a priestorový zvuk v jednoduchej podobe Automaticky / Len stereo),
//!   Šetrič obrazovky, Filmy a televízia (kvalita filmov IPTV, server médií po štarte), O systéme stručne (verzia,
//!   vypnúť krabičku) a na konci jedna položka **„Rozšírené nastavenia ›“**. Keď sa riadky nezmestia, obrazovka
//!   sa posúva (menej riadkov, väčšie písmo).
//! - **Rozšírené** (odborné voľby) – v hustej stupnici a stĺpcoch ako doteraz (H170, H174): formát, rozlíšenie,
//!   ostrosť pri 4K, televízor, výstup zvuku (len informácia pri jednom), **„Vždy AC-3 do TV“** (tretia voľba
//!   priestorového zvuku H331 ako samostatný riadok Vypnuté / Zapnuté), sieť, zdroje (server médií, doplnky, zdroje
//!   IPTV), API tokeny, O systéme (krabička, hlásenia chýb, teplota, kópia systému, vety TMDB a Wikidata).
//!
//! OK na „Rozšírené nastavenia“ otvorí Rozšírené (zameraný riadok, ktorý tam bol zameraný naposledy, inak prvý);
//! **Späť** z Rozšírených vráti Základné so zameraním na „Rozšírené nastavenia“, Späť zo Základných zavrie
//! Nastavenia. Nič sa neodstránilo a príkazy pre hostiteľa ([`PrikazSystemu`]) aj uložené kľúče ostávajú – hostiteľ
//! o stránkach nevie.

use crate::api_tokeny::DruhApi;
use crate::kreslenie::Vzhlad;
use crate::napoveda::{self, Tlacidlo};
use crate::navigacia::Obdlznik;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use crate::vzhlad_obdobia::VolbaVzhladu;
use lyra_ladenie::vyrovnanie_filmu::Rezim;
use orchidea_lokalizacia::klavesnica::Rozlozenie;
use orchidea_lokalizacia::{KalendarMien, cislo, datum_cislami};
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{OkrajeTv, R_VELKE, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};

const W: f32 = 1920.0;
const H: f32 = 1080.0;

/// Režim obrazu, ktorý televízor ponúka (z EDID; zoznam zostaví hostiteľ).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RezimObrazu {
    pub sirka: u16,
    pub vyska: u16,
    /// obnovovanie v tisícinách Hz (60 000 = 60 Hz, 59 940 = 59,94 Hz)
    pub obnovovanie_mhz: u32,
    /// odporúčaný režim televízora (prvý podrobný časovač EDID)
    pub odporucany: bool,
}

/// H49: ako ostro sa kreslí rozhranie v režime 4K (3840 × 2160).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OstrostRozhrania {
    /// rozhranie v 1920 × 1080, zväčší ho obvod obrazu (predvolené – chladný systém)
    #[default]
    Usporna,
    /// rozhranie v plnom rozlíšení režimu
    Ostra,
}

impl OstrostRozhrania {
    pub const VSETKY: [OstrostRozhrania; 2] = [OstrostRozhrania::Usporna, OstrostRozhrania::Ostra];

    fn kluc(self) -> &'static str {
        match self {
            OstrostRozhrania::Usporna => "nastavenia.ostrost.usporna",
            OstrostRozhrania::Ostra => "nastavenia.ostrost.ostra",
        }
    }
}

/// Druh výstupu zvuku.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhVystupu {
    Hdmi,
    Analogovy,
    Opticky,
}

/// Výstup zvuku, ktorý krabička má.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VystupZvuku {
    pub druh: DruhVystupu,
    /// doplnok od hostiteľa (napríklad meno televízora z EDID); prázdne = len druh
    pub meno: String,
}

/// Pripojenie do siete (len informácia).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Pripojenie {
    #[default]
    Ziadne,
    Ethernet {
        rychlost_mbit: Option<u32>,
    },
    Wifi {
        siet: String,
        /// sila signálu 0–100 %
        signal: Option<u8>,
    },
}

/// Druh šetriča obrazovky.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DruhSetrica {
    /// čierna plocha, tlmený kvet, hodiny, dátum a meniny
    #[default]
    NocnaOrchidea,
    /// fotky rodiny z karty (`ORCHIDEA/ALBUM/`, tv::album)
    Album,
    /// **H173 (vlastník 9. 12., bod 44):** čierna obrazovka – nič sa nekreslí, obraz zhasne po „Zapnúť po“
    Cierna,
    /// **H216 (vlastník 9. 12., bod 41b):** pozadia filmov zo servera médií na celú obrazovku – len tie, ktoré
    /// krabička už má v pamäti plagátov (počas šetriča žiadna sieť), s popisom „Názov (rok)“
    FilmyS3,
    /// **H216 (bod 41d):** striedanie šetričov zo sady [`NastaveniaSetrica::striedat`] – album len ak sú fotky
    Striedat,
    /// **H240 (vlastník 12. 12. 09:09):** fotky Slovenska z Wikimedia Commons (voľné licencie) – krabička si ich
    /// stiahne sama v pokoji na kartu (balík `slovensko`), orez na celú obrazovku, popis „Foto: autor · licencia“
    FotkySlovensko,
    /// **H240:** satelitné snímky krajín – Zem z vesmíru (NASA, ESA, Copernicus Sentinel na Commons; balík
    /// `zem-z-vesmiru`)
    FotkyZem,
    /// **H241 (vlastník 12. 12.):** svetové maliarstvo – voľné diela (public domain) z otvorených múzeí bez kľúča
    /// (The Met, Art Institute of Chicago, Cleveland Museum of Art; balík `svetove-maliarstvo`), celé dielo bez
    /// orezu na tmavom pozadí, popis „Autor – Názov (rok) · Galéria · Voľné dielo“
    SvetoveMaliarstvo,
    /// **H241:** slovenské umenie – voľné diela z Webu umenia (SNG a slovenské galérie) a fotky sôch a architektúry
    /// z Wikimedia Commons s voľnou licenciou (balík `slovenske-umenie`)
    SlovenskeUmenie,
}

impl DruhSetrica {
    /// H173: druhy v poradí výberu na obrazovke (H216: aj Filmy a Striedať – Čierna obrazovka ostáva posledná).
    pub const VSETKY: [DruhSetrica; 9] = [
        DruhSetrica::NocnaOrchidea,
        DruhSetrica::Album,
        DruhSetrica::FilmyS3,
        DruhSetrica::FotkySlovensko,
        DruhSetrica::FotkyZem,
        DruhSetrica::SvetoveMaliarstvo,
        DruhSetrica::SlovenskeUmenie,
        DruhSetrica::Striedat,
        DruhSetrica::Cierna,
    ];

    /// **H216:** druhy, ktoré sa dajú striedať (v poradí striedania) – Čierna obrazovka nie (nemá zmysel ju
    /// striedať), Striedať samo nie.
    /// H240: aj fotky (Slovensko, Zem z vesmíru). H241: aj umenie (Svetové maliarstvo, Slovenské umenie).
    pub const STRIEDATELNE: [DruhSetrica; 7] = [
        DruhSetrica::NocnaOrchidea,
        DruhSetrica::Album,
        DruhSetrica::FilmyS3,
        DruhSetrica::FotkySlovensko,
        DruhSetrica::FotkyZem,
        DruhSetrica::SvetoveMaliarstvo,
        DruhSetrica::SlovenskeUmenie,
    ];

    /// **H240:** balík obrázkov šetriča (meno v `setrice/BALIKY.TXT` – priečinok `ORCHIDEA/PAMAT/SETRICE/<balík>/`);
    /// `None` = šetrič bez balíka. Nový šetrič s obrázkami z voľných zdrojov (H241) = nový druh a riadok tu.
    pub fn balik(self) -> Option<&'static str> {
        match self {
            DruhSetrica::FotkySlovensko => Some("slovensko"),
            DruhSetrica::FotkyZem => Some("zem-z-vesmiru"),
            DruhSetrica::SvetoveMaliarstvo => Some("svetove-maliarstvo"),
            DruhSetrica::SlovenskeUmenie => Some("slovenske-umenie"),
            _ => None,
        }
    }

    /// **H240:** druh šetriča podľa balíka ([`DruhSetrica::balik`]).
    pub fn z_balika(b: &str) -> Option<DruhSetrica> {
        DruhSetrica::VSETKY.into_iter().find(|d| d.balik() == Some(b))
    }

    fn kluc(self) -> &'static str {
        match self {
            DruhSetrica::NocnaOrchidea => "nastavenia.setric.nocna",
            DruhSetrica::Album => "nastavenia.setric.album",
            DruhSetrica::Cierna => "nastavenia.setric.cierna",
            DruhSetrica::FilmyS3 => "nastavenia.setric.filmy",
            DruhSetrica::Striedat => "nastavenia.setric.striedat",
            DruhSetrica::FotkySlovensko => "nastavenia.setric.fotky_slovensko",
            DruhSetrica::FotkyZem => "nastavenia.setric.fotky_zem",
            DruhSetrica::SvetoveMaliarstvo => "nastavenia.setric.maliarstvo",
            DruhSetrica::SlovenskeUmenie => "nastavenia.setric.slovenske_umenie",
        }
    }

    /// H216: krátke meno v hodnote riadku „Striedajú sa“ (Orchidea · Album · Filmy).
    fn kluc_kratky(self) -> &'static str {
        match self {
            DruhSetrica::Album => "nastavenia.setric.kratko.album",
            DruhSetrica::FilmyS3 => "nastavenia.setric.kratko.filmy",
            DruhSetrica::FotkySlovensko => "nastavenia.setric.kratko.slovensko",
            DruhSetrica::FotkyZem => "nastavenia.setric.kratko.zem",
            DruhSetrica::SvetoveMaliarstvo => "nastavenia.setric.kratko.maliarstvo",
            DruhSetrica::SlovenskeUmenie => "nastavenia.setric.kratko.umenie",
            _ => "nastavenia.setric.kratko.nocna",
        }
    }

    /// H216: bit druhu v [`SadaSetricov`] (len [`DruhSetrica::STRIEDATELNE`]).
    fn bit(self) -> u8 {
        match self {
            DruhSetrica::NocnaOrchidea => 1,
            DruhSetrica::Album => 2,
            DruhSetrica::FilmyS3 => 4,
            DruhSetrica::FotkySlovensko => 8,
            DruhSetrica::FotkyZem => 16,
            DruhSetrica::SvetoveMaliarstvo => 32,
            DruhSetrica::SlovenskeUmenie => 64,
            DruhSetrica::Striedat | DruhSetrica::Cierna => 0,
        }
    }
}

/// **H216 (vlastník 9. 12., bod 41d – „voľba, ktoré šetriče sa zaradia“):** sada šetričov, ktoré sa striedajú
/// (bity [`DruhSetrica::STRIEDATELNE`]); na obrazovke jedna z [`SETRIC_STRIEDAT`] (aspoň dva druhy).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SadaSetricov(pub u8);

impl SadaSetricov {
    /// Všetky striedateľné druhy (H240 aj fotky, H241 aj umenie) – len voľba v [`SETRIC_STRIEDAT`].
    pub const VSETKY: SadaSetricov = SadaSetricov(127);
    /// **Predvolená sada** (H246 S6, A 12. 12. 12:40): Orchidea · Album · Filmy ako pred H240 – fotky a umenie
    /// spúšťajú sťahovanie z internetu a zápis na kartu, preto len keď ich vlastník zvolí.
    pub const PREDVOLENA: SadaSetricov = SadaSetricov(7);

    /// Sada z druhov (iné ako striedateľné sa nezaradia).
    pub fn z_druhov(d: &[DruhSetrica]) -> SadaSetricov {
        SadaSetricov(d.iter().fold(0, |a, d| a | d.bit()))
    }

    pub fn obsahuje(self, d: DruhSetrica) -> bool {
        d.bit() != 0 && self.0 & d.bit() != 0
    }

    /// Druhy sady v poradí striedania.
    pub fn druhy(self) -> Vec<DruhSetrica> {
        DruhSetrica::STRIEDATELNE.into_iter().filter(|d| self.obsahuje(*d)).collect()
    }
}

impl Default for SadaSetricov {
    fn default() -> Self {
        SadaSetricov::PREDVOLENA
    }
}

/// **H216:** voľby riadku „Striedajú sa“ – každá dvojica a všetky tri (jeden druh = nie striedanie). **H240:**
/// všetko, pôvodné tri (Orchidea · Album · Filmy), obe fotky, Orchidea a fotky, Album a fotky. **H241:** všetko
/// (aj umenie), obe umenia, fotky a umenie, Orchidea a umenie; 31 (všetko pred H241) ostáva platná voľba.
pub const SETRIC_STRIEDAT: [SadaSetricov; 13] = [
    SadaSetricov(127),
    SadaSetricov(96),
    SadaSetricov(120),
    SadaSetricov(97),
    SadaSetricov(31),
    SadaSetricov(7),
    SadaSetricov(24),
    SadaSetricov(25),
    SadaSetricov(26),
    SadaSetricov(3),
    SadaSetricov(5),
    SadaSetricov(6),
    SadaSetricov(28),
];

/// **H216:** najviac riadkov skupiny Šetrič pri hocijakom druhu (návrh H185 §4.4 – nikdy viac ako pred H191: 6).
pub const NAJVIAC_RIADKOV_SETRICA: usize = 6;

/// Nastavenia šetriča obrazovky (A uloží na kartu, `/api/nastavenia` a Setup; vlastník 7. 12.).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NastaveniaSetrica {
    pub druh: DruhSetrica,
    /// po koľkých minútach nečinnosti
    pub po_min: u16,
    /// fotka albumu (H216: aj pozadie filmu, druh pri striedaní) každých … sekúnd; H216 aj 2 h – 1 týždeň
    /// ([`SETRIC_INTERVAL_S`] – vlastník 9. 12., bod 41c)
    pub interval_s: u32,
    /// krátke prelínanie fotiek (predvolene vypnuté – chladný systém)
    pub prelinanie: bool,
    /// hodiny a dátum fotky na albume
    pub hodiny: bool,
    /// **H216:** šetriče, ktoré sa striedajú (druh [`DruhSetrica::Striedat`])
    pub striedat: SadaSetricov,
}

/// **H238** (vlastník 11. 12.: „Filmy funguje perfektne – nechaj ho ako defaultný a defaultne nech sú tam aj hodiny,
/// dátum a názov“): predvolený druh **Filmy zo servera médií** s hodinami (pri filme aj dnešný dátum a názov) – nová
/// karta aj stará bez nastavení šetriča; uložená voľba vlastníka sa nemení. Bez pozadí v pamäti Nočná orchidea.
impl Default for NastaveniaSetrica {
    fn default() -> Self {
        NastaveniaSetrica {
            druh: DruhSetrica::FilmyS3,
            po_min: 10,
            interval_s: 30,
            prelinanie: false,
            hodiny: true,
            striedat: SadaSetricov::PREDVOLENA,
        }
    }
}

/// Voľby „Zapnúť po“ (min) a „Fotka každých“ (s). H173: aj 1 a 3 min (vlastník 9. 12. – šetrič sa dá vyskúšať).
pub const SETRIC_PO_MIN: [u16; 7] = [1, 3, 5, 10, 15, 30, 60];
/// H216 (vlastník 9. 12., bod 41c): aj 2 h, 6 h, 12 h, 1 deň a 1 týždeň – pri nich je obrázok (a pri striedaní aj
/// šetrič) určený časom (to isté obdobie = ten istý), mení sa na hranici obdobia.
/// Posledná voľba „Automaticky podľa obdobia“ ([`SETRIC_INTERVAL_OBDOBIE`], vlastník 10. 12.): obrázok sa mení
/// v tej istej chvíli ako vzhľad (Zimná, Vianočná, Jarná … orchidea – kalendár `lokalizacia::kalendar`, H201).
pub const SETRIC_INTERVAL_S: [u32; 11] =
    [10, 30, 60, 300, 900, 7_200, 21_600, 43_200, 86_400, 604_800, SETRIC_INTERVAL_OBDOBIE];
/// **H216:** „Automaticky podľa obdobia“ – zmena spolu so vzhľadom (na karte a v API kód `obdobie`).
pub const SETRIC_INTERVAL_OBDOBIE: u32 = u32::MAX;
/// H216: od tohto intervalu je obrázok určený obdobím (nie poradím od začiatku šetriča).
pub const SETRIC_DLHY_INTERVAL_S: u32 = 7_200;

/// **H191 (krok 1 návrhu H185 §4.4):** voľby riadku **„Na obrázku“** – (hodiny, prelínanie) v poradí výberu:
/// Hodiny · Hodiny a prelínanie · Bez hodín · Bez hodín, s prelínaním. Jeden riadok namiesto dvoch (Prelínanie,
/// Hodiny) – pri ďalších druhoch šetriča sa skupina nepredĺži. Ukladá sa ďalej do `prelinanie` a `hodiny`
/// (kľúče `setric_prelinanie`, `setric_hodiny` na karte, v API a v Zapisovači ostávajú – staršia aj novšia
/// verzia si rozumejú bez prevodu).
pub const SETRIC_NA_OBRAZKU: [(bool, bool); 4] = [(true, false), (true, true), (false, false), (false, true)];

/// **H191:** text voľby „Na obrázku“ pre (hodiny, prelínanie).
fn kluc_na_obrazku(hodiny: bool, prelinanie: bool) -> &'static str {
    match (hodiny, prelinanie) {
        (true, false) => "nastavenia.setric.na_obrazku.hodiny",
        (true, true) => "nastavenia.setric.na_obrazku.hodiny_prelinanie",
        (false, false) => "nastavenia.setric.na_obrazku.bez_hodin",
        (false, true) => "nastavenia.setric.na_obrazku.bez_hodin_prelinanie",
    }
}

/// **H216:** text voľby „Obrázok každých“ – sekundy, minúty, hodiny, 1 deň, 1 týždeň.
pub fn text_intervalu(j: Jazyk, sek: u32) -> String {
    let n = |k: &str, x: u32| texty::text_s(j, k, &[("n", &x.to_string())]);
    match sek {
        SETRIC_INTERVAL_OBDOBIE => texty::text(j, "nastavenia.setric.obdobie").to_string(),
        604_800 => texty::text(j, "nastavenia.setric.tyzden").to_string(),
        86_400 => texty::text(j, "nastavenia.setric.den").to_string(),
        s if s >= 3600 => n("nastavenia.setric.h", s / 3600),
        s if s >= 60 => n("nastavenia.setric.min", s / 60),
        s => n("nastavenia.setric.s", s),
    }
}

/// **H216:** text sady šetričov („Orchidea · Album · Filmy“); H241: všetky druhy = „Všetky“ (7 mien sa nezmestí).
pub fn text_sady(j: Jazyk, s: SadaSetricov) -> String {
    if s == SadaSetricov::VSETKY {
        return texty::text(j, "nastavenia.setric.kratko.vsetky").to_string();
    }
    s.druhy().iter().map(|d| texty::text(j, d.kluc_kratky())).collect::<Vec<_>>().join(" · ")
}

impl RiadokSystemu {
    /// **H216:** riadok skupiny Šetrič (skúška: najviac [`NAJVIAC_RIADKOV_SETRICA`] pri každom druhu).
    pub fn je_setric(self) -> bool {
        matches!(
            self,
            RiadokSystemu::SetricDruh
                | RiadokSystemu::SetricPo
                | RiadokSystemu::SetricInterval
                | RiadokSystemu::SetricNaObrazku
                | RiadokSystemu::SetricUkazka
                | RiadokSystemu::SetricStriedat
                | RiadokSystemu::SetricBaliky
                | RiadokSystemu::AlbumSukromne
        )
    }
}

impl NastaveniaSetrica {
    /// **H191:** poradie voľby „Na obrázku“ ([`SETRIC_NA_OBRAZKU`]) pre uložené hodiny a prelínanie.
    pub fn na_obrazku(&self) -> usize {
        SETRIC_NA_OBRAZKU.iter().position(|&v| v == (self.hodiny, self.prelinanie)).unwrap_or(0)
    }
}

/// Údaje nastavení od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub struct UdajeSystemu {
    pub jazyk: Jazyk,
    /// uložená voľba; `None` = predvolená pre jazyk (`KalendarMien::zvoleny`)
    pub kalendar_mien: Option<KalendarMien>,
    pub velkost_pisma: VelkostPisma,
    pub rezimy: Vec<RezimObrazu>,
    /// poradie aktuálneho režimu v `rezimy`
    pub rezim: usize,
    /// H49: ostrosť rozhrania pri 4K; `None` = riadok sa neukáže (doska alebo televízor 4K nemá)
    pub ostrost_4k: Option<OstrostRozhrania>,
    /// meno televízora z EDID
    pub televizor: Option<String>,
    pub vystupy_zvuku: Vec<VystupZvuku>,
    pub vystup_zvuku: usize,
    /// **H239:** priestorový zvuk do TV – `Some(true)` Automaticky, `Some(false)` Len stereo; `None` = riadok sa
    /// neukáže (televízor priechod AC-3 ani E-AC-3 podľa EDID nevie)
    pub priestorovy_zvuk: Option<bool>,
    /// **H331:** tretia voľba riadka „Priestorový zvuk do TV“ – „Vždy AC-3 do TV“ (`zvuk_vystup=priechod`: priechod
    /// aj do televízora s 2 reproduktormi); platí len s `priestorovy_zvuk: Some(false)`
    pub priechod_vzdy: bool,
    /// **H504:** vyrovnanie hlasitosti filmov; `None` = riadok sa neukáže
    pub vyrovnanie_filmov: Option<Rezim>,
    pub pripojenie: Pripojenie,
    /// adresa krabičky v domácej sieti (len na obrazovke, nezapisuje sa)
    pub adresa_ip: Option<String>,
    /// verzia systému (dátum a čas zostavenia, skrátený hash)
    pub verzia: String,
    /// krabička podľa čísla („05 X96“)
    pub krabicka: String,
    pub teplota_c: Option<f32>,
    /// H68: kľúč TMDB – maska od hostiteľa („…abcd“); `None` = nezadaný
    pub api_tmdb: Option<String>,
    /// H68: služba sledovania – maska tokenu; `None` = nenastavená
    pub api_sledovanie: Option<String>,
    /// H68: meno služby sledovania z karty (`SLEDOVANIE/APLIKACIA.TXT`); `None` = „Služba sledovania“
    pub meno_sledovania: Option<String>,
    /// šetrič obrazovky (vlastník 7. 12. – rodinný album)
    pub setric: NastaveniaSetrica,
    /// **H240:** stav balíkov šetriča s fotkami na karte (napr. „Slovensko 45 · Zem z vesmíru 12“) alebo výsledok
    /// posledného importu či exportu – hodnota riadku „Balíky šetriča“; `None` = nič
    pub stav_balikov: Option<String>,
    /// **H241:** výsledok posledného importu súkromného balíka do Albumu (len počty) – hodnota riadku „Súkromné
    /// fotky“; `None` = nič
    pub stav_albumu: Option<String>,
    /// H174, H201: vzhľad podľa ročného obdobia (Automaticky / pevne zvolený / Bežný)
    pub vzhlad_obdobia: VolbaVzhladu,
    /// **H208:** orezanie obrazu televízorom, ktoré platí (`miery::OkrajeTv` – kalibrácia alebo EDID)
    pub okraje_tv: OkrajeTv,
    /// H208: `true` = okraje nastavil vlastník (kalibrácia, telefón alebo PC), `false` = automaticky podľa EDID
    pub okraje_vlastne: bool,
    /// **H327:** hostiteľ vie urobiť kópiu systému na disk USB (klon karty H318) – riadok „Kópia systému“ v skupine
    /// O systéme; `false` = riadok sa neukáže
    pub kopia_systemu: bool,
    /// **H340 (vlastník 20. 12.):** „Spustiť *server médií* hneď po štarte“ – S3 sa otvorí samo po štarte krabičky
    /// (predvolene vypnuté)
    pub s3_po_starte: bool,
    /// **H340:** meno dlaždice S3 z Domova (balík `_domov`); `None` = „server médií“ z katalógu
    pub meno_s3: Option<String>,
    /// **H383 (vlastník 23. 12.):** počet dní predpovede v paneli Počasie na Domove – 3, 5 alebo 7 (predvolené 3)
    pub dni_pocasia: u8,
    /// **H357, H364:** hlásenia chýb (len obraz u používateľa; voľba na krabičke): `Some(true)` zapnuté, `Some(false)` vypnuté;
    /// `None` = riadok sa neukáže
    pub hlasenia_von: Option<bool>,
    /// **H376, H382:** hostiteľ vie uspať krabičku (správca systému je proces 1) – riadok „Vypnúť krabičku“ na konci
    /// skupiny O systéme; `false` = riadok sa neukáže
    pub vypnut_krabicku: bool,
    /// **H441:** voľba „Pamätať polohu IPTV“ zo slotu karty `IPTV/pamatat_polohu` – `Some(true)` zapnuté
    /// (predvolené, aj neuložená), `Some(false)` vypnuté; `None` = riadok sa neukáže (hostiteľ kartu nemá)
    pub iptv_pamatat_polohu: Option<bool>,
    /// **H409 (vlastník 24. 12.: „voľbu 4K si zapne používateľ“):** voľba IPTV „Kvalita filmov“ (H408) zo slotu
    /// karty `IPTV/kvalita` – `Some(true)` 4K, ak je k dispozícii, `Some(false)` Full HD (predvolené); `None` =
    /// riadok sa neukáže (hostiteľ kartu nemá, voľbu by neuložil)
    pub iptv_kvalita_4k: Option<bool>,
    /// **H420:** povolené rozloženia klávesnice (USB aj obrazovková; prvé platí po štarte, ďalšie prepína ľavý
    /// Alt + Shift a kláves 🌐) – voľba z karty (`klavesnica=sk,en`); prázdne = predvolené podľa jazyka
    /// (`Rozlozenie::predvolene`)
    pub klavesnica: Vec<Rozlozenie>,
    /// **H437:** „Abecedná klávesnica“ – obrazovková klávesnica A – Z namiesto QWERTZ/QWERTY (karta
    /// `klavesnica_abecedna=ano|nie`, predvolene nie)
    pub klavesnica_abecedna: bool,
    /// **H437:** „Písanie číslicami“ – `true` prediktívne (v hľadaní jedno stlačenie na písmeno podľa mien titulov
    /// a staníc), `false` viacnásobné stlačenie (predvolené; karta `pisanie_cislicami=prediktivne|viacnasobne`)
    pub pisanie_prediktivne: bool,
    /// **Fronta C bod 7 (posudok Fable 25. 12.):** časovač vypnutia – časovač beží u hostiteľa (správca systému,
    /// aj počas filmu); `Some(voľba)` = riadok „Časovač vypnutia“ v skupine Filmy a televízia (`Some(None)` =
    /// vypnutý), `None` = riadok sa neukáže (hostiteľ krabičku uspať nevie)
    pub casovac: Option<Option<crate::casovac::VolbaCasovaca>>,
}

impl Default for UdajeSystemu {
    fn default() -> Self {
        UdajeSystemu {
            jazyk: Jazyk::default(),
            kalendar_mien: None,
            velkost_pisma: VelkostPisma::Bezne,
            rezimy: Vec::new(),
            rezim: 0,
            ostrost_4k: None,
            televizor: None,
            vystupy_zvuku: Vec::new(),
            vystup_zvuku: 0,
            priestorovy_zvuk: None,
            priechod_vzdy: false,
            vyrovnanie_filmov: None,
            pripojenie: Pripojenie::Ziadne,
            adresa_ip: None,
            verzia: String::new(),
            krabicka: String::new(),
            teplota_c: None,
            api_tmdb: None,
            api_sledovanie: None,
            meno_sledovania: None,
            setric: NastaveniaSetrica::default(),
            stav_balikov: None,
            stav_albumu: None,
            vzhlad_obdobia: VolbaVzhladu::default(),
            okraje_tv: OkrajeTv::ZIADNE,
            okraje_vlastne: false,
            kopia_systemu: false,
            s3_po_starte: false,
            meno_s3: None,
            dni_pocasia: crate::domov::DNI_POCASIA[0],
            hlasenia_von: None,
            vypnut_krabicku: false,
            iptv_pamatat_polohu: None,
            iptv_kvalita_4k: None,
            klavesnica: Vec::new(),
            klavesnica_abecedna: false,
            pisanie_prediktivne: false,
            casovac: None,
        }
    }
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrikazSystemu {
    Jazyk(Jazyk),
    KalendarMien(KalendarMien),
    VelkostPisma(VelkostPisma),
    /// poradie režimu v `UdajeSystemu::rezimy`
    Rezim(usize),
    /// H49: ostrosť rozhrania pri 4K
    Ostrost4k(OstrostRozhrania),
    /// poradie výstupu v `UdajeSystemu::vystupy_zvuku`
    VystupZvuku(usize),
    /// **H239:** priestorový zvuk do TV – `true` Automaticky (`zvuk_vystup=automaticky`), `false` Len stereo
    /// (`zvuk_vystup=stereo`); hostiteľ voľbu uloží a zabudne zapamätané zlyhania priechodu
    PriestorovyZvuk(bool),
    /// **H331:** priestorový zvuk do TV – „Vždy AC-3 do TV“ (`zvuk_vystup=priechod`): priechod AC-3 a E-AC-3 aj do
    /// televízora, ktorý hlási len 2 reproduktory (automatika doň posiela stereo)
    PriestorovyZvukVzdy,
    /// **H504:** vyrovnanie hlasitosti filmov – platí hneď
    VyrovnanieFilmov(Rezim),
    /// otvoriť správu doplnkov LÝRY
    Doplnky,
    /// otvoriť zdroje IPTV
    ZdrojeIptv,
    /// otvoriť nastavenia servera médií (adresa, odhlásenie, jazyky; bez adresy jej zadanie – F 7456956623)
    ServerMedii,
    /// H68: zadať z telefónu alebo PC (obrazovka spárovania)
    ApiSparovanie,
    /// **H340:** spustiť server médií (S3) hneď po štarte – `true` zapnuté; hostiteľ voľbu uloží
    S3PoStarte(bool),
    /// **H383:** počet dní predpovede na Domove (3, 5 alebo 7); hostiteľ voľbu uloží a dá Domovu
    DniPocasia(u8),
    /// **H357:** hlásenia chýb – `true` zapnuté; hostiteľ voľbu uloží
    HlaseniaVon(bool),
    /// **H441:** „Pamätať polohu IPTV“ – `true` zapnuté; hostiteľ voľbu zapíše do slotu karty `IPTV/pamatat_polohu`
    /// (ten istý číta vlákno IPTV pri otvorení Živej TV a pri uložení polohy)
    IptvPamatatPolohu(bool),
    /// **H441:** vymazať zapamätané polohy filmov a dielov IPTV (úkon; voľba ostane)
    IptvVymazatPolohy,
    /// **H409:** IPTV „Kvalita filmov“ – `true` 4K, ak je k dispozícii, `false` Full HD; hostiteľ voľbu zapíše do
    /// slotu karty `IPTV/kvalita` (ten istý, ktorý číta prehrávač filmov IPTV – H408)
    IptvKvalita4k(bool),
    /// **H420:** povolené rozloženia klávesnice (voľba z [`crate::klavesnica::VOLBY`] alebo zoznam z karty);
    /// hostiteľ ich uloží (`klavesnica=sk,en`) a nastaví spoločný stav klávesníc
    Klavesnica(crate::klavesnica::ZoznamRozlozeni),
    /// **H437:** „Abecedná klávesnica“ – `true` A – Z; hostiteľ voľbu uloží a nastaví `crate::pisanie`
    KlavesnicaAbecedna(bool),
    /// **H437:** „Písanie číslicami“ – `true` prediktívne; hostiteľ voľbu uloží a nastaví `crate::pisanie`
    PisanieCislicami(bool),
    /// **Fronta C bod 7:** časovač vypnutia (voľba z [`crate::casovac::VOLBY`]; `None` = zrušiť) – hostiteľ pošle
    /// riadok [`crate::casovac::riadok_volby`] správcovi systému
    CasovacVypnutia(Option<crate::casovac::VolbaCasovaca>),
    /// H68: zadať (zmeniť) token ovládačom
    ApiZadaj(DruhApi),
    /// H68: odobrať token
    ApiOdober(DruhApi),
    /// nové rozlíšenie ponechať (potvrdené v čase)
    PonechajRezim,
    /// vrátiť predchádzajúce rozlíšenie
    VratRezim,
    /// nové nastavenia šetriča obrazovky (celé – hostiteľ ich uloží)
    Setric(NastaveniaSetrica),
    /// **H173:** šetrič hneď (riadok „Vyskúšať šetrič“) – kláves ho ukončí a vráti Nastavenia
    SetricUkazka,
    /// **H240:** importovať balíky šetriča (`.zip` na USB kľúči alebo karte – koreň alebo priečinok `SETRICE`)
    SetricImport,
    /// **H240:** exportovať balíky šetriča na USB kľúč (`SETRICE/<balík>.zip`)
    SetricExport,
    /// **H241 (vlastník 12. 12. 09:33):** import súkromného balíka zip do Albumu (`ORCHIDEA/ALBUM/sukromne/`) – len
    /// na kartu, nikdy do exportu ani na server zberača
    AlbumImport,
    /// **H429 (vlastník 25. 12. 4:14 – fotorámik z mobilu):** otvoriť „Poslať fotky z telefónu“ – hostiteľ zavrie
    /// Nastavenia, spustí server v domácej sieti (len kým je obrazovka otvorená) a potom sa vráti do Nastavení
    AlbumZTelefonu,
    /// H174, H201: vzhľad podľa obdobia – hostiteľ uloží voľbu a hneď vymení tému (rámik, ozdoby)
    VzhladObdobia(VolbaVzhladu),
    /// **H208:** okraje TV z kalibrácie (`Some`) alebo automaticky podľa EDID (`None`) – hostiteľ uloží voľbu
    /// (`okraje_tv=`), pošle novú stupnicu ([`UdalostSystemu::Stupnica`]) a nové údaje
    OkrajeTv(Option<OkrajeTv>),
    /// **H327:** „Kópia systému“ – hostiteľ zavrie Nastavenia a požiada správcu systému o ponuku kópie na disk USB
    /// (otázky, overenie disku a dve potvrdenia sú jeho – H318); nič sa tým ešte nezapisuje
    KopiaSystemu,
    /// **H477:** „Nahlásiť problém“ – hostiteľ zavrie Nastavenia a otvorí obrazovku `crate::nahlasit_problem`
    NahlasitProblem,
    /// **H376, H382:** „Vypnúť krabičku“ – hostiteľ zavrie Nastavenia a požiada správcu systému o vypnutie; ponuka
    /// (Vypnúť = pohotovosť · Reštartovať · Vypnúť obraz · Späť) a pohotovosť sú jeho
    VypnutKrabicku,
    /// **Fronta C bod 3:** „Pomocník“ – hostiteľ otvorí Pomocníka (`crate::pomocnik`) nad Nastaveniami; Späť ho
    /// zavrie späť do Nastavení, Domov až na Domov
    Pomocnik,
    Zavriet,
}

/// Odozva na udalosť.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OdozvaSystemu {
    pub prikaz: Option<PrikazSystemu>,
    pub prekresli: Option<Obdlznik>,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostSystemu {
    Udaje(Box<UdajeSystemu>),
    /// nová stupnica (zmena veľkosti písma alebo televízora)
    Stupnica(StupnicaTv),
    /// potvrdenie nového rozlíšenia: `Some(s)` = otvoriť okno alebo obnoviť odpočet, `None` = zavrieť
    PotvrdRezim(Option<u32>),
    Kluc(Kluc),
}

/// Riadok zoznamu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiadokSystemu {
    Jazyk,
    KalendarMien,
    Format,
    Rezim,
    /// H49: ostrosť rozhrania pri 4K
    Ostrost4k,
    VelkostPisma,
    Televizor,
    VystupZvuku,
    /// H239: priestorový zvuk do TV (Automaticky / Len stereo)
    PriestorovyZvuk,
    /// H504: vyrovnanie hlasitosti filmov (Vypnuté / Automaticky / Vždy)
    VyrovnanieFilmov,
    /// pripojenie a adresa IP v jednom riadku (H174 po kontrole H183, D2 – skupina Sieť má jeden riadok)
    Pripojenie,
    Doplnky,
    ZdrojeIptv,
    ServerMedii,
    Verzia,
    Krabicka,
    Teplota,
    /// H68: zadať z telefónu alebo PC
    ApiTelefon,
    /// H68: kľúč TMDB
    ApiTmdb,
    /// H68: služba sledovania
    ApiSledovanie,
    /// H174, H201: vzhľad podľa ročného obdobia a sviatku (v skupine Obraz)
    VzhladObdobia,
    /// **H208:** „Prispôsobiť okraje TV“ – kalibrácia orezania obrazu (v skupine Obraz)
    OkrajeTv,
    /// šetrič obrazovky: druh, po koľkých minútach, interval fotiek; H191: hodiny a prelínanie v jednom riadku
    /// „Na obrázku“ ([`SETRIC_NA_OBRAZKU`])
    SetricDruh,
    SetricPo,
    SetricInterval,
    SetricNaObrazku,
    /// H173: „Vyskúšať šetrič“ – úkon (šetrič hneď)
    SetricUkazka,
    /// **H216:** šetriče, ktoré sa striedajú ([`SETRIC_STRIEDAT`]) – len pri druhu Striedať
    SetricStriedat,
    /// **H240:** „Balíky šetriča“ – import z USB a export na USB (úkony vo výbere); len pri fotkách
    SetricBaliky,
    /// **H241:** „Súkromné fotky“ – import súkromného balíka zip do Albumu (úkon vo výbere); len pri Albume
    AlbumSukromne,
    /// **H327:** „Kópia systému“ – úkon (kópia karty na disk USB, len keď to hostiteľ vie)
    KopiaSystemu,
    /// **H477:** „Nahlásiť problém“ – úkon (obrazovka hlásenia; len keď to hostiteľ vie – ako kópia systému)
    NahlasitProblem,
    /// **H340:** „Spustiť *meno S3* hneď po štarte“ (Vypnuté / Zapnuté) – H422: Základné, skupina Filmy a televízia
    S3PoStarte,
    /// **H383:** „Počasie na Domove“ (3 dni / 5 dní / 7 dní) – v skupine Obraz pod vzhľadom obdobia
    DniPocasia,
    /// **H357:** „Hlásenia chýb“ (vypnuté / zapnuté – technické údaje o krabičke, H364) – v skupine O systéme, len
    /// v obraze u používateľa
    HlaseniaVon,
    /// **H376:** „Vypnúť krabičku“ – úkon v skupine O systéme Základných (len keď to hostiteľ vie)
    VypnutKrabicku,
    /// **H441:** „Pamätať polohu IPTV“ (Zapnuté – predvolené / Vypnuté / úkon Vymazať zapamätané polohy) –
    /// Základné, skupina Filmy a televízia pod Kvalitou filmov IPTV
    IptvPoloha,
    /// **H409:** „Kvalita filmov IPTV“ (Full HD – predvolené / 4K, ak je k dispozícii) – H422: Základné, skupina
    /// Filmy a televízia
    IptvKvalita,
    /// **H420:** „Rozloženie klávesnice“ (slovenské + anglické …) – H422: Základné, skupina Jazyk a oblasť za
    /// Kalendárom mien
    Klavesnica,
    /// **Fronta C bod 7:** „Časovač vypnutia“ (Vypnutý · 15 … 120 minút · Po skončení filmu) – Základné, skupina
    /// Filmy a televízia
    CasovacVypnutia,
    /// **Fronta C bod 3:** „Pomocník“ – úkon (OK otvorí skrátený návod pre domácnosť) – Základné, skupina O systéme
    Pomocnik,
    /// **H422:** „Rozšírené nastavenia ›“ – posledný riadok Základných; OK otvorí stránku Rozšírené
    Rozsirene,
    /// **H422:** „Vždy AC-3 do TV“ (Vypnuté / Zapnuté) v Rozšírených – tretia voľba priestorového zvuku (H331,
    /// `zvuk_vystup=priechod`) oddelená od jednoduchej voľby v Základných; len keď televízor priechod vie
    PriechodVzdy,
    /// **H437:** „Abecedná klávesnica“ (Vypnuté / Zapnuté) – H422: Rozšírené, skupina Jazyk a oblasť za Formátom
    KlavesnicaAbecedna,
    /// **H437:** „Písanie číslicami“ (Viacnásobné stlačenie / Prediktívne – T9) – H422: Rozšírené, pod Abecednou
    /// klávesnicou
    PisanieCislicami,
}

/// **H422:** stránka Nastavení – Základné (rodina, bežná stupnica) alebo Rozšírené (odborné voľby, hustá stupnica).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StrankaSystemu {
    #[default]
    Zakladne,
    Rozsirene,
}

impl RiadokSystemu {
    fn kluc(self) -> &'static str {
        match self {
            RiadokSystemu::Jazyk => "nastavenia.jazyk",
            RiadokSystemu::KalendarMien => "nastavenia.kalendar",
            RiadokSystemu::Format => "nastavenia.format",
            RiadokSystemu::Rezim => "nastavenia.rezim",
            RiadokSystemu::Ostrost4k => "nastavenia.ostrost_4k",
            RiadokSystemu::VelkostPisma => "nastavenia.velkost_pisma",
            RiadokSystemu::Televizor => "nastavenia.televizor",
            RiadokSystemu::VystupZvuku => "nastavenia.vystup_zvuku",
            RiadokSystemu::PriestorovyZvuk => "nastavenia.priestorovy_zvuk",
            RiadokSystemu::VyrovnanieFilmov => "nastavenia.vyrovnanie_filmov",
            RiadokSystemu::Pripojenie => "nastavenia.pripojenie",
            RiadokSystemu::Doplnky => "nastavenia.doplnky",
            RiadokSystemu::ZdrojeIptv => "nastavenia.zdroje_iptv",
            RiadokSystemu::ServerMedii => "aplikacia.server_medii",
            RiadokSystemu::Verzia => "nastavenia.verzia",
            RiadokSystemu::Krabicka => "nastavenia.krabicka",
            RiadokSystemu::Teplota => "nastavenia.teplota",
            RiadokSystemu::ApiTelefon => "nastavenia.api.telefon",
            RiadokSystemu::ApiTmdb => "nastavenia.api.tmdb",
            RiadokSystemu::ApiSledovanie => "nastavenia.api.sledovanie",
            RiadokSystemu::VzhladObdobia => "nastavenia.vzhlad",
            RiadokSystemu::OkrajeTv => "nastavenia.okraje_tv",
            RiadokSystemu::SetricDruh => "nastavenia.setric.druh",
            RiadokSystemu::SetricPo => "nastavenia.setric.po",
            RiadokSystemu::SetricInterval => "nastavenia.setric.interval",
            RiadokSystemu::SetricNaObrazku => "nastavenia.setric.na_obrazku",
            RiadokSystemu::SetricUkazka => "nastavenia.setric.ukazka",
            RiadokSystemu::SetricStriedat => "nastavenia.setric.striedaju_sa",
            RiadokSystemu::SetricBaliky => "nastavenia.setric.baliky",
            RiadokSystemu::AlbumSukromne => "nastavenia.album.sukromne",
            RiadokSystemu::KopiaSystemu => "nastavenia.kopia_systemu",
            RiadokSystemu::NahlasitProblem => "nastavenia.nahlasit_problem",
            RiadokSystemu::S3PoStarte => "nastavenia.s3_po_starte",
            RiadokSystemu::DniPocasia => "nastavenia.dni_pocasia",
            RiadokSystemu::HlaseniaVon => "nastavenia.hlasenia_von",
            RiadokSystemu::VypnutKrabicku => "nastavenia.vypnut_krabicku",
            RiadokSystemu::Pomocnik => "pomocnik.nadpis",
            RiadokSystemu::IptvPoloha => "nastavenia.iptv_poloha",
            RiadokSystemu::IptvKvalita => "nastavenia.iptv_kvalita",
            RiadokSystemu::Klavesnica => "nastavenia.klavesnica",
            RiadokSystemu::CasovacVypnutia => "casovac.nadpis",
            RiadokSystemu::Rozsirene => "nastavenia.rozsirene",
            RiadokSystemu::PriechodVzdy => "nastavenia.priestorovy_zvuk.vzdy",
            RiadokSystemu::KlavesnicaAbecedna => "nastavenia.klavesnica_abecedna",
            RiadokSystemu::PisanieCislicami => "nastavenia.pisanie_cislicami",
        }
    }
}

/// **H420:** voľby riadka „Rozloženie klávesnice“ a vybraná: [`crate::klavesnica::VOLBY`], zoznam z karty, ktorý
/// medzi nimi nie je, navyše na konci (výber ho nezmení); bez voľby predvolený podľa jazyka.
fn volby_klavesnice(u: &UdajeSystemu) -> (Vec<Vec<Rozlozenie>>, usize) {
    let platny = if u.klavesnica.is_empty() { Rozlozenie::predvolene(u.jazyk) } else { u.klavesnica.clone() };
    let mut volby: Vec<Vec<Rozlozenie>> = crate::klavesnica::VOLBY.iter().map(|v| v.to_vec()).collect();
    let i = match volby.iter().position(|v| *v == platny) {
        Some(i) => i,
        None => {
            volby.push(platny);
            volby.len() - 1
        }
    };
    (volby, i)
}

/// H170: rámik zamerania presahuje prvok o odstup a hrúbku (body – nemení sa so stupnicou).
const ZAMERANIE_OKOLO: f32 =
    orchidea_vzhlad::miery::TV_ZAMERANIE_ODSTUP + orchidea_vzhlad::miery::TV_ZAMERANIE_HRUBKA;

/// H208: hrúbka rámika kalibrácie okrajov (body) – z gauča zreteľná čiara na okraji obrazu.
const HRUBKA_RAMIKA_OKRAJOV: f32 = 6.0;

/// **H208:** hodnota riadka „Prispôsobiť okraje TV“: Automaticky (podľa televízora – EDID) alebo orezanie v bodoch
/// (vodorovne × zvisle).
pub fn text_okrajov(j: Jazyk, o: OkrajeTv, vlastne: bool) -> String {
    if vlastne {
        format!("{} × {}", o.x, o.y)
    } else {
        texty::text(j, "nastavenia.okraje.automaticky").to_string()
    }
}

/// Najviac riadkov poznámky pod skupinou.
const RIADKOV_POZNAMKY: usize = 4;

/// Prvok na obrazovke: nadpis skupiny alebo riadok.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Prvok {
    Nadpis(&'static str),
    Riadok(RiadokSystemu),
    /// Poznámka pod skupinou (nedá sa zamerať) – kľúč textu; napr. uvedenie zdroja údajov o filmoch.
    Poznamka(&'static str),
}

/// Čo je otvorené nad zoznamom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OknoSystemu {
    Ziadne,
    /// výber hodnoty riadku; zameraná možnosť
    Vyber(RiadokSystemu, usize),
    /// potvrdenie rozlíšenia: sekundy do návratu, `true` = zamerané Ponechať
    PotvrdenieRezimu(u32, bool),
    /// **H208:** kalibrácia okrajov TV – rámik na okraji orezania, ktoré sa práve nastavuje
    OkrajeTv(OkrajeTv),
}

/// Obrazovka Nastavenia systému.
#[derive(Debug, Clone)]
pub struct NastaveniaSystemu {
    /// stupnica, v ktorej sa práve kreslí – Základné bežná ([`Self::zaklad`]), Rozšírené hustá (H170)
    stupnica: StupnicaTv,
    /// **H422:** stupnica obrazoviek TV od hostiteľa (veľkosť písma, televízor, okraje)
    zaklad: StupnicaTv,
    /// **H422:** otvorená stránka
    stranka: StrankaSystemu,
    /// **H422:** riadok Rozšírených zameraný pri poslednom odchode z nich (Späť) – pri ďalšom otvorení zameraný
    zamerany_rozsirene: Option<RiadokSystemu>,
    udaje: UdajeSystemu,
    prvky: Vec<Prvok>,
    /// index zameraného prvku (vždy riadok)
    zamerany: usize,
    okno: OknoSystemu,
    posun_y: f32,
    /// H170: poloha prvkov na stránke (pred posunom nadol) – [`NastaveniaSystemu::rozloz`]
    poloha: Vec<Obdlznik>,
    /// H170: prvé prvky ďalších stĺpcov (prázdne = jeden stĺpec); H174 (D2 kontroly H183): dva alebo tri stĺpce
    rozdel: Vec<usize>,
    /// H174: počet stĺpcov, pre ktorý sa rozkladá (šírka stĺpca a zalomenie poznámok)
    stlpcov_n: usize,
    /// **H340:** meno riadka „Spustiť … hneď po štarte“ v jazykoch [`Jazyk::VSETKY`] (s menom S3 z Domova)
    nazov_s3_po_starte: [String; 3],
}

/// **H340:** „Spustiť *meno* hneď po štarte“ – meno dlaždice S3, bez neho „server médií“ z katalógu.
pub fn nazov_s3_po_starte(j: Jazyk, meno_s3: Option<&str>) -> String {
    let meno = meno_s3
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| texty::text(j, "nastavenia.s3_po_starte.server"));
    texty::text_s(j, "nastavenia.s3_po_starte", &[("meno", meno)])
}

/// Text voľby veľkosti písma (vzdialenosť diváka v zátvorke).
fn text_velkosti(j: Jazyk, v: VelkostPisma) -> String {
    let kl = match v {
        VelkostPisma::Mensie => "nastavenia.pismo.mensie",
        VelkostPisma::Bezne => "nastavenia.pismo.bezne",
        VelkostPisma::Vacsie => "nastavenia.pismo.vacsie",
        VelkostPisma::Najvacsie => "nastavenia.pismo.najvacsie",
    };
    format!("{} ({}\u{a0}m)", texty::text(j, kl), cislo(v.vzdialenost_m() as f64, 0, j))
}

fn text_kalendara(j: Jazyk, k: KalendarMien) -> &'static str {
    texty::text(
        j,
        match k {
            KalendarMien::CeskePrednostne => "nastavenia.kalendar.cz",
            KalendarMien::SlovenskePrednostne => "nastavenia.kalendar.sk",
            KalendarMien::Ziadny => "nastavenia.kalendar.ziadny",
        },
    )
}

/// „1920 × 1080 · 60 Hz“, pri neceločíselnom obnovovaní dve desatinné miesta.
fn text_rezimu(j: Jazyk, r: &RezimObrazu) -> String {
    let hz = r.obnovovanie_mhz as f64 / 1000.0;
    let hz = if r.obnovovanie_mhz.is_multiple_of(1000) { cislo(hz, 0, j) } else { cislo(hz, 2, j) };
    let t = format!("{}\u{a0}×\u{a0}{} · {hz}\u{a0}Hz", r.sirka, r.vyska);
    if r.odporucany { format!("{t} ({})", texty::text(j, "nastavenia.odporucany")) } else { t }
}

/// Voľba vyrovnania hlasitosti jedným slovom (riadok Nastavení, OSD prehrávača).
pub(crate) fn kluc_vyrovnania(r: Rezim) -> &'static str {
    match r {
        Rezim::Vypnute => "nastavenia.vypnute",
        Rezim::Automaticky => "nastavenia.vyrovnanie_filmov.automaticky",
        Rezim::Vzdy => "nastavenia.vyrovnanie_filmov.vzdy",
    }
}

/// Voľba vyrovnania hlasitosti s vysvetlením (ponuka výberu).
fn opis_vyrovnania(r: Rezim) -> &'static str {
    match r {
        Rezim::Vypnute => "nastavenia.vypnute",
        Rezim::Automaticky => "nastavenia.vyrovnanie_filmov.automaticky_opis",
        Rezim::Vzdy => "nastavenia.vyrovnanie_filmov.vzdy_opis",
    }
}

fn text_vystupu(j: Jazyk, v: &VystupZvuku) -> String {
    let druh = texty::text(
        j,
        match v.druh {
            DruhVystupu::Hdmi => "nastavenia.zvuk.hdmi",
            DruhVystupu::Analogovy => "nastavenia.zvuk.analogovy",
            DruhVystupu::Opticky => "nastavenia.zvuk.opticky",
        },
    );
    if v.meno.is_empty() { druh.to_string() } else { format!("{druh} · {}", v.meno) }
}

impl NastaveniaSystemu {
    /// Obrazovka pre stupnicu obrazoviek TV `st` – **H422:** otvorí sa na stránke Základné v bežnej stupnici `st`;
    /// Rozšírené sa kreslia vo vlastnej hustej stupnici (H170 – [`StupnicaTv::husta`]).
    pub fn nove(st: StupnicaTv, u: UdajeSystemu) -> NastaveniaSystemu {
        let mut n = NastaveniaSystemu {
            stupnica: st,
            zaklad: st,
            stranka: StrankaSystemu::Zakladne,
            zamerany_rozsirene: None,
            udaje: u,
            prvky: Vec::new(),
            zamerany: 0,
            okno: OknoSystemu::Ziadne,
            posun_y: 0.0,
            poloha: Vec::new(),
            rozdel: Vec::new(),
            stlpcov_n: 1,
            nazov_s3_po_starte: Default::default(),
        };
        n.zostav(None);
        n
    }

    /// H170: stupnica, v ktorej sa obrazovka kreslí – **H422:** na Základných bežná stupnica obrazoviek TV, na
    /// Rozšírených hustá ([`StupnicaTv::husta`]).
    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    /// **H422:** otvorená stránka (Základné / Rozšírené).
    pub fn stranka(&self) -> StrankaSystemu {
        self.stranka
    }

    /// **H422:** prepne stránku – stupnica podľa stránky, posun od začiatku, zameranie `na` (inak prvý riadok).
    fn prepni(&mut self, s: StrankaSystemu, na: Option<RiadokSystemu>) {
        self.stranka = s;
        self.stupnica = match s {
            StrankaSystemu::Zakladne => self.zaklad,
            StrankaSystemu::Rozsirene => self.zaklad.husta(),
        };
        self.okno = OknoSystemu::Ziadne;
        self.posun_y = 0.0;
        self.zostav(na);
    }

    /// H170: počet stĺpcov skupín (1 alebo 2).
    pub fn stlpcov(&self) -> usize {
        self.rozdel.len() + 1
    }

    /// H170: stĺpec riadka `r` (0, 1); `None` = riadok na obrazovke nie je.
    pub fn stlpec_riadku(&self, r: RiadokSystemu) -> Option<usize> {
        self.prvky.iter().position(|p| *p == Prvok::Riadok(r)).map(|i| self.stlpec(i))
    }

    /// H170: obdĺžnik riadka `r` na obrazovke (po posune nadol).
    pub fn obdlznik_riadku(&self, r: RiadokSystemu) -> Option<Obdlznik> {
        self.prvky.iter().position(|p| *p == Prvok::Riadok(r)).map(|i| self.na_obrazovke(i))
    }

    pub fn zameranie(&self) -> Option<RiadokSystemu> {
        match self.prvky.get(self.zamerany) {
            Some(Prvok::Riadok(r)) => Some(*r),
            _ => None,
        }
    }

    pub fn okno(&self) -> OknoSystemu {
        self.okno
    }

    pub fn udaje(&self) -> &UdajeSystemu {
        &self.udaje
    }

    /// Riadky v poradí na obrazovke.
    pub fn riadky(&self) -> Vec<RiadokSystemu> {
        self.prvky
            .iter()
            .filter_map(|p| match p {
                Prvok::Riadok(r) => Some(*r),
                Prvok::Nadpis(_) | Prvok::Poznamka(_) => None,
            })
            .collect()
    }

    fn zostav(&mut self, predtym: Option<RiadokSystemu>) {
        self.nazov_s3_po_starte = Jazyk::VSETKY.map(|j| nazov_s3_po_starte(j, self.udaje.meno_s3.as_deref()));
        let p = match self.stranka {
            StrankaSystemu::Zakladne => self.prvky_zakladne(),
            StrankaSystemu::Rozsirene => self.prvky_rozsirene(),
        };
        self.prvky = p;
        self.rozloz();
        self.zamerany = predtym
            .and_then(|r| self.prvky.iter().position(|x| *x == Prvok::Riadok(r)))
            .or_else(|| self.prvky.iter().position(|x| matches!(x, Prvok::Riadok(_))))
            .unwrap_or(0);
        if let OknoSystemu::Vyber(r, _) = self.okno
            && !self.prvky.contains(&Prvok::Riadok(r))
        {
            self.okno = OknoSystemu::Ziadne;
        }
        self.posun();
    }

    /// Výstup zvuku sa dá vybrať (viac výstupov) – vtedy je riadok v Základných, inak (jeden – len informácia)
    /// v Rozšírených.
    fn vystup_na_vyber(&self) -> bool {
        self.udaje.vystupy_zvuku.len() > 1
    }

    /// **H422: Základné nastavenia** – to, čo potrebuje rodina; na konci „Rozšírené nastavenia ›“.
    fn prvky_zakladne(&self) -> Vec<Prvok> {
        use RiadokSystemu as R;
        let u = &self.udaje;
        // H420: riadok „Rozloženie klávesnice“ patrí sem – do skupiny Jazyk a oblasť za Kalendár mien
        let mut p = vec![
            Prvok::Nadpis("nastavenia.skupina.jazyk"),
            Prvok::Riadok(R::Jazyk),
            Prvok::Riadok(R::KalendarMien),
            // H420: rozloženie klávesnice (USB aj obrazovková) – Alt + Shift a 🌐 prepínajú
            Prvok::Riadok(R::Klavesnica),
            // H208: kalibrácia okrajov obrazu; H174, H201: vzhľad podľa obdobia; H383: počet dní počasia na Domove
            Prvok::Nadpis("nastavenia.skupina.obraz"),
            Prvok::Riadok(R::VelkostPisma),
            Prvok::Riadok(R::OkrajeTv),
            Prvok::Riadok(R::VzhladObdobia),
            Prvok::Riadok(R::DniPocasia),
        ];
        if self.vystup_na_vyber() || u.priestorovy_zvuk.is_some() || u.vyrovnanie_filmov.is_some() {
            p.push(Prvok::Nadpis("nastavenia.skupina.zvuk"));
        }
        if self.vystup_na_vyber() {
            p.push(Prvok::Riadok(R::VystupZvuku));
        }
        // H239: priestorový zvuk do TV – len keď televízor priechod vie; H422: tu Automaticky / Len stereo (Vždy
        // AC-3 do TV je v Rozšírených); jeden riadok popisu
        if u.priestorovy_zvuk.is_some() {
            p.push(Prvok::Riadok(R::PriestorovyZvuk));
            p.push(Prvok::Poznamka("nastavenia.priestorovy_zvuk.poznamka"));
        }
        // H504: pri AC-3 priamo do televízora krabička zvuk nedekóduje, teda ani nevyrovná
        if u.vyrovnanie_filmov.is_some() {
            p.push(Prvok::Riadok(R::VyrovnanieFilmov));
            if u.priestorovy_zvuk == Some(true) || u.priechod_vzdy {
                p.push(Prvok::Poznamka("nastavenia.vyrovnanie_filmov.poznamka"));
            }
        }
        // šetrič obrazovky (vlastník 7. 12. – rodinný album): pri albume aj interval a H191 „Na obrázku“ (hodiny
        // a prelínanie v jednom riadku – návrh H185 §4.4)
        p.push(Prvok::Nadpis("nastavenia.skupina.setric"));
        p.push(Prvok::Riadok(R::SetricDruh));
        p.push(Prvok::Riadok(R::SetricPo));
        // H216: Filmy – interval a Na obrázku (+ poznámka, odkiaľ sú pozadia); Striedať – aj sada šetričov
        match u.setric.druh {
            DruhSetrica::Album => p.extend([
                Prvok::Riadok(R::SetricInterval),
                Prvok::Riadok(R::SetricNaObrazku),
                // H164 (A, kontrola šetriča): kam dať fotky – bez nich sa ukáže Nočná orchidea
                Prvok::Poznamka("nastavenia.setric.album.poznamka"),
                // H241: súkromný balík zip do Albumu (len na kartu, nikdy von) – pod poznámkou, aby poznámka pri
                // zameraní „Na obrázku“ ostala celá na obrazovke (H164)
                Prvok::Riadok(R::AlbumSukromne),
            ]),
            DruhSetrica::FilmyS3 => p.extend([
                Prvok::Riadok(R::SetricInterval),
                Prvok::Riadok(R::SetricNaObrazku),
                Prvok::Poznamka("nastavenia.setric.filmy.poznamka"),
            ]),
            DruhSetrica::Striedat => p.extend([
                Prvok::Riadok(R::SetricStriedat),
                Prvok::Riadok(R::SetricInterval),
                Prvok::Riadok(R::SetricNaObrazku),
            ]),
            // H240: fotky z voľných zdrojov – aj „Balíky šetriča“ (import a export zip); spolu 6 riadkov
            // (NAJVIAC_RIADKOV_SETRICA), bez poznámky
            // H241: aj umenie (Svetové maliarstvo, Slovenské umenie)
            DruhSetrica::FotkySlovensko
            | DruhSetrica::FotkyZem
            | DruhSetrica::SvetoveMaliarstvo
            | DruhSetrica::SlovenskeUmenie => p.extend([
                Prvok::Riadok(R::SetricInterval),
                Prvok::Riadok(R::SetricNaObrazku),
                Prvok::Riadok(R::SetricBaliky),
            ]),
            DruhSetrica::NocnaOrchidea | DruhSetrica::Cierna => {}
        }
        // H173: šetrič hneď – bez čakania na „Zapnúť po“
        p.push(Prvok::Riadok(R::SetricUkazka));
        // H422: Filmy a televízia – H409 kvalita filmov IPTV (len keď ju hostiteľ vie uložiť – karta), H340 server
        // médií hneď po štarte (predvolene vypnuté)
        p.push(Prvok::Nadpis("nastavenia.skupina.filmy"));
        // fronta C bod 7: časovač vypnutia (len keď hostiteľ krabičku uspať vie)
        if u.casovac.is_some() {
            p.push(Prvok::Riadok(R::CasovacVypnutia));
        }
        if u.iptv_kvalita_4k.is_some() {
            p.push(Prvok::Riadok(R::IptvKvalita));
        }
        // H441: pamäť polohy filmov a dielov IPTV (len keď ju hostiteľ vie uložiť – karta)
        if u.iptv_pamatat_polohu.is_some() {
            p.push(Prvok::Riadok(R::IptvPoloha));
        }
        p.push(Prvok::Riadok(R::S3PoStarte));
        // O systéme stručne: verzia (podrobnosti v Rozšírených a v Stave krabičky); H376, H382: vypnutie krabičky
        p.push(Prvok::Nadpis("nastavenia.skupina.o_systeme"));
        p.push(Prvok::Riadok(R::Verzia));
        // fronta C bod 3: skrátený návod pre domácnosť na TV
        p.push(Prvok::Riadok(R::Pomocnik));
        if u.vypnut_krabicku {
            p.push(Prvok::Riadok(R::VypnutKrabicku));
        }
        p.push(Prvok::Riadok(R::Rozsirene));
        p
    }

    /// **H422: Rozšírené nastavenia** – odborné voľby (hustá stupnica, stĺpce – H170, H174).
    fn prvky_rozsirene(&self) -> Vec<Prvok> {
        use RiadokSystemu as R;
        let u = &self.udaje;
        // H437: obrazovková klávesnica – „Abecedná klávesnica“ a „Písanie číslicami“ (viacnásobné stlačenie /
        // prediktívne – T9) v skupine Jazyk a oblasť za Formátom. H454: v Základných by riadok navyše na 02 vytlačil
        // poznámku priestorového zvuku z obrazovky (skúška H239) – Základné ostávajú ako v H422
        let mut p = vec![
            Prvok::Nadpis("nastavenia.skupina.jazyk"),
            Prvok::Riadok(R::Format),
            Prvok::Riadok(R::KlavesnicaAbecedna),
            Prvok::Riadok(R::PisanieCislicami),
        ];
        if !u.rezimy.is_empty() || u.ostrost_4k.is_some() || u.televizor.is_some() {
            p.push(Prvok::Nadpis("nastavenia.skupina.obraz"));
        }
        if !u.rezimy.is_empty() {
            p.push(Prvok::Riadok(R::Rezim));
        }
        // H49: ostrosť rozhrania pri 4K
        if u.ostrost_4k.is_some() {
            p.push(Prvok::Riadok(R::Ostrost4k));
        }
        if u.televizor.is_some() {
            p.push(Prvok::Riadok(R::Televizor));
        }
        let vystup_info = !u.vystupy_zvuku.is_empty() && !self.vystup_na_vyber();
        if vystup_info || u.priestorovy_zvuk.is_some() {
            p.push(Prvok::Nadpis("nastavenia.skupina.zvuk"));
        }
        if vystup_info {
            p.push(Prvok::Riadok(R::VystupZvuku));
        }
        // H331: výslovný priechod AC-3 aj do televízora s 2 reproduktormi
        if u.priestorovy_zvuk.is_some() {
            p.push(Prvok::Riadok(R::PriechodVzdy));
        }
        p.extend([
            // H174 (D2 kontroly H183): pripojenie aj adresa IP v jednom riadku
            Prvok::Nadpis("nastavenia.skupina.siet"),
            Prvok::Riadok(R::Pripojenie),
            Prvok::Nadpis("nastavenia.skupina.zdroje"),
            Prvok::Riadok(R::ServerMedii),
            Prvok::Riadok(R::Doplnky),
            Prvok::Riadok(R::ZdrojeIptv),
            // H68: API tokeny – zadanie z telefónu alebo PC, TMDB, služba sledovania; poznámka o troch spôsoboch
            Prvok::Nadpis("nastavenia.skupina.api"),
            Prvok::Riadok(R::ApiTelefon),
            Prvok::Riadok(R::ApiTmdb),
            Prvok::Riadok(R::ApiSledovanie),
            Prvok::Poznamka("nastavenia.api.poznamka"),
            Prvok::Nadpis("nastavenia.skupina.o_systeme"),
            Prvok::Riadok(R::Krabicka),
        ]);
        // H357: hlásenia chýb – len v obraze u používateľa
        if u.hlasenia_von.is_some() {
            p.push(Prvok::Riadok(R::HlaseniaVon));
        }
        if u.teplota_c.is_some() {
            p.push(Prvok::Riadok(R::Teplota));
        }
        // H327, H477: „Vyrobiť nový kľúč ORCHIDEA“ len na žiadosť odtiaľto (nikdy sa neponúka sám)
        if u.kopia_systemu {
            p.push(Prvok::Riadok(R::KopiaSystemu));
            p.push(Prvok::Riadok(R::NahlasitProblem));
        }
        // H64 (A 7488953200): podmienky TMDB – veta o použití rozhrania (plagáty a údaje o filmoch)
        p.push(Prvok::Poznamka("nastavenia.tmdb"));
        // H217: zdroje krajiny pôvodu (Náhodný výber – filter Krajina): Wikidata (CC0) a TMDB
        p.push(Prvok::Poznamka("nastavenia.zdroj_krajin"));
        p
    }

    // ------------------------------------------------------------------------------------------ rozloženie

    /// Výška riadka – H170: riadok TV ([`orchidea_vzhlad::miery::TV_TLACIDLO`] 72 bodov) v hustej stupnici.
    fn vyska_riadku(&self) -> f32 {
        let st = &self.stupnica;
        // H174 (D2 kontroly H183): hustejší zvislý rytmus – riadok 64 bodov, okraj okolo textu 12 bodov (predtým
        // 72 a 20); medzera pre rámik zamerania ostáva
        st.rozmer(64.0).max((HORE - DOLE) * st.text.velkost + st.rozmer(12.0))
    }

    /// H170: medzera pod riadkom – rámik zamerania (odstup 4 a hrúbka 4 body, nemení sa so stupnicou) a ešte
    /// 4 body, aby sa rámik nedotkol susedného riadka (d1 kontroly H179 – pri 720p sa hrany vyhladzujú).
    fn medzera_riadkov(&self) -> f32 {
        self.stupnica.rozmer(8.0).max(ZAMERANIE_OKOLO + 4.0)
    }

    /// H170 (D2 kontroly H179): vnútorný okraj textov v stĺpci – texty od 5 % šírky (podložky od 3,5 %).
    fn vnutri(&self) -> f32 {
        self.stupnica.rozmer(28.0).max(self.stupnica.okraj_x() - self.stupnica.akcia_x())
    }

    /// Výška nadpisu skupiny – pod textom miesto na rámik zameraného riadka pod ním (H170: aspoň rámik).
    fn vyska_nadpisu(&self) -> f32 {
        let st = &self.stupnica;
        // H174 (D2 kontroly H183): hustejšie – nad textom nadpisu 14 bodov (predtým 20)
        (HORE - DOLE) * st.popis.velkost + st.rozmer(14.0) + self.pod_nadpisom()
    }

    /// H170: medzera medzi textom nadpisu skupiny a jej prvým riadkom (aspoň rámik zamerania a 4 body).
    fn pod_nadpisom(&self) -> f32 {
        self.stupnica.rozmer(12.0).max(ZAMERANIE_OKOLO + 4.0)
    }

    /// Poznámka: najviac [`RIADKOV_POZNAMKY`] riadkov popisu pod sebou.
    /// H170: toľko riadkov, koľko má poznámka `kl` v najdlhšom jazyku v šírke stĺpca (najviac
    /// [`RIADKOV_POZNAMKY`]) – nie vždy štyri (miesto pre ďalšie nastavenia).
    fn vyska_poznamky(&self, k: &Kreslic, kl: &str) -> f32 {
        let st = &self.stupnica;
        let riadkov = Jazyk::VSETKY
            .iter()
            .map(|&j| prvky_tv::zalom(k, texty::text(j, kl), self.sirka_textu(), st.popis).len())
            .max()
            .unwrap_or(1)
            .clamp(1, RIADKOV_POZNAMKY);
        st.rozmer(16.0) + riadkov as f32 * rozstup_riadkov(st.popis)
    }

    /// H41: riadkov na obrazovke (strana pri CH± / Page Up / Page Down) – bez nadpisov skupín, najmenej 1.
    fn riadkov_na_obrazovke(&self) -> usize {
        let vyska = self.dole() - self.hore();
        ((vyska / (self.vyska_riadku() + self.medzera_riadkov())).floor() as usize).max(1)
    }

    /// Dolný okraj zoznamu.
    fn dole(&self) -> f32 {
        H - self.stupnica.okraj_y()
    }

    /// **Fronta C bod 1:** riadok nápovedy – stály pre stav (zoznam, okno výberu, potvrdenie), nie pre zameraný riadok.
    fn napoveda(&self) -> Vec<(Tlacidlo, &'static str)> {
        match self.okno {
            OknoSystemu::Vyber(..) => {
                vec![(Tlacidlo::Ok, "napoveda.vybrat"), (Tlacidlo::Spat, "napoveda.zrusit")]
            }
            OknoSystemu::PotvrdenieRezimu(..) => {
                vec![(Tlacidlo::VlavoVpravo, "napoveda.volba"), (Tlacidlo::Ok, "napoveda.potvrdit")]
            }
            OknoSystemu::OkrajeTv(_) => Vec::new(),
            OknoSystemu::Ziadne => {
                let spat = match self.stranka {
                    StrankaSystemu::Rozsirene => "napoveda.spat",
                    StrankaSystemu::Zakladne => "napoveda.zavriet",
                };
                vec![
                    (Tlacidlo::Ok, "napoveda.otvorit"),
                    (Tlacidlo::Spat, spat),
                    (Tlacidlo::Strana, "napoveda.strana"),
                    (Tlacidlo::Cislice, "napoveda.pismeno"),
                ]
            }
        }
    }

    /// **Fronta C bod 1:** oblasť riadku nápovedy vpravo v riadku nadpisu (prekreslenie pri otvorení výberu).
    fn oblast_napovedy(&self) -> Obdlznik {
        let st = &self.stupnica;
        napoveda::oblast_pri_nadpise(st, W / 3.0, W - st.okraj_x(), self.zakladna_nadpisu(), st.nadpis)
    }

    /// Účarie nadpisu obrazovky.
    fn zakladna_nadpisu(&self) -> f32 {
        self.stupnica.okraj_y() + HORE * self.stupnica.nadpis.velkost
    }

    /// **Fronta C bod 1:** riadok nápovedy (skúšky – obsah podľa stavu obrazovky).
    pub fn riadok_napovedy(&self) -> Vec<(Tlacidlo, &'static str)> {
        self.napoveda()
    }

    /// H170: šírka textov nadpisov skupín a poznámok (stĺpec bez vnútorných okrajov).
    fn sirka_textu(&self) -> f32 {
        self.sirka() - 2.0 * self.vnutri()
    }

    /// H41: možností výberu na obrazovke (rovnaký výpočet ako kreslenie výberu).
    fn vidno_vyberu(&self) -> usize {
        let (st, o) = (&self.stupnica, self.oblast_vyberu());
        let rh = (HORE - DOLE) * st.text.velkost + st.rozmer(24.0);
        (((o.h - 16.0 - 2.0 * st.rozmer(24.0)) / rh).floor() as usize).max(1)
    }

    /// Horný okraj zoznamu (pod nadpisom obrazovky).
    fn hore(&self) -> f32 {
        self.stupnica.okraj_y() + (HORE - DOLE) * self.stupnica.nadpis.velkost + self.stupnica.rozmer(16.0)
    }

    /// H170: medzera medzi stĺpcami a miesto na posuvník vpravo (medzera a dráha).
    fn medzera_stlpcov(&self) -> f32 {
        self.stupnica.rozmer(48.0)
    }

    fn miesto_posuvnika(&self) -> f32 {
        self.stupnica.rozmer(16.0 + prvky_tv::SIRKA_POSUVNIKA)
    }

    /// H170: šírka stĺpca pri dvoch stĺpcoch – celá bezpečná plocha akcie bez medzery a posuvníka.
    fn sirka_dvoch(&self) -> f32 {
        self.sirka_pri(2)
    }

    /// H174 (D2 kontroly H183): šírka stĺpca pri `n` stĺpcoch (celá bezpečná plocha akcie bez medzier a posuvníka).
    fn sirka_pri(&self, n: usize) -> f32 {
        let n = n.max(1) as f32;
        ((W - 2.0 * self.stupnica.akcia_x() - (n - 1.0) * self.medzera_stlpcov() - self.miesto_posuvnika())
            / n)
            .floor()
    }

    /// H174 (D2 kontroly H183): najviac stĺpcov – toľko, koľko ich má šírku na riadok (meno a hodnota, 760 bodov
    /// hustej stupnice), najviac tri.
    fn najviac_stlpcov(&self) -> usize {
        (2..=3).rev().find(|&n| self.sirka_pri(n) >= self.stupnica.rozmer(760.0)).unwrap_or(1)
    }

    /// H170: dva stĺpce, keď sa do stĺpca zmestí riadok (meno a hodnota – 760 bodov hustej stupnice; pri
    /// referencii 444 bodov z 864).
    fn dva_stlpce(&self) -> bool {
        self.sirka_dvoch() >= self.stupnica.rozmer(760.0)
    }

    /// Šírka stĺpca zoznamu: pri dvoch stĺpcoch polovica plochy; pri jednom 900 bodov hustej stupnice (vpravo
    /// ostane miesto pre výber – režim obrazu s „odporúčané“ sa doň zmestí).
    fn sirka(&self) -> f32 {
        if self.stlpcov_n >= 2 {
            self.sirka_pri(self.stlpcov_n)
        } else {
            self.stupnica.rozmer(900.0).min(W - 2.0 * self.stupnica.akcia_x() - self.miesto_posuvnika())
        }
    }

    /// H170: ľavý okraj stĺpca `c`.
    fn x_stlpca(&self, c: usize) -> f32 {
        self.stupnica.akcia_x() + c as f32 * (self.sirka() + self.medzera_stlpcov())
    }

    /// H170: stĺpec prvku `i`.
    fn stlpec(&self, i: usize) -> usize {
        self.rozdel.iter().filter(|&&z| i >= z).count()
    }

    /// Výška prvku a medzera pod ním.
    fn vyska_prvku(&self, k: &Kreslic, p: &Prvok) -> (f32, f32) {
        match p {
            Prvok::Nadpis(_) => (self.vyska_nadpisu(), 0.0),
            Prvok::Riadok(_) => (self.vyska_riadku(), self.medzera_riadkov()),
            Prvok::Poznamka(kl) => (self.vyska_poznamky(k, kl), 0.0),
        }
    }

    /// **H170:** rozloží prvky do stĺpcov – pri dvoch stĺpcoch sa skupiny (nadpis s riadkami a poznámkami) nedelia,
    /// prvý stĺpec má skupiny od začiatku, druhý zvyšok; rozdelenie s najnižším vyšším stĺpcom (pri zhode viac
    /// v prvom stĺpci).
    fn rozloz(&mut self) {
        let n = self.prvky.len();
        let k = Kreslic::novy(1.0, 1.0, 1.0, 0);
        // H174 (D2 kontroly H183): dva stĺpce; keď sa obsah do nich nezmestí nad spodok plochy, tri (ak majú šírku)
        let najviac = if self.dva_stlpce() { self.najviac_stlpcov() } else { 1 };
        let miesto = self.dole() - self.hore();
        let od = if najviac >= 2 { 2 } else { 1 };
        for pocet in od..=najviac {
            self.stlpcov_n = pocet;
            let vysky: Vec<(f32, f32)> = self.prvky.iter().map(|p| self.vyska_prvku(&k, p)).collect();
            let vyska = |a: usize, b: usize| vysky[a..b].iter().map(|(h, m)| h + m).sum::<f32>();
            let nadpisy: Vec<usize> = (1..n).filter(|&i| matches!(self.prvky[i], Prvok::Nadpis(_))).collect();
            // rozdelenie s najnižším najvyšším stĺpcom (pri zhode viac v prvých stĺpcoch)
            let mut najlepsie: (f32, Vec<usize>) = (vyska(0, n), Vec::new());
            if pocet == 2 {
                for &z in &nadpisy {
                    let v = vyska(0, z).max(vyska(z, n));
                    if v <= najlepsie.0 + 0.01 {
                        najlepsie = (v, vec![z]);
                    }
                }
            } else if pocet == 3 {
                for (a, &z1) in nadpisy.iter().enumerate() {
                    for &z2 in &nadpisy[a + 1..] {
                        let v = vyska(0, z1).max(vyska(z1, z2)).max(vyska(z2, n));
                        if v <= najlepsie.0 + 0.01 {
                            najlepsie = (v, vec![z1, z2]);
                        }
                    }
                }
            }
            self.rozdel = najlepsie.1;
            if najlepsie.0 <= miesto + 0.01 {
                break;
            }
        }
        self.stlpcov_n = self.stlpcov();
        let vysky: Vec<(f32, f32)> = self.prvky.iter().map(|p| self.vyska_prvku(&k, p)).collect();
        let (w, hore) = (self.sirka(), self.hore());
        let mut y = [hore; 3];
        self.poloha = (0..n)
            .map(|i| {
                let c = self.stlpec(i);
                let o = Obdlznik::novy(self.x_stlpca(c), y[c], w, vysky[i].0);
                y[c] += vysky[i].0 + vysky[i].1;
                o
            })
            .collect();
    }

    fn prvok(&self, i: usize) -> Obdlznik {
        match self.poloha.get(i) {
            Some(o) => *o,
            None => {
                let y = self.poloha.iter().map(|o| o.y + o.h).fold(self.hore(), f32::max);
                Obdlznik::novy(self.stupnica.akcia_x(), y, self.sirka(), 0.0)
            }
        }
    }

    /// H170: dolný okraj obsahu na stránke (vyšší stĺpec).
    fn koniec_obsahu(&self) -> f32 {
        self.poloha.iter().map(|o| o.y + o.h).fold(self.hore(), f32::max)
    }

    fn na_obrazovke(&self, i: usize) -> Obdlznik {
        let o = self.prvok(i);
        Obdlznik::novy(o.x, o.y - self.posun_y, o.w, o.h)
    }

    /// Posun, aby bol zameraný riadok (s nadpisom skupiny nad ním, ak je) celý v bezpečnej ploche.
    fn posun(&mut self) {
        let o = self.prvok(self.zamerany);
        let hore = if self.zamerany > 0 && matches!(self.prvky[self.zamerany - 1], Prvok::Nadpis(_)) {
            self.prvok(self.zamerany - 1).y
        } else {
            o.y
        };
        let dole = self.dole();
        // poznámky hneď pod zameraným riadkom (posledným v zozname) sa ukážu s ním, ak sa zmestia
        let mut spodok = o.y + o.h;
        for i in self.zamerany + 1..self.prvky.len() {
            if !matches!(self.prvky[i], Prvok::Poznamka(_)) {
                break;
            }
            let p = self.prvok(i);
            if p.y + p.h - hore <= dole - self.hore() {
                spodok = p.y + p.h;
            }
        }
        if hore - self.posun_y < self.hore() {
            self.posun_y = (hore - self.hore()).max(0.0);
        } else if spodok - self.posun_y > dole {
            self.posun_y = spodok - dole;
        }
    }

    /// Možnosti výberu riadku (texty) a vybraná; prázdne = riadok nemá výber.
    fn moznosti(&self, j: Jazyk, r: RiadokSystemu) -> (Vec<String>, usize) {
        let u = &self.udaje;
        match r {
            RiadokSystemu::Jazyk => (
                Jazyk::VSETKY.iter().map(|x| x.nazov().to_string()).collect(),
                Jazyk::VSETKY.iter().position(|x| *x == u.jazyk).unwrap_or(0),
            ),
            RiadokSystemu::KalendarMien => {
                let k = KalendarMien::zvoleny(u.kalendar_mien, u.jazyk);
                (
                    KalendarMien::VSETKY.iter().map(|x| text_kalendara(j, *x).to_string()).collect(),
                    KalendarMien::VSETKY.iter().position(|x| *x == k).unwrap_or(0),
                )
            }
            RiadokSystemu::VelkostPisma => (
                VelkostPisma::VSETKY.iter().map(|v| text_velkosti(j, *v)).collect(),
                VelkostPisma::VSETKY.iter().position(|v| *v == u.velkost_pisma).unwrap_or(1),
            ),
            RiadokSystemu::Rezim => {
                (u.rezimy.iter().map(|r| text_rezimu(j, r)).collect(), u.rezim.min(u.rezimy.len().max(1) - 1))
            }
            RiadokSystemu::Ostrost4k => match u.ostrost_4k {
                Some(o) => (
                    OstrostRozhrania::VSETKY.iter().map(|x| texty::text(j, x.kluc()).to_string()).collect(),
                    OstrostRozhrania::VSETKY.iter().position(|x| *x == o).unwrap_or(0),
                ),
                None => (Vec::new(), 0),
            },
            // H420: zoznamy rozložení; zoznam z karty, ktorý medzi voľbami nie je, ako posledná voľba
            RiadokSystemu::Klavesnica => {
                let (volby, i) = volby_klavesnice(u);
                (volby.iter().map(|v| crate::klavesnica::text_zoznamu(j, v)).collect(), i)
            }
            // H437: Vypnuté / Zapnuté; Viacnásobné stlačenie / Prediktívne
            RiadokSystemu::KlavesnicaAbecedna => (
                ["nastavenia.s3_po_starte.vypnute", "nastavenia.s3_po_starte.zapnute"]
                    .iter()
                    .map(|k| texty::text(j, k).to_string())
                    .collect(),
                usize::from(u.klavesnica_abecedna),
            ),
            RiadokSystemu::PisanieCislicami => (
                ["nastavenia.pisanie_cislicami.viacnasobne", "nastavenia.pisanie_cislicami.prediktivne"]
                    .iter()
                    .map(|k| texty::text(j, k).to_string())
                    .collect(),
                usize::from(u.pisanie_prediktivne),
            ),
            // H383: 3 dni / 5 dní / 7 dní
            RiadokSystemu::DniPocasia => (
                ["nastavenia.dni_pocasia.3", "nastavenia.dni_pocasia.5", "nastavenia.dni_pocasia.7"]
                    .iter()
                    .map(|k| texty::text(j, k).to_string())
                    .collect(),
                crate::domov::DNI_POCASIA.iter().position(|n| *n == u.dni_pocasia).unwrap_or(0),
            ),
            // H340: Vypnuté / Zapnuté
            RiadokSystemu::S3PoStarte => (
                ["nastavenia.s3_po_starte.vypnute", "nastavenia.s3_po_starte.zapnute"]
                    .iter()
                    .map(|k| texty::text(j, k).to_string())
                    .collect(),
                usize::from(u.s3_po_starte),
            ),
            // fronta C bod 7: Vypnutý · 15 … 120 minút · Po skončení filmu
            RiadokSystemu::CasovacVypnutia => match u.casovac {
                Some(c) => (
                    crate::casovac::VOLBY.iter().map(|v| crate::casovac::meno_volby(j, *v)).collect(),
                    crate::casovac::VOLBY.iter().position(|v| *v == c).unwrap_or(0),
                ),
                None => (Vec::new(), 0),
            },
            // H409: Full HD (predvolené) / 4K, ak je k dispozícii
            RiadokSystemu::IptvKvalita => match u.iptv_kvalita_4k {
                Some(b) => (
                    ["nastavenia.iptv_kvalita.fhd", "nastavenia.iptv_kvalita.uhd"]
                        .iter()
                        .map(|k| texty::text(j, k).to_string())
                        .collect(),
                    usize::from(b),
                ),
                None => (Vec::new(), 0),
            },
            // H441: Zapnuté (predvolené) / Vypnuté / úkon Vymazať zapamätané polohy
            RiadokSystemu::IptvPoloha => match u.iptv_pamatat_polohu {
                Some(b) => (
                    [
                        "nastavenia.iptv_poloha.zapnute",
                        "nastavenia.vypnute",
                        "nastavenia.iptv_poloha.vymazat",
                    ]
                    .iter()
                    .map(|k| texty::text(j, k).to_string())
                    .collect(),
                    usize::from(!b),
                ),
                None => (Vec::new(), 0),
            },
            // H357, H364: vypnuté / zapnuté – technické údaje o krabičke
            RiadokSystemu::HlaseniaVon => match u.hlasenia_von {
                Some(b) => (
                    ["nastavenia.hlasenia_von.vypnute", "nastavenia.hlasenia_von.zapnute"]
                        .iter()
                        .map(|k| texty::text(j, k).to_string())
                        .collect(),
                    usize::from(b),
                ),
                None => (Vec::new(), 0),
            },
            // H422: v Základných jednoducho Automaticky / Len stereo; tretia voľba „Vždy AC-3 do TV“ (H331) je
            // v Rozšírených – tu len keď platí (aby bolo vidieť, čo je nastavené)
            RiadokSystemu::PriestorovyZvuk => match u.priestorovy_zvuk {
                Some(a) => {
                    let vzdy = !a && u.priechod_vzdy;
                    let mut kluce =
                        vec!["nastavenia.priestorovy_zvuk.automaticky", "nastavenia.priestorovy_zvuk.stereo"];
                    if vzdy {
                        kluce.push("nastavenia.priestorovy_zvuk.vzdy");
                    }
                    (
                        kluce.iter().map(|k| texty::text(j, k).to_string()).collect(),
                        if vzdy { 2 } else { usize::from(!a) },
                    )
                }
                None => (Vec::new(), 0),
            },
            RiadokSystemu::VyrovnanieFilmov => match u.vyrovnanie_filmov {
                Some(v) => (
                    Rezim::VSETKY.iter().map(|r| texty::text(j, opis_vyrovnania(*r)).to_string()).collect(),
                    Rezim::VSETKY.iter().position(|r| *r == v).unwrap_or(0),
                ),
                None => (Vec::new(), 0),
            },
            // H422: „Vždy AC-3 do TV“ – Vypnuté / Zapnuté
            RiadokSystemu::PriechodVzdy => match u.priestorovy_zvuk {
                Some(a) => (
                    ["nastavenia.vypnute", "nastavenia.zapnute"]
                        .iter()
                        .map(|k| texty::text(j, k).to_string())
                        .collect(),
                    usize::from(!a && u.priechod_vzdy),
                ),
                None => (Vec::new(), 0),
            },
            RiadokSystemu::VystupZvuku if u.vystupy_zvuku.len() > 1 => (
                u.vystupy_zvuku.iter().map(|v| text_vystupu(j, v)).collect(),
                u.vystup_zvuku.min(u.vystupy_zvuku.len() - 1),
            ),
            RiadokSystemu::VzhladObdobia => (
                VolbaVzhladu::VSETKY.iter().map(|v| texty::text(j, v.kluc_textu()).to_string()).collect(),
                VolbaVzhladu::VSETKY.iter().position(|v| *v == u.vzhlad_obdobia).unwrap_or(0),
            ),
            RiadokSystemu::SetricDruh => (
                DruhSetrica::VSETKY.iter().map(|d| texty::text(j, d.kluc()).to_string()).collect(),
                DruhSetrica::VSETKY.iter().position(|d| *d == u.setric.druh).unwrap_or(0),
            ),
            RiadokSystemu::SetricPo => (
                SETRIC_PO_MIN
                    .iter()
                    .map(|m| texty::text_s(j, "nastavenia.setric.min", &[("n", &m.to_string())]))
                    .collect(),
                SETRIC_PO_MIN
                    .iter()
                    .position(|&m| m == u.setric.po_min)
                    .or_else(|| SETRIC_PO_MIN.iter().position(|&m| m == NastaveniaSetrica::default().po_min))
                    .unwrap_or(0),
            ),
            RiadokSystemu::SetricInterval => (
                SETRIC_INTERVAL_S.iter().map(|&sek| text_intervalu(j, sek)).collect(),
                SETRIC_INTERVAL_S.iter().position(|&x| x == u.setric.interval_s).unwrap_or(1),
            ),
            RiadokSystemu::SetricStriedat => (
                SETRIC_STRIEDAT.iter().map(|&s| text_sady(j, s)).collect(),
                SETRIC_STRIEDAT.iter().position(|&s| s == u.setric.striedat).unwrap_or(0),
            ),
            RiadokSystemu::SetricNaObrazku => (
                SETRIC_NA_OBRAZKU
                    .iter()
                    .map(|&(h, p)| texty::text(j, kluc_na_obrazku(h, p)).to_string())
                    .collect(),
                u.setric.na_obrazku(),
            ),
            // H241: úkon súkromného balíka – žiadna vybraná
            // H429: aj Poslať fotky z telefónu (server v domácej sieti len kým je okno otvorené)
            RiadokSystemu::AlbumSukromne => (
                vec![
                    texty::text(j, "nastavenia.album.sukromne.import").to_string(),
                    texty::text(j, "nastavenia.album.telefon").to_string(),
                ],
                usize::MAX,
            ),
            // H240: úkony balíkov šetriča – žiadna vybraná
            RiadokSystemu::SetricBaliky => (
                vec![
                    texty::text(j, "nastavenia.setric.baliky.import").to_string(),
                    texty::text(j, "nastavenia.setric.baliky.export").to_string(),
                ],
                usize::MAX,
            ),
            // H68: úkony (nie voľby) – žiadna vybraná (`usize::MAX`), Odobrať len pri zadanom
            RiadokSystemu::ApiTmdb | RiadokSystemu::ApiSledovanie => {
                let zadany = if r == RiadokSystemu::ApiTmdb { &u.api_tmdb } else { &u.api_sledovanie };
                let mut m = vec![
                    texty::text(
                        j,
                        if zadany.is_some() { "nastavenia.api.zmenit" } else { "nastavenia.api.zadat" },
                    )
                    .to_string(),
                ];
                if zadany.is_some() {
                    m.push(texty::text(j, "nastavenia.api.odobrat").to_string());
                }
                (m, usize::MAX)
            }
            _ => (Vec::new(), 0),
        }
    }

    /// Hodnota riadku vpravo.
    fn hodnota(&self, j: Jazyk, r: RiadokSystemu) -> Option<String> {
        let u = &self.udaje;
        if r == RiadokSystemu::Rezim {
            // v riadku bez „odporúčané“ (to je vo výbere) – hodnota sa zmestí aj pri väčšom písme
            return u.rezimy.get(u.rezim).map(|x| text_rezimu(j, &RezimObrazu { odporucany: false, ..*x }));
        }
        // H174, H201: v riadku krátko (opis je v ponuke výberu)
        if r == RiadokSystemu::VzhladObdobia {
            let kluc = match u.vzhlad_obdobia {
                VolbaVzhladu::Automaticky => "nastavenia.vzhlad.automaticky_kratko",
                v => v.kluc_kratko(),
            };
            return Some(texty::text(j, kluc).to_string());
        }
        // H409: v riadku krátko „Full HD“ / „4K“ (opis voľby je v ponuke výberu)
        if r == RiadokSystemu::IptvKvalita {
            let kluc = if u.iptv_kvalita_4k? {
                "nastavenia.iptv_kvalita.uhd_kratko"
            } else {
                "nastavenia.iptv_kvalita.fhd_kratko"
            };
            return Some(texty::text(j, kluc).to_string());
        }
        // H441: v riadku krátko „Zapnuté“ / „Vypnuté“
        if r == RiadokSystemu::IptvPoloha {
            let kluc = if u.iptv_pamatat_polohu? { "nastavenia.zapnute" } else { "nastavenia.vypnute" };
            return Some(texty::text(j, kluc).to_string());
        }
        // H504: v riadku krátko, kedy sa zapne povie ponuka výberu
        if r == RiadokSystemu::VyrovnanieFilmov {
            return Some(texty::text(j, kluc_vyrovnania(u.vyrovnanie_filmov?)).to_string());
        }
        // H208: okraje automaticky podľa televízora, inak orezanie v bodoch
        if r == RiadokSystemu::OkrajeTv {
            return Some(text_okrajov(j, u.okraje_tv, u.okraje_vlastne));
        }
        let (m, i) = self.moznosti(j, r);
        if let Some(h) = m.into_iter().nth(i) {
            return Some(h);
        }
        match r {
            RiadokSystemu::Format => {
                Some(format!("{} · {}", datum_cislami(2026, 12, 24, j), cislo(1234.5, 1, j)))
            }
            RiadokSystemu::Televizor => u.televizor.clone(),
            RiadokSystemu::VystupZvuku => u.vystupy_zvuku.first().map(|v| text_vystupu(j, v)),
            RiadokSystemu::Pripojenie => self.hodnoty_pripojenia(j).into_iter().next(),
            RiadokSystemu::Verzia => Some(u.verzia.clone()).filter(|v| !v.is_empty()),
            RiadokSystemu::Krabicka => Some(u.krabicka.clone()).filter(|v| !v.is_empty()),
            RiadokSystemu::Teplota => u.teplota_c.map(|t| format!("{}\u{a0}°C", cislo(t as f64, 0, j))),
            RiadokSystemu::ApiTmdb => Some(crate::api_tokeny::text_stavu(j, u.api_tmdb.as_deref())),
            RiadokSystemu::ApiSledovanie => {
                Some(crate::api_tokeny::text_stavu(j, u.api_sledovanie.as_deref()))
            }
            // H240: počet fotiek na karte alebo výsledok importu / exportu
            RiadokSystemu::SetricBaliky => u.stav_balikov.clone(),
            // H241: výsledok importu súkromného balíka (len počty)
            RiadokSystemu::AlbumSukromne => u.stav_albumu.clone(),
            _ => None,
        }
    }

    /// H174 (D2 kontroly H183): hodnota riadka Pripojenie od najúplnejšej po najkratšiu – „Wi-Fi · sieť · 72 % ·
    /// 192.168.1.25“, bez mena siete, bez sily signálu, nakoniec len adresa; kreslenie vezme prvú, ktorá sa zmestí
    /// (adresa IP ostane vidieť aj pri dlhom mene siete).
    fn hodnoty_pripojenia(&self, j: Jazyk) -> Vec<String> {
        let u = &self.udaje;
        let mut casti: Vec<Vec<String>> = match &u.pripojenie {
            Pripojenie::Ziadne => vec![vec![texty::text(j, "nastavenia.siet.ziadne").to_string()]],
            Pripojenie::Ethernet { rychlost_mbit } => {
                let e = texty::text(j, "nastavenia.siet.ethernet").to_string();
                match rychlost_mbit {
                    Some(m) => {
                        vec![vec![e.clone(), format!("{}\u{a0}Mbit/s", cislo(*m as f64, 0, j))], vec![e]]
                    }
                    None => vec![vec![e]],
                }
            }
            Pripojenie::Wifi { siet, signal } => {
                let sila = signal.map(|s| format!("{}\u{a0}%", s.min(100)));
                let mut v =
                    vec![["Wi-Fi".to_string(), siet.clone()].into_iter().chain(sila.clone()).collect()];
                v.push(["Wi-Fi".to_string()].into_iter().chain(sila).collect());
                v.push(vec!["Wi-Fi".to_string()]);
                v
            }
        };
        if let Some(ip) = &u.adresa_ip {
            for c in &mut casti {
                c.push(ip.clone());
            }
            casti.push(vec![ip.clone()]);
        }
        casti.into_iter().map(|c| c.join(" · ")).collect()
    }

    /// H68: meno riadka – služba sledovania s menom z karty, ostatné z katalógu.
    fn nazov(&self, j: Jazyk, r: RiadokSystemu) -> &str {
        match (r, &self.udaje.meno_sledovania) {
            (RiadokSystemu::ApiSledovanie, Some(m)) if !m.trim().is_empty() => m.as_str(),
            (RiadokSystemu::S3PoStarte, _) => {
                let i = Jazyk::VSETKY.iter().position(|x| *x == j).unwrap_or(0);
                self.nazov_s3_po_starte[i].as_str()
            }
            _ => texty::text(j, r.kluc()),
        }
    }

    /// Riadok má výber vpravo.
    fn ma_vyber(&self, r: RiadokSystemu) -> bool {
        !self.moznosti(Jazyk::Sk, r).0.is_empty()
    }

    /// Oblasť výberu hodnoty: H170 – pri dvoch stĺpcoch na mieste druhého stĺpca (ako zameraný riadok), pri
    /// jednom vpravo od zoznamu.
    fn oblast_vyberu(&self) -> Obdlznik {
        if self.stlpcov() >= 2 {
            let x = self.x_stlpca(self.stlpec_vyberu());
            let w = self.sirka();
            return Obdlznik::novy(x - 8.0, self.hore() - 8.0, w + 16.0, self.dole() - self.hore() + 16.0);
        }
        let x = self.stupnica.akcia_x() + self.sirka() + self.miesto_posuvnika() + self.stupnica.rozmer(16.0);
        // H422: aspoň na najdlhšiu voľbu (Základné vo väčšom písme majú jeden široký stĺpec – výber ho prekryje)
        let w = (W - self.stupnica.akcia_x() - x)
            .max(self.stupnica.rozmer(400.0))
            .max(self.sirka_volieb())
            .min(W - 2.0 * self.stupnica.akcia_x());
        let x = (W - self.stupnica.akcia_x() - w).min(x);
        Obdlznik::novy(x - 8.0, self.hore() - 8.0, w + 16.0, self.dole() - self.hore() + 16.0)
    }

    /// **H422:** šírka výberu (bez okraja 8 bodov), do ktorej sa zmestí najdlhšia voľba otvoreného výberu v každom
    /// jazyku – rovnaké miery ako [`Self::kresli_vyber`] (odsadenie, krúžok voľby, medzera); bez výberu 0.
    fn sirka_volieb(&self) -> f32 {
        let OknoSystemu::Vyber(r, _) = self.okno else { return 0.0 };
        let st = &self.stupnica;
        let k = Kreslic::novy(1.0, 1.0, 1.0, 0);
        let text = Jazyk::VSETKY
            .iter()
            .flat_map(|&j| self.moznosti(j, r).0)
            .map(|m| k.sirka(&m, st.text))
            .fold(0.0, f32::max);
        let rk = (st.text.velkost * 0.42).round();
        // + 16 bodov rezerva: text ostane aj pri výbere na okraji plochy akcie v ploche grafiky (o 28 bodov ďalej)
        (text + 2.0 * st.rozmer(24.0) + 2.0 * rk + st.rozmer(16.0) + 16.0).ceil()
    }

    /// H170 (d2 kontroly H179): výber hodnoty leží vľavo od riadka (riadok v pravom stĺpci) – zatvára ho ▶ (späť
    /// k riadku), inak ◀.
    fn vyber_vlavo(&self) -> bool {
        self.stlpcov() >= 2 && self.stlpec_vyberu() < self.stlpec(self.zamerany)
    }

    /// H174: stĺpec, na mieste ktorého leží výber hodnoty – susedný vpravo, pri poslednom stĺpci vľavo.
    fn stlpec_vyberu(&self) -> usize {
        let c = self.stlpec(self.zamerany);
        if c + 1 < self.stlpcov() { c + 1 } else { c.saturating_sub(1) }
    }

    fn cela() -> Option<Obdlznik> {
        Some(Obdlznik::novy(0.0, 0.0, W, H))
    }

    // ------------------------------------------------------------------------------------------ udalosti

    pub fn udalost(&mut self, u: UdalostSystemu) -> OdozvaSystemu {
        match u {
            UdalostSystemu::Udaje(u) => {
                let predtym = self.zameranie();
                self.udaje = *u;
                self.zostav(predtym);
                // H208 (d6 kontroly H211): pri kalibrácii okrajov sa obraz nemení (teplota a sieť každé 3 s)
                let prekresli =
                    if matches!(self.okno, OknoSystemu::OkrajeTv(_)) { None } else { Self::cela() };
                OdozvaSystemu { prikaz: None, prekresli }
            }
            UdalostSystemu::Stupnica(st) => {
                let predtym = self.zameranie();
                // H170 (K1 kontroly H179): aj po zmene veľkosti písma v Nastaveniach hustá stupnica (H422: na
                // Rozšírených; Základné v bežnej stupnici)
                self.zaklad = st;
                self.stupnica = match self.stranka {
                    StrankaSystemu::Zakladne => st,
                    StrankaSystemu::Rozsirene => st.husta(),
                };
                self.posun_y = 0.0;
                self.zostav(predtym);
                OdozvaSystemu { prikaz: None, prekresli: Self::cela() }
            }
            UdalostSystemu::PotvrdRezim(Some(s)) => {
                // predvolene Vrátiť – náhodné OK pri čiernej obrazovke nepotvrdí
                let ponechat = match self.okno {
                    OknoSystemu::PotvrdenieRezimu(_, p) => p,
                    _ => false,
                };
                let bolo = matches!(self.okno, OknoSystemu::PotvrdenieRezimu(..));
                self.okno = OknoSystemu::PotvrdenieRezimu(s, ponechat);
                // otvorenie prekreslí všetko (stmavenie), odpočet len okno
                OdozvaSystemu {
                    prikaz: None,
                    prekresli: if bolo { Some(self.oblast_potvrdenia()) } else { Self::cela() },
                }
            }
            UdalostSystemu::PotvrdRezim(None) => {
                if !matches!(self.okno, OknoSystemu::PotvrdenieRezimu(..)) {
                    return OdozvaSystemu::default();
                }
                self.okno = OknoSystemu::Ziadne;
                OdozvaSystemu { prikaz: None, prekresli: Self::cela() }
            }
            UdalostSystemu::Kluc(k) => self.kluc(k),
        }
    }

    /// Rozmer okna potvrdenia (šírka, výška) a riadky textu.
    fn rozmer_potvrdenia(&self, k: &Kreslic, j: Jazyk, s: u32) -> (f32, f32, Vec<String>) {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let w = r(1000.0).min(W - 2.0 * self.stupnica.akcia_x());
        let p = r(48.0);
        let mut riadky =
            prvky_tv::zalom(k, texty::text(j, "nastavenia.potvrdenie.otazka"), w - 2.0 * p, st.nadpis);
        let n_nadpis = riadky.len();
        let popis = texty::text_s(j, "nastavenia.potvrdenie.popis", &[("s", &s.to_string())]);
        riadky.extend(prvky_tv::zalom(k, &popis, w - 2.0 * p, st.text));
        let th = r(72.0).max((HORE - DOLE) * st.text.velkost + r(16.0));
        let h = 2.0 * p
            + n_nadpis as f32 * prvky_tv::rozstup_riadkov(st.nadpis)
            + (riadky.len() - n_nadpis) as f32 * prvky_tv::rozstup_riadkov(st.text)
            + r(16.0)
            + r(32.0)
            + th;
        (w, h.min(H - 2.0 * self.stupnica.akcia_y()), riadky)
    }

    /// Oblasť okna potvrdenia (s rezervou na rámik zamerania) – pri odpočte sa prekreslí len ona. Výška sa počíta
    /// pre najdlhší text odpočtu (dve číslice), aby sa oblasť medzi sekundami nemenila.
    fn oblast_potvrdenia(&self) -> Obdlznik {
        let k = Kreslic::novy(1.0, 1.0, 1.0, 0);
        let h = Jazyk::VSETKY.iter().map(|j| self.rozmer_potvrdenia(&k, *j, 88).1).fold(0.0, f32::max);
        let w = self.stupnica.rozmer(1000.0).min(W - 2.0 * self.stupnica.akcia_x());
        let d = 16.0;
        Obdlznik::novy((W - w) / 2.0 - d, (H - h) / 2.0 - d, w + 2.0 * d, h + 2.0 * d)
    }

    fn vyber(&mut self, r: RiadokSystemu, i: usize) -> PrikazSystemu {
        let u = &mut self.udaje;
        match r {
            RiadokSystemu::Jazyk => {
                u.jazyk = Jazyk::VSETKY[i.min(2)];
                PrikazSystemu::Jazyk(u.jazyk)
            }
            RiadokSystemu::KalendarMien => {
                let k = KalendarMien::VSETKY[i.min(2)];
                u.kalendar_mien = Some(k);
                PrikazSystemu::KalendarMien(k)
            }
            RiadokSystemu::VelkostPisma => {
                u.velkost_pisma = VelkostPisma::VSETKY[i.min(3)];
                PrikazSystemu::VelkostPisma(u.velkost_pisma)
            }
            RiadokSystemu::Rezim => {
                u.rezim = i;
                PrikazSystemu::Rezim(i)
            }
            RiadokSystemu::Ostrost4k => {
                let o = OstrostRozhrania::VSETKY[i.min(1)];
                u.ostrost_4k = Some(o);
                PrikazSystemu::Ostrost4k(o)
            }
            RiadokSystemu::VzhladObdobia => {
                u.vzhlad_obdobia = VolbaVzhladu::VSETKY[i.min(VolbaVzhladu::VSETKY.len() - 1)];
                PrikazSystemu::VzhladObdobia(u.vzhlad_obdobia)
            }
            RiadokSystemu::SetricDruh
            | RiadokSystemu::SetricPo
            | RiadokSystemu::SetricInterval
            | RiadokSystemu::SetricNaObrazku
            | RiadokSystemu::SetricStriedat => {
                let n = &mut u.setric;
                match r {
                    RiadokSystemu::SetricDruh => {
                        n.druh = DruhSetrica::VSETKY[i.min(DruhSetrica::VSETKY.len() - 1)]
                    }
                    RiadokSystemu::SetricPo => n.po_min = SETRIC_PO_MIN[i.min(SETRIC_PO_MIN.len() - 1)],
                    RiadokSystemu::SetricInterval => {
                        n.interval_s = SETRIC_INTERVAL_S[i.min(SETRIC_INTERVAL_S.len() - 1)]
                    }
                    RiadokSystemu::SetricStriedat => {
                        n.striedat = SETRIC_STRIEDAT[i.min(SETRIC_STRIEDAT.len() - 1)]
                    }
                    _ => (n.hodiny, n.prelinanie) = SETRIC_NA_OBRAZKU[i.min(SETRIC_NA_OBRAZKU.len() - 1)],
                }
                let nove = *n;
                // pri albume pribudnú riadky (interval, Na obrázku)
                if r == RiadokSystemu::SetricDruh {
                    self.zostav(Some(r));
                }
                PrikazSystemu::Setric(nove)
            }
            // H239: Automaticky (0) / Len stereo (1); H331: Vždy AC-3 do TV (2)
            RiadokSystemu::PriestorovyZvuk => {
                u.priestorovy_zvuk = Some(i == 0);
                u.priechod_vzdy = i == 2;
                self.zostav(Some(r)); // poznámka vyrovnania hlasitosti
                if i == 2 {
                    PrikazSystemu::PriestorovyZvukVzdy
                } else {
                    PrikazSystemu::PriestorovyZvuk(i == 0)
                }
            }
            RiadokSystemu::VyrovnanieFilmov => {
                let v = Rezim::VSETKY[i.min(Rezim::VSETKY.len() - 1)];
                u.vyrovnanie_filmov = Some(v);
                PrikazSystemu::VyrovnanieFilmov(v)
            }
            // H241: import súkromného balíka do Albumu
            // H429: druhý úkon – fotky z telefónu v domácej sieti
            RiadokSystemu::AlbumSukromne if i == 1 => PrikazSystemu::AlbumZTelefonu,
            RiadokSystemu::AlbumSukromne => PrikazSystemu::AlbumImport,
            // H357: vypnuté (0) / zapnuté (1)
            RiadokSystemu::HlaseniaVon => {
                u.hlasenia_von = Some(i == 1);
                PrikazSystemu::HlaseniaVon(i == 1)
            }
            // H441: Zapnuté (0) / Vypnuté (1); Vymazať zapamätané polohy (2) je úkon – voľba ostane
            RiadokSystemu::IptvPoloha if i == 2 => PrikazSystemu::IptvVymazatPolohy,
            RiadokSystemu::IptvPoloha => {
                u.iptv_pamatat_polohu = Some(i == 0);
                PrikazSystemu::IptvPamatatPolohu(i == 0)
            }
            // H409: Full HD (0) / 4K, ak je k dispozícii (1)
            RiadokSystemu::IptvKvalita => {
                u.iptv_kvalita_4k = Some(i == 1);
                PrikazSystemu::IptvKvalita4k(i == 1)
            }
            // fronta C bod 7: voľba časovača (hostiteľ ju pošle správcovi systému)
            RiadokSystemu::CasovacVypnutia => {
                let v = crate::casovac::VOLBY.get(i).copied().flatten();
                u.casovac = Some(v);
                PrikazSystemu::CasovacVypnutia(v)
            }
            // H420: voľba zoznamu rozložení (posledná môže byť zoznam z karty – ten sa nemení)
            RiadokSystemu::Klavesnica => {
                let (volby, _) = volby_klavesnice(u);
                let z = crate::klavesnica::ZoznamRozlozeni::novy(&volby[i.min(volby.len() - 1)]);
                u.klavesnica = z.ako_zoznam().to_vec();
                PrikazSystemu::Klavesnica(z)
            }
            // H437: abecedná klávesnica, písanie číslicami
            RiadokSystemu::KlavesnicaAbecedna => {
                u.klavesnica_abecedna = i == 1;
                PrikazSystemu::KlavesnicaAbecedna(u.klavesnica_abecedna)
            }
            RiadokSystemu::PisanieCislicami => {
                u.pisanie_prediktivne = i == 1;
                PrikazSystemu::PisanieCislicami(u.pisanie_prediktivne)
            }
            // H383: 3 / 5 / 7 dní
            RiadokSystemu::DniPocasia => {
                u.dni_pocasia =
                    crate::domov::DNI_POCASIA.get(i).copied().unwrap_or(crate::domov::DNI_POCASIA[0]);
                PrikazSystemu::DniPocasia(u.dni_pocasia)
            }
            // H340: Vypnuté (0) / Zapnuté (1)
            RiadokSystemu::S3PoStarte => {
                u.s3_po_starte = i == 1;
                PrikazSystemu::S3PoStarte(u.s3_po_starte)
            }
            // H240: import / export balíkov šetriča
            RiadokSystemu::SetricBaliky => {
                if i == 0 {
                    PrikazSystemu::SetricImport
                } else {
                    PrikazSystemu::SetricExport
                }
            }
            // H68: Zadať (Zmeniť) ovládačom / Odobrať
            RiadokSystemu::ApiTmdb | RiadokSystemu::ApiSledovanie => {
                let d = if r == RiadokSystemu::ApiTmdb { DruhApi::Tmdb } else { DruhApi::Sledovanie };
                if i == 0 { PrikazSystemu::ApiZadaj(d) } else { PrikazSystemu::ApiOdober(d) }
            }
            // H422: Vždy AC-3 do TV – Zapnuté (1) = `zvuk_vystup=priechod`; Vypnuté (0) = Automaticky (predvolené;
            // volá sa len pri zmene – OK na platnej voľbe výber len zavrie)
            RiadokSystemu::PriechodVzdy => {
                u.priestorovy_zvuk = Some(i == 0);
                u.priechod_vzdy = i == 1;
                if i == 1 { PrikazSystemu::PriestorovyZvukVzdy } else { PrikazSystemu::PriestorovyZvuk(true) }
            }
            _ => {
                u.vystup_zvuku = i;
                PrikazSystemu::VystupZvuku(i)
            }
        }
    }

    fn kluc(&mut self, k: Kluc) -> OdozvaSystemu {
        let nic = OdozvaSystemu::default();
        if let OknoSystemu::OkrajeTv(o) = self.okno {
            return self.kluc_okrajov(o, k);
        }
        if let OknoSystemu::PotvrdenieRezimu(s, ponechat) = self.okno {
            return match k {
                Kluc::Vlavo | Kluc::Vpravo => {
                    self.okno = OknoSystemu::PotvrdenieRezimu(s, !ponechat);
                    OdozvaSystemu { prikaz: None, prekresli: Some(self.oblast_potvrdenia()) }
                }
                Kluc::Ok | Kluc::Spat => {
                    self.okno = OknoSystemu::Ziadne;
                    let prikaz = if k == Kluc::Ok && ponechat {
                        PrikazSystemu::PonechajRezim
                    } else {
                        PrikazSystemu::VratRezim
                    };
                    OdozvaSystemu { prikaz: Some(prikaz), prekresli: Self::cela() }
                }
                _ => nic,
            };
        }
        if let OknoSystemu::Vyber(r, i) = self.okno {
            let n = self.moznosti(Jazyk::Sk, r).0.len();
            match k {
                Kluc::Hore if i > 0 => self.okno = OknoSystemu::Vyber(r, i - 1),
                Kluc::Dole if i + 1 < n => self.okno = OknoSystemu::Vyber(r, i + 1),
                // skok na písmeno vo výbere (mená v jazyku obrazovky) – `tv::zoznam`
                k if crate::zoznam::je_skok(k) => {
                    let (m, _) = self.moznosti(self.udaje.jazyk, r);
                    match crate::zoznam::skok(m.iter().map(|x| x.as_str()), i, k) {
                        Some(n) if n != i => self.okno = OknoSystemu::Vyber(r, n),
                        _ => return nic,
                    }
                }
                // H41: o stranu (CH±, Page Up / Page Down), prvá / posledná (Home / End) – `tv::zoznam`
                k if crate::zoznam::je_presun(k) => match crate::zoznam::presun(k, i, n, self.vidno_vyberu())
                {
                    Some(n) if n != i => self.okno = OknoSystemu::Vyber(r, n),
                    _ => return nic,
                },
                // H422: „Vždy AC-3 do TV“ – platná voľba nič nemení (Vypnuté by inak prepísalo Len stereo na
                // Automaticky)
                Kluc::Ok if r == RiadokSystemu::PriechodVzdy && i == self.moznosti(Jazyk::Sk, r).1 => {
                    self.okno = OknoSystemu::Ziadne;
                    return OdozvaSystemu { prikaz: None, prekresli: Self::cela() };
                }
                Kluc::Ok => {
                    let prikaz = self.vyber(r, i);
                    self.okno = OknoSystemu::Ziadne;
                    return OdozvaSystemu { prikaz: Some(prikaz), prekresli: Self::cela() };
                }
                // H170 (d2): zatvára šípka smerom späť k riadku (opačná ako strana výberu)
                k if k == Kluc::Spat || k == if self.vyber_vlavo() { Kluc::Vpravo } else { Kluc::Vlavo } => {
                    self.okno = OknoSystemu::Ziadne;
                    return OdozvaSystemu { prikaz: None, prekresli: Self::cela() };
                }
                _ => return nic,
            }
            return OdozvaSystemu { prikaz: None, prekresli: Some(self.oblast_vyberu()) };
        }
        let stary = (self.zamerany, self.posun_y);
        match k {
            Kluc::Hore | Kluc::Dole => {
                let smer: isize = if k == Kluc::Hore { -1 } else { 1 };
                let mut i = self.zamerany as isize + smer;
                while i >= 0 && (i as usize) < self.prvky.len() {
                    if matches!(self.prvky[i as usize], Prvok::Riadok(_)) {
                        self.zamerany = i as usize;
                        break;
                    }
                    i += smer;
                }
                self.posun();
            }
            Kluc::Ok => {
                let Some(r) = self.zameranie() else { return nic };
                return match r {
                    RiadokSystemu::Doplnky => {
                        OdozvaSystemu { prikaz: Some(PrikazSystemu::Doplnky), prekresli: None }
                    }
                    RiadokSystemu::ZdrojeIptv => {
                        OdozvaSystemu { prikaz: Some(PrikazSystemu::ZdrojeIptv), prekresli: None }
                    }
                    RiadokSystemu::ServerMedii => {
                        OdozvaSystemu { prikaz: Some(PrikazSystemu::ServerMedii), prekresli: None }
                    }
                    RiadokSystemu::ApiTelefon => {
                        OdozvaSystemu { prikaz: Some(PrikazSystemu::ApiSparovanie), prekresli: None }
                    }
                    RiadokSystemu::SetricUkazka => {
                        OdozvaSystemu { prikaz: Some(PrikazSystemu::SetricUkazka), prekresli: None }
                    }
                    RiadokSystemu::KopiaSystemu => {
                        OdozvaSystemu { prikaz: Some(PrikazSystemu::KopiaSystemu), prekresli: None }
                    }
                    RiadokSystemu::NahlasitProblem => {
                        OdozvaSystemu { prikaz: Some(PrikazSystemu::NahlasitProblem), prekresli: None }
                    }
                    RiadokSystemu::VypnutKrabicku => {
                        OdozvaSystemu { prikaz: Some(PrikazSystemu::VypnutKrabicku), prekresli: None }
                    }
                    RiadokSystemu::Pomocnik => {
                        OdozvaSystemu { prikaz: Some(PrikazSystemu::Pomocnik), prekresli: None }
                    }
                    // H422: Rozšírené nastavenia – riadok zameraný pri poslednom odchode, inak prvý
                    RiadokSystemu::Rozsirene => {
                        self.prepni(StrankaSystemu::Rozsirene, self.zamerany_rozsirene);
                        OdozvaSystemu { prikaz: None, prekresli: Self::cela() }
                    }
                    // H208: kalibrácia okrajov – od orezania, ktoré platí
                    RiadokSystemu::OkrajeTv => {
                        self.okno = OknoSystemu::OkrajeTv(self.udaje.okraje_tv);
                        OdozvaSystemu { prikaz: None, prekresli: Self::cela() }
                    }
                    r if self.ma_vyber(r) => {
                        let (m, i) = self.moznosti(Jazyk::Sk, r);
                        // H68: úkony nemajú vybranú – zameraný prvý
                        let i = if i < m.len() { i } else { 0 };
                        self.okno = OknoSystemu::Vyber(r, i);
                        // riadok stratí rámik a dostane zvýraznenie, vpravo sa otvorí výber
                        let o = self.na_obrazovke(self.zamerany);
                        let riadok = Obdlznik::novy(o.x - 12.0, o.y - 12.0, o.w + 24.0, o.h + 24.0);
                        // fronta C bod 1: aj riadok nápovedy (OK vybrať · Späť zrušiť)
                        let napoveda = self.oblast_napovedy();
                        OdozvaSystemu {
                            prikaz: None,
                            prekresli: Some(riadok.spoj(&self.oblast_vyberu()).spoj(&napoveda)),
                        }
                    }
                    _ => nic,
                };
            }
            // H170: ◀ ▶ do susedného stĺpca – riadok s najbližším stredom (na stránke)
            Kluc::Vlavo | Kluc::Vpravo if self.stlpcov() >= 2 => {
                let c = self.stlpec(self.zamerany);
                let ciel = if k == Kluc::Vpravo { c + 1 } else { c.wrapping_sub(1) };
                let o = self.prvok(self.zamerany);
                let stred = o.y + o.h / 2.0;
                let najblizsi = (0..self.prvky.len())
                    .filter(|&i| matches!(self.prvky[i], Prvok::Riadok(_)) && self.stlpec(i) == ciel)
                    .min_by(|&a, &b| {
                        let d = |i: usize| {
                            let p = self.prvok(i);
                            (p.y + p.h / 2.0 - stred).abs()
                        };
                        d(a).total_cmp(&d(b))
                    });
                let Some(i) = najblizsi else { return nic };
                self.zamerany = i;
                self.posun();
            }
            // H422: Späť z Rozšírených do Základných na „Rozšírené nastavenia“; zo Základných zavrie Nastavenia
            Kluc::Spat if self.stranka == StrankaSystemu::Rozsirene => {
                self.zamerany_rozsirene = self.zameranie();
                self.prepni(StrankaSystemu::Zakladne, Some(RiadokSystemu::Rozsirene));
                return OdozvaSystemu { prikaz: None, prekresli: Self::cela() };
            }
            Kluc::Spat => return OdozvaSystemu { prikaz: Some(PrikazSystemu::Zavriet), prekresli: None },
            // H41: o stranu (CH±, Page Up / Page Down) a prvý / posledný riadok (Home / End) – nadpisy skupín sa
            // preskočia (`tv::zoznam`)
            k if crate::zoznam::je_presun(k) => {
                let riadky: Vec<usize> =
                    (0..self.prvky.len()).filter(|&i| matches!(self.prvky[i], Prvok::Riadok(_))).collect();
                let od = riadky.iter().position(|&i| i == self.zamerany).unwrap_or(0);
                let n = crate::zoznam::presun(k, od, riadky.len(), self.riadkov_na_obrazovke());
                let Some(n) = n else { return nic };
                self.zamerany = riadky[n];
                self.posun();
            }
            // skok na písmeno podľa mena riadka (Jazyk, Kalendár mien, …) – `tv::zoznam`
            k if crate::zoznam::je_skok(k) => {
                let j = self.udaje.jazyk;
                let riadky: Vec<(usize, &str)> = self
                    .prvky
                    .iter()
                    .enumerate()
                    .filter_map(|(i, p)| match p {
                        Prvok::Riadok(r) => Some((i, self.nazov(j, *r))),
                        Prvok::Nadpis(_) | Prvok::Poznamka(_) => None,
                    })
                    .collect();
                let od = riadky.iter().position(|(i, _)| *i == self.zamerany).unwrap_or(0);
                let Some(n) = crate::zoznam::skok(riadky.iter().map(|x| x.1), od, k) else { return nic };
                self.zamerany = riadky[n].0;
                self.posun();
            }
            _ => return nic,
        }
        if (self.zamerany, self.posun_y) == stary {
            return nic;
        }
        if self.posun_y != stary.1 {
            return OdozvaSystemu { prikaz: None, prekresli: Self::cela() };
        }
        let a = self.na_obrazovke(stary.0);
        let b = self.na_obrazovke(self.zamerany);
        let d = 12.0;
        let o = a.spoj(&b);
        OdozvaSystemu {
            prikaz: None,
            prekresli: Some(Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, o.h + 2.0 * d)),
        }
    }

    // ------------------------------------------------------------------------------------------ kreslenie

    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        // H208 (d6 kontroly H211): kalibrácia okrajov prekryje celú obrazovku – Nastavenia pod ňou sa nekreslia
        // (každá šípka = len plocha, rámik a návod)
        if let OknoSystemu::OkrajeTv(o) = self.okno {
            self.kresli_okraje(&mut k, v, o);
            return k;
        }
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        // H170 (D2): texty v bezpečnej ploche grafiky 5 %
        let nadpis = match self.stranka {
            StrankaSystemu::Zakladne => "nastavenia.nadpis",
            StrankaSystemu::Rozsirene => "nastavenia.rozsirene",
        };
        k.text(texty::text(j, nadpis), st.okraj_x(), self.zakladna_nadpisu(), st.nadpis, t.text);
        let w_nadpisu = k.sirka(texty::text(j, nadpis), st.nadpis);
        // fronta C bod 1: riadok nápovedy vpravo v riadku nadpisu (pás dole by na 02 vzal riadky a poznámky);
        // okná výberu a potvrdenia sa ho nedotknú (výber začína pod nadpisom)
        napoveda::kresli_pri_nadpise(
            &mut k,
            v,
            st,
            (st.okraj_x() + w_nadpisu + st.rozmer(48.0)).max(W / 3.0),
            W - st.okraj_x(),
            self.zakladna_nadpisu(),
            st.nadpis,
            &self.napoveda(),
        );
        let hore = self.hore();
        let p = self.vnutri();
        let sirka = self.sirka_textu();
        // H170: výber hodnoty pri dvoch stĺpcoch leží na mieste druhého stĺpca – ten sa nekreslí
        let skryty = match self.okno {
            OknoSystemu::Vyber(..) if self.stlpcov() >= 2 => Some(self.stlpec_vyberu()),
            _ => None,
        };
        for (i, prvok) in self.prvky.iter().enumerate() {
            let o = self.na_obrazovke(i);
            // len celé prvky v bezpečnej ploche pod nadpisom
            if o.y < hore - 0.5 || o.y + o.h > self.dole() + 0.5 || skryty == Some(self.stlpec(i)) {
                continue;
            }
            match prvok {
                Prvok::Nadpis(kl) => {
                    // nadpis skupiny len s jej prvým riadkom (nie osamotený dole)
                    let dalsi = self.na_obrazovke(i + 1);
                    if dalsi.y + dalsi.h > self.dole() + 0.5 {
                        continue;
                    }
                    let z = o.y + o.h - self.pod_nadpisom() + DOLE * st.popis.velkost;
                    k.text(
                        &skrat(&k, texty::text(j, kl), sirka, st.popis),
                        o.x + p,
                        z,
                        st.popis,
                        t.text_druhy,
                    );
                }
                Prvok::Poznamka(kl) => {
                    let mut z = o.y + r(16.0) + HORE * st.popis.velkost;
                    for riadok in
                        prvky_tv::zalom(&k, texty::text(j, kl), sirka, st.popis).iter().take(RIADKOV_POZNAMKY)
                    {
                        k.text(riadok, o.x + p, z, st.popis, t.text_druhy);
                        z += rozstup_riadkov(st.popis);
                    }
                }
                Prvok::Riadok(rd) => {
                    let zamerany = i == self.zamerany && self.okno == OknoSystemu::Ziadne;
                    let vybrany = matches!(self.okno, OknoSystemu::Vyber(x, _) if x == *rd);
                    let fill = if zamerany {
                        zmiesaj(t.plocha_vyssia, t.akcent, 70)
                    } else if vybrany {
                        zmiesaj(t.plocha_vyssia, t.akcent, 30)
                    } else {
                        t.plocha_vyssia
                    };
                    k.obdlznik(o.x, o.y, o.w, o.h, R_VELKE, fill);
                    let nazov = self.nazov(j, *rd);
                    let z = zakladna_v_strede(o.y, o.h, st.text);
                    // odkaz na inú obrazovku má vpravo „Otvoriť“, hodnota dostane najviac 55 % šírky
                    let hodnota = match rd {
                        RiadokSystemu::Doplnky
                        | RiadokSystemu::ZdrojeIptv
                        | RiadokSystemu::ServerMedii
                        | RiadokSystemu::KopiaSystemu
                        | RiadokSystemu::Pomocnik
                        | RiadokSystemu::NahlasitProblem
                        | RiadokSystemu::ApiTelefon => Some(texty::text(j, "nastavenia.otvorit").to_string()),
                        RiadokSystemu::SetricUkazka => {
                            Some(texty::text(j, "nastavenia.setric.spustit").to_string())
                        }
                        RiadokSystemu::VypnutKrabicku => {
                            Some(texty::text(j, "nastavenia.vypnut_krabicku.akcia").to_string())
                        }
                        // H422: ďalšia stránka
                        RiadokSystemu::Rozsirene => Some("›".to_string()),
                        // H174 (D2 kontroly H183): pripojenie s adresou IP – najúplnejšia hodnota, ktorá sa zmestí
                        RiadokSystemu::Pripojenie => {
                            let sirka = (o.w - 2.0 * p) * 0.6;
                            let v = self.hodnoty_pripojenia(j);
                            let vhodna = v.iter().find(|h| k.sirka(h, st.text) <= sirka).cloned();
                            vhodna.or_else(|| v.last().map(|h| skrat(&k, h, sirka, st.text)))
                        }
                        _ => self.hodnota(j, *rd).map(|h| skrat(&k, &h, (o.w - 2.0 * p) * 0.55, st.text)),
                    };
                    let w_h = hodnota.as_ref().map_or(0.0, |h| k.sirka(h, st.text) + r(24.0));
                    k.text(&skrat(&k, nazov, o.w - 2.0 * p - w_h, st.text), o.x + p, z, st.text, t.text);
                    if let Some(h) = hodnota {
                        // na ploche riadku má sivý text malý kontrast – hodnota v plnej farbe textu
                        k.text_vpravo(&h, o.x + o.w - p, z, st.text, t.text);
                    }
                    if zamerany {
                        prvky_tv::zameranie(&mut k, t, o.x, o.y, o.w, o.h, R_VELKE);
                    }
                }
            }
        }
        // posuvník vpravo od zoznamu (H170: od posledného stĺpca) – zoznam pokračuje (vlastník 5. 12.)
        let dole = self.dole();
        let koniec = self.koniec_obsahu();
        prvky_tv::posuvnik(
            &mut k,
            t,
            self.x_stlpca(self.stlpcov() - 1) + self.sirka() + r(16.0),
            hore,
            r(prvky_tv::SIRKA_POSUVNIKA),
            dole - hore,
            self.posun_y,
            dole - hore,
            koniec - hore,
        );
        match self.okno {
            OknoSystemu::Vyber(rd, zam) => self.kresli_vyber(&mut k, v, rd, zam),
            OknoSystemu::PotvrdenieRezimu(s, ponechat) => self.kresli_potvrdenie(&mut k, v, s, ponechat),
            OknoSystemu::OkrajeTv(o) => self.kresli_okraje(&mut k, v, o),
            OknoSystemu::Ziadne => {}
        }
        k
    }

    /// **H208: kalibrácia okrajov TV** (Nastavenia → Obraz → „Prispôsobiť okraje TV“) – celá obrazovka: rámik,
    /// ktorého vonkajšia hrana leží na hranici orezania `o` (pri správnom nastavení presne na okraji obrazu, ktorý
    /// televízor ukáže), zvýraznené rohy a uprostred návod s hodnotami. Kreslí sa len po stlačení klávesu
    /// (chladný systém).
    fn kresli_okraje(&self, k: &mut Kreslic, v: &Vzhlad, o: OkrajeTv) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        // nepriehľadná plocha – zoznam pod ňou by rámik rušil
        k.obdlznik(0.0, 0.0, W, H, 0.0, t.okolie);
        let (ox, oy) = (o.x as f32, o.y as f32);
        let (w, h) = (W - 2.0 * ox, H - 2.0 * oy);
        k.ram_dnu(ox, oy, w, h, 0.0, HRUBKA_RAMIKA_OKRAJOV, t.akcent);
        // rohy rámika zvýraznené (z gauča hneď vidno, či je roh na okraji obrazu)
        let (a, d) = (64.0, HRUBKA_RAMIKA_OKRAJOV + 12.0);
        let hr = 2.0 * HRUBKA_RAMIKA_OKRAJOV;
        for (x0, y0, sx, sy) in [
            (ox, oy, 1.0, 1.0),
            (W - ox, oy, -1.0, 1.0),
            (ox, H - oy, 1.0, -1.0),
            (W - ox, H - oy, -1.0, -1.0),
        ] {
            let x = if sx > 0.0 { x0 } else { x0 - a };
            let y = if sy > 0.0 { y0 } else { y0 - hr };
            k.obdlznik(x, y, a, hr, 0.0, t.akcent);
            let x = if sx > 0.0 { x0 } else { x0 - hr };
            let y = if sy > 0.0 { y0 } else { y0 - a };
            k.obdlznik(x, y, hr, a, 0.0, t.akcent);
        }
        // panel s návodom v strede (nepriehľadný – text nad rámikom by inak splýval)
        let p = r(40.0);
        let pw = r(1000.0).min(w - 2.0 * (d + a + 24.0));
        let mut riadky: Vec<(String, orchidea_vzhlad::miery::Rez, u32)> =
            vec![(texty::text(j, "nastavenia.okraje.nadpis").to_string(), st.nadpis, t.text)];
        for kl in ["nastavenia.okraje.navod", "nastavenia.okraje.sipky"] {
            for x in prvky_tv::zalom(k, texty::text(j, kl), pw - 2.0 * p, st.text) {
                riadky.push((x, st.text, t.text));
            }
        }
        let hodnoty = texty::text_s(
            j,
            "nastavenia.okraje.hodnoty",
            &[("x", &o.x.to_string()), ("y", &o.y.to_string())],
        );
        riadky.push((hodnoty, st.text, t.text));
        for x in prvky_tv::zalom(k, texty::text(j, "nastavenia.okraje.klavesy"), pw - 2.0 * p, st.popis) {
            riadky.push((x, st.popis, t.text_druhy));
        }
        let ph = 2.0 * p + riadky.iter().map(|(_, rez, _)| rozstup_riadkov(*rez)).sum::<f32>() + r(32.0);
        let (x, y) = ((W - pw) / 2.0, ((H - ph) / 2.0).max(oy + d + a + 8.0));
        k.obdlznik(x, y, pw, ph, R_VELKE, t.plocha);
        k.ram_dnu(x, y, pw, ph, R_VELKE, 2.0, t.okraj_silny);
        let mut z = y + p;
        for (i, (riadok, rez, farba)) in riadky.iter().enumerate() {
            k.text(riadok, x + p, z + HORE * rez.velkost, *rez, *farba);
            z += rozstup_riadkov(*rez);
            if i == 0 {
                z += r(16.0);
            }
        }
    }

    /// **H208:** klávesy kalibrácie okrajov – ▶ ◀ rámik širší / užší, ▲ ▼ vyšší / nižší (o [`OkrajeTv::KROK`]
    /// bodov), OK uloží, **0** alebo Ponuka vráti automatické okraje (podľa EDID), Späť zruší.
    fn kluc_okrajov(&mut self, o: OkrajeTv, k: Kluc) -> OdozvaSystemu {
        let krok = OkrajeTv::KROK;
        let nove = match k {
            Kluc::Vpravo => OkrajeTv { x: o.x.saturating_sub(krok), ..o },
            Kluc::Vlavo => OkrajeTv { x: o.x + krok, ..o }.obmedz(),
            Kluc::Hore => OkrajeTv { y: o.y.saturating_sub(krok), ..o },
            Kluc::Dole => OkrajeTv { y: o.y + krok, ..o }.obmedz(),
            Kluc::Ok => {
                self.okno = OknoSystemu::Ziadne;
                self.udaje.okraje_tv = o;
                self.udaje.okraje_vlastne = true;
                return OdozvaSystemu {
                    prikaz: Some(PrikazSystemu::OkrajeTv(Some(o))),
                    prekresli: Self::cela(),
                };
            }
            Kluc::Cislica(0) | Kluc::Ponuka => {
                self.okno = OknoSystemu::Ziadne;
                self.udaje.okraje_vlastne = false;
                return OdozvaSystemu {
                    prikaz: Some(PrikazSystemu::OkrajeTv(None)),
                    prekresli: Self::cela(),
                };
            }
            Kluc::Spat => {
                self.okno = OknoSystemu::Ziadne;
                return OdozvaSystemu { prikaz: None, prekresli: Self::cela() };
            }
            _ => return OdozvaSystemu::default(),
        };
        if nove == o {
            return OdozvaSystemu::default();
        }
        self.okno = OknoSystemu::OkrajeTv(nove);
        OdozvaSystemu { prikaz: None, prekresli: Self::cela() }
    }

    fn kresli_potvrdenie(&self, k: &mut Kreslic, v: &Vzhlad, s: u32, ponechat: bool) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        k.obdlznik_a(0.0, 0.0, W, H, 0.0, 0x000000, 140.0);
        let (w, h, riadky) = self.rozmer_potvrdenia(k, j, s);
        let n_nadpis =
            prvky_tv::zalom(k, texty::text(j, "nastavenia.potvrdenie.otazka"), w - 2.0 * r(48.0), st.nadpis)
                .len();
        let p = r(48.0);
        let (x, y) = ((W - w) / 2.0, (H - h) / 2.0);
        // nepriehľadný panel – sklo nad stmaveným obrazom by text stlmilo
        k.obdlznik(x, y, w, h, R_VELKE, t.plocha);
        k.ram_dnu(x, y, w, h, R_VELKE, 2.0, t.okraj_silny);
        let mut z = y + p;
        for (i, riadok) in riadky.iter().enumerate() {
            let rez = if i < n_nadpis { st.nadpis } else { st.text };
            k.text(riadok, x + p, z + HORE * rez.velkost, rez, t.text);
            z += prvky_tv::rozstup_riadkov(rez);
            if i + 1 == n_nadpis {
                // medzera medzi otázkou a vysvetlením
                z += r(16.0);
            }
        }
        let th = r(72.0).max((HORE - DOLE) * st.text.velkost + r(16.0));
        let ty = y + h - p - th;
        let mut tx = x + p;
        for (i, kl) in ["nastavenia.potvrdenie.ponechat", "nastavenia.potvrdenie.vratit"].iter().enumerate() {
            let s = texty::text(j, kl);
            let tw = k.sirka(s, st.text) + r(64.0);
            let zamerany = (i == 0) == ponechat;
            let fill = if zamerany { zmiesaj(t.plocha_vyssia, t.akcent, 70) } else { t.plocha_vyssia };
            k.obdlznik(tx, ty, tw, th, th / 2.0, fill);
            k.text_v_strede(s, tx, tw, zakladna_v_strede(ty, th, st.text), st.text, t.text);
            if zamerany {
                prvky_tv::zameranie(k, t, tx, ty, tw, th, th / 2.0);
            }
            tx += tw + r(24.0);
        }
    }

    fn kresli_vyber(&self, k: &mut Kreslic, v: &Vzhlad, rd: RiadokSystemu, zam: usize) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let (moznosti, vybrana) = self.moznosti(j, rd);
        if moznosti.is_empty() {
            return;
        }
        let o = self.oblast_vyberu();
        let (x, y0, w, h) = (o.x + 8.0, o.y + 8.0, o.w - 16.0, o.h - 16.0);
        let p = r(24.0);
        let rh = (HORE - DOLE) * st.text.velkost + r(24.0);
        let vidno = self.vidno_vyberu();
        let n = moznosti.len();
        let pocet = n.min(vidno);
        let od = zam.saturating_sub(pocet - 1).min(n - pocet);
        let vyska = pocet as f32 * rh + 2.0 * p;
        let y = y0 + (h - vyska).max(0.0) / 2.0;
        k.obdlznik(x, y, w, vyska, R_VELKE, t.okolie);
        k.ram_dnu(x, y, w, vyska, R_VELKE, 2.0, t.okraj_silny);
        let vyber = zmiesaj(t.plocha_vyssia, t.akcent, 70);
        for (i, text) in moznosti.iter().enumerate().skip(od).take(pocet) {
            let ry = y + p + (i - od) as f32 * rh;
            let (rx, rw) = (x + p / 2.0, w - p);
            let zamerany = i == zam;
            if zamerany {
                k.obdlznik(rx, ry, rw, rh - r(6.0), r(12.0), vyber);
            }
            let rk = (st.text.velkost * 0.42).round();
            let (cx, cy) = (rx + p / 2.0 + rk, ry + (rh - r(6.0)) / 2.0);
            if i == vybrana {
                k.kruh(cx, cy, rk, t.text);
            } else {
                let hr = r(4.0).max(3.0);
                k.ram(
                    cx - rk + hr / 2.0,
                    cy - rk + hr / 2.0,
                    2.0 * rk - hr,
                    2.0 * rk - hr,
                    rk - hr / 2.0,
                    hr,
                    t.text,
                );
            }
            let tx = cx + rk + r(16.0);
            k.text(
                &skrat(k, text, rx + rw - p / 2.0 - tx, st.text),
                tx,
                zakladna_v_strede(ry, rh - r(6.0), st.text),
                st.text,
                t.text,
            );
            if zamerany {
                prvky_tv::zameranie(k, t, rx, ry, rw, rh - r(6.0), r(12.0));
            }
        }
    }
}

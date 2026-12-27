//! **LÝRA – Moje médiá: hlavná obrazovka** (H424). Vľavo **záložky** LÝRY v spoločnom ľavom menu našich aplikácií
//! (Rádiá · Hudba · Videá · Fotky · Hry a navyše Priečinky – poradie rozhodnutia vlastníka 25. 12.; ktoré záložky
//! obrazovka ponúka, určí hostiteľ), hore **rad miest** (USB zariadenia, karta, médiá v krabičke) s tlačidlom
//! zoradenia, pod ním cesta (omrvinky) a obsah: **fotky v mriežke s náhľadmi**, ostatné v **zozname** s veľkým
//! písmom (mená súborov sú dlhé – v mriežke by sa nedali čítať).
//!
//! **Údaje dodáva hostiteľ** (KLÍČ): obrazovka nič nečíta – pýta si obsah miesta ([`MojeMedia::potrebny_obsah`],
//! každú žiadosť raz) a náhľady len viditeľných fotiek ([`MojeMedia::potrebne_nahlady`]); pamäť náhľadov je
//! ohraničená. OK na súbore vráti [`Prikaz::Otvor`] – prehrávač, prehliadač fotiek aj hudbu spúšťa hostiteľ.
//!
//! **Chladný systém:** obrazovka nemá časovač ani animáciu; po klávese povie, čo prekresliť ([`Prekreslenie`] –
//! pri pohybe zamerania len stará a nová položka a riadky s údajmi o nej).
//!
//! **Ovládanie („klikať čo najmenej“):** po otvorení je zameranie hneď v obsahu (na poslednej položke, ak ju
//! hostiteľ pozná). ◀ na ľavom okraji = záložky (prepnú sa pohybom po krátkom pokoji, bez OK – ako v ostatných
//! aplikáciách), ▲ z prvého radu = rad miest a zoradenie, Späť = o priečinok vyššie a z koreňa zavrieť,
//! Ponuka = zoradenie, tlačidlo Prehrať na priečinku = prehrať celý. Skok na písmeno, strana a prvá či posledná
//! položka ako v ostatných zoznamoch ([`crate::zoznam`]).
//!
//! **Rádiá a Hry** (záložky [`Zalozka::Radia`], [`Zalozka::Hry`]) pridajú samostatné úlohy bez prestavby: záložky
//! sú údaj (zoznam od hostiteľa), ich obsah je zoznam [`Polozka`] od hostiteľa (skupiny ako priečinky, stanice a hry
//! ako položky) a **nepotrebujú zariadenie** ([`Zalozka::zo_zariadenia`]) – fungujú aj bez USB kľúča; rad miest sa
//! pri nich nekreslí (žiadosť o obsah má miesto [`MIESTO_BEZ_ZARIADENIA`]).

use std::collections::{BTreeMap, BTreeSet};

use crate::kreslenie::Vzhlad;
use crate::lave_menu::{LaveMenu, PismoMenu, PolozkaMenu, PrikazMenu, UdalostMenu};
use crate::navigacia::Obdlznik;
use crate::s3::Plagat;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE, Platno, zmiesaj};
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{Rez, StupnicaTv};
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};

const H: f32 = 1080.0;
/// Najviac náhľadov v pamäti obrazovky (náhľad dlaždice ≈ 0,3 MB pri 1080p) – nad tým sa zahodia neviditeľné.
pub const NAJVIAC_NAHLADOV: usize = 96;
/// Pomer strán dlaždice fotky (šírka : výška = 4 : 3 – bežný pomer fotoaparátov; iný pomer sa oreže od stredu).
const POMER_DLAZDICE: f32 = 0.75;

/// Miesto v žiadosti o obsah záložky, ktorá zariadenie nepotrebuje (Rádiá, Hry). Identifikátory zariadení od
/// hostiteľa preto začínajú od 1.
pub const MIESTO_BEZ_ZARIADENIA: u32 = 0;

/// Záložka LÝRY (položka ľavého menu).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Zalozka {
    /// internetové rádiá – pridá samostatná úloha (H430); obrazovka s ňou už ráta
    Radia,
    Hudba,
    Videa,
    Fotky,
    /// vzdelávacie hry a hudobná Klaviatúra – pridajú samostatné úlohy (H435, H436); obrazovka s ňou už ráta
    Hry,
    /// všetko na zariadení tak, ako je uložené
    Priecinky,
}

impl Zalozka {
    /// Všetky záložky v poradí na obrazovke.
    pub const VSETKY: [Zalozka; 6] =
        [Zalozka::Radia, Zalozka::Hudba, Zalozka::Videa, Zalozka::Fotky, Zalozka::Hry, Zalozka::Priecinky];
    /// Záložky vlastných médií (bez Rádií a Hier) – to, čo hostiteľ ponúka dnes.
    pub const MIESTNE: [Zalozka; 4] = [Zalozka::Hudba, Zalozka::Videa, Zalozka::Fotky, Zalozka::Priecinky];

    /// Stále meno záložky do uloženého stavu („posledné miesto“).
    pub fn kod(self) -> &'static str {
        match self {
            Zalozka::Radia => "radia",
            Zalozka::Hudba => "hudba",
            Zalozka::Videa => "videa",
            Zalozka::Fotky => "fotky",
            Zalozka::Hry => "hry",
            Zalozka::Priecinky => "priecinky",
        }
    }

    pub fn z_kodu(t: &str) -> Option<Zalozka> {
        Zalozka::VSETKY.into_iter().find(|z| z.kod() == t.trim())
    }

    /// Obsah záložky je zo zariadenia (USB, karta, médiá v krabičke). Rádiá a Hry zariadenie nepotrebujú – ich
    /// obsah dodá hostiteľ aj bez neho a rad miest sa pri nich nekreslí.
    pub fn zo_zariadenia(self) -> bool {
        !matches!(self, Zalozka::Radia | Zalozka::Hry)
    }

    fn kluc(self) -> &'static str {
        match self {
            Zalozka::Radia => "lyra.zalozka.radia",
            Zalozka::Hudba => "lyra.zalozka.hudba",
            Zalozka::Videa => "lyra.zalozka.videa",
            Zalozka::Fotky => "lyra.zalozka.fotky",
            Zalozka::Hry => "lyra.zalozka.hry",
            Zalozka::Priecinky => "lyra.zalozka.priecinky",
        }
    }

    fn ikona(self) -> Ikona {
        match self {
            Zalozka::Radia => Ikona::ZivaTv,
            Zalozka::Hudba => Ikona::Hudba,
            Zalozka::Videa => Ikona::Film,
            Zalozka::Fotky => Ikona::Fotka,
            // vlastnú ikonu hier pridá úloha Hier (ikony sú spoločné – H424 ich nemení)
            Zalozka::Hry => Ikona::Hviezda,
            Zalozka::Priecinky => Ikona::Otvorit,
        }
    }

    /// Fotky sa ukazujú v mriežke s náhľadmi, ostatné v zozname.
    fn mriezka(self) -> bool {
        self == Zalozka::Fotky
    }

    fn kluc_prazdnej(self) -> &'static str {
        match self {
            Zalozka::Radia | Zalozka::Hry => "lyra.prazdne.zatial",
            Zalozka::Hudba => "lyra.prazdne.hudba",
            Zalozka::Videa => "lyra.prazdne.videa",
            Zalozka::Fotky => "lyra.prazdne.fotky",
            Zalozka::Priecinky => "lyra.prazdne.priecinky",
        }
    }
}

/// Zoradenie obsahu (priečinky sú vždy prvé; zoraďuje hostiteľ).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Zoradenie {
    /// podľa názvu (abeceda, čísla v názve podľa hodnoty)
    #[default]
    Nazov,
    /// najnovšie prvé (dátum zmeny súboru)
    Datum,
}

impl Zoradenie {
    pub fn kod(self) -> &'static str {
        match self {
            Zoradenie::Nazov => "nazov",
            Zoradenie::Datum => "datum",
        }
    }

    pub fn z_kodu(t: &str) -> Option<Zoradenie> {
        [Zoradenie::Nazov, Zoradenie::Datum].into_iter().find(|z| z.kod() == t.trim())
    }

    fn kluc(self) -> &'static str {
        match self {
            Zoradenie::Nazov => "lyra.zoradenie.nazov",
            Zoradenie::Datum => "lyra.zoradenie.datum",
        }
    }

    fn dalsie(self) -> Zoradenie {
        match self {
            Zoradenie::Nazov => Zoradenie::Datum,
            Zoradenie::Datum => Zoradenie::Nazov,
        }
    }
}

/// Druh miesta s médiami (prvok radu miest nad obsahom).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhMiesta {
    /// USB kľúč alebo disk
    Usb,
    /// pamäťová karta v otvore krabičky (nie nosič systému)
    Karta,
    /// médiá uložené v krabičke – rodinný album a hudba nahraté z telefónu či počítača
    Krabicka,
}

impl DruhMiesta {
    fn kluc(self) -> &'static str {
        match self {
            DruhMiesta::Usb => "lyra.miesto.usb",
            DruhMiesta::Karta => "lyra.miesto.karta",
            DruhMiesta::Krabicka => "lyra.miesto.krabicka",
        }
    }

    fn ikona(self) -> Ikona {
        match self {
            DruhMiesta::Usb => Ikona::UsbKluc,
            DruhMiesta::Karta => Ikona::Otvorit,
            DruhMiesta::Krabicka => Ikona::Ulozit,
        }
    }
}

/// Miesto s médiami (prvok radu miest nad obsahom).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Miesto {
    /// identifikátor od hostiteľa (od 1; stály, kým je zariadenie pripojené)
    pub id: u32,
    pub druh: DruhMiesta,
    /// podrobnosť za druhom – výrobca a veľkosť („SanDisk · 32 GB“); prázdna = len druh
    pub podrobnost: String,
}

impl Miesto {
    /// Meno v rade miest a v ceste: „USB · SanDisk · 32 GB“.
    pub fn nazov(&self, j: Jazyk) -> String {
        let druh = texty::text(j, self.druh.kluc());
        let p = self.podrobnost.trim();
        if p.is_empty() {
            druh.to_string()
        } else {
            texty::text_s(j, "lyra.miesto.s_podrobnostou", &[("druh", druh), ("podrobnost", p)])
        }
    }
}

/// Druh položky obsahu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhPolozky {
    /// priečinok, album alebo skupina (staníc, hier) – OK ho otvorí
    Priecinok,
    Video,
    Fotka,
    Hudba,
    /// stanica internetového rádia (záložka Rádiá – samostatná úloha)
    Stanica,
    /// hra (záložka Hry – samostatná úloha)
    Hra,
    /// prepínač nastavenia (H433: ladenie 432 Hz v Rádiách) – OK ho prepne, text dá hostiteľ
    Nastavenie,
}

impl DruhPolozky {
    fn ikona(self) -> Ikona {
        match self {
            DruhPolozky::Priecinok => Ikona::Otvorit,
            DruhPolozky::Video => Ikona::Film,
            DruhPolozky::Fotka => Ikona::Fotka,
            DruhPolozky::Hudba => Ikona::Hudba,
            DruhPolozky::Stanica => Ikona::ZivaTv,
            DruhPolozky::Hra => Ikona::Hviezda,
            DruhPolozky::Nastavenie => Ikona::Nastavenia,
        }
    }
}

/// Položka obsahu – priečinok (album) alebo súbor.
#[derive(Debug, Clone, PartialEq)]
pub struct Polozka {
    /// identifikátor od hostiteľa – stály pre miesto, kým je LÝRA otvorená (náhľady sa podľa neho pamätajú)
    pub id: u32,
    pub druh: DruhPolozky,
    /// meno na obrazovke (súbor bez prípony; priečinok s pekným názvom, ak ho má)
    pub nazov: String,
    /// priečinok: koľko médií obsahuje
    pub pocet: Option<u32>,
    /// súbor: veľkosť v bajtoch
    pub velkost: Option<u64>,
    /// súbor: dátum zmeny (rok, mesiac, deň – miestny čas)
    pub datum: Option<(u16, u8, u8)>,
    /// video: pozretá časť 0–1 (pásik v riadku); `None` = nezačaté alebo dopozerané
    pub priebeh: Option<f32>,
    /// druhý údaj riadku od hostiteľa (stanica: formát a kvalita – H430); má prednosť pred dátumom a veľkosťou
    pub popis: Option<String>,
}

/// Čo hostiteľ o obsahu miesta zistil.
#[derive(Debug, Clone, PartialEq)]
pub enum Obsah {
    Polozky(Vec<Polozka>),
    /// zariadenie sa nedá prečítať (neznámy súborový systém, chyba čítania)
    Necitatelne,
    /// zariadenie medzitým odpojili
    Odpojene,
}

/// Žiadosť o obsah: záložka, miesto, otvorený priečinok (`None` = začiatok záložky) a zoradenie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ziadost {
    pub zalozka: Zalozka,
    pub miesto: u32,
    pub priecinok: Option<u32>,
    pub zoradenie: Zoradenie,
}

/// Hlásenie v okne s tlačidlom OK – čo sa nepodarilo a čo s tým (nikdy ticho).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hlasenie {
    /// video krabička nevie (meno formátu pre človeka, napr. „MPEG-2“, ak ho hostiteľ pozná)
    NepodporovaneVideo(Option<String>),
    /// zvuk krabička nevie
    NepodporovanyZvuk(Option<String>),
    /// súbor sa nedá prečítať (poškodený, zariadenie odpojené)
    Necitatelny,
    /// prehrávanie skončilo chybou
    ChybaPrehravania,
    /// súbor je na pamäť krabičky priveľký (hudba z krabičky sa prehráva z pamäte)
    Privelky,
    /// zariadenie, z ktorého sa prehrávalo, odpojili
    Odpojene,
    /// video 4K krabičku príliš zohrievalo – zastavilo sa (miesto si pamätá)
    Teplo,
    /// stanica rádia sa nedá naladiť (nevysiela, zmenila adresu, sieť) – H430
    StanicaNehra,
}

impl Hlasenie {
    fn nadpis(&self) -> &'static str {
        match self {
            Hlasenie::NepodporovaneVideo(_) => "lyra.hlasenie.video.nadpis",
            Hlasenie::NepodporovanyZvuk(_) => "lyra.hlasenie.zvuk.nadpis",
            Hlasenie::Necitatelny => "lyra.hlasenie.subor.nadpis",
            Hlasenie::ChybaPrehravania => "lyra.hlasenie.prehravanie.nadpis",
            Hlasenie::Privelky => "lyra.hlasenie.velky.nadpis",
            Hlasenie::Odpojene => "lyra.hlasenie.odpojene.nadpis",
            Hlasenie::Teplo => "lyra.hlasenie.teplo.nadpis",
            Hlasenie::StanicaNehra => "lyra.hlasenie.stanica.nadpis",
        }
    }

    fn text(&self, j: Jazyk) -> String {
        let s_formatom = |kluc: &str, bez: &str, f: &Option<String>| match f.as_deref().map(str::trim) {
            Some(f) if !f.is_empty() => texty::text_s(j, kluc, &[("format", f)]),
            _ => texty::text(j, bez).to_string(),
        };
        match self {
            Hlasenie::NepodporovaneVideo(f) => {
                s_formatom("lyra.hlasenie.video.text", "lyra.hlasenie.video.text_bez", f)
            }
            Hlasenie::NepodporovanyZvuk(f) => {
                s_formatom("lyra.hlasenie.zvuk.text", "lyra.hlasenie.zvuk.text_bez", f)
            }
            Hlasenie::Necitatelny => texty::text(j, "lyra.hlasenie.subor.text").to_string(),
            Hlasenie::ChybaPrehravania => texty::text(j, "lyra.hlasenie.prehravanie.text").to_string(),
            Hlasenie::Privelky => texty::text(j, "lyra.hlasenie.velky.text").to_string(),
            Hlasenie::Odpojene => texty::text(j, "lyra.hlasenie.odpojene.text").to_string(),
            Hlasenie::Teplo => texty::text(j, "lyra.hlasenie.teplo.text").to_string(),
            Hlasenie::StanicaNehra => texty::text(j, "lyra.hlasenie.stanica.text").to_string(),
        }
    }
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum Udalost {
    Kluc(Kluc),
    /// tlačidlo Prehrať na ovládači: priečinok sa prehrá celý, fotka spustí prezentáciu od nej
    Prehraj,
    /// od posledného klávesu v ľavom menu uplynul pokoj ([`MojeMedia::potrebny_pokoj`]) – obsah sa prepne na
    /// zameranú záložku
    Pokoj,
    /// miesta sa zmenili (zariadenie pribudlo alebo ho odpojili); aktívne ostáva, ak ešte je – inak prvé
    /// (posledné použité či práve zasunuté vyberie hostiteľ: [`MojeMedia::vyber_miesto`])
    Miesta(Vec<Miesto>),
    /// obsah pre žiadosť; `zamerat` = položka, na ktorej má stáť zameranie (posledná otvorená)
    Obsah {
        ziadost: Ziadost,
        obsah: Obsah,
        zamerat: Option<u32>,
    },
    /// náhľad fotky `id` miesta `miesto`; `ostry` = v plnej kvalite dlaždice (inak rýchly z údajov fotoaparátu)
    Nahlad {
        miesto: u32,
        id: u32,
        obraz: Plagat,
        ostry: bool,
    },
    /// hostiteľ prehľadáva zariadenie (prvé otvorenie) – namiesto „Načítavam“ sa ukáže „Prehľadávam zariadenie“
    Prehladava(bool),
    /// okno s hlásením (`None` = zavrieť)
    Hlasenie(Option<Hlasenie>),
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prikaz {
    /// OK na položke `id` zoznamu `ziadost` (nie priečinku): video prehrať, fotku ukázať, hudbu hrať od tejto
    /// skladby, stanicu naladiť, hru spustiť
    Otvor { ziadost: Ziadost, id: u32 },
    /// tlačidlo Prehrať: priečinok `id` prehrať celý (hudba, prezentácia fotiek, prvé video), fotku `id` ako
    /// prezentáciu od nej; video a skladbu ako [`Prikaz::Otvor`]
    Prehraj { ziadost: Ziadost, id: u32 },
    /// ľavé menu: len ikony alebo ikony s názvami – hostiteľ voľbu uloží
    MenuRozbalene(bool),
    /// bez zariadenia: hľadať znova hneď
    HladajZariadenia,
    /// zavrieť LÝRU (Späť z koreňa)
    Zavriet,
}

/// Čo prekresliť po udalosti (body 1920 × 1080).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Prekreslenie {
    /// nič sa nezmenilo – nekresliť (chladný systém)
    #[default]
    Nic,
    /// len tieto časti (stará a nová zameraná položka, riadky údajov)
    Casti(Vec<Obdlznik>),
    /// celú obrazovku
    Vsetko,
}

/// Odozva obrazovky.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Odozva {
    pub prikaz: Option<Prikaz>,
    pub prekresli: Prekreslenie,
}

impl Odozva {
    fn nic() -> Odozva {
        Odozva::default()
    }

    fn vsetko() -> Odozva {
        Odozva { prikaz: None, prekresli: Prekreslenie::Vsetko }
    }

    fn casti(c: Vec<Obdlznik>) -> Odozva {
        Odozva { prikaz: None, prekresli: Prekreslenie::Casti(c) }
    }

    fn prikaz(p: Prikaz) -> Odozva {
        Odozva { prikaz: Some(p), prekresli: Prekreslenie::Nic }
    }
}

/// Časť obrazovky so zameraním.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zona {
    /// ľavé menu záložiek
    Menu,
    /// rad miest a tlačidlo zoradenia nad obsahom
    Rad,
    /// mriežka alebo zoznam (bez zariadenia tlačidlo „Hľadať znova“)
    Obsah,
}

/// Prvok radu nad obsahom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrvokRadu {
    /// miesto s médiami (id) – OK ho otvorí
    Miesto(u32),
    /// zoradenie – OK ho prepne
    Zoradenie,
}

/// Stav obsahu aktívnej záložky.
#[derive(Debug, Clone, PartialEq)]
enum StavObsahu {
    Nacitava,
    Polozky(Vec<Polozka>),
    Necitatelne,
    Odpojene,
}

/// Otvorený priečinok v ceste (omrvinky).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KrokCesty {
    pub id: u32,
    pub nazov: String,
}

/// Rozloženie obsahu (body 1920 × 1080).
#[derive(Debug, Clone, PartialEq)]
struct Rozlozenie {
    x0: f32,
    x1: f32,
    rad_y: f32,
    rad_h: f32,
    /// účarie riadku cesty
    cesta_z: f32,
    /// plocha mriežky alebo zoznamu (bez posuvníka)
    plocha: Obdlznik,
    /// účarie spodného riadku (údaje o zameranej položke, nápoveda)
    spodok_z: f32,
    mriezka: bool,
    stlpcov: usize,
    dlazdica_w: f32,
    dlazdica_h: f32,
    medzera: f32,
    riadok_h: f32,
}

impl Rozlozenie {
    fn krok_y(&self) -> f32 {
        if self.mriezka { self.dlazdica_h + self.medzera } else { self.riadok_h }
    }

    fn radov(&self) -> usize {
        let h = if self.mriezka { self.plocha.h + self.medzera } else { self.plocha.h };
        ((h / self.krok_y()).floor() as usize).max(1)
    }
}

fn rozloz(st: &StupnicaTv, lavy: f32, mriezka: bool) -> Rozlozenie {
    let r = |b: f32| st.rozmer(b);
    let x0 = lavy;
    let x1 = st.sirka_plochy - st.akcia_x();
    let rad_y = st.akcia_y();
    let rad_h = r(64.0).max(st.text.velkost * (1.0 - 2.0 * DOLE) + r(16.0));
    let cesta_z = rad_y + rad_h + r(14.0) + HORE * st.popis.velkost;
    // rámik zamerania siaha 6 bodov za prvok – plocha začína pod riadkom cesty s rezervou
    let hore = cesta_z - DOLE * st.popis.velkost + r(14.0).max(10.0);
    let spodok_z = H - st.akcia_y() + DOLE * st.popis.velkost;
    let dole = spodok_z - HORE * st.popis.velkost - r(10.0).max(8.0);
    let sirka = (x1 - x0 - r(prvky_tv::SIRKA_POSUVNIKA + 20.0)).max(120.0);
    let medzera = r(18.0).max(14.0);
    let najmenej = r(270.0).max(180.0);
    let podla_sirky = (((sirka + medzera) / (najmenej + medzera)).floor() as usize).max(1);
    // aspoň dva rady na výšku plochy (veľké písmo = veľké dlaždice – jeden rad by nechal pol obrazovky prázdnej)
    let najvyssia = ((dole - hore - medzera) / 2.0).max(60.0);
    let pre_dva_rady = ((sirka + medzera) / (najvyssia / POMER_DLAZDICE + medzera)).ceil() as usize;
    let stlpcov = podla_sirky.max(pre_dva_rady).max(1);
    let dlazdica_w = ((sirka - (stlpcov as f32 - 1.0) * medzera) / stlpcov as f32).floor();
    let dlazdica_h = (dlazdica_w * POMER_DLAZDICE).round();
    let riadok_h = (st.text.velkost * (HORE - DOLE) + r(18.0)).round();
    Rozlozenie {
        x0,
        x1,
        rad_y,
        rad_h,
        cesta_z,
        plocha: Obdlznik::novy(x0, hore, sirka, (dole - hore).max(riadok_h)),
        spodok_z,
        mriezka,
        stlpcov: if mriezka { stlpcov } else { 1 },
        dlazdica_w,
        dlazdica_h,
        medzera,
        riadok_h,
    }
}

/// Náhľad fotky v pamäti obrazovky.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Nahlad {
    obraz: Plagat,
    ostry: bool,
}

/// Obrazovka **LÝRA – Moje médiá**.
#[derive(Debug, Clone)]
pub struct MojeMedia {
    stupnica: StupnicaTv,
    /// ponúkané záložky v poradí na obrazovke
    zalozky: Vec<Zalozka>,
    zalozka: Zalozka,
    zoradenie: Zoradenie,
    miesta: Vec<Miesto>,
    /// aktívne miesto záložiek zo zariadenia
    miesto: Option<u32>,
    menu: LaveMenu<Zalozka>,
    zona: Zona,
    /// zameraný prvok radu miest (poradie v [`MojeMedia::prvky_radu`])
    prvok_radu: usize,
    /// otvorené priečinky pre každú záložku (aktívneho miesta)
    cesty: BTreeMap<Zalozka, Vec<KrokCesty>>,
    /// zameraná položka (id) pre každú záložku – pri návrate na záložku a o priečinok vyššie
    pamat_zamerania: BTreeMap<Zalozka, u32>,
    obsah: StavObsahu,
    /// žiadosť, na ktorú sa čaká (už vypýtaná)
    ziadana: Option<Ziadost>,
    /// obsah na obrazovke ostáva, kým hostiteľ nedodá nový ([`MojeMedia::obnov_obsah`])
    caka_obnovu: bool,
    /// položka, ktorú treba zamerať, keď obsah príde (o priečinok vyššie, zmena zoradenia)
    zamerat_po: Option<u32>,
    polozka_i: usize,
    prvy_rad: usize,
    nahlady: BTreeMap<u32, Nahlad>,
    ziadane_nahlady: BTreeSet<u32>,
    prehladava: bool,
    hlasenie: Option<Hlasenie>,
}

impl MojeMedia {
    /// Nová obrazovka bez miest: ponúkané záložky `zalozky` (v poradí [`Zalozka::VSETKY`]), otvorená `zalozka`
    /// (ak ju ponuka nemá, prvá ponúkaná), zoradenie a voľba ľavého menu (ikony s názvami).
    pub fn nove(
        st: StupnicaTv,
        zalozky: &[Zalozka],
        zalozka: Zalozka,
        zoradenie: Zoradenie,
        menu_rozbalene: bool,
    ) -> MojeMedia {
        let mut ponuka: Vec<Zalozka> = Zalozka::VSETKY.into_iter().filter(|z| zalozky.contains(z)).collect();
        if ponuka.is_empty() {
            ponuka = Zalozka::MIESTNE.to_vec();
        }
        let zalozka = if ponuka.contains(&zalozka) { zalozka } else { ponuka[0] };
        // ľavé menu ako v ostatných aplikáciách: záložky na jednej podložke, Priečinky (pohľad na zariadenie tak,
        // ako je uložené) oddelene; písmo ako v Živej TV (o tretinu menšie, tučné – vlastník 9. 12.)
        let polozky = ponuka
            .iter()
            .map(|z| PolozkaMenu {
                id: *z,
                ikona: z.ikona(),
                kluc: z.kluc(),
                skupina: u8::from(*z == Zalozka::Priecinky),
                dole: false,
            })
            .collect();
        let mut menu = LaveMenu::nove(st, polozky, zalozka, menu_rozbalene).s_pismom(PismoMenu::MensieTucne);
        // málo miesta pre obsah (veľké písmo): názvy len pri zameranom menu, nad obsahom
        let volne = st.sirka_plochy - st.akcia_x() - menu.sirka_s_nazvami();
        menu.nastav_uzke(volne < st.rozmer(1100.0));
        let mut m = MojeMedia {
            stupnica: st,
            zalozky: ponuka,
            zalozka,
            zoradenie,
            miesta: Vec::new(),
            miesto: None,
            menu,
            zona: Zona::Obsah,
            prvok_radu: 0,
            cesty: BTreeMap::new(),
            pamat_zamerania: BTreeMap::new(),
            obsah: StavObsahu::Nacitava,
            ziadana: None,
            caka_obnovu: false,
            zamerat_po: None,
            polozka_i: 0,
            prvy_rad: 0,
            nahlady: BTreeMap::new(),
            ziadane_nahlady: BTreeSet::new(),
            prehladava: false,
            hlasenie: None,
        };
        m.zamer_aktivne_miesto();
        m
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    /// Rez písma ľavého menu – najmenší text obrazovky (skúšky čitateľnosti).
    pub fn rez_menu(&self) -> Rez {
        self.menu.rez()
    }

    pub fn zalozka(&self) -> Zalozka {
        self.zalozka
    }

    pub fn zoradenie(&self) -> Zoradenie {
        self.zoradenie
    }

    pub fn zona(&self) -> Zona {
        self.zona
    }

    /// Aktívne miesto záložiek zo zariadenia (id).
    pub fn miesto(&self) -> Option<u32> {
        self.miesto
    }

    /// Ponúkané záložky v poradí ľavého menu.
    pub fn zalozky(&self) -> &[Zalozka] {
        &self.zalozky
    }

    /// Miesto, z ktorého je obsah aktívnej záložky: zariadenie, alebo [`MIESTO_BEZ_ZARIADENIA`] pri záložke, ktorá
    /// zariadenie nepotrebuje. `None` = záložka potrebuje zariadenie a žiadne nie je.
    fn miesto_zalozky(&self) -> Option<u32> {
        if self.zalozka.zo_zariadenia() { self.miesto } else { Some(MIESTO_BEZ_ZARIADENIA) }
    }

    /// Aktívna záložka potrebuje zariadenie a žiadne nie je pripojené – namiesto obsahu je výzva s tlačidlom
    /// „Hľadať znova“.
    pub fn bez_zariadenia(&self) -> bool {
        self.miesto_zalozky().is_none()
    }

    /// Hostiteľ: otvoriť miesto `id` (naposledy použité pri otvorení LÝRY, práve zasunuté zariadenie). `true` =
    /// aktívne miesto sa zmenilo – obsah sa vypýta znova a obrazovku treba prekresliť.
    pub fn vyber_miesto(&mut self, id: u32) -> bool {
        if self.miesto == Some(id) || !self.miesta.iter().any(|m| m.id == id) {
            return false;
        }
        self.nastav_miesto(Some(id));
        if self.zona != Zona::Rad {
            self.zamer_aktivne_miesto();
        }
        true
    }

    pub fn miesta(&self) -> &[Miesto] {
        &self.miesta
    }

    /// Ľavé menu s názvami (uložená voľba).
    pub fn menu_rozbalene(&self) -> bool {
        self.menu.rozbalene()
    }

    /// Otvorené priečinky aktívnej záložky (omrvinky).
    pub fn cesta(&self) -> &[KrokCesty] {
        self.cesty.get(&self.zalozka).map_or(&[], Vec::as_slice)
    }

    /// Otvorené priečinky záložky `z` (hostiteľ: „posledné miesto“ každej záložky).
    pub fn cesta_zalozky(&self, z: Zalozka) -> &[KrokCesty] {
        self.cesty.get(&z).map_or(&[], Vec::as_slice)
    }

    /// Položka (id), na ktorej stojí alebo naposledy stálo zameranie záložky `z` v jej terajšom priečinku.
    pub fn zamerana_zalozky(&self, z: Zalozka) -> Option<u32> {
        if z == self.zalozka
            && let Some(p) = self.zamerana()
        {
            return Some(p.id);
        }
        self.pamat_zamerania.get(&z).copied()
    }

    /// Hostiteľ: zameranie na položku `id` terajšieho zoznamu (posledná fotka prehliadača, skladba, ktorá hrala).
    /// `true` = zameranie sa presunulo – obrazovku treba prekresliť.
    pub fn zameraj(&mut self, id: u32) -> bool {
        let Some(i) = self.polozky().and_then(|p| p.iter().position(|x| x.id == id)) else { return false };
        if i == self.polozka_i {
            return false;
        }
        self.polozka_i = i;
        self.posun_do_pohladu();
        true
    }

    /// Hostiteľ: údaje položiek sa zmenili (pozretá časť videa po prehrávaní) – obsah sa vypýta znova, zameranie
    /// a posun zoznamu ostávajú (obrazovka neposkočí).
    pub fn obnov_obsah(&mut self) {
        if !matches!(self.obsah, StavObsahu::Polozky(_)) {
            return;
        }
        self.zamerat_po = self.zamerana().map(|p| p.id);
        self.ziadana = None;
        self.caka_obnovu = true;
    }

    /// Okno s hlásením, ak je otvorené.
    pub fn hlasenie(&self) -> Option<&Hlasenie> {
        self.hlasenie.as_ref()
    }

    /// Položky na obrazovke (`None` = načítava sa alebo chyba).
    pub fn polozky(&self) -> Option<&[Polozka]> {
        match &self.obsah {
            StavObsahu::Polozky(p) => Some(p),
            _ => None,
        }
    }

    fn pocet(&self) -> usize {
        self.polozky().map_or(0, <[Polozka]>::len)
    }

    /// Zameraná položka obsahu.
    pub fn zamerana(&self) -> Option<&Polozka> {
        self.polozky()?.get(self.polozka_i)
    }

    /// Zameraný prvok radu miest (len v zóne radu).
    pub fn zamerany_prvok_radu(&self) -> Option<PrvokRadu> {
        (self.zona == Zona::Rad).then(|| self.prvky_radu().get(self.prvok_radu).copied()).flatten()
    }

    /// Hostiteľ pri otvorení: posledná cesta záložky (priečinky od koreňa) – pred prvou žiadosťou o obsah.
    pub fn nastav_cestu(&mut self, zalozka: Zalozka, cesta: Vec<KrokCesty>) {
        if cesta.is_empty() {
            self.cesty.remove(&zalozka);
        } else {
            self.cesty.insert(zalozka, cesta);
        }
        if zalozka == self.zalozka {
            self.zahod_obsah();
        }
    }

    fn rozlozenie(&self) -> Rozlozenie {
        rozloz(&self.stupnica, self.lavy_okraj(), self.zalozka.mriezka())
    }

    /// Ľavý okraj obsahu: za ľavým menu.
    fn lavy_okraj(&self) -> f32 {
        self.menu.sirka()
    }

    /// Rozmer dlaždice fotky v bodoch (hostiteľ pripraví náhľad v tomto rozmere × mierka režimu).
    pub fn rozmer_nahladu(&self) -> (u32, u32) {
        let ro = rozloz(&self.stupnica, self.lavy_okraj(), true);
        (ro.dlazdica_w.ceil() as u32, ro.dlazdica_h.ceil() as u32)
    }

    /// Stĺpcov a radov obsahu na obrazovke (skúšky, strana pri CH±).
    pub fn rozmer_obsahu(&self) -> (usize, usize) {
        let ro = self.rozlozenie();
        (ro.stlpcov, ro.radov())
    }

    /// Terajšia žiadosť o obsah (`None` = záložka potrebuje zariadenie a žiadne nie je).
    pub fn ziadost(&self) -> Option<Ziadost> {
        Some(Ziadost {
            zalozka: self.zalozka,
            miesto: self.miesto_zalozky()?,
            priecinok: self.cesta().last().map(|k| k.id),
            zoradenie: self.zoradenie,
        })
    }

    /// Obsah, ktorý treba dodať – každá žiadosť raz (kým sa nezmení záložka, miesto, priečinok či zoradenie).
    pub fn potrebny_obsah(&mut self) -> Option<Ziadost> {
        if !matches!(self.obsah, StavObsahu::Nacitava) && !self.caka_obnovu {
            return None;
        }
        let z = self.ziadost()?;
        if self.ziadana == Some(z) {
            return None;
        }
        self.ziadana = Some(z);
        Some(z)
    }

    /// Indexy viditeľných položiek (celé rady na obrazovke).
    fn viditelne(&self) -> std::ops::Range<usize> {
        let ro = self.rozlozenie();
        let od = (self.prvy_rad * ro.stlpcov).min(self.pocet());
        od..((self.prvy_rad + ro.radov()) * ro.stlpcov).min(self.pocet())
    }

    /// Náhľady viditeľných fotiek, ktoré ešte nie sú – každý raz ([`MojeMedia::zabudni_ziadosti`] ich dá znova).
    pub fn potrebne_nahlady(&mut self) -> Vec<u32> {
        // náhľady sa kreslia len v mriežke – v zozname by sa pripravovali nadarmo
        if !self.zalozka.mriezka() {
            return Vec::new();
        }
        let Some(p) = self.polozky() else { return Vec::new() };
        let v: Vec<u32> = p[self.viditelne()]
            .iter()
            .filter(|x| x.druh == DruhPolozky::Fotka)
            .map(|x| x.id)
            .filter(|id| !self.nahlady.contains_key(id) && !self.ziadane_nahlady.contains(id))
            .collect();
        self.ziadane_nahlady.extend(v.iter().copied());
        v
    }

    /// Viditeľné fotky, ktoré majú len rýchly náhľad – hostiteľ ich pri nečinnosti a v chlade nahradí ostrými.
    pub fn nahlady_na_zaostrenie(&self) -> Vec<u32> {
        if !self.zalozka.mriezka() {
            return Vec::new();
        }
        let Some(p) = self.polozky() else { return Vec::new() };
        p[self.viditelne()]
            .iter()
            .filter(|x| x.druh == DruhPolozky::Fotka)
            .map(|x| x.id)
            .filter(|id| self.nahlady.get(id).is_some_and(|n| !n.ostry))
            .collect()
    }

    /// Zabudne, ktoré náhľady si už vypýtala (hostiteľ zrušil frontu – napr. po prehrávaní).
    pub fn zabudni_ziadosti(&mut self) {
        self.ziadane_nahlady.clear();
    }

    /// Náhľadov v pamäti (skúšky).
    pub fn pocet_nahladov(&self) -> usize {
        self.nahlady.len()
    }

    /// Menu bez OK: `Some(ms)`, keď má hostiteľ po `ms` bez klávesu poslať [`Udalost::Pokoj`].
    pub fn potrebny_pokoj(&self) -> Option<u32> {
        if self.zona == Zona::Menu && self.hlasenie.is_none() { self.menu.potrebny_pokoj() } else { None }
    }

    fn zahod_obsah(&mut self) {
        self.obsah = StavObsahu::Nacitava;
        self.caka_obnovu = false;
        self.ziadana = None;
        self.polozka_i = 0;
        self.prvy_rad = 0;
    }

    /// Zameranie radu na aktívne miesto (odtiaľ ho človek čaká, keď do radu príde).
    fn zamer_aktivne_miesto(&mut self) {
        let m = self.miesto;
        self.prvok_radu =
            self.prvky_radu().iter().position(|p| Some(*p) == m.map(PrvokRadu::Miesto)).unwrap_or(0);
    }

    /// Prvky radu nad obsahom v poradí zľava: miesta, potom zoradenie. Záložka, ktorá zariadenie nepotrebuje, a
    /// obrazovka bez zariadenia rad nemajú.
    pub fn prvky_radu(&self) -> Vec<PrvokRadu> {
        if !self.zalozka.zo_zariadenia() || self.miesta.is_empty() {
            return Vec::new();
        }
        let mut v: Vec<PrvokRadu> = self.miesta.iter().map(|m| PrvokRadu::Miesto(m.id)).collect();
        v.push(PrvokRadu::Zoradenie);
        v
    }

    fn zapamataj_zameranie(&mut self) {
        if let Some(id) = self.zamerana().map(|p| p.id) {
            self.pamat_zamerania.insert(self.zalozka, id);
        }
    }

    fn posun_do_pohladu(&mut self) {
        let ro = self.rozlozenie();
        let rad = self.polozka_i / ro.stlpcov;
        let radov = ro.radov();
        if rad < self.prvy_rad {
            self.prvy_rad = rad;
        } else if rad >= self.prvy_rad + radov {
            self.prvy_rad = rad + 1 - radov;
        }
        let poslednych = self.pocet().div_ceil(ro.stlpcov);
        self.prvy_rad = self.prvy_rad.min(poslednych.saturating_sub(radov));
    }

    fn zamer_id(&mut self, id: Option<u32>) {
        if let (Some(id), Some(p)) = (id, self.polozky())
            && let Some(i) = p.iter().position(|x| x.id == id)
        {
            self.polozka_i = i;
        }
        self.polozka_i = self.polozka_i.min(self.pocet().saturating_sub(1));
        self.posun_do_pohladu();
    }

    /// Aktívne miesto záložiek zo zariadenia (`None` = žiadne nie je): cesty, zameranie a náhľady patria miestu –
    /// zahodia sa (záložiek bez zariadenia sa zmena netýka).
    fn nastav_miesto(&mut self, id: Option<u32>) {
        if self.miesto == id {
            return;
        }
        self.miesto = id;
        self.cesty.retain(|z, _| !z.zo_zariadenia());
        self.pamat_zamerania.retain(|z, _| !z.zo_zariadenia());
        self.nahlady.clear();
        self.ziadane_nahlady.clear();
        if self.zalozka.zo_zariadenia() {
            self.zamerat_po = None;
            self.zahod_obsah();
        }
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: Udalost) -> Odozva {
        match u {
            Udalost::Hlasenie(h) => {
                if self.hlasenie == h {
                    return Odozva::nic();
                }
                self.hlasenie = h;
                Odozva::vsetko()
            }
            Udalost::Kluc(k) if self.hlasenie.is_some() => {
                // okno s hlásením: OK aj Späť ho zavrú, ostatné klávesy nič
                if matches!(k, Kluc::Ok | Kluc::Spat) {
                    self.hlasenie = None;
                    return Odozva::vsetko();
                }
                Odozva::nic()
            }
            Udalost::Prehraj if self.hlasenie.is_some() => {
                self.hlasenie = None;
                Odozva::vsetko()
            }
            Udalost::Kluc(k) => self.kluc(k),
            Udalost::Prehraj => self.prehraj(),
            Udalost::Pokoj => {
                if self.zona != Zona::Menu {
                    return Odozva::nic();
                }
                let o = self.menu.udalost(UdalostMenu::Pokoj);
                match o.prikaz {
                    Some(PrikazMenu::Nahlad(z)) => {
                        self.prepni_zalozku(z);
                        Odozva::vsetko()
                    }
                    _ => Odozva::nic(),
                }
            }
            Udalost::Miesta(m) => {
                if m == self.miesta {
                    return Odozva::nic();
                }
                self.miesta = m;
                let ostava = self.miesto.filter(|id| self.miesta.iter().any(|x| x.id == *id));
                self.nastav_miesto(ostava.or_else(|| self.miesta.first().map(|x| x.id)));
                // rad sa zmenil: zameranie na aktívne miesto; ak rad zmizol, do obsahu
                self.zamer_aktivne_miesto();
                if self.zona == Zona::Rad && self.prvky_radu().is_empty() {
                    self.zona = Zona::Obsah;
                }
                Odozva::vsetko()
            }
            Udalost::Obsah { ziadost, obsah, zamerat } => {
                if self.ziadost() != Some(ziadost) {
                    return Odozva::nic();
                }
                self.ziadana = None;
                // obnova údajov ([`MojeMedia::obnov_obsah`]): zameranie a posun zoznamu ostávajú
                let obnova = std::mem::take(&mut self.caka_obnovu);
                self.obsah = match obsah {
                    Obsah::Polozky(p) => StavObsahu::Polozky(p),
                    Obsah::Necitatelne => StavObsahu::Necitatelne,
                    Obsah::Odpojene => StavObsahu::Odpojene,
                };
                let ciel = self
                    .zamerat_po
                    .take()
                    .or(zamerat)
                    .or_else(|| self.pamat_zamerania.get(&self.zalozka).copied());
                if !obnova {
                    self.polozka_i = 0;
                    self.prvy_rad = 0;
                }
                self.zamer_id(ciel);
                // náhľady položiek, ktoré už v zozname nie sú, sa pri plnej pamäti zahodia
                self.obmedz_nahlady();
                Odozva::vsetko()
            }
            Udalost::Nahlad { miesto, id, obraz, ostry } => {
                self.ziadane_nahlady.remove(&id);
                if self.miesto != Some(miesto) {
                    return Odozva::nic();
                }
                // rýchly náhľad neprepíše ostrý
                if !ostry && self.nahlady.get(&id).is_some_and(|n| n.ostry) {
                    return Odozva::nic();
                }
                self.nahlady.insert(id, Nahlad { obraz, ostry });
                self.obmedz_nahlady();
                let viditelny = self
                    .polozky()
                    .and_then(|p| p[self.viditelne()].iter().position(|x| x.id == id))
                    .map(|i| self.viditelne().start + i);
                match viditelny {
                    Some(i) if self.zalozka.mriezka() && self.hlasenie.is_none() => {
                        Odozva::casti(vec![self.kresba_polozky(i)])
                    }
                    _ => Odozva::nic(),
                }
            }
            Udalost::Prehladava(p) => {
                if self.prehladava == p {
                    return Odozva::nic();
                }
                self.prehladava = p;
                if matches!(self.obsah, StavObsahu::Nacitava) { Odozva::vsetko() } else { Odozva::nic() }
            }
        }
    }

    /// Pamäť náhľadov: nad [`NAJVIAC_NAHLADOV`] ostanú len náhľady viditeľných položiek.
    fn obmedz_nahlady(&mut self) {
        if self.nahlady.len() <= NAJVIAC_NAHLADOV {
            return;
        }
        let viditelne: BTreeSet<u32> =
            self.polozky().map(|p| p[self.viditelne()].iter().map(|x| x.id).collect()).unwrap_or_default();
        self.nahlady.retain(|id, _| viditelne.contains(id));
    }

    fn prepni_zalozku(&mut self, z: Zalozka) {
        if z == self.zalozka {
            return;
        }
        self.zapamataj_zameranie();
        self.zalozka = z;
        self.menu.nastav_aktivnu(z);
        self.zamerat_po = None;
        self.zahod_obsah();
        self.zamer_aktivne_miesto();
    }

    fn prepni_zoradenie(&mut self) -> Odozva {
        // zoraďuje sa len obsah zo zariadenia (stanice a hry majú poradie od hostiteľa)
        if self.prvky_radu().is_empty() {
            return Odozva::nic();
        }
        self.zamerat_po = self.zamerana().map(|p| p.id);
        self.zoradenie = self.zoradenie.dalsie();
        let (i, rad) = (self.polozka_i, self.prvy_rad);
        self.zahod_obsah();
        // kým príde nový obsah, zameranie ostáva na mieste (obrazovka neposkočí)
        (self.polozka_i, self.prvy_rad) = (i, rad);
        Odozva::vsetko()
    }

    fn o_priecinok_vyssie(&mut self) -> bool {
        let Some(c) = self.cesty.get_mut(&self.zalozka) else { return false };
        let Some(k) = c.pop() else { return false };
        if c.is_empty() {
            self.cesty.remove(&self.zalozka);
        }
        self.zamerat_po = Some(k.id);
        self.zahod_obsah();
        true
    }

    fn otvor_zameranu(&mut self, prehrat: bool) -> Odozva {
        let (Some(p), Some(ziadost)) = (self.zamerana().cloned(), self.ziadost()) else {
            return Odozva::nic();
        };
        self.pamat_zamerania.insert(self.zalozka, p.id);
        if prehrat {
            return Odozva::prikaz(Prikaz::Prehraj { ziadost, id: p.id });
        }
        if p.druh != DruhPolozky::Priecinok {
            return Odozva::prikaz(Prikaz::Otvor { ziadost, id: p.id });
        }
        self.cesty.entry(self.zalozka).or_default().push(KrokCesty { id: p.id, nazov: p.nazov });
        self.pamat_zamerania.remove(&self.zalozka);
        self.zamerat_po = None;
        self.zahod_obsah();
        Odozva::vsetko()
    }

    fn prehraj(&mut self) -> Odozva {
        if self.zona != Zona::Obsah || self.bez_zariadenia() {
            return Odozva::nic();
        }
        self.otvor_zameranu(true)
    }

    fn do_menu(&mut self) -> Odozva {
        self.zona = Zona::Menu;
        self.menu.zameraj(true);
        Odozva::vsetko()
    }

    fn do_radu(&mut self) -> Odozva {
        if self.prvky_radu().is_empty() {
            return Odozva::nic();
        }
        self.zona = Zona::Rad;
        self.zamer_aktivne_miesto();
        Odozva::vsetko()
    }

    fn kluc(&mut self, k: Kluc) -> Odozva {
        match self.zona {
            Zona::Menu => self.kluc_menu(k),
            Zona::Rad => self.kluc_radu(k),
            // bez zariadenia: jediné tlačidlo „Hľadať znova“ (ľavé menu ostáva – Rádiá a Hry zariadenie nepotrebujú)
            Zona::Obsah if self.bez_zariadenia() => match k {
                Kluc::Ok => Odozva::prikaz(Prikaz::HladajZariadenia),
                Kluc::Spat => Odozva::prikaz(Prikaz::Zavriet),
                Kluc::Vlavo => self.do_menu(),
                _ => Odozva::nic(),
            },
            Zona::Obsah => self.kluc_obsahu(k),
        }
    }

    fn kluc_menu(&mut self, k: Kluc) -> Odozva {
        // ▶ na inej záložke, ako je otvorená (skôr než ju otvoril pokoj), ju otvorí ako OK – o stlačenie menej
        let k = match (k, self.menu.zamerana()) {
            (Kluc::Vpravo, Some(z)) if z != self.zalozka => Kluc::Ok,
            _ => k,
        };
        let o = self.menu.udalost(UdalostMenu::Kluc(k));
        match o.prikaz {
            Some(PrikazMenu::Otvor(z)) => {
                self.prepni_zalozku(z);
                self.zona = Zona::Obsah;
                self.menu.zameraj(false);
                Odozva::vsetko()
            }
            Some(PrikazMenu::Nahlad(z)) => {
                self.prepni_zalozku(z);
                Odozva::vsetko()
            }
            Some(PrikazMenu::DoObsahu) => {
                self.zona = Zona::Obsah;
                Odozva::vsetko()
            }
            Some(PrikazMenu::Rozbalene(b)) => {
                Odozva { prikaz: Some(Prikaz::MenuRozbalene(b)), prekresli: Prekreslenie::Vsetko }
            }
            Some(PrikazMenu::Spat) => Odozva::prikaz(Prikaz::Zavriet),
            None => match o.prekresli {
                // pás menu (pri úzkom menu celá obrazovka – oblasť to povie sama)
                Some(r) => Odozva::casti(vec![r]),
                None => Odozva::nic(),
            },
        }
    }

    fn kluc_radu(&mut self, k: Kluc) -> Odozva {
        let prvky = self.prvky_radu();
        match k {
            Kluc::Vlavo if self.prvok_radu == 0 => self.do_menu(),
            Kluc::Vlavo | Kluc::Vpravo => {
                let n = if k == Kluc::Vlavo { self.prvok_radu - 1 } else { self.prvok_radu + 1 };
                if n >= prvky.len() {
                    return Odozva::nic();
                }
                // miesto sa otvára až cez OK: prechod ponad zariadenie ho nesmie začať prehľadávať
                let c = self.kresba_radu();
                self.prvok_radu = n;
                Odozva::casti(vec![c])
            }
            Kluc::Ok => match prvky.get(self.prvok_radu) {
                Some(PrvokRadu::Zoradenie) => self.prepni_zoradenie(),
                Some(PrvokRadu::Miesto(id)) => {
                    self.nastav_miesto(Some(*id));
                    self.zona = Zona::Obsah;
                    Odozva::vsetko()
                }
                None => Odozva::nic(),
            },
            Kluc::Dole | Kluc::Spat => {
                self.zona = Zona::Obsah;
                self.zamer_aktivne_miesto();
                Odozva::vsetko()
            }
            Kluc::Ponuka => self.prepni_zoradenie(),
            _ => Odozva::nic(),
        }
    }

    fn kluc_obsahu(&mut self, k: Kluc) -> Odozva {
        let pocet = self.pocet();
        let ro = self.rozlozenie();
        let (n, i) = (ro.stlpcov, self.polozka_i);
        let presun = |s: &mut Self, ni: usize| {
            let (stara, prvy) = (s.polozka_i, s.prvy_rad);
            s.polozka_i = ni;
            s.posun_do_pohladu();
            if s.prvy_rad != prvy {
                return Odozva::vsetko();
            }
            let mut c = vec![s.kresba_polozky(stara), s.kresba_polozky(ni)];
            c.extend(s.riadky_udajov());
            Odozva::casti(c)
        };
        match k {
            Kluc::Vpravo if n > 1 && i + 1 < pocet && !(i + 1).is_multiple_of(n) => presun(self, i + 1),
            Kluc::Vlavo if n > 1 && !i.is_multiple_of(n) => presun(self, i - 1),
            Kluc::Vlavo => self.do_menu(),
            Kluc::Dole if i + n < pocet => presun(self, i + n),
            // posledný rad nie je plný: na poslednú položku
            Kluc::Dole if pocet > 0 && i / n < (pocet - 1) / n => presun(self, pocet - 1),
            Kluc::Hore if pocet > 0 && i >= n => presun(self, i - n),
            Kluc::Hore => self.do_radu(),
            Kluc::Ok if pocet > 0 => self.otvor_zameranu(false),
            Kluc::Ponuka => self.prepni_zoradenie(),
            Kluc::Spat => {
                if self.o_priecinok_vyssie() {
                    Odozva::vsetko()
                } else {
                    self.zapamataj_zameranie();
                    Odozva::prikaz(Prikaz::Zavriet)
                }
            }
            k if pocet > 0 && crate::zoznam::je_skok(k) => {
                let mena = self.polozky().unwrap_or_default().iter().map(|p| p.nazov.as_str());
                match crate::zoznam::skok(mena, i, k) {
                    Some(ni) if ni != i => presun(self, ni),
                    _ => Odozva::nic(),
                }
            }
            k if crate::zoznam::je_presun(k) => match crate::zoznam::presun(k, i, pocet, ro.radov() * n) {
                Some(ni) if ni != i => presun(self, ni),
                _ => Odozva::nic(),
            },
            _ => Odozva::nic(),
        }
    }

    // ------------------------------------------------------------------------------------------------ kreslenie

    /// Obdĺžnik položky `i` (dlaždica alebo riadok).
    fn polozka(&self, i: usize) -> Obdlznik {
        let ro = self.rozlozenie();
        let (rad, s) = (i / ro.stlpcov, i % ro.stlpcov);
        let y = ro.plocha.y + (rad as f32 - self.prvy_rad as f32) * ro.krok_y();
        if ro.mriezka {
            let x = ro.plocha.x + s as f32 * (ro.dlazdica_w + ro.medzera);
            Obdlznik::novy(x, y, ro.dlazdica_w, ro.dlazdica_h)
        } else {
            Obdlznik::novy(ro.plocha.x, y, ro.plocha.w, ro.riadok_h - 6.0)
        }
    }

    /// Kam položka `i` kreslí aj s rámikom zamerania.
    fn kresba_polozky(&self, i: usize) -> Obdlznik {
        let o = self.polozka(i);
        Obdlznik::novy(o.x - 10.0, o.y - 10.0, o.w + 20.0, o.h + 20.0)
    }

    /// Riadky s údajmi o zameranej položke: poradie vpravo v riadku cesty a spodný riadok.
    fn riadky_udajov(&self) -> Vec<Obdlznik> {
        let (ro, st) = (self.rozlozenie(), &self.stupnica);
        let vyska = st.popis.velkost * (HORE - DOLE) + 8.0;
        let hore = |z: f32| z - HORE * st.popis.velkost - 4.0;
        // znaky presahujú začiatok a koniec riadku o bod či dva (vyhladenie, zaoblené písmená) – pás je o kúsok širší
        let (x, w) = (ro.x0 - 8.0, ro.x1 - ro.x0 + 16.0);
        vec![Obdlznik::novy(x, hore(ro.cesta_z), w, vyska), Obdlznik::novy(x, hore(ro.spodok_z), w, vyska)]
    }

    /// Pás radu miest na obrazovke aj s rámikmi zamerania (čo prekresliť pri pohybe v rade).
    fn kresba_radu(&self) -> Obdlznik {
        let ro = self.rozlozenie();
        Obdlznik::novy(ro.x0 - 12.0, ro.rad_y - 12.0, ro.x1 - ro.x0 + 24.0, ro.rad_h + 24.0)
    }

    fn miesto_podla(&self, id: u32) -> Option<&Miesto> {
        self.miesta.iter().find(|m| m.id == id)
    }

    /// Ikona a text prvku radu.
    fn popis_prvku(&self, p: PrvokRadu, j: Jazyk) -> (Ikona, String) {
        match p {
            PrvokRadu::Miesto(id) => match self.miesto_podla(id) {
                Some(m) => (m.druh.ikona(), m.nazov(j)),
                None => (Ikona::Otvorit, String::new()),
            },
            PrvokRadu::Zoradenie => (Ikona::Zoznam, texty::text(j, self.zoradenie.kluc()).to_string()),
        }
    }

    /// Obdĺžniky prvkov radu miest a text, ktorý sa do prvku zmestí (`None` = len ikona) – podľa miesta.
    fn rad(&self, k: &Kreslic, j: Jazyk) -> Vec<(PrvokRadu, Obdlznik, Option<String>)> {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let ro = self.rozlozenie();
        let prvky = self.prvky_radu();
        if prvky.is_empty() {
            return Vec::new();
        }
        let h = ro.rad_h;
        let (pad, is, mz) = (r(22.0).max(12.0), (h * 0.42).round(), r(12.0).max(8.0));
        let medzera = r(12.0).max(8.0);
        let volne = ro.x1 - ro.x0;
        let texty_prvkov: Vec<String> = prvky.iter().map(|p| self.popis_prvku(*p, j).1).collect();
        let sirka = |t: Option<&str>| match t {
            Some(t) => pad + is + mz + k.sirka(t, st.text).ceil() + pad,
            None => h,
        };
        let aktivne = self.miesto.map(PrvokRadu::Miesto);
        // 0: všetko s textom, 1: zoradenie len ikona, 2: text len aktívne miesto, 3: len ikony
        let s_textom = |stupen: u8, p: PrvokRadu| match (stupen, p) {
            (0, _) => true,
            (1, p) => p != PrvokRadu::Zoradenie,
            (2, p) => Some(p) == aktivne,
            _ => false,
        };
        let spolu = |stupen: u8| {
            prvky
                .iter()
                .zip(&texty_prvkov)
                .map(|(p, t)| sirka(s_textom(stupen, *p).then_some(t.as_str())))
                .sum::<f32>()
                + (prvky.len() as f32 - 1.0) * medzera
                + r(24.0)
        };
        let stupen = (0..3u8).find(|&s| spolu(s) <= volne).unwrap_or(3);
        // jediné dlhé meno (jedno miesto, veľké písmo): text aktívneho miesta sa skráti do zvyšku radu
        let ostatne: f32 = prvky
            .iter()
            .zip(&texty_prvkov)
            .filter(|(p, _)| Some(**p) != aktivne)
            .map(|(p, t)| sirka(s_textom(stupen, *p).then_some(t.as_str())) + medzera)
            .sum();
        let najviac_textu = (volne - ostatne - r(24.0) - (pad + is + mz + pad)).max(0.0);
        let mut v = Vec::with_capacity(prvky.len());
        let mut x = ro.x0;
        for (p, t) in prvky.into_iter().zip(texty_prvkov) {
            let text = s_textom(stupen, p)
                .then(|| if Some(p) == aktivne { skrat(k, &t, najviac_textu, st.text) } else { t })
                .filter(|t| !t.is_empty());
            let w = sirka(text.as_deref());
            if p == PrvokRadu::Zoradenie {
                // zoradenie pri pravom okraji
                v.push((p, Obdlznik::novy((ro.x1 - w).max(x), ro.rad_y, w, h), text));
            } else {
                v.push((p, Obdlznik::novy(x, ro.rad_y, w, h), text));
                x += w + medzera;
            }
        }
        v
    }

    /// Obdĺžniky radu miest na obrazovke (skúšky dosiahnuteľnosti a rozloženia).
    pub fn obdlzniky_radu(&self, j: Jazyk) -> Vec<(PrvokRadu, Obdlznik)> {
        let k = Kreslic::novy(16.0, 16.0, 1.0, 0);
        self.rad(&k, j).into_iter().map(|(p, o, _)| (p, o)).collect()
    }

    /// Obdĺžnik tlačidla „Hľadať znova“ na obrazovke bez zariadenia (skúšky).
    pub fn obdlznik_tlacidla(&self, j: Jazyk) -> Option<Obdlznik> {
        if !self.bez_zariadenia() {
            return None;
        }
        let k = Kreslic::novy(16.0, 16.0, 1.0, 0);
        let (nadpis, text, tlacidlo) = Self::texty_bez_zariadenia(j);
        Some(self.rozloz_okno(&k, self.oblast_obsahu(), nadpis, text, tlacidlo).tlacidlo)
    }

    /// Obdĺžniky viditeľných položiek obsahu (id, obdĺžnik) – skúšky.
    pub fn obdlzniky_poloziek(&self) -> Vec<(u32, Obdlznik)> {
        let Some(p) = self.polozky() else { return Vec::new() };
        self.viditelne().map(|i| (p[i].id, self.polozka(i))).collect()
    }

    /// Plocha obsahu (mriežka alebo zoznam) – skúšky.
    pub fn plocha_obsahu(&self) -> Obdlznik {
        self.rozlozenie().plocha
    }

    /// Nakreslí celú obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let mut k = Kreslic::novy(self.stupnica.sirka_plochy, H, mierka, v.tema.okolie);
        self.kresli_s(&mut k, v, None);
        k
    }

    /// Nakreslí obrazovku do kresliča `k` (plátno a pamäť znakov sa použijú znova).
    pub fn kresli_do(&self, k: &mut Kreslic, v: &Vzhlad) {
        k.priprav(self.stupnica.sirka_plochy, H, v.tema.okolie);
        k.nastav_orez(None);
        self.kresli_s(k, v, None);
    }

    /// Nakreslí do kresliča `k` len časť `o` (ostatné body plátna ostanú) a vráti jej výrez – bod po bode rovnaký
    /// ako ten istý kus z [`MojeMedia::kresli`]. Plátno `k` musí mať rozmer obrazovky ([`MojeMedia::kresli_do`]).
    pub fn kresli_cast_do(&self, k: &mut Kreslic, v: &Vzhlad, o: Obdlznik) -> (Obdlznik, Platno) {
        k.priprav(self.stupnica.sirka_plochy, H, v.tema.okolie);
        let m = k.mierka;
        let (pw, ph) = (k.p.sirka, k.p.vyska);
        let x0 = ((o.x * m).floor().max(0.0) as usize).min(pw);
        let y0 = ((o.y * m).floor().max(0.0) as usize).min(ph);
        let x1 = (((o.x + o.w) * m).ceil().max(0.0) as usize).min(pw).max(x0);
        let y1 = (((o.y + o.h) * m).ceil().max(0.0) as usize).min(ph).max(y0);
        k.nastav_orez(Some((x0, y0, x1, y1)));
        self.kresli_s(k, v, Some(o));
        k.nastav_orez(None);
        crate::kreslenie::vyrez(k, o)
    }

    /// `oblast` = kresliť len prvky, ktoré do nej zasahujú (kreslič je orezaný na ňu).
    fn kresli_s(&self, k: &mut Kreslic, v: &Vzhlad, oblast: Option<Obdlznik>) {
        let dnu = |r: Obdlznik| oblast.is_none_or(|o| o.prekryva(&r));
        let (t, st) = (v.tema, &self.stupnica);
        prvky_tv::pozadie_domova(k, t, PozadieDomova::Farebne, None, st.okraje);
        if self.bez_zariadenia() {
            if dnu(self.oblast_obsahu()) {
                self.kresli_bez_zariadenia(k, v);
            }
        } else {
            let ro = self.rozlozenie();
            if dnu(self.kresba_radu()) {
                self.kresli_rad(k, v);
            }
            let rj = self.riadky_udajov();
            if dnu(rj[0]) {
                self.kresli_cestu(k, v, &ro);
            }
            self.kresli_obsah(k, v, &ro, &dnu);
            if dnu(rj[1]) {
                self.kresli_spodok(k, v, &ro);
            }
        }
        if dnu(self.menu.oblast()) {
            self.menu.kresli_na(k, v);
        }
        if let Some(h) = &self.hlasenie {
            self.kresli_hlasenie(k, v, h);
        }
    }

    fn kresli_rad(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let (pad, mz) = (r(22.0).max(12.0), r(12.0).max(8.0));
        for (i, (p, o, text)) in self.rad(k, j).into_iter().enumerate() {
            let zamerany = self.zona == Zona::Rad && i == self.prvok_radu && self.hlasenie.is_none();
            let aktivne = Some(p) == self.miesto.map(PrvokRadu::Miesto);
            let rr = r(12.0);
            if zamerany {
                k.obdlznik(o.x, o.y, o.w, o.h, rr, zmiesaj(t.plocha_vyssia, t.akcent, 70));
            } else if p == PrvokRadu::Zoradenie {
                k.obdlznik(o.x, o.y, o.w, o.h, rr, zmiesaj(t.okolie, t.plocha, 150));
            }
            let farba = if zamerany || aktivne { t.text } else { t.text_druhy };
            let is = (o.h * 0.42).round();
            let ikona = self.popis_prvku(p, j).0;
            match &text {
                Some(text) => {
                    k.ikona(ikona, o.x + pad, o.y + (o.h - is) / 2.0, is, farba);
                    k.text(text, o.x + pad + is + mz, zakladna_v_strede(o.y, o.h, st.text), st.text, farba);
                }
                None => k.ikona(ikona, o.x + (o.w - is) / 2.0, o.y + (o.h - is) / 2.0, is, farba),
            }
            if aktivne {
                let w = (o.w - 2.0 * pad).max(o.w * 0.5);
                k.obdlznik(
                    o.x + (o.w - w) / 2.0,
                    o.y + o.h - r(8.0).max(6.0),
                    w,
                    r(4.0).max(3.0),
                    2.0,
                    t.akcent,
                );
            }
            if zamerany {
                prvky_tv::zameranie(k, t, o.x, o.y, o.w, o.h, rr);
            }
        }
    }

    /// Text cesty: miesto › priečinok › priečinok (skrátený zľava, posledný priečinok ostáva). Miesto sa píše, len
    /// keď ho rad miest neukazuje celým menom (`s_miestom` – pri veľkom písme sú v rade len ikony).
    fn text_cesty(&self, k: &Kreslic, j: Jazyk, w: f32, rez: Rez, s_miestom: bool) -> String {
        let mut casti: Vec<String> = Vec::new();
        if s_miestom
            && let Some(m) =
                self.miesto.filter(|_| self.zalozka.zo_zariadenia()).and_then(|id| self.miesto_podla(id))
        {
            casti.push(m.nazov(j));
        }
        casti.extend(self.cesta().iter().map(|c| c.nazov.clone()));
        let spoj = |c: &[String]| c.join(" › ");
        // dlhá cesta: prostredné časti sa nahradia výpustkou, potom sa skráti koniec
        let mut od = 1;
        while casti.len() > 2 && od < casti.len() - 1 && k.sirka(&spoj(&casti), rez) > w {
            casti[od] = "…".into();
            if od > 1 {
                casti.remove(od - 1);
            } else {
                od += 1;
            }
        }
        skrat(k, &spoj(&casti), w, rez)
    }

    fn kresli_cestu(&self, k: &mut Kreslic, v: &Vzhlad, ro: &Rozlozenie) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let poradie = match self.pocet() {
            0 => String::new(),
            n => texty::text_s(
                j,
                "lyra.poradie",
                &[("i", &(self.polozka_i + 1).to_string()), ("n", &n.to_string())],
            ),
        };
        let wp = if poradie.is_empty() { 0.0 } else { k.sirka(&poradie, st.popis) + st.rozmer(24.0) };
        if !poradie.is_empty() {
            k.text_vpravo(&poradie, ro.x1, ro.cesta_z, st.popis, t.text_druhy);
        }
        // meno miesta je v rade miest – v ceste len vtedy, keď ho rad neukazuje celé
        let aktivne = self.miesto.map(PrvokRadu::Miesto);
        let cele = self.miesto.and_then(|id| self.miesto_podla(id)).map(|m| m.nazov(j));
        let v_rade = self.rad(k, j).into_iter().find(|(p, ..)| Some(*p) == aktivne).and_then(|(.., t)| t);
        let s_miestom = cele.is_some() && v_rade != cele;
        let cesta = self.text_cesty(k, j, (ro.x1 - ro.x0 - wp).max(0.0), st.popis, s_miestom);
        if !cesta.is_empty() {
            k.text(&cesta, ro.x0, ro.cesta_z, st.popis, t.text_druhy);
        }
    }

    /// Text stavu, keď nie sú položky.
    fn text_stavu(&self, j: Jazyk) -> Option<Vec<&'static str>> {
        Some(match &self.obsah {
            StavObsahu::Nacitava if self.prehladava => vec![texty::text(j, "lyra.prehladavam")],
            StavObsahu::Nacitava => vec![texty::text(j, "lyra.nacitavam")],
            StavObsahu::Polozky(p)
                if p.is_empty() && self.cesta().is_empty() && self.zalozka.zo_zariadenia() =>
            {
                vec![texty::text(j, self.zalozka.kluc_prazdnej()), texty::text(j, "lyra.prazdne.rada")]
            }
            StavObsahu::Polozky(p) if p.is_empty() && self.cesta().is_empty() => {
                vec![texty::text(j, self.zalozka.kluc_prazdnej())]
            }
            StavObsahu::Polozky(p) if p.is_empty() => vec![texty::text(j, "lyra.prazdne.priecinky")],
            StavObsahu::Polozky(_) => return None,
            StavObsahu::Necitatelne => vec![texty::text(j, "lyra.chyba.necitatelne")],
            StavObsahu::Odpojene => vec![texty::text(j, "lyra.chyba.odpojene")],
        })
    }

    fn kresli_obsah(&self, k: &mut Kreslic, v: &Vzhlad, ro: &Rozlozenie, dnu: &dyn Fn(Obdlznik) -> bool) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        if let Some(odseky) = self.text_stavu(j) {
            if !dnu(ro.plocha) {
                return;
            }
            let mut y = ro.plocha.y + HORE * st.text.velkost + st.rozmer(8.0);
            let dole = ro.plocha.y + ro.plocha.h;
            for (n, odsek) in odseky.iter().enumerate() {
                let (rez, farba) = if n == 0 { (st.text, t.text) } else { (st.popis, t.text_druhy) };
                for riadok in prvky_tv::zalom(k, odsek, ro.plocha.w, rez) {
                    if y - DOLE * rez.velkost > dole {
                        return;
                    }
                    k.text(&skrat(k, &riadok, ro.plocha.w, rez), ro.plocha.x, y, rez, farba);
                    y += rozstup_riadkov(rez);
                }
                y += st.rozmer(12.0);
            }
            return;
        }
        let Some(polozky) = self.polozky() else { return };
        let v_obsahu = self.zona == Zona::Obsah && self.hlasenie.is_none();
        for i in self.viditelne() {
            if !dnu(self.kresba_polozky(i)) {
                continue;
            }
            let zamerana = v_obsahu && i == self.polozka_i;
            if ro.mriezka {
                self.kresli_dlazdicu(k, v, &polozky[i], self.polozka(i), zamerana);
            } else {
                self.kresli_riadok(k, v, &polozky[i], self.polozka(i), zamerana);
            }
        }
        let w = st.rozmer(prvky_tv::SIRKA_POSUVNIKA);
        let pos = Obdlznik::novy(ro.x1 - w - 4.0, ro.plocha.y - 4.0, w + 8.0, ro.plocha.h + 8.0);
        if dnu(pos) {
            let radov = ro.radov();
            let vyska = if ro.mriezka {
                (radov as f32 * ro.krok_y() - ro.medzera).min(ro.plocha.h)
            } else {
                (radov as f32 * ro.krok_y()).min(ro.plocha.h)
            };
            prvky_tv::posuvnik(
                k,
                t,
                ro.x1 - w,
                ro.plocha.y,
                w,
                vyska,
                self.prvy_rad as f32,
                radov as f32,
                self.pocet().div_ceil(ro.stlpcov) as f32,
            );
        }
    }

    /// Druhý údaj riadku: priečinok počet, súbor dátum a veľkosť (čo sa zmestí – `plny` = oba).
    fn udaj_polozky(&self, p: &Polozka, j: Jazyk, plny: bool) -> String {
        if let Some(popis) = &p.popis {
            return popis.clone();
        }
        if p.druh == DruhPolozky::Priecinok {
            return p.pocet.map(|n| n.to_string()).unwrap_or_default();
        }
        let datum = p.datum.map(|(r, m, d)| orchidea_lokalizacia::datum_cislami(i32::from(r), m, d, j));
        let velkost = p.velkost.map(|b| crate::stav_krabicky::bajty(b, j));
        match (datum, velkost) {
            (Some(d), Some(v)) if plny => format!("{d} · {v}"),
            // pri zoradení podľa dátumu dátum, inak veľkosť
            (Some(d), _) if self.zoradenie == Zoradenie::Datum => d,
            (_, Some(v)) => v,
            (Some(d), None) => d,
            (None, None) => String::new(),
        }
    }

    fn kresli_riadok(&self, k: &mut Kreslic, v: &Vzhlad, p: &Polozka, o: Obdlznik, zamerana: bool) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let rr = r(12.0);
        if zamerana {
            k.obdlznik(o.x, o.y, o.w, o.h, rr, zmiesaj(t.plocha_vyssia, t.akcent, 70));
        }
        let pad = r(18.0).max(10.0);
        let is = (o.h * 0.44).round();
        let farba_ikony = if zamerana { t.text } else { t.text_druhy };
        k.ikona(p.druh.ikona(), o.x + pad, o.y + (o.h - is) / 2.0, is, farba_ikony);
        let tx = o.x + pad + is + r(16.0).max(10.0);
        let vnutri = o.x + o.w - pad - tx;
        // údaj vpravo: celý (dátum · veľkosť), kratší alebo nič – meno má prednosť (aspoň 55 % riadku)
        let z_popis = zakladna_v_strede(o.y, o.h, st.popis);
        let mut wu = 0.0;
        for plny in [true, false] {
            let u = self.udaj_polozky(p, j, plny);
            let w = k.sirka(&u, st.popis);
            if !u.is_empty() && w + r(24.0) <= vnutri * 0.45 {
                // na podfarbení zameraného riadku by tlmený text nemal dosť kontrastu
                let farba = if zamerana { t.text } else { t.text_druhy };
                k.text_vpravo(&u, o.x + o.w - pad, z_popis, st.popis, farba);
                wu = w + r(24.0);
                break;
            }
        }
        let nazov = skrat(k, &p.nazov, (vnutri - wu).max(0.0), st.text);
        k.text(&nazov, tx, zakladna_v_strede(o.y, o.h, st.text), st.text, t.text);
        if let Some(c) = p.priebeh.filter(|c| c.is_finite() && *c > 0.0) {
            // pozretá časť videa: pásik pri spodku riadku pod menom
            let (bw, bh) = ((vnutri - wu).max(0.0), r(4.0).max(3.0));
            let by = o.y + o.h - bh - r(6.0).max(4.0);
            k.obdlznik(tx, by, bw, bh, bh / 2.0, zmiesaj(t.plocha, t.okraj_silny, 160));
            k.obdlznik(tx, by, (bw * c.clamp(0.0, 1.0)).max(bh), bh, bh / 2.0, t.akcent);
        }
        if zamerana {
            prvky_tv::zameranie(k, t, o.x, o.y, o.w, o.h, rr);
        }
    }

    fn kresli_dlazdicu(&self, k: &mut Kreslic, v: &Vzhlad, p: &Polozka, o: Obdlznik, zamerana: bool) {
        let (t, st) = (v.tema, &self.stupnica);
        let r = |b: f32| st.rozmer(b);
        let rr = r(12.0);
        let nahlad = (p.druh == DruhPolozky::Fotka).then(|| self.nahlady.get(&p.id)).flatten();
        match nahlad {
            Some(n) if n.obraz.w > 0 && n.obraz.h > 0 => {
                k.obraz(&n.obraz.body, n.obraz.w, n.obraz.h, o.x, o.y, o.w, o.h, rr);
            }
            _ => {
                let vypln = if p.druh == DruhPolozky::Priecinok {
                    zmiesaj(t.plocha, t.plocha_vyssia, 140)
                } else {
                    zmiesaj(t.okolie, t.plocha, 170)
                };
                k.obdlznik(o.x, o.y, o.w, o.h, rr, vypln);
                if p.druh == DruhPolozky::Priecinok {
                    self.kresli_dlazdicu_priecinka(k, v, p, o);
                } else {
                    let is = (o.h * 0.3).round();
                    k.ikona(p.druh.ikona(), o.x + (o.w - is) / 2.0, o.y + (o.h - is) / 2.0, is, t.text_druhy);
                }
            }
        }
        if zamerana {
            prvky_tv::zameranie(k, t, o.x, o.y, o.w, o.h, rr);
        }
    }

    /// Dlaždica priečinka (albumu) v mriežke fotiek: ikona, meno najviac v dvoch riadkoch a počet fotiek.
    fn kresli_dlazdicu_priecinka(&self, k: &mut Kreslic, v: &Vzhlad, p: &Polozka, o: Obdlznik) {
        let (t, st) = (v.tema, &self.stupnica);
        let r = |b: f32| st.rozmer(b);
        let pad = r(16.0).max(10.0);
        let vnutri = o.w - 2.0 * pad;
        let rez = st.popis;
        let rozstup = rozstup_riadkov(rez);
        let mut riadky = prvky_tv::dva_riadky_v_sirke(k, &p.nazov, vnutri, rez);
        // pod ikonou a počtom ostáva miesto na dva riadky, jeden, alebo len na ikonu
        let is = (o.h * 0.26).round().max(20.0);
        let volne = o.h - 2.0 * pad - is - r(8.0);
        let najviac = ((volne / rozstup).floor().max(0.0)) as usize;
        riadky.truncate(najviac.min(2));
        let h_textu = riadky.len() as f32 * rozstup;
        let y0 = o.y + (o.h - is - r(8.0) - h_textu).max(2.0 * pad) / 2.0;
        k.ikona(Ikona::Otvorit, o.x + pad, y0, is, t.akcent_v_texte);
        if let Some(n) = p.pocet {
            let pocet = n.to_string();
            if k.sirka(&pocet, rez) + is + r(16.0) <= vnutri {
                k.text_vpravo(&pocet, o.x + o.w - pad, zakladna_v_strede(y0, is, rez), rez, t.text_druhy);
            }
        }
        let mut z = y0 + is + r(8.0) + HORE * rez.velkost;
        for riadok in &riadky {
            k.text(&skrat(k, riadok, vnutri, rez), o.x + pad, z, rez, t.text);
            z += rozstup;
        }
    }

    fn kresli_spodok(&self, k: &mut Kreslic, v: &Vzhlad, ro: &Rozlozenie) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let sirka = ro.x1 - ro.x0;
        // vľavo (len mriežka – v zozname je meno v riadku): meno zameranej fotky či albumu a dátum
        let vlavo = match self.zamerana().filter(|_| ro.mriezka && self.zona == Zona::Obsah) {
            Some(p) => {
                let udaj = self.udaj_polozky(p, j, false);
                let datum = p
                    .datum
                    .map(|(r, m, d)| orchidea_lokalizacia::datum_cislami(i32::from(r), m, d, j))
                    .filter(|_| p.druh != DruhPolozky::Priecinok)
                    .unwrap_or(udaj);
                if datum.is_empty() { p.nazov.clone() } else { format!("{} · {datum}", p.nazov) }
            }
            None => String::new(),
        };
        // nápoveda so zoradením patrí obsahu zo zariadenia (stanice a hry dostanú vlastnú s úlohou, ktorá ich pridá)
        let napoveda = if self.zalozka.zo_zariadenia() { texty::text(j, "lyra.napoveda.zoznam") } else { "" };
        let wn = k.sirka(napoveda, st.popis);
        // nápoveda vpravo, keď sa zmestí vedľa údaja (aspoň polovica riadku ostáva údaju)
        let s_napovedou = wn <= if vlavo.is_empty() { sirka } else { sirka * 0.5 };
        if s_napovedou && !napoveda.is_empty() {
            k.text_vpravo(napoveda, ro.x1, ro.spodok_z, st.popis, t.text_druhy);
        }
        if !vlavo.is_empty() {
            let w = if s_napovedou { sirka - wn - st.rozmer(32.0) } else { sirka };
            k.text(&skrat(k, &vlavo, w.max(0.0), st.popis), ro.x0, ro.spodok_z, st.popis, t.text);
        }
    }

    /// Plocha vpravo od ľavého menu v bezpečnej ploche – výzva bez zariadenia je v jej strede.
    fn oblast_obsahu(&self) -> Obdlznik {
        let st = &self.stupnica;
        let x0 = self.lavy_okraj();
        Obdlznik::novy(x0, st.akcia_y(), st.sirka_plochy - st.akcia_x() - x0, H - 2.0 * st.akcia_y())
    }

    /// Rozloženie okna v strede oblasti `oblast`: nadpis, text najviac na toľko riadkov, koľko sa zmestí, a jedno
    /// tlačidlo.
    fn rozloz_okno(&self, k: &Kreslic, oblast: Obdlznik, nadpis: &str, text: &str, tlacidlo: &str) -> Okno {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let p = r(40.0).clamp(28.0, 56.0);
        let w = r(1100.0).min(oblast.w);
        let vnutri = w - 2.0 * p;
        let th = st.text.velkost + r(40.0);
        let nadpis_h = (HORE - DOLE) * st.nadpis.velkost;
        let pevne = 2.0 * p + nadpis_h + r(24.0) + r(32.0) + th;
        let volne = oblast.h - pevne;
        let najviac = ((volne / rozstup_riadkov(st.text)).floor().max(1.0)) as usize;
        let mut riadky = prvky_tv::zalom(k, text, vnutri, st.text);
        if riadky.len() > najviac {
            riadky.truncate(najviac);
            if let Some(posledny) = riadky.last_mut() {
                *posledny = skrat(k, &format!("{posledny}…"), vnutri, st.text);
            }
        }
        let h = pevne + riadky.len() as f32 * rozstup_riadkov(st.text);
        let (px, py) = (oblast.x + (oblast.w - w) / 2.0, oblast.y + ((oblast.h - h) / 2.0).max(0.0));
        let tw = (k.sirka(tlacidlo, st.text) + 2.0 * r(48.0)).min(vnutri);
        Okno {
            panel: Obdlznik::novy(px, py, w, h),
            okraj: p,
            nadpis: skrat(k, nadpis, vnutri, st.nadpis),
            riadky,
            tlacidlo: Obdlznik::novy(px + (w - tw) / 2.0, py + h - p - th, tw, th),
            popis_tlacidla: skrat(k, tlacidlo, tw - r(24.0), st.text),
        }
    }

    /// Okno: nadpis, text a jedno tlačidlo (hlásenie nad stlmenou obrazovkou; výzva bez zariadenia v ploche obsahu).
    fn kresli_okno(&self, k: &mut Kreslic, v: &Vzhlad, okno: &Okno, clona: bool, zamerane: bool) {
        let (t, st) = (v.tema, &self.stupnica);
        let r = |b: f32| st.rozmer(b);
        let (o, p) = (okno.panel, okno.okraj);
        if clona {
            k.clona(0.0, 0.0, st.sirka_plochy, H, 0x000000, if t.tmava { 150 } else { 110 });
            // nepriehľadný podklad – text okna nesmie splývať s obsahom pod ním
            k.obdlznik(o.x, o.y, o.w, o.h, 24.0, zmiesaj(t.okolie, t.plocha, 200));
        }
        prvky_tv::panel(k, t, o.x, o.y, o.w, o.h, None, st.text);
        let x = o.x + p;
        let z_nadpisu = o.y + p + HORE * st.nadpis.velkost;
        k.text(&okno.nadpis, x, z_nadpisu, st.nadpis, t.text);
        let mut y = z_nadpisu - DOLE * st.nadpis.velkost + r(24.0) + HORE * st.text.velkost;
        for riadok in &okno.riadky {
            k.text(&skrat(k, riadok, o.w - 2.0 * p, st.text), x, y, st.text, t.text);
            y += rozstup_riadkov(st.text);
        }
        let b = okno.tlacidlo;
        let vypln = if zamerane {
            zmiesaj(t.plocha_vyssia, t.akcent, 70)
        } else {
            zmiesaj(t.plocha, t.plocha_vyssia, 140)
        };
        k.obdlznik(b.x, b.y, b.w, b.h, r(12.0), vypln);
        k.text_v_strede(
            &okno.popis_tlacidla,
            b.x,
            b.w,
            zakladna_v_strede(b.y, b.h, st.text),
            st.text,
            t.text,
        );
        if zamerane {
            prvky_tv::zameranie(k, t, b.x, b.y, b.w, b.h, r(12.0));
        }
    }

    fn texty_bez_zariadenia(j: Jazyk) -> (&'static str, &'static str, &'static str) {
        (
            texty::text(j, "lyra.bez_zdroja.nadpis"),
            texty::text(j, "lyra.bez_zdroja.text"),
            texty::text(j, "lyra.bez_zdroja.znova"),
        )
    }

    fn kresli_bez_zariadenia(&self, k: &mut Kreslic, v: &Vzhlad) {
        let (nadpis, text, tlacidlo) = Self::texty_bez_zariadenia(v.jazyk);
        let mut oblast = self.oblast_obsahu();
        // oprava 26. 12. (žiadosť A): Rádiá zariadenie nepotrebujú – nápoveda dole „◀ Rádiá · Späť“; písmo znak ◀
        // nemá, preto je to nakreslený trojuholník pred textom (smer záložky Rádiá vľavo)
        if self.zalozky.contains(&Zalozka::Radia) {
            let st = &self.stupnica;
            let rez = st.popis;
            let z = oblast.y + oblast.h + DOLE * rez.velkost;
            let (a, medzera) = (rez.velkost * 0.6, rez.velkost * 0.4);
            let n =
                skrat(k, texty::text(v.jazyk, "lyra.napoveda.bez_zariadenia"), oblast.w - a - medzera, rez);
            let w = a + medzera + k.sirka(&n, rez);
            let x0 = oblast.x + (oblast.w - w).max(0.0) / 2.0;
            let yc = z - rez.velkost * 0.42;
            let f = v.tema.text_druhy;
            k.mnohouholnik(&[(x0, yc), (x0 + a, yc - a * 0.58), (x0 + a, yc + a * 0.58)], f);
            k.text(&n, x0 + a + medzera, z, rez, f);
            oblast.h -= rozstup_riadkov(rez) + st.rozmer(16.0);
        }
        let okno = self.rozloz_okno(k, oblast, nadpis, text, tlacidlo);
        self.kresli_okno(k, v, &okno, false, self.zona == Zona::Obsah && self.hlasenie.is_none());
    }

    /// Oprava 26. 12. (žiadosť A): LÝRA bez zariadenia sa otvorí na záložke Rádiá (ak ju ponúka), nie na výzve
    /// „Žiadne zariadenie“ – rádio hrá aj bez USB kľúča. `true` = záložka sa zmenila.
    pub fn bez_zariadenia_na_radia(&mut self) -> bool {
        if self.bez_zariadenia() && self.zalozky.contains(&Zalozka::Radia) && self.zalozka != Zalozka::Radia {
            self.prepni_zalozku(Zalozka::Radia);
            return true;
        }
        false
    }

    fn kresli_hlasenie(&self, k: &mut Kreslic, v: &Vzhlad, h: &Hlasenie) {
        let (st, j) = (&self.stupnica, v.jazyk);
        // nad celou obrazovkou, v bezpečnej ploche textu
        let oblast = Obdlznik::novy(
            st.akcia_x(),
            st.okraj_y(),
            st.sirka_plochy - 2.0 * st.akcia_x(),
            H - 2.0 * st.okraj_y(),
        );
        let okno = self.rozloz_okno(
            k,
            oblast,
            texty::text(j, h.nadpis()),
            &h.text(j),
            texty::text(j, "lyra.hlasenie.ok"),
        );
        self.kresli_okno(k, v, &okno, true, true);
    }
}

/// Rozložené okno s nadpisom, textom a tlačidlom.
struct Okno {
    panel: Obdlznik,
    /// vnútorný okraj
    okraj: f32,
    nadpis: String,
    riadky: Vec<String>,
    tlacidlo: Obdlznik,
    popis_tlacidla: String,
}

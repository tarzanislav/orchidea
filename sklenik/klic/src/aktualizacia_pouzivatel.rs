//! **H350 – aktualizácie obrazu u používateľa z podpísaného kanála GitHubu** (`rezim=pouzivatel`, H340).
//!
//! Vlastník 21. 12. 2026 (kľúč pre rodinu kamaráta – X96 Max Plus): „to je podstatné, aby sa vedela updatnúť“.
//! Človek, ktorý krabičku dostane, nič nenastaví ani neprepíše; obraz u používateľa nemá zberač, takže ponuku R264
//! nikdy nedostane. Preto:
//!
//! 1. **Kedy sa pýta:** prvý raz hneď, ako je čas zo siete (H470; najneskôr [`PRVA_KONTROLA_PO`] – 10 min po zapnutí
//!    klienta), potom raz za [`KAZDYCH`] (24 h); po chybe siete o [`PO_CHYBE_SIETE`] (1 h). Len **mimo filmu** a **pod prahom tepla** ([`smie_stahovat`]);
//!    sťahovanie sa preruší, keď medzitým začne film.
//! 2. **Čo pošle:** len požiadavky HTTPS GET na verejné vydanie `pouzivatel-stabilne` (vlastné HTTPS, autority
//!    Mozilla) – **žiadne údaje, žiadne identifikátory, žiadna telemetria**.
//! 3. **Čo overí** ([`sklenik_korene::kanal`]): dvojitý podpis (H500 – ECDSA P-384 a SLH-DSA, platia len oba) stavu
//!    `stav-pouzivatel.txt` verejnými kľúčmi zostavenými v programe, kanál, druh `klic`, procesor, novšiu verziu (aj čas
//!    zostavenia – ani staršiu, ako už raz prijala: [`navrat`]), veľkosť a BLAKE3 každého
//!    súboru. **Kým program verejné kľúče nemá, kanál sa nespustí** (riadok v denníku, žiadna sieť). Podpis chýba alebo nesedí, BLAKE3 nesedí → **nič sa neinštaluje**, riadok do denníka. Vydanie zatiaľ
//!    nie je (404 – celé Vianoce) → nič, tichý riadok raz za deň.
//! 4. **Inštalácia** je cesta R264 ([`crate::aktualizacia::priprav_z_kanala`]): zápis na spúšťací disk, reštart
//!    **len keď sa nepozerá** ([`smie_restart`]: televízor v pohotovosti alebo vypnutý obraz, prípadne noc 3–5 h; vždy
//!    bez filmu a bez klávesu 10 min), verzia na skúške, potvrdenie posudkom zdravia + 15 min behu, inak návrat
//!    na poslednú potvrdenú verziu alebo KLÍČ z karty. Zlyhaná verzia sa už nikdy znova nenainštaluje. Jadro,
//!    popis hardvéru ani U-Boot sa touto cestou nemenia.
//!
//! Vypnutie: `aktualizacie_pouzivatel=nie` v SKLENIK.TXT (predvolené zapnuté; Zapisovač ho nemení).
//!
//! **H470 (vlastník 27. 12. 2026 9:33–9:37: „treba tam doplniť tlačidlo nainštalovať, a nie čakať ako čakateľ na
//! dôchodok“; „ak je update, nech to skontroluje hneď pri štartovaní a hneď nech to sťahuje v pozadí, keď to stiahne,
//! pri najbližšom reštarte nech to nainštaluje rovno“; „treba to urobiť absolútne automatickým“)** – [`hned`]:
//! prvá kontrola hneď po čase zo siete; novšia verzia sa stiahne a overí **hneď** (do pamäte RAM, keď nie je okno
//! zápisu); na kľúč ide pri prvej bezpečnej chvíli (okno zápisu H356 – 10 min po vypnutí obrazu alebo „Vypnúť“, noc
//! 3–5 h, na druhý deň čakania kedykoľvek mimo filmu; navyše pri „Reštartovať“ a tlačidle **Nainštalovať teraz**
//! v Stave krabičky); reštart pri vypnutom obraze je **tichý** ([`crate::tichy_start`] – nová verzia nabehne späť
//! do pohotovosti bez zapnutia televízora).
//!
//! **H356 – spevnenie (posudok poradcu, kľúč ide 24. 12. do rodiny – X96 bez chladenia):**
//!
//! - **brána tepla** = začiatok brzdenia strážcu ([`prah_stahovania`]: strop − 4 °C, S905X3 v režime používateľa
//!   78 °C) – nie cieľ 65 °C, okolo ktorého krabička bežne je; po [`TEPLO_DNI`] dňoch odkladov teplom sa sťahuje pri
//!   vypnutom obraze vždy, len pod stropom (82 °C);
//! - **zápis na kľúč len v okne** ([`okno_zapisu`]; `aktualizacia/` je na 1., zavádzacom oddiele – výpadok prúdu pri
//!   zápise): 10 min po vypnutí obrazu, v noci 3–5 h, alebo po [`OKNO_DNI`] dňoch čakania kedykoľvek mimo filmu;
//! - **skúšobný kanál** `kanal_pouzivatel=skuska` → vydanie `pouzivatel-skuska` (všetko ostatné rovnaké);
//! - **núdzová cesta**: keď overenie certifikátu GitHubu zlyhá [`TLS_DNI`] dni po sebe (zlé hodiny, staré koreňové
//!   autority), sťahuje sa bez overenia certifikátu ([`BezAutority`]) – obsah chráni dvojitý podpis a BLAKE3, staršiu
//!   verziu nepustí čas zostavenia (tá istá cesta [`kolo`]); riadok `AKTUALIZACIA_NUDZA tls=…`;
//! - počítadlá dní ([`Dni`]) prežijú reštart – súbor `aktualizacia/kanal.txt` (zapisuje sa len pri zmene).
//!
//! **Kontrola celej cesty 25. 12. 2026** (vydania kanála dovtedy na GitHube nikdy neboli, skúšky bežali len zo zdroja
//! v pamäti): sieťová cesta je vo funkcii [`ziskaj_z_adresy`] – GitHub odpovie 302 na úložisko na inom hostiteľovi,
//! to 200 s dĺžkou – a skúša sa celá na skutočnom kóde proti miestnemu serveru (`skusky::cela_cesta`), vrátane zápisu
//! cestou R264 a štartéra. Zmeny: súbor **väčší**, ako hovorí podpísaný stav, je odmietnutie, nie chyba siete, a
//! nesťahuje sa ([`VACSI_AKO_SMIE`]); pri **chybe siete** sa súbor skúsi trikrát ([`ziskaj_s_opakovanim`]).

pub mod hned; // H470: kontrola hneď po štarte, sťahovanie do pamäte, zápis v bezpečnej chvíli, Nainštalovať teraz
pub mod navrat; // H500: najvyššie prijaté časy na 2. oddiele – starší podpísaný stav neplatí
pub mod rucna;
#[cfg(test)]
mod vymena_klucov; // H506: výmena podpisových kľúčov aktualizáciou (len skúšky) // H453: ručná kontrola zo Stavu krabičky (tá istá cesta, bez dvojitého behu)

use crate::linux::hlas;
use crate::strazca::{BRZDENIE_POD_STROPOM, Profil};
use sklenik_korene::aktualizacia::Stiahnuty;
use sklenik_korene::kanal::{self, Kluce, Krabicka, Najvyssie, Posudok};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Prvá kontrola po zapnutí klienta najneskôr (H470: inak hneď, ako je čas zo siete – `hned::prva_kontrola`).
pub const PRVA_KONTROLA_PO: Duration = Duration::from_secs(10 * 60);
/// Ďalšie kontroly.
pub const KAZDYCH: Duration = Duration::from_secs(24 * 3600);
/// Po chybe siete (bez internetu, zlý čas, GitHub nedostupný) a chybe zápisu na kartu.
pub const PO_CHYBE_SIETE: Duration = Duration::from_secs(3600);
/// Po prerušení filmom alebo teplom (H470: 1 min namiesto 10 – brána filmu a tepla aj tak čaká, kým smie).
/// **H482 (audit Fable):** prvý odstup; po opakovaných prerušeniach teplom rastie ([`PO_PRERUSENI_TEPLOM`]).
const PO_PRERUSENI: Duration = Duration::from_secs(60);
/// **H482 (audit Fable – 1 min na hrane tepla):** odstup po 1., 2., 3. a ďalšom prerušení teplom po sebe
/// (1 → 2 → 5 → 10 min); prerušenie filmom ostáva 1 min.
pub const PO_PRERUSENI_TEPLOM: [Duration; 4] = [
    Duration::from_secs(60),
    Duration::from_secs(2 * 60),
    Duration::from_secs(5 * 60),
    Duration::from_secs(10 * 60),
];
/// **H482:** po prerušení teplom sa pokračuje, až keď je teplota aspoň toľko pod prahom (hysteréza – inak sa
/// krabička na hrane prahu prebúdzala sťahovať každú minútu a hneď sa znova prerušila).
pub const HYSTEREZA_PO_PRERUSENI_C: f64 = 3.0;
/// **H356:** brána tepla pre sťahovanie a zápis – začiatok brzdenia strážcu (S905X3 v režime používateľa 82 − 4 =
/// 78 °C; H353 dal používateľovi cieľ 65 °C, takže predošlá pevná hranica 65 °C by aktualizáciu mohla odkladať
/// navždy). Berie sa z profilu strážcu, nie konštantou.
pub fn prah_stahovania(p: Profil) -> f64 {
    p.strop - BRZDENIE_POD_STROPOM
}
/// **H356:** po toľkých dňoch odkladov teplom ([`Dni`]: 1 = prvý odklad, 2 = o 24 h behu alebo v ďalší deň/štart) sa
/// sťahuje pri vypnutom obraze vždy, len pod stropom profilu.
pub const TEPLO_DNI: u32 = 2;
/// **H356:** zápis na kľúč kedykoľvek mimo filmu po toľkých dňoch čakania na okno (1. deň = 1). **H470:** 2 – na druhý
/// deň (alebo pri ďalšom štarte) čakania, nie až po 3 dňoch („aby sa chyba opravila čím skôr“).
pub const OKNO_DNI: u32 = 2;
/// **H356:** núdzová cesta bez overenia certifikátu po toľkých dňoch zlyhaného overenia po sebe.
pub const TLS_DNI: u32 = 3;
/// **H356:** zápis na kľúč najskôr toľko po vypnutí obrazu (človek už odišiel, krabička sa nevypína spolu s TV).
pub const OBRAZ_VYPNUTY_PRED_ZAPISOM: Duration = Duration::from_secs(10 * 60);
/// **H356:** jeden „deň“ počítadla [`Dni`] pri nepretržitom behu.
const DEN: Duration = Duration::from_secs(24 * 3600);
/// Bez klávesu aspoň toľko pred reštartom do novej verzie.
const NECINNOST_PRED_RESTARTOM: Duration = Duration::from_secs(10 * 60);
/// Noc, keď smie prísť reštart aj pri zapnutom obraze (miestny čas, hodiny od – do).
const NOC: std::ops::Range<i64> = 3 * 3600..5 * 3600;
/// Najväčší súbor balíka (ochrana pamäte – celý balík má strop `NAJVIAC_BALIK_B`).
const NAJVIAC_SUBOR_B: usize = 96 << 20;

/// Stav krabičky z hlavnej slučky (posledný krok).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // hlási ho hlavná slučka s Domovom (64-bit)
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stav {
    /// film v Domove, film skúšky alebo hybrid
    pub film: bool,
    /// televízor v pohotovosti (CEC) alebo obraz vypnutý pre nečinnosť
    pub obraz_vypnuty: bool,
    /// od posledného klávesu
    pub necinnost: Duration,
    /// miestny čas v sekundách (len s časom zo siete)
    pub miestne_s: Option<i64>,
    /// teplota procesora °C
    pub teplota: Option<f64>,
}

static STAV: Mutex<Option<Stav>> = Mutex::new(None);
/// **H356:** od kedy je obraz vypnutý (pre okno zápisu – [`OBRAZ_VYPNUTY_PRED_ZAPISOM`]).
static OBRAZ_VYPNUTY_OD: Mutex<Option<Instant>> = Mutex::new(None);

/// Hlavná slučka hlási stav krabičky (každý krok). V obraze u používateľa podľa neho stráži reštart do pripravenej
/// verzie; krabičky vlastníka (so zberačom) sa to netýka.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn stav(s: Stav) {
    // H470: vypnutý obraz pre tichý reštart (oba režimy – aj krabičky vlastníka so zberačom)
    crate::tichy_start::hlas_obraz(s.obraz_vypnuty);
    if !crate::aktualizacia::bez_zberaca() {
        return;
    }
    *crate::posledna_sanca::zamkni(&STAV) = Some(s);
    {
        let mut od = crate::posledna_sanca::zamkni(&OBRAZ_VYPNUTY_OD);
        *od = if s.obraz_vypnuty { Some(od.unwrap_or_else(Instant::now)) } else { None };
    }
    crate::aktualizacia::smie_restart_bez_zberaca(smie_restart(&s));
}

fn posledny_stav() -> Option<Stav> {
    *crate::posledna_sanca::zamkni(&STAV)
}

/// Ako dlho je obraz vypnutý (0 – zapnutý alebo nehlásený).
fn obraz_vypnuty_dlho() -> Duration {
    crate::posledna_sanca::zamkni(&OBRAZ_VYPNUTY_OD).map_or(Duration::ZERO, |t| t.elapsed())
}

/// Miestny čas v sekundách (Unix + posun pásma) – len keď hodiny už majú čas zo siete (nie skôr ako čas zostavenia
/// a [`crate::nocny_pokus::NAJSKORSI_CAS_S`]); pre noc 3–5 h. (Do H453 v hlavnej slučke `linux::spusti`.)
pub fn miestny_cas() -> Option<i64> {
    let unix =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    (unix >= (crate::aktualizacia::cas() as i64).max(crate::nocny_pokus::NAJSKORSI_CAS_S))
        .then(|| unix + orchidea_lokalizacia::kalendar::posun_miestneho_casu(unix))
}

/// Nepozerá sa – smie prísť reštart do pripravenej verzie: nikdy počas filmu, nikdy do 10 min od klávesu; televízor
/// v pohotovosti (vypnutý obraz) alebo noc 3–5 h.
pub fn smie_restart(s: &Stav) -> bool {
    !s.film
        && s.necinnost >= NECINNOST_PRED_RESTARTOM
        && (s.obraz_vypnuty || s.miestne_s.is_some_and(|m| NOC.contains(&m.rem_euclid(86_400))))
}

/// Smie sa práve sťahovať? Hlavná slučka už stav hlásila, nebeží film a teplota je pod [`prah_stahovania`]
/// profilu `p`. **H356:** po [`TEPLO_DNI`] dňoch odkladov teplom (`teplo_dni`) aj nad prahom, keď je obraz vypnutý
/// a teplota je pod stropom profilu (sťahovanie je ľahká práca – sieť a BLAKE3).
pub fn smie_stahovat(s: Option<Stav>, p: Profil, teplo_dni: u32) -> bool {
    s.is_some_and(|s| {
        !s.film
            && s.teplota.is_none_or(|t| {
                t < prah_stahovania(p) || (teplo_dni >= TEPLO_DNI && s.obraz_vypnuty && t < p.strop)
            })
    })
}

/// **H482:** smie sa sťahovať po `prerusenia` prerušeniach teplom po sebe? Ako [`smie_stahovat`], ale po prerušení
/// teplom až [`HYSTEREZA_PO_PRERUSENI_C`] pod prahom (aj pod stropom pri dňoch odkladu).
pub fn smie_stahovat_po_preruseni(s: Option<Stav>, p: Profil, teplo_dni: u32, prerusenia: u32) -> bool {
    if prerusenia == 0 {
        return smie_stahovat(s, p, teplo_dni);
    }
    let h = HYSTEREZA_PO_PRERUSENI_C;
    s.is_some_and(|s| {
        !s.film
            && s.teplota.is_none_or(|t| {
                t < prah_stahovania(p) - h || (teplo_dni >= TEPLO_DNI && s.obraz_vypnuty && t < p.strop - h)
            })
    })
}

/// **H482:** odstup ďalšieho pokusu po `prerusenia` prerušeniach teplom po sebe (0 = prerušil film – 1 min).
pub fn odstup_po_preruseni(prerusenia: u32) -> Duration {
    match prerusenia {
        0 => PO_PRERUSENI,
        n => PO_PRERUSENI_TEPLOM[(n as usize - 1).min(PO_PRERUSENI_TEPLOM.len() - 1)],
    }
}

/// **H482 (audit Fable):** súbory vydania stiahnuté pri prerušenom alebo chybnom pokuse – ďalší pokus ich nesťahuje
/// znova. Drží sa v pamäti RAM, platí len pre ten istý stav kanála (bajt po bajte – iný stav = nová verzia, všetko
/// preč) a každý súbor sa pred vrátením overí odtlačkom BLAKE3 z času uloženia (poškodený sa stiahne znova; obsah
/// voči podpísanému stavu overí aj tak `kanal::stiahni_subory`).
#[derive(Debug, Default)]
pub struct ZachovaneSubory {
    stav: Option<Vec<u8>>,
    subory: Vec<(String, [u8; 32], Vec<u8>)>,
}

impl ZachovaneSubory {
    /// Zahodiť všetko (verzia je stiahnutá celá alebo kolo skončilo inak než prerušením či chybou).
    pub fn zahod(&mut self) {
        self.stav = None;
        self.subory = Vec::new();
    }

    /// Koľko bajtov sa drží.
    pub fn bajtov(&self) -> usize {
        self.subory.iter().map(|(_, _, d)| d.len()).sum()
    }
}

/// **H482:** zdroj, ktorý súbory vydania drží v [`ZachovaneSubory`] medzi pokusmi (stav a podpis vždy zo siete).
pub struct Zachovavac<'a> {
    vnutorny: &'a mut dyn Zdroj,
    z: &'a mut ZachovaneSubory,
    /// koľko súborov sa vzalo zo zachovaných (do denníka)
    pub z_pamate: usize,
}

impl<'a> Zachovavac<'a> {
    pub fn novy(vnutorny: &'a mut dyn Zdroj, z: &'a mut ZachovaneSubory) -> Zachovavac<'a> {
        Zachovavac { vnutorny, z, z_pamate: 0 }
    }
}

impl Zdroj for Zachovavac<'_> {
    fn ziskaj(&mut self, subor: &str, najviac: usize) -> Result<Option<Vec<u8>>, String> {
        if subor == kanal::STAV {
            let r = self.vnutorny.ziskaj(subor, najviac);
            if let Ok(Some(d)) = &r
                && self.z.stav.as_ref() != Some(d)
            {
                self.z.subory = Vec::new();
                self.z.stav = Some(d.clone());
            }
            return r;
        }
        if subor == kanal::PODPIS {
            return self.vnutorny.ziskaj(subor, najviac);
        }
        if let Some(i) = self.z.subory.iter().position(|(m, _, _)| m == subor) {
            let (_, odtlacok, d) = &self.z.subory[i];
            if d.len() <= najviac && sklenik_korene::aktualizacia::odtlacok(d) == *odtlacok {
                self.z_pamate += 1;
                return Ok(Some(d.clone()));
            }
            self.z.subory.remove(i);
        }
        let r = self.vnutorny.ziskaj(subor, najviac);
        if let Ok(Some(d)) = &r
            && self.z.stav.is_some()
        {
            self.z.subory.push((subor.to_string(), sklenik_korene::aktualizacia::odtlacok(d), d.clone()));
        }
        r
    }
}

/// **H482:** zachované súbory vlákna kanála (jedno vlákno – zámok len pre `static`).
static ZACHOVANE: Mutex<ZachovaneSubory> = Mutex::new(ZachovaneSubory { stav: None, subory: Vec::new() });

/// **H356:** je krabička nad prahom tepla (a inak by sťahovala)? – deň odkladu teplom.
pub fn odklad_teplom(s: Option<Stav>, p: Profil) -> bool {
    s.is_some_and(|s| !s.film && s.teplota.is_some_and(|t| t >= prah_stahovania(p)))
}

/// **H356 – okno zápisu na kľúč:** priečinok `aktualizacia/` je na 1., zavádzacom oddiele kľúča; výpadok prúdu pri
/// zápise je riziko. Zapisuje sa len mimo filmu a len: [`OBRAZ_VYPNUTY_PRED_ZAPISOM`] (10 min) po vypnutí obrazu,
/// v noci 3–5 h (čas zo siete), alebo po [`OKNO_DNI`] dňoch čakania (`okno_dni`) kedykoľvek.
pub fn okno_zapisu(s: &Stav, obraz_vypnuty: Duration, okno_dni: u32) -> bool {
    !s.film
        && ((s.obraz_vypnuty && obraz_vypnuty >= OBRAZ_VYPNUTY_PRED_ZAPISOM)
            || s.miestne_s.is_some_and(|m| NOC.contains(&m.rem_euclid(86_400)))
            || okno_dni >= OKNO_DNI)
}

/// **H356:** počítadlo dní, počas ktorých jav trvá (odklad teplom, čakanie na okno, zlyhané overenie certifikátu).
/// Deň pribudne pri prvom výskyte po štarte a potom každých 24 h nepretržitého výskytu – krabička rodiny býva
/// vypínaná, preto sa počet ukladá na kľúč ([`Pamat`]) a nový štart je nový deň.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Dni {
    pub pocet: u32,
    naposledy: Option<Instant>,
}

impl Dni {
    pub fn z(pocet: u32) -> Dni {
        Dni { pocet, naposledy: None }
    }

    /// Jav trvá v čase `teraz`. Vráti `true`, keď pribudol deň (treba uložiť).
    pub fn zaznamenaj(&mut self, teraz: Instant) -> bool {
        if self.naposledy.is_some_and(|t| teraz.saturating_duration_since(t) < DEN) {
            return false;
        }
        self.naposledy = Some(teraz);
        self.pocet = self.pocet.saturating_add(1);
        true
    }

    /// Jav skončil. Vráti `true`, keď sa počet zmenil (treba uložiť).
    pub fn zrus(&mut self) -> bool {
        self.naposledy = None;
        std::mem::take(&mut self.pocet) != 0
    }
}

/// **H356:** počty dní klienta – súbor `aktualizacia/kanal.txt` na spúšťacom kľúči (prežije vypnutie).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pamat {
    pub teplo: u32,
    pub okno: u32,
    pub tls: u32,
}

impl Pamat {
    pub fn z_textu(t: &str) -> Pamat {
        let mut p = Pamat::default();
        for r in t.lines() {
            let cislo = |h: &str| h.trim().parse::<u32>().unwrap_or(0).min(1000);
            match r.split_once('=') {
                Some(("teplo", h)) => p.teplo = cislo(h),
                Some(("okno", h)) => p.okno = cislo(h),
                Some(("tls", h)) => p.tls = cislo(h),
                _ => {}
            }
        }
        p
    }

    pub fn do_textu(&self) -> String {
        format!(
            "# ORCHIDEA – kanál aktualizácií obrazu u používateľa (H356): dni odkladu. Zmazanie = od nuly.\n\
             teplo={}\nokno={}\ntls={}\n",
            self.teplo, self.okno, self.tls
        )
    }
}

/// Odkiaľ sa berú súbory vydania – GitHub ([`GitHub`]) alebo skúšobný zdroj v testoch (bez siete).
pub trait Zdroj {
    /// Súbor vydania (meno súboru, najviac bajtov): `Ok(None)` = nie je (404).
    fn ziskaj(&mut self, subor: &str, najviac: usize) -> Result<Option<Vec<u8>>, String>;
}

/// **H360:** zdroj, ktorý si zapamätá stiahnutý stav kanála a jeho podpis – po kole sa z nich vezmú podpísané
/// nastavenia na diaľku ([`crate::hlasenia_von::nastavenia_z_kanala`]), aj keď stav nenesie novú verziu.
pub struct Zachytavac<'a> {
    vnutorny: &'a mut dyn Zdroj,
    pub stav: Option<Vec<u8>>,
    pub podpis: Option<String>,
}

impl<'a> Zachytavac<'a> {
    pub fn novy(vnutorny: &'a mut dyn Zdroj) -> Zachytavac<'a> {
        Zachytavac { vnutorny, stav: None, podpis: None }
    }
}

impl Zdroj for Zachytavac<'_> {
    fn ziskaj(&mut self, subor: &str, najviac: usize) -> Result<Option<Vec<u8>>, String> {
        let r = self.vnutorny.ziskaj(subor, najviac);
        if let Ok(Some(d)) = &r {
            if subor == kanal::STAV {
                self.stav = Some(d.clone());
            } else if subor == kanal::PODPIS {
                self.podpis = Some(String::from_utf8_lossy(d).into_owned());
            }
        }
        r
    }
}

/// Výsledok jednej kontroly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vysledok {
    /// Vydanie zatiaľ nie je (404) – nič.
    NieJe,
    /// Nič nové (rovnaká alebo staršia verzia…).
    Nic(String),
    /// Podpis chýba alebo nesedí, stav alebo súbor nesedí – nič sa neinštaluje.
    Odmietnute(String),
    /// Verzia stiahnutá, overená a na karte – reštart, keď sa nepozerá.
    Pripravena(String),
    /// Verzia tu predtým zlyhala – nikdy znova.
    Zlyhala(String),
    /// Chyba siete alebo karty – skúsi sa o hodinu.
    Chyba(String),
    /// Prerušené (film, teplo) – skúsi sa o chvíľu.
    Prerusene,
    /// **H356:** novšia verzia je, ale nie je okno zápisu na kľúč ([`okno_zapisu`]) – nič sa nestiahlo. (H470: KLÍČ
    /// už nečaká – sťahuje do pamäte; [`kolo`] ho vráti len s `okno` = nie.)
    CakaNaOkno(String),
    /// **H470:** verzia stiahnutá a overená, drží sa v pamäti – na kľúč pri prvej bezpečnej chvíli ([`hned`]).
    Stiahnuta(String),
}

/// Sťahovanie overenej verzie (volá ho cesta R264 až po kontrole, že verzia tu nezlyhala).
pub type Stiahni<'a> = dyn FnMut() -> Result<Stiahnuty, String> + 'a;
/// Príprava verzie na karte: (verzia, sťahovanie) → `Ok(true)` pripravená, `Ok(false)` predtým zlyhala.
pub type Priprav<'a> = dyn FnMut(&str, &mut Stiahni<'_>) -> Result<bool, String> + 'a;

/// Jedna kontrola kanála (čistá logika): stav a podpis zo `zdroj`, posudok, súbory a ich BLAKE3, potom `priprav`
/// (verzia, sťahovanie) – v KLÍČI [`crate::aktualizacia::priprav_z_kanala`]. `krabicka` – procesor, bežiaca verzia,
/// najvyšší prijatý čas a verzie, ktoré tu už zlyhali; `prijate` dostane časy z overeného stavu ešte pred sťahovaním
/// ([`navrat`]); `pokracuj` sa pýta pred každým súborom; **H356:** `okno` – smie sa teraz zapisovať na kľúč (pýta sa až
/// keď je novšia verzia; inak [`Vysledok::CakaNaOkno`] a nič sa nesťahuje).
pub fn kolo(
    zdroj: &mut dyn Zdroj,
    kluce: &Kluce<'_>,
    krabicka: &Krabicka<'_>,
    prijate: &mut dyn FnMut(Najvyssie),
    pokracuj: &mut dyn FnMut() -> bool,
    okno: &mut dyn FnMut() -> bool,
    priprav: &mut Priprav<'_>,
) -> Vysledok {
    let stav = match zdroj.ziskaj(kanal::STAV, kanal::NAJVIAC_STAV_B) {
        Ok(Some(s)) => s,
        Ok(None) => return Vysledok::NieJe,
        Err(e) => return Vysledok::Chyba(format!("{}: {e}", kanal::STAV)),
    };
    let podpis = match zdroj.ziskaj(kanal::PODPIS, kanal::NAJVIAC_STAV_B) {
        Ok(p) => p.map(|p| String::from_utf8_lossy(&p).into_owned()),
        Err(e) => return Vysledok::Chyba(format!("{}: {e}", kanal::PODPIS)),
    };
    let posudok = kanal::posud_s(&stav, podpis.as_deref(), kluce, krabicka);
    if !matches!(posudok, Posudok::Odmietnuty(_)) {
        // podpis platí – najvyššie prijaté časy hneď (nie až po stiahnutí: výpadok prúdu by ich stratil)
        prijate(Najvyssie::zo_stavu(&String::from_utf8_lossy(&stav), krabicka.arch));
    }
    let (b, nove_kluce) = match posudok {
        Posudok::Novsia(b) => (b, None),
        Posudok::ZmenaKlucov(b, n) => (b, Some(n)), // H506
        Posudok::Nic(r) => return Vysledok::Nic(r),
        Posudok::Odmietnuty(r) => return Vysledok::Odmietnute(r),
    };
    if !pokracuj() {
        return Vysledok::Prerusene;
    }
    if !okno() {
        return Vysledok::CakaNaOkno(b.verzia);
    }
    let mut chyba_suboru: Option<Vysledok> = None;
    let r = priprav(&b.verzia, &mut || {
        let mut ziskaj = |m: &str, n: usize| match zdroj.ziskaj(m, n.min(NAJVIAC_SUBOR_B)) {
            Ok(Some(d)) => Ok(d),
            Ok(None) => Err(format!("{m}: vo vydaní chýba (404)")),
            // súbor väčší, ako hovorí podpísaný stav (napr. súbor inej verzie): nesedí so stavom ako menší súbor –
            // nie chyba siete (tá by sa skúšala znova každú hodinu a zakaždým by sťahovala celý súbor)
            Err(e) if e.starts_with(VACSI_AKO_SMIE) => {
                Err(format!("{m}: veľkosť nesedí so stavom kanála – {e}"))
            }
            Err(e) => {
                chyba_suboru = Some(Vysledok::Chyba(format!("{m}: {e}")));
                Err(format!("{m}: {e}"))
            }
        };
        let st = kanal::stiahni_subory(&b, &mut ziskaj, &mut *pokracuj)?;
        nove_kluce.as_ref().map_or(Ok(()), |n| kanal::over_nove_kluce(&st, n))?;
        Ok(st)
    });
    match r {
        Ok(true) => Vysledok::Pripravena(b.verzia),
        Ok(false) => Vysledok::Zlyhala(b.verzia),
        Err(_) if chyba_suboru.is_some() => chyba_suboru.unwrap_or(Vysledok::Prerusene),
        Err(e) if e.starts_with("prerušené") => Vysledok::Prerusene,
        // chýbajúci súbor, nesediaci BLAKE3 alebo veľkosť, nepovolený obsah balíka – nič sa nenainštalovalo
        Err(e)
            if e.contains("BLAKE3")
                || e.contains("(404)")
                || e.contains("veľkosť")
                || e.contains("balík") =>
        {
            Vysledok::Odmietnute(format!("verzia {}: {e}; nič sa neinštaluje", b.verzia))
        }
        Err(e) => Vysledok::Chyba(format!("verzia {}: {e}", b.verzia)),
    }
}

/// **H356 – núdzové „overenie“ servera bez autorít a bez času:** certifikát servera sa len rozoberie a jeho kľúčom
/// sa overia podpisy výmeny TLS (spojenie je šifrované), ale reťaz k autorite, platnosť ani meno sa neoverujú.
/// Použije sa len v núdzi ([`TLS_DNI`] dni zlyhaného overenia po sebe – zlé hodiny, staré koreňové autority);
/// obsah chráni podpis ECDSA stavu kanála a BLAKE3 každého súboru, staršiu verziu nepustí čas zostavenia.
pub struct BezAutority {
    podpisy: orchidea_siet::x509::Overenie,
}

impl BezAutority {
    pub fn nove() -> BezAutority {
        BezAutority { podpisy: orchidea_siet::x509::Overenie::nove(&[], 0).0 }
    }
}

impl orchidea_siet::tls::Overovac for BezAutority {
    fn over_retaz(&self, retaz: &[Vec<u8>], _meno: &str) -> Result<orchidea_siet::tls::VerejnyKluc, String> {
        let list = retaz.first().ok_or("prázdna reťaz")?;
        orchidea_siet::x509::Certifikat::precitaj(list)
            .map(|c| c.kluc)
            .map_err(|e| format!("certifikát servera: {e}"))
    }

    fn over_podpis(
        &self,
        kluc: &orchidea_siet::tls::VerejnyKluc,
        schema: u16,
        sprava: &[u8],
        podpis: &[u8],
    ) -> Result<(), String> {
        self.podpisy.over_podpis(kluc, schema, sprava, podpis)
    }

    fn over_podpis_tls12(
        &self,
        kluc: &orchidea_siet::tls::VerejnyKluc,
        schema: u16,
        sprava: &[u8],
        podpis: &[u8],
    ) -> Result<(), String> {
        self.podpisy.over_podpis_tls12(kluc, schema, sprava, podpis)
    }
}

/// GitHub cez vlastné HTTPS KLÍČa (overenie autorít Mozilla s časom systému); len GET, bez polí navyše.
/// **H356:** `znacka` – kanál ([`kanal::znacka`]); `nudza` – bez overenia certifikátu ([`BezAutority`]);
/// po požiadavke `tls_chyba` (overenie certifikátu zlyhalo) a `odpoved` (server odpovedal – overenie prešlo).
pub struct GitHub {
    pub znacka: &'static str,
    pub nudza: bool,
    pub tls_chyba: Option<String>,
    pub odpoved: bool,
}

impl GitHub {
    pub fn novy(znacka: &'static str, nudza: bool) -> GitHub {
        GitHub { znacka, nudza, tls_chyba: None, odpoved: false }
    }
}

/// **H356:** je chyba HTTP zlyhaným overením certifikátu servera (nie výpadkom siete)?
pub fn je_chyba_certifikatu(e: &orchidea_siet::http::Chyba) -> bool {
    matches!(e, orchidea_siet::http::Chyba::Tls(orchidea_siet::tls::Chyba::Overenie(_)))
}

impl Zdroj for GitHub {
    fn ziskaj(&mut self, subor: &str, najviac: usize) -> Result<Option<Vec<u8>>, String> {
        use orchidea_siet::http;
        let teraz = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let (mozilla, _) = orchidea_siet::x509::Overenie::mozilla(teraz);
        let nudzove = BezAutority::nove();
        let overenie: &dyn orchidea_siet::tls::Overovac = if self.nudza { &nudzove } else { &mozilla };
        let mut preloz = |meno: &str| http::preloz_systemom(meno).map_err(http::Chyba::Spojenie);
        ziskaj_s_opakovanim(
            &kanal::adresa_v(self.znacka, subor),
            najviac,
            overenie,
            &mut preloz,
            &mut self.tls_chyba,
            &mut self.odpoved,
            &PRESTAVKY_POKUSOV,
        )
    }
}

/// **Prestávky pred ďalším pokusom o ten istý súbor vydania pri chybe siete** (spolu teda najviac 3 pokusy). Jedno
/// kolo je 2 + počet súborov balíka požiadaviek (balík 21. 12. 2026: 18) a každá ide cez dve spojenia – github.com
/// a úložisko. Bez opakovania by jediný výpadok (spojenie, čas vypršal, useknuté telo, odpoveď 5xx) zahodil celé kolo:
/// ďalšie je až o hodinu a sťahuje všetko odznova – na slabšej linke by sa verzia nemusela stiahnuť nikdy.
pub const PRESTAVKY_POKUSOV: [Duration; 2] = [Duration::from_secs(3), Duration::from_secs(10)];

/// [`ziskaj_z_adresy`] s opakovaním pri chybe siete: po chybe sa po prestávke `prestavky[i]` skúsi znova, spolu
/// najviac `prestavky.len() + 1`-krát. Každý pokus sa pýta od začiatku (github.com dá novú podpísanú adresu
/// úložiska). **Neopakuje sa** zlyhané overenie certifikátu (rieši ho núdzová cesta H356), 404 ani príliš veľký súbor
/// ([`VACSI_AKO_SMIE`]) – to nie sú chyby siete.
pub fn ziskaj_s_opakovanim(
    adresa: &str,
    najviac: usize,
    overenie: &dyn orchidea_siet::tls::Overovac,
    preloz: &mut Preloz<'_>,
    tls_chyba: &mut Option<String>,
    odpoved: &mut bool,
    prestavky: &[Duration],
) -> Result<Option<Vec<u8>>, String> {
    let mut pokus = 0;
    loop {
        match ziskaj_z_adresy(adresa, najviac, overenie, preloz, tls_chyba, odpoved) {
            Err(e) if pokus < prestavky.len() && tls_chyba.is_none() && !e.starts_with(VACSI_AKO_SMIE) => {
                std::thread::sleep(prestavky[pokus]);
                pokus += 1;
            }
            r => return r,
        }
    }
}

/// Text chyby zdroja, keď je súbor vydania **väčší, ako smie byť** (`najviac` – pri súbore balíka presne veľkosť
/// z podpísaného stavu). Nie je to chyba siete: súbor nesedí so stavom kanála rovnako ako menší súbor – [`kolo`] ho
/// odmietne ([`Vysledok::Odmietnute`]) a neskúša ho znova každú hodinu.
pub const VACSI_AKO_SMIE: &str = "súbor je väčší, ako smie byť";

/// Preklad mena hostiteľa pre [`ziskaj_z_adresy`] (v KLÍČI prekladač systému, v skúškach miestny server).
pub type Preloz<'a> = dyn FnMut(&str) -> Result<Vec<std::net::IpAddr>, orchidea_siet::http::Chyba> + 'a;

/// **Jeden súbor vydania z adresy `adresa`** – celá sieťová cesta kanála (kontrola 25. 12. 2026): vlastné HTTP(S),
/// len GET, bez polí navyše. GitHub na `…/releases/download/<značka>/<súbor>` odpovie **302** s adresou úložiska na
/// **inom hostiteľovi** (`release-assets.githubusercontent.com` alebo `objects.githubusercontent.com`, iný certifikát,
/// podpísané parametre s krátkou platnosťou – preto sa adresa pýta pri každom súbore znova) a úložisko **200**
/// s `Content-Length`; chýbajúci súbor aj chýbajúce vydanie sú **404** (`Ok(None)`). Najviac 3 presmerovania,
/// spojenie do 15 s, nečinnosť najviac 30 s (celkový čas sťahovania sa neobmedzuje – pomalá linka smie).
///
/// `tls_chyba` – overenie certifikátu zlyhalo (núdzová cesta H356); `odpoved` – server odpovedal. Súbor väčší ako
/// `najviac` je chyba [`VACSI_AKO_SMIE`]: pri známej dĺžke (`Content-Length`) sa z tela nesťahuje nič.
///
/// Spoločné pre [`GitHub`] a skúšky proti miestnemu serveru – tie volajú presne túto funkciu, len s inou adresou.
pub fn ziskaj_z_adresy(
    adresa: &str,
    najviac: usize,
    overenie: &dyn orchidea_siet::tls::Overovac,
    preloz: &mut Preloz<'_>,
    tls_chyba: &mut Option<String>,
    odpoved: &mut bool,
) -> Result<Option<Vec<u8>>, String> {
    use orchidea_siet::http;
    use std::io::Read;
    let nastavenie = http::Nastavenie {
        cakanie: Duration::from_secs(15),
        necinnost: Duration::from_secs(30),
        presmerovani: 3,
        overenie: Some(overenie),
    };
    let mut odp = http::stiahni_s(adresa, &[], preloz, nastavenie).map_err(|e| {
        if je_chyba_certifikatu(&e) {
            *tls_chyba = Some(e.to_string());
        }
        e.to_string()
    })?;
    *odpoved = true;
    match odp.hlavicka.stav {
        200 => {
            if let http::Ramec::Dlzka(n) = odp.telo.ramec()
                && n > najviac as u64
            {
                return Err(format!("{VACSI_AKO_SMIE} ({n} B, najviac {najviac} B)"));
            }
            // telo bez dĺžky (kúsky, do konca spojenia): číta sa najviac o bajt viac, ako smie byť
            let mut d = Vec::new();
            (&mut odp.telo).take(najviac as u64 + 1).read_to_end(&mut d).map_err(|e| format!("telo: {e}"))?;
            if d.len() > najviac {
                return Err(format!("{VACSI_AKO_SMIE} (viac ako {najviac} B)"));
            }
            Ok(Some(d))
        }
        404 => Ok(None),
        s => Err(format!("GitHub odpovedal {s}")),
    }
}

/// Riadok denníka, keď program nemá verejné kľúče kanála ([`kanal::VEREJNY_KLUC`]).
const BEZ_KLUCOV: &str = "aktualizácie (H500): kanál je VYPNUTÝ – tento program ešte nemá verejné kľúče vydavateľa \
     (ECDSA P-384 a SLH-DSA); nič sa nesťahuje ani neinštaluje, kým ich nedostane novšia zostava";

/// Spustí klienta kanála (vlákno s nízkou prioritou) – KLÍČ v obraze u používateľa s `aktualizacie_pouzivatel` ≠ nie.
/// **H356:** `skuska` – `kanal_pouzivatel=skuska` (vydanie [`kanal::ZNACKA_SKUSKA`]). **H500:** bez verejných kľúčov
/// v programe sa nespustí nič – ani vlákno, ani sieť.
pub fn spusti(skuska: bool) {
    if !kanal::VEREJNY_KLUC.nastavene() {
        hlas(BEZ_KLUCOV);
        return;
    }
    // H503: odtlačok sa porovná s VEREJNE-KLUCE.TXT vlastníka
    hlas(&format!("aktualizácie (H503): {}", kanal::popis_klucov(kanal::VEREJNY_KLUC)));
    if kanal::ZALOZNY_KLUC.nastavene() {
        hlas(&format!("aktualizácie (H506): záložná sada – {}", kanal::popis_klucov(kanal::ZALOZNY_KLUC)));
    }
    rucna::zapni_kanal();
    let r = std::thread::Builder::new().name("kanal-pouzivatel".into()).spawn(move || {
        let _ = crate::sys::nizka_priorita();
        let model = std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
        let profil = Profil::pre_model_v_rezime(model.trim_end_matches('\0'), true);
        let znacka = kanal::znacka(skuska);
        hlas(&format!(
            "aktualizácie (H350, H356, H470): obraz u používateľa – podpísaný kanál {znacka} (GitHub, len GET), \
             prvá kontrola hneď po čase zo siete, potom raz za 24 h; sťahovanie hneď do pamäte pod {:.0} °C (strop \
             {:.0} °C), zápis na kľúč 10 min po vypnutí obrazu, v noci 3–5 h, pri Reštartovať, tlačidlom \
             Nainštalovať teraz alebo na druhý deň čakania; reštart len keď sa nepozerá (pri vypnutom obraze tichý)",
            prah_stahovania(profil),
            profil.strop
        ));
        // H470: prvá kontrola hneď, ako je čas zo siete (nanajvýš o 10 min); H453: „Skontrolovať teraz“ zobudí skôr
        hned::cakaj_na_prvu_kontrolu();
        let p = crate::aktualizacia::citaj_subor_kanala().map(|t| Pamat::z_textu(&t)).unwrap_or_default();
        let (mut teplo, mut okno, mut tls) = (Dni::z(p.teplo), Dni::z(p.okno), Dni::z(p.tls));
        let uloz = |teplo: &Dni, okno: &Dni, tls: &Dni| {
            let p = Pamat { teplo: teplo.pocet, okno: okno.pocet, tls: tls.pocet };
            if let Err(e) = crate::aktualizacia::zapis_subor_kanala(&p.do_textu()) {
                hlas(&format!("aktualizácie (H356): dni odkladu sa nedajú uložiť ({e})"));
            }
        };
        let mut dalsia = Instant::now();
        let mut odmietnute: Vec<String> = Vec::new();
        // H482: prerušenia teplom po sebe (hysteréza a rastúci odstup)
        let mut prerusenia_teplom: u32 = 0;
        // H500: najvyššie prijaté časy (2. oddiel)
        let mut zaznam = navrat::Zaznam::default();
        loop {
            // čas kontroly, bez filmu, pod prahom tepla; H453: ručná žiadosť (Stav krabičky) – kontrola hneď tými
            // istými bránami. H470: verzia stiahnutá do pamäte sa zapíše na kľúč pri prvej bezpečnej chvíli
            // (`hned::krok` – každé zobudenie vlákna, žiadny časovač navyše); „Nainštalovať teraz“ tiež tu
            loop {
                let teraz = Instant::now();
                let s = posledny_stav();
                hned::krok(s, obraz_vypnuty_dlho(), okno.pocet, smie_stahovat(s, profil, teplo.pocet));
                let rucne = rucna::caka();
                if teraz >= dalsia {
                    let mut zmena = odklad_teplom(s, profil) && teplo.zaznamenaj(teraz);
                    // H470: čakanie verzie v pamäti na okno zápisu (deň čakania – na druhý deň kedykoľvek mimo filmu)
                    if crate::aktualizacia::v_pamati().is_some() {
                        zmena |= okno.zaznamenaj(teraz);
                    }
                    if zmena {
                        uloz(&teplo, &okno, &tls);
                    }
                }
                if teraz >= dalsia || rucne {
                    if smie_stahovat_po_preruseni(s, profil, teplo.pocet, prerusenia_teplom) {
                        if !odklad_teplom(s, profil) && teplo.zrus() {
                            uloz(&teplo, &okno, &tls);
                        }
                        break;
                    }
                    // ručná žiadosť nemôže začať: nad prahom tepla „teplo“, inak (film, stav ešte nie je) prerušená
                    hned::odloz();
                    rucna::odloz(if odklad_teplom(s, profil) { rucna::TEPLO } else { "prerusena" });
                }
                rucna::cakaj(Duration::from_secs(60));
            }
            rucna::zacni();
            zaznam.nacitaj(&mut navrat::z_karty);
            let (teplo_dni, okno_dni) = (teplo.pocet, okno.pocet);
            let mut zachovane = crate::posledna_sanca::zamkni(&ZACHOVANE);
            let mut z_pamate = 0;
            let (v, zmena) = kontrola_s_nudzou(&mut tls, Instant::now(), &mut |nudza| {
                let mut gh = GitHub::novy(znacka, nudza);
                // H482: súbory z prerušeného pokusu sa znova nesťahujú (overené odtlačkom)
                let mut zach = Zachovavac::novy(&mut gh, &mut zachovane);
                // H360: stav a podpis si zapamätá – nastavenia na diaľku platia aj bez novej verzie
                let mut z = Zachytavac::novy(&mut zach);
                let krabicka = Krabicka {
                    arch: crate::aktualizacia::arch(),
                    verzia: crate::aktualizacia::verzia(),
                    cas: crate::aktualizacia::cas(),
                    najvyssi_cas: zaznam.najvyssie.zostavenie,
                    zlyhane: &odmietnute,
                };
                let v = kolo(
                    &mut z,
                    kanal::KLUCE,
                    &krabicka,
                    &mut |n| zaznam.prijmi(n, &mut navrat::na_kartu),
                    &mut || smie_stahovat(posledny_stav(), profil, teplo_dni),
                    // H470: sťahuje sa vždy (do pamäte, keď nie je okno zápisu – `hned::priprav`)
                    &mut || true,
                    &mut |v, stiahni| {
                        let d = hned::dovod_teraz(posledny_stav(), obraz_vypnuty_dlho(), okno_dni);
                        hned::priprav(v, stiahni, d)
                    },
                );
                if let Some(stav) = z.stav.take() {
                    if zaznam.najvyssie.smu_nastavenia(&stav) {
                        crate::hlasenia_von::nastavenia_z_kanala(&stav, z.podpis.as_deref());
                    } else {
                        hlas("aktualizácie (H500): nastavenia v stave kanála sú staršie ako už prijaté – neplatia");
                    }
                }
                z_pamate += zach.z_pamate;
                (v, gh.tls_chyba, gh.odpoved)
            });
            // H482: zachovať len pri prerušení alebo chybe (ďalší pokus pokračuje), inak pamäť uvoľniť
            if !matches!(v, Vysledok::Prerusene | Vysledok::Chyba(_)) {
                zachovane.zahod();
            }
            let zachovane_b = zachovane.bajtov();
            drop(zachovane);
            if z_pamate > 0 || zachovane_b > 0 {
                hlas(&format!(
                    "aktualizácie (H482): súborov zo zachovaných {z_pamate}, zachovaných {} kB",
                    zachovane_b / 1024
                ));
            }
            if zmena {
                uloz(&teplo, &okno, &tls);
            }
            // H470: verzia ostala v pamäti (nie je okno zápisu) → „stiahnutá“; „Nainštalovať teraz“ → reštart
            let v = hned::po_kole(v);
            if !matches!(v, Vysledok::Stiahnuta(_) | Vysledok::Chyba(_) | Vysledok::Prerusene) && okno.zrus() {
                uloz(&teplo, &okno, &tls);
            }
            if !matches!(v, Vysledok::Prerusene) {
                prerusenia_teplom = 0;
            }
            let (riadok, po) = match &v {
                Vysledok::NieJe => {
                    (format!("vydanie {znacka} zatiaľ nie je (404) – nič sa nemení"), KAZDYCH)
                }
                Vysledok::Nic(r) => (format!("nič nové – {r}"), KAZDYCH),
                Vysledok::Odmietnute(r) => (format!("ODMIETNUTÉ – {r}"), KAZDYCH),
                Vysledok::Pripravena(v) => {
                    (format!("verzia {v} pripravená – reštart, keď sa nepozerá (skúška, návrat R264)"), KAZDYCH)
                }
                Vysledok::Stiahnuta(v) => {
                    if okno.zaznamenaj(Instant::now()) {
                        uloz(&teplo, &okno, &tls);
                    }
                    (
                        format!(
                            "verzia {v} stiahnutá a overená v pamäti – na kľúč pri prvej bezpečnej chvíli (10 min \
                             po vypnutí obrazu, noc 3–5 h, Reštartovať, Nainštalovať teraz; deň čakania {} z \
                             {OKNO_DNI})",
                            okno.pocet
                        ),
                        KAZDYCH,
                    )
                }
                Vysledok::Zlyhala(v) => {
                    odmietnute.push(v.clone());
                    (format!("verzia {v} tu predtým zlyhala – nenainštaluje sa"), KAZDYCH)
                }
                Vysledok::Chyba(e) => (format!("{e} – znova o 1 h"), PO_CHYBE_SIETE),
                Vysledok::Prerusene => {
                    // H482: prerušenie teplom – rastúci odstup a hysteréza; filmom – 1 min
                    prerusenia_teplom = if odklad_teplom(posledny_stav(), profil) {
                        prerusenia_teplom.saturating_add(1)
                    } else {
                        0
                    };
                    let po = odstup_po_preruseni(prerusenia_teplom);
                    (
                        format!(
                            "prerušené ({}) – znova o {} min",
                            if prerusenia_teplom > 0 {
                                format!("teplo, {}. raz po sebe", prerusenia_teplom)
                            } else {
                                "film".into()
                            },
                            po.as_secs() / 60
                        ),
                        po,
                    )
                }
                Vysledok::CakaNaOkno(v) => (format!("verzia {v} čaká na okno zápisu na kľúč"), KAZDYCH),
            };
            hlas(&format!("aktualizácie (H350): {riadok}"));
            // H357: výsledok do počítadiel čiernej skrinky (len slovo – nič o obsahu); H453: aj ručnej kontrole
            let slovo = hned::slovo_pre_obrazovku(&v);
            crate::cierna_skrinka::udalost(crate::cierna_skrinka::Udalost::Aktualizacia(slovo_vysledku(&v)));
            rucna::skonci(slovo);
            hned::zverejni();
            dalsia = Instant::now() + po;
        }
    });
    if let Err(e) = r {
        hlas(&format!("aktualizácie (H350): vlákno kanála sa nespustilo ({e})"));
    }
}

/// **H357:** slovo výsledku kontroly (počítadlá čiernej skrinky; H453 aj ručná kontrola na obrazovke).
pub fn slovo_vysledku(v: &Vysledok) -> &'static str {
    match v {
        Vysledok::NieJe => "nie_je",
        Vysledok::Nic(_) => "nic",
        Vysledok::Odmietnute(_) => "odmietnuta",
        Vysledok::Pripravena(_) => "pripravena",
        Vysledok::Zlyhala(_) => "zlyhala",
        Vysledok::Chyba(_) => "chyba_siete",
        Vysledok::Prerusene => "prerusena",
        Vysledok::CakaNaOkno(_) => "caka_na_okno",
        Vysledok::Stiahnuta(_) => "stiahnuta",
    }
}

/// Jedna kontrola: (výsledok, chyba overenia certifikátu, server odpovedal) – podľa toho, či v núdzi.
pub type KoloSNudzou<'a> = dyn FnMut(bool) -> (Vysledok, Option<String>, bool) + 'a;

/// **H356 – núdzová cesta:** kontrola s overením certifikátu (`kolo_s(false)`); keď overenie zlyhá, pribudne deň
/// v `tls` a od [`TLS_DNI`] dní po sebe sa tá istá kontrola hneď zopakuje bez overenia certifikátu
/// (`kolo_s(true)`, riadok [`riadok_nudze`] do denníka). Úspešné overenie (server odpovedal) počítadlo vynuluje –
/// každá ďalšia kontrola skúša najprv bežné overenie. Vráti (výsledok, treba uložiť počítadlo).
pub fn kontrola_s_nudzou(tls: &mut Dni, teraz: Instant, kolo_s: &mut KoloSNudzou<'_>) -> (Vysledok, bool) {
    let (v, chyba, odpoved) = kolo_s(false);
    match chyba {
        Some(e) => {
            let zmena = tls.zaznamenaj(teraz);
            if !pouzi_nudzu(tls.pocet) {
                return (v, zmena);
            }
            hlas(&riadok_nudze(&e, tls.pocet));
            (kolo_s(true).0, zmena)
        }
        None => (v, odpoved && tls.zrus()),
    }
}

/// **H356:** použiť núdzovú cestu bez overenia certifikátu? – po [`TLS_DNI`] dňoch zlyhaného overenia po sebe.
pub fn pouzi_nudzu(tls_dni: u32) -> bool {
    tls_dni >= TLS_DNI
}

/// **H356:** riadok denníka núdzovej cesty: `AKTUALIZACIA_NUDZA tls=<chyba bez medzier> dni=<n> …`.
pub fn riadok_nudze(chyba: &str, dni: u32) -> String {
    let tls: String = chyba.split_whitespace().collect::<Vec<_>>().join("_").chars().take(160).collect();
    format!(
        "AKTUALIZACIA_NUDZA tls={tls} dni={dni} – sťahujem bez overenia certifikátu (obsah chráni dvojitý \
         podpis a BLAKE3, staršiu verziu nepustí čas zostavenia)"
    )
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_kryptografia::dvojpodpis::NAHODA_KLUCOV_B;
    use sklenik_korene::aktualizacia::{self as balik, Balik, Subor};
    use sklenik_korene::kanal::{TajneKluce, VerejneKluce};
    use std::collections::HashMap;

    /// Skúšobné vydanie v pamäti; počíta požiadavky.
    #[derive(Default)]
    struct Vydanie {
        subory: HashMap<String, Vec<u8>>,
        ziadosti: Vec<String>,
        chyba_siete: bool,
    }

    impl Zdroj for Vydanie {
        fn ziskaj(&mut self, subor: &str, najviac: usize) -> Result<Option<Vec<u8>>, String> {
            self.ziadosti.push(subor.to_string());
            if self.chyba_siete {
                return Err("spojenie".into());
            }
            // väčší súbor, ako smie byť: ako skutočný zdroj ([`ziskaj_z_adresy`]) – nie „chýba“
            match self.subory.get(subor) {
                Some(d) if d.len() > najviac => {
                    Err(format!("{VACSI_AKO_SMIE} ({} B, najviac {najviac} B)", d.len()))
                }
                d => Ok(d.cloned()),
            }
        }
    }

    /// Profil X96 v režime používateľa (H353: cieľ 65 °C, strop 82 °C).
    fn x96() -> Profil {
        Profil::pre_model_v_rezime("Amediatech X96 Max Plus", true)
    }

    /// Pár skúšobných kľúčov z daných bajtov; verejné texty ostanú v pamäti do konca behu.
    fn par_z(nahoda: &[u8; NAHODA_KLUCOV_B]) -> (TajneKluce, Kluce<'static>) {
        let t = TajneKluce::z_nahody(nahoda);
        let (p, s) = t.verejne();
        (t, Kluce::len_hlavne(&VerejneKluce { p384: p.leak(), slhdsa: s.leak() }))
    }

    fn par() -> (TajneKluce, Kluce<'static>) {
        par_z(&[7; NAHODA_KLUCOV_B])
    }

    fn podpis(t: &TajneKluce, stav: &[u8]) -> Vec<u8> {
        kanal::podpis(t, stav, &[1; 16]).unwrap().into_bytes()
    }

    /// Krabička ARM64 s bežiacou verziou aaa1111 (čas 1000), bez záznamu o prijatých časoch.
    const KRABICKA: Krabicka<'static> =
        Krabicka { arch: "aarch64", verzia: "aaa1111", cas: 1000, najvyssi_cas: 0, zlyhane: &[] };

    /// Skúška, ktorá sa o prijaté časy nezaujíma.
    fn nic(_: Najvyssie) {}

    /// Podpísané vydanie verzie `verzia` s jedným súborom `init`.
    fn vydanie(verzia: &str, cas: u64, init: &[u8], podpisat: bool) -> Vydanie {
        let (t, _) = par();
        let b = Balik {
            druh: "klic".into(),
            arch: "aarch64".into(),
            verzia: verzia.into(),
            cas,
            subory: vec![Subor {
                cesta: "init".into(),
                velkost: init.len() as u64,
                odtlacok: balik::odtlacok(init),
            }],
        };
        let stav = kanal::stav_z_popisu(&b);
        let mut v = Vydanie::default();
        if podpisat {
            v.subory.insert(kanal::PODPIS.into(), podpis(&t, stav.as_bytes()));
        }
        v.subory.insert(kanal::STAV.into(), stav.into_bytes());
        v.subory.insert("klic-aarch64--init".into(), init.to_vec());
        v
    }

    /// Jedno kolo s bežiacou verziou aaa1111 (čas 1000); `pripravene` zachytí, čo by išlo na kartu.
    fn kolo_s(z: &mut Vydanie, pripravene: &mut Vec<(String, Vec<u8>)>, film: bool) -> Vysledok {
        let (_, kluc) = par();
        kolo(z, &kluc, &KRABICKA, &mut nic, &mut || !film, &mut || true, &mut |v, stiahni| {
            let st = stiahni()?;
            pripravene.push((v.to_string(), st.subory[0].clone()));
            Ok(true)
        })
    }

    #[test]
    fn h350_podpis_dobry_zly_chyba() {
        let mut p = Vec::new();
        // dobrý podpis, novšia verzia → stiahne a odovzdá ceste R264
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        assert_eq!(kolo_s(&mut z, &mut p, false), Vysledok::Pripravena("bbb2222".into()));
        assert_eq!(p, [("bbb2222".to_string(), b"NOVY KLIC".to_vec())]);
        // podpis chýba → nič, súbory sa ani nesťahujú
        p.clear();
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", false);
        assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Odmietnute(e) if e.contains("podpis")));
        assert!(p.is_empty() && !z.ziadosti.iter().any(|s| s.starts_with("klic-")));
        // zlý podpis (stav zmenený po podpise) → nič
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        let stav = String::from_utf8(z.subory[kanal::STAV].clone()).unwrap().replace("cas=2000", "cas=2001");
        z.subory.insert(kanal::STAV.into(), stav.into_bytes());
        assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Odmietnute(e) if e.contains("✗")));
        assert!(p.is_empty() && !z.ziadosti.iter().any(|s| s.starts_with("klic-")));
        // podpis cudzím kľúčom (verejný kľúč kanála v programe) → nič
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        let r = kolo(&mut z, kanal::KLUCE, &KRABICKA, &mut nic, &mut || true, &mut || true, &mut |_, _| {
            panic!("nič sa nepripravuje")
        });
        assert!(matches!(r, Vysledok::Odmietnute(_)));
    }

    /// **H360:** stav len s nastaveniami (bez balíka) – kolo nič nestiahne ani nenainštaluje, zachytávač má stav
    /// a podpis a nastavenia z nich platia; s balíkom a nastaveniami – verzia aj nastavenia.
    #[test]
    fn h360_nastavenia_bez_verzie() {
        let (t, kluc) = par();
        let mut n = kanal::NastaveniaKanala { cas: 1_797_900_000, ..kanal::NastaveniaKanala::default() };
        n.hodnoty.insert("hlasenia_suhrn_dni".into(), "2".into());
        let stav = kanal::stav_s_nastaveniami(None, &n);
        let mut v = Vydanie::default();
        v.subory.insert(kanal::PODPIS.into(), podpis(&t, stav.as_bytes()));
        v.subory.insert(kanal::STAV.into(), stav.clone().into_bytes());
        let mut p = Vec::new();
        let mut z = Zachytavac::novy(&mut v);
        let r = kolo(&mut z, &kluc, &KRABICKA, &mut nic, &mut || true, &mut || true, &mut |_, _| {
            p.push(());
            Ok(true)
        });
        assert!(matches!(&r, Vysledok::Nic(d) if d.contains("len nastavenia")), "{r:?}");
        assert!(p.is_empty(), "nič sa nepripravuje");
        let (st, po) = (z.stav.take().unwrap(), z.podpis.take());
        let nn = kanal::nastavenia_zo_stavu(&st, po.as_deref(), &kluc.hlavne).unwrap().unwrap();
        assert_eq!(nn.hodnoty, n.hodnoty);
        assert_eq!(v.ziadosti, [kanal::STAV, kanal::PODPIS], "len stav a podpis");
        // s balíkom: verzia sa pripraví a nastavenia platia tiež
        let mut v = vydanie("bbb2222", 2000, b"KLIC", false);
        let s2 = kanal::stav_s_nastaveniami(Some(std::str::from_utf8(&v.subory[kanal::STAV]).unwrap()), &n);
        v.subory.insert(kanal::PODPIS.into(), podpis(&t, s2.as_bytes()));
        v.subory.insert(kanal::STAV.into(), s2.into_bytes());
        let mut z = Zachytavac::novy(&mut v);
        let mut pr = Vec::new();
        let r = kolo(&mut z, &kluc, &KRABICKA, &mut nic, &mut || true, &mut || true, &mut |v, st| {
            let s = st()?;
            pr.push((v.to_string(), s.subory[0].clone()));
            Ok(true)
        });
        assert_eq!(r, Vysledok::Pripravena("bbb2222".into()));
        let nn = kanal::nastavenia_zo_stavu(&z.stav.take().unwrap(), z.podpis.as_deref(), &kluc.hlavne).unwrap();
        assert_eq!(nn.unwrap().hodnoty, n.hodnoty);
    }

    #[test]
    fn h350_404_nic() {
        let mut p = Vec::new();
        let mut z = Vydanie::default();
        assert_eq!(kolo_s(&mut z, &mut p, false), Vysledok::NieJe);
        assert_eq!(z.ziadosti, [kanal::STAV], "len jedna malá požiadavka");
        assert!(p.is_empty());
        // chyba siete → skúsi sa o hodinu, nič sa nemení
        let mut z = vydanie("bbb2222", 2000, b"K", true);
        z.chyba_siete = true;
        assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Chyba(_)));
        assert!(p.is_empty());
    }

    #[test]
    fn h350_starsia_alebo_rovnaka_verzia_nic() {
        let mut p = Vec::new();
        for (v, cas) in [("aaa1111", 2000), ("ccc3333", 1000), ("ccc3333", 999)] {
            let mut z = vydanie(v, cas, b"K", true);
            assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Nic(_)), "{v} {cas}");
            assert!(!z.ziadosti.iter().any(|s| s.starts_with("klic-")), "súbory sa nesťahujú");
        }
        assert!(p.is_empty());
        // verzia, ktorá tu zlyhala
        let mut z = vydanie("bbb2222", 2000, b"K", true);
        let (_, kluc) = par();
        let r = kolo(
            &mut z,
            &kluc,
            &Krabicka { zlyhane: &["bbb2222".into()], ..KRABICKA },
            &mut nic,
            &mut || true,
            &mut || true,
            &mut |_, _| panic!("zlyhaná verzia sa nesťahuje"),
        );
        assert!(matches!(r, Vysledok::Nic(_)));
        // cesta R264 povie „predtým zlyhala“ (stav na karte) → Zlyhala
        let mut z = vydanie("bbb2222", 2000, b"K", true);
        let r = kolo(&mut z, &kluc, &KRABICKA, &mut nic, &mut || true, &mut || true, &mut |_, _| Ok(false));
        assert_eq!(r, Vysledok::Zlyhala("bbb2222".into()));
        // plný kľúč pri verzii, ktorej meno obsahuje „404“: chyba karty (o hodinu znova) – odmietnutím je len súbor,
        // ktorý vo vydaní chýba („(404)“)
        let mut z = vydanie("c404abc", 2000, b"K", true);
        let r = kolo(&mut z, &kluc, &KRABICKA, &mut nic, &mut || true, &mut || true, &mut |v, _| {
            Err(format!("verzia {v} sa nezmestí na kartu (treba 35.5 MB, voľných 3.0 MB)"))
        });
        assert!(matches!(&r, Vysledok::Chyba(e) if e.contains("c404abc") && e.contains("nezmestí")), "{r:?}");
    }

    /// **H500:** prijaté časy idú do záznamu hneď po overení podpisu, z neplatného stavu nikdy; krabička bežiaca zo
    /// staršieho programu (čas 1000) starší podpísaný stav odmietne a ten istý alebo novší nainštaluje.
    #[test]
    fn h500_navrat_na_starsi_program() {
        let (t, kluc) = par();
        let mut zaznam = navrat::Zaznam::default();
        let mut zapisy = 0;
        let mut kontrola = |z: &mut Vydanie| {
            let krabicka = Krabicka { najvyssi_cas: zaznam.najvyssie.zostavenie, ..KRABICKA };
            let mut poradie = Vec::new();
            let mut pr = |n: Najvyssie| {
                zaznam.prijmi(n, &mut |_| {
                    zapisy += 1;
                    Ok(())
                });
            };
            let r = kolo(z, &kluc, &krabicka, &mut pr, &mut || true, &mut || true, &mut |v, st| {
                poradie.push(v.to_string());
                st().map(|_| true)
            });
            (r, zaznam.najvyssie, zapisy)
        };
        let cas = |zostavenie, nastavenia| Najvyssie { zostavenie, nastavenia };
        // nepodpísaný stav záznam nezvýši
        let mut z = vydanie("fff9999", 9000, b"K", false);
        assert!(matches!(kontrola(&mut z), (Vysledok::Odmietnute(_), n, 0) if n == cas(0, 0)));
        // verzia ccc3333 (čas 3000) prijatá – aj keď sa jej súbor nestiahol
        let mut z = vydanie("ccc3333", 3000, b"K", true);
        z.subory.remove("klic-aarch64--init");
        assert!(matches!(kontrola(&mut z), (Vysledok::Odmietnute(_), n, 1) if n == cas(3000, 0)));
        // starší podpísaný stav (čas 2000, novší ako program 1000) – odmietnutý, súbory sa nesťahujú
        let mut z = vydanie("bbb2222", 2000, b"K", true);
        let r = kontrola(&mut z);
        assert!(matches!(&r.0, Vysledok::Odmietnute(e) if e.contains("staršia ako už prijatá")), "{r:?}");
        assert_eq!((r.1, r.2), (cas(3000, 0), 1));
        assert_eq!(z.ziadosti, [kanal::STAV, kanal::PODPIS]);
        // tá istá verzia znova (krabička ju stratila) a novšia s nastaveniami
        let mut z = vydanie("ccc3333", 3000, b"K", true);
        assert_eq!(kontrola(&mut z).0, Vysledok::Pripravena("ccc3333".into()));
        let mut z = vydanie("ddd4444", 4000, b"K", false);
        let n = kanal::NastaveniaKanala { cas: 77, ..Default::default() };
        let s = kanal::stav_s_nastaveniami(Some(std::str::from_utf8(&z.subory[kanal::STAV]).unwrap()), &n);
        z.subory.insert(kanal::PODPIS.into(), podpis(&t, s.as_bytes()));
        z.subory.insert(kanal::STAV.into(), s.into_bytes());
        assert_eq!(kontrola(&mut z), (Vysledok::Pripravena("ddd4444".into()), cas(4000, 77), 2));
    }

    /// Kým program nemá verejné kľúče, kanál neprijme nič a denník povie prečo.
    #[test]
    fn h500_bez_klucov_nic() {
        let prazdne = Kluce::len_hlavne(&VerejneKluce { p384: "", slhdsa: "" });
        let mut z = vydanie("bbb2222", 2000, b"K", true);
        let r = kolo(
            &mut z,
            &prazdne,
            &KRABICKA,
            &mut |_| panic!("nič sa neprijme"),
            &mut || true,
            &mut || true,
            &mut |_, _| panic!("nič sa nepripravuje"),
        );
        assert!(matches!(&r, Vysledok::Odmietnute(e) if e.contains("nie sú v programe")), "{r:?}");
        assert!(BEZ_KLUCOV.contains("nemá verejné kľúče"));
    }

    #[test]
    fn h350_zly_blake3_nic() {
        let mut p = Vec::new();
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        z.subory.insert("klic-aarch64--init".into(), b"NOVY KLIc".to_vec());
        assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Odmietnute(e) if e.contains("BLAKE3")));
        assert!(p.is_empty(), "nič sa nezapísalo");
        // súbor vydania chýba
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        z.subory.remove("klic-aarch64--init");
        assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Odmietnute(e) if e.contains("404")));
        assert!(p.is_empty());
        // súbor vydania väčší alebo menší, ako hovorí podpísaný stav (napr. súbor inej verzie) → odmietnuté, nie
        // „chyba siete“ (tá by sa skúšala znova každú hodinu)
        for iny in [&b"NOVY KLIC A NIECO NAVYSE"[..], &b"NOVY"[..]] {
            let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
            z.subory.insert("klic-aarch64--init".into(), iny.to_vec());
            let r = kolo_s(&mut z, &mut p, false);
            assert!(matches!(&r, Vysledok::Odmietnute(e) if e.contains("veľkosť")), "{r:?}");
            assert!(p.is_empty());
        }
        // stav väčší ako 64 kB nie je stav kanála – chyba (nič sa neposudzuje ani nesťahuje)
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        z.subory.insert(kanal::STAV.into(), vec![b'#'; kanal::NAJVIAC_STAV_B + 1]);
        assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Chyba(e) if e.contains(VACSI_AKO_SMIE)));
        assert_eq!(z.ziadosti, [kanal::STAV]);
    }

    /// Nikdy počas filmu: nesťahuje sa, sťahovanie sa preruší a reštart nepríde (ani v noci, ani pri vypnutom obraze).
    #[test]
    fn h350_nikdy_pocas_filmu() {
        let mut p = Vec::new();
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        assert_eq!(kolo_s(&mut z, &mut p, true), Vysledok::Prerusene);
        assert!(p.is_empty() && !z.ziadosti.iter().any(|s| s.starts_with("klic-")));
        let pokoj = Stav {
            film: false,
            obraz_vypnuty: true,
            necinnost: Duration::from_secs(3600),
            miestne_s: Some(4 * 3600),
            teplota: Some(50.0),
        };
        assert!(smie_restart(&pokoj) && smie_stahovat(Some(pokoj), x96(), 0));
        let film = Stav { film: true, ..pokoj };
        assert!(!smie_restart(&film), "film – nikdy reštart");
        assert!(!smie_stahovat(Some(film), x96(), 0), "film – nesťahuje sa");
        // kláves pred chvíľou
        assert!(!smie_restart(&Stav { necinnost: Duration::from_secs(60), ..pokoj }));
        // zapnutý obraz cez deň – nie; v noci 3–5 h – áno; o 5:00 už nie
        let den = Stav { obraz_vypnuty: false, miestne_s: Some(20 * 3600), ..pokoj };
        assert!(!smie_restart(&den));
        assert!(smie_restart(&Stav { miestne_s: Some(3 * 3600 + 1), ..den }));
        assert!(!smie_restart(&Stav { miestne_s: Some(5 * 3600), ..den }));
        assert!(!smie_restart(&Stav { miestne_s: None, ..den }), "bez času zo siete len pri vypnutom obraze");
        // horúci procesor (nad začiatkom brzdenia 78 °C) – nesťahuje sa; bez hlásenia hlavnej slučky tiež nie
        assert!(!smie_stahovat(Some(Stav { teplota: Some(79.0), ..pokoj }), x96(), 0));
        assert!(!smie_stahovat(None, x96(), 0));
        // krabička vlastníka (so zberačom): hlásenie stavu nič nemení
        stav(film);
        assert_eq!(posledny_stav(), None);
    }
    /// **H356 U1:** brána tepla zo strážcu – S905X3 v režime používateľa 78 °C (strop 82 − 4); 64 a 70 °C sťahuje,
    /// 79 °C nie; po 24 h odkladov (2 dni) pri vypnutom obraze áno, ale nikdy nad stropom a nikdy počas filmu.
    #[test]
    fn h356_brana_tepla() {
        use crate::strazca::STROP_S905X3_POUZIVATEL;
        assert_eq!(prah_stahovania(x96()), STROP_S905X3_POUZIVATEL - BRZDENIE_POD_STROPOM);
        assert_eq!(prah_stahovania(x96()), 78.0);
        let s = |t: f64, vypnuty: bool| Stav {
            film: false,
            obraz_vypnuty: vypnuty,
            necinnost: Duration::from_secs(3600),
            miestne_s: Some(20 * 3600),
            teplota: Some(t),
        };
        for t in [64.0, 70.0, 77.9] {
            assert!(smie_stahovat(Some(s(t, false)), x96(), 0), "{t} °C");
            assert!(!odklad_teplom(Some(s(t, false)), x96()));
        }
        assert!(!smie_stahovat(Some(s(79.0, false)), x96(), 0), "79 °C – odklad");
        assert!(odklad_teplom(Some(s(79.0, false)), x96()));
        assert!(!smie_stahovat(Some(s(79.0, true)), x96(), 1), "1. deň odkladu – ešte nie");
        assert!(
            smie_stahovat(Some(s(79.0, true)), x96(), TEPLO_DNI),
            "po 24 h odkladov pri vypnutom obraze áno"
        );
        assert!(!smie_stahovat(Some(s(79.0, false)), x96(), TEPLO_DNI), "pri zapnutom obraze nie");
        assert!(!smie_stahovat(Some(s(82.0, true)), x96(), 9), "nad stropom nikdy");
        assert!(!smie_stahovat(Some(Stav { film: true, ..s(64.0, true) }), x96(), 9), "film nikdy");
        assert!(
            !odklad_teplom(Some(Stav { film: true, ..s(79.0, true) }), x96()),
            "film nie je odklad teplom"
        );
        // bez snímača sa sťahuje (ako H350); vývojová krabička (60/72 °C) má prah 68 °C
        assert!(smie_stahovat(Some(Stav { teplota: None, ..s(0.0, false) }), x96(), 0));
        let vyvoj = Profil::pre_model_v_rezime("Amediatech X96 Max Plus", false);
        assert!(!smie_stahovat(Some(s(70.0, false)), vyvoj, 0));
    }

    /// **H482 (audit Fable – 1 min na hrane tepla):** po prerušení teplom sa pokračuje až 3 °C pod prahom, odstup
    /// rastie 1 → 2 → 5 → 10 min (a ďalej 10); prerušenie filmom 1 min; bez prerušenia brána ako doteraz.
    #[test]
    fn h482_hystereza_a_odstup_po_preruseni_teplom() {
        let s = |t: f64| Stav {
            film: false,
            obraz_vypnuty: false,
            necinnost: Duration::from_secs(3600),
            miestne_s: Some(20 * 3600),
            teplota: Some(t),
        };
        let prah = prah_stahovania(x96());
        assert!(smie_stahovat_po_preruseni(Some(s(prah - 0.5)), x96(), 0, 0), "bez prerušenia ako doteraz");
        for n in [1, 2, 7] {
            assert!(!smie_stahovat_po_preruseni(Some(s(prah - 0.5)), x96(), 0, n), "na hrane prahu nie");
            assert!(!smie_stahovat_po_preruseni(Some(s(prah - 2.9)), x96(), 0, n));
            assert!(
                smie_stahovat_po_preruseni(Some(s(prah - 3.0 - 0.1)), x96(), 0, n),
                "3 °C pod prahom áno"
            );
        }
        let vyp = Stav { obraz_vypnuty: true, ..s(x96().strop - 1.0) };
        assert!(smie_stahovat(Some(vyp), x96(), TEPLO_DNI));
        assert!(!smie_stahovat_po_preruseni(Some(vyp), x96(), TEPLO_DNI, 1), "aj pod stropom s hysterézou");
        assert!(!smie_stahovat_po_preruseni(Some(Stav { film: true, ..s(50.0) }), x96(), 0, 1));
        let m = |n: u64| Duration::from_secs(n * 60);
        assert_eq!(odstup_po_preruseni(0), m(1), "film");
        let odstupy: Vec<Duration> = (1..=6).map(odstup_po_preruseni).collect();
        assert_eq!(odstupy, [m(1), m(2), m(5), m(10), m(10), m(10)]);
        // za hodinu na hrane tepla najviac 9 pokusov (predtým 60)
        let (mut t, mut n) = (Duration::ZERO, 0u32);
        while t < m(60) {
            n += 1;
            t += odstup_po_preruseni(n);
        }
        assert!(n <= 9, "{n}");
    }

    /// **H482 (audit Fable):** súbory stiahnuté pred prerušením sa pri ďalšom pokuse nesťahujú znova (overené
    /// odtlačkom); iný stav kanála (nová verzia) ich zahodí; poškodený zachovaný súbor sa stiahne znova.
    #[test]
    fn h482_zachovane_subory_medzi_pokusmi() {
        let (t, kluc) = par();
        let (a, b) = (vec![1u8; 3000], vec![2u8; 5000]);
        let vydaj = |verzia: &str, cas: u64| {
            let bal = Balik {
                druh: "klic".into(),
                arch: "aarch64".into(),
                verzia: verzia.into(),
                cas,
                subory: vec![
                    Subor { cesta: "a".into(), velkost: a.len() as u64, odtlacok: balik::odtlacok(&a) },
                    Subor { cesta: "b".into(), velkost: b.len() as u64, odtlacok: balik::odtlacok(&b) },
                ],
            };
            let stav = kanal::stav_z_popisu(&bal);
            let mut v = Vydanie::default();
            v.subory.insert(kanal::PODPIS.into(), podpis(&t, stav.as_bytes()));
            v.subory.insert(kanal::STAV.into(), stav.into_bytes());
            v.subory.insert("klic-aarch64--a".into(), a.clone());
            v.subory.insert("klic-aarch64--b".into(), b.clone());
            v
        };
        let mut zach = ZachovaneSubory::default();
        let pokus = |z: &mut Vydanie, zach: &mut ZachovaneSubory, prerusit_po: usize| {
            let mut volani = 0;
            let mut zz = Zachovavac::novy(z, zach);
            let r = kolo(
                &mut zz,
                &kluc,
                &KRABICKA,
                &mut nic,
                &mut || {
                    volani += 1;
                    volani <= prerusit_po
                },
                &mut || true,
                &mut |_, stiahni| stiahni().map(|st| st.subory.len() == 2),
            );
            (r, zz.z_pamate)
        };
        // 1. pokus: prerušené teplom po prvom súbore (pokračuj: kolo, súbor a, súbor b)
        let mut z = vydaj("bbb2222", 2000);
        assert_eq!(pokus(&mut z, &mut zach, 2), (Vysledok::Prerusene, 0));
        assert_eq!(zach.bajtov(), a.len(), "súbor a ostal v pamäti");
        // 2. pokus: a sa nesťahuje, b áno
        z.ziadosti.clear();
        assert_eq!(pokus(&mut z, &mut zach, 99), (Vysledok::Pripravena("bbb2222".into()), 1));
        assert!(!z.ziadosti.contains(&"klic-aarch64--a".to_string()), "{:?}", z.ziadosti);
        assert!(z.ziadosti.contains(&"klic-aarch64--b".to_string()));
        // nová verzia (iný stav kanála) – zachované sa zahodia
        let mut z2 = vydaj("ccc3333", 3000);
        assert_eq!(pokus(&mut z2, &mut zach, 99), (Vysledok::Pripravena("ccc3333".into()), 0));
        // poškodený zachovaný súbor (bit v pamäti) – stiahne sa znova, verzia sa nezahodí
        zach.zahod();
        let mut z = vydaj("bbb2222", 2000);
        let _ = pokus(&mut z, &mut zach, 2);
        zach.subory[0].2[0] ^= 1;
        z.ziadosti.clear();
        assert_eq!(pokus(&mut z, &mut zach, 99), (Vysledok::Pripravena("bbb2222".into()), 0));
        assert!(z.ziadosti.contains(&"klic-aarch64--a".to_string()));
        zach.zahod();
        assert_eq!(zach.bajtov(), 0);
    }

    /// **H356:** počítadlo dní – prvý výskyt po štarte = deň, ďalší až o 24 h; nový štart (zo súboru) = nový deň;
    /// koniec javu vynuluje. Súbor dní tam a späť, poškodený = nuly.
    #[test]
    fn h356_dni_a_pamat() {
        let t0 = Instant::now();
        let mut d = Dni::default();
        assert!(d.zaznamenaj(t0));
        assert!(!d.zaznamenaj(t0 + Duration::from_secs(23 * 3600)));
        assert!(d.zaznamenaj(t0 + DEN));
        assert_eq!(d.pocet, 2);
        let mut po_starte = Dni::z(1);
        assert!(po_starte.zaznamenaj(t0), "nový štart – nový deň");
        assert_eq!(po_starte.pocet, TEPLO_DNI);
        assert!(d.zrus() && d.pocet == 0);
        assert!(!d.zrus(), "nič sa nezmenilo – nič sa nezapisuje");
        let p = Pamat { teplo: 1, okno: 3, tls: 2 };
        assert_eq!(Pamat::z_textu(&p.do_textu()), p);
        assert_eq!(Pamat::z_textu("teplo=x\nokno=-1\ntls=99999\n"), Pamat { teplo: 0, okno: 0, tls: 1000 });
    }

    /// **H356:** okno zápisu na kľúč – 10 min po vypnutí obrazu, noc 3–5 h, na druhý deň čakania kedykoľvek (H470;
    /// predtým po 3 dňoch); nikdy počas filmu.
    #[test]
    fn h356_okno_zapisu() {
        let den = Stav {
            film: false,
            obraz_vypnuty: false,
            necinnost: Duration::ZERO,
            miestne_s: Some(20 * 3600),
            teplota: Some(60.0),
        };
        let min = |m: u64| Duration::from_secs(m * 60);
        assert!(!okno_zapisu(&den, min(0), 0), "cez deň pri zapnutom obraze nie");
        let vypnuty = Stav { obraz_vypnuty: true, ..den };
        assert!(!okno_zapisu(&vypnuty, min(9), 0), "9 min po vypnutí obrazu ešte nie");
        assert!(okno_zapisu(&vypnuty, min(10), 0), "10 min po vypnutí obrazu áno");
        assert!(okno_zapisu(&Stav { miestne_s: Some(3 * 3600 + 1800), ..den }, min(0), 0), "noc 3:30");
        assert!(!okno_zapisu(&Stav { miestne_s: Some(5 * 3600), ..den }, min(0), 0), "5:00 už nie");
        assert!(!okno_zapisu(&Stav { miestne_s: None, ..den }, min(0), 0), "bez času zo siete nie je noc");
        assert!(!okno_zapisu(&den, min(0), OKNO_DNI - 1), "prvý deň čakania ešte nie");
        assert!(okno_zapisu(&den, min(0), OKNO_DNI), "H470: na druhý deň čakania kedykoľvek");
        let film = Stav { film: true, ..vypnuty };
        assert!(!okno_zapisu(&film, min(60), 99), "film nikdy");
        assert!(!okno_zapisu(&Stav { miestne_s: Some(4 * 3600), ..film }, min(60), 99), "ani v noci");
    }

    /// **H356:** mimo okna zápisu sa novšia verzia ani nestiahne (len malý stav a podpis); bez novej verzie sa na okno
    /// nečaká (okno sa ani nepýta).
    #[test]
    fn h356_kolo_caka_na_okno() {
        let (_, kluc) = par();
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        let r = kolo(&mut z, &kluc, &KRABICKA, &mut nic, &mut || true, &mut || false, &mut |_, _| {
            panic!("mimo okna sa nič nezapisuje")
        });
        assert_eq!(r, Vysledok::CakaNaOkno("bbb2222".into()));
        assert!(!z.ziadosti.iter().any(|s| s.starts_with("klic-")), "súbory sa nesťahujú");
        for mut z in [Vydanie::default(), vydanie("aaa1111", 2000, b"K", true)] {
            let r = kolo(
                &mut z,
                &kluc,
                &KRABICKA,
                &mut nic,
                &mut || true,
                &mut || panic!("okno"),
                &mut |_, _| panic!("nič"),
            );
            assert!(matches!(r, Vysledok::NieJe | Vysledok::Nic(_)), "{r:?}");
        }
    }

    /// **H356 U3:** simulovaná chyba certifikátu (posunuté hodiny) – 2 dni nič, 3. deň po sebe núdzová cesta bez
    /// overenia certifikátu; podpis, BLAKE3 aj ochrana proti staršej verzii platia aj v núdzi; úspešné overenie
    /// počítadlo vynuluje.
    #[test]
    fn h356_nudzova_cesta_tls() {
        let (_, kluc) = par();
        let chyba = "server sa neoveril: certifikát ešte neplatí (čas zariadenia 0)".to_string();
        let t0 = Instant::now();
        // zdroj: s overením certifikátu vždy chyba (zlé hodiny), v núdzi vydanie `z`
        let kontrola = |tls: &mut Dni, den: u32, z: &mut Vydanie, nudzi: &mut u32| {
            kontrola_s_nudzou(tls, t0 + DEN * den, &mut |nudza| {
                if !nudza {
                    return (Vysledok::Chyba(chyba.clone()), Some(chyba.clone()), false);
                }
                *nudzi += 1;
                let mut p = Vec::new();
                let v = kolo(z, &kluc, &KRABICKA, &mut nic, &mut || true, &mut || true, &mut |v, st| {
                    p.push((v.to_string(), st()?.subory[0].clone()));
                    Ok(true)
                });
                (v, None, true)
            })
        };
        let mut tls = Dni::default();
        let mut nudzi = 0;
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        assert!(matches!(kontrola(&mut tls, 0, &mut z, &mut nudzi), (Vysledok::Chyba(_), true)));
        assert!(
            matches!(kontrola(&mut tls, 0, &mut z, &mut nudzi), (Vysledok::Chyba(_), false)),
            "ten istý deň"
        );
        assert!(matches!(kontrola(&mut tls, 1, &mut z, &mut nudzi), (Vysledok::Chyba(_), true)));
        assert_eq!((tls.pocet, nudzi), (2, 0), "2 dni – ešte bez núdze");
        let (v, zmena) = kontrola(&mut tls, 2, &mut z, &mut nudzi);
        assert_eq!((v, zmena, nudzi), (Vysledok::Pripravena("bbb2222".into()), true, 1), "3. deň – núdza");
        // v núdzi platí podpis, BLAKE3 aj čas zostavenia
        let mut zly_blake3 = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        zly_blake3.subory.insert("klic-aarch64--init".into(), b"NOVY KLIc".to_vec());
        assert!(
            matches!(kontrola(&mut tls, 3, &mut zly_blake3, &mut nudzi).0, Vysledok::Odmietnute(e) if e.contains("BLAKE3"))
        );
        let mut bez_podpisu = vydanie("bbb2222", 2000, b"NOVY KLIC", false);
        assert!(matches!(kontrola(&mut tls, 4, &mut bez_podpisu, &mut nudzi).0, Vysledok::Odmietnute(_)));
        let mut starsia = vydanie("ccc3333", 999, b"STARY", true);
        assert!(matches!(kontrola(&mut tls, 5, &mut starsia, &mut nudzi).0, Vysledok::Nic(_)), "staršia nie");
        // overenie znova prechádza → počítadlo na nulu, núdza sa nepoužije
        let mut dobre = |nudza: bool| {
            assert!(!nudza, "pri dobrom overení bez núdze");
            (Vysledok::NieJe, None, true)
        };
        assert_eq!(kontrola_s_nudzou(&mut tls, t0, &mut dobre), (Vysledok::NieJe, true));
        assert_eq!(tls.pocet, 0);
        // chyba siete (bez odpovede, bez chyby certifikátu) počítadlo nemení
        let mut tls = Dni::z(2);
        let mut siet = |_: bool| (Vysledok::Chyba("spojenie".into()), None, false);
        assert!(!kontrola_s_nudzou(&mut tls, t0, &mut siet).1);
        assert_eq!(tls.pocet, 2);
        assert!(!pouzi_nudzu(TLS_DNI - 1) && pouzi_nudzu(TLS_DNI));
        let r = riadok_nudze(&chyba, 3);
        assert!(r.starts_with("AKTUALIZACIA_NUDZA tls=server_sa_neoveril:_certifikát"), "{r}");
        assert!(r.contains(" dni=3 "));
    }

    /// **H356 U3:** núdzové overenie servera – certifikát s posunutým časom (zariadenie v roku 1970) bežné overenie
    /// odmietne, núdzové z neho len vezme kľúč (podpisy výmeny TLS ním overí); pokazený certifikát nie.
    #[test]
    fn h356_bez_autority() {
        use orchidea_siet::tls::Overovac;
        let koren = include_bytes!("../../../siet/skusky/koren.der").to_vec();
        let medzi = include_bytes!("../../../siet/skusky/medzi.der").to_vec();
        let list = include_bytes!("../../../siet/skusky/list.der").to_vec();
        let (bezne, _) = orchidea_siet::x509::Overenie::nove(std::slice::from_ref(&koren), 0);
        let e = bezne.over_retaz(&[list.clone(), medzi.clone()], "skuska.orchidea").unwrap_err();
        assert!(e.contains("neplatí"), "{e}");
        let k = BezAutority::nove().over_retaz(&[list.clone(), medzi], "github.com").unwrap();
        assert_eq!(k.kluc, orchidea_siet::x509::Certifikat::precitaj(&list).unwrap().kluc.kluc);
        let stary = include_bytes!("../../../siet/skusky/stary.der").to_vec();
        assert!(BezAutority::nove().over_retaz(&[stary], "x").is_ok(), "aj prepadnutý (staré autority)");
        assert!(BezAutority::nove().over_retaz(&[b"nie je certifikat".to_vec()], "x").is_err());
        assert!(BezAutority::nove().over_retaz(&[], "x").is_err());
        use orchidea_siet::{http, tls};
        assert!(je_chyba_certifikatu(&http::Chyba::Tls(tls::Chyba::Overenie("x".into()))));
        assert!(!je_chyba_certifikatu(&http::Chyba::Tls(tls::Chyba::ZlaVymena)));
        assert!(!je_chyba_certifikatu(&http::Chyba::Spojenie(std::io::Error::other("x"))));
        assert_eq!(GitHub::novy(kanal::znacka(true), false).znacka, "pouzivatel-skuska");
        assert_eq!(GitHub::novy(kanal::znacka(false), true).znacka, kanal::ZNACKA);
    }

    /// **Celá cesta kanála na skutočnom kóde proti miestnemu serveru, ktorý sa správa ako GitHub** (kontrola
    /// 25. 12. 2026 – vydania `pouzivatel-stabilne` a `pouzivatel-skuska` dovtedy na GitHube nikdy neboli a skúšky
    /// bežali len zo zdroja v pamäti).
    ///
    /// Skúšobný server má dva pôvody ako GitHub [F, `curl` 25. 12. 2026]: „github.com“ odpovie na súbor vydania
    /// **302** (hlavička s riadkom `Content-Security-Policy` 4,2 kB, cookies) s adresou **úložiska na inom
    /// hostiteľovi** s podpísanými parametrami; úložisko vydá súbor len na presne tú adresu (inak 403) – s
    /// `Content-Length` (tak odpovedá GitHub), po kúskoch, pomaly alebo useknuto. Chýbajúci súbor aj vydanie sú 404.
    ///
    /// Klient je skutočný: [`kolo`] so zdrojom [`ziskaj_z_adresy`] (tá istá funkcia ako [`GitHub`], len adresa
    /// vedie na miestny server), posudok a podpis [`kanal`], zápis cestou R264
    /// ([`crate::aktualizacia::priprav_z_kanala_do`] – ako [`crate::aktualizacia::priprav_z_kanala`], len do dočasného
    /// priečinka namiesto spúšťacieho disku) a štartér. Skúšobný pár kľúčov vzniká až za behu.
    mod cela_cesta {
        use super::super::*;
        use super::{KRABICKA, NAHODA_KLUCOV_B, TajneKluce, VerejneKluce, nic, par_z, podpis};
        use sklenik_korene::aktualizacia::{self as balik, Balik, Subor};
        use std::collections::HashMap;
        use std::io::{BufRead, BufReader, Write};
        use std::net::{IpAddr, TcpListener, TcpStream};
        use std::path::{Path, PathBuf};
        use std::sync::Arc;

        /// Cesta súborov vydaní na „github.com“ (za ňou `<značka>/<súbor>`).
        const CESTA_VYDANI: &str = "/tarzanislav/orchidea/releases/download/";

        /// Ako úložisko vydá telo súboru.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        enum Ako {
            /// s `Content-Length` naraz – tak odpovedá úložisko GitHubu
            Dlzka,
            /// po kúskoch (`Transfer-Encoding: chunked` – sprostredkovateľ po ceste)
            Kusy,
            /// s `Content-Length`, ale po malých častiach s prestávkami (pomalá linka)
            Pomaly,
            /// s `Content-Length`, spojenie sa zavrie v polovici tela (výpadok)
            Useknute,
            /// úložisko podpísanú adresu odmietne (403 – napr. po vypršaní jej platnosti)
            Odmietnute,
        }

        struct SuborVydania {
            data: Vec<u8>,
            ako: Ako,
            /// toľko najbližších požiadaviek na tento súbor úložisko usekne v polovici (výpadok, ktorý prejde)
            vypadkov: u32,
        }

        #[derive(Default)]
        struct StavServera {
            /// značka vydania → meno súboru → súbor
            vydania: HashMap<String, HashMap<String, SuborVydania>>,
            /// platné podpísané adresy úložiska (cesta s otázkou) → (značka, meno súboru)
            podpisane: HashMap<String, (String, String)>,
            /// požiadavky v poradí (prvý riadok a hlavičky, bez prázdneho riadku na konci)
            ziadosti_web: Vec<String>,
            ziadosti_uloziska: Vec<String>,
            cislo: u64,
        }

        /// Skúšobný „GitHub“: `web` = github.com, `ulozisko` = úložisko súborov vydaní (iný port – iný pôvod).
        struct MiestnyGitHub {
            web: u16,
            ulozisko: u16,
            stav: Arc<Mutex<StavServera>>,
        }

        /// Prečíta požiadavku po prázdny riadok (bez neho).
        fn citaj_ziadost(s: &TcpStream) -> Option<String> {
            let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
            let mut r = BufReader::new(s);
            let mut text = String::new();
            loop {
                let mut riadok = String::new();
                if !matches!(r.read_line(&mut riadok), Ok(n) if n > 0) {
                    return None;
                }
                if riadok == "\r\n" {
                    return Some(text);
                }
                text += &riadok;
            }
        }

        /// „github.com“: súbor vydania → 302 na podpísanú adresu úložiska, inak 404 (aj keď vydanie nie je).
        fn obsluz_web(mut s: TcpStream, stav: &Mutex<StavServera>, ulozisko: u16) {
            let Some(z) = citaj_ziadost(&s) else { return };
            let ciel = z.split(' ').nth(1).unwrap_or("").to_string();
            let odpoved = {
                let mut st = stav.lock().unwrap();
                st.ziadosti_web.push(z);
                match ciel.strip_prefix(CESTA_VYDANI).and_then(|c| c.split_once('/')) {
                    // značka „slucka“: presmerovanie stále na seba – klient má po 3 presmerovaniach prestať
                    Some(("slucka", _)) => {
                        format!("HTTP/1.1 302 Found\r\nLocation: {ciel}\r\nContent-Length: 0\r\n\r\n")
                    }
                    Some((znacka, meno)) if st.vydania.get(znacka).is_some_and(|v| v.contains_key(meno)) => {
                        st.cislo += 1;
                        let c = st.cislo;
                        // podoba adresy úložiska GitHubu (Azure SAS s `jwt`), hodnoty vymyslené
                        let adresa = format!(
                            "/github-production-release-asset/1463407986/87d3f215-726c-4fb2-bcbc-{c:012x}?sp=r&\
                             sv=2018-11-09&sr=b&spr=https&se=2026-12-25T00%3A43%3A07Z&\
                             rscd=attachment%3B+filename%3D{meno}&rsct=application%2Foctet-stream&\
                             skoid=96c2d410-5711-43a1-aedd-ab1947aa7ab0&sktid=398a6654-997b-47e9-b12b-9515b896b4de&\
                             skt=2026-12-24T23%3A35%3A00Z&ske=2026-12-25T00%3A36%3A00Z&sks=b&skv=2018-11-09&\
                             sig=Sk%2BUs0bny%2FPodpis{c}%3D&jwt=eyJ0eXAi.eyJpc3MiOiJza3VzYmEifQ.c2t1c29ibnk_LXBvZHBpcw&\
                             response-content-disposition=attachment%3B%20filename%3D{meno}&\
                             response-content-type=application%2Foctet-stream"
                        );
                        st.podpisane.insert(adresa.clone(), (znacka.to_string(), meno.to_string()));
                        // riadok CSP dlhý ako pri GitHube (4 204 B)
                        let csp = " uploads.github.com".repeat(219);
                        format!(
                            "HTTP/1.1 302 Found\r\nServer: github.com\r\nContent-Type: text/html; charset=utf-8\r\n\
                             Content-Security-Policy: default-src 'none'; connect-src 'self'{csp}\r\n\
                             Location: http://ulozisko.skuska:{ulozisko}{adresa}\r\nCache-Control: no-cache\r\n\
                             Set-Cookie: _gh_sess=skusobna; path=/; secure; httponly; SameSite=Lax\r\n\
                             Set-Cookie: logged_in=no; domain=github.com; path=/; secure; HttpOnly; SameSite=Lax\r\n\
                             Vary: X-PJAX, X-PJAX-Container, Turbo-Visit, Turbo-Frame, Accept-Encoding, Accept\r\n\
                             X-Frame-Options: deny\r\nContent-Length: 0\r\n\r\n"
                        )
                    }
                    _ => "HTTP/1.1 404 Not Found\r\nServer: github.com\r\nContent-Type: text/plain; charset=utf-8\r\n\
                          Cache-Control: no-cache\r\nContent-Length: 9\r\n\r\nNot Found"
                        .to_string(),
                }
            };
            let _ = s.write_all(odpoved.as_bytes());
        }

        /// Pošle odpoveď úložiska so súborom podľa `ako`.
        fn posli_subor(s: &mut TcpStream, data: &[u8], ako: Ako) -> std::io::Result<()> {
            let hlavicka = |ramec: &str| {
                format!(
                    "HTTP/1.1 200 OK\r\n{ramec}\r\nContent-Type: application/octet-stream\r\n\
                     Content-Disposition: attachment; filename=subor-vydania\r\nAccept-Ranges: bytes\r\n\
                     ETag: \"0x8DF5F8339E642BD\"\r\nServer: Windows-Azure-Blob/1.0 Microsoft-HTTPAPI/2.0\r\n\
                     Via: 1.1 varnish\r\nX-Cache: HIT\r\nX-Ms-Blob-Type: BlockBlob\r\n\r\n"
                )
                .into_bytes()
            };
            let dlzka = format!("Content-Length: {}", data.len());
            match ako {
                Ako::Dlzka => {
                    s.write_all(&hlavicka(&dlzka))?;
                    s.write_all(data)
                }
                Ako::Kusy => {
                    s.write_all(&hlavicka("Transfer-Encoding: chunked"))?;
                    for (i, kus) in data.chunks(16_391).enumerate() {
                        // prvý kúsok s rozšírením (RFC 9112 7.1.1) – klient ho má preskočiť
                        let rozsirenie = if i == 0 { ";skuska=1" } else { "" };
                        s.write_all(format!("{:x}{rozsirenie}\r\n", kus.len()).as_bytes())?;
                        s.write_all(kus)?;
                        s.write_all(b"\r\n")?;
                    }
                    s.write_all(b"0\r\n\r\n")
                }
                Ako::Pomaly => {
                    s.write_all(&hlavicka(&dlzka))?;
                    for kus in data.chunks(data.len().div_ceil(40).max(1)) {
                        s.write_all(kus)?;
                        s.flush()?;
                        std::thread::sleep(Duration::from_millis(3));
                    }
                    Ok(())
                }
                Ako::Useknute => {
                    s.write_all(&hlavicka(&dlzka))?;
                    s.write_all(&data[..data.len() / 2])
                }
                Ako::Odmietnute => Ok(()),
            }
        }

        /// Úložisko: súbor len na presnú podpísanú adresu, ktorú vydal „github.com“ – inak 403 (ako skutočné).
        fn obsluz_ulozisko(mut s: TcpStream, stav: &Mutex<StavServera>) {
            let Some(z) = citaj_ziadost(&s) else { return };
            let ciel = z.split(' ').nth(1).unwrap_or("").to_string();
            let subor = {
                let mut st = stav.lock().unwrap();
                st.ziadosti_uloziska.push(z);
                let StavServera { podpisane, vydania, .. } = &mut *st;
                podpisane
                    .get(&ciel)
                    .and_then(|(znacka, meno)| vydania.get_mut(znacka)?.get_mut(meno))
                    .filter(|f| f.ako != Ako::Odmietnute)
                    .map(|f| {
                        let vypadok = f.vypadkov > 0;
                        f.vypadkov = f.vypadkov.saturating_sub(1);
                        (f.data.clone(), if vypadok { Ako::Useknute } else { f.ako })
                    })
            };
            let _ = match subor {
                Some((data, ako)) => posli_subor(&mut s, &data, ako),
                None => {
                    let telo = "<Error><Code>AuthenticationFailed</Code></Error>";
                    s.write_all(
                        format!(
                            "HTTP/1.1 403 Server failed to authenticate the request.\r\n\
                             Content-Type: application/xml\r\nContent-Length: {}\r\n\r\n{telo}",
                            telo.len()
                        )
                        .as_bytes(),
                    )
                }
            };
        }

        impl MiestnyGitHub {
            /// Spustí oba servery (vlákna bežia do konca procesu skúšok).
            fn spusti() -> MiestnyGitHub {
                let web = TcpListener::bind("127.0.0.1:0").unwrap();
                let ulozisko = TcpListener::bind("127.0.0.1:0").unwrap();
                let g = MiestnyGitHub {
                    web: web.local_addr().unwrap().port(),
                    ulozisko: ulozisko.local_addr().unwrap().port(),
                    stav: Arc::new(Mutex::new(StavServera::default())),
                };
                let (stav, port) = (g.stav.clone(), g.ulozisko);
                std::thread::spawn(move || {
                    for s in web.incoming().flatten() {
                        obsluz_web(s, &stav, port);
                    }
                });
                let stav = g.stav.clone();
                std::thread::spawn(move || {
                    for s in ulozisko.incoming().flatten() {
                        obsluz_ulozisko(s, &stav);
                    }
                });
                g
            }

            /// Adresa súboru vydania: cesta presne ako [`kanal::adresa_v`], len hostiteľ je skúšobný „github.com“.
            fn adresa(&self, znacka: &str, subor: &str) -> String {
                let skutocna = kanal::adresa_v(znacka, subor);
                assert!(skutocna.starts_with("https://github.com/tarzanislav/orchidea/releases/download/"));
                skutocna.replacen("https://github.com", &format!("http://github.skuska:{}", self.web), 1)
            }

            fn nahraj(&self, znacka: &str, meno: &str, data: Vec<u8>, ako: Ako) {
                let mut st = self.stav.lock().unwrap();
                let subor = SuborVydania { data, ako, vypadkov: 0 };
                st.vydania.entry(znacka.into()).or_default().insert(meno.into(), subor);
            }

            fn zmen(&self, znacka: &str, meno: &str, zmena: impl FnOnce(&mut SuborVydania)) {
                let mut st = self.stav.lock().unwrap();
                zmena(st.vydania.get_mut(znacka).unwrap().get_mut(meno).unwrap());
            }

            fn zmaz(&self, znacka: &str, meno: &str) {
                self.stav.lock().unwrap().vydania.get_mut(znacka).unwrap().remove(meno).unwrap();
            }

            /// Požiadavky od posledného volania: (na „github.com“, na úložisko).
            fn vezmi_ziadosti(&self) -> (Vec<String>, Vec<String>) {
                let mut st = self.stav.lock().unwrap();
                (std::mem::take(&mut st.ziadosti_web), std::mem::take(&mut st.ziadosti_uloziska))
            }

            /// Mená súborov, na ktoré sa klient od posledného volania pýtal „github.com“.
            fn vezmi_mena(&self) -> Vec<String> {
                let (web, _) = self.vezmi_ziadosti();
                web.iter()
                    .map(|z| z.split(' ').nth(1).unwrap_or("").rsplit('/').next().unwrap_or("").to_string())
                    .collect()
            }
        }

        /// Zdroj klienta proti miestnemu serveru – **tá istá funkcia ako [`GitHub`]** ([`ziskaj_z_adresy`]: požiadavka,
        /// presmerovania, limity, čítanie tela); mená skúšobných hostiteľov vedú na 127.0.0.1.
        struct Miestny<'a> {
            g: &'a MiestnyGitHub,
            znacka: &'a str,
            /// prestávky pred ďalším pokusom ([`ziskaj_s_opakovanim`]); prázdne = jeden pokus
            prestavky: &'a [Duration],
            tls_chyba: Option<String>,
            odpoved: bool,
        }

        impl Zdroj for Miestny<'_> {
            fn ziskaj(&mut self, subor: &str, najviac: usize) -> Result<Option<Vec<u8>>, String> {
                // HTTP bez šifrovania – overenie servera sa nepoužije
                let overenie = BezAutority::nove();
                let mut preloz = |_: &str| -> Result<Vec<IpAddr>, orchidea_siet::http::Chyba> {
                    Ok(vec![IpAddr::from([127, 0, 0, 1])])
                };
                ziskaj_s_opakovanim(
                    &self.g.adresa(self.znacka, subor),
                    najviac,
                    &overenie,
                    &mut preloz,
                    &mut self.tls_chyba,
                    &mut self.odpoved,
                    self.prestavky,
                )
            }
        }

        /// Skúšobný pár kľúčov vzniká až za behu z náhody systému – v repozitári nie je ani skúšobný kľúč.
        fn par_klucov() -> (TajneKluce, Kluce<'static>) {
            par_z(&orchidea_siet::http::nahoda_jadra(NAHODA_KLUCOV_B).unwrap().try_into().unwrap())
        }

        fn docasny(meno: &str) -> PathBuf {
            let n = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            std::env::temp_dir().join(format!("orchidea-kanal-{meno}-{}-{n}", std::process::id()))
        }

        /// Vymyslený obsah súboru (rovnaký pri každom behu).
        fn obsah(semienko: u64, n: usize) -> Vec<u8> {
            let mut x = semienko.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
            (0..n)
                .map(|_| {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    (x >> 24) as u8
                })
                .collect()
        }

        /// Súbory balíka s menami zo skutočného balíka `klic-aarch64` (CI 21. 12. 2026: hlboké priečinky, `_`,
        /// bodky, pomlčky), obsah vymyslený; `init` má `init_b` bajtov.
        fn subory_balika(semienko: u64, init_b: usize) -> Vec<(&'static str, Vec<u8>)> {
            vec![
                ("init", obsah(semienko, init_b)),
                ("usr/bin/hevc_meranie", obsah(semienko + 1, 300_001)),
                ("usr/lib/orchidea/lyra/libmpv.so.2", obsah(semienko + 2, 250_000)),
                ("usr/lib/orchidea/moduly/kernel8/gpu-sched.ko", obsah(semienko + 3, 83_952)),
                ("usr/lib/orchidea/moduly/kernel_2712/poradie.txt", obsah(semienko + 4, 205)),
                ("usr/share/orchidea/media.txt", obsah(semienko + 5, 3_111)),
            ]
        }

        /// Vydá verziu do značky tak, ako ju pripraví nástroj `orchidea-zberac --kanal-vydanie`: súbory balíka pod
        /// menami súborov vydania ([`kanal::subor_vydania`]), stav z popisu balíka a jeho podpis. `ako(i)` – ako
        /// úložisko vydá i-ty súbor balíka.
        fn vydaj(
            g: &MiestnyGitHub,
            znacka: &str,
            tajny: &TajneKluce,
            (verzia, cas): (&str, u64),
            subory: &[(&'static str, Vec<u8>)],
            ako: &dyn Fn(usize) -> Ako,
        ) -> Balik {
            let b = Balik {
                druh: "klic".into(),
                arch: crate::aktualizacia::arch().into(),
                verzia: verzia.into(),
                cas,
                subory: subory
                    .iter()
                    .map(|(c, d)| Subor {
                        cesta: c.to_string(),
                        velkost: d.len() as u64,
                        odtlacok: balik::odtlacok(d),
                    })
                    .collect(),
            };
            for (i, (cesta, data)) in subory.iter().enumerate() {
                g.nahraj(znacka, &kanal::subor_vydania(&b.druh, &b.arch, cesta), data.clone(), ako(i));
            }
            let stav = kanal::stav_z_popisu(&b);
            g.nahraj(znacka, kanal::PODPIS, podpis(tajny, stav.as_bytes()), Ako::Dlzka);
            g.nahraj(znacka, kanal::STAV, stav.into_bytes(), Ako::Dlzka);
            b
        }

        /// Jedno kolo klienta proti značke `znacka`: bežiaca verzia aaa1111 (čas 1000), zápis do priečinka `karta`;
        /// každý súbor jedným pokusom (opakovanie pri chybe siete skúša [`kolo_s_opakovanim`]).
        fn kolo_proti(
            g: &MiestnyGitHub,
            znacka: &str,
            kluc: &Kluce<'_>,
            karta: &Path,
            pokracuj: &mut dyn FnMut() -> bool,
            okno: bool,
        ) -> Vysledok {
            kolo_s_opakovanim(g, znacka, kluc, karta, pokracuj, okno, &[])
        }

        /// [`kolo_proti`] s prestávkami pred ďalším pokusom o súbor (v KLÍČI [`PRESTAVKY_POKUSOV`]).
        fn kolo_s_opakovanim(
            g: &MiestnyGitHub,
            znacka: &str,
            kluc: &Kluce<'_>,
            karta: &Path,
            pokracuj: &mut dyn FnMut() -> bool,
            okno: bool,
            prestavky: &[Duration],
        ) -> Vysledok {
            let mut zdroj = Miestny { g, znacka, prestavky, tls_chyba: None, odpoved: false };
            kolo(
                &mut zdroj,
                kluc,
                &Krabicka { arch: crate::aktualizacia::arch(), ..KRABICKA },
                &mut nic,
                pokracuj,
                &mut || okno,
                &mut |v, stiahni| crate::aktualizacia::priprav_z_kanala_do(karta, v, stiahni),
            )
        }

        fn na_karte(koren: &Path, cesta: &str) -> PathBuf {
            cesta.split('/').fold(koren.to_path_buf(), |p, k| p.join(k))
        }

        fn stav_karty(karta: &Path) -> crate::aktualizacia::Stav {
            crate::aktualizacia::Stav::z_textu(&std::fs::read_to_string(karta.join("stav.txt")).unwrap())
        }

        /// Dobrá verzia: klient ju cez presmerovanie na iného hostiteľa stiahne (súbory s `Content-Length`, po
        /// kúskoch aj pomaly), overí podpis a BLAKE3, zapíše do priečinka aktualizácie a štartér ju spustí na
        /// skúšku. Na server ide len GET bez čohokoľvek navyše (žiadne cookies, žiadne identifikátory).
        #[test]
        fn kanal_cela_cesta_dobra_verzia() {
            let g = MiestnyGitHub::spusti();
            let (tajny, kluc) = par_klucov();
            let (karta, pamat) = (docasny("karta"), docasny("pamat"));
            let subory = subory_balika(1, 3 * 1024 * 1024 + 17);
            let ako = |i: usize| [Ako::Dlzka, Ako::Kusy, Ako::Pomaly][i % 3];
            let b = vydaj(&g, kanal::ZNACKA_SKUSKA, &tajny, ("bbb2222", 2000), &subory, &ako);
            let r = kolo_proti(&g, kanal::ZNACKA_SKUSKA, &kluc, &karta, &mut || true, true);
            assert_eq!(r, Vysledok::Pripravena("bbb2222".into()));
            // na „karte“: priečinok verzie so súbormi a popisom; stav – verzia na skúške, zatiaľ bez pokusu
            let d = karta.join("bbb2222");
            for (cesta, data) in &subory {
                assert!(std::fs::read(na_karte(&d, cesta)).unwrap() == *data, "{cesta}: obsah na karte");
            }
            assert_eq!(Balik::z_textu(&std::fs::read_to_string(d.join(balik::POPIS)).unwrap()).unwrap(), b);
            let s = stav_karty(&karta);
            assert_eq!((s.skusana.as_deref(), s.pokusov, s.dobra.as_deref()), (Some("bbb2222"), 0, None));
            // požiadavky: stav, podpis a súbory v poradí stavu – každý raz na „github.com“ a raz na úložisko, na
            // presne tú podpísanú adresu, ktorú dalo presmerovanie; okrem týchto riadkov klient nepošle nič
            let (web, ulozisko) = g.vezmi_ziadosti();
            let mena: Vec<String> = [kanal::STAV.to_string(), kanal::PODPIS.to_string()]
                .into_iter()
                .chain(subory.iter().map(|(c, _)| kanal::subor_vydania("klic", &b.arch, c)))
                .collect();
            assert_eq!((web.len(), ulozisko.len()), (mena.len(), mena.len()));
            let polia = "User-Agent: ORCHIDEA/0.1\r\nAccept: */*\r\nAccept-Encoding: identity\r\nConnection: close\r\n";
            for ((w, u), meno) in web.iter().zip(&ulozisko).zip(&mena) {
                assert_eq!(
                    *w,
                    format!(
                        "GET {CESTA_VYDANI}{}/{meno} HTTP/1.1\r\nHost: github.skuska:{}\r\n{polia}",
                        kanal::ZNACKA_SKUSKA,
                        g.web
                    )
                );
                let ciel = u.split(' ').nth(1).unwrap();
                assert!(ciel.starts_with("/github-production-release-asset/1463407986/87d3f215-"), "{ciel}");
                assert!(ciel.contains(&format!("rscd=attachment%3B+filename%3D{meno}&rsct=")), "{ciel}");
                assert!(
                    ciel.contains("&sig=Sk%2BUs0bny%2FPodpis") && ciel.contains("&jwt=eyJ0eXAi."),
                    "{ciel}"
                );
                assert_eq!(
                    *u,
                    format!("GET {ciel} HTTP/1.1\r\nHost: ulozisko.skuska:{}\r\n{polia}", g.ulozisko)
                );
            }
            assert!(
                mena[2].ends_with("--init")
                    && mena[6].ends_with("--usr--lib--orchidea--moduly--kernel_2712--poradie.txt")
            );
            // štartér po reštarte: verzia zo súborov na „karte“ ide na skúšku (pokus 1)
            let rezim = crate::aktualizacia::starter_v_priecinku(&karta, &pamat);
            assert_eq!(rezim.as_deref(), Some("skuska bbb2222 1"));
            assert!(
                std::fs::read(pamat.join("run").join("orchidea-klic")).unwrap() == subory[0].1,
                "KLÍČ v pamäti"
            );
            assert_eq!(std::fs::read(na_karte(&pamat, subory[4].0)).unwrap(), subory[4].1);
            assert_eq!(stav_karty(&karta).pokusov, 1);
            // ďalšia kontrola toho istého vydania: verzia už na karte je – súbory sa nesťahujú znova
            let r = kolo_proti(&g, kanal::ZNACKA_SKUSKA, &kluc, &karta, &mut || true, true);
            assert_eq!(r, Vysledok::Pripravena("bbb2222".into()));
            assert_eq!(g.vezmi_mena(), [kanal::STAV, kanal::PODPIS]);
            // novšie vydanie v tej istej značke (rovnaké mená súborov, iný obsah): stiahne sa a nahradí skúšanú
            let novsie = subory_balika(7, 500_000);
            vydaj(&g, kanal::ZNACKA_SKUSKA, &tajny, ("ccc3333", 3000), &novsie, &|_| Ako::Dlzka);
            let r = kolo_proti(&g, kanal::ZNACKA_SKUSKA, &kluc, &karta, &mut || true, true);
            assert_eq!(r, Vysledok::Pripravena("ccc3333".into()));
            assert!(std::fs::read(karta.join("ccc3333").join("init")).unwrap() == novsie[0].1);
            assert_eq!(stav_karty(&karta).skusana.as_deref(), Some("ccc3333"));
            assert!(!d.exists(), "predošlá skúšaná verzia sa z karty zmaže");
            let _ = std::fs::remove_dir_all(&karta);
            let _ = std::fs::remove_dir_all(&pamat);
        }

        /// **H470 – stiahnuť hneď, zapísať neskôr:** mimo okna zápisu sa verzia proti miestnemu serveru stiahne a overí
        /// do pamäte (na „kartu“ nič), neskorší zápis (bezpečná chvíľa, Reštartovať, Nainštalovať teraz) ju dá na kartu
        /// a štartér ju spustí na skúšku; ďalšie kolo s tou istou verziou v pamäti nič nesťahuje (len stav a podpis).
        #[test]
        fn kanal_cela_cesta_h470_stiahnut_hned_zapisat_neskor() {
            let g = MiestnyGitHub::spusti();
            let (tajny, kluc) = par_klucov();
            let (karta, pamat) = (docasny("karta-h470"), docasny("pamat-h470"));
            let subory = subory_balika(4, 300_000);
            vydaj(&g, kanal::ZNACKA_SKUSKA, &tajny, ("bbb2222", 2000), &subory, &|_| Ako::Dlzka);
            let mut v_pamati: Option<balik::Stiahnuty> = None;
            let kolo_do_pamate = |v_pamati: &mut Option<balik::Stiahnuty>| {
                let mut zdroj = Miestny {
                    g: &g,
                    znacka: kanal::ZNACKA_SKUSKA,
                    prestavky: &[],
                    tls_chyba: None,
                    odpoved: false,
                };
                kolo(
                    &mut zdroj,
                    &kluc,
                    &Krabicka { arch: crate::aktualizacia::arch(), ..KRABICKA },
                    &mut nic,
                    &mut || true,
                    &mut || true,
                    &mut |v, stiahni| {
                        // ako `hned::priprav` bez okna: tá istá verzia v pamäti sa druhý raz nesťahuje
                        if v_pamati.as_ref().is_some_and(|s| s.balik.verzia == v) {
                            return Ok(true);
                        }
                        let st = crate::aktualizacia::stiahni_do_pamate_z(&karta, v, stiahni)?;
                        let je = st.is_some();
                        *v_pamati = st;
                        Ok(je)
                    },
                )
            };
            assert_eq!(kolo_do_pamate(&mut v_pamati), Vysledok::Pripravena("bbb2222".into()));
            let st = v_pamati.clone().expect("verzia v pamäti");
            assert_eq!(st.balik.verzia, "bbb2222");
            assert!(!karta.join("bbb2222").exists() && !karta.join("stav.txt").exists(), "na kartu nič");
            assert_eq!(g.vezmi_mena().len(), 2 + subory.len(), "stav, podpis a súbory");
            // ďalšie kolo – verzia už je v pamäti: len stav a podpis
            assert_eq!(kolo_do_pamate(&mut v_pamati), Vysledok::Pripravena("bbb2222".into()));
            assert_eq!(g.vezmi_mena(), [kanal::STAV, kanal::PODPIS]);
            // bezpečná chvíľa: zápis z pamäte na kartu a štartér
            crate::aktualizacia::zapis_do(&karta, &st).unwrap();
            assert_eq!(stav_karty(&karta).skusana.as_deref(), Some("bbb2222"));
            for (cesta, data) in &subory {
                assert!(std::fs::read(na_karte(&karta.join("bbb2222"), cesta)).unwrap() == *data, "{cesta}");
            }
            let rezim = crate::aktualizacia::starter_v_priecinku(&karta, &pamat);
            assert_eq!(rezim.as_deref(), Some("skuska bbb2222 1"), "po reštarte rovno nová verzia na skúške");
            // verzia už je na karte – ďalšie stiahnutie do pamäte nič nesťahuje
            v_pamati = None;
            let mut zdroj = Miestny {
                g: &g,
                znacka: kanal::ZNACKA_SKUSKA,
                prestavky: &[],
                tls_chyba: None,
                odpoved: false,
            };
            let _ = g.vezmi_mena();
            let r = kolo(
                &mut zdroj,
                &kluc,
                &Krabicka { arch: crate::aktualizacia::arch(), ..KRABICKA },
                &mut nic,
                &mut || true,
                &mut || true,
                &mut |v, stiahni| {
                    crate::aktualizacia::stiahni_do_pamate_z(&karta, v, stiahni).map(|s| s.is_none())
                },
            );
            assert_eq!(r, Vysledok::Pripravena("bbb2222".into()));
            assert_eq!(g.vezmi_mena(), [kanal::STAV, kanal::PODPIS], "súbory sa nesťahujú");
            assert!(v_pamati.is_none());
            let _ = std::fs::remove_dir_all(&karta);
            let _ = std::fs::remove_dir_all(&pamat);
        }

        /// Čo nesedí, sa neinštaluje a na „kartu“ sa nezapíše nič: vydanie nie je (404), zlý alebo chýbajúci podpis,
        /// cudzí kľúč, zlý BLAKE3, väčší aj menší súbor, chýbajúci súbor, staršia alebo rovnaká verzia.
        #[test]
        fn kanal_cela_cesta_odmietne_a_nic_nezapise() {
            let g = MiestnyGitHub::spusti();
            let (tajny, kluc) = par_klucov();
            let karta = docasny("karta-odmietne");
            let subory = subory_balika(2, 200_000);
            let init = kanal::subor_vydania("klic", crate::aktualizacia::arch(), "init");
            let dlzka = |_: usize| Ako::Dlzka;
            let kolo_v = |znacka: &str| {
                let r = kolo_proti(&g, znacka, &kluc, &karta, &mut || true, true);
                assert!(!karta.exists(), "{znacka}: na karte nesmie byť nič ({r:?})");
                (r, g.vezmi_mena())
            };
            // vydanie zatiaľ nie je (stav dnes – 404): jedna malá požiadavka, nič sa nemení
            assert_eq!(kolo_v(kanal::ZNACKA), (Vysledok::NieJe, vec![kanal::STAV.to_string()]));
            let len_stav_a_podpis = vec![kanal::STAV.to_string(), kanal::PODPIS.to_string()];
            // stav zmenený po podpise (jeden znak)
            vydaj(&g, "zly-podpis", &tajny, ("bbb2222", 2000), &subory, &dlzka);
            g.zmen("zly-podpis", kanal::STAV, |f| {
                let t = String::from_utf8(f.data.clone()).unwrap();
                assert!(t.contains("cas=2000"));
                f.data = t.replace("cas=2000", "cas=2001").into_bytes();
            });
            let (r, mena) = kolo_v("zly-podpis");
            assert!(matches!(&r, Vysledok::Odmietnute(e) if e.contains("✗")), "{r:?}");
            assert_eq!(mena, len_stav_a_podpis, "súbory balíka sa ani nesťahujú");
            // vydanie podpísané iným kľúčom
            let (cudzi, _) = par_klucov();
            vydaj(&g, "cudzi-kluc", &cudzi, ("bbb2222", 2000), &subory, &dlzka);
            let (r, mena) = kolo_v("cudzi-kluc");
            assert!(matches!(&r, Vysledok::Odmietnute(e) if e.contains("✗")), "{r:?}");
            assert_eq!(mena, len_stav_a_podpis);
            // podpis vo vydaní chýba
            vydaj(&g, "bez-podpisu", &tajny, ("bbb2222", 2000), &subory, &dlzka);
            g.zmaz("bez-podpisu", kanal::PODPIS);
            let (r, mena) = kolo_v("bez-podpisu");
            assert!(matches!(&r, Vysledok::Odmietnute(e) if e.contains("nemá podpis")), "{r:?}");
            assert_eq!(mena, len_stav_a_podpis);
            // súbor rovnakej veľkosti s iným obsahom (jeden bajt)
            vydaj(&g, "zly-blake3", &tajny, ("bbb2222", 2000), &subory, &dlzka);
            g.zmen("zly-blake3", &init, |f| f.data[100_000] ^= 1);
            let (r, mena) = kolo_v("zly-blake3");
            assert!(matches!(&r, Vysledok::Odmietnute(e) if e.contains("BLAKE3")), "{r:?}");
            assert_eq!(
                mena,
                [kanal::STAV, kanal::PODPIS, init.as_str()],
                "po zlom súbore sa ďalšie nesťahujú"
            );
            // súbor väčší, ako hovorí stav (napr. z inej verzie) – s dĺžkou aj po kúskoch; a menší
            for (znacka, ako, zmena) in
                [("vacsi", Ako::Dlzka, 1i64), ("vacsi-kusy", Ako::Kusy, 70_000), ("mensi", Ako::Dlzka, -1)]
            {
                vydaj(&g, znacka, &tajny, ("bbb2222", 2000), &subory, &dlzka);
                g.zmen(znacka, &init, |f| {
                    f.data.resize((f.data.len() as i64 + zmena) as usize, 7);
                    f.ako = ako;
                });
                let (r, mena) = kolo_v(znacka);
                assert!(matches!(&r, Vysledok::Odmietnute(e) if e.contains("veľkosť")), "{znacka}: {r:?}");
                assert_eq!(mena.len(), 3, "{znacka}");
            }
            // súbor balíka vo vydaní chýba
            vydaj(&g, "chyba-subor", &tajny, ("bbb2222", 2000), &subory, &dlzka);
            g.zmaz("chyba-subor", &init);
            let (r, _) = kolo_v("chyba-subor");
            assert!(matches!(&r, Vysledok::Odmietnute(e) if e.contains("404")), "{r:?}");
            // rovnaká verzia, starší a rovnaký čas zostavenia – nič nové, súbory sa nesťahujú
            for (znacka, verzia, cas) in
                [("rovnaka", "aaa1111", 3000), ("starsia", "ccc3333", 999), ("cas", "ccc3333", 1000)]
            {
                vydaj(&g, znacka, &tajny, (verzia, cas), &subory, &dlzka);
                let (r, mena) = kolo_v(znacka);
                assert!(matches!(&r, Vysledok::Nic(_)), "{znacka}: {r:?}");
                assert_eq!(mena, len_stav_a_podpis, "{znacka}");
            }
        }

        /// Chyby po ceste nič nepokazia a ďalšia kontrola verziu stiahne: useknuté telo, úložisko odmietne adresu
        /// (403), presmerovanie v slučke, server neodpovedá; film uprostred sťahovania; mimo okna zápisu sa súbory
        /// nesťahujú; verzia, ktorá tu zlyhala, sa nestiahne.
        #[test]
        fn kanal_cela_cesta_chyby_a_prerusenia() {
            let g = MiestnyGitHub::spusti();
            let (tajny, kluc) = par_klucov();
            let karta = docasny("karta-chyby");
            let subory = subory_balika(3, 400_000);
            let arch = crate::aktualizacia::arch();
            let init = kanal::subor_vydania("klic", arch, "init");
            let z = kanal::ZNACKA_SKUSKA;
            vydaj(&g, z, &tajny, ("bbb2222", 2000), &subory, &|_| Ako::Dlzka);
            // spojenie sa zavrie v polovici súboru → chyba siete (skúsi sa o hodinu), na karte nič
            g.zmen(z, &init, |f| f.ako = Ako::Useknute);
            let r = kolo_proti(&g, z, &kluc, &karta, &mut || true, true);
            assert!(
                matches!(&r, Vysledok::Chyba(e) if e.contains(&init) && e.contains("Content-Length")),
                "{r:?}"
            );
            assert!(!karta.exists());
            // úložisko podpísanú adresu odmietne (403)
            g.zmen(z, &init, |f| f.ako = Ako::Odmietnute);
            let r = kolo_proti(&g, z, &kluc, &karta, &mut || true, true);
            assert!(matches!(&r, Vysledok::Chyba(e) if e.contains("403")), "{r:?}");
            assert!(!karta.exists());
            g.zmen(z, &init, |f| f.ako = Ako::Dlzka);
            let _ = g.vezmi_ziadosti();
            // film začal uprostred sťahovania (pred 3. súborom) → prerušené, na karte nič
            let mut volani = 0;
            let r = kolo_proti(
                &g,
                z,
                &kluc,
                &karta,
                &mut || {
                    volani += 1;
                    volani <= 3
                },
                true,
            );
            assert_eq!(r, Vysledok::Prerusene);
            assert_eq!(g.vezmi_mena().len(), 4, "stav, podpis a dva súbory");
            assert!(!karta.exists());
            // mimo okna zápisu na kľúč sa novšia verzia ani nesťahuje (len malý stav a podpis)
            let r = kolo_proti(&g, z, &kluc, &karta, &mut || true, false);
            assert_eq!(r, Vysledok::CakaNaOkno("bbb2222".into()));
            assert_eq!(g.vezmi_mena(), [kanal::STAV, kanal::PODPIS]);
            assert!(!karta.exists());
            // presmerovanie v slučke: klient po 3 presmerovaniach prestane (4 požiadavky)
            let r = kolo_proti(&g, "slucka", &kluc, &karta, &mut || true, true);
            assert!(matches!(&r, Vysledok::Chyba(e) if e.contains("presmerovaní")), "{r:?}");
            assert_eq!(g.vezmi_mena().len(), 4);
            // server spojenie prijme a hneď zavrie (bez odpovede) → chyba siete
            let nemy = TcpListener::bind("127.0.0.1:0").unwrap();
            let mrtvy =
                MiestnyGitHub { web: nemy.local_addr().unwrap().port(), ulozisko: 0, stav: Arc::default() };
            std::thread::spawn(move || nemy.incoming().flatten().for_each(drop));
            let r = kolo_proti(&mrtvy, z, &kluc, &karta, &mut || true, true);
            assert!(matches!(&r, Vysledok::Chyba(e) if e.contains(kanal::STAV)), "{r:?}");
            assert!(!karta.exists());
            // opakovanie pri chybe siete (v KLÍČI po 3 s a 10 s, tu po 1 ms): tri výpadky toho istého súboru po sebe
            // kolo zahodia (tri pokusy), dva prejdú – súbor sa stiahne na tretí pokus a verzia sa zapíše
            let _ = g.vezmi_ziadosti();
            let ms = [Duration::from_millis(1); 2];
            assert_eq!(ms.len(), PRESTAVKY_POKUSOV.len());
            g.zmen(z, &init, |f| f.vypadkov = 3);
            let r = kolo_s_opakovanim(&g, z, &kluc, &karta, &mut || true, true, &ms);
            assert!(matches!(&r, Vysledok::Chyba(e) if e.contains(&init)), "{r:?}");
            assert_eq!(g.vezmi_mena().iter().filter(|m| **m == init).count(), 3, "tri pokusy o súbor");
            assert!(!karta.exists());
            // príliš veľký súbor a 404 sa neopakujú (nie sú to chyby siete)
            g.zmen(z, &init, |f| f.data.push(0));
            let r = kolo_s_opakovanim(&g, z, &kluc, &karta, &mut || true, true, &ms);
            assert!(matches!(&r, Vysledok::Odmietnute(e) if e.contains("veľkosť")), "{r:?}");
            assert_eq!(g.vezmi_mena().iter().filter(|m| **m == init).count(), 1, "bez opakovania");
            g.zmen(z, &init, |f| {
                f.data.pop();
                f.vypadkov = 2;
            });
            let r = kolo_s_opakovanim(&g, z, &kluc, &karta, &mut || true, true, &ms);
            assert_eq!(r, Vysledok::Pripravena("bbb2222".into()));
            assert_eq!(g.vezmi_mena().iter().filter(|m| **m == init).count(), 3, "stiahnutý na tretí pokus");
            // súbor na karte je celý (nie useknutý z prvých pokusov)
            assert!(std::fs::read(karta.join("bbb2222").join("init")).unwrap() == subory[0].1);
            // verzia, ktorá na tejto krabičke zlyhala (stav na karte), sa už nestiahne
            let mut s = stav_karty(&karta);
            s.skusana = None;
            s.zlyhane = vec!["ddd4444".into()];
            std::fs::write(karta.join("stav.txt"), s.do_textu()).unwrap();
            vydaj(&g, z, &tajny, ("ddd4444", 4000), &subory, &|_| Ako::Dlzka);
            let _ = g.vezmi_ziadosti();
            let r = kolo_proti(&g, z, &kluc, &karta, &mut || true, true);
            assert_eq!(r, Vysledok::Zlyhala("ddd4444".into()));
            assert_eq!(g.vezmi_mena(), [kanal::STAV, kanal::PODPIS]);
            assert!(!karta.join("ddd4444").exists());
            let _ = std::fs::remove_dir_all(&karta);
        }

        /// **Skutočný GitHub zdrojom krabičky** ([`GitHub`] – adresa, autority Mozilla, preklad mien systémom; aj
        /// núdzová cesta bez overenia certifikátu) na existujúcom verejnom vydaní `aktualizacia-klic`: súbor cez
        /// presmerovanie na úložisko, chýbajúci súbor a chýbajúce vydanie 404, príliš veľký súbor sa odmietne podľa
        /// `Content-Length` bez sťahovania. Potrebuje priamy internet (počítač vývojára alebo CI).
        #[test]
        #[ignore = "verejný internet: cargo test -p sklenik-klic -- --ignored --nocapture kanal_skutocny_github"]
        fn kanal_skutocny_github() {
            for nudza in [false, true] {
                let mut gh = GitHub::novy("aktualizacia-klic", nudza);
                let t = Instant::now();
                let d =
                    gh.ziskaj("aktualizacia-klic-aarch64.tar.gz", 64 << 20).unwrap().expect("súbor vydania");
                println!(
                    "KANAL_GITHUB nudza={nudza} subor={} B za {:.1} s",
                    d.len(),
                    t.elapsed().as_secs_f64()
                );
                assert!(d.len() > 1 << 20 && d.starts_with(&[0x1f, 0x8b]), "gzip, {} B", d.len());
                assert!(gh.odpoved && gh.tls_chyba.is_none());
                let e = gh.ziskaj("aktualizacia-klic-aarch64.tar.gz", 1000).unwrap_err();
                assert!(e.starts_with(VACSI_AKO_SMIE) && e.contains(&format!("({} B", d.len())), "{e}");
                assert_eq!(gh.ziskaj("taky-subor-vo-vydani-nie-je.txt", 1000), Ok(None));
                let mut nie_je = GitHub::novy("znacka-ktora-na-githube-nie-je", nudza);
                assert_eq!(nie_je.ziskaj(kanal::STAV, kanal::NAJVIAC_STAV_B), Ok(None));
            }
        }

        /// **Ručná skúška celej cesty proti ľubovoľnému serveru** – skutočný klient ([`kolo`], [`ziskaj_z_adresy`],
        /// zápis cestou R264 do priečinka, štartér) proti vydaniu na adrese z prostredia: miestny server, ktorý
        /// napodobňuje GitHub (`nastroje/kanal_github_rozhodca.py` – nezávislý rozhodca), alebo skutočné vydanie na
        /// GitHube (skúška nanečisto skôr, ako sa naň pozrie krabička).
        ///
        /// - `ORCHIDEA_KANAL_ADRESA` – adresa vydania (`https://github.com/tarzanislav/orchidea/releases/download/<značka>`
        ///   alebo `http://127.0.0.1:<port>/tarzanislav/orchidea/releases/download/<značka>`); bez nej sa skúška
        ///   preskočí;
        /// - `ORCHIDEA_KANAL_KLUC` – verejný kľúč vydavateľa šestnástkovo (bez neho kľúč kanála v programe);
        /// - `ORCHIDEA_KANAL_ARCH` – procesor krabičky (bez neho procesor tohto počítača). Balík pre iný procesor, ako
        ///   má tento počítač, sa stiahne a overí (podpis, veľkosti, BLAKE3), ale nezapíše – zápis je cesta R264 len
        ///   pre vlastný procesor;
        /// - `ORCHIDEA_KANAL_VERZIA`, `ORCHIDEA_KANAL_CAS` – bežiaca verzia a čas jej zostavenia (bez nich `aaa1111`
        ///   a 1 – novšie je každé vydanie);
        /// - `ORCHIDEA_KANAL_KARTA` – priečinok aktualizácie „na karte“ (bez neho dočasný, po skúške sa zmaže);
        /// - `ORCHIDEA_KANAL_KOREN` – koreňová autorita namiesto zoznamu Mozilla (súbor DER) a
        ///   `ORCHIDEA_KANAL_PREKLAD` – `meno=adresa,meno=adresa` (preklad mien bez DNS): HTTPS cez sprostredkovateľa
        ///   skúšobného prostredia;
        /// - `ORCHIDEA_KANAL_OCAKAVANE` – slovo výsledku, ktoré má vyjsť (`pripravena`, `odmietnute`, `nic`, `nie_je`,
        ///   `chyba`, `zlyhala`); bez neho skúška výsledok len vypíše;
        /// - `ORCHIDEA_KANAL_SUBOR` – súbor, ktorý sa z adresy stiahne navyše sám (veľkosť a SHA-256 do výpisu).
        #[test]
        #[ignore = "ručná skúška: ORCHIDEA_KANAL_ADRESA=… cargo test -p sklenik-klic -- --ignored --nocapture kanal_proti_serveru"]
        fn kanal_proti_serveru() {
            struct Server<'a> {
                zaklad: &'a str,
                overenie: &'a dyn orchidea_siet::tls::Overovac,
                preklad: &'a [(String, IpAddr)],
                tls_chyba: Option<String>,
                odpoved: bool,
                /// súbor, jeho veľkosť (`None` = 404) alebo chyba, čas
                stiahnute: Vec<(String, Result<Option<usize>, String>, Duration)>,
            }
            impl Zdroj for Server<'_> {
                fn ziskaj(&mut self, subor: &str, najviac: usize) -> Result<Option<Vec<u8>>, String> {
                    use orchidea_siet::http;
                    let preklad = self.preklad;
                    let mut preloz = |meno: &str| -> Result<Vec<IpAddr>, http::Chyba> {
                        match preklad.iter().find(|(m, _)| m == meno) {
                            Some((_, adresa)) => Ok(vec![*adresa]),
                            None => http::preloz_systemom(meno).map_err(http::Chyba::Spojenie),
                        }
                    };
                    let t = Instant::now();
                    let r = ziskaj_z_adresy(
                        &format!("{}/{subor}", self.zaklad),
                        najviac,
                        self.overenie,
                        &mut preloz,
                        &mut self.tls_chyba,
                        &mut self.odpoved,
                    );
                    let velkost = r.as_ref().map(|d| d.as_ref().map(Vec::len)).map_err(String::clone);
                    self.stiahnute.push((subor.to_string(), velkost, t.elapsed()));
                    r
                }
            }
            let env = |k: &str| std::env::var(k).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
            let Some(zaklad) = env("ORCHIDEA_KANAL_ADRESA") else {
                println!("KANAL_SKUSKA preskočená – chýba ORCHIDEA_KANAL_ADRESA");
                return;
            };
            // „<P-384>,<SLH-DSA>“ šestnástkovo; bez premennej kľúče v programe
            let kluc_env = env("ORCHIDEA_KANAL_KLUC");
            let kluc = kluc_env.as_deref().and_then(|k| k.split_once(',')).map_or(
                *kanal::KLUCE,
                |(p384, slhdsa)| {
                    Kluce::len_hlavne(&VerejneKluce { p384: p384.trim(), slhdsa: slhdsa.trim() })
                },
            );
            let nas_arch = crate::aktualizacia::arch();
            let arch = env("ORCHIDEA_KANAL_ARCH").unwrap_or_else(|| nas_arch.to_string());
            let verzia = env("ORCHIDEA_KANAL_VERZIA").unwrap_or_else(|| "aaa1111".into());
            let cas = env("ORCHIDEA_KANAL_CAS").and_then(|c| c.parse().ok()).unwrap_or(1u64);
            let (karta, docasna) = match env("ORCHIDEA_KANAL_KARTA") {
                Some(k) => (PathBuf::from(k), false),
                None => (docasny("rucna"), true),
            };
            let preklad: Vec<(String, IpAddr)> = env("ORCHIDEA_KANAL_PREKLAD")
                .unwrap_or_default()
                .split(',')
                .filter_map(|p| {
                    let (meno, adresa) = p.split_once('=')?;
                    Some((meno.trim().to_ascii_lowercase(), adresa.trim().parse().ok()?))
                })
                .collect();
            let teraz = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64);
            let overenie = match env("ORCHIDEA_KANAL_KOREN") {
                Some(c) => {
                    let der = std::fs::read(&c).unwrap_or_else(|e| panic!("{c}: {e}"));
                    orchidea_siet::x509::Overenie::nove(std::slice::from_ref(&der), teraz).0
                }
                None => orchidea_siet::x509::Overenie::mozilla(teraz).0,
            };
            let mut zdroj = Server {
                zaklad: zaklad.trim_end_matches('/'),
                overenie: &overenie,
                preklad: &preklad,
                tls_chyba: None,
                odpoved: false,
                stiahnute: Vec::new(),
            };
            // jeden súbor z adresy sám (napr. veľký súbor existujúceho vydania): veľkosť a SHA-256 na porovnanie
            // s údajom GitHubu; príliš veľký súbor sa odmietne podľa Content-Length bez sťahovania
            if let Some(subor) = env("ORCHIDEA_KANAL_SUBOR") {
                use orchidea_kryptografia::Odtlacok as _;
                let t = Instant::now();
                let d = zdroj.ziskaj(&subor, 256 << 20).unwrap().expect("súbor na adrese nie je (404)");
                let sha: String =
                    orchidea_kryptografia::sha2::Sha256::z(&d).iter().map(|b| format!("{b:02x}")).collect();
                println!(
                    "KANAL_SKUSKA sam subor={subor} {} B za {:.1} s sha256={sha}",
                    d.len(),
                    t.elapsed().as_secs_f64()
                );
                let e = zdroj.ziskaj(&subor, 1000).unwrap_err();
                assert!(e.starts_with(VACSI_AKO_SMIE), "{e}");
            }
            let zapis = arch == nas_arch;
            let mut overene = None;
            let t = Instant::now();
            let v = kolo(
                &mut zdroj,
                &kluc,
                &Krabicka { arch: &arch, verzia: &verzia, cas, ..KRABICKA },
                &mut nic,
                &mut || true,
                &mut || true,
                &mut |v, stiahni| {
                    if zapis {
                        return crate::aktualizacia::priprav_z_kanala_do(&karta, v, stiahni);
                    }
                    // balík pre iný procesor: len stiahnuť a overiť (podpis už sedí; veľkosti a BLAKE3 overí sťahovanie)
                    let st = stiahni()?;
                    overene = Some((st.subory.len(), st.balik.spolu()));
                    Ok(true)
                },
            );
            for (subor, r, trvanie) in &zdroj.stiahnute {
                println!("KANAL_SKUSKA subor={subor} {r:?} {:.2} s", trvanie.as_secs_f64());
            }
            let slovo = match &v {
                Vysledok::NieJe => "nie_je",
                Vysledok::Nic(_) => "nic",
                Vysledok::Odmietnute(_) => "odmietnute",
                Vysledok::Pripravena(_) => "pripravena",
                Vysledok::Zlyhala(_) => "zlyhala",
                Vysledok::Chyba(_) => "chyba",
                Vysledok::Prerusene => "prerusene",
                Vysledok::CakaNaOkno(_) => "caka_na_okno",
                Vysledok::Stiahnuta(_) => "stiahnuta",
            };
            println!(
                "KANAL_SKUSKA vysledok={slovo} {v:?} za {:.1} s (procesor {arch}, bežiaca verzia {verzia}, čas {cas}, \
                 chyba certifikátu {:?})",
                t.elapsed().as_secs_f64(),
                zdroj.tls_chyba
            );
            if let Vysledok::Pripravena(nova) = &v {
                if zapis {
                    let s = stav_karty(&karta);
                    let pamat = docasny("rucna-pamat");
                    let rezim = crate::aktualizacia::starter_v_priecinku(&karta, &pamat);
                    println!(
                        "KANAL_SKUSKA karta={} skusana={:?} štartér={rezim:?}",
                        karta.display(),
                        s.skusana
                    );
                    assert_eq!(s.skusana.as_deref(), Some(nova.as_str()));
                    if s.pokusov == 0 {
                        assert_eq!(rezim, Some(format!("skuska {nova} 1")));
                    }
                    let _ = std::fs::remove_dir_all(&pamat);
                } else if let Some((pocet, bajtov)) = overene {
                    println!(
                        "KANAL_SKUSKA overené bez zápisu: {pocet} súborov, {bajtov} B (balík pre {arch}, tento počítač \
                         {nas_arch})"
                    );
                }
            }
            if let Some(ocakavane) = env("ORCHIDEA_KANAL_OCAKAVANE") {
                assert_eq!(slovo, ocakavane, "{v:?}");
            }
            if docasna {
                let _ = std::fs::remove_dir_all(&karta);
            }
        }
    }
}

//! **Stav krabičky** (H242, vlastník 12. 12. 2026 11:07) – obrazovka z panelu Systém na Domove: **štatistiky**
//! krabičky (meno, doska, verzia systému, čas od štartu, teplota a cieľ strážcu, vyťaženie a takt procesora, pamäť
//! RAM, voľné miesto na karte a USB, sieť, obraz HDMI, cesta zvuku, posledná aktualizácia) a **graf teploty**
//! (a keď sa zmestí, aj vyťaženia) za posledné hodiny od štartu – vzorka raz za minútu.
//!
//! Údaje zbiera hostiteľ (KLÍČ) – obrazovka nič nečíta ani nemeria, len kreslí ([`UdajeStavu`]). **Chladný systém:**
//! obrazovka nemá časovač; hostiteľ pošle nové údaje najviac raz za 10 s a len kým je otvorená
//! ([`StavKrabicky::nastav_udaje`] povie, či sa obraz zmenil – rovnaké údaje sa nekreslia znova). Späť, Domov aj OK
//! obrazovku zavrú.
//!
//! Rozloženie podľa vzoru Nastavení (H170): **hustá stupnica** ([`StupnicaTv::husta`]), nadpis v ploche grafiky,
//! vľavo panel so štatistikami (riadok = názov vľavo, hodnota vpravo; čo sa nezmestí, skráti sa „…“; riadky, ktoré
//! sa nezmestia na výšku, sa vynechajú od konca – poradie je podľa dôležitosti), vpravo panel s grafmi. Pri úzkej
//! ploche (veľké písmo) idú grafy pod štatistiky, keď je miesto; inak sa nekreslia.
//!
//! **H410 (vlastník 24. 12. 22:39 – „časť Aktualizácie by som vložil dovnútra Stavu krabičky hneď hore“):** panel
//! Systém na Domove je preč (Stav krabičky je ikona v Aplikáciách); **Aktualizácie** sú hore na obrazovke vlastným
//! panelom cez celú šírku – verzia systému a posledná aktualizácia ([`StavKrabicky::riadky_aktualizacii`]); zo
//! štatistík tieto dva riadky odišli (žiadna duplicita).
//!
//! **Novinky po aktualizácii (C, vlastník 26. 12. 9:55 cez A):** v paneli Aktualizácie tlačidlo **„Čo je nové“**;
//! OK otvorí okno noviniek nad obrazovkou ([`crate::novinky::OknoNoviniek`] – to isté ako z oznamu na Domove): vydania
//! od najnovšieho, OK rozbalí / zbalí, Späť zavrie späť do Stavu ([`OdozvaStavu::Prekreslit`]).
//!
//! **H470 (vlastník 27. 12. 9:33 – „treba tam doplniť tlačidlo nainštalovať, a nie čakať ako čakateľ na dôchodok“):**
//! keď hostiteľ hlási stiahnutú (alebo na kľúči pripravenú) novú verziu ([`UdajeStavu::instalacia`]), vľavo od
//! „Skontrolovať teraz“ je tlačidlo **Nainštalovať teraz** (ešte nestiahnutá: **Stiahnuť a nainštalovať**) so zameraním.
//! OK otvorí krátku otázku ([`crate::otazka`] – „Krabička sa reštartuje a nabehne v novej verzii (asi 1 min).
//! Pokračovať?“, predvolené **Áno**, Zrušiť a Späť ju zavrú); Áno → [`OdozvaStavu::Nainstalovat`] (hostiteľ pošle
//! žiadosť správcovi systému) a v paneli „Pripravujem inštaláciu…“, potom veta výsledku.
//!
//! **Poradie tlačidiel (C, 27. 12.):** zľava „Čo je nové“, (Nainštalovať teraz), „Skontrolovať teraz“ – obe tlačidlá
//! aktualizácie vedľa seba vpravo; ◀ ▶ idú po jednom cez všetky ([`TlacidloStavu`]), na kraji nič.
//!
//! Do grafu ide najviac [`NAJVIAC_VZORIEK`] minútových vzoriek (24 h); hodnoty mimo rozsahu snímača sú medzera,
//! body sa zlúčia na šírku grafu (priemer stĺpca – kreslenie je rovnako drahé pri 1 aj 24 hodinách).

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::novinky::{AkciaNoviniek, OknoNoviniek};
use crate::otazka::Otazka;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_lokalizacia::cislo;
use orchidea_pismo::{DOLE, Farba, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};

const W: f32 = 1920.0;
const H: f32 = 1080.0;
/// Najviac minútových vzoriek v grafe (24 h).
pub const NAJVIAC_VZORIEK: usize = 24 * 60;
/// Najkratší úsek grafu (min) – prvých pár minút po štarte nie je roztiahnutých cez celú šírku.
pub const NAJKRATSI_USEK_MIN: usize = 60;
/// Hodnoty teploty, ktoré snímač naozaj dá (°C); mimo = chyba čítania → medzera v grafe.
pub const ROZSAH_SNIMACA: (f32, f32) = (-40.0, 150.0);

/// Úložisko v riadku voľného miesta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhUloziska {
    /// karta SD (alebo spúšťací USB kľúč X96 – nosič systému)
    Karta,
    /// pripojené USB zariadenie (kľúč, pevný disk)
    Usb,
}

/// Voľné miesto na úložisku (bajty).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ulozisko {
    pub druh: DruhUloziska,
    pub volne: u64,
    pub celkom: u64,
}

/// Sieť: rozhranie, rýchlosť linky, pripojenie a lokálna adresa (len na obrazovku – hostiteľ ju nepíše do denníka).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SietStavu {
    pub wifi: bool,
    /// rýchlosť linky (Mb/s) – len kábel
    pub rychlost_mbs: Option<u32>,
    pub pripojene: bool,
    pub adresa: Option<String>,
}

/// Obraz HDMI: režim a veľkosť televízora z EDID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObrazStavu {
    pub sirka: u16,
    pub vyska: u16,
    /// obnovovacia frekvencia v tisícinách Hz (59 940 = 59,94 Hz)
    pub mhz: u32,
    /// uhlopriečka televízora v palcoch (z rozmeru v EDID), ak ho EDID má
    pub palcov: Option<u16>,
}

/// Zvolená cesta zvuku filmu (voľba Nastavení).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CestaZvuku {
    /// automaticky podľa televízora (priechod alebo viac kanálov, kde sa smie)
    Automaticky,
    /// vždy stereo
    Stereo,
    /// automaticky bez priechodu (viac kanálov LPCM, inak stereo)
    BezPriechodu,
}

/// Posledná aktualizácia systému.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Aktualizacia {
    /// systém z karty – aktualizácia ešte nebola (alebo hostiteľ nevie)
    #[default]
    ZKarty,
    /// potvrdená aktualizácia (verzia)
    Potvrdena(String),
    /// nová verzia sa ešte overuje na pozadí (H487 – človek ju normálne používa)
    NaSkuske(String),
}

/// **H470:** tlačidlo inštalácie v paneli Aktualizácie (hostiteľ ho dá, keď je čo inštalovať – nikdy počas filmu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstalaciaStavu {
    /// novšia verzia je známa, ešte sa nestiahla – „Stiahnuť a nainštalovať“
    Stiahnut,
    /// verzia je stiahnutá a overená (alebo na kľúči) – „Nainštalovať teraz“
    Nainstalovat,
}

/// Údaje obrazovky – všetko pripraví hostiteľ (KLÍČ). `None` = údaj nie je (riadok sa vynechá).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UdajeStavu {
    /// meno krabičky („02 X96 Max Plus“, ak ho krabička pozná; inak model dosky)
    pub krabicka: String,
    /// doska a procesor (napr. „Amlogic S905X3 · 4 jadrá“ – text od hostiteľa)
    pub doska: String,
    /// verzia systému (dátum a čas zostavenia · odtlačok)
    pub verzia: String,
    pub od_startu_s: Option<u64>,
    pub teplota_c: Option<f32>,
    /// cieľ tepelného strážcu
    pub ciel_c: Option<f32>,
    /// vyťaženie procesora 0–1 (posledná minúta)
    pub vytazenie: Option<f32>,
    pub takt_mhz: Option<u32>,
    /// pamäť RAM: použitá a celková (bajty)
    pub ram: Option<(u64, u64)>,
    pub uloziska: Vec<Ulozisko>,
    pub siet: Option<SietStavu>,
    pub obraz: Option<ObrazStavu>,
    pub zvuk: Option<CestaZvuku>,
    pub aktualizacia: Aktualizacia,
    /// **H470:** tlačidlo inštalácie (`None` – nič na inštaláciu)
    pub instalacia: Option<InstalaciaStavu>,
    /// minútové vzorky teploty od najstaršej (°C; `None` = vzorka chýba)
    pub teploty: Vec<Option<f32>>,
    /// minútové vzorky vyťaženia od najstaršej (0–1)
    pub vytazenia: Vec<Option<f32>>,
}

/// Odozva obrazovky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OdozvaStavu {
    Nic,
    /// zavrieť (Späť, Domov) – hostiteľ ukáže Domov; do H453 aj OK
    Zavriet,
    /// **H453:** OK na tlačidle „Skontrolovať teraz“ – hostiteľ požiada o kontrolu aktualizácie (obrazovka už ukazuje
    /// „Kontrolujem…“ – prekresliť); výsledok vráti [`StavKrabicky::nastav_vysledok_kontroly`]
    Skontrolovat,
    /// **H470:** Áno v otázke Nainštalovať teraz – hostiteľ požiada o inštaláciu (obrazovka ukazuje „Pripravujem
    /// inštaláciu…“ – prekresliť); výsledok príde ako pri kontrole
    Nainstalovat,
    /// **H470, Novinky (C):** zmena na obrazovke (zameranie tlačidla, otázka alebo okno noviniek otvorené či zavreté,
    /// kláves v okne noviniek) – prekresliť
    Prekreslit,
}

/// Zamerané tlačidlo v paneli Aktualizácie (zľava doprava: Novinky, Instalacia – len keď je čo inštalovať, Kontrola).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TlacidloStavu {
    /// „Skontrolovať teraz“ (H453) – zamerané po otvorení, keď nie je čo inštalovať
    #[default]
    Kontrola,
    /// **H470:** „Nainštalovať teraz“ / „Stiahnuť a nainštalovať“ – zamerané, keď prišlo
    Instalacia,
    /// **Novinky (C):** „Čo je nové“ – okno noviniek
    Novinky,
}

/// **H453 (vlastník 25. 12. 15:07):** ručná kontrola aktualizácie na obrazovke – tlačidlo „Skontrolovať teraz“
/// v paneli Aktualizácie, výsledok jednou vetou v riadku pod ním.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum KontrolaAktualizacie {
    /// nič sa nežiadalo (riadok výsledku nie je)
    #[default]
    Nic,
    /// žiadosť odišla, výsledok ešte nie je („Kontrolujem…“; ďalšie OK nič – žiadny druhý beh)
    Bezi,
    /// výsledok – slovo od hostiteľa (`nic`, `nie_je`, `pripravena`, `caka_na_okno`, `chyba_siete`, `teplo` …)
    Vysledok(String),
    /// **H470:** žiadosť o inštaláciu odišla („Pripravujem inštaláciu…“; OK nič)
    Instaluje,
}

/// **H453:** slová výsledku, ktoré majú vlastnú vetu (`stav.kontrola.<slovo>`); iné – všeobecná veta.
pub const SLOVA_KONTROLY: [&str; 13] = [
    "nic",
    "nie_je",
    "pripravena",
    "caka_na_okno",
    "odmietnuta",
    "zlyhala",
    "chyba_siete",
    "prerusena",
    "teplo",
    "vypnute",
    // H470
    "stiahnuta",
    "instaluje",
    // H482: Nainštalovať teraz – reštart nezačal, prebieha iný reštart
    "caka_na_restart",
];
/// **H453:** kľúče viet k [`SLOVA_KONTROLY`] (v tom istom poradí).
const KLUCE_KONTROLY: [&str; 13] = [
    "stav.kontrola.nic",
    "stav.kontrola.nie_je",
    "stav.kontrola.pripravena",
    "stav.kontrola.caka_na_okno",
    "stav.kontrola.odmietnuta",
    "stav.kontrola.zlyhala",
    "stav.kontrola.chyba_siete",
    "stav.kontrola.prerusena",
    "stav.kontrola.teplo",
    "stav.kontrola.vypnute",
    "stav.kontrola.stiahnuta",
    "stav.kontrola.instaluje",
    "stav.kontrola.caka_na_restart",
];

/// Rozloženie (body 1920 × 1080).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rozlozenie {
    /// účarie nadpisu obrazovky
    nadpis: f32,
    /// **H410:** panel Aktualizácie hore cez celú šírku
    aktualizacie: Obdlznik,
    statistiky: Obdlznik,
    /// panel grafov (`None` = nezmestí sa)
    grafy: Option<Obdlznik>,
    /// vnútorný okraj panelov
    p: f32,
    /// výška riadku štatistík
    riadok: f32,
}

/// Obrazovka **Stav krabičky**.
#[derive(Debug, Clone)]
pub struct StavKrabicky {
    stupnica: StupnicaTv,
    /// stupnica Domova (bežná) – pre okno noviniek, ako na Domove
    stupnica_domova: StupnicaTv,
    udaje: UdajeStavu,
    /// **H453:** ručná kontrola aktualizácie
    kontrola: KontrolaAktualizacie,
    /// **Novinky (C), H470:** zamerané tlačidlo a okno noviniek (keď je otvorené)
    zamerane: TlacidloStavu,
    novinky: Option<OknoNoviniek>,
    /// **H470:** otvorená otázka „Nainštalovať novú verziu?“ – zamerané tlačidlo (0 = Áno, 1 = Zrušiť)
    potvrdenie: Option<usize>,
}

/// Bajty na obrazovku: „512 MB“, „3,8 GB“, „1 863 GB“ (desiatkové jednotky ako výrobcovia diskov).
pub fn bajty(b: u64, j: Jazyk) -> String {
    let gb = b as f64 / 1e9;
    if gb >= 100.0 {
        format!("{}\u{a0}GB", cislo(gb, 0, j))
    } else if gb >= 1.0 {
        format!("{}\u{a0}GB", cislo(gb, 1, j))
    } else {
        format!("{}\u{a0}MB", cislo(b as f64 / 1e6, 0, j))
    }
}

/// Čas od štartu: „12 min“, „3 h 12 min“, „2 d 4 h“.
pub fn trvanie(s: u64) -> String {
    let (d, h, m) = (s / 86_400, s % 86_400 / 3600, s % 3600 / 60);
    if d > 0 {
        format!("{d}\u{a0}d {h}\u{a0}h")
    } else if h > 0 {
        format!("{h}\u{a0}h {m}\u{a0}min")
    } else {
        format!("{m}\u{a0}min")
    }
}

fn stupne(t: f32, j: Jazyk) -> String {
    format!("{}\u{a0}°C", cislo(t as f64, 0, j))
}

/// Hodnota v rozsahu snímača (inak medzera).
fn platna_teplota(t: Option<f32>) -> Option<f32> {
    t.filter(|t| t.is_finite() && (ROZSAH_SNIMACA.0..=ROZSAH_SNIMACA.1).contains(t))
}

fn platne_vytazenie(v: Option<f32>) -> Option<f32> {
    v.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0))
}

/// **Body grafu** (body obrazovky) pre minútové vzorky `hodnoty` (od najstaršej) v obdĺžniku `o`: posledná vzorka
/// pri pravom okraji („teraz“), šírka = najmenej [`NAJKRATSI_USEK_MIN`] minút (krátky beh začína vpravo); hodnoty
/// v rozsahu `rozsah` (mimo sa prilepia na okraj grafu). Vzorky sa zlúčia na najviac `o.w / 2` stĺpcov (priemer
/// platných vzoriek stĺpca); stĺpec bez platnej vzorky (`None`, NaN) preruší čiaru. Vráti súvislé úseky (úsek
/// s jedným bodom = osamotená vzorka – kreslí sa bodom).
pub fn body_grafu(hodnoty: &[Option<f32>], rozsah: (f32, f32), o: Obdlznik) -> Vec<Vec<(f32, f32)>> {
    let h = &hodnoty[hodnoty.len().saturating_sub(NAJVIAC_VZORIEK)..];
    let n = h.len();
    if n == 0 || o.w.is_nan() || o.h.is_nan() || o.w <= 0.0 || o.h <= 0.0 {
        return Vec::new();
    }
    let usek = n.max(NAJKRATSI_USEK_MIN);
    let stlpcov = ((o.w / 2.0) as usize).clamp(1, usek);
    // súčet a počet platných vzoriek, počet všetkých vzoriek stĺpca
    let mut stlpce = vec![(0.0f64, 0usize, 0usize); stlpcov];
    for (i, v) in h.iter().enumerate() {
        let c = ((usek - n + i) * stlpcov / usek).min(stlpcov - 1);
        stlpce[c].2 += 1;
        if let Some(x) = v.filter(|x| x.is_finite()) {
            stlpce[c].0 += x as f64;
            stlpce[c].1 += 1;
        }
    }
    let (lo, hi) = (rozsah.0.min(rozsah.1), rozsah.0.max(rozsah.1));
    let span = (hi - lo).max(1e-6);
    let mut useky: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut v_useku = false;
    for (c, &(sucet, platnych, vsetkych)) in stlpce.iter().enumerate() {
        if vsetkych == 0 {
            // pred začiatkom údajov (krátky beh)
            continue;
        }
        if platnych == 0 {
            v_useku = false;
            continue;
        }
        let hodnota = (sucet / platnych as f64) as f32;
        let x = if stlpcov == 1 { o.x + o.w } else { o.x + o.w * c as f32 / (stlpcov - 1) as f32 };
        let y = o.y + o.h - ((hodnota - lo) / span).clamp(0.0, 1.0) * o.h;
        if !v_useku {
            useky.push(Vec::new());
            v_useku = true;
        }
        if let Some(u) = useky.last_mut() {
            u.push((x, y));
        }
    }
    useky
}

/// Rozsah osi teploty: od zaokrúhleného minima po maximum (aj cieľ strážcu) na násobky 5 °C, najmenej 10 °C.
pub fn rozsah_teploty(hodnoty: &[Option<f32>], ciel: Option<f32>) -> (f32, f32) {
    let platne = hodnoty.iter().filter_map(|t| platna_teplota(*t)).chain(platna_teplota(ciel));
    let (mut lo, mut hi) = platne.fold((f32::MAX, f32::MIN), |(a, b), t| (a.min(t), b.max(t)));
    if lo > hi {
        (lo, hi) = (30.0, 60.0);
    }
    let lo = (lo / 5.0).floor() * 5.0;
    let hi = ((hi / 5.0).ceil() * 5.0).max(lo + 10.0);
    (lo, hi)
}

impl StavKrabicky {
    /// Nová obrazovka – `st` je stupnica Domova (obrazovka si vezme hustú ako Nastavenia).
    pub fn nova(st: StupnicaTv, u: UdajeStavu) -> StavKrabicky {
        let zamerane =
            if u.instalacia.is_some() { TlacidloStavu::Instalacia } else { TlacidloStavu::Kontrola };
        StavKrabicky {
            stupnica: st.husta(),
            stupnica_domova: st,
            udaje: u,
            kontrola: KontrolaAktualizacie::Nic,
            zamerane,
            novinky: None,
            potvrdenie: None,
        }
    }

    /// **H470:** je zameranie na tlačidle inštalácie (skúšky)?
    pub fn zamerane_na_instalacii(&self) -> bool {
        self.zamerane == TlacidloStavu::Instalacia && self.udaje.instalacia.is_some()
    }

    /// **H470:** otázka „Nainštalovať novú verziu?“ – `Some(zamerané tlačidlo)` (0 = Áno), keď je otvorená.
    pub fn potvrdenie(&self) -> Option<usize> {
        self.potvrdenie
    }

    /// **H470:** panel otázky pred inštaláciou (texty v jazyku `j`; predvolené Áno).
    pub fn otazka_instalacie(&self, j: Jazyk) -> Option<Otazka> {
        let z = self.potvrdenie?;
        Some(Otazka::nova(
            self.stupnica,
            texty::text(j, "stav.instalacia.nadpis").to_string(),
            vec![texty::text(j, "stav.instalacia.text").to_string()],
            vec![
                texty::text(j, "stav.instalacia.ano").to_string(),
                texty::text(j, "stav.instalacia.zrusit").to_string(),
            ],
            z,
        ))
    }

    /// **H453:** stav ručnej kontroly aktualizácie.
    pub fn kontrola(&self) -> &KontrolaAktualizacie {
        &self.kontrola
    }

    /// **H453:** výsledok ručnej kontroly od hostiteľa (slovo); `true` = obraz sa zmenil (prekresliť).
    pub fn nastav_vysledok_kontroly(&mut self, slovo: &str) -> bool {
        let novy = KontrolaAktualizacie::Vysledok(slovo.trim().to_string());
        if self.kontrola == novy {
            return false;
        }
        self.kontrola = novy;
        true
    }

    /// **H453:** veta ručnej kontroly na obrazovku (kľúč textu z katalógu) – `None`, kým sa nežiadalo.
    pub fn veta_kontroly(&self) -> Option<&'static str> {
        match &self.kontrola {
            KontrolaAktualizacie::Nic => None,
            KontrolaAktualizacie::Bezi => Some("stav.kontrola.bezi"),
            KontrolaAktualizacie::Instaluje => Some("stav.instalacia.bezi"),
            KontrolaAktualizacie::Vysledok(s) => Some(
                SLOVA_KONTROLY
                    .iter()
                    .zip(KLUCE_KONTROLY)
                    .find(|(x, _)| **x == s.as_str())
                    .map_or("stav.kontrola.ine", |(_, k)| k),
            ),
        }
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    pub fn udaje(&self) -> &UdajeStavu {
        &self.udaje
    }

    /// Nové údaje od hostiteľa; `true` = obraz sa zmenil (prekresliť). Porovnáva sa to, čo je na obrazovke:
    /// texty riadkov a vzorky grafov (bit po bite – aj NaN), nie surové hodnoty (desatiny, ktoré sa nezobrazia,
    /// obrazovku neprekreslia).
    pub fn nastav_udaje(&mut self, u: UdajeStavu) -> bool {
        let bity = |v: &[Option<f32>]| v.iter().map(|x| x.map(f32::to_bits)).collect::<Vec<_>>();
        let grafy = bity(&u.teploty) == bity(&self.udaje.teploty)
            && bity(&u.vytazenia) == bity(&self.udaje.vytazenia)
            && platna_teplota(u.ciel_c).map(f32::to_bits)
                == platna_teplota(self.udaje.ciel_c).map(f32::to_bits);
        let pred = (self.riadky(Jazyk::Sk), self.riadky_aktualizacii(Jazyk::Sk), self.udaje.instalacia);
        // H470: tlačidlo inštalácie prišlo (prvý raz) – zameranie naň; zmizlo – zameranie a otázka preč
        if self.udaje.instalacia.is_none() && u.instalacia.is_some() {
            self.zamerane = TlacidloStavu::Instalacia;
        }
        if u.instalacia.is_none() {
            if self.zamerane == TlacidloStavu::Instalacia {
                self.zamerane = TlacidloStavu::Kontrola;
            }
            self.potvrdenie = None;
        }
        self.udaje = u;
        // pod oknom noviniek (clona) sa zmena nekreslí – Stav sa nakreslí celý po zavretí okna (chladný systém)
        !(grafy
            && pred == (self.riadky(Jazyk::Sk), self.riadky_aktualizacii(Jazyk::Sk), self.udaje.instalacia))
            && self.novinky.is_none()
    }

    /// Zamerané tlačidlo v paneli Aktualizácie.
    pub fn zamerane(&self) -> TlacidloStavu {
        self.zamerane
    }

    /// **Novinky (C):** okno noviniek, keď je otvorené.
    pub fn novinky(&self) -> Option<&OknoNoviniek> {
        self.novinky.as_ref()
    }

    /// Tlačidlá panela Aktualizácie zľava doprava (inštalácia len keď ju hostiteľ hlási).
    fn poradie_tlacidiel(&self) -> Vec<TlacidloStavu> {
        let mut v = vec![TlacidloStavu::Novinky];
        if self.udaje.instalacia.is_some() {
            v.push(TlacidloStavu::Instalacia);
        }
        v.push(TlacidloStavu::Kontrola);
        v
    }

    /// Kláves ovládača. **H453:** OK na „Skontrolovať teraz“ – počas kontroly nič (žiadny druhý beh); Späť a Domov
    /// zavrú. ◀ ▶ posúvajú zameranie po jednom tlačidle (na kraji nič). **Novinky (C):** OK na „Čo je nové“ otvorí
    /// okno noviniek – kým je otvorené, klávesy idú doň (Späť ho zavrie späť do Stavu). **H470:** OK na tlačidle
    /// inštalácie otvorí otázku (predvolené Áno); v otázke ◀ ▶ ▲ ▼ prepínajú Áno/Zrušiť, OK vyberie, Späť a Domov ju
    /// zavrú (obrazovka ostane).
    pub fn kluc(&mut self, k: Kluc) -> OdozvaStavu {
        let bezi = matches!(self.kontrola, KontrolaAktualizacie::Bezi | KontrolaAktualizacie::Instaluje);
        if let Some(z) = self.potvrdenie {
            return match k {
                Kluc::Spat | Kluc::Domov => {
                    self.potvrdenie = None;
                    OdozvaStavu::Prekreslit
                }
                Kluc::Vlavo | Kluc::Vpravo | Kluc::Hore | Kluc::Dole => {
                    self.potvrdenie = Some(1 - z.min(1));
                    OdozvaStavu::Prekreslit
                }
                Kluc::Ok => {
                    self.potvrdenie = None;
                    if z == 0 && !bezi {
                        self.kontrola = KontrolaAktualizacie::Instaluje;
                        OdozvaStavu::Nainstalovat
                    } else {
                        OdozvaStavu::Prekreslit
                    }
                }
                _ => OdozvaStavu::Nic,
            };
        }
        if let Some(okno) = self.novinky.as_mut() {
            return match okno.kluc(k) {
                AkciaNoviniek::Nic => OdozvaStavu::Nic,
                AkciaNoviniek::Prekresli => OdozvaStavu::Prekreslit,
                AkciaNoviniek::Zavriet => {
                    self.novinky = None;
                    OdozvaStavu::Prekreslit
                }
            };
        }
        let poradie = self.poradie_tlacidiel();
        let i = poradie.iter().position(|t| *t == self.zamerane).unwrap_or(poradie.len() - 1);
        match k {
            Kluc::Spat | Kluc::Domov => OdozvaStavu::Zavriet,
            Kluc::Vlavo if i > 0 => {
                self.zamerane = poradie[i - 1];
                OdozvaStavu::Prekreslit
            }
            Kluc::Vpravo if i + 1 < poradie.len() => {
                self.zamerane = poradie[i + 1];
                OdozvaStavu::Prekreslit
            }
            Kluc::Ok if poradie[i] == TlacidloStavu::Novinky => {
                self.novinky = Some(OknoNoviniek::vsetky(1));
                OdozvaStavu::Prekreslit
            }
            Kluc::Ok if bezi => OdozvaStavu::Nic,
            Kluc::Ok if poradie[i] == TlacidloStavu::Instalacia => {
                self.potvrdenie = Some(0);
                OdozvaStavu::Prekreslit
            }
            Kluc::Ok => {
                self.kontrola = KontrolaAktualizacie::Bezi;
                OdozvaStavu::Skontrolovat
            }
            _ => OdozvaStavu::Nic,
        }
    }

    /// Riadky štatistík (kľúč názvu, hodnota) v poradí dôležitosti – len údaje, ktoré hostiteľ dal.
    pub fn riadky(&self, j: Jazyk) -> Vec<(&'static str, String)> {
        let u = &self.udaje;
        let mut v: Vec<(&'static str, String)> = Vec::new();
        let z = |a: &str, b: &str| texty::text_s(j, "stav.z", &[("a", a), ("b", b)]);
        if !u.krabicka.trim().is_empty() {
            v.push(("stav.krabicka", u.krabicka.trim().to_string()));
        }
        if !u.doska.trim().is_empty() {
            v.push(("stav.doska", u.doska.trim().to_string()));
        }
        if let Some(s) = u.od_startu_s {
            v.push(("stav.od_startu", trvanie(s)));
        }
        if let Some(t) = platna_teplota(u.teplota_c) {
            let h = match platna_teplota(u.ciel_c) {
                Some(c) => {
                    texty::text_s(j, "stav.teplota_ciel", &[("t", &stupne(t, j)), ("c", &stupne(c, j))])
                }
                None => stupne(t, j),
            };
            v.push(("stav.teplota", h));
        }
        let mut cpu = Vec::new();
        if let Some(x) = platne_vytazenie(u.vytazenie) {
            cpu.push(format!("{}\u{a0}%", cislo(x as f64 * 100.0, 0, j)));
        }
        if let Some(f) = u.takt_mhz.filter(|f| *f > 0) {
            cpu.push(format!("{}\u{a0}MHz", cislo(f as f64, 0, j)));
        }
        if !cpu.is_empty() {
            v.push(("stav.procesor", cpu.join(" · ")));
        }
        if let Some((pouzite, celkom)) = u.ram.filter(|(_, c)| *c > 0) {
            v.push(("stav.pamat", z(&bajty(pouzite.min(celkom), j), &bajty(celkom, j))));
        }
        for x in &u.uloziska {
            let kl = match x.druh {
                DruhUloziska::Karta => "stav.karta",
                DruhUloziska::Usb => "stav.usb",
            };
            v.push((
                kl,
                texty::text_s(
                    j,
                    "stav.volne",
                    &[("v", &z(&bajty(x.volne.min(x.celkom), j), &bajty(x.celkom, j)))],
                ),
            ));
        }
        if let Some(s) = &u.siet {
            let mut c =
                vec![texty::text(j, if s.wifi { "stav.siet.wifi" } else { "stav.siet.kabel" }).to_string()];
            if let Some(r) = s.rychlost_mbs.filter(|r| *r > 0 && !s.wifi) {
                c.push(format!("{}\u{a0}Mb/s", cislo(r as f64, 0, j)));
            }
            c.push(
                texty::text(j, if s.pripojene { "stav.siet.pripojene" } else { "stav.siet.nepripojene" })
                    .to_string(),
            );
            if let Some(a) = s.adresa.as_deref().filter(|a| s.pripojene && !a.is_empty()) {
                c.push(a.to_string());
            }
            v.push(("stav.siet", c.join(" · ")));
        }
        if let Some(o) = u.obraz {
            let mut c = vec![format!("{}\u{a0}×\u{a0}{}", o.sirka, o.vyska)];
            if o.mhz > 0 {
                let hz = o.mhz as f64 / 1000.0;
                let des = if (hz - hz.round()).abs() < 0.005 { 0 } else { 2 };
                c.push(format!("{}\u{a0}Hz", cislo(hz, des, j)));
            }
            if let Some(p) = o.palcov.filter(|p| *p > 0) {
                c.push(texty::text_s(j, "stav.obraz.tv", &[("palcov", &p.to_string())]));
            }
            v.push(("stav.obraz", c.join(" · ")));
        }
        if let Some(c) = u.zvuk {
            let kl = match c {
                CestaZvuku::Automaticky => "stav.zvuk.auto",
                CestaZvuku::Stereo => "stav.zvuk.stereo",
                CestaZvuku::BezPriechodu => "stav.zvuk.bez_priechodu",
            };
            v.push(("stav.zvuk", texty::text(j, kl).to_string()));
        }
        v
    }

    /// **H410:** riadky panela Aktualizácie hore na obrazovke (kľúč názvu, hodnota) – verzia systému (ak ju hostiteľ
    /// dal) a posledná aktualizácia (vždy); do H410 posledné riadky štatistík.
    pub fn riadky_aktualizacii(&self, j: Jazyk) -> Vec<(&'static str, String)> {
        let u = &self.udaje;
        let mut v: Vec<(&'static str, String)> = Vec::new();
        if !u.verzia.trim().is_empty() {
            v.push(("stav.verzia", u.verzia.trim().to_string()));
        }
        let a = match &u.aktualizacia {
            Aktualizacia::ZKarty => texty::text(j, "stav.aktualizacia.ziadna").to_string(),
            Aktualizacia::Potvrdena(x) => texty::text_s(j, "stav.aktualizacia.potvrdena", &[("v", x)]),
            Aktualizacia::NaSkuske(x) => texty::text_s(j, "stav.aktualizacia.skuska", &[("v", x)]),
        };
        v.push(("stav.aktualizacia", a));
        // H453: výsledok ručnej kontroly jednou vetou
        if let Some(k) = self.veta_kontroly() {
            v.push(("stav.kontrola", texty::text(j, k).to_string()));
        }
        v
    }

    /// **H453:** tlačidlo „Skontrolovať teraz“ (body) – vpravo v riadku nadpisu panela Aktualizácie (skúšky).
    pub fn tlacidlo_kontroly(&self, j: Jazyk) -> Obdlznik {
        let k = Kreslic::novy(16.0, 16.0, 1.0, 0);
        let ro = self.rozlozenie(&k, j);
        self.tlacidlo_v(&k, &ro)
    }

    /// **Novinky (C):** tlačidlo „Čo je nové“ (body) – vľavo od „Skontrolovať teraz“ (skúšky).
    pub fn tlacidlo_noviniek(&self, j: Jazyk) -> Obdlznik {
        let k = Kreslic::novy(16.0, 16.0, 1.0, 0);
        let ro = self.rozlozenie(&k, j);
        self.tlacidlo_noviniek_v(&k, &ro)
    }

    /// „Čo je nové“ je najľavejšie – vľavo od tlačidla inštalácie (keď je), inak od „Skontrolovať teraz“.
    fn tlacidlo_noviniek_v(&self, k: &Kreslic, ro: &Rozlozenie) -> Obdlznik {
        // vlastník 27. 12.: tlačidlo inštalácie je vždy (bez novej verzie šedé) – „Čo je nové“ je vždy vľavo od neho
        let popis = self.popis_instalacie().unwrap_or("stav.instalacia.tlacidlo");
        let vpravo = self.obdlznik_instalacie(k, ro, popis);
        let w = self.sirka_noviniek(k, ro);
        Obdlznik::novy(vpravo.x - self.medzera_tlacidiel() - w, vpravo.y, w, vpravo.h)
    }

    /// Šírka „Čo je nové“ – najširší popis zo všetkých jazykov, najviac štvrtina panela.
    fn sirka_noviniek(&self, k: &Kreslic, ro: &Rozlozenie) -> f32 {
        let st = &self.stupnica;
        let w = Jazyk::VSETKY
            .iter()
            .map(|j| k.sirka(texty::text(*j, "novinky.nadpis"), st.text))
            .fold(0.0, f32::max)
            + 2.0 * st.rozmer(24.0);
        w.min((ro.aktualizacie.w - 2.0 * ro.p) / 4.0)
    }

    /// Medzera medzi tlačidlami panela Aktualizácie (aj s rámikom zamerania na oboch stranách).
    fn medzera_tlacidiel(&self) -> f32 {
        self.stupnica.rozmer(16.0) + 2.0 * RAMIK_TLACIDLA
    }

    fn tlacidlo_v(&self, k: &Kreslic, ro: &Rozlozenie) -> Obdlznik {
        let st = &self.stupnica;
        let a = ro.aktualizacie;
        let h = rozstup_riadkov(st.text) + st.rozmer(12.0);
        // najširší popis zo všetkých jazykov – tlačidlo sa s jazykom nehýbe; najviac polovica panela
        let w = Jazyk::VSETKY
            .iter()
            .map(|j| k.sirka(texty::text(*j, "stav.kontrola.tlacidlo"), st.text))
            .fold(0.0, f32::max)
            + 2.0 * st.rozmer(24.0);
        // Novinky (C), H470: vedľa je „Čo je nové“ (a tlačidlo inštalácie) – najviac tretina panela, s inštaláciou
        // štvrtina (všetky tri sa zmestia, inštalácia dostane zvyšok)
        // vlastník 27. 12.: tlačidlo inštalácie je vidieť vždy (bez novej verzie šedé) – miesto je vždy pre tri
        let podiel = 4.0;
        let w = w.min((a.w - 2.0 * ro.p) / podiel);
        Obdlznik::novy(a.x + a.w - ro.p - RAMIK_TLACIDLA - w, a.y + ro.p + RAMIK_TLACIDLA, w, h)
    }

    /// **H470:** tlačidlo inštalácie (body) – vľavo od „Skontrolovať teraz“ v riadku nadpisu panela Aktualizácie;
    /// `None` – hostiteľ nič na inštaláciu nehlási (skúšky).
    pub fn tlacidlo_instalacie(&self, j: Jazyk) -> Option<Obdlznik> {
        let k = Kreslic::novy(16.0, 16.0, 1.0, 0);
        let ro = self.rozlozenie(&k, j);
        self.tlacidlo_instalacie_v(&k, &ro)
    }

    /// Kľúč popisu tlačidla inštalácie.
    fn popis_instalacie(&self) -> Option<&'static str> {
        self.udaje.instalacia.map(|i| match i {
            InstalaciaStavu::Nainstalovat => "stav.instalacia.tlacidlo",
            InstalaciaStavu::Stiahnut => "stav.instalacia.stiahnut",
        })
    }

    fn tlacidlo_instalacie_v(&self, k: &Kreslic, ro: &Rozlozenie) -> Option<Obdlznik> {
        let popis = self.popis_instalacie()?;
        Some(self.obdlznik_instalacie(k, ro, popis))
    }

    /// Miesto tlačidla inštalácie pre popis `popis` – aj keď nie je čo inštalovať (šedé, vlastník 27. 12.).
    fn obdlznik_instalacie(&self, k: &Kreslic, ro: &Rozlozenie, popis: &str) -> Obdlznik {
        let st = &self.stupnica;
        let b = self.tlacidlo_v(k, ro);
        let a = ro.aktualizacie;
        let medzera = self.medzera_tlacidiel();
        let w = Jazyk::VSETKY.iter().map(|j| k.sirka(texty::text(*j, popis), st.text)).fold(0.0, f32::max)
            + 2.0 * st.rozmer(24.0);
        // najviac po „Čo je nové“ pri ľavom okraji panela (nadpis panela sa skráti – tlačidlo je dôležitejšie)
        let lavy = a.x + ro.p + RAMIK_TLACIDLA + self.sirka_noviniek(k, ro) + medzera;
        let w = w.min(b.x - medzera - lavy).max(0.0);
        Obdlznik::novy(b.x - medzera - w, b.y, w, b.h)
    }

    /// Rozloženie: štatistiky vľavo a grafy vpravo; pri úzkej ploche grafy pod štatistikami alebo vôbec.
    fn rozlozenie(&self, k: &Kreslic, j: Jazyk) -> Rozlozenie {
        let st = &self.stupnica;
        let r = |b: f32| st.rozmer(b);
        let nadpis = st.okraj_y() + HORE * st.nadpis.velkost;
        let (x0, x1) = (st.akcia_x(), W - st.akcia_x());
        let dole = H - st.akcia_y();
        let p = r(28.0).max(TV_P_MIN);
        // H410: Aktualizácie hore – nadpis panela (rezom textu) a riadky, rovnaký riadok ako štatistiky
        let zaklad_riadku = rozstup_riadkov(st.text) + r(12.0);
        let horny = nadpis - DOLE * st.nadpis.velkost + r(24.0);
        let n_akt = self.riadky_aktualizacii(j).len() as f32 + 1.0;
        // H453: riadok nadpisu s tlačidlom „Skontrolovať teraz“ je vyšší o rámik zamerania hore aj dole
        let aktualizacie =
            Obdlznik::novy(x0, horny, x1 - x0, 2.0 * p + n_akt * zaklad_riadku + 2.0 * RAMIK_TLACIDLA);
        let hore = aktualizacie.y + aktualizacie.h + r(24.0);
        let n = self.riadky(j).len().max(1) as f32;
        // riadky sa roztiahnu na výšku plochy (najviac o polovicu) – panel štatistík tak nie je krátky pod nadpisom
        let zaklad = rozstup_riadkov(st.text) + r(12.0);
        let riadok = ((dole - hore - 2.0 * p) / n).clamp(zaklad, 1.5 * zaklad);
        let vyska_stat = 2.0 * p + n * riadok;
        // šírka štatistík: najdlhší názov + hodnota (aspoň 40 %, najviac 55 % plochy)
        let rad = self.riadky(j);
        let najdlhsi = rad
            .iter()
            .map(|(kl, h)| k.sirka(texty::text(j, kl), st.text) + r(32.0) + k.sirka(h, st.text))
            .fold(0.0, f32::max);
        let plocha = x1 - x0;
        let medzera = r(32.0);
        let sirka_stat = (najdlhsi + 2.0 * p).clamp(plocha * 0.40, plocha * 0.60);
        // graf potrebuje aspoň nadpis, 4 riadky osi a popis času
        let min_graf_h = 2.0 * p + 6.0 * rozstup_riadkov(st.popis);
        let min_graf_w = r(480.0);
        if plocha - sirka_stat - medzera >= min_graf_w {
            let h_stat = vyska_stat.min(dole - hore);
            return Rozlozenie {
                nadpis,
                aktualizacie,
                statistiky: Obdlznik::novy(x0, hore, sirka_stat, h_stat),
                grafy: Some(Obdlznik::novy(
                    x0 + sirka_stat + medzera,
                    hore,
                    plocha - sirka_stat - medzera,
                    dole - hore,
                ))
                .filter(|g| g.h >= min_graf_h),
                p,
                riadok,
            };
        }
        // úzka plocha: štatistiky cez celú šírku, grafy pod nimi, keď je miesto
        let h_stat = vyska_stat.min(dole - hore);
        let pod = hore + h_stat + medzera;
        Rozlozenie {
            nadpis,
            aktualizacie,
            statistiky: Obdlznik::novy(x0, hore, plocha, h_stat),
            grafy: Some(Obdlznik::novy(x0, pod, plocha, dole - pod)).filter(|g| g.h >= min_graf_h),
            p,
            riadok,
        }
    }

    /// Kreslí sa graf teploty a pod ním aj vyťaženia? (Skúšky.)
    pub fn grafy(&self, j: Jazyk) -> (bool, bool) {
        // H410: prvé dva panely sú Aktualizácie a štatistiky
        let n = self.panely(j).len().saturating_sub(1);
        (n >= 2, n >= 3)
    }

    /// Panely obrazovky (body 1920 × 1080): štatistiky, graf teploty, graf vyťaženia – každý text okrem nadpisu
    /// obrazovky leží v niektorom z nich (skúšky).
    pub fn panely(&self, j: Jazyk) -> Vec<Obdlznik> {
        let k = Kreslic::novy(16.0, 16.0, 1.0, 0);
        let ro = self.rozlozenie(&k, j);
        let mut v = vec![ro.aktualizacie, ro.statistiky];
        if let Some(g) = ro.grafy {
            v.extend(self.obdlzniky_grafov(g));
        }
        v
    }

    /// Graf teploty a (keď sa zmestí) pod ním graf vyťaženia v ploche `g`.
    fn obdlzniky_grafov(&self, g: Obdlznik) -> Vec<Obdlznik> {
        let st = &self.stupnica;
        let min_h = 2.0 * st.rozmer(28.0).max(TV_P_MIN) + 6.0 * rozstup_riadkov(st.popis);
        let medzera = st.rozmer(24.0);
        if g.h < 2.0 * min_h + medzera {
            return vec![g];
        }
        let h1 = ((g.h - medzera) * 0.58).max(min_h);
        vec![
            Obdlznik::novy(g.x, g.y, g.w, h1),
            Obdlznik::novy(g.x, g.y + h1 + medzera, g.w, g.h - h1 - medzera),
        ]
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        // H470: otázka pred inštaláciou cez celú obrazovku (ako ostatné otázky)
        if let Some(o) = self.otazka_instalacie(v.jazyk) {
            return o.kresli(v, mierka);
        }
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        let ro = self.rozlozenie(&k, j);
        k.text(
            &skrat(&k, texty::text(j, "stav.nadpis"), W - 2.0 * st.okraj_x(), st.nadpis),
            st.okraj_x(),
            ro.nadpis,
            st.nadpis,
            t.text,
        );
        // H410: Aktualizácie hore – nadpis a riadky (názov vľavo, hodnota vpravo)
        let a = ro.aktualizacie;
        prvky_tv::panel(&mut k, t, a.x, a.y, a.w, a.h, None, st.text);
        let riadok_akt = rozstup_riadkov(st.text) + r(12.0);
        let z_riadku =
            |y: f32| y + (riadok_akt - (HORE - DOLE) * st.text.velkost) / 2.0 + HORE * st.text.velkost;
        let vnutri_akt = a.w - 2.0 * ro.p;
        let nadpis_akt = texty::text(j, "aplikacia.aktualizacie");
        // H453: „Skontrolovať teraz“ vpravo v riadku nadpisu; vľavo od neho H470 tlačidlo inštalácie (keď je) a
        // Novinky (C) „Čo je nové“ – zamerané je jedno z nich
        let b = self.tlacidlo_v(&k, &ro);
        let bn = self.tlacidlo_noviniek_v(&k, &ro);
        let mut tlacidla = vec![
            (b, "stav.kontrola.tlacidlo", TlacidloStavu::Kontrola),
            (bn, "novinky.nadpis", TlacidloStavu::Novinky),
        ];
        if let (Some(bi), Some(p)) = (self.tlacidlo_instalacie_v(&k, &ro), self.popis_instalacie()) {
            tlacidla.push((bi, p, TlacidloStavu::Instalacia));
        } else {
            // vlastník 27. 12.: bez novej verzie šedé „Nainštalovať teraz“ – nedá sa naň prejsť ani stlačiť
            let o = self.obdlznik_instalacie(&k, &ro, "stav.instalacia.tlacidlo");
            if o.w > 0.0 {
                let lem = r(3.0).max(2.0);
                k.obdlznik_a(o.x, o.y, o.w, o.h, o.h / 2.0, t.text_vypnuty, 0.5);
                k.obdlznik(
                    o.x + lem,
                    o.y + lem,
                    o.w - 2.0 * lem,
                    o.h - 2.0 * lem,
                    (o.h - 2.0 * lem) / 2.0,
                    t.plocha_vyssia,
                );
                let popis = skrat(&k, texty::text(j, "stav.instalacia.tlacidlo"), o.w - r(24.0), st.text);
                k.text_v_strede(&popis, o.x, o.w, z_riadku(o.y), st.text, t.text_vypnuty);
            }
        }
        for (o, kl, tl) in &tlacidla {
            let zamerane = self.zamerane == *tl;
            // vlastník 27. 12.: tlačidlo musí byť vidieť aj z 3 m – aj nezamerané má svetlý lem a výraznú výplň
            let farba = if zamerane {
                zmiesaj(t.plocha_vyssia, t.akcent, 70)
            } else {
                zmiesaj(t.plocha_vyssia, t.akcent, 35)
            };
            let lem = r(3.0).max(2.0);
            k.obdlznik_a(o.x, o.y, o.w, o.h, o.h / 2.0, t.text, 0.75);
            k.obdlznik(
                o.x + lem,
                o.y + lem,
                o.w - 2.0 * lem,
                o.h - 2.0 * lem,
                (o.h - 2.0 * lem) / 2.0,
                farba,
            );
            let popis = skrat(&k, texty::text(j, kl), o.w - r(24.0), st.text);
            k.text_v_strede(&popis, o.x, o.w, z_riadku(o.y), st.text, t.text);
            if zamerane {
                prvky_tv::zameranie(&mut k, t, o.x, o.y, o.w, o.h, o.h / 2.0);
            }
        }
        k.text(
            &skrat(&k, nadpis_akt, (bn.x - RAMIK_TLACIDLA - r(24.0) - a.x - ro.p).max(0.0), st.text),
            a.x + ro.p,
            z_riadku(b.y),
            st.text,
            t.text,
        );
        let mut y = b.y + b.h + RAMIK_TLACIDLA;
        for (kl, h) in self.riadky_aktualizacii(j) {
            let z = z_riadku(y);
            let nazov_cely = texty::text(j, kl);
            let miesto = (vnutri_akt - k.sirka(nazov_cely, st.text) - r(24.0)).max(vnutri_akt * 0.5);
            let hodnota = skrat(&k, &h, miesto, st.text);
            let nazov =
                skrat(&k, nazov_cely, (vnutri_akt - k.sirka(&hodnota, st.text) - r(24.0)).max(0.0), st.text);
            if !nazov.is_empty() {
                k.text(&nazov, a.x + ro.p, z, st.text, t.text_druhy);
            }
            k.text_vpravo(&hodnota, a.x + a.w - ro.p, z, st.text, t.text);
            y += riadok_akt;
        }
        // štatistiky
        let s = ro.statistiky;
        prvky_tv::panel(&mut k, t, s.x, s.y, s.w, s.h, None, st.text);
        let vnutri = s.w - 2.0 * ro.p;
        let mut y = s.y + ro.p;
        for (kl, h) in self.riadky(j) {
            if y + ro.riadok > s.y + s.h - ro.p + 0.5 {
                break;
            }
            let z = y + (ro.riadok - (HORE - DOLE) * st.text.velkost) / 2.0 + HORE * st.text.velkost;
            // hodnota dostane, čo nechá celý názov (aspoň polovicu šírky); názov zvyšok
            let nazov_cely = texty::text(j, kl);
            let miesto = (vnutri - k.sirka(nazov_cely, st.text) - r(24.0)).max(vnutri * 0.5);
            let hodnota = skrat(&k, &h, miesto, st.text);
            let w_h = k.sirka(&hodnota, st.text);
            let nazov = skrat(&k, nazov_cely, (vnutri - w_h - r(24.0)).max(0.0), st.text);
            if !nazov.is_empty() {
                k.text(&nazov, s.x + ro.p, z, st.text, t.text_druhy);
            }
            k.text_vpravo(&hodnota, s.x + s.w - ro.p, z, st.text, t.text);
            y += ro.riadok;
        }
        // grafy
        if let Some(g) = ro.grafy {
            let obd = self.obdlzniky_grafov(g);
            let horny = obd[0];
            let rozsah = rozsah_teploty(&self.udaje.teploty, self.udaje.ciel_c);
            let teploty: Vec<Option<f32>> = self.udaje.teploty.iter().map(|x| platna_teplota(*x)).collect();
            self.kresli_graf(
                &mut k,
                v,
                horny,
                "stav.graf.teplota",
                &teploty,
                rozsah,
                &|x| stupne(x, j),
                platna_teplota(self.udaje.ciel_c),
                t.akcent,
            );
            if let Some(&dolny) = obd.get(1) {
                let vyt: Vec<Option<f32>> =
                    self.udaje.vytazenia.iter().map(|x| platne_vytazenie(*x).map(|x| x * 100.0)).collect();
                self.kresli_graf(
                    &mut k,
                    v,
                    dolny,
                    "stav.graf.vytazenie",
                    &vyt,
                    (0.0, 100.0),
                    &|x| format!("{}\u{a0}%", cislo(x as f64, 0, j)),
                    None,
                    t.uspech,
                );
            }
        }
        // Novinky (C): okno noviniek nad obrazovkou – bežná stupnica ako na Domove, plocha Stavu (1920 bodov)
        if let Some(okno) = &self.novinky {
            let sd = StupnicaTv { sirka_plochy: W, ..self.stupnica_domova };
            crate::novinky::kresli_nad(&mut k, v, &sd, okno);
        }
        k
    }

    /// Jeden graf v paneli `o`: nadpis, os hodnôt (najvyššia a najnižšia vľavo), čiara cieľa, krivka, popis času.
    #[allow(clippy::too_many_arguments)]
    fn kresli_graf(
        &self,
        k: &mut Kreslic,
        v: &Vzhlad,
        o: Obdlznik,
        nadpis: &str,
        hodnoty: &[Option<f32>],
        rozsah: (f32, f32),
        popis: &dyn Fn(f32) -> String,
        ciel: Option<f32>,
        farba: Farba,
    ) {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let p = r(28.0).max(TV_P_MIN);
        prvky_tv::panel(k, t, o.x, o.y, o.w, o.h, None, st.text);
        let vnutri = o.w - 2.0 * p;
        let z_nadpisu = o.y + p + HORE * st.text.velkost;
        k.text(&skrat(k, texty::text(j, nadpis), vnutri, st.text), o.x + p, z_nadpisu, st.text, t.text);
        // os hodnôt: šírka popisov podľa najširšieho
        let (hi_t, lo_t) = (popis(rozsah.1), popis(rozsah.0));
        let os_w = k.sirka(&hi_t, st.popis).max(k.sirka(&lo_t, st.popis)) + r(16.0);
        let hore = z_nadpisu - DOLE * st.text.velkost + r(16.0) + HORE * st.popis.velkost / 2.0;
        let dole_cas = o.y + o.h - p;
        let dole = dole_cas - rozstup_riadkov(st.popis) - r(8.0);
        let plocha = Obdlznik::novy(o.x + p + os_w, hore, (vnutri - os_w).max(1.0), (dole - hore).max(1.0));
        let useky = body_grafu(hodnoty, rozsah, plocha);
        // mriežka: horná, stredná a dolná čiara (bez údajov stredná nie – je tam text)
        for i in 0..3 {
            if i == 1 && useky.is_empty() {
                continue;
            }
            let y = plocha.y + plocha.h * i as f32 / 2.0;
            k.ciara((plocha.x, y), (plocha.x + plocha.w, y), 1.5, zmiesaj(t.plocha, t.okraj_silny, 120));
        }
        let zp = |y: f32| y + (HORE + DOLE) / 2.0 * st.popis.velkost;
        k.text(&hi_t, o.x + p, zp(plocha.y), st.popis, t.text_druhy);
        k.text(&lo_t, o.x + p, zp(plocha.y + plocha.h), st.popis, t.text_druhy);
        // cieľ strážcu – prerušovaná čiara
        if let Some(c) = ciel.filter(|c| (rozsah.0..=rozsah.1).contains(c)) {
            let y = plocha.y + plocha.h - (c - rozsah.0) / (rozsah.1 - rozsah.0).max(1e-6) * plocha.h;
            let mut x = plocha.x;
            while x < plocha.x + plocha.w {
                let x2 = (x + r(16.0)).min(plocha.x + plocha.w);
                k.ciara((x, y), (x2, y), 2.0, t.chyba);
                x += r(28.0);
            }
        }
        // krivka
        let hrubka = r(4.0).max(3.0);
        for u in &useky {
            if u.len() == 1 {
                k.kruh(u[0].0, u[0].1, hrubka, farba);
            }
            for w in u.windows(2) {
                k.ciara(w[0], w[1], hrubka, farba);
            }
        }
        if useky.is_empty() {
            let z = zp(plocha.y + plocha.h / 2.0);
            k.text_v_strede(texty::text(j, "stav.graf.bez_udajov"), plocha.x, plocha.w, z, st.popis, t.text);
        }
        // popis času: dĺžka úseku vľavo, „teraz“ vpravo
        let n = hodnoty.len().clamp(NAJKRATSI_USEK_MIN, NAJVIAC_VZORIEK);
        let usek = if n >= 120 {
            texty::text_s(j, "stav.graf.pred_h", &[("h", &cislo(n as f64 / 60.0, 0, j))])
        } else {
            texty::text_s(j, "stav.graf.pred_min", &[("min", &n.to_string())])
        };
        let zc = dole_cas + DOLE * st.popis.velkost;
        k.text(&skrat(k, &usek, plocha.w / 2.0, st.popis), plocha.x, zc, st.popis, t.text_druhy);
        let teraz = skrat(k, texty::text(j, "stav.graf.teraz"), plocha.w / 2.0 - r(16.0), st.popis);
        k.text_vpravo(&teraz, plocha.x + plocha.w, zc, st.popis, t.text_druhy);
    }
}

/// Najmenší vnútorný okraj panelu (body) – texty ostanú v ploche grafiky aj pri najmenšej mierke.
const TV_P_MIN: f32 = 28.0;
/// **H453:** miesto okolo tlačidla „Skontrolovať teraz“ na rámik zamerania (odstup a hrúbka).
const RAMIK_TLACIDLA: f32 =
    orchidea_vzhlad::miery::TV_ZAMERANIE_ODSTUP + orchidea_vzhlad::miery::TV_ZAMERANIE_HRUBKA;

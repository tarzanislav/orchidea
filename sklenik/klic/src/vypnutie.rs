//! **H382 (A, 23. 12. 2026) – jednoduché vypnutie krabičky pre rodinu: tlačidlo napájania na ovládači, pohotovosť
//! (spánok) a zapnutie ovládačom aj televízorom.** Nahrádza ponuku a potvrdenie H376.
//!
//! Skúška vlastníka 23. 12. 13:48 (X96 Max Plus, `rezim=pouzivatel`) [F]: po „Vypnúť krabičku“ H376 (PSCI SYSTEM_OFF
//! do firmvéru výrobcu) krabičku nezapol ovládač ani televízor – len vytiahnutie a zapojenie zdroja; ponuka mala
//! predvolené „Jen vypnout ob…“ (orezaný text), po ňom bol Domov namiesto zhasnutého obrazu; „Vypnout krabičku“
//! otvorilo ďalšie okno s predvoleným Nie. Vlastník: „stlačím vypnutie na ovládači a tam bude Vypnúť – na ňom bude
//! nastavený kurzor, bude tam aj Reštartovať a Vypnúť obraz, možno aj Späť. Netreba to komplikovať.“
//!
//! Teraz (len správca systému – proces 1; Domov len ukazuje otázky H318):
//!
//! - **Tlačidlo napájania pri zapnutom obraze** → jedna ponuka [`DRUH_PONUKY`], tlačidlá pod sebou:
//!   **Vypnúť** (predvolené – kurzor na ňom) · Reštartovať · Vypnúť obraz · Späť. Žiadna druhá otázka. Ďalšie stlačenie
//!   napájania pri otvorenej ponuke **nič nerobí** – uspí len OK na Vypnúť (H393: skúška vlastníka 23. 12. – v IPTV bez
//!   viditeľnej ponuky druhé stlačenie krabičku nečakane uspalo; viac stlačení za sebou nesmie nič vypnúť). Vždy najprv
//!   kláves Domov (IPTV, Kinovna aj film panel neukážu – H393). Počas filmu najprv kláves Domov (film
//!   sa zastaví – bezpečnejšie a jednoduchšie ako ponuka nad filmom), ponuka sa ukáže na Domove. Pri vypnutom alebo
//!   čiernom obraze tlačidlo len prebudí.
//! - **Vypnúť = pohotovosť (spánok), nie vypnutie cez PSCI:** obraz aj HDMI zhasnú (`StavObrazu::Vypnuty` až do
//!   prebudenia – nie len do prvej činnosti), televízor do pohotovosti (CEC `<Standby>` 0x36, len pri `cec=` Všetko
//!   a keď televízor neukazuje iný vstup), film sa zastaví, Hýfa ustúpi. Procesor a sieť ostávajú na úsporných
//!   pravidlách nečinnosti (strážca na dne: 1 jadro, najnižší takt – H137; čip siete spí – R191); pohotovosť nemá
//!   žiadny vlastný časovač (žiadne budenie navyše). **Nočná aktualizácia (H350/H356) beží aj v pohotovosti** – obraz
//!   je vypnutý, tak smie sťahovať, zapisovať aj reštartovať.
//! - **Prebudenie** ([`Prebudenie`], [`Vypnutie::prebud`]): ktorékoľvek nové stlačenie ovládača krabičky (aj
//!   napájanie – len prebudí, ponuku neotvorí), ovládač televízora cez CEC (`<User Control Pressed>` 0x44 – aj Power
//!   0x40, Power Toggle 0x6B, Power On 0x6D), televízor zvolí vstup krabičky (`<Set Stream Path>` 0x86, `<Routing
//!   Change>` 0x80, `<Routing Information>` 0x81 s našou fyzickou adresou) alebo sa televízor zapne a pýta sa na
//!   aktívny zdroj (`<Request Active Source>` 0x85) – to posledné len keď pred pohotovosťou ukazoval krabičku (inak by
//!   krabička prebrala televízor zapnutý na anténu). Po prebudení zapne obraz, `<Image View On>` 0x04 a `<Active
//!   Source>` 0x82 (`cec::Cec::obraz_zapnuty`). Pustenie klávesu ani opakovanie pri držaní neprebudí; prvú
//!   [`ODKLAD_PREBUDENIA`] po začiatku pohotovosti nič (doznievanie stlačenia OK).
//! - **Reštartovať** = bezpečný reštart (`aktualizacia::restart_pouzivatelom`, vo vlákne): rozpísaný zápis aktualizácie
//!   sa dokončí („Dokončujem aktualizáciu…“ – [`DRUH_CAKA`]), na TV „Reštartujem…“ ([`DRUH_RESTARTUJE`]); pri zlyhaní
//!   [`DRUH_ZLYHALO`]. **H396:** samotný reštart s poistkou (`strazca_zivota::restartuj` – strážny časovač 3 s,
//!   sysrq `b` po 2 s); X96 23. 12. predtým 24 s od volania po nové jadro (strážny časovač 15 s).
//! - **Vypnúť obraz** = len obraz (ako Domov → Vypnúť, A8); krabička pracuje ďalej, prebudí ju ktorékoľvek tlačidlo.
//! - **Nastavenia → Vypnúť krabičku** (riadok `VYPNUT_KRABICKU` od Domova) → tá istá ponuka. **H440 (posudok Fable
//!   25. 12., bod 4 – jedno okno vypnutia všade):** aj **dlaždica Vypnúť na Domove** (riadok `VYPNUT_KRABICKU_DOMOV`)
//!   → tá istá ponuka (do H440 vlastné okno Domova „Vypnúť televízor?“ s predvoleným Zrušiť; ostáva len bez správcu
//!   systému).
//! - **Brána H318:** Vypnúť, Reštartovať a Vypnúť obraz platia len od človeka (Hýfa krabičku nevypne, neuspí ani
//!   nereštartuje); kláves robota z pohotovosti neprebudí.
//! - Čierna skrinka: riadky `POHOTOVOST zacatok dovod=pouzivatel …` a `POHOTOVOST koniec dovod=ovladac|tv …`.
//! - **H470 – tichý štart po aktualizácii** ([`Vypnutie::tichy_start`], `crate::tichy_start`): krabička sa
//!   v pohotovosti reštartovala do novej verzie – po štarte je rovno v pohotovosti ako po „Vypnúť“ (obraz aj HDMI
//!   vypnuté, televízor sa nezapína; riadok `START_V_POHOTOVOSTI dovod=aktualizacia`); prebudenie je bežné. Keď
//!   človek stlačil kláves skôr, ako sa značka prečítala, pohotovosť sa nezačne. Krok automatu hlási pohotovosť
//!   (`tichy_start::hlas_pohotovost`) – reštart pri nej je tichý. **H482 (audit Fable):** po reštarte z obrazu
//!   vypnutého nečinnosťou alebo spiacim televízorom ([`Vypnutie::tichy_start_obraz`]) len vypnutý obraz (výstup
//!   [`Vystup::VypniObraz`] – ako Domov → Vypnúť), nie pohotovosť: Hýfa a jej automaty pokračujú ako pred reštartom.
//!
//! Skutočné vypnutie cez PSCI (`sys::vypni(false)`) ostáva len pre poistky správcu (tvrdá brzda teploty H357,
//! `aktualizacia::riadene_vypnutie`) – pre rodinu nie.

use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

/// Kód tlačidla napájania jadra (`KEY_POWER`, `include/uapi/linux/input-event-codes.h`).
pub const KEY_POWER: u16 = 116;
/// Ponuka po tlačidle napájania (aj z Nastavení).
pub const DRUH_PONUKY: &str = "vypnutie_ponuka";
/// Čaká sa na dokončenie zápisu aktualizácie pred reštartom.
pub const DRUH_CAKA: &str = "vypnutie_aktualizacia";
/// Krabička sa reštartuje.
pub const DRUH_RESTARTUJE: &str = "vypnutie_restart";
/// Reštart zlyhal – vytiahnuť napájanie.
pub const DRUH_ZLYHALO: &str = "vypnutie_zlyhalo";
/// Slovo tlačidla: Vypnúť (pohotovosť).
pub const VOLBA_VYPNUT: &str = "vypnut";
/// Slovo tlačidla: Reštartovať.
pub const VOLBA_RESTART: &str = "restart";
/// Slovo tlačidla: Vypnúť obraz.
pub const VOLBA_OBRAZ: &str = "obraz";
/// **H453 (vlastník 25. 12. 15:07 – ochrana pred omylom):** pole otázky ponuky s predvoleným tlačidlom – `spat`
/// (Späť), keď ponuku otvorila dlaždica Vypnúť na Domove (leží na ceste k plagátom ▼ ▼, OK omylom nesmie uspať
/// krabičku – do H440 tam bolo predvolené Zrušiť). Tlačidlo napájania a Nastavenia → Vypnúť krabičku bez poľa –
/// kurzor na Vypnúť (rozhodnutie vlastníka H382).
pub const POLE_PREDVOLENE: &str = "predvolene";
/// Poradie tlačidiel ponuky (predvolené je prvé – Vypnúť); posledné je Späť (`otazka::SPAT`) – skúšky ho porovnávajú
/// s panelom Domova (`tv_obrazovka/otazka.rs`).
#[cfg(test)]
pub const PORADIE_PONUKY: [&str; 4] = [VOLBA_VYPNUT, VOLBA_RESTART, VOLBA_OBRAZ, crate::otazka::SPAT];
/// Ponuka bez odpovede sa zavrie.
pub const BEZ_ODPOVEDE: Duration = Duration::from_secs(90);
/// Prvá chvíľa pohotovosti, keď nič neprebudí (doznievanie stlačenia, ktorým sa vypínalo).
pub const ODKLAD_PREBUDENIA: Duration = Duration::from_secs(1);
/// Po prebudení z pohotovosti tlačidlo napájania toľko času ponuku neotvorí (televízor sa budí 5–10 s a človek pri
/// tmavej obrazovke stláča znova – tretie stlačenie by krabičku hneď uspalo; nález kontroly Fable 23. 12.).
pub const PO_PREBUDENI: Duration = Duration::from_secs(10);
/// Prvé id otázok vypnutia (iné rozsahy: horúčava 2,0 mld., bez siete 2,1 mld., hlásenia 2,2 mld.).
pub const ID_OTAZKY: u64 = 2_300_000_000;
/// Značka riadkov pohotovosti (do denníka a čiernej skrinky – `cierna_skrinka::DOLEZITE`).
pub const RIADOK_POHOTOVOSTI: &str = "POHOTOVOST";
/// Riadok do denníka a čiernej skrinky pred reštartom človekom (`cierna_skrinka::DOLEZITE` pozná `VYPNUTIE`).
pub const RIADOK_SKRINKY: &str = "VYPNUTIE restart dovod=pouzivatel";
/// Ako dlho ostane „Reštartujem…“ na TV pred reštartom (človek vidí, že sa niečo deje).
pub const UKAZ_RESTARTUJEM: Duration = Duration::from_secs(2);

/// Fáza vlákna reštartu (`aktualizacia::restart_pouzivatelom`) – hlavná slučka podľa nej mení panel na TV.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Faza {
    /// nič sa nereštartuje (alebo sa práve začína)
    Nic = 0,
    /// čaká na koniec zápisu aktualizácie (zámok karty)
    CakaNaAktualizaciu = 1,
    /// zámky sú, médium dopísané – „Reštartujem…“, o chvíľu sync, odpojenie oddielov, reštart
    Restartuje = 2,
    /// reštart zlyhal
    Zlyhalo = 3,
}

static FAZA: AtomicU8 = AtomicU8::new(Faza::Nic as u8);

/// Nastaví fázu reštartu (vlákno reštartu).
pub fn nastav_fazu(f: Faza) {
    FAZA.store(f as u8, Ordering::SeqCst);
}

/// Fáza reštartu (hlavná slučka).
pub fn faza() -> Faza {
    match FAZA.load(Ordering::SeqCst) {
        1 => Faza::CakaNaAktualizaciu,
        2 => Faza::Restartuje,
        3 => Faza::Zlyhalo,
        _ => Faza::Nic,
    }
}

/// Čo prebudilo krabičku z pohotovosti (čisté rozlíšenie – CEC rozoberá `cec::prebudenie`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prebudenie {
    /// nové stlačenie na ovládači krabičky (IR) alebo klávesnici – aj tlačidlo napájania
    Ovladac,
    /// ovládač televízora cez CEC – `<User Control Pressed>` 0x44 (aj Power 0x40, Power Toggle 0x6B, Power On 0x6D)
    TlacidloTv,
    /// televízor zvolil vstup krabičky – `<Set Stream Path>` 0x86, `<Routing Change>` 0x80 alebo `<Routing
    /// Information>` 0x81 s našou fyzickou adresou
    VstupTv,
    /// televízor sa zapol a pýta sa na aktívny zdroj – `<Request Active Source>` 0x85 (len keď pred pohotovosťou
    /// ukazoval krabičku)
    TvZapnuty,
    /// **H462:** robot na meranie (`robot_meranie=ano`) na začiatku bloku rozvrhu – bez televízora
    Robot,
}

impl Prebudenie {
    /// Slová do riadku čiernej skrinky: `dovod=ovladac` alebo `dovod=tv cec=…`.
    pub fn popis(self) -> &'static str {
        match self {
            Prebudenie::Ovladac => "dovod=ovladac",
            Prebudenie::TlacidloTv => "dovod=tv cec=tlacidlo",
            Prebudenie::VstupTv => "dovod=tv cec=vstup",
            Prebudenie::TvZapnuty => "dovod=tv cec=zapnuty",
            Prebudenie::Robot => "dovod=robot_meranie",
        }
    }
}

/// **H440:** odkiaľ Domov žiada ponuku vypnutia (do denníka).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Odkial {
    /// Nastavenia → Vypnúť krabičku (H376)
    Nastavenia,
    /// dlaždica Vypnúť na Domove (H440 – do H440 vlastné okno Domova „Vypnúť televízor?“)
    Dlazdica,
}

impl Odkial {
    /// Slová do denníka (`VYPNUTIE z Nastavení – ponuka …`).
    pub fn popis(self) -> &'static str {
        match self {
            Odkial::Nastavenia => "z Nastavení",
            Odkial::Dlazdica => "z dlaždice Domova",
        }
    }
}

/// **H462:** odpoveď ponuky od robota na meranie platí (len 64-bitový Linux – inde robot nie je).
fn robot_vypina() -> bool {
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    return crate::robot_meranie::robot_vypina();
    #[cfg(not(all(target_os = "linux", target_pointer_width = "64")))]
    false
}

/// **H462:** robot na meranie žiada prebudenie z pohotovosti.
fn robot_budi() -> bool {
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    return crate::robot_meranie::vezmi_prebudenie();
    #[cfg(not(all(target_os = "linux", target_pointer_width = "64")))]
    false
}

/// Čo má hlavná slučka urobiť.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vystup {
    /// riadok pre Domov (`OTAZKA …`, `OTAZKA_ZAVRI …`)
    Domovu(String),
    /// riadok do denníka
    Dennik(String),
    /// kláves Domov pre Domov – zastaví film, ponuka sa ukáže na domovskej obrazovke
    KlavesDomov,
    /// len vypnúť obraz (ako Domov → Vypnúť: vypnutý obraz do prvého stlačenia, televízor podľa `cec=`)
    VypniObraz,
    /// začala sa pohotovosť – zastaviť film, televízor do pohotovosti (CEC pri `cec=` Všetko); obraz drží vypnutý
    /// [`Vypnutie::v_pohotovosti`]
    Pohotovost,
    /// spustiť bezpečný reštart krabičky (`aktualizacia::restart_pouzivatelom`)
    Restart,
}

impl Vystup {
    /// **H405 (24. 12.):** po tomto výstupe sa čierna skrinka zapíše hneď (`cierna_skrinka::zapis_pri_vypnuti`) –
    /// človek krabičku „vypol“ (pohotovosť alebo len obraz) a často potom vytiahne zdroj. X96 s kľúčom bcb93f4b
    /// (24. 12.): po Vypnúť a vytiahnutí zdroja ostalo v súbore len prvých 6 s, šesť riadkov `FILM_CHYBA` sa stratilo.
    /// Reštart ([`Vystup::Restart`]) zapisuje sám (`aktualizacia::restart_pouzivatelom`).
    pub fn zapisat_skrinku(&self) -> bool {
        matches!(self, Vystup::Pohotovost | Vystup::VypniObraz)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stav {
    Nic,
    Ponuka { id: u64, od: Instant },
    Pohotovost { od: Instant, tv_ukazoval: bool },
    Restartuje { id: u64, faza: Faza },
}

/// Automat ponuky vypnutia a pohotovosti (čistá logika – skúša sa všade).
#[derive(Debug)]
pub struct Vypnutie {
    stav: Stav,
    dalsie_id: u64,
    /// televízor práve ukazuje krabičku (CEC – `cec::Cec::aktivny`), hlási hlavná slučka
    tv_ukazuje: bool,
    /// **Fronta C bod 7:** časovač vypnutia (`crate::casovac_vypnutia` – voľba z Nastavení Domova)
    casovac: crate::casovac_vypnutia::CasovacVypnutia,
    /// kedy sa krabička naposledy prebudila z pohotovosti (`PO_PREBUDENI`)
    prebudene: Option<Instant>,
    /// **H470:** od štartu prišlo stlačenie alebo správa televízora ([`Self::prebud`]) – tichý štart sa nezačne
    bol_clovek: bool,
    /// **H482 (audit Fable):** časovač vypršal pri otvorenej ponuke vypnutia – pohotovosť po jej zatvorení
    casovac_caka: bool,
}

impl Default for Vypnutie {
    fn default() -> Self {
        Vypnutie {
            stav: Stav::Nic,
            dalsie_id: ID_OTAZKY,
            tv_ukazuje: false,
            casovac: crate::casovac_vypnutia::CasovacVypnutia::novy(Instant::now()),
            prebudene: None,
            casovac_caka: false,
            bol_clovek: false,
        }
    }
}

fn otazka(id: u64, druh: &'static str) -> Vystup {
    Vystup::Domovu(crate::otazka::Otazka::nova(id, druh).riadok())
}

/// **H453:** ponuka vypnutia – s predvoleným Späť (`spat`, [`POLE_PREDVOLENE`]) alebo Vypnúť.
fn otazka_ponuky(id: u64, spat: bool) -> Vystup {
    let o = crate::otazka::Otazka::nova(id, DRUH_PONUKY);
    Vystup::Domovu(if spat { o.s(POLE_PREDVOLENE, crate::otazka::SPAT) } else { o }.riadok())
}

fn zavri(id: u64) -> Vystup {
    Vystup::Domovu(crate::otazka::riadok_zavri(id))
}

fn ano_nie(b: bool) -> &'static str {
    if b { "ano" } else { "nie" }
}

impl Vypnutie {
    fn nove_id(&mut self) -> u64 {
        self.dalsie_id += 1;
        self.dalsie_id
    }

    /// Hlavná slučka hlási, či televízor práve ukazuje krabičku (pre prebudenie `<Request Active Source>`).
    pub fn tv_ukazuje(&mut self, ukazuje: bool) {
        self.tv_ukazuje = ukazuje;
    }

    /// Krabička je v pohotovosti – obraz ostane vypnutý až do [`Self::prebud`].
    pub fn v_pohotovosti(&self) -> bool {
        matches!(self.stav, Stav::Pohotovost { .. })
    }

    /// Prebieha reštart človekom – krabička je v činnosti (obraz nezhasne, nič nové sa nespúšťa).
    pub fn restartuje(&self) -> bool {
        matches!(self.stav, Stav::Restartuje { .. })
    }

    /// Je otvorená ponuka.
    pub fn pyta_sa(&self) -> bool {
        matches!(self.stav, Stav::Ponuka { .. })
    }

    /// Kedy treba ďalší krok (lehota ponuky; počas reštartu často – panel načas). Pohotovosť nemá vlastný termín –
    /// prebúdza ju len stlačenie alebo správa televízora (chladný systém).
    pub fn termin(&self, teraz: Instant) -> Option<Instant> {
        let t = match self.stav {
            Stav::Nic | Stav::Pohotovost { .. } => None,
            Stav::Ponuka { od, .. } => Some(od + BEZ_ODPOVEDE),
            Stav::Restartuje { .. } => Some(teraz + Duration::from_millis(250)),
        };
        // fronta C bod 7: časovač vypnutia – začiatok poslednej minúty a koniec načas
        [t, self.casovac.termin(teraz)].into_iter().flatten().min()
    }

    /// `na_domov` = najprv kláves Domov (tlačidlo napájania na ovládači – človek môže byť v IPTV, Kinovni alebo pri
    /// filme; tieto obrazovky panel otázky neukážu a odložia ho až na Domov – skúška vlastníka 23. 12. 19:53).
    /// **H453:** `spat` – predvolené tlačidlo Späť (dlaždica Domova), inak Vypnúť.
    fn ponuka(
        &mut self,
        (na_domov, film, spat): (bool, bool, bool),
        teraz: Instant,
        odkial: &str,
    ) -> Vec<Vystup> {
        let id = self.nove_id();
        self.stav = Stav::Ponuka { id, od: teraz };
        let mut v = Vec::new();
        if na_domov {
            v.push(Vystup::KlavesDomov);
        }
        v.push(otazka_ponuky(id, spat));
        v.push(Vystup::Dennik(format!(
            "VYPNUTIE {odkial} – ponuka id={id}{}{}{} (H382)",
            if na_domov { " na_domov=ano" } else { "" },
            if film { " film=stop" } else { "" },
            if spat { " predvolene=spat (H453)" } else { "" }
        )));
        v
    }

    fn zacni_pohotovost(&mut self, teraz: Instant, ako: &str) -> Vec<Vystup> {
        let tv_ukazoval = self.tv_ukazuje;
        self.stav = Stav::Pohotovost { od: teraz, tv_ukazoval };
        vec![
            Vystup::Pohotovost,
            Vystup::Dennik(format!(
                "{RIADOK_POHOTOVOSTI} zacatok dovod=pouzivatel ako={ako} tv_ukazoval_krabicku={} (H382)",
                ano_nie(tv_ukazoval)
            )),
        ]
    }

    /// **Fronta C bod 7:** krok časovača vypnutia – (príkazy Domova `CASOVAC …`, Domov prehráva, posledné stlačenie
    /// od človeka – brána H318). Riadky Domovu ([`Vystup::Domovu`] – upozornenie, zrušený), denník; na konci
    /// pohotovosť ako po „Vypnúť“. V pohotovosti sa časovač zruší (po prebudení by krabičku nečakane uspal).
    pub fn casovac_krok(
        &mut self,
        (prikazy, prehrava, od_cloveka): (Vec<orchidea_tv::casovac::PrikazCasovaca>, bool, bool),
        teraz: Instant,
    ) -> Vec<Vystup> {
        use crate::casovac_vypnutia::Vystup as C;
        let mut c = Vec::new();
        for p in prikazy {
            c.extend(self.casovac.prikaz(p, od_cloveka, teraz));
        }
        self.casovac.film(prehrava, teraz);
        c.extend(if self.v_pohotovosti() { self.casovac.zrus() } else { self.casovac.krok(teraz) });
        let mut v = Vec::new();
        // H482: časovač vypršal pri otvorenej ponuke – po jej zatvorení (Späť, bez odpovede) pohotovosť; po „Vypnúť“
        // už je, po „Reštartovať“ sa reštartuje
        match self.stav {
            Stav::Nic if self.casovac_caka => {
                self.casovac_caka = false;
                v.extend(self.zacni_pohotovost(teraz, "casovac_po_ponuke"));
            }
            Stav::Pohotovost { .. } | Stav::Restartuje { .. } => self.casovac_caka = false,
            _ => {}
        }
        for x in c {
            match x {
                C::Domovu(r) => v.push(Vystup::Domovu(r)),
                C::Dennik(r) => v.push(Vystup::Dennik(r)),
                C::Vypnut => v.extend(self.vypni_casovacom(teraz)),
            }
        }
        v
    }

    /// Časovač vypršal → pohotovosť ako po „Vypnúť“. Pri reštarte alebo v pohotovosti nič; **H482:** pri otvorenej
    /// ponuke až po jej zatvorení.
    fn vypni_casovacom(&mut self, teraz: Instant) -> Vec<Vystup> {
        match self.stav {
            Stav::Nic => self.zacni_pohotovost(teraz, "casovac"),
            Stav::Ponuka { .. } => {
                self.casovac_caka = true;
                vec![Vystup::Dennik(
                    "VYPNUTIE časovač vypršal – pohotovosť po zatvorení ponuky (H482)".into(),
                )]
            }
            _ => vec![Vystup::Dennik(
                "VYPNUTIE časovač – krabička nie je v pokoji (ponuka, reštart, pohotovosť), nič".into(),
            )],
        }
    }

    /// Tlačidlo napájania ovládača (stlačenie, nie podržanie). `obraz_zapnuty` = obraz bol pred stlačením zapnutý
    /// (inak ho tlačidlo len prebudí – aj z pohotovosti); `domov_moze` = Domov beží a smie ukázať otázku (bez hybridu,
    /// skúšobného filmu správcu); `film` = Domov práve prehráva. Pri otvorenej ponuke = Vypnúť.
    pub fn tlacidlo_napajania(
        &mut self,
        obraz_zapnuty: bool,
        domov_moze: bool,
        film: bool,
        teraz: Instant,
    ) -> Vec<Vystup> {
        match self.stav {
            // H393: ďalšie stlačenie pri otvorenej ponuke nič nerobí (uspí len OK na Vypnúť)
            Stav::Ponuka { id, .. } => vec![Vystup::Dennik(format!(
                "TLACIDLO_NAPAJANIA ponuka id={id} už je otvorená – nič (uspí len OK, H393)"
            ))],
            // pohotovosť: stlačenie ju už prebudilo (`prebud`) – obraz bol vypnutý, ponuka sa neotvorí
            Stav::Pohotovost { .. } | Stav::Restartuje { .. } => Vec::new(),
            Stav::Nic
                if self.prebudene.is_some_and(|t| teraz.saturating_duration_since(t) < PO_PREBUDENI) =>
            {
                vec![Vystup::Dennik(
                    "TLACIDLO_NAPAJANIA tesne po prebudení – ponuka sa neotvorí (H382, Fable 23. 12.)".into(),
                )]
            }
            Stav::Nic if !obraz_zapnuty => {
                vec![Vystup::Dennik("TLACIDLO_NAPAJANIA obraz=nezapnuty – len prebudí obraz (H382)".into())]
            }
            Stav::Nic if !domov_moze => vec![Vystup::Dennik(
                "TLACIDLO_NAPAJANIA – Domov teraz nemôže ukázať ponuku, nič (H382)".into(),
            )],
            Stav::Nic => self.ponuka((true, film, false), teraz, "tlacidlo=napajanie"),
        }
    }

    /// Nastavenia → Vypnúť krabičku: tá istá ponuka ako tlačidlo napájania (skúšky; hlavná slučka volá
    /// [`Self::ziadost_domova`]).
    #[cfg(test)]
    pub fn z_nastaveni(&mut self, domov_moze: bool, teraz: Instant) -> Vec<Vystup> {
        self.ziadost_domova(Odkial::Nastavenia, domov_moze, teraz)
    }

    /// **H440 (posudok Fable 25. 12., bod 4 – jedno okno vypnutia):** žiadosť Domova – Nastavenia → Vypnúť krabičku
    /// alebo dlaždica Vypnúť na Domove: tá istá ponuka ako tlačidlo napájania (Domov je už na obrazovke – bez klávesu
    /// Domov). Kurzor na Vypnúť (pohotovosť – vratná; rozhodnutie vlastníka H382), Reštartovať, Vypnúť obraz, Späť;
    /// **H453:** z dlaždice Domova kurzor na Späť ([`POLE_PREDVOLENE`] – ochrana pred omylom).
    pub fn ziadost_domova(&mut self, odkial: Odkial, domov_moze: bool, teraz: Instant) -> Vec<Vystup> {
        match self.stav {
            Stav::Nic if domov_moze => {
                self.ponuka((false, false, odkial == Odkial::Dlazdica), teraz, odkial.popis())
            }
            Stav::Nic => vec![Vystup::Dennik(format!(
                "VYPNUTIE {} – Domov teraz nemôže ukázať ponuku, nič (H382)",
                odkial.popis()
            ))],
            // ponuka už je otvorená, krabička spí alebo sa reštartuje
            _ => Vec::new(),
        }
    }

    /// Odpovede Domova (`ODPOVED id=… volba=…`); `od_cloveka` = brána človeka H318 (Hýfa nič nevypne).
    pub fn odpovede(&mut self, odpovede: &[String], od_cloveka: bool, teraz: Instant) -> Vec<Vystup> {
        // H462: robot na meranie smie z ponuky uspať a reštartovať (ako človek – prestávky a reštart o 4:00)
        let od_cloveka = od_cloveka || robot_vypina();
        let mut v = Vec::new();
        for (id, slovo) in odpovede.iter().filter_map(|r| crate::otazka::odpoved_z_riadku(r)) {
            match self.stav {
                Stav::Ponuka { id: moje, .. } if id == moje => {
                    let cin = matches!(slovo.as_str(), VOLBA_VYPNUT | VOLBA_RESTART | VOLBA_OBRAZ);
                    if cin && !od_cloveka {
                        // ponuka ostane – vypnúť, reštartovať aj zhasnúť smie len človek
                        v.push(Vystup::Dennik(format!(
                            "VYPNUTIE ponuka: {slovo} zahodené – nie od človeka (brána H318) (H382)"
                        )));
                        continue;
                    }
                    match slovo.as_str() {
                        VOLBA_VYPNUT => {
                            v.push(zavri(id));
                            v.extend(self.zacni_pohotovost(teraz, "ponuka"));
                        }
                        VOLBA_RESTART => {
                            // ten istý panel sa zmení na „Reštartujem…“ (bez tlačidiel)
                            self.stav = Stav::Restartuje { id, faza: Faza::Nic };
                            v.push(otazka(id, DRUH_RESTARTUJE));
                            v.push(Vystup::Dennik(
                                "VYPNUTIE ponuka: reštart človekom – bezpečný reštart (H382)".into(),
                            ));
                            v.push(Vystup::Restart);
                        }
                        VOLBA_OBRAZ => {
                            self.stav = Stav::Nic;
                            v.push(zavri(id));
                            v.push(Vystup::VypniObraz);
                            v.push(Vystup::Dennik("VYPNUTIE ponuka: len obraz (H382)".into()));
                        }
                        _ => {
                            self.stav = Stav::Nic;
                            v.push(zavri(id));
                            v.push(Vystup::Dennik("VYPNUTIE ponuka: späť (H382)".into()));
                        }
                    }
                }
                Stav::Restartuje { id: moje, faza: Faza::Zlyhalo } if id == moje => {
                    // OK na oznam o zlyhaní – panel preč, krabička beží ďalej
                    self.stav = Stav::Nic;
                    v.push(zavri(id));
                }
                _ => {}
            }
        }
        v
    }

    /// Prebudenie z pohotovosti (stlačenie človeka alebo správa televízora). Vráti riadok čiernej skrinky, keď sa
    /// pohotovosť skončila; inak `None` (nie je pohotovosť, prvá chvíľa po jej začiatku, alebo `<Request Active
    /// Source>` od televízora, ktorý pred pohotovosťou ukazoval iný vstup).
    pub fn prebud(&mut self, p: Prebudenie, teraz: Instant) -> Option<String> {
        // H470: človek už je pri krabičke (TvZapnuty nie – televízor sa môže pýtať aj bez človeka)
        self.bol_clovek |= p != Prebudenie::TvZapnuty;
        let Stav::Pohotovost { od, tv_ukazoval } = self.stav else { return None };
        let trvanie = teraz.saturating_duration_since(od);
        if trvanie < ODKLAD_PREBUDENIA || (p == Prebudenie::TvZapnuty && !tv_ukazoval) {
            return None;
        }
        self.stav = Stav::Nic;
        self.prebudene = Some(teraz);
        Some(format!("{RIADOK_POHOTOVOSTI} koniec {} trvanie_s={} (H382)", p.popis(), trvanie.as_secs()))
    }

    /// Reštart sa nedal začať (iný reštart už prebieha) – panel preč.
    pub fn nezacalo(&mut self) -> Vec<Vystup> {
        match self.stav {
            Stav::Restartuje { id, .. } => {
                self.stav = Stav::Nic;
                vec![
                    zavri(id),
                    Vystup::Dennik(
                        "VYPNUTIE reštart nezačal – prebieha iný reštart alebo vypnutie (H382)".into(),
                    ),
                ]
            }
            _ => Vec::new(),
        }
    }

    /// **H470 – tichý štart po aktualizácii:** pohotovosť ako po „Vypnúť“ bez CEC `<Standby>` (televízor už spí
    /// alebo ukazuje iný vstup – krabička mu nič neposiela); `tv_ukazoval` – televízor pred reštartom ukazoval krabičku
    /// (prebudenie `<Request Active Source>`). Len v pokoji a keď človek od štartu nič nestlačil.
    pub fn tichy_start(&mut self, tv_ukazoval: bool, teraz: Instant) -> Vec<Vystup> {
        if self.stav != Stav::Nic || self.bol_clovek {
            return vec![Vystup::Dennik(
                "START_V_POHOTOVOSTI zrušený – človek je pri krabičke (stlačenie od štartu) (H470)".into(),
            )];
        }
        self.stav = Stav::Pohotovost { od: teraz, tv_ukazoval };
        vec![Vystup::Dennik(format!(
            "{RIADOK_POHOTOVOSTI} zacatok dovod=aktualizacia ako=tichy_start tv_ukazoval_krabicku={} (H470)",
            ano_nie(tv_ukazoval)
        ))]
    }

    /// **H482 (audit Fable) – tichý štart z obrazu vypnutého nečinnosťou alebo spiacim televízorom:** len vypnutý
    /// obraz ([`Vystup::VypniObraz`] – do prvého stlačenia, ako pred reštartom), nie pohotovosť – Hýfa a jej automaty
    /// pokračujú. CEC nič: obraz zhasne skôr, ako krabička televízor prebrala. Keď človek stlačil kláves skôr, nič.
    pub fn tichy_start_obraz(&mut self) -> Vec<Vystup> {
        if self.stav != Stav::Nic || self.bol_clovek {
            return vec![Vystup::Dennik(
                "START_V_POHOTOVOSTI zrušený – človek je pri krabičke (stlačenie od štartu) (H470, H482)"
                    .into(),
            )];
        }
        vec![
            Vystup::Dennik(
                "START_V_POHOTOVOSTI dovod=aktualizacia ako=obraz – len vypnutý obraz ako pred reštartom (H482)"
                    .into(),
            ),
            Vystup::VypniObraz,
        ]
    }

    /// Tichý štart podľa značky (pohotovosť alebo len obraz); **H482:** zrušený človekom → posudok zdravia ako pri
    /// bežnom štarte (`tichy_start::zrus`).
    fn tichy_start_zo_znacky(&mut self, z: crate::tichy_start::Znacka, teraz: Instant) -> Vec<Vystup> {
        let v = match z.druh {
            crate::tichy_start::Druh::Pohotovost => self.tichy_start(z.tv, teraz),
            crate::tichy_start::Druh::Obraz => self.tichy_start_obraz(),
        };
        if v.iter().any(|x| matches!(x, Vystup::Dennik(r) if r.contains("zrušený"))) {
            crate::tichy_start::zrus();
        }
        v
    }

    /// Krok hlavnej slučky: lehota ponuky a panel podľa fázy vlákna reštartu. **H470:** hlási pohotovosť pre tichý
    /// reštart a vezme tichý štart po aktualizácii.
    pub fn krok(&mut self, faza: Faza, teraz: Instant) -> Vec<Vystup> {
        crate::tichy_start::hlas_pohotovost(match self.stav {
            Stav::Pohotovost { tv_ukazoval, .. } => Some(tv_ukazoval),
            _ => None,
        });
        if let Some(z) = crate::tichy_start::vezmi_start() {
            return self.tichy_start_zo_znacky(z, teraz);
        }
        // H462: robot na meranie budí krabičku z pohotovosti na začiatku bloku (vlastná cesta, bez televízora)
        if robot_budi()
            && let Some(r) = self.prebud(Prebudenie::Robot, teraz)
        {
            return vec![Vystup::Dennik(r)];
        }
        match self.stav {
            Stav::Ponuka { id, od } if teraz.saturating_duration_since(od) >= BEZ_ODPOVEDE => {
                self.stav = Stav::Nic;
                vec![
                    zavri(id),
                    Vystup::Dennik(format!("VYPNUTIE ponuka id={id} bez odpovede – zavretá (H382)")),
                ]
            }
            Stav::Restartuje { id, faza: predtym } if faza != predtym => {
                self.stav = Stav::Restartuje { id, faza };
                match faza {
                    Faza::CakaNaAktualizaciu => vec![otazka(id, DRUH_CAKA)],
                    // z „Dokončujem aktualizáciu…“ späť na „Reštartujem…“ (prvý panel ukázala už odpoveď)
                    Faza::Restartuje if predtym == Faza::CakaNaAktualizaciu => {
                        vec![otazka(id, DRUH_RESTARTUJE)]
                    }
                    Faza::Zlyhalo => vec![
                        otazka(id, DRUH_ZLYHALO),
                        Vystup::Dennik(
                            "VYPNUTIE reštart zlyhal – na TV oznam: vytiahnuť napájanie (H382)".into(),
                        ),
                    ],
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }
}

/// Oddiely na odpojenie pred reštartom z `/proc/mounts`: súborové systémy na diskoch (FAT, exFAT, ext2/3/4), nie
/// koreň – v opačnom poradí pripojenia (vnorené skôr). Odpojenie je len pokus: obsadený oddiel (`EBUSY`) ostane,
/// zapísaný je už `sync`-om.
pub fn oddiely_na_odpojenie(mounts: &str) -> Vec<String> {
    let mut v: Vec<String> = mounts
        .lines()
        .filter_map(|r| {
            let mut p = r.split_whitespace();
            let (_zariadenie, ciel, typ) = (p.next()?, p.next()?, p.next()?);
            let disk = matches!(typ, "vfat" | "msdos" | "exfat" | "ext2" | "ext3" | "ext4");
            (disk && ciel != "/").then(|| ciel.replace("\\040", " "))
        })
        .collect();
    v.reverse();
    v
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn odpoved(id: u64, slovo: &str) -> Vec<String> {
        vec![crate::otazka::riadok_odpovede(id, slovo)]
    }

    fn otazky(v: &[Vystup]) -> Vec<(u64, String)> {
        v.iter()
            .filter_map(|x| match x {
                Vystup::Domovu(r) => match crate::otazka::z_riadku(r)? {
                    crate::otazka::RiadokOtazky::Otazka(q) => Some((q.id, q.druh.clone())),
                    crate::otazka::RiadokOtazky::Zavri(id) => Some((id, "zavri".into())),
                },
                _ => None,
            })
            .collect()
    }

    fn id_ponuky(v: &[Vystup], druh: &str) -> u64 {
        otazky(v).into_iter().find(|(_, d)| d == druh).map(|(id, _)| id).expect(druh)
    }

    fn dennik(v: &[Vystup]) -> Vec<&str> {
        v.iter()
            .filter_map(|x| match x {
                Vystup::Dennik(r) => Some(r.as_str()),
                _ => None,
            })
            .collect()
    }

    /// **H470 – tichý štart po aktualizácii:** pohotovosť ako po „Vypnúť“, ale bez výstupu `Pohotovost` (žiadny CEC
    /// `<Standby>`, televízor už spí) a bez zapnutia obrazu; prebudenie ovládačom je bežné; zapnutý televízor
    /// (`<Request Active Source>`) prebudí len, keď pred reštartom ukazoval krabičku; keď človek stlačil kláves skôr,
    /// pohotovosť sa nezačne.
    #[test]
    fn h470_tichy_start_v_pohotovosti() {
        let t0 = Instant::now();
        let s = |n: u64| t0 + Duration::from_secs(n);
        let mut a = Vypnutie::default();
        let v = a.tichy_start(false, t0);
        assert!(a.v_pohotovosti() && a.termin(t0).is_none(), "pohotovosť bez časovača");
        assert!(!v.iter().any(|x| matches!(x, Vystup::Pohotovost | Vystup::Domovu(_) | Vystup::KlavesDomov)));
        let d = dennik(&v);
        assert!(
            d.iter().any(|r| r.starts_with("POHOTOVOST zacatok dovod=aktualizacia ako=tichy_start")),
            "{d:?}"
        );
        // televízor sa zapol na anténe (pred reštartom neukazoval krabičku) – krabička ostane v pohotovosti
        assert!(a.prebud(Prebudenie::TvZapnuty, s(30)).is_none() && a.v_pohotovosti());
        // výber vstupu krabičky na televízore – bežné prebudenie
        assert!(a.prebud(Prebudenie::VstupTv, s(40)).is_some() && !a.v_pohotovosti());
        // televízor ukazoval krabičku – zapnutý televízor ju prebudí ako po „Vypnúť“
        let mut b = Vypnutie::default();
        b.tichy_start(true, t0);
        assert!(b.prebud(Prebudenie::TvZapnuty, s(30)).is_some());
        // ovládač krabičky
        let mut c = Vypnutie::default();
        c.tichy_start(false, t0);
        let r = c.prebud(Prebudenie::Ovladac, s(60)).unwrap();
        assert!(r.starts_with("POHOTOVOST koniec dovod=ovladac") && !c.v_pohotovosti());
        // človek stlačil kláves skôr, ako sa značka prečítala – pohotovosť sa nezačne
        let mut e = Vypnutie::default();
        assert!(e.prebud(Prebudenie::Ovladac, t0).is_none());
        let v = e.tichy_start(false, s(1));
        assert!(!e.v_pohotovosti() && dennik(&v).iter().any(|r| r.contains("zrušený")));
        // otvorená ponuka – nezačne sa
        let mut f = Vypnutie::default();
        f.tlacidlo_napajania(true, true, false, t0);
        f.tichy_start(false, s(1));
        assert!(f.pyta_sa() && !f.v_pohotovosti());
    }

    /// **H482 (audit Fable):** tichý štart z obrazu vypnutého nečinnosťou – len vypnutý obraz (ako Domov → Vypnúť),
    /// nie pohotovosť (Hýfa pokračuje); po „Vypnúť“ (aj starý súbor bez druhu) pohotovosť ako doteraz; zrušenie
    /// človekom.
    #[test]
    fn h482_tichy_start_len_obraz() {
        use crate::tichy_start::{Druh, Znacka, znacka_z_textu};
        let t0 = Instant::now();
        let mut a = Vypnutie::default();
        let v = a.tichy_start_obraz();
        assert!(!a.v_pohotovosti(), "nie pohotovosť – Hýfa a automaty pokračujú");
        assert!(v.contains(&Vystup::VypniObraz), "{v:?}");
        assert!(!v.iter().any(|x| matches!(x, Vystup::Pohotovost | Vystup::Domovu(_) | Vystup::KlavesDomov)));
        assert!(dennik(&v).iter().any(|r| r.contains("ako=obraz")));
        // po Vypnúť – pohotovosť (aj súbor zapísaný verziou H470 bez druhu)
        let stary = znacka_z_textu("verzia=a\ndomov=1\ntichy=1\ntv=0\n").unwrap();
        assert_eq!(stary, Znacka { tv: false, druh: Druh::Pohotovost });
        let mut b = Vypnutie::default();
        let v = b.tichy_start_zo_znacky(stary, t0);
        assert!(b.v_pohotovosti() && !v.contains(&Vystup::VypniObraz));
        let mut c = Vypnutie::default();
        let _ = c.tichy_start_zo_znacky(Znacka { tv: false, druh: Druh::Obraz }, t0);
        assert!(!c.v_pohotovosti());
        // človek stlačil kláves skôr – nič sa nevypne
        let mut e = Vypnutie::default();
        assert!(e.prebud(Prebudenie::Ovladac, t0).is_none());
        let v = e.tichy_start_obraz();
        assert!(!v.contains(&Vystup::VypniObraz) && dennik(&v).iter().any(|r| r.contains("zrušený")));
    }

    /// **H382:** tlačidlo napájania – pri vypnutom obraze len prebudí, bez Domova nič, inak jedna ponuka (počas filmu
    /// najprv kláves Domov); poradie tlačidiel Vypnúť (predvolené) · Reštartovať · Vypnúť obraz · Späť.
    #[test]
    fn h382_ponuka_tlacidla_napajania() {
        assert_eq!(PORADIE_PONUKY, ["vypnut", "restart", "obraz", "spat"]);
        let t0 = Instant::now();
        let mut a = Vypnutie::default();
        let v = a.tlacidlo_napajania(false, true, false, t0);
        assert!(matches!(v.as_slice(), [Vystup::Dennik(_)]) && !a.pyta_sa(), "vypnutý obraz – len prebudí");
        let v = a.tlacidlo_napajania(true, false, false, t0);
        assert!(matches!(v.as_slice(), [Vystup::Dennik(_)]) && !a.pyta_sa(), "Domov nemôže – nič");
        // počas filmu: najprv kláves Domov, potom ponuka
        let v = a.tlacidlo_napajania(true, true, true, t0);
        assert_eq!(v[0], Vystup::KlavesDomov);
        let id = id_ponuky(&v, DRUH_PONUKY);
        assert!(a.pyta_sa() && a.termin(t0) == Some(t0 + BEZ_ODPOVEDE));
        // cudzia odpoveď (iné id) nič
        assert!(a.odpovede(&odpoved(id + 7, VOLBA_VYPNUT), true, t0).is_empty() && a.pyta_sa());
        // Späť
        let v = a.odpovede(&odpoved(id, crate::otazka::SPAT), true, t0);
        assert_eq!(otazky(&v), vec![(id, "zavri".to_string())]);
        assert!(!a.pyta_sa() && !a.v_pohotovosti());
        // mimo filmu tiež najprv kláves Domov – IPTV a Kinovna panel neukážu, odložili by ho až na Domov (skúška
        // vlastníka 23. 12. 19:53: v IPTV „nič sa neudialo“, okno až po tlačidle Domov)
        let v = a.tlacidlo_napajania(true, true, false, t0);
        assert_eq!(v[0], Vystup::KlavesDomov);
        assert!(dennik(&v).iter().any(|r| r.contains("na_domov=ano")));
        // bez odpovede sa zavrie
        let id = id_ponuky(&v, DRUH_PONUKY);
        assert!(a.krok(Faza::Nic, t0 + BEZ_ODPOVEDE - Duration::from_secs(1)).is_empty());
        let v = a.krok(Faza::Nic, t0 + BEZ_ODPOVEDE);
        assert!(otazky(&v).contains(&(id, "zavri".into())) && !a.pyta_sa());
    }

    /// **H382:** Vypnúť = pohotovosť hneď, bez druhej otázky; druhé stlačenie napájania pri otvorenej ponuke (najskôr
    /// po 0,5 s) = Vypnúť; Vypnúť obraz = len obraz; Reštartovať = „Reštartujem…“ v tom istom paneli a reštart.
    #[test]
    fn h382_volby_ponuky_a_druhe_stlacenie() {
        let t0 = Instant::now();
        let mut a = Vypnutie::default();
        a.tv_ukazuje(true);
        // Vypnúť → zavrie ponuku a pohotovosť; žiadna ďalšia otázka, žiadny reštart ani PSCI
        let id = id_ponuky(&a.tlacidlo_napajania(true, true, false, t0), DRUH_PONUKY);
        let v = a.odpovede(&odpoved(id, VOLBA_VYPNUT), true, t0);
        assert_eq!(otazky(&v), vec![(id, "zavri".to_string())], "len zavretie – nič nové");
        assert!(v.contains(&Vystup::Pohotovost) && !v.contains(&Vystup::Restart));
        // H405: pred pohotovosťou sa čierna skrinka zapíše hneď (riadok POHOTOVOST je v tom istom zozname)
        assert!(v.iter().any(Vystup::zapisat_skrinku));
        assert!(a.v_pohotovosti() && !a.pyta_sa() && a.termin(t0).is_none(), "pohotovosť bez časovača");
        let d = dennik(&v);
        assert!(d.iter().any(|r| r.starts_with("POHOTOVOST zacatok dovod=pouzivatel ako=ponuka")), "{d:?}");
        assert!(d.iter().any(|r| r.contains("tv_ukazoval_krabicku=ano")));
        // v pohotovosti tlačidlo napájania (obraz vypnutý) ani Nastavenia nič neotvoria
        assert!(a.tlacidlo_napajania(false, true, false, t0).is_empty());
        assert!(a.z_nastaveni(true, t0).is_empty());
        assert!(a.prebud(Prebudenie::Ovladac, t0 + Duration::from_secs(5)).is_some() && !a.v_pohotovosti());
        // po prebudení 10 s tlačidlo ponuku neotvorí (kontrola Fable 23. 12.) – ďalej čas po tejto lehote
        let t1 = t0 + Duration::from_secs(5) + PO_PREBUDENI;
        // H393: ďalšie stlačenia pri otvorenej ponuke nič nerobia – nič sa nezavrie ani neuspí (uspí len OK)
        let id = id_ponuky(&a.tlacidlo_napajania(true, true, false, t1), DRUH_PONUKY);
        for ms in [100u64, 600, 1_500, 5_000] {
            let v = a.tlacidlo_napajania(true, true, false, t1 + Duration::from_millis(ms));
            assert!(otazky(&v).is_empty() && !v.contains(&Vystup::Pohotovost), "{ms} ms: {v:?}");
            assert!(a.pyta_sa() && !a.v_pohotovosti(), "{ms} ms");
        }
        a.odpovede(&odpoved(id, crate::otazka::SPAT), true, t1 + Duration::from_secs(6));
        assert!(!a.pyta_sa());
        let t2 = t1 + Duration::from_secs(7);
        // Vypnúť obraz
        let id = id_ponuky(&a.tlacidlo_napajania(true, true, false, t2), DRUH_PONUKY);
        let v = a.odpovede(&odpoved(id, VOLBA_OBRAZ), true, t2);
        assert!(v.contains(&Vystup::VypniObraz) && !v.contains(&Vystup::Pohotovost));
        assert!(v.iter().any(Vystup::zapisat_skrinku), "H405: aj len obraz – čierna skrinka hneď");
        assert!(!a.pyta_sa() && !a.v_pohotovosti());
        // Reštartovať – ten istý panel „Reštartujem…“, reštart, počas neho nič nové
        let id = id_ponuky(&a.tlacidlo_napajania(true, true, false, t2), DRUH_PONUKY);
        let v = a.odpovede(&odpoved(id, VOLBA_RESTART), true, t2);
        assert_eq!(otazky(&v), vec![(id, DRUH_RESTARTUJE.to_string())]);
        assert!(v.contains(&Vystup::Restart) && a.restartuje() && !a.pyta_sa());
        assert!(a.tlacidlo_napajania(true, true, false, t2 + Duration::from_secs(3)).is_empty());
        assert!(a.z_nastaveni(true, t0).is_empty());
        // Nastavenia → tá istá ponuka
        let mut b = Vypnutie::default();
        let v = b.z_nastaveni(true, t0);
        assert_eq!(otazky(&v).len(), 1);
        id_ponuky(&v, DRUH_PONUKY);
        assert!(!v.contains(&Vystup::KlavesDomov) && b.pyta_sa());
        assert!(b.z_nastaveni(true, t0).is_empty(), "druhá žiadosť – ponuka už je");
        let mut c = Vypnutie::default();
        assert!(!c.z_nastaveni(false, t0).iter().any(|x| matches!(x, Vystup::Domovu(_))));
    }

    /// **H382 (brána H318):** Vypnúť, Reštartovať ani Vypnúť obraz od robota (Hýfa) neplatia – ponuka ostane;
    /// Späť smie ktokoľvek.
    #[test]
    fn h382_brana_cloveka() {
        let t0 = Instant::now();
        let mut a = Vypnutie::default();
        let id = id_ponuky(&a.tlacidlo_napajania(true, true, false, t0), DRUH_PONUKY);
        for slovo in [VOLBA_VYPNUT, VOLBA_RESTART, VOLBA_OBRAZ] {
            let v = a.odpovede(&odpoved(id, slovo), false, t0);
            assert!(otazky(&v).is_empty() && a.pyta_sa(), "robot: {slovo} {v:?}");
            assert!(
                !v.iter().any(|x| matches!(x, Vystup::Pohotovost | Vystup::Restart | Vystup::VypniObraz))
            );
        }
        let v = a.odpovede(&odpoved(id, crate::otazka::SPAT), false, t0);
        assert_eq!(otazky(&v), vec![(id, "zavri".to_string())]);
        assert!(!a.pyta_sa());
    }

    /// **H382:** prebudenie z pohotovosti – ovládač krabičky, tlačidlo a výber vstupu na televízore vždy (po prvej
    /// sekunde); televízor, ktorý sa zapol a pýta sa na aktívny zdroj, len keď pred pohotovosťou ukazoval krabičku.
    /// Riadky čiernej skrinky `POHOTOVOST koniec dovod=…`.
    #[test]
    fn h382_prebudenie_z_pohotovosti() {
        let t0 = Instant::now();
        let s5 = t0 + Duration::from_secs(5);
        let uspi = |tv: bool| {
            let mut a = Vypnutie::default();
            a.tv_ukazuje(tv);
            let id = id_ponuky(&a.tlacidlo_napajania(true, true, false, t0), DRUH_PONUKY);
            a.odpovede(&odpoved(id, VOLBA_VYPNUT), true, t0);
            assert!(a.v_pohotovosti());
            a
        };
        // mimo pohotovosti nič
        assert_eq!(Vypnutie::default().prebud(Prebudenie::Ovladac, s5), None);
        // doznievanie stlačenia OK nič
        let mut a = uspi(true);
        assert_eq!(a.prebud(Prebudenie::Ovladac, t0 + Duration::from_millis(300)), None);
        assert!(a.v_pohotovosti());
        assert_eq!(
            a.prebud(Prebudenie::Ovladac, s5).as_deref(),
            Some("POHOTOVOST koniec dovod=ovladac trvanie_s=5 (H382)")
        );
        assert!(!a.v_pohotovosti() && a.prebud(Prebudenie::Ovladac, s5).is_none(), "raz");
        for (p, slova) in [
            (Prebudenie::TlacidloTv, "dovod=tv cec=tlacidlo"),
            (Prebudenie::VstupTv, "dovod=tv cec=vstup"),
            (Prebudenie::TvZapnuty, "dovod=tv cec=zapnuty"),
        ] {
            let mut a = uspi(true);
            let r = a.prebud(p, s5).expect("prebudí");
            assert!(r.starts_with("POHOTOVOST koniec ") && r.contains(slova), "{r}");
        }
        // televízor ukazoval iný vstup: jeho zapnutie (Request Active Source) krabičku neprebudí, výber vstupu áno
        let mut b = uspi(false);
        assert_eq!(b.prebud(Prebudenie::TvZapnuty, s5), None);
        assert!(b.v_pohotovosti());
        assert!(b.prebud(Prebudenie::VstupTv, s5).is_some());
    }

    /// **H382 (kontrola Fable 23. 12.):** po prebudení tlačidlo napájania 10 s ponuku neotvorí – opakované stláčanie
    /// pri tmavej obrazovke (televízor sa ešte budí) krabičku znova neuspí; po 10 s ponuka ako vždy.
    #[test]
    fn h382_po_prebudeni_tlacidlo_neuspi() {
        let t0 = Instant::now();
        let mut a = Vypnutie::default();
        let id = id_ponuky(&a.tlacidlo_napajania(true, true, false, t0), DRUH_PONUKY);
        a.odpovede(&odpoved(id, VOLBA_VYPNUT), true, t0);
        assert!(a.v_pohotovosti());
        let s5 = t0 + Duration::from_secs(5);
        assert!(a.prebud(Prebudenie::Ovladac, s5).is_some());
        // druhé a tretie stlačenie do 10 s: len riadok denníka, žiadna ponuka ani pohotovosť
        for d in [500u64, 1_200, 9_500] {
            let v = a.tlacidlo_napajania(true, true, false, s5 + Duration::from_millis(d));
            assert!(otazky(&v).is_empty(), "{d} ms: {v:?}");
            assert!(dennik(&v).iter().any(|r| r.contains("po prebudení")), "{d} ms");
            assert!(!a.v_pohotovosti());
        }
        // po 10 s ponuka znova
        let v = a.tlacidlo_napajania(true, true, false, s5 + PO_PREBUDENI);
        assert_eq!(otazky(&v).len(), 1, "{v:?}");
    }

    /// **H382:** poradie panelov reštartu podľa fázy vlákna: Reštartujem… (hneď z odpovede) → (Dokončujem
    /// aktualizáciu… → Reštartujem…) → (zlyhalo → oznam s OK, ktoré ho zavrie). Každý panel raz; nezačatý reštart
    /// panel zavrie.
    #[test]
    fn h382_poradie_krokov_restartu() {
        let t0 = Instant::now();
        let restart = |a: &mut Vypnutie| {
            let id = id_ponuky(&a.tlacidlo_napajania(true, true, false, t0), DRUH_PONUKY);
            assert!(a.odpovede(&odpoved(id, VOLBA_RESTART), true, t0).contains(&Vystup::Restart));
            id
        };
        let mut a = Vypnutie::default();
        let id = restart(&mut a);
        assert!(a.termin(t0).is_some_and(|t| t <= t0 + Duration::from_secs(1)), "počas reštartu často");
        assert!(a.krok(Faza::Nic, t0).is_empty());
        assert!(a.krok(Faza::Restartuje, t0).is_empty(), "nápis už je z odpovede");
        let mut b = Vypnutie::default();
        let id_b = restart(&mut b);
        assert_eq!(otazky(&b.krok(Faza::CakaNaAktualizaciu, t0)), vec![(id_b, DRUH_CAKA.to_string())]);
        assert!(b.krok(Faza::CakaNaAktualizaciu, t0).is_empty(), "raz");
        assert_eq!(otazky(&b.krok(Faza::Restartuje, t0)), vec![(id_b, DRUH_RESTARTUJE.to_string())]);
        let v = a.krok(Faza::Zlyhalo, t0);
        assert_eq!(otazky(&v), vec![(id, DRUH_ZLYHALO.to_string())]);
        assert!(a.restartuje(), "po zlyhaní sa nič nové nespúšťa, kým človek nepotvrdí oznam");
        let v = a.odpovede(&odpoved(id, "ok"), false, t0);
        assert_eq!(otazky(&v), vec![(id, "zavri".to_string())]);
        assert!(!a.restartuje());
        // nezačatý (iný reštart prebieha)
        let mut c = Vypnutie::default();
        let id = restart(&mut c);
        assert_eq!(otazky(&c.nezacalo()), vec![(id, "zavri".to_string())]);
        assert!(!c.restartuje() && c.nezacalo().is_empty());
    }

    /// **H382:** fáza vlákna cez atomické číslo tam aj späť.
    #[test]
    fn h382_faza_vlakna() {
        for f in [Faza::CakaNaAktualizaciu, Faza::Restartuje, Faza::Zlyhalo, Faza::Nic] {
            nastav_fazu(f);
            assert_eq!(faza(), f);
        }
    }

    /// **H376:** odpojenie oddielov – len disky (FAT, exFAT, ext4), nie koreň, nie proc/sys/tmpfs/squashfs/overlay;
    /// vnorené skôr; medzera v mene (`\040`).
    #[test]
    fn h376_oddiely_na_odpojenie() {
        let m = "rootfs / rootfs rw 0 0\n\
                 proc /proc proc rw 0 0\n\
                 tmpfs /run tmpfs rw 0 0\n\
                 /dev/sda1 /mnt/kluc vfat rw 0 0\n\
                 /dev/loop0 /sys squashfs ro 0 0\n\
                 overlay /novy overlay rw 0 0\n\
                 /dev/sda2 /mnt/kluc/data ext4 rw 0 0\n\
                 /dev/sdb1 /mnt/USB\\040disk exfat ro 0 0\n\
                 /dev/mmcblk1p2 / ext4 rw 0 0\n";
        assert_eq!(oddiely_na_odpojenie(m), vec!["/mnt/USB disk", "/mnt/kluc/data", "/mnt/kluc"]);
        assert!(oddiely_na_odpojenie("").is_empty());
    }

    /// **H382:** riadky reštartu a pohotovosti sú dôležité (idú do kruhu riadkov čiernej skrinky na kľúči).
    #[cfg(target_os = "linux")]
    #[test]
    fn h382_riadky_skrinky_dolezite() {
        assert!(crate::cierna_skrinka::je_dolezity(RIADOK_SKRINKY));
        assert!(crate::cierna_skrinka::je_dolezity("POHOTOVOST zacatok dovod=pouzivatel ako=ponuka"));
        assert!(crate::cierna_skrinka::je_dolezity("POHOTOVOST koniec dovod=tv cec=vstup trvanie_s=9"));
        assert_eq!(KEY_POWER, 116);
        assert_eq!(
            crate::ovladac::z_klavesu(KEY_POWER),
            None,
            "Domov tlačidlo napájania nepozná – rieši KLÍČ"
        );
    }

    /// **H405 (24. 12.):** čierna skrinka sa zapíše hneď len po pohotovosti a „len obraz“ – nie po otvorení ponuky,
    /// Späť, riadku denníka ani pri reštarte (ten zapisuje sám pred zámkami karty).
    #[test]
    fn h405_zapis_skrinky_pri_vypnuti() {
        assert!(Vystup::Pohotovost.zapisat_skrinku() && Vystup::VypniObraz.zapisat_skrinku());
        for v in [
            Vystup::Restart,
            Vystup::KlavesDomov,
            Vystup::Dennik("POHOTOVOST zacatok".into()),
            Vystup::Domovu("OTAZKA".into()),
        ] {
            assert!(!v.zapisat_skrinku(), "{v:?}");
        }
        let t0 = Instant::now();
        let mut a = Vypnutie::default();
        let v = a.tlacidlo_napajania(true, true, false, t0);
        assert!(!v.iter().any(Vystup::zapisat_skrinku), "otvorenie ponuky nič nezapisuje");
        let v = a.odpovede(&odpoved(id_ponuky(&v, DRUH_PONUKY), crate::otazka::SPAT), true, t0);
        assert!(!v.iter().any(Vystup::zapisat_skrinku), "Späť nič nezapisuje");
        // Nastavenia → Vypnúť krabičku → ponuka → Vypnúť = pohotovosť so zápisom
        let v = a.z_nastaveni(true, t0 + Duration::from_secs(1));
        let v =
            a.odpovede(&odpoved(id_ponuky(&v, DRUH_PONUKY), VOLBA_VYPNUT), true, t0 + Duration::from_secs(2));
        assert!(a.v_pohotovosti() && v.iter().any(Vystup::zapisat_skrinku), "{v:?}");
    }

    /// **H440 (posudok Fable 25. 12., bod 4):** dlaždica Vypnúť na Domove – tá istá ponuka ako tlačidlo napájania
    /// a Nastavenia (bez klávesu Domov – Domov je na obrazovke), Vypnúť = pohotovosť so zápisom čiernej skrinky (H405),
    /// voľba len od človeka (H318), druhá žiadosť pri otvorenej ponuke nič; denník povie odkiaľ.
    #[test]
    fn h440_ponuka_z_dlazdice_domova() {
        let t0 = Instant::now();
        let mut a = Vypnutie::default();
        let v = a.ziadost_domova(Odkial::Dlazdica, true, t0);
        let id = id_ponuky(&v, DRUH_PONUKY);
        assert!(!v.contains(&Vystup::KlavesDomov) && a.pyta_sa());
        assert!(dennik(&v).iter().any(|r| r.contains("z dlaždice Domova")), "{:?}", dennik(&v));
        assert!(a.ziadost_domova(Odkial::Dlazdica, true, t0).is_empty(), "druhá žiadosť – ponuka už je");
        assert!(a.tlacidlo_napajania(true, true, false, t0).iter().all(|x| matches!(x, Vystup::Dennik(_))));
        let v = a.odpovede(&odpoved(id, VOLBA_VYPNUT), false, t0);
        assert!(!v.contains(&Vystup::Pohotovost) && a.pyta_sa(), "nie od človeka – nič");
        let v = a.odpovede(&odpoved(id, VOLBA_VYPNUT), true, t0);
        assert!(a.v_pohotovosti() && v.iter().any(Vystup::zapisat_skrinku), "{v:?}");
        let mut b = Vypnutie::default();
        assert!(
            !b.ziadost_domova(Odkial::Dlazdica, false, t0).iter().any(|x| matches!(x, Vystup::Domovu(_)))
        );
    }

    /// **H453 (vlastník 25. 12. 15:07 – ochrana pred omylom):** ponuka z dlaždice Domova má predvolené Späť (pole
    /// `predvolene=spat`, denník to povie); tlačidlo napájania a Nastavenia bez poľa – kurzor na Vypnúť (H382).
    #[test]
    fn h453_dlazdica_predvolene_spat() {
        let t0 = Instant::now();
        let riadok = |v: &[Vystup]| {
            v.iter()
                .find_map(|x| match x {
                    Vystup::Domovu(r) if r.contains(DRUH_PONUKY) => Some(r.clone()),
                    _ => None,
                })
                .expect("ponuka")
        };
        let mut a = Vypnutie::default();
        let v = a.ziadost_domova(Odkial::Dlazdica, true, t0);
        assert!(riadok(&v).ends_with(" predvolene=spat"), "{}", riadok(&v));
        assert!(dennik(&v).iter().any(|r| r.contains("predvolene=spat")), "{:?}", dennik(&v));
        for (mut b, z) in [(Vypnutie::default(), true), (Vypnutie::default(), false)] {
            let v = if z { b.tlacidlo_napajania(true, true, false, t0) } else { b.z_nastaveni(true, t0) };
            assert!(!riadok(&v).contains(POLE_PREDVOLENE), "{}", riadok(&v));
        }
    }

    /// **Fronta C bod 7:** časovač vypnutia vypršal → pohotovosť (čierna skrinka hneď, `ako=casovac`); pri otvorenej
    /// ponuke ani v pohotovosti nič.
    #[test]
    fn c7_casovac_pohotovost() {
        use orchidea_tv::casovac::{PrikazCasovaca as P, VolbaCasovaca as V};
        let t0 = Instant::now();
        let min = Duration::from_secs(60);
        // hodiny časovača od t0 (inak by budenie posunul rozdiel Instant::now v default – menej ako 1 ms)
        let novy = || Vypnutie {
            casovac: crate::casovac_vypnutia::CasovacVypnutia::novy(t0),
            ..Vypnutie::default()
        };
        let mut a = novy();
        assert!(
            a.casovac_krok((vec![P::Nastav(Some(V::Minuty(15)))], false, true), t0)
                .iter()
                .all(|x| matches!(x, Vystup::Dennik(_)))
        );
        assert_eq!(a.termin(t0 + min), Some(t0 + 14 * min), "budenie na poslednú minútu");
        let v = a.casovac_krok((Vec::new(), false, false), t0 + 14 * min);
        assert!(v.contains(&Vystup::Domovu("CASOVAC_UPOZORNENIE 60".into())), "{v:?}");
        let v = a.casovac_krok((Vec::new(), false, false), t0 + 15 * min);
        assert!(v.contains(&Vystup::Pohotovost) && a.v_pohotovosti(), "{v:?}");
        assert!(dennik(&v).iter().any(|r| r.contains("ako=casovac")), "{:?}", dennik(&v));
        assert!(v.iter().any(Vystup::zapisat_skrinku));
        assert!(v.contains(&Vystup::Domovu(orchidea_tv::casovac::RIADOK_ZRUSENY.into())));
        assert!(!a.vypni_casovacom(t0).contains(&Vystup::Pohotovost), "v pohotovosti nič");
        // v pohotovosti (vypol človek) sa časovač zruší
        let mut b = novy();
        b.casovac_krok((vec![P::Nastav(Some(V::Minuty(30)))], false, true), t0);
        b.zacni_pohotovost(t0, "test");
        let v = b.casovac_krok((Vec::new(), false, false), t0 + min);
        assert!(v.contains(&Vystup::Domovu(orchidea_tv::casovac::RIADOK_ZRUSENY.into())), "{v:?}");
        assert_eq!(b.termin(t0 + min), None);
        // pri otvorenej ponuke nič
        let mut c = Vypnutie::default();
        c.z_nastaveni(true, t0);
        assert!(c.pyta_sa());
        assert!(!c.vypni_casovacom(t0).contains(&Vystup::Pohotovost), "pri ponuke ešte nie");
    }

    /// **H482 (audit Fable):** časovač vypršal pri otvorenej ponuke vypnutia – po jej zatvorení (Späť) pohotovosť;
    /// po „Vypnúť“ len jedna pohotovosť; bez ponuky ako doteraz.
    #[test]
    fn h482_casovac_po_zatvoreni_ponuky() {
        use orchidea_tv::casovac::{PrikazCasovaca as P, VolbaCasovaca as V};
        let t0 = Instant::now();
        let min = Duration::from_secs(60);
        let novy = || Vypnutie {
            casovac: crate::casovac_vypnutia::CasovacVypnutia::novy(t0),
            ..Vypnutie::default()
        };
        for (volba, pohotovosti) in [(crate::otazka::SPAT, 1), (VOLBA_VYPNUT, 0)] {
            let mut a = novy();
            a.casovac_krok((vec![P::Nastav(Some(V::Minuty(15)))], false, true), t0);
            let v = a.z_nastaveni(true, t0 + 14 * min);
            let id = id_ponuky(&v, DRUH_PONUKY);
            let v = a.casovac_krok((Vec::new(), false, false), t0 + 15 * min);
            assert!(!v.contains(&Vystup::Pohotovost) && a.pyta_sa(), "ponuka otvorená – čaká {v:?}");
            assert!(dennik(&v).iter().any(|r| r.contains("po zatvorení ponuky")), "{v:?}");
            let o = a.odpovede(&odpoved(id, volba), true, t0 + 15 * min + Duration::from_secs(5));
            let v = a.casovac_krok((Vec::new(), false, false), t0 + 15 * min + Duration::from_secs(6));
            assert!(a.v_pohotovosti(), "{volba}: {o:?} {v:?}");
            assert_eq!(v.iter().filter(|x| **x == Vystup::Pohotovost).count(), pohotovosti, "{volba}");
            if pohotovosti == 1 {
                assert!(dennik(&v).iter().any(|r| r.contains("ako=casovac_po_ponuke")), "{v:?}");
            }
            let v = a.casovac_krok((Vec::new(), false, false), t0 + 20 * min);
            assert!(!v.contains(&Vystup::Pohotovost), "len raz");
        }
    }
}

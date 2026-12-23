//! **H343 (A, 21. 12. 2026) – strážca života: tep procesu TV, podmienené kŕmenie strážneho časovača a dôvod
//! predošlého štartu pre zberač.**
//!
//! **Prečo [F]:** hardvérový strážny časovač (R99, 15 s) kŕmila hlavná slučka KLÍČA **bez podmienky** – reštartoval
//! dosku, len keď stála sama hlavná slučka. Zamrznutý proces TV (Domov) si KLÍČ všimol až po tlačidle Domov alebo po
//! konci filmu (poistka H43 – „nič periodické“); kým nikto nič nestlačil, obrazovka stála bez zásahu. Riadky
//! záznamníka pádov (R216, R238) išli len do miestneho denníka (`hlas`), zberač po nečakanom štarte dôvod nevidel.
//!
//! **Čo pribudlo:**
//! - **Tep procesu TV** ([`TepTv`]): KLÍČ raz za [`PERIODA_TEPU`] pošle Domovu riadok [`OTAZKA_TEPU`]; odpovie
//!   **vlákno vstupu** Domova riadkom [`ODPOVED_TEPU`] `caka=<0|1> vek_ms=<n>` – či hlavná slučka Domova práve čaká
//!   na vstup (zdravý pokoj aj film: slučka čaká na správu prehrávača) a pred koľkými ms naposledy prešla bodom
//!   čakania. Bez odpovede [`BEZ_ODPOVEDE_NAJVIAC`]-krát po sebe (proces stojí celý), alebo slučka mimo čakania dlhšie
//!   ako [`SLUCKA_STOJI`] → KLÍČ skupinu procesov Domova ukončí a Domov spustí znova (tá istá cesta ako poistka H43:
//!   SIGTERM, po 2 s SIGKILL, Domov o 2 s). Od zamrznutia po nový Domov najviac ≈ 30 s.
//! - **Stupňovanie** ([`Eskalacia`]): [`OBNOV_DO_RESTARTU`] obnovy tepom (alebo procesy Domova, ktoré neskončili ani
//!   po SIGKILL) v okne [`OKNO_OBNOV`] → riadený reštart krabičky (H196 – dôvod na kartu aj zberaču, strop 3 za
//!   hodinu H198).
//! - **Kŕmenie strážneho časovača** ([`smie_krmit`]): keď riadený reštart (strážca siete, opustený prehrávač,
//!   stupňovanie tepu) bol prijatý a doska do [`KRMENIE_PO_RESTARTE`] stále beží (zaseknuté vypínanie zariadení aj
//!   núdzový reštart cez sysrq), hlavná slučka prestane kŕmiť – hardvér dosku reštartuje do 15 s.
//! - **Dôvod predošlého štartu zberaču** ([`riadok_startu`]): jeden riadok `STRAZCA_ZIVOTA start …` – skutočne
//!   nastavený čas časovača (ovládač smie žiadaný čas zmeniť), či posledný reštart urobil časovač (ak to ovládač
//!   hlási) a výklad záznamníka pádov (R238).
//!
//! Automaty sú čisté (čas zvonka) – skúšky `h343_` bežia na každom systéme.

use std::time::{Duration, Instant};

/// Otázka KLÍČA procesu TV (riadok na jeho vstup).
pub const OTAZKA_TEPU: &str = "TEP";
/// Odpoveď procesu TV (`TEP_ZIJEM caka=<0|1> vek_ms=<n>`) – nejde do záznamu.
pub const ODPOVED_TEPU: &str = "TEP_ZIJEM";
/// Ako často sa KLÍČ pýta (jeden riadok rúrou – chladný systém: 0,1 prebudenia za sekundu).
pub const PERIODA_TEPU: Duration = Duration::from_secs(10);
/// Do kedy má odpoveď prísť (odpovedá vlákno vstupu – nezávisí od práce hlavnej slučky Domova).
pub const LEHOTA_TEPU: Duration = Duration::from_secs(5);
/// Prvá otázka až po rozbehu Domova (načítanie, vlákno vstupu ešte nemusí bežať).
pub const ROZBEH_TEPU: Duration = Duration::from_secs(60);
/// Toľko otázok po sebe bez odpovede = proces TV stojí.
pub const BEZ_ODPOVEDE_NAJVIAC: u8 = 2;
/// Hlavná slučka Domova mimo čakania na vstup dlhšie ako toto = zaseknutá (sieťové volania Domova majú lehoty
/// do 20 s a opakovanie – 90 s je bezpečne nad nimi; tlačidlo Domov ju cez poistku H43 obnoví už po 3 s).
pub const SLUCKA_STOJI: Duration = Duration::from_secs(90);
/// Okno, v ktorom sa počítajú obnovy Domova tepom.
pub const OKNO_OBNOV: Duration = Duration::from_secs(600);
/// Toľko obnov v okne = obnova Domova nepomáha → riadený reštart krabičky.
pub const OBNOV_DO_RESTARTU: usize = 3;
/// Prijatý riadený reštart má do tohto času dosku reštartovať (médiá ≤ 10 s, hlásenie ≤ 4 s, núdzový sysrq po 20 s);
/// potom hlavná slučka prestane kŕmiť strážny časovač.
pub const KRMENIE_PO_RESTARTE: Duration = Duration::from_secs(60);

/// Riadok odpovede procesu TV.
pub fn odpoved_tepu(caka: bool, vek_ms: u64) -> String {
    format!("{ODPOVED_TEPU} caka={} vek_ms={vek_ms}", u8::from(caka))
}

/// Rozbor odpovede: (slučka čaká na vstup, vek posledného bodu čakania v ms). Iný riadok `None`.
pub fn rozbor_odpovede(r: &str) -> Option<(bool, u64)> {
    let z = r.trim().strip_prefix(ODPOVED_TEPU)?.strip_prefix(' ')?;
    let mut caka = None;
    let mut vek = None;
    for p in z.split_whitespace() {
        if let Some(h) = p.strip_prefix("caka=") {
            caka = match h {
                "1" => Some(true),
                "0" => Some(false),
                _ => return None,
            };
        } else if let Some(h) = p.strip_prefix("vek_ms=") {
            vek = Some(h.parse::<u64>().ok()?);
        }
    }
    Some((caka?, vek?))
}

/// Je riadok odpoveďou na tep? (do záznamu nejde)
pub fn je_odpoved_tepu(r: &str) -> bool {
    rozbor_odpovede(r).is_some()
}

/// Prečo tep zlyhal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZlyhanieTepu {
    /// koľko sekúnd proces TV nedal znak života (alebo koľko stojí jeho slučka)
    pub sekund: u64,
    pub dovod: &'static str,
}

/// Čo má KLÍČ urobiť v tomto kroku.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KrokTepu {
    Nic,
    /// poslať procesu TV riadok [`OTAZKA_TEPU`]
    Opytaj,
    /// proces TV stojí – ukončiť jeho skupinu procesov a spustiť Domov znova
    Zlyhanie(ZlyhanieTepu),
}

/// Dôvod zlyhania: proces neodpovedá vôbec.
pub const DOVOD_BEZ_ODPOVEDE: &str = "tep H343: proces TV neodpovedá";
/// Dôvod zlyhania: vlákno vstupu odpovedá, hlavná slučka stojí.
pub const DOVOD_SLUCKA: &str = "tep H343: hlavná slučka Domova stojí";

/// Tep procesu TV – čistý automat (čas zvonka).
#[derive(Debug, Clone)]
pub struct TepTv {
    dalsia: Instant,
    otazka: Option<Instant>,
    bez_odpovede: u8,
    /// posledný znak života (štart alebo posledná odpoveď)
    zivot: Instant,
    /// odpoveď hlási stojacu slučku (ms)
    stoji_ms: Option<u64>,
}

impl TepTv {
    /// `spusteny` = kedy KLÍČ proces TV spustil.
    pub fn novy(spusteny: Instant) -> TepTv {
        TepTv {
            dalsia: spusteny + ROZBEH_TEPU,
            otazka: None,
            bez_odpovede: 0,
            zivot: spusteny,
            stoji_ms: None,
        }
    }

    /// Riadok procesu TV: `true` = bola to odpoveď na tep (do záznamu nejde).
    pub fn odpoved(&mut self, r: &str, teraz: Instant) -> bool {
        let Some((caka, vek_ms)) = rozbor_odpovede(r) else { return false };
        self.otazka = None;
        self.bez_odpovede = 0;
        self.zivot = teraz;
        self.stoji_ms = (!caka && Duration::from_millis(vek_ms) >= SLUCKA_STOJI).then_some(vek_ms);
        true
    }

    /// Krok hlavnej slučky KLÍČA – **po** vybratí čakajúcich riadkov procesu TV (odpoveď, ktorá prišla, kým KLÍČ
    /// spal alebo pracoval, sa neráta ako chýbajúca).
    pub fn krok(&mut self, teraz: Instant) -> KrokTepu {
        if let Some(od) = self.otazka {
            if teraz < od + LEHOTA_TEPU {
                return KrokTepu::Nic;
            }
            self.otazka = None;
            self.bez_odpovede = self.bez_odpovede.saturating_add(1);
            if self.bez_odpovede >= BEZ_ODPOVEDE_NAJVIAC {
                self.bez_odpovede = 0;
                return KrokTepu::Zlyhanie(ZlyhanieTepu {
                    sekund: teraz.saturating_duration_since(self.zivot).as_secs(),
                    dovod: DOVOD_BEZ_ODPOVEDE,
                });
            }
        }
        if let Some(ms) = self.stoji_ms.take() {
            return KrokTepu::Zlyhanie(ZlyhanieTepu { sekund: ms / 1000, dovod: DOVOD_SLUCKA });
        }
        if teraz >= self.dalsia {
            self.otazka = Some(teraz);
            self.dalsia = teraz + PERIODA_TEPU;
            return KrokTepu::Opytaj;
        }
        KrokTepu::Nic
    }

    /// Kedy sa má hlavná slučka KLÍČA najneskôr prebudiť (lehota odpovede alebo ďalšia otázka).
    pub fn termin(&self) -> Instant {
        self.otazka.map_or(self.dalsia, |od| od + LEHOTA_TEPU)
    }
}

/// Stupňovanie: obnovy Domova tepom v okne [`OKNO_OBNOV`] – pri [`OBNOV_DO_RESTARTU`] dôvod riadeného reštartu.
#[derive(Debug, Clone, Default)]
pub struct Eskalacia {
    obnovy: Vec<Instant>,
}

impl Eskalacia {
    /// Ďalšia obnova Domova (alebo jeho procesy opustené po SIGKILL): `Some(dôvod)` = riadený reštart krabičky.
    pub fn obnova(&mut self, teraz: Instant, co: &str) -> Option<String> {
        self.obnovy.retain(|t| teraz.saturating_duration_since(*t) < OKNO_OBNOV);
        self.obnovy.push(teraz);
        if self.obnovy.len() < OBNOV_DO_RESTARTU {
            return None;
        }
        let n = self.obnovy.len();
        self.obnovy.clear();
        Some(format!(
            "strážca života (H343): proces TV obnovený {n}× za {} min a stále stojí (naposledy: {co})",
            OKNO_OBNOV.as_secs() / 60
        ))
    }
}

/// Smie hlavná slučka KLÍČA nakŕmiť strážny časovač? `restart_prijaty_pred` = pred akým časom bol prijatý riadený
/// reštart (`None` – žiadny neprebieha). Zaseknutý reštart dokončí hardvér.
pub fn smie_krmit(restart_prijaty_pred: Option<Duration>) -> bool {
    restart_prijaty_pred.is_none_or(|d| d < KRMENIE_PO_RESTARTE)
}

/// Stav záznamníka pádov po štarte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zaznamnik {
    /// doska nemá `/dev/pmsg0` (bez pamäte ramoops v popise hardvéru)
    Nema,
    /// zapnutý, z predošlého štartu nič (prvý štart, vypnutie napájania)
    Prazdny,
    /// riadkov z predošlého štartu
    Riadky(usize),
}

/// Strážny časovač po otvorení.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Casovac {
    pub ziadany_s: i32,
    /// čas, ktorý ovládač skutočne nastavil (`WDIOC_GETTIMEOUT`); `None` – nedá sa zistiť
    pub nastaveny_s: Option<i32>,
    pub identita: String,
    /// `WDIOC_GETBOOTSTATUS`; bit [`WDIOF_CARDRESET`] = posledný reštart urobil časovač (nie každý ovládač ho hlási)
    pub bootstatus: Option<u32>,
}

/// Bit „posledný reštart urobil strážny časovač“ (linux/watchdog.h).
pub const WDIOF_CARDRESET: u32 = 0x0020;
/// Najdlhší výklad v riadku pre zberač (znaky).
pub const VYKLAD_NAJVIAC: usize = 400;

/// Jeden riadok pre zberač po štarte: `STRAZCA_ZIVOTA start …`. Medzery v hodnotách sú `_` (okrem výkladu na konci).
pub fn riadok_startu(casovac: Option<&Casovac>, zaznamnik: Zaznamnik, vyklad: Option<&str>) -> String {
    let c = match casovac {
        None => "casovac=nie".to_string(),
        Some(c) => format!(
            "casovac=ano ziadany_s={} nastaveny_s={} zhoda={} identita={} reset_casovacom={}",
            c.ziadany_s,
            c.nastaveny_s.map_or_else(|| "?".to_string(), |n| n.to_string()),
            match c.nastaveny_s {
                Some(n) if n == c.ziadany_s => "ano",
                Some(_) => "NIE",
                None => "?",
            },
            if c.identita.trim().is_empty() { "?".to_string() } else { c.identita.trim().replace(' ', "_") },
            match c.bootstatus {
                Some(b) if b & WDIOF_CARDRESET != 0 => "ano",
                Some(_) => "nehlasi",
                None => "?",
            }
        ),
    };
    let z = match zaznamnik {
        Zaznamnik::Nema => "zaznamnik=nema".to_string(),
        Zaznamnik::Prazdny => "zaznamnik=prazdny".to_string(),
        Zaznamnik::Riadky(n) => format!("zaznamnik=riadkov:{n}"),
    };
    let v = match vyklad {
        Some(v) => format!(" vyklad: {}", v.chars().take(VYKLAD_NAJVIAC).collect::<String>()),
        None => String::new(),
    };
    format!("STRAZCA_ZIVOTA start {c} {z} (H343){v}")
}

// ---------------------------------------------------------------------------------------------------------------
// H396 (A, 23. 12. 2026) – reštart s poistkou. Čierna skrinka X96 Max Plus (kľúč a-kluc-23-12, `rezim=pouzivatel`)
// [F]: po „Reštartovať“ posledný riadok KLÍČA „sync hotový … – reštartujem“, od volania `reboot(2)` po nové jadro
// 24 s (2× po sebe); núdzový sysrq (po 20 s) sa nespustil nikdy – strážny časovač (15 s od posledného kŕmenia) bol
// rýchlejší. Ovládač `meson_gxbb_wdt` (jadro 6.18) časovač pri reštarte nezastavuje (nemá `watchdog_stop_on_reboot`).
// Teraz každý reštart správcu ([`restartuj`]): zápis, vyprázdnenie spúšťacieho disku, **strážny časovač na
// [`POISTKA_CASOVAC_S`] a koniec kŕmenia**, značka [`RIADOK_VOLANY`] (čas volania), vlákno so značkami života
// a po [`POISTKA_SYSRQ`] sysrq `b`, potom `reboot(2)`. Po štarte sa plánovaný reštart nepočíta ako pád
// ([`predosly_restart`] → [`RIADOK_PREDOSLY`]) a keď sú hodiny zo siete, riadok [`RIADOK_TRVANIE`] povie, koľko
// trvalo od volania po nové jadro.
// ---------------------------------------------------------------------------------------------------------------

/// **H396:** strážny časovač tesne pred `reboot(2)` (s) – ak doska dovtedy nereštartuje (zaseknuté vypínanie
/// zariadení alebo firmvér, ktorý reštart nevykoná), reštartuje ju hardvér. Hlavná slučka ho už nekŕmi.
pub const POISTKA_CASOVAC_S: i32 = 3;
/// **H396:** núdzový reštart cez sysrq `b` (bez vypínania zariadení), keď správca systému po volaní ešte žije –
/// skôr ako strážny časovač; pomôže aj doskám, ktorých ovládač časovač pri reštarte zastaví (RPi, Allwinner).
pub const POISTKA_SYSRQ: Duration = Duration::from_millis(2000);
/// **H396:** po volaní reštartu značka života do záznamníka pádov – koľko ešte žil správca systému.
pub const ZNACKA_ZIVOTA_KAZDYCH: Duration = Duration::from_millis(250);
/// Bežný čas strážneho časovača (R99) – vráti sa, keď reštart nevyšiel ani poistkou.
pub const BEZNY_CASOVAC_S: i32 = 15;
/// Riadok pred `reboot(2)` (denník, záznamník pádov, čierna skrinka).
pub const RIADOK_VOLANY: &str = "RESTART_VOLANY";
/// Značka života po volaní (len záznamník pádov – nie čierna skrinka).
pub const ZNACKA_ZIVOTA: &str = "reštart: správca systému žije";
/// Riadok pred núdzovým sysrq `b`.
pub const RIADOK_SYSRQ: &str = "RESTART_SYSRQ";
/// Riadok po štarte: predošlý štart skončil plánovaným reštartom (nie pád).
pub const RIADOK_PREDOSLY: &str = "RESTART_PREDOSLY";
/// Riadok po štarte, keď sú hodiny zo siete: od volania reštartu po nové jadro.
pub const RIADOK_TRVANIE: &str = "RESTART_TRVANIE";
/// Riadok, keď doska nereštartovala ani poistkou.
pub const RIADOK_ZLYHAL: &str = "RESTART_ZLYHAL";
/// Hodiny pred 1. 1. 2026 nie sú platné (bez SNTP) – čas sa neráta (ms).
const PLATNE_HODINY_MS: u64 = 1_767_225_600_000;
/// Dlhší „reštart“ už nie je reštart (napr. krabička stála vypnutá) – riadok trvania sa nedá.
const TRVANIE_NAJVIAC_MS: u64 = 15 * 60 * 1000;

/// **H396:** kroky reštartu správcu v poradí ([`restartuj`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KrokRestartu {
    /// `sync` a vyprázdnenie spúšťacieho disku (nie vstavaná eMMC) – strážny časovač sa ešte kŕmi, dlhý zápis
    /// nesmie skončiť reštartom
    Zapis,
    /// hlavná slučka prestane kŕmiť, strážny časovač na [`POISTKA_CASOVAC_S`]
    KratkyCasovac,
    /// riadok [`RIADOK_VOLANY`] (čas volania)
    Znacka,
    /// vlákno: značky života a po [`POISTKA_SYSRQ`] sysrq `b`
    Nudzovy,
    /// `reboot(2)` (`LINUX_REBOOT_CMD_RESTART` – na Amlogic PSCI SYSTEM_RESET do firmvéru)
    Restart,
}

/// **H396:** poradie krokov reštartu; `casovac` = správca má otvorený strážny časovač.
pub fn kroky_restartu(casovac: bool) -> Vec<KrokRestartu> {
    let mut v = vec![KrokRestartu::Zapis];
    if casovac {
        v.push(KrokRestartu::KratkyCasovac);
    }
    v.extend([KrokRestartu::Znacka, KrokRestartu::Nudzovy, KrokRestartu::Restart]);
    v
}

/// **H396:** riadok pred `reboot(2)`; `casovac_s` = čas, ktorý ovládač časovača nastavil (`None` – bez časovača),
/// `unix_ms` = čas volania (`None` – hodiny bez siete).
pub fn riadok_volany(kto: &str, casovac_s: Option<i32>, unix_ms: Option<u64>) -> String {
    format!(
        "{RIADOK_VOLANY} kto={kto} casovac_s={} sysrq_ms={} unix_ms={} (H396)",
        casovac_s.map_or_else(|| "-".to_string(), |s| s.to_string()),
        POISTKA_SYSRQ.as_millis(),
        unix_ms.filter(|&t| t >= PLATNE_HODINY_MS).map_or_else(|| "-".to_string(), |t| t.to_string())
    )
}

/// **H396:** značka života `po_ms` po volaní reštartu.
pub fn riadok_zivota(po_ms: u64) -> String {
    format!("{ZNACKA_ZIVOTA} po_ms={po_ms} (H396)")
}

/// **H396:** riadok pred núdzovým sysrq `b`.
pub fn riadok_sysrq(po_ms: u64) -> String {
    format!("{RIADOK_SYSRQ} po_ms={po_ms} – reboot(2) dosku nereštartoval, núdzový sysrq b (H396)")
}

/// **H396:** predošlý štart skončil plánovaným reštartom (výklad záznamníka pádov).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PredoslyRestart {
    pub kto: String,
    pub casovac_s: String,
    /// čas volania (ms od 1. 1. 1970), ak boli hodiny zo siete
    pub unix_ms: Option<u64>,
    /// posledná značka života (ms po volaní; 0 = žiadna)
    pub zil_ms: u64,
    /// správca stihol núdzový sysrq `b`
    pub sysrq: bool,
    /// čo zapísala konzola jadra: `restarting` (jadro vypol zariadenia a volá firmvér), `sysrq`, `nic`, `?` (bez
    /// záznamu konzoly)
    pub jadro: &'static str,
}

impl PredoslyRestart {
    pub fn riadok(&self) -> String {
        format!(
            "{RIADOK_PREDOSLY} kto={} casovac_s={} spravca_zil_ms={} sysrq={} jadro={} (H396) – plánovaný reštart, \
             nie pád",
            self.kto,
            self.casovac_s,
            self.zil_ms,
            if self.sysrq { "ano" } else { "nie" },
            self.jadro
        )
    }
}

/// Hodnota `kluc=` v riadku.
fn hodnota<'a>(r: &'a str, kluc: &str) -> Option<&'a str> {
    r.split_whitespace().find_map(|w| w.strip_prefix(kluc)?.strip_prefix('='))
}

/// **H396:** skončil predošlý štart plánovaným reštartom? `riadky` = výstup záznamníka pádov (`pmsg-ramoops-0: [čas]
/// text`, `console-ramoops-0: …`). Áno, keď posledný riadok KLÍČA [`RIADOK_VOLANY`] nasledujú len značky života
/// a [`RIADOK_SYSRQ`] (tep sa nepočíta). Inak `None` – výklad pádu ako doteraz (R238).
pub fn predosly_restart(riadky: &[String]) -> Option<PredoslyRestart> {
    let klic: Vec<&str> = riadky
        .iter()
        .filter(|r| r.starts_with("pmsg"))
        .map(|r| r.split_once(": ").map_or(r.as_str(), |(_, t)| t))
        .map(|t| t.split_once("] ").map_or(t, |(_, t)| t))
        .filter(|t| !t.starts_with("tep: "))
        .collect();
    let i = klic.iter().rposition(|t| t.starts_with(RIADOK_VOLANY))?;
    let potom = &klic[i + 1..];
    if !potom.iter().all(|t| t.starts_with(ZNACKA_ZIVOTA) || t.starts_with(RIADOK_SYSRQ)) {
        return None;
    }
    let volany = klic[i];
    let zil_ms = potom
        .iter()
        .filter(|t| t.starts_with(ZNACKA_ZIVOTA))
        .filter_map(|t| hodnota(t, "po_ms")?.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    let konzola: Vec<&str> = riadky.iter().filter(|r| r.starts_with("console")).map(String::as_str).collect();
    let jadro = if konzola.iter().any(|r| r.contains("Restarting system")) {
        "restarting"
    } else if konzola.iter().any(|r| r.contains("sysrq: Resetting")) {
        "sysrq"
    } else if konzola.is_empty() {
        "?"
    } else {
        "nic"
    };
    Some(PredoslyRestart {
        kto: hodnota(volany, "kto").unwrap_or("?").to_string(),
        casovac_s: hodnota(volany, "casovac_s").unwrap_or("?").to_string(),
        unix_ms: hodnota(volany, "unix_ms").and_then(|t| t.parse().ok()).filter(|&t| t >= PLATNE_HODINY_MS),
        zil_ms,
        sysrq: potom.iter().any(|t| t.starts_with(RIADOK_SYSRQ)),
        jadro,
    })
}

/// **H396:** riadok trvania reštartu – od volania (`volanie_unix_ms`, predošlý štart) po štart tohto jadra
/// (`teraz_unix_ms − hore_ms`). `None`, kým hodiny nie sú zo siete, alebo keď čas nedáva zmysel.
pub fn riadok_trvania(kto: &str, volanie_unix_ms: u64, teraz_unix_ms: u64, hore_ms: u64) -> Option<String> {
    if volanie_unix_ms < PLATNE_HODINY_MS || teraz_unix_ms < PLATNE_HODINY_MS {
        return None;
    }
    let jadro_ms = teraz_unix_ms.checked_sub(hore_ms)?;
    let trvanie = jadro_ms.checked_sub(volanie_unix_ms)?;
    (trvanie <= TRVANIE_NAJVIAC_MS).then(|| {
        format!(
            "{RIADOK_TRVANIE} kto={kto} od_volania_po_jadro_ms={trvanie} poistka_casovac_s={POISTKA_CASOVAC_S} \
             (H396)"
        )
    })
}

/// Riadky pre zberač, kým nie je zapnutý (štart: záznamník pádov a časovač sa čítajú skôr ako nastavenie zberača).
#[cfg(target_os = "linux")]
mod beh {
    use std::sync::Mutex;

    static PRE_ZBERACA: Mutex<Vec<String>> = Mutex::new(Vec::new());
    /// Najviac toľko čakajúcich riadkov (štart ich dáva 1–2).
    const NAJVIAC: usize = 8;

    /// Riadok zberaču, keď sa zapne.
    pub fn zapamataj(riadok: String) {
        let mut g = crate::posledna_sanca::zamkni(&PRE_ZBERACA);
        if g.len() < NAJVIAC {
            g.push(riadok);
        }
    }

    /// Čakajúce riadky (raz).
    pub fn vezmi() -> Vec<String> {
        std::mem::take(&mut *crate::posledna_sanca::zamkni(&PRE_ZBERACA))
    }
}

#[cfg(target_os = "linux")]
pub use beh::{vezmi, zapamataj};

/// **H396:** reštart správcu s poistkou (strážny časovač, sysrq) a čakanie na riadok trvania po štarte.
#[cfg(target_os = "linux")]
mod restart_beh {
    use super::*;
    use crate::linux::hlas;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

    /// Deskriptor strážneho časovača hlavnej slučky (`-1` – nie je). Súbor drží hlavná slučka celý beh.
    static STRAZNY_FD: AtomicI32 = AtomicI32::new(-1);
    /// Reštart je volaný – hlavná slučka časovač nekŕmi.
    static KRMENIE_STOP: AtomicBool = AtomicBool::new(false);
    /// Predošlý plánovaný reštart čaká na hodiny zo siete (riadok trvania).
    static CAKA_TRVANIE: Mutex<Option<(String, u64)>> = Mutex::new(None);
    static CAKA: AtomicBool = AtomicBool::new(false);

    /// Hlavná slučka otvorila strážny časovač (deskriptor žije do konca procesu).
    pub fn zaregistruj_strazny(fd: i32) {
        STRAZNY_FD.store(fd, Ordering::SeqCst);
    }

    /// Smie hlavná slučka kŕmiť? Nie od volania reštartu ([`restartuj`]).
    pub fn krmenie_zastavene() -> bool {
        KRMENIE_STOP.load(Ordering::SeqCst)
    }

    fn unix_ms() -> Option<u64> {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64;
        (t >= PLATNE_HODINY_MS).then_some(t)
    }

    /// Spúšťací disk (USB kľúč, karta) – vyprázdnenie jeho vyrovnávacej pamäte (`fsync` celého disku = príkaz
    /// FLUSH, ak disk zapisuje cez vlastnú pamäť). Vstavaná pamäť (eMMC) nikdy. Vráti meno disku.
    fn vyprazdni_spustaci() -> Option<String> {
        let disk = crate::aktualizacia::spustaci_disk()?;
        let disk = disk.trim_start_matches("/dev/").to_string();
        if disk.is_empty()
            || !disk.bytes().all(|b| b.is_ascii_alphanumeric())
            || crate::zaznam::druh_disku(&disk).1 == "eMMC"
        {
            return None;
        }
        std::fs::File::open(format!("/dev/{disk}")).and_then(|f| f.sync_all()).ok()?;
        Some(disk)
    }

    /// **H396:** reštart krabičky správcom systému – kroky [`kroky_restartu`]. Vráti sa len vtedy, keď dosku
    /// nereštartoval `reboot(2)`, sysrq `b` ani strážny časovač do [`POISTKA_CASOVAC_S`] + 5 s; potom sa vráti bežný
    /// čas časovača a kŕmenie (riadok [`RIADOK_ZLYHAL`]) a volajúci pokračuje ako pri zlyhaní doteraz.
    pub fn restartuj(kto: &str) -> std::io::Error {
        let fd = STRAZNY_FD.load(Ordering::SeqCst);
        let mut casovac_s = None;
        let mut chyba = std::io::Error::other("reštart sa nevolal");
        for k in kroky_restartu(fd >= 0) {
            match k {
                KrokRestartu::Zapis => {
                    crate::sys::zapis_vyrovnavacie();
                    let _ = vyprazdni_spustaci();
                }
                KrokRestartu::KratkyCasovac => {
                    KRMENIE_STOP.store(true, Ordering::SeqCst);
                    casovac_s = crate::sys::strazny_cas_fd(fd, POISTKA_CASOVAC_S).ok();
                }
                KrokRestartu::Znacka => hlas(&riadok_volany(kto, casovac_s, unix_ms())),
                KrokRestartu::Nudzovy => {
                    let _ = std::thread::Builder::new().name("restart-poistka".into()).spawn(|| {
                        let od = Instant::now();
                        loop {
                            std::thread::sleep(ZNACKA_ZIVOTA_KAZDYCH);
                            let po_ms = od.elapsed().as_millis() as u64;
                            if po_ms >= POISTKA_SYSRQ.as_millis() as u64 {
                                hlas(&riadok_sysrq(po_ms));
                                let _ = std::fs::write("/proc/sysrq-trigger", b"b");
                                return;
                            }
                            crate::linux::do_zaznamnika(&riadok_zivota(po_ms));
                        }
                    });
                }
                KrokRestartu::Restart => chyba = crate::sys::vypni(true),
            }
        }
        // doska stále beží – časovač (ak je) mal reštartovať do POISTKA_CASOVAC_S
        std::thread::sleep(Duration::from_secs(POISTKA_CASOVAC_S as u64 + 5));
        let obnoveny = if fd >= 0 { crate::sys::strazny_cas_fd(fd, BEZNY_CASOVAC_S).ok() } else { None };
        KRMENIE_STOP.store(false, Ordering::SeqCst);
        hlas(&format!(
            "{RIADOK_ZLYHAL} kto={kto} chyba={chyba} – doska nereštartovala ani poistkou; časovač {} s, kŕmenie \
             znova (H396)",
            obnoveny.map_or_else(|| "-".to_string(), |s| s.to_string())
        ));
        chyba
    }

    /// Po štarte: predošlý plánovaný reštart s časom volania – riadok trvania, keď budú hodiny zo siete.
    pub fn cakaj_na_trvanie(p: &PredoslyRestart) {
        if let Some(t) = p.unix_ms {
            *crate::posledna_sanca::zamkni(&CAKA_TRVANIE) = Some((p.kto.clone(), t));
            CAKA.store(true, Ordering::SeqCst);
        }
    }

    /// Krok strážcu: riadok [`RIADOK_TRVANIE`] raz, keď sú hodiny zo siete (`hore_ms` = čas od štartu jadra).
    pub fn trvanie_restartu(hore_ms: u64) -> Option<String> {
        if !CAKA.load(Ordering::Relaxed) {
            return None;
        }
        let teraz = unix_ms()?;
        let mut g = crate::posledna_sanca::zamkni(&CAKA_TRVANIE);
        let (kto, volanie) = g.take()?;
        CAKA.store(false, Ordering::SeqCst);
        riadok_trvania(&kto, volanie, teraz, hore_ms)
    }
}

#[cfg(target_os = "linux")]
pub use restart_beh::{
    cakaj_na_trvanie, krmenie_zastavene, restartuj, trvanie_restartu, zaregistruj_strazny,
};

#[cfg(test)]
mod skusky {
    use super::*;

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    /// Odpoveď procesu TV sa zloží a rozoberie; cudzie riadky (aj `ZIJEM` poistky H43) nie sú tep.
    #[test]
    fn h343_odpoved_tepu_tam_a_spat() {
        assert_eq!(odpoved_tepu(true, 0), "TEP_ZIJEM caka=1 vek_ms=0");
        assert_eq!(rozbor_odpovede("TEP_ZIJEM caka=1 vek_ms=0"), Some((true, 0)));
        assert_eq!(rozbor_odpovede(" TEP_ZIJEM caka=0 vek_ms=91234 \n"), Some((false, 91234)));
        assert_eq!(rozbor_odpovede(&odpoved_tepu(false, 7)), Some((false, 7)));
        for zly in [
            "ZIJEM",
            "TEP",
            "TEP_ZIJEM",
            "TEP_ZIJEM caka=1",
            "TEP_ZIJEM caka=2 vek_ms=1",
            "TEP_ZIJEMX caka=1 vek_ms=1",
            "TV FILM_TEPLO cast=usek",
            "TEP_ZIJEM caka=1 vek_ms=-1",
        ] {
            assert_eq!(rozbor_odpovede(zly), None, "{zly}");
            assert!(!je_odpoved_tepu(zly));
        }
    }

    /// Zdravý Domov: prvá otázka až po rozbehu, potom raz za periódu; odpoveď (aj počas filmu – slučka čaká)
    /// nikdy nevedie k zlyhaniu.
    #[test]
    fn h343_zdravy_domov_sa_neobnovuje() {
        let t0 = Instant::now();
        let mut tep = TepTv::novy(t0);
        assert_eq!(tep.krok(t0 + s(1)), KrokTepu::Nic);
        assert_eq!(tep.krok(t0 + s(59)), KrokTepu::Nic);
        assert_eq!(tep.termin(), t0 + ROZBEH_TEPU);
        let mut otazok = 0;
        // 10 minút po štvrť sekunde
        for i in 0..2400u64 {
            let teraz = t0 + s(60) + Duration::from_millis(250 * i);
            match tep.krok(teraz) {
                KrokTepu::Opytaj => {
                    otazok += 1;
                    assert_eq!(tep.termin(), teraz + LEHOTA_TEPU);
                    // odpoveď príde hneď; každá tretia hlási prácu slučky kratšiu ako prah
                    let r = if otazok % 3 == 0 { odpoved_tepu(false, 20_000) } else { odpoved_tepu(true, 5) };
                    assert!(tep.odpoved(&r, teraz + Duration::from_millis(3)));
                }
                KrokTepu::Nic => {}
                z => panic!("zdravý Domov: {z:?}"),
            }
        }
        assert_eq!(otazok, 60, "raz za 10 s");
    }

    /// Zastavený proces TV (ako SIGSTOP): dve otázky bez odpovede → zlyhanie najneskôr 25 s po poslednej odpovedi
    /// plus perióda; jedna stratená odpoveď nestačí.
    #[test]
    fn h343_proces_bez_odpovede_sa_obnovi_do_pol_minuty() {
        let t0 = Instant::now();
        let mut tep = TepTv::novy(t0);
        let a = t0 + ROZBEH_TEPU;
        assert_eq!(tep.krok(a), KrokTepu::Opytaj);
        assert!(tep.odpoved(&odpoved_tepu(true, 1), a + Duration::from_millis(10)));
        // proces zamrzne hneď po odpovedi
        let zamrzol = a + Duration::from_millis(10);
        let mut teraz = zamrzol;
        let mut otazok = 0;
        let zlyhanie = loop {
            teraz += Duration::from_millis(250);
            match tep.krok(teraz) {
                KrokTepu::Opytaj => otazok += 1,
                KrokTepu::Zlyhanie(z) => break z,
                KrokTepu::Nic => {}
            }
            assert!(teraz < zamrzol + s(60), "zlyhanie neprišlo");
        };
        assert_eq!(otazok, 2);
        assert_eq!(zlyhanie.dovod, DOVOD_BEZ_ODPOVEDE);
        let trvalo = teraz.saturating_duration_since(zamrzol);
        assert!(trvalo <= s(26), "od zamrznutia po rozhodnutie {trvalo:?}");
        assert!((24..=26).contains(&zlyhanie.sekund), "{}", zlyhanie.sekund);

        // jedna stratená odpoveď: ďalšia odpoveď počítadlo vynuluje
        let mut tep = TepTv::novy(t0);
        assert_eq!(tep.krok(a), KrokTepu::Opytaj);
        assert_eq!(tep.krok(a + s(5)), KrokTepu::Nic, "prvá bez odpovede – ešte nič");
        assert_eq!(tep.krok(a + s(10)), KrokTepu::Opytaj);
        assert!(tep.odpoved(&odpoved_tepu(true, 1), a + s(11)));
        assert_eq!(tep.krok(a + s(20)), KrokTepu::Opytaj);
        assert_eq!(tep.krok(a + s(25)), KrokTepu::Nic, "znova len prvá");
    }

    /// Odpoveď, ktorá prišla, kým KLÍČ spal dlhšie ako lehota, nie je chýbajúca – riadky sa vyberajú pred krokom.
    #[test]
    fn h343_neskory_krok_klica_nie_je_zlyhanie_domova() {
        let t0 = Instant::now();
        let mut tep = TepTv::novy(t0);
        let a = t0 + ROZBEH_TEPU;
        for i in 0..10u64 {
            // hlavná slučka KLÍČA sa prebúdza len raz za 20 s
            let teraz = a + s(20 * i);
            assert_eq!(tep.krok(teraz), KrokTepu::Opytaj, "kolo {i}");
            // odpoveď čaká v rúre – KLÍČ ju vyberie až v ďalšom kole, pred krokom
            assert!(tep.odpoved(&odpoved_tepu(true, 0), teraz + s(20)));
        }
    }

    /// Vlákno vstupu odpovedá, ale hlavná slučka Domova je mimo čakania dlhšie ako prah → zlyhanie; kratšie nie.
    #[test]
    fn h343_stojaca_slucka_domova() {
        let t0 = Instant::now();
        let mut tep = TepTv::novy(t0);
        let a = t0 + ROZBEH_TEPU;
        assert_eq!(tep.krok(a), KrokTepu::Opytaj);
        assert!(tep.odpoved(&odpoved_tepu(false, 89_999), a));
        assert_eq!(tep.krok(a + s(1)), KrokTepu::Nic);
        assert_eq!(tep.krok(a + s(10)), KrokTepu::Opytaj);
        assert!(tep.odpoved(&odpoved_tepu(false, 99_999), a + s(10)));
        assert_eq!(tep.krok(a + s(11)), KrokTepu::Zlyhanie(ZlyhanieTepu { sekund: 99, dovod: DOVOD_SLUCKA }));
        // slučka, ktorá čaká (film, pokoj), nestojí, nech je bod čakania akokoľvek starý
        let mut tep = TepTv::novy(t0);
        assert_eq!(tep.krok(a), KrokTepu::Opytaj);
        assert!(tep.odpoved(&odpoved_tepu(true, 7_200_000), a));
        assert_eq!(tep.krok(a + s(1)), KrokTepu::Nic);
    }

    /// Stupňovanie: tretia obnova v 10 minútach žiada riadený reštart; staršie obnovy sa nerátajú.
    #[test]
    fn h343_stupnovanie_na_restart_krabicky() {
        let t0 = Instant::now();
        let mut e = Eskalacia::default();
        assert_eq!(e.obnova(t0, "a"), None);
        assert_eq!(e.obnova(t0 + s(120), "b"), None);
        let d = e.obnova(t0 + s(240), "proces TV neodpovedá").expect("tretia v okne");
        assert!(d.contains("H343") && d.contains("3×") && d.contains("proces TV neodpovedá"), "{d}");
        // po žiadosti sa počíta odznova
        assert_eq!(e.obnova(t0 + s(250), "c"), None);
        // obnovy rozložené cez hodinu reštart nežiadajú
        let mut e = Eskalacia::default();
        for i in 0..12u64 {
            assert_eq!(e.obnova(t0 + s(i * 301), "x"), None, "obnova {i}");
        }
    }

    /// Kŕmenie: bez reštartu vždy; po prijatom riadenom reštarte ešte minútu, potom dosku reštartuje hardvér.
    #[test]
    fn h343_krmenie_strazneho_casovaca() {
        assert!(smie_krmit(None));
        assert!(smie_krmit(Some(Duration::ZERO)));
        assert!(smie_krmit(Some(s(59))));
        assert!(!smie_krmit(Some(KRMENIE_PO_RESTARTE)));
        assert!(!smie_krmit(Some(s(3600))));
        // riadený reštart má čas: médiá 10 s + hlásenie 4 s + núdzový sysrq 20 s + 2 s
        assert!(KRMENIE_PO_RESTARTE >= s(10 + 4 + 20 + 2 + 15));
    }

    /// Od zamrznutia po nový Domov: tep + ukončenie (SIGTERM 2 s, SIGKILL) + Domov znova o 2 s ≈ 30 s.
    #[test]
    fn h343_cas_obnovy_je_okolo_pol_minuty() {
        let najhorsie = PERIODA_TEPU + LEHOTA_TEPU + PERIODA_TEPU + s(2) + s(2);
        assert!(najhorsie <= s(30), "{najhorsie:?}");
        assert!(SLUCKA_STOJI >= s(60), "prah stojacej slučky nad lehotami siete Domova");
        assert!(ROZBEH_TEPU >= s(30));
    }

    /// Riadok štartu pre zberač: nastavený čas, zhoda, reset časovačom, záznamník a výklad (skrátený).
    #[test]
    fn h343_riadok_startu_pre_zberac() {
        let c = Casovac {
            ziadany_s: 15,
            nastaveny_s: Some(15),
            identita: "Meson GXBB Watchdog".into(),
            bootstatus: Some(0),
        };
        assert_eq!(
            riadok_startu(Some(&c), Zaznamnik::Prazdny, None),
            "STRAZCA_ZIVOTA start casovac=ano ziadany_s=15 nastaveny_s=15 zhoda=ano identita=Meson_GXBB_Watchdog \
             reset_casovacom=nehlasi zaznamnik=prazdny (H343)"
        );
        let c = Casovac { nastaveny_s: Some(8), bootstatus: Some(WDIOF_CARDRESET), ..c };
        let r = riadok_startu(Some(&c), Zaznamnik::Riadky(31), Some("pred reštartom bez paniky jadra"));
        assert!(r.contains("nastaveny_s=8 zhoda=NIE"), "{r}");
        assert!(
            r.contains("reset_casovacom=ano zaznamnik=riadkov:31 (H343) vyklad: pred reštartom bez paniky"),
            "{r}"
        );
        let c = Casovac { nastaveny_s: None, bootstatus: None, identita: " ".into(), ..c };
        let r = riadok_startu(Some(&c), Zaznamnik::Nema, None);
        assert!(r.contains("nastaveny_s=? zhoda=? identita=? reset_casovacom=? zaznamnik=nema"), "{r}");
        assert_eq!(
            riadok_startu(None, Zaznamnik::Nema, None),
            "STRAZCA_ZIVOTA start casovac=nie zaznamnik=nema (H343)"
        );
        let dlhy = "ž".repeat(1000);
        let r = riadok_startu(None, Zaznamnik::Riadky(1), Some(&dlhy));
        assert_eq!(r.chars().filter(|c| *c == 'ž').count(), VYKLAD_NAJVIAC);
    }

    /// **H396:** poradie krokov reštartu – najprv zápis (časovač sa ešte kŕmi), potom krátky časovač a koniec
    /// kŕmenia, značka so skutočným časom časovača, vlákno poistky a až nakoniec `reboot(2)`. Bez časovača bez kroku
    /// časovača. Poistky: sysrq skôr ako časovač, oba oveľa skôr ako bežných 15 s.
    #[test]
    fn h396_poradie_krokov_restartu() {
        use KrokRestartu as K;
        let k = kroky_restartu(true);
        assert_eq!(k, vec![K::Zapis, K::KratkyCasovac, K::Znacka, K::Nudzovy, K::Restart]);
        let poz = |x: K| k.iter().position(|y| *y == x).expect("krok");
        assert!(poz(K::Zapis) < poz(K::KratkyCasovac), "dlhý zápis nesmie skončiť reštartom časovačom");
        assert!(poz(K::KratkyCasovac) < poz(K::Znacka), "značka nesie čas, ktorý ovládač nastavil");
        assert!(
            poz(K::Nudzovy) < poz(K::Restart),
            "poistka beží skôr, ako `reboot(2)` zastaví ostatné jadrá"
        );
        let bez = kroky_restartu(false);
        assert_eq!(bez, vec![K::Zapis, K::Znacka, K::Nudzovy, K::Restart]);
        assert!(ZNACKA_ZIVOTA_KAZDYCH < POISTKA_SYSRQ);
        assert!(POISTKA_SYSRQ < Duration::from_secs(POISTKA_CASOVAC_S as u64));
        assert!((2..BEZNY_CASOVAC_S / 2).contains(&POISTKA_CASOVAC_S));
        assert_eq!(
            riadok_volany("riadeny", None, None),
            "RESTART_VOLANY kto=riadeny casovac_s=- sysrq_ms=2000 unix_ms=- (H396)"
        );
        assert_eq!(
            riadok_volany("pouzivatel", Some(3), Some(5)),
            "RESTART_VOLANY kto=pouzivatel casovac_s=3 sysrq_ms=2000 unix_ms=- (H396)",
            "hodiny bez siete sa nepíšu"
        );
    }

    fn pmsg(t: &str) -> String {
        format!("pmsg-ramoops-0: {t}")
    }

    /// Čierna skrinka X96 23. 12. [F]: koniec predošlého štartu pri reštarte človekom (riadky H382) + nová značka.
    fn restart_x96(volanie_ms: u64) -> Vec<String> {
        vec![
            pmsg("[0:07:10] tep: teplota 59.1 °C · pokus fáza – · obraz zapnutý"),
            pmsg("[0:07:49] VYPNUTIE ponuka: reštart človekom – bezpečný reštart (H382)"),
            pmsg("[0:07:49] VYPNUTIE restart dovod=pouzivatel – bezpečný reštart krabičky (H382)"),
            pmsg("[0:07:51] VYPNUTIE (H382): sync hotový, odpojené oddiely 0/0 – reštartujem"),
            pmsg(&format!("[0:07:51] {}", riadok_volany("pouzivatel", Some(3), Some(volanie_ms)))),
            pmsg(&format!("[0:07:51] {}", riadok_zivota(250))),
            pmsg(&format!("[0:07:52] {}", riadok_zivota(500))),
            "console-ramoops-0: [  471.902114] reboot: Restarting system".into(),
        ]
    }

    /// **H396:** plánovaný reštart (posledný riadok KLÍČA `RESTART_VOLANY`, potom len značky života a sysrq) nie je
    /// pád; riadky H382 bez značky (stará verzia), alebo KLÍČ, ktorý po značke pokračoval, sa vykladajú ako doteraz.
    #[test]
    fn h396_planovany_restart_nie_je_pad() {
        let volanie = 1_798_051_356_000; // 23. 12. 2026 18:42:36 UTC
        let v = restart_x96(volanie);
        let p = predosly_restart(&v).expect("plánovaný reštart");
        assert_eq!(
            p,
            PredoslyRestart {
                kto: "pouzivatel".into(),
                casovac_s: "3".into(),
                unix_ms: Some(volanie),
                zil_ms: 500,
                sysrq: false,
                jadro: "restarting",
            }
        );
        assert!(
            p.riadok().starts_with(
                "RESTART_PREDOSLY kto=pouzivatel casovac_s=3 spravca_zil_ms=500 sysrq=nie jadro=restarting (H396)"
            ),
            "{}",
            p.riadok()
        );
        // núdzový sysrq po značke
        let mut s = v.clone();
        s.push(pmsg(&format!("[0:07:53] {}", riadok_sysrq(2000))));
        s.push("console-ramoops-0: [  473.1] sysrq: Resetting".into());
        let p = predosly_restart(&s).expect("aj so sysrq");
        assert!(p.sysrq && p.zil_ms == 500, "{p:?}");
        // bez konzoly jadra / konzola bez riadku reštartu
        let bez: Vec<String> = v.iter().filter(|r| !r.starts_with("console")).cloned().collect();
        assert_eq!(predosly_restart(&bez).map(|p| p.jadro), Some("?"));
        let mut ina = bez.clone();
        ina.push("console-ramoops-0: [    3.2] Buffer I/O error on dev sda1".into());
        assert_eq!(predosly_restart(&ina).map(|p| p.jadro), Some("nic"));
        // stará verzia (H382 bez značky) – výklad pádu ako doteraz
        assert!(predosly_restart(&v[..4]).is_none());
        // KLÍČ po značke pokračoval (reštart zlyhal ani poistkou, neskôr pád) – nie plánovaný
        let mut dalej = v.clone();
        dalej.push(pmsg("[0:08:01] RESTART_ZLYHAL kto=pouzivatel chyba=x (H396)"));
        dalej.push(pmsg("[0:09:30] Domov skončil n=1"));
        assert!(predosly_restart(&dalej).is_none());
        // tep po značke nevadí; bez hodín zo siete bez času volania
        let mut tep = restart_x96(5);
        tep.push(pmsg("[0:08:10] tep: teplota 60.0 °C"));
        assert_eq!(predosly_restart(&tep).map(|p| p.unix_ms), Some(None));
        assert!(predosly_restart(&[]).is_none());
    }

    /// **H396:** riadky reštartu do čiernej skrinky (dôležité), značky života nie (len záznamník pádov).
    #[cfg(target_os = "linux")]
    #[test]
    fn h396_riadky_do_ciernej_skrinky() {
        use crate::cierna_skrinka::je_dolezity;
        let p = predosly_restart(&restart_x96(1_798_051_356_000)).expect("plánovaný");
        assert!(je_dolezity(&p.riadok()));
        assert!(je_dolezity(&riadok_volany("pouzivatel", Some(3), None)));
        assert!(je_dolezity(&riadok_sysrq(2000)));
        assert!(je_dolezity(
            &riadok_trvania("x", 1_798_051_356_000, 1_798_051_390_000, 9_000).expect("trvanie")
        ));
        assert!(!je_dolezity(&riadok_zivota(250)));
        assert!(!je_dolezity(&format!("  predošlý štart: pmsg-ramoops-0: [0:07:51] {}", riadok_zivota(250))));
    }

    /// **H396:** trvanie od volania reštartu po nové jadro. X96 23. 12. [F]: volanie 18:42:36, riadok s
    /// `od_jadra_ms=8950` o 18:43:09 → nové jadro 18:43:00 → 24 s. Bez hodín zo siete a pri nezmysle nič.
    #[test]
    fn h396_trvanie_restartu() {
        let volanie = 1_798_051_356_000;
        let teraz = 1_798_051_389_000;
        assert_eq!(
            riadok_trvania("pouzivatel", volanie, teraz, 8_950).as_deref(),
            Some("RESTART_TRVANIE kto=pouzivatel od_volania_po_jadro_ms=24050 poistka_casovac_s=3 (H396)")
        );
        assert!(riadok_trvania("x", volanie, 9_000, 8_950).is_none(), "hodiny ešte bez siete");
        assert!(riadok_trvania("x", 5, teraz, 8_950).is_none(), "predošlý štart bez hodín");
        assert!(
            riadok_trvania("x", volanie, volanie + 1_000, 5_000).is_none(),
            "jadro pred volaním – nezmysel"
        );
        assert!(
            riadok_trvania("x", volanie, volanie + 3_600_000, 9_000).is_none(),
            "krabička medzitým stála"
        );
    }
}

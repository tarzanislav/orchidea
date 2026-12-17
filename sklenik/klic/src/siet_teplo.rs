//! **H285 – teplo siete (úsporný režim Ethernetu, meranie počas filmu).**
//!
//! Vlastník 16. 12. 2026: „preskúmajte, či nový sieťový ovládač nevedel problém tepla siete odstrániť“. Výskum H285
//! (správa `h285-siet-teplo.md`): pri filme zo servera S3 sa sieť už správa ako „rýchlo stiahni a spi“ (fronta
//! paketov LÝRY sa dopĺňa až pod 3/4 rozpočtu – zhluky po desiatkach MiB a potom ticho), ale ticho na kábli šetrí
//! len vtedy, keď čip siete (PHY) prejde do **úsporného režimu Ethernetu EEE (IEEE 802.3az, stav LPI)**. Bez EEE
//! čip vysiela a počúva rovnako aj v tichu (100BASE-TX nečinné symboly, 1000BASE-T plný príkon).
//!
//! Tento modul:
//! - **zistí a ohlási zberaču** (riadok `SIET_USPORA`, raz pri spojení a pri zmene): či radič siete (MAC) EEE
//!   vôbec vie (`dma_cap` ovládača stmmac v debugfs), či ho zapol, či ho vie aj druhá strana kábla (router –
//!   `lp_advertised`), aký je časovač LPI, zlučovanie prerušení a počítadlá vstupov do LPI;
//! - **počas filmu raz za minútu** (riadok `FILM_SIET_TEPLO`, spolu s `FILM_CHLAD`): koľko bajtov a paketov prišlo,
//!   koľko sekúnd linka naozaj prenášala (zhluky), prerušenia siete za sekundu a vstupy do LPI – z toho sa offline
//!   vypočíta aj cena príjmu (cykly procesora na bajt s `FILM_CPU … lyra-prud`);
//! - **skráti časovač LPI** (prepínač `siet_lpi`): jadro 6.18 má pre stmmac predvolene **1 s** ticha pred LPI
//!   (`eee_timer` = 1000 ms, softvérový časovač – dwmac1000 nemá hardvérový); po skrátení na [`CIEL_LPI_US`]
//!   vysielač krabičky zaspí aj v krátkych medzerách (živé HLS medzi segmentmi). Len keď je EEE na oboch stranách
//!   aktívne, nie počas filmu (jadro pri zmene časovača linku softvérovo vypne a zapne – nie nové dohodnutie),
//!   najviac [`NAJVIAC_SKRATENI`]-krát za štart.

use std::time::{Duration, Instant};

/// Časovač LPI po skrátení (µs) – 50 ms: ~250× dlhší ako vstup a výstup z LPI (100BASE-TX Ts 200 µs + Tw 30 µs,
/// 1000BASE-T 182 + 16 µs – Reviriego a kol., IEEE Commun. Letters 2011), takže zbytočné prechody nehrozia, a pritom
/// 20× kratší ako predvolená 1 s jadra.
pub const CIEL_LPI_US: u32 = 50_000;
/// Koľkokrát za štart smie KLÍČ časovač skrátiť (po prebudení čipu siete R191 ho jadro drží samo).
pub const NAJVIAC_SKRATENI: u32 = 3;
/// Odstup medzi pokusmi o skrátenie.
pub const ODSTUP_SKRATENIA: Duration = Duration::from_secs(600);
/// Ako často sa stav EEE číta (ioctl) – zmena sa ohlási hneď, rovnaký stav sa neopakuje.
pub const KONTROLA_KAZDYCH: Duration = Duration::from_secs(60);
/// Prenos nad touto rýchlosťou sa počíta ako „aktívna sekunda“ linky (zhluk), nie ako občasné potvrdenia.
pub const AKTIVNA_MBS: f64 = 1.0;
/// Riadok `FILM_SIET_TEPLO` počas filmu raz za minútu.
pub const RIADOK_FILMU_KAZDYCH: Duration = Duration::from_secs(60);

/// Stav úsporného režimu Ethernetu (uapi `struct ethtool_eee`, bity režimov ako `ADVERTISED_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StavEee {
    pub podporovane: u32,
    pub ponuka: u32,
    pub partner: u32,
    pub aktivne: bool,
    pub zapnute: bool,
    pub tx_lpi: bool,
    /// čas ticha pred vstupom vysielača do LPI (µs)
    pub casovac_us: u32,
}

impl StavEee {
    /// Zo slov `struct ethtool_eee` (cmd, supported, advertised, lp_advertised, eee_active, eee_enabled,
    /// tx_lpi_enabled, tx_lpi_timer).
    pub fn zo_slov(s: &[u32]) -> Option<StavEee> {
        (s.len() >= 8).then(|| StavEee {
            podporovane: s[1],
            ponuka: s[2],
            partner: s[3],
            aktivne: s[4] != 0,
            zapnute: s[5] != 0,
            tx_lpi: s[6] != 0,
            casovac_us: s[7],
        })
    }

    /// Krátky stav pre riadok: aktívne / zapnuté, ale druhá strana nevie / vypnuté.
    pub fn slovo(&self) -> &'static str {
        if self.aktivne {
            "aktivne"
        } else if self.zapnute && self.partner == 0 {
            "zapnute_bez_partnera"
        } else if self.zapnute {
            "zapnute_neaktivne"
        } else {
            "vypnute"
        }
    }
}

/// Režimy EEE z bitov `ADVERTISED_*` (10baseT_Full bit 1, 100baseT_Full 3, 1000baseT_Full 5, 10000baseT_Full 12),
/// napr. „100,1000“; žiadny = „-“.
pub fn rezimy(bity: u32) -> String {
    let v: Vec<&str> = [(1u32 << 1, "10"), (1 << 3, "100"), (1 << 5, "1000"), (1 << 12, "10000")]
        .iter()
        .filter(|(b, _)| bity & b != 0)
        .map(|(_, m)| *m)
        .collect();
    if v.is_empty() { "-".into() } else { v.join(",") }
}

/// Skrátiť časovač LPI? Len pri aktívnom EEE s LPI vysielača a časovači dlhšom ako cieľ.
pub fn treba_skratit(e: &StavEee) -> Option<u32> {
    (e.aktivne && e.tx_lpi && e.casovac_us > CIEL_LPI_US).then_some(CIEL_LPI_US)
}

/// Riadok `dma_cap` ovládača stmmac (debugfs `stmmaceth/<rozhranie>/dma_cap`): hodnota Y/N položky, ktorej text
/// začína `nazov` (napr. „802.3az - Energy-Efficient Ethernet (EEE)“, „Split Header“).
pub fn dma_cap(text: &str, nazov: &str) -> Option<bool> {
    text.lines().find_map(|r| {
        let zvysok = r.trim().strip_prefix(nazov)?;
        match zvysok.rsplit(':').next()?.trim() {
            "Y" => Some(true),
            "N" => Some(false),
            _ => None,
        }
    })
}

/// Súčet prerušení riadkov `/proc/interrupts`, ktorých meno (posledné slová) je `rozhranie` (stmmac a GENET žiadajú
/// prerušenie menom rozhrania). Čip siete na USB (LAN7515) riadok nemá → `None`.
pub fn prerusenia(text: &str, rozhranie: &str) -> Option<u64> {
    let mut sucet = None;
    for r in text.lines().skip(1) {
        let mut casti = r.split_whitespace();
        let Some(c) = casti.next() else { continue };
        if !c.ends_with(':') {
            continue;
        }
        let slova: Vec<&str> = casti.collect();
        let pocty: Vec<u64> = slova.iter().map_while(|s| s.parse::<u64>().ok()).collect();
        if slova[pocty.len()..].iter().any(|m| m.trim_end_matches(',') == rozhranie) {
            *sucet.get_or_insert(0) += pocty.iter().sum::<u64>();
        }
    }
    sucet
}

/// Počítadlá LPI ovládača stmmac z `ethtool -S` (vstupy vysielača a prijímača do LPI, chyby prebudenia).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PocitadlaLpi {
    pub tx_vstupy: Option<u64>,
    pub rx_vstupy: Option<u64>,
    pub chyby_prebudenia: Option<u64>,
}

impl PocitadlaLpi {
    pub fn zo_statistik(st: &[(String, u64)]) -> PocitadlaLpi {
        let najdi = |m: &str| st.iter().find(|(k, _)| k == m).map(|(_, v)| *v);
        PocitadlaLpi {
            tx_vstupy: najdi("irq_tx_path_in_lpi_mode_n"),
            rx_vstupy: najdi("irq_rx_path_in_lpi_mode_n"),
            chyby_prebudenia: najdi("phy_eee_wakeup_error_n"),
        }
    }
}

/// Zlučovanie prerušení (uapi `struct ethtool_coalesce`): príjem (µs, rámce), odosielanie (µs, rámce).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Zlucovanie {
    pub rx_us: u32,
    pub rx_ramce: u32,
    pub tx_us: u32,
    pub tx_ramce: u32,
}

/// Stav siete pre riadok `SIET_USPORA` (čo sa dá prečítať bez zmeny).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StavSiete {
    pub rozhranie: String,
    /// čip siete (PHY): ovládač a ID, napr. „RTL8211F Gigabit Ethernet (0x001cc916)“
    pub cip: Option<String>,
    pub rychlost_mbs: Option<u32>,
    /// MAC vie EEE (stmmac `dma_cap`); `None` – nie stmmac alebo debugfs nie je pripojený
    pub eee_mac: Option<bool>,
    /// MAC vie deliť hlavičky a dáta (stmmac „Split Header“)
    pub delenie_hlaviciek: Option<bool>,
    /// `None` – ovládač EEE nepozná (EOPNOTSUPP), napr. MAC bez EEE pod phylink
    pub eee: Option<StavEee>,
    pub zlucovanie: Option<Zlucovanie>,
    pub prerusenia: Option<u64>,
    pub lpi: PocitadlaLpi,
}

fn yn(v: Option<bool>) -> &'static str {
    match v {
        Some(true) => "Y",
        Some(false) => "N",
        None => "?",
    }
}

fn cislo<T: std::fmt::Display>(v: Option<T>) -> String {
    v.map_or_else(|| "-".to_string(), |x| x.to_string())
}

impl StavSiete {
    /// Podpis stavu – ohlási sa znova len pri zmene (rýchlosť, EEE, partner, časovač).
    pub fn podpis(&self) -> String {
        format!(
            "{} {:?} {:?} {:?}",
            self.rozhranie,
            self.rychlost_mbs,
            self.eee_mac,
            self.eee.map(|e| (e.aktivne, e.zapnute, e.partner != 0, e.casovac_us))
        )
    }

    /// Riadok `SIET_USPORA` pre zberač. `akcia`: čo KLÍČ práve urobil s časovačom LPI.
    pub fn riadok(&self, akcia: &str) -> String {
        let cip = self.cip.as_deref().unwrap_or("-").replace(' ', "_");
        let (eee, ponuka, partner, casovac, tx_lpi) = match &self.eee {
            Some(e) => (
                e.slovo(),
                rezimy(e.ponuka),
                if e.partner != 0 { format!("ano:{}", rezimy(e.partner)) } else { "nie".into() },
                e.casovac_us.to_string(),
                if e.tx_lpi { "ano" } else { "nie" },
            ),
            None => ("nepodporuje", "-".into(), "?".into(), "-".into(), "-"),
        };
        let zluc = self.zlucovanie.map_or_else(
            || "-".to_string(),
            |z| {
                format!("rx_us:{},rx_ramce:{},tx_us:{},tx_ramce:{}", z.rx_us, z.rx_ramce, z.tx_us, z.tx_ramce)
            },
        );
        format!(
            "SIET_USPORA rozhranie={} cip={cip} rychlost={} eee_mac={} delenie_hlaviciek={} eee={eee} \
             ponuka_eee={ponuka} partner_eee={partner} tx_lpi={tx_lpi} lpi_casovac_us={casovac} casovac={akcia} \
             zlucovanie={zluc} prerusenia={} lpi_tx_vstupov={} lpi_rx_vstupov={} chyby_prebudenia={} (H285)",
            self.rozhranie,
            cislo(self.rychlost_mbs),
            yn(self.eee_mac),
            yn(self.delenie_hlaviciek),
            cislo(self.prerusenia),
            cislo(self.lpi.tx_vstupy),
            cislo(self.lpi.rx_vstupy),
            cislo(self.lpi.chyby_prebudenia),
        )
    }
}

/// Vzorka počítadiel siete pre riadok počas filmu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Vzorka {
    pub rx_bajty: u64,
    pub tx_bajty: u64,
    pub rx_pakety: u64,
    pub tx_pakety: u64,
    pub prerusenia: Option<u64>,
    pub lpi: PocitadlaLpi,
    pub rychlost_mbs: Option<u32>,
    pub eee_aktivne: Option<bool>,
}

fn rozdiel(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    Some(b?.saturating_sub(a?))
}

/// Riadok `FILM_SIET_TEPLO` za interval `dt_s` (od predošlej vzorky). `aktivne`: (sekundy so zhlukom prenosu,
/// najvyššia rýchlosť kroku v Mb/s) z merania siete podľa potreby; `None` – meranie nebeží.
pub fn riadok_filmu(a: &Vzorka, b: &Vzorka, dt_s: f64, aktivne: Option<(f64, f64)>) -> String {
    let dt = dt_s.max(0.001);
    let rx = b.rx_bajty.saturating_sub(a.rx_bajty);
    let tx = b.tx_bajty.saturating_sub(a.tx_bajty);
    let prerus = rozdiel(a.prerusenia, b.prerusenia)
        .map_or_else(|| "-".to_string(), |p| format!("{:.0}", p as f64 / dt));
    let (akt, najviac) = aktivne
        .map_or_else(|| ("-".to_string(), "-".to_string()), |(s, m)| (format!("{s:.0}"), format!("{m:.1}")));
    let eee = match b.eee_aktivne {
        Some(true) => "aktivne",
        Some(false) => "neaktivne",
        None => "-",
    };
    format!(
        "FILM_SIET_TEPLO cas_s={dt:.0} rx_mb={:.1} tx_mb={:.2} priem_mbs={:.1} najviac_mbs={najviac} aktivne_s={akt} \
         rx_pak={} tx_pak={} prerusenia_s={prerus} lpi_tx_vstupov={} lpi_rx_vstupov={} eee={eee} rychlost={} (H285)",
        rx as f64 / 1e6,
        tx as f64 / 1e6,
        rx.max(tx) as f64 * 8.0 / dt / 1e6,
        b.rx_pakety.saturating_sub(a.rx_pakety),
        b.tx_pakety.saturating_sub(a.tx_pakety),
        cislo(rozdiel(a.lpi.tx_vstupy, b.lpi.tx_vstupy)),
        cislo(rozdiel(a.lpi.rx_vstupy, b.lpi.rx_vstupy)),
        cislo(b.rychlost_mbs),
    )
}

/// Stav sledovania v hlavnej slučke KLÍČA.
#[derive(Debug, Default)]
pub struct SietTeplo {
    podpis: Option<String>,
    kontrola: Option<Instant>,
    skrateni: u32,
    posledne_skratenie: Option<Instant>,
    film: Option<(Instant, Vzorka)>,
    /// (aktívne sekundy, najvyššia rýchlosť Mb/s) od poslednej vzorky filmu
    prenos: Option<(f64, f64)>,
}

/// Čo má KLÍČ urobiť po kontrole stavu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rozhodnutie {
    /// nič (stav sa nezmenil)
    Nic,
    /// ohlásiť riadok (stav sa zmenil)
    Ohlas,
    /// skrátiť časovač LPI na danú hodnotu (µs) a potom ohlásiť
    Skrat(u32),
}

impl SietTeplo {
    pub fn nove() -> SietTeplo {
        SietTeplo::default()
    }

    /// Je čas prečítať stav EEE? (raz za [`KONTROLA_KAZDYCH`])
    pub fn cas_kontroly(&mut self, teraz: Instant) -> bool {
        if self.kontrola.is_some_and(|k| teraz.duration_since(k) < KONTROLA_KAZDYCH) {
            return false;
        }
        self.kontrola = Some(teraz);
        true
    }

    /// Rozhodnutie po prečítaní stavu. `smie_menit`: prepínač `siet_lpi` zapnutý, nebeží film ani hybrid.
    pub fn rozhodni(&mut self, s: &StavSiete, smie_menit: bool, teraz: Instant) -> Rozhodnutie {
        if smie_menit
            && let Some(c) = s.eee.as_ref().and_then(treba_skratit)
            && self.skrateni < NAJVIAC_SKRATENI
            && self.posledne_skratenie.is_none_or(|t| teraz.duration_since(t) >= ODSTUP_SKRATENIA)
        {
            self.skrateni += 1;
            self.posledne_skratenie = Some(teraz);
            // nový stav (kratší časovač) sa ohlási pri ďalšej kontrole
            self.podpis = None;
            return Rozhodnutie::Skrat(c);
        }
        let p = s.podpis();
        if self.podpis.as_deref() == Some(p.as_str()) {
            return Rozhodnutie::Nic;
        }
        self.podpis = Some(p);
        Rozhodnutie::Ohlas
    }

    /// Krok merania siete podľa potreby počas filmu: prenos `mbit` (Mb/s) za `dt` sekúnd.
    pub fn prenos(&mut self, dt: f64, mbit: f64) {
        if self.film.is_none() {
            return;
        }
        let (s, m) = self.prenos.get_or_insert((0.0, 0.0));
        if mbit >= AKTIVNA_MBS {
            *s += dt;
        }
        *m = m.max(mbit);
    }

    /// Film beží a ešte nemá východiskovú vzorku?
    pub fn treba_zaciatok(&self) -> bool {
        self.film.is_none()
    }

    pub fn zaciatok_filmu(&mut self, v: Vzorka, teraz: Instant) {
        self.film = Some((teraz, v));
        self.prenos = None;
    }

    /// Uplynula od poslednej vzorky filmu minúta?
    pub fn cas_riadku(&self, teraz: Instant) -> bool {
        self.film.is_some_and(|(t, _)| teraz.duration_since(t) >= RIADOK_FILMU_KAZDYCH)
    }

    pub fn koniec_filmu(&mut self) {
        self.film = None;
        self.prenos = None;
    }

    /// Riadok za interval od poslednej vzorky (spolu s `FILM_CHLAD` raz za minútu); vzorka sa stane východiskom.
    pub fn riadok_filmu(&mut self, v: Vzorka, teraz: Instant) -> Option<String> {
        let (t0, a) = self.film.replace((teraz, v))?;
        let dt = teraz.duration_since(t0).as_secs_f64();
        let akt = self.prenos.take();
        (dt >= 5.0).then(|| riadok_filmu(&a, &v, dt, akt))
    }
}

/// Stav siete z jadra (ioctl ethtool, sysfs, debugfs) – len čítanie.
#[cfg(target_os = "linux")]
pub fn zisti(rozhranie: &str, cip: Option<String>) -> StavSiete {
    let cap = std::fs::read_to_string(format!("/sys/kernel/debug/stmmaceth/{rozhranie}/dma_cap"))
        .unwrap_or_default();
    let stat = crate::sys::ethtool_statistiky(rozhranie).map(|(_, s)| s).unwrap_or_default();
    StavSiete {
        rozhranie: rozhranie.to_string(),
        cip,
        rychlost_mbs: rychlost(rozhranie),
        eee_mac: dma_cap(&cap, "802.3az - Energy-Efficient Ethernet (EEE)"),
        delenie_hlaviciek: dma_cap(&cap, "Split Header"),
        eee: crate::sys::eee_podrobne(rozhranie).ok().flatten(),
        zlucovanie: crate::sys::zlucovanie(rozhranie).ok().flatten(),
        prerusenia: std::fs::read_to_string("/proc/interrupts").ok().and_then(|t| prerusenia(&t, rozhranie)),
        lpi: PocitadlaLpi::zo_statistik(&stat),
    }
}

#[cfg(target_os = "linux")]
fn rychlost(rozhranie: &str) -> Option<u32> {
    std::fs::read_to_string(format!("/sys/class/net/{rozhranie}/speed"))
        .ok()
        .and_then(|v| v.trim().parse::<i64>().ok())
        .filter(|&v| v > 0)
        .map(|v| v as u32)
}

/// Vzorka počítadiel pre riadok počas filmu.
#[cfg(target_os = "linux")]
pub fn vzorka(rozhranie: &str) -> Option<Vzorka> {
    let c = |f: &str| {
        std::fs::read_to_string(format!("/sys/class/net/{rozhranie}/statistics/{f}"))
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
    };
    let stat = crate::sys::ethtool_statistiky(rozhranie).map(|(_, s)| s).unwrap_or_default();
    Some(Vzorka {
        rx_bajty: c("rx_bytes")?,
        tx_bajty: c("tx_bytes")?,
        rx_pakety: c("rx_packets").unwrap_or(0),
        tx_pakety: c("tx_packets").unwrap_or(0),
        prerusenia: std::fs::read_to_string("/proc/interrupts").ok().and_then(|t| prerusenia(&t, rozhranie)),
        lpi: PocitadlaLpi::zo_statistik(&stat),
        rychlost_mbs: rychlost(rozhranie),
        eee_aktivne: crate::sys::eee_stav(rozhranie).ok().flatten().map(|(_, a)| a),
    })
}

/// **H300 (A, 17. 12. 2026) – sieť bez gigabitu na čipe siete bez EEE.** Nočný pokus na 02 X96 Max Plus 17. 12.
/// 1:50–2:17 [F]: pri 100 Mb/s ustálene 48,4–48,6 °C, po prepnutí na 1000 Mb/s za 17 min 57,7 °C a stále rástla
/// (pokus zrušený pre teplotu). Čip siete IC Plus IP1001 nevie úsporný režim EEE (`SIET_USPORA eee=nepodporuje`),
/// takže 1000BASE-T beží plným príkonom aj v tichu. Film potrebuje < 50 Mb/s, 100 Mb/s linka prenesie ~94 Mb/s.
///
/// Dôvod, prečo linka nesmie ísť na gigabit, alebo `None`: `cip` je text čipu siete z `periferie` (ovládač PHY
/// a `phy_id`), `eee` je výsledok [`crate::sys::eee_podrobne`] (`Some(None)` = ovládač EEE nepozná, `None` = nevedno
/// – chyba čítania; vtedy rozhoduje len meno čipu).
pub fn dovod_bez_gigabitu(cip: Option<&str>, eee: Option<Option<&StavEee>>) -> Option<&'static str> {
    let cip = cip.unwrap_or("").to_ascii_uppercase();
    // IC Plus IP1001: ovládač „ICPlus IP1001“, phy_id 0x02430d90 (dolné 4 bity sú revízia)
    if cip.contains("IP1001") || cip.contains("0X02430D9") {
        return Some("cip_ip1001");
    }
    match eee {
        Some(None) => Some("cip_bez_eee"),
        Some(Some(e)) if e.podporovane & (1 << 5) == 0 => Some("cip_bez_eee_1000"),
        _ => None,
    }
}

/// H300: riadok denníka (aj zberaču) raz za štart na rozhranie, keď sa gigabit zakáže.
pub fn riadok_bez_gigabitu(rozhranie: &str, cip: Option<&str>, dovod: &str) -> String {
    format!(
        "SIET_BEZ_GIGABITU rozhranie={rozhranie} cip={} dovod={dovod} strop_mbs=100 – čip siete bez úsporného režimu EEE: \
         gigabit hreje aj v tichu (02 X96 17. 12.: 100 Mb/s 48,5 °C, 1000 Mb/s za 17 min 57,7 °C a rástla), film \
         potrebuje < 50 Mb/s; návrat: siet_bez_gigabitu=nie (H300)",
        cip.unwrap_or("-").replace(' ', "_")
    )
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn h300_bez_gigabitu_na_cipe_bez_eee() {
        let s_eee = StavEee { podporovane: 1 << 3 | 1 << 5, ..Default::default() };
        let len_100 = StavEee { podporovane: 1 << 3, ..Default::default() };
        // 02 X96: IP1001 – podľa mena aj podľa phy_id, aj keby EEE nevedno
        assert_eq!(dovod_bez_gigabitu(Some("ICPlus IP1001 (0x02430d90)"), None), Some("cip_ip1001"));
        assert_eq!(dovod_bez_gigabitu(Some("čip 0x02430d91"), Some(Some(&s_eee))), Some("cip_ip1001"));
        // ovládač EEE nepozná
        assert_eq!(dovod_bez_gigabitu(Some("RTL8211F Gigabit Ethernet"), Some(None)), Some("cip_bez_eee"));
        assert_eq!(dovod_bez_gigabitu(None, Some(Some(&len_100))), Some("cip_bez_eee_1000"));
        // čip s EEE na gigabite (RTL8211F, LAN7515) a neznámy stav – nič sa nemení
        assert_eq!(dovod_bez_gigabitu(Some("RTL8211F Gigabit Ethernet"), Some(Some(&s_eee))), None);
        assert_eq!(dovod_bez_gigabitu(Some("RTL8211F Gigabit Ethernet"), None), None);
        let r = riadok_bez_gigabitu("eth0", Some("ICPlus IP1001 (0x02430d90)"), "cip_ip1001");
        assert!(
            r.starts_with("SIET_BEZ_GIGABITU rozhranie=eth0 cip=ICPlus_IP1001_(0x02430d90) dovod=cip_ip1001")
        );
        assert!(r.contains("siet_bez_gigabitu=nie"));
    }

    const DMA_CAP: &str = "==============================\n\tDMA HW features\n==============================\n\
        \t10/100 Mbps: Y\n\t1000 Mbps: Y\n\tHalf duplex: Y\n\
        \t802.3az - Energy-Efficient Ethernet (EEE): N\n\tAV features: N\n\tSplit Header: N\n";
    const EEE: &str = "802.3az - Energy-Efficient Ethernet (EEE)";

    #[test]
    fn h285_dma_cap_eee_a_delenie_hlaviciek() {
        assert_eq!(dma_cap(DMA_CAP, EEE), Some(false));
        assert_eq!(dma_cap(DMA_CAP, "Split Header"), Some(false));
        assert_eq!(dma_cap(DMA_CAP, "1000 Mbps"), Some(true));
        assert_eq!(dma_cap(&DMA_CAP.replace("(EEE): N", "(EEE): Y"), EEE), Some(true));
        assert_eq!(dma_cap("", "Split Header"), None);
    }

    #[test]
    fn h285_prerusenia_siete_z_proc() {
        let t = "           CPU0       CPU1       CPU2       CPU3\n \
                 14:     120000          0          0          0     GICv2  40 Level     eth0\n \
                 15:         10          5          0          0     GICv2  41 Level     eth0-tx\n \
                 45:          7          0          0          0  meson-gpio-irqchip  26 Level     stmmac-0:00\n\
                 IPI0:      1000       2000       3000       4000       Rescheduling interrupts\n";
        assert_eq!(prerusenia(t, "eth0"), Some(120000));
        assert_eq!(prerusenia(t, "eth1"), None);
        // RPi 4 (GENET): dve prerušenia s tým istým menom
        let g = "  CPU0\n 37: 5 GICv2 189 Level eth0\n 38: 7 GICv2 190 Level eth0\n";
        assert_eq!(prerusenia(g, "eth0"), Some(12));
    }

    #[test]
    fn h285_eee_zo_slov_a_rozhodnutie_casovaca() {
        // aktívne na 100 aj 1000, partner tiež, časovač 1 s (predvolený stmmac v 6.18)
        let e = StavEee::zo_slov(&[0x44, 0x28, 0x28, 0x28, 1, 1, 1, 1_000_000]).unwrap();
        assert_eq!(e.slovo(), "aktivne");
        assert_eq!(rezimy(e.ponuka), "100,1000");
        assert_eq!(treba_skratit(&e), Some(CIEL_LPI_US));
        // už krátky časovač, neaktívne, bez LPI vysielača → nič
        assert_eq!(treba_skratit(&StavEee { casovac_us: 50_000, ..e }), None);
        assert_eq!(treba_skratit(&StavEee { aktivne: false, ..e }), None);
        assert_eq!(treba_skratit(&StavEee { tx_lpi: false, ..e }), None);
        let bez = StavEee { partner: 0, aktivne: false, ..e };
        assert_eq!(bez.slovo(), "zapnute_bez_partnera");
        assert_eq!(StavEee { zapnute: false, ..bez }.slovo(), "vypnute");
        assert_eq!(StavEee::zo_slov(&[1, 2, 3]), None);
        assert_eq!(rezimy(0), "-");
    }

    #[test]
    fn h285_skratenie_najviac_trikrat_a_nie_pocas_filmu() {
        let e = StavEee::zo_slov(&[0x44, 0x28, 0x28, 0x28, 1, 1, 1, 1_000_000]).unwrap();
        let s = StavSiete {
            rozhranie: "eth0".into(),
            rychlost_mbs: Some(100),
            eee: Some(e),
            ..Default::default()
        };
        let mut st = SietTeplo::nove();
        let t0 = Instant::now();
        assert!(st.cas_kontroly(t0));
        assert!(!st.cas_kontroly(t0 + Duration::from_secs(30)));
        assert!(st.cas_kontroly(t0 + KONTROLA_KAZDYCH));
        // počas filmu (smie_menit = false) len ohlásenie, potom nič
        assert_eq!(st.rozhodni(&s, false, t0), Rozhodnutie::Ohlas);
        assert_eq!(st.rozhodni(&s, false, t0), Rozhodnutie::Nic);
        assert_eq!(st.rozhodni(&s, true, t0), Rozhodnutie::Skrat(CIEL_LPI_US));
        // hneď znova nie (odstup 10 min) – stav sa však ohlási znova (po skrátení)
        assert_eq!(st.rozhodni(&s, true, t0 + Duration::from_secs(60)), Rozhodnutie::Ohlas);
        assert_eq!(st.rozhodni(&s, true, t0 + Duration::from_secs(120)), Rozhodnutie::Nic);
        let mut t = t0;
        for _ in 0..NAJVIAC_SKRATENI - 1 {
            t += ODSTUP_SKRATENIA;
            assert_eq!(st.rozhodni(&s, true, t), Rozhodnutie::Skrat(CIEL_LPI_US));
        }
        t += ODSTUP_SKRATENIA;
        assert_eq!(st.rozhodni(&s, true, t), Rozhodnutie::Ohlas);
        assert_eq!(
            st.rozhodni(&s, true, t + ODSTUP_SKRATENIA),
            Rozhodnutie::Nic,
            "najviac {NAJVIAC_SKRATENI}×"
        );
        // zmena stavu (kratší časovač) → ohlásiť
        let s2 = StavSiete { eee: Some(StavEee { casovac_us: CIEL_LPI_US, ..e }), ..s.clone() };
        assert_eq!(st.rozhodni(&s2, true, t), Rozhodnutie::Ohlas);
    }

    #[test]
    fn h285_riadok_siet_uspora() {
        let s = StavSiete {
            rozhranie: "eth0".into(),
            cip: Some("RTL8211F Gigabit Ethernet (0x001cc916)".into()),
            rychlost_mbs: Some(100),
            eee_mac: Some(false),
            delenie_hlaviciek: Some(false),
            eee: None,
            zlucovanie: Some(Zlucovanie { rx_us: 245, rx_ramce: 0, tx_us: 5000, tx_ramce: 25 }),
            prerusenia: Some(1234),
            lpi: PocitadlaLpi { tx_vstupy: Some(0), rx_vstupy: Some(0), chyby_prebudenia: Some(0) },
        };
        let r = s.riadok("-");
        assert!(
            r.starts_with(
                "SIET_USPORA rozhranie=eth0 cip=RTL8211F_Gigabit_Ethernet_(0x001cc916) rychlost=100 eee_mac=N \
                 delenie_hlaviciek=N eee=nepodporuje "
            ),
            "{r}"
        );
        assert!(
            r.contains(" zlucovanie=rx_us:245,rx_ramce:0,tx_us:5000,tx_ramce:25 prerusenia=1234 "),
            "{r}"
        );
        assert!(r.ends_with("chyby_prebudenia=0 (H285)") && !r.contains("  "), "{r}");
        let e = StavEee::zo_slov(&[0x44, 0x28, 0x28, 0x08, 1, 1, 1, 50_000]).unwrap();
        let r = StavSiete { eee: Some(e), ..s }.riadok("skrateny");
        assert!(
            r.contains(
                " eee=aktivne ponuka_eee=100,1000 partner_eee=ano:100 tx_lpi=ano lpi_casovac_us=50000 casovac=skrateny "
            ),
            "{r}"
        );
    }

    #[test]
    fn h285_film_riadok_za_minutu_so_zhlukmi() {
        let mut st = SietTeplo::nove();
        let t0 = Instant::now();
        let a = Vzorka {
            rx_bajty: 1_000_000,
            tx_bajty: 100_000,
            rx_pakety: 1000,
            tx_pakety: 500,
            prerusenia: Some(10_000),
            lpi: PocitadlaLpi { tx_vstupy: Some(5), rx_vstupy: Some(7), chyby_prebudenia: Some(0) },
            rychlost_mbs: Some(100),
            eee_aktivne: Some(true),
        };
        // bez začiatku filmu sa prenos nepočíta a riadok nie je
        st.prenos(1.0, 90.0);
        assert!(st.treba_zaciatok());
        assert_eq!(st.riadok_filmu(a, t0), None);
        st.koniec_filmu();
        st.zaciatok_filmu(a, t0);
        assert!(!st.treba_zaciatok());
        assert!(!st.cas_riadku(t0 + Duration::from_secs(59)) && st.cas_riadku(t0 + RIADOK_FILMU_KAZDYCH));
        // zhluk 6 s po ~90 Mb/s, inak potvrdenia pod 1 Mb/s
        for i in 0..60 {
            st.prenos(1.0, if i < 6 { 90.0 } else { 0.1 });
        }
        let b = Vzorka {
            rx_bajty: 1_000_000 + 67_500_000,
            tx_bajty: 100_000 + 1_200_000,
            rx_pakety: 1000 + 46_600,
            tx_pakety: 500 + 23_000,
            prerusenia: Some(10_000 + 6_000),
            lpi: PocitadlaLpi { tx_vstupy: Some(25), rx_vstupy: Some(40), chyby_prebudenia: Some(0) },
            ..a
        };
        let r = st.riadok_filmu(b, t0 + Duration::from_secs(60)).unwrap();
        assert_eq!(
            r,
            "FILM_SIET_TEPLO cas_s=60 rx_mb=67.5 tx_mb=1.20 priem_mbs=9.0 najviac_mbs=90.0 aktivne_s=6 rx_pak=46600 \
             tx_pak=23000 prerusenia_s=100 lpi_tx_vstupov=20 lpi_rx_vstupov=33 eee=aktivne rychlost=100 (H285)"
        );
        // ďalšia minúta bez merania prenosu a bez počítadiel LPI
        let c = Vzorka { lpi: PocitadlaLpi::default(), prerusenia: None, eee_aktivne: None, ..b };
        let r = st.riadok_filmu(c, t0 + Duration::from_secs(120)).unwrap();
        assert!(r.contains("najviac_mbs=- aktivne_s=- "), "{r}");
        assert!(r.contains("prerusenia_s=- lpi_tx_vstupov=- ") && r.contains(" eee=- "), "{r}");
        // príliš krátky interval → bez riadku
        assert_eq!(st.riadok_filmu(c, t0 + Duration::from_secs(122)), None);
    }

    #[test]
    fn h285_lpi_zo_statistik_stmmac() {
        let st: Vec<(String, u64)> = [
            ("mmc_rx_framecount_gb", 9u64),
            ("irq_tx_path_in_lpi_mode_n", 3),
            ("irq_rx_path_in_lpi_mode_n", 4),
            ("phy_eee_wakeup_error_n", 0),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), *v))
        .collect();
        let p = PocitadlaLpi::zo_statistik(&st);
        assert_eq!((p.tx_vstupy, p.rx_vstupy, p.chyby_prebudenia), (Some(3), Some(4), Some(0)));
        assert_eq!(PocitadlaLpi::zo_statistik(&[]), PocitadlaLpi::default());
    }
}

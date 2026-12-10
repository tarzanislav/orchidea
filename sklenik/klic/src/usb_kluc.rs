//! **H187 (A, 10. 12. 2026) – spúšťací USB kľúč (nosič systému): opatrenia O1–O3 z rozboru H184.**
//!
//! Dňa 9. 12. o 10:40:16 stratila 02 X96 Max Plus (jediná krabička, ktorá beží z USB kľúča) spúšťací kľúč hneď pri
//! prvom prístupe merania pri nečinnosti. Systém bežal z pamäte RAM ďalej, ale meranie sa nikdy nedokončilo, krabička
//! sa 8 h nepýtala na aktualizácie a chyby kľúča išli len do miestneho denníka – nikto o strate nevedel.
//! Najpravdepodobnejšia príčina (hypotéza, ~50 %): kľúč sa nespamätal z uspania (R159 – USB úložisko spí po 2 s
//! nečinnosti).
//!
//! - **O1 – hlásenie zberaču aj bez kľúča:** riadky jadra o USB a SCSI (odpojenie, reset, „can't resume“, disk
//!   offline, chyba vstupu/výstupu na `sd…`) – [`riadok_jadra`]; zberaču najviac [`RIADKOV_ZA_OKNO`] za [`OKNO`] a
//!   potom jeden riadok „ďalších N“ ([`Obmedzenie`]) – každá správa zberaču budí čip siete (R191). Opakované „meranie
//!   karty stojí“ a „záznam sa nepodarilo zapísať“ zberaču najviac raz za okno ([`RazZaOkno`]). Raz za okno stav
//!   spúšťacieho disku v `/sys` ([`stav_disku`], [`SledovanieDisku`]) – len čítanie atribútov, kľúč sa tým nebudí.
//! - **O2 – spúšťací kľúč neuspávať:** výber zariadení je v `chlad::nastav_spanok_usb_okrem`, tu disk, ktorý bdie
//!   ([`disk_bdie`]), a text riadku ([`popis_uloziska`]); `usb_kluc_spi=ano` v SKLENIK.TXT vráti spánok kľúča.
//! - **O3 – jemný štart merania:** odstup merania od začiatku šetriča je v `odklad_merania`; tu meranie rýchlosti kľúča
//!   (čítanie 64 MB) raz za verziu – značka v `MERANIA/`[`SUBOR_RYCHLOSTI`] ([`kluc_rychlosti`],
//!   [`rychlost_z_textu`]). Zobudenie kľúča pred meraním (1 sektor, potom pauza) robí `linux.rs`.
//!
//! Všetko tu sú čisté funkcie a malé stavové automaty s časom zvonka – skúšky na vzorových riadkoch `/dev/kmsg`.
//! Adresy, mená počítačov ani sériové čísla nejdú do textov pre zberač.

use std::path::Path;
use std::time::{Duration, Instant};

/// Okno obmedzenia hlásení zberaču (O1) – aj perióda kontroly stavu spúšťacieho disku.
pub const OKNO: Duration = Duration::from_secs(600);
/// Najviac toľko riadkov jadra o USB a SCSI ide zberaču za [`OKNO`]; ostatné len do miestneho denníka.
pub const RIADKOV_ZA_OKNO: u32 = 10;
/// Predpona riadkov jadra v hláseniach zberaču (podľa nej sa hľadajú v denníku servera).
pub const PREDPONA_JADRA: &str = "jadro (USB/SCSI): ";
/// Najdlhší riadok jadra v hlásení (znakov).
const DLZKA_RIADKA: usize = 200;
/// Najviac toľko nespracovaných riadkov čaká v pamäti (hlavná slučka ich odoberá každých ≤ 10 s).
pub const NAJVIAC_V_RADE: usize = 200;
/// O3: značka „rýchlosť kľúča zmeraná pri tejto verzii“ v priečinku `MERANIA` spúšťacieho kľúča (jeden riadok).
pub const SUBOR_RYCHLOSTI: &str = "RYCHLOST.TXT";
/// O3: pauza po zobudení kľúča (prečítaný 1 sektor) pred prvým veľkým prístupom (meranie rýchlosti, záznam).
pub const PAUZA_PO_ZOBUDENI: Duration = Duration::from_millis(1500);

/// Kľúčové slová problémov disku SCSI (USB kľúč cez `usb-storage` alebo `uas`) – malými písmenami.
const ZNAKY_SCSI: [&str; 9] = [
    "offline",
    "error",
    "failed",
    "timing out",
    "reset",
    "abort",
    "not responding",
    "result: hostbyte",
    "read-only",
];
/// **D1 (kontrola H189):** bežné riadky diskov SCSI pri pripojení kľúča a pri čítačke kariet bez karty – nie sú
/// problém (inak by zberač dostal „problém kľúča“ pri každom štarte). „Device offlined – not ready after error
/// recovery“ ostáva (offline).
const NESKODNE_SCSI: [&str; 6] = [
    "asking for cache data failed",
    "power-on or device reset occurred",
    "read capacity",
    "sense key : not ready",
    "medium not present",
    "media removed",
];
/// Kľúčové slová problémov zariadenia USB (len spúšťací kľúč, rozbočovač nad ním a jeho port) – malými písmenami.
/// „usb device number“ = nové ohlásenie alebo reset kľúča (`new high-speed USB device number 4`, `reset …`).
const ZNAKY_USB: [&str; 15] = [
    "usb disconnect",
    "usb device number",
    "can't resume",
    "cannot resume",
    "not responding",
    "not accepting address",
    "descriptor read",
    "unable to enumerate",
    "cannot reset",
    "cannot disable",
    "cannot enable",
    "can't set config",
    "disabled by hub",
    "over-current",
    "lost power",
];
/// Kľúčové slová zlyhania radiča xHCI (celá zbernica USB) – malými písmenami.
const ZNAKY_XHCI: [&str; 5] = ["not responding", "assume dead", "died", "halt failed", "host system error"];

/// **O1:** záznam `/dev/kmsg` (`úroveň,poradie,čas,príznaky;text`) o probléme USB úložiska – riadok
/// `[čas od štartu] text` pre zberač, inak `None`. Disky SCSI (všetky `sd…` sú na krabičkách USB) a radič xHCI vždy;
/// riadky zariadení USB (`usb 1-2: …`) len o spúšťacom kľúči `kluc_usb` (napr. `1-2`), rozbočovači nad ním a jeho
/// porte – odpojená klávesnica zberač nezaujíma. Riadky KLÍČA sa vynechajú (inak by sa hlásenie vracalo samo).
pub fn riadok_jadra(zaznam: &str, kluc_usb: Option<&str>) -> Option<String> {
    let (hlavicka, text) = zaznam.split_once(';')?;
    let cas_us = hlavicka.split(',').nth(2).and_then(|c| c.parse::<u64>().ok()).unwrap_or(0);
    let text = text.lines().next()?.trim();
    if text.starts_with("KLÍČ") || !je_problem(text, kluc_usb) {
        return None;
    }
    let text: String = text.chars().take(DLZKA_RIADKA).collect();
    Some(format!("[{:.3} s] {text}", cas_us as f64 / 1e6))
}

fn je_problem(text: &str, kluc_usb: Option<&str>) -> bool {
    let m = text.to_lowercase();
    let scsi = m.starts_with("sd ")
        || m.starts_with("scsi ")
        || m.starts_with("uas")
        || m.starts_with("usb-storage")
        || m.contains("dev sd")
        || m.starts_with("fat-fs (sd");
    if scsi {
        // „Volume was not properly unmounted“ pri pripojení 1. oddielu nie je problém kľúča (značka nečistého odpojenia)
        return !NESKODNE_SCSI.iter().any(|k| m.contains(k)) && ZNAKY_SCSI.iter().any(|k| m.contains(k));
    }
    // dátový oddiel hybridu na kľúči (ext4) – chyba súborového systému alebo V/V
    if m.starts_with("ext4-fs error (device sd")
        || (m.starts_with("ext4-fs warning (device sd") && m.contains("i/o error"))
    {
        return true;
    }
    if m.starts_with("xhci") {
        return ZNAKY_XHCI.iter().any(|k| m.contains(k));
    }
    let (Some(zvysok), Some(kluc)) = (m.strip_prefix("usb "), kluc_usb) else { return false };
    let meno = zvysok.split(':').next().unwrap_or("");
    // kľúč, rozbočovač nad ním, jeho port a koreňový rozbočovač jeho zbernice („usb usb1: root hub lost power…“)
    let koren = kluc.split_once('-').map(|(zbernica, _)| format!("usb{zbernica}"));
    let tyka_sa = meno == kluc
        || kluc.starts_with(&format!("{meno}."))
        || meno == port_zariadenia(kluc)
        || koren.as_deref() == Some(meno);
    tyka_sa && ZNAKY_USB.iter().any(|k| m.contains(k))
}

/// Meno portu, v ktorom je zariadenie USB (`1-2` → `usb1-port2`, `1-1.3` → `1-1-port3`) – tak ho píše jadro
/// v hláseniach rozbočovača („usb usb1-port2: Cannot enable…“).
pub fn port_zariadenia(zariadenie: &str) -> String {
    match zariadenie.rsplit_once('.') {
        Some((rodic, cislo)) => format!("{rodic}-port{cislo}"),
        None => match zariadenie.split_once('-') {
            Some((zbernica, cislo)) => format!("usb{zbernica}-port{cislo}"),
            None => String::new(),
        },
    }
}

/// **O1:** obmedzenie riadkov jadra pre zberač – v okne [`OKNO`] (od prvého riadku) najviac [`RIADKOV_ZA_OKNO`],
/// ostatné sa len spočítajú a na konci okna ide jeden riadok „ďalších N“.
#[derive(Debug, Default)]
pub struct Obmedzenie {
    od: Option<Instant>,
    pustene: u32,
    zadrzane: u32,
}

impl Obmedzenie {
    /// Nové riadky jadra (aj žiadne – koniec okna) → riadky pre zberač s predponou [`PREDPONA_JADRA`]. `zahodene` =
    /// riadky, ktoré sa nezmestili do radu ([`NAJVIAC_V_RADE`]) – rátajú sa do „ďalších N“ (d1 kontroly H189).
    pub fn prijmi(
        &mut self,
        riadky: impl IntoIterator<Item = String>,
        zahodene: u32,
        teraz: Instant,
    ) -> Vec<String> {
        let mut von = Vec::new();
        if self.od.is_some_and(|od| teraz.saturating_duration_since(od) >= OKNO) {
            if self.zadrzane > 0 {
                von.push(format!(
                    "{PREDPONA_JADRA}ďalších {} riadkov za {} min len v miestnom denníku (obmedzenie H187)",
                    self.zadrzane,
                    OKNO.as_secs() / 60
                ));
            }
            *self = Obmedzenie::default();
        }
        for r in riadky {
            self.od.get_or_insert(teraz);
            if self.pustene < RIADKOV_ZA_OKNO {
                self.pustene += 1;
                von.push(format!("{PREDPONA_JADRA}{r}"));
            } else {
                self.zadrzane += 1;
            }
        }
        if zahodene > 0 {
            self.od.get_or_insert(teraz);
            self.zadrzane = self.zadrzane.saturating_add(zahodene);
        }
        von
    }
}

/// **O1:** opakované hlásenie (meranie karty stojí, záznam sa nepodarilo zapísať) zberaču najviac raz za [`OKNO`].
#[derive(Debug, Default)]
pub struct RazZaOkno {
    posledne: Option<Instant>,
    zadrzane: u32,
}

impl RazZaOkno {
    /// `Some(n)` = smie ísť zberaču (`n` = koľkokrát sa od posledného hlásenia zadržalo), `None` = len do denníka.
    pub fn pust(&mut self, teraz: Instant) -> Option<u32> {
        match self.posledne {
            Some(p) if teraz.saturating_duration_since(p) < OKNO => {
                self.zadrzane += 1;
                None
            }
            _ => {
                self.posledne = Some(teraz);
                Some(std::mem::take(&mut self.zadrzane))
            }
        }
    }
}

/// Text pre zberač s počtom zadržaných opakovaní ([`RazZaOkno::pust`]).
pub fn s_opakovanim(text: &str, zadrzane: u32) -> String {
    if zadrzane == 0 {
        text.to_string()
    } else {
        format!("{text} (od posledného hlásenia ešte {zadrzane}× – H187)")
    }
}

/// **O1:** stav spúšťacieho disku USB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StavDisku {
    /// Disk je v systéme a jadro ho má v stave `running` (alebo stav nehovorí – nie je to disk SCSI).
    Funguje,
    /// Disk nie je v systéme (`chyba`) alebo je v inom stave (`offline`, `blocked`, `transport-offline` …).
    Nedostupny(String),
}

/// **O1:** stav disku `disk` (napr. `sda`) v `/sys/block/<disk>` a `device/state` – len čítanie atribútov jadra,
/// USB kľúč sa tým nebudí.
pub fn stav_disku(koren: &Path, disk: &str) -> StavDisku {
    let d = koren.join("sys/block").join(disk);
    if !d.exists() {
        return StavDisku::Nedostupny("chýba".into());
    }
    match std::fs::read_to_string(d.join("device/state")) {
        Ok(s) if s.trim() != "running" && !s.trim().is_empty() => StavDisku::Nedostupny(s.trim().to_string()),
        _ => StavDisku::Funguje,
    }
}

/// **O1:** stav spúšťacieho disku raz za [`OKNO`]: kým je kľúč nedostupný, riadok zberaču v každom okne; keď sa
/// vráti, jeden riadok „znova dostupný“.
#[derive(Debug, Default)]
pub struct SledovanieDisku {
    posledna: Option<Instant>,
    nedostupny: bool,
}

impl SledovanieDisku {
    /// Krok hlavnej slučky – `stav` sa zavolá len raz za okno (prvý raz hneď).
    pub fn krok(&mut self, teraz: Instant, disk: &str, stav: impl FnOnce() -> StavDisku) -> Option<String> {
        if self.posledna.is_some_and(|p| teraz.saturating_duration_since(p) < OKNO) {
            return None;
        }
        self.posledna = Some(teraz);
        match stav() {
            StavDisku::Nedostupny(s) => {
                self.nedostupny = true;
                Some(format!(
                    "USB kľúč nedostupný (stav={s}, disk {disk}) – systém beží z RAM, merania a aktualizácie na kľúč \
                     stoja (H187)"
                ))
            }
            StavDisku::Funguje if std::mem::replace(&mut self.nedostupny, false) => {
                Some(format!("USB kľúč znova dostupný (stav=running, disk {disk}) – H187"))
            }
            StavDisku::Funguje => None,
        }
    }
}

/// **O2:** disk spúšťacieho nosiča, ktorý neuspávať: `spustaci` (disk z nastavenia, napr. `sda`) je USB kľúč a
/// `usb_kluc_spi` (SKLENIK.TXT) nie je zapnuté. Karta SD (`mmcblk…`) ani neznámy nosič – `None` (spí ako doteraz).
pub fn disk_bdie(spustaci: Option<&str>, usb_kluc_spi: bool) -> Option<String> {
    spustaci.filter(|d| d.starts_with("sd") && !usb_kluc_spi).map(str::to_string)
}

/// **O2:** časť riadku „periférie …“ o USB úložiskách: `nastavene` = zariadenia USB, ktorým sa nastavil spánok
/// (`chlad::nastav_spanok_usb_okrem`), `bdie` = spúšťací kľúč, ktorý pri úspore bdie (O2).
pub fn popis_uloziska(uspora: bool, nastavene: &[String], bdie: Option<&str>) -> String {
    let zoznam = |v: &[String]| if v.is_empty() { "žiadne".to_string() } else { v.join(", ") };
    if !uspora {
        return format!("USB úložisko bdie ({})", zoznam(nastavene));
    }
    let Some(b) = bdie else { return format!("USB úložisko spí medzi zápismi ({})", zoznam(nastavene)) };
    let spia: Vec<String> = nastavene.iter().filter(|m| *m != b).cloned().collect();
    if spia.is_empty() {
        format!("{} {b})", RIADOK_BDIE)
    } else {
        format!("USB úložisko spí medzi zápismi ({}) · {} {b})", spia.join(", "), RIADOK_BDIE)
    }
}

/// **O2:** začiatok riadku o spúšťacom kľúči, ktorý bdie (do denníka, záznamu aj zberaču).
pub const RIADOK_BDIE: &str = "USB úložisko bdie (spúšťací kľúč";

/// **O2:** riadok zberaču (raz za štart), keď spúšťací kľúč pri úspore bdie.
pub fn riadok_bdie_zberacu(zariadenie: &str) -> String {
    format!(
        "{RIADOK_BDIE} {zariadenie}) – neuspáva sa po strate kľúča 9. 12. (H184, H187); spánok vráti usb_kluc_spi=ano \
         v SKLENIK.TXT"
    )
}

/// **D2 (kontrola H189):** riadok, keď sa záznam nepodarilo zapísať pri úsporných perifériách. Ak spúšťací kľúč
/// `bdie` (O2), príčina nie je jeho uspanie – rozbor H184 (P1 proti P2/P3) by inak ukazoval nesprávnym smerom.
pub fn riadok_zapis_zlyhal(bdie: Option<&str>) -> String {
    match bdie {
        Some(b) => format!(
            "USB úložisko: zápis zlyhal, hoci spúšťací kľúč {b} bdel (O2, H187) – príčina nie je jeho uspanie; ostatné \
             USB úložiská do konca behu bdia"
        ),
        None => "USB úložisko: zápis zlyhal počas úspory – do konca behu bdie".into(),
    }
}

/// **O3, d4 (kontrola H189):** jeden riadok zberaču na začiatku merania – zobudenie kľúča (`ms` = čítanie 1 sektora)
/// a rýchlosť: `prevzata` = zo značky [`SUBOR_RYCHLOSTI`] (zmerané pri tejto verzii skôr), inak sa práve meria.
pub fn riadok_zobudenia(disk: &str, ms: u128, prevzata: Option<(f64, f64)>) -> String {
    let rychlost = match prevzata {
        Some((mbs, iops)) => format!(
            "rýchlosť prevzatá zo značky {SUBOR_RYCHLOSTI} (zmeraná pri tejto verzii): čítanie {mbs:.1} MB/s, \
             náhodne 4 KB {iops:.0}/s – 64 MB sa znova nečíta"
        ),
        None => "rýchlosť sa meria (64 MB)".into(),
    };
    format!(
        "USB kľúč {disk}: zobudený pred meraním (1 sektor za {ms} ms, pauza {:.1} s); {rychlost} (H187)",
        PAUZA_PO_ZOBUDENI.as_secs_f64()
    )
}

/// **O3:** kľúč značky rýchlosti – zariadenie (sériové číslo), verzia SKLENÍKA, disk a jeho veľkosť (iný kľúč =
/// meria sa znova). Vývojová verzia (bez CI) nemá značku – meria sa vždy.
pub fn kluc_rychlosti(seriove: &str, verzia: &str, disk: &str, bajtov: u64) -> Option<String> {
    (!verzia.is_empty() && verzia != "vývojová").then(|| format!("{seriove} {verzia} {disk} {bajtov}"))
}

/// **O3:** riadok značky po zmeraní (prepíše predošlý – súbor má vždy jeden riadok).
pub fn riadok_rychlosti(kluc: &str, mbs: f64, iops: f64) -> String {
    format!("{kluc} {mbs:.1} {iops:.0}")
}

/// **O3:** rýchlosť kľúča (MB/s, náhodných čítaní 4 KB za sekundu) zmeraná pri tejto verzii – zo značky
/// [`SUBOR_RYCHLOSTI`]; `None` = treba merať.
pub fn rychlost_z_textu(text: &str, kluc: &str) -> Option<(f64, f64)> {
    text.lines().find_map(|r| {
        let mut c = r.trim_end().strip_prefix(kluc)?.strip_prefix(' ')?.split_whitespace();
        let mbs = c.next()?.parse::<f64>().ok()?;
        let iops = c.next()?.parse::<f64>().ok()?;
        (c.next().is_none() && mbs.is_finite() && iops.is_finite()).then_some((mbs, iops))
    })
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn kmsg(text: &str) -> String {
        format!("6,1234,612345678,-;{text}\n SUBSYSTEM=usb\n")
    }

    /// O1: rozpoznanie riadkov jadra – disky SCSI a radič vždy, zariadenia USB len o spúšťacom kľúči; bežné riadky
    /// pri pripojení kľúča a riadky KLÍČA nie.
    #[test]
    fn o1_riadky_jadra() {
        let k = Some("1-2");
        let ano = [
            "usb 1-2: USB disconnect, device number 3",
            "usb 1-2: reset high-speed USB device number 3 using xhci-hcd",
            "usb 1-2: new high-speed USB device number 4 using xhci-hcd",
            "usb 1-2: can't resume, status -110",
            "usb 1-2: Device not responding to setup address.",
            "usb 1-2: device descriptor read/64, error -71",
            "usb usb1-port2: Cannot enable. Maybe the USB cable is bad?",
            "sd 0:0:0:0: rejecting I/O to offline device",
            "sd 0:0:0:0: Device offlined - not ready after error recovery",
            "scsi 0:0:0:0: Device offlined",
            "sd 0:0:0:0: [sda] tag#0 FAILED Result: hostbyte=DID_ERROR driverbyte=DRIVER_OK cmd_age=0s",
            "I/O error, dev sda, sector 2048 op 0x0:(READ) flags 0x80700 phys_seg 1 prio class 2",
            "blk_update_request: I/O error, dev sda, sector 0",
            "Buffer I/O error on dev sda1, logical block 0, async page read",
            "sd 0:0:0:0: [sda] tag#0 timing out command, waited 180s",
            "scsi host0: uas_eh_device_reset_handler start",
            "FAT-fs (sda1): Directory bread(block 1234) failed",
            "xhci-hcd xhci-hcd.0.auto: xHCI host controller not responding, assume dead",
            "xhci-hcd xhci-hcd.0.auto: HC died; cleaning up",
        ];
        for t in ano {
            let r = riadok_jadra(&kmsg(t), k);
            assert_eq!(r.as_deref(), Some(format!("[612.346 s] {t}").as_str()), "{t}");
        }
        let nie = [
            "usb 1-1: USB disconnect, device number 2", // klávesnica v inom porte
            "usb 1-2: New USB device found, idVendor=0781, idProduct=5581, bcdDevice= 1.00",
            "usb 1-2: Product: Ultra",
            "usb-storage 1-2:1.0: USB Mass Storage device detected",
            "scsi host0: usb-storage 1-2:1.0",
            "scsi 0:0:0:0: Direct-Access     SanDisk  Ultra            1.00 PQ: 0 ANSI: 6",
            "sd 0:0:0:0: [sda] 60437492 512-byte logical blocks: (30.9 GB/28.8 GiB)",
            "sd 0:0:0:0: [sda] Write Protect is off",
            "sd 0:0:0:0: [sda] Attached SCSI removable disk",
            "FAT-fs (sda1): Volume was not properly unmounted. Some data may be corrupt. Please run fsck.",
            "xhci-hcd xhci-hcd.0.auto: xHCI Host Controller",
            "mmc0: error -110 whilst initialising SD card",
            "KLÍČ: jadro (USB/SCSI): [1.000 s] sd 0:0:0:0: rejecting I/O to offline device",
        ];
        for t in nie {
            assert_eq!(riadok_jadra(&kmsg(t), k), None, "{t}");
        }
        // bez známeho spúšťacieho kľúča (štart z karty SD) – riadky zariadení USB nie, disky SCSI áno
        assert_eq!(riadok_jadra(&kmsg("usb 1-2: USB disconnect, device number 3"), None), None);
        assert!(riadok_jadra(&kmsg("sd 0:0:0:0: rejecting I/O to offline device"), None).is_some());
        // kľúč za rozbočovačom 1-1: rozbočovač, kľúč aj port kľúča na rozbočovači
        let r = Some("1-1.3");
        assert!(riadok_jadra(&kmsg("usb 1-1: USB disconnect, device number 2"), r).is_some());
        assert!(riadok_jadra(&kmsg("usb 1-1.3: USB disconnect, device number 5"), r).is_some());
        assert!(riadok_jadra(&kmsg("usb 1-1-port3: disabled by hub (EMI?), re-enabling..."), r).is_some());
        assert!(riadok_jadra(&kmsg("usb 1-1.2: USB disconnect, device number 4"), r).is_none(), "myš");
        assert!(riadok_jadra("bez bodkočiarky", k).is_none());
        // dlhý riadok sa skráti
        let dlhy = format!("sd 0:0:0:0: rejecting I/O to offline device {}", "x".repeat(500));
        assert_eq!(riadok_jadra(&kmsg(&dlhy), k).map(|r| r.chars().count()), Some(DLZKA_RIADKA + 12));
    }

    /// D1 (kontrola H189, vzory zo sondy): bežné riadky jadra pri pripojení kľúča a pri čítačke kariet bez karty nie
    /// sú problém – ani pri prvom čítaní celého denníka jadra od štartu (spúšťací kľúč ešte neznámy), ani neskôr.
    #[test]
    fn d1_bezne_riadky_pri_pripojeni() {
        let bezne = [
            "sd 0:0:0:0: [sda] Asking for cache data failed",
            "sd 0:0:0:0: [sda] Assuming drive cache: write through",
            "sd 0:0:0:0: [sda] No Caching mode page found",
            "sd 0:0:0:0: [sda] Mode Sense: 43 00 00 00",
            "sd 0:0:0:0: Power-on or device reset occurred",
            "sd 0:0:0:0: [sda] Write cache: disabled, read cache: enabled, doesn't support DPO or FUA",
            "sd 0:0:0:0: Attached scsi generic sg0 type 0",
            "sd 0:0:0:0: [sda] Optimal transfer size 33553920 bytes not a multiple of physical block size (4096 bytes)",
            "usb-storage 1-2:1.0: Quirks match for vid 0781 pid 5581: 2000000",
            "scsi 0:0:0:0: Direct-Access     Generic  Flash Disk       8.07 PQ: 0 ANSI: 4",
            "sd 1:0:0:0: [sdb] Media removed, stopped polling",
            "sd 1:0:0:0: [sdb] Read Capacity(10) failed: Result: hostbyte=DID_OK driverbyte=DRIVER_OK",
            "sd 1:0:0:0: [sdb] Sense Key : Not Ready [current]",
            "sd 1:0:0:0: [sdb] Add. Sense: Medium not present",
            "sd 0:0:0:0: [sda] Synchronizing SCSI cache",
            "xhci-hcd xhci-hcd.0.auto: ERROR Transfer event for disabled endpoint slot 1 ep 2",
            "usb 1-2: SerialNumber: 4C530001230",
            "usb usb1: New USB device found, idVendor=1d6b, idProduct=0002, bcdDevice= 6.18",
            "EXT4-fs (sda2): mounted filesystem with ordered data mode. Quota mode: none.",
            "usb 1-2: Disable of device-initiated U1 failed.",
        ];
        for t in bezne {
            assert_eq!(riadok_jadra(&kmsg(t), None), None, "štart: {t}");
            assert_eq!(riadok_jadra(&kmsg(t), Some("1-2")), None, "neskôr: {t}");
        }
        // pri štarte (kľúč ešte neznámy) sa ohlásenie kľúča nehlási, neskôr áno (nové ohlásenie po strate)
        let nove = "usb 1-2: new high-speed USB device number 2 using xhci-hcd";
        assert_eq!(riadok_jadra(&kmsg(nove), None), None);
        assert!(riadok_jadra(&kmsg(nove), Some("1-2")).is_some());
        // d6: doplnené dôležité riadky
        for t in [
            "EXT4-fs error (device sda2): ext4_find_entry:1455: inode #2: comm klic: reading directory lblock 0",
            "EXT4-fs warning (device sda2): ext4_end_bio:343: I/O error 10 writing to inode 12",
            "FAT-fs (sda1): Filesystem has been set read-only",
            "sd 0:0:0:0: [sda] tag#0 UNKNOWN(0x2003) Result: hostbyte=0x07 driverbyte=DRIVER_OK cmd_age=30s",
            "print_req_error: I/O error, dev sda, sector 2048",
            "usb usb1: root hub lost power or was reset",
            "usb 2-1: device not accepting address 3, error -71",
            "xhci-hcd xhci-hcd.0.auto: xHCI host not responding to stop endpoint command",
        ] {
            let k = if t.starts_with("usb 2-1") { Some("2-1") } else { Some("1-2") };
            assert!(riadok_jadra(&kmsg(t), k).is_some(), "{t}");
        }
        assert_eq!(
            riadok_jadra(&kmsg("usb usb2: root hub lost power or was reset"), Some("1-2")),
            None,
            "iná zbernica"
        );
    }

    /// D2, d4 (kontrola H189): text pri zlyhaní zápisu podľa O2 a jeden riadok zberaču na začiatku merania.
    #[test]
    fn d2_d4_riadky() {
        assert_eq!(riadok_zapis_zlyhal(None), "USB úložisko: zápis zlyhal počas úspory – do konca behu bdie");
        let r = riadok_zapis_zlyhal(Some("1-2"));
        assert!(r.contains("hoci spúšťací kľúč 1-2 bdel") && !r.contains("počas úspory"), "{r}");
        assert_eq!(
            riadok_zobudenia("sda", 12, None),
            "USB kľúč sda: zobudený pred meraním (1 sektor za 12 ms, pauza 1.5 s); rýchlosť sa meria (64 MB) (H187)"
        );
        assert_eq!(
            riadok_zobudenia("sda", 3, Some((38.04, 1830.4))),
            "USB kľúč sda: zobudený pred meraním (1 sektor za 3 ms, pauza 1.5 s); rýchlosť prevzatá zo značky \
             RYCHLOST.TXT (zmeraná pri tejto verzii): čítanie 38.0 MB/s, náhodne 4 KB 1830/s – 64 MB sa znova nečíta \
             (H187)"
        );
    }

    #[test]
    fn o1_port_zariadenia() {
        assert_eq!(port_zariadenia("1-2"), "usb1-port2");
        assert_eq!(port_zariadenia("2-1"), "usb2-port1");
        assert_eq!(port_zariadenia("1-1.3"), "1-1-port3");
        assert_eq!(port_zariadenia("1-1.4.2"), "1-1.4-port2");
        assert_eq!(port_zariadenia("usb1"), "");
    }

    /// O1: zberaču najviac 10 riadkov za 10 min, potom jeden riadok „ďalších N“ a nové okno.
    #[test]
    fn o1_obmedzenie_riadkov() {
        let t0 = Instant::now();
        let mut o = Obmedzenie::default();
        assert!(o.prijmi(Vec::new(), 0, t0).is_empty(), "bez riadkov nič");
        let riadky = |n: usize| (0..n).map(|i| format!("r{i}")).collect::<Vec<_>>();
        let v = o.prijmi(riadky(4), 0, t0);
        assert_eq!(v.len(), 4);
        assert_eq!(v[0], "jadro (USB/SCSI): r0");
        let v = o.prijmi(riadky(9), 0, t0 + Duration::from_secs(10));
        assert_eq!(v.len(), 6, "spolu 10 za okno");
        assert!(o.prijmi(riadky(3), 0, t0 + Duration::from_secs(599)).is_empty(), "okno je plné");
        assert!(o.prijmi(Vec::new(), 0, t0 + Duration::from_secs(300)).is_empty(), "okno ešte trvá");
        let v = o.prijmi(Vec::new(), 0, t0 + OKNO);
        assert_eq!(
            v,
            vec![
                "jadro (USB/SCSI): ďalších 6 riadkov za 10 min len v miestnom denníku (obmedzenie H187)"
                    .to_string()
            ]
        );
        // nové okno začne až ďalším riadkom
        assert!(o.prijmi(Vec::new(), 0, t0 + OKNO + Duration::from_secs(1)).is_empty());
        let t1 = t0 + Duration::from_secs(3600);
        assert_eq!(o.prijmi(riadky(12), 0, t1).len(), RIADKOV_ZA_OKNO as usize);
        let v = o.prijmi(riadky(1), 0, t1 + OKNO);
        assert_eq!(v.len(), 2, "súhrn starého okna a prvý riadok nového");
        assert!(v[0].contains("ďalších 2 riadkov") && v[1].ends_with("r0"));
        // okno bez zadržaných riadkov skončí bez súhrnu
        let mut p = Obmedzenie::default();
        p.prijmi(riadky(2), 0, t0);
        assert!(p.prijmi(Vec::new(), 0, t0 + OKNO).is_empty());
        // d1 (H189): riadky, ktoré sa nezmestili do radu jadra (búrka), sa rátajú do „ďalších N“
        let mut b = Obmedzenie::default();
        assert_eq!(b.prijmi(riadky(NAJVIAC_V_RADE), 99_800, t0).len(), RIADKOV_ZA_OKNO as usize);
        let v = b.prijmi(Vec::new(), 0, t0 + OKNO);
        assert_eq!(v.len(), 1);
        assert!(v[0].contains("ďalších 99990 riadkov"), "{}", v[0]);
    }

    /// O1: „meranie karty stojí“, „záznam sa nepodarilo zapísať“ (skúša sa každú minútu) – zberaču raz za 10 min
    /// s počtom zadržaných.
    #[test]
    fn o1_raz_za_okno() {
        let t0 = Instant::now();
        let mut r = RazZaOkno::default();
        assert_eq!(r.pust(t0), Some(0));
        for m in 1..10 {
            assert_eq!(r.pust(t0 + Duration::from_secs(60 * m)), None, "{m}. minúta");
        }
        assert_eq!(r.pust(t0 + OKNO), Some(9));
        assert_eq!(r.pust(t0 + OKNO + Duration::from_secs(60)), None);
        assert_eq!(s_opakovanim("záznam sa nepodarilo zapísať", 0), "záznam sa nepodarilo zapísať");
        assert_eq!(
            s_opakovanim("záznam sa nepodarilo zapísať", 9),
            "záznam sa nepodarilo zapísať (od posledného hlásenia ešte 9× – H187)"
        );
    }

    /// O1: stav spúšťacieho disku z `/sys` – chýba, offline, running; zberaču v každom okne, kým je nedostupný, potom
    /// raz „znova dostupný“.
    #[cfg(unix)]
    #[test]
    fn o1_stav_spustacieho_disku() {
        let k = std::env::temp_dir().join(format!("sklenik-usbkluc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&k);
        assert_eq!(stav_disku(&k, "sda"), StavDisku::Nedostupny("chýba".into()));
        let d = k.join("sys/block/sda/device");
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(stav_disku(&k, "sda"), StavDisku::Funguje, "bez atribútu stavu – nevie sa, nehlási");
        std::fs::write(d.join("state"), "running\n").unwrap();
        assert_eq!(stav_disku(&k, "sda"), StavDisku::Funguje);
        std::fs::write(d.join("state"), "offline\n").unwrap();
        assert_eq!(stav_disku(&k, "sda"), StavDisku::Nedostupny("offline".into()));
        let _ = std::fs::remove_dir_all(&k);

        let t0 = Instant::now();
        let mut s = SledovanieDisku::default();
        assert_eq!(s.krok(t0, "sda", || StavDisku::Funguje), None, "v poriadku – nič");
        let mut volane = false;
        assert_eq!(
            s.krok(t0 + Duration::from_secs(10), "sda", || {
                volane = true;
                StavDisku::Funguje
            }),
            None
        );
        assert!(!volane, "stav sa číta len raz za 10 min");
        let r = s.krok(t0 + OKNO, "sda", || StavDisku::Nedostupny("offline".into()));
        assert_eq!(
            r.as_deref(),
            Some(
                "USB kľúč nedostupný (stav=offline, disk sda) – systém beží z RAM, merania a aktualizácie na kľúč \
                 stoja (H187)"
            )
        );
        let r = s.krok(t0 + OKNO * 2, "sda", || StavDisku::Nedostupny("chýba".into()));
        assert!(r.is_some_and(|r| r.starts_with("USB kľúč nedostupný (stav=chýba")), "aj v ďalšom okne");
        let r = s.krok(t0 + OKNO * 3, "sda", || StavDisku::Funguje);
        assert_eq!(r.as_deref(), Some("USB kľúč znova dostupný (stav=running, disk sda) – H187"));
        assert_eq!(s.krok(t0 + OKNO * 4, "sda", || StavDisku::Funguje), None, "návrat sa hlási raz");
    }

    /// O2: neuspáva sa len spúšťací USB kľúč; karta SD a `usb_kluc_spi=ano` po starom; riadok periférií.
    #[test]
    fn o2_disk_bdie_a_riadok() {
        assert_eq!(disk_bdie(Some("sda"), false).as_deref(), Some("sda"));
        assert_eq!(disk_bdie(Some("sda"), true), None, "usb_kluc_spi=ano – kľúč spí ako pred H187");
        assert_eq!(disk_bdie(Some("mmcblk0"), false), None, "karta SD – R159 sa jej netýka");
        assert_eq!(disk_bdie(None, false), None, "nastavenie ešte nie je");
        let v = |m: &[&str]| m.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(popis_uloziska(true, &v(&["1-2"]), None), "USB úložisko spí medzi zápismi (1-2)");
        assert_eq!(popis_uloziska(true, &[], None), "USB úložisko spí medzi zápismi (žiadne)");
        assert_eq!(popis_uloziska(false, &v(&["1-2"]), None), "USB úložisko bdie (1-2)");
        assert_eq!(popis_uloziska(true, &v(&["1-2"]), Some("1-2")), "USB úložisko bdie (spúšťací kľúč 1-2)");
        assert_eq!(
            popis_uloziska(true, &v(&["1-2", "1-3"]), Some("1-2")),
            "USB úložisko spí medzi zápismi (1-3) · USB úložisko bdie (spúšťací kľúč 1-2)"
        );
        assert!(
            riadok_bdie_zberacu("1-2").starts_with("USB úložisko bdie (spúšťací kľúč 1-2) – neuspáva sa")
        );
    }

    /// O3: rýchlosť kľúča raz za verziu – značka pre zariadenie, verziu, disk a veľkosť; iná verzia alebo iný kľúč
    /// meria znova, vývojová verzia vždy.
    #[test]
    fn o3_rychlost_raz_za_verziu() {
        let v = "9. 12. 2026 17:29 · d305265";
        let k = kluc_rychlosti("SER0001", v, "sda", 30_943_995_904).unwrap();
        assert_eq!(k, "SER0001 9. 12. 2026 17:29 · d305265 sda 30943995904");
        let r = riadok_rychlosti(&k, 38.04, 1830.4);
        assert_eq!(r, format!("{k} 38.0 1830"));
        assert_eq!(rychlost_z_textu(&format!("{r}\r\n"), &k), Some((38.0, 1830.0)));
        let ina_verzia =
            kluc_rychlosti("SER0001", "10. 12. 2026 08:00 · 1234567", "sda", 30_943_995_904).unwrap();
        assert_eq!(rychlost_z_textu(&r, &ina_verzia), None, "nová verzia – meria sa");
        let iny_kluc = kluc_rychlosti("SER0001", v, "sda", 15_000_000_000).unwrap();
        assert_eq!(rychlost_z_textu(&r, &iny_kluc), None, "iný kľúč (veľkosť) – meria sa");
        assert_eq!(rychlost_z_textu(&format!("{k} 38.0"), &k), None, "neúplný riadok");
        assert_eq!(rychlost_z_textu(&format!("{k} x 1830"), &k), None);
        assert_eq!(
            rychlost_z_textu(&format!("{k}0 38.0 1830"), &k),
            None,
            "iná veľkosť s tou istou predponou"
        );
        assert_eq!(rychlost_z_textu("", &k), None);
        assert_eq!(kluc_rychlosti("SER0001", "vývojová", "sda", 1), None, "vývojová verzia meria vždy");
        assert!(PAUZA_PO_ZOBUDENI >= Duration::from_secs(1) && PAUZA_PO_ZOBUDENI <= Duration::from_secs(2));
    }
}

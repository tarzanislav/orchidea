//! Vlastný ovládač CEC (R181) – televízor a krabička sa dohovoria cez HDMI (rozhranie jadra `/dev/cecN`,
//! náš kód bez knižníc). RPi 4, 400 a 5 majú dva výstupy HDMI (cec0, cec1) – KLÍČ použije ten, na ktorom je
//! televízor (platná fyzická adresa z EDID), a prepne sa, keď sa televízor pripojí na druhý.
//!
//! - **Krabička zobudí obraz → televízor sa zapne a prepne na jej vstup** (Image View On + Active Source).
//! - **Krabička vypne obraz (nečinnosť) → televízor ide spať** (Standby) – len ak práve ukazuje krabičku;
//!   keď sa pozerá iný vstup, nechá ho tak.
//! - **Televízor sa vypne → krabička hneď vypne obraz** (stojí kódovač aj vysielač HDMI – chladnejšie).
//! - **Ovládač televízora** (tlačidlá cez CEC) zobudí krabičku ako jej vlastný ovládač.
//! - Odpovedá na otázky televízora (stav napájania, aktívny zdroj, ponuka); meno „SKLENIK“, typ prehrávač.
//!
//! - **H73: tlačidlá hlasitosti ovládača krabičky** (+, −, stlmiť) idú televízoru, alebo AV prijímaču, keď zvuk
//!   ide cez neho (System Audio Mode) – `<User Control Pressed>` a `<User Control Released>` ([`Cec::hlasitost`],
//!   cestu vyberá `crate::hlasitost`).
//!
//! Nastavenie `cec=` v SKLENIK.TXT: `ano` (predvolené – zapína aj uspáva televízor), `zapni` (len zapína),
//! `nie` (CEC nepoužíva). Správy sa tvoria a čítajú čistými funkciami – skúšky bežia aj bez televízora.

use std::fs;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

use crate::sys;

// operačné kódy CEC 1.4 (HDMI 1.4b, dodatok CEC)
const IMAGE_VIEW_ON: u8 = 0x04;
const STANDBY: u8 = 0x36;
const USER_CONTROL_PRESSED: u8 = 0x44;
const USER_CONTROL_RELEASED: u8 = 0x45;
const ROUTING_CHANGE: u8 = 0x80;
// H382: prepínač HDMI oznamuje cestu k aktívnemu zdroju (HDMI 1.4b CEC, Routing Control)
const ROUTING_INFORMATION: u8 = 0x81;
const ACTIVE_SOURCE: u8 = 0x82;
const REQUEST_ACTIVE_SOURCE: u8 = 0x85;
const SET_STREAM_PATH: u8 = 0x86;
const MENU_REQUEST: u8 = 0x8D;
const MENU_STATUS: u8 = 0x8E;
const GIVE_DEVICE_POWER_STATUS: u8 = 0x8F;
const REPORT_POWER_STATUS: u8 = 0x90;
const INACTIVE_SOURCE: u8 = 0x9D;
// H73: hlasitosť – Remote Control Pass Through a System Audio Control (HDMI 1.4b, dodatok CEC)
const FEATURE_ABORT: u8 = 0x00;
const SET_SYSTEM_AUDIO_MODE: u8 = 0x72;
const GIVE_SYSTEM_AUDIO_MODE_STATUS: u8 = 0x7D;
const SYSTEM_AUDIO_MODE_STATUS: u8 = 0x7E;

pub(crate) const TV: u8 = 0;
/// H73: logická adresa „Audio System“ (AV prijímač, soundbar) – HDMI 1.4b CEC, tabuľka 5; aj typ zariadenia 5
/// v `<Report Physical Address>`.
pub(crate) const AUDIO_SYSTEM: u8 = 5;
const VSETKYM: u8 = 0xF;

/// Čo KLÍČ s televízorom robí (SKLENIK.TXT `cec=`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rezim {
    /// Zapína aj uspáva televízor (predvolené).
    Vsetko,
    /// Len zapína televízor; uspávať ho nebude.
    LenZapni,
    /// CEC sa nepoužíva.
    Nic,
}

impl Rezim {
    pub fn z_nastavenia(v: Option<&str>) -> Rezim {
        match v {
            Some("nie") => Rezim::Nic,
            Some("zapni") => Rezim::LenZapni,
            _ => Rezim::Vsetko,
        }
    }
}

/// Čo televízor (alebo iné zariadenie na HDMI) oznámil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Udalost {
    /// Tlačidlo ovládača televízora (kód CEC UI command).
    Tlacidlo(u8),
    /// H35: to isté tlačidlo podržané – televízor opakuje `<User Control Pressed>` bez `<User Control Released>`
    /// medzi nimi (do [`MEDZERA_DRZANIA_NS`] od predošlého).
    Opakovanie(u8),
    /// **H497:** druhé stlačenie toho istého tlačidla bez Released, o ktorom sa až teraz vie, že nie je držanie
    /// (`ovladanie::cec`) – hybrid ho už dostal ako [`Udalost::Opakovanie`], Domov a film ešte nie.
    DruheStlacenie(u8),
    /// Televízor ide spať.
    TvSpi,
    /// Televízor chce ukazovať krabičku (zvolil jej vstup).
    ChceMa,
    /// Aktívny je iný zdroj (pozerá sa iný vstup).
    InyZdroj,
    /// **H382:** televízor sa pýta, kto je aktívny zdroj (`<Request Active Source>` 0x85 od TV) a krabička mu
    /// neodpovedá (má vypnutý obraz alebo televízor ju neukazuje) – televízor sa práve zapol. Z pohotovosti krabičku
    /// prebudí len vtedy, keď televízor pred ňou ukazoval krabičku (`vypnutie::Vypnutie::prebud`).
    TvSaPyta,
}

/// **H382:** udalosť CEC, ktorá krabičku prebudí z pohotovosti (`vypnutie::Prebudenie`): tlačidlo ovládača TV
/// (`<User Control Pressed>` 0x44 – aj Power 0x40, Power Toggle 0x6B, Power On 0x6D), výber vstupu krabičky
/// (`<Set Stream Path>` 0x86, `<Routing Change>` 0x80, `<Routing Information>` 0x81 s našou fyzickou adresou) a
/// zapnutý televízor, ktorý sa pýta na aktívny zdroj (`<Request Active Source>` 0x85). Opakovanie podržaného
/// tlačidla, spiaci televízor ani iný zdroj nie.
pub fn prebudenie(u: &Udalost) -> Option<crate::vypnutie::Prebudenie> {
    use crate::vypnutie::Prebudenie as P;
    match u {
        Udalost::Tlacidlo(_) => Some(P::TlacidloTv),
        Udalost::ChceMa => Some(P::VstupTv),
        Udalost::TvSaPyta => Some(P::TvZapnuty),
        Udalost::Opakovanie(_) | Udalost::DruheStlacenie(_) | Udalost::TvSpi | Udalost::InyZdroj => None,
    }
}

fn adresa(pa: u16) -> [u8; 2] {
    pa.to_be_bytes()
}

fn pa_z(b: &[u8]) -> Option<u16> {
    (b.len() >= 2).then(|| u16::from_be_bytes([b[0], b[1]]))
}

/// R203: „zapni sa“ televízoru **bez vlastnej adresy** (od neregistrovaného zariadenia 15). Televízor v
/// pohotovosti často stiahne HPD – jadro potom krabičke zruší adresu a bežnú správu poslať nedovolí; túto
/// jedinú (Image View On od 15 pre televízor) dovolí práve na zobudenie takého televízora.
pub fn zapni_tv_bez_adresy() -> Vec<u8> {
    vec![0xF << 4 | TV, IMAGE_VIEW_ON]
}

/// Správa „zapni sa“ televízoru.
pub fn zapni_tv(ja: u8) -> Vec<u8> {
    vec![ja << 4 | TV, IMAGE_VIEW_ON]
}

/// Správa všetkým „ukazuje sa môj vstup“.
pub fn aktivny_zdroj(ja: u8, pa: u16) -> Vec<u8> {
    let a = adresa(pa);
    vec![ja << 4 | VSETKYM, ACTIVE_SOURCE, a[0], a[1]]
}

/// Správa televízoru „choď spať“.
pub fn uspi_tv(ja: u8) -> Vec<u8> {
    vec![ja << 4 | TV, STANDBY]
}

/// Správa televízoru „môj vstup už nič neukazuje“ (keď ho krabička neuspáva).
pub fn neaktivny_zdroj(ja: u8, pa: u16) -> Vec<u8> {
    let a = adresa(pa);
    vec![ja << 4 | TV, INACTIVE_SOURCE, a[0], a[1]]
}

/// H73: `<User Control Pressed>` [UI command] pre `komu` (televízor 0 alebo Audio System 5) – Volume Up 0x41,
/// Volume Down 0x42, Mute 0x43 (HDMI 1.4b CEC, tabuľka 27).
pub fn stlac_tlacidlo(ja: u8, komu: u8, kod: u8) -> Vec<u8> {
    vec![ja << 4 | komu, USER_CONTROL_PRESSED, kod]
}

/// H73: `<User Control Released>` pre `komu` – hneď po stlačení: jeden krok hlasitosti, nič neostane „držané“.
pub fn pust_tlacidlo(ja: u8, komu: u8) -> Vec<u8> {
    vec![ja << 4 | komu, USER_CONTROL_RELEASED]
}

/// H73: `<Give System Audio Mode Status>` pre Audio System (5) – ide zvuk cez AV prijímač? Odpoveď
/// `<System Audio Mode Status>` [0x7E]; keď prijímač nie je, správu nikto nepotvrdí (NACK).
pub fn otazka_zvuku(ja: u8) -> Vec<u8> {
    vec![ja << 4 | AUDIO_SYSTEM, GIVE_SYSTEM_AUDIO_MODE_STATUS]
}

/// H73: čo krabička vie o zvuku na zbernici CEC – podľa toho ide hlasitosť AV prijímaču, televízoru alebo do
/// softvéru (`crate::hlasitost::cesta`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ZvukCec {
    /// Audio System (5): `Some(true)` = ozval sa, `Some(false)` = otázku nepotvrdil (nie je), `None` = nevie sa
    pub av_pritomny: Option<bool>,
    /// System Audio Mode (zvuk hrá AV prijímač) – posledné `<Set System Audio Mode>` alebo
    /// `<System Audio Mode Status>` od Audio Systému
    pub av_rezim: Option<bool>,
    /// hlasitosť odmietol (`<Feature Abort>` na `<User Control Pressed>` alebo NACK) televízor, AV prijímač
    pub odmietol_tv: bool,
    pub odmietol_av: bool,
    /// otázka [`otazka_zvuku`] už odišla (raz, kým sa nezmení fyzická adresa)
    pub opytane: bool,
}

/// H73: potvrdenie kroku hlasitosti na zbernici.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AckHlasitosti {
    /// cieľ `<User Control Pressed>` potvrdil (ACK)
    Ano,
    /// cieľ nepotvrdil (NACK – na zbernici nie je)
    Nie,
    /// potvrdil, ale odpovedal `<Feature Abort>` [0x44] (hlasitosť nevie alebo nechce)
    Odmietol,
}

/// H73: prijatá správa o zvuku (pre krabičku alebo všetkým) → stav `z`. Vráti `(od koho, Odmietol)`, keď
/// televízor alebo AV prijímač odmietol `<User Control Pressed>` (`<Feature Abort>` [0x44]).
pub fn zvuk_zo_spravy(z: &mut ZvukCec, sprava: &[u8], ja: u8) -> Option<(u8, AckHlasitosti)> {
    if sprava.len() < 2 {
        return None;
    }
    let od = sprava[0] >> 4;
    let komu = sprava[0] & 0xF;
    if od == ja || (komu != ja && komu != VSETKYM) {
        return None;
    }
    // ktorákoľvek správa od Audio Systému (aj `<Report Physical Address>` všetkým po jeho zapnutí) – prijímač je
    if od == AUDIO_SYSTEM {
        z.av_pritomny = Some(true);
    }
    let data = &sprava[2..];
    match (sprava[1], data.first().copied()) {
        (FEATURE_ABORT, Some(USER_CONTROL_PRESSED)) if komu == ja => {
            match od {
                TV => z.odmietol_tv = true,
                AUDIO_SYSTEM => z.odmietol_av = true,
                _ => return None,
            }
            Some((od, AckHlasitosti::Odmietol))
        }
        // prijímač otázke nerozumie – zvuk ide z televízora
        (FEATURE_ABORT, Some(GIVE_SYSTEM_AUDIO_MODE_STATUS)) if od == AUDIO_SYSTEM && komu == ja => {
            z.av_rezim = Some(false);
            None
        }
        (SET_SYSTEM_AUDIO_MODE | SYSTEM_AUDIO_MODE_STATUS, Some(s)) if od == AUDIO_SYSTEM => {
            z.av_rezim = Some(s == 1);
            None
        }
        _ => None,
    }
}

/// H73: výsledok nášho odoslania so stavom jadra `tx_status` (`linux/cec.h`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OdoslanieZvuku {
    /// nič o zvuku
    Nic,
    /// otázku [`otazka_zvuku`] nikto nepotvrdil – AV prijímač nie je (odpoveď, nie chyba)
    AvNieJe,
    /// výsledok `<User Control Pressed>` pre televízor (0) alebo AV prijímač (5): ACK, alebo NACK – cieľ na
    /// zbernici nie je, hlasitosť pôjde inou cestou
    Hlasitost(u8, AckHlasitosti),
}

const TX_STATUS_NACK: u8 = 1 << 2;

/// H73: výsledok odoslania (správa, ako ju jadro vrátilo, a `tx_status`) → stav `z`. ACK hlasitosti, alebo NACK –
/// cieľ správu nepotvrdil (prehratý boj o zbernicu či chybu jadro opakuje samo).
pub fn zvuk_z_odoslania(z: &mut ZvukCec, sprava: &[u8], tx_status: u8) -> OdoslanieZvuku {
    if sprava.len() < 2 {
        return OdoslanieZvuku::Nic;
    }
    if tx_status & TX_STATUS_OK != 0 {
        return match (sprava[1], sprava[0] & 0xF) {
            (USER_CONTROL_PRESSED, k @ (TV | AUDIO_SYSTEM)) => {
                OdoslanieZvuku::Hlasitost(k, AckHlasitosti::Ano)
            }
            _ => OdoslanieZvuku::Nic,
        };
    }
    if tx_status & TX_STATUS_NACK == 0 {
        return OdoslanieZvuku::Nic;
    }
    match (sprava[1], sprava[0] & 0xF) {
        (GIVE_SYSTEM_AUDIO_MODE_STATUS, AUDIO_SYSTEM) => {
            z.av_pritomny = Some(false);
            z.av_rezim = Some(false);
            OdoslanieZvuku::AvNieJe
        }
        (USER_CONTROL_PRESSED, TV) => {
            z.odmietol_tv = true;
            OdoslanieZvuku::Hlasitost(TV, AckHlasitosti::Nie)
        }
        (USER_CONTROL_PRESSED, AUDIO_SYSTEM) => {
            z.odmietol_av = true;
            OdoslanieZvuku::Hlasitost(AUDIO_SYSTEM, AckHlasitosti::Nie)
        }
        _ => OdoslanieZvuku::Nic,
    }
}

/// Spracuje prijatú správu: vráti udalosť a prípadnú odpoveď. `obraz` = krabička má zapnutý obraz,
/// `aktivny` = televízor práve ukazuje krabičku.
pub fn spracuj(
    sprava: &[u8],
    ja: u8,
    pa: u16,
    obraz: bool,
    aktivny: bool,
) -> (Option<Udalost>, Option<Vec<u8>>) {
    if sprava.len() < 2 {
        return (None, None);
    }
    let od = sprava[0] >> 4;
    let komu = sprava[0] & 0xF;
    if od == ja || (komu != ja && komu != VSETKYM) {
        return (None, None);
    }
    let data = &sprava[2..];
    match sprava[1] {
        USER_CONTROL_PRESSED if !data.is_empty() => (Some(Udalost::Tlacidlo(data[0])), None),
        STANDBY if od == TV => (Some(Udalost::TvSpi), None),
        ACTIVE_SOURCE => match pa_z(data) {
            Some(p) if p != pa => (Some(Udalost::InyZdroj), None),
            _ => (None, None),
        },
        ROUTING_CHANGE => match pa_z(data.get(2..).unwrap_or(&[])) {
            Some(p) if p == pa => (Some(Udalost::ChceMa), Some(aktivny_zdroj(ja, pa))),
            Some(_) => (Some(Udalost::InyZdroj), None),
            None => (None, None),
        },
        // H382: `<Routing Information>` [fyzická adresa] – prepínač ukazuje cestu k aktívnemu zdroju; naša adresa =
        // televízor ukazuje krabičku (ako `<Routing Change>` na nás); cudzia sa nechá (prepínač len hlási cestu)
        ROUTING_INFORMATION => match pa_z(data) {
            Some(p) if p == pa => (Some(Udalost::ChceMa), Some(aktivny_zdroj(ja, pa))),
            _ => (None, None),
        },
        SET_STREAM_PATH => match pa_z(data) {
            Some(p) if p == pa => (Some(Udalost::ChceMa), Some(aktivny_zdroj(ja, pa))),
            Some(_) => (Some(Udalost::InyZdroj), None),
            None => (None, None),
        },
        REQUEST_ACTIVE_SOURCE if aktivny && obraz => (None, Some(aktivny_zdroj(ja, pa))),
        // H382: televízor (len on) sa pýta a krabička nie je aktívny zdroj – neodpovedá (CEC: odpovedá len aktívny
        // zdroj), ale hlavná slučka sa dozvie, že sa televízor zapol (prebudenie z pohotovosti)
        REQUEST_ACTIVE_SOURCE if od == TV => (Some(Udalost::TvSaPyta), None),
        GIVE_DEVICE_POWER_STATUS if komu == ja => {
            // 0 = zapnutý, 1 = pohotovosť (obraz vypnutý)
            (None, Some(vec![ja << 4 | od, REPORT_POWER_STATUS, if obraz { 0 } else { 1 }]))
        }
        MENU_REQUEST if komu == ja => (None, Some(vec![ja << 4 | od, MENU_STATUS, 0])),
        _ => (None, None),
    }
}

/// H35: `<User Control Released>` pre krabičku (alebo všetkým) – tlačidlo ovládača TV pustené.
fn pustene(sprava: &[u8], ja: u8) -> bool {
    sprava.len() >= 2
        && sprava[1] == USER_CONTROL_RELEASED
        && sprava[0] >> 4 != ja
        && (sprava[0] & 0xF == ja || sprava[0] & 0xF == VSETKYM)
}

/// H35: najdlhšia medzera opakovaného `<User Control Pressed>` pri podržaní tlačidla. HDMI 1.4b CEC: televízor
/// pri držaní opakuje správu každých 200–500 ms; R425 v hybride počíta s medzerami do 0,8 s.
const MEDZERA_DRZANIA_NS: u64 = 800_000_000;

/// H35: rozlíšenie nového stlačenia od opakovania pri podržaní (CEC nemá príznak opakovania).
#[derive(Debug, Default)]
pub(crate) struct DrzanieCec {
    /// podržané tlačidlo a čas jeho posledného `<User Control Pressed>` (monotónne ns)
    drzane: Option<(u8, u64)>,
    /// H135: čas prvého `<User Control Pressed>` reťaze opakovaní a počet opakovaní v nej
    retaz: Option<(u64, u32)>,
    /// H135: posledné opakovanie – (od predošlého Pressed, od prvého Pressed reťaze) v ns a jeho poradie (1 = prvé)
    posledne: Option<(u64, u64, u32)>,
}

impl DrzanieCec {
    /// `<User Control Pressed>` s tlačidlom `kod` v čase `ns`: `true` = opakovanie podržaného (to isté tlačidlo bez
    /// `<User Control Released>` medzi nimi, do 0,8 s od predošlého).
    pub(crate) fn stlacene(&mut self, kod: u8, ns: u64) -> bool {
        let predosle = self.drzane.filter(|&(k, t)| k == kod && ns.saturating_sub(t) <= MEDZERA_DRZANIA_NS);
        self.drzane = Some((kod, ns));
        match predosle {
            Some((_, t)) => {
                let (od, n) = self.retaz.unwrap_or((t, 0));
                self.retaz = Some((od, n + 1));
                self.posledne = Some((ns.saturating_sub(t), ns.saturating_sub(od), n + 1));
                true
            }
            None => {
                self.retaz = Some((ns, 0));
                self.posledne = None;
                false
            }
        }
    }

    /// `<User Control Released>` – ďalšie stlačenie je nové.
    pub(crate) fn pustene(&mut self) {
        self.drzane = None;
        self.retaz = None;
        self.posledne = None;
    }

    /// **H135 (H131 d8 – len meranie):** riadok denníka k opakovaniu číslice (0x20–0x29) bez `<User Control
    /// Released>`: časy od predošlého a od prvého Pressed a poradie – podklad, či ide o podržanie (televízor opakuje
    /// po 200–500 ms, reťaz pokračuje) alebo o dvojité stlačenie („11“ – jedno opakovanie). Číslica ide ďalej ako
    /// nové stlačenie (H126) bez zmeny; len prvé 4 opakovania reťaze (podržanie nezahltí denník).
    pub(crate) fn riadok_opakovania_cislice(&self, kod: u8) -> Option<String> {
        let (od_predosleho, od_prveho, n) = self.posledne?;
        ((0x20..=0x29).contains(&kod) && n <= 4).then(|| {
            format!(
                "CEC_CISLICA opakovanie cislica={} od_predosleho_ms={} od_prveho_ms={} poradie={n} (bez Released – \
                 ide ako nové stlačenie)",
                kod - 0x20,
                od_predosleho / 1_000_000,
                od_prveho / 1_000_000
            )
        })
    }
}

// ------------------------------------------------------------------- rozhranie jadra (linux/cec.h)

#[repr(C)]
#[derive(Clone, Copy)]
struct Sprava {
    tx_ts: u64,
    rx_ts: u64,
    len: u32,
    timeout: u32,
    sequence: u32,
    flags: u32,
    msg: [u8; 16],
    reply: u8,
    rx_status: u8,
    tx_status: u8,
    tx_arb_lost_cnt: u8,
    tx_nack_cnt: u8,
    tx_low_drive_cnt: u8,
    tx_error_cnt: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct LogickeAdresy {
    log_addr: [u8; 4],
    log_addr_mask: u16,
    cec_version: u8,
    num_log_addrs: u8,
    vendor_id: u32,
    flags: u32,
    osd_name: [u8; 15],
    primary_device_type: [u8; 4],
    log_addr_type: [u8; 4],
    all_device_types: [u8; 4],
    features: [[u8; 12]; 4],
}

const _: () = assert!(size_of::<Sprava>() == 56);
const _: () = assert!(size_of::<LogickeAdresy>() == 92);

const fn io(smer: u32, nr: u32, velkost: usize) -> std::ffi::c_ulong {
    ((smer << 30) | ((velkost as u32) << 16) | ((b'a' as u32) << 8) | nr) as std::ffi::c_ulong
}
const CITAJ: u32 = 2;
const PIS: u32 = 1;
const CITAJ_PIS: u32 = 3;
const G_PHYS_ADDR: std::ffi::c_ulong = io(CITAJ, 1, 2);
const G_LOG_ADDRS: std::ffi::c_ulong = io(CITAJ, 3, size_of::<LogickeAdresy>());
const S_LOG_ADDRS: std::ffi::c_ulong = io(CITAJ_PIS, 4, size_of::<LogickeAdresy>());
const TRANSMIT: std::ffi::c_ulong = io(CITAJ_PIS, 5, size_of::<Sprava>());
const RECEIVE: std::ffi::c_ulong = io(CITAJ_PIS, 6, size_of::<Sprava>());
const S_MODE: std::ffi::c_ulong = io(PIS, 9, 4);

const MODE_INITIATOR: u32 = 1;
const MODE_FOLLOWER: u32 = 1 << 4;
const LOG_ADDR_INVALID: u8 = 0xff;
/// Neregistrované zariadenie (žiadna voľná adresa prehrávača).
const LOG_ADDR_UNREGISTERED: u8 = 15;
const PHYS_ADDR_INVALID: u16 = 0xffff;
const RX_STATUS_OK: u8 = 1;
const TX_STATUS_OK: u8 = 1;

/// Adaptéry CEC, ktoré KLÍČ skúša. RPi 4, 400 a 5 majú dva výstupy HDMI → `cec0` (HDMI-A-1) a `cec1` (HDMI-A-2).
const ADAPTERY: [&str; 4] = ["/dev/cec0", "/dev/cec1", "/dev/cec2", "/dev/cec3"];

/// Otvorí adaptér bez blokovania (O_NONBLOCK).
fn otvor_adapter(cesta: &str) -> io::Result<fs::File> {
    fs::OpenOptions::new().read(true).write(true).custom_flags(0o4000).open(cesta)
}

/// Fyzická adresa adaptéra z EDID pripojeného televízora (jadro ju nastaví pri pripojení) – `None`, keď
/// televízor nie je pripojený (alebo spí bez HPD, R203).
fn fyzicka_adresa(subor: &fs::File) -> Option<u16> {
    let mut pa: u16 = PHYS_ADDR_INVALID;
    sys::ioctl_raz(subor.as_raw_fd(), G_PHYS_ADDR, &mut pa).ok()?;
    (pa != PHYS_ADDR_INVALID).then_some(pa)
}

/// Výber adaptéra (čistá funkcia): pre každý adaptér `None` = neexistuje, `Some(platna_adresa)`. Prvý s platnou
/// fyzickou adresou (televízor pripojený), inak prvý existujúci. [H] Keby mal platnú adresu aj dummy plug s blokom
/// HDMI v EDID, vyhrá nižšie číslo – riešiť, až keď sa to stane.
pub(crate) fn vyber_adapter(adaptery: &[Option<bool>]) -> Option<usize> {
    adaptery.iter().position(|a| *a == Some(true)).or_else(|| adaptery.iter().position(|a| a.is_some()))
}

/// Adaptér CEC jadra.
pub struct Cec {
    subor: fs::File,
    /// index v [`ADAPTERY`]
    adapter: usize,
    pub rezim: Rezim,
    /// Televízor práve ukazuje krabičku.
    pub aktivny: bool,
    /// Obraz sa zapol skôr, než jadro získalo adresu – televízor sa zapne hneď, ako ju bude mať.
    zapnutie_caka: bool,
    /// R203: zobúdzanie televízora bez adresy – kedy naposledy a koľkokrát pri tomto prebudení.
    bez_adresy_naposledy: Option<std::time::Instant>,
    bez_adresy_pokusov: u8,
    pub zobudeni_bez_adresy: u32,
    /// Počty pre záznam.
    pub zapnuti_tv: u32,
    pub uspati_tv: u32,
    pub tlacidiel: u32,
    pub tv_spal: u32,
    pub odoslanych_ok: u32,
    pub odoslanych_chyba: u32,
    /// R220: posledné nové prihlásenie a ich počet.
    preprihlasenie: Option<std::time::Instant>,
    pub preprihlaseni: u32,
    /// H27: najdlhšie čakanie tlačidla v jadre (čas prijatia správy → prečítanie) od posledného [`Cec::vezmi_cakanie`].
    cakanie_ms: Option<u64>,
    /// H35: podržané tlačidlo ovládača TV (opakovanie vs. nové stlačenie)
    drzanie: DrzanieCec,
    /// H497: druhé OK, Späť … bez Released – držanie alebo nové stlačenie?
    druhe: crate::ovladanie::cec::DruheStlacenie,
    /// H497: časy stlačení (monotónne ms) k udalostiam `Tlacidlo`, `Opakovanie` a `DruheStlacenie` v ich poradí
    casy: std::collections::VecDeque<u64>,
    /// H135: riadky denníka k opakovaniam číslic ([`DrzanieCec::riadok_opakovania_cislice`])
    opakovania_cislic: Vec<String>,
    /// H73: zvuk na zbernici (AV prijímač, odmietnutie hlasitosti) a fyzická adresa, pre ktorú platí
    zvuk: ZvukCec,
    zvuk_pa: Option<u16>,
    /// H73: výsledok posledného kroku hlasitosti od [`Cec::vezmi_vysledok_hlasitosti`] (NACK, odmietnutie má
    /// prednosť pred ACK)
    vysledok_hlasitosti: Option<(u8, AckHlasitosti)>,
}

impl Cec {
    /// Otvorí adaptér, na ktorom je televízor (inak prvý existujúci – `/dev/cec0`), prihlási krabičku ako
    /// prehrávač „SKLENIK“ (adresu si jadro vybojuje samo, keď je pripojený televízor) a zapne príjem správ.
    pub fn otvor(rezim: Rezim) -> io::Result<Cec> {
        if rezim == Rezim::Nic {
            return Err(io::Error::other("vypnuté v SKLENIK.TXT (cec=nie)"));
        }
        let mut otvorene: Vec<Option<fs::File>> = Vec::new();
        let mut prva_chyba = None;
        for c in ADAPTERY {
            match otvor_adapter(c) {
                Ok(f) => otvorene.push(Some(f)),
                Err(e) => {
                    prva_chyba.get_or_insert(e);
                    otvorene.push(None);
                }
            }
        }
        let stav: Vec<Option<bool>> =
            otvorene.iter().map(|f| f.as_ref().map(|f| fyzicka_adresa(f).is_some())).collect();
        let Some(adapter) = vyber_adapter(&stav) else {
            return Err(prva_chyba.unwrap_or_else(|| io::Error::from(io::ErrorKind::NotFound)));
        };
        let subor = otvorene.swap_remove(adapter).expect("vybraný adaptér je otvorený");
        let fd = subor.as_raw_fd();
        let mut mode = MODE_INITIATOR | MODE_FOLLOWER;
        sys::ioctl_raz(fd, S_MODE, &mut mode)?;
        prihlas(fd)?;
        Ok(Cec {
            subor,
            adapter,
            rezim,
            aktivny: false,
            zapnutie_caka: false,
            bez_adresy_naposledy: None,
            bez_adresy_pokusov: 0,
            zobudeni_bez_adresy: 0,
            zapnuti_tv: 0,
            uspati_tv: 0,
            tlacidiel: 0,
            cakanie_ms: None,
            drzanie: DrzanieCec::default(),
            druhe: Default::default(),
            casy: Default::default(),
            opakovania_cislic: Vec::new(),
            tv_spal: 0,
            odoslanych_ok: 0,
            odoslanych_chyba: 0,
            preprihlasenie: None,
            preprihlaseni: 0,
            zvuk: ZvukCec::default(),
            zvuk_pa: None,
            vysledok_hlasitosti: None,
        })
    }

    /// R220: krabička ostala neregistrovaná (logická adresa 15 – Odroid C4 24. 11. po uspatí televízora: pri
    /// boji o adresu bola zbernica v zvláštnom stave a jadro to už neskúsi znova). Kým je televízor pripojený,
    /// odhlási sa a prihlási znova – najviac raz za minútu.
    fn oprav_adresu(&mut self, adresy: Option<(u8, u16)>) {
        if adresy.map(|(la, _)| la) != Some(LOG_ADDR_UNREGISTERED)
            || self.preprihlasenie.is_some_and(|t| t.elapsed().as_secs() < 60)
        {
            return;
        }
        self.preprihlasenie = Some(std::time::Instant::now());
        let fd = self.subor.as_raw_fd();
        let mut prazdne = prazdne_adresy();
        if sys::ioctl_raz(fd, S_LOG_ADDRS, &mut prazdne).is_ok() && prihlas(fd).is_ok() {
            self.preprihlaseni += 1;
        }
    }
}

/// Prázdne logické adresy (odhlásenie).
fn prazdne_adresy() -> LogickeAdresy {
    LogickeAdresy {
        log_addr: [LOG_ADDR_INVALID; 4],
        log_addr_mask: 0,
        cec_version: 0,
        num_log_addrs: 0,
        vendor_id: 0,
        flags: 0,
        osd_name: [0; 15],
        primary_device_type: [0; 4],
        log_addr_type: [0; 4],
        all_device_types: [0; 4],
        features: [[0; 12]; 4],
    }
}

/// Prihlási krabičku ako prehrávač „SKLENIK“ – adresu si jadro vybojuje samo, keď je pripojený televízor.
fn prihlas(fd: i32) -> io::Result<()> {
    {
        let mut meno = [0u8; 15];
        meno[..7].copy_from_slice(b"SKLENIK");
        let mut la = LogickeAdresy {
            log_addr: [LOG_ADDR_INVALID; 4],
            log_addr_mask: 0,
            cec_version: 5, // CEC 1.4 – rozumejú mu všetky televízory
            num_log_addrs: 1,
            vendor_id: 0xffff_ffff,
            flags: 1, // ak nie je voľná adresa prehrávača, ostane neregistrovaný
            osd_name: meno,
            primary_device_type: [4, 0, 0, 0], // prehrávač
            log_addr_type: [3, 0, 0, 0],       // prehrávač
            all_device_types: [0x10, 0, 0, 0],
            features: [[0; 12]; 4],
        };
        // EBUSY = adresy už nastavené (napr. po reštarte KLÍČA) – v poriadku
        match sys::ioctl_raz(fd, S_LOG_ADDRS, &mut la) {
            Ok(()) => Ok(()),
            Err(e) if e.raw_os_error() == Some(16) => Ok(()),
            Err(e) => Err(e),
        }
    }
}

impl Cec {
    pub fn fd(&self) -> i32 {
        self.subor.as_raw_fd()
    }

    /// Cesta otvoreného adaptéra (`/dev/cecN`).
    pub fn cesta(&self) -> &'static str {
        ADAPTERY[self.adapter]
    }

    /// R181 (4. 12. 2026): televízor na inom výstupe HDMI, ako je otvorený adaptér. 05 RPi 400 mala 3. 12. TV na
    /// HDMI-A-2 (`cec1`), KLÍČ otvoril `cec0` – ovládač TV nereagoval („televízor nepripojený alebo bez CEC“).
    /// Keď vlastný adaptér nemá fyzickú adresu a iný ju má, prihlási sa na ňom a starý odhlási. Vráti riadok do
    /// denníka. Volá sa najviac raz za 30 s (pár volaní jadra).
    pub fn prepni_na_pripojeny(&mut self) -> Option<String> {
        if fyzicka_adresa(&self.subor).is_some() {
            return None;
        }
        for (i, c) in ADAPTERY.iter().enumerate() {
            if i == self.adapter {
                continue;
            }
            let Ok(f) = otvor_adapter(c) else { continue };
            if fyzicka_adresa(&f).is_none() {
                continue;
            }
            let fd = f.as_raw_fd();
            let mut mode = MODE_INITIATOR | MODE_FOLLOWER;
            if sys::ioctl_raz(fd, S_MODE, &mut mode).is_err() || prihlas(fd).is_err() {
                continue;
            }
            let mut prazdne = prazdne_adresy();
            let _ = sys::ioctl_raz(self.subor.as_raw_fd(), S_LOG_ADDRS, &mut prazdne);
            self.subor = f;
            let od = std::mem::replace(&mut self.adapter, i);
            self.aktivny = false;
            self.zapnutie_caka = false;
            self.bez_adresy_naposledy = None;
            self.bez_adresy_pokusov = 0;
            // H73: iný výstup – zvuk na zbernici sa zistí znova
            self.zvuk_pre(None);
            return Some(format!(
                "CEC: televízor je na {} (nie na {}) – krabička prepla adaptér (R181)",
                ADAPTERY[i], ADAPTERY[od]
            ));
        }
        None
    }

    /// Logická adresa (ak ju už jadro získalo) a fyzická adresa (z EDID televízora).
    pub fn adresy(&self) -> Option<(u8, u16)> {
        let fd = self.subor.as_raw_fd();
        let mut pa: u16 = PHYS_ADDR_INVALID;
        sys::ioctl_raz(fd, G_PHYS_ADDR, &mut pa).ok()?;
        let mut la = LogickeAdresy {
            log_addr: [LOG_ADDR_INVALID; 4],
            log_addr_mask: 0,
            cec_version: 0,
            num_log_addrs: 0,
            vendor_id: 0,
            flags: 0,
            osd_name: [0; 15],
            primary_device_type: [0; 4],
            log_addr_type: [0; 4],
            all_device_types: [0; 4],
            features: [[0; 12]; 4],
        };
        sys::ioctl_raz(fd, G_LOG_ADDRS, &mut la).ok()?;
        (pa != PHYS_ADDR_INVALID && la.num_log_addrs > 0 && la.log_addr[0] != LOG_ADDR_INVALID)
            .then_some((la.log_addr[0], pa))
    }

    fn posli(&mut self, sprava: &[u8]) -> bool {
        let mut s = prazdna();
        s.len = sprava.len().min(16) as u32;
        s.msg[..s.len as usize].copy_from_slice(&sprava[..s.len as usize]);
        // neblokujúce zariadenie: odoslanie sa zaradí, výsledok príde ako správa s tx_status
        let ok = sys::ioctl_raz(self.subor.as_raw_fd(), TRANSMIT, &mut s).is_ok();
        if !ok {
            self.odoslanych_chyba += 1;
        }
        ok
    }

    /// Krabička zobudila obraz: zapni televízor a prepni ho na krabičku.
    pub fn obraz_zapnuty(&mut self) {
        // H462: robot na meranie televízor nikdy neovláda (kým nestlačí človek)
        if robot_bez_cec() {
            return;
        }
        let Some((ja, pa)) = self.adresy() else {
            // R203: televízor spí a nemá HPD – zobudiť ho bez adresy, Active Source pošle, keď adresa príde
            if !self.zapnutie_caka {
                self.bez_adresy_pokusov = 0;
            }
            self.zapnutie_caka = true;
            self.zobud_bez_adresy();
            return;
        };
        self.zapnutie_caka = false;
        if self.posli(&zapni_tv(ja)) && self.posli(&aktivny_zdroj(ja, pa)) {
            self.zapnuti_tv += 1;
            self.aktivny = true;
            // H73: ide zvuk cez AV prijímač? – vopred, aby prvé + / − išlo hneď správnemu zariadeniu
            self.opytaj_zvuk(ja, pa);
        }
    }

    /// H73: iná fyzická adresa (televízor odpojený alebo v pohotovosti bez HPD, iný vstup, iný televízor) – zvuk
    /// na zbernici (AV prijímač, odmietnutie hlasitosti) sa zisťuje odznova.
    fn zvuk_pre(&mut self, pa: Option<u16>) {
        if pa != self.zvuk_pa {
            self.zvuk = ZvukCec::default();
            self.zvuk_pa = pa;
        }
    }

    /// H73: raz (kým sa nezmení fyzická adresa) otázka Audio Systému na System Audio Mode.
    fn opytaj_zvuk(&mut self, ja: u8, pa: u16) {
        self.zvuk_pre(Some(pa));
        if !self.zvuk.opytane {
            self.zvuk.opytane = true;
            self.posli(&otazka_zvuku(ja));
        }
    }

    /// H73: čo krabička vie o zvuku na zbernici (pre výber cesty hlasitosti).
    pub fn zvuk(&self) -> ZvukCec {
        self.zvuk
    }

    /// H73: jeden krok hlasitosti pre `komu` ([`TV`] alebo [`AUDIO_SYSTEM`]) – `<User Control Pressed>` s kódom
    /// a hneď `<User Control Released>` (HDMI 1.4b CEC, Remote Control Pass Through); `drzat` = podržané tlačidlo
    /// (opakovanie) – len `<User Control Pressed>`, pustenie [`Cec::pust_hlasitost`]. Zariadenie zmení hlasitosť
    /// a ukáže svoj ukazovateľ. `false` = krabička nemá adresu alebo jadro správu neprijalo.
    pub fn hlasitost(&mut self, komu: u8, kod: u8, drzat: bool) -> bool {
        let Some((ja, pa)) = self.adresy() else { return false };
        let ok =
            self.posli(&stlac_tlacidlo(ja, komu, kod)) && (drzat || self.posli(&pust_tlacidlo(ja, komu)));
        // otázka až po kroku – krok má prednosť na pomalej zbernici (≈ 130 ms za oba rámce)
        self.opytaj_zvuk(ja, pa);
        ok
    }

    /// H73: pustené podržané + alebo − – `<User Control Released>` pre `komu`.
    pub fn pust_hlasitost(&mut self, komu: u8) -> bool {
        let Some((ja, _)) = self.adresy() else { return false };
        self.posli(&pust_tlacidlo(ja, komu))
    }

    /// H73: výsledok krokov hlasitosti od posledného volania – (cieľ, ACK / NACK / Feature Abort).
    pub fn vezmi_vysledok_hlasitosti(&mut self) -> Option<(u8, AckHlasitosti)> {
        self.vysledok_hlasitosti.take()
    }

    /// H73: zapamätá výsledok kroku hlasitosti – NACK a odmietnutie majú prednosť pred ACK (do vyzdvihnutia).
    fn vysledok(&mut self, v: (u8, AckHlasitosti)) {
        if v.1 != AckHlasitosti::Ano || self.vysledok_hlasitosti.is_none_or(|(_, a)| a == AckHlasitosti::Ano)
        {
            self.vysledok_hlasitosti = Some(v);
        }
    }

    /// R203: Image View On od neregistrovaného zariadenia (najviac 5× za prebudenie, každé 3 s).
    fn zobud_bez_adresy(&mut self) {
        if self.bez_adresy_pokusov >= 5
            || self.bez_adresy_naposledy.is_some_and(|t| t.elapsed().as_secs() < 3)
        {
            return;
        }
        self.bez_adresy_pokusov += 1;
        self.bez_adresy_naposledy = Some(std::time::Instant::now());
        if self.posli(&zapni_tv_bez_adresy()) {
            self.zobudeni_bez_adresy += 1;
        }
    }

    /// R203: obraz je zapnutý, ale televízor sa ešte neozval (krabička nemá adresu) – treba pomôcť linke.
    pub fn caka_na_televizor(&self) -> bool {
        self.zapnutie_caka
    }

    /// Krabička vypla obraz: uspi televízor, ak ukazuje krabičku (inak len oznám, že vstup nič neukazuje).
    pub fn obraz_vypnuty(&mut self) {
        if robot_bez_cec() {
            return;
        }
        self.zapnutie_caka = false;
        let Some((ja, pa)) = self.adresy() else { return };
        if !self.aktivny {
            return;
        }
        if self.rezim == Rezim::Vsetko {
            if self.posli(&uspi_tv(ja)) {
                self.uspati_tv += 1;
            }
        } else {
            self.posli(&neaktivny_zdroj(ja, pa));
        }
        self.aktivny = false;
    }

    /// Uspi televízor hneď (koniec dlhého testu v noci) – aj keď práve neukazuje krabičku.
    pub fn uspi_tv_hned(&mut self) {
        if robot_bez_cec() {
            return;
        }
        if let Some((ja, _)) = self.adresy()
            && self.posli(&uspi_tv(ja))
        {
            self.uspati_tv += 1;
            self.aktivny = false;
        }
    }

    /// Prečíta všetky čakajúce správy, odpovie na otázky a vráti udalosti pre KLÍČ.
    pub fn prijmi(&mut self, obraz: bool) -> Vec<Udalost> {
        let mut udalosti = Vec::new();
        self.casy.clear();
        if let Some(x) = self.druhe.vyprsane(sys::monotonny_ns().max(0) as u64) {
            self.druhe_stlacenie(x, &mut udalosti);
        }
        self.oprav_adresu(self.adresy());
        let adresy = self.adresy();
        self.zvuk_pre(adresy.map(|(_, pa)| pa));
        if self.zapnutie_caka && obraz {
            if adresy.is_some() {
                self.obraz_zapnuty();
            } else {
                self.zobud_bez_adresy();
            }
        }
        for _ in 0..32 {
            let mut s = prazdna();
            if sys::ioctl_raz(self.subor.as_raw_fd(), RECEIVE, &mut s).is_err() {
                break;
            }
            let n = (s.len as usize).min(16);
            // výsledok nášho odoslania
            if s.tx_status != 0 {
                // H73: AV prijímač nie je (odpoveď na otázku, nie chyba) / hlasitosť cieľ nepotvrdil
                match zvuk_z_odoslania(&mut self.zvuk, &s.msg[..n], s.tx_status) {
                    OdoslanieZvuku::AvNieJe => continue,
                    OdoslanieZvuku::Hlasitost(komu, ack) => self.vysledok((komu, ack)),
                    OdoslanieZvuku::Nic => {}
                }
                if s.tx_status & TX_STATUS_OK != 0 {
                    self.odoslanych_ok += 1;
                } else {
                    self.odoslanych_chyba += 1;
                }
                continue;
            }
            if s.rx_status & RX_STATUS_OK == 0 {
                continue;
            }
            let Some((ja, pa)) = adresy else { continue };
            // H73: System Audio Mode, AV prijímač, odmietnutá hlasitosť
            if let Some(v) = zvuk_zo_spravy(&mut self.zvuk, &s.msg[..n], ja) {
                self.vysledok(v);
            }
            if pustene(&s.msg[..n], ja) {
                self.drzanie.pustene();
                self.druhe.pustene();
                continue;
            }
            let (mut u, odpoved) = spracuj(&s.msg[..n], ja, pa, obraz, self.aktivny);
            match u {
                Some(Udalost::Tlacidlo(k)) => {
                    self.tlacidiel += 1;
                    // rx_ts je CLOCK_MONOTONIC v ns (linux/cec.h)
                    let teraz_ns = sys::monotonny_ns().max(0) as u64;
                    let ms = teraz_ns.saturating_sub(s.rx_ts) / 1_000_000;
                    if s.rx_ts > 0 && ms <= 60_000 {
                        self.cakanie_ms = Some(self.cakanie_ms.map_or(ms, |c| c.max(ms)));
                    }
                    // H35: televízor pri podržaní opakuje Pressed – volajúci pošle ďalej len navigačné tlačidlá
                    let cas_ns = if s.rx_ts > 0 { s.rx_ts } else { teraz_ns };
                    let opakovanie = self.drzanie.stlacene(k, cas_ns);
                    if let Some(x) = self.druhe.stlacene(k, cas_ns, opakovanie) {
                        self.druhe_stlacenie(x, &mut udalosti);
                    }
                    self.casy.push_back(cas_ns / 1_000_000);
                    if opakovanie {
                        u = Some(Udalost::Opakovanie(k));
                        // H135 (H131 d8): časy opakovaní číslic do denníka (podklad pre podržanú číslicu)
                        if let Some(r) = self.drzanie.riadok_opakovania_cislice(k) {
                            self.opakovania_cislic.push(r);
                        }
                    }
                }
                Some(Udalost::Opakovanie(_) | Udalost::DruheStlacenie(_)) => {}
                Some(Udalost::TvSpi) => {
                    self.tv_spal += 1;
                    self.aktivny = false;
                }
                Some(Udalost::ChceMa) => self.aktivny = true,
                Some(Udalost::InyZdroj) => self.aktivny = false,
                Some(Udalost::TvSaPyta) | None => {}
            }
            if let Some(u) = u {
                udalosti.push(u);
            }
            if let Some(o) = odpoved {
                self.posli(&o);
            }
        }
        udalosti
    }

    /// H497: druhé stlačenie (kód, čas ns) medzi udalosti aj s časom.
    fn druhe_stlacenie(&mut self, (kod, ns): (u8, u64), udalosti: &mut Vec<Udalost>) {
        udalosti.push(Udalost::DruheStlacenie(kod));
        self.casy.push_back(ns / 1_000_000);
    }

    /// H497: čas (monotónne ms) ďalšieho stlačenia z posledného [`Self::prijmi`] – v poradí udalostí.
    pub fn cas_stlacenia(&mut self) -> u64 {
        self.casy.pop_front().unwrap_or_else(crate::ovladanie::teraz_ms)
    }

    /// H497: o koľko treba slučku prebudiť, aby rozhodla o druhom stlačení; `None` = nič nečaká.
    pub fn cakat_najviac(&self) -> Option<std::time::Duration> {
        let teraz = sys::monotonny_ns().max(0) as u64;
        self.druhe.termin_ns().map(|t| std::time::Duration::from_nanos(t.saturating_sub(teraz) + 1_000_000))
    }

    /// H497: počty pre riadok `OVLADANIE`.
    pub fn vezmi_pocty(&mut self) -> crate::ovladanie::cec::Pocty {
        self.druhe.vezmi_pocty()
    }

    /// H27: čakanie tlačidla ovládača TV v jadre od posledného volania (ms).
    pub fn vezmi_cakanie(&mut self) -> Option<u64> {
        self.cakanie_ms.take()
    }

    /// H135 (H131 d8): riadky `CEC_CISLICA` od posledného volania (časy opakovaní číslic).
    pub fn vezmi_opakovania_cislic(&mut self) -> Vec<String> {
        std::mem::take(&mut self.opakovania_cislic)
    }

    /// Riadok do záznamu.
    pub fn popis(&self) -> String {
        let adr = match self.adresy() {
            Some((la, pa)) => format!(
                "adresa {}.{}.{}.{} · logická {la}",
                pa >> 12,
                (pa >> 8) & 0xF,
                (pa >> 4) & 0xF,
                pa & 0xF
            ),
            None => format!("televízor nepripojený alebo bez CEC ({})", self.cesta()),
        };
        let adr = if self.preprihlaseni > 0 {
            format!("{adr} · nové prihlásenia po strate adresy (R220) {}×", self.preprihlaseni)
        } else {
            adr
        };
        format!(
            "{adr} · {} · televízor zapnutý {}×, uspatý {}×, sám zaspal {}×{} · tlačidlá ovládača TV {} · správy ok {}, chyby {}",
            match self.rezim {
                Rezim::Vsetko => "zapína aj uspáva TV",
                Rezim::LenZapni => "len zapína TV",
                Rezim::Nic => "vypnuté",
            },
            self.zapnuti_tv,
            self.uspati_tv,
            self.tv_spal,
            if self.zobudeni_bez_adresy > 0 {
                format!(" (z toho bez adresy {}×, R203)", self.zobudeni_bez_adresy)
            } else {
                String::new()
            },
            self.tlacidiel,
            self.odoslanych_ok,
            self.odoslanych_chyba
        )
    }
}

fn prazdna() -> Sprava {
    Sprava {
        tx_ts: 0,
        rx_ts: 0,
        len: 0,
        timeout: 0,
        sequence: 0,
        flags: 0,
        msg: [0; 16],
        reply: 0,
        rx_status: 0,
        tx_status: 0,
        tx_arb_lost_cnt: 0,
        tx_nack_cnt: 0,
        tx_low_drive_cnt: 0,
        tx_error_cnt: 0,
    }
}

/// **H300 (A, 17. 12. 2026) – čierny obraz Domova, kým televízor ukazuje iný vstup.** Televízor cez CEC oznámi, že
/// aktívny je iný zdroj ([`Udalost::InyZdroj`] – `<Active Source>`, `<Routing Change>` alebo `<Set Stream Path>`
/// s cudzou fyzickou adresou): Domov dostane `OBRAZ cierny` – rovina bez buffra alebo malý čierny buffer zväčšený
/// 5× (`Kms::stav_obrazu`, čítanie roviny ~0 namiesto 1920 × 1080 × 4 B 60× za sekundu), buffer Domova ostáva
/// nedotknutý. **Okamžitý návrat** (`OBRAZ zapnuty`, Domov presne ako bol): televízor zvolí krabičku
/// ([`Udalost::ChceMa`]), ktorýkoľvek kláves (ovládač TV, IR, klávesnica) alebo televízor zaspí. Keď televízor nič
/// nehlási, nič sa nemení. Stav obrazu KLÍČA (CEC, zhasínanie, šetrič) sa nemení – návrat televízor neprepína.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct InyVstup {
    aktivny: bool,
}

impl InyVstup {
    /// Udalosť CEC; `Some(true)` = začal čierny obraz, `Some(false)` = skončil (len pri zmene).
    pub fn udalost(&mut self, u: &Udalost) -> Option<bool> {
        let novy = match u {
            Udalost::InyZdroj => true,
            Udalost::ChceMa
            | Udalost::Tlacidlo(_)
            | Udalost::Opakovanie(_)
            | Udalost::DruheStlacenie(_)
            | Udalost::TvSpi => false,
            // H382: otázka televízora na aktívny zdroj nemení, čo ukazuje
            Udalost::TvSaPyta => return None,
        };
        (std::mem::replace(&mut self.aktivny, novy) != novy).then_some(novy)
    }

    /// **H382:** televízor podľa CEC ukazuje iný vstup (pohotovosť ho potom neuspí).
    pub fn aktivny(&self) -> bool {
        self.aktivny
    }

    /// Kláves (IR, klávesnica, myš) – `true`, ak sa tým čierny obraz skončil.
    pub fn klaves(&mut self) -> bool {
        std::mem::take(&mut self.aktivny)
    }

    /// Stav obrazu pre Domov a či je šetrič: pri inom vstupe a zapnutom obraze čierny (bez šetriča); film,
    /// čierny a vypnutý obraz ako doteraz.
    pub fn pre_domov(
        &self,
        stav: crate::chlad::StavObrazu,
        setric: bool,
        film: bool,
    ) -> (crate::chlad::StavObrazu, bool) {
        use crate::chlad::StavObrazu;
        if self.aktivny && !film && stav == StavObrazu::Zapnuty {
            (StavObrazu::Cierny, false)
        } else {
            (stav, setric)
        }
    }
}

/// **H462:** robot na meranie riadi krabičku (posledná činnosť je jeho, nie človeka) – žiadna správa CEC televízoru
/// (zapnutie, pohotovosť, aktívny zdroj).
fn robot_bez_cec() -> bool {
    #[cfg(target_pointer_width = "64")]
    return crate::robot_meranie::bez_cec_tv();
    #[cfg(not(target_pointer_width = "64"))]
    false
}

#[cfg(test)]
mod skusky_h300 {
    use super::*;
    use crate::chlad::StavObrazu::{Cierny, Vypnuty, Zapnuty};

    #[test]
    fn h300_cierny_pri_inom_vstupe_a_navrat() {
        let mut v = InyVstup::default();
        // TV nič nehlási – nič sa nemení
        assert_eq!(v.pre_domov(Zapnuty, false, false), (Zapnuty, false));
        assert!(!v.klaves());
        // iný vstup → čierny (aj namiesto šetriča); opakovaná správa nič nové
        assert_eq!(v.udalost(&Udalost::InyZdroj), Some(true));
        assert_eq!(v.udalost(&Udalost::InyZdroj), None);
        assert_eq!(v.pre_domov(Zapnuty, true, false), (Cierny, false));
        // film, čierny a vypnutý obraz ako doteraz
        assert_eq!(v.pre_domov(Zapnuty, false, true), (Zapnuty, false));
        assert_eq!(v.pre_domov(Vypnuty, false, false), (Vypnuty, false));
        assert_eq!(v.pre_domov(Cierny, true, false), (Cierny, true));
        // TV zvolí krabičku → hneď späť
        assert_eq!(v.udalost(&Udalost::ChceMa), Some(false));
        assert_eq!(v.pre_domov(Zapnuty, false, false), (Zapnuty, false));
        assert_eq!(v.udalost(&Udalost::ChceMa), None);
        // kláves ovládača TV, IR/klávesnica aj zaspatý TV
        for u in [Udalost::Tlacidlo(0x01), Udalost::Opakovanie(0x01), Udalost::TvSpi] {
            v.udalost(&Udalost::InyZdroj);
            assert_eq!(v.udalost(&u), Some(false), "{u:?}");
        }
        v.udalost(&Udalost::InyZdroj);
        assert!(v.klaves() && !v.klaves());
        // celý reťazec zo správ CEC: Active Source cudzej adresy a Set Stream Path našej
        let mut v = InyVstup::default();
        let (u, _) = spracuj(&[0x4F, 0x82, 0x20, 0x00], 3, 0x1000, true, true);
        assert_eq!(v.udalost(&u.unwrap()), Some(true));
        let (u, _) = spracuj(&[0x0F, 0x86, 0x10, 0x00], 3, 0x1000, true, false);
        assert_eq!(v.udalost(&u.unwrap()), Some(false));
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const JA: u8 = 4; // prehrávač 1
    const PA: u16 = 0x1000; // HDMI 1

    /// R181 (4. 12. 2026): adaptér s televízorom pred prvým existujúcim (05 RPi 400 – TV na HDMI-A-2 = cec1).
    #[test]
    fn vyber_adaptera_s_televizorom() {
        assert_eq!(vyber_adapter(&[Some(false), Some(true), None, None]), Some(1), "TV na cec1");
        assert_eq!(vyber_adapter(&[Some(true), Some(true), None, None]), Some(0), "obidva – nižšie číslo");
        assert_eq!(
            vyber_adapter(&[Some(false), Some(false), None, None]),
            Some(0),
            "bez TV – cec0 ako doteraz"
        );
        assert_eq!(vyber_adapter(&[None, Some(false), None, None]), Some(1), "len cec1 existuje");
        assert_eq!(vyber_adapter(&[None, None, None, None]), None);
    }

    #[test]
    fn spravy_pre_televizor() {
        assert_eq!(zapni_tv(JA), [0x40, 0x04]);
        // R203: od neregistrovaného (15) pre televízor (0) – jediná správa, ktorú jadro pošle bez adresy
        assert_eq!(zapni_tv_bez_adresy(), [0xF0, 0x04]);
        assert_eq!(aktivny_zdroj(JA, PA), [0x4F, 0x82, 0x10, 0x00]);
        assert_eq!(uspi_tv(JA), [0x40, 0x36]);
        assert_eq!(neaktivny_zdroj(JA, PA), [0x40, 0x9D, 0x10, 0x00]);
        assert_eq!(Rezim::z_nastavenia(None), Rezim::Vsetko);
        assert_eq!(Rezim::z_nastavenia(Some("zapni")), Rezim::LenZapni);
        assert_eq!(Rezim::z_nastavenia(Some("nie")), Rezim::Nic);
    }

    #[test]
    fn udalosti_od_televizora() {
        // tlačidlo „OK“ (0x00) z ovládača televízora
        assert_eq!(spracuj(&[0x04, 0x44, 0x00], JA, PA, true, true), (Some(Udalost::Tlacidlo(0)), None));
        // televízor ide spať (všetkým)
        assert_eq!(spracuj(&[0x0F, 0x36], JA, PA, true, true), (Some(Udalost::TvSpi), None));
        // iný prehrávač je aktívny / naša správa sa ignoruje
        assert_eq!(spracuj(&[0x8F, 0x82, 0x20, 0x00], JA, PA, true, true), (Some(Udalost::InyZdroj), None));
        assert_eq!(spracuj(&[0x4F, 0x82, 0x10, 0x00], JA, PA, true, true), (None, None));
        // televízor zvolil vstup krabičky
        assert_eq!(
            spracuj(&[0x0F, 0x86, 0x10, 0x00], JA, PA, false, false),
            (Some(Udalost::ChceMa), Some(vec![0x4F, 0x82, 0x10, 0x00]))
        );
        assert_eq!(
            spracuj(&[0x0F, 0x80, 0x20, 0x00, 0x10, 0x00], JA, PA, true, false),
            (Some(Udalost::ChceMa), Some(vec![0x4F, 0x82, 0x10, 0x00]))
        );
        // otázky televízora
        assert_eq!(spracuj(&[0x04, 0x8F], JA, PA, false, false), (None, Some(vec![0x40, 0x90, 1])));
        assert_eq!(spracuj(&[0x04, 0x8F], JA, PA, true, false), (None, Some(vec![0x40, 0x90, 0])));
        assert_eq!(spracuj(&[0x0F, 0x85], JA, PA, true, true), (None, Some(vec![0x4F, 0x82, 0x10, 0x00])));
        // H382: krabička nie je aktívny zdroj – neodpovedá, ale hlavná slučka sa dozvie, že sa televízor pýta
        assert_eq!(spracuj(&[0x0F, 0x85], JA, PA, true, false), (Some(Udalost::TvSaPyta), None));
        assert_eq!(spracuj(&[0x04, 0x8D, 0x00], JA, PA, true, true), (None, Some(vec![0x40, 0x8E, 0])));
        // správa pre iné zariadenie
        assert_eq!(spracuj(&[0x08, 0x8F], JA, PA, true, true), (None, None));
    }

    /// **H382 – prebudenie z pohotovosti správou televízora** (HDMI 1.4b / 2.0 CEC, čísla operačných kódov):
    /// `<Set Stream Path>` 0x86, `<Routing Change>` 0x80 a `<Routing Information>` 0x81 s našou fyzickou adresou
    /// (krabička odpovie `<Active Source>` 0x82), `<Request Active Source>` 0x85 od televízora pri vypnutom obraze
    /// (bez odpovede – odpovedá len aktívny zdroj), `<User Control Pressed>` 0x44 s Power 0x40, Power Toggle 0x6B,
    /// Power On 0x6D. Cudzia adresa, `<Request Active Source>` od iného zariadenia, opakovanie, `<Standby>` ani
    /// `<Active Source>` iného zdroja neprebudia.
    #[test]
    fn h382_prebudenie_spravou_televizora() {
        use crate::vypnutie::Prebudenie as P;
        let pr = |m: &[u8], obraz: bool, aktivny: bool| {
            let (u, odpoved) = spracuj(m, JA, PA, obraz, aktivny);
            (u.as_ref().and_then(prebudenie), odpoved)
        };
        let as_ = Some(vec![0x4F, 0x82, 0x10, 0x00]);
        // výber vstupu krabičky (spí: obraz vypnutý, nie je aktívna)
        assert_eq!(pr(&[0x0F, 0x86, 0x10, 0x00], false, false), (Some(P::VstupTv), as_.clone()));
        assert_eq!(pr(&[0x0F, 0x80, 0x00, 0x00, 0x10, 0x00], false, false), (Some(P::VstupTv), as_.clone()));
        assert_eq!(pr(&[0x5F, 0x81, 0x10, 0x00], false, false), (Some(P::VstupTv), as_.clone()));
        // cudzia adresa – iný vstup, nie prebudenie
        assert_eq!(pr(&[0x0F, 0x86, 0x20, 0x00], false, false), (None, None));
        assert_eq!(pr(&[0x0F, 0x80, 0x10, 0x00, 0x20, 0x00], false, false), (None, None));
        assert_eq!(spracuj(&[0x5F, 0x81, 0x20, 0x00], JA, PA, false, false), (None, None));
        assert_eq!(spracuj(&[0x5F, 0x81, 0x10], JA, PA, false, false), (None, None), "krátka správa");
        // televízor sa zapol a pýta sa – bez odpovede (krabička nie je aktívny zdroj)
        assert_eq!(pr(&[0x0F, 0x85], false, false), (Some(P::TvZapnuty), None));
        assert_eq!(pr(&[0x0F, 0x85], false, true), (Some(P::TvZapnuty), None));
        // iné zariadenie (prehrávač 4) sa pýta – nie televízor, nič
        assert_eq!(spracuj(&[0x8F, 0x85], JA, PA, false, false), (None, None));
        // ovládač televízora – Power, Power Toggle, Power On, OK
        for kod in [0x40, 0x6B, 0x6D, 0x00] {
            assert_eq!(pr(&[0x04, 0x44, kod], false, false), (Some(P::TlacidloTv), None), "{kod:#x}");
        }
        // televízor zaspal, iný zdroj, opakovanie – nie
        assert_eq!(pr(&[0x0F, 0x36], false, false).0, None);
        assert_eq!(pr(&[0x8F, 0x82, 0x20, 0x00], false, false).0, None);
        assert_eq!(prebudenie(&Udalost::Opakovanie(0x00)), None);
        // H300: otázka televízora nemení, čo ukazuje
        let mut v = InyVstup::default();
        v.udalost(&Udalost::InyZdroj);
        assert_eq!(v.udalost(&Udalost::TvSaPyta), None);
        assert!(v.aktivny());
    }

    /// H73: bajty správ hlasitosti podľa HDMI 1.4b CEC – hlavička (odosielateľ << 4 | cieľ), operačný kód, operand.
    #[test]
    fn spravy_hlasitosti_podla_normy_h73() {
        // televízor (0): Volume Up 0x41, Volume Down 0x42, Mute 0x43 a hneď pustenie
        assert_eq!(stlac_tlacidlo(JA, TV, 0x41), [0x40, 0x44, 0x41]);
        assert_eq!(stlac_tlacidlo(JA, TV, 0x42), [0x40, 0x44, 0x42]);
        assert_eq!(stlac_tlacidlo(JA, TV, 0x43), [0x40, 0x44, 0x43]);
        assert_eq!(pust_tlacidlo(JA, TV), [0x40, 0x45]);
        // AV prijímač (Audio System 5)
        assert_eq!(stlac_tlacidlo(JA, AUDIO_SYSTEM, 0x41), [0x45, 0x44, 0x41]);
        assert_eq!(pust_tlacidlo(JA, AUDIO_SYSTEM), [0x45, 0x45]);
        // otázka na System Audio Mode len Audio Systému
        assert_eq!(otazka_zvuku(JA), [0x45, 0x7D]);
        // prehrávač 2 (logická adresa 8)
        assert_eq!(stlac_tlacidlo(8, TV, 0x41), [0x80, 0x44, 0x41]);
    }

    /// H73: AV prijímač, System Audio Mode a odmietnutie hlasitosti zo správ a z výsledkov odoslania.
    #[test]
    fn zvuk_na_zbernici_h73() {
        let mut z = ZvukCec::default();
        // `<Set System Audio Mode>` [zapnutý] všetkým od Audio Systému
        assert_eq!(None, zvuk_zo_spravy(&mut z, &[0x5F, 0x72, 0x01], JA));
        assert_eq!((z.av_pritomny, z.av_rezim), (Some(true), Some(true)));
        // `<System Audio Mode Status>` [vypnutý] ako odpoveď krabičke
        assert_eq!(None, zvuk_zo_spravy(&mut z, &[0x54, 0x7E, 0x00], JA));
        assert_eq!(z.av_rezim, Some(false));
        // System Audio Mode od iného zariadenia (televízor) sa neberie; správa pre iného tiež nie
        assert_eq!(None, zvuk_zo_spravy(&mut z, &[0x0F, 0x72, 0x01], JA));
        assert_eq!(None, zvuk_zo_spravy(&mut z, &[0x58, 0x7E, 0x01], JA));
        assert_eq!(z.av_rezim, Some(false));
        // `<Report Physical Address>` od Audio Systému – prijímač je
        let mut z = ZvukCec::default();
        assert_eq!(None, zvuk_zo_spravy(&mut z, &[0x5F, 0x84, 0x10, 0x00, 0x05], JA));
        assert_eq!((z.av_pritomny, z.av_rezim), (Some(true), None));
        // `<Feature Abort>` [0x44][dôvod 4 = Refused] od televízora – odmietol
        assert_eq!(
            zvuk_zo_spravy(&mut z, &[0x04, 0x00, 0x44, 0x04], JA),
            Some((TV, AckHlasitosti::Odmietol))
        );
        assert!(z.odmietol_tv && !z.odmietol_av);
        // od prijímača
        assert_eq!(
            zvuk_zo_spravy(&mut z, &[0x54, 0x00, 0x44, 0x00], JA),
            Some((AUDIO_SYSTEM, AckHlasitosti::Odmietol))
        );
        assert!(z.odmietol_av);
        // Feature Abort na iný operačný kód nie je odmietnutie hlasitosti; prijímač otázke nerozumie → zvuk z TV
        let mut z = ZvukCec::default();
        assert_eq!(None, zvuk_zo_spravy(&mut z, &[0x04, 0x00, 0x8E, 0x00], JA));
        assert_eq!(None, zvuk_zo_spravy(&mut z, &[0x54, 0x00, 0x7D, 0x00], JA));
        assert_eq!((z.odmietol_tv, z.av_rezim), (false, Some(false)));
        // výsledky odoslania: otázku Audio Systému nikto nepotvrdil (NACK + MAX_RETRIES) → prijímač nie je
        let mut z = ZvukCec::default();
        assert_eq!(zvuk_z_odoslania(&mut z, &[0x45, 0x7D], 0x24), OdoslanieZvuku::AvNieJe);
        assert_eq!((z.av_pritomny, z.av_rezim), (Some(false), Some(false)));
        // potvrdené – ACK hlasitosti (iné správy nič); stratený boj o zbernicu (bez NACK) – nič
        assert_eq!(
            zvuk_z_odoslania(&mut z, &[0x40, 0x44, 0x41], TX_STATUS_OK),
            OdoslanieZvuku::Hlasitost(TV, AckHlasitosti::Ano)
        );
        assert_eq!(
            zvuk_z_odoslania(&mut z, &[0x45, 0x44, 0x41], TX_STATUS_OK),
            OdoslanieZvuku::Hlasitost(AUDIO_SYSTEM, AckHlasitosti::Ano)
        );
        assert_eq!(zvuk_z_odoslania(&mut z, &[0x40, 0x45], TX_STATUS_OK), OdoslanieZvuku::Nic);
        assert_eq!(zvuk_z_odoslania(&mut z, &[0x40, 0x04], TX_STATUS_OK), OdoslanieZvuku::Nic);
        assert_eq!(zvuk_z_odoslania(&mut z, &[0x40, 0x44, 0x41], 0x02), OdoslanieZvuku::Nic);
        assert!(!z.odmietol_tv);
        // hlasitosť televízoru / prijímaču nepotvrdená
        assert_eq!(
            zvuk_z_odoslania(&mut z, &[0x40, 0x44, 0x41], 0x24),
            OdoslanieZvuku::Hlasitost(TV, AckHlasitosti::Nie)
        );
        assert!(z.odmietol_tv);
        assert_eq!(
            zvuk_z_odoslania(&mut z, &[0x45, 0x44, 0x42], 0x04),
            OdoslanieZvuku::Hlasitost(AUDIO_SYSTEM, AckHlasitosti::Nie)
        );
        assert!(z.odmietol_av);
        // iné správy (Image View On) nepotvrdené – nie je to vec hlasitosti
        let mut z = ZvukCec::default();
        assert_eq!(zvuk_z_odoslania(&mut z, &[0x40, 0x04], 0x24), OdoslanieZvuku::Nic);
        assert_eq!(z, ZvukCec::default());
        // správy o zvuku nejdú do udalostí ovládača
        assert_eq!(spracuj(&[0x5F, 0x72, 0x01], JA, PA, true, true), (None, None));
        assert_eq!(spracuj(&[0x04, 0x00, 0x44, 0x04], JA, PA, true, true), (None, None));
    }

    /// H35: televízor pri podržaní opakuje `<User Control Pressed>` – opakovanie sa rozlíši od nového stlačenia.
    #[test]
    fn podrzane_tlacidlo_tv() {
        let ms = |m: u64| m * 1_000_000;
        // pustenie od televízora (pre krabičku aj všetkým); vlastná správa ani pre iného nie
        assert!(pustene(&[0x04, 0x45], JA));
        assert!(pustene(&[0x0F, 0x45], JA));
        assert!(!pustene(&[0x44, 0x45], JA));
        assert!(!pustene(&[0x08, 0x45], JA));
        assert!(!pustene(&[0x04, 0x44, 0x02], JA));
        assert!(!pustene(&[0x04], JA));
        // Released sa ako udalosť ďalej neposiela
        assert_eq!(spracuj(&[0x04, 0x45], JA, PA, true, true), (None, None));
        let mut d = DrzanieCec::default();
        // šípka dole podržaná: Pressed každých 450 ms → prvé nové, ďalšie opakovania
        assert!(!d.stlacene(0x02, ms(1000)));
        assert!(d.stlacene(0x02, ms(1450)));
        assert!(d.stlacene(0x02, ms(1900)));
        // po pustení je to isté tlačidlo nové stlačenie
        d.pustene();
        assert!(!d.stlacene(0x02, ms(2000)));
        // iné tlačidlo je nové; po dlhej pauze (televízor bez Released) tiež
        assert!(!d.stlacene(0x01, ms(2100)));
        assert!(!d.stlacene(0x01, ms(3000)));
        // OK podržané – opakovanie (volajúci ho Domovu ani prehrávaču nepošle, hybrid ho dostane)
        assert!(!d.stlacene(0x00, ms(4000)));
        assert!(d.stlacene(0x00, ms(4500)));
    }

    /// H135 (H131 d8 – meranie): riadok denníka k opakovaniu číslice – časy od predošlého a od prvého Pressed,
    /// poradie; len číslice a prvé 4 opakovania reťaze, po Released nič; šípka nič.
    #[test]
    fn h135_riadok_opakovania_cislice() {
        let ms = |m: u64| m * 1_000_000;
        let mut d = DrzanieCec::default();
        assert!(!d.stlacene(0x21, ms(1000)));
        assert_eq!(d.riadok_opakovania_cislice(0x21), None, "prvé stlačenie");
        assert!(d.stlacene(0x21, ms(1250)));
        let r = d.riadok_opakovania_cislice(0x21).unwrap();
        assert!(
            r.starts_with("CEC_CISLICA opakovanie cislica=1 od_predosleho_ms=250 od_prveho_ms=250 poradie=1")
        );
        for (t, n) in [(1700, 2), (2150, 3), (2600, 4)] {
            assert!(d.stlacene(0x21, ms(t)));
            let r = d.riadok_opakovania_cislice(0x21).unwrap();
            assert!(
                r.contains(&format!("od_predosleho_ms=450 od_prveho_ms={} poradie={n}", t - 1000)),
                "{r}"
            );
        }
        assert!(d.stlacene(0x21, ms(3050)));
        assert_eq!(d.riadok_opakovania_cislice(0x21), None, "piate opakovanie – bez riadka");
        d.pustene();
        assert_eq!(d.riadok_opakovania_cislice(0x21), None);
        assert!(!d.stlacene(0x29, ms(4000)));
        assert!(d.stlacene(0x29, ms(4300)));
        assert!(d.riadok_opakovania_cislice(0x29).unwrap().contains("cislica=9 od_predosleho_ms=300"));
        assert!(!d.stlacene(0x02, ms(5000)));
        assert!(d.stlacene(0x02, ms(5400)));
        assert_eq!(d.riadok_opakovania_cislice(0x02), None, "šípka");
    }
}

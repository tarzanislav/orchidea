//! H73 (7. 12. 2026) – **tlačidlá hlasitosti** ovládača krabičky: +, − a stlmiť. Postreh vlastníka na 02 X96 Max
//! Plus (7. 12. 21:02): „Ovládač od krabičky nedokáže stíšiť ani zvýšiť intenzitu zvuku, musím to robiť cez TV
//! ovládač.“ Kódy jadra `KEY_VOLUMEUP` 115, `KEY_VOLUMEDOWN` 114, `KEY_MUTE` 113 (IR meson-ir aj USB ovládače
//! a klávesnice – `ovladac::z_klavesu`); predtým ich KLÍČ len posielal Domovu, ktorý ich nepoužíval.
//!
//! - **Hlavná cesta – CEC** (HDMI 1.4b, dodatok CEC: Remote Control Pass Through a System Audio Control): KLÍČ
//!   pošle `<User Control Pressed>` [0x44] s „Volume Up“ 0x41, „Volume Down“ 0x42 alebo „Mute“ 0x43 a hneď
//!   `<User Control Released>` [0x45] (`Cec::hlasitost`) – jedno stlačenie = jeden krok. Cieľ: **AV prijímač**
//!   (Audio System, logická adresa 5), keď zvuk hrá on (System Audio Mode – `<Set System Audio Mode>` [0x72],
//!   `<System Audio Mode Status>` [0x7E] na otázku `<Give System Audio Mode Status>` [0x7D]), inak **televízor** (0).
//!   Hlasitosť zmení televízor (prijímač) a ukáže svoj ukazovateľ. **Podržané + a −** podľa normy (Remote
//!   Control Pass Through): pri opakovaní jadra (autorepeat, ako šípky – H35) ide znova len `<User Control Pressed>` – najviac raz za
//!   [`MEDZERA_OPAKOVANIA`] (norma: opakovať po 200–450 ms) – a `<User Control Released>` až po pustení
//!   ([`RiadenieHlasitosti::pustenie`]); keď sa pustenie stratí, televízor ho po 550 ms domyslí sám („Follower
//!   Safety Timeout“). Stlmiť sa neopakuje.
//! - **Potvrdenie (ACK):** jadro vráti výsledok odoslania (`tx_status`); KLÍČ ho zapíše do denníka
//!   (`TV hlasitosť: CEC→0 ACK ano|nie`, [`RiadenieHlasitosti::vysledok`]). NACK alebo `<Feature Abort>` = ďalšia
//!   cesta: AV prijímač → televízor → softvér; posledný krok sa ňou zopakuje (raz).
//! - **Náhrada – softvér** ([`cesta`]): bez CEC (adaptér nie je, `cec=nie`), televízor nepripojený alebo bez CEC,
//!   alebo televízor hlasitosť odmietol (`<Feature Abort>` [0x44], NACK). KLÍČ pošle Domovu `HLASITOST hore|dole|
//!   ticho`; Domov ([`riadok_domova`]) zmení úroveň v spoločnom súbore [`SUBOR`] (tmpfs) a každý prehrávač
//!   (`klic --prehraj`) zoslabí PCM pred zápisom do ALSA ([`ZiskPrehravaca`], `zvuk::film::PrudZvuku::zapis`).
//!   Krok ≈ 2 dB (2^(−1/3)), tri kroky presne polovica (−6,02 dB). Pri priechode (IEC 61937: AC-3, E-AC-3 – H239)
//!   zoslabiť nejde: prehrávač zapíše značku `SUBOR_PRIECHODU`, Domov vtedy úroveň nemení (film s PCM po ňom hrá
//!   ako predtým) a prehrávač ukáže „Hlasitosť nastavíte ovládačom TV“ (hlasitosť riadi televízor). Úroveň sa pamätá na karte (`DOMOV/hlasitost-1`, `-2`,
//!   [`spusti_domov`]) – zapíše sa 5 s po poslednej zmene, nie pri každom kroku.
//! - **Denník:** `TV hlasitosť: CEC→0|5 ACK ano|nie · záloha softvér|CEC→0` (KLÍČ – prvý výsledok a každá
//!   zmena, najviac [`NAJVIAC_RIADKOV`]× za beh) a `TV hlasitosť: záloha softvér N % (…)` (Domov, 5 s po poslednej
//!   zmene). Ukazovateľ na obrazovke (OSD) KLÍČ zatiaľ nemá – pri CEC ukáže hlasitosť televízor; žiadne citlivé
//!   údaje.
//! - **SKLENIK.TXT `hlasitost_cec=nie`** (novinka R183): hlasitosť len softvérom – keď televízor krok cez CEC
//!   potvrdí, ale hlasitosť nezmení (NACK ani `<Feature Abort>` nepríde, záloha by sa nezapla).
//! - Tlačidlá hlasitosti z ovládača televízora (CEC od televízora) KLÍČ televízoru späť neposiela – hlasitosť si
//!   televízor rieši sám.

use std::time::{Duration, Instant};

use crate::cec::{AckHlasitosti, ZvukCec};
use crate::ovladac::Tlacidlo;

/// Najvyššia úroveň softvérovej hlasitosti – 0 dB (zvuk bez zmeny, predvolené); 0 = ticho.
pub const NAJVIAC: u8 = 30;
/// Zisk 1,0 v pevnej čiarke Q16.
const JEDNOTKA: u32 = 1 << 16;
/// Zisk tretín kroku 6 dB v Q16 – 2^0, 2^(−1/3), 2^(−2/3) zaokrúhlené: krok ≈ −2,01 dB, tri kroky presne polovica.
const ZISK_TRETINY: [u32; 3] = [65_536, 52_016, 41_285];
/// Najkratšia medzera dvoch krokov pri podržanom + alebo −. CEC: `<User Control Pressed>` a `<User Control
/// Released>` trvajú na zbernici spolu ≈ 130 ms (bit 2,4 ms, blok 10 bitov); HDMI 1.4b CEC opakuje držané tlačidlo
/// po 200–450 ms. IR (rc-core) opakuje po 125 ms, klávesnica po 33 ms – prejde nanajvýš 4 kroky za sekundu.
pub const MEDZERA_OPAKOVANIA: Duration = Duration::from_millis(250);
/// Odmietnutie (Feature Abort, NACK) do takto dlho po kroku sa týka tohto kroku – zopakuje sa novou cestou.
const ZOPAKOVAT_DO: Duration = Duration::from_secs(2);
/// Najviac riadkov denníka o ceste a potvrdení za beh.
pub const NAJVIAC_RIADKOV: u8 = 20;

/// Krok hlasitosti z ovládača.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Krok {
    Hore,
    Dole,
    Ticho,
}

impl Krok {
    /// Kláves jadra (IR, USB ovládač, klávesnica): `KEY_VOLUMEUP` 115, `KEY_VOLUMEDOWN` 114, `KEY_MUTE` 113.
    pub fn z_klavesu(kod: u16) -> Option<Krok> {
        match crate::ovladac::z_klavesu(kod)? {
            Tlacidlo::HlasitostHore => Some(Krok::Hore),
            Tlacidlo::HlasitostDole => Some(Krok::Dole),
            Tlacidlo::Ticho => Some(Krok::Ticho),
            _ => None,
        }
    }

    /// Kód „UI command“ (HDMI 1.4b CEC, tabuľka 27): Volume Up 0x41, Volume Down 0x42, Mute 0x43.
    pub fn kod_cec(self) -> u8 {
        match self {
            Krok::Hore => 0x41,
            Krok::Dole => 0x42,
            Krok::Ticho => 0x43,
        }
    }

    /// Slovo v riadku `HLASITOST <slovo>` medzi KLÍČOM a Domovom.
    pub fn slovo(self) -> &'static str {
        match self {
            Krok::Hore => "hore",
            Krok::Dole => "dole",
            Krok::Ticho => "ticho",
        }
    }

    /// Opakuje sa pri podržaní? + a − áno, stlmiť nie (prepínalo by sa sem a tam).
    fn opakuje_sa(self) -> bool {
        self != Krok::Ticho
    }
}

/// Riadok KLÍČA pre Domov (softvérová hlasitosť).
pub fn riadok_domovu(k: Krok) -> String {
    format!("HLASITOST {}", k.slovo())
}

/// Riadok `HLASITOST hore|dole|ticho` → krok.
pub fn krok_z_riadku(r: &str) -> Option<Krok> {
    match r.trim().strip_prefix("HLASITOST ")?.trim() {
        "hore" => Some(Krok::Hore),
        "dole" => Some(Krok::Dole),
        "ticho" => Some(Krok::Ticho),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// softvérová hlasitosť – úroveň a zisk
// ---------------------------------------------------------------------------------------------------------------

/// Softvérová hlasitosť: úroveň 0 – [`NAJVIAC`] (krok ≈ 2 dB) a stlmenie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hlasitost {
    pub uroven: u8,
    pub ticho: bool,
}

impl Default for Hlasitost {
    fn default() -> Self {
        Hlasitost { uroven: NAJVIAC, ticho: false }
    }
}

impl Hlasitost {
    /// Krok z ovládača: + a − zrušia stlmenie (ako televízor) a posunú úroveň v rozsahu; stlmiť prepína.
    pub fn krok(self, k: Krok) -> Hlasitost {
        let uroven = self.uroven.min(NAJVIAC);
        match k {
            Krok::Hore => Hlasitost { uroven: (uroven + 1).min(NAJVIAC), ticho: false },
            Krok::Dole => Hlasitost { uroven: uroven.saturating_sub(1), ticho: false },
            Krok::Ticho => Hlasitost { uroven, ticho: !self.ticho },
        }
    }

    /// Zisk v pevnej čiarke Q16: 65 536 = 0 dB, 0 = ticho. O `s` krokov pod najvyššou úrovňou 2^(−s/3) – celé
    /// tretiny posunom o bit (tri kroky = presne polovica).
    pub fn zisk_q16(self) -> u32 {
        if self.ticho || self.uroven == 0 {
            return 0;
        }
        let s = NAJVIAC - self.uroven.min(NAJVIAC);
        ZISK_TRETINY[(s % 3) as usize] >> (s / 3)
    }

    /// Zoslabenie v dB (kladné číslo; 20·log10(2)/3 ≈ 2,007 dB na krok) – len pre popis.
    fn utlm_db(self) -> f64 {
        f64::from(NAJVIAC - self.uroven.min(NAJVIAC)) * 20.0 * std::f64::consts::LOG10_2 / 3.0
    }

    /// Úroveň v percentách stupnice (ako ukazovateľ televízora): 27/30 → 90 %.
    pub fn percent(self) -> u32 {
        let n = u32::from(NAJVIAC);
        (u32::from(self.uroven.min(NAJVIAC)) * 100 + n / 2) / n
    }

    /// Popis do denníka: `80 % (24/30, −12 dB)`, `stlmené (80 %)`, `0 % (ticho)`, `100 % (0 dB)`.
    pub fn popis(self) -> String {
        let p = self.percent();
        match (self.ticho, self.uroven.min(NAJVIAC)) {
            (true, _) => format!("stlmené ({p} %)"),
            (false, 0) => "0 % (ticho)".into(),
            (false, NAJVIAC) => "100 % (0 dB)".into(),
            (false, u) => format!("{p} % ({u}/{NAJVIAC}, −{:.0} dB)", self.utlm_db()),
        }
    }

    /// Text spoločného súboru aj slotu na karte: `<úroveň> <ticho 0|1>`.
    pub fn text(self) -> String {
        format!("{} {}\n", self.uroven.min(NAJVIAC), u8::from(self.ticho))
    }

    /// Text → hlasitosť; čokoľvek iné (aj neúplný zápis) `None`.
    pub fn z_textu(t: &str) -> Option<Hlasitost> {
        let mut c = t.split_whitespace();
        let uroven: u8 = c.next()?.parse().ok().filter(|u| *u <= NAJVIAC)?;
        let ticho = match c.next()? {
            "0" => false,
            "1" => true,
            _ => return None,
        };
        c.next().is_none().then_some(Hlasitost { uroven, ticho })
    }
}

/// Vzorka × zisk Q16 so zaokrúhlením (polovica nahor). Zisk ≤ 1 – výsledok sa do typu vzorky vždy zmestí.
pub fn zoslab_vzorku(v: i32, zisk: u32) -> i32 {
    ((i64::from(v) * i64::from(zisk) + 0x8000) >> 16) as i32
}

/// Zoslabí prekladané PCM (malokoncové; `s16` = 2 B na vzorku, inak 32 bitov) do `ciel` (prepíše ho).
pub fn zoslab_pcm(data: &[u8], s16: bool, zisk: u32, ciel: &mut Vec<u8>) {
    ciel.clear();
    ciel.reserve(data.len());
    if s16 {
        for v in data.chunks_exact(2) {
            let s = zoslab_vzorku(i32::from(i16::from_le_bytes([v[0], v[1]])), zisk);
            ciel.extend_from_slice(&(s as i16).to_le_bytes());
        }
    } else {
        for v in data.chunks_exact(4) {
            let s = zoslab_vzorku(i32::from_le_bytes([v[0], v[1], v[2], v[3]]), zisk);
            ciel.extend_from_slice(&s.to_le_bytes());
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// cesta hlasitosti (KLÍČ, proces 1)
// ---------------------------------------------------------------------------------------------------------------

/// Kam ide krok hlasitosti.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cesta {
    /// AV prijímač (Audio System 5) – System Audio Mode zapnutý
    CecAv,
    /// televízor (0) – a prečo nie AV prijímač
    CecTv(PrecoTv),
    /// softvér v prehrávači (Domov) – a prečo nie CEC
    Softver(PrecoSoftver),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrecoTv {
    AvNieJe,
    ZvukZTv,
    AvOdmietol,
    Nezistene,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrecoSoftver {
    /// SKLENIK.TXT `hlasitost_cec=nie` (televízor krok potvrdí, ale hlasitosť nezmení)
    Vypnute,
    BezCec,
    BezTelevizora,
    TvOdmietol,
}

/// Výber cesty: `cec` = (krabička má logickú adresu – televízor je pripojený a má CEC, stav zvuku na zbernici);
/// `None` = CEC nie je. AV prijímač len pri zapnutom System Audio Mode (inak hrá televízor a prijímač by menil
/// hlasitosť, ktorú nepočuť – ako HDMI-CEC prehrávače Androidu).
pub fn cesta(cec: Option<(bool, ZvukCec)>) -> Cesta {
    let Some((adresa, z)) = cec else { return Cesta::Softver(PrecoSoftver::BezCec) };
    if !adresa {
        return Cesta::Softver(PrecoSoftver::BezTelevizora);
    }
    if z.av_rezim == Some(true) && !z.odmietol_av {
        return Cesta::CecAv;
    }
    if z.odmietol_tv {
        return Cesta::Softver(PrecoSoftver::TvOdmietol);
    }
    Cesta::CecTv(if z.odmietol_av {
        PrecoTv::AvOdmietol
    } else if z.av_pritomny == Some(true) && z.av_rezim == Some(false) {
        PrecoTv::ZvukZTv
    } else if z.av_pritomny == Some(false) {
        PrecoTv::AvNieJe
    } else {
        PrecoTv::Nezistene
    })
}

impl Cesta {
    /// Cieľ CEC (logická adresa); softvér `None`.
    pub fn komu(self) -> Option<u8> {
        match self {
            Cesta::CecAv => Some(crate::cec::AUDIO_SYSTEM),
            Cesta::CecTv(_) => Some(crate::cec::TV),
            Cesta::Softver(_) => None,
        }
    }
}

/// Čo hlasitosť potrebuje od CEC: `cec::Cec` na krabičke, v skúškach simulovaná zbernica.
pub trait ZbernicaHlasitosti {
    /// krabička má logickú adresu (televízor pripojený a s CEC)
    fn ma_adresu(&self) -> bool;
    /// čo krabička vie o zvuku na zbernici
    fn stav_zvuku(&self) -> ZvukCec;
    /// `<User Control Pressed>` s kódom pre `komu`; `drzat` = podržané (bez `<User Control Released>`).
    /// `false` = jadro správu neprijalo.
    fn stlac(&mut self, komu: u8, kod: u8, drzat: bool) -> bool;
    /// `<User Control Released>` pre `komu`
    fn pust(&mut self, komu: u8) -> bool;
}

impl ZbernicaHlasitosti for crate::cec::Cec {
    fn ma_adresu(&self) -> bool {
        self.adresy().is_some()
    }
    fn stav_zvuku(&self) -> ZvukCec {
        self.zvuk()
    }
    fn stlac(&mut self, komu: u8, kod: u8, drzat: bool) -> bool {
        self.hlasitost(komu, kod, drzat)
    }
    fn pust(&mut self, komu: u8) -> bool {
        self.pust_hlasitost(komu)
    }
}

/// Hlasitosť v správcovi systému: opakovanie pri podržaní, podržané tlačidlo na zbernici, zopakovanie po
/// odmietnutí a riadky denníka.
#[derive(Debug, Default)]
pub struct RiadenieHlasitosti {
    /// posledný vykonaný krok a kedy
    posledny: Option<(Krok, Instant)>,
    /// cieľ CEC s podržaným + alebo − (`<User Control Pressed>` bez `<User Control Released>`)
    drzane: Option<u8>,
    /// SKLENIK.TXT `hlasitost_cec=nie` – hlasitosť len softvérom
    bez_cec: bool,
    /// H70: po stlačení zlúčenom jadrom (IR, NEC) sa opakovanie toho tlačidla do tohto času nevykoná
    bez_opakovania: Option<(Krok, Instant)>,
    /// posledný zapísaný riadok denníka (rovnaký sa neopakuje)
    zapisane: Option<String>,
    riadkov: u8,
}

impl RiadenieHlasitosti {
    /// `cec` = hlasitosť smie ísť cez CEC (novinka `hlasitost_cec`, predvolene áno).
    pub fn new(cec: bool) -> RiadenieHlasitosti {
        RiadenieHlasitosti { bez_cec: !cec, ..Default::default() }
    }

    /// Kláves hlasitosti (stlačenie, alebo `opakovanie` pri podržaní) → vykonať krok? Stlačenie vždy; opakovanie
    /// len + a − a najskôr [`MEDZERA_OPAKOVANIA`] po poslednom kroku toho istého tlačidla.
    pub fn prijmi(&mut self, k: Krok, opakovanie: bool, teraz: Instant) -> bool {
        if opakovanie
            && (!k.opakuje_sa()
                || self
                    .posledny
                    .is_some_and(|(p, t)| p == k && teraz.saturating_duration_since(t) < MEDZERA_OPAKOVANIA)
                || self.bez_opakovania.is_some_and(|(p, do_)| p == k && teraz < do_))
        {
            return false;
        }
        self.posledny = Some((k, teraz));
        true
    }

    /// H70: stlačenie z prijímača IR, ktoré jadro (rc-core, NEC) zlúčilo s držaním (`sys::StavIr`) – ide ako
    /// stlačenie; opakovanie toho tlačidla [`crate::ovladac::BEZ_OPAKOVANIA_PO_ZLUCENI`] nie (jadro po zlúčení drží
    /// kláves dlhšie a jeho opakovanie by bolo druhým krokom toho istého stlačenia – ako pri šípkach).
    pub fn zlucene(&mut self, k: Krok, teraz: Instant) {
        self.bez_opakovania = Some((k, teraz + crate::ovladac::BEZ_OPAKOVANIA_PO_ZLUCENI));
    }

    /// Po odmietnutí (Feature Abort, NACK): posledný krok, ak bol pred menej ako 2 s – zopakuje sa novou cestou
    /// (raz).
    pub fn na_zopakovanie(&mut self, teraz: Instant) -> Option<Krok> {
        let (k, t) = self.posledny.take()?;
        (teraz.saturating_duration_since(t) < ZOPAKOVAT_DO).then_some(k)
    }

    /// Riadok do denníka – nie rovnaký ako posledný a najviac [`NAJVIAC_RIADKOV`]× za beh.
    fn zapis(&mut self, riadok: String) -> Option<String> {
        if self.zapisane.as_deref() == Some(riadok.as_str()) || self.riadkov >= NAJVIAC_RIADKOV {
            return None;
        }
        self.riadkov += 1;
        self.zapisane = Some(riadok.clone());
        Some(riadok)
    }

    /// Pustené + alebo − (`EV_KEY` hodnota 0): podržanému cieľu `<User Control Released>`.
    pub fn pustenie<Z: ZbernicaHlasitosti + ?Sized>(&mut self, cec: Option<&mut Z>) {
        if let Some(p) = self.drzane.take()
            && let Some(x) = cec
        {
            x.pust(p);
        }
    }

    /// Výsledok kroku na zbernici (`cec::Cec::vezmi_vysledok_hlasitosti`): riadok denníka pri zmene. Pri NACK
    /// alebo `<Feature Abort>` sa posledný krok (do 2 s) zopakuje ďalšou cestou (raz) – AV prijímač → televízor →
    /// softvér (`domov` vráti, či Domov beží).
    pub fn vysledok<Z: ZbernicaHlasitosti + ?Sized>(
        &mut self,
        komu: u8,
        ack: AckHlasitosti,
        teraz: Instant,
        cec: &mut Z,
        domov: &mut dyn FnMut(Krok) -> bool,
    ) -> Option<String> {
        let c = cesta(Some((cec.ma_adresu(), cec.stav_zvuku())));
        let hlava = format!(
            "TV hlasitosť: CEC→{komu} ACK {}",
            match ack {
                AckHlasitosti::Ano => "ano",
                AckHlasitosti::Nie => "nie",
                AckHlasitosti::Odmietol => "ano, odmietnuté (Feature Abort)",
            }
        );
        if ack == AckHlasitosti::Ano {
            let preco = match c {
                Cesta::CecTv(p) if c.komu() == Some(komu) => format!(" ({})", p.popis()),
                _ => String::new(),
            };
            return self.zapis(format!("{hlava}{preco}"));
        }
        if self.drzane == Some(komu) {
            self.drzane = None;
        }
        let mut domov_bezi = true;
        if let Some(k) = self.na_zopakovanie(teraz) {
            match c.komu() {
                Some(k2) => {
                    cec.stlac(k2, k.kod_cec(), false);
                }
                None => domov_bezi = domov(k),
            }
        }
        let zaloha = c.komu().map_or_else(|| "softvér".to_string(), |k2| format!("CEC→{k2}"));
        self.zapis(format!("{hlava} · záloha {zaloha}{}", if domov_bezi { "" } else { NEBEZI }))
    }
}

/// Prípona riadku, keď softvérová hlasitosť nemá kam ísť.
const NEBEZI: &str = " – Domov nebeží, hlasitosť sa nezmení";

impl PrecoTv {
    fn popis(self) -> &'static str {
        match self {
            PrecoTv::AvNieJe => "AV prijímač nie je",
            PrecoTv::ZvukZTv => "AV prijímač je, zvuk hrá televízor",
            PrecoTv::AvOdmietol => "AV prijímač hlasitosť odmietol",
            PrecoTv::Nezistene => "AV prijímač sa ešte zisťuje",
        }
    }
}

/// Vykoná krok hlasitosti cestou podľa [`cesta`]: CEC na AV prijímač alebo televízor (pri `opakovanie` podržané –
/// bez `<User Control Released>`), inak riadok Domovu (`domov` vráti, či Domov beží). Vráti riadok denníka – pri
/// CEC až s výsledkom ([`RiadenieHlasitosti::vysledok`]).
pub fn vykonaj<Z: ZbernicaHlasitosti + ?Sized>(
    r: &mut RiadenieHlasitosti,
    k: Krok,
    opakovanie: bool,
    cec: Option<&mut Z>,
    domov: &mut dyn FnMut(Krok) -> bool,
) -> Option<String> {
    let c = if r.bez_cec {
        Cesta::Softver(PrecoSoftver::Vypnute)
    } else {
        cesta(cec.as_deref().map(|x| (x.ma_adresu(), x.stav_zvuku())))
    };
    let drzat = opakovanie && k.opakuje_sa();
    let predtym = r.drzane.take();
    let mut cec = cec;
    // podržané tlačidlo inému cieľu (cesta sa medzitým zmenila) – najprv pustiť
    if let Some(p) = predtym
        && Some(p) != c.komu()
        && let Some(x) = cec.as_deref_mut()
    {
        x.pust(p);
    }
    let mut preco = match c {
        Cesta::Softver(PrecoSoftver::Vypnute) => "CEC vypnuté (SKLENIK.TXT hlasitost_cec=nie) · ",
        Cesta::Softver(PrecoSoftver::BezCec) => "bez CEC (adaptér nie je alebo cec=nie) · ",
        Cesta::Softver(PrecoSoftver::BezTelevizora) => {
            "CEC bez adresy (televízor nepripojený alebo bez CEC) · "
        }
        _ => "",
    };
    if let (Some(komu), Some(x)) = (c.komu(), cec) {
        if x.stlac(komu, k.kod_cec(), drzat) {
            r.drzane = drzat.then_some(komu);
            // riadok až s výsledkom (ACK) – `RiadenieHlasitosti::vysledok`
            return None;
        }
        preco = if komu == crate::cec::TV {
            "CEC→0 neodoslané (jadro správu neprijalo) · "
        } else {
            "CEC→5 neodoslané (jadro správu neprijalo) · "
        };
    }
    let bezi = domov(k);
    if preco.is_empty() && bezi {
        return None;
    }
    r.zapis(format!("TV hlasitosť: {preco}záloha softvér{}", if bezi { "" } else { NEBEZI }))
}

// ---------------------------------------------------------------------------------------------------------------
// softvérová hlasitosť – Domov (úroveň, karta) a prehrávač (zisk)
// ---------------------------------------------------------------------------------------------------------------

#[cfg(target_pointer_width = "64")]
pub use domov::*;

#[cfg(target_pointer_width = "64")]
mod domov {
    use super::{Hlasitost, JEDNOTKA, krok_z_riadku};
    use crate::pocasie_domova::KartaDomova;
    use crate::s3::MiestoS3;
    use std::io;
    use std::path::Path;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    /// Spoločná úroveň procesov KLÍČA (tmpfs, ako `/run/sklenik/dns` – H55): text [`Hlasitost::text`]; zapisuje
    /// Domov (nový súbor a premenovanie – čitateľ nikdy nevidí polovičný zápis), číta každý prehrávač.
    pub const SUBOR: &str = "/run/sklenik/hlasitost";
    /// Slot na karte (`DOMOV/hlasitost-1`, `-2` s poradovým číslom a CRC-32 – `crate::s3::zapis_slot`).
    const SLOT: &str = "hlasitost";
    /// Na kartu až po tomto pokoji (podržané − je 4 kroky za sekundu – karta sa nepripája pri každom).
    const ULOZ_PO: Duration = Duration::from_secs(5);
    /// Prehrávač číta spoločný súbor najviac raz za toľko (zápis zvuku je ≈ 4× za sekundu).
    const OBNOVA_ZISKU: Duration = Duration::from_millis(200);

    /// **H239 – značka priechodu** (tmpfs): prehrávač, ktorý posiela AC-3 alebo E-AC-3 do televízora (IEC 61937),
    /// tu zapíše svoje PID (`<pid> <stlačení>`). Kým proces žije, Domov softvérovú hlasitosť nemení (vzorky toku
    /// sa zoslabiť nedajú – hlasitosť riadi televízor), len pripočíta stlačenie – prehrávač ukáže „Hlasitosť
    /// nastavíte ovládačom TV“. Pri konci prehrávač značku zmaže; po páde ju PID mŕtveho procesu zneplatní.
    pub const SUBOR_PRIECHODU: &str = "/run/sklenik/priechod";

    /// Značka priechodu: (PID prehrávača, stlačení hlasitosti počas priechodu).
    fn citaj_znacku(cesta: &Path) -> Option<(u32, u32)> {
        let t = std::fs::read_to_string(cesta).ok()?;
        let mut c = t.split_whitespace().map(|x| x.parse::<u32>().ok());
        Some((c.next()??, c.next().flatten().unwrap_or(0)))
    }

    /// Zapíše značku (nový súbor vedľa a premenovanie – čitateľ nevidí polovičný zápis).
    fn zapis_znacku(cesta: &Path, pid: u32, pokusov: u32) -> io::Result<()> {
        if let Some(p) = cesta.parent() {
            std::fs::create_dir_all(p)?;
        }
        let novy = cesta.with_extension("novy");
        std::fs::write(&novy, format!("{pid} {pokusov}\n"))?;
        std::fs::rename(&novy, cesta)
    }

    /// **H239:** prehrávač s priechodom zapíše značku (stlačení 0).
    pub fn znacka_priechodu(cesta: &Path, pid: u32) -> io::Result<()> {
        zapis_znacku(cesta, pid, 0)
    }

    /// **H239:** Domov – stlačenie hlasitosti počas priechodu: značka živého procesu → pripočíta stlačenie a vráti
    /// ich počet (úroveň sa nemení); priechod nebeží = `None`.
    pub fn pokus_pri_priechode(cesta: &Path, zije: impl Fn(u32) -> bool) -> Option<u32> {
        let (pid, n) = citaj_znacku(cesta).filter(|&(pid, _)| zije(pid))?;
        let n = n.saturating_add(1);
        zapis_znacku(cesta, pid, n).ok()?;
        Some(n)
    }

    /// Proces s PID ešte žije (`/proc/<pid>`).
    fn proces_zije(pid: u32) -> bool {
        Path::new(&format!("/proc/{pid}")).exists()
    }

    /// Spoločná úroveň zo súboru; súbor nie je alebo nečitateľný = `None`.
    pub fn citaj_spolocnu(cesta: &Path) -> Option<Hlasitost> {
        std::fs::read_to_string(cesta).ok().and_then(|t| Hlasitost::z_textu(&t))
    }

    /// Zapíše spoločnú úroveň (nový súbor vedľa a premenovanie).
    pub fn zapis_spolocnu(cesta: &Path, h: Hlasitost) -> io::Result<()> {
        if let Some(p) = cesta.parent() {
            std::fs::create_dir_all(p)?;
        }
        let novy = cesta.with_extension("novy");
        std::fs::write(&novy, h.text())?;
        std::fs::rename(&novy, cesta)
    }

    /// Úroveň zo slotu v priečinku (`DOMOV/`); nič uložené = `None`.
    pub(crate) fn citaj_z(priecinok: &Path) -> io::Result<Option<Hlasitost>> {
        let obsah = crate::s3::citaj_slot(priecinok, SLOT)?;
        Ok(obsah.and_then(|b| Hlasitost::z_textu(&String::from_utf8_lossy(&b))))
    }

    /// Uloží úroveň do staršieho slotu (`fsync`).
    pub(crate) fn uloz_do(priecinok: &Path, h: Hlasitost) -> io::Result<()> {
        crate::s3::zapis_slot(priecinok, SLOT, h.text().as_bytes()).map(|_| ())
    }

    /// Úroveň Domova (po prvom kroku alebo z karty) a vlákno ukladania na kartu.
    static STAV_DOMOVA: Mutex<Option<Hlasitost>> = Mutex::new(None);
    type Ukladanie = (mpsc::Sender<Hlasitost>, std::thread::JoinHandle<()>);
    static UKLADANIE: Mutex<Option<Ukladanie>> = Mutex::new(None);
    /// chyba spoločného súboru už v zázname (raz za proces)
    static CHYBA_SUBORU: AtomicBool = AtomicBool::new(false);

    fn zapis_alebo_hlas(h: Hlasitost) {
        if let Err(e) = zapis_spolocnu(Path::new(SUBOR), h)
            && !CHYBA_SUBORU.swap(true, Ordering::Relaxed)
        {
            println!("TV hlasitosť: spoločný súbor sa nezapísal ({e}) – prehrávač hlasitosť nezmení");
        }
    }

    /// Domov (vlákno vstupu od KLÍČA): riadok `HLASITOST hore|dole|ticho` – nová úroveň do spoločného súboru
    /// (prehrávač ju použije do 0,2 s, počuť ju po dohraní buffra ALSA) a na uloženie. `false` = iný riadok.
    pub fn riadok_domova(r: &str) -> bool {
        let Some(k) = krok_z_riadku(r) else { return false };
        // H239: priechod do TV – softvérová hlasitosť na tok nemá vplyv, úroveň ostáva (film s PCM po ňom by inak
        // hral inak hlasno); prehrávač ukáže „Hlasitosť nastavíte ovládačom TV“
        if let Some(n) = pokus_pri_priechode(Path::new(SUBOR_PRIECHODU), proces_zije) {
            if n == 1 {
                println!(
                    "TV hlasitosť: zvuk ide priechodom do TV – softvérová hlasitosť vypnutá (ovládač TV)"
                );
            }
            return true;
        }
        let h = {
            let mut s = STAV_DOMOVA.lock().unwrap_or_else(|e| e.into_inner());
            let h = s.or_else(|| citaj_spolocnu(Path::new(SUBOR))).unwrap_or_default().krok(k);
            *s = Some(h);
            zapis_alebo_hlas(h);
            h
        };
        if let Some((tx, _)) = UKLADANIE.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = tx.send(h);
        }
        true
    }

    /// **Fronta C bod 4:** úroveň Domova po poslednom kroku (pre ukazovateľ hlasitosti na obrazovke); `None` = ešte
    /// žiadny krok (alebo zvuk ide priechodom do TV – tam softvérová hlasitosť neplatí).
    pub fn uroven_domova() -> Option<Hlasitost> {
        *STAV_DOMOVA.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Domov pri štarte: vlákno `hlasitost` prečíta úroveň z karty (mimo štartu Domova) – keď spoločný súbor ešte
    /// nie je (prvý Domov po zapnutí krabičky), dá ju prehrávačom – a potom ukladá zmeny na kartu 5 s po
    /// poslednej.
    pub fn spusti_domov(karta: Option<KartaDomova>) {
        let (tx, rx) = mpsc::channel();
        match std::thread::Builder::new().name("hlasitost".into()).spawn(move || ukladanie(karta, rx)) {
            Ok(j) => *UKLADANIE.lock().unwrap_or_else(|e| e.into_inner()) = Some((tx, j)),
            Err(e) => println!("TV hlasitosť: vlákno ukladania sa nespustilo ({e}) – úroveň sa neuloží"),
        }
    }

    fn ukladanie(karta: Option<KartaDomova>, rx: mpsc::Receiver<Hlasitost>) {
        ukladanie_s(karta.as_ref(), &rx, ULOZ_PO, &mut |h| {
            let mut s = STAV_DOMOVA.lock().unwrap_or_else(|e| e.into_inner());
            let pouzit = s.is_none() && citaj_spolocnu(Path::new(SUBOR)).is_none();
            if pouzit {
                *s = Some(h);
                zapis_alebo_hlas(h);
            }
            pouzit
        });
    }

    /// Slučka vlákna `hlasitost`: úroveň z karty (`pouzi` – len keď ju ešte nikto nezmenil), potom ukladanie zmien po
    /// `pokoj`. **H489:** zaneprázdnená karta nie je „nič uložené“ – úroveň sa prečíta, keď sa uvoľní, a zmena, ktorá
    /// sa nedala uložiť, sa uloží neskôr (riedke pokusy, bez nich vlákno spí na kanáli).
    pub(crate) fn ukladanie_s(
        karta: Option<&impl MiestoS3>,
        rx: &mpsc::Receiver<Hlasitost>,
        pokoj: Duration,
        pouzi: &mut dyn FnMut(Hlasitost) -> bool,
    ) {
        let mut ulozena: Option<Hlasitost> = None;
        let mut neprecitana = karta.is_some();
        let mut neulozena: Option<Hlasitost> = None;
        let mut pokusov = 0;
        loop {
            if neprecitana && let Some(k) = karta {
                match k.otvor().and_then(|o| citaj_z(o.priecinok())) {
                    Ok(h) => {
                        (neprecitana, ulozena) = (false, h);
                        if let Some(h) = h.filter(|&h| pouzi(h)) {
                            println!("TV hlasitosť: záloha softvér {} – z karty", h.popis());
                        }
                    }
                    Err(e) => {
                        if pokusov == 0 {
                            println!("TV hlasitosť: karta sa nedá čítať ({e}) – skúsi sa znova");
                        }
                        neprecitana = crate::karta_pripojenie::je_zaneprazdnena(&e);
                    }
                }
            }
            if let Some(h) = neulozena.take().filter(|&h| ulozena != Some(h)) {
                match karta.map(|k| k.otvor().and_then(|o| uloz_do(o.priecinok(), h))) {
                    Some(Ok(())) => {
                        println!("TV hlasitosť: záloha softvér {} – uložená", h.popis());
                        ulozena = Some(h);
                    }
                    Some(Err(e)) => {
                        println!("TV hlasitosť: záloha softvér {} – neuložená ({e})", h.popis());
                        neulozena = crate::karta_pripojenie::je_zaneprazdnena(&e).then_some(h);
                    }
                    None => {
                        println!(
                            "TV hlasitosť: záloha softvér {} – karta nedostupná, platí do reštartu",
                            h.popis()
                        );
                        ulozena = Some(h);
                    }
                }
            }
            let mut h = if neprecitana || neulozena.is_some() {
                match rx.recv_timeout(crate::karta_pripojenie::dalsi_pokus(pokusov)) {
                    Ok(h) => h,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        pokusov += 1;
                        continue;
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            } else {
                pokusov = 0;
                let Ok(h) = rx.recv() else { return };
                h
            };
            // pokoj od poslednej zmeny (alebo koniec Domova – uložiť hneď)
            while let Ok(n) = rx.recv_timeout(pokoj) {
                h = n;
            }
            neulozena = Some(h);
        }
    }

    /// Koniec Domova: čakajúca zmena sa uloží hneď (najviac 2 s – zaseknutá karta nesmie zdržať koniec).
    pub fn dokonci_domov() {
        let u = UKLADANIE.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some((tx, j)) = u {
            drop(tx);
            let t = Instant::now();
            while !j.is_finished() && t.elapsed() < Duration::from_secs(2) {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }

    /// Zisk softvérovej hlasitosti v prehrávači (`zvuk::film::PrudZvuku`): spoločný súbor číta najviac raz za
    /// 0,2 s. `None` = 0 dB (zvuk bez zmeny a bez kópie) – aj keď súbor nie je (softvérovú hlasitosť nikto
    /// nemenil, napr. hlasitosť ide cez CEC).
    #[derive(Debug, Default)]
    pub struct ZiskPrehravaca {
        precitane: Option<Instant>,
        zisk: Option<u32>,
        /// H239: značka priechodu prečítaná naposledy (stlačenia hlasitosti počas priechodu)
        priechod: (Option<Instant>, Option<u32>),
    }

    impl ZiskPrehravaca {
        pub fn zisk(&mut self, teraz: Instant) -> Option<u32> {
            if self.precitane.is_none_or(|t| teraz.saturating_duration_since(t) >= OBNOVA_ZISKU) {
                self.precitane = Some(teraz);
                self.zisk = zisk_zo_suboru(Path::new(SUBOR));
            }
            self.zisk
        }

        /// **H239:** stlačenia hlasitosti počas priechodu zo značky (najviac raz za 0,2 s); značka nie je = `None`.
        pub fn pokusov_priechodu(&mut self, teraz: Instant) -> Option<u32> {
            if self.priechod.0.is_none_or(|t| teraz.saturating_duration_since(t) >= OBNOVA_ZISKU) {
                self.priechod = (Some(teraz), citaj_znacku(Path::new(SUBOR_PRIECHODU)).map(|z| z.1));
            }
            self.priechod.1
        }
    }

    /// Zisk Q16 zo spoločného súboru; 0 dB alebo súbor nie je = `None`.
    pub(crate) fn zisk_zo_suboru(cesta: &Path) -> Option<u32> {
        citaj_spolocnu(cesta).map(Hlasitost::zisk_q16).filter(|&g| g < JEDNOTKA)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::cec::{AckHlasitosti, ZvukCec};

    #[test]
    fn klavesy_a_riadky_h73() {
        assert_eq!(Krok::z_klavesu(115), Some(Krok::Hore), "KEY_VOLUMEUP");
        assert_eq!(Krok::z_klavesu(114), Some(Krok::Dole), "KEY_VOLUMEDOWN");
        assert_eq!(Krok::z_klavesu(113), Some(Krok::Ticho), "KEY_MUTE");
        assert_eq!(Krok::z_klavesu(103), None, "šípka nie je hlasitosť");
        assert_eq!([Krok::Hore, Krok::Dole, Krok::Ticho].map(Krok::kod_cec), [0x41, 0x42, 0x43]);
        for k in [Krok::Hore, Krok::Dole, Krok::Ticho] {
            assert_eq!(krok_z_riadku(&riadok_domovu(k)), Some(k));
        }
        assert_eq!(riadok_domovu(Krok::Dole), "HLASITOST dole");
        assert_eq!(krok_z_riadku("HLASITOST hore\n"), Some(Krok::Hore));
        assert_eq!(krok_z_riadku("HLASITOST 5"), None);
        assert_eq!(krok_z_riadku("KLAVES 115"), None);
    }

    /// Voľba cieľa: AV prijímač len pri zapnutom System Audio Mode, inak televízor; odmietnutie → ďalšia cesta.
    #[test]
    fn volba_ciela_av_prijimac_alebo_tv_h73() {
        let z = |f: fn(&mut ZvukCec)| {
            let mut z = ZvukCec::default();
            f(&mut z);
            Some((true, z))
        };
        assert_eq!(cesta(None), Cesta::Softver(PrecoSoftver::BezCec));
        assert_eq!(cesta(Some((false, ZvukCec::default()))), Cesta::Softver(PrecoSoftver::BezTelevizora));
        assert_eq!(cesta(z(|_| {})), Cesta::CecTv(PrecoTv::Nezistene));
        assert_eq!(
            cesta(z(|z| {
                z.av_pritomny = Some(true);
                z.av_rezim = Some(true);
            })),
            Cesta::CecAv
        );
        // System Audio Mode zapnutý (prišiel od prijímača) stačí
        assert_eq!(cesta(z(|z| z.av_rezim = Some(true))), Cesta::CecAv);
        assert_eq!(
            cesta(z(|z| {
                z.av_pritomny = Some(true);
                z.av_rezim = Some(false);
            })),
            Cesta::CecTv(PrecoTv::ZvukZTv)
        );
        assert_eq!(
            cesta(z(|z| {
                z.av_pritomny = Some(false);
                z.av_rezim = Some(false);
            })),
            Cesta::CecTv(PrecoTv::AvNieJe)
        );
        // prijímač odmietol → televízor; televízor odmietol → softvér
        assert_eq!(
            cesta(z(|z| {
                z.av_rezim = Some(true);
                z.odmietol_av = true;
            })),
            Cesta::CecTv(PrecoTv::AvOdmietol)
        );
        assert_eq!(cesta(z(|z| z.odmietol_tv = true)), Cesta::Softver(PrecoSoftver::TvOdmietol));
        // prijímač s System Audio Mode berie hlasitosť, aj keď ju televízor odmietol
        assert_eq!(
            cesta(z(|z| {
                z.av_rezim = Some(true);
                z.odmietol_tv = true;
            })),
            Cesta::CecAv
        );
    }

    /// Podržané + a − sa opakuje najviac raz za 250 ms; stlmiť sa neopakuje; stlačenie ide vždy.
    #[test]
    fn opakovanie_pri_podrzani_h73() {
        let t0 = Instant::now();
        let t = |ms: u64| t0 + Duration::from_millis(ms);
        let mut r = RiadenieHlasitosti::default();
        assert!(r.prijmi(Krok::Hore, false, t(0)));
        // IR (rc-core): opakovania po 125 ms – prejde každé druhé
        let preslo: Vec<u64> =
            (1..=8).map(|i| 125 * i).filter(|&ms| r.prijmi(Krok::Hore, true, t(ms))).collect();
        assert_eq!(preslo, vec![250, 500, 750, 1000]);
        // klávesnica (33 ms) – tiež ≤ 4 za sekundu
        let mut r = RiadenieHlasitosti::default();
        assert!(r.prijmi(Krok::Dole, false, t(0)));
        let n = (1..=30).filter(|i| r.prijmi(Krok::Dole, true, t(250 + 33 * i))).count();
        assert_eq!(n, 4);
        // stlačenie hneď po kroku ide (nové stlačenie, nie opakovanie)
        assert!(r.prijmi(Krok::Dole, false, t(1300)));
        assert!(r.prijmi(Krok::Hore, false, t(1310)));
        // stlmiť: stlačenie áno, opakovanie nie
        assert!(r.prijmi(Krok::Ticho, false, t(2000)));
        assert!(!r.prijmi(Krok::Ticho, true, t(2500)));
        assert!(!r.prijmi(Krok::Ticho, true, t(3000)));
        // H70: rýchle dvojité − ovládača X96 (NEC) – druhé stlačenie zlúčené jadrom ide, opakovanie jadra po ňom
        // (rc-core 500 ms od prvého) 450 ms nie; iné tlačidlo a neskoršie držanie áno
        let mut r = RiadenieHlasitosti::default();
        assert!(r.prijmi(Krok::Dole, false, t(0)));
        r.zlucene(Krok::Dole, t(300));
        assert!(r.prijmi(Krok::Dole, false, t(300)));
        assert!(!r.prijmi(Krok::Dole, true, t(625)));
        assert!(r.prijmi(Krok::Hore, true, t(700)));
        assert!(r.prijmi(Krok::Dole, true, t(760)));
    }

    /// Simulovaná zbernica CEC: zapisuje rámce a odpovedá ako televízor a AV prijímač (ACK, NACK, `<Feature
    /// Abort>`, System Audio Mode) – výsledky idú cez tie isté čisté funkcie ako na krabičke
    /// (`cec::zvuk_z_odoslania`, `cec::zvuk_zo_spravy`).
    #[derive(Default)]
    struct SimCec {
        bez_adresy: bool,
        z: ZvukCec,
        /// televízor / AV prijímač na zbernici (potvrdzujú)
        tv: bool,
        av: bool,
        /// AV prijímač hrá zvuk (System Audio Mode)
        av_hra: bool,
        /// televízor hlasitosť odmietne (`<Feature Abort>` [0x44][Refused])
        tv_odmieta: bool,
        ramce: Vec<Vec<u8>>,
        vysledky: Vec<(u8, AckHlasitosti)>,
    }

    const JA: u8 = 4;

    impl SimCec {
        fn posli(&mut self, r: Vec<u8>) {
            use crate::cec::{AUDIO_SYSTEM, OdoslanieZvuku, TV};
            let komu = r[0] & 0xF;
            let je = (komu == TV && self.tv) || (komu == AUDIO_SYSTEM && self.av);
            // tx_status jadra: OK, alebo NACK + MAX_RETRIES
            match crate::cec::zvuk_z_odoslania(&mut self.z, &r, if je { 0x01 } else { 0x24 }) {
                OdoslanieZvuku::Hlasitost(k, a) => self.vysledky.push((k, a)),
                OdoslanieZvuku::AvNieJe | OdoslanieZvuku::Nic => {}
            }
            let odpoved = match (komu, r[1]) {
                (TV, 0x44) if self.tv && self.tv_odmieta => Some(vec![TV << 4 | JA, 0x00, 0x44, 0x04]),
                (AUDIO_SYSTEM, 0x7D) if self.av => {
                    Some(vec![AUDIO_SYSTEM << 4 | JA, 0x7E, u8::from(self.av_hra)])
                }
                _ => None,
            };
            if let Some(o) = odpoved
                && let Some(v) = crate::cec::zvuk_zo_spravy(&mut self.z, &o, JA)
            {
                self.vysledky.push(v);
            }
            self.ramce.push(r);
        }
    }

    impl ZbernicaHlasitosti for SimCec {
        fn ma_adresu(&self) -> bool {
            !self.bez_adresy
        }
        fn stav_zvuku(&self) -> ZvukCec {
            self.z
        }
        fn stlac(&mut self, komu: u8, kod: u8, drzat: bool) -> bool {
            self.posli(crate::cec::stlac_tlacidlo(JA, komu, kod));
            if !drzat {
                self.posli(crate::cec::pust_tlacidlo(JA, komu));
            }
            // ako `cec::Cec::hlasitost`: po prvom kroku otázka AV prijímaču
            if !self.z.opytane {
                self.z.opytane = true;
                self.posli(crate::cec::otazka_zvuku(JA));
            }
            true
        }
        fn pust(&mut self, komu: u8) -> bool {
            self.posli(crate::cec::pust_tlacidlo(JA, komu));
            true
        }
    }

    /// Krok ovládača cez simulovanú zbernicu: vykonaj, potom výsledky (ACK…) ako v správcovi systému. Vráti
    /// riadky denníka; `domov` dostane riadky softvérovej hlasitosti.
    fn krok(
        r: &mut RiadenieHlasitosti,
        sim: &mut SimCec,
        k: Krok,
        opakovanie: bool,
        t: Instant,
        domov: &mut Vec<String>,
    ) -> Vec<String> {
        let mut riadky = Vec::new();
        if r.prijmi(k, opakovanie, t) {
            riadky.extend(vykonaj(r, k, opakovanie, Some(&mut *sim), &mut |kr| {
                domov.push(riadok_domovu(kr));
                true
            }));
        }
        for (komu, ack) in std::mem::take(&mut sim.vysledky) {
            riadky.extend(r.vysledok(komu, ack, t, sim, &mut |kr| {
                domov.push(riadok_domovu(kr));
                true
            }));
        }
        riadky
    }

    /// Voľba cieľa podľa odpovedí na simulovanej zbernici: televízor, AV prijímač, NACK a odmietnutie → záloha.
    #[test]
    fn simulovany_cec_ciel_a_zaloha_h73() {
        let t0 = Instant::now();
        let t = |ms: u64| t0 + Duration::from_millis(ms);
        // 1) len televízor, potvrdzuje: + = Pressed [0x41] a hneď Released; otázka AV prijímaču bez ACK
        let (mut r, mut domov) = (RiadenieHlasitosti::default(), Vec::new());
        let mut sim = SimCec { tv: true, ..Default::default() };
        let riadky = krok(&mut r, &mut sim, Krok::Hore, false, t(0), &mut domov);
        assert_eq!(sim.ramce, vec![vec![0x40, 0x44, 0x41], vec![0x40, 0x45], vec![0x45, 0x7D]]);
        assert_eq!(riadky, vec!["TV hlasitosť: CEC→0 ACK ano (AV prijímač nie je)".to_string()]);
        // ďalšie kroky: − a stlmiť; rovnaký výsledok sa do denníka neopakuje
        sim.ramce.clear();
        assert!(krok(&mut r, &mut sim, Krok::Dole, false, t(1000), &mut domov).is_empty());
        assert!(krok(&mut r, &mut sim, Krok::Ticho, false, t(2000), &mut domov).is_empty());
        assert_eq!(
            sim.ramce,
            vec![vec![0x40, 0x44, 0x42], vec![0x40, 0x45], vec![0x40, 0x44, 0x43], vec![0x40, 0x45]]
        );
        assert!(domov.is_empty(), "softvér nič");

        // 2) AV prijímač hrá zvuk (System Audio Mode): prvý krok ešte televízoru, potom prijímaču (5)
        let (mut r, mut domov) = (RiadenieHlasitosti::default(), Vec::new());
        let mut sim = SimCec { tv: true, av: true, av_hra: true, ..Default::default() };
        krok(&mut r, &mut sim, Krok::Hore, false, t(0), &mut domov);
        sim.ramce.clear();
        let riadky = krok(&mut r, &mut sim, Krok::Hore, false, t(1000), &mut domov);
        assert_eq!(sim.ramce, vec![vec![0x45, 0x44, 0x41], vec![0x45, 0x45]]);
        assert_eq!(riadky, vec!["TV hlasitosť: CEC→5 ACK ano".to_string()]);
        // AV prijímač je, ale zvuk hrá televízor → televízor
        let mut sim = SimCec { tv: true, av: true, ..Default::default() };
        let mut r = RiadenieHlasitosti::default();
        let riadky = krok(&mut r, &mut sim, Krok::Dole, false, t(0), &mut domov);
        assert_eq!(
            riadky,
            vec!["TV hlasitosť: CEC→0 ACK ano (AV prijímač je, zvuk hrá televízor)".to_string()]
        );
        sim.ramce.clear();
        assert!(krok(&mut r, &mut sim, Krok::Dole, false, t(1000), &mut domov).is_empty());
        assert_eq!(sim.ramce, vec![vec![0x40, 0x44, 0x42], vec![0x40, 0x45]]);

        // 3) AV prijímač s System Audio Mode zmizol (NACK) → ten istý krok hneď televízoru
        let mut sim = SimCec { tv: true, ..Default::default() };
        sim.z.av_rezim = Some(true);
        sim.z.opytane = true;
        let mut r = RiadenieHlasitosti::default();
        let riadky = krok(&mut r, &mut sim, Krok::Hore, false, t(0), &mut domov);
        assert_eq!(
            sim.ramce,
            vec![vec![0x45, 0x44, 0x41], vec![0x45, 0x45], vec![0x40, 0x44, 0x41], vec![0x40, 0x45]]
        );
        assert_eq!(riadky[0], "TV hlasitosť: CEC→5 ACK nie · záloha CEC→0");
        assert!(domov.is_empty());

        // 4) televízor neodpovedá (NACK) → softvér: ten istý krok Domovu, ďalšie už bez CEC
        let (mut r, mut domov) = (RiadenieHlasitosti::default(), Vec::new());
        let mut sim = SimCec::default();
        let riadky = krok(&mut r, &mut sim, Krok::Dole, false, t(0), &mut domov);
        assert_eq!(riadky, vec!["TV hlasitosť: CEC→0 ACK nie · záloha softvér".to_string()]);
        assert_eq!(domov, vec!["HLASITOST dole".to_string()]);
        sim.ramce.clear();
        assert!(krok(&mut r, &mut sim, Krok::Dole, false, t(1000), &mut domov).is_empty());
        assert!(sim.ramce.is_empty(), "na zbernicu už nič");
        assert_eq!(domov.len(), 2);

        // 5) televízor potvrdí (ACK), ale odmietne (Feature Abort – príde neskôr) → softvér
        let (mut r, mut domov) = (RiadenieHlasitosti::default(), Vec::new());
        let mut sim = SimCec { tv: true, tv_odmieta: true, ..Default::default() };
        let riadky = krok(&mut r, &mut sim, Krok::Ticho, false, t(0), &mut domov);
        assert_eq!(
            riadky,
            vec![
                "TV hlasitosť: CEC→0 ACK ano".to_string(),
                "TV hlasitosť: CEC→0 ACK ano, odmietnuté (Feature Abort) · záloha softvér".to_string(),
            ]
        );
        assert_eq!(domov, vec!["HLASITOST ticho".to_string()]);

        // 6) bez CEC a bez adresy – rovno softvér
        let (mut r, mut domov) = (RiadenieHlasitosti::default(), Vec::new());
        let riadok = vykonaj(&mut r, Krok::Hore, false, None::<&mut SimCec>, &mut |k| {
            domov.push(riadok_domovu(k));
            true
        });
        assert_eq!(
            riadok.as_deref(),
            Some("TV hlasitosť: bez CEC (adaptér nie je alebo cec=nie) · záloha softvér")
        );
        let mut sim = SimCec { bez_adresy: true, ..Default::default() };
        let riadok = vykonaj(&mut r, Krok::Hore, false, Some(&mut sim), &mut |_| false);
        assert_eq!(
            riadok.as_deref(),
            Some(
                "TV hlasitosť: CEC bez adresy (televízor nepripojený alebo bez CEC) · záloha softvér – Domov nebeží, \
                 hlasitosť sa nezmení"
            )
        );
        assert!(sim.ramce.is_empty());
        assert_eq!(domov, vec!["HLASITOST hore".to_string()]);

        // 7) SKLENIK.TXT hlasitost_cec=nie – aj s televízorom len softvér, na zbernicu nič
        let (mut r, mut domov) = (RiadenieHlasitosti::new(false), Vec::new());
        let mut sim = SimCec { tv: true, ..Default::default() };
        let riadky = krok(&mut r, &mut sim, Krok::Dole, false, t(0), &mut domov);
        assert_eq!(
            riadky,
            vec!["TV hlasitosť: CEC vypnuté (SKLENIK.TXT hlasitost_cec=nie) · záloha softvér".to_string()]
        );
        assert!(sim.ramce.is_empty());
        assert_eq!(domov, vec!["HLASITOST dole".to_string()]);
        assert!(!RiadenieHlasitosti::new(true).bez_cec);
    }

    /// Podržané + podľa normy: stlačenie = Pressed a Released, opakovanie len Pressed (≥ 250 ms, ≤ 450 ms),
    /// Released až po pustení. Stlmiť sa neopakuje.
    #[test]
    fn podrzane_tlacidlo_na_zbernici_h73() {
        let t0 = Instant::now();
        let t = |ms: u64| t0 + Duration::from_millis(ms);
        let (mut r, mut domov) = (RiadenieHlasitosti::default(), Vec::new());
        let mut sim = SimCec { tv: true, ..Default::default() };
        sim.z.opytane = true;
        krok(&mut r, &mut sim, Krok::Hore, false, t(0), &mut domov);
        // IR: prvé opakovanie po 500 ms, potom každých 125 ms – na zbernicu každé druhé
        for ms in [500, 625, 750, 875, 1000] {
            krok(&mut r, &mut sim, Krok::Hore, true, t(ms), &mut domov);
        }
        r.pustenie(Some(&mut sim));
        let (p, u) = (vec![0x40, 0x44, 0x41], vec![0x40, 0x45]);
        assert_eq!(sim.ramce, vec![p.clone(), u.clone(), p.clone(), p.clone(), p.clone(), u.clone()]);
        // pustenie bez podržania nič nepošle
        sim.ramce.clear();
        r.pustenie(Some(&mut sim));
        krok(&mut r, &mut sim, Krok::Ticho, false, t(2000), &mut domov);
        krok(&mut r, &mut sim, Krok::Ticho, true, t(2600), &mut domov);
        r.pustenie(Some(&mut sim));
        assert_eq!(sim.ramce, vec![vec![0x40, 0x44, 0x43], u.clone()]);
        // podržané a cesta sa zmení (televízor prestal odpovedať) – softvér, Released sa už neposiela
        sim.ramce.clear();
        krok(&mut r, &mut sim, Krok::Dole, false, t(3000), &mut domov);
        sim.tv = false;
        krok(&mut r, &mut sim, Krok::Dole, true, t(3500), &mut domov);
        assert_eq!(domov, vec!["HLASITOST dole".to_string()], "NACK – krok zopakovaný softvérom");
        krok(&mut r, &mut sim, Krok::Dole, true, t(3750), &mut domov);
        r.pustenie(Some(&mut sim));
        assert_eq!(domov.len(), 2);
        assert_eq!(sim.ramce, vec![vec![0x40, 0x44, 0x42], u.clone(), vec![0x40, 0x44, 0x42]]);
    }

    /// Zopakovanie po odmietnutí len raz a len čerstvého kroku; denník najviac 20 riadkov za beh.
    #[test]
    fn zopakovanie_a_limit_dennika_h73() {
        let t0 = Instant::now();
        let mut r = RiadenieHlasitosti::default();
        assert_eq!(r.na_zopakovanie(t0), None);
        assert!(r.prijmi(Krok::Dole, false, t0));
        assert_eq!(r.na_zopakovanie(t0 + Duration::from_millis(400)), Some(Krok::Dole));
        assert_eq!(r.na_zopakovanie(t0 + Duration::from_millis(500)), None, "raz");
        assert!(r.prijmi(Krok::Hore, false, t0));
        assert_eq!(r.na_zopakovanie(t0 + Duration::from_secs(3)), None, "staré odmietnutie");
        let mut r = RiadenieHlasitosti::default();
        let n = (0..30).filter_map(|i| r.zapis(format!("riadok {}", i % 2))).count();
        assert_eq!(n, usize::from(NAJVIAC_RIADKOV));
        assert_eq!(r.zapis("riadok 1".into()), None);
    }

    #[test]
    fn uroven_a_kroky_h73() {
        let h = Hlasitost::default();
        assert_eq!((h.uroven, h.ticho, h.zisk_q16()), (NAJVIAC, false, 65_536), "predvolené 0 dB");
        assert_eq!(h.krok(Krok::Hore), h, "nad najvyššiu nie");
        let h = h.krok(Krok::Dole).krok(Krok::Dole).krok(Krok::Dole);
        assert_eq!((h.uroven, h.zisk_q16()), (27, 32_768), "−6 dB = polovica");
        assert_eq!(h.popis(), "90 % (27/30, −6 dB)");
        let m = h.krok(Krok::Ticho);
        assert_eq!((m.uroven, m.ticho, m.zisk_q16()), (27, true, 0));
        assert_eq!(m.popis(), "stlmené (90 %)");
        assert_eq!(m.krok(Krok::Ticho), h, "stlmiť znova = späť");
        // + alebo − pri stlmení zruší stlmenie a posunie
        assert_eq!(m.krok(Krok::Hore), Hlasitost { uroven: 28, ticho: false });
        assert_eq!(m.krok(Krok::Dole), Hlasitost { uroven: 26, ticho: false });
        // dole po nulu (ticho), nie pod ňu
        let mut h = Hlasitost::default();
        for _ in 0..40 {
            h = h.krok(Krok::Dole);
        }
        assert_eq!((h.uroven, h.zisk_q16()), (0, 0));
        assert_eq!(h.popis(), "0 % (ticho)");
        // zisky: tretiny kroku 6 dB, celé tretiny posunom; klesajú prísne
        let zisky: Vec<u32> =
            (0..=NAJVIAC).map(|u| Hlasitost { uroven: u, ticho: false }.zisk_q16()).collect();
        assert_eq!(&zisky[27..], &[32_768, 41_285, 52_016, 65_536]);
        assert_eq!(zisky[24], 16_384, "−12 dB = štvrtina");
        assert_eq!(zisky[1], 80, "29 krokov pod najvyššou: 41 285 >> 9 ≈ −58 dB");
        assert_eq!(zisky[3], 128, "27 krokov = 2^−9");
        assert!(zisky.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(Hlasitost { uroven: 24, ticho: false }.popis(), "80 % (24/30, −12 dB)");
        assert_eq!(Hlasitost::default().popis(), "100 % (0 dB)");
        assert_eq!(Hlasitost { uroven: 1, ticho: false }.percent(), 3);
    }

    /// Zoslabenie PCM bit po bite: −6 dB = presne polovica, stlmenie = nuly, zaokrúhlenie polovicou nahor.
    #[test]
    fn zoslabenie_pcm_bitovo_h73() {
        let pol = Hlasitost { uroven: 27, ticho: false }.zisk_q16();
        assert_eq!(zoslab_vzorku(1000, pol), 500);
        assert_eq!(zoslab_vzorku(-1000, pol), -500);
        assert_eq!(zoslab_vzorku(1001, pol), 501, "500,5 → 501");
        assert_eq!(zoslab_vzorku(-1001, pol), -500, "−500,5 → −500 (polovica nahor)");
        assert_eq!(zoslab_vzorku(i32::MAX, 65_536), i32::MAX, "0 dB bez zmeny");
        assert_eq!(zoslab_vzorku(i32::MIN, 65_536), i32::MIN);
        assert_eq!(zoslab_vzorku(i32::MIN, pol), i32::MIN / 2);
        // S16: rámec stereo [1000, −32768] → [500, −16384]
        let mut ciel = Vec::new();
        let data: Vec<u8> = [1000i16, -32768, 32767, -1].iter().flat_map(|v| v.to_le_bytes()).collect();
        zoslab_pcm(&data, true, pol, &mut ciel);
        let s16: Vec<i16> = ciel.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        assert_eq!(s16, vec![500, -16_384, 16_384, 0]);
        // S32 (24 bitov hore v slove, ako dáva jadro prehrávania – aj pre IEC 60958)
        let data: Vec<u8> =
            [0x7FFF_FF00i32, -0x1000_0000, 0x100].iter().flat_map(|v| v.to_le_bytes()).collect();
        zoslab_pcm(&data, false, pol, &mut ciel);
        let s32: Vec<i32> =
            ciel.chunks_exact(4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        assert_eq!(s32, vec![0x3FFF_FF80, -0x0800_0000, 0x80]);
        // −12 dB = štvrtina
        zoslab_pcm(&data, false, Hlasitost { uroven: 24, ticho: false }.zisk_q16(), &mut ciel);
        assert_eq!(i32::from_le_bytes([ciel[8], ciel[9], ciel[10], ciel[11]]), 0x40);
        // stlmené = samé nuly, dĺžka rovnaká; neúplná vzorka na konci sa vynechá
        zoslab_pcm(&[0x10, 0x27, 0xF0, 0xD8, 0x55], true, 0, &mut ciel);
        assert_eq!(ciel, vec![0, 0, 0, 0]);
    }

    /// Pamätanie: text spoločného súboru a slotu; nesprávny text sa nevezme.
    #[test]
    fn text_urovne_h73() {
        for h in [
            Hlasitost::default(),
            Hlasitost { uroven: 0, ticho: false },
            Hlasitost { uroven: 17, ticho: true },
        ] {
            assert_eq!(Hlasitost::z_textu(&h.text()), Some(h));
        }
        assert_eq!(Hlasitost { uroven: 24, ticho: true }.text(), "24 1\n");
        for zly in ["", "24", "31 0", "24 2", "-1 0", "24 0 x", "x 0"] {
            assert_eq!(Hlasitost::z_textu(zly), None, "{zly:?}");
        }
    }

    /// Pamätanie na karte (sloty s CRC) a spoločný súbor pre prehrávač – v dočasnom priečinku.
    #[cfg(target_pointer_width = "64")]
    #[test]
    fn pamatanie_na_karte_a_spolocny_subor_h73() {
        let p = std::env::temp_dir().join(format!("orchidea-h73-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        assert_eq!(citaj_z(&p).unwrap(), None, "nič uložené");
        uloz_do(&p, Hlasitost { uroven: 21, ticho: false }).unwrap();
        uloz_do(&p, Hlasitost { uroven: 22, ticho: true }).unwrap();
        assert_eq!(citaj_z(&p).unwrap(), Some(Hlasitost { uroven: 22, ticho: true }), "novší slot");
        // spoločný súbor: zápis cez premenovanie, prehrávač dostane zisk; 0 dB a chýbajúci súbor = bez zmeny
        let s = p.join("run").join("hlasitost");
        assert_eq!(zisk_zo_suboru(&s), None);
        zapis_spolocnu(&s, Hlasitost { uroven: 27, ticho: false }).unwrap();
        assert_eq!(citaj_spolocnu(&s), Some(Hlasitost { uroven: 27, ticho: false }));
        assert_eq!(zisk_zo_suboru(&s), Some(32_768));
        zapis_spolocnu(&s, Hlasitost { uroven: 27, ticho: true }).unwrap();
        assert_eq!(zisk_zo_suboru(&s), Some(0));
        zapis_spolocnu(&s, Hlasitost::default()).unwrap();
        assert_eq!(zisk_zo_suboru(&s), None);
        assert!(!s.with_extension("novy").exists());
        let _ = std::fs::remove_dir_all(&p);
    }

    /// **H489:** karta zaneprázdnená pri štarte Domova aj pri ukladaní – uložená úroveň sa prečíta dodatočne a zmena
    /// sa uloží, keď sa karta uvoľní.
    #[cfg(target_pointer_width = "64")]
    #[test]
    fn h489_uroven_z_karty_a_ulozenie_po_uvolneni_karty() {
        let k = crate::karta_pripojenie::skusobne_jadro::Karta::nova("hlasitost");
        let karta = crate::pocasie_domova::KartaDomova(k.oddiely());
        let stara = Hlasitost::default().krok(Krok::Dole).krok(Krok::Dole);
        let citaj = || citaj_z(&k.koren.join("p2/ORCHIDEA/NASTAVENIA/DOMOV")).unwrap();
        {
            use crate::s3::MiestoS3;
            uloz_do(karta.otvor().unwrap().priecinok(), stara).unwrap();
        }
        k.zaneprazdni(20);
        let (tx, rx) = std::sync::mpsc::channel();
        let (ptx, prx) = std::sync::mpsc::channel();
        let kv = karta.clone();
        let v = std::thread::spawn(move || {
            ukladanie_s(Some(&kv), &rx, Duration::from_millis(5), &mut |h| ptx.send(h).is_ok());
        });
        assert_eq!(prx.recv_timeout(Duration::from_secs(20)).expect("úroveň z karty dodatočne"), stara);
        k.zaneprazdni(20);
        let nova = stara.krok(Krok::Dole);
        tx.send(nova).unwrap();
        let od = Instant::now();
        while citaj() != Some(nova) {
            assert!(od.elapsed() < Duration::from_secs(20), "zmena sa neuložila");
            std::thread::sleep(Duration::from_millis(20));
        }
        drop(tx);
        v.join().unwrap();
    }

    /// **H239 – hlasitosť pri priechode:** značka živého prehrávača → Domov úroveň nemení, len počíta stlačenia
    /// (prehrávač ukáže „Hlasitosť nastavíte ovládačom TV“); bez značky alebo s mŕtvym procesom normálne.
    #[cfg(target_pointer_width = "64")]
    #[test]
    fn h239_hlasitost_pri_priechode() {
        let p = std::env::temp_dir().join(format!("orchidea-h239-hlasitost-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        let z = p.join("run").join("priechod");
        assert_eq!(pokus_pri_priechode(&z, |_| true), None, "priechod nebeží");
        znacka_priechodu(&z, 4321).unwrap();
        assert_eq!(pokus_pri_priechode(&z, |pid| pid == 4321), Some(1));
        assert_eq!(pokus_pri_priechode(&z, |pid| pid == 4321), Some(2));
        assert_eq!(std::fs::read_to_string(&z).unwrap(), "4321 2\n");
        assert_eq!(pokus_pri_priechode(&z, |_| false), None, "prehrávač spadol – značka neplatí");
        assert!(!z.with_extension("novy").exists());
        let _ = std::fs::remove_dir_all(&p);
    }
}

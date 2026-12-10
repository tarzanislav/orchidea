//! H67 – **Domov hneď po zapnutí, meranie až pri nečinnosti** (vlastník 7. 12. 2026, 18:57: „Má Domov nabehnúť hneď
//! po zapnutí a meranie bežať až vtedy, keď krabičku nepoužívaš? – áno“). Doteraz krabička po štarte (aj po reštarte
//! do novej aktualizácie) najprv 3–15 min merala – stavová obrazovka KLÍČA, skúšky videa, zvuku a HEVC, záverečný
//! záznam, film A6 30 s – a Domov ukázala až potom; vlastník čakal a nevedel, čo sa deje.
//!
//! Na TV krabičke s Domovom (`domov=ano`, proces 1, 64-bitový systém, nie server zberača – [`Rezim::Odlozene`]):
//! - **Domov hneď** po nevyhnutnom (sieť, karta s nastavením, štartér aktualizácie, ovládače, HYBRID.TXT); stavová
//!   obrazovka merača sa pri štarte neukáže. Potvrdenie novej verzie (R264) ide cez zberača ako doteraz – nečaká na
//!   meranie (`aktualizacia::pytat_sa`).
//! - **Meranie pri nečinnosti** – [`NECINNOST`] bez klávesu a bez filmu (rovnaká podmienka ako brána reštartu
//!   H44/H51) alebo [`NECINNOST_PO_VYPNUTI`] po vypnutí obrazu TV (Vypnúť na Domove, televízor zaspal, zhasnutie),
//!   len keď je čip pod cieľom strážcu (chladný systém). Meranie karty, záznamy, skúšky videa, zvuku a HEVC bežia na
//!   pozadí – Domov ostáva (kým sa skúša zvuk HDMI, obraz nie je vypnutý, len čierny – linka HDMI beží, R229); film
//!   A6 a tepelný pokus potrebujú obrazovku – Domov ju odovzdá (obraz do `/run`, H62) a po skúške sa vráti z pamäte.
//!   Skúška pri nečinnosti nie je činnosť – televízor sa kvôli nej cez CEC nebudí.
//! - **Kláves meranie preruší** – skúšky na pozadí skončia ([`prerusene`]), prehrávač filmu sa zastaví, tepelný pokus
//!   skončí, Domov sa vráti; čo nedobehlo, zopakuje sa pri ďalšej nečinnosti. Meranie raz po každom štarte; keď sa za
//!   [`BEZ_NECINNOSTI`] nečinnosť nenájde, riadok do denníka (nevadí).
//!
//! **H187 (O3, rozbor H184):** meranie nezačne v tej istej sekunde ako šetrič – nečinnosť musí trvať ešte
//! [`ODSTUP_MERANIA`] (11 min bez klávesu, 2 min po vypnutí obrazu) a šetrič na TV (ak je) aspoň [`ODSTUP_MERANIA`].
//! Dňa 9. 12. o 10:40:16 začali na 02 X96 meranie aj šetrič v tej istej sekunde a spúšťací USB kľúč sa pri prvom
//! prístupe merania stratil.
//!
//! Krabičky bez Domova (meracie, server zberača) a skúška v emulátore merajú po štarte ako doteraz
//! ([`Rezim::PoStarom`]). Stavový automat má čas zvonka – skúšky s falošnými hodinami a vstupom.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Nečinnosť pred meraním – 10 min bez klávesu (ako reštart do novej verzie, H44/H51).
pub const NECINNOST: Duration = Duration::from_secs(600);
/// Obraz TV vypnutý (Vypnúť, televízor zaspal, zhasnutie) – meranie už po minúte bez klávesu.
pub const NECINNOST_PO_VYPNUTI: Duration = Duration::from_secs(60);
/// **H187 (O3):** odstup merania – nečinnosť ([`NECINNOST`], [`NECINNOST_PO_VYPNUTI`]) ešte takto dlho a šetrič
/// na TV aspoň takto dlho; meranie (prvý veľký prístup ku kľúču) nezačne v tej istej sekunde ako šetrič.
pub const ODSTUP_MERANIA: Duration = Duration::from_secs(60);
/// Bez nečinnosti tak dlho – riadok do denníka (meranie stále čaká; nevadí).
pub const BEZ_NECINNOSTI: Duration = Duration::from_secs(24 * 3600);
/// Nastavenie z karty sa nenašlo ani do tejto doby po štarte – krabička meria po starom.
pub const ROZHODNUTIE_NAJNESKOR_S: f64 = 60.0;
/// Skúšky (video 20 s, zvuk 30 s, HEVC 90 s „po štarte“) pri nečinnosti od začiatku merania + tento posun – rovnaké
/// odstupy ako po štarte, kde samomeranie začína v 10. s.
pub const POSUN_SKUSOK_S: f64 = 10.0;

/// Kláves počas merania – skúšky na pozadí (video, zvuk, HEVC) skončia pri najbližšej kontrole.
static PRERUSENE: AtomicBool = AtomicBool::new(false);

/// Majú skúšky na pozadí skončiť (kláves počas merania pri nečinnosti)?
pub fn prerusene() -> bool {
    PRERUSENE.load(Ordering::Relaxed)
}

/// Skúšky na pozadí: `true` = skončiť (kláves), `false` = smú bežať (začiatok merania pri nečinnosti).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn nastav_prerusenie(prerusit: bool) {
    PRERUSENE.store(prerusit, Ordering::Relaxed);
}

/// Čakanie vo vlákne skúšky, ktoré kláves preruší – `false` = prerušené.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn pockaj(kolko: Duration) -> bool {
    let od = Instant::now();
    while od.elapsed() < kolko {
        if prerusene() {
            return false;
        }
        std::thread::sleep(kolko.saturating_sub(od.elapsed()).min(Duration::from_millis(500)));
    }
    !prerusene()
}

/// Kedy sa na tejto krabičke meria.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rezim {
    /// Nastavenie z karty ešte nie je (najviac [`ROZHODNUTIE_NAJNESKOR_S`]) – nič z merania sa nespúšťa.
    Nerozhodnuty,
    /// Po štarte ako doteraz (krabička bez Domova, server zberača, skúška v emulátore, 32-bitový systém).
    PoStarom,
    /// Domov hneď, meranie pri nečinnosti.
    Odlozene,
}

/// Režim merania: `tv_krabicka` = proces 1 na TV krabičke (nie skúška, nie len sledovanie, 64-bitový systém – Domov),
/// `domov_server` = (`domov=ano`, server zberača) z nastavenia karty, `None` = nastavenie ešte nie je.
pub fn rezim(tv_krabicka: bool, domov_server: Option<(bool, bool)>, hore_s: f64) -> Rezim {
    if !tv_krabicka {
        return Rezim::PoStarom;
    }
    match domov_server {
        Some((true, false)) => Rezim::Odlozene,
        Some(_) => Rezim::PoStarom,
        None if hore_s >= ROZHODNUTIE_NAJNESKOR_S => Rezim::PoStarom,
        None => Rezim::Nerozhodnuty,
    }
}

/// Čo hlavná slučka KLÍČA vie v tomto kroku.
#[derive(Debug, Clone, Copy)]
pub struct Necinnost {
    /// Od posledného klávesu, tlačidla ovládača TV alebo pripojenia zariadenia (`posledna_aktivita`).
    pub bez_klavesu: Duration,
    /// Obraz TV je vypnutý (Vypnúť na Domove, televízor zaspal, zhasnutie po nečinnosti).
    pub obraz_vypnuty: bool,
    /// Film v Domove alebo hybrid – krabička sa používa.
    pub pouziva_sa: bool,
    /// **H187 (O3):** šetrič (aj Čierna obrazovka) je na TV tak dlho; `None` = nie je.
    pub setric: Option<Duration>,
    /// Čip pod cieľom strážcu (alebo bez snímača).
    pub chladno: bool,
    /// Systém je pripravený (minúta po štarte, skúška pamäte hotová, prerušené skúšky dobehli).
    pub pripravene: bool,
    /// Všetko z merania je hotové (záznamy s HOTOVÉ, skúšky, film A6, tepelný pokus).
    pub hotovo: bool,
}

/// Zmena stavu merania – riadok do denníka (aj zberaču).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Udalost {
    /// Meranie začalo (`min` bez klávesu, `obraz_vypnuty` = spustil ho vypnutý obraz TV, `prerusene` = koľkokrát ho
    /// predtým prerušil kláves, `setric_s` = H187: koľko sekúnd už bol na TV šetrič).
    Spustene { min: u64, obraz_vypnuty: bool, prerusene: u32, setric_s: Option<u64> },
    /// Kláves počas merania (po `s` sekundách merania).
    Prerusene { s: u64 },
    /// Všetko hotové (`min` od prvého spustenia, `prerusene` = koľkokrát).
    Dokoncene { min: u64, prerusene: u32 },
    /// Meranie stále čaká – `hodin` bez nečinnosti.
    BezNecinnosti { hodin: u64 },
    /// Krabička je nečinná, ale čip je teplý – meranie počká (raz za čakanie).
    CakaNaChlad,
}

impl Udalost {
    /// Riadok do denníka.
    pub fn riadok(&self) -> String {
        match *self {
            Udalost::Spustene { min, obraz_vypnuty, prerusene, setric_s } => format!(
                "meranie spustené pri nečinnosti ({min} min bez klávesu{}{}){}",
                if obraz_vypnuty { ", obraz TV vypnutý" } else { "" },
                setric_s.map(|s| format!(", šetrič {s} s")).unwrap_or_default(),
                if prerusene > 0 {
                    format!(" – pokračuje po {prerusene}. prerušení")
                } else {
                    String::new()
                }
            ),
            Udalost::Prerusene { s } => format!(
                "meranie prerušené klávesom – Domov (po {s} s merania; čo nedobehlo, dokončí sa pri ďalšej nečinnosti)"
            ),
            Udalost::Dokoncene { min, prerusene } => {
                format!("meranie dokončené ({min} min od začiatku pri nečinnosti, prerušené {prerusene}×)")
            }
            Udalost::BezNecinnosti { hodin } => format!(
                "meranie po štarte stále odložené – {hodin} h bez nečinnosti (krabička sa používa, alebo je teplá); \
                 spustí sa pri najbližšej nečinnosti v chlade"
            ),
            Udalost::CakaNaChlad => {
                "meranie počká – krabička je nečinná, ale čip je nad cieľom strážcu (chladný \
                                     systém)"
                    .into()
            }
        }
    }
}

/// Riadok pri rozhodnutí na krabičke s Domovom.
pub const RIADOK_ODLOZENE: &str = "meranie po štarte odložené – Domov hneď (meranie pri nečinnosti: 10 min bez \
                                   klávesu alebo minúta po vypnutí obrazu TV, potom ešte minúta odstupu)";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Faza {
    /// Čaká na nečinnosť (od kedy – riadok po 24 h).
    Caka {
        od: Instant,
    },
    /// Meria (od kedy).
    Bezi {
        od: Instant,
    },
    Hotovo,
}

/// Odklad merania do nečinnosti (stavový automat s časom zvonka).
#[derive(Debug)]
pub struct OdkladMerania {
    rezim: Rezim,
    faza: Faza,
    /// Prvé spustenie merania (riadok „dokončené“).
    prve: Option<Instant>,
    prerusene: u32,
    /// Koľko riadkov „stále odložené“ (po 24 h) už bolo v tomto čakaní.
    hlasene_dni: u64,
    /// „Čaká na chlad“ už v tomto čakaní ohlásené.
    chlad_hlaseny: bool,
}

impl OdkladMerania {
    pub fn nove(teraz: Instant) -> OdkladMerania {
        OdkladMerania {
            rezim: Rezim::Nerozhodnuty,
            faza: Faza::Caka { od: teraz },
            prve: None,
            prerusene: 0,
            hlasene_dni: 0,
            chlad_hlaseny: false,
        }
    }

    /// Rozhodnutie o režime (platí prvé rozhodnuté). `Some(riadok)` do denníka, keď sa meranie odkladá.
    pub fn rozhodni(&mut self, r: Rezim, teraz: Instant) -> Option<&'static str> {
        if self.rezim != Rezim::Nerozhodnuty || r == Rezim::Nerozhodnuty {
            return None;
        }
        self.rezim = r;
        self.faza = Faza::Caka { od: teraz };
        (r == Rezim::Odlozene).then_some(RIADOK_ODLOZENE)
    }

    pub fn rozhodnute(&self) -> bool {
        self.rezim != Rezim::Nerozhodnuty
    }

    /// Domov hneď, meranie pri nečinnosti.
    pub fn odlozene(&self) -> bool {
        self.rezim == Rezim::Odlozene
    }

    /// Meranie pri nečinnosti práve beží.
    pub fn bezi(&self) -> bool {
        self.odlozene() && matches!(self.faza, Faza::Bezi { .. })
    }

    /// Smie začať samomeranie (záznamy)? Po starom hneď po rozhodnutí, pri odklade až pri nečinnosti.
    pub fn smie_merat(&self) -> bool {
        match self.rezim {
            Rezim::Nerozhodnuty => false,
            Rezim::PoStarom => true,
            Rezim::Odlozene => matches!(self.faza, Faza::Bezi { .. }),
        }
    }

    /// Ako dlho beží meranie pri nečinnosti (`None` = nebeží).
    pub fn od_zaciatku(&self, teraz: Instant) -> Option<Duration> {
        match self.faza {
            Faza::Bezi { od } if self.odlozene() => Some(teraz.saturating_duration_since(od)),
            _ => None,
        }
    }

    /// Hodiny skúšok (video od 20 s, zvuk od 30 s, HEVC od 90 s): po starom čas od štartu, pri odklade čas od začiatku
    /// merania pri nečinnosti + [`POSUN_SKUSOK_S`]; `None` = skúšky teraz nesmú začať.
    pub fn cas_skusok(&self, hore_s: f64, teraz: Instant) -> Option<f64> {
        match self.rezim {
            Rezim::Nerozhodnuty => None,
            Rezim::PoStarom => Some(hore_s),
            Rezim::Odlozene => self.od_zaciatku(teraz).map(|d| d.as_secs_f64() + POSUN_SKUSOK_S),
        }
    }

    /// Jeden krok hlavnej slučky – pri odklade spustí meranie pri nečinnosti, preruší ho klávesom, ukončí ho.
    pub fn krok(&mut self, n: &Necinnost, teraz: Instant) -> Option<Udalost> {
        if !self.odlozene() {
            return None;
        }
        match self.faza {
            Faza::Hotovo => None,
            _ if n.hotovo => {
                self.faza = Faza::Hotovo;
                let min = self.prve.map_or(0, |p| teraz.saturating_duration_since(p).as_secs() / 60);
                Some(Udalost::Dokoncene { min, prerusene: self.prerusene })
            }
            Faza::Caka { od } => {
                // H187 (O3): nečinnosť ešte ODSTUP_MERANIA a šetrič (ak je) aspoň toľko – nie v tej istej sekunde
                let necinna = !n.pouziva_sa
                    && (n.bez_klavesu >= NECINNOST + ODSTUP_MERANIA
                        || (n.obraz_vypnuty && n.bez_klavesu >= NECINNOST_PO_VYPNUTI + ODSTUP_MERANIA));
                let po_setrici = n.setric.is_none_or(|s| s >= ODSTUP_MERANIA);
                if necinna && po_setrici && n.pripravene && n.chladno {
                    self.faza = Faza::Bezi { od: teraz };
                    self.prve.get_or_insert(teraz);
                    self.chlad_hlaseny = false;
                    return Some(Udalost::Spustene {
                        min: n.bez_klavesu.as_secs() / 60,
                        obraz_vypnuty: n.obraz_vypnuty && n.bez_klavesu < NECINNOST + ODSTUP_MERANIA,
                        prerusene: self.prerusene,
                        setric_s: n.setric.map(|s| s.as_secs()),
                    });
                }
                if necinna && po_setrici && n.pripravene && !std::mem::replace(&mut self.chlad_hlaseny, true)
                {
                    return Some(Udalost::CakaNaChlad);
                }
                let caka = teraz.saturating_duration_since(od);
                let dni = caka.as_secs() / BEZ_NECINNOSTI.as_secs();
                if dni > self.hlasene_dni {
                    self.hlasene_dni = dni;
                    return Some(Udalost::BezNecinnosti { hodin: caka.as_secs() / 3600 });
                }
                None
            }
            Faza::Bezi { od } => {
                let trva = teraz.saturating_duration_since(od);
                // kláves (alebo film, hybrid) od začiatku merania – Domov má prednosť
                if n.pouziva_sa || n.bez_klavesu < trva {
                    self.faza = Faza::Caka { od: teraz };
                    self.prerusene += 1;
                    self.hlasene_dni = 0;
                    self.chlad_hlaseny = false;
                    return Some(Udalost::Prerusene { s: trva.as_secs() });
                }
                None
            }
        }
    }
}

/// Brána spustenia Domova (obrazovku preberá Domov) – čo hlavná slučka vie v tomto kroku.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // Domov je len na 64-bitovom Linuxe
#[derive(Debug, Clone, Copy)]
pub struct BranaDomova {
    /// Proces 1 mimo skúšky a len sledovania, nie server zberača, nie fáza tepelného pokusu.
    pub zaklad: bool,
    /// TV krabička s `domov=ano`.
    pub domov: bool,
    /// Po starom: minúta po štarte, meranie (HOTOVÉ) aj skúšky dobehli (`smie_zaklad` hlavnej slučky).
    pub meranie_dobehlo: bool,
    /// Skúška prehrávania A6 má obrazovku (aj príprava filmu, koniec prehrávača).
    pub film_bezi: bool,
    pub hybrid_bezi: bool,
    /// HYBRID.TXT prečítaný (nie je, alebo hybrid skončil) – aplikácia pri štarte má prednosť pred Domovom.
    pub hybrid_hotovo: bool,
    /// Tepelný pokus pri nečinnosti drží obrazovku KLÍČA.
    pub drzi_pokus: bool,
}

/// Smie sa Domov spustiť? Pri odklade (`odlozene`) hneď – nečaká na meranie, len na film A6 a tepelný pokus pri
/// nečinnosti; po starom až po meraní.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // Domov je len na 64-bitovom Linuxe
pub fn smie_domov(odlozene: bool, b: &BranaDomova) -> bool {
    b.zaklad
        && b.domov
        && !b.film_bezi
        && !b.hybrid_bezi
        && b.hybrid_hotovo
        && if odlozene { !b.drzi_pokus } else { b.meranie_dobehlo }
}

/// Skúška merania vo vlastnom vlákne (video, zvuk, HEVC) – raz za štart; pri odklade ju kláves preruší (vlákno
/// skončí samo – [`prerusene`]) a zopakuje sa pri ďalšej nečinnosti.
#[derive(Debug, Default)]
pub struct Skuska {
    vlakno: Option<std::thread::JoinHandle<()>>,
    /// spustená (aj bez vlákna – napr. nebolo čo merať)
    spustena: bool,
    /// prerušené vlákna, ktoré ešte dobiehajú
    dobieha: Vec<std::thread::JoinHandle<()>>,
}

impl Skuska {
    pub fn spustena(&self) -> bool {
        self.spustena
    }

    /// Skúška začala (`None` = vlákno netreba alebo sa nespustilo – skúška je hotová).
    pub fn spusti(&mut self, vlakno: Option<std::thread::JoinHandle<()>>) {
        self.spustena = true;
        self.vlakno = vlakno;
    }

    /// Beží vlákno skúšky (aj prerušené, ktoré ešte dobieha)?
    pub fn bezi(&mut self) -> bool {
        self.dobieha.retain(|h| !h.is_finished());
        self.vlakno.as_ref().is_some_and(|h| !h.is_finished()) || !self.dobieha.is_empty()
    }

    /// Skúška dobehla (výsledok je celý).
    pub fn hotova(&self) -> bool {
        self.spustena && self.vlakno.as_ref().is_none_or(|h| h.is_finished())
    }

    /// Kláves počas merania – bežiaca skúška sa zopakuje pri ďalšej nečinnosti (`true` = bola prerušená). Volať
    /// **pred** [`nastav_prerusenie`] – vlákno, ktoré dobehlo celé, ostane hotové.
    pub fn prerus(&mut self) -> bool {
        match self.vlakno.take() {
            Some(h) if !h.is_finished() => {
                self.dobieha.push(h);
                self.spustena = false;
                true
            }
            h => {
                self.vlakno = h;
                false
            }
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn min(m: u64) -> Duration {
        Duration::from_secs(m * 60)
    }

    fn necinnost(bez_klavesu: Duration) -> Necinnost {
        Necinnost {
            bez_klavesu,
            obraz_vypnuty: false,
            pouziva_sa: false,
            setric: None,
            chladno: true,
            pripravene: true,
            hotovo: false,
        }
    }

    /// Krabička s Domovom: meranie čaká; bez Domova, na serveri a mimo TV krabičky po starom; bez nastavenia najviac
    /// minútu nerozhodnuté.
    #[test]
    fn h67_rezim_podla_domova() {
        assert_eq!(rezim(true, Some((true, false)), 5.0), Rezim::Odlozene);
        assert_eq!(rezim(true, Some((false, false)), 5.0), Rezim::PoStarom, "domov=nie – po starom");
        assert_eq!(rezim(true, Some((true, true)), 5.0), Rezim::PoStarom, "server zberača – po starom");
        assert_eq!(rezim(false, Some((true, false)), 5.0), Rezim::PoStarom, "skúška, 32 bitov, nie TV");
        assert_eq!(rezim(true, None, 20.0), Rezim::Nerozhodnuty, "karta sa ešte hľadá");
        assert_eq!(rezim(true, None, 60.0), Rezim::PoStarom, "karta ani po minúte – po starom");
        let t0 = Instant::now();
        let mut o = OdkladMerania::nove(t0);
        assert!(!o.smie_merat() && o.cas_skusok(30.0, t0).is_none(), "nerozhodnuté – nič");
        assert_eq!(o.rozhodni(Rezim::Odlozene, t0), Some(RIADOK_ODLOZENE));
        assert_eq!(o.rozhodni(Rezim::PoStarom, t0), None, "platí prvé rozhodnutie");
        assert!(o.odlozene() && !o.smie_merat());
        let mut p = OdkladMerania::nove(t0);
        assert_eq!(p.rozhodni(Rezim::PoStarom, t0), None);
        assert!(p.smie_merat() && p.cas_skusok(30.0, t0) == Some(30.0), "po starom – hodiny od štartu");
        assert_eq!(p.krok(&necinnost(min(60)), t0 + min(60)), None, "po starom odklad nič nerobí");
    }

    /// Domov hneď, meranie až po 10 min bez klávesu (alebo minútu po vypnutí obrazu TV) a minúte odstupu (H187), nie
    /// počas filmu, nie v teple; skúšky majú hodiny od začiatku merania.
    #[test]
    fn h67_meranie_az_pri_necinnosti() {
        let t0 = Instant::now();
        let mut o = OdkladMerania::nove(t0);
        o.rozhodni(Rezim::Odlozene, t0);
        assert_eq!(o.krok(&necinnost(min(9)), t0 + min(9)), None, "9 min bez klávesu – ešte nie");
        let film = Necinnost { pouziva_sa: true, ..necinnost(min(30)) };
        assert_eq!(o.krok(&film, t0 + min(30)), None, "film v Domove – nie");
        let vypnuty = Necinnost { obraz_vypnuty: true, ..necinnost(Duration::from_secs(30)) };
        assert_eq!(o.krok(&vypnuty, t0 + min(31)), None, "obraz TV vypnutý len 30 s");
        let teplo = Necinnost { chladno: false, ..necinnost(min(12)) };
        assert_eq!(o.krok(&teplo, t0 + min(32)), Some(Udalost::CakaNaChlad));
        assert_eq!(o.krok(&teplo, t0 + min(33)), None, "chlad sa hlási raz");
        let t1 = t0 + min(40);
        assert_eq!(o.krok(&necinnost(min(10)), t1), None, "10 min – ešte minúta odstupu (H187)");
        assert_eq!(
            o.krok(&necinnost(min(11)), t1),
            Some(Udalost::Spustene { min: 11, obraz_vypnuty: false, prerusene: 0, setric_s: None })
        );
        assert!(o.bezi() && o.smie_merat());
        assert_eq!(o.cas_skusok(9999.0, t1), Some(POSUN_SKUSOK_S), "skúšky od začiatku merania");
        assert_eq!(o.cas_skusok(9999.0, t1 + Duration::from_secs(80)), Some(90.0), "HEVC o 80 s");
        assert_eq!(o.krok(&necinnost(min(12)), t1 + min(2)), None, "bez klávesu meria ďalej");
        // obraz TV vypnutý tlačidlom Vypnúť – meranie po minúte a minúte odstupu (H187)
        let mut v = OdkladMerania::nove(t0);
        v.rozhodni(Rezim::Odlozene, t0);
        let vypnuty = Necinnost { obraz_vypnuty: true, ..necinnost(min(1)) };
        assert_eq!(v.krok(&vypnuty, t0 + min(5)), None, "minúta po vypnutí – ešte odstup");
        let vypnuty = Necinnost { obraz_vypnuty: true, ..necinnost(min(2)) };
        assert_eq!(
            v.krok(&vypnuty, t0 + min(6)),
            Some(Udalost::Spustene { min: 2, obraz_vypnuty: true, prerusene: 0, setric_s: None })
        );
    }

    /// Kláves meranie preruší (Domov má prednosť), pri ďalšej nečinnosti pokračuje a dobehne; „dokončené“ raz.
    #[test]
    fn h67_klaves_prerusi_a_meranie_dobehne() {
        let t0 = Instant::now();
        let mut o = OdkladMerania::nove(t0);
        o.rozhodni(Rezim::Odlozene, t0);
        let t1 = t0 + min(11);
        assert!(matches!(o.krok(&necinnost(min(11)), t1), Some(Udalost::Spustene { .. })));
        // kláves 90 s po začiatku merania (posledná činnosť pred 1 s)
        let t2 = t1 + Duration::from_secs(91);
        assert_eq!(o.krok(&necinnost(Duration::from_secs(1)), t2), Some(Udalost::Prerusene { s: 91 }));
        assert!(!o.bezi() && !o.smie_merat() && o.cas_skusok(100.0, t2).is_none(), "skúšky stoja");
        assert_eq!(o.krok(&necinnost(min(5)), t2 + min(5)), None, "5 min – ešte nie");
        let t3 = t2 + min(11);
        assert_eq!(
            o.krok(&necinnost(min(11)), t3),
            Some(Udalost::Spustene { min: 11, obraz_vypnuty: false, prerusene: 1, setric_s: None })
        );
        let film = Necinnost { pouziva_sa: true, ..necinnost(min(20)) };
        assert!(matches!(o.krok(&film, t3 + min(1)), Some(Udalost::Prerusene { .. })), "film v Domove");
        let t4 = t3 + min(20);
        assert!(matches!(o.krok(&necinnost(min(11)), t4), Some(Udalost::Spustene { prerusene: 2, .. })));
        let hotovo = Necinnost { hotovo: true, ..necinnost(min(15)) };
        assert_eq!(o.krok(&hotovo, t4 + min(4)), Some(Udalost::Dokoncene { min: 36, prerusene: 2 }));
        assert!(!o.bezi() && !o.smie_merat());
        assert_eq!(o.krok(&necinnost(Duration::ZERO), t4 + min(5)), None, "po dokončení už nič");
    }

    /// Domov hneď po štarte (aj po reštarte do novej verzie) – nečaká na meranie; HYBRID.TXT má prednosť ako doteraz;
    /// film A6 a tepelný pokus pri nečinnosti obrazovku podržia, po nich (alebo po klávese) Domov znova; po starom
    /// (bez Domova v odklade) až po meraní.
    #[test]
    fn h67_domov_hned_po_starte() {
        let b = BranaDomova {
            zaklad: true,
            domov: true,
            meranie_dobehlo: false,
            film_bezi: false,
            hybrid_bezi: false,
            hybrid_hotovo: true,
            drzi_pokus: false,
        };
        assert!(smie_domov(true, &b), "Domov hneď – meranie ešte nebežalo");
        assert!(!smie_domov(false, &b), "po starom až po meraní");
        assert!(smie_domov(false, &BranaDomova { meranie_dobehlo: true, ..b }));
        assert!(!smie_domov(true, &BranaDomova { hybrid_hotovo: false, ..b }), "HYBRID.TXT sa ešte číta");
        assert!(!smie_domov(true, &BranaDomova { hybrid_bezi: true, ..b }), "aplikácia z HYBRID.TXT");
        assert!(!smie_domov(true, &BranaDomova { film_bezi: true, ..b }), "skúška A6 pri nečinnosti");
        assert!(!smie_domov(true, &BranaDomova { drzi_pokus: true, ..b }), "tepelný pokus pri nečinnosti");
        assert!(!smie_domov(true, &BranaDomova { domov: false, ..b }), "domov=nie");
        assert!(!smie_domov(true, &BranaDomova { zaklad: false, ..b }), "server, skúška v emulátore");
        // kláves počas skúšky A6: odklad meranie preruší, prehrávač skončí – Domov znova
        let t0 = Instant::now();
        let mut o = OdkladMerania::nove(t0);
        o.rozhodni(Rezim::Odlozene, t0);
        let t1 = t0 + min(11);
        assert!(matches!(o.krok(&necinnost(min(11)), t1), Some(Udalost::Spustene { .. })));
        assert!(!smie_domov(o.odlozene(), &BranaDomova { film_bezi: true, ..b }), "film A6 hrá");
        let klaves = necinnost(Duration::from_millis(200));
        assert!(matches!(o.krok(&klaves, t1 + min(4)), Some(Udalost::Prerusene { s: 240 })));
        assert!(smie_domov(o.odlozene(), &b), "prehrávač zastavený – Domov sa vráti");
    }

    /// **H187 (O3):** meranie nezačne v tej istej sekunde ako šetrič – 9. 12. 10:40:16 na 02 X96 začali spolu a
    /// spúšťací USB kľúč sa pri prvom prístupe merania stratil. Šetrič po 10 min: meranie o minútu neskôr; šetrič
    /// neskôr ako nečinnosť: meranie počká, kým je šetrič na TV minútu; bez šetriča len minúta odstupu.
    #[test]
    fn o3_odstup_od_setrica() {
        let t0 = Instant::now();
        let s = |bez: Duration, setric: Duration| Necinnost { setric: Some(setric), ..necinnost(bez) };
        let mut o = OdkladMerania::nove(t0);
        o.rozhodni(Rezim::Odlozene, t0);
        let sek = Duration::from_secs;
        // šetrič po 10 min bez klávesu (rovnaký čas ako nečinnosť pred H187)
        assert_eq!(
            o.krok(&s(min(10), sek(0)), t0 + min(10)),
            None,
            "šetrič práve začal – nie v tej istej sekunde"
        );
        assert_eq!(o.krok(&s(min(10) + sek(30), sek(30)), t0 + min(10) + sek(30)), None);
        assert_eq!(o.krok(&s(min(11) - sek(1), sek(59)), t0 + min(11) - sek(1)), None);
        assert_eq!(
            o.krok(&s(min(11), sek(60)), t0 + min(11)),
            Some(Udalost::Spustene { min: 11, obraz_vypnuty: false, prerusene: 0, setric_s: Some(60) })
        );
        // šetrič začal neskôr ako nečinnosť (napr. po prebudení televízora) – počká minútu šetriča
        let mut p = OdkladMerania::nove(t0);
        p.rozhodni(Rezim::Odlozene, t0);
        assert_eq!(p.krok(&s(min(12), sek(20)), t0 + min(12)), None);
        assert!(matches!(
            p.krok(&s(min(12) + sek(40), sek(60)), t0 + min(12) + sek(40)),
            Some(Udalost::Spustene { setric_s: Some(60), .. })
        ));
        // bez šetriča (zhasni=0, Čierna obrazovka vypnutá) – len minúta odstupu
        let mut q = OdkladMerania::nove(t0);
        q.rozhodni(Rezim::Odlozene, t0);
        assert_eq!(q.krok(&necinnost(min(10) + sek(59)), t0 + min(11)), None);
        assert!(matches!(
            q.krok(&necinnost(min(11)), t0 + min(11)),
            Some(Udalost::Spustene { setric_s: None, .. })
        ));
        // teplo: „počká na chlad“ až po odstupe od šetriča (nie hneď so šetričom)
        let mut r = OdkladMerania::nove(t0);
        r.rozhodni(Rezim::Odlozene, t0);
        let teplo = |setric: Duration| Necinnost { chladno: false, ..s(min(15), setric) };
        assert_eq!(r.krok(&teplo(sek(10)), t0 + min(15)), None);
        assert_eq!(r.krok(&teplo(sek(70)), t0 + min(16)), Some(Udalost::CakaNaChlad));
        // šetrič počas merania meranie neprerušuje (kláves áno – ako doteraz)
        assert!(o.bezi());
        assert_eq!(o.krok(&s(min(15), sek(300)), t0 + min(15)), None);
    }

    /// Za 24 h bez nečinnosti riadok do denníka (raz za deň čakania).
    #[test]
    fn h67_den_bez_necinnosti() {
        let t0 = Instant::now();
        let mut o = OdkladMerania::nove(t0);
        o.rozhodni(Rezim::Odlozene, t0);
        let h = |n: u64| Duration::from_secs(n * 3600);
        assert_eq!(o.krok(&necinnost(min(2)), t0 + h(23)), None);
        assert_eq!(o.krok(&necinnost(min(2)), t0 + h(24)), Some(Udalost::BezNecinnosti { hodin: 24 }));
        assert_eq!(o.krok(&necinnost(min(2)), t0 + h(30)), None);
        assert_eq!(o.krok(&necinnost(min(2)), t0 + h(48)), Some(Udalost::BezNecinnosti { hodin: 48 }));
        assert!(
            Udalost::BezNecinnosti { hodin: 24 }.riadok().starts_with("meranie po štarte stále odložené")
        );
    }

    /// Riadky do denníka (vlastník ich hľadá v denníku servera).
    #[test]
    fn h67_riadky_dennika() {
        assert!(RIADOK_ODLOZENE.starts_with("meranie po štarte odložené – Domov hneď"));
        let s = Udalost::Spustene { min: 12, obraz_vypnuty: false, prerusene: 0, setric_s: None }.riadok();
        assert_eq!(s, "meranie spustené pri nečinnosti (12 min bez klávesu)");
        let s = Udalost::Spustene { min: 2, obraz_vypnuty: true, prerusene: 2, setric_s: None }.riadok();
        assert_eq!(
            s,
            "meranie spustené pri nečinnosti (2 min bez klávesu, obraz TV vypnutý) – pokračuje po 2. prerušení"
        );
        // H187: koľko už bol na TV šetrič (zberač hľadá len začiatok „meranie spustené pri nečinnosti“)
        let s =
            Udalost::Spustene { min: 11, obraz_vypnuty: false, prerusene: 0, setric_s: Some(61) }.riadok();
        assert_eq!(s, "meranie spustené pri nečinnosti (11 min bez klávesu, šetrič 61 s)");
        assert!(Udalost::Prerusene { s: 5 }.riadok().starts_with("meranie prerušené klávesom – Domov"));
        assert!(Udalost::Dokoncene { min: 4, prerusene: 0 }.riadok().starts_with("meranie dokončené"));
    }

    /// Skúška vo vlákne: prerušená sa zopakuje, dobehnutá ostane hotová; príznak prerušenia a čakanie.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)] // vlákna
    fn h67_skuska_vo_vlakne() {
        let mut s = Skuska::default();
        assert!(!s.spustena() && !s.hotova());
        s.spusti(None);
        assert!(s.spustena() && s.hotova() && !s.bezi() && !s.prerus(), "bez vlákna – hotová");
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let mut b = Skuska::default();
        b.spusti(Some(std::thread::spawn(move || {
            let _ = rx.recv();
        })));
        assert!(b.bezi() && !b.hotova());
        assert!(b.prerus(), "bežala – zopakuje sa");
        assert!(!b.spustena() && b.bezi(), "prerušené vlákno dobieha");
        drop(tx);
        let od = Instant::now();
        while b.bezi() && od.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!b.bezi() && !b.hotova(), "dobehlo, ale skúška sa zopakuje");
        let mut c = Skuska::default();
        c.spusti(Some(std::thread::spawn(|| {})));
        let od = Instant::now();
        while c.bezi() && od.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!c.prerus() && c.hotova(), "dobehnutá skúška ostane hotová");
    }
}

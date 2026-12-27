//! **H453 (vlastník 25. 12. 15:07) – ručná kontrola aktualizácie: Stav krabičky → „Skontrolovať teraz“.**
//!
//! Tá istá cesta ako automatická kontrola H350 ([`super::spusti`] – vlákno kanála používateľa): tlačidlo len zobudí
//! vlákno skôr, než by sa pozrelo samo (namiesto čakania na 10 min po štarte či 24 h). Nič sa nespúšťa dvakrát:
//!
//! - Domov pošle správcovi systému riadok [`RIADOK_ZIADOST`]; hlavná slučka zavolá [`krok`] – žiadosť sa zaradí
//!   ([`RucnaKontrola::ziadost`]); kým kontrola beží, ďalšia žiadosť len počká na jej výsledok (žiadny druhý beh);
//! - vlákno kanála pri čakaní žiadosť zbadá ([`cakaj`]), skontroluje tými istými bránami (bez filmu, pod prahom tepla
//!   – inak hneď odpovie „teplo“, pri filme či ešte neznámom stave „prerusena“; kontrola ostáva naplánovaná ako
//!   doteraz) a výsledok jedným slovom vráti
//!   ([`RucnaKontrola::skonci`]); slová sú tie isté ako počítadlá čiernej skrinky (H357);
//! - hlavná slučka výsledok pošle Domovu riadkom [`RIADOK_VYSLEDOK`] `<slovo>` (obrazovka ukáže jednu vetu) a riadok
//!   do denníka. Bez vlákna kanála (krabička vlastníka so zberačom alebo `aktualizacie_pouzivatel=nie`) hneď slovo
//!   [`VYPNUTE`].
//!
//! **H455 (posudok bezpečnosti N4):** medzi ručnými kontrolami odstup [`ODSTUP`] – každá kontrola sú dve žiadosti na
//! GitHub; žiadosť počas odstupu hneď dostane posledný výsledok a nič sa nesťahuje.
//!
//! **H470:** „Nainštalovať teraz“ ([`Ziadost::Instalacia`], riadok `hned::RIADOK_INSTALUJ`) ide tou istou cestou –
//! zobudí vlákno ako ručná kontrola, len bez odstupu H455 (človek potvrdil otázku; nič navyše sa nesťahuje, keď je
//! verzia už stiahnutá) a vlákno ho vybaví v `hned::krok` / `hned::po_kole`.
//!
//! Chladný systém: vlákno čaká na podmienke (žiadne krátke budenie), Domov nič nemeria ani nečaká.

#![cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// Riadok Domova → správca systému: človek stlačil „Skontrolovať teraz“.
pub const RIADOK_ZIADOST: &str = "AKTUALIZACIA_SKONTROLUJ";
/// Riadok správcu systému → Domov: `AKTUALIZACIA_VYSLEDOK <slovo>`.
pub const RIADOK_VYSLEDOK: &str = "AKTUALIZACIA_VYSLEDOK";
/// Slovo výsledku: kanál na tejto krabičke nebeží (aktualizácie zo zberača alebo vypnuté).
pub const VYPNUTE: &str = "vypnute";
/// Slovo výsledku: kontrola teraz nemôže začať – krabička je nad prahom tepla (alebo beží film).
pub const TEPLO: &str = "teplo";
/// **H455 (posudok bezpečnosti N4):** najmenší odstup medzi dvoma kontrolami, ktoré šli na GitHub – ručná žiadosť
/// počas neho dostane posledný výsledok (nič sa nesťahuje).
pub const ODSTUP: Duration = Duration::from_secs(60);

/// Žiadosť Domova od posledného kroku hlavnej slučky (poradie: inštalácia má prednosť pred kontrolou).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ziadost {
    /// Skontrolovať teraz (H453)
    Kontrola,
    /// **H470:** Nainštalovať teraz / Stiahnuť a nainštalovať (po potvrdení otázky na obrazovke)
    Instalacia,
}

/// Stav ručnej kontroly (čistá logika – skúša sa bez vlákna).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RucnaKontrola {
    /// vlákno kanála beží
    kanal: bool,
    /// žiadosť čaká, kým ju vlákno vezme
    caka: bool,
    /// kontrola (automatická či ručná) práve beží
    bezi: bool,
    /// človek čaká na výsledok (ďalšej žiadosti počas behu stačí výsledok tohto behu)
    pyta_sa: bool,
    /// výsledok pre Domov
    vysledok: Option<String>,
    /// H455: kedy skončila posledná kontrola, ktorá šla na server, a jej slovo (odstup [`ODSTUP`])
    posledna: Option<(Instant, String)>,
}

impl RucnaKontrola {
    /// Vlákno kanála beží – žiadosti budú.
    pub fn zapni_kanal(&mut self) {
        self.kanal = true;
    }

    /// Človek stlačil „Skontrolovať teraz“ v čase `teraz`. `Some(slovo)` = výsledok hneď (kanál nebeží; **H455:**
    /// alebo posledná kontrola skončila pred menej než [`ODSTUP`] – jej slovo, nič sa nesťahuje); `None` = výsledok
    /// príde. Vráti aj to, či treba zobudiť vlákno (nová žiadosť, nič nebeží).
    pub fn ziadost(&mut self, teraz: Instant) -> (Option<String>, bool) {
        if !self.kanal {
            return (Some(VYPNUTE.to_string()), false);
        }
        if self.bezi || self.caka {
            self.pyta_sa = true;
            return (None, false);
        }
        if let Some((kedy, slovo)) = &self.posledna
            && teraz.saturating_duration_since(*kedy) < ODSTUP
        {
            return (Some(slovo.clone()), false);
        }
        self.pyta_sa = true;
        self.caka = true;
        (None, true)
    }

    /// **H470:** človek potvrdil Nainštalovať teraz – ako [`Self::ziadost`], ale bez odstupu [`ODSTUP`] (človek
    /// potvrdil otázku; inštalácia stiahnutej verzie nejde na server).
    pub fn instalacia(&mut self) -> (Option<String>, bool) {
        if !self.kanal {
            return (Some(VYPNUTE.to_string()), false);
        }
        self.pyta_sa = true;
        if self.bezi || self.caka {
            return (None, false);
        }
        self.caka = true;
        (None, true)
    }

    /// Čaká žiadosť (vlákno ju má vybaviť)?
    pub fn caka(&self) -> bool {
        self.caka
    }

    /// Kontrola začína (automatická aj ručná) – čakajúca žiadosť je vybavená týmto behom.
    pub fn zacni(&mut self) {
        self.caka = false;
        self.bezi = true;
    }

    /// Kontrola skončila so slovom `slovo` v čase `teraz` (šla na server – H455: odtiaľ beží [`ODSTUP`]) – kto čaká,
    /// dostane ho.
    pub fn skonci(&mut self, slovo: &str, teraz: Instant) {
        self.posledna = Some((teraz, slovo.to_string()));
        self.vrat(slovo);
    }

    fn vrat(&mut self, slovo: &str) {
        self.bezi = false;
        self.caka = false;
        if std::mem::take(&mut self.pyta_sa) {
            self.vysledok = Some(slovo.to_string());
        }
    }

    /// Žiadosť nemôže začať (teplo, film) – odpoveď hneď, nič nebeží.
    pub fn odloz(&mut self, slovo: &str) {
        if std::mem::take(&mut self.caka) {
            // H455: na server nešla – odstup sa nezačína
            self.vrat(slovo);
        }
    }

    /// Výsledok pre Domov (raz).
    pub fn vezmi(&mut self) -> Option<String> {
        self.vysledok.take()
    }
}

static STAV: Mutex<RucnaKontrola> = Mutex::new(RucnaKontrola {
    kanal: false,
    caka: false,
    bezi: false,
    pyta_sa: false,
    vysledok: None,
    posledna: None,
});
static BUDIK: Condvar = Condvar::new();

fn stav() -> std::sync::MutexGuard<'static, RucnaKontrola> {
    crate::posledna_sanca::zamkni(&STAV)
}

/// Vlákno kanála sa spúšťa.
pub fn zapni_kanal() {
    stav().zapni_kanal();
}

/// Vlákno kanála čaká najviac `kolko` – skôr, keď príde ručná žiadosť. Vráti, či žiadosť čaká.
pub fn cakaj(kolko: Duration) -> bool {
    let koniec = Instant::now() + kolko;
    let mut s = stav();
    while !s.caka() {
        let zostava = koniec.saturating_duration_since(Instant::now());
        if zostava.is_zero() {
            return false;
        }
        s = match BUDIK.wait_timeout(s, zostava) {
            Ok((s, _)) => s,
            Err(e) => e.into_inner().0,
        };
    }
    true
}

/// Čaká ručná žiadosť?
pub fn caka() -> bool {
    stav().caka()
}

/// Kontrola začína.
pub fn zacni() {
    stav().zacni();
}

/// Kontrola skončila (slovo ako v čiernej skrinke).
pub fn skonci(slovo: &str) {
    stav().skonci(slovo, Instant::now());
}

/// Ručná žiadosť teraz nemôže začať.
pub fn odloz(slovo: &str) {
    stav().odloz(slovo);
}

/// Riadok pre Domov so slovom `slovo`.
pub fn riadok(slovo: &str) -> String {
    format!("{RIADOK_VYSLEDOK} {slovo}")
}

/// **H482 (audit Fable):** smie žiadosť `ziadost` niečo spustiť? Nainštalovať teraz (reštart krabičky) len od človeka
/// – brána H318 (`otazka::BranaCloveka`, tá istá ako klon karty a časovač vypnutia: Hýfa nič nereštartuje).
pub fn smie_ziadost(ziadost: Option<Ziadost>, od_cloveka: bool) -> bool {
    ziadost != Some(Ziadost::Instalacia) || od_cloveka
}

/// **Krok hlavnej slučky:** `ziadost` = Domov poslal [`RIADOK_ZIADOST`] (H470: alebo `hned::RIADOK_INSTALUJ`) od
/// posledného kroku; `od_cloveka` – brána človeka H318 v tejto chvíli (**H482:** inštaláciu robot nespustí – žiadosť
/// sa zahodí a Domov dostane „prerušená“). Vráti riadok pre Domov (výsledok), ak je; riadky do denníka.
pub fn krok(ziadost: Option<Ziadost>, od_cloveka: bool) -> Option<String> {
    if !smie_ziadost(ziadost, od_cloveka) {
        crate::linux::hlas(
            "aktualizácie (H482): Nainštalovať teraz zahodené – posledný kláves nebol od človeka (brána H318)",
        );
        return Some(riadok("prerusena"));
    }
    let mut s = stav();
    if ziadost == Some(Ziadost::Instalacia) {
        super::hned::ziadost_instalacie();
        let (hned, zobud) = s.instalacia();
        crate::linux::hlas(&format!(
            "aktualizácie (H470): Nainštalovať teraz zo Stavu krabičky – {}",
            if hned.is_some() {
                "kanál nebeží"
            } else {
                "vlákno kanála zapíše verziu a krabička sa reštartuje"
            }
        ));
        if zobud {
            BUDIK.notify_all();
        }
        if let Some(v) = hned {
            return Some(riadok(&v));
        }
    } else if ziadost.is_some() {
        let (hned, zobud) = s.ziadost(Instant::now());
        crate::linux::hlas(&format!(
            "aktualizácie (H453): ručná kontrola zo Stavu krabičky – {}",
            match (&hned, zobud) {
                (Some(v), _) => format!("hneď: {v} (H455: kanál nebeží alebo odstup {} s)", ODSTUP.as_secs()),
                (None, true) => "začína (tá istá cesta ako automatická)".into(),
                (None, false) => "kontrola už beží – výsledok tejto".into(),
            }
        ));
        if zobud {
            BUDIK.notify_all();
        }
        if let Some(v) = hned {
            return Some(riadok(&v));
        }
    }
    let v = s.vezmi()?;
    crate::linux::hlas(&format!("aktualizácie (H453): ručná kontrola – výsledok {v} (na obrazovke)"));
    Some(riadok(&v))
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// **H470:** Nainštalovať teraz – bez kanála hneď „vypnuté“; bez odstupu H455 (hneď po kontrole sa zaradí);
    /// počas behu sa nezaradí druhý beh, výsledok príde z toho behu.
    #[test]
    fn h470_instalacia_bez_odstupu() {
        let mut r = RucnaKontrola::default();
        assert_eq!(r.instalacia(), (Some(VYPNUTE.to_string()), false));
        r.zapni_kanal();
        let t0 = Instant::now();
        assert_eq!(r.ziadost(t0), (None, true));
        r.zacni();
        assert_eq!(r.instalacia(), (None, false), "beží – žiadny druhý beh");
        r.skonci("stiahnuta", t0);
        assert_eq!(r.vezmi().as_deref(), Some("stiahnuta"));
        assert_eq!(r.ziadost(t0), (Some("stiahnuta".to_string()), false), "kontrola má odstup");
        assert_eq!(r.instalacia(), (None, true), "inštalácia odstup nemá");
        assert!(r.caka());
        r.zacni();
        r.skonci("instaluje", t0);
        assert_eq!(r.vezmi().as_deref(), Some("instaluje"));
    }

    /// Bez kanála hneď „vypnuté“; žiadosť sa zaradí raz – počas behu ani druhá žiadosť nespustí druhý beh, obe
    /// dostanú výsledok toho istého behu; automatická kontrola bez žiadosti nič nehlási; teplo odpovie hneď.
    #[test]
    fn h453_bez_dvojiteho_behu() {
        let mut r = RucnaKontrola::default();
        let t0 = Instant::now();
        // H455: časy za odstupom, aby skúška H453 skúšala beh, nie odstup
        let t = |n: u32| t0 + ODSTUP * n;
        assert_eq!(r.ziadost(t(0)), (Some(VYPNUTE.to_string()), false));
        r.zapni_kanal();
        assert_eq!(r.ziadost(t(0)), (None, true), "zaradená, zobudiť vlákno");
        assert_eq!(r.ziadost(t(0)), (None, false), "už čaká – nič navyše");
        assert!(r.caka());
        r.zacni();
        assert!(!r.caka());
        assert_eq!(r.ziadost(t(0)), (None, false), "beží – žiadny druhý beh");
        assert!(!r.caka(), "počas behu sa nič nezaradí");
        r.skonci("nic", t(0));
        assert_eq!(r.vezmi().as_deref(), Some("nic"));
        assert_eq!(r.vezmi(), None, "raz");
        // automatická kontrola bez žiadosti – nič pre Domov
        r.zacni();
        r.skonci("nie_je", t(1));
        assert_eq!(r.vezmi(), None);
        // teplo: žiadosť nemôže začať – odpoveď hneď, ďalšia žiadosť sa zaradí znova
        assert_eq!(r.ziadost(t(2)), (None, true));
        r.odloz(TEPLO);
        assert_eq!(r.vezmi().as_deref(), Some(TEPLO));
        r.odloz(TEPLO);
        assert_eq!(r.vezmi(), None, "bez čakajúcej žiadosti nič");
        assert_eq!(riadok("nic"), "AKTUALIZACIA_VYSLEDOK nic");
    }

    /// **H455 (posudok bezpečnosti N4):** po kontrole, ktorá šla na server, ďalšia žiadosť do [`ODSTUP`] (60 s) hneď
    /// dostane posledné slovo a vlákno sa nebudí (nič sa nesťahuje); po odstupe sa zaradí znova. Odklad teplom
    /// odstup nezačne. Odstup platí aj po automatickej kontrole.
    #[test]
    fn h455_odstup_medzi_kontrolami() {
        assert!(ODSTUP >= Duration::from_secs(60));
        let mut r = RucnaKontrola::default();
        r.zapni_kanal();
        let t0 = Instant::now();
        assert_eq!(r.ziadost(t0), (None, true));
        r.zacni();
        r.skonci("nie_je", t0);
        assert_eq!(r.vezmi().as_deref(), Some("nie_je"));
        for s in [1, 30, 59] {
            let t = t0 + Duration::from_secs(s);
            assert_eq!(r.ziadost(t), (Some("nie_je".to_string()), false), "{s} s – posledný výsledok");
            assert!(!r.caka(), "{s} s – nič sa nezaradí");
        }
        assert_eq!(r.vezmi(), None, "odpoveď šla hneď, nie cez vlákno");
        let t1 = t0 + ODSTUP;
        assert_eq!(r.ziadost(t1), (None, true), "po odstupe znova");
        // teplo: na server nešla – ďalšia žiadosť hneď zaradená
        r.odloz(TEPLO);
        assert_eq!(r.vezmi().as_deref(), Some(TEPLO));
        assert_eq!(r.ziadost(t1 + Duration::from_secs(1)), (None, true), "po teple bez odstupu");
        // automatická kontrola tiež začne odstup
        r.zacni();
        r.skonci("nic", t1 + Duration::from_secs(2));
        let _ = r.vezmi();
        assert_eq!(r.ziadost(t1 + Duration::from_secs(10)), (Some("nic".to_string()), false));
    }

    /// **H482 (audit Fable):** Nainštalovať teraz len od človeka (brána H318) – robot (Hýfa) inštaláciu nespustí;
    /// Skontrolovať teraz brána nestráži (nič nereštartuje).
    #[test]
    fn h482_instalacia_len_od_cloveka() {
        assert!(smie_ziadost(Some(Ziadost::Instalacia), true));
        assert!(!smie_ziadost(Some(Ziadost::Instalacia), false), "robot nesmie");
        assert!(smie_ziadost(Some(Ziadost::Kontrola), false));
        assert!(smie_ziadost(None, false));
        // žiadosť robota: hneď slovo pre Domov, nič sa nezaradí a vlákno sa nebudí
        let caka_pred = caka();
        assert_eq!(krok(Some(Ziadost::Instalacia), false), Some(riadok("prerusena")));
        assert_eq!(caka(), caka_pred);
        let brana = crate::otazka::BranaCloveka::default();
        assert!(!brana.od_cloveka(Instant::now()), "bez klávesu človeka brána nepustí");
    }

    /// Čakanie vlákna: bez žiadosti po čase `false`, so žiadosťou hneď `true` (bez čakania na čas).
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn h453_budik() {
        let t = Instant::now();
        assert!(!cakaj(Duration::from_millis(30)));
        assert!(t.elapsed() >= Duration::from_millis(30));
        zapni_kanal();
        let h = std::thread::spawn(|| cakaj(Duration::from_secs(30)));
        std::thread::sleep(Duration::from_millis(20));
        stav().posledna = None; // H455: bez odstupu z iných skúšok
        let (_, zobud) = stav().ziadost(Instant::now());
        assert!(zobud);
        BUDIK.notify_all();
        assert!(h.join().unwrap(), "žiadosť zobudí vlákno");
        zacni();
        skonci("nic");
        assert_eq!(stav().vezmi().as_deref(), Some("nic"));
    }
}

//! **H27 – meranie odozvy ovládača** (od prijatia klávesu vláknom vstupu po obraz v buffri; riadok `TV vstup …`) –
//! presunuté z `tv_obrazovka.rs` (H458). **H458 (vlastník 25. 12. na 02: v IPTV hľadaní „posunie sa na nové
//! písmeno a potom čakám pol minúty“):** kláves pri otvorenom hľadaní (IPTV, Kinovňa), ktorý trval dlhšie ako
//! [`POMALY_KLAVES_HLADANIA`], dá riadok [`PREDPONA_HLADANIA`] s rozpisom – aj do čiernej skrinky u používateľa:
//!
//! ```text
//! HLADANIE_KLAVES_POMALY aplikacia=iptv|s3 klaves=<druh> spolu_ms=<n> cakanie_ms=<n> spracovanie_ms=<n>
//!   kreslenie_ms=<n> prenos_ms=<n> casti=<n> cela=ano|nie zlucenych=<n> udaje_ms=<n|->
//! ```
//!
//! `cakanie_ms` – kláves čakal v kanáli, kým slučka dokončila predošlú prácu (správy vlákna IPTV či S3, kreslenie);
//! `spracovanie_ms` – relácia (`RelaciaIptv::kluc`, `RelaciaS3::kluc`: obrazovka, zámky pamäte S3, T9 slovník);
//! `kreslenie_ms` – od konca spracovania po začiatok prenosu (kreslenie, iné správy medzi tým); `udaje_ms` –
//! slučka medzitým vybrala správu vlákna (obraz čakal na údaje). Najviac [`NAJVIAC_RIADKOV_HLADANIA`] riadkov za
//! jedno otvorenie hľadania; text hľadania nikdy (len druh klávesu).

use std::sync::Mutex;
use std::time::Duration;

/// **H458:** predpona riadku pomalého klávesu v hľadaní (zoznam dôležitých riadkov čiernej skrinky).
pub(crate) const PREDPONA_HLADANIA: &str = "HLADANIE_KLAVES_POMALY";
/// **H458:** od tejto dĺžky (prijatie klávesu → obraz) ide kláves v hľadaní do riadku.
pub(crate) const POMALY_KLAVES_HLADANIA: Duration = Duration::from_millis(300);
/// **H458:** najviac riadkov za jedno otvorenie hľadania – skrinka sa nezahltí.
pub(crate) const NAJVIAC_RIADKOV_HLADANIA: u32 = 20;
/// **H458:** dlhšie čakanie na obraz už nie je odozva klávesu (obraz z iného dôvodu) – ani v hľadaní.
const NAJDLHSI_KLAVES_HLADANIA: Duration = Duration::from_secs(180);

/// **H458:** druh klávesu do riadku – znak a číslica bez hodnoty (text hľadania je súkromný).
pub(crate) fn druh_klavesu(k: orchidea_tv::Kluc) -> &'static str {
    use orchidea_tv::Kluc as K;
    match k {
        K::Hore => "hore",
        K::Dole => "dole",
        K::Vlavo => "vlavo",
        K::Vpravo => "vpravo",
        K::Ok => "ok",
        K::Spat => "spat",
        K::Znak(_) => "znak",
        K::Cislica(_) => "cislica",
        K::Zmaz => "zmaz",
        _ => "iny",
    }
}

/// **H458:** relácia (IPTV, S3) spracovala kláves – `pred` / `po` = hľadanie bolo / je otvorené; `casti` a `cela`
/// z kroku relácie. Volá sa na konci `RelaciaIptv::kluc` a `RelaciaS3::kluc`.
pub(crate) fn kluc_v_hladani(
    aplikacia: &'static str,
    k: orchidea_tv::Kluc,
    pred: bool,
    po: bool,
    casti: usize,
    cela: bool,
) {
    odozva().kluc_v_hladani(aplikacia, druh_klavesu(k), pred, po, casti, cela, std::time::Instant::now());
}

/// H27: meranie odozvy ovládača – od prijatia klávesu (riadok od správcu systému) po obraz v buffri. Len časy.
#[derive(Debug, Default)]
pub(crate) struct SledovanieOdozvy {
    /// časy prijatia klávesov, ktoré slučka ešte nevybrala (v poradí kanála)
    pub(crate) prijate: std::collections::VecDeque<std::time::Instant>,
    /// kláves, ktorý slučka vybrala a ešte naň neodpovedala obrazom: (prijatý, vybraný)
    pub(crate) vybrany: Option<(std::time::Instant, std::time::Instant)>,
    /// H57: klávesov, na ktoré odpovie najbližší obraz (čakajúce smerové klávesy zlúčené do jedného kreslenia)
    klavesov: u32,
    /// H57: po vybranom klávese slučka vybrala správu (sieť, vlákno) – obraz čakal na údaje (čas poslednej)
    pub(crate) udaje: Option<std::time::Instant>,
    /// obrazov po klávese od štartu
    obrazov: u64,
    /// **H458:** posledný kláves spracovala relácia s otvoreným hľadaním (IPTV, Kinovňa) – rozpis pre riadok
    /// [`PREDPONA_HLADANIA`]
    hladanie: Option<KlavesHladania>,
    /// **H458:** riadkov [`PREDPONA_HLADANIA`] za toto otvorenie hľadania (najviac [`NAJVIAC_RIADKOV_HLADANIA`])
    riadkov_hladania: u32,
}

/// **H458:** kláves v hľadaní – čo urobila relácia (bez textu: písmená sú súkromné, len druh klávesu).
#[derive(Debug, Clone, PartialEq)]
struct KlavesHladania {
    aplikacia: &'static str,
    klaves: &'static str,
    /// relácia kláves spracovala (koniec `RelaciaIptv::kluc` / `RelaciaS3::kluc`)
    spracovany: std::time::Instant,
    /// časti na prekreslenie (0 = nič alebo celé)
    casti: usize,
    cela: bool,
}

/// Riadok merania pri každom `KAZDY_ODOZVY`. obraze po klávese a pri každom pomalšom ako `POMALA_ODOZVA_MS`.
const KAZDY_ODOZVY: u64 = 10;
const POMALA_ODOZVA_MS: u128 = 150;

impl SledovanieOdozvy {
    /// Vlákno vstupu prijalo kláves (pred odoslaním do kanála slučky).
    pub(crate) fn prijaty(&mut self, t: std::time::Instant) {
        // ochrana pred rastom, ak by kláves z kanála nikto nevybral
        if self.prijate.len() >= 64 {
            self.prijate.pop_front();
        }
        self.prijate.push_back(t);
    }

    /// Slučka obrazovky vybrala kláves z kanála; predošlý kláves bez obrazu (napr. na okraji zoznamu) sa nemeria.
    pub(crate) fn vybrany(&mut self, t: std::time::Instant) {
        if let Some(p) = self.prijate.pop_front() {
            self.vybrany = Some((p, t));
            self.klavesov = 1;
            self.udaje = None;
        }
    }

    /// H57: slučka zlúčila ďalší čakajúci kláves do kreslenia, ktoré ešte nebolo – meria sa od **najstaršieho**
    /// klávesu bez obrazu (najdlhšia odozva v rade), počet klávesov ide do riadku.
    pub(crate) fn zluceny(&mut self, t: std::time::Instant) {
        let Some(p) = self.prijate.pop_front() else { return };
        match self.vybrany {
            Some(_) => self.klavesov += 1,
            None => {
                self.vybrany = Some((p, t));
                self.klavesov = 1;
                self.udaje = None;
            }
        }
    }

    /// H57: slučka vybrala inú správu ako kláves (sieť, vlákno) – ak ešte čaká kláves na obraz, obraz bude až po
    /// údajoch (napr. otvorenie domova servera); riadok to povie, aby sa čakanie na sieť nepočítalo ako kreslenie.
    pub(crate) fn sprava(&mut self, t: std::time::Instant) {
        if self.vybrany.is_some() {
            self.udaje = Some(t);
        }
    }

    /// H70: čakanie slučky skončilo **časovačom** (minúta, termín, plagáty) – kláves, ktorý ešte nemá obraz a nečaká
    /// na údaje, obraz nemal (napr. šípka na okraji, Späť na Domove) a meranie sa zahodí. Predtým ho uzavrel až obraz
    /// časovača: denník 7. 12. 20:35:00 „TV vstup (Domov, v rade): kláves → obraz 4270 ms“ bolo prekreslenie hodín
    /// o celej minúte po klávese bez obrazu o 4,27 s skôr, nie 4 s kreslenia (aj 20:31:00 650 ms po OK na „Všetky
    /// aplikácie“; v denníku 6.–7. 12. je 15 z 55 pomalých riadkov bez údajov presne na :00–:01 s).
    pub(crate) fn casovac(&mut self) {
        if self.udaje.is_none() {
            self.vybrany = None;
            self.klavesov = 0;
        }
    }

    /// Obraz je v buffri (prenos od `zaciatok` po `koniec`): prvý obraz po vybranom klávese uzavrie meranie; riadok
    /// do záznamu pri každom 10. alebo pomalom. H57: za zátvorkou počet zlúčených klávesov a čakanie na údaje
    /// (začiatok riadku ostáva rovnaký ako v H27 – rozbor denníka ho číta rovnako).
    pub(crate) fn obraz(
        &mut self,
        obrazovka: &str,
        zaciatok: std::time::Instant,
        koniec: std::time::Instant,
    ) -> Option<String> {
        let (prijaty, vybrany) = self.vybrany.take()?;
        let (klavesov, udaje) = (std::mem::take(&mut self.klavesov), self.udaje.take());
        self.zmeraj_hladanie([prijaty, vybrany, zaciatok, koniec], klavesov, udaje);
        // kláves bez obrazu a neskorší obraz z iného dôvodu (minúta, správa siete) – nemeria sa
        if koniec.saturating_duration_since(vybrany) > Duration::from_secs(5) {
            return None;
        }
        self.obrazov += 1;
        let ms = |a: std::time::Instant, b: std::time::Instant| b.saturating_duration_since(a).as_millis();
        let spolu = ms(prijaty, koniec);
        // H497: do súhrnu OVLADANIE (kláves, ktorý čakal na údaje zo siete, nie je odozva kreslenia)
        if udaje.is_none() {
            crate::ovladanie::brana::odozva(ms(prijaty, vybrany), spolu);
        }
        (spolu > POMALA_ODOZVA_MS || self.obrazov.is_multiple_of(KAZDY_ODOZVY)).then(|| {
            let mut r = format!(
                "TV vstup ({obrazovka}): kláves → obraz {spolu} ms (čítanie {} ms, kreslenie {} ms, prenos {} ms)",
                ms(prijaty, vybrany),
                ms(vybrany, zaciatok),
                ms(zaciatok, koniec)
            );
            if klavesov > 1 {
                r += &format!(" · zlúčených klávesov {klavesov}");
            }
            if let Some(u) = udaje {
                r += &format!(" · údaje po {} ms", ms(vybrany, u));
            }
            r
        })
    }
}

static ODOZVA: Mutex<SledovanieOdozvy> = Mutex::new(SledovanieOdozvy {
    prijate: std::collections::VecDeque::new(),
    vybrany: None,
    klavesov: 0,
    udaje: None,
    obrazov: 0,
    hladanie: None,
    riadkov_hladania: 0,
});

pub(crate) fn odozva() -> std::sync::MutexGuard<'static, SledovanieOdozvy> {
    ODOZVA.lock().unwrap_or_else(|e| e.into_inner())
}

impl SledovanieOdozvy {
    /// H96: kláves prijatý vláknom vstupu, ktorý slučka ešte nespracovala.
    pub(crate) fn kluc_caka(&self) -> bool {
        !self.prijate.is_empty()
    }

    /// **H458:** pozri [`kluc_v_hladani`] (čas `t` – skúšky).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn kluc_v_hladani(
        &mut self,
        aplikacia: &'static str,
        klaves: &'static str,
        pred: bool,
        po: bool,
        casti: usize,
        cela: bool,
        t: std::time::Instant,
    ) {
        if !pred && po {
            self.riadkov_hladania = 0;
        }
        self.hladanie =
            (pred || po).then_some(KlavesHladania { aplikacia, klaves, spracovany: t, casti, cela });
    }

    /// **H458:** obraz po klávese v hľadaní – riadok [`PREDPONA_HLADANIA`], keď trval dlhšie ako
    /// [`POMALY_KLAVES_HLADANIA`] (najviac [`NAJVIAC_RIADKOV_HLADANIA`] za otvorenie); vypíše ho do denníka.
    fn zmeraj_hladanie(
        &mut self,
        casy: [std::time::Instant; 4],
        klavesov: u32,
        udaje: Option<std::time::Instant>,
    ) {
        if let Some(r) = self.riadok_hladania(casy, klavesov, udaje) {
            println!("{r}");
        }
    }

    /// Časy `casy`: prijatý, vybraný slučkou, začiatok a koniec prenosu.
    pub(crate) fn riadok_hladania(
        &mut self,
        casy: [std::time::Instant; 4],
        klavesov: u32,
        udaje: Option<std::time::Instant>,
    ) -> Option<String> {
        let [prijaty, vybrany, zaciatok, koniec] = casy;
        let h = self.hladanie.take()?;
        let spolu = koniec.saturating_duration_since(prijaty);
        if spolu <= POMALY_KLAVES_HLADANIA
            || spolu > NAJDLHSI_KLAVES_HLADANIA
            || self.riadkov_hladania >= NAJVIAC_RIADKOV_HLADANIA
            || h.spracovany < vybrany
        {
            return None;
        }
        self.riadkov_hladania += 1;
        let ms = |a: std::time::Instant, b: std::time::Instant| b.saturating_duration_since(a).as_millis();
        let udaje = udaje.map_or("-".to_string(), |u| ms(vybrany, u).to_string());
        Some(format!(
            "{PREDPONA_HLADANIA} aplikacia={} klaves={} spolu_ms={} cakanie_ms={} spracovanie_ms={} kreslenie_ms={} \
             prenos_ms={} casti={} cela={} zlucenych={klavesov} udaje_ms={udaje}",
            h.aplikacia,
            h.klaves,
            spolu.as_millis(),
            ms(prijaty, vybrany),
            ms(vybrany, h.spracovany),
            ms(h.spracovany, zaciatok),
            ms(zaciatok, koniec),
            h.casti,
            if h.cela { "ano" } else { "nie" },
        ))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::time::Instant;

    /// **H458:** pomalý kláves v hľadaní – riadok s rozpisom (čakanie, spracovanie, kreslenie, prenos), rýchly nie,
    /// kláves mimo hľadania nie; najviac 20 riadkov za otvorenie, nové otvorenie počíta znova; text sa nepíše.
    #[test]
    fn h458_pomaly_kluc_v_hladani() {
        let t0 = Instant::now();
        let ms = |x: u64| t0 + Duration::from_millis(x);
        let mut s = SledovanieOdozvy::default();
        let kolo =
            |s: &mut SledovanieOdozvy, od: u64, pred: bool, po: bool, spracovanie: u64, prenos: u64| {
                let klaves = druh_klavesu(orchidea_tv::Kluc::Znak('m'));
                s.kluc_v_hladani("iptv", klaves, pred, po, 2, false, ms(od + 50 + spracovanie));
                let casy =
                    [ms(od), ms(od + 50), ms(od + 60 + spracovanie), ms(od + 60 + spracovanie + prenos)];
                s.riadok_hladania(casy, 1, None)
            };
        // otvorenie hľadania a pomalé písmeno: 30 s v relácii
        let r = kolo(&mut s, 0, false, true, 30_000, 5).expect("pomalý kláves");
        assert_eq!(
            r,
            "HLADANIE_KLAVES_POMALY aplikacia=iptv klaves=znak spolu_ms=30065 cakanie_ms=50 spracovanie_ms=30000 \
             kreslenie_ms=10 prenos_ms=5 casti=2 cela=nie zlucenych=1 udaje_ms=-"
        );
        assert!(crate::cierna_skrinka::je_dolezity(&r), "do čiernej skrinky");
        // rýchly kláves nie, kláves mimo hľadania nie
        assert_eq!(kolo(&mut s, 40_000, true, true, 20, 5), None);
        assert_eq!(kolo(&mut s, 50_000, false, false, 900, 5), None);
        // najviac 20 za otvorenie (jeden už bol)
        let n = (0..30).filter_map(|i| kolo(&mut s, 60_000 + i * 2_000, true, true, 400, 5)).count();
        assert_eq!(n, NAJVIAC_RIADKOV_HLADANIA as usize - 1);
        // nové otvorenie – znova
        assert!(kolo(&mut s, 200_000, false, true, 400, 5).is_some());
    }

    /// **H458:** riadok cez `obraz` (meranie odozvy) – aj kláves dlhší ako 5 s (bežný riadok `TV vstup` ho zahodí).
    #[test]
    fn h458_obraz_po_dlhom_klavese_v_hladani() {
        let t0 = Instant::now();
        let ms = |x: u64| t0 + Duration::from_millis(x);
        let mut s = SledovanieOdozvy::default();
        s.prijaty(ms(0));
        s.vybrany(ms(10));
        s.kluc_v_hladani("s3", "dole", true, true, 0, true, ms(29_000));
        assert_eq!(s.obraz("S3", ms(29_100), ms(29_200)), None, "TV vstup – nad 5 s nie");
        assert!(s.hladanie.is_none(), "kláves v hľadaní spracovaný (riadok išiel do denníka)");
        assert_eq!(s.riadkov_hladania, 1);
    }
}

//! A3: správy o spojení – zberač meraní ohlási krabičku, ktorá sa dlho neozvala, a jej návrat.
//!
//! Nečinná krabička sa pýta zberača na novú verziu každých 5 min (R264, `KONTROLA_PONUKY`) a počas merania posiela
//! záznamy – ticho dlhšie ako [`TICHO`] preto znamená vypnutú krabičku, výpadok siete alebo zamrznutie. Sleduje sa
//! len krabička, ktorá sa od štartu zberača aspoň raz ozvala (vypnutá pred štartom nevyvolá poplach). Hlásenie ide
//! do okna (denníka) a do `_prehlad.txt`, každé raz; návrat sa ohlási tiež raz.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Ticho, po ktorom zberač krabičku ohlási (6 vynechaných otázok na novú verziu).
pub const TICHO: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, Clone)]
struct Stav {
    posledne: Instant,
    cas: String,
    hlasena: bool,
}

/// Posledné spojenie každej krabičky (podľa mena priečinka – číslo a názov zo `_zariadenia.txt`).
#[derive(Debug, Default)]
pub struct Spojenia {
    mapa: Mutex<HashMap<String, Stav>>,
}

fn minuty(d: Duration) -> u64 {
    d.as_secs() / 60
}

impl Spojenia {
    /// Krabička `kto` sa ozvala v čase `cas` (text pre ľudí). Vráti text návratu, ak bola ohlásená ako chýbajúca.
    pub fn ozvala_sa(&self, kto: &str, teraz: Instant, cas: &str) -> Option<String> {
        let mut m = self.mapa.lock().ok()?;
        let novy = Stav { posledne: teraz, cas: cas.to_string(), hlasena: false };
        let stary = m.insert(kto.to_string(), novy)?;
        stary.hlasena.then(|| {
            format!(
                "{kto}: znova sa ozvala po {} min ticha (A3)",
                minuty(teraz.saturating_duration_since(stary.posledne))
            )
        })
    }

    /// Krabičky ticho dlhšie ako `ticho` – každá sa ohlási raz (texty pre okno a prehľad, zoradené).
    pub fn chybajuce(&self, teraz: Instant, ticho: Duration) -> Vec<String> {
        let Ok(mut m) = self.mapa.lock() else { return Vec::new() };
        let mut v: Vec<String> = m
            .iter_mut()
            .filter(|(_, s)| !s.hlasena && teraz.saturating_duration_since(s.posledne) >= ticho)
            .map(|(kto, s)| {
                s.hlasena = true;
                format!(
                    "{kto}: neozvala sa {} min (naposledy {}) – je vypnutá, bez siete alebo zamrznutá? (A3)",
                    minuty(teraz.saturating_duration_since(s.posledne)),
                    s.cas
                )
            })
            .collect();
        v.sort();
        v
    }

    /// Záložný zberač na PC, kým beží server: krabičkám odpovedá server, čakanie sa nepočíta (inak by PC po
    /// 30 min ohlásilo všetky krabičky).
    pub fn posun_vsetky(&self, teraz: Instant) {
        if let Ok(mut m) = self.mapa.lock() {
            for s in m.values_mut() {
                s.posledne = teraz;
                s.hlasena = false;
            }
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn ticho_navrat_a_zalozny_zberac() {
        let s = Spojenia::default();
        let t0 = Instant::now();
        let min = |m: u64| t0 + Duration::from_secs(m * 60);
        assert_eq!(s.ozvala_sa("03 RPi 3 B+ kovový chladič", t0, "2026-11-28 18:00"), None);
        assert_eq!(s.ozvala_sa("05 RPi 400", t0, "2026-11-28 18:00"), None);
        assert_eq!(s.ozvala_sa("05 RPi 400", min(25), "2026-11-28 18:25"), None);
        assert!(s.chybajuce(min(29), TICHO).is_empty());
        assert_eq!(
            s.chybajuce(min(31), TICHO),
            [
                "03 RPi 3 B+ kovový chladič: neozvala sa 31 min (naposledy 2026-11-28 18:00) – je vypnutá, bez siete \
              alebo zamrznutá? (A3)"
            ]
        );
        assert!(s.chybajuce(min(40), TICHO).is_empty(), "každá krabička len raz");
        assert_eq!(
            s.ozvala_sa("03 RPi 3 B+ kovový chladič", min(47), "2026-11-28 18:47").as_deref(),
            Some("03 RPi 3 B+ kovový chladič: znova sa ozvala po 47 min ticha (A3)")
        );
        assert_eq!(s.ozvala_sa("03 RPi 3 B+ kovový chladič", min(52), "2026-11-28 18:52"), None);
        // záložný zberač: server beží – nič sa nehlási
        s.posun_vsetky(min(100));
        assert!(s.chybajuce(min(120), TICHO).is_empty());
        assert_eq!(s.chybajuce(min(131), TICHO).len(), 2);
    }
}

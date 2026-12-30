//! Pamäť plagátov, keď karta nejde: do konca behu len RAM. **H489:** zaneprázdnená karta (`EBUSY` – oddiel má práve
//! iný proces) sa vypne len na chvíľu – bez nej by sa obrázky do konca behu sťahovali zo servera médií znova.

use super::{StavKarty, Vnutro};
use std::io;
use std::time::{Duration, Instant};

/// Po akom čase nový zoznam obrazovky zaneprázdnenú kartu znova skúsi (bez časovača).
const ZNOVA_PO: Duration = if cfg!(test) { Duration::from_millis(50) } else { Duration::from_secs(60) };

/// Karta nejde (nepripojí sa, plná, len na čítanie) – do konca behu len RAM; jeden riadok do záznamu.
pub(super) fn vypni_kartu(v: &Vnutro, e: &io::Error) {
    let mut s = v.stav();
    // H78: ani držaný oddiel (čítanie bez zámku) – uvoľní sa mimo zámku stavu
    let drzana = s.drzana.take();
    if !s.karta.vypnuta {
        let chvila = crate::karta_pripojenie::je_zaneprazdnena(e);
        s.karta.vypnuta = true;
        s.karta.znova = chvila.then(|| Instant::now() + ZNOVA_PO);
        s.karta.na_zapis.clear();
        s.karta.na_kodovanie.clear();
        drop(s);
        drop(drzana);
        let dokedy = if chvila { " – zatiaľ" } else { " –" };
        (v.zaznam)(format!("plagáty: karta nejde ({:?}){dokedy} len pamäť RAM", e.kind()));
    }
}

/// H489: karta bola len zaneprázdnená a čas uplynul – ďalšia dávka ju skúsi znova.
pub(super) fn skus_zapnut(k: &mut StavKarty) {
    if k.znova.is_some_and(|t| Instant::now() >= t) {
        k.znova = None;
        k.vypnuta = false;
    }
}

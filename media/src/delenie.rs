//! Posun v súbore bez indexu: delenie intervalu podľa času a kľúčový paket pred cieľom.

use orchidea_jadro::Vysledok;

/// Kratší interval sa už nedelí.
const KROK: u64 = 512 << 10;

/// Čítačka, ktorá vie začať čítať od ľubovoľnej polohy. Časy sú v tikoch hlavnej stopy.
pub(crate) trait Hladatelne {
    fn dlzka_suboru(&self) -> u64;
    /// Prvý čas v [od, po).
    fn cas_od(&mut self, od: u64, po: u64) -> Vysledok<Option<i64>>;
    /// Kľúčové pakety v [od, po): (poloha, čas).
    fn kluce(&mut self, od: u64, po: u64) -> Vysledok<Vec<(u64, i64)>>;
}

/// Posledný kľúčový paket s časom najviac `ciel`, inak prvý v súbore; `None` = súbor žiadny nemá.
pub(crate) fn kluc_pred(s: &mut impl Hladatelne, ciel: i64) -> Vysledok<Option<(u64, i64)>> {
    let (mut lo, mut hi) = (0, s.dlzka_suboru());
    while hi - lo > KROK {
        let stred = lo + (hi - lo) / 2;
        match s.cas_od(stred, hi)? {
            Some(t) if t <= ciel => lo = stred,
            _ => hi = stred,
        }
    }
    // kľúčový paket býva pred nájdeným miestom; okno sa zväčšuje, kým sa nenájde
    let po = lo + 2 * KROK;
    let mut okno = 2 * KROK;
    loop {
        let od = po.saturating_sub(okno);
        let kluce = s.kluce(od, po)?;
        match kluce.iter().rfind(|k| k.1 <= ciel) {
            Some(k) => return Ok(Some(*k)),
            None if od == 0 => return Ok(kluce.first().copied()),
            None => okno *= 2,
        }
    }
}

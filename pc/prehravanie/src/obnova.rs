// SPDX-License-Identifier: Apache-2.0
//! Kedy obrazovka ukáže ďalšiu snímku. Systém povie čas poslednej obnovy a jej trvanie; ďalšie sa dopočítajú.

/// Bez údajov od systému (virtuálny počítač, vypnutá obrazovka) sa ráta so 60 obnovami za sekundu.
const NAHRADNA_NS: i64 = 16_666_667;
/// 20 až 500 obnov za sekundu; iné hodnoty sú chyba merania.
const ROZUMNA_NS: std::ops::RangeInclusive<i64> = 2_000_000..=50_000_000;
/// Starší údaj o obnove už nehovorí nič o dnešnej fáze.
const PLATI_NS: u64 = 1_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Obnovy {
    perioda_ns: i64,
    /// čas niektorej skutočnej (alebo aspoň dopočítanej) obnovy
    kotva_ns: i64,
}

impl Obnovy {
    pub fn nove(teraz_ns: i64) -> Self {
        Self { perioda_ns: NAHRADNA_NS, kotva_ns: teraz_ns }
    }

    /// Čo hlási systém. Nezmyselné hodnoty sa nepoužijú a pokračuje sa v doterajšom rytme.
    pub fn vzorka(&mut self, perioda_ns: i64, obnova_ns: i64, teraz_ns: i64) {
        if !ROZUMNA_NS.contains(&perioda_ns) {
            return;
        }
        if obnova_ns.abs_diff(teraz_ns) <= PLATI_NS {
            self.kotva_ns = obnova_ns;
        } else if perioda_ns != self.perioda_ns {
            self.kotva_ns = teraz_ns;
        }
        self.perioda_ns = perioda_ns;
    }

    pub fn perioda_ns(&self) -> i64 {
        self.perioda_ns
    }

    /// Prvá obnova po čase `po_ns`.
    pub fn dalsia(&self, po_ns: i64) -> i64 {
        let n = po_ns.saturating_sub(self.kotva_ns).div_euclid(self.perioda_ns) + 1;
        self.kotva_ns.saturating_add(n.saturating_mul(self.perioda_ns))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn dopocita_dalsiu_obnovu() {
        let mut o = Obnovy::nove(0);
        assert_eq!(o.dalsia(0), NAHRADNA_NS);
        o.vzorka(10_000_000, 1_000_000_000, 1_004_000_000);
        assert_eq!(o.perioda_ns(), 10_000_000);
        assert_eq!(o.dalsia(1_004_000_000), 1_010_000_000);
        assert_eq!(o.dalsia(1_010_000_000), 1_020_000_000, "vždy až ďalšia");
        assert_eq!(o.dalsia(995_000_000), 1_000_000_000, "kotva smie byť aj v budúcnosti");
        assert_eq!(o.dalsia(985_000_000), 990_000_000);
    }

    #[test]
    fn nezmyselne_udaje() {
        let mut o = Obnovy::nove(5_000_000);
        o.vzorka(0, 100, 200);
        assert_eq!(o, Obnovy::nove(5_000_000));
        // systém fázu nepozná (0), frekvenciu áno
        o.vzorka(8_000_000, 0, 7_000_000_000);
        assert_eq!(o.dalsia(7_000_000_000), 7_008_000_000);
        // ďalšia rovnaká vzorka rytmus neposunie
        o.vzorka(8_000_000, 0, 7_003_000_000);
        assert_eq!(o.dalsia(7_003_000_000), 7_008_000_000);
    }
}

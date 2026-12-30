// SPDX-License-Identifier: Apache-2.0
//! Posuvník hlasitosti, zosilnenie nad 100 % a vyrovnanie hlasitosti filmu.

use lyra_ladenie::film::{NAJVIAC_ZOSILNIT_DB, Ovladanie, UpravaFilmu};
use orchidea_media::prehravanie::Prehravanie;
use orchidea_media::stopa::DruhStopy;
use std::sync::Arc;

/// Hlasitosť prehrávania.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hlasitost {
    /// 0,0 – 1,0
    pub zisk: f32,
    /// o koľko dB viac nad 100 %; špičky stráži obmedzovač
    pub zosilnit_db: f32,
    /// tiché dialógy hlasnejšie, výbuchy tichšie; platí len pre diela s obrazom, hudba si svoju dynamiku nechá
    pub vyrovnat: bool,
}

impl Default for Hlasitost {
    fn default() -> Self {
        Self { zisk: 1.0, zosilnit_db: 0.0, vyrovnat: false }
    }
}

impl Hlasitost {
    /// Posuvník 0–200. Do 100 tretia mocnina, aby bola zmena po celej dĺžke posuvníka počuteľná podobne (rovnako
    /// ako v LÝRE), ďalej zosilnenie až o 12 dB.
    pub fn z_posuvnika(h: f64, vyrovnat: bool) -> Self {
        let zisk = (h / 100.0).clamp(0.0, 1.0).powi(3) as f32;
        let nad = ((h - 100.0) / 100.0).clamp(0.0, 1.0) as f32;
        Self { zisk, zosilnit_db: nad * NAJVIAC_ZOSILNIT_DB, vyrovnat }
    }

    /// Úprava sa do cesty zvuku vloží, až keď je prvý raz potrebná; dovtedy nestojí nič.
    pub(super) fn uprav(self, p: &mut Prehravanie, o: &Arc<Ovladanie>) {
        let film = p.stopy().iter().any(|s| s.druh == DruhStopy::Video);
        o.nastav(self.vyrovnat && film, self.zosilnit_db);
        if o.treba() && !p.ma_upravu_zvuku() {
            p.nastav_upravu_zvuku(Some(Box::new(UpravaFilmu::nova(o.clone()))));
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn posuvnik() {
        let h = |h| Hlasitost::z_posuvnika(h, false);
        assert_eq!(h(100.0), Hlasitost::default(), "na 100 % sa zvuk nemení");
        assert_eq!((h(50.0).zisk, h(50.0).zosilnit_db), (0.125, 0.0));
        assert_eq!((h(150.0).zisk, h(150.0).zosilnit_db), (1.0, 6.0));
        assert_eq!([h(200.0), h(900.0)].map(|h| h.zosilnit_db), [NAJVIAC_ZOSILNIT_DB; 2]);
        assert_eq!((h(-5.0).zisk, h(f64::NAN).zosilnit_db.is_nan()), (0.0, true));
    }
}

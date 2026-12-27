//! **Denník** `dennik.txt` v priečinku aplikácie – riadky `RRRR-MM-DD hh:mm:ss STIAHNUTIE druh=… forma=… stav=…
//! bajtov=… ms=… stop_zvuku=… stop_titulkov=… preskocenych=…` (riadok z `lyra_stiahnutie::Zhrnutie`). **Len
//! štruktúra:** žiadne názvy titulov, adresy, mená ani heslá.

use lyra_stiahnutie::Zhrnutie;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;

/// Meno súboru denníka.
pub const SUBOR: &str = "dennik.txt";

/// Čas `RRRR-MM-DD hh:mm:ss` (miestny podľa posunu).
pub fn cas_riadka(t: i64, posun_min: i32) -> String {
    let t = t + i64::from(posun_min) * 60;
    let (r, m, d) = orchidea_pomocky::datum::datum_z_dni(t.div_euclid(86_400));
    let s = t.rem_euclid(86_400);
    format!("{r:04}-{m:02}-{d:02} {:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// Pripíše riadok sťahovania.
pub fn zapis(priecinok_aplikacie: &Path, z: &Zhrnutie, t: i64, posun_min: i32) -> io::Result<()> {
    std::fs::create_dir_all(priecinok_aplikacie)?;
    let mut f = OpenOptions::new().create(true).append(true).open(priecinok_aplikacie.join(SUBOR))?;
    writeln!(f, "{} {}", cas_riadka(t, posun_min), z.riadok())
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn cas() {
        assert_eq!(cas_riadka(0, 60), "1970-01-01 01:00:00");
        assert_eq!(cas_riadka(86_399, 0), "1970-01-01 23:59:59");
    }
}

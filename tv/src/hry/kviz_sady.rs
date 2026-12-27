//! **Kvíz zo sady otázok** (H436): vstavaná sada (Kyberbezpečnosť – Odhaľ podvod, kap. 2.12) alebo sada učiteľa
//! zo súboru na karte ([`super::obsah`]). Najviac [`OTAZOK`] otázok, poradie otázok aj možností zamiešané;
//! „znova“ = nové poradie. Čas otázky podľa voľby `* cas` v súbore, inak [`CAS_OTAZKY_MS`].

use super::casovac::VolbaCasu;
use super::kviz::{Kviz, OdozvaKvizu};
use super::obsah::Sada;
use super::profil::Profil;
use super::ramec::Faza;
use crate::kreslenie::Vzhlad;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::StupnicaTv;

/// Najviac otázok v jednej hre a normálny čas na otázku (ms).
pub const OTAZOK: usize = 10;
pub const CAS_OTAZKY_MS: u32 = 30_000;

/// Hra – kvíz zo sady.
#[derive(Clone, Debug)]
pub struct KvizSady {
    kviz: Kviz,
    sada: Sada,
    profil: Profil,
    semienko: u64,
}

impl KvizSady {
    pub fn nova(
        st: StupnicaTv,
        sada: Sada,
        profil: Profil,
        semienko: u64,
        volba_casu: VolbaCasu,
        j: Jazyk,
    ) -> KvizSady {
        let ulohy = sada.ulohy(semienko, OTAZOK, profil.moznosti(), j);
        let nazov = if sada.nazov.is_empty() {
            texty::text(j, "hry.sada.bez_nazvu").to_string()
        } else {
            sada.nazov.clone()
        };
        let pravidla = texty::text(j, "hry.sada.pravidla").to_string();
        let kviz = Kviz::novy(st, nazov, pravidla, ulohy, profil, CAS_OTAZKY_MS, volba_casu);
        KvizSady { kviz, sada, profil, semienko }
    }

    pub fn kviz(&self) -> &Kviz {
        &self.kviz
    }

    pub fn kluc(&mut self, k: Kluc, j: Jazyk) -> OdozvaKvizu {
        let znova = self.kviz.faza() == Faza::Vysledok && k == Kluc::Ok;
        let o = self.kviz.kluc(k, j);
        if znova {
            self.semienko = self.semienko.wrapping_add(1);
            self.kviz.nastav_ulohy(self.sada.ulohy(self.semienko, OTAZOK, self.profil.moznosti(), j));
        }
        o
    }

    pub fn tik(&mut self, ms: u32) -> OdozvaKvizu {
        self.kviz.tik(ms)
    }

    pub fn potrebuje_tiky(&self) -> bool {
        self.kviz.potrebuje_tiky()
    }

    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        self.kviz.kresli(v, mierka)
    }

    pub fn kresli_pauzu(&self, v: &Vzhlad, mierka: f32) -> Option<Kreslic> {
        self.kviz.kresli_pauzu(v, mierka)
    }
}

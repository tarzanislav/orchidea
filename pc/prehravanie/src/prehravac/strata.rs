// SPDX-License-Identifier: Apache-2.0
//! **Strata grafickej karty počas filmu.** Windows ju ohlási pri reštarte alebo aktualizácii ovládača, po odpojení
//! doku s kartou a niekedy po uspaní. Všetko, čo na karte bolo, vtedy zanikne. Zvuk ide ďalej, obraz sa vytvorí znova
//! a pokračuje tam, kde je práve zvuk.

use super::{MS, Porucha, Slucka};
use crate::vystup::{Dekoder, Platno};

/// Kým sa ovládač vymieňa, karta chýba aj niekoľko sekúnd.
const SKUSAT_NS: i64 = 500 * MS;
const NAJDLHSIE_NS: i64 = 20_000 * MS;
/// Straty v tomto čase spolu súvisia.
const SUVISIA_NS: i64 = 60_000 * MS;
/// Keď sa karta stráca opakovane a dekodér pritom zlyhá, zhadzuje ju zrejme dekódovanie: ďalej bez neho.
const PODOZRIVE: u32 = 3;
const NAJVIAC_STRAT: u32 = 6;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Straty {
    /// kedy skúsiť obraz vytvoriť; `None` = obraz je v poriadku
    skusit_o: Option<i64>,
    /// posledná strata a koľko ich za sebou bolo
    posledna: Option<(i64, u32)>,
}

impl Straty {
    /// O koľko nanosekúnd sa má slučka zobudiť kvôli novému pokusu.
    pub fn cakanie(&self, t: i64) -> Option<i64> {
        self.skusit_o.map(|o| o - t)
    }
}

impl<D: Dekoder, P: Platno<D::Snimka>> Slucka<D, P> {
    /// Zistí stratu karty a pokúsi sa o nápravu. Vráti, či je obraz použiteľný.
    pub(super) fn over_kartu(&mut self, t: i64) -> bool {
        if self.straty.skusit_o.is_none() {
            if !self.platno.zmizla(t) {
                return true;
            }
            let predtym = self.straty.posledna.filter(|p| t - p.0 < SUVISIA_NS).map_or(0, |p| p.1);
            let kolko = predtym + 1;
            self.straty = Straty { skusit_o: Some(t), posledna: Some((t, kolko)) };
            if kolko > NAJVIAC_STRAT {
                self.zlyhaj(Porucha::Trvala("grafická karta opakovane prestáva pracovať".into()));
                return false;
            }
            let zlyhal = |d: &D| d.zlyhal().or_else(|| d.karta_zlyhala()).is_some();
            if kolko >= PODOZRIVE && self.beh.as_ref().and_then(|b| b.dekoder.as_ref()).is_some_and(zlyhal) {
                self.zlyhalo += 1;
            }
        }
        if self.straty.skusit_o.is_some_and(|o| t < o) {
            return false;
        }
        match self.platno.obnov() {
            Ok(()) => {
                self.straty.skusit_o = None;
                self.pocty.obnov_obrazu += 1;
                self.novy_dekoder(t);
                true
            }
            Err(e) => {
                if self.straty.posledna.is_some_and(|p| t - p.0 > NAJDLHSIE_NS) {
                    self.zlyhaj(Porucha::Trvala(e));
                } else {
                    self.straty.skusit_o = Some(t + SKUSAT_NS);
                }
                false
            }
        }
    }

    /// Nový dekodér namiesto toho, ktorý zanikol s kartou alebo zlyhal; obraz pokračuje od miesta, kde sa práve hrá.
    pub(super) fn novy_dekoder(&mut self, t: i64) {
        let poloha = self.poloha_ns(t);
        let Some(b) = &mut self.beh else { return };
        let Some(tok) = b.dekoder.as_ref().and(b.p.info().video.as_ref()).map(|v| v.tok) else { return };
        b.snimky.clear();
        b.dekoder = None;
        match (self.vyroba)(tok, self.zlyhalo) {
            Ok(d) => (b.dekoder, b.ponahla) = (Some(d), true),
            Err(e) if b.prud.is_some() => {
                self.bez_obrazu = Some(e);
                return self.znova(t, true);
            }
            Err(e) => return self.zlyhaj(Porucha::Trvala(e)),
        }
        if self.zive.zivo {
            // späť sa ísť nedá, obraz začne najbližšou kľúčovou snímkou
            (b.po_kluc, b.koniec_videa, b.druhe_pole_ns) = (true, false, None);
        } else {
            self.posun(poloha, t);
        }
    }
}

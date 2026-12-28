// SPDX-License-Identifier: Apache-2.0
//! **Živé vysielanie:** nedá sa v ňom posúvať, nemá koniec a spojenie sa môže prerušiť. Slučka ho potom otvorí znova,
//! zakaždým po dlhšej chvíli a len niekoľkokrát, aby server nezaťažovala.

use super::{Cakanie, Faza, MS, Porucha, Povod, Slucka, za};
use crate::vystup::{Dekoder, Platno};

/// Odstupy medzi pokusmi; po poslednom sa prehrávanie skončí chybou.
const ODSTUPY_NS: [i64; 5] = [1_000 * MS, 2_000 * MS, 4_000 * MS, 8_000 * MS, 15_000 * MS];
/// Po takom čase bez prerušenia sa pokusy rátajú odznova.
const POKOJ_NS: i64 = 10_000 * MS;
/// Spojenie trvá, ale nič neprichádza.
const BEZ_UDAJOV_NS: i64 = 10_000 * MS;
/// Kratší odstup od živého vysielania nestojí za nové spojenie.
const BLIZKO_NS: i64 = 1_000 * MS;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Zive {
    pub zivo: bool,
    /// neúspešné alebo prerušené otvorenia za sebou
    pub zlyhani: u32,
    /// spojenie treba otvoriť znova; čas určí najbližší krok
    prerusene: bool,
    znova_o: Option<i64>,
    hra_od: Option<i64>,
    bez_udajov_od: Option<i64>,
    pozastavene_od: Option<i64>,
    pozadu_ns: i64,
}

impl Zive {
    /// Ostáva ešte pokus? Volá sa pri každej poruche spojenia.
    pub fn skusi_znova(&mut self) -> bool {
        (self.hra_od, self.bez_udajov_od, self.znova_o) = (None, None, None);
        self.zlyhani += 1;
        self.prerusene = self.zivo && self.zlyhani as usize <= ODSTUPY_NS.len();
        self.prerusene
    }

    /// Práve otvorené vysielanie ide odteraz.
    pub fn otvorene(&mut self) {
        (self.prerusene, self.znova_o, self.pozadu_ns) = (false, None, 0);
    }

    pub fn pauza(&mut self, ano: bool, t: i64) {
        self.pozadu_ns = self.pozadu(t);
        self.pozastavene_od = ano.then_some(t);
        self.bez_udajov_od = None;
    }

    /// Ako ďaleko je obraz za živým vysielaním kvôli pozastaveniu.
    pub fn pozadu(&self, t: i64) -> i64 {
        self.pozadu_ns + self.pozastavene_od.map_or(0, |od| t - od)
    }
}

impl<D: Dekoder, P: Platno<D::Snimka>> Slucka<D, P> {
    /// Odkiaľ dielo je (relácia z archívu nie je živá stanica). Volať pred [`Slucka::zacni`].
    pub fn nastav_povod(&mut self, povod: Povod) {
        self.povod = povod;
        self.zive = Zive { zivo: povod == Povod::Zive, ..Zive::default() };
    }

    /// Po pozastavení späť na to, čo sa vysiela práve teraz.
    pub fn nazivo(&mut self, t: i64) {
        if !self.zive.zivo {
            return;
        }
        if self.beh.is_some() && self.zive.pozadu(t) < BLIZKO_NS {
            return self.pozastav(false, t);
        }
        self.pauza = false;
        self.zive = Zive { zivo: true, ..Zive::default() };
        self.otvor_znova();
    }

    fn otvor_znova(&mut self) {
        self.faza = Faza::Nacitava;
        if let Err(e) = self.postav(0, true) {
            self.zlyhaj(e);
        }
    }

    /// Krok bez otvoreného diela: po skončení nič, pri prerušenej stanici čaká na ďalší pokus.
    pub(super) fn krok_bez_diela(&mut self, t: i64) -> Cakanie {
        if !self.zive.prerusene || self.pauza {
            return Cakanie::default();
        }
        let odstup = ODSTUPY_NS[(self.zive.zlyhani.max(1) as usize - 1).min(ODSTUPY_NS.len() - 1)];
        let o = *self.zive.znova_o.get_or_insert(t + odstup);
        if t >= o {
            self.otvor_znova();
            return Cakanie { najviac: Some(za(0)), obnovy: false };
        }
        Cakanie { najviac: Some(za(o - t)), obnovy: false }
    }

    /// Prerušené alebo stojace spojenie; volá sa po každom kroku.
    pub(super) fn over_spojenie(&mut self, t: i64) {
        if !self.zive.zivo || self.pauza {
            return;
        }
        if self.faza == Faza::Skoncene {
            return self.zlyhaj(Porucha::Zdroj("vysielanie sa prerušilo".into()));
        }
        let Some(b) = &self.beh else { return };
        let stoji = b.p.stav(t).caka_na_udaje;
        let z = &mut self.zive;
        z.bez_udajov_od = stoji.then(|| z.bez_udajov_od.unwrap_or(t));
        if self.faza == Faza::Hra && t - *z.hra_od.get_or_insert(t) > POKOJ_NS {
            z.zlyhani = 0;
        }
        if z.bez_udajov_od.is_some_and(|od| t - od > BEZ_UDAJOV_NS) {
            self.zlyhaj(Porucha::Zdroj("stanica neposiela obraz ani zvuk".into()));
        }
    }
}

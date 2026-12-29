//! **Stiahnuté, pozreté a odporúčané v riadení**: spoločné súbory s Večernicou ([`crate::tituly`],
//! [`crate::odporucane`]) a odporúčania pre rozhranie.

use super::Riadenie;
use super::most::{obj, slovo_kinovny, volitelny};
use super::pc::kreslenie::program::televizny_den;
use orchidea_media::json::Json;
use orchidea_tvprogram::odporucania::Odporucana;
use orchidea_tvprogram::{OznacenaRelacia, Relacia};
use std::collections::HashSet;

/// Relácia sa od odporúčania mohla v programe posunúť najviac o toľko (sekundy).
const POSUN_S: i64 = 15 * 60;

impl Riadenie {
    /// Nové súbory v spoločnom priečinku: stav titulov a odporúčania.
    pub(super) fn skontroluj_tituly(&mut self) {
        let (teraz, priecinok) = (self.teraz(), self.nastavenia.na_stiahnutie.clone());
        for (zmena, sprava) in
            [self.tituly_stav.skontroluj(&priecinok, teraz), self.odporucane.skontroluj(&priecinok, teraz)]
        {
            self.zmena |= zmena;
            if let Some(t) = sprava {
                self.hlas(t);
            }
        }
    }

    /// Dokončené sťahovania do stavu titulov a zápis zmien; `true` = všetko je na disku. Neúspešný zápis sa zopakuje
    /// pri ďalšom kole.
    pub(super) fn obnov_tituly(&mut self) -> bool {
        let teraz = self.teraz();
        self.zmena |= self.tituly_stav.dokoncene(&self.rad.snimka(), teraz);
        let priecinok = &self.nastavenia.na_stiahnutie;
        self.tituly_stav.uloz(&self.priecinok.join("pamat"), priecinok, teraz).is_ok()
    }

    /// Odporúčania, ktoré ešte neskončili: `{"zostavy": [{"id", "relacie": [{"kluc", "stanica", "den", "preco",
    /// "chod", "relacia"}]}]}`. `kluc` chýba, keď stanicu v programe nemáme.
    pub(super) fn most_odporucania(&mut self) -> Json {
        let teraz = self.teraz();
        let mut hladac = std::mem::take(&mut self.v_kinovni);
        hladac.obnov(&self.kinovna.stav());
        let zapnute = self.nastavenia.kinovna();
        let ulohy = self.stavy_stahovania();
        let oznacene: HashSet<(&str, i64)> =
            self.oznacene.relacie().iter().map(|r| (r.stanica.as_str(), r.od)).collect();
        let dnes = televizny_den(teraz, self.pasmo_min);
        let mut jedna = |x: &Odporucana| {
            let (kluc, meno, r) = self.odporucana_relacia(&x.relacia);
            let stav = kluc
                .as_deref()
                .and_then(|k| self.most_stanica(k).ok())
                .map(|st| (st, self.stav_bunky(st, &r, teraz, &ulohy, &oznacene)));
            let kinovna = hladac.najdi(&r, zapnute).map(slovo_kinovny);
            obj(vec![
                ("kluc", volitelny(kluc.as_deref())),
                ("stanica", volitelny(meno.as_deref())),
                ("den", (televizny_den(r.od, self.pasmo_min) - dnes).into()),
                ("preco", volitelny(x.preco)),
                ("chod", volitelny(x.chod)),
                ("relacia", self.relacia_json(kluc.as_deref().unwrap_or_default(), &r, stav, kinovna)),
            ])
        };
        let platne = if self.nastavenia.odporucania { self.odporucane.platne(teraz) } else { Vec::new() };
        let zostavy: Vec<Json> = platne
            .into_iter()
            .filter_map(|o| {
                let v: Vec<Json> =
                    o.relacie.iter().filter(|x| x.relacia.do_ > teraz).map(&mut jedna).collect();
                let id = o.zostava.filter(|_| !v.is_empty())?.id();
                Some(obj(vec![("id", id.into()), ("relacie", Json::Pole(v))]))
            })
            .collect();
        self.v_kinovni = hladac;
        obj(vec![("zostavy", Json::Pole(zostavy))])
    }

    /// Stanica (kľúč a meno) v našom programe a relácia; keď ju v ňom máme, aj s opisom a posledným časom.
    fn odporucana_relacia(&self, o: &OznacenaRelacia) -> (Option<String>, Option<String>, Relacia) {
        let (trvale, nazov) = (o.id_stanice.as_deref(), o.nazov_stanice.as_deref());
        let (kluc, meno, program) = match self.program_bez_iptv() {
            Some(p) => match p.najdi(trvale, nazov) {
                Some(s) => (Some(format!("v{}", s.id)), Some(s.nazov.clone()), p.relacie(&s.id)),
                None => (None, None, None),
            },
            None => {
                let k = self.kluc_stanice_vecernice(&o.stanica, trvale, nazov);
                let s = k.as_deref().and_then(|k| self.most_stanica(k).ok()).map(|i| &self.stanice[i]);
                let program = k.as_ref().and_then(|k| self.program_tv.get(k)).map(Vec::as_slice);
                (k, s.map(|s| s.meno.clone()), program)
            }
        };
        let nasa = program
            .into_iter()
            .flatten()
            .filter(|r| r.nazov == o.nazov && (r.od - o.od).abs() <= POSUN_S)
            .min_by_key(|r| (r.od - o.od).abs());
        let r = nasa
            .cloned()
            .unwrap_or_else(|| Relacia { stanica: kluc.clone().unwrap_or_default(), ..o.na_relaciu() });
        (kluc, meno.or_else(|| o.nazov_stanice.clone()), r)
    }
}

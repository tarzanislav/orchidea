//! **Na zhliadnutie**: relácie, ktoré si človek v TV programe vybral na pozeranie. Nič sa pritom nesťahuje.
//!
//! Zoznam je v `na-zhliadnutie.json` v tvare `vyber-relacii` ([`Oznacene`]). Film alebo seriál, ktorý sa dá spoľahlivo
//! rozpoznať (rok alebo číslo TMDB), dostane zároveň označenie „chcem vidieť“, takže ho pozná aj Večernica a iný
//! počítač.

use super::Riadenie;
use super::most::{obj, slovo_kinovny, volitelny};
use crate::tituly::Oznacenie;
use orchidea_media::json::Json;
use orchidea_tvprogram::{Druh, OznacenaRelacia, Oznacene, Relacia};
use std::path::Path;

const SUBOR: &str = "na-zhliadnutie.json";

pub(super) fn nacitaj(priecinok: &Path) -> Oznacene {
    let t = std::fs::read_to_string(priecinok.join(SUBOR)).ok();
    t.and_then(|t| Oznacene::citaj(&t).ok()).map(|x| x.0).unwrap_or_default()
}

impl Riadenie {
    pub(super) fn uloz_zhliadnutie(&mut self) -> Result<(), String> {
        std::fs::create_dir_all(&self.priecinok)
            .and_then(|()| crate::pamat::vymen(&self.priecinok.join(SUBOR), &self.zhliadnutie.zapis()))
            .map_err(|e| format!("Zoznam Na zhliadnutie sa nepodarilo uložiť ({e})."))
    }

    /// Meno stanice a relácia z programu, ktorý je práve načítaný.
    fn relacia_programu(&self, stanica: &str, od: i64) -> Option<(String, Relacia)> {
        if let Some(o) = self.program_bez_iptv() {
            let id = stanica.strip_prefix('v')?;
            let meno = o.stanice().find(|s| s.id == id)?.nazov.clone();
            let mut r = o.relacie(id)?.iter().find(|r| r.od == od)?.clone();
            r.stanica = stanica.into();
            return Some((meno, r));
        }
        let i = self.most_stanica(stanica).ok()?;
        let mut r = self.pc_relacia_tv(i, od)?;
        r.stanica = stanica.into();
        Some((self.stanice[i].meno.clone(), r))
    }

    /// Relácia zo zoznamu, aj keď program jej stanice teraz načítaný nie je.
    pub(super) fn zhliadnuta_relacia(&self, stanica: &str, od: i64) -> Option<Relacia> {
        let o = self.zhliadnutie.relacie().iter().find(|o| o.stanica == stanica && o.od == od)?;
        Some(o.na_relaciu())
    }

    pub(super) fn most_zhliadnut(&mut self, stanica: &str, od: i64, ano: bool) -> Result<Json, String> {
        let relacia = self.relacia_programu(stanica, od);
        if ano {
            let (meno, r) = relacia.as_ref().ok_or("relácia už v programe nie je")?;
            let mut o = OznacenaRelacia::z_relacie(r, Some(meno));
            o.id_stanice = self.trvale.iter().find(|(k, _)| k == stanica).map(|x| x.1.clone());
            self.zhliadnutie.oznac(o);
        } else {
            self.zhliadnutie.odznac(stanica, od);
        }
        self.uloz_zhliadnutie()?;
        let titul = relacia
            .map(|x| x.1)
            .filter(|r| matches!(r.druh, Druh::Film | Druh::Serial) && (r.rok.is_some() || r.tmdb.is_some()));
        if let Some(r) = titul.filter(|r| self.tituly_stav.stav(r).chcem != ano) {
            let teraz = self.teraz();
            self.tituly_stav.oznac(&r, Oznacenie::Chcem, ano, teraz);
            self.obnov_tituly();
        }
        Ok(Json::Null)
    }

    /// Zoznam podľa začiatku. `kedy`: `bude`, `bezi`, `archiv` (dá sa prehrať z archívu) alebo `bolo`.
    pub(super) fn most_na_zhliadnutie(&mut self) -> Json {
        let teraz = self.teraz();
        let zapnute = self.nastavenia.kinovna();
        let mut hladac = std::mem::take(&mut self.v_kinovni);
        hladac.obnov(&self.kinovna.stav());
        let polozky = self.zhliadnutie.relacie().iter().map(|o| {
            let st = self.most_stanica(&o.stanica).ok();
            let v_archive = st.is_some_and(|i| {
                let dni = i64::from(self.stanice[i].archiv_dni);
                o.od >= teraz - dni * 86_400 && dni > 0
            });
            let kedy = match () {
                () if o.od > teraz => "bude",
                () if o.do_ > teraz => "bezi",
                () if v_archive => "archiv",
                () => "bolo",
            };
            let r = Relacia {
                rok: o.rok,
                tmdb: o.tmdb.clone(),
                ..Relacia::nova("", &o.stanica, o.od, o.do_, &o.nazov, o.druh.unwrap_or(Druh::Film))
            };
            let kinovna = o.druh.and_then(|_| hladac.najdi(&r, zapnute)).map(slovo_kinovny);
            let podnazov = o.epizoda.as_ref().and_then(|e| e.nazov.as_deref());
            obj(vec![
                ("stanica", o.stanica.as_str().into()),
                ("nazov_stanice", volitelny(o.nazov_stanice.as_deref())),
                ("od", o.od.into()),
                ("do", o.do_.into()),
                ("nazov", o.nazov.as_str().into()),
                ("podnazov", volitelny(podnazov)),
                ("rok", o.rok.map_or(Json::Null, |x| i64::from(x).into())),
                ("kedy", kedy.into()),
                ("archiv", v_archive.into()),
                ("kinovna", volitelny(kinovna)),
            ])
        });
        let polozky = polozky.collect();
        self.v_kinovni = hladac;
        obj(vec![("teraz", teraz.into()), ("polozky", Json::Pole(polozky))])
    }
}

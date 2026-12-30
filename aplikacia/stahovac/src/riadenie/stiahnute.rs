//! Most pre záložku Stiahnuté: zoznam súborov, ich orezanie a prehratie ([`crate::stiahnute`]).

use super::most::{desatinne, nazov_zaznamu, obj, volitelny};
use super::prehravanie::Popis;
use super::{Riadenie, ZiadostOkna};
use crate::prehravanie::{Dielo, Hlas, Zdroj};
use crate::rad::StavUlohy;
use crate::rozpracovane::Zdroj as ZdrojStiahnutia;
use crate::stiahnute::StavStrihu;
use lyra_stiahnutie::strih::Usek;
use orchidea_media::json::Json;
use std::sync::Arc;

impl Riadenie {
    /// Dokončené úlohy radu, ktoré zoznam ešte nemá.
    pub(super) fn dopln_stiahnute(&mut self) {
        for u in self.rad.snimka().iter().filter(|u| u.stav == StavUlohy::Hotova) {
            let Some(h) = &u.hotovy else { continue };
            if !self.stiahnute_ulohy.insert(u.id) {
                continue;
            }
            let od = match &u.zaznam.zdroj {
                ZdrojStiahnutia::Archiv { zaciatok, .. } => Some(*zaciatok),
                _ => None,
            };
            let stanica = u.zaznam.podklad.stanica.as_deref().filter(|_| od.is_some());
            let ms = h.trvanie_s as i64 * 1000;
            self.stiahnute.pribudol(
                h.subor.clone(),
                &nazov_zaznamu(&u.zaznam.zdroj, &u.nazov),
                stanica,
                od,
                self.teraz(),
                ms,
            );
        }
    }

    /// `[{"id", "nazov", "stanica", "od", "kedy", "trvanie_ms", "bajtov", "orezany", "strih", "podiel", "chyba",
    /// "poznamka", "novy_ms"}]`, od najnovšieho. `bajtov` je `null`, keď súbor na mieste nie je. `strih` je `nic`, `reze`,
    /// `hotovo` (čaká na potvrdenie) alebo `chyba`.
    pub(super) fn most_stiahnute(&mut self) -> Json {
        self.dopln_stiahnute();
        // staršie súbory stačí nájsť raz za beh programu
        if !self.testovaci && !std::mem::replace(&mut self.stiahnute_prehladane, true) {
            self.stiahnute.prehladaj(&self.nastavenia.priecinok);
        }
        // čo sa pri sťahovaní nepodarilo (napríklad kratší záznam), povie program, kým beží
        let poznamky: std::collections::HashMap<_, _> = (self.rad.snimka().iter())
            .filter(|u| u.stav == StavUlohy::Hotova)
            .filter_map(|u| Some((u.hotovy.as_ref()?.subor.clone(), u.dovod.clone()?)))
            .collect();
        let v = self.stiahnute.zoznam().into_iter().map(|(p, stav)| {
            let (strih, podiel, chyba) = match &stav {
                StavStrihu::Nic => ("nic", None, None),
                StavStrihu::Reze(p) => ("reze", Some(*p as f32 / 1000.0), None),
                StavStrihu::Hotovo => ("hotovo", None, None),
                StavStrihu::Chyba(e) => ("chyba", None, Some(e.as_str())),
            };
            obj(vec![
                ("id", p.id.into()),
                ("nazov", p.nazov.as_str().into()),
                ("stanica", volitelny(p.stanica.as_deref())),
                ("od", p.od.map_or(Json::Null, Json::from)),
                ("kedy", p.kedy.into()),
                ("trvanie_ms", p.trvanie_ms.into()),
                ("bajtov", p.subor.metadata().map_or(Json::Null, |m| m.len().into())),
                ("orezany", p.orezany.into()),
                ("strih", strih.into()),
                ("podiel", podiel.map_or(Json::Null, desatinne)),
                ("chyba", volitelny(chyba)),
                ("poznamka", volitelny(poznamky.get(&p.subor).map(String::as_str))),
                ("novy_ms", p.novy_ms.map_or(Json::Null, Json::from)),
            ])
        });
        Json::Pole(v.collect())
    }

    /// `udaje` vráti `{"trvanie_ms", "snimka_ms", "presne", "od_ms", "do_ms"}`: kde sa relácia začína a končí podľa
    /// programu staníc, inak celý súbor. `presne` = strihá sa na snímku; inak sa začne najbližšou možnou snímkou pred
    /// vybraným miestom.
    pub(super) fn prikaz_strihu(
        &mut self,
        urob: &str,
        id: u64,
        od_ms: i64,
        do_ms: i64,
    ) -> Result<Json, String> {
        match urob {
            "udaje" => {
                let p = self.stiahnute.podrobnosti(id)?;
                let u = p.relacia.unwrap_or(Usek { od_ms: 0, do_ms: p.trvanie_ms });
                return Ok(obj(vec![
                    ("trvanie_ms", p.trvanie_ms.into()),
                    ("snimka_ms", desatinne(p.snimka_us as f32 / 1000.0)),
                    ("presne", p.presne.into()),
                    ("od_ms", u.od_ms.into()),
                    ("do_ms", u.do_ms.into()),
                ]));
            }
            "orez" => self.stiahnute.orez(id, Usek { od_ms, do_ms })?,
            "zrus" => self.stiahnute.zrus(),
            "dobre" => self.stiahnute.dobre(id)?,
            "inak" => self.stiahnute.inak(id)?,
            "odober" => self.stiahnute.odober(id)?,
            "ukaz" => self.ziadost = Some(ZiadostOkna::UkazSubor(self.stiahnute.subor(id, false)?.1)),
            _ => return Err("neznámy úkon".into()),
        }
        self.zmena = true;
        Ok(Json::Null)
    }

    /// Súbor zo zoznamu Stiahnuté; `novy` = orezaný, ktorý čaká na potvrdenie. `strih` = hrá v editore, miesto ani
    /// pozreté sa nezapamätá.
    pub(super) fn subor_na_prehratie(
        &mut self,
        id: u64,
        novy: bool,
        strih: bool,
        hlas: &Hlas,
    ) -> Result<Dielo, String> {
        let (p, subor) = self.stiahnute.subor(id, novy)?;
        // orezaný súbor má iné časy, miesto z pôvodného naň neplatí
        let kluc = format!("subor:{id:x}:{}", if novy || p.orezany { "o" } else { "" });
        let mut co = self.polozka(&kluc, None, None);
        if strih {
            co.kluc.clear();
        }
        let popis = Popis { nazov: p.nazov, podnazov: p.stanica, co };
        Ok(self.dielo(popis, Zdroj::Subor(subor), Arc::default(), hlas))
    }
}

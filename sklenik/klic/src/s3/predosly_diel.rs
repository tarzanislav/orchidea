//! **H478 – „Predchádzajúci diel“ v prehrávači Kinovne.** Server dáva len ďalší diel (`next_item_id` plánu),
//! predchádzajúci nie. Krabička ho zistí z detailu seriálu, ktorý už má v pamäti (súhrny sezón a dielov
//! `GET /items/{id}/children` z detailu alebo z Prehrať seriál – `crate::s3_detail::PamatSuhrnov`), **bez novej
//! požiadavky na server** (šetrnosť H460). Diely v pamäti nie sú → tlačidlo sa neukáže (`UlohaS3::predosly_diel`).
//! Prvý diel sezóny → posledný diel predošlej sezóny, len keď sú jej diely v pamäti a medzi sezónami nič nechýba.
//! Špeciály (sezóna 0) len medzi sebou. Presunuté mimo `s3.rs` aj s vybavením riadku ďalšieho dielu (strážca
//! veľkosti H423).

use super::*;

/// **R439, H478:** riadok prehrávača o inom diele – `Some(false)` ďalší (`S3_DALSI`), `Some(true)` predchádzajúci
/// (`S3_PREDOSLY`).
pub(super) fn smer_dielu(r: &str) -> Option<bool> {
    match r.trim() {
        lyra_prud::s3::RIADOK_DALSI => Some(false),
        lyra_prud::s3::RIADOK_PREDOSLY => Some(true),
        _ => None,
    }
}

/// **H478:** id predchádzajúceho dielu k dielu `id` zo súhrnov v pamäti (len dostupné diely toho istého seriálu);
/// `None` = `id` nie je diel s číslom sezóny a dielu, je prvý, alebo predošlá sezóna nie je v pamäti celá.
pub(crate) fn predosly_diel<'a>(
    suhrny: impl IntoIterator<Item = &'a lyra_s3::SuhrnPolozky>,
    id: &str,
) -> Option<String> {
    use lyra_s3::DruhPolozky as D;
    let suhrny: Vec<&lyra_s3::SuhrnPolozky> = suhrny.into_iter().collect();
    let kluc = |s: &lyra_s3::SuhrnPolozky| Some((s.cislo_sezony?, s.cislo_dielu?));
    let teraz = suhrny.iter().find(|s| s.id == id && s.druh == D::Diel)?;
    let (sezona, diel) = kluc(teraz)?;
    let serial = teraz.serial_id.as_deref()?;
    let zo_serialu = |s: &&&lyra_s3::SuhrnPolozky| s.serial_id.as_deref() == Some(serial);
    let (s0, d0) = suhrny
        .iter()
        .filter(zo_serialu)
        .filter(|s| s.druh == D::Diel && s.dostupne && s.id != id)
        .filter_map(|s| Some((kluc(s)?, s)))
        .filter(|((s, d), _)| (*s == 0) == (sezona == 0) && (*s, *d) < (sezona, diel))
        .max_by_key(|(k, _)| *k)?;
    if s0.0 != sezona {
        // predošlá sezóna: žiadna známa sezóna medzi nimi; bez súhrnov sezón len susedné číslo
        let sezony: Vec<u32> = suhrny
            .iter()
            .filter(zo_serialu)
            .filter(|s| s.druh == D::Sezona)
            .filter_map(|s| s.cislo_sezony)
            .collect();
        let medzi = |c: &u32| *c > s0.0 && *c < sezona;
        if sezony.iter().any(medzi) || (sezony.is_empty() && s0.0 + 1 != sezona) {
            return None;
        }
    }
    Some(d0.id.clone())
}

/// **H478:** predchádzajúci diel z pamäte detailov procesu TV (spoločná pre relácie S3 a vlákno).
pub(super) fn predosly_z_pamate(id: &str) -> Option<String> {
    let pamat = crate::s3_detail::spolocna();
    let p = crate::s3_detail::zamkni(&pamat);
    predosly_diel(p.suhrny.vsetky(), id)
}

/// **H478:** sezóny a diely, ktoré vlákno načítalo pre Prehrať seriál, do pamäte detailov (aj predchádzajúci diel
/// ich potom pozná – bez ďalšej požiadavky).
pub(super) fn do_pamate<'a>(s: impl IntoIterator<Item = &'a lyra_s3::SuhrnPolozky>) {
    crate::s3_detail::zamkni(&crate::s3_detail::spolocna()).suhrny.vloz_vsetky(s);
}

impl<M: MiestoS3 + Clone + Send + 'static> VlaknoS3<M> {
    /// **R439:** ďalší diel – stará relácia HLS preč, plán ďalšej položky od začiatku → nová úloha. **H478:**
    /// predchádzajúci diel rovnako, id z pamäte ([`predosly_z_pamate`]).
    pub(super) fn iny_diel(&mut self, film: FilmVlakna, predosly: bool) {
        let ciel = if predosly { predosly_z_pamate(&film.polozka) } else { film.plan.dalsia_polozka.clone() };
        let Some(ciel) = ciel else {
            let z = if predosly {
                "S3: predchádzajúci diel – v pamäti nie je"
            } else {
                "S3: ďalší diel – server žiadny neponúka"
            };
            (self.posli)(SpravaS3::Zaznam(z.into()));
            self.film = Some(film);
            return;
        };
        if let Some(rel) = film.plan.relacia.as_deref()
            && let Some(k) = self.klient()
        {
            let _ = k.hls_koniec(rel);
        }
        let z = if predosly {
            "S3: predchádzajúci diel – žiadam plán"
        } else {
            "S3: ďalší diel – žiadam plán"
        };
        (self.posli)(SpravaS3::Zaznam(z.into()));
        self.plan(ciel, true, VolbyFilmu::default());
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn suhrn(
        id: &str,
        druh: lyra_s3::DruhPolozky,
        serial: &str,
        sezona: u32,
        diel: Option<u32>,
    ) -> lyra_s3::SuhrnPolozky {
        let j = format!(
            r#"{{"id":"{id}","kind":"{}","title":"Lipka","series_id":"{serial}","season_number":{sezona}{}}}"#,
            if druh == lyra_s3::DruhPolozky::Diel { "episode" } else { "season" },
            diel.map_or(String::new(), |d| format!(r#","episode_number":{d}"#)),
        );
        let mut s = lyra_s3::typy::rozober_detail(j.as_bytes()).expect("súhrn").suhrn;
        s.dostupne = true;
        s
    }

    /// **H478:** predchádzajúci diel v sezóne, cez hranicu sezóny (predošlá sezóna v pamäti), nie cez chýbajúcu
    /// sezónu, nie cez nedostupný diel, nie zo špeciálov, nie z iného seriálu; prvý diel = nič.
    #[test]
    fn h478_predosly_diel_z_pamate() {
        use lyra_s3::DruhPolozky::{Diel, Sezona};
        let mut v = vec![
            suhrn("s1", Sezona, "A", 1, None),
            suhrn("s2", Sezona, "A", 2, None),
            suhrn("a11", Diel, "A", 1, Some(1)),
            suhrn("a12", Diel, "A", 1, Some(2)),
            suhrn("a21", Diel, "A", 2, Some(1)),
            suhrn("a23", Diel, "A", 2, Some(3)),
            suhrn("a01", Diel, "A", 0, Some(1)),
            suhrn("b11", Diel, "B", 1, Some(9)),
        ];
        let mut nedostupny = suhrn("a22", Diel, "A", 2, Some(2));
        nedostupny.dostupne = false;
        v.push(nedostupny);
        assert_eq!(v[2].druh, Diel, "druh dielu z `kind`");
        let p = |v: &[lyra_s3::SuhrnPolozky], id: &str| predosly_diel(v, id);
        assert_eq!(p(&v, "a12").as_deref(), Some("a11"));
        assert_eq!(p(&v, "a23").as_deref(), Some("a21"), "nedostupný diel sa preskočí");
        assert_eq!(p(&v, "a21").as_deref(), Some("a12"), "prvý diel sezóny → posledný predošlej");
        assert_eq!(p(&v, "a11"), None, "prvý diel seriálu (špeciál nie)");
        assert_eq!(p(&v, "a01"), None, "špeciály len medzi sebou");
        assert_eq!(p(&v, "s2"), None, "sezóna nie je diel");
        assert_eq!(p(&v, "x"), None, "diel v pamäti nie je");
        // sezóna 2 je známa, ale jej diely nie – diel 3. sezóny nemá predchádzajúci
        v.push(suhrn("s3", Sezona, "A", 3, None));
        v.push(suhrn("a31", Diel, "A", 3, Some(1)));
        v.retain(|s| !s.id.starts_with("a2"));
        assert_eq!(p(&v, "a31"), None, "predošlá sezóna nie je v pamäti");
        // bez súhrnov sezón len susedná sezóna
        v.retain(|s| s.druh == Diel);
        assert_eq!(p(&v, "a31"), None);
        v.push(suhrn("a21", Diel, "A", 2, Some(1)));
        assert_eq!(p(&v, "a31").as_deref(), Some("a21"));
        assert_eq!(smer_dielu("S3_DALSI\n"), Some(false));
        assert_eq!(smer_dielu("S3_PREDOSLY"), Some(true));
        assert_eq!(smer_dielu("S3_ZMENA x"), None);
    }
}

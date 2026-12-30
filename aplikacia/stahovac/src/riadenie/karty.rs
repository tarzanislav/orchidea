//! Čo o položke frontu vedieť: TMDB ([`crate::karty`]), doplnené z programu staníc alebo zo zoznamu filmov IPTV.

use super::Riadenie;
use super::filmy::primerany_obrazok;
use super::most::{desatinne, obj, volitelny};
use crate::karty::Karta;
use crate::pracovnik::{KlucObrazka, TitulVod, ZiadostObrazka};
use crate::rozpracovane::{Rozpracovane, Zdroj};
use lyra_stiahnutie::TitulKniznice;
use lyra_stiahnutie::kniznica::DruhTitulu;
use orchidea_media::json::Json;
use orchidea_tv::iptv::DruhVod;
use orchidea_tvprogram::Relacia;

pub(super) struct KartaPolozky {
    /// podľa čoho sa titul hľadá aj v Kinovni
    pub titul: TitulKniznice,
    pub karta: Karta,
}

impl KartaPolozky {
    /// `plagat` = obrázok existuje, vypýta sa príkazom `karty_obrazky`.
    pub(super) fn json(&self) -> Json {
        let k = &self.karta;
        let texty = |v: &[String]| Json::Pole(v.iter().map(|x| x.as_str().into()).collect());
        obj(vec![
            ("rok", k.rok.map_or(Json::Null, |r| i64::from(r).into())),
            ("zanre", texty(&k.zanre)),
            ("krajiny", texty(&k.krajiny)),
            ("minut", k.minut.map_or(Json::Null, |m| i64::from(m).into())),
            ("hodnotenie", k.hodnotenie.map_or(Json::Null, |h| desatinne(h as f32))),
            ("popis", volitelny(k.popis.as_deref())),
            ("plagat", k.plagat.is_some().into()),
        ])
    }
}

fn z_relacie(r: &Relacia) -> Karta {
    Karta {
        rok: r.rok.and_then(|r| u32::try_from(r).ok()),
        zanre: r.zanre.clone(),
        krajiny: r.krajiny.clone().unwrap_or_default(),
        minut: r.dlzka_filmu.filter(|m| *m >= 1.0).map(|m| m.round() as u32),
        hodnotenie: r.hodnotenie.filter(|h| *h > 0.0),
        popis: r.opis.clone().filter(|p| !p.trim().is_empty()),
        plagat: None,
    }
}

fn z_filmu(t: &TitulVod) -> Karta {
    let TitulVod::Film(f) = t else { return Karta::default() };
    Karta {
        rok: f.rok,
        hodnotenie: f.hodnotenie.filter(|h| *h > 0.0 && *h <= 10.0),
        plagat: f.plagat.as_deref().map(|a| primerany_obrazok(a, "w342")),
        ..Karta::default()
    }
}

impl Riadenie {
    /// Relácia položky v načítanom programe staníc.
    pub(super) fn relacia_polozky(&self, z: &Zdroj) -> Option<&Relacia> {
        let Zdroj::Archiv { stream_id, zaciatok, .. } = z else { return None };
        self.program_tv.get(&format!("x{stream_id}"))?.iter().find(|r| r.od == *zaciatok)
    }

    pub(super) fn karta_polozky(&self, p: &Rozpracovane) -> KartaPolozky {
        let mut titul = p.titul.clone().unwrap_or_default();
        let mut zaklad = Karta::default();
        match &p.zdroj {
            Zdroj::Film { id, meno, rok, .. } => {
                (titul.druh, titul.nazov, titul.rok) = (DruhTitulu::Film, meno.clone(), titul.rok.or(*rok));
                if let Some(t) = self.tituly.get(&(DruhVod::Filmy, *id)) {
                    zaklad = z_filmu(t);
                    let TitulVod::Film(f) = t else { unreachable!("pod filmami sú len filmy") };
                    titul.tmdb = f.tmdb.as_deref().and_then(|t| t.trim().parse().ok()).filter(|t| *t > 0);
                }
            }
            Zdroj::Diel { serial, sezona, cislo, .. } => {
                titul.druh = DruhTitulu::Diel { seria: *sezona, diel: *cislo };
                titul.nazov.clone_from(serial);
            }
            Zdroj::Archiv { nazov, .. } => {
                titul.nazov.clone_from(nazov);
                if titul.serial() {
                    titul.nazov = orchidea_tvprogram::rozpoznanie::rozdel_nazov(nazov).0;
                }
                zaklad = self.relacia_polozky(&p.zdroj).map(z_relacie).unwrap_or_default();
            }
        }
        let mut karta = zaklad;
        if let Some((id, tmdb)) = self.karty.karta(&titul) {
            // TMDB opisuje celý seriál, program staníc práve tento diel
            let dielu = karta.popis.clone().filter(|_| titul.serial());
            karta = tmdb.dopln(karta);
            karta.popis = dielu.or(karta.popis);
            titul.tmdb = Some(id);
        }
        KartaPolozky { titul, karta }
    }

    /// Plagáty položiek frontu ako `data:` adresy; chýbajúce si pracovník stiahne a pošle udalosť.
    pub(super) fn obrazky_kariet(&mut self, kluce: &[String]) -> Json {
        let (mut hotove, mut chybaju) = (Vec::new(), Vec::new());
        for p in self.navrh.iter().filter(|p| kluce.contains(&p.zaznam.kluc())) {
            let k = self.karta_polozky(&p.zaznam);
            let Some(adresa) = k.karta.plagat else { continue };
            let druh = if k.titul.serial() { DruhVod::Serialy } else { DruhVod::Filmy };
            // šírka 0: súbor ostane na disku, na kľúči teda nezáleží
            let kluc = KlucObrazka::Plagat(druh, k.titul.tmdb.unwrap_or(0));
            let z = ZiadostObrazka { kluc, adresa, sirka: 0 };
            match self.obrazok_z_disku(&z) {
                Ok(Some(d)) => hotove.push((p.zaznam.kluc(), Json::from(d))),
                Ok(None) => {}
                Err(()) => chybaju.push(z),
            }
        }
        self.pracovnik.pridaj_obrazky(chybaju);
        Json::Objekt(hotove)
    }
}

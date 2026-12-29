//! **Prehrať**: z odkazu stránky dielo pre prehrávač ([`crate::prehravanie`]) a zapamätanie miesta, kde človek skončil.
//!
//! Film a diel, ktorý je stiahnutý, sa hrá z disku a server sa naň nepýta. Miesto filmu a časti seriálu ide aj do
//! stavu spoločného s Večernicou a inými počítačmi; platí novšie z oboch.

use super::Riadenie;
use super::filmy::{Kluc, nazov_titulu, plan_dielu, plan_titulu, relacia_dielu};
use crate::miesta::Miesto;
use crate::prehravanie::{Chvila, Dielo, Hlas, KdeSom, Pozeranie, Zdroj, film};
use crate::rad::StavUlohy;
use crate::tituly::{Oznacenie, ako_relacia};
use lyra_iptv::xtream::{adresa_dielu, adresa_filmu};
use lyra_stiahnutie::DruhTitulu;
use orchidea_media::json::{self, Json};
use orchidea_tv::iptv::DruhVod;
use orchidea_tvprogram::Relacia;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// Od takéhoto podielu je titul pozretý.
const POZRETE: f64 = 0.9;
/// Kratšie pozretie sa nepamätá, ani neprepíše predošlé miesto.
const NAJMENEJ_MS: u64 = 60_000;
/// Počas prehrávania sa spoločný stav mení najviac tak často (dohoda o výmene cez web).
const STAV_KAZDYCH_S: i64 = 15 * 60;

/// Čo sa bude hrať, kým sa z toho stane [`Dielo`].
struct Polozka {
    nazov: String,
    podnazov: Option<String>,
    /// kľúč ako v rade sťahovaní
    kluc: String,
    titul: Option<Relacia>,
}

fn podnazov_dielu(seria: u32, cislo: Option<u32>, meno: &str) -> Option<String> {
    let cislo = cislo.map(|c| format!("{seria}. séria, {c}. diel"));
    let meno = Some(meno.trim().to_string()).filter(|m| !m.is_empty());
    let casti: Vec<String> = [cislo, meno].into_iter().flatten().collect();
    (!casti.is_empty()).then(|| casti.join(" · "))
}

impl Riadenie {
    pub(crate) fn otvor_dielo(&mut self, co: &str, hlas: &Hlas) -> Result<Dielo, String> {
        let j = json::rozober(co.as_bytes()).map_err(|_| "neplatný odkaz")?;
        let text = |k: &str| j.kluc(k).and_then(Json::text).unwrap_or_default();
        match text("druh").as_str() {
            "film" | "diel" => self.film_na_prehratie(&text("kluc"), hlas),
            "stiahnute" => {
                let id = j.kluc("id").and_then(Json::cele).ok_or("chýba číslo položky")?;
                self.stiahnute_na_prehratie(id, hlas)
            }
            _ => Err("Toto zatiaľ program prehrať nevie.".into()),
        }
    }

    fn film_na_prehratie(&mut self, kluc: &str, hlas: &Hlas) -> Result<Dielo, String> {
        let ucet = self.ucet.clone().ok_or("Najprv pridaj IPTV.")?;
        let (polozka, adresa) = match Kluc::citaj(kluc).ok_or("neznámy titul")? {
            Kluc::Titul(DruhVod::Filmy, id) => {
                let f = self.film_vod(id)?;
                let titul = self.relacia_vod(DruhVod::Filmy, id);
                let nazov = nazov_titulu(&f.meno, f.rok).0;
                let podnazov = titul.as_ref().and_then(|t| t.rok).map(|r| r.to_string());
                let p = Polozka { nazov, podnazov, kluc: plan_titulu(DruhVod::Filmy, id), titul };
                (p, adresa_filmu(&ucet.prihlasenie(), &f))
            }
            k @ Kluc::Diel(..) => {
                let Kluc::Diel(serial, _) = &k else { return Err("neznámy titul".into()) };
                let (nazov, diely) = self.diely_vod(&k)?;
                let d = diely.first().ok_or("diel v zozname už nie je")?;
                let titul = self.relacia_vod(DruhVod::Serialy, *serial).and_then(|r| relacia_dielu(&r, d));
                let p = Polozka {
                    nazov: nazov_titulu(&nazov, None).0,
                    podnazov: podnazov_dielu(d.sezona, d.cislo, &d.meno),
                    kluc: plan_dielu(d),
                    titul,
                };
                (p, adresa_dielu(&ucet.prihlasenie(), d))
            }
            _ => return Err("Vyber jeden diel seriálu.".into()),
        };
        // mohol sa stiahnuť pred chvíľou
        self.obnov_tituly();
        let zrus = Arc::new(AtomicBool::new(false));
        let zdroj = match self.tituly_stav.subor(&polozka.kluc) {
            Some(c) => Zdroj::Subor(c),
            None => Zdroj::Siet(film(adresa, self.rad.vyhrad(&ucet), zrus.clone())),
        };
        Ok(self.dielo(polozka, zdroj, zrus, hlas))
    }

    fn stiahnute_na_prehratie(&mut self, id: u64, hlas: &Hlas) -> Result<Dielo, String> {
        let ulohy = self.rad.snimka();
        let u = ulohy.iter().find(|u| u.id == id && u.stav == StavUlohy::Hotova);
        let u = u.ok_or("Táto položka ešte nie je stiahnutá.")?;
        let subor: PathBuf = u.subor();
        if !subor.is_file() {
            return Err("Súbor sa nenašiel. Bol presunutý alebo zmazaný.".into());
        }
        let titul = u.hotovy.as_ref().map(|h| h.titul.clone()).unwrap_or_default();
        let podnazov = match titul.druh {
            DruhTitulu::Diel { seria, diel } => podnazov_dielu(seria, diel, ""),
            DruhTitulu::Film | DruhTitulu::Relacia => titul.rok.map(|r| r.to_string()),
        };
        let polozka = Polozka {
            nazov: if titul.nazov.is_empty() { u.nazov.clone() } else { nazov_titulu(&titul.nazov, None).0 },
            podnazov,
            kluc: u.kluc().to_string(),
            titul: ako_relacia(&titul),
        };
        Ok(self.dielo(polozka, Zdroj::Subor(subor), Arc::default(), hlas))
    }

    fn dielo(&self, p: Polozka, zdroj: Zdroj, zrus: Arc<AtomicBool>, hlas: &Hlas) -> Dielo {
        // čísla titulov platia len v rámci jedného účtu
        let ucet = self.ucet.as_ref().map_or(0, crate::Ucet::odtlacok);
        let kluc = format!("{ucet:016x}:{}", p.kluc);
        // bez roka aj čísla TMDB sa titul nedá spoľahlivo priradiť
        let titul = p.titul.filter(|r| r.rok.is_some() || r.tmdb.is_some());
        Dielo {
            nazov: p.nazov,
            podnazov: p.podnazov,
            od_ms: self.odkial(&kluc, titul.as_ref()),
            zdroj,
            pozeranie: Pozeranie { kluc, titul, hlas: hlas.clone(), zrus },
        }
    }

    /// Kde pokračovať: novšie z presného miesta na tomto počítači a zo spoločného stavu titulu.
    fn odkial(&self, kluc: &str, titul: Option<&Relacia>) -> u64 {
        let nase = self.miesta.miesto(kluc);
        let Some(r) = titul else { return nase.map_or(0, |m| m.poloha_ms) };
        match (nase, self.tituly_stav.rozpozerane(r)) {
            (Some(m), Some(s)) if m.kedy >= s.zmenene => m.poloha_ms,
            (_, Some(s)) => (s.podiel * f64::from(s.dlzka.unwrap_or(0)) * 1000.0) as u64,
            // medzitým pozreté alebo zrušené
            (_, None) => 0,
        }
    }

    pub(crate) fn zapis_miesto(&mut self, k: &KdeSom) {
        let mut teraz = self.teraz();
        let trvanie = k.trvanie_ms.filter(|t| *t > 0);
        let podiel = trvanie.map(|t| (k.poloha_ms as f64 / t as f64).clamp(0.0, 1.0));
        if let Some(r) = &k.titul
            && let (Some(podiel), Some(trvanie)) = (podiel, trvanie)
        {
            let s = self.tituly_stav.stav(r);
            if podiel >= POZRETE {
                if !s.pozrete || s.rozpozerane.is_some() {
                    self.tituly_stav.oznac(r, Oznacenie::Pozrete, true, teraz);
                    self.obnov_tituly();
                    self.zmena = true;
                }
            } else if k.poloha_ms >= NAJMENEJ_MS {
                let nedavno = self
                    .stav_miesta
                    .as_ref()
                    .is_some_and(|(kluc, kedy)| *kluc == k.kluc && teraz - kedy < STAV_KAZDYCH_S);
                if k.chvila == Chvila::Stoji || !nedavno {
                    let dlzka_s = u32::try_from(trvanie / 1000).unwrap_or(u32::MAX);
                    self.tituly_stav.rozpozeraj(r, podiel, dlzka_s, teraz);
                    self.stav_miesta = Some((k.kluc.clone(), teraz));
                    self.obnov_tituly();
                    self.zmena = true;
                    // presné miesto nesmie byť staršie než stav, ktorý z neho vznikol
                    teraz = self.tituly_stav.rozpozerane(r).map_or(teraz, |x| x.zmenene);
                }
            }
        }
        if podiel.is_some_and(|p| p >= POZRETE) {
            self.miesta.zmen(&k.kluc, None);
        } else if k.poloha_ms >= NAJMENEJ_MS {
            self.miesta.zmen(&k.kluc, Some(Miesto { poloha_ms: k.poloha_ms, kedy: teraz }));
        }
    }
}

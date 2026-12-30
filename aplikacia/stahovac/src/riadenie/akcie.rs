//! **Akcie riadenia** (H469): návrh k stiahnutiu (Stiahnuť → návrh → rad), archív stanice → plán, akcie obrazovky
//! Sťahovanie a nastavenia (priečinok, minúty archívu, jazyky, tokeny – šifrovane, overenie služby sledovania).
//! Časť [`Riadenie`] v samostatnom súbore (rovnaké súkromné polia – podmodul).

use super::udaje::{self, Volba};
use super::{Obrazovka, Riadenie, SUBOR_NAVRHU, ZiadostOkna, pole_volby};
use crate::nastavenia::jazyky_z_textu;
use crate::pracovnik::Poziadavka;
use crate::rozpracovane::{self, Rozpracovane, Zdroj};
use crate::ucet::Ucet;
use lyra_iptv::Relacia;
use lyra_stiahnutie::{ChybaPlanu, PlanStiahnutia, VolbyArchivu, plan_archivu, plan_dielu};
use orchidea_tv::iptv::{AkciaStahovania, StavRelacieArchivu};
use orchidea_tv::zadanie::{UdalostZadania, ZadanieTextu};
use std::path::PathBuf;

impl Riadenie {
    /// Titul alebo relácia do **návrhu k stiahnutiu** (sťahovanie sa spustí až odtiaľ – Stiahnuť všetko);
    /// hlásenie o výsledku. `false` = už je v návrhu alebo v sťahovaní.
    pub(super) fn zarad(&mut self, nazov: &str, plan: PlanStiahnutia, zdroj: Zdroj) -> bool {
        let ok = self.zarad_ticho(nazov, plan, zdroj);
        if ok {
            self.hlas(format!(
                "Pridané do návrhu k stiahnutiu: {nazov} – stiahneš ho v časti Na stiahnutie (ľavé menu)."
            ));
        } else {
            self.hlas(format!("{nazov} už je v návrhu alebo v sťahovaní."));
        }
        ok
    }

    pub(super) fn zarad_ticho(&mut self, nazov: &str, plan: PlanStiahnutia, zdroj: Zdroj) -> bool {
        if self.v_navrhu_alebo_rade(&plan.kluc) {
            return false;
        }
        let zaznam = Rozpracovane::novy(zdroj, self.nastavenia.priecinok.clone());
        self.navrh.push(udaje::PolozkaNavrhu { nazov: nazov.to_string(), zaznam, stopy: None });
        self.uloz_navrh();
        true
    }

    pub(super) fn uloz_navrh(&mut self) {
        let v: Vec<Rozpracovane> = self.navrh.iter().map(|p| p.zaznam.clone()).collect();
        if let Err(e) = rozpracovane::uloz_do(&self.priecinok, SUBOR_NAVRHU, &v) {
            self.hlas(format!("Návrh sa nepodarilo uložiť ({e})."));
        }
    }

    /// Je kľúč v návrhu alebo v rade (archív – stav relácie).
    pub(super) fn v_navrhu_alebo_rade(&self, kluc: &str) -> bool {
        self.rad.obsahuje(kluc) || self.navrh.iter().any(|p| p.zaznam.kluc() == kluc)
    }

    /// Položky návrhu (indexy) do radu sťahovaní – plán z aktuálneho účtu.
    pub(super) fn stiahni_z_navrhu(&mut self, indexy: &[usize]) {
        let Some(p) = self.ucet.as_ref().map(Ucet::prihlasenie) else { return };
        let mut pridane = 0;
        let mut zostava = Vec::new();
        let (archiv, kedy) = (self.volby_archivu(), self.teraz());
        for (i, mut x) in std::mem::take(&mut self.navrh).into_iter().enumerate() {
            if !indexy.contains(&i) {
                zostava.push(x);
                continue;
            }
            // minúty navyše platia tie, ktoré sú v Nastaveniach teraz, nie pri pridaní do zoznamu
            if let Zdroj::Archiv { teraz, predstih_s, presah_s, .. } = &mut x.zaznam.zdroj {
                (*teraz, *predstih_s, *presah_s) = (kedy, archiv.predstih_s, archiv.presah_s);
            }
            match x.zaznam.plan(&p) {
                Ok(plan) => {
                    // H473: výber stôp z návrhu; H479: diely seriálov s automatickými kapitolami od 20 min
                    let diel = matches!(x.zaznam.zdroj, Zdroj::Diel { .. });
                    let volby = crate::rad::VolbyUlohy {
                        vyber: x.vyber(),
                        predvyber: x.stopy.is_none().then(|| self.predvyber(&x.zaznam.zdroj)),
                        kapitoly: None,
                        kapitoly_od_min: diel.then_some(20),
                    };
                    let kluc = x.zaznam.kluc();
                    // H476: podklad na prevod na účet na sťahovanie (stanica archívu)
                    let zaznam = self.s_podkladom(x.zaznam);
                    if self.rad.pridaj_s(&x.nazov, plan, zaznam, false, volby).is_some() {
                        pridane += 1;
                        self.odznac_kluc(&kluc);
                    }
                }
                Err(e) => self.hlas(format!("{}: nedá sa stiahnuť ({e}).", x.nazov)),
            }
        }
        self.navrh = zostava;
        self.uloz_navrh();
        self.uloz_stopy();
        if pridane > 0 {
            self.hlas(format!(
                "Do sťahovania pridaných {pridane} – priebeh v časti Sťahovanie ({}).",
                if self.rad.ma_ucty() {
                    "účty na sťahovanie, každý po jednom"
                } else {
                    "sťahujú sa po jednom"
                }
            ));
        }
    }

    pub(super) fn zdroj_dielu(serial: &str, x: &lyra_iptv::DielXtream) -> Zdroj {
        Zdroj::Diel {
            serial: serial.to_string(),
            id: x.id.clone(),
            sezona: x.sezona,
            cislo: x.cislo,
            meno: x.meno.clone(),
            pripona: x.pripona.clone(),
        }
    }

    pub(super) fn zarad_diel(&mut self, serial: &str, x: &lyra_iptv::DielXtream) {
        let Some(u) = &self.ucet else { return };
        let plan = plan_dielu(&u.prihlasenie(), serial, x);
        let nazov = udaje::nazov_dielu(serial, x.sezona, x.cislo, &x.meno);
        self.zarad(&nazov, plan, Self::zdroj_dielu(serial, x));
    }

    pub(super) fn zarad_diel_ticho(&mut self, serial: &str, x: &lyra_iptv::DielXtream) -> bool {
        let Some(u) = &self.ucet else { return false };
        let plan = plan_dielu(&u.prihlasenie(), serial, x);
        let nazov = udaje::nazov_dielu(serial, x.sezona, x.cislo, &x.meno);
        self.zarad_ticho(&nazov, plan, Self::zdroj_dielu(serial, x))
    }

    /// Voľby archívu z nastavení.
    pub(super) fn volby_archivu(&self) -> VolbyArchivu {
        VolbyArchivu {
            predstih_s: i64::from(self.nastavenia.predstih_min) * 60,
            presah_s: i64::from(self.nastavenia.presah_min) * 60,
            posun_servera_min: self
                .nastavenia
                .posun_servera_min
                .or_else(|| crate::cas_servera::nacitaj(&self.priecinok, self.ucet.as_ref()?.odtlacok()))
                .unwrap_or(self.posun_servera_min),
            pasmo_mena_min: self.pasmo_min,
        }
    }

    pub(super) fn stiahni_archiv(&mut self, i: usize, den: usize, rel: usize) {
        let Some(r) = self.archiv_relacia(den, rel) else { return };
        if self.stiahni_relaciu(i, &r)
            && let Obrazovka::Archiv(a, _) = &mut self.obrazovka
        {
            a.nastav_stav(den, rel, StavRelacieArchivu::VRade);
        }
    }

    /// H486: relácia archívu stanice `i` do návrhu k stiahnutiu (spoločné pre obrazovku TV aj okno PC);
    /// `true` = pridaná.
    pub(super) fn stiahni_relaciu(&mut self, i: usize, r: &Relacia) -> bool {
        let (Some(s), Some(u)) = (self.stanice.get(i).cloned(), self.ucet.as_ref()) else { return false };
        let teraz = self.teraz();
        let v = self.volby_archivu();
        match plan_archivu(&u.prihlasenie(), s.id, s.archiv_dni, r, teraz, &v) {
            Ok(plan) => {
                let zdroj = Zdroj::Archiv {
                    stream_id: s.id,
                    archiv_dni: s.archiv_dni,
                    zaciatok: r.zaciatok,
                    koniec: r.koniec.unwrap_or(r.zaciatok),
                    nazov: r.nazov.clone(),
                    teraz,
                    predstih_s: v.predstih_s,
                    presah_s: v.presah_s,
                    posun_servera_min: v.posun_servera_min,
                    pasmo_mena_min: v.pasmo_mena_min,
                };
                let nazov = udaje::nazov_archivu(&s.meno, r, self.pasmo_min);
                let pridana = self.zarad(&nazov, plan, zdroj);
                if pridana
                    && let Some(m) = orchidea_tvprogram::zdroje::z_relacie_epg(r, &format!("x{}", s.id))
                    && let Some(x) = self.navrh.last_mut()
                {
                    // film a diel seriálu do knižnice rovnako ako z TV programu
                    let o = orchidea_tvprogram::oznacene::OznacenaRelacia::z_relacie(&m, None);
                    x.zaznam.titul = super::tvprogram::titul_vecernice(&o);
                    self.uloz_navrh();
                }
                pridana
            }
            Err(ChybaPlanu::Bezi { do_konca_s }) => {
                self.hlas(format!(
                    "Relácia ešte beží – stiahnuť sa dá až po jej konci (o {}).",
                    crate::cas::dlzka(do_konca_s.max(0) as u64)
                ));
                false
            }
            Err(e) => {
                self.hlas(format!("Túto reláciu sa nedá stiahnuť: {e}."));
                false
            }
        }
    }

    pub(super) fn archiv_relacia(&self, den: usize, rel: usize) -> Option<Relacia> {
        let Obrazovka::Archiv(a, _) = &self.obrazovka else { return None };
        let d = a.udaje().dni.get(den)?;
        let r = d.relacie.get(rel)?;
        let program = &self.archiv.as_ref()?.1;
        program.iter().find(|x| x.zaciatok == r.od && x.nazov == r.nazov).cloned()
    }

    /// Akcia v záložke Na stiahnutie: riadok 0 = Stiahnuť všetko, riadok i ≥ 1 = položka i − 1, za položkami
    /// čakajúce relácie z TV programu (H473).
    pub(super) fn akcia_navrhu(&mut self, riadok: usize, a: AkciaStahovania) {
        let n = self.navrh.len();
        match (a, riadok.checked_sub(1)) {
            (AkciaStahovania::StiahnutVsetko, _) => {
                let vsetky: Vec<usize> = (0..n).collect();
                self.stiahni_z_navrhu(&vsetky);
            }
            (AkciaStahovania::Stopy, Some(i)) if i < n => return self.otvor_stopy(i),
            (AkciaStahovania::Stiahnut, Some(i)) if i < n => self.stiahni_z_navrhu(&[i]),
            (AkciaStahovania::Odobrat, Some(i)) if i < n => {
                let k = self.navrh.remove(i).zaznam.kluc();
                self.odznac_kluc(&k);
                self.uloz_navrh();
                self.uloz_stopy();
            }
            (AkciaStahovania::Odobrat, Some(i)) => self.odober_cakajucu(i - n),
            _ => {}
        }
        self.obnov_stahovanie();
    }

    pub(super) fn akcia_stahovania(&mut self, i: usize, a: AkciaStahovania) {
        let Some(u) = self.rad.snimka().get(i).cloned() else { return };
        match a {
            AkciaStahovania::Pozastavit => self.rad.pozastav(u.id),
            AkciaStahovania::Pokracovat => self.rad.pokracuj(u.id),
            AkciaStahovania::Zrusit => self.rad.zrus(u.id),
            AkciaStahovania::Odobrat => self.rad.odober(u.id),
            AkciaStahovania::OtvoritPriecinok => self.ziadost = Some(ZiadostOkna::UkazSubor(u.subor())),
            AkciaStahovania::Stiahnut | AkciaStahovania::StiahnutVsetko | AkciaStahovania::Stopy => {}
        }
        self.obnov_stahovanie();
    }

    /// Prepne vzhľad okna PC na ďalší a uloží ho.
    pub(super) fn dalsi_vzhlad(&mut self) {
        let x = crate::nastavenia::VZHLADY;
        self.nastavenia.vzhlad = (self.nastavenia.vzhlad + 1) % x.len();
        self.hlas(format!("Vzhľad: {}", x[self.nastavenia.vzhlad].1));
        if let Err(e) = self.nastavenia.uloz(&self.priecinok) {
            self.hlas(format!("Nastavenia sa nepodarilo uložiť ({e})."));
        }
        self.zmena = true;
    }

    /// Téma okna PC podľa nastavení.
    pub(super) fn tema_pc(&self) -> &'static orchidea_vzhlad::tema::Tema {
        let x = crate::nastavenia::VZHLADY;
        orchidea_vzhlad::tema::TEMY[x[self.nastavenia.vzhlad % x.len()].2]
    }

    pub(super) fn nastavenie(&mut self, i: usize) {
        let Some(&v) = udaje::VOLBY.get(i) else { return };
        let n = &self.nastavenia;
        let povodny = match v {
            Volba::Priecinok if self.vyber_priecinka => {
                self.ziadost = Some(ZiadostOkna::VyberPriecinok(n.priecinok.clone()));
                return;
            }
            Volba::Priecinok => n.priecinok.display().to_string(),
            Volba::Predstih => n.predstih_min.to_string(),
            Volba::Presah => n.presah_min.to_string(),
            Volba::Jazyky => n.jazyky.join(","),
            Volba::Obnovit => {
                self.pracovnik.poziadaj(Poziadavka::ObnovVsetko);
                self.pracovnik.poziadaj(Poziadavka::Stanice);
                self.vod_udaje = None;
                self.hlas("Zoznamy sa stiahnu zo servera znova.");
                return;
            }
            Volba::Ucet => return self.zmen_ucet(),
            Volba::UctyStahovania | Volba::MenoUctu => return self.otvor_ucty(),
            Volba::NaStiahnutie => n.na_stiahnutie.display().to_string(),
            Volba::InePrihlasenie => {
                self.hlas("Zoznam M3U a ďalšie spôsoby prihlásenia pribudnú čoskoro – teraz Xtream Codes.");
                return;
            }
            Volba::TvProgram => return self.otvor_volby_tv(),
            Volba::Kapitoly => {
                self.nastavenia.kapitoly = !self.nastavenia.kapitoly;
                self.uloz_nastavenia();
                self.obnov_stahovanie();
                return;
            }
            Volba::KapitolyMin => n.kapitoly_min.to_string(),
            // H480: OK prepne názvoslovie č. 2 ↔ č. 1
            Volba::Vzhlad => {
                self.dalsi_vzhlad();
                return;
            }
            Volba::Nazvoslovie => {
                self.nastavenia.nazvoslovie = match self.nastavenia.nazvoslovie {
                    lyra_stiahnutie::Nazvoslovie::Bodky => lyra_stiahnutie::Nazvoslovie::Klasicke,
                    lyra_stiahnutie::Nazvoslovie::Klasicke => lyra_stiahnutie::Nazvoslovie::Bodky,
                };
                self.uloz_nastavenia();
                self.obnov_stahovanie();
                return;
            }
            Volba::SluzbaAdresa => n.sluzba_sledovania.clone().unwrap_or_default(),
            // token sa nikdy neukazuje – pole je prázdne (prázdne potvrdenie token zmaže)
            Volba::SluzbaToken | Volba::TmdbToken => String::new(),
        };
        let z = ZadanieTextu::nove(self.st, pole_volby(v), Some(&povodny)).s_najdlhsou(260);
        self.otvor(Obrazovka::Zadanie(Box::new(z), v));
    }

    /// Priečinok vybraný v okne (výber priečinka Windows).
    pub fn vybrany_priecinok(&mut self, p: PathBuf) -> bool {
        match std::fs::create_dir_all(&p) {
            Ok(()) => {
                self.nastavenia.priecinok = p;
                self.uloz_nastavenia();
            }
            Err(e) => self.hlas(format!("Priečinok sa nedá použiť ({e}).")),
        }
        self.obnov_stahovanie();
        self.zmena = true;
        true
    }

    /// Overí token služby sledovania (jedno krátke volanie na pozadí), keď je adresa aj token.
    pub(super) fn over_sluzbu(&mut self) {
        if let (Some(adresa), Some(token)) =
            (self.nastavenia.sluzba_sledovania.clone(), self.token_sluzby.clone())
        {
            self.pracovnik.poziadaj(Poziadavka::OverSluzbu { adresa, token });
        }
    }

    pub(super) fn uloz_nastavenia(&mut self) {
        if let Err(e) = self.nastavenia.uloz(&self.priecinok) {
            self.hlas(format!("Nastavenia sa nepodarilo uložiť ({e})."));
        }
        self.rad.nastav_prebalenie(
            &self.nastavenia.jazyky,
            self.nastavenia.kapitoly,
            self.nastavenia.kapitoly_min,
        );
        self.rad.nastav_tempo(self.nastavenia.tempo);
        self.rad.nastav_kniznicu(self.nastavenia.nazvoslovie, self.token_tmdb.clone());
    }

    /// Uloží (prázdny zmaže) kľúč Histry alebo TMDB – zašifrovaný, na obrazovku sa už nevráti.
    pub(super) fn uloz_token(&mut self, v: Volba, t: &str) {
        let (meno, nazov) = if v == Volba::SluzbaToken {
            (crate::tajne::TOKEN_SLUZBY, "Kľúč Histry")
        } else {
            (crate::tajne::TOKEN_TMDB, "Kľúč TMDB")
        };
        let hodnota = (!t.is_empty()).then(|| t.to_string());
        let r = match &hodnota {
            Some(h) => (self.tajne.uloz)(&self.priecinok, meno, h),
            None => (self.tajne.zmaz)(&self.priecinok, meno),
        };
        match r {
            Ok(()) if hodnota.is_some() => {
                self.hlas(format!("{nazov} je uložený (zašifrovaný len pre teba)."))
            }
            Ok(()) => self.hlas(format!("{nazov} je zmazaný.")),
            Err(e) => {
                self.hlas(format!("{nazov} sa nepodarilo uložiť ({e}) – platí len do zatvorenia okna."))
            }
        }
        if v == Volba::SluzbaToken {
            self.token_sluzby = hodnota;
            self.sluzba_overena = None;
        } else {
            self.token_tmdb = hodnota.clone();
            self.karty.nastav_token(hodnota.clone());
            self.rad.nastav_kniznicu(self.nastavenia.nazvoslovie, hodnota);
        }
    }

    pub(super) fn uloz_volbu(&mut self, v: Volba, t: &str) {
        let t = t.trim();
        let chyba: Option<&'static str> = match v {
            Volba::Priecinok => match std::fs::create_dir_all(t) {
                Ok(()) if !t.is_empty() => {
                    self.nastavenia.priecinok = PathBuf::from(t);
                    None
                }
                _ => Some("stiahnutie.nastavenie.chyba_priecinka"),
            },
            Volba::Predstih | Volba::Presah => {
                let najviac = if v == Volba::Predstih { 120 } else { 240 };
                match t.parse::<u32>() {
                    Ok(n) if n <= najviac => {
                        if v == Volba::Predstih {
                            self.nastavenia.predstih_min = n;
                        } else {
                            self.nastavenia.presah_min = n;
                        }
                        None
                    }
                    _ => Some("stiahnutie.nastavenie.chyba_minut"),
                }
            }
            Volba::KapitolyMin => match t.parse::<u32>() {
                Ok(m) if (1..=240).contains(&m) => {
                    self.nastavenia.kapitoly_min = m;
                    None
                }
                _ => Some("stiahnutie.nastavenie.chyba_kapitol"),
            },
            Volba::SluzbaAdresa => {
                if t.is_empty() {
                    self.nastavenia.sluzba_sledovania = None;
                    None
                } else if t.starts_with("https://") || t.starts_with("http://") {
                    self.nastavenia.sluzba_sledovania = Some(t.trim_end_matches('/').to_string());
                    None
                } else {
                    Some("stiahnutie.nastavenie.chyba_adresy")
                }
            }
            Volba::NaStiahnutie => match std::fs::create_dir_all(t) {
                Ok(()) if !t.is_empty() => {
                    self.nastavenia.na_stiahnutie = PathBuf::from(t);
                    self.sledovac.nastav(&self.nastavenia.na_stiahnutie);
                    None
                }
                _ => Some("stiahnutie.nastavenie.chyba_priecinka"),
            },
            Volba::MenoUctu => match self.uloz_meno_uctu(t) {
                Some(ch) => Some(ch),
                None => return self.po_mene_uctu(),
            },
            Volba::SluzbaToken | Volba::TmdbToken => {
                self.uloz_token(v, t);
                None
            }
            _ => {
                let j = jazyky_z_textu(t);
                if j.is_empty() {
                    Some("stiahnutie.nastavenie.chyba_jazykov")
                } else {
                    self.nastavenia.jazyky = j;
                    None
                }
            }
        };
        match chyba {
            Some(kl) => {
                if let Obrazovka::Zadanie(z, _) = &mut self.obrazovka {
                    z.udalost(UdalostZadania::Chyba(kl));
                }
                self.zmena = true;
            }
            None => {
                self.uloz_nastavenia();
                self.spat_obrazovka();
                if matches!(v, Volba::SluzbaAdresa | Volba::SluzbaToken) {
                    self.over_sluzbu();
                }
                self.obnov_stahovanie();
            }
        }
    }
}

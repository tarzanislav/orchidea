//! **TV program a výber stôp v riadení** (H473): sekcia **TV program** (obrazovky `orchidea_tv::tvprogram` podľa
//! Večernice) – program zo služby Xtream po staniciach na požiadanie (pamäť 12 h na disku), trvalé označenie
//! staníc z katalógu Večernice (pamäť 7 dní), označené relácie v `vyber-relacii.json`; a **Návrh k stiahnutiu**
//! s výberom stôp (sonda stôp, všetky zaškrtnuté, odznačené sa nezapíšu).
//!
//! Označená relácia, ktorá už skončila a je v archíve stanice, je hneď položkou návrhu; budúca alebo bežiaca čaká
//! v návrhu ako riadok „stiahne sa po odvysielaní“ a po konci (zmena minúty) sa sama stane položkou. Do radu ide
//! až zo Stiahnuť / Stiahnuť všetko – vtedy sa z označených vyradí.

use super::udaje::{self, CakajucaRelacia, VyberStopy};
use super::{Obrazovka, Riadenie};
use crate::rozpracovane::Zdroj;
use crate::vynechane::Predvyber;
use lyra_stiahnutie::{SondaStop, plan_archivu};
use orchidea_tv::tvprogram::{
    ObrazovkaStop, ObrazovkaTvProgramu, ObrazovkaVolieb, PrikazStop, PrikazTvProgramu, PrikazVolieb,
    StanicaTv, StavSondy, UdajeStop, VolbyZobrazenia,
};
use orchidea_tvprogram::nastavenia::VOLBY_TV;
use orchidea_tvprogram::oznacene::{MENO_SUBORU, OznacenaRelacia};
use orchidea_tvprogram::{NastaveniaTvProgramu, Oznacene, StanicaPoskytovatela};
use std::path::Path;

/// Súbor nastavení TV programu a výberu stôp návrhu v priečinku aplikácie.
pub const SUBOR_NASTAVENI_TV: &str = "tvprogram.json";
pub const SUBOR_STOP: &str = "navrh-stopy.txt";
/// Najviac staníc v jednej požiadavke programu (pracovník ich vybaví po jednej).
const DAVKA_PROGRAMU: usize = 12;

/// Po koľkých sekundách sa okno znova spýta na program stanice, ktorý server nedal.
pub const ZNOVA_PO_CHYBE_S: i64 = 300;
/// Ako často sa zadáva dopĺňanie histórie programu na pozadí a najviac staníc naraz (šetrnosť k serveru).
const HISTORIA_KAZDYCH_S: i64 = 12 * 3600;
const HISTORIA_STANIC: usize = 200;

/// Označené relácie z disku (chybný alebo novší súbor = prázdny výber).
pub fn nacitaj_oznacene(priecinok: &Path) -> Oznacene {
    std::fs::read_to_string(priecinok.join(MENO_SUBORU))
        .ok()
        .and_then(|t| Oznacene::citaj(&t).ok())
        .map(|x| x.0)
        .unwrap_or_default()
}

pub fn nacitaj_nastavenia_tv(priecinok: &Path) -> NastaveniaTvProgramu {
    std::fs::read_to_string(priecinok.join(SUBOR_NASTAVENI_TV))
        .ok()
        .and_then(|t| NastaveniaTvProgramu::citaj(&t).ok())
        .unwrap_or_default()
}

/// Výber stôp návrhu z disku: riadok `kľúč<TAB>id:1,id:0,…` (1 = zaškrtnutá) – bez adries.
pub fn nacitaj_stopy(priecinok: &Path) -> Vec<(String, Vec<(u64, bool)>)> {
    let t = std::fs::read_to_string(priecinok.join(SUBOR_STOP)).unwrap_or_default();
    t.lines()
        .filter_map(|r| {
            let (k, v) = r.split_once('\t')?;
            let stopy = v
                .split(',')
                .filter_map(|x| {
                    let (id, o) = x.split_once(':')?;
                    Some((id.parse().ok()?, o == "1"))
                })
                .collect();
            Some((k.to_string(), stopy))
        })
        .collect()
}

/// Kľúč stanice IPTV (`x<stream_id>`) → stream_id.
fn stream_id(kluc: &str) -> Option<u64> {
    kluc.strip_prefix('x')?.parse().ok()
}

impl Riadenie {
    /// Dva razy denne: história programu staníc s archívom, ktoré vlastník má v obľúbených alebo ich už otvoril, sa
    /// doplní na pozadí – aby v nej neboli diery, ani keď si ich pár dní nepozrie. Ostatných staníc sa netýka.
    pub(super) fn dopln_historiu(&mut self, teraz: i64) {
        if self.stanice.is_empty() || (teraz - self.historia_zadana).abs() < HISTORIA_KAZDYCH_S {
            return;
        }
        self.historia_zadana = teraz;
        let h = crate::historia_programu::HistoriaProgramu::vedla_pamate(&self.priecinok.join("pamat"));
        let v: Vec<u64> = self
            .stanice
            .iter()
            .filter(|s| s.archiv_dni > 0 && (self.oblubene.stanice.contains(&s.id) || h.ma(&s.meno)))
            .map(|s| s.id)
            .take(HISTORIA_STANIC)
            .collect();
        if !v.is_empty() {
            self.pracovnik.nastav_historiu(v);
        }
    }

    /// Stanice TV programu zo zoznamu služby (poradie služby).
    pub(super) fn stanice_tv(&self) -> Vec<StanicaTv> {
        self.stanice
            .iter()
            .map(|s| StanicaTv { kluc: format!("x{}", s.id), meno: s.meno.clone(), archiv_dni: s.archiv_dni })
            .collect()
    }

    fn volby_tv(&self) -> VolbyZobrazenia {
        let minuta = (self.teraz() + i64::from(self.pasmo_min) * 60).rem_euclid(86_400) / 60;
        VolbyZobrazenia::z_nastaveni(&self.nastavenia_tv, minuta)
    }

    /// Otvorí sekciu TV program (z ľavého menu Živej TV).
    pub(super) fn otvor_tv_program(&mut self) {
        let mut o = ObrazovkaTvProgramu::nova(
            self.st,
            self.stanice_tv(),
            self.teraz(),
            self.pasmo_min * 60,
            self.volby_tv(),
            self.nastavenia_tv.zobrazenie,
            self.oznacene.clone(),
        );
        for (k, v) in &self.program_tv {
            o.pridaj_program(k, v.clone());
        }
        self.otvor(Obrazovka::TvProgram(Box::new(o)));
        if !self.katalog_vyziadany {
            self.katalog_vyziadany = true;
            self.pracovnik.poziadaj(crate::pracovnik::Poziadavka::KatalogStanic);
        }
        self.ziadaj_program_tv();
    }

    pub(super) fn tv_mut(&mut self) -> Option<&mut ObrazovkaTvProgramu> {
        std::iter::once(&mut self.obrazovka).chain(self.spat.iter_mut()).find_map(|o| match o {
            Obrazovka::TvProgram(t) => Some(&mut **t),
            _ => None,
        })
    }

    /// Program pre stanice, ktoré TV program ukazuje a ešte ho nemajú (šetrne – po staniciach, s pamäťou).
    pub(super) fn ziadaj_program_tv(&mut self) {
        let Obrazovka::TvProgram(t) = &mut self.obrazovka else { return };
        let v: Vec<(String, u64)> =
            t.potrebne_stanice().into_iter().filter_map(|k| stream_id(&k).map(|id| (k, id))).collect();
        for d in v.chunks(DAVKA_PROGRAMU) {
            self.pracovnik.poziadaj(crate::pracovnik::Poziadavka::ProgramTv(d.to_vec()));
        }
    }

    /// Program stanice prišiel (relácie EPG → model TV programu).
    pub(super) fn program_tv_prisiel(&mut self, kluc: String, v: Vec<lyra_iptv::Relacia>) {
        let rel: Vec<orchidea_tvprogram::Relacia> =
            v.iter().filter_map(|r| orchidea_tvprogram::zdroje::z_relacie_epg(r, &kluc)).collect();
        if let Some(t) = self.tv_mut() {
            t.pridaj_program(&kluc, rel.clone());
        }
        let doplneny = self.program_stanice(&kluc, rel.clone());
        self.program_sluzby.insert(kluc.clone(), rel);
        self.program_tv.insert(kluc, doplneny);
        self.zmena = true;
    }

    /// Program stanice doplnený z Večernice.
    fn program_stanice(
        &self,
        kluc: &str,
        v: Vec<orchidea_tvprogram::Relacia>,
    ) -> Vec<orchidea_tvprogram::Relacia> {
        let Some(o) = self.program_vecernice.obsah() else { return v };
        let Some(s) = stream_id(kluc).and_then(|id| self.stanice.iter().find(|s| s.id == id)) else {
            return v;
        };
        let trvale = self.trvale.iter().find(|(k, _)| k == kluc).map(|x| x.1.as_str());
        o.dopln(kluc, trvale, &s.meno, v)
    }

    /// Večernica dala nový program alebo prišiel katalóg staníc: doplniť všetko, čo už máme.
    pub(super) fn dopln_program_tv(&mut self) {
        if self.program_vecernice.obsah().is_none() {
            return;
        }
        if !self.katalog_vyziadany {
            self.katalog_vyziadany = true;
            self.pracovnik.poziadaj(crate::pracovnik::Poziadavka::KatalogStanic);
        }
        let v: Vec<_> = self
            .program_sluzby
            .iter()
            .map(|(k, v)| (k.clone(), self.program_stanice(k, v.clone())))
            .collect();
        self.program_tv.extend(v);
        self.zmena = true;
    }

    /// Katalóg trvalých označení prišiel: stanice služby dostanú trvalé označenie (len jednoznačné); označené
    /// relácie sa podľa neho presunú na nový kľúč stanice (zmena zoznamu poskytovateľa) a doplnia si ho.
    pub(super) fn katalog_stanic_prisiel(&mut self, k: Option<orchidea_tvprogram::KatalogStanic>) {
        self.katalog_prisiel = true;
        let Some(k) = k else { return };
        self.trvale = self
            .stanice
            .iter()
            .filter_map(|s| {
                let id = k.najdi(&StanicaPoskytovatela { nazov: &s.meno, tvg_id: None, dvb: None }, None)?;
                Some((format!("x{}", s.id), id.id))
            })
            .collect();
        let presunute = self.oznacene.presun_stanice(&self.trvale);
        let trvale = self.trvale.clone();
        self.oznacene.dopln_id_stanic(|st| trvale.iter().find(|(k, _)| k == st).map(|x| x.1.clone()));
        if presunute > 0 {
            self.hlas(format!(
                "Označené relácie: {presunute} presunutých na nové číslo stanice podľa trvalého označenia."
            ));
        }
        self.katalog_stanic = Some(k);
        self.uloz_oznacene();
        if self.zhliadnutie.presun_stanice(&self.trvale) > 0
            && let Err(e) = self.uloz_zhliadnutie()
        {
            self.hlas(e);
        }
        self.dopln_program_tv();
    }

    pub(super) fn uloz_oznacene(&mut self) {
        let _ = std::fs::create_dir_all(&self.priecinok);
        if let Err(e) = std::fs::write(self.priecinok.join(MENO_SUBORU), self.oznacene.zapis()) {
            self.hlas(format!("Označené relácie sa nepodarilo uložiť ({e})."));
        }
        let o = self.oznacene.clone();
        if let Some(t) = self.tv_mut() {
            t.nastav_oznacene(o);
        }
    }

    /// Príkaz obrazovky TV programu.
    pub(super) fn prikaz_tv(&mut self, p: PrikazTvProgramu) {
        match p {
            PrikazTvProgramu::Oznacene => {
                let Some(o) = self.tv_mut().map(|t| t.oznacene().clone()) else { return };
                let pred = std::mem::replace(&mut self.oznacene, o);
                self.po_zmene_oznacenych(&pred);
            }
            PrikazTvProgramu::Navrh => self.otvor_stahovanie(orchidea_tv::iptv::ZalozkaStahovania::Navrh),
            PrikazTvProgramu::Zavriet => self.spat_obrazovka(),
        }
    }

    /// Označené relácie sa zmenili (TV program na TV aj v okne PC – H486): odznačené preč z návrhu, skončené do
    /// návrhu, uloženie.
    pub(super) fn po_zmene_oznacenych(&mut self, pred: &Oznacene) {
        // odznačené: preč aj z návrhu (len položky, ktoré vznikli z označenia)
        for r in pred.relacie() {
            if !self.oznacene.je_oznacena(&r.stanica, r.od)
                && let Some(id) = stream_id(&r.stanica)
            {
                let kluc = format!("archiv:{id}:{}", r.od);
                if self.z_tv_programu.remove(&kluc) {
                    self.navrh.retain(|x| x.zaznam.kluc() != kluc);
                    self.uloz_navrh();
                }
            }
        }
        let trvale = self.trvale.clone();
        self.oznacene.dopln_id_stanic(|st| trvale.iter().find(|(k, _)| k == st).map(|x| x.1.clone()));
        self.synchronizuj_navrh();
        self.uloz_oznacene();
    }

    /// Označené relácie, ktoré už skončili a sú v archíve, sa stanú položkami návrhu (archív stanice).
    pub(super) fn synchronizuj_navrh(&mut self) {
        let Some(p) = self.ucet.as_ref().map(crate::ucet::Ucet::prihlasenie) else { return };
        let teraz = self.teraz();
        let v = self.volby_archivu();
        let mut zmena = false;
        let mut mimo = Vec::new();
        for o in self.oznacene.relacie().to_vec() {
            let (Some(id), true) = (stream_id(&o.stanica), o.do_ <= teraz) else { continue };
            let kluc = format!("archiv:{id}:{}", o.od);
            if self.v_navrhu_alebo_rade(&kluc) {
                continue;
            }
            let Some(s) = self.stanice.iter().find(|s| s.id == id).cloned() else { continue };
            let r = crate::katalog::relacia(o.od, Some(o.do_), &o.nazov, true);
            match plan_archivu(&p, id, s.archiv_dni, &r, teraz, &v) {
                Ok(plan) => {
                    let zdroj = Zdroj::Archiv {
                        stream_id: id,
                        archiv_dni: s.archiv_dni,
                        zaciatok: o.od,
                        koniec: o.do_,
                        nazov: o.nazov.clone(),
                        teraz,
                        predstih_s: v.predstih_s,
                        presah_s: v.presah_s,
                        posun_servera_min: v.posun_servera_min,
                        pasmo_mena_min: v.pasmo_mena_min,
                    };
                    let nazov = udaje::nazov_archivu(&s.meno, &r, self.pasmo_min);
                    if self.zarad_ticho(&nazov, plan, zdroj) {
                        // H480: film alebo diel seriálu podľa Večernice (pôvodný názov, rok, TMDB) do knižnice
                        if let Some(x) = self.navrh.last_mut() {
                            x.zaznam.titul = titul_vecernice(&o);
                        }
                        self.uloz_navrh();
                        self.z_tv_programu.insert(kluc);
                        zmena = true;
                    }
                }
                Err(e) => mimo.push(format!("{}: {e}", o.nazov)),
            }
        }
        if let Some(m) = mimo.first() {
            self.hlas(format!("Označenú reláciu sa nedá stiahnuť – {m}."));
        }
        if zmena {
            self.obnov_stahovanie();
        }
    }

    /// Označené relácie, ktoré ešte čakajú na odvysielanie, s kľúčom budúcej položky frontu.
    pub(super) fn cakaju_na_odvysielanie(&self) -> impl Iterator<Item = (String, &OznacenaRelacia)> {
        let teraz = self.teraz();
        self.oznacene.relacie().iter().filter_map(move |o| {
            // stanica z Večernice, ktorá v zozname nie je, čakať nemôže (dôvod je medzi nedostupnými)
            let kluc = format!("archiv:{}:{}", stream_id(&o.stanica)?, o.od);
            (o.do_ > teraz && !self.v_navrhu_alebo_rade(&kluc)).then_some((kluc, o))
        })
    }

    /// Riadky návrhu za položkami – (stanica, začiatok).
    pub(super) fn cakajuce(&self) -> (Vec<CakajucaRelacia>, Vec<(String, i64)>) {
        let mut v = Vec::new();
        let mut k = Vec::new();
        for (_, o) in self.cakaju_na_odvysielanie() {
            let stanica = o.nazov_stanice.clone().unwrap_or_default();
            let r = crate::katalog::relacia(o.od, Some(o.do_), &o.nazov, false);
            v.push(CakajucaRelacia {
                nazov: udaje::nazov_archivu(&stanica, &r, self.pasmo_min),
                kedy: format!("koniec {}", crate::cas::hodiny(o.do_, self.pasmo_min)),
            });
            k.push((o.stanica.clone(), o.od));
        }
        (v, k)
    }

    /// Odoberie čakajúcu reláciu (riadok návrhu) – zruší jej označenie.
    pub(super) fn odober_cakajucu(&mut self, i: usize) {
        if let Some((s, od)) = self.cakajuce().1.get(i).cloned() {
            self.oznacene.odznac(&s, od);
            self.uloz_oznacene();
        }
    }

    /// Položka návrhu ide do radu alebo preč – zruší sa jej označenie v TV programe.
    pub(super) fn odznac_kluc(&mut self, kluc: &str) {
        let mut c = kluc.split(':');
        if let (Some("archiv"), Some(id), Some(od)) =
            (c.next(), c.next(), c.next().and_then(|x| x.parse().ok()))
        {
            if self.oznacene.odznac(&format!("x{id}"), od) {
                self.uloz_oznacene();
            }
            self.z_tv_programu.remove(kluc);
        }
    }

    // ------------------------------------------------------------------------------------ výber stôp

    pub(super) fn udaje_stop(&self, i: usize) -> Option<UdajeStop> {
        let p = self.navrh.get(i)?;
        let kluc = p.zaznam.kluc();
        let kapitoly = match (&p.zaznam.zdroj, self.nastavenia.kapitoly) {
            (Zdroj::Diel { .. }, _) => "diel seriálu – bez automatických kapitol".to_string(),
            (_, true) => format!("kapitoly každých {} min", self.nastavenia.kapitoly_min),
            (_, false) => "bez automatických kapitol".to_string(),
        };
        let riadok = format!("do {} · {kapitoly}", p.zaznam.priecinok.display());
        let (stav, stopy) = match (self.sondy.get(&kluc), self.chyby_sond.get(&kluc)) {
            (Some(s), _) => {
                let mut v = crate::sonda::riadky_stop(s);
                if let Some(vyber) = &p.stopy {
                    for r in &mut v {
                        if let Some(x) = vyber.iter().find(|x| x.id == r.id) {
                            r.oznacena = x.oznacena && r.zapisatelna;
                        }
                    }
                }
                (StavSondy::Hotovo, v)
            }
            (None, Some(e)) => (StavSondy::Chyba(e.clone()), Vec::new()),
            _ if !self.rad.ma_ucty() && self.rad.pracuje() => (
                StavSondy::Odlozena(
                    "Práve sa sťahuje – stopy zistím, až sťahovanie skončí (jedno spojenie na účet). Stiahnuť môžeš \
                     aj teraz – stiahnu sa všetky stopy."
                        .into(),
                ),
                Vec::new(),
            ),
            _ => (StavSondy::Caka, Vec::new()),
        };
        Some(UdajeStop { nazov: p.nazov.clone(), riadok, stav, stopy })
    }

    /// OK na položke návrhu: výber stôp (sonda, ak ešte nebola a nič sa nesťahuje).
    pub(super) fn otvor_stopy(&mut self, i: usize) {
        let Some(u) = self.spusti_sondu(i) else { return };
        let kluc = self.navrh[i].zaznam.kluc();
        let u = self.udaje_stop(i).unwrap_or(u);
        self.otvor(Obrazovka::Stopy(Box::new(ObrazovkaStop::nova(self.st, u)), kluc));
    }

    /// Okno počítača: položkám frontu „Na stiahnutie“ sa stopy zistia samy – po jednej a len keď sa nič nesťahuje
    /// (jedno spojenie na účet). Neúspešná sa sama neopakuje.
    pub(super) fn dopln_sondy(&mut self) {
        if self.pc.is_none() || self.sonda_zadana.is_some() || self.ucet.is_none() {
            return;
        }
        let bez_stop = |r: &Riadenie, i: usize| {
            let k = r.navrh[i].zaznam.kluc();
            !r.sondy.contains_key(&k) && !r.chyby_sond.contains_key(&k)
        };
        let Some(i) = (0..self.navrh.len()).find(|&i| bez_stop(self, i)) else { return };
        if self.udaje_stop(i).is_some_and(|u| u.stav == StavSondy::Caka) {
            self.sonda_zadana = Some(self.navrh[i].zaznam.kluc());
            self.spusti_sondu(i);
            self.zmena = true;
        }
    }

    /// H486: sonda stôp položky návrhu `i`, ak ešte nebola (spoločné pre TV aj okno PC); vráti údaje pred sondou.
    pub(super) fn spusti_sondu(&mut self, i: usize) -> Option<UdajeStop> {
        let u = self.udaje_stop(i)?;
        let kluc = self.navrh[i].zaznam.kluc();
        if u.stav == StavSondy::Caka {
            match self.ucet.as_ref().map(|x| self.navrh[i].zaznam.plan(&x.prihlasenie())) {
                // H476: s účtami na sťahovanie sondu robí rad (voľný účet, prevod položky)
                Some(Ok(plan)) if self.rad.ma_ucty() => {
                    let z = self.s_podkladom(self.navrh[i].zaznam.clone());
                    self.rad.sonda(kluc.clone(), z, plan)
                }
                Some(Ok(plan)) => {
                    self.pracovnik.poziadaj(crate::pracovnik::Poziadavka::Sonda(kluc.clone(), Box::new(plan)))
                }
                Some(Err(e)) => {
                    self.chyby_sond.insert(kluc.clone(), e.to_string());
                }
                None => {}
            }
        }
        Some(u)
    }

    /// Výsledok sondy: výber stôp položky (všetky zapísateľné zaškrtnuté, predošlý výber ostane).
    pub(super) fn sonda_prisla(&mut self, kluc: String, r: Result<SondaStop, String>) {
        self.sonda_zadana.take_if(|k| *k == kluc);
        match r {
            Ok(s) => {
                let i = self.navrh.iter().position(|p| p.zaznam.kluc() == kluc);
                if let Some(i) = i {
                    let predvolba = self.predvyber(&self.navrh[i].zaznam.zdroj).oznacene(&s);
                    let p = &mut self.navrh[i];
                    let stare = p.stopy.take().unwrap_or_default();
                    p.stopy = Some(
                        s.stopy
                            .iter()
                            .map(|x| VyberStopy {
                                id: x.id,
                                popis: x.meno.clone(),
                                jazyk: x.jazyk.clone(),
                                // nezapísateľná stopa (teletext …) sa vynechá sama – vo výbere neodznačená
                                oznacena: !x.zapisatelna
                                    || stare
                                        .iter()
                                        .find(|o| o.id == x.id)
                                        .map_or_else(|| predvolba.contains(&x.id), |o| o.oznacena),
                            })
                            .collect(),
                    );
                }
                self.sondy.insert(kluc.clone(), s);
                self.uloz_stopy();
            }
            Err(e) => {
                self.chyby_sond.insert(kluc.clone(), e);
            }
        }
        let i = self.navrh.iter().position(|p| p.zaznam.kluc() == kluc);
        if let (Obrazovka::Stopy(o, k), Some(i)) = (&self.obrazovka, i)
            && *k == kluc
        {
            let _ = o;
            if let Some(u) = self.udaje_stop(i)
                && let Obrazovka::Stopy(o, _) = &mut self.obrazovka
            {
                o.vymen_udaje(u);
            }
        }
        self.zmena = true;
    }

    /// Stanica archívu: kľúč (`x42`) a trvalé označenie; film a seriál stanicu nemajú.
    fn stanica_zdroja(&self, z: &Zdroj) -> Option<(String, Option<String>)> {
        let Zdroj::Archiv { stream_id, .. } = z else { return None };
        let k = format!("x{stream_id}");
        let trvale = self.trvale.iter().find(|(x, _)| *x == k).map(|x| x.1.clone());
        Some((k, trvale))
    }

    /// Čo sa pri položke označí samo: Nastavenia a stopy, ktoré sa na jej stanici vynechávajú vždy.
    pub(super) fn predvyber(&self, z: &Zdroj) -> Predvyber {
        let n = &self.nastavenia;
        let st = self.stanica_zdroja(z);
        Predvyber {
            jazyky: n.jazyky.clone(),
            len_moje_zvuk: n.len_moje_zvuk,
            len_moje_titulky: n.len_moje_titulky,
            zvukovy_opis: n.zvukovy_opis,
            vynechane: st.map(|(k, t)| self.vynechane.stanice(&k, t.as_deref())).unwrap_or_default(),
        }
    }

    /// Stopu `id` položky na jej stanici vynechávať vždy (alebo ju opäť označovať). Platí hneď aj pre ostatné relácie
    /// tej stanice vo fronte, ich iné stopy sa nemenia.
    pub(super) fn vynechaj_vzdy(&mut self, kluc: &str, id: u64, ano: bool) -> Result<(), String> {
        let chyba = || "stopa vo fronte už nie je".to_string();
        let p = self.navrh.iter().find(|p| p.zaznam.kluc() == kluc).ok_or_else(chyba)?;
        let (stanica, trvale) = self.stanica_zdroja(&p.zaznam.zdroj).ok_or("Film stanicu nemá.")?;
        let s = self.sondy.get(kluc).ok_or_else(chyba)?;
        let znak = crate::vynechane::znak(s, id).ok_or_else(chyba)?;
        let meno = s.stopy.iter().find(|x| x.id == id).map(|x| x.meno.clone()).unwrap_or_default();
        let x = crate::vynechane::Vynechana {
            nazov_stanice: self
                .stanice
                .iter()
                .find(|s| stanica == format!("x{}", s.id))
                .map(|s| s.meno.clone())
                .unwrap_or_default(),
            stanica,
            trvale,
            znak,
            meno,
        };
        self.zmen_vynechanu(x, ano)
    }

    pub(super) fn zmen_vynechanu(&mut self, x: crate::vynechane::Vynechana, ano: bool) -> Result<(), String> {
        let pamat = self.priecinok.join("pamat");
        let (st, trvale, znak) = (x.stanica.clone(), x.trvale.clone(), x.znak.clone());
        let r = if ano {
            self.vynechane.pridaj(&pamat, x)
        } else {
            self.vynechane.odober(&pamat, &st, trvale.as_deref(), &znak)
        };
        for i in 0..self.navrh.len() {
            let Some((k, t)) = self.stanica_zdroja(&self.navrh[i].zaznam.zdroj) else { continue };
            if k != st && (t.is_none() || t != trvale) {
                continue;
            }
            let p = &mut self.navrh[i];
            let Some(s) = self.sondy.get(&p.zaznam.kluc()) else { continue };
            for y in p.stopy.iter_mut().flatten() {
                if crate::vynechane::znak(s, y.id).as_ref() == Some(&znak) {
                    y.oznacena = !ano;
                }
            }
        }
        self.uloz_stopy();
        self.zmena = true;
        r.map_err(|e| format!("Nastavenie sa nepodarilo uložiť ({e})."))
    }

    /// Prečo stopa nie je označená sama a či sa to dá nastaviť natrvalo: „vzdy“ = vynecháva sa na tejto stanici,
    /// „opis“ = zvukový opis podľa Nastavení, „da“ = dá sa nastaviť, inak nič.
    pub(super) fn vynechavanie(&self, kluc: &str, id: u64) -> Option<&'static str> {
        let p = self.navrh.iter().find(|p| p.zaznam.kluc() == kluc)?;
        let s = self.sondy.get(kluc)?;
        let x = s.stopy.iter().find(|x| x.id == id && x.zapisatelna)?;
        let znak = crate::vynechane::znak(s, id)?;
        let pravidla = self.predvyber(&p.zaznam.zdroj);
        if pravidla.vynechane.contains(&znak) {
            Some("vzdy")
        } else if x.pre_nevidiacich && !pravidla.zvukovy_opis {
            Some("opis")
        } else {
            self.stanica_zdroja(&p.zaznam.zdroj).map(|_| "da")
        }
    }

    /// Zmenilo sa, čo sa má predvybrať – prejaví sa aj na položkách, ktoré už vo fronte sú.
    pub(super) fn predvyber_stop(&mut self) {
        for i in 0..self.navrh.len() {
            let pravidla = self.predvyber(&self.navrh[i].zaznam.zdroj);
            let p = &mut self.navrh[i];
            if let (Some(s), Some(v)) = (self.sondy.get(&p.zaznam.kluc()), p.stopy.as_mut()) {
                let predvolba = pravidla.oznacene(s);
                for x in v {
                    x.oznacena = predvolba.contains(&x.id)
                        || s.stopy.iter().find(|y| y.id == x.id).is_some_and(|y| !y.zapisatelna);
                }
            }
        }
        self.uloz_stopy();
        self.zmena = true;
    }

    pub(super) fn uloz_stopy(&mut self) {
        let mut t =
            String::from("# ORCHIDEA: výber stôp návrhu k stiahnutiu (kľúč, stopa:1 zaškrtnutá / 0 nie)\n");
        for p in &self.navrh {
            if let Some(v) = &p.stopy {
                let s: Vec<String> = v.iter().map(|x| format!("{}:{}", x.id, u8::from(x.oznacena))).collect();
                t.push_str(&format!("{}\t{}\n", p.zaznam.kluc(), s.join(",")));
            }
        }
        let _ = std::fs::write(self.priecinok.join(SUBOR_STOP), t);
    }

    /// Príkaz obrazovky výberu stôp (položka `kluc`).
    pub(super) fn prikaz_stop(&mut self, p: PrikazStop, kluc: &str) {
        let i = self.navrh.iter().position(|x| x.zaznam.kluc() == kluc);
        match p {
            PrikazStop::Prepni(id, ano) => {
                if let Some(s) = i
                    .and_then(|i| self.navrh[i].stopy.as_mut())
                    .and_then(|v| v.iter_mut().find(|x| x.id == id))
                {
                    s.oznacena = ano;
                }
                self.uloz_stopy();
            }
            PrikazStop::Stiahnut => {
                self.spat_obrazovka();
                if let Some(i) = i {
                    self.stiahni_z_navrhu(&[i]);
                }
                self.obnov_stahovanie();
            }
            PrikazStop::StiahnutVsetko => {
                self.spat_obrazovka();
                let vsetky: Vec<usize> = (0..self.navrh.len()).collect();
                self.stiahni_z_navrhu(&vsetky);
                self.obnov_stahovanie();
            }
            PrikazStop::Odobrat => {
                self.spat_obrazovka();
                if let Some(i) = i {
                    let k = self.navrh.remove(i).zaznam.kluc();
                    self.odznac_kluc(&k);
                    self.uloz_navrh();
                    self.uloz_stopy();
                }
                self.obnov_stahovanie();
            }
            PrikazStop::Zavriet => {
                self.spat_obrazovka();
                self.obnov_stahovanie();
            }
        }
    }

    // ------------------------------------------------------------------------------------ nastavenia TV programu

    fn riadky_volieb_tv(&self) -> Vec<(String, String)> {
        VOLBY_TV.iter().map(|(id, n)| (n.to_string(), self.nastavenia_tv.hodnota(id))).collect()
    }

    pub(super) fn otvor_volby_tv(&mut self) {
        let o = ObrazovkaVolieb::nova(self.st, "Nastavenia TV programu", self.riadky_volieb_tv());
        self.otvor(Obrazovka::VolbyTv(Box::new(o)));
    }

    pub(super) fn prikaz_volieb_tv(&mut self, p: PrikazVolieb) {
        match p {
            PrikazVolieb::Zmen(i) => {
                if let Some((id, _)) = VOLBY_TV.get(i) {
                    self.nastavenia_tv.prepni(id);
                    let _ =
                        std::fs::write(self.priecinok.join(SUBOR_NASTAVENI_TV), self.nastavenia_tv.zapis());
                    let r = self.riadky_volieb_tv();
                    if let Obrazovka::VolbyTv(o) = &mut self.obrazovka {
                        o.vymen_riadky(r);
                    }
                    let v = self.volby_tv();
                    if let Some(t) = self.tv_mut() {
                        t.nastav_volby(v);
                    }
                }
            }
            PrikazVolieb::Zavriet => self.spat_obrazovka(),
        }
    }
}

/// **H480:** titul knižnice z označenej relácie Večernice: diel seriálu (séria a časť), film, inak relácia;
/// pôvodný názov, rok a TMDB ID (`movie/603`, `tv/1396` – len keď sedí s druhom).
pub fn titul_vecernice(
    o: &orchidea_tvprogram::oznacene::OznacenaRelacia,
) -> Option<lyra_stiahnutie::TitulKniznice> {
    use lyra_stiahnutie::kniznica::DruhTitulu;
    use orchidea_tvprogram::model::Druh;
    let diel = o.epizoda.as_ref().filter(|e| e.cast.is_some() || e.seria.is_some());
    // celovečerná rozprávka alebo dokument je v knižnici aj v TMDB film
    let celovecerny = o.do_ - o.od >= 70 * 60;
    let druh = match (diel, o.druh) {
        (Some(e), _) => DruhTitulu::Diel { seria: e.seria.unwrap_or(1), diel: e.cast },
        (None, Some(Druh::Film)) => DruhTitulu::Film,
        (None, Some(Druh::Deti | Druh::Dokument)) if celovecerny => DruhTitulu::Film,
        _ => DruhTitulu::Relacia,
    };
    let predpona = if matches!(druh, DruhTitulu::Diel { .. }) { "tv/" } else { "movie/" };
    let tmdb = o.tmdb.as_deref().and_then(|t| t.trim().strip_prefix(predpona)).and_then(|t| t.parse().ok());
    Some(lyra_stiahnutie::TitulKniznice {
        druh,
        seria_odhad: diel.is_some_and(|e| e.seria.is_none()),
        rok: o.rok.and_then(|r| u32::try_from(r).ok()).filter(|r| (1870..=2200).contains(r)),
        tmdb: tmdb.filter(|_| druh != DruhTitulu::Relacia),
        povodny: o.povodny.clone().filter(|p| !p.trim().is_empty()),
        ..lyra_stiahnutie::TitulKniznice::default()
    })
}

#[cfg(test)]
mod skusky {
    use super::*;
    use lyra_stiahnutie::kniznica::DruhTitulu;
    use orchidea_tvprogram::model::Druh;
    use orchidea_tvprogram::oznacene::{Epizoda, OznacenaRelacia};

    fn relacia() -> OznacenaRelacia {
        OznacenaRelacia {
            stanica: "x42".into(),
            id_stanice: None,
            nazov_stanice: None,
            od: 1_798_329_600,
            do_: 1_798_333_200,
            nazov: "Lipka a Javor".into(),
            epizoda: Some(Epizoda { seria: Some(2), cast: Some(5), nazov: None }),
            povodny: Some("Linden and Maple".into()),
            rok: Some(2019),
            druh: Some(Druh::Serial),
            tmdb: Some("tv/77".into()),
            imdb: None,
            epg: None,
        }
    }

    #[test]
    fn titul_z_vecernice() {
        let t = titul_vecernice(&relacia()).unwrap();
        assert_eq!(t.druh, DruhTitulu::Diel { seria: 2, diel: Some(5) });
        assert_eq!((t.rok, t.tmdb, t.povodny.as_deref()), (Some(2019), Some(77), Some("Linden and Maple")));
        assert!(!t.seria_odhad);
        let bez_serie = Epizoda { seria: None, cast: Some(5), nazov: None };
        let t = titul_vecernice(&OznacenaRelacia { epizoda: Some(bez_serie), ..relacia() }).unwrap();
        assert_eq!((t.druh, t.seria_odhad), (DruhTitulu::Diel { seria: 1, diel: Some(5) }, true));
        let film = OznacenaRelacia { epizoda: None, druh: Some(Druh::Film), ..relacia() };
        let t = titul_vecernice(&film).unwrap();
        assert_eq!((t.druh, t.tmdb), (DruhTitulu::Film, None), "TMDB tv/… nesedí s filmom");
        let rel = OznacenaRelacia { epizoda: None, druh: Some(Druh::Zabava), ..relacia() };
        assert_eq!(titul_vecernice(&rel).unwrap().druh, DruhTitulu::Relacia);
    }
}

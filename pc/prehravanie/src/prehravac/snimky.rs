// SPDX-License-Identifier: Apache-2.0
//! **Kedy ktorú snímku ukázať.** O výbere rozhoduje jadro pri každej obnove obrazovky; tu je všetko okolo toho:
//! prísun paketov dekodéru, dobiehanie po zaváhaní počítača a spánok, kým nie je čo ukázať.

use super::zdrzania::{Dovod, Usek};
use super::{Beh, MS, NAJVIAC_CHYB, Slucka};
use crate::vystup::{Dekoder, Platno, Ukazane};
use orchidea_media::prehravanie::{PrijatieSnimky, VyberSnimky};
use orchidea_media::r5::Obnova;

/// Dlhší odstup dvoch snímok nie je ich trvanie, ale medzera v obraze.
const NAJDLHSIA_SNIMKA_NS: i64 = 100 * MS;
/// Obraz mešká za zvukom o toľko a nedobehol ho ani za [`DOBIEHA_NS`]: dekodér nestíha. Na [`UBRAT_NS`] sa prestanú
/// dekódovať snímky, na ktoré sa nič neodkazuje – obraz je menej plynulý, ale drží sa zvuku.
const MESKA_NS: i64 = 150 * MS;
const DOBIEHA_NS: i64 = 500 * MS;
const UBRAT_NS: i64 = 30_000 * MS;
/// Ani to nestačí: obraz ostane stáť a dekódovanie pokračuje od najbližšej kľúčovej snímky, ktorá sa ešte stihne.
const MESKA_VELMI_NS: i64 = 1_000 * MS;
/// Najviac toľko paketov sa zahodí v jednom kroku, aby zvuk nečakal na čítanie súboru.
const ZAHODIT_NARAZ: u32 = 200;
/// Trvanie obnovy, keď sa prvá snímka ukazuje mimo rytmu obrazovky.
pub(super) const OBNOVA_NS: i64 = 16_666_667;
/// Po zaváhaní do tejto dĺžky obraz dobehne zvuk rýchlejšími snímkami; po dlhšom už preskočí.
const DOBEHNUT_NS: i64 = 300 * MS;
/// Najdlhší spánok medzi dvoma snímkami.
const NAJDLHSI_SPANOK_NS: i64 = 200 * MS;
/// Staršie snímky, ktoré z dekodéra nevyšli, patria pred nespojitosť v súbore.
const STRATENA_NS: i64 = 2_000 * MS;

impl<D: Dekoder> Beh<D> {
    /// Rozhodne o snímke pre obnovu `o`. Obnovy, ktoré vlákno prespalo, preberie po jednej a na prvej snímke skončí:
    /// po zaváhaní počítača tak obraz zvuk dobehne rýchlejšími snímkami a žiadnu nevynechá.
    fn vyber(&mut self, o: Obnova, oneskorenie_ns: i64) -> VyberSnimky {
        self.perioda_ns = o.perioda_ns.max(1);
        let polovica = self.perioda_ns / 2;
        let mut c = match self.obnovene_ns {
            Some(x) if (0..=DOBEHNUT_NS).contains(&(o.monotonny_ns - x)) => x + self.perioda_ns,
            _ => o.monotonny_ns,
        };
        self.pred_vyberom_ns = self.obnovene_ns;
        loop {
            let skutocna = o.monotonny_ns - c < polovica;
            let teraz = if skutocna { o } else { Obnova { monotonny_ns: c, ..o } };
            let v = self.p.obnova(teraz);
            if v.zobraz.is_some() {
                self.obnovene_ns = Some(teraz.monotonny_ns);
                return v;
            }
            if skutocna {
                // snímka, ktorá už mala byť vidno, sa ešte dekóduje: počká sa na ňu, nepreskočí sa
                if !self.dekoduje_sa_meskajuca(o, oneskorenie_ns) {
                    self.obnovene_ns = Some(o.monotonny_ns);
                }
                return v;
            }
            self.pred_vyberom_ns = Some(c);
            c += self.perioda_ns;
        }
    }

    fn dekoduje_sa_meskajuca(&self, o: Obnova, oneskorenie_ns: i64) -> bool {
        let Some((ukazana, cas)) = self.ukazana_ns.zip(self.p.stav(o.monotonny_ns).cas_ns) else {
            return false;
        };
        let ma_byt_vidno = cas.saturating_add(oneskorenie_ns + o.perioda_ns / 2);
        // po rade skrytých snímok nemusí byť na ceste žiadna viditeľná, a predsa ich dekodér ešte len dobieha
        let poslane = || !self.koniec_videa && self.poslane_ns.is_some_and(|p| p <= ma_byt_vidno);
        self.p.cakajucich_snimok() == 0
            && (self.casy.values().any(|&c| c > ukazana && c <= ma_byt_vidno) || poslane())
    }

    /// Prvá obnova obrazovky, pri ktorej môže byť čo ukázať. Dovtedy sa netreba budiť.
    pub(super) fn dalsia_obnova(&self, t: i64, oneskorenie_ns: i64) -> i64 {
        let pripravena = self.snimky.keys().filter_map(|id| self.casy.get(id)).min();
        let Some((&pripravena, cas)) = pripravena.zip(self.p.stav(t).cas_ns) else { return i64::MIN };
        let dalsia = self.druhe_pole_ns.map_or(pripravena, |d| d.min(pripravena));
        // snímka patrí obnove, ktorá je od jej času najviac pol obnovy; štvrtina je rezerva
        let kedy = t + (dalsia - oneskorenie_ns - cas) - self.perioda_ns * 3 / 4;
        kedy.min(t + NAJDLHSI_SPANOK_NS)
    }

    /// Koľko snímok pred `pts` z dekodéra nevyšlo.
    fn stratene(&mut self, pts: i64) -> u32 {
        let stratena = |c: i64| (pts - STRATENA_NS..pts).contains(&c);
        let n = self.casy.values().filter(|c| stratena(**c)).count();
        self.casy.retain(|_, c| *c >= pts);
        n as u32
    }
}

impl<D: Dekoder, P: Platno<D::Snimka>> Slucka<D, P> {
    pub(super) fn krok_videa(&mut self, t: i64, obnova: Option<Obnova>) -> Result<(), String> {
        // pozastavený film má na dekódovanie času dosť a krok má ukázať každú snímku
        let ubrat = t < self.ubrat_do && !self.pauza;
        self.nakrm_dekoder(t, ubrat)?;
        let Some(b) = &mut self.beh else { return Ok(()) };
        let Some(d) = &mut b.dekoder else { return Ok(()) };
        while let Some((id, s)) = d.vezmi() {
            if b.p.snimka(id) == PrijatieSnimky::Caka {
                b.snimky.insert(id, s);
            } else {
                b.casy.remove(&id);
            }
        }
        for id in d.skryte() {
            b.casy.remove(&id);
        }
        // bez zásoby snímok by slučka dávala dekodéru prácu len v rytme obrazovky a pomalšie by dobiehal
        let dosli = b.caka_prvu || !b.koniec_videa && b.p.cakajucich_snimok() == 0;
        if std::mem::replace(&mut b.ponahla, dosli) != dosli {
            d.ponahla(dosli);
        }
        // prvá snímka po začiatku alebo posune sa ukáže hneď, aj keď je pozastavené
        let hned = b.caka_prvu && b.p.cakajucich_snimok() > 0;
        if self.pauza && !hned {
            return if b.caka_prvu { Ok(()) } else { self.krokuj(t) };
        }
        let o = match obnova {
            Some(o) => o,
            // ukáže sa asi o jeden a pol obnovy ako každá iná; hodiny bez zvuku začínajú práve týmto časom
            None if hned => Obnova { monotonny_ns: t + OBNOVA_NS * 3 / 2, perioda_ns: OBNOVA_NS },
            None => return Ok(()),
        };
        if self.za_usekom(&o) {
            return Ok(());
        }
        let Some(b) = &mut self.beh else { return Ok(()) };
        if self.pauza {
            b.p.pokracuj(t);
        }
        let v = b.vyber(o, self.volby.oneskorenie_obrazu_ns);
        if self.pauza {
            b.p.pauza(t);
        }
        self.zapis_vynechane(&v, t);
        match v.zobraz {
            Some(id) => self.ukaz_snimku(&v, id, o, t),
            None => self.ukaz_druhe_pole(o),
        }
    }

    fn nakrm_dekoder(&mut self, t: i64, ubrat: bool) -> Result<(), String> {
        let Some(b) = &mut self.beh else { return Ok(()) };
        let Some(d) = &mut b.dekoder else { return Ok(()) };
        let mut zahodenych = 0;
        while !b.koniec_videa && d.volno() {
            match self.zdrzania.meraj(Usek::Subor, || b.p.dalsi_paket_videa()) {
                Ok(Some(mut p)) => {
                    b.chyb = 0;
                    if b.po_kluc {
                        let cas =
                            b.p.stav(t).cas_ns.map_or(i64::MIN, |c| c + self.volby.oneskorenie_obrazu_ns);
                        if !p.klucovy || p.pts_ns.is_some_and(|pts| pts < cas) {
                            zahodenych += 1;
                            if zahodenych >= ZAHODIT_NARAZ {
                                break;
                            }
                            continue;
                        }
                        b.po_kluc = false;
                        // predlohy pred kľúčovou snímkou sa stratili
                        p.prerusenie = true;
                    }
                    let len_prechod = b.p.prah_posunu().zip(p.pts_ns).is_some_and(|(prah, pts)| pts < prah);
                    if let Some(pts) = p.pts_ns {
                        b.casy.insert(p.id, pts);
                        b.poslane_ns = b.poslane_ns.max(Some(pts));
                    }
                    b.riedke |= ubrat;
                    d.posli(p, len_prechod || ubrat);
                }
                Ok(None) => {
                    if b.p.stav(t).koniec_videa {
                        d.koniec();
                        b.koniec_videa = true;
                    }
                    break;
                }
                Err(e) => {
                    b.chyb += 1;
                    if b.chyb >= NAJVIAC_CHYB {
                        return Err(e.to_string());
                    }
                }
            }
        }
        if zahodenych > 0 {
            let poloha = self.poloha_ns(t);
            self.vynechaj(zahodenych, Some(Dovod::Dekoder), t, poloha);
        }
        Ok(())
    }

    fn vynechaj(&mut self, n: u32, dovod: Option<Dovod>, t: i64, poloha_ns: i64) {
        let skokov = self.beh.as_ref().map_or(0, |b| b.p.stav(t).skokov_hodin);
        self.pocty.vynechanych += u64::from(n);
        self.zdrzania.vynechane(n, dovod, (t, skokov), poloha_ns);
    }

    /// Snímky, ktoré jadro preskočilo, a snímky, ktoré z dekodéra vôbec nevyšli.
    fn zapis_vynechane(&mut self, v: &VyberSnimky, t: i64) {
        let Some(b) = &mut self.beh else { return };
        let mut poloha = None;
        for id in &v.vynechane {
            b.snimky.remove(id);
            poloha = poloha.or(b.casy.remove(id));
        }
        let pts = v.zobraz.and_then(|id| b.casy.get(&id).copied());
        // pred prvou snímkou po posune sa dekódujú aj také, ktoré nikto nemal vidieť
        let stratenych = pts.map_or(0, |p| b.stratene(p)) * u32::from(!b.caka_prvu);
        let zaciatok = b.p.info().zaciatok_ns.unwrap_or(0);
        if let Some(p) = poloha.or(pts) {
            let preskocil = (t < self.dobieha_do).then_some(Dovod::PosunZvuku);
            for (n, dovod) in [(v.vynechane.len() as u32, preskocil), (stratenych, Some(Dovod::Dekoder))] {
                if n > 0 {
                    self.vynechaj(n, dovod, t, p - zaciatok);
                }
            }
        }
    }

    /// Medzi dvoma snímkami je pri prekladanom obraze na rade druhé pole.
    fn ukaz_druhe_pole(&mut self, o: Obnova) -> Result<(), String> {
        let Some(b) = &mut self.beh else { return Ok(()) };
        let c = b.p.stav(o.monotonny_ns).cas_ns.map(|c| c + self.volby.oneskorenie_obrazu_ns);
        let nastal = b.druhe_pole_ns.zip(c).is_some_and(|(d, c)| c + o.perioda_ns / 2 >= d);
        if nastal && !self.pauza && self.zdrzania.meraj(Usek::Kreslenie, || self.platno.ukaz_druhe_pole())? {
            b.druhe_pole_ns = None;
        }
        Ok(())
    }

    pub(super) fn ukaz_snimku(&mut self, v: &VyberSnimky, id: u64, o: Obnova, t: i64) -> Result<(), String> {
        let Some(b) = &mut self.beh else { return Ok(()) };
        let cas_diela = b.casy.get(&id).map(|t| t - b.p.info().zaciatok_ns.unwrap_or(0));
        if let Some((x, t)) = b.titulky.as_mut().zip(cas_diela)
            && let Some(z) = x.zmena_obrazu(t - self.posun_titulkov_ns)
        {
            self.platno.obrazove_titulky(z);
        }
        let ukazane = match b.snimky.get(&id) {
            Some(s) => self.zdrzania.meraj(Usek::Kreslenie, || self.platno.ukaz(s))?,
            None => Ukazane::Cela,
        };
        if ukazane == Ukazane::Nie {
            self.pocty.neprijatych += 1;
            self.zdrzania.odmietnuta();
            b.p.vyber_neprijaty(v);
            b.obnovene_ns = b.pred_vyberom_ns;
            return Ok(());
        }
        // obraz si snímku skopíroval, dekodér môže miesto použiť znova
        b.snimky.remove(&id);
        self.pocty.zobrazenych += 1;
        b.caka_prvu = false;
        let pts = b.casy.remove(&id);
        let stav = b.p.stav(o.monotonny_ns);
        self.zdrzania.ukazana(t, stav.skokov_hodin);
        let meska = stav.cas_ns.zip(pts).map_or(0, |(c, p)| c - p + self.volby.oneskorenie_obrazu_ns);
        if meska <= MESKA_NS || t < self.dobieha_do {
            b.meska_od = None;
        } else if t - *b.meska_od.get_or_insert(t) >= DOBIEHA_NS {
            b.po_kluc |= t < self.ubrat_do && meska > MESKA_VELMI_NS;
            self.ubrat_do = t + UBRAT_NS;
        }
        if let Some((a, z)) = b.ukazana_ns.zip(pts)
            && (1..=NAJDLHSIA_SNIMKA_NS).contains(&(z - a))
            && v.vynechane.is_empty()
        {
            b.trvanie_snimky = Some(z - a);
        }
        (b.ukazana_ns, b.ukazana_o) = (pts, Some(t));
        b.druhe_pole_ns = match (ukazane, pts, b.trvanie_snimky) {
            (Ukazane::PrvePole, Some(p), Some(t)) => Some(p + t / 2),
            _ => None,
        };
        Ok(())
    }
}

// SPDX-License-Identifier: Apache-2.0
//! **Skladby bez medzery.** Kúsok pred koncom si slučka vypýta, čo má hrať potom, otvorí to a po poslednej vzorke hrajúcej
//! skladby píše do toho istého výstupu hneď prvú vzorku ďalšej. Úprava zvuku ([`lyra_ladenie::hudba`]) sa pritom odovzdá
//! aj s tým, čo ešte drží.
//!
//! - **Stav sa prepne, až keď ďalšia skladba naozaj zaznie** ([`super::Stav::dielo`]), nie keď sa začne dekódovať; tá je
//!   v zásobníku asi pol sekundy vopred.
//! - **Rad sa môže zmeniť.** Každá pripravená skladba vie, či ešte platí ([`Nasledujuca::plati`]). Overuje sa pred každým
//!   krokom; keď už neplatí, zahodí sa, aj keby jej začiatok bol v zásobníku, a koniec hrajúcej sa doplní znova.
//! - **Iná frekvencia alebo počet reproduktorov** potrebuje nový výstup. Otvorí a naplní sa vopred a pustí sa, keď starý
//!   dohráva; medzera je potom len čas, za ktorý sa výstup rozbehne.
//! - Živé rádio ani dielo s obrazom takto nenadväzujú.

use super::{Beh, MS, PoruchaZvuku, Povod, Slucka, Usek, Zdroj, bez_zvuku, za};
use crate::vystup::{Dekoder, Platno, Prud};
use lyra_ladenie::hudba::{OvladanieHudby, UpravaHudby, ZvukHudby};
use orchidea_media::prehravanie::Prehravanie;
use orchidea_media::r5::{FormatVzoriekHdmi, MeranieZvuku, NastavenieHdmi, SchopnostiHdmi};
use orchidea_media::stopa::DruhStopy;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// Tak dlho pred koncom sa ďalšia skladba pripraví. Stačí aj na roztočenie disku, ktorý medzitým zaspal.
const PRIPRAVIT_NS: i64 = 15_000 * MS;
/// Keď ani takto tesne pred koncom ďalšia nie je, dohrá sa aj to, čo drží úprava zvuku.
const NAJNESKOR_NS: i64 = 100 * MS;
/// Nový výstup sa pustí o toľko skôr, než starý dohrá; asi tak dlho sa rozbieha.
const ROZBEH_VYSTUPU_NS: i64 = 10 * MS;

/// Platí ešte to, čo sa pripravilo?
pub type Plati = Arc<dyn Fn() -> bool + Send + Sync>;

/// Skladba, ktorá má hrať po tejto.
#[derive(Clone)]
pub struct Nasledujuca {
    /// pod týmto číslom sa ohlási v [`super::Stav::dielo`]
    pub cislo: u64,
    /// otvára sa z vlákna prehrávača, preto má byť súbor už v pamäti systému
    pub zdroj: Arc<Mutex<Zdroj>>,
    pub plati: Plati,
    /// hrá spolu so susednou skladbou toho istého albumu
    pub album: bool,
}

impl fmt::Debug for Nasledujuca {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Nasledujuca({})", self.cislo)
    }
}

impl PartialEq for Nasledujuca {
    fn eq(&self, o: &Self) -> bool {
        self.cislo == o.cislo
    }
}

/// Dielo je hudba: má vlastnú úpravu zvuku a po ňom môže hneď nadviazať ďalšie.
#[derive(Debug, Clone, Default)]
pub struct Hudba {
    pub ovladanie: Arc<OvladanieHudby>,
    pub zvuk: ZvukHudby,
    pub cislo: u64,
    pub album: bool,
    /// slučka si má pred koncom vypýtať ďalšie
    pub nadvazuje: bool,
}

#[derive(Default)]
enum Dalsia<D: Dekoder> {
    /// netreba alebo ešte nie je čas
    #[default]
    Nic,
    /// slučka ju chce a čaká na program
    Caka,
    /// nie je alebo sa otvoriť nedá; po konci rozhodne program
    Nebude,
    Pripravena(Nasledujuca, Box<Beh<D>>),
    /// už sa píše za koniec hrajúcej skladby
    Nadvazuje(Nasledujuca, Box<Beh<D>>),
    /// potrebuje iný výstup; ten je naplnený a druhý údaj hovorí, či už aj hrá
    VoVlastnom(Nasledujuca, Box<Beh<D>>, bool),
}

impl<D: Dekoder> Dalsia<D> {
    fn skladba(&self) -> Option<&Nasledujuca> {
        match self {
            Self::Pripravena(n, _) | Self::Nadvazuje(n, _) | Self::VoVlastnom(n, ..) => Some(n),
            _ => None,
        }
    }
}

pub(super) struct Nadvazanie<D: Dekoder> {
    pub hudba: Option<Hudba>,
    dalsia: Dalsia<D>,
    /// koľkú skladbu si slučka pýta; program odpovedá na každé nové číslo
    pub ziadost: u32,
    /// čo prijme výstup, do ktorého sa hrá
    pub schopnosti: SchopnostiHdmi,
}

impl<D: Dekoder> Default for Nadvazanie<D> {
    fn default() -> Self {
        Self { hudba: None, dalsia: Dalsia::Nic, ziadost: 0, schopnosti: bez_zvuku() }
    }
}

/// Meranie výstupu prepočítané na dielo, pred ktorým je v prúde `pred` rámcov.
pub(super) fn vlastne(m: MeranieZvuku, pred: u64) -> MeranieZvuku {
    MeranieZvuku { odovzdanych_ramcov: m.odovzdanych_ramcov.saturating_sub(pred), ..m }
}

fn zaznelo(m: &MeranieZvuku) -> u64 {
    m.odovzdanych_ramcov.saturating_sub(m.oneskorenie_ramcov)
}

fn v_ns(ramcov: u64, frekvencia: u32) -> i64 {
    (i128::from(ramcov) * 1_000_000_000 / i128::from(frekvencia.max(1))) as i64
}

/// Dá sa hrať tým istým prúdom? Stav kanála je len pre HDMI.
fn rovnaky_vystup(a: &NastavenieHdmi, b: &NastavenieHdmi) -> bool {
    let c = |n: &NastavenieHdmi| (n.format, n.frekvencia, n.kanalov, n.pridelenie_cta, n.priechod);
    c(a) == c(b)
}

fn nastavenie<D: Dekoder>(b: &Beh<D>) -> Option<&NastavenieHdmi> {
    b.p.info().zvuk.as_ref().map(|z| &z.nastavenie)
}

/// Frekvencia a reproduktory zvuku v súbore; úprava zvuku ich potrebuje rovnaké.
fn rovnaky_zvuk<D: Dekoder>(a: &Beh<D>, b: &Beh<D>) -> bool {
    let c = |b: &Beh<D>| {
        let z = b.p.stopy().get(b.p.info().zvuk.as_ref()?.stopa)?.zvuk?;
        Some((z.frekvencia, z.rozlozenie))
    };
    c(a) == c(b)
}

impl<D: Dekoder, P: Platno<D::Snimka>> Slucka<D, P> {
    /// Volať pred [`Slucka::zacni`]: dielo je hudba.
    pub fn nastav_hudbu(&mut self, h: Hudba) {
        h.ovladanie.nastav(h.zvuk);
        self.nadvazanie.hudba = Some(h);
    }

    /// Vyrovnanie a ladenie počas hrania; platí pre zvuk, ktorý sa ešte len dekóduje.
    pub fn nastav_zvuk_hudby(&mut self, z: ZvukHudby) {
        if let Some(h) = &mut self.nadvazanie.hudba {
            h.zvuk = z;
            h.ovladanie.nastav(z);
        }
    }

    /// Hudba ide do výstupu v 32 bitoch, aby skladby s rôznou hĺbkou mohli nadväzovať a úprava zvuku nič nestratila.
    pub(super) fn schopnosti_pre_hudbu(&self, mut s: SchopnostiHdmi) -> SchopnostiHdmi {
        if self.nadvazanie.hudba.is_some() && s.formaty.contains(&FormatVzoriekHdmi::S32Le) {
            s.formaty = vec![FormatVzoriekHdmi::S32Le];
        }
        s
    }

    /// Úprava zvuku pre dielo, ktoré sa práve otvorilo.
    pub(super) fn uprava_hudby(&self, p: &mut Prehravanie) -> bool {
        let Some(h) = &self.nadvazanie.hudba else { return false };
        h.ovladanie.zosilni(self.hlasitost.zosilnit_db);
        if !p.ma_upravu_zvuku() {
            h.ovladanie.zacina(h.cislo, h.album);
            p.nastav_upravu_zvuku(Some(Box::new(UpravaHudby::nova(h.ovladanie.clone()))));
        }
        true
    }

    /// Odpoveď programu na [`super::Stav::ziadost_dalsej`]; `None` = po tejto skladbe už nič nehrá.
    pub fn dalsia(&mut self, n: Option<Nasledujuca>) {
        if !matches!(self.nadvazanie.dalsia, Dalsia::Caka) {
            return;
        }
        self.nadvazanie.dalsia = match n {
            None => Dalsia::Nebude,
            // rad sa medzitým zmenil, treba sa spýtať znova
            Some(n) if !(n.plati)() => Dalsia::Nic,
            Some(n) => match self.otvor_dalsiu(&n) {
                Some(b) => Dalsia::Pripravena(n, Box::new(b)),
                None => Dalsia::Nebude,
            },
        };
    }

    /// Rad skladieb sa zmenil. Čo je pripravené a platí ďalej, ostane.
    pub fn dalsia_znova(&mut self, t: i64) {
        if matches!(self.nadvazanie.dalsia, Dalsia::Nebude) {
            self.nadvazanie.dalsia = Dalsia::Nic;
        }
        self.over_dalsiu(t);
    }

    /// Po tejto skladbe sa má skončiť (časovač), aj keď je ďalšia pripravená.
    pub fn bez_dalsej(&mut self, t: i64) {
        self.odvolaj(t);
        self.nadvazanie.dalsia = Dalsia::Nebude;
    }

    fn otvor_dalsiu(&self, n: &Nasledujuca) -> Option<Beh<D>> {
        let k = (n.zdroj.lock().unwrap_or_else(PoisonError::into_inner))(None).ok()?;
        if k.stopy().iter().any(|s| s.druh == DruhStopy::Video) {
            return None;
        }
        let volby = orchidea_media::prehravanie::VolbyPrehravania { stopa_zvuku: None, ..self.volby.clone() };
        let p = Prehravanie::otvor(k, &self.nadvazanie.schopnosti, &volby).ok()?;
        p.info().zvuk.is_some().then(|| Beh::nove(p, None, None))
    }

    /// Pred každým krokom: platí ešte pripravená skladba, a nie je čas vypýtať si ju?
    pub(super) fn over_dalsiu(&mut self, t: i64) {
        if self.nadvazanie.dalsia.skladba().is_some_and(|n| !(n.plati)()) {
            self.odvolaj(t);
        }
        if !matches!(self.nadvazanie.dalsia, Dalsia::Nic)
            || self.pauza
            || self.povod != Povod::Subor
            || !self.nadvazanie.hudba.as_ref().is_some_and(|h| h.nadvazuje)
        {
            return;
        }
        let Some(b) = self.beh.as_ref().filter(|b| b.dekoder.is_none() && b.znie) else { return };
        let zostava = b.p.info().trvanie_ns.map_or(0, |d| d - self.poloha_ns(t));
        if zostava <= PRIPRAVIT_NS || b.p.stav(t).koniec_zvuku {
            self.nadvazanie.dalsia = Dalsia::Caka;
            self.nadvazanie.ziadost += 1;
        }
    }

    /// Pripravená skladba sa hrať nemá. Ak je už za koncom tejto v zásobníku, zásobník sa naplní znova odtiaľ, kde sa
    /// práve hrá.
    fn odvolaj(&mut self, t: i64) {
        let v_zasobniku = matches!(self.nadvazanie.dalsia, Dalsia::Nadvazuje(..));
        let poloha = self.poloha_ns(t);
        self.zabudni_dalsiu();
        if v_zasobniku {
            self.posun_na(poloha, t);
        }
    }

    /// Zahodí pripravenú skladbu; úpravu zvuku vráti hrajúcej.
    pub(super) fn zabudni_dalsiu(&mut self) {
        let stara = std::mem::take(&mut self.nadvazanie.dalsia);
        let (Some(b), Some(h)) = (&mut self.beh, &self.nadvazanie.hudba) else { return };
        let uprava = match stara {
            Dalsia::Nadvazuje(_, mut n) => n.p.vezmi_upravu_zvuku(),
            // koniec hrajúcej skladby je už celý vonku, v úprave je len začiatok zahodenej
            Dalsia::VoVlastnom(..) => Some(Box::new(UpravaHudby::nova(h.ovladanie.clone())) as _),
            _ => return,
        };
        h.ovladanie.zacina(h.cislo, h.album);
        b.p.nastav_upravu_zvuku(uprava);
    }

    /// Hrajúca skladba už nemá čo dať do zásobníka: na rade je ďalšia. Vráti, či je zásobník plný.
    pub(super) fn za_koncom(&mut self, prud: &mut dyn Prud) -> Result<bool, PoruchaZvuku> {
        let Some(b) = &mut self.beh else { return Ok(false) };
        if b.dekoder.is_some() || self.zastav_na.is_some() {
            return Ok(false);
        }
        if let Dalsia::Nadvazuje(_, n) = &mut self.nadvazanie.dalsia {
            return match n.dopln(prud, &mut self.zdrzania) {
                // súbor sa nedá čítať hneď od začiatku: táto skladba dohrá a ďalej rozhodne program
                Err(PoruchaZvuku::Subor(_)) if n.zapisanych == 0 => {
                    self.zabudni_dalsiu();
                    self.nadvazanie.dalsia = Dalsia::Nebude;
                    Ok(false)
                }
                // neskoršia chyba sa ohlási, až keď bude na rade
                Err(PoruchaZvuku::Subor(_)) => Ok(false),
                v => v,
            };
        }
        let ten_isty = match &self.nadvazanie.dalsia {
            Dalsia::Pripravena(_, n) => nastavenie(b)
                .zip(nastavenie(n))
                .is_some_and(|(a, n)| rovnaky_vystup(a, n))
                .then(|| !b.vyprazdnene && rovnaky_zvuk(b, n)),
            Dalsia::Nic | Dalsia::Caka if self.nadvazanie.hudba.as_ref().is_some_and(|h| h.nadvazuje) => {
                // ešte môže prísť
                let zostava = v_ns(prud.meranie()?.oneskorenie_ramcov, b.frekvencia);
                if zostava > NAJNESKOR_NS {
                    return Ok(false);
                }
                None
            }
            _ => None,
        };
        // čo drží úprava zvuku, zaznie: spolu s ďalšou skladbou, alebo tu na konci
        if ten_isty != Some(true) && !std::mem::replace(&mut b.vyprazdnene, true) {
            let zvysok = b.p.zvysok_upravy().map_err(|e| PoruchaZvuku::Subor(e.to_string()))?;
            b.blok = zvysok.map(|z| (z, 0));
        }
        if b.blok.is_some() && b.dopln(prud, &mut self.zdrzania)? {
            return Ok(true);
        }
        match (std::mem::take(&mut self.nadvazanie.dalsia), ten_isty) {
            (Dalsia::Pripravena(n, d), Some(suvisle)) => {
                let d = self.nadviaz(&n, d, suvisle);
                self.nadvazanie.dalsia = Dalsia::Nadvazuje(n, d);
                self.za_koncom(prud)
            }
            (Dalsia::Pripravena(n, d), None) => {
                self.nadvazanie.dalsia = self.vo_vlastnom(n, d);
                Ok(false)
            }
            (ina, _) => {
                self.nadvazanie.dalsia = ina;
                Ok(false)
            }
        }
    }

    /// Odovzdá úpravu zvuku ďalšej skladbe. `suvisle` = pokračuje v tom istom zvuku aj s tým, čo ešte drží.
    fn nadviaz(&mut self, n: &Nasledujuca, mut d: Box<Beh<D>>, suvisle: bool) -> Box<Beh<D>> {
        let (Some(b), Some(h)) = (&mut self.beh, &self.nadvazanie.hudba) else { return d };
        let uprava = b.p.vezmi_upravu_zvuku();
        let uprava = uprava.unwrap_or_else(|| Box::new(UpravaHudby::nova(h.ovladanie.clone())));
        d.zapis_od = b.zapis_od + b.zapisanych;
        d.pred_ramcov = d.zapis_od;
        if suvisle {
            // prvá vzorka ďalšej zaznie, až keď úprava vydá zvyšok tejto
            let drzi = uprava.oneskorenie_ramcov();
            d.pred_ramcov += drzi as u64;
            (d.preskocit, d.preskocene) = (Some(0), drzi);
        }
        h.ovladanie.zacina(n.cislo, n.album);
        d.p.nastav_upravu_zvuku(Some(uprava));
        d
    }

    /// Nový výstup pre skladbu, ktorá sa do terajšieho nehodí; naplní sa hneď.
    fn vo_vlastnom(&mut self, n: Nasledujuca, d: Box<Beh<D>>) -> Dalsia<D> {
        let mut d = self.nadviaz(&n, d, false);
        (d.zapis_od, d.pred_ramcov) = (0, 0);
        let otvor = |s: &mut Self, d: &mut Beh<D>| -> Option<Box<dyn Prud>> {
            let mut p = s.zvukovka.otvor(nastavenie(d)?).ok()?;
            p.hlasitost(s.hlasitost.zisk).ok()?;
            d.dopln(&mut *p, &mut s.zdrzania).ok()?;
            Some(p)
        };
        match otvor(self, &mut d) {
            Some(p) => {
                d.prud = Some(p);
                Dalsia::VoVlastnom(n, d, false)
            }
            None => {
                // po konci ju skúsi program bežnou cestou
                if let Some(b) = &mut self.beh {
                    b.p.nastav_upravu_zvuku(d.p.vezmi_upravu_zvuku());
                }
                Dalsia::Nebude
            }
        }
    }

    /// Pauza presne vo chvíli, keď už beží aj výstup ďalšej skladby.
    pub(super) fn pauza_dalsej(&mut self, ano: bool) {
        if let Dalsia::VoVlastnom(_, n, true) = &mut self.nadvazanie.dalsia
            && let Some(p) = &mut n.prud
        {
            let _ = p.pauza(ano);
        }
    }

    /// Hlasitosť platí aj pre výstup, ktorý ešte len čaká.
    pub(super) fn hlasitost_dalsej(&mut self, zisk: f32) {
        if let Dalsia::VoVlastnom(_, n, _) = &mut self.nadvazanie.dalsia
            && let Some(p) = &mut n.prud
        {
            let _ = p.hlasitost(zisk);
        }
    }

    /// Podľa merania výstupu: znie už ďalšia skladba? Ak áno, od tejto chvíle je hrajúcou ona.
    pub(super) fn prejdi_na_dalsiu(&mut self, m: &MeranieZvuku, t: i64) -> Result<bool, PoruchaZvuku> {
        let zaznela = match &mut self.nadvazanie.dalsia {
            Dalsia::Nadvazuje(_, n) => zaznelo(m) > n.pred_ramcov,
            Dalsia::VoVlastnom(_, n, hra) => {
                let frekvencia = self.beh.as_ref().map_or(0, |b| b.frekvencia);
                let konci = self.beh.as_ref().is_some_and(|b| b.blok.is_none());
                let zostava = v_ns(m.oneskorenie_ramcov, frekvencia);
                if konci
                    && zostava <= ROZBEH_VYSTUPU_NS
                    && !std::mem::replace(hra, true)
                    && let Some(p) = &mut n.prud
                {
                    p.rozbehni()?;
                }
                konci && m.oneskorenie_ramcov == 0
            }
            _ => false,
        };
        if !zaznela {
            return Ok(false);
        }
        let (n, mut d, ten_isty) = match std::mem::take(&mut self.nadvazanie.dalsia) {
            Dalsia::Nadvazuje(n, d) => (n, d, true),
            Dalsia::VoVlastnom(n, d, _) => (n, d, false),
            _ => return Ok(false),
        };
        d.znie = true;
        if let Some(b) = self.beh.as_ref().filter(|_| ten_isty) {
            (d.dopln_o, d.prerusil_sa) = (b.dopln_o, b.prerusil_sa);
            d.p.meranie_zvuku(vlastne(*m, d.pred_ramcov));
        }
        self.beh = Some(*d);
        let zdroj = n.zdroj;
        self.zdroj = Box::new(move |i| (zdroj.lock().unwrap_or_else(PoisonError::into_inner))(i));
        (self.volby.stopa_zvuku, self.titulky) = (None, None);
        if let Some(h) = &mut self.nadvazanie.hudba {
            (h.cislo, h.album) = (n.cislo, n.album);
        }
        self.zdrzania.rozbeh(t);
        Ok(true)
    }

    /// Ako dlho sa dá spať, keď je celá hrajúca skladba už v zásobníku.
    pub(super) fn cakanie_na_konci(&self, b: &Beh<D>, m: &MeranieZvuku, t: i64) -> Duration {
        let zostava = v_ns(m.oneskorenie_ramcov, b.frekvencia);
        match &self.nadvazanie.dalsia {
            Dalsia::Nadvazuje(_, n) => {
                let do_hranice = (n.pred_ramcov + 1).saturating_sub(zaznelo(m));
                za((v_ns(do_hranice, b.frekvencia) + MS).min((b.dopln_o - t).max(5 * MS)))
            }
            Dalsia::VoVlastnom(_, _, false) => za((zostava - ROZBEH_VYSTUPU_NS).max(MS)),
            Dalsia::VoVlastnom(..) => za(zostava + MS),
            _ if !b.vyprazdnene && b.dekoder.is_none() && self.nadvazanie.hudba.is_some() => {
                za((zostava - NAJNESKOR_NS).max(5 * MS))
            }
            _ => za(zostava + 5 * MS),
        }
    }
}

impl<D: Dekoder> Beh<D> {
    /// Zapíše do prúdu čo najviac; `true` = zásobník je plný, `false` = ďalší zvuk nie je.
    pub(super) fn dopln(
        &mut self,
        prud: &mut dyn Prud,
        zdrzania: &mut super::Zdrzania,
    ) -> Result<bool, PoruchaZvuku> {
        loop {
            let (z, od) = match &mut self.blok {
                Some(z) => z,
                prazdny => match zdrzania.meraj(Usek::Subor, || self.p.dalsi_zvuk()) {
                    Ok(Some(z)) => {
                        self.chyb = 0;
                        // úprava zvuku začína tichom, kým sa naplní; to sa nehrá
                        let drzi = self.p.oneskorenie_upravy();
                        let preskocit = self.preskocit.get_or_insert_with(|| {
                            self.preskocene = drzi;
                            drzi
                        });
                        let od = z.ramcov.min(*preskocit);
                        *preskocit -= od;
                        prazdny.insert((z, od))
                    }
                    Ok(None) => return Ok(false),
                    Err(e) => {
                        self.chyb += 1;
                        if self.chyb >= super::NAJVIAC_CHYB {
                            return Err(PoruchaZvuku::Subor(e.to_string()));
                        }
                        continue;
                    }
                },
            };
            if *od < z.ramcov {
                let n = zdrzania.meraj(Usek::Zvuk, || prud.zapis_hdmi(z, *od))?;
                if n == 0 {
                    return Ok(true);
                }
                *od += n;
                self.zapisanych += n as u64;
            }
            if *od >= z.ramcov
                && let Some((z, _)) = self.blok.take()
            {
                self.p.vrat_zvuk(z.data);
            }
        }
    }

    /// O koľko je to, čo znie, pozadu za časom hodín: úprava zvuku sa medzitým zapla alebo vypla.
    pub(super) fn za_hodinami_ns(&self) -> i64 {
        let ramcov = self.p.oneskorenie_upravy() as i64 - self.preskocene as i64;
        if self.preskocit.is_none() { 0 } else { ramcov * 1_000_000_000 / i64::from(self.frekvencia) }
    }
}

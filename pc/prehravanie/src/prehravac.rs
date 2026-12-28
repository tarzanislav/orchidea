// SPDX-License-Identifier: Apache-2.0
//! **Slučka prehrávača:** spája jadro prehrávania ORCHIDEY (`media::prehravanie` – kontajner, dekódovanie zvuku,
//! hodiny zo zvukovej karty, výber snímky) so zvukom, dekodérom videa a obrazom.
//!
//! Slučka sama nečaká a nepozná systém: [`Slucka::krok`] urobí, čo je práve na rade, a povie, dokedy sa môže spať
//! ([`Cakanie`]). Pri pozastavení sa nespí na čas, ale až do udalosti, takže program vtedy nič neberie.
//!
//! Časy `t` sú nanosekundy tých istých hodín, akými zvuková karta označuje svoje meranie.

use crate::vystup::{ChybaZvuku, Dekoder, ObrazoveTitulky, Platno, Prud, Ukazane, Zvukovka};
use orchidea_media::kontajner::{Kontajner, Posun};
use orchidea_media::prehravanie::{Prehravanie, PrijatieSnimky, VolbyPrehravania};
use orchidea_media::r5::{Obnova, SchopnostiHdmi, TokVidea, ZvukHdmi};
use orchidea_media::stopa::{DruhStopy, Stopa};
use orchidea_media::titulky::Titulok;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use strata::Straty;
use titulky::StopaTitulkov;
use vopred::Vopred;
use zive::Zive;

mod strata;
mod teletext;
pub mod titulky;
mod vopred;
mod zive;

const MS: i64 = 1_000_000;
/// Ako často sa pýtať zvukovej karty na čas, keď už hodiny bežia.
const MERANIE_NS: i64 = 100 * MS;
/// Ako často zistiť, či používateľ nezmenil zvukový výstup.
const KONTROLA_VYSTUPU_NS: i64 = 2_000 * MS;
/// Živý prúd nemá nové údaje: skúsiť znova.
const CAKANIE_NA_UDAJE: Duration = Duration::from_millis(50);
/// Toľko chýb čítania za sebou už nie je poškodené miesto, ale nečitateľný súbor.
const NAJVIAC_CHYB: u32 = 500;
/// Dlhší odstup dvoch snímok nie je ich trvanie, ale medzera v obraze.
const NAJDLHSIA_SNIMKA_NS: i64 = 100 * MS;
/// Obraz mešká za zvukom o toľko: dekodér nestíha. Na [`UBRAT_NS`] sa prestanú dekódovať snímky, na ktoré sa nič
/// neodkazuje – obraz je menej plynulý, ale drží sa zvuku.
const MESKA_NS: i64 = 150 * MS;
const UBRAT_NS: i64 = 30_000 * MS;
/// Ani to nestačí: obraz ostane stáť a dekódovanie pokračuje od najbližšej kľúčovej snímky, ktorá sa ešte stihne.
const MESKA_VELMI_NS: i64 = 1_000 * MS;
/// Najviac toľko paketov sa zahodí v jednom kroku, aby zvuk nečakal na čítanie súboru.
const ZAHODIT_NARAZ: u32 = 200;
/// Najväčší posun zvuku a titulkov, ktorý si človek môže zvoliť.
const NAJVIAC_POSUN_ZVUKU_NS: i64 = 2_000 * MS;
const NAJVIAC_POSUN_TITULKOV_NS: i64 = 60_000 * MS;
/// Trvanie obnovy, keď sa prvá snímka ukazuje mimo rytmu obrazovky.
const OBNOVA_NS: i64 = 16_666_667;

/// Otvorí zdroj od začiatku; volá sa aj pri zmene zvukového výstupu alebo stopy.
pub type Zdroj = Box<dyn Fn() -> Result<Box<dyn Kontajner>, String> + Send>;
/// Vyrobí dekodér videa pre daný tok. Druhé číslo = koľko dekodérov už pri tomto diele zlyhalo (najprv grafická
/// karta, potom procesor); chyba = ďalší nie je.
pub type VyrobaDekodera<D> = Box<dyn FnMut(TokVidea, u32) -> Result<D, String>>;

/// Odkiaľ dielo je a čo si k nemu slučka môže dovoliť.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Povod {
    /// Súbor na disku: smie sa otvoriť aj druhýkrát, kým sa z neho hrá.
    #[default]
    Subor,
    /// Film alebo relácia zo siete: vždy len jedno spojenie.
    Siet,
    /// Živá stanica: jedno spojenie, bez posunu a bez konca.
    Zive,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Faza {
    #[default]
    Nic,
    Nacitava,
    Hra,
    Pozastavene,
    Skoncene,
    Chyba(String),
}

/// Čo o prehrávaní vie povedať slučka.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stav {
    pub faza: Faza,
    /// od začiatku diela
    pub poloha_ns: i64,
    pub trvanie_ns: Option<i64>,
    pub stopy: Vec<Stopa>,
    /// index hrajúcej stopy zvuku
    pub zvuk: Option<usize>,
    pub video: Option<usize>,
    /// index zvolenej stopy titulkov
    pub titulky: Option<usize>,
    /// najbližšie textové titulky, časy od začiatku diela (už aj s posunom)
    pub texty: Vec<Titulok>,
    /// o koľko neskôr (kladné) alebo skôr ide zvuk a titulky
    pub posun_zvuku_ns: i64,
    pub posun_titulkov_ns: i64,
    /// Hrá sa, ale niečo chýba (obraz, zvuk).
    pub upozornenie: Option<String>,
    /// koľký raz sa slučka pokúša stanicu otvoriť; 1 = prvýkrát alebo bez prerušenia
    pub pokus: u32,
    /// živá stanica: o koľko je obraz kvôli pozastaveniu za vysielaním; `None` = nie je to živá stanica
    pub pozadu_ns: Option<i64>,
    pub pocty: Pocty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pocty {
    pub zobrazenych: u64,
    /// snímky, ktoré neprišli načas
    pub vynechanych: u64,
    /// koľkokrát sa hodiny museli nastaviť skokom
    pub skokov_hodin: u64,
    /// koľkokrát zvuk nestihol prísť načas
    pub podteceni: u32,
    /// priemerné trvanie dekódovania jedného paketu a kreslenia jednej snímky v mikrosekundách
    pub dekodovanie_us: u64,
    pub kreslenie_us: u64,
    /// koľkokrát obrazovka ešte nemohla prevziať snímku, lebo nedokreslila predošlé
    pub neprijatych: u32,
    /// koľkokrát sa obraz vytvoril znova, lebo grafická karta zmizla
    pub obnov_obrazu: u32,
}

/// Dokedy môže vlákno spať.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cakanie {
    /// najneskorší ďalší krok; `None` = až keď niečo príde
    pub najviac: Option<Duration>,
    /// zobudiť pri každej obnove obrazovky a dať kroku jej čas
    pub obnovy: bool,
}

struct Beh<D: Dekoder> {
    p: Prehravanie,
    dekoder: Option<D>,
    snimky: HashMap<u64, D::Snimka>,
    /// čas zobrazenia snímok, ktoré sú v dekodéri alebo čakajú
    casy: HashMap<u64, i64>,
    /// čas poslednej ukázanej snímky a trvanie jednej snímky, keď je už známe
    ukazana_ns: Option<i64>,
    trvanie_snimky: Option<i64>,
    /// kedy (na časovej osi média) sa má ukázať druhé pole prekladaného obrazu
    druhe_pole_ns: Option<i64>,
    /// pakety videa sa zahadzujú po najbližšiu kľúčovú snímku, ktorá sa ešte stihne
    po_kluc: bool,
    /// dekodér už vie, že ďalší paket nepríde
    koniec_videa: bool,
    /// po začiatku alebo posune ešte nebolo vidno snímku
    caka_prvu: bool,
    prud: Option<Box<dyn Prud>>,
    frekvencia: u32,
    /// zvuk z jadra a koľko rámcov z neho už zariadenie má
    blok: Option<(ZvukHdmi, usize)>,
    zvuk_dohral: bool,
    dopln_o: i64,
    merat_o: i64,
    /// kde sa hrá, kým hodiny nebežia (časová os média)
    ciel_ns: i64,
    titulky: Option<StopaTitulkov>,
    vopred: Option<Vopred>,
    chyb: u32,
    upozornenie: Option<String>,
}

pub struct Slucka<D: Dekoder, P> {
    zdroj: Zdroj,
    zvukovka: Box<dyn Zvukovka>,
    vyroba: VyrobaDekodera<D>,
    platno: P,
    volby: VolbyPrehravania,
    beh: Option<Beh<D>>,
    pauza: bool,
    hlasitost: f32,
    /// zvolená stopa titulkov; platí aj po novom otvorení zdroja
    titulky: Option<usize>,
    posun_titulkov_ns: i64,
    povod: Povod,
    faza: Faza,
    pocty: Pocty,
    /// koľko dekodérov videa zlyhalo
    zlyhalo: u32,
    /// dokedy sa dekóduje menej snímok
    ubrat_do: i64,
    /// dovtedy obraz dobieha zmenený posun zvuku, nie je to pomalý dekodér
    dobieha_do: i64,
    kreslenie_ns: u64,
    straty: Straty,
    zive: Zive,
    /// prečo sa hrá bez obrazu, hoci ho dielo má
    bez_obrazu: Option<String>,
    kontrola_vystupu_o: i64,
    /// kedy sa zvuk naposledy otváral znova – dve poruchy tesne po sebe znamenajú pokračovať bez neho
    znova_ns: Option<i64>,
}

/// Výstup, ktorý neprijme nič: jadro potom hrá obraz podľa hodín počítača.
fn bez_zvuku() -> SchopnostiHdmi {
    SchopnostiHdmi {
        formaty: Vec::new(),
        max_kanalov: 0,
        frekvencie: Vec::new(),
        max_bitov: 0,
        ..SchopnostiHdmi::default()
    }
}

/// Zosilnenie pre posuvník hlasitosti 0–100: tretia mocnina, aby bola zmena po celej dĺžke posuvníka počuteľná
/// podobne (rovnako ako v LÝRE).
pub fn zisk(hlasitost: f64) -> f32 {
    let h = (hlasitost / 100.0).clamp(0.0, 1.0);
    (h * h * h) as f32
}

fn za(ns: i64) -> Duration {
    Duration::from_nanos(ns.max(0).unsigned_abs())
}

impl<D: Dekoder, P: Platno<D::Snimka>> Slucka<D, P> {
    pub fn nova(
        zdroj: Zdroj,
        zvukovka: Box<dyn Zvukovka>,
        vyroba: VyrobaDekodera<D>,
        platno: P,
        volby: VolbyPrehravania,
    ) -> Self {
        Self {
            zdroj,
            zvukovka,
            vyroba,
            platno,
            volby,
            beh: None,
            pauza: false,
            hlasitost: 1.0,
            titulky: None,
            posun_titulkov_ns: 0,
            povod: Povod::Subor,
            faza: Faza::Nacitava,
            pocty: Pocty::default(),
            zlyhalo: 0,
            ubrat_do: 0,
            dobieha_do: 0,
            kreslenie_ns: 0,
            straty: Straty::default(),
            zive: Zive::default(),
            bez_obrazu: None,
            kontrola_vystupu_o: 0,
            znova_ns: None,
        }
    }

    pub fn platno(&mut self) -> &mut P {
        &mut self.platno
    }

    /// Otvorí zdroj a začne hrať od `od_ns` (od začiatku diela).
    pub fn zacni(&mut self, od_ns: i64, t: i64) {
        self.faza = Faza::Nacitava;
        self.kontrola_vystupu_o = t + KONTROLA_VYSTUPU_NS;
        if let Err(e) = self.postav(od_ns, true) {
            self.zlyhaj(e);
        }
    }

    fn zlyhaj(&mut self, e: Porucha) {
        self.beh = None;
        self.faza = match e {
            Porucha::Zdroj(_) if self.zive.skusi_znova() => Faza::Nacitava,
            Porucha::Zdroj(e) | Porucha::Trvala(e) => Faza::Chyba(e),
        };
    }

    fn postav(&mut self, od_ns: i64, so_zvukom: bool) -> Result<(), Porucha> {
        // najprv zavrieť doterajšie: zdroj smie mať len jedno spojenie
        self.beh = None;
        self.platno.obrazove_titulky(ObrazoveTitulky::default());
        let k = (self.zdroj)().map_err(Porucha::Zdroj)?;
        let ma_video = k.stopy().iter().any(|s| s.druh == DruhStopy::Video);
        let mut upozornenie = None;
        let schopnosti = if so_zvukom {
            match self.zvukovka.najdi() {
                Ok(s) => s,
                Err(e) if ma_video => {
                    upozornenie = Some(e.to_string());
                    bez_zvuku()
                }
                Err(e) => return Err(Porucha::Trvala(e.to_string())),
            }
        } else {
            bez_zvuku()
        };
        let mut volby = self.volby.clone();
        if let Some(e) = &self.bez_obrazu {
            // stopa, ktorá neexistuje: jadro potom hrá len zvuk a na obraz nečaká
            volby.stopa_videa = Some(usize::MAX);
            upozornenie = Some(e.clone());
        }
        let mut p = Prehravanie::otvor(k, &schopnosti, &volby).map_err(|e| Porucha::Zdroj(e.to_string()))?;
        let mut dekoder = None;
        if let Some(v) = &p.info().video {
            match (self.vyroba)(v.tok, self.zlyhalo) {
                Ok(d) => dekoder = Some(d),
                Err(e) if p.info().zvuk.is_some() => {
                    drop(p);
                    self.bez_obrazu = Some(e);
                    return self.postav(od_ns, so_zvukom);
                }
                Err(e) => return Err(Porucha::Trvala(e)),
            }
        } else if ma_video && self.bez_obrazu.is_none() {
            upozornenie = p.info().chyba_videa.clone();
        }
        let mut frekvencia = 48_000;
        let mut prud = None;
        if let Some(z) = &p.info().zvuk {
            frekvencia = z.nastavenie.frekvencia.max(1);
            match self.zvukovka.otvor(&z.nastavenie) {
                Ok(o) => prud = Some(o),
                Err(e) if dekoder.is_some() => {
                    drop(p);
                    self.postav(od_ns, false)?;
                    if let Some(b) = &mut self.beh {
                        b.upozornenie = Some(e.to_string());
                    }
                    return Ok(());
                }
                Err(e) => return Err(Porucha::Trvala(e.to_string())),
            }
        } else if let Some(e) = &p.info().chyba_zvuku
            && upozornenie.is_none()
            && so_zvukom
        {
            upozornenie = Some(e.clone());
        }
        let zaciatok = p.info().zaciatok_ns.unwrap_or(0);
        if self.pauza {
            p.pauza(0);
        }
        let mut b = Beh {
            p,
            caka_prvu: dekoder.is_some(),
            dekoder,
            snimky: HashMap::new(),
            casy: HashMap::new(),
            ukazana_ns: None,
            trvanie_snimky: None,
            druhe_pole_ns: None,
            po_kluc: false,
            koniec_videa: false,
            prud,
            frekvencia,
            blok: None,
            zvuk_dohral: false,
            dopln_o: 0,
            merat_o: 0,
            ciel_ns: zaciatok,
            titulky: None,
            vopred: None,
            chyb: 0,
            upozornenie,
        };
        b.vyber_titulky(self.titulky);
        if let Some(s) = &mut b.prud {
            let nastav = s.hlasitost(self.hlasitost).and_then(|()| s.pauza(self.pauza));
            nastav.map_err(|e| Porucha::Trvala(e.to_string()))?;
        }
        // v živom vysielaní sa posunúť nedá, nové spojenie začne tým, čo ide teraz
        if od_ns > 0 && !self.zive.zivo {
            b.posun(zaciatok.saturating_add(od_ns)).map_err(Porucha::Zdroj)?;
        }
        self.zive.otvorene();
        self.beh = Some(b);
        self.priprav_vopred(od_ns);
        Ok(())
    }

    /// Urobí, čo je na rade. `obnova` = najbližšia obnova obrazovky, ktorú ešte možno stihnúť; `None`, keď vlákno
    /// zobudilo niečo iné.
    pub fn krok(&mut self, t: i64, obnova: Option<Obnova>) -> Cakanie {
        if self.beh.is_none() {
            return self.krok_bez_diela(t);
        }
        if self.faza == Faza::Skoncene {
            return Cakanie::default();
        }
        if t >= self.kontrola_vystupu_o && !self.pauza {
            self.kontrola_vystupu_o = t + KONTROLA_VYSTUPU_NS;
            if self.zvukovka.zmenila_sa() {
                self.znova(t, true);
            }
        }
        // strata karty pokazí aj dekodér, ten za to nemôže
        if self.over_kartu(t) {
            if let Some(b) = &self.beh
                && b.dekoder.as_ref().is_some_and(|d| d.zlyhal().is_some())
            {
                let so_zvukom = b.prud.is_some();
                self.zlyhalo += 1;
                if self.zive.zivo {
                    // spojenie so stanicou netreba otvárať znova
                    self.novy_dekoder(t);
                } else {
                    self.znova(t, so_zvukom);
                }
            }
            if let Err(e) = self.krok_videa(t, obnova)
                && !self.platno.zmizla(t)
            {
                self.zlyhaj(Porucha::Zdroj(e));
            }
        }
        if self.beh.is_none() {
            return self.krok_bez_diela(t);
        }
        match self.krok_zvuku(t) {
            Ok(()) => {}
            Err(PoruchaZvuku::Vystup(e)) => {
                // výstup zmizol: otvoriť, čo je teraz predvolené; keď ani to nejde, obraz pokračuje bez zvuku
                let nedavno = self.znova_ns.is_some_and(|z| t - z < 1_000 * MS);
                self.znova_ns = Some(t);
                let ma_obraz = self.beh.as_ref().is_some_and(|b| b.dekoder.is_some());
                if nedavno && !ma_obraz {
                    self.zlyhaj(Porucha::Trvala(e.to_string()));
                } else {
                    self.znova(t, !nedavno);
                }
            }
            Err(PoruchaZvuku::Subor(e)) => self.zlyhaj(Porucha::Zdroj(e)),
            Err(PoruchaZvuku::Prazdna) => self.znova(t, false),
        }
        let poloha = self.poloha_ns(t);
        if let Some(b) = &mut self.beh {
            b.krok_titulkov(poloha - self.posun_titulkov_ns);
        }
        self.uzavri();
        self.over_spojenie(t);
        if self.beh.is_none() {
            return self.krok_bez_diela(t);
        }
        self.cakanie(t)
    }

    fn znova(&mut self, t: i64, so_zvukom: bool) {
        let poloha = self.poloha_ns(t);
        if let Err(e) = self.postav(poloha, so_zvukom) {
            self.zlyhaj(e);
        }
    }

    fn krok_videa(&mut self, t: i64, obnova: Option<Obnova>) -> Result<(), String> {
        let Some(b) = &mut self.beh else { return Ok(()) };
        let Some(d) = &mut b.dekoder else { return Ok(()) };
        let ubrat = t < self.ubrat_do;
        let mut zahodenych = 0;
        while !b.koniec_videa && d.volno() {
            match b.p.dalsi_paket_videa() {
                Ok(Some(mut p)) => {
                    b.chyb = 0;
                    if b.po_kluc {
                        let cas =
                            b.p.stav(t).cas_ns.map_or(i64::MIN, |c| c + self.volby.oneskorenie_obrazu_ns);
                        if !p.klucovy || p.pts_ns.is_some_and(|pts| pts < cas) {
                            zahodenych += 1;
                            self.pocty.vynechanych += 1;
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
                    }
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
        while let Some((id, s)) = d.vezmi() {
            if b.p.snimka(id) == PrijatieSnimky::Caka {
                b.snimky.insert(id, s);
            } else {
                b.casy.remove(&id);
            }
        }
        // prvá snímka po začiatku alebo posune sa ukáže hneď, aj keď je pozastavené
        let hned = b.caka_prvu && b.p.cakajucich_snimok() > 0;
        let o = match obnova {
            Some(o) => o,
            // ukáže sa asi o jeden a pol obnovy ako každá iná; hodiny bez zvuku začínajú práve týmto časom
            None if hned => Obnova { monotonny_ns: t + OBNOVA_NS * 3 / 2, perioda_ns: OBNOVA_NS },
            None => return Ok(()),
        };
        if self.pauza && !hned {
            return Ok(());
        }
        if self.pauza {
            b.p.pokracuj(t);
        }
        let v = b.p.obnova(o);
        if self.pauza {
            b.p.pauza(t);
        }
        for id in &v.vynechane {
            b.snimky.remove(id);
            b.casy.remove(id);
            self.pocty.vynechanych += 1;
        }
        let Some(id) = v.zobraz else {
            // medzi dvoma snímkami je na rade druhé pole
            let c = b.p.stav(o.monotonny_ns).cas_ns.map(|c| c + self.volby.oneskorenie_obrazu_ns);
            let nastal = b.druhe_pole_ns.zip(c).is_some_and(|(d, c)| c + o.perioda_ns / 2 >= d);
            if nastal && !self.pauza && self.platno.ukaz_druhe_pole()? {
                b.druhe_pole_ns = None;
            }
            return Ok(());
        };
        let cas_diela = b.casy.get(&id).map(|t| t - b.p.info().zaciatok_ns.unwrap_or(0));
        if let Some((x, t)) = b.titulky.as_mut().zip(cas_diela)
            && let Some(z) = x.zmena_obrazu(t - self.posun_titulkov_ns)
        {
            self.platno.obrazove_titulky(z);
        }
        let od = Instant::now();
        let ukazane = match b.snimky.get(&id) {
            Some(s) => self.platno.ukaz(s)?,
            None => Ukazane::Cela,
        };
        if ukazane != Ukazane::Nie {
            self.kreslenie_ns += od.elapsed().as_nanos() as u64;
        } else {
            self.pocty.neprijatych += 1;
            b.p.vyber_neprijaty(&v);
            return Ok(());
        }
        // obraz si snímku skopíroval, dekodér môže miesto použiť znova
        b.snimky.remove(&id);
        self.pocty.zobrazenych += 1;
        if std::mem::take(&mut b.caka_prvu) {
            d.ponahla(false);
        }
        let pts = b.casy.remove(&id);
        let meska =
            b.p.stav(o.monotonny_ns)
                .cas_ns
                .zip(pts)
                .map_or(0, |(c, p)| c - p + self.volby.oneskorenie_obrazu_ns);
        if meska > MESKA_NS && t >= self.dobieha_do {
            b.po_kluc |= ubrat && meska > MESKA_VELMI_NS;
            self.ubrat_do = t + UBRAT_NS;
        }
        if let Some((a, z)) = b.ukazana_ns.zip(pts)
            && (1..=NAJDLHSIA_SNIMKA_NS).contains(&(z - a))
            && v.vynechane.is_empty()
        {
            b.trvanie_snimky = Some(z - a);
        }
        b.ukazana_ns = pts;
        b.druhe_pole_ns = match (ukazane, pts, b.trvanie_snimky) {
            (Ukazane::PrvePole, Some(p), Some(t)) => Some(p + t / 2),
            _ => None,
        };
        Ok(())
    }

    fn krok_zvuku(&mut self, t: i64) -> Result<(), PoruchaZvuku> {
        let pauza = self.pauza;
        let Some(b) = self.beh.as_mut().filter(|b| !pauza && !b.zvuk_dohral) else { return Ok(()) };
        let Some(prud) = &mut b.prud else { return Ok(()) };
        if t >= b.dopln_o {
            loop {
                let (z, od) = match &mut b.blok {
                    Some(z) => z,
                    prazdny => match b.p.dalsi_zvuk() {
                        Ok(Some(z)) => {
                            b.chyb = 0;
                            prazdny.insert((z, 0))
                        }
                        Ok(None) => break,
                        Err(e) => {
                            b.chyb += 1;
                            if b.chyb >= NAJVIAC_CHYB {
                                return Err(PoruchaZvuku::Subor(e.to_string()));
                            }
                            continue;
                        }
                    },
                };
                let n = prud.zapis_hdmi(z, *od)?;
                if n == 0 {
                    // zásobník je plný; ďalej, až keď sa minie jeho polovica
                    b.dopln_o = t + prud.cakanie()?.as_nanos().min(1_000_000_000) as i64;
                    break;
                }
                *od += n;
                if *od >= z.ramcov
                    && let Some((z, _)) = b.blok.take()
                {
                    b.p.vrat_zvuk(z.data);
                }
            }
        }
        let stav = b.p.stav(t);
        let koniec = stav.koniec_zvuku && b.blok.is_none();
        if t < b.merat_o && stav.cas_ns.is_some() && !koniec {
            return Ok(());
        }
        b.merat_o = t + MERANIE_NS;
        let m = prud.meranie()?;
        // kým zariadenie nehrá, jeho čas nič nehovorí
        if (1..m.odovzdanych_ramcov).contains(&m.oneskorenie_ramcov) {
            b.p.meranie_zvuku(m);
        }
        if koniec && m.oneskorenie_ramcov == 0 {
            b.zvuk_dohral = true;
            // stopa bez jediného zvuku by obraz nikdy nerozbehla
            if m.odovzdanych_ramcov == 0 && b.dekoder.is_some() && stav.cas_ns.is_none() {
                return Err(PoruchaZvuku::Prazdna);
            }
        }
        Ok(())
    }

    /// Fáza po kroku.
    fn uzavri(&mut self) {
        let Some(b) = &mut self.beh else { return };
        let video_hotove =
            b.dekoder.as_ref().is_none_or(|d| b.koniec_videa && d.dokoncil() && b.snimky.is_empty());
        if video_hotove {
            b.caka_prvu = false;
        }
        if video_hotove && (b.prud.is_none() || b.zvuk_dohral) {
            self.faza = Faza::Skoncene;
            if let Some(p) = &mut b.prud {
                let _ = p.pauza(true);
            }
        } else if b.caka_prvu {
            self.faza = Faza::Nacitava;
        } else {
            self.faza = if self.pauza { Faza::Pozastavene } else { Faza::Hra };
        }
    }

    fn cakanie(&self, t: i64) -> Cakanie {
        let c = self.cakanie_filmu(t);
        match self.straty.cakanie(t) {
            // bez karty sa nekreslí, len sa skúša, či už je späť
            Some(o) => Cakanie { najviac: Some(c.najviac.map_or(za(o), |n| n.min(za(o)))), obnovy: false },
            None => c,
        }
    }

    fn cakanie_filmu(&self, t: i64) -> Cakanie {
        let Some(b) = self.beh.as_ref().filter(|_| self.faza != Faza::Skoncene) else {
            return Cakanie::default();
        };
        let stav = b.p.stav(t);
        if b.caka_prvu {
            // zobudí dekodér, alebo sieť
            return Cakanie {
                najviac: Some(if stav.caka_na_udaje { CAKANIE_NA_UDAJE } else { Duration::from_millis(250) }),
                obnovy: false,
            };
        }
        if self.pauza {
            return Cakanie::default();
        }
        let zvuk = b.prud.as_ref().filter(|_| !b.zvuk_dohral).map(|p| {
            if stav.koniec_zvuku && b.blok.is_none() {
                // zariadenie dohráva posledné rámce
                let zostava = p.meranie().map_or(0, |m| m.oneskorenie_ramcov);
                za((i128::from(zostava) * 1_000_000_000 / i128::from(b.frekvencia)) as i64 + 5 * MS)
            } else if stav.cas_ns.is_none() {
                Duration::from_millis(5)
            } else {
                za(b.dopln_o - t).max(Duration::from_millis(5))
            }
        });
        let udaje = stav.caka_na_udaje.then_some(CAKANIE_NA_UDAJE);
        Cakanie { najviac: [zvuk, udaje].into_iter().flatten().min(), obnovy: b.dekoder.is_some() }
    }

    pub fn pozastav(&mut self, ano: bool, t: i64) {
        if self.faza == Faza::Skoncene {
            // po konci sa pozastaviť nedá a pustiť znamená od začiatku
            if !ano {
                self.posun(0, t);
            }
            return;
        }
        if ano == self.pauza {
            return;
        }
        self.pauza = ano;
        self.zive.pauza(ano, t);
        let Some(b) = &mut self.beh else { return };
        if ano {
            b.p.pauza(t);
        } else {
            b.p.pokracuj(t);
            b.merat_o = 0;
        }
        // porucha sa ohlási pri najbližšom zápise
        if let Some(p) = &mut b.prud {
            let _ = p.pauza(ano);
        }
        self.uzavri();
    }

    /// Posun na miesto od začiatku diela.
    pub fn posun(&mut self, na_ns: i64, t: i64) {
        let Some(b) = self.beh.as_mut().filter(|_| !self.zive.zivo) else { return };
        let info = b.p.info();
        let na = na_ns.clamp(0, info.trvanie_ns.unwrap_or(i64::MAX).max(0));
        let ciel = info.zaciatok_ns.unwrap_or(0).saturating_add(na);
        self.platno.obrazove_titulky(ObrazoveTitulky::default());
        match b.posun(ciel) {
            Ok(()) => {
                if let Some(v) = &mut b.vopred {
                    v.posun(ciel - self.posun_titulkov_ns);
                }
                if let Some(p) = &mut b.prud {
                    let _ = p.pauza(self.pauza);
                }
                self.faza = Faza::Nacitava;
                self.krok(t, None);
            }
            Err(e) => self.zlyhaj(Porucha::Zdroj(e)),
        }
    }

    /// 0,0 – 1,0
    pub fn nastav_hlasitost(&mut self, h: f32) {
        self.hlasitost = h;
        if let Some(p) = self.beh.as_mut().and_then(|b| b.prud.as_mut()) {
            let _ = p.hlasitost(h);
        }
    }

    /// Iná stopa zvuku z rovnakého miesta.
    pub fn vyber_zvuk(&mut self, stopa: usize, t: i64) {
        self.volby.stopa_zvuku = Some(stopa);
        self.znova(t, true);
    }

    /// Iné titulky alebo žiadne.
    pub fn vyber_titulky(&mut self, stopa: Option<usize>, t: i64) {
        self.titulky = stopa;
        self.platno.obrazove_titulky(ObrazoveTitulky::default());
        if let Some(b) = &mut self.beh {
            b.vyber_titulky(stopa);
        }
        self.priprav_vopred(self.poloha_ns(t));
    }

    /// Zvuk o `ns` neskôr (kladné) alebo skôr než v súbore, najviac o dve sekundy. Zmení sa hneď: obraz trochu
    /// preskočí alebo počká, zvuk sa nepreruší.
    pub fn posun_zvuku(&mut self, ns: i64, t: i64) {
        self.dobieha_do = t + 2 * NAJVIAC_POSUN_ZVUKU_NS;
        self.volby.oneskorenie_obrazu_ns = ns.clamp(-NAJVIAC_POSUN_ZVUKU_NS, NAJVIAC_POSUN_ZVUKU_NS);
        if let Some(b) = &mut self.beh {
            b.p.nastav_oneskorenie_obrazu(self.volby.oneskorenie_obrazu_ns);
        }
    }

    /// Titulky o `ns` neskôr (kladné) alebo skôr, najviac o minútu. Skôr sa dajú ukázať len titulky, ktoré sú už
    /// prečítané: zo súboru na disku ľubovoľne, zo siete asi o pol sekundy.
    pub fn posun_titulkov(&mut self, ns: i64, t: i64) {
        self.posun_titulkov_ns = ns.clamp(-NAJVIAC_POSUN_TITULKOV_NS, NAJVIAC_POSUN_TITULKOV_NS);
        self.priprav_vopred(self.poloha_ns(t));
    }

    /// Titulky s posunom sa zo súboru čítajú zvlášť: ich miesto je inde, než kde sa práve číta obraz.
    fn priprav_vopred(&mut self, poloha_ns: i64) {
        let Some(b) = &mut self.beh else { return };
        let Some(x) = &mut b.titulky else {
            b.vopred = None;
            return;
        };
        if self.posun_titulkov_ns == 0 && b.vopred.is_none() || self.povod != Povod::Subor {
            return;
        }
        if b.vopred.as_ref().is_none_or(|v| v.stopa() != x.index) {
            // súbor bez zoznamu titulkov: ostáva to, čo sa prečíta popri obraze
            b.vopred = (self.zdroj)().ok().and_then(|k| Vopred::novy(k, x.index));
        }
        if let Some(v) = &mut b.vopred {
            x.posun();
            v.posun(b.p.info().zaciatok_ns.unwrap_or(0) + poloha_ns - self.posun_titulkov_ns);
        }
    }

    pub fn poloha_ns(&self, t: i64) -> i64 {
        let Some(b) = &self.beh else { return 0 };
        let info = b.p.info();
        let trvanie = info.trvanie_ns.unwrap_or(i64::MAX).max(0);
        if self.faza == Faza::Skoncene && info.trvanie_ns.is_some() {
            return trvanie;
        }
        let cas = b.p.stav(t).cas_ns.unwrap_or(b.ciel_ns);
        cas.saturating_sub(info.zaciatok_ns.unwrap_or(0)).clamp(0, trvanie)
    }

    pub fn stav(&self, t: i64) -> Stav {
        let mut s = Stav { faza: self.faza.clone(), pocty: self.pocty, ..Stav::default() };
        (s.posun_zvuku_ns, s.posun_titulkov_ns) = (self.volby.oneskorenie_obrazu_ns, self.posun_titulkov_ns);
        s.pokus = self.zive.zlyhani + 1;
        s.pozadu_ns = self.zive.zivo.then(|| self.zive.pozadu(t));
        if let Some(b) = &self.beh {
            let info = b.p.info();
            s.poloha_ns = self.poloha_ns(t);
            s.trvanie_ns = info.trvanie_ns;
            s.stopy = b.p.stopy().to_vec();
            s.zvuk = info.zvuk.as_ref().map(|z| z.stopa);
            s.video = b.dekoder.as_ref().and(info.video.as_ref()).map(|v| v.stopa);
            if let Some(x) = &b.titulky {
                s.titulky = Some(x.index);
                s.texty = x.najblizsie(s.poloha_ns - self.posun_titulkov_ns);
                for u in &mut s.texty {
                    u.od_ns += self.posun_titulkov_ns;
                    u.do_ns = u.do_ns.saturating_add(self.posun_titulkov_ns);
                }
            }
            s.upozornenie = b.upozornenie.clone();
            s.pocty.skokov_hodin = b.p.stav(t).skokov_hodin;
            let (ns, paketov) = b.dekoder.as_ref().map_or((0, 0), Dekoder::praca);
            s.pocty.dekodovanie_us = ns / 1_000 / paketov.max(1);
            s.pocty.kreslenie_us = self.kreslenie_ns / 1_000 / self.pocty.zobrazenych.max(1);
            s.pocty.podteceni = b.prud.as_ref().map_or(0, |p| p.podteceni());
        }
        s
    }
}

/// Prečo sa nedá pokračovať.
enum Porucha {
    /// Dielo sa nedá otvoriť alebo čítať; pri živej stanici sa to skúsi znova.
    Zdroj(String),
    /// Nový pokus by nepomohol.
    Trvala(String),
}

enum PoruchaZvuku {
    Vystup(ChybaZvuku),
    Subor(String),
    /// stopa zvuku nič neobsahuje
    Prazdna,
}

impl From<ChybaZvuku> for PoruchaZvuku {
    fn from(e: ChybaZvuku) -> Self {
        Self::Vystup(e)
    }
}

impl<D: Dekoder> Beh<D> {
    fn vyber_titulky(&mut self, stopa: Option<usize>) {
        self.titulky = stopa.and_then(|i| StopaTitulkov::nova(i, self.p.stopy().get(i)?));
        self.p.vyber_titulky(self.titulky.as_ref().map(|t| t.index));
    }

    fn krok_titulkov(&mut self, poloha_ns: i64) {
        let zaciatok = self.p.info().zaciatok_ns.unwrap_or(0);
        if let Some(t) = &mut self.titulky {
            let popri = self.p.pakety_titulkov();
            let pakety = match &mut self.vopred {
                Some(v) => v.pakety(zaciatok + poloha_ns),
                None => popri,
            };
            if !pakety.is_empty() && t.pridaj(pakety, zaciatok) {
                t.uprac(poloha_ns);
            }
        }
    }

    /// Posun na čas `ciel` časovej osi média.
    fn posun(&mut self, ciel: i64) -> Result<(), String> {
        self.p.posun(ciel, Posun::Presny).map_err(|e| e.to_string())?;
        self.snimky.clear();
        self.casy.clear();
        self.ukazana_ns = None;
        self.druhe_pole_ns = None;
        self.po_kluc = false;
        self.koniec_videa = false;
        self.blok = None;
        self.zvuk_dohral = false;
        self.dopln_o = 0;
        self.merat_o = 0;
        self.ciel_ns = ciel;
        self.chyb = 0;
        if let Some(t) = &mut self.titulky {
            t.posun();
        }
        if let Some(d) = &mut self.dekoder {
            d.posun();
            d.ponahla(true);
            self.caka_prvu = true;
        }
        if let Some(p) = &mut self.prud {
            p.zahod().map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod skusky;

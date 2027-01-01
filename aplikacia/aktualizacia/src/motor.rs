// SPDX-License-Identifier: Apache-2.0
//! **Aktualizácie v bežiacom programe.** Jedno vlákno, ktoré takmer vždy spí: raz denne (alebo na požiadanie) pozrie
//! vydanie, a keď je novšie, stiahne inštalátor. Sťahuje pomaly, v pozadí a len keď sa nič neprehráva ani nesťahuje;
//! prerušené stiahnutie nadviaže. Inštaluje až strážca ([`crate::strazca`]).
//!
//! Príkazy a stav pre stránku: `docs/windows-aktualizacie.md`.

use crate::siet::Zdroj;
use crate::sklad::{self, Sklad, zapis, zmaz};
use crate::strazca::{self, Ako, Nespusteny};
use crate::zaznam::{Faza, POKUSOV, PriSpusteni, Vysledok, Zaznam};
use crate::{KOPIA, Verzia};
use orchidea_kryptografia::dvojpodpis::VerejneKluce;
use orchidea_media::json::Json;
use sklenik_korene::vydanie_windows::{self as vydanie, Posudok, Program, Vydanie};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const DEN: u64 = 24 * 3600;
/// Najviac bajtov za sekundu: inštalátor je doma za niekoľko sekúnd a linka ostane voľná.
const RYCHLOST: u64 = 4 << 20;
const KUS: usize = 128 << 10;

/// Po takom dlhom čakaní na ticho sa to človeku povie (sekundy).
const DLHO: u64 = 3 * DEN;
/// Medzi dvoma samočinnými kontrolami vždy aspoň toľko, nech sa stane čokoľvek.
const ODSTUP: Duration = Duration::from_secs(600);

const NEPODPISANE: &str = "Nová verzia nemá platný podpis, preto som ju nepoužil.";
const ZABLOKOVANE: &str =
    "Aktualizáciu zastavil antivírus alebo Windows. Ostáva doterajšia verzia, všetko funguje ďalej.";
const ODLOZENA: &str = "Novú verziu sa nepodarilo nainštalovať. O pár dní to skúsim znova sám.";
const PLNY_DISK: &str = "Na disku nie je miesto na novú verziu.";

/// Časy, ktoré si skúšky skrátia.
#[derive(Debug, Clone, Copy)]
pub struct Casy {
    /// prvá samočinná kontrola po spustení
    pub po_spusteni: Duration,
    /// ako často sa pozrieť, či sa už neprehráva
    pub ticho: Duration,
    pub rychlost: u64,
}

impl Default for Casy {
    fn default() -> Self {
        Casy { po_spusteni: Duration::from_secs(90), ticho: Duration::from_secs(30), rychlost: RYCHLOST }
    }
}

/// Načo má byť ticho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Naco {
    /// stiahnuť novú verziu: nesmie spomaliť to, čo hrá alebo sa sťahuje
    Stahovat,
    /// zavrieť program: nesmie sa stratiť nič, k čomu sa človek chce vrátiť
    Zavriet,
}

/// Čo motor dostane od okna.
pub struct Nastavenie {
    pub koren: PathBuf,
    /// bežiaci program
    pub exe: PathBuf,
    pub verzia: Verzia,
    pub kluce: &'static VerejneKluce<'static>,
    pub zdroj: Box<dyn Zdroj>,
    /// Je ticho? Nesmie dlho trvať.
    pub ticho: Box<dyn Fn(Naco) -> bool + Send + Sync>,
    /// udalosť pre stránku (JSON)
    pub udalost: Box<dyn Fn(String) + Send + Sync>,
    pub casy: Casy,
}

impl std::fmt::Debug for Nastavenie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Nastavenie({:?}, {:?})", self.koren, self.verzia)
    }
}

/// Čo sa práve deje.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stav {
    Necinne,
    Kontroluje,
    /// stiahne sa, keď sa dohrá alebo dosťahuje; `true` = čaká už niekoľko dní
    Caka(bool),
    Stahuje(u8),
    Pripravene,
    Instaluje,
    /// novú verziu treba nainštalovať ručne
    Rucne,
    Chyba(String),
}

struct Vnutro {
    stav: Stav,
    zaznam: Zaznam,
    nova: Option<u64>,
    /// strážca dobehol a záznam je náš
    nas: bool,
    /// program potvrdil, že beží
    zije: bool,
    /// záznam patrí strážcovi, už sa nesmie meniť
    odovzdane: bool,
}

impl Vnutro {
    /// Potvrdenie mohlo prísť skôr, než sa záznam načítal.
    fn uzavri_prve_spustenie(&mut self) {
        if self.nas && self.zije && self.zaznam.faza == Faza::PrveSpustenie {
            self.zaznam.ukonci_fazu();
        }
    }
}

struct Spolocne {
    sklad: Sklad,
    n: Nastavenie,
    nainstalovany: bool,
    v: Mutex<Vnutro>,
}

enum Uloha {
    Skontroluj,
    Koniec,
}

/// Aktualizácie programu.
#[derive(Clone)]
pub struct Motor {
    s: Arc<Spolocne>,
    posli: Sender<Uloha>,
}

impl std::fmt::Debug for Motor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Motor({:?})", self.s.n)
    }
}

/// Čo má okno urobiť po príkaze.
#[derive(Debug, Clone, PartialEq)]
pub enum Odpoved {
    Stav(Json),
    /// strážca čaká; program sa má hneď zavrieť
    Zavri,
}

/// Chyba zápisu slovami.
fn disk(e: std::io::Error) -> String {
    match e.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => PLNY_DISK.to_string(),
        k => format!("Novú verziu sa nepodarilo uložiť ({k})."),
    }
}

impl Spolocne {
    fn v(&self) -> MutexGuard<'_, Vnutro> {
        self.v.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn zmen(&self, f: impl FnOnce(&mut Vnutro)) {
        let j = {
            let mut v = self.v();
            let pred = (v.stav.clone(), v.zaznam.clone(), v.nova);
            f(&mut v);
            if pred == (v.stav.clone(), v.zaznam.clone(), v.nova) {
                return;
            }
            if pred.1 != v.zaznam && v.nas && !v.odovzdane {
                // keby sa zápis nepodaril, program ide ďalej; bezpečnosť na zázname nestojí
                let _ = self.sklad.zaloz().and_then(|()| v.zaznam.uloz(&self.sklad.koren));
            }
            self.json(&v)
        };
        (self.n.udalost)(Json::Objekt(vec![("aktualizacia".into(), j)]).zapis());
    }

    fn stav(&self, s: Stav) {
        self.zmen(|v| {
            if !v.odovzdane {
                v.stav = s;
            }
        });
    }

    fn json(&self, v: &Vnutro) -> Json {
        let z = &v.zaznam;
        let cas = |c: u64| if c == 0 { Json::Null } else { c.into() };
        let (stav, text, pokrok) = match &v.stav {
            _ if self.n.verzia.cas == 0 => ("vyvojova", "Vývojová verzia sa neaktualizuje.".into(), None),
            Stav::Necinne if z.kontrola == 0 => {
                ("nekontrolovane", "Nové verzie som ešte nekontroloval.".into(), None)
            }
            Stav::Necinne => ("najnovsia", "Máš najnovšiu verziu.".into(), None),
            Stav::Kontroluje => ("kontroluje", "Pozerám, či je nová verzia…".into(), None),
            Stav::Caka(false) => {
                ("caka", "Je nová verzia. Stiahnem ju, keď sa dohrá a dosťahuje.".to_string(), None)
            }
            Stav::Caka(true) => (
                "caka",
                "Nová verzia čaká už niekoľko dní. Nechaj ORCHIDEU chvíľu otvorenú bez prehrávania a sťahovania."
                    .into(),
                None,
            ),
            Stav::Stahuje(p) => ("stahuje", "Sťahujem novú verziu…".into(), Some(*p)),
            Stav::Pripravene if z.zapnute => {
                ("pripravene", "Nová verzia je pripravená. Nainštaluje sa, keď program zavrieš.".into(), None)
            }
            Stav::Pripravene => ("pripravene", "Nová verzia je pripravená.".into(), None),
            Stav::Instaluje => ("instaluje", "Inštalujem novú verziu…".into(), None),
            Stav::Rucne => ("rucne", "Je nová verzia. Túto treba nainštalovať ručne.".into(), None),
            Stav::Chyba(e) => ("chyba", e.clone(), None),
        };
        let oznam = z.vysledok.map(|o| {
            let t = match o {
                Vysledok::Aktualizovane => "ORCHIDEA je aktualizovaná.",
                Vysledok::Vratene => "Nová verzia nenabehla, vrátil som predošlú. Nastavenia ostali.",
                Vysledok::VrateneClovekom => "Vrátil som predošlú verziu. Táto nová sa už neponúkne.",
                Vysledok::Nevratene => {
                    "Nová verzia nenabehla a predošlú sa nepodarilo vrátiť. Skúsim to pri ďalšom spustení."
                }
                Vysledok::Nepodarilo => "Novú verziu sa nepodarilo nainštalovať. Ostáva doterajšia.",
                Vysledok::Zablokovane => ZABLOKOVANE,
            };
            Json::Objekt(vec![("druh".into(), o.slovo().into()), ("text".into(), t.into())])
        });
        Json::Objekt(
            [
                ("stav", stav.into()),
                ("text", text.as_str().into()),
                ("zapnute", z.zapnute.into()),
                ("skusobne", z.skuska.into()),
                ("cas", cas(self.n.verzia.cas)),
                ("commit", self.n.verzia.commit.into()),
                ("dlho", matches!(v.stav, Stav::Caka(true)).into()),
                ("nova_cas", v.nova.map_or(Json::Null, cas)),
                ("pokrok", pokrok.map_or(Json::Null, |p| u64::from(p).into())),
                ("kontrola_cas", cas(z.kontrola)),
                ("predosla_cas", self.da_sa_vratit(z).map_or(Json::Null, cas)),
                ("oznam", oznam.unwrap_or(Json::Null)),
            ]
            .into_iter()
            .map(|(k, h)| (k.to_string(), h))
            .collect(),
        )
    }

    /// Čas predošlej verzie, na ktorú sa dá vrátiť.
    fn da_sa_vratit(&self, z: &Zaznam) -> Option<u64> {
        let p = z.predosla.as_ref().filter(|p| p.cas < self.n.verzia.cas)?;
        (self.nainstalovany && self.kopia().is_file()).then_some(p.cas)
    }

    fn kopia(&self) -> PathBuf {
        self.n.exe.with_file_name(KOPIA)
    }

    // ---- kontrola a stiahnutie (vlákno aktualizácií) ----

    /// Záznam po strážcovi; kým beží, nesiaha sa naň.
    fn prevezmi(&self) {
        while self.sklad.prebieha() {
            std::thread::sleep(Duration::from_millis(300));
        }
        self.zmen(|v| {
            if v.nas {
                return;
            }
            v.zaznam = Zaznam::nacitaj(&self.sklad.koren);
            v.nas = true;
            if let Some(nova) = self.pripravena(&v.zaznam) {
                (v.stav, v.nova) = (Stav::Pripravene, Some(nova.cas));
            } else if v.zaznam.faza == Faza::Pripravene {
                v.zaznam.ukonci_fazu();
            }
            // kópia novšia alebo rovnaká ako program už nie je predošlá verzia
            if v.zaznam.predosla.as_ref().is_some_and(|p| p.cas >= self.n.verzia.cas) {
                v.zaznam.predosla = None;
            }
            v.uzavri_prve_spustenie();
        });
    }

    fn program<'a>(&self, z: &'a Zaznam) -> Program<'a> {
        let najvyssi = z.najvyssi_pre_kanal();
        Program { cas: self.n.verzia.cas, skuska: z.skuska, najvyssi, zlyhane: &z.zlyhane }
    }

    /// Stiahnuté vydanie, ktoré čaká na inštaláciu (súbor ešte raz overí strážca).
    fn pripravena(&self, z: &Zaznam) -> Option<Vydanie> {
        if z.faza != Faza::Pripravene || !self.nainstalovany {
            return None;
        }
        let b = std::fs::read(self.sklad.vydanie()).ok()?;
        let v = match vydanie::posud(&b, self.n.kluce, &self.program(z)) {
            Posudok::Nova(v) if v.cas == z.ciel => v,
            _ => return None,
        };
        std::fs::metadata(self.sklad.instalator()).is_ok_and(|m| m.len() == v.velkost).then_some(v)
    }

    /// Jedna kontrola. `Err` = skús skôr než o deň.
    fn skontroluj(&self, rucne: bool) -> Result<(), ()> {
        let pred = self.v().stav.clone();
        if pred == Stav::Instaluje {
            return Err(());
        }
        self.stav(Stav::Kontroluje);
        let znacka = vydanie::znacka(self.v().zaznam.skuska);
        let b = match self.n.zdroj.maly(znacka, vydanie::SUBOR, vydanie::NAJVIAC_STAV_B) {
            Ok(b) => b,
            Err(_) => {
                // bez internetu sa nič nedeje; povie sa to, len keď sa človek pýtal
                let e = "Nepodarilo sa spojiť so serverom. Skús to neskôr.".to_string();
                self.stav(if rucne { Stav::Chyba(e) } else { pred });
                return Err(());
            }
        };
        let posudok = {
            let v = self.v();
            b.as_deref().map(|b| vydanie::posud(b, self.n.kluce, &self.program(&v.zaznam)))
        };
        match posudok {
            // vydanie bolo stiahnuté z ponuky alebo nič nové: ani čo čakalo, sa už nenainštaluje
            None | Some(Posudok::Nic(_)) => {
                self.sklad.zahod();
                self.zmen(|v| {
                    (v.zaznam.kontrola, v.zaznam.caka_od) = (crate::teraz(), 0);
                    if v.zaznam.faza == Faza::Pripravene {
                        v.zaznam.ukonci_fazu();
                    }
                    (v.stav, v.nova) = (Stav::Necinne, None);
                });
                Ok(())
            }
            Some(Posudok::Odmietnute(_)) => {
                self.stav(Stav::Chyba(NEPODPISANE.into()));
                Err(())
            }
            Some(Posudok::Rucne(n)) => {
                self.sklad.zahod();
                self.prijmi(&n, Stav::Rucne);
                Ok(())
            }
            Some(Posudok::Nova(n)) if !self.nainstalovany => {
                self.prijmi(&n, Stav::Rucne);
                Ok(())
            }
            Some(Posudok::Nova(n)) => {
                let hotova = self.pripravena(&self.v().zaznam).is_some_and(|p| p == n);
                let odlozena =
                    self.v().zaznam.odklad.is_some_and(|(c, dokedy)| c == n.cas && crate::teraz() < dokedy);
                if odlozena && !rucne && !hotova {
                    self.prijmi(&n, Stav::Chyba(ODLOZENA.into()));
                    return Ok(());
                }
                self.prijmi(&n, if hotova { Stav::Pripravene } else { Stav::Caka(false) });
                if hotova || !(rucne || self.v().zaznam.zapnute) {
                    return Ok(());
                }
                self.stiahni(&b.unwrap_or_default(), &n).map_err(|e| self.stav(Stav::Chyba(e)))
            }
        }
    }

    fn prijmi(&self, n: &Vydanie, stav: Stav) {
        self.zmen(|v| {
            v.zaznam.kontrola = crate::teraz();
            v.zaznam.prijmi(n.skuska, n.cas);
            (v.stav, v.nova) = (stav, Some(n.cas));
        });
    }

    /// Stiahne inštalátor vydania `n`, ktorého podpísaný súbor je `b`.
    fn stiahni(&self, b: &[u8], n: &Vydanie) -> Result<(), String> {
        self.sklad.zaloz().map_err(disk)?;
        // časť staršieho alebo iného vydania sa nenadväzuje
        if std::fs::read(self.sklad.vydanie()).ok().as_deref() != Some(b) {
            self.sklad.zahod();
            zapis(&self.sklad.vydanie(), b).map_err(disk)?;
        }
        // inštalátor, nainštalovaný program, kópia na návrat a nastavenia
        #[cfg(windows)]
        if crate::win::volne_miesto(&self.sklad.koren).is_some_and(|m| m < n.velkost.saturating_mul(4)) {
            return Err(PLNY_DISK.into());
        }
        let od = Instant::now();
        while !self.cast(n)? {
            while !(self.n.ticho)(Naco::Stahovat) {
                self.cakam();
                // medzitým mohla vyjsť ďalšia verzia, raz za deň sa treba pozrieť znova
                if od.elapsed() > Duration::from_secs(DEN) {
                    return Ok(());
                }
                std::thread::sleep(self.n.casy.ticho);
            }
        }
        let over = |c: &Path| -> std::io::Result<(u64, [u8; 32])> {
            sklad::Zamknuty::otvor(c)?.odtlacok().map(|(n, o)| (n, o.0))
        };
        let (velkost, o) = over(&self.sklad.stahovane()).map_err(disk)?;
        if !n.sedi(velkost, &o) {
            self.sklad.zahod();
            return Err("Stiahnutá nová verzia je poškodená, zahodil som ju.".into());
        }
        self.sklad.prijmi_stiahnute().map_err(disk)?;
        self.zmen(|v| {
            (v.zaznam.faza, v.zaznam.ciel) = (Faza::Pripravene, n.cas);
            (v.zaznam.pokusy, v.zaznam.starty, v.zaznam.caka_od) = (0, 0, 0);
            v.zaznam.odklad = None;
            v.stav = Stav::Pripravene;
        });
        Ok(())
    }

    /// Nová verzia čaká na ticho; pamätá si odkedy, aj cez zavretie programu.
    fn cakam(&self) {
        self.zmen(|v| {
            let teraz = crate::teraz();
            if v.zaznam.caka_od == 0 || v.zaznam.caka_od > teraz {
                v.zaznam.caka_od = teraz;
            }
            v.stav = Stav::Caka(teraz - v.zaznam.caka_od >= DLHO);
        });
    }

    /// Sťahuje, kým je ticho. `true` = súbor je celý.
    fn cast(&self, n: &Vydanie) -> Result<bool, String> {
        const PRERUSENE: &str = "Sťahovanie novej verzie sa prerušilo. Neskôr bude pokračovať.";
        if !(self.n.ticho)(Naco::Stahovat) {
            return Ok(false);
        }
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.sklad.stahovane())
            .map_err(disk)?;
        let mam = f.metadata().map_err(disk)?.len();
        if mam == n.velkost {
            return Ok(true);
        }
        let mam = if mam > n.velkost { 0 } else { mam };
        let znacka = vydanie::znacka(self.v().zaznam.skuska);
        let c = self.n.zdroj.velky(znacka, &vydanie::instalator(&n.verzia), mam).map_err(|_| PRERUSENE)?;
        let mut je = if c.od == mam { mam } else { 0 };
        f.set_len(je).map_err(disk)?;
        f.seek(SeekFrom::Start(je)).map_err(disk)?;
        // server nikdy nedostane viac miesta, než sľubuje podpísané vydanie
        let mut telo = c.telo.take(n.velkost - je);
        let (mut kus, od, zaciatok) = (vec![0u8; KUS], Instant::now(), je);
        while je < n.velkost {
            self.stav(Stav::Stahuje((je * 100 / n.velkost) as u8));
            if !(self.n.ticho)(Naco::Stahovat) {
                return Ok(false);
            }
            let k = match telo.read(&mut kus) {
                Ok(0) | Err(_) => return Err(PRERUSENE.into()),
                Ok(k) => k,
            };
            f.write_all(&kus[..k]).map_err(disk)?;
            je += k as u64;
            let ma_byt = Duration::from_millis((je - zaciatok) * 1000 / self.n.casy.rychlost.max(1));
            std::thread::sleep(ma_byt.saturating_sub(od.elapsed()));
        }
        f.sync_all().map_err(disk)?;
        Ok(true)
    }

    // ---- inštalácia ----

    /// Urobí kópiu programu a spustí ju ako strážcu.
    fn spusti_strazcu(self: &Arc<Self>, ako: Ako) -> Result<(), Nespusteny> {
        let chyba = |_| Nespusteny::Zablokovany;
        let mut z = self.v().zaznam.clone();
        if matches!(ako, Ako::Vrat | Ako::VratSam) {
            z.ciel = self.n.verzia.cas;
        } else {
            z.predosla = Some(strazca::odloz_program(&self.n.exe, self.n.verzia.cas).map_err(chyba)?);
        }
        z.uloz(&self.sklad.koren).map_err(chyba)?;
        zmaz(&self.sklad.ziadost());
        let v = strazca::spusti_strazcu(&self.kopia(), ako);
        let mut vnutro = self.v();
        match v {
            Ok(strazca) => {
                vnutro.odovzdane = true;
                drop(vnutro);
                let s = self.clone();
                std::thread::spawn(move || s.ked_to_vzda(strazca));
                return Ok(());
            }
            // späť, čo bolo; kópia ostáva, ak ju antivírus nechal
            Err(_) if matches!(ako, Ako::Vrat | Ako::VratSam) => {
                let _ = vnutro.zaznam.uloz(&self.sklad.koren);
            }
            Err(_) => vnutro.zaznam = z,
        }
        v.map(drop)
    }

    /// Strážca skončil, a tento program ešte beží: nezavrel sa včas a nič sa nenainštalovalo.
    fn ked_to_vzda(&self, mut strazca: std::process::Child) {
        let _ = strazca.wait();
        self.zmen(|v| {
            v.odovzdane = false;
            v.zaznam.vysledok = Some(Vysledok::Nepodarilo);
            v.stav = if self.pripravena(&v.zaznam).is_some() { Stav::Pripravene } else { Stav::Necinne };
            // strážcovi sa záznam mohol upraviť, platí zasa náš
            let _ = v.zaznam.uloz(&self.sklad.koren);
        });
    }

    fn nevyslo(&self, e: &Nespusteny) -> String {
        match e {
            Nespusteny::Zablokovany => ZABLOKOVANE.into(),
            Nespusteny::Odmietol(_) => {
                "Stiahnutá nová verzia neprešla kontrolou, preto som ju nenainštaloval.".into()
            }
        }
    }
}

fn slucka(s: &Spolocne, prijmi: &Receiver<Uloha>) {
    s.prevezmi();
    if s.n.verzia.cas == 0 {
        return;
    }
    #[cfg(windows)]
    crate::win::na_pozadi();
    let mut dalsia = Instant::now() + s.n.casy.po_spusteni;
    let mut chyb = 0u32;
    loop {
        let (zapnute, naposledy, faza) = {
            let v = s.v();
            (v.zaznam.zapnute, v.zaznam.kontrola, v.zaznam.faza)
        };
        // po chybe a pri nedokončenom stiahnutí sa na ďalší deň nečaká; čas počítača sa mohol aj vrátiť
        let teraz = crate::teraz();
        let hned = chyb > 0 || naposledy > teraz || faza == Faza::Ziadna && s.sklad.vydanie().exists();
        let o_den = if hned { 0 } else { (naposledy + DEN).saturating_sub(teraz) };
        let cakaj = dalsia.saturating_duration_since(Instant::now()).max(Duration::from_secs(o_den));
        // dlhšie ako hodinu sa nespí naraz: počítač mohol byť uspatý
        let naraz = Duration::from_secs(3600);
        let v =
            if zapnute { prijmi.recv_timeout(cakaj.min(naraz)) } else { prijmi.recv().map_err(Into::into) };
        let rucne = match v {
            Ok(Uloha::Skontroluj) => true,
            Ok(Uloha::Koniec) | Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) if cakaj > naraz => continue,
            Err(RecvTimeoutError::Timeout) => false,
        };
        if s.skontroluj(rucne).is_ok() {
            (chyb, dalsia) = (0, Instant::now() + ODSTUP);
        } else {
            // počítač sa možno práve prebral a sieť ešte nemá: o 10 minút, 20, 40… najviac o deň
            dalsia = Instant::now() + Duration::from_secs((600u64 << chyb.min(8)).min(DEN));
            chyb += 1;
        }
    }
}

impl Motor {
    /// Pustí aktualizácie. Bez času zostavenia (vývojová verzia) sa na sieť nikdy nejde.
    pub fn spusti(n: Nastavenie) -> Motor {
        let (posli, prijmi) = channel();
        let nainstalovany = crate::nainstalovany(&n.exe);
        // program rozbalený zo ZIP sa do záznamu nainštalovaného nemieša
        let koren = if nainstalovany { n.koren.clone() } else { n.koren.join("bez-instalacie") };
        let vnutro = Vnutro {
            stav: Stav::Necinne,
            zaznam: Zaznam::default(),
            nova: None,
            nas: false,
            zije: false,
            odovzdane: false,
        };
        let s = Arc::new(Spolocne { sklad: Sklad::novy(koren), n, nainstalovany, v: Mutex::new(vnutro) });
        let k = s.clone();
        // bez vlákna by sa program len neaktualizoval
        let _ = std::thread::Builder::new().name("aktualizacie".into()).spawn(move || slucka(&k, &prijmi));
        Motor { s, posli }
    }

    /// Príkaz stránky `{"prikaz":"aktualizacia","urob":…}`.
    pub fn prikaz(&self, j: &Json) -> Result<Odpoved, String> {
        let s = &self.s;
        let ano = || j.kluc("ano").and_then(Json::logicka).ok_or("chýba „ano“");
        let urob = j.kluc("urob").and_then(Json::text).unwrap_or_default();
        if !matches!(urob.as_str(), "" | "stav") && !s.v().nas {
            return Err("Aktualizácia ešte dobieha, skús to o chvíľu.".into());
        }
        match urob.as_str() {
            "" | "stav" => {}
            "skontroluj" => self.skontroluj(),
            "zapnute" => {
                let ano = ano()?;
                s.zmen(|v| v.zaznam.zapnute = ano);
                if ano {
                    self.skontroluj();
                }
            }
            "skusobne" => {
                let ano = ano()?;
                s.zmen(|v| v.zaznam.skuska = ano);
                self.skontroluj();
            }
            "precitane" => s.zmen(|v| v.zaznam.vysledok = None),
            "nainstaluj" => {
                if s.v().stav != Stav::Pripravene {
                    return Err("Nová verzia ešte nie je pripravená.".into());
                }
                return self.odovzdaj(Ako::Okno);
            }
            "vrat" => {
                if s.da_sa_vratit(&s.v().zaznam).is_none() {
                    return Err("Predošlá verzia v počítači nie je.".into());
                }
                return self.odovzdaj(Ako::Vrat);
            }
            iny => return Err(format!("Neznámy príkaz aktualizácie: {iny}")),
        }
        let j = s.json(&s.v());
        Ok(Odpoved::Stav(j))
    }

    fn skontroluj(&self) {
        if !matches!(self.s.v().stav, Stav::Kontroluje | Stav::Stahuje(_) | Stav::Caka(_)) {
            let _ = self.posli.send(Uloha::Skontroluj);
        }
    }

    fn odovzdaj(&self, ako: Ako) -> Result<Odpoved, String> {
        let s = &self.s;
        if !(s.n.ticho)(Naco::Zavriet) {
            return Err("Najprv zastav prehrávanie a sťahovanie.".into());
        }
        let pred = s.v().stav.clone();
        if pred == Stav::Instaluje {
            return Err("Aktualizácia už beží.".into());
        }
        s.stav(Stav::Instaluje);
        match s.spusti_strazcu(ako) {
            Ok(()) => Ok(Odpoved::Zavri),
            Err(e) => {
                s.zmen(|v| v.stav = pred);
                // nesediaci súbor sa už nepoužije, stiahne sa nový
                if matches!(e, Nespusteny::Odmietol(_)) && ako == Ako::Okno {
                    s.sklad.zahod();
                    s.zmen(|v| {
                        v.zaznam.ukonci_fazu();
                        v.stav = Stav::Necinne;
                    });
                }
                Err(s.nevyslo(&e))
            }
        }
    }

    /// Nová verzia naozaj beží (stránka sa načítala a pýta sa). Strážca na to čaká; po skúške bez okna sa tým prvé
    /// skutočné spustenie uzavrie.
    pub fn zijem(&self) {
        let s = &self.s;
        potvrd(&s.sklad, s.n.verzia.cas);
        s.zmen(|v| {
            v.zije = true;
            v.uzavri_prve_spustenie();
        });
    }

    /// Program sa zavrel. Pripravená verzia sa nainštaluje teraz, ak ju človek nevypol a počítač sa nevypína.
    pub fn pri_zavreti(&self) {
        let _ = self.posli.send(Uloha::Koniec);
        let s = &self.s;
        let smie = {
            let v = s.v();
            v.nas
                && !v.odovzdane
                && v.stav == Stav::Pripravene
                && v.zaznam.zapnute
                && v.zaznam.pokusy < POKUSOV
        };
        if !smie || strazca::vypina_sa() {
            return;
        }
        s.v().stav = Stav::Instaluje;
        match s.spusti_strazcu(Ako::Ticho) {
            Ok(()) => {}
            Err(Nespusteny::Zablokovany) => s.zmen(|v| {
                v.zaznam.pokusy += 1;
                v.zaznam.vysledok = Some(Vysledok::Zablokovane);
            }),
            Err(Nespusteny::Odmietol(_)) => {
                s.sklad.zahod();
                s.zmen(|v| v.zaznam.ukonci_fazu());
            }
        }
        // kto program medzitým otváral, čakal na strážcu; ten nebeží, tak ho otvorí tento
        if !s.v().odovzdane && s.sklad.ziadost().exists() {
            zmaz(&s.sklad.ziadost());
            strazca::otvor_program(&s.n.exe);
        }
    }
}

/// Zapíše, že verzia s časom `cas` beží – len keď na to strážca čaká.
pub fn potvrd(sklad: &Sklad, cas: u64) {
    if sklad.prebieha() {
        let _ = zapis(&sklad.zije(), format!("{cas}\n").as_bytes());
    }
}

/// Čo má program urobiť hneď po spustení, ešte pred oknom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zaciatok {
    Pokracuj,
    /// inštaluje sa; program sa o chvíľu otvorí sám
    Skonci,
}

/// Beží strážca? Ak áno, zapíše, že človek chce program; strážca ho po inštalácii otvorí.
pub fn instaluje_sa(koren: &Path) -> bool {
    let sklad = Sklad::novy(koren.to_path_buf());
    let ano = sklad.prebieha();
    if ano {
        let _ = zapis(&sklad.ziadost(), b"ano\n");
    }
    ano
}

/// Volá sa pred oknom pri obyčajnom spustení. Kým beží strážca, program sa neotvorí – inak by ho inštalátor zavrel
/// alebo by sa nedal prepísať. Nová verzia, ktorá sa opakovane spustila a nikdy nenabehla, sa vráti.
pub fn zaciatok(koren: &Path, exe: &Path, cas: u64) -> Zaciatok {
    if instaluje_sa(koren) {
        return Zaciatok::Skonci;
    }
    if !crate::nainstalovany(exe) {
        return Zaciatok::Pokracuj;
    }
    let pred = Zaznam::nacitaj(koren);
    let mut z = pred.clone();
    let co = z.pri_spusteni(cas);
    if z != pred {
        let _ = z.uloz(koren);
    }
    if co == PriSpusteni::Vrat && strazca::spusti_strazcu(&exe.with_file_name(KOPIA), Ako::VratSam).is_ok() {
        return Zaciatok::Skonci;
    }
    Zaciatok::Pokracuj
}

#[cfg(test)]
mod skusky;

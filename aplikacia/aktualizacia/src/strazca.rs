// SPDX-License-Identifier: Apache-2.0
//! **Strážca aktualizácie** – kópia doterajšej verzie ([`crate::KOPIA`]), ktorá ju dokončí, keď program skončí.
//!
//! Poradie: zámok → znova podpisy, vek, veľkosť a BLAKE3 inštalátora, ktorý odteraz drží zamknutý → „pripravený“ →
//! koniec programu → kópia nastavení → inštalátor → skúška novej verzie → potvrdenie, alebo návrat. Kým nepovie
//! „pripravený“, program beží ďalej a človek vidí, prečo sa nedalo.
//!
//! Strážca nemá okno. Nič nečíta z iných programov; že program skončil, spozná podľa zavretej rúry, ktorú od neho má.

use crate::sklad::{self, Sklad, Zamknuty, zmaz};
use crate::zaloha;
use crate::zaznam::{Faza, ODKLAD, POKUSOV, Predosla, Vysledok, Zaznam};
use crate::{KOPIA, OKNO, PARAMETER, PROGRAM, SKUSKA};
use orchidea_kryptografia::dvojpodpis::VerejneKluce;
use sklenik_korene::vydanie_windows::{self as vydanie, Posudok, Program, Vydanie};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

const PRIPRAVENY: &str = "pripraveny";
/// Overenie aj so spustením kópie (antivírus si nový program najprv prezrie).
const NA_PRIPRAVU: Duration = Duration::from_secs(30);
const NA_KONIEC_PROGRAMU: Duration = Duration::from_secs(60);
const NA_UVOLNENIE: Duration = Duration::from_secs(15);
const NA_INSTALACIU: Duration = Duration::from_secs(300);
/// Kým nová verzia nepotvrdí, že žije. Prvé spustenie po inštalácii býva na starom disku dlhé.
const NA_POTVRDENIE: Duration = Duration::from_secs(180);
const KROK: Duration = Duration::from_millis(200);

/// Čo má strážca urobiť.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ako {
    /// nainštalovať a program znova otvoriť („Nainštalovať teraz“)
    Okno,
    /// nainštalovať po zavretí programu; okno sa neotvorí, nová verzia sa vyskúša bez neho
    Ticho,
    /// človek chce predošlú verziu
    Vrat,
    /// nová verzia opakovane nenabehla
    VratSam,
}

const AKO: [(&str, Ako); 4] =
    [("dokonci", Ako::Okno), ("dokonci-ticho", Ako::Ticho), ("vrat", Ako::Vrat), ("vrat-sam", Ako::VratSam)];

impl Ako {
    pub fn slovo(self) -> &'static str {
        AKO.iter().find(|a| a.1 == self).map_or("", |a| a.0)
    }

    pub fn zo_slova(t: &str) -> Option<Ako> {
        AKO.iter().find(|a| a.0 == t).map(|a| a.1)
    }
}

/// Spustený program.
pub trait Beh {
    /// Kód skončeného programu (`-1` = neznámy).
    fn skoncil(&mut self) -> Option<i32>;
    fn ukonci(&mut self);
}

/// Čo strážca potrebuje od počítača (skúšky majú vymyslený).
pub trait Pocitac {
    fn spi(&mut self, d: Duration);
    fn vypina_sa(&self) -> bool;
    /// Nebeží program z tohto súboru a dá sa prepísať?
    fn volny(&mut self, exe: &Path) -> bool;
    fn instaluj(&mut self, instalator: &Path, kam: &Path) -> Result<Box<dyn Beh>, String>;
    fn spusti(&mut self, exe: &Path, arg: &[&str]) -> Result<Box<dyn Beh>, String>;
}

/// Kde čo je.
#[derive(Debug, Clone)]
pub struct Miesta {
    pub sklad: Sklad,
    /// priečinok inštalácie
    pub program: PathBuf,
    /// priečinok nastavení programu
    pub nastavenia: PathBuf,
}

impl Miesta {
    pub fn exe(&self) -> PathBuf {
        self.program.join(PROGRAM)
    }

    pub fn kopia(&self) -> PathBuf {
        self.program.join(KOPIA)
    }
}

/// Overené a zamknuté: to, čo sa spustí.
#[derive(Debug)]
pub struct Pripravene {
    vydanie: Option<Vydanie>,
    instalator: Option<Zamknuty>,
    zaznam: Zaznam,
}

pub struct Strazca<'a> {
    pub miesta: Miesta,
    /// čas zostavenia tejto (doterajšej) verzie
    pub cas: u64,
    pub kluce: &'a VerejneKluce<'a>,
    pub pocitac: &'a mut dyn Pocitac,
}

impl std::fmt::Debug for Strazca<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Strazca({:?}, {})", self.miesta, self.cas)
    }
}

/// Ako sa skončila skúška novej verzie.
#[derive(Debug, PartialEq, Eq)]
enum Skuska {
    Zije,
    /// beží, ale je to iná verzia – inštalátor program nevymenil
    Ina,
    /// človek okno zavrel skôr, než sa potvrdilo
    Zavrete,
    Nenabehla,
}

impl Strazca<'_> {
    /// Všetko, čo sa dá overiť, kým program ešte beží.
    pub fn priprav(&self, ako: Ako) -> Result<Pripravene, String> {
        let s = &self.miesta.sklad;
        let zaznam = Zaznam::nacitaj(&s.koren);
        self.over_kopiu(&zaznam)?;
        if matches!(ako, Ako::Vrat | Ako::VratSam) {
            return Ok(Pripravene { vydanie: None, instalator: None, zaznam });
        }
        let subor = std::fs::read(s.vydanie()).map_err(|_| "stiahnuté vydanie chýba")?;
        let najvyssi = zaznam.najvyssi_pre_kanal();
        let p = Program { cas: self.cas, skuska: zaznam.skuska, najvyssi, zlyhane: &zaznam.zlyhane };
        let v = match vydanie::posud(&subor, self.kluce, &p) {
            Posudok::Nova(v) => v,
            Posudok::Rucne(_) => return Err("na túto verziu sa nedá prejsť priamo".into()),
            Posudok::Nic(e) => return Err(e.into()),
            Posudok::Odmietnute(e) => return Err(e),
        };
        let instalator = s.over_instalator(&v)?;
        Ok(Pripravene { vydanie: Some(v), instalator: Some(instalator), zaznam })
    }

    /// Kópia, z ktorej sa vracia, musí byť presne tá, ktorú urobil program.
    fn over_kopiu(&self, z: &Zaznam) -> Result<(), String> {
        let p = z.predosla.as_ref().filter(|p| p.cas == self.cas).ok_or("predošlá verzia nie je odložená")?;
        let o = Zamknuty::otvor(&self.miesta.kopia()).and_then(|mut k| k.odtlacok());
        if o.is_ok_and(|o| o.1 == p.blake3) {
            Ok(())
        } else {
            Err("odložená predošlá verzia nesedí".into())
        }
    }

    /// Program už skončil.
    pub fn vykonaj(&mut self, ako: Ako, p: Pripravene) {
        let Pripravene { vydanie, instalator, mut zaznam } = p;
        let s = self.miesta.sklad.clone();
        let okno = match (vydanie, instalator) {
            (Some(v), Some(i)) => self.aktualizuj(ako, &v, i, &mut zaznam),
            _ => self.navrat(ako, &mut zaznam),
        };
        let _ = zaznam.uloz(&s.koren);
        // kto si program medzitým otvoril, dostane ho teraz
        let ziadost = s.ziadost().exists();
        zmaz(&s.ziadost());
        if (okno || ziadost) && !self.pocitac.vypina_sa() {
            let _ = self.pocitac.spusti(&self.miesta.exe(), &[PARAMETER, OKNO]);
        }
    }

    fn pockaj_na_volny(&mut self) -> bool {
        let exe = self.miesta.exe();
        for _ in 0..=NA_UVOLNENIE.as_millis() / KROK.as_millis() {
            if self.pocitac.volny(&exe) {
                return true;
            }
            self.pocitac.spi(KROK);
        }
        false
    }

    /// Vráti, či treba program otvoriť.
    fn aktualizuj(&mut self, ako: Ako, v: &Vydanie, mut i: Zamknuty, z: &mut Zaznam) -> bool {
        let (s, exe, okno) = (self.miesta.sklad.clone(), self.miesta.exe(), ako == Ako::Okno);
        // otvorené okno zberača alebo druhý program: inštalátor by ich násilne zavrel, radšej nabudúce
        if self.pocitac.vypina_sa() || !self.pockaj_na_volny() {
            return okno;
        }
        (z.faza, z.ciel) = (Faza::Instaluje, v.cas);
        z.pokusy = z.pokusy.saturating_add(1);
        let odlozene = zaloha::odloz(&self.miesta.nastavenia, &s.nastavenia()).is_ok();
        if !odlozene || z.uloz(&s.koren).is_err() {
            // plný disk alebo zamknutý súbor: verzia za to nemôže, pokus sa neráta
            z.pokusy -= 1;
            return self.nepodarilo(z, okno);
        }
        // tesne pred spustením ešte raz, ten istý otvorený súbor
        if i.over(v).is_err() {
            return self.nepodarilo(z, okno);
        }
        zmaz(&s.zije());
        let kod = match self.pocitac.instaluj(&s.instalator(), &self.miesta.program) {
            Ok(mut b) => self.pockaj_na_koniec(&mut *b, NA_INSTALACIU),
            Err(_) => None,
        };
        drop(i);
        if kod != Some(0) {
            self.vrat_program_ak_treba(z);
            return self.nepodarilo(z, okno);
        }
        z.faza = Faza::Skusa;
        let _ = z.uloz(&s.koren);
        let druh = if okno { OKNO } else { SKUSKA };
        let vysledok = match self.pocitac.spusti(&exe, &[PARAMETER, druh]) {
            Ok(mut b) => self.skusaj(&mut *b, okno, v.cas),
            Err(_) => Skuska::Nenabehla,
        };
        zmaz(&s.zije());
        let _ = std::fs::remove_dir_all(s.skuska());
        match vysledok {
            Skuska::Zije if okno => {
                z.ukonci_fazu();
                z.vysledok = Some(Vysledok::Aktualizovane);
                s.zahod();
                false
            }
            // skutočné okno s nastaveniami používateľa ešte len príde
            Skuska::Zije | Skuska::Zavrete => {
                (z.faza, z.starty) = (Faza::PrveSpustenie, 0);
                z.vysledok = Some(Vysledok::Aktualizovane);
                s.zahod();
                false
            }
            Skuska::Ina => {
                self.nepodarilo(z, okno);
                false
            }
            Skuska::Nenabehla => {
                self.vrat_predoslu(z, v.cas, true);
                s.zahod();
                okno
            }
        }
    }

    /// Inštalátor nič nezmenil; verzia za to nemusí môcť, preto sa skúsi znova. Po niekoľkých pokusoch až o pár dní.
    fn nepodarilo(&mut self, z: &mut Zaznam, okno: bool) -> bool {
        z.faza = Faza::Pripravene;
        z.vysledok = Some(Vysledok::Nepodarilo);
        if z.pokusy >= POKUSOV {
            z.odklad = Some((z.ciel, crate::teraz() + ODKLAD));
            z.ukonci_fazu();
            self.miesta.sklad.zahod();
        }
        okno
    }

    fn pockaj_na_koniec(&mut self, b: &mut dyn Beh, najviac: Duration) -> Option<i32> {
        for _ in 0..=najviac.as_millis() / KROK.as_millis() {
            if let Some(k) = b.skoncil() {
                return Some(k);
            }
            self.pocitac.spi(KROK);
        }
        b.ukonci();
        None
    }

    fn skusaj(&mut self, b: &mut dyn Beh, okno: bool, cas: u64) -> Skuska {
        let zije = self.miesta.sklad.zije();
        for _ in 0..=NA_POTVRDENIE.as_millis() / KROK.as_millis() {
            let skoncil = b.skoncil();
            let kto = std::fs::read_to_string(&zije).ok().and_then(|t| t.trim().parse::<u64>().ok());
            match (kto, skoncil) {
                (Some(k), _) => {
                    if !okno {
                        // skúška bez okna sa po potvrdení zavrie sama
                        self.pockaj_na_koniec(b, Duration::from_secs(20));
                    }
                    return if k == cas { Skuska::Zije } else { Skuska::Ina };
                }
                (None, Some(0)) if okno => return Skuska::Zavrete,
                (None, Some(_)) => return Skuska::Nenabehla,
                (None, None) => self.pocitac.spi(KROK),
            }
        }
        b.ukonci();
        Skuska::Nenabehla
    }

    fn navrat(&mut self, ako: Ako, z: &mut Zaznam) -> bool {
        if self.pocitac.vypina_sa() || !self.pockaj_na_volny() {
            return true;
        }
        // zlyhaný návrat niečo držalo; program sa aj tak otvorí a povie to
        // cieľ je verzia, z ktorej sa odchádza – zapísala ho ona sama. Nastavenia, ktoré si človek v novej verzii menil,
        // sa pri jeho návrate neprepíšu.
        self.vrat_predoslu(z, z.ciel, ako == Ako::VratSam);
        self.miesta.sklad.zahod();
        true
    }

    /// Vráti program, zlú verziu zakáže a pri samočinnom návrate (`sam`) vráti aj nastavenia spred nej. Keď sa program
    /// vrátiť nedá, samočinný návrat ostane rozrobený a skúsi sa pri ďalšom spustení.
    fn vrat_predoslu(&mut self, z: &mut Zaznam, zla: u64, sam: bool) {
        self.pocitac.spi(KROK);
        let vratene = self.vrat_program();
        z.ukonci_fazu();
        if !vratene {
            z.vysledok = Some(Vysledok::Nevratene);
            if sam {
                z.zakaz(zla);
                (z.faza, z.ciel, z.starty) = (Faza::PrveSpustenie, zla, POKUSOV);
            }
            return;
        }
        z.zakaz(zla);
        z.vysledok = Some(if sam { Vysledok::Vratene } else { Vysledok::VrateneClovekom });
        let s = &self.miesta.sklad;
        // čo zapísala nová verzia, sa nestratí
        let odlozene = zaloha::odloz(&self.miesta.nastavenia, &s.nastavenia_novsie()).is_ok();
        if sam && odlozene {
            let _ = zaloha::vrat(&s.nastavenia(), &self.miesta.nastavenia);
        }
    }

    fn vrat_program_ak_treba(&mut self, z: &Zaznam) {
        let dnes = Zamknuty::otvor(&self.miesta.exe()).and_then(|mut e| e.odtlacok());
        if dnes.ok().map(|d| d.1) != z.predosla.as_ref().map(|p| p.blake3) {
            self.vrat_program();
        }
    }

    /// Predošlý program späť na miesto; `false` = ani po pol minúte sa to nedalo.
    fn vrat_program(&mut self) -> bool {
        let (kopia, exe) = (self.miesta.kopia(), self.miesta.exe());
        for _ in 0..150 {
            // na plnom disku sa kópia vedľa nezmestí, vtedy priamo cez zlú verziu
            if sklad::kopia_programu(&kopia, &exe).is_ok() || std::fs::copy(&kopia, &exe).is_ok() {
                return true;
            }
            self.pocitac.spi(KROK);
        }
        false
    }
}

// ---- skutočný počítač ----

struct Dieta(Child);

impl Beh for Dieta {
    fn skoncil(&mut self) -> Option<i32> {
        self.0.try_wait().map_or(Some(-1), |k| k.map(|k| k.code().unwrap_or(-1)))
    }

    fn ukonci(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Skutocny;

/// Program bez vstupu a výstupu. Priečinok `v` je pracovný.
fn spusti(exe: &Path, v: &Path, uprav: impl FnOnce(&mut Command)) -> Result<Box<dyn Beh>, String> {
    let mut c = Command::new(exe);
    c.current_dir(v).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    uprav(&mut c);
    c.spawn().map(|d| Box::new(Dieta(d)) as Box<dyn Beh>).map_err(|e| e.to_string())
}

/// Parametre inštalátora: bez otázok, aktualizácia (nezakladá znova zmazané odkazy), priečinok – ten musí byť posledný
/// a bez úvodzoviek, aj keď má medzery.
fn parametre(kam: &Path) -> [OsString; 3] {
    let mut d = OsString::from("/D=");
    d.push(kam);
    ["/S".into(), "/UPDATE".into(), d]
}

impl Pocitac for Skutocny {
    fn spi(&mut self, d: Duration) {
        std::thread::sleep(d);
    }

    fn vypina_sa(&self) -> bool {
        vypina_sa()
    }

    fn volny(&mut self, exe: &Path) -> bool {
        let mut m = std::fs::OpenOptions::new();
        m.write(true);
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut m, 0);
        m.open(exe).is_ok()
    }

    fn instaluj(&mut self, instalator: &Path, kam: &Path) -> Result<Box<dyn Beh>, String> {
        let v = instalator.parent().ok_or("zlá cesta")?;
        spusti(instalator, v, |c| {
            #[cfg(windows)]
            for p in parametre(kam) {
                std::os::windows::process::CommandExt::raw_arg(c, p);
            }
            #[cfg(not(windows))]
            c.args(parametre(kam));
        })
    }

    fn spusti(&mut self, exe: &Path, arg: &[&str]) -> Result<Box<dyn Beh>, String> {
        let v = exe.parent().ok_or("zlá cesta")?;
        spusti(exe, v, |c| {
            c.args(arg);
        })
    }
}

/// Vypína sa počítač?
pub(crate) fn vypina_sa() -> bool {
    #[cfg(windows)]
    return crate::win::vypina_sa();
    #[cfg(not(windows))]
    false
}

/// Strážca ako samostatný program: `ORCHIDEA-aktualizacia.exe --aktualizacia <čo>`. Okno dáva vždy [`crate::KLUCE`].
pub fn hlavny(ako: Ako, miesta: Miesta, cas: u64, kluce: &VerejneKluce<'_>) {
    let mut von = std::io::stdout();
    let mut povedz = |t: &str| drop(writeln!(von, "{t}").and_then(|()| von.flush()));
    let zamok = match miesta.sklad.zaloz().and_then(|()| miesta.sklad.zamkni()) {
        Ok(Some(z)) => z,
        _ => return povedz("aktualizácia už beží"),
    };
    // spustiť sa smie len ako kópia vedľa programu
    if std::env::current_exe().ok().as_deref().and_then(Path::file_name) != Some(KOPIA.as_ref()) {
        return povedz("toto nie je kópia programu");
    }
    let mut pocitac = Skutocny;
    let mut s = Strazca { miesta, cas, kluce, pocitac: &mut pocitac };
    let p = match s.priprav(ako) {
        Ok(p) => p,
        Err(e) => return povedz(&e),
    };
    povedz(PRIPRAVENY);
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = std::io::stdin().read_to_end(&mut Vec::new());
        let _ = tx.send(());
    });
    if rx.recv_timeout(NA_KONIEC_PROGRAMU).is_ok() {
        s.vykonaj(ako, p);
    }
    drop(zamok);
}

/// Prečo sa strážca nerozbehol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Nespusteny {
    /// kópia sa nedala urobiť alebo spustiť, alebo hneď skončila – typicky antivírus
    Zablokovany,
    /// strážca odmietol (podpis, súbor, zámok)
    Odmietol(String),
}

/// Spustí kópiu programu ako strážcu a počká, kým všetko overí. Po úspechu musí program skončiť – strážca čaká na to,
/// že sa zavrie rúra, ktorú tento proces drží až do konca. Vrátený proces skončí skôr ako tento, len keď to strážca
/// vzdal.
pub fn spusti_strazcu(kopia: &Path, ako: Ako) -> Result<Child, Nespusteny> {
    let v = kopia.parent().ok_or(Nespusteny::Zablokovany)?;
    let mut d = Command::new(kopia)
        .args([PARAMETER, ako.slovo()])
        .current_dir(v)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Nespusteny::Zablokovany)?;
    let (tx, rx) = channel();
    if let Some(von) = d.stdout.take() {
        std::thread::spawn(move || {
            let mut r = String::new();
            let _ = BufReader::new(von).read_line(&mut r);
            let _ = tx.send(r);
        });
    }
    let od = Instant::now();
    match rx.recv_timeout(NA_PRIPRAVU).unwrap_or_default().trim() {
        PRIPRAVENY => {
            std::mem::forget(d.stdin.take());
            Ok(d)
        }
        t => {
            let _ = d.kill();
            let _ = d.wait();
            Err(if t.is_empty() || od.elapsed() >= NA_PRIPRAVU {
                Nespusteny::Zablokovany
            } else {
                Nespusteny::Odmietol(t.into())
            })
        }
    }
}

/// Otvorí program ako po dvojkliku.
pub(crate) fn otvor_program(exe: &Path) {
    if let Some(v) = exe.parent() {
        let _ = spusti(exe, v, |_| {});
    }
}

/// Pred spustením strážcu: kópia bežiaceho programu vedľa neho.
pub(crate) fn odloz_program(exe: &Path, cas: u64) -> std::io::Result<Predosla> {
    Ok(Predosla { cas, blake3: sklad::kopia_programu(exe, &exe.with_file_name(KOPIA))? })
}

#[cfg(test)]
mod skusky;

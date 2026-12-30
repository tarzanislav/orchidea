//! **Stiahnuté súbory a ich orezanie** (vlastník 30. 12. 2026): trvalý zoznam toho, čo program stiahol, a strih
//! začiatku a konca bez zmeny kvality ([`lyra_stiahnutie::strih`]).
//!
//! - Zoznam je v `stiahnute-subory.txt` v priečinku programu. Súbory stiahnuté skôr, než zoznam vznikol, sa doň
//!   doplnia z priečinka na sťahovanie; berú sa len tie, ktoré zapísala ORCHIDEA.
//! - Orezaný súbor vzniká vedľa pôvodného s koncovkou [`NOVY`]. **Pôvodný sa zmaže, až keď to človek potvrdí**
//!   ([`Stiahnute::dobre`]); dovtedy sa dá všetko vrátiť ([`Stiahnute::inak`]).
//! - Výmena je bezpečná aj pri výpadku prúdu: pôvodný sa najprv premenuje, na jeho miesto príde nový a až potom sa
//!   pôvodný zmaže. Nedokončená výmena sa dokončí alebo vráti pri štarte.

use crate::pamat::{riadok_textom, riadok_z_textu, vymen};
use lyra_stiahnutie::strih::{self, Podrobnosti, Priebeh, Usek};
use orchidea_media::zdroj::SuborovyZdroj;
use std::cell::Cell;
use std::io::{ErrorKind, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

const SUBOR: &str = "stiahnute-subory.txt";
const HLAVICKA: &str = "ORCHIDEA-STIAHNUTE 1";
/// Koncovka hotového orezaného súboru, ktorý čaká na potvrdenie, a toho, ktorý sa práve píše.
const NOVY: &str = "orezany.mkv";
const PISE_SA: &str = "orezava-sa";
/// Pôvodný súbor počas výmeny.
const ODLOZENY: &str = "povodny";
/// Do takej hĺbky sa prehľadá priečinok (séria je o dve úrovne nižšie).
const HLBKA: u32 = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Polozka {
    /// stále číslo podľa cesty k súboru
    pub id: u64,
    pub subor: PathBuf,
    pub nazov: String,
    pub stanica: Option<String>,
    /// začiatok relácie (UTC)
    pub od: Option<i64>,
    /// kedy sa stiahla (UTC)
    pub kedy: i64,
    pub trvanie_ms: i64,
    pub orezany: bool,
    /// človek ju zo zoznamu odobral; súbor na disku ostal
    pub skryta: bool,
    /// orezaný súbor čaká na potvrdenie: jeho dĺžka
    pub novy_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum StavStrihu {
    #[default]
    Nic,
    /// hotová časť v tisícinách
    Reze(u32),
    /// čaká na potvrdenie
    Hotovo,
    Chyba(String),
}

struct Beh {
    id: u64,
    priebeh: Arc<Priebeh>,
    vlakno: JoinHandle<()>,
}

#[derive(Default)]
struct Spolocne {
    polozky: Vec<Polozka>,
    chyby: Vec<(u64, String)>,
    zmena: bool,
}

pub struct Stiahnute {
    priecinok: PathBuf,
    spolocne: Arc<Mutex<Spolocne>>,
    zobud: Arc<dyn Fn() + Send + Sync>,
    beh: Option<Beh>,
    posledne_promile: u32,
}

fn zamkni(s: &Mutex<Spolocne>) -> MutexGuard<'_, Spolocne> {
    s.lock().unwrap_or_else(PoisonError::into_inner)
}

fn id(subor: &Path) -> u64 {
    // po častiach: `a/b` a `a\b` sú vo Windows ten istý súbor
    let casti: Vec<_> = subor.components().map(|c| c.as_os_str().to_string_lossy()).collect();
    // stránka číta čísla ako desatinné, presné sú do 2^53
    lyra_stiahnutie::plan::fnv1a(casti.join("/").as_bytes()) >> 11
}

/// `film.mkv` → `film.<koncovka>`
fn vedla(subor: &Path, koncovka: &str) -> PathBuf {
    subor.with_extension(koncovka)
}

fn chyba_suboru(e: &std::io::Error) -> String {
    match e.kind() {
        ErrorKind::StorageFull => "Na disku nie je dosť miesta.".into(),
        ErrorKind::NotFound => "Súbor sa nenašiel. Bol presunutý alebo zmazaný.".into(),
        ErrorKind::PermissionDenied => "Súbor teraz používa iný program. Zatvor ho a skús znova.".into(),
        _ => format!("Súbor sa nepodarilo zapísať ({e})."),
    }
}

fn do_riadka(p: &Polozka) -> String {
    let ano = |a: bool| String::from(if a { "1" } else { "" });
    riadok_textom(&[
        p.subor.to_string_lossy().into_owned(),
        p.nazov.clone(),
        p.stanica.clone().unwrap_or_default(),
        p.od.map_or(String::new(), |n| n.to_string()),
        p.kedy.to_string(),
        p.trvanie_ms.to_string(),
        ano(p.orezany),
        ano(p.skryta),
        p.novy_ms.map_or(String::new(), |n| n.to_string()),
    ])
}

fn z_riadka(t: &str) -> Option<Polozka> {
    let r = riadok_z_textu(t);
    let subor = PathBuf::from(r.first().filter(|c| !c.is_empty())?);
    Some(Polozka {
        id: id(&subor),
        subor,
        nazov: r.get(1)?.clone(),
        stanica: r.get(2).filter(|s| !s.is_empty()).cloned(),
        od: r.get(3).and_then(|x| x.parse().ok()),
        kedy: r.get(4)?.parse().ok()?,
        trvanie_ms: r.get(5)?.parse().ok()?,
        orezany: r.get(6).is_some_and(|x| x == "1"),
        skryta: r.get(7).is_some_and(|x| x == "1"),
        novy_ms: r.get(8).and_then(|x| x.parse().ok()),
    })
}

/// Dokončí alebo vráti výmenu, ktorú prerušil koniec programu, a zosúladí záznam so súbormi na disku.
fn dorovnaj(p: &mut Polozka) {
    let (novy, odlozeny) = (vedla(&p.subor, NOVY), vedla(&p.subor, ODLOZENY));
    let _ = std::fs::remove_file(vedla(&p.subor, PISE_SA));
    if odlozeny.is_file() {
        if !p.subor.is_file() {
            // nový na miesto ešte neprišiel
            let _ = std::fs::rename(&odlozeny, &p.subor);
        } else if !novy.is_file() && std::fs::remove_file(&odlozeny).is_ok() {
            (p.trvanie_ms, p.orezany) = (p.novy_ms.unwrap_or(p.trvanie_ms), true);
            p.novy_ms = None;
        }
    }
    if p.novy_ms.is_some() && !novy.is_file() {
        p.novy_ms = None;
    }
}

fn uloz(priecinok: &Path, polozky: &[Polozka]) -> Result<(), String> {
    let mut t = format!("{HLAVICKA}\n");
    polozky.iter().for_each(|p| t += &(do_riadka(p) + "\n"));
    vymen(&priecinok.join(SUBOR), &t).map_err(|e| chyba_suboru(&e))
}

fn otvor(subor: &Path) -> Result<SuborovyZdroj, String> {
    SuborovyZdroj::otvor(subor).map_err(|_| chyba_suboru(&ErrorKind::NotFound.into()))
}

fn podrobnosti(subor: &Path) -> Result<Podrobnosti, String> {
    strih::podrobnosti(otvor(subor)?).map_err(|_| "Tento súbor sa orezať nedá.".into())
}

/// Hotové súbory MKV v priečinku a podpriečinkoch.
fn najdi(p: &Path, hlbka: u32, von: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
        let c = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            if hlbka < HLBKA {
                najdi(&c, hlbka + 1, von);
            }
        } else if c.extension().is_some_and(|x| x == "mkv") && !c.to_string_lossy().ends_with(NOVY) {
            von.push(c);
        }
    }
}

/// Súbor, ktorý si pamätá, prečo zápis zlyhal (chyba strihu nesie len text).
struct Vystup(std::io::BufWriter<std::fs::File>, Rc<Cell<Option<ErrorKind>>>);

impl Vystup {
    fn over<T>(&self, r: std::io::Result<T>) -> std::io::Result<T> {
        r.inspect_err(|e| self.1.set(Some(e.kind())))
    }
}

impl Write for Vystup {
    fn write(&mut self, d: &[u8]) -> std::io::Result<usize> {
        let r = self.0.write(d);
        self.over(r)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let r = self.0.flush();
        self.over(r)
    }
}

impl Seek for Vystup {
    fn seek(&mut self, na: SeekFrom) -> std::io::Result<u64> {
        let r = self.0.seek(na);
        self.over(r)
    }
}

/// Strih do vedľajšieho súboru; hotový dostane meno [`NOVY`] až na konci.
fn orez(subor: &Path, usek: Usek, priebeh: &Priebeh) -> Result<i64, String> {
    let pise = vedla(subor, PISE_SA);
    let vysledok = (|| {
        let vystup = std::fs::File::create(&pise).map_err(|e| chyba_suboru(&e))?;
        let zapis = Rc::new(Cell::new(None));
        let vystup = Vystup(std::io::BufWriter::with_capacity(1 << 20, vystup), zapis.clone());
        let (vystup, s) = strih::strihaj(otvor(subor)?, vystup, &[usek], priebeh).map_err(|_| {
            let nezapisane = zapis.get().map(|k| chyba_suboru(&k.into()));
            nezapisane.unwrap_or_else(|| "Orezanie sa nepodarilo. Pôvodný súbor ostal bez zmeny.".into())
        })?;
        vystup
            .0
            .into_inner()
            .map_err(|e| chyba_suboru(e.error()))?
            .sync_all()
            .map_err(|e| chyba_suboru(&e))?;
        std::fs::rename(&pise, vedla(subor, NOVY)).map_err(|e| chyba_suboru(&e))?;
        Ok(s.trvanie_ms)
    })();
    if vysledok.is_err() {
        let _ = std::fs::remove_file(&pise);
    }
    vysledok
}

impl Stiahnute {
    pub fn nove(priecinok: &Path, zobud: Arc<dyn Fn() + Send + Sync>) -> Stiahnute {
        let text = std::fs::read_to_string(priecinok.join(SUBOR)).unwrap_or_default();
        let mut riadky = text.lines();
        let mut polozky: Vec<_> = match riadky.next() {
            Some(HLAVICKA) => riadky.filter_map(z_riadka).collect(),
            _ => Vec::new(),
        };
        polozky.iter_mut().for_each(dorovnaj);
        Stiahnute {
            priecinok: priecinok.to_path_buf(),
            spolocne: Arc::new(Mutex::new(Spolocne { polozky, ..Spolocne::default() })),
            zobud,
            beh: None,
            posledne_promile: 0,
        }
    }

    /// Práve sa stiahol súbor. Čo zoznam vedel o predošlom súbore na tom istom mieste, už neplatí.
    pub fn pribudol(
        &self,
        subor: PathBuf,
        nazov: &str,
        stanica: Option<&str>,
        od: Option<i64>,
        kedy: i64,
        ms: i64,
    ) {
        let id = id(&subor);
        let mut s = zamkni(&self.spolocne);
        s.polozky.retain(|p| p.id != id);
        s.polozky.push(Polozka {
            id,
            subor,
            nazov: nazov.into(),
            stanica: stanica.map(Into::into),
            od,
            kedy,
            trvanie_ms: ms,
            orezany: false,
            skryta: false,
            novy_ms: None,
        });
        s.zmena = true;
        let _ = uloz(&self.priecinok, &s.polozky);
    }

    /// Na pozadí doplní súbory, ktoré v zozname ešte nie sú. Číta sa z nich len hlavička.
    pub fn prehladaj(&self, kniznica: &Path) {
        let (kniznica, priecinok) = (kniznica.to_path_buf(), self.priecinok.clone());
        let (spolocne, zobud) = (self.spolocne.clone(), self.zobud.clone());
        std::thread::spawn(move || {
            let mut subory = Vec::new();
            najdi(&kniznica, 0, &mut subory);
            let zname: Vec<u64> = zamkni(&spolocne).polozky.iter().map(|p| p.id).collect();
            for subor in subory.into_iter().filter(|c| !zname.contains(&id(c))) {
                let Ok(p) = podrobnosti(&subor) else { continue };
                if !p.nas {
                    continue;
                }
                let kedy = subor.metadata().and_then(|m| m.modified()).ok();
                let kedy = kedy.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
                let meno = subor.file_stem().map(|m| m.to_string_lossy().into_owned());
                let mut s = zamkni(&spolocne);
                if s.polozky.iter().any(|x| x.id == id(&subor)) {
                    continue;
                }
                s.polozky.push(Polozka {
                    id: id(&subor),
                    nazov: p.nazov.or(meno).unwrap_or_default(),
                    stanica: None,
                    od: None,
                    kedy: kedy.map_or(0, |t| t.as_secs() as i64),
                    trvanie_ms: p.trvanie_ms,
                    orezany: false,
                    skryta: false,
                    novy_ms: None,
                    subor,
                });
                s.zmena = true;
                let _ = uloz(&priecinok, &s.polozky);
                drop(s);
                zobud();
            }
        });
    }

    /// Čo človek vidí, od najnovšieho.
    pub fn zoznam(&self) -> Vec<(Polozka, StavStrihu)> {
        let s = zamkni(&self.spolocne);
        let mut v: Vec<_> = (s.polozky.iter().filter(|p| !p.skryta))
            .map(|p| {
                let stav = match &self.beh {
                    Some(b) if b.id == p.id => StavStrihu::Reze(b.priebeh.promile.load(Ordering::Relaxed)),
                    _ if p.novy_ms.is_some() => StavStrihu::Hotovo,
                    _ => (s.chyby.iter().find(|c| c.0 == p.id))
                        .map_or(StavStrihu::Nic, |c| StavStrihu::Chyba(c.1.clone())),
                };
                (p.clone(), stav)
            })
            .collect();
        v.sort_by_key(|(p, _)| std::cmp::Reverse(p.kedy));
        v
    }

    fn polozka(&self, id: u64) -> Result<Polozka, String> {
        let s = zamkni(&self.spolocne);
        s.polozky.iter().find(|p| p.id == id).cloned().ok_or_else(|| "Položka už v zozname nie je.".into())
    }

    fn zmen(&self, id: u64, f: impl FnOnce(&mut Polozka)) -> Result<(), String> {
        let mut s = zamkni(&self.spolocne);
        s.chyby.retain(|c| c.0 != id);
        if let Some(p) = s.polozky.iter_mut().find(|p| p.id == id) {
            f(p);
        }
        s.zmena = true;
        uloz(&self.priecinok, &s.polozky)
    }

    /// Údaje pre editor.
    pub fn podrobnosti(&self, id: u64) -> Result<Podrobnosti, String> {
        podrobnosti(&self.polozka(id)?.subor)
    }

    /// Súbor na prehratie, prípadne ten orezaný, ktorý čaká na potvrdenie.
    pub fn subor(&self, id: u64, novy: bool) -> Result<(Polozka, PathBuf), String> {
        let p = self.polozka(id)?;
        let c = if novy { vedla(&p.subor, NOVY) } else { p.subor.clone() };
        if c.is_file() { Ok((p, c)) } else { Err(chyba_suboru(&ErrorKind::NotFound.into())) }
    }

    /// Začne rezať; naraz len jeden súbor.
    pub fn orez(&mut self, id: u64, usek: Usek) -> Result<(), String> {
        self.dobehol();
        if self.beh.is_some() {
            return Err("Práve sa orezáva iný súbor.".into());
        }
        let p = self.polozka(id)?;
        if usek.od_ms < 0 || usek.do_ms <= usek.od_ms {
            return Err("Koniec musí byť za začiatkom.".into());
        }
        if !p.subor.is_file() {
            return Err(chyba_suboru(&ErrorKind::NotFound.into()));
        }
        let _ = std::fs::remove_file(vedla(&p.subor, NOVY));
        self.zmen(id, |p| p.novy_ms = None)?;
        let priebeh = Arc::new(Priebeh::default());
        let (spolocne, zobud, priecinok) =
            (self.spolocne.clone(), self.zobud.clone(), self.priecinok.clone());
        let vlakno = std::thread::spawn({
            let priebeh = priebeh.clone();
            move || {
                let r = orez(&p.subor, usek, &priebeh);
                let mut s = zamkni(&spolocne);
                match r {
                    Ok(ms) => {
                        if let Some(p) = s.polozky.iter_mut().find(|p| p.id == id) {
                            p.novy_ms = Some(ms);
                        }
                        let _ = uloz(&priecinok, &s.polozky);
                    }
                    Err(e) if !priebeh.zrusit.load(Ordering::Relaxed) => s.chyby.push((id, e)),
                    Err(_) => {}
                }
                s.zmena = true;
                drop(s);
                zobud();
            }
        });
        self.beh = Some(Beh { id, priebeh, vlakno });
        Ok(())
    }

    fn dobehol(&mut self) {
        if let Some(b) = self.beh.take_if(|b| b.vlakno.is_finished()) {
            let _ = b.vlakno.join();
        }
    }

    pub fn zrus(&mut self) {
        if let Some(b) = &self.beh {
            b.priebeh.zrusit.store(true, Ordering::Relaxed);
        }
    }

    /// „Je to dobré“: orezaný súbor príde na miesto pôvodného a pôvodný sa zmaže.
    pub fn dobre(&self, id: u64) -> Result<(), String> {
        let (p, novy) = self.subor(id, true)?;
        let odlozeny = vedla(&p.subor, ODLOZENY);
        // prehrávač mohol súbor pustiť len pred chvíľou
        let mut pokusov = 0;
        while let Err(e) = std::fs::rename(&p.subor, &odlozeny) {
            pokusov += 1;
            if e.kind() != ErrorKind::PermissionDenied || pokusov > 10 {
                return Err(chyba_suboru(&e));
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        if let Err(e) = std::fs::rename(&novy, &p.subor) {
            let _ = std::fs::rename(&odlozeny, &p.subor);
            return Err(chyba_suboru(&e));
        }
        // keď sa zmazať nedá, dokončí sa to pri ďalšom štarte
        let _ = std::fs::remove_file(&odlozeny);
        self.zmen(id, |p| {
            (p.trvanie_ms, p.orezany) = (p.novy_ms.take().unwrap_or(p.trvanie_ms), true);
        })
    }

    /// „Orezať inak“: orezaný súbor sa zahodí, pôvodný ostáva.
    pub fn inak(&self, id: u64) -> Result<(), String> {
        let p = self.polozka(id)?;
        match std::fs::remove_file(vedla(&p.subor, NOVY)) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(chyba_suboru(&e)),
            _ => self.zmen(id, |p| p.novy_ms = None),
        }
    }

    /// Odoberie položku zo zoznamu; súbor na disku ostane.
    pub fn odober(&self, id: u64) -> Result<(), String> {
        if self.beh.as_ref().is_some_and(|b| b.id == id && !b.vlakno.is_finished()) {
            return Err("Súbor sa práve orezáva.".into());
        }
        self.inak(id)?;
        self.zmen(id, |p| p.skryta = true)
    }

    /// Zmenilo sa niečo, čo má stránka ukázať? Priebeh sa hlási po celých percentách.
    pub fn vezmi_zmenu(&mut self) -> bool {
        self.dobehol();
        let promile = self.beh.as_ref().map_or(0, |b| b.priebeh.promile.load(Ordering::Relaxed) / 10);
        let posun = std::mem::replace(&mut self.posledne_promile, promile) != promile;
        std::mem::take(&mut zamkni(&self.spolocne).zmena) || posun
    }

    /// Reže sa práve niečo? Kým áno, treba sa pýtať na priebeh.
    pub fn reze(&self) -> bool {
        self.beh.is_some()
    }
}

impl std::fmt::Debug for Stiahnute {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stiahnute").field("reze", &self.reze()).finish_non_exhaustive()
    }
}

impl Drop for Stiahnute {
    fn drop(&mut self) {
        self.zrus();
        if let Some(b) = self.beh.take() {
            let _ = b.vlakno.join();
        }
    }
}

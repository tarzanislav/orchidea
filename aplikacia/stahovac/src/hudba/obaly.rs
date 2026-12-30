//! **Obaly albumov:** obrázok zo značiek skladby alebo z priečinka sa raz zmenší a uloží do `pamat/hudba-obaly` so
//! stropom veľkosti. Robia sa len obaly toho, čo je práve vidieť, po jednom; nový zoznam nahrádza predošlý.

use super::citanie::otvor;
use super::kniznica::ZdrojObalu;
use crate::pracovnik::uprac_subory;
use orchidea_formaty::jpeg::{self, NastavenieJpeg};
use orchidea_formaty::obraz::Limity;
use orchidea_formaty::{Format, rozpoznaj, zmensenie};
use orchidea_jadro::paralel::v_jednom_vlakne;
use std::collections::{HashSet, VecDeque};
use std::io::Read;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

pub const PRIECINOK: &str = "hudba-obaly";
const NAJVIAC_NA_DISKU: u64 = 200 << 20;
const NAJVIAC_SUBOR: u64 = 32 << 20;
const UPRATAT_PO: u32 = 200;
/// Menší obrázok sa len odloží, tak ako je.
const MALY: usize = 60 << 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tvar {
    /// na kartu a do tabuľky
    Obal,
    /// do veľkého prehrávača
    Velky,
}

impl Tvar {
    fn strana(self) -> usize {
        match self {
            Tvar::Obal => 320,
            Tvar::Velky => 800,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ZiadostObalu {
    pub koren: PathBuf,
    pub zdroj: ZdrojObalu,
    pub tvar: Tvar,
}

impl ZiadostObalu {
    /// Meno zmenšeniny: po zmene súboru iné, takže sa urobí nová.
    fn meno(&self) -> String {
        let z = &self.zdroj;
        let k = format!(
            "{}\n{}\n{}\n{}\n{}",
            self.koren.display(),
            z.cesta,
            z.velkost,
            z.cas,
            self.tvar.strana()
        );
        format!("{:016x}.obr", lyra_stiahnutie::plan::fnv1a(k.as_bytes()))
    }
}

#[derive(Default)]
struct Fronta {
    caka: VecDeque<ZiadostObalu>,
    /// z čoho sa obal urobiť nedá; do konca behu sa to neskúša
    nejdu: HashSet<ZiadostObalu>,
    koniec: bool,
}

type Spolocne = Arc<(Mutex<Fronta>, Condvar)>;

fn zamok(s: &Spolocne) -> MutexGuard<'_, Fronta> {
    s.0.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Obaly {
    spolocne: Spolocne,
    priecinok: PathBuf,
    vlakno: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Obaly {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Obaly")
    }
}

impl Obaly {
    pub fn spusti(pamat: &Path, hotovo: Arc<dyn Fn() + Send + Sync>) -> Obaly {
        let spolocne = Spolocne::default();
        let priecinok = pamat.join(PRIECINOK);
        let (s, p) = (spolocne.clone(), priecinok.clone());
        let vlakno =
            std::thread::Builder::new().name("hudba-obaly".into()).spawn(move || bez(&s, &p, &*hotovo)).ok();
        Obaly { spolocne, priecinok, vlakno }
    }

    /// Obaly, ktoré sú hotové; ostatné sa začnú robiť namiesto predošlého zoznamu.
    pub fn daj(&self, v: Vec<(String, ZiadostObalu)>) -> Vec<(String, Vec<u8>)> {
        let mut hotove = Vec::new();
        let mut chybaju: VecDeque<ZiadostObalu> = VecDeque::new();
        for (kluc, z) in v {
            match z_disku(&self.priecinok.join(z.meno())) {
                Some(b) => hotove.push((kluc, b)),
                None if !chybaju.contains(&z) => chybaju.push_back(z),
                None => {}
            }
        }
        let mut f = zamok(&self.spolocne);
        chybaju.retain(|z| !f.nejdu.contains(z));
        f.caka = chybaju;
        self.spolocne.1.notify_all();
        hotove
    }

    pub fn ukonci(&mut self, dokedy: Instant) {
        {
            let mut f = zamok(&self.spolocne);
            f.koniec = true;
            f.caka.clear();
        }
        self.spolocne.1.notify_all();
        if let Some(v) = self.vlakno.take() {
            while !v.is_finished() && Instant::now() < dokedy {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

impl Drop for Obaly {
    fn drop(&mut self) {
        self.ukonci(Instant::now());
    }
}

fn z_disku(c: &Path) -> Option<Vec<u8>> {
    let b = std::fs::read(c).ok()?;
    // pri plnom priečinku odchádzajú najdlhšie nepoužité
    let teraz = SystemTime::now();
    let stary = |m: SystemTime| teraz.duration_since(m).is_ok_and(|d| d.as_secs() > 86_400);
    if std::fs::metadata(c).and_then(|m| m.modified()).is_ok_and(stary) {
        let _ = std::fs::File::options().write(true).open(c).and_then(|f| f.set_modified(teraz));
    }
    Some(b)
}

fn bez(s: &Spolocne, priecinok: &Path, hotovo: &dyn Fn()) {
    uprac_subory(priecinok, NAJVIAC_NA_DISKU);
    let mut urobenych = 0u32;
    loop {
        let z = {
            let mut f = zamok(s);
            loop {
                if f.koniec {
                    return;
                }
                if let Some(z) = f.caka.pop_front() {
                    break z;
                }
                f = s.1.wait(f).unwrap_or_else(PoisonError::into_inner);
            }
        };
        let c = priecinok.join(z.meno());
        if c.exists() {
            continue;
        }
        // poškodený obrázok nesmie vlákno zastaviť; bez ďalších vlákien, aby prezeranie procesor nerozohrialo
        let obal = catch_unwind(AssertUnwindSafe(|| v_jednom_vlakne(|| vyrob(&z)))).ok().flatten();
        let ulozene = obal.is_some_and(|b| {
            let nove = c.with_extension("nove");
            let _ = std::fs::create_dir_all(priecinok);
            std::fs::write(&nove, b).and_then(|()| std::fs::rename(&nove, &c)).is_ok()
        });
        if !ulozene {
            zamok(s).nejdu.insert(z);
            continue;
        }
        urobenych += 1;
        if urobenych.is_multiple_of(UPRATAT_PO) {
            uprac_subory(priecinok, NAJVIAC_NA_DISKU);
        }
        hotovo();
    }
}

fn vyrob(z: &ZiadostObalu) -> Option<Vec<u8>> {
    let c = z.koren.join(&z.zdroj.cesta);
    let data = if z.zdroj.v_skladbe {
        otvor(&c)?.znacky()?.obal()?.data.clone()
    } else {
        let mut b = Vec::new();
        std::fs::File::open(&c).ok()?.take(NAJVIAC_SUBOR).read_to_end(&mut b).ok()?;
        b
    };
    zmensi(data, z.tvar.strana())
}

/// Štvorec so stranou najviac `strana`, JPEG. Čo prehliadač ukáže a je malé, ostane bez zmeny.
fn zmensi(data: Vec<u8>, strana: usize) -> Option<Vec<u8>> {
    let limity = Limity { pixelov: 1 << 26, bajtov: 256 << 20, metadat: 8 << 20 };
    let format = rozpoznaj(&data)?;
    if data.len() <= MALY && matches!(format, Format::Jpeg | Format::Png | Format::Webp) {
        return Some(data);
    }
    let o = if format == Format::Jpeg {
        let h = jpeg::citaj_hlavicku(&data).ok()?;
        let kratsia = h.sirka.min(h.vyska);
        let mierka = [8, 4, 2].into_iter().find(|m| kratsia / m >= strana).unwrap_or(1);
        jpeg::citaj_zmensene(&data, &limity, mierka).ok()?
    } else {
        orchidea_formaty::citaj(&data, &limity).ok()?
    };
    let strana = strana.min(o.sirka).min(o.vyska);
    let o = zmensenie::vypln(&o, strana, strana).ok()?;
    jpeg::zapis(&o, &NastavenieJpeg { kvalita: 85, ..NastavenieJpeg::default() }).ok()
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_formaty::obraz::{Model, Obraz, Vzorky};
    use std::sync::mpsc::channel;

    fn obrazok(sirka: usize, vyska: usize) -> Vec<u8> {
        let d = (0..sirka * vyska).flat_map(|i| [(i * 7) as u8, (i / sirka) as u8, (i * i) as u8]).collect();
        let o = Obraz::novy(sirka, vyska, Model::Rgb, false, Vzorky::U8(d)).unwrap();
        jpeg::zapis(&o, &NastavenieJpeg { kvalita: 95, ..NastavenieJpeg::default() }).unwrap()
    }

    #[test]
    fn zmensenie_na_stvorec() {
        let rozmer = |b: &[u8]| jpeg::citaj_hlavicku(b).map(|h| (h.sirka, h.vyska)).unwrap();
        assert_eq!(rozmer(&zmensi(obrazok(1500, 1400), 320).unwrap()), (320, 320));
        assert_eq!(rozmer(&zmensi(obrazok(700, 300), 320).unwrap()), (300, 300), "nezväčšuje sa");
        let maly = obrazok(60, 40);
        assert_eq!(zmensi(maly.clone(), 320).unwrap(), maly);
        assert!(zmensi(vec![0xFF, 0xD8, 0xFF, 0, 1, 2], 320).is_none_or(|b| b.len() < 10));
        assert!(zmensi(b"nie je obrazok".to_vec(), 320).is_none());
    }

    #[test]
    fn obal_sa_urobi_raz_a_ostane_na_disku() {
        let d = std::env::temp_dir().join(format!("orchidea-hudba-obaly-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("h")).unwrap();
        std::fs::write(d.join("h/cover.jpg"), obrazok(900, 900)).unwrap();
        std::fs::write(d.join("h/zly.jpg"), b"x").unwrap();
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        let mut o = Obaly::spusti(&d.join("pamat"), Arc::new(move || tx.lock().unwrap().send(()).unwrap()));
        let z = |cesta: &str| ZiadostObalu {
            koren: d.join("h"),
            zdroj: ZdrojObalu { koren: 0, cesta: cesta.into(), velkost: 1, cas: 1, v_skladbe: false },
            tvar: Tvar::Obal,
        };
        let v = || {
            vec![
                ("a1".to_string(), z("zly.jpg")),
                ("a2".into(), z("cover.jpg")),
                ("a3".into(), z("cover.jpg")),
            ]
        };
        assert!(o.daj(v()).is_empty());
        rx.recv_timeout(Duration::from_secs(20)).unwrap();
        let hotove = o.daj(v());
        assert_eq!(hotove.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["a2", "a3"]);
        assert!(rx.recv_timeout(Duration::from_millis(100)).is_err(), "zlý obrázok sa znova neskúša");
        o.ukonci(Instant::now() + Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(&d);
    }
}

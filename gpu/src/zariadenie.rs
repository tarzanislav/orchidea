//! Výpočtové zariadenia: spoločné rozhranie pre GPU (Vulkan, Direct3D 12, …) aj referenčný procesor.

use crate::interpret;
use crate::ir::{Kernel, Pristup, Typ};
use orchidea_jadro::{Chyba, Vysledok};
use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Hodnota konštanty kernelu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hodnota32 {
    F32(f32),
    U32(u32),
    I32(i32),
}

impl Hodnota32 {
    pub fn typ(self) -> Typ {
        match self {
            Hodnota32::F32(_) => Typ::F32,
            Hodnota32::U32(_) => Typ::U32,
            Hodnota32::I32(_) => Typ::I32,
        }
    }

    /// 32 bitov hodnoty (pre konštanty odovzdávané zariadeniu).
    pub fn bity(self) -> u32 {
        match self {
            Hodnota32::F32(x) => x.to_bits(),
            Hodnota32::U32(x) => x,
            Hodnota32::I32(x) => x as u32,
        }
    }
}

/// Dáta bufferu pre spustenie kernelu.
#[derive(Debug)]
pub enum DataVazby<'a> {
    F32(&'a mut [f32]),
    U32(&'a mut [u32]),
    I32(&'a mut [i32]),
}

impl DataVazby<'_> {
    pub fn dlzka(&self) -> usize {
        match self {
            DataVazby::F32(d) => d.len(),
            DataVazby::U32(d) => d.len(),
            DataVazby::I32(d) => d.len(),
        }
    }

    pub fn typ(&self) -> Typ {
        match self {
            DataVazby::F32(_) => Typ::F32,
            DataVazby::U32(_) => Typ::U32,
            DataVazby::I32(_) => Typ::I32,
        }
    }

    pub fn bajtov(&self) -> usize {
        self.dlzka() * 4
    }

    /// Kratšie požičanie tých istých dát (na zostavenie zoznamu väzieb bez kopírovania).
    pub fn znovu(&mut self) -> DataVazby<'_> {
        match self {
            DataVazby::F32(d) => DataVazby::F32(d),
            DataVazby::U32(d) => DataVazby::U32(d),
            DataVazby::I32(d) => DataVazby::I32(d),
        }
    }

    /// Dáta ako bajty (malý endian – tak ho používajú všetky podporované GPU).
    pub fn ako_bajty(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(self.bajtov());
        match self {
            DataVazby::F32(d) => d.iter().for_each(|x| v.extend_from_slice(&x.to_le_bytes())),
            DataVazby::U32(d) => d.iter().for_each(|x| v.extend_from_slice(&x.to_le_bytes())),
            DataVazby::I32(d) => d.iter().for_each(|x| v.extend_from_slice(&x.to_le_bytes())),
        }
        v
    }

    /// Nastaví dáta z bajtov (dĺžka musí sedieť).
    pub fn nastav_z_bajtov(&mut self, b: &[u8]) -> Vysledok<()> {
        if b.len() != self.bajtov() {
            return Err(Chyba::NezhodaTvaru("dĺžka výsledku zo zariadenia nesedí".into()));
        }
        let slova = b.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]);
        match self {
            DataVazby::F32(d) => d.iter_mut().zip(slova).for_each(|(x, s)| *x = f32::from_le_bytes(s)),
            DataVazby::U32(d) => d.iter_mut().zip(slova).for_each(|(x, s)| *x = u32::from_le_bytes(s)),
            DataVazby::I32(d) => d.iter_mut().zip(slova).for_each(|(x, s)| *x = i32::from_le_bytes(s)),
        }
        Ok(())
    }
}

/// Overí, že buffery a konštanty sedia s kernelom.
pub fn over_argumenty(kernel: &Kernel, vazby: &[DataVazby<'_>], konstanty: &[Hodnota32]) -> Vysledok<()> {
    let typy: Vec<(Typ, usize)> = vazby.iter().map(|d| (d.typ(), d.dlzka())).collect();
    over_typy_argumentov(kernel, &typy, konstanty)
}

/// Overí typ a dĺžku každého bufferu (aj trvalého) a konštanty voči kernelu.
pub fn over_typy_argumentov(
    kernel: &Kernel,
    vazby: &[(Typ, usize)],
    konstanty: &[Hodnota32],
) -> Vysledok<()> {
    kernel.over()?;
    if vazby.len() != kernel.vazby.len() {
        return Err(Chyba::NezhodaTvaru(format!(
            "kernel {} má {} bufferov, dostal {}",
            kernel.meno,
            kernel.vazby.len(),
            vazby.len()
        )));
    }
    for (v, &(typ, dlzka)) in kernel.vazby.iter().zip(vazby) {
        if v.typ != typ {
            return Err(Chyba::NezhodaTypov {
                popis: format!("buffer {} má byť {}", v.meno, v.typ),
                navrh: None,
            });
        }
        if dlzka == 0 || dlzka > (u32::MAX / 4) as usize {
            return Err(Chyba::MimoRozsahu(format!("buffer {} musí mať 1 až 2³⁰ prvkov", v.meno)));
        }
    }
    if konstanty.len() != kernel.konstanty.len() {
        return Err(Chyba::NezhodaTvaru(format!(
            "kernel {} má {} konštánt",
            kernel.meno,
            kernel.konstanty.len()
        )));
    }
    for (k, h) in kernel.konstanty.iter().zip(konstanty) {
        if k.typ != h.typ() {
            return Err(Chyba::NezhodaTypov {
                popis: format!("konštanta {} má byť {}", k.meno, k.typ),
                navrh: None,
            });
        }
    }
    Ok(())
}

/// Najviac trvalých bufferov naraz na jednom zariadení (Pohľad drží jeden – úroveň pyramídy zobrazenej fotky).
pub const NAJVIAC_TRVALYCH: usize = 8;
/// Najviac bajtov v trvalých bufferoch naraz na jednom zariadení: 256 MiB (úroveň 0 fotky 50 Mpx má 200 MB) –
/// chladný a úsporný systém; na krabičke s 1 GB pamäte zdieľanej s GPU je to štvrtina.
pub const NAJVIAC_TRVALYCH_BAJTOV: u64 = 256 << 20;

/// Trvalý buffer v pamäti zariadenia ([`Zariadenie::nahraj`]): dáta sa nahrajú raz a pri každom spustení kernelu
/// sa len pripoja (Pohľad – úroveň pyramídy fotky). Kernel ho smie len čítať. Uvoľní ho [`Zariadenie::uvolni`],
/// pri zániku zariadenia sa uvoľnia všetky. Číslo je jedinečné v celom programe – buffer iného zariadenia sa
/// odmietne.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BufferId(u64);

impl BufferId {
    pub(crate) fn novy() -> BufferId {
        static DALSI: AtomicU64 = AtomicU64::new(1);
        BufferId(DALSI.fetch_add(1, Ordering::Relaxed))
    }
}

/// Väzba bufferu pri [`Zariadenie::spusti_vazby`]: dáta z procesora (nahrajú sa pri spustení a výsledok sa
/// prečíta späť – ako pri [`Zariadenie::spusti`]) alebo trvalý buffer.
#[derive(Debug)]
pub enum VazbaBufferu<'a> {
    Data(DataVazby<'a>),
    Trvaly(BufferId),
}

/// Overí limit trvalých bufferov: `pocet` a `bajtov` už nahraných, `novy` bajtov pribudne.
pub(crate) fn over_limit_trvalych(pocet: usize, bajtov: u64, novy: u64) -> Vysledok<()> {
    if pocet >= NAJVIAC_TRVALYCH {
        return Err(Chyba::Limit(format!("najviac {NAJVIAC_TRVALYCH} trvalých bufferov naraz")));
    }
    if bajtov + novy > NAJVIAC_TRVALYCH_BAJTOV {
        return Err(Chyba::Limit(format!(
            "trvalé buffery najviac {} MiB naraz (nahraných {} B, nový {novy} B)",
            NAJVIAC_TRVALYCH_BAJTOV >> 20,
            bajtov
        )));
    }
    Ok(())
}

/// Overí, že trvalý buffer je na väzbe, ktorú kernel len číta.
pub(crate) fn over_len_citanie(kernel: &Kernel, i: usize) -> Vysledok<()> {
    match kernel.vazby.get(i) {
        Some(v) if v.pristup == Pristup::Citanie => Ok(()),
        Some(v) => {
            Err(Chyba::NezhodaTvaru(format!("trvalý buffer na väzbe {}, do ktorej kernel zapisuje", v.meno)))
        }
        None => Err(Chyba::NezhodaTvaru(format!("kernel {} nemá väzbu {i}", kernel.meno))),
    }
}

/// Rozhranie zariadenia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    Procesor,
    Vulkan,
    D3d12,
    Metal,
}

/// Druh hardvéru.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TypZariadenia {
    /// Samostatná grafická karta.
    Diskretne,
    /// Grafika v procesore.
    Integrovane,
    Virtualne,
    /// Softvérový ovládač bežiaci na procesore (lavapipe, WARP) – správny, ale pomalší.
    Softverove,
    /// Vlastný vektorový vykonávač ORCHIDEE na procesore (SIMD + všetky jadrá).
    Procesor,
    /// Referenčný interpret ORCHIDEE.
    Referencne,
}

/// Popis zariadenia.
#[derive(Debug, Clone, PartialEq)]
pub struct PopisZariadenia {
    pub druh: Druh,
    pub typ: TypZariadenia,
    pub meno: String,
    pub ovladac: String,
}

impl fmt::Display for PopisZariadenia {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} – {} ({:?}, {})", self.druh, self.meno, self.typ, self.ovladac)
    }
}

/// Výpočtové zariadenie.
pub trait Zariadenie: Send + Sync + fmt::Debug {
    fn popis(&self) -> &PopisZariadenia;

    /// Spustí kernel: nahrá buffery, vykoná `skupiny` skupín vlákien a vráti obsah bufferov, do ktorých
    /// kernel zapisuje.
    fn spusti(
        &self,
        kernel: &Kernel,
        vazby: &mut [DataVazby<'_>],
        konstanty: &[Hodnota32],
        skupiny: [u32; 3],
    ) -> Vysledok<()>;

    /// Nahrá trvalý buffer do pamäte zariadenia ([`BufferId`]); limit [`NAJVIAC_TRVALYCH`] bufferov
    /// a [`NAJVIAC_TRVALYCH_BAJTOV`] bajtov naraz. Predvolene nepodporované – volajúci potom nahráva dáta pri
    /// každom spustení ako doteraz (dnes ho vedia procesor a Vulkan).
    fn nahraj(&self, data: &DataVazby<'_>) -> Vysledok<BufferId> {
        let _ = data;
        Err(Chyba::Chybajuce(format!("trvalé buffery na zariadení {}", self.popis())))
    }

    /// Uvoľní trvalý buffer; neznámy (už uvoľnený, iného zariadenia) sa ignoruje.
    fn uvolni(&self, id: BufferId) {
        let _ = id;
    }

    /// Ako [`Self::spusti`], niektoré väzby môžu byť trvalé buffery (len na čítanie). Predvolene len dáta.
    fn spusti_vazby(
        &self,
        kernel: &Kernel,
        vazby: &mut [VazbaBufferu<'_>],
        konstanty: &[Hodnota32],
        skupiny: [u32; 3],
    ) -> Vysledok<()> {
        let mut d = Vec::with_capacity(vazby.len());
        for v in vazby.iter_mut() {
            match v {
                VazbaBufferu::Data(x) => d.push(x.znovu()),
                VazbaBufferu::Trvaly(_) => {
                    return Err(Chyba::Chybajuce(format!("trvalé buffery na zariadení {}", self.popis())));
                }
            }
        }
        self.spusti(kernel, &mut d, konstanty, skupiny)
    }
}

/// Dáta trvalého bufferu na procesore.
#[derive(Debug)]
enum TrvaleData {
    F32(Vec<f32>),
    U32(Vec<u32>),
    I32(Vec<i32>),
}

impl TrvaleData {
    fn z(d: &DataVazby<'_>) -> TrvaleData {
        match d {
            DataVazby::F32(x) => TrvaleData::F32(x.to_vec()),
            DataVazby::U32(x) => TrvaleData::U32(x.to_vec()),
            DataVazby::I32(x) => TrvaleData::I32(x.to_vec()),
        }
    }

    fn vazba(&mut self) -> DataVazby<'_> {
        match self {
            TrvaleData::F32(x) => DataVazby::F32(x),
            TrvaleData::U32(x) => DataVazby::U32(x),
            TrvaleData::I32(x) => DataVazby::I32(x),
        }
    }

    fn bajtov(&self) -> u64 {
        4 * match self {
            TrvaleData::F32(x) => x.len(),
            TrvaleData::U32(x) => x.len(),
            TrvaleData::I32(x) => x.len(),
        } as u64
    }
}

/// Zariadenie na procesore – je vždy k dispozícii. `Procesor::default()` je referenčný interpret (rozhodca
/// správnosti), [`Procesor::vektorovy`] je rýchly vektorový vykonávač s bitovo rovnakými výsledkami.
#[derive(Debug)]
pub struct Procesor {
    popis: PopisZariadenia,
    vektorovy: bool,
    /// trvalé buffery (každý so zámkom – kernel ho pri spustení číta priamo, bez kópie)
    trvale: Mutex<HashMap<BufferId, Arc<Mutex<TrvaleData>>>>,
}

impl Default for Procesor {
    fn default() -> Self {
        Procesor {
            popis: PopisZariadenia {
                druh: Druh::Procesor,
                typ: TypZariadenia::Referencne,
                meno: "referenčný interpret ORCHIDEA".into(),
                ovladac: env!("CARGO_PKG_VERSION").into(),
            },
            vektorovy: false,
            trvale: Mutex::default(),
        }
    }
}

impl Procesor {
    /// Vektorový vykonávač: bloky po 256 vláknach na SIMD, rozdelené medzi všetky jadrá procesora.
    pub fn vektorovy() -> Procesor {
        Procesor {
            popis: PopisZariadenia {
                druh: Druh::Procesor,
                typ: TypZariadenia::Procesor,
                meno: format!(
                    "vektorový vykonávač ORCHIDEA ({} vlákien)",
                    orchidea_jadro::paralel::pocet_vlakien()
                ),
                ovladac: env!("CARGO_PKG_VERSION").into(),
            },
            vektorovy: true,
            trvale: Mutex::default(),
        }
    }
}

impl Zariadenie for Procesor {
    fn popis(&self) -> &PopisZariadenia {
        &self.popis
    }

    fn spusti(
        &self,
        kernel: &Kernel,
        vazby: &mut [DataVazby<'_>],
        konstanty: &[Hodnota32],
        skupiny: [u32; 3],
    ) -> Vysledok<()> {
        if self.vektorovy {
            crate::vektor::vykonaj(kernel, vazby, konstanty, skupiny)
        } else {
            interpret::vykonaj(kernel, vazby, konstanty, skupiny)
        }
    }

    fn nahraj(&self, data: &DataVazby<'_>) -> Vysledok<BufferId> {
        let mut t = self.trvale.lock().unwrap_or_else(|e| e.into_inner());
        let bajtov: u64 = t.values().map(|x| x.lock().unwrap_or_else(|e| e.into_inner()).bajtov()).sum();
        over_limit_trvalych(t.len(), bajtov, data.bajtov() as u64)?;
        let id = BufferId::novy();
        t.insert(id, Arc::new(Mutex::new(TrvaleData::z(data))));
        Ok(id)
    }

    fn uvolni(&self, id: BufferId) {
        self.trvale.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    }

    fn spusti_vazby(
        &self,
        kernel: &Kernel,
        vazby: &mut [VazbaBufferu<'_>],
        konstanty: &[Hodnota32],
        skupiny: [u32; 3],
    ) -> Vysledok<()> {
        // trvalé buffery: zámky v poradí čísel (bez uviaznutia), ten istý buffer dvakrát sa odmietne
        let mut ids = Vec::new();
        for (i, v) in vazby.iter().enumerate() {
            if let VazbaBufferu::Trvaly(id) = v {
                over_len_citanie(kernel, i)?;
                ids.push(*id);
            }
        }
        ids.sort_unstable();
        let pocet = ids.len();
        ids.dedup();
        if ids.len() != pocet {
            return Err(Chyba::NezhodaTvaru("ten istý trvalý buffer na dvoch väzbách".into()));
        }
        let polozky: Vec<Arc<Mutex<TrvaleData>>> = {
            let t = self.trvale.lock().unwrap_or_else(|e| e.into_inner());
            ids.iter()
                .map(|id| t.get(id).cloned().ok_or_else(|| Chyba::Chybajuce(format!("trvalý buffer {id:?}"))))
                .collect::<Vysledok<_>>()?
        };
        let mut straze: Vec<_> =
            polozky.iter().map(|p| p.lock().unwrap_or_else(|e| e.into_inner())).collect();
        let mut volne: Vec<Option<&mut TrvaleData>> = straze.iter_mut().map(|g| Some(&mut **g)).collect();
        let mut d = Vec::with_capacity(vazby.len());
        for v in vazby.iter_mut() {
            match v {
                VazbaBufferu::Data(x) => d.push(x.znovu()),
                VazbaBufferu::Trvaly(id) => {
                    let i = ids
                        .binary_search(id)
                        .map_err(|_| Chyba::Chybajuce(format!("trvalý buffer {id:?}")))?;
                    let t =
                        volne[i].take().ok_or_else(|| Chyba::NezhodaTvaru("trvalý buffer dvakrát".into()))?;
                    d.push(t.vazba());
                }
            }
        }
        self.spusti(kernel, &mut d, konstanty, skupiny)
    }
}

/// Zariadenia a dôvody, prečo sa niektoré nepodarilo otvoriť.
type ZoznamZariadeni = (Vec<Arc<dyn Zariadenie>>, Vec<String>);

/// Všetky dostupné zariadenia, od najvhodnejšieho. Vektorový vykonávač na procesore je vždy posledný.
/// Zariadenia, ktoré sa nepodarilo otvoriť, sa vrátia ako zoznam dôvodov – nič sa nezamlčí.
///
/// Zariadenia sa otvoria raz za beh programu a zdieľajú sa (ovládače neznášajú opakované vytváranie
/// a rušenie inštancií z viacerých vlákien naraz; každé zariadenie má vlastný zámok).
pub fn vsetky_zariadenia() -> (Vec<Arc<dyn Zariadenie>>, Vec<String>) {
    static ZARIADENIA: OnceLock<ZoznamZariadeni> = OnceLock::new();
    let (z, d) = ZARIADENIA.get_or_init(|| {
        let mut z: Vec<Arc<dyn Zariadenie>> = Vec::new();
        let mut dovody = Vec::new();
        if std::env::var("ORCHIDEA_BEZ_GPU").is_ok_and(|v| !v.is_empty()) {
            dovody.push("GPU vypnuté premennou ORCHIDEA_BEZ_GPU".into());
        } else {
            match crate::vulkan::Vulkan::otvor_vsetky() {
                Ok(v) => z.extend(v.into_iter().map(|x| Arc::new(x) as Arc<dyn Zariadenie>)),
                Err(e) => dovody.push(format!("Vulkan: {e}")),
            }
            #[cfg(target_vendor = "apple")]
            match crate::metal::Metal::otvor() {
                Ok(m) => z.push(Arc::new(m)),
                Err(e) => dovody.push(format!("Metal: {e}")),
            }
            #[cfg(windows)]
            match crate::d3d12::D3d12::otvor_vsetky() {
                Ok(v) => z.extend(v.into_iter().map(|x| Arc::new(x) as Arc<dyn Zariadenie>)),
                Err(e) => dovody.push(format!("Direct3D 12: {e}")),
            }
        }
        z.sort_by_key(|x| x.popis().typ);
        z.push(Arc::new(Procesor::vektorovy()));
        (z, dovody)
    });
    (z.clone(), d.clone())
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Limit trvalých bufferov: počet aj bajty (spolu s novým) – presne na hranici ešte áno.
    #[test]
    fn limit_trvalych() {
        assert!(over_limit_trvalych(0, 0, NAJVIAC_TRVALYCH_BAJTOV).is_ok());
        assert!(over_limit_trvalych(0, 0, NAJVIAC_TRVALYCH_BAJTOV + 1).is_err());
        assert!(over_limit_trvalych(3, NAJVIAC_TRVALYCH_BAJTOV - 8, 8).is_ok());
        assert!(over_limit_trvalych(3, NAJVIAC_TRVALYCH_BAJTOV - 8, 12).is_err());
        assert!(over_limit_trvalych(NAJVIAC_TRVALYCH - 1, 0, 4).is_ok());
        assert!(over_limit_trvalych(NAJVIAC_TRVALYCH, 0, 4).is_err());
    }
}

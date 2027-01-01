//! **H511 – plagáty domácnosti na serveri zberača** – protokol a tvar súboru v [`sklenik_korene::plagaty_doma`].
//! Krabička, ktorá plagát stiahla, ho sem uloží; ostatné si ho vezmú odtiaľto skôr, než by išli na internet. **Zberač
//! sám nikdy nič nesťahuje.**
//!
//! - `MERANIA\_plagaty\P<čas>-<n>.pak` – záznamy za sebou; súbor sa len predlžuje a po [`SUBOR_B`] začne nový.
//!   Nič sa neprepisuje ani nemaže. Jednotlivé obrázky by boli tisíce malých súborov v každej synchronizácii.
//! - Ukladá len server; **PC dostane súbory synchronizáciou** a len z nich odpovedá.
//! - Zoznam v pamäti: prečítajú sa len hlavičky záznamov a pri ďalšej žiadosti len to, čo pribudlo. Neúplný koniec
//!   (rozpísaný alebo ešte nestiahnutý) počká; server po reštarte za neúplný koniec nepíše, začne nový súbor.
//! - Do okna len počty – nikdy mená súborov.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sklenik_korene::plagaty_doma::{self as pd, Odpoved, Ziadost};

/// Po tejto veľkosti začne server nový súbor.
const SUBOR_B: u64 = 4 << 20;
/// Najviac bajtov spolu – potom server plagáty len vydáva.
const NAJVIAC_SPOLU_B: u64 = 2 << 30;
/// Súhrn do okna najviac raz za toľko.
const SUHRN_KAZDYCH: Duration = Duration::from_secs(600);

/// Kde je obrázok.
#[derive(Debug, Clone, Copy)]
struct Miesto {
    subor: usize,
    /// začiatok záznamu (hlavičky)
    od: u64,
    cas: u64,
}

/// Súbory priečinka a čo v nich je.
#[derive(Default)]
struct Archiv {
    koren: PathBuf,
    subory: Vec<String>,
    /// meno súboru → (poradie, prečítané bajty, prečítaná dĺžka súboru)
    precitane: BTreeMap<String, (usize, u64, u64)>,
    mapa: HashMap<String, Miesto>,
    /// súbor, do ktorého server píše (poradie, dĺžka)
    pisem: Option<(usize, u64)>,
    vydane: usize,
    ulozene: usize,
    suhrn: Option<Instant>,
}

fn dlzka_zaznamu(z: &pd::Zaznam) -> u64 {
    pd::HLAVICKA_ZAZNAMU as u64 + u64::from(z.dlzka)
}

impl Archiv {
    fn dir(&self) -> PathBuf {
        self.koren.join(pd::PRIECINOK)
    }

    /// Prečíta hlavičky toho, čo v priečinku pribudlo.
    fn obnov(&mut self) {
        let Ok(rd) = std::fs::read_dir(self.dir()) else { return };
        let mut nove: Vec<(String, u64)> = rd
            .flatten()
            .filter_map(|e| {
                let m = e.file_name().into_string().ok().filter(|m| m.ends_with(".pak"))?;
                Some((m, e.metadata().ok()?.len()))
            })
            .filter(|(m, n)| self.precitane.get(m).is_none_or(|p| p.2 != *n))
            .collect();
        nove.sort();
        for (m, n) in nove {
            let (i, od) = match self.precitane.get(&m) {
                // kratší ako predtým – iný súbor, čítať od začiatku
                Some(&(i, od, _)) if n >= od => (i, od),
                Some(&(i, _, _)) => (i, 0),
                None => {
                    self.subory.push(m.clone());
                    (self.subory.len() - 1, 0)
                }
            };
            let po = self.citaj_hlavicky(i, od, n).unwrap_or(od);
            self.precitane.insert(m, (i, po, n));
        }
    }

    /// Hlavičky záznamov od `od`; vráti koniec posledného celého záznamu.
    fn citaj_hlavicky(&mut self, subor: usize, mut od: u64, dlzka: u64) -> io::Result<u64> {
        let mut f = File::open(self.dir().join(&self.subory[subor]))?;
        let mut h = [0u8; pd::HLAVICKA_ZAZNAMU];
        while od + h.len() as u64 <= dlzka {
            f.seek(SeekFrom::Start(od))?;
            f.read_exact(&mut h)?;
            let Some(z) = pd::hlavicka_zaznamu(&h) else { break };
            let po = od + dlzka_zaznamu(&z);
            if po > dlzka {
                break;
            }
            // novší záznam toho istého mena platí
            if self.mapa.get(&z.meno).is_none_or(|m| m.cas <= z.cas) {
                self.mapa.insert(z.meno, Miesto { subor, od, cas: z.cas });
            }
            od = po;
        }
        Ok(od)
    }

    fn ma(&self, meno: &str, teraz: u64) -> bool {
        self.mapa.get(meno).is_some_and(|m| pd::plati(m.cas, teraz))
    }

    fn citaj(&self, m: &Miesto) -> Option<Vec<u8>> {
        let mut f = File::open(self.dir().join(&self.subory[m.subor])).ok()?;
        f.seek(SeekFrom::Start(m.od)).ok()?;
        let mut h = [0u8; pd::HLAVICKA_ZAZNAMU];
        f.read_exact(&mut h).ok()?;
        let z = pd::hlavicka_zaznamu(&h)?;
        let mut d = vec![0u8; z.dlzka as usize];
        f.read_exact(&mut d).ok()?;
        pd::je_cely(&z, &d).then_some(d)
    }

    /// Prvý z `mena`, ktorý archív má celý a platný.
    fn daj(&mut self, mena: &[String], teraz: u64) -> Option<pd::Subor> {
        for m in mena {
            let Some(kde) = self.mapa.get(m).copied().filter(|k| pd::plati(k.cas, teraz)) else { continue };
            match self.citaj(&kde) {
                Some(d) => {
                    self.vydane += 1;
                    return Some((m.clone(), d));
                }
                // poškodený – nech ho krabička uloží znova
                None => drop(self.mapa.remove(m)),
            }
        }
        None
    }

    /// Uloží, čo ešte nemá; vráti počet uložených.
    fn uloz(&mut self, subory: &[pd::Subor], teraz: u64) -> io::Result<usize> {
        let mut v = Vec::new();
        let mut kde: Vec<(String, u64)> = Vec::new();
        for (m, d) in subory {
            if !self.ma(m, teraz) && !kde.iter().any(|(x, _)| x == m) {
                kde.push((m.clone(), v.len() as u64));
                v.extend(pd::zaznam_do_bajtov(m, teraz, d));
            }
        }
        if kde.is_empty() {
            return Ok(0);
        }
        std::fs::create_dir_all(self.dir())?;
        let (i, od) = match self.pisem.filter(|(_, n)| *n < SUBOR_B) {
            Some(x) => x,
            None => {
                let meno = (0..1000)
                    .map(|n| format!("P{teraz}-{n}.pak"))
                    .find(|m| !self.dir().join(m).exists())
                    .ok_or_else(|| io::Error::other("bez voľného mena"))?;
                self.subory.push(meno);
                (self.subory.len() - 1, 0)
            }
        };
        // kým zápis neskončí dobre, ďalší pôjde do nového súboru
        self.pisem = None;
        let meno = self.subory[i].clone();
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(self.dir().join(&meno))?;
        f.write_all(&v)?;
        f.sync_all()?;
        let po = od + v.len() as u64;
        self.pisem = Some((i, po));
        self.precitane.insert(meno, (i, po, po));
        self.ulozene += kde.len();
        let n = kde.len();
        for (m, k) in kde {
            self.mapa.insert(m, Miesto { subor: i, od: od + k, cas: teraz });
        }
        Ok(n)
    }

    fn spolu_b(&self) -> u64 {
        self.precitane.values().map(|p| p.2).sum()
    }

    fn suhrn(&mut self) -> Option<String> {
        if self.vydane + self.ulozene == 0 || self.suhrn.is_some_and(|t| t.elapsed() < SUHRN_KAZDYCH) {
            return None;
        }
        self.suhrn = Some(Instant::now());
        let (v, u) = (std::mem::take(&mut self.vydane), std::mem::take(&mut self.ulozene));
        Some(format!(
            "plagáty doma – krabičkám vydané {v}, nové uložené {u}, spolu {} ({} MB)",
            self.mapa.len(),
            self.spolu_b() >> 20
        ))
    }
}

static ARCHIV: Mutex<Option<Archiv>> = Mutex::new(None);

/// Spoločný archív priečinka `koren`, s tým, čo pribudlo.
fn s_archivom<T>(koren: &Path, f: impl FnOnce(&mut Archiv) -> T) -> T {
    let mut zamok = ARCHIV.lock().unwrap_or_else(|e| e.into_inner());
    let a = match &mut *zamok {
        Some(a) if a.koren == koren => a,
        x => x.insert(Archiv { koren: koren.to_path_buf(), ..Archiv::default() }),
    };
    a.obnov();
    f(a)
}

/// **H512:** ktoré z `mena` archív nemá (alebo už neplatia).
pub fn chybajuce(
    koren: &Path,
    mena: impl Iterator<Item = String>,
    teraz: u64,
) -> std::collections::HashSet<String> {
    s_archivom(koren, |a| mena.filter(|m| !a.ma(m, teraz)).collect())
}

/// **H512 (server):** uloží jeden plagát; `Ok(false)` = archív je plný.
pub fn uloz(koren: &Path, s: pd::Subor, teraz: u64) -> io::Result<bool> {
    s_archivom(koren, |a| {
        if a.spolu_b() >= NAJVIAC_SPOLU_B {
            return Ok(false);
        }
        a.uloz(&[s], teraz).map(|_| true)
    })
}

/// Odpoveď krabičke na [`pd::ZIADOST`] a riadok do okna (len počty, najviac raz za [`SUHRN_KAZDYCH`]).
pub fn odpoved_krabicke(
    koren: &Path,
    obsah: &[u8],
    server: bool,
    teraz: u64,
) -> Result<(Vec<u8>, Option<String>), String> {
    let z = Ziadost::z_bajtov(obsah).map_err(str::to_string)?;
    s_archivom(koren, |a| odpoved(a, z, server, teraz))
}

fn odpoved(
    a: &mut Archiv,
    z: Ziadost,
    server: bool,
    teraz: u64,
) -> Result<(Vec<u8>, Option<String>), String> {
    let uklada = server && a.spolu_b() < NAJVIAC_SPOLU_B;
    let o = match z {
        Ziadost::Daj(m) => a.daj(&m, teraz).map_or(Odpoved::Nic, Odpoved::Mam),
        _ if !uklada => Odpoved::Neukladam,
        Ziadost::Chyba(mut m) => {
            m.retain(|m| !a.ma(m, teraz));
            Odpoved::Chcem(m)
        }
        Ziadost::Uloz(s) => {
            Odpoved::Prijate(a.uloz(&s, teraz).map_err(|e| format!("zápis ({:?})", e.kind()))?)
        }
    };
    Ok((o.do_bajtov(), a.suhrn()))
}

#[cfg(test)]
#[cfg(not(target_family = "wasm"))]
mod skusky {
    use super::*;

    const DEN: u64 = 86_400;
    const T: u64 = 1_800_000_000;

    fn meno(i: u32) -> String {
        format!("{i:024x}.jpg")
    }

    fn jpg(i: u32, n: usize) -> Vec<u8> {
        let mut v = vec![0xFF, 0xD8, 0xFF];
        v.extend(i.to_le_bytes());
        v.resize(n, i as u8);
        v
    }

    fn pytaj(koren: &Path, z: Ziadost, server: bool, teraz: u64) -> Odpoved {
        // v skúške každá otázka ako po reštarte a v poradí – spoločný stav by sa medzi priečinkami prepínal
        Odpoved::z_bajtov(&odpoved_krabicke(koren, &z.do_bajtov(), server, teraz).unwrap().0).unwrap()
    }

    fn priecinok(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("h511-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn h511_ulozit_vydat_restart_a_kopia_na_pc() {
        let koren = priecinok("server");
        assert_eq!(pytaj(&koren, Ziadost::Daj(vec![meno(1)]), true, T), Odpoved::Nic);
        let mena: Vec<String> = (1..=3).map(meno).collect();
        assert_eq!(pytaj(&koren, Ziadost::Chyba(mena.clone()), true, T), Odpoved::Chcem(mena.clone()));
        let s: Vec<pd::Subor> = (1..=3).map(|i| (meno(i), jpg(i, 1000 * i as usize))).collect();
        assert_eq!(pytaj(&koren, Ziadost::Uloz(s.clone()), true, T), Odpoved::Prijate(3));
        assert_eq!(pytaj(&koren, Ziadost::Uloz(s.clone()), true, T), Odpoved::Prijate(0), "druhý raz nič");
        // poradie kandidátov: prvý, ktorý má
        let k = Ziadost::Daj(vec![meno(9), meno(2), meno(1)]);
        assert_eq!(pytaj(&koren, k.clone(), true, T), Odpoved::Mam(s[1].clone()));
        assert_eq!(
            pytaj(&koren, Ziadost::Chyba(vec![meno(2), meno(9)]), true, T),
            Odpoved::Chcem(vec![meno(9)])
        );
        // kópia na PC: vydáva, neukladá, vidí aj to, čo pribudlo synchronizáciou (aj rozpísaný koniec)
        let pc = priecinok("pc");
        let (ds, dp) = (koren.join(pd::PRIECINOK), pc.join(pd::PRIECINOK));
        std::fs::create_dir_all(&dp).unwrap();
        let subor = std::fs::read_dir(&ds).unwrap().next().unwrap().unwrap().file_name();
        let cely = std::fs::read(ds.join(&subor)).unwrap();
        std::fs::write(dp.join(&subor), &cely[..cely.len() - 10]).unwrap();
        assert_eq!(pytaj(&pc, k.clone(), false, T), Odpoved::Mam(s[1].clone()));
        assert_eq!(pytaj(&pc, Ziadost::Daj(vec![meno(3)]), false, T), Odpoved::Nic, "nedokončený záznam");
        std::fs::write(dp.join(&subor), &cely).unwrap();
        assert_eq!(pytaj(&pc, Ziadost::Daj(vec![meno(3)]), false, T), Odpoved::Mam(s[2].clone()));
        assert_eq!(pytaj(&pc, Ziadost::Uloz(vec![(meno(7), jpg(7, 50))]), false, T), Odpoved::Neukladam);
        assert_eq!(pytaj(&pc, Ziadost::Chyba(vec![meno(7)]), false, T), Odpoved::Neukladam);
        // po reštarte (nový stav) server číta súbory a píše do nového
        assert_eq!(pytaj(&koren, k, true, T + 5), Odpoved::Mam(s[1].clone()));
        assert_eq!(
            pytaj(&koren, Ziadost::Uloz(vec![(meno(7), jpg(7, 50))]), true, T + 5),
            Odpoved::Prijate(1)
        );
        assert_eq!(std::fs::read_dir(&ds).unwrap().count(), 2);
        // po 150 dňoch sa nevydá a smie sa uložiť nanovo
        let neskor = T + pd::PLATNOST_DNI * DEN;
        assert_eq!(pytaj(&koren, Ziadost::Daj(vec![meno(1)]), true, neskor), Odpoved::Nic);
        assert_eq!(pytaj(&koren, Ziadost::Uloz(vec![s[0].clone()]), true, neskor), Odpoved::Prijate(1));
        assert_eq!(pytaj(&koren, Ziadost::Daj(vec![meno(1)]), true, neskor + 1), Odpoved::Mam(s[0].clone()));
        // poškodený obrázok sa nevydá a krabička ho smie uložiť znova
        let mut zly = cely.clone();
        let i = zly.len() - 100;
        zly[i] ^= 1;
        std::fs::write(dp.join(&subor), &zly).unwrap();
        *ARCHIV.lock().unwrap() = None;
        assert_eq!(pytaj(&pc, Ziadost::Daj(vec![meno(3)]), false, T), Odpoved::Nic);
        let _ = std::fs::remove_dir_all(&koren);
        let _ = std::fs::remove_dir_all(&pc);
    }

    #[test]
    fn h511_novy_subor_po_4_mb() {
        let koren = priecinok("delenie");
        let mut a = Archiv { koren: koren.clone(), ..Archiv::default() };
        for i in 0..12u32 {
            assert_eq!(a.uloz(&[(meno(i), jpg(i, 900_000))], T).unwrap(), 1);
        }
        assert_eq!(std::fs::read_dir(koren.join(pd::PRIECINOK)).unwrap().count(), 3);
        let mut b = Archiv { koren: koren.clone(), ..Archiv::default() };
        b.obnov();
        assert_eq!(b.mapa.len(), 12);
        assert_eq!(b.daj(&[meno(11)], T).unwrap().1, jpg(11, 900_000));
        assert!(b.suhrn().unwrap().contains("vydané 1, nové uložené 0, spolu 12"));
        assert!(b.suhrn().is_none());
        let _ = std::fs::remove_dir_all(&koren);
    }
}

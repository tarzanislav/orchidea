//! **Hudobná knižnica v pamäti:** skladby, albumy a interpreti zložené zo záznamov súborov, s poradiami pripravenými
//! na radenie a textami na hľadanie. Zostaví sa vo vlákne na pozadí a potom sa už nemení; po ďalšom čítaní ju
//! nahradí nová. Prezeranie preto nikdy nečaká na disk.

use super::albumy::{NEZNAMY, ROZNI, Skupina, bez_hosti, zoskup};
use super::index::{Koren, Udaje, Zaznam};
use super::text::{abeceda, pismeno, rovnako, slova};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

pub struct Skladba {
    zaznam: Arc<Zaznam>,
    koren: usize,
    pub album: usize,
    pub interpret: usize,
    /// disk a číslo v albume; nula = nevie sa
    pub disk: u16,
    pub cislo: u16,
    /// názov, potom interpret a album, bez diakritiky
    hladat: [Box<str>; 2],
    /// poradie podľa názvu, interpreta a albumu v celej knižnici
    poradie: [u32; 3],
    pub pismeno: &'static str,
}

/// Bez názvov: výpis nesmie prezradiť, čo človek počúva.
macro_rules! vypis_cisla {
    ($($typ:ident),*) => {$(
        impl std::fmt::Debug for $typ {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}(…)", stringify!($typ))
            }
        }
    )*};
}
vypis_cisla!(Skladba, Album, Interpret);

impl Skladba {
    pub fn id(&self) -> u64 {
        self.zaznam.id
    }
    pub fn zaznam(&self) -> &Zaznam {
        &self.zaznam
    }
    /// Do knižnice sa dostane len súbor s údajmi.
    pub fn udaje(&self) -> &Udaje {
        static PRAZDNE: std::sync::OnceLock<Udaje> = std::sync::OnceLock::new();
        self.zaznam.udaje.as_ref().unwrap_or_else(|| PRAZDNE.get_or_init(Udaje::default))
    }
}

/// Odkiaľ je obrázok albumu.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ZdrojObalu {
    pub koren: usize,
    pub cesta: String,
    pub velkost: u64,
    pub cas: i64,
    /// obrázok je v značkách skladby, inak je to samostatný súbor
    pub v_skladbe: bool,
}

pub struct Album {
    pub id: u64,
    pub nazov: String,
    /// `None` = výberovka
    pub interpret: Option<usize>,
    pub rok: u16,
    pub zanre: Vec<usize>,
    pub kvalita: String,
    pub skladby: Range<usize>,
    pub trvanie_s: u64,
    pub pridane: i64,
    pub disky: bool,
    pub obal: Option<ZdrojObalu>,
    hladat: [Box<str>; 2],
    /// poradie podľa názvu a interpreta
    poradie: [u32; 2],
    /// podľa názvu a interpreta
    pismena: [&'static str; 2],
}

pub struct Interpret {
    pub id: u64,
    pub nazov: String,
    /// od najnovšieho
    pub albumy: Vec<usize>,
    /// v poradí albumov, na konci skladby z cudzích albumov a výberoviek
    pub skladby: Vec<usize>,
    pub trvanie_s: u64,
    pub pismeno: &'static str,
    hladat: Box<str>,
}

/// Podľa čoho zoradiť skladby.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Radenie {
    Nazov,
    Interpret,
    Album,
    Dlzka,
    Pridane,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RadenieAlbumov {
    Pridane,
    Nazov,
    Interpret,
    Rok,
}

#[derive(Default)]
pub struct Kniznica {
    pub skladby: Vec<Skladba>,
    pub albumy: Vec<Album>,
    /// podľa abecedy
    pub interpreti: Vec<Interpret>,
    /// názov a počet albumov, od najčastejšieho
    pub zanre: Vec<(String, usize)>,
    pub trvanie_s: u64,
    podla_cisla: HashMap<u64, usize>,
    korene: Vec<std::path::PathBuf>,
}

impl std::fmt::Debug for Kniznica {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Kniznica({} skladieb, {} albumov)", self.skladby.len(), self.albumy.len())
    }
}

fn sekund(z: &Zaznam) -> u64 {
    z.udaje.as_ref().map_or(0, |u| u64::from(u.trvanie_ms).div_ceil(1000))
}

/// Poradie prvkov podľa kľúča: na mieste `i` je, koľký je prvok `i`.
fn poradia<K: Ord>(kluce: &[K]) -> Vec<u32> {
    let mut v: Vec<u32> = (0..kluce.len() as u32).collect();
    v.sort_by(|a, b| kluce[*a as usize].cmp(&kluce[*b as usize]));
    let mut p = vec![0; v.len()];
    v.iter().enumerate().for_each(|(i, x)| p[*x as usize] = i as u32);
    p
}

/// Zbierka mien, ktoré sa líšia len diakritikou, veľkosťou písmen a medzerami; ukáže sa najčastejšia podoba.
#[derive(Default)]
struct Mena {
    podla: HashMap<String, usize>,
    podoby: Vec<HashMap<String, usize>>,
}

impl Mena {
    fn pridaj(&mut self, t: &str, vaha: usize) -> usize {
        let i = *self.podla.entry(rovnako(t)).or_insert(self.podoby.len());
        if i == self.podoby.len() {
            self.podoby.push(HashMap::new());
        }
        match self.podoby[i].get_mut(t) {
            Some(n) => *n += vaha,
            None => drop(self.podoby[i].insert(t.to_string(), vaha)),
        }
        i
    }

    fn vysledok(self) -> Vec<String> {
        let najviac = |p: HashMap<String, usize>| p.into_iter().max_by_key(|(t, n)| (*n, Reverse(t.clone())));
        self.podoby.into_iter().map(|p| najviac(p).map(|x| x.0).unwrap_or_default()).collect()
    }
}

/// Interpret skladby: interpret albumu, keď sa ním text začína („Trio, Hana“), inak bez hostí.
fn interpret_skladby<'a>(text: &'a str, albumu: Option<&'a str>) -> &'a str {
    if text.is_empty() {
        return albumu.unwrap_or(NEZNAMY);
    }
    if let Some(a) = albumu.filter(|a| !a.is_empty()) {
        let (r, ra) = (rovnako(text), rovnako(a));
        if r.strip_prefix(&ra)
            .is_some_and(|z| z.is_empty() || z.starts_with([',', ';', '&', '/']) || z.starts_with(" &"))
        {
            return a;
        }
    }
    bez_hosti(text)
}

impl Kniznica {
    /// Zostaví knižnicu z dostupných priečinkov. Pri 20 000 skladbách trvá desatiny sekundy, preto len na pozadí.
    pub fn zostav(korene: &[Koren]) -> Kniznica {
        let dostupne = korene.iter().enumerate().filter(|(_, k)| !k.nedostupny);
        let vstup: Vec<(usize, Arc<Zaznam>)> = dostupne
            .flat_map(|(i, k)| k.zaznamy.iter().map(move |z| (i, z.clone())))
            .filter(|(_, z)| z.chyba_od.is_none() && z.udaje.is_some())
            .collect();
        let cesty: Vec<String> = korene.iter().map(|k| k.cesta.to_string_lossy().into_owned()).collect();
        let mena: Vec<String> = korene
            .iter()
            .map(|k| k.cesta.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default())
            .collect();
        let skupiny = zoskup(&vstup, &mena, &cesty);
        zloz(vstup, skupiny, korene)
    }

    pub fn koren(&self, i: usize) -> Option<&std::path::Path> {
        self.korene.get(i).map(std::path::PathBuf::as_path)
    }

    /// Koľko skladieb a albumov je z tohto priečinka.
    pub fn v_priecinku(&self, cesta: &std::path::Path) -> (usize, usize) {
        let Some(koren) = self.korene.iter().position(|k| k == cesta) else { return (0, 0) };
        let moje = || self.skladby.iter().filter(|s| s.koren == koren);
        (moje().count(), moje().map(|s| s.album).collect::<HashSet<_>>().len())
    }

    /// Kde je súbor skladby.
    pub fn subor(&self, i: usize) -> Option<std::path::PathBuf> {
        let s = self.skladby.get(i)?;
        Some(self.koren(s.koren)?.join(&s.zaznam.cesta))
    }

    pub fn skladba(&self, id: u64) -> Option<usize> {
        self.podla_cisla.get(&id).copied()
    }

    // albumov a interpretov sú najviac tisíce, kľúč sa hľadá len po kliknutí
    pub fn album(&self, id: u64) -> Option<usize> {
        self.albumy.iter().position(|a| a.id == id)
    }

    pub fn interpret(&self, id: u64) -> Option<usize> {
        self.interpreti.iter().position(|a| a.id == id)
    }

    /// Meno interpreta albumu na obrazovku.
    pub fn meno_interpreta(&self, a: &Album) -> &str {
        a.interpret.map_or(ROZNI, |i| self.interpreti[i].nazov.as_str())
    }

    /// Meno interpreta skladby tak, ako je v súbore, aj s hosťami.
    pub fn interpret_textom<'a>(&'a self, s: &'a Skladba) -> &'a str {
        let t = s.udaje().interpret.as_str();
        if t.is_empty() { &self.interpreti[s.interpret].nazov } else { t }
    }

    pub fn trvanie(&self, v: impl IntoIterator<Item = usize>) -> u64 {
        v.into_iter().map(|i| sekund(&self.skladby[i].zaznam)).sum()
    }

    /// Kde sa začína ktoré písmeno; každé raz.
    pub fn pismena(v: impl Iterator<Item = &'static str>) -> Vec<(&'static str, usize)> {
        let mut z: Vec<(&str, usize)> = Vec::new();
        for (i, p) in v.enumerate() {
            if z.last().is_none_or(|x| x.0 != p) && !z.iter().any(|x| x.0 == p) {
                z.push((p, i));
            }
        }
        z
    }

    pub fn zorad(&self, v: &mut [usize], r: Radenie, naopak: bool) {
        let s = |i: &usize| &self.skladby[*i];
        match r {
            Radenie::Nazov => v.sort_unstable_by_key(|i| s(i).poradie[0]),
            Radenie::Interpret => v.sort_unstable_by_key(|i| s(i).poradie[1]),
            Radenie::Album => v.sort_unstable_by_key(|i| s(i).poradie[2]),
            // čo dĺžku nemá, je na konci
            Radenie::Dlzka => v.sort_by_key(|i| match s(i).udaje().trvanie_ms {
                0 => u32::MAX,
                t => t,
            }),
            Radenie::Pridane => v.sort_by_key(|i| Reverse(s(i).zaznam.pridane)),
        }
        if naopak {
            v.reverse();
        }
    }

    /// Písmená skladieb zoradených podľa názvu, interpreta alebo albumu.
    pub fn pismena_skladieb(&self, v: &[usize], r: Radenie) -> Option<Vec<(&'static str, usize)>> {
        let s = v.iter().map(|i| &self.skladby[*i]);
        Some(match r {
            Radenie::Nazov => Self::pismena(s.map(|s| s.pismeno)),
            Radenie::Interpret => Self::pismena(s.map(|s| self.interpreti[s.interpret].pismeno)),
            Radenie::Album => Self::pismena(s.map(|s| self.albumy[s.album].pismena[0])),
            _ => return None,
        })
    }

    /// Každé slovo musí byť v názve, v interpretovi alebo v albume, aspoň jedno v názve. Prvé sú názvy, ktoré sa
    /// hľadaným textom začínajú.
    pub fn hladaj_skladby(&self, hladat: &str) -> Vec<usize> {
        let q = slova(hladat);
        let cele = q.join(" ");
        let mut v: Vec<(u8, u32, usize)> = self
            .skladby
            .iter()
            .enumerate()
            .filter_map(|(i, s)| Some((zhoda(&q, &cele, &s.hladat[0], &s.hladat[1])?, s.poradie[0], i)))
            .collect();
        v.sort_unstable();
        v.into_iter().map(|x| x.2).collect()
    }

    pub fn vyber_albumy(
        &self,
        zanre: &[String],
        hladat: &str,
        r: RadenieAlbumov,
        naopak: bool,
    ) -> Vec<usize> {
        let q = slova(hladat);
        let cele = q.join(" ");
        let chcene: HashSet<usize> =
            zanre.iter().filter_map(|z| self.zanre.iter().position(|x| x.0 == *z)).collect();
        let sedi = |a: &Album| {
            (zanre.is_empty() || a.zanre.iter().any(|z| chcene.contains(z)))
                && (q.is_empty() || zhoda(&q, &cele, &a.hladat[0], &a.hladat[1]).is_some())
        };
        let mut v: Vec<usize> = (0..self.albumy.len()).filter(|i| sedi(&self.albumy[*i])).collect();
        let a = |i: &usize| &self.albumy[*i];
        match r {
            RadenieAlbumov::Pridane => v.sort_by_key(|i| (Reverse(a(i).pridane), a(i).poradie[0])),
            RadenieAlbumov::Nazov => v.sort_unstable_by_key(|i| a(i).poradie[0]),
            RadenieAlbumov::Interpret => v.sort_unstable_by_key(|i| a(i).poradie[1]),
            RadenieAlbumov::Rok => v.sort_by_key(|i| (Reverse(a(i).rok), a(i).poradie[0])),
        }
        if naopak {
            v.reverse();
        }
        v
    }

    pub fn pismena_albumov(&self, v: &[usize], r: RadenieAlbumov) -> Option<Vec<(&'static str, usize)>> {
        let k = match r {
            RadenieAlbumov::Nazov => 0,
            RadenieAlbumov::Interpret => 1,
            _ => return None,
        };
        Some(Self::pismena(v.iter().map(|i| self.albumy[*i].pismena[k])))
    }

    /// Interpreti, ktorí majú vlastný album; pri hľadaní aj ostatní.
    pub fn vyber_interpretov(&self, hladat: &str) -> Vec<usize> {
        let q = slova(hladat);
        let sedi = |i: &Interpret| {
            if q.is_empty() { !i.albumy.is_empty() } else { q.iter().all(|s| i.hladat.contains(s.as_str())) }
        };
        (0..self.interpreti.len()).filter(|i| sedi(&self.interpreti[*i])).collect()
    }

    pub fn s_albumami(&self) -> usize {
        self.interpreti.iter().filter(|i| !i.albumy.is_empty()).count()
    }
}

/// Ako dobre názov vyhovuje: 0 celý, 1 začína sa ním, 2 je v ňom, 3 pomohol aj interpret alebo album.
fn zhoda(q: &[String], cele: &str, nazov: &str, ostatne: &str) -> Option<u8> {
    if q.is_empty() || !q.iter().any(|s| nazov.contains(s.as_str())) {
        return None;
    }
    if q.iter().all(|s| nazov.contains(s.as_str())) {
        return Some(if nazov == cele { 0 } else { 2 - u8::from(nazov.starts_with(cele)) });
    }
    q.iter().all(|s| nazov.contains(s.as_str()) || ostatne.contains(s.as_str())).then_some(3)
}

/// Album rozpracovaný pred zoradením knižnice.
struct Polotovar {
    skupina: Skupina,
    interpret: Option<usize>,
    rok: u16,
}

fn zloz(vstup: Vec<(usize, Arc<Zaznam>)>, skupiny: Vec<Skupina>, korene: &[Koren]) -> Kniznica {
    let udaje = |i: usize| vstup[i].1.udaje.as_ref();
    let mut mena = Mena::default();
    let mut interpret_i = vec![0usize; vstup.len()];
    let mut albumy: Vec<Polotovar> = Vec::with_capacity(skupiny.len());
    for skupina in skupiny {
        let interpret = skupina.interpret.as_deref().map(|i| mena.pridaj(i, skupina.skladby.len()));
        for (i, ..) in &skupina.skladby {
            let text = udaje(*i).map_or("", |u| u.interpret.as_str());
            interpret_i[*i] = mena.pridaj(interpret_skladby(text, skupina.interpret.as_deref()), 1);
        }
        let mut roky: HashMap<u16, usize> = HashMap::new();
        let znamy = |i: usize| udaje(i).map(|u| u.rok).filter(|r| *r > 0);
        skupina.skladby.iter().filter_map(|s| znamy(s.0)).for_each(|r| *roky.entry(r).or_default() += 1);
        let rok = roky.into_iter().max_by_key(|(r, n)| (*n, Reverse(*r))).map_or(0, |x| x.0);
        albumy.push(Polotovar { skupina, interpret, rok });
    }

    // interpreti podľa abecedy
    let nazvy = mena.vysledok();
    let kluce: Vec<(Vec<u16>, &String)> = nazvy.iter().map(|n| (abeceda(n), n)).collect();
    let poradie_i = poradia(&kluce);
    let mut interpreti: Vec<Interpret> = nazvy
        .iter()
        .zip(&kluce)
        .map(|(n, k)| Interpret {
            id: lyra_stiahnutie::plan::fnv1a(rovnako(n).as_bytes()),
            nazov: n.clone(),
            albumy: Vec::new(),
            skladby: Vec::new(),
            trvanie_s: 0,
            pismeno: pismeno(&k.0),
            hladat: rovnako(n).into(),
        })
        .collect();
    let rozni = abeceda(ROZNI);
    // výberovky sa radia, akoby ich interpret bol „Rôzni interpreti“
    let miesto = |i: Option<usize>| match i {
        Some(i) => (poradie_i[i] as usize) * 2 + 1,
        None => kluce.iter().filter(|k| k.0 < rozni).count() * 2,
    };

    // poradie albumov v knižnici: interpret, názov, rok
    let kluce_a: Vec<(Vec<u16>, &str)> =
        albumy.iter().map(|a| (abeceda(&a.skupina.nazov), a.skupina.nazov.as_str())).collect();
    let mut poradie: Vec<usize> = (0..albumy.len()).collect();
    poradie.sort_by(|a, b| {
        let k = |i: usize| (miesto(albumy[i].interpret), &kluce_a[i], albumy[i].rok, albumy[i].skupina.id);
        k(*a).cmp(&k(*b))
    });
    let podla_nazvu: Vec<_> = poradie.iter().map(|i| &kluce_a[*i]).collect();
    let podla_nazvu = poradia(&podla_nazvu);
    let pismena_a: Vec<&'static str> = poradie.iter().map(|i| pismeno(&kluce_a[*i].0)).collect();

    let mut zanre = Mena::default();
    let mut albumov_zanru: Vec<usize> = Vec::new();
    // koľko albumov má v priečinku súbory: obrázok priečinka patrí albumu, len keď je v ňom sám
    let mut albumy_priecinka: HashMap<(usize, &str), HashSet<usize>> = HashMap::new();
    for (a, p) in albumy.iter().enumerate() {
        for (i, ..) in &p.skupina.skladby {
            let (koren, z) = &vstup[*i];
            let priecinok = z.cesta.rsplit_once('/').map_or("", |p| p.0);
            albumy_priecinka.entry((*koren, priecinok)).or_default().insert(a);
            if let Some((nad, _)) = priecinok.rsplit_once('/') {
                albumy_priecinka.entry((*koren, nad)).or_default().insert(a);
            }
        }
    }

    let mut k = Kniznica { korene: korene.iter().map(|k| k.cesta.clone()).collect(), ..Kniznica::default() };
    for (n, i) in poradie.iter().enumerate() {
        let p = &mut albumy[*i];
        let mut skladby = std::mem::take(&mut p.skupina.skladby);
        // bez čísla podľa mena súboru, za očíslovanými
        skladby.sort_by_cached_key(|(i, disk, cislo)| {
            let cesta = &vstup[*i].1.cesta;
            (*disk, if *cislo == 0 { u16::MAX } else { *cislo }, abeceda(cesta), cesta.clone())
        });
        let zaznamy = || skladby.iter().map(|s| (vstup[s.0].0, &vstup[s.0].1));
        let v_skladbe =
            zaznamy().find(|(_, z)| z.udaje.as_ref().is_some_and(|u| u.obal)).map(|(koren, z)| ZdrojObalu {
                koren,
                cesta: z.cesta.clone(),
                velkost: z.velkost,
                cas: z.cas,
                v_skladbe: true,
            });
        let v_priecinku = || {
            let (koren, z) = zaznamy().next()?;
            let priecinok = z.cesta.rsplit_once('/').map_or("", |p| p.0);
            let nad = priecinok.rsplit_once('/').map(|p| p.0);
            [Some(priecinok), nad].into_iter().flatten().find_map(|p| {
                let sam = albumy_priecinka.get(&(koren, p)).is_some_and(|a| a.len() == 1);
                let o = korene[koren].obrazky.get(p).filter(|_| sam)?;
                Some(ZdrojObalu {
                    koren,
                    cesta: o.cesta.clone(),
                    velkost: o.velkost,
                    cas: o.cas,
                    v_skladbe: false,
                })
            })
        };
        let mut pocty: HashMap<usize, usize> = HashMap::new();
        for (_, z) in zaznamy() {
            for t in z.udaje.iter().flat_map(|u| u.zanre.split(';')).filter(|t| !t.is_empty()) {
                *pocty.entry(zanre.pridaj(t, 1)).or_default() += 1;
            }
        }
        let mut moje: Vec<(usize, usize)> = pocty.into_iter().collect();
        moje.sort_by_key(|(z, n)| (Reverse(*n), *z));
        for (z, _) in &moje {
            if albumov_zanru.len() <= *z {
                albumov_zanru.resize(*z + 1, 0);
            }
            albumov_zanru[*z] += 1;
        }
        let mut kvality: HashMap<&str, usize> = HashMap::new();
        zaznamy()
            .filter_map(|(_, z)| z.udaje.as_ref())
            .for_each(|u| *kvality.entry(&u.kvalita).or_default() += 1);
        let kvalita = kvality.into_iter().max_by_key(|(k, n)| (*n, *k)).map_or("", |x| x.0).to_string();
        let od = k.skladby.len();
        let interpret_albumu = p.interpret.map(|i| nazvy[i].as_str());
        let disky = skladby.iter().any(|s| s.1 > 1);
        let album = Album {
            id: p.skupina.id,
            nazov: p.skupina.nazov.clone(),
            interpret: p.interpret.map(|i| poradie_i[i] as usize),
            rok: p.rok,
            zanre: moje.into_iter().map(|x| x.0).collect(),
            kvalita,
            skladby: od..od + skladby.len(),
            trvanie_s: zaznamy().map(|(_, z)| sekund(z)).sum(),
            pridane: zaznamy().map(|(_, z)| z.pridane).max().unwrap_or(0),
            disky,
            obal: v_skladbe.or_else(v_priecinku),
            hladat: [rovnako(&p.skupina.nazov).into(), rovnako(interpret_albumu.unwrap_or(ROZNI)).into()],
            poradie: [podla_nazvu[n], n as u32],
            pismena: [pismena_a[n], p.interpret.map_or_else(|| pismeno(&rozni), |i| pismeno(&kluce[i].0))],
        };
        for (i, disk, cislo) in skladby {
            let (koren, z) = &vstup[i];
            let nazov = z.udaje.as_ref().map_or("", |u| u.nazov.as_str());
            let interpret = z.udaje.as_ref().map_or("", |u| u.interpret.as_str());
            k.skladby.push(Skladba {
                zaznam: z.clone(),
                koren: *koren,
                album: n,
                interpret: poradie_i[interpret_i[i]] as usize,
                disk,
                cislo,
                hladat: [
                    rovnako(nazov).into(),
                    format!("{} {} {}", rovnako(interpret), album.hladat[1], album.hladat[0]).into(),
                ],
                poradie: [0, 0, 0],
                pismeno: "",
            });
        }
        k.trvanie_s += album.trvanie_s;
        k.albumy.push(album);
    }

    // poradia skladieb podľa názvu, interpreta a albumu
    let kluce_s: Vec<(Vec<u16>, &str)> =
        k.skladby.iter().map(|s| (abeceda(&s.udaje().nazov), s.udaje().nazov.as_str())).collect();
    let nazov = poradia(&kluce_s);
    let pismena_s: Vec<&'static str> = kluce_s.iter().map(|x| pismeno(&x.0)).collect();
    drop(kluce_s);
    let interpret = poradia(&k.skladby.iter().enumerate().map(|(i, s)| (s.interpret, i)).collect::<Vec<_>>());
    let album = k.skladby.iter().enumerate().map(|(i, s)| (k.albumy[s.album].poradie[0], i));
    let album = poradia(&album.collect::<Vec<_>>());
    for (i, s) in k.skladby.iter_mut().enumerate() {
        (s.poradie, s.pismeno) = ([nazov[i], interpret[i], album[i]], pismena_s[i]);
    }
    k.podla_cisla = k.skladby.iter().enumerate().map(|(i, s)| (s.id(), i)).collect();

    // interpreti v poradí abecedy a čo ktorému patrí
    interpreti.sort_by_cached_key(|i| (abeceda(&i.nazov), i.nazov.clone()));
    for (n, a) in k.albumy.iter().enumerate() {
        if let Some(i) = a.interpret {
            interpreti[i].albumy.push(n);
        }
    }
    for i in &mut interpreti {
        i.albumy.sort_by_key(|a| (Reverse(k.albumy[*a].rok), k.albumy[*a].poradie[0]));
        i.skladby = i.albumy.iter().flat_map(|a| k.albumy[*a].skladby.clone()).collect();
    }
    for (n, s) in k.skladby.iter().enumerate() {
        if k.albumy[s.album].interpret != Some(s.interpret) {
            interpreti[s.interpret].skladby.push(n);
        }
    }
    for i in &mut interpreti {
        i.trvanie_s = k.trvanie(i.skladby.iter().copied());
    }
    k.interpreti = interpreti;

    // žánre od najčastejšieho
    let nazvy = zanre.vysledok();
    albumov_zanru.resize(nazvy.len(), 0);
    let mut v: Vec<usize> = (0..nazvy.len()).collect();
    v.sort_by_key(|i| (Reverse(albumov_zanru[*i]), abeceda(&nazvy[*i])));
    let mut kam = vec![0; v.len()];
    v.iter().enumerate().for_each(|(n, i)| kam[*i] = n);
    k.zanre = v.iter().map(|i| (nazvy[*i].clone(), albumov_zanru[*i])).collect();
    k.albumy.iter_mut().flat_map(|a| &mut a.zanre).for_each(|z| *z = kam[*z]);
    k
}

#[cfg(test)]
pub(crate) mod skusky {
    use super::*;
    use std::path::PathBuf;

    /// Vymyslený súbor: cesta, názov, interpret, album, interpret albumu, rok, číslo, žánre.
    pub(crate) type Riadok =
        (&'static str, &'static str, &'static str, &'static str, &'static str, u16, u16, &'static str);

    pub(crate) fn koren(v: &[Riadok]) -> Koren {
        let mut k = Koren::novy(PathBuf::from("/hudba"));
        for (i, (cesta, nazov, interpret, album, interpret_albumu, rok, cislo, zanre)) in v.iter().enumerate()
        {
            let udaje = Some(Udaje {
                nazov: (*nazov).into(),
                interpret: (*interpret).into(),
                album: (*album).into(),
                interpret_albumu: (*interpret_albumu).into(),
                zanre: (*zanre).into(),
                rok: *rok,
                cislo: *cislo,
                trvanie_ms: 100_000 + 1000 * i as u32,
                kvalita: "FLAC 16/44".into(),
                ..Udaje::default()
            });
            k.zaznamy.push(Arc::new(Zaznam {
                id: i as u64 + 1,
                cesta: (*cesta).into(),
                velkost: 1,
                cas: 1,
                pridane: 1000 + i as i64,
                chyba_od: None,
                udaje,
            }));
        }
        k
    }

    pub(crate) const ZBIERKA: [Riadok; 8] = [
        ("t/rieka/1.flac", "Hmla", "Trio Lampáš", "Most cez rieku", "Trio Lampáš", 2023, 1, "Jazz"),
        (
            "t/rieka/2.flac",
            "Čierny čaj",
            "Trio Lampáš feat. Hana Brezová",
            "Most cez rieku",
            "Trio Lampáš",
            2023,
            2,
            "Jazz;Blues",
        ),
        ("t/polnoc/1.flac", "Šum", "trio lampas", "Polnoc", "", 2026, 1, "jazz"),
        ("h/1.flac", "Cesta", "Hana Brezová", "Zimná pošta", "", 2020, 1, "Folk"),
        ("h/2.flac", "Chata", "Hana Brezová", "Zimná pošta", "", 2020, 2, "Folk"),
        ("v/1.mp3", "Leto", "Kapela 9", "Hity", "Various Artists", 0, 1, ""),
        ("v/2.mp3", "Hmla nad mestom", "Hana Brezová", "Hity", "Various Artists", 0, 2, ""),
        ("v/3.mp3", "10 minút", "Severák", "Hity", "Various Artists", 0, 3, ""),
    ];

    fn nazvy(k: &Kniznica, v: &[usize]) -> Vec<String> {
        v.iter().map(|i| k.skladby[*i].udaje().nazov.clone()).collect()
    }

    #[test]
    fn zlozenie() {
        let k = Kniznica::zostav(&[koren(&ZBIERKA)]);
        let albumy: Vec<_> =
            k.albumy.iter().map(|a| (a.nazov.as_str(), k.meno_interpreta(a), a.rok)).collect();
        assert_eq!(
            albumy,
            [
                ("Zimná pošta", "Hana Brezová", 2020),
                ("Hity", ROZNI, 0),
                ("Most cez rieku", "Trio Lampáš", 2023),
                ("Polnoc", "Trio Lampáš", 2026),
            ]
        );
        let ludia: Vec<_> =
            k.interpreti.iter().map(|i| (i.nazov.as_str(), i.albumy.len(), i.skladby.len())).collect();
        // hosť vlastnú stránku nemá, výberovka pridá skladby všetkým trom
        assert_eq!(
            ludia,
            [("Hana Brezová", 1, 3), ("Kapela 9", 0, 1), ("Severák", 0, 1), ("Trio Lampáš", 2, 3)]
        );
        assert_eq!(k.s_albumami(), 2);
        let trio = &k.interpreti[3];
        assert_eq!(k.albumy[trio.albumy[0]].nazov, "Polnoc", "najnovší prvý");
        assert_eq!(k.interpret_textom(&k.skladby[k.skladba(2).unwrap()]), "Trio Lampáš feat. Hana Brezová");
        assert_eq!(k.zanre, [("Jazz".to_string(), 2), ("Blues".into(), 1), ("Folk".into(), 1)]);
        assert_eq!(k.trvanie_s, (0..8).map(|i| 100 + i).sum::<u64>());
        assert_eq!(k.subor(k.skladba(4).unwrap()).unwrap(), PathBuf::from("/hudba/h/1.flac"));
        assert!(
            k.album(k.albumy[1].id) == Some(1) && k.interpret(trio.id) == Some(3) && k.skladba(99).is_none()
        );
        assert!(Kniznica::zostav(&[]).skladby.is_empty());
    }

    #[test]
    fn radenie_podla_abecedy() {
        let k = Kniznica::zostav(&[koren(&ZBIERKA)]);
        let mut v: Vec<usize> = (0..k.skladby.len()).collect();
        k.zorad(&mut v, Radenie::Nazov, false);
        assert_eq!(
            nazvy(&k, &v),
            ["10 minút", "Cesta", "Čierny čaj", "Hmla", "Hmla nad mestom", "Chata", "Leto", "Šum"]
        );
        assert_eq!(
            k.pismena_skladieb(&v, Radenie::Nazov).unwrap(),
            [("#", 0), ("C", 1), ("Č", 2), ("H", 3), ("Ch", 5), ("L", 6), ("Š", 7)]
        );
        k.zorad(&mut v, Radenie::Pridane, false);
        assert_eq!(nazvy(&k, &v)[0], "10 minút");
        k.zorad(&mut v, Radenie::Dlzka, true);
        assert_eq!(nazvy(&k, &v)[7], "Hmla", "najdlhšia prvá");
        k.zorad(&mut v, Radenie::Interpret, false);
        assert_eq!(nazvy(&k, &v)[..4], ["Cesta", "Chata", "Hmla nad mestom", "Leto"]);
        k.zorad(&mut v, Radenie::Album, false);
        assert_eq!(nazvy(&k, &v)[..4], ["Leto", "Hmla nad mestom", "10 minút", "Hmla"]);
        assert!(k.pismena_skladieb(&v, Radenie::Dlzka).is_none());
        let a = |r, naopak| k.vyber_albumy(&[], "", r, naopak);
        assert_eq!(a(RadenieAlbumov::Nazov, false), [1, 2, 3, 0]);
        assert_eq!(a(RadenieAlbumov::Rok, false), [3, 2, 0, 1]);
        assert_eq!(a(RadenieAlbumov::Pridane, false), [1, 0, 3, 2]);
        assert_eq!(a(RadenieAlbumov::Interpret, true), [3, 2, 1, 0]);
        assert_eq!(
            k.vyber_albumy(&["Folk".into(), "Blues".into()], "", RadenieAlbumov::Nazov, false),
            [2, 0]
        );
        let p = k.pismena_albumov(&a(RadenieAlbumov::Interpret, false), RadenieAlbumov::Interpret).unwrap();
        assert_eq!(p, [("H", 0), ("R", 1), ("T", 2)]);
    }

    #[test]
    fn hladanie() {
        let k = Kniznica::zostav(&[koren(&ZBIERKA)]);
        let h = |t: &str| nazvy(&k, &k.hladaj_skladby(t));
        assert_eq!(h("hmla"), ["Hmla", "Hmla nad mestom"]);
        assert_eq!(h("CAJ"), ["Čierny čaj"], "bez diakritiky a uprostred názvu");
        assert_eq!(h("brezova hmla"), ["Hmla nad mestom"], "interpret pomáha");
        assert_eq!(h("lampas rieku sum"), Vec::<String>::new());
        assert_eq!(h("polnoc sum"), ["Šum"], "album pomáha");
        assert!(h("trio").is_empty() && h("  ").is_empty(), "samotný interpret je medzi interpretmi");
        let ludia: Vec<_> =
            k.vyber_interpretov("a").iter().map(|i| k.interpreti[*i].nazov.as_str()).collect();
        assert_eq!(ludia, ["Hana Brezová", "Kapela 9", "Severák", "Trio Lampáš"]);
        assert_eq!(k.vyber_interpretov("").len(), 2);
        assert_eq!(k.vyber_albumy(&[], "trio polnoc", RadenieAlbumov::Nazov, false), [3]);
    }

    #[test]
    fn obal_zo_skladby_alebo_priecinka() {
        let mut kor = koren(&ZBIERKA);
        let mut z = (*kor.zaznamy[1]).clone();
        z.udaje.as_mut().unwrap().obal = true;
        kor.zaznamy[1] = Arc::new(z);
        for p in ["t/rieka", "h", "", "t"] {
            let o =
                super::super::index::ObrazokPriecinka { cesta: format!("{p}/cover.jpg"), velkost: 1, cas: 1 };
            kor.obrazky.insert(p.into(), o);
        }
        let k = Kniznica::zostav(&[kor]);
        let obal = |i: usize| k.albumy[i].obal.as_ref().map(|o| (o.cesta.as_str(), o.v_skladbe));
        assert_eq!(obal(2), Some(("t/rieka/2.flac", true)), "obrázok v súbore má prednosť");
        assert_eq!(obal(0), Some(("h/cover.jpg", false)));
        assert_eq!(obal(3), None, "v spoločnom priečinku dvoch albumov nevie, ktorému obrázok patrí");
        assert_eq!(obal(1), None);
    }
}

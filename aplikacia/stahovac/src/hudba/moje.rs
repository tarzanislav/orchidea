//! **Moja hudba:** obľúbené skladby, albumy a rádiá, naposledy hrané, zoznamy skladieb a vlastné rádiá. Uložené sú
//! v `lyra.txt` v priečinku programu, nie v `pamat`, lebo znova sa z ničoho poskladať nedajú. Skladby sú v súbore len
//! ako čísla z knižnice. Adresa vlastného rádia ostáva v programe, na stránku ani do hlásení nejde.

use super::kniznica::Kniznica;
use crate::pamat::{bez_uniku, unik, vymen};
use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};

pub const SUBOR: &str = "lyra.txt";
const HLAVICKA: &str = "ORCHIDEA-LYRA 1";
pub const NAJVIAC_NAPOSLEDY: usize = 40;
const NAJVIAC_V_ZOZNAME: usize = 100_000;
const NAJVIAC_ZOZNAMOV: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zoznam {
    pub id: u64,
    pub nazov: String,
    pub skladby: Vec<u64>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct VlastneRadio {
    pub id: u64,
    pub nazov: String,
    pub adresa: String,
    /// `SK`, `CZ` alebo prázdne (svet)
    pub krajina: String,
}

impl std::fmt::Debug for VlastneRadio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "VlastneRadio({})", self.id)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Moje {
    /// od naposledy pridanej
    pub skladby: Vec<u64>,
    /// album a jedna jeho skladba: keď sa po úprave značiek zmení číslo albumu, nájde sa podľa nej
    pub albumy: Vec<(u64, u64)>,
    pub radia: Vec<String>,
    /// od naposledy hranej
    pub naposledy: Vec<u64>,
    pub zoznamy: Vec<Zoznam>,
    pub vlastne_radia: Vec<VlastneRadio>,
    posledne_id: u64,
    subor: PathBuf,
}

fn cisla(t: &str) -> Vec<u64> {
    t.split(' ').filter_map(|x| u64::from_str_radix(x, 16).ok()).collect()
}

fn zapis_cisla(v: &[u64]) -> String {
    v.iter().map(|x| format!("{x:x}")).collect::<Vec<_>>().join(" ")
}

impl Moje {
    pub fn nacitaj(priecinok: &Path) -> Moje {
        let subor = priecinok.join(SUBOR);
        let mut m = std::fs::read_to_string(&subor).map(|t| Moje::z_textu(&t)).unwrap_or_default();
        m.subor = subor;
        m
    }

    fn z_textu(t: &str) -> Moje {
        let mut m = Moje::default();
        let mut riadky = t.lines();
        if riadky.next() != Some(HLAVICKA) {
            return m;
        }
        for r in riadky {
            let p: Vec<&str> = r.split('\t').collect();
            match p[..] {
                ["skladby", v] => m.skladby = cisla(v),
                ["albumy", v] => {
                    let dvojica = |x: &str| {
                        let (a, s) = x.split_once(':')?;
                        Some((u64::from_str_radix(a, 16).ok()?, u64::from_str_radix(s, 16).ok()?))
                    };
                    m.albumy = v.split(' ').filter_map(dvojica).collect();
                }
                ["radia", v] => m.radia = v.split(' ').filter(|x| !x.is_empty()).map(String::from).collect(),
                ["naposledy", v] => m.naposledy = cisla(v),
                ["zoznam", id, nazov, v] => {
                    let Ok(id) = id.parse() else { continue };
                    m.zoznamy.push(Zoznam { id, nazov: bez_uniku(nazov), skladby: cisla(v) });
                    m.posledne_id = m.posledne_id.max(id);
                }
                ["radio", id, nazov, adresa, krajina] => {
                    let Ok(id) = id.parse() else { continue };
                    let (nazov, adresa) = (bez_uniku(nazov), bez_uniku(adresa));
                    m.vlastne_radia.push(VlastneRadio { id, nazov, adresa, krajina: krajina.into() });
                    m.posledne_id = m.posledne_id.max(id);
                }
                _ => {}
            }
        }
        m
    }

    fn text(&self) -> String {
        let albumy: Vec<String> = self.albumy.iter().map(|(a, s)| format!("{a:x}:{s:x}")).collect();
        let mut t = format!(
            "{HLAVICKA}\nskladby\t{}\nalbumy\t{}\nradia\t{}\nnaposledy\t{}\n",
            zapis_cisla(&self.skladby),
            albumy.join(" "),
            self.radia.join(" "),
            zapis_cisla(&self.naposledy)
        );
        for z in &self.zoznamy {
            let _ = writeln!(t, "zoznam\t{}\t{}\t{}", z.id, unik(&z.nazov), zapis_cisla(&z.skladby));
        }
        for r in &self.vlastne_radia {
            let _ = writeln!(t, "radio\t{}\t{}\t{}\t{}", r.id, unik(&r.nazov), unik(&r.adresa), r.krajina);
        }
        t
    }

    pub fn uloz(&self) -> io::Result<()> {
        if let Some(p) = self.subor.parent() {
            std::fs::create_dir_all(p)?;
        }
        vymen(&self.subor, &self.text())
    }

    pub fn oblub_skladbu(&mut self, id: u64, ano: bool) {
        self.skladby.retain(|x| *x != id);
        if ano {
            self.skladby.insert(0, id);
        }
    }

    pub fn oblub_radio(&mut self, id: &str, ano: bool) {
        self.radia.retain(|x| x != id);
        if ano {
            self.radia.insert(0, id.into());
        }
    }

    pub fn oblub_album(&mut self, k: &Kniznica, album: usize, ano: bool) {
        let a = &k.albumy[album];
        self.albumy.retain(|x| najdi_album(k, *x) != Some(album) && x.0 != a.id);
        if ano && let Some(s) = k.skladby.get(a.skladby.start) {
            self.albumy.insert(0, (a.id, s.id()));
        }
    }

    /// Obľúbené albumy, ktoré v knižnici práve sú.
    pub fn oblubene_albumy(&self, k: &Kniznica) -> Vec<usize> {
        let mut v: Vec<usize> = Vec::new();
        for a in self.albumy.iter().filter_map(|x| najdi_album(k, *x)) {
            if !v.contains(&a) {
                v.push(a);
            }
        }
        v
    }

    pub fn hrala(&mut self, id: u64) {
        self.naposledy.retain(|x| *x != id);
        self.naposledy.insert(0, id);
        self.naposledy.truncate(NAJVIAC_NAPOSLEDY);
    }

    pub fn zoznam(&self, id: u64) -> Option<&Zoznam> {
        self.zoznamy.iter().find(|z| z.id == id)
    }

    pub fn zoznam_na_zmenu(&mut self, id: u64) -> Option<&mut Zoznam> {
        self.zoznamy.iter_mut().find(|z| z.id == id)
    }

    fn nove_id(&mut self) -> u64 {
        self.posledne_id += 1;
        self.posledne_id
    }

    /// Nový zoznam; pri rovnakom mene pridá číslo. Vráti jeho číslo.
    pub fn novy_zoznam(&mut self, nazov: &str, skladby: Vec<u64>) -> Result<u64, String> {
        if self.zoznamy.len() >= NAJVIAC_ZOZNAMOV {
            return Err("Zoznamov je už priveľa, niektorý najprv zmaž.".into());
        }
        let volny = |n: &String| !self.zoznamy.iter().any(|z| z.nazov == *n);
        let nazov = std::iter::once(nazov.to_string())
            .chain((2u32..).map(|i| format!("{nazov} {i}")))
            .find(volny)
            .unwrap_or_default();
        let id = self.nove_id();
        self.zoznamy.push(Zoznam { id, nazov, skladby: Vec::new() });
        if let Some(z) = self.zoznamy.last_mut() {
            z.pridaj(&skladby);
        }
        Ok(id)
    }

    pub fn premenuj(&mut self, id: u64, nazov: &str) -> Result<(), String> {
        if self.zoznamy.iter().any(|z| z.nazov == nazov && z.id != id) {
            return Err(format!("Zoznam {nazov} už máš."));
        }
        self.zoznam_na_zmenu(id).ok_or("Zoznam už nie je.")?.nazov = nazov.into();
        Ok(())
    }

    pub fn pridaj_radio(&mut self, nazov: &str, adresa: &str, krajina: &str) -> u64 {
        let id = self.nove_id();
        let r = VlastneRadio { id, nazov: nazov.into(), adresa: adresa.into(), krajina: krajina.into() };
        self.vlastne_radia.push(r);
        id
    }
}

fn najdi_album(k: &Kniznica, (album, skladba): (u64, u64)) -> Option<usize> {
    k.album(album).or_else(|| k.skladba(skladba).map(|i| k.skladby[i].album))
}

impl Zoznam {
    /// Pridá skladby, ktoré v zozname ešte nie sú; vráti ich počet.
    pub fn pridaj(&mut self, skladby: &[u64]) -> usize {
        let mut je: std::collections::HashSet<u64> = self.skladby.iter().copied().collect();
        let predtym = self.skladby.len();
        for s in skladby {
            if self.skladby.len() < NAJVIAC_V_ZOZNAME && je.insert(*s) {
                self.skladby.push(*s);
            }
        }
        self.skladby.len() - predtym
    }

    pub fn odober(&mut self, skladba: u64) {
        self.skladby.retain(|s| *s != skladba);
    }

    /// Presunie skladbu na miesto `na`.
    pub fn presun(&mut self, skladba: u64, na: usize) {
        let Some(i) = self.skladby.iter().position(|s| *s == skladba) else { return };
        let s = self.skladby.remove(i);
        self.skladby.insert(na.min(self.skladby.len()), s);
    }
}

#[cfg(test)]
mod skusky {
    use super::super::index::Koren;
    use super::super::kniznica::skusky::{ZBIERKA, koren};
    use super::*;

    #[test]
    fn tam_a_spat() {
        let d = std::env::temp_dir().join(format!("orchidea-lyra-moje-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut m = Moje::nacitaj(&d);
        assert_eq!((m.zoznamy.len(), m.naposledy.len()), (0, 0));
        m.oblub_skladbu(0xabc, true);
        m.oblub_skladbu(5, true);
        m.oblub_radio("rv1", true);
        for i in 0..60 {
            m.hrala(i);
        }
        m.hrala(30);
        let z = m.novy_zoznam("Do\tauta", vec![1, 2, 1, 3]).unwrap();
        let druhy = m.novy_zoznam("Do\tauta", Vec::new()).unwrap();
        let radio = m.pridaj_radio("Moje rádio", "https://radio.example/a", "SK");
        assert!(z != druhy && druhy != radio);
        m.uloz().unwrap();
        let mut n = Moje::nacitaj(&d);
        assert_eq!(n, m);
        assert_eq!(
            (n.skladby.clone(), n.naposledy.len(), n.naposledy[..2].to_vec()),
            (vec![5, 0xabc], 40, vec![30, 59])
        );
        assert_eq!(
            (n.zoznam(z).unwrap().skladby.clone(), n.zoznam(druhy).unwrap().nazov.as_str()),
            (vec![1, 2, 3], "Do\tauta 2")
        );
        // číslo po zmazaní sa neopakuje ani po novom spustení
        n.zoznamy.clear();
        assert!(n.novy_zoznam("X", Vec::new()).unwrap() > radio);
        assert!(!format!("{m:?}").contains("radio.example"));
        assert_eq!(Moje::z_textu("niečo iné\nskladby\t1").skladby, Vec::<u64>::new());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn zoznam_skladieb() {
        let mut m = Moje::default();
        let a = m.novy_zoznam("A", vec![1, 2, 3]).unwrap();
        let b = m.novy_zoznam("B", Vec::new()).unwrap();
        assert!(m.premenuj(b, "A").unwrap_err().contains("už máš") && m.premenuj(a, "A").is_ok());
        assert!(m.premenuj(99, "C").is_err());
        let z = m.zoznam_na_zmenu(a).unwrap();
        assert_eq!((z.pridaj(&[3, 4, 4]), z.pridaj(&[1])), (1, 0));
        z.presun(4, 0);
        z.presun(1, 99);
        z.odober(2);
        assert_eq!(z.skladby, [4, 3, 1]);
    }

    #[test]
    fn oblubeny_album_prezije_zmenu_znaciek() {
        let mut kor: Koren = koren(&ZBIERKA);
        let k = Kniznica::zostav(std::slice::from_ref(&kor));
        let mut m = Moje::default();
        m.oblub_album(&k, 2, true);
        m.oblub_album(&k, 0, true);
        assert_eq!(m.oblubene_albumy(&k), [0, 2]);
        for z in &mut kor.zaznamy[..2] {
            std::sync::Arc::make_mut(z).udaje.as_mut().unwrap().album = "Most cez rieku (Deluxe)".into();
        }
        let k = Kniznica::zostav(&[kor]);
        assert_eq!(m.oblubene_albumy(&k).len(), 2);
        assert!(k.albumy[m.oblubene_albumy(&k)[1]].nazov.ends_with("(Deluxe)"));
        m.oblub_album(&k, m.oblubene_albumy(&k)[1], false);
        assert_eq!((m.oblubene_albumy(&k), m.albumy.len()), (vec![0], 1));
    }
}

//! **Metaúdaje ICY** internetového rádia (SHOUTcast a Icecast) – de facto spôsob, žiadna norma (D5).
//!
//! Klient pošle v žiadosti HTTP hlavičku `Icy-MetaData: 1`; server, ktorý metaúdaje vkladá, odpovie hlavičkou
//! `icy-metaint: N`. Potom v tele odpovede po každých **N bajtoch zvuku** nasleduje jeden bajt dĺžky `L` a
//! `16 · L` bajtov textu (doplnené nulami), napríklad `StreamTitle='Interpret - Skladba';StreamUrl='…';`.
//! `L = 0` znamená „bez zmeny“. Zvuk (MP3, AAC ADTS, Ogg) ide po oddelení ďalej do [`ZivyZdroj`].
//!
//! Text nemá určené kódovanie: platné UTF-8 sa vezme ako UTF-8, inak ako ISO 8859-1 (každý bajt jeden znak).
//! Názov skladby je text medzi `StreamTitle='` a `';` (apostrof v názve tak nevadí).

use crate::zivy::ZivyZdroj;
use orchidea_jadro::{Chyba, Vysledok};

/// Najväčší interval metaúdajov, ktorý sa prijme (servery posielajú typicky 8 192 alebo 16 000 B).
pub const NAJVACSI_INTERVAL: usize = 1 << 20;

/// Oddeľovač metaúdajov ICY z tela odpovede HTTP.
#[derive(Debug, Clone)]
pub struct OddelovacIcy {
    interval: usize,
    /// Bajtov zvuku do ďalšieho bloku metaúdajov.
    do_metaudajov: usize,
    /// Rozpracovaný blok metaúdajov a koľko jeho bajtov ešte chýba (`None` = čaká sa na bajt dĺžky).
    blok: Vec<u8>,
    zostava_bloku: Option<usize>,
    v_bloku: bool,
    nazov: Option<String>,
    zmena: bool,
    blokov: u64,
}

impl OddelovacIcy {
    /// Oddeľovač pre hodnotu hlavičky `icy-metaint` (1 … [`NAJVACSI_INTERVAL`]).
    pub fn novy(interval: usize) -> Vysledok<OddelovacIcy> {
        if interval == 0 || interval > NAJVACSI_INTERVAL {
            return Err(Chyba::PoskodeneData(format!("ICY: interval metaúdajov {interval} mimo 1 … 1 MiB")));
        }
        Ok(OddelovacIcy {
            interval,
            do_metaudajov: interval,
            blok: Vec::new(),
            zostava_bloku: None,
            v_bloku: false,
            nazov: None,
            zmena: false,
            blokov: 0,
        })
    }

    /// Spracuje prijaté bajty tela odpovede: zvuk pridá do `zdroj`, metaúdaje si nechá. Vráti počet spracovaných
    /// bajtov vstupu – menej ako `vstup.len()` len pri plnom okne zdroja (zvyšok poslať neskôr; KLÍČ číta zo
    /// spojenia najviac [`ZivyZdroj::volne`] bajtov, potom sa spracuje vždy všetko).
    pub fn pridaj(&mut self, vstup: &[u8], zdroj: &ZivyZdroj) -> usize {
        let mut i = 0;
        while i < vstup.len() {
            if self.v_bloku {
                match self.zostava_bloku {
                    None => {
                        let n = 16 * vstup[i] as usize;
                        i += 1;
                        if n == 0 {
                            self.v_bloku = false;
                            self.blokov += 1;
                        } else {
                            self.zostava_bloku = Some(n);
                            self.blok.clear();
                        }
                    }
                    Some(n) => {
                        let k = n.min(vstup.len() - i);
                        self.blok.extend_from_slice(&vstup[i..i + k]);
                        i += k;
                        if k == n {
                            self.zostava_bloku = None;
                            self.v_bloku = false;
                            self.blokov += 1;
                            if let Some(t) = nazov_skladby(&self.blok)
                                && self.nazov.as_deref() != Some(t.as_str())
                            {
                                self.nazov = Some(t);
                                self.zmena = true;
                            }
                        } else {
                            self.zostava_bloku = Some(n - k);
                        }
                    }
                }
                continue;
            }
            let k = self.do_metaudajov.min(vstup.len() - i);
            let prijate = zdroj.pridaj(&vstup[i..i + k]);
            i += prijate;
            self.do_metaudajov -= prijate;
            if self.do_metaudajov == 0 {
                self.do_metaudajov = self.interval;
                self.v_bloku = true;
            }
            if prijate < k {
                break;
            }
        }
        i
    }

    /// Posledný názov skladby (`StreamTitle`), ak ho server poslal.
    pub fn nazov(&self) -> Option<&str> {
        self.nazov.as_deref()
    }

    /// Zmenil sa názov od posledného volania? (Pre obrazovku LÝRY – prekresliť len pri zmene.)
    pub fn zmena(&mut self) -> bool {
        std::mem::take(&mut self.zmena)
    }

    /// Počet prijatých blokov metaúdajov (aj prázdnych).
    pub fn blokov(&self) -> u64 {
        self.blokov
    }
}

/// Názov skladby z bloku metaúdajov ICY (`StreamTitle='…';`).
pub fn nazov_skladby(blok: &[u8]) -> Option<String> {
    let koniec = blok.iter().rposition(|&b| b != 0).map_or(0, |k| k + 1);
    let blok = &blok[..koniec];
    const ZACIATOK: &[u8] = b"StreamTitle='";
    let od = blok.windows(ZACIATOK.len()).position(|w| w == ZACIATOK)? + ZACIATOK.len();
    let zvysok = &blok[od..];
    let po =
        zvysok.windows(2).position(|w| w == b"';").or_else(|| zvysok.iter().rposition(|&b| b == b'\''))?;
    let t = &zvysok[..po];
    let text = match std::str::from_utf8(t) {
        Ok(s) => s.to_string(),
        Err(_) => t.iter().map(|&b| b as char).collect(),
    };
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::zdroj::ZdrojBajtov;

    fn blok(text: &[u8]) -> Vec<u8> {
        let l = text.len().div_ceil(16);
        let mut b = vec![l as u8];
        b.extend_from_slice(text);
        b.resize(1 + 16 * l, 0);
        b
    }

    #[test]
    fn nazvy() {
        assert_eq!(nazov_skladby(b"StreamTitle='A - B';StreamUrl='x';\0\0").as_deref(), Some("A - B"));
        assert_eq!(nazov_skladby(b"StreamTitle='Rock'n'Roll';").as_deref(), Some("Rock'n'Roll"));
        assert_eq!(nazov_skladby("StreamTitle='Dvořák';".as_bytes()).as_deref(), Some("Dvořák"));
        assert_eq!(nazov_skladby(b"StreamTitle='Caf\xe9';").as_deref(), Some("Café")); // ISO 8859-1
        assert_eq!(nazov_skladby(b"StreamTitle='';"), None);
        assert_eq!(nazov_skladby(b"StreamUrl='x';"), None);
        assert_eq!(nazov_skladby(b"StreamTitle='bez konca"), None);
    }

    #[test]
    fn oddelenie_po_kuskoch() {
        let n = 1000;
        let zvuk: Vec<u8> = (0..10_500u32).map(|i| (i * 7 % 251) as u8).collect();
        let meta =
            [blok(b"StreamTitle='Prva';"), vec![0], blok(b"StreamTitle='Druha';StreamUrl='u';"), vec![0]];
        let mut prud = Vec::new();
        for (k, kus) in zvuk.chunks(n).enumerate() {
            prud.extend_from_slice(kus);
            if kus.len() == n {
                prud.extend_from_slice(meta.get(k).map_or(&[0u8][..], |m| &m[..]));
            }
        }
        for dlzka_kusa in [1usize, 3, 17, 999, 1000, 1001, 4096, prud.len()] {
            let z = ZivyZdroj::novy(1 << 20);
            let mut o = OddelovacIcy::novy(n).unwrap();
            let mut nazvy = Vec::new();
            for kus in prud.chunks(dlzka_kusa) {
                assert_eq!(o.pridaj(kus, &z), kus.len());
                if o.zmena() {
                    nazvy.push(o.nazov().unwrap().to_string());
                }
            }
            let mut von = vec![0u8; zvuk.len() + 10];
            let m = z.citaj_na(0, &mut von).unwrap();
            assert_eq!(&von[..m], &zvuk[..], "kúsky po {dlzka_kusa}");
            assert_eq!(o.blokov(), 10);
            match dlzka_kusa {
                1 => assert_eq!(nazvy, ["Prva", "Druha"]),
                d if d == prud.len() => assert_eq!(nazvy, ["Druha"]), // jedno volanie – hlási sa posledný
                _ => {}
            }
            assert_eq!(o.nazov(), Some("Druha"));
        }
    }

    #[test]
    fn plne_okno_spatny_tlak() {
        let z = ZivyZdroj::novy(64 << 10);
        let mut o = OddelovacIcy::novy(8192).unwrap();
        let mut prud = Vec::new();
        for _ in 0..20 {
            prud.extend(std::iter::repeat_n(0x55u8, 8192));
            prud.extend(blok(b"StreamTitle='X';"));
        }
        let mut i = o.pridaj(&prud, &z);
        assert!(i < prud.len());
        assert_eq!(z.volne(), 0);
        while i < prud.len() {
            z.uvolni_pred(z.dlzka());
            i += o.pridaj(&prud[i..], &z);
        }
        assert_eq!(z.prijatych(), 20 * 8192);
        assert_eq!((o.blokov(), o.nazov()), (20, Some("X")));
        assert!(OddelovacIcy::novy(0).is_err());
    }
}

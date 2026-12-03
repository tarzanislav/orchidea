//! Náhľady priečinka bez importu: zoznam obrázkov podľa podpisu (nie podľa prípony), rýchly náhľad každého
//! súboru a ich tvorba na pozadí s obmedzeným počtom vlákien.
//!
//! - nič sa nekopíruje ani neukladá do knižnice – priečinok sa len číta,
//! - JPEG sa dekóduje rovno zmenšený (1/2–1/8 v oblasti DCT), ostatné formáty celé a zmenšia sa Lanczosom,
//! - náhľad je vždy 8-bitové sRGB (s alfou, ak ju obrázok má), natočený podľa Exif; profil ICC sa prevedie
//!   do sRGB balíkom `farba`, lineárne a plávajúce obrazy sa zakódujú krivkou sRGB (orezanie na 0–1),
//! - náhľady na pozadí: jedno pracovné vlákno v zadanom poradí (najprv viditeľné), zrušenie, udalosti.

use orchidea_formaty::Format;
pub use orchidea_formaty::nahlad::{na_zobrazenie, nahlad_z_dat, natoc};
use orchidea_formaty::obraz::{Limity, Obraz};
use orchidea_jadro::{Chyba, Vysledok, paralel};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::SystemTime;

/// Obrázok v priečinku.
#[derive(Debug, Clone, PartialEq)]
pub struct Polozka {
    pub cesta: PathBuf,
    pub format: Format,
    pub bajtov: u64,
    pub zmenene: Option<SystemTime>,
}

/// Obrázky v priečinku (len podľa podpisu prvých bajtov), zoradené podľa mena bez ohľadu na veľkosť písmen
/// a s číslami podľa hodnoty („foto2“ pred „foto10“).
pub fn zoznam(priecinok: &Path) -> Vysledok<Vec<Polozka>> {
    let mut v = Vec::new();
    let citac = std::fs::read_dir(priecinok)
        .map_err(|e| Chyba::VstupVystup(format!("{}: {e}", priecinok.display())))?;
    for e in citac.flatten() {
        let cesta = e.path();
        let Ok(m) = e.metadata() else { continue };
        if !m.is_file() {
            continue;
        }
        let mut hlavicka = [0u8; 32];
        let n = std::fs::File::open(&cesta).and_then(|mut f| f.read(&mut hlavicka)).unwrap_or(0);
        if let Some(format) = orchidea_formaty::rozpoznaj(&hlavicka[..n]) {
            v.push(Polozka { cesta, format, bajtov: m.len(), zmenene: m.modified().ok() });
        }
    }
    v.sort_by(|a, b| prirodzene(&a.cesta.to_string_lossy(), &b.cesta.to_string_lossy()));
    Ok(v)
}

/// Prirodzené poradie mien (čísla podľa hodnoty, písmená bez ohľadu na veľkosť).
fn prirodzene(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(p), Some(q)) if p.is_ascii_digit() && q.is_ascii_digit() => {
                let cislo = |i: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = i.peek().copied().filter(char::is_ascii_digit) {
                        s.push(c);
                        i.next();
                    }
                    s
                };
                let (s, t) = (cislo(&mut x), cislo(&mut y));
                let (s0, t0) = (s.trim_start_matches('0'), t.trim_start_matches('0'));
                let o = s0.len().cmp(&t0.len()).then(s0.cmp(t0));
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
            }
            (Some(p), Some(q)) => {
                let o = p.to_lowercase().cmp(q.to_lowercase());
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
                x.next();
                y.next();
            }
        }
    }
}

/// Náhľad súboru: zmestí sa do štvorca `strana` × `strana`, 8-bitové sRGB, natočený podľa Exif.
pub fn nahlad(cesta: &Path, strana: usize, limity: &Limity) -> Vysledok<Obraz> {
    let data = std::fs::read(cesta).map_err(|e| Chyba::VstupVystup(format!("{}: {e}", cesta.display())))?;
    nahlad_z_dat(&data, strana, limity)
}

/// Udalosť tvorby náhľadov.
#[derive(Debug)]
pub enum Udalost {
    /// Náhľad (alebo chyba) položky s daným poradím.
    Nahlad { poradie: usize, vysledok: Result<Box<Obraz>, String> },
    /// Všetko hotové (alebo zrušené).
    Koniec { hotovych: usize },
}

/// Tvorba náhľadov na pozadí.
#[derive(Debug)]
pub struct Beh {
    pub udalosti: Receiver<Udalost>,
    zrus: Arc<AtomicBool>,
    vlakno: Option<std::thread::JoinHandle<()>>,
}

impl Beh {
    pub fn zrus(&self) {
        self.zrus.store(true, Ordering::Relaxed);
    }

    pub fn cakaj(mut self) {
        if let Some(v) = self.vlakno.take() {
            let _ = v.join();
        }
    }
}

/// Spustí tvorbu náhľadov pre `polozky` v danom poradí s najviac `vlakna` vláknami (0 = polovica jadier).
pub fn spusti(polozky: Vec<PathBuf>, strana: usize, vlakna: usize, limity: Limity) -> Beh {
    let (tx, rx) = channel();
    let zrus = Arc::new(AtomicBool::new(false));
    let z = zrus.clone();
    let n = if vlakna == 0 { (paralel::pocet_vlakien() / 2).max(1) } else { vlakna };
    let vlakno = std::thread::spawn(move || {
        paralel::obmedz_vlakna(n);
        let mut hotovych = 0;
        for (i, c) in polozky.iter().enumerate() {
            if z.load(Ordering::Relaxed) {
                break;
            }
            let vysledok = nahlad(c, strana, &limity).map(Box::new).map_err(|e| e.to_string());
            hotovych += 1;
            if tx.send(Udalost::Nahlad { poradie: i, vysledok }).is_err() {
                break;
            }
        }
        paralel::obmedz_vlakna(0);
        let _ = tx.send(Udalost::Koniec { hotovych });
    });
    Beh { udalosti: rx, zrus, vlakno: Some(vlakno) }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_formaty::obraz::{Model, Vzorky};

    #[test]
    fn poradie_mien() {
        let mut v = vec!["foto10.jpg", "Foto2.jpg", "foto1.jpg", "a.png"];
        v.sort_by(|a, b| prirodzene(a, b));
        assert_eq!(v, ["a.png", "foto1.jpg", "Foto2.jpg", "foto10.jpg"]);
    }

    #[test]
    fn natocenie_vsetkych_osem() {
        // obraz 3 × 2 s rôznymi hodnotami; natočenie n a potom späť musí sedieť s definíciou Exif
        let d: Vec<u8> = (0..6).collect();
        for n in 1..=8u8 {
            let mut o = Obraz::novy(3, 2, Model::Siva, false, Vzorky::U8(d.clone())).unwrap();
            o.metadata.natocenie = n;
            let r = natoc(&o).unwrap();
            assert_eq!((r.sirka, r.vyska), if n >= 5 { (2, 3) } else { (3, 2) });
            assert_eq!(r.metadata.natocenie, 1);
        }
        // 6 = otočiť o 90° v smere hodinových ručičiek: ľavý dolný roh ide hore doľava
        let mut o = Obraz::novy(3, 2, Model::Siva, false, Vzorky::U8(d)).unwrap();
        o.metadata.natocenie = 6;
        let Vzorky::U8(v) = natoc(&o).unwrap().vzorky else { panic!() };
        assert_eq!(v, [3, 0, 4, 1, 5, 2]);
    }
}

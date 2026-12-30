//! Merania krabičiek: priečinky, posledný dokončený výsledok, hodnotenie slovami a údaje grafov. Dokončené meranie sa
//! už nemení, preto sa číta raz.

use crate::citac::znamka;
use crate::slova::{DEN, Miestny, cislo, z_casu};
use sklenik_merania::cas::Cas;
use sklenik_merania::farby::{CIEL_C, STROP_C, TEPLA_C};
use sklenik_merania::grafy::{self, MeranieGrafu, ZariadenieGrafu};
use sklenik_merania::prehlad::{self, FILM_OBR_S, Meranie, Posudok, RozborZaznamu};
use sklenik_merania::zoznam::Zariadenie;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

type Znamka = Option<(u64, SystemTime)>;

/// Grafy porovnávajú najviac toľko dní dozadu (os verzií siaha ďalej ako 14 dní ostatných grafov).
const DNI_GRAFOV: i64 = 45;

/// Čo je v zázname merania.
#[derive(Debug, Clone, Default)]
pub struct Zaznam {
    pub rozbor: RozborZaznamu,
    /// v poradí `prehlad::UKAZOVATELE`
    pub ukazovatele: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Merania {
    hotove: HashMap<PathBuf, Meranie>,
    zaznamy: HashMap<PathBuf, (Znamka, Zaznam)>,
}

impl Merania {
    /// Všetky merania krabičky, najstaršie prvé.
    pub fn krabicky(&mut self, koren: &Path, z: &Zariadenie) -> Vec<Meranie> {
        prehlad::merania_zariadenia(koren, z)
            .into_iter()
            .filter_map(|p| {
                if let Some(m) = self.hotove.get(&p) {
                    return Some(m.clone());
                }
                let m = prehlad::nacitaj_meranie(&p)?;
                if m.hotove.is_some() {
                    self.hotove.insert(p, m.clone());
                }
                Some(m)
            })
            .collect()
    }

    pub fn zaznam(&mut self, m: &Meranie) -> Zaznam {
        let Some(p) = &m.zaznam else { return Zaznam::default() };
        let z = znamka(p);
        if let Some((stara, x)) = self.zaznamy.get(p)
            && *stara == z
        {
            return x.clone();
        }
        let t = std::fs::read(p).map(|d| String::from_utf8_lossy(&d).into_owned()).unwrap_or_default();
        let x = Zaznam { rozbor: prehlad::rozbor_zaznamu(&t), ukazovatele: prehlad::ukazovatele(&t) };
        self.zaznamy.insert(p.clone(), (z, x.clone()));
        x
    }

    /// Údaje grafov; `len` = len jedna krabička (jej stránka).
    pub fn grafy(
        &mut self,
        koren: &Path,
        zoznam: &[Zariadenie],
        teraz: Miestny,
        potvrdene: &[Cas],
    ) -> grafy::Udaje {
        let zariadenia: Vec<ZariadenieGrafu> = zoznam
            .iter()
            .map(|z| {
                let merania = self
                    .krabicky(koren, z)
                    .into_iter()
                    .filter(|m| teraz - z_casu(m.zaciatok) <= DNI_GRAFOV * DEN)
                    .map(|m| MeranieGrafu {
                        zaciatok: m.zaciatok,
                        hotove: m.hotove.is_some(),
                        rozbor: (m.hotove.is_some() && m.zaznam.is_some()).then(|| self.zaznam(&m).rozbor),
                        verzia: m.verzia,
                    })
                    .collect();
                ZariadenieGrafu { cislo: z.cislo, meno: z.nazov.clone(), merania }
            })
            .collect();
        grafy::zostav(&zariadenia, prehlad::den(crate::slova::na_cas(teraz)), potvrdene)
    }
}

/// Výsledky merania ako čísla (z textov `prehlad::ukazovatele`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Vysledok {
    pub zaciatok: Option<f64>,
    pub koniec: Option<f64>,
    pub najvyssia: Option<f64>,
    pub ustalena: Option<f64>,
    pub neustalila: bool,
    pub cpu: Option<f64>,
    pub hevc: Option<f64>,
    pub hevc720: Option<f64>,
    /// dekódovaný obraz nesedí bit po bite
    pub zle_dekodovanie: bool,
    /// (presných, všetkých) skúšok H.264
    pub h264: Option<(u32, u32)>,
    pub h264_nie_je: bool,
    /// koľkokrát zvuk vypadol
    pub vypadky_zvuku: Option<u32>,
    /// televízor sa ohlásil; `false` = krabička má zapojenú náhradu televízora
    pub televizor: Option<bool>,
    pub chyby: Option<u32>,
}

pub fn vysledok(u: &[String]) -> Vysledok {
    let bunka = |i: usize| u.get(i).map(String::as_str).filter(|x| *x != "–");
    let prve = |t: &str| t.split_whitespace().next().and_then(|x| x.replace(',', ".").parse::<f64>().ok());
    let za = |t: &str, pred: &str| t.split_once(pred).and_then(|x| prve(x.1));
    let cele = |t: &str| t.split_whitespace().next().and_then(|x| x.parse::<u32>().ok());
    let teploty = bunka(1).unwrap_or("");
    Vysledok {
        zaciatok: prve(teploty),
        koniec: za(teploty, "→ "),
        najvyssia: bunka(2).and_then(prve),
        ustalena: bunka(3).and_then(prve),
        neustalila: bunka(3) == Some("neustálila sa"),
        cpu: bunka(5).and_then(|t| za(t, "priemer ")),
        hevc: bunka(6).and_then(prve),
        hevc720: bunka(7).and_then(prve),
        zle_dekodovanie: [6, 7].iter().any(|&i| bunka(i).is_some_and(|t| t.contains('✗'))),
        h264: bunka(8).and_then(|t| Some((cele(t)?, cele(t.split_once(" z ")?.1)?))),
        h264_nie_je: bunka(8) == Some("dekodér nenájdený"),
        vypadky_zvuku: bunka(9).and_then(|t| cele(t.split_once("podtečení ")?.1)),
        televizor: bunka(10).filter(|t| t.contains("EDID")).map(|t| !t.contains("falošný")),
        chyby: bunka(11).and_then(|t| if t == "žiadne" { Some(0) } else { cele(t) }),
    }
}

/// Hodnotenie vetami: najprv teplota, video a zvuk, potom čo je slabšie.
pub fn preco(v: &Vysledok, p: &Posudok) -> String {
    let mut dobre: Vec<String> = Vec::new();
    let mut slabsie: Vec<String> = Vec::new();
    let mut prehrieva = String::new();
    if let Some(t) = v.najvyssia {
        let c = cislo(t, 0);
        match t {
            t if t >= STROP_C => prehrieva = format!("Prehrieva sa – {c} °C je nad stropom 70 °C."),
            t if t >= CIEL_C => dobre.push(format!("teplá (najviac {c} °C)")),
            t if t >= TEPLA_C => dobre.push(format!("mierne teplá (najviac {c} °C)")),
            _ => dobre.push(format!("chladná (najviac {c} °C)")),
        }
    }
    match v.hevc {
        _ if v.zle_dekodovanie => slabsie.push("obraz videa HEVC nie je presný".into()),
        Some(h) if h >= 2.0 * FILM_OBR_S => dobre.push("video plynulé s veľkou rezervou".into()),
        Some(h) if h >= FILM_OBR_S => dobre.push("video plynulé".into()),
        Some(_) => slabsie.push(format!(
            "video Full HD nestíha 24 snímok za sekundu{}",
            if v.hevc720.is_some_and(|h| h >= FILM_OBR_S) { ", v rozlíšení HD áno" } else { "" }
        )),
        None => {}
    }
    match v.vypadky_zvuku {
        Some(0) => dobre.push("zvuk bez výpadkov".into()),
        Some(n) => slabsie.push(format!("zvuk {n}× vypadol")),
        None => {}
    }
    if let Some((a, b)) = v.h264.filter(|(a, b)| a < b) {
        slabsie.push(format!("video H.264 presné v {a} z {b} skúšok"));
    }
    if v.chyby.is_some_and(|n| n > 3) {
        slabsie.push("systém hlási chyby".into());
    }
    if p.kriteria.iter().any(|k| k.0 <= 1 && k.1.contains("prehrávanie trhá")) {
        slabsie.push("skúšobný film trhal".into());
    } else if p.kriteria.iter().any(|k| k.0 == 0 && k.1.contains("film A6")) {
        slabsie.push("skúšobný film sa neprehral".into());
    }
    let mut vety = vec![prehrieva];
    if !dobre.is_empty() {
        vety.push(crate::slova::velke_prve(&dobre.join(", ")) + ".");
    }
    if !slabsie.is_empty() {
        vety.push(format!("Slabšie: {}.", slabsie.join(", ")));
    }
    vety.retain(|x| !x.is_empty());
    vety.join(" ")
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn u(v: [&str; 12]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn cisla_z_ukazovatelov() {
        let t = u([
            "3 (posledný 3/3)",
            "39,0 → 55,5 °C",
            "58,0 °C (v 2:00)",
            "56,0 °C od 2:30",
            "strop 1404 MHz",
            "priemer 31 %, najviac 100 %",
            "61,0 obr./s · zhoda ✓",
            "118 obr./s · zhoda ✓",
            "4 z 4 skúšok presne",
            "podtečení 0 · takt 48000 Hz",
            "3840x2160 · EDID 256 B",
            "žiadne",
        ]);
        let v = vysledok(&t);
        assert_eq!((v.zaciatok, v.koniec, v.najvyssia), (Some(39.0), Some(55.5), Some(58.0)));
        assert_eq!((v.ustalena, v.cpu, v.hevc, v.hevc720), (Some(56.0), Some(31.0), Some(61.0), Some(118.0)));
        assert_eq!(
            (v.h264, v.vypadky_zvuku, v.televizor, v.chyby),
            (Some((4, 4)), Some(0), Some(true), Some(0))
        );
        let p = prehlad::posudok(&t, None);
        assert_eq!(
            preco(&v, &p),
            "Mierne teplá (najviac 58 °C), video plynulé s veľkou rezervou, zvuk bez výpadkov."
        );
        let prazdne = vysledok(&u(["–"; 12]));
        assert_eq!(prazdne, Vysledok::default());
        assert_eq!(preco(&prazdne, &Posudok::default()), "");
    }

    #[test]
    fn slabsie_a_prehriate() {
        let v = Vysledok {
            najvyssia: Some(64.0),
            hevc: Some(19.0),
            hevc720: Some(41.0),
            vypadky_zvuku: Some(2),
            ..Vysledok::default()
        };
        assert_eq!(
            preco(&v, &Posudok::default()),
            "Teplá (najviac 64 °C). Slabšie: video Full HD nestíha 24 snímok za sekundu, v rozlíšení HD áno, zvuk 2× \
             vypadol."
        );
        let v = Vysledok {
            najvyssia: Some(72.0),
            hevc: Some(88.0),
            vypadky_zvuku: Some(0),
            ..Vysledok::default()
        };
        assert_eq!(
            preco(&v, &Posudok::default()),
            "Prehrieva sa – 72 °C je nad stropom 70 °C. Video plynulé s veľkou rezervou, zvuk bez výpadkov."
        );
        let v = vysledok(&u([
            "–",
            "–",
            "–",
            "neustálila sa",
            "–",
            "–",
            "17,7 obr./s · zhoda ✗",
            "–",
            "dekodér nenájdený",
            "–",
            "EDID 128 B · falošný monitor",
            "5 (pozri celý záznam)",
        ]));
        assert!(v.neustalila && v.zle_dekodovanie && v.h264_nie_je);
        assert_eq!((v.televizor, v.chyby), (Some(false), Some(5)));
    }
}

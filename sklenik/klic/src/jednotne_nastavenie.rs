//! **H334b – jednotné nastavenie kariet** (vlastník 19. 12. 2026, 19:05: „už nepotrebujeme krabičky bez grafického
//! rozhrania … nech je to v operačnom systéme“; 19:05: „všade jednotne, nech je to vo výsledku v SKLENIK.TXT“;
//! 19:08: „všetko, čo prejde a bude úspešné, treba hneď nasadiť na všetky krabičky a monitorovať“).
//!
//! - **Domov je predvolený:** TV krabička (nie server zberača) bez riadku `domov=` v SKLENIK.TXT sa správa ako
//!   s `domov=ano` (šablóna SADIČA ho má odjakživa – staršie karty „len na meranie“ ho nemali). Výslovné `domov=nie`
//!   platí ďalej.
//! - **Zápis na kartu:** KLÍČ chýbajúci riadok `domov=ano` dopíše do SKLENIK.TXT, aby bolo na každej karte vidieť,
//!   čo platí. `hyfa=ano` dopíše len krabičke, ktorú zberač domácnosti zapol na diaľku (H334, `hyfa_krabicky=`
//!   v HYFA.TXT) – verejné obrazy bez zberača Hýfu nedostanú (H308). Profil (plná / sledovanie) ostáva na diaľku.
//! - **Nikdy sa neprepíše existujúci riadok** – ani `=nie`, ani chybná hodnota (tú ohlási rozbor karty). Len sa
//!   pridá na koniec s komentárom. Zápis len na 1. oddiel spúšťacieho disku (H327), atomicky (dočasný súbor
//!   a premenovanie), nikdy keď súbor chýba (nový SKLENIK.TXT nevzniká).
//! - **Kedy:** TV krabička, 3 min po štarte, bez filmu, najviac raz za 10 min a najviac [`NAJVIAC_POKUSOV`]-krát
//!   (napr. obsadený oddiel pri samomeraní). Riadok `NASTAVENIE_KARTY` v denníku pri každom pokuse.

use std::io;
use std::time::{Duration, Instant};

use crate::s3::MiestoS3;

/// Doplnok riadka SKLENIK.TXT: kľúče, ktorých výskyt stačí (aj s inou hodnotou), riadok a komentár nad ním.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Doplnok {
    pub kluce: &'static [&'static str],
    pub riadok: &'static str,
    pub komentar: &'static str,
}

/// Domovská obrazovka – na každej TV krabičke.
pub const DOMOV: Doplnok = Doplnok {
    kluce: &["domov"],
    riadok: "domov=ano",
    komentar: "# domovská obrazovka TV (Domov) – jednotne na všetkých krabičkách (H334b, vlastník 19. 12.)",
};

/// Hýfa – len krabičke, ktorú zapol zberač domácnosti (`robot=` je staršie meno toho istého nastavenia).
pub const HYFA: Doplnok = Doplnok {
    kluce: &["hyfa", "robot"],
    riadok: "hyfa=ano",
    komentar: "# AI agent Hýfa – zapnutý zberačom domácnosti; profil (plná / sledovanie) v HYFA.TXT (H334b)",
};

/// Prvý pokus po štarte.
pub const PRVY_PO: Duration = Duration::from_secs(180);
/// Odstup pokusov.
pub const ODSTUP: Duration = Duration::from_secs(600);
/// Najviac pokusov za beh (potom až po ďalšom štarte).
pub const NAJVIAC_POKUSOV: u32 = 6;
/// Najväčší SKLENIK.TXT, ktorý sa upraví (ako Nastavenia).
const NAJVIAC_BAJTOV: u64 = 64 << 10;
/// Súbor nastavenia na 1. oddiele.
const SUBOR: &str = "SKLENIK.TXT";

/// Má text SKLENIK.TXT riadok s niektorým z kľúčov (komentáre `#` sa nerátajú; hodnota je jedno)?
pub fn ma_kluc(t: &str, kluce: &[&str]) -> bool {
    t.trim_start_matches('\u{feff}').split(['\r', '\n']).any(|r| {
        let r = r.trim();
        !r.starts_with('#') && r.split_once('=').is_some_and(|(k, _)| kluce.contains(&k.trim()))
    })
}

/// Text s doplnenými chýbajúcimi riadkami (koniec riadka podľa súboru) a zoznam pridaných; `None` = nič nechýba.
pub fn doplnene(t: &str, ziadane: &[Doplnok]) -> Option<(String, Vec<&'static str>)> {
    let chyba: Vec<&Doplnok> = ziadane.iter().filter(|d| !ma_kluc(t, d.kluce)).collect();
    if chyba.is_empty() {
        return None;
    }
    let nl = if t.contains("\r\n") { "\r\n" } else { "\n" };
    let mut o = t.to_string();
    if !o.is_empty() && !o.ends_with('\n') {
        o += nl;
    }
    for d in &chyba {
        o += d.komentar;
        o += nl;
        o += d.riadok;
        o += nl;
    }
    Some((o, chyba.iter().map(|d| d.riadok).collect()))
}

/// Doplní chýbajúce riadky do SKLENIK.TXT na 1. oddiele karty tohto procesu. `Ok(pridané)`.
#[cfg(target_pointer_width = "64")]
pub fn zapis(ziadane: &[Doplnok]) -> io::Result<Vec<&'static str>> {
    let m = crate::nastavenia_krabicky::MiestaNastaveni::karty()
        .ok_or_else(|| io::Error::other("karta nie je"))?;
    let o = m.koren.otvor()?;
    let p = o.priecinok().join(SUBOR);
    let md = std::fs::metadata(&p)?;
    if md.len() > NAJVIAC_BAJTOV {
        return Err(io::Error::other("priveľký SKLENIK.TXT"));
    }
    let t = String::from_utf8_lossy(&std::fs::read(&p)?).into_owned();
    let Some((novy, pridane)) = doplnene(&t, ziadane) else { return Ok(Vec::new()) };
    crate::nastavenia_oddiel::zapis_atomicky(o.priecinok(), SUBOR, novy.as_bytes())?;
    Ok(pridane)
}

/// Výsledok vlákna zápisu: čo sa žiadalo a čo sa pridalo.
type VysledokZapisu = (Vec<Doplnok>, io::Result<Vec<&'static str>>);

/// Stav dopĺňania počas behu KLÍČA.
#[derive(Debug)]
pub struct Jednotne {
    start: Instant,
    posledny: Option<Instant>,
    pokusov: u32,
    hotove_domov: bool,
    hotove_hyfa: bool,
    bezi: Option<std::thread::JoinHandle<VysledokZapisu>>,
}

impl Jednotne {
    pub fn nove(start: Instant) -> Jednotne {
        Jednotne { start, posledny: None, pokusov: 0, hotove_domov: false, hotove_hyfa: false, bezi: None }
    }

    /// Čo treba doplniť teraz (`chce_domov` = TV krabička mimo servera, `chce_hyfu` = zapnutá zberačom).
    pub fn ziadane(&self, chce_domov: bool, chce_hyfu: bool) -> Vec<Doplnok> {
        let mut v = Vec::new();
        if chce_domov && !self.hotove_domov {
            v.push(DOMOV);
        }
        if chce_hyfu && !self.hotove_hyfa {
            v.push(HYFA);
        }
        v
    }

    /// Smie sa teraz začať pokus?
    pub fn smie(&self, teraz: Instant, film: bool) -> bool {
        self.bezi.is_none()
            && !film
            && self.pokusov < NAJVIAC_POKUSOV
            && teraz.saturating_duration_since(self.start) >= PRVY_PO
            && self.posledny.is_none_or(|p| teraz.saturating_duration_since(p) >= ODSTUP)
    }

    /// Krok v slučke KLÍČA – vráti riadok denníka, keď sa pokus skončil.
    #[cfg(target_pointer_width = "64")]
    pub fn krok(&mut self, teraz: Instant, film: bool, chce_domov: bool, chce_hyfu: bool) -> Option<String> {
        if let Some(h) = self.bezi.take_if(|h| h.is_finished()) {
            let (ziadane, r) =
                h.join().unwrap_or_else(|_| (Vec::new(), Err(io::Error::other("vlákno spadlo"))));
            return Some(self.vysledok(&ziadane, r));
        }
        if !self.smie(teraz, film) {
            return None;
        }
        let ziadane = self.ziadane(chce_domov, chce_hyfu);
        if ziadane.is_empty() {
            return None;
        }
        self.posledny = Some(teraz);
        self.pokusov += 1;
        self.bezi = Some(std::thread::spawn(move || {
            let r = zapis(&ziadane);
            (ziadane, r)
        }));
        None
    }

    /// Zápis výsledku pokusu (aj do stavu – hotové sa už nepokúša).
    pub fn vysledok(&mut self, ziadane: &[Doplnok], r: io::Result<Vec<&'static str>>) -> String {
        let mena = ziadane.iter().map(|d| d.riadok).collect::<Vec<_>>().join(",");
        match r {
            Ok(pridane) => {
                for d in ziadane {
                    if *d == DOMOV {
                        self.hotove_domov = true;
                    }
                    if *d == HYFA {
                        self.hotove_hyfa = true;
                    }
                }
                if pridane.is_empty() {
                    format!("NASTAVENIE_KARTY jednotne=uz_je ziadane={mena} (H334b)")
                } else {
                    format!("NASTAVENIE_KARTY jednotne=doplnene pridane={} (H334b)", pridane.join(","))
                }
            }
            Err(e) => format!(
                "NASTAVENIE_KARTY jednotne=chyba ziadane={mena} pokus={}/{NAJVIAC_POKUSOV} chyba={e} (H334b)",
                self.pokusov
            ),
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn h334b_ma_kluc_aj_so_starym_menom_a_bez_komentarov() {
        let t = "\u{feff}meno=x\r\n# domov=ano\r\nrobot = nie\r\n";
        assert!(!ma_kluc(t, DOMOV.kluce), "komentár sa neráta");
        assert!(ma_kluc(t, HYFA.kluce), "robot= je to isté nastavenie ako hyfa=");
        assert!(ma_kluc("domov=nie\n", DOMOV.kluce));
        assert!(ma_kluc("  domov =zle\n", DOMOV.kluce), "aj chybná hodnota – neprepisuje sa");
    }

    #[test]
    fn h334b_doplnene_len_chybajuce_a_nikdy_neprepise() {
        assert_eq!(doplnene("domov=nie\nhyfa=nie\n", &[DOMOV, HYFA]), None);
        let (t, p) = doplnene("meno=x\r\ndomov=nie\r\n", &[DOMOV, HYFA]).unwrap();
        assert_eq!(p, vec!["hyfa=ano"]);
        assert!(t.starts_with("meno=x\r\ndomov=nie\r\n"), "pôvodný text ostáva celý");
        assert!(t.ends_with("hyfa=ano\r\n") && !t.contains("domov=ano"));
        let (t, p) = doplnene("meno=x", &[DOMOV]).unwrap();
        assert_eq!(p, vec!["domov=ano"]);
        assert_eq!(t, format!("meno=x\n{}\ndomov=ano\n", DOMOV.komentar));
        let (n, u) = sklenik_karta::NastavenieZariadenia::z_textu(&t);
        assert_eq!(n.domov, Some(true));
        assert!(u.is_empty(), "{u:?}");
    }

    #[test]
    fn h334b_poradie_pokusov_a_hotove() {
        let s = Instant::now();
        let mut j = Jednotne::nove(s);
        assert!(!j.smie(s, false), "najskôr 3 min po štarte");
        assert!(j.smie(s + PRVY_PO, false));
        assert!(!j.smie(s + PRVY_PO, true), "nie počas filmu");
        assert_eq!(j.ziadane(true, false), vec![DOMOV]);
        assert_eq!(j.ziadane(false, false), vec![]);
        j.pokusov = 1;
        j.posledny = Some(s + PRVY_PO);
        assert!(!j.smie(s + PRVY_PO + Duration::from_secs(60), false), "odstup 10 min");
        let r = j.vysledok(&[DOMOV], Err(io::Error::other("obsadené")));
        assert!(r.contains("jednotne=chyba") && r.contains("pokus=1/6"), "{r}");
        assert_eq!(j.ziadane(true, true), vec![DOMOV, HYFA]);
        let r = j.vysledok(&[DOMOV, HYFA], Ok(vec!["domov=ano"]));
        assert_eq!(r, "NASTAVENIE_KARTY jednotne=doplnene pridane=domov=ano (H334b)");
        assert!(j.ziadane(true, true).is_empty(), "hotové sa už neskúša");
        j.pokusov = NAJVIAC_POKUSOV;
        assert!(!j.smie(s + Duration::from_secs(86_400), false));
    }
}

//! **H318 (A, 18. 12. 2026) – otázka na obrazovke TV a odpoveď ovládačom** (spoločné pre klon karty a ďalšie
//! zásahy, ktoré prepisujú karty a kľúče len po potvrdení človekom – napr. oprava FAT dátovej časti H317).
//!
//! Správca systému (KLÍČ) sa pýta, Domov len ukazuje a odpovedá:
//!
//! - KLÍČ → Domov: `OTAZKA id=<n> druh=<slovo> [kľúč=hodnota …]` – `druh` vyberie texty v jazyku Domova
//!   (`tv_obrazovka/otazka.rs`), polia nesú údaje (model disku, priebeh …); hodnoty bez medzier – [`zakoduj`].
//!   Nový riadok s tým istým `id` stav len obnoví (zameranie ostáva). Zavretie: `OTAZKA_ZAVRI id=<n>`.
//! - Domov → KLÍČ: `ODPOVED id=<n> volba=<slovo>` – slovo tlačidla alebo `spat` (Späť, Domov).
//!
//! **Brána človeka** ([`BranaCloveka`]): Hýfa (H301) posiela Domovu klávesy CEC ako robot – nesmie nič potvrdiť.
//! Odpoveď, ktorá niečo spustí (zápis na disk), platí len vtedy, keď tesne pred ňou ([`OKNO_CLOVEKA`]) stlačil
//! kláves človek (IR, klávesnica, ovládač TV cez CEC) a robot odvtedy nič. Inak sa zahodí a otázka ostane.

use std::time::{Duration, Instant};

/// Riadok otázky (KLÍČ → Domov).
pub const RIADOK_OTAZKY: &str = "OTAZKA";
/// Riadok zavretia otázky (KLÍČ → Domov).
pub const RIADOK_ZAVRI: &str = "OTAZKA_ZAVRI";
/// Riadok odpovede (Domov → KLÍČ).
pub const RIADOK_ODPOVEDE: &str = "ODPOVED";
/// Slovo odpovede Späť / Domov.
pub const SPAT: &str = "spat";
/// Najdlhšie od ľudského klávesu po odpoveď, ktorú brána pustí.
pub const OKNO_CLOVEKA: Duration = Duration::from_secs(5);

/// Otázka pre Domov.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Otazka {
    pub id: u64,
    pub druh: &'static str,
    pub polia: Vec<(&'static str, String)>,
}

impl Otazka {
    pub fn nova(id: u64, druh: &'static str) -> Otazka {
        Otazka { id, druh, polia: Vec::new() }
    }

    /// Pridá pole (hodnota sa zakóduje až v riadku).
    pub fn s(mut self, kluc: &'static str, hodnota: impl ToString) -> Otazka {
        self.polia.push((kluc, hodnota.to_string()));
        self
    }

    /// Riadok `OTAZKA id=… druh=… k=v …`.
    pub fn riadok(&self) -> String {
        let mut r = format!("{RIADOK_OTAZKY} id={} druh={}", self.id, self.druh);
        for (k, v) in &self.polia {
            r.push(' ');
            r.push_str(k);
            r.push('=');
            r.push_str(&zakoduj(v));
        }
        r
    }
}

/// Riadok zavretia otázky `id`.
pub fn riadok_zavri(id: u64) -> String {
    format!("{RIADOK_ZAVRI} id={id}")
}

/// Riadok odpovede Domova.
pub fn riadok_odpovede(id: u64, volba: &str) -> String {
    format!("{RIADOK_ODPOVEDE} id={id} volba={}", zakoduj(volba))
}

/// Hodnota bez medzier: `%`, medzera, `=`, riadiace znaky a ne-ASCII ako `%XX` (bajty UTF-8).
pub fn zakoduj(t: &str) -> String {
    let mut s = String::with_capacity(t.len());
    for b in t.bytes() {
        if b.is_ascii_graphic() && b != b'%' && b != b'=' {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

/// Opak [`zakoduj`]; chybné `%` ostane, neplatné UTF-8 sa nahradí.
pub fn odkoduj(t: &str) -> String {
    let b = t.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Some(x) =
                std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            v.push(x);
            i += 3;
        } else {
            v.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&v).into_owned()
}

/// Polia riadku `k=v` (odkódované) za predponou.
fn polia(zvysok: &str) -> Vec<(String, String)> {
    zvysok
        .split_whitespace()
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.to_string(), odkoduj(v)))
        .collect()
}

/// Rozobraná otázka na strane Domova.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrijataOtazka {
    pub id: u64,
    pub druh: String,
    pub polia: Vec<(String, String)>,
}

impl PrijataOtazka {
    /// Hodnota poľa.
    pub fn pole(&self, k: &str) -> Option<&str> {
        self.polia.iter().find(|(x, _)| x == k).map(|(_, v)| v.as_str())
    }

    /// Číselné pole.
    pub fn cislo(&self, k: &str) -> Option<u64> {
        self.pole(k)?.parse().ok()
    }
}

/// Riadok od KLÍČA na strane Domova.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RiadokOtazky {
    Otazka(PrijataOtazka),
    Zavri(u64),
}

/// `OTAZKA …` alebo `OTAZKA_ZAVRI …` → riadok; iný `None`.
pub fn z_riadku(r: &str) -> Option<RiadokOtazky> {
    let (druh, zvysok) = r.trim().split_once(' ')?;
    let p = polia(zvysok);
    let hodnota = |k: &str| p.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone());
    let id = hodnota("id")?.parse().ok()?;
    match druh {
        RIADOK_OTAZKY => Some(RiadokOtazky::Otazka(PrijataOtazka {
            id,
            druh: hodnota("druh").filter(|d| !d.is_empty())?,
            polia: p.into_iter().filter(|(k, _)| k != "id" && k != "druh").collect(),
        })),
        RIADOK_ZAVRI => Some(RiadokOtazky::Zavri(id)),
        _ => None,
    }
}

/// `ODPOVED id=… volba=…` → (id, voľba).
pub fn odpoved_z_riadku(r: &str) -> Option<(u64, String)> {
    let zvysok = r.trim().strip_prefix(RIADOK_ODPOVEDE)?.strip_prefix(' ')?;
    let p = polia(zvysok);
    let id = p.iter().find(|(k, _)| k == "id")?.1.parse().ok()?;
    let volba = p.into_iter().find(|(k, _)| k == "volba")?.1;
    (!volba.is_empty()).then_some((id, volba))
}

/// Brána človeka: odlíši kláves človeka od klávesu robota (Hýfa).
#[derive(Debug, Default, Clone)]
pub struct BranaCloveka {
    clovek: Option<Instant>,
    robot: Option<Instant>,
}

impl BranaCloveka {
    /// Kláves človeka (IR, klávesnica, ovládač TV cez CEC).
    pub fn clovek(&mut self, t: Instant) {
        self.clovek = Some(t);
    }

    /// Kláves robota (Hýfa cez bránu CEC).
    pub fn robot(&mut self, t: Instant) {
        self.robot = Some(t);
    }

    /// Smie odpoveď prijatá v čase `teraz` niečo spustiť? Človek stlačil najviac [`OKNO_CLOVEKA`] pred ňou a robot
    /// odvtedy nie.
    pub fn od_cloveka(&self, teraz: Instant) -> bool {
        match self.clovek {
            Some(c) => teraz.saturating_duration_since(c) <= OKNO_CLOVEKA && self.robot.is_none_or(|r| r < c),
            None => false,
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn otazka_tam_a_spat() {
        let o =
            Otazka::nova(7, "klon_najdeny").s("model", "SanDisk Ultra = 100%").s("bajtov", 32_010_928_128u64);
        let r = o.riadok();
        assert!(!r.contains("Ultra ="), "{r}");
        assert_eq!(r.split_whitespace().count(), 5, "{r}");
        let Some(RiadokOtazky::Otazka(p)) = z_riadku(&r) else { panic!("{r}") };
        assert_eq!(p.id, 7);
        assert_eq!(p.druh, "klon_najdeny");
        assert_eq!(p.pole("model"), Some("SanDisk Ultra = 100%"));
        assert_eq!(p.cislo("bajtov"), Some(32_010_928_128));
        assert_eq!(p.pole("id"), None);
        assert_eq!(z_riadku(&riadok_zavri(7)), Some(RiadokOtazky::Zavri(7)));
        assert_eq!(z_riadku("OTAZKA druh=x"), None, "bez id");
        assert_eq!(z_riadku("OTAZKA id=1"), None, "bez druhu");
        assert_eq!(z_riadku("CEC 1"), None);
        // diakritika v hodnote (meno výrobcu) prejde
        assert_eq!(odkoduj(&zakoduj("Kingston čítačka")), "Kingston čítačka");
        assert_eq!(odkoduj("50%"), "50%", "neúplné %");
        assert_eq!(odkoduj("%zz"), "%zz");
    }

    #[test]
    fn odpoved() {
        assert_eq!(odpoved_z_riadku(&riadok_odpovede(3, "potvrdzujem")), Some((3, "potvrdzujem".into())));
        assert_eq!(odpoved_z_riadku("ODPOVED id=3 volba="), None);
        assert_eq!(odpoved_z_riadku("ODPOVED volba=ano"), None);
        assert_eq!(odpoved_z_riadku("ODPOVEDE id=3 volba=ano"), None);
    }

    /// Hýfa (robot) nič nepotvrdí; človek áno, ale len tesne pred odpoveďou.
    #[test]
    fn brana_cloveka() {
        let t0 = Instant::now();
        let mut b = BranaCloveka::default();
        assert!(!b.od_cloveka(t0), "nikto nestlačil");
        b.robot(t0);
        assert!(!b.od_cloveka(t0 + Duration::from_millis(100)), "len robot");
        b.clovek(t0 + Duration::from_secs(1));
        assert!(b.od_cloveka(t0 + Duration::from_secs(2)));
        assert!(!b.od_cloveka(t0 + Duration::from_secs(7)), "dávno");
        b.robot(t0 + Duration::from_millis(1500));
        assert!(!b.od_cloveka(t0 + Duration::from_secs(2)), "robot stlačil po človeku");
    }
}

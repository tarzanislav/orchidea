//! **H497 – pokračovanie filmu po pauze** (vlastník 31. 12. 2026: „keď mám zastavený film a znovu ho spustím OK, sekundu
//! čáka a až potom sa spustí“, „nedá sa to skrátiť na 0,5 sekundy“, „až 2 sekundy to je veľa“).
//!
//! **Kde sa čakalo:** po 10 s pauzy (súbor) alebo 60 s (sieť) sa dekodér uspal (H136, H141) a Pokračovať bol presný
//! posun – reštart dekodéra a dekódovanie od predošlej kľúčovej snímky až po miesto pauzy bez zobrazenia. Krátka pauza
//! takú prácu nemá: hodiny idú hneď od zastaveného času, ďalšia snímka je už dekódovaná a zvuk pokračuje zo zariadenia.
//!
//! 1. **Dekodér zaspí až po 10 minútach** ([`crate::spanok_dekodera::SPANOK_PO`]); skôr (ako doteraz) len keď je krabička
//!    horúca – pri teplote, od ktorej strážca začína brzdiť film ([`Horuco`]). Ticho slučky a ostatné šetrenie v pauze
//!    ostáva od prvej sekundy.
//! 2. **Po spánku sa hrá od kľúčovej snímky, najviac 1 s pred miestom pauzy** ([`prah_po_spanku`]): čo je pred tým, sa
//!    dekóduje čo najrýchlejšie bez zobrazenia. Obraz aj zvuk idú spolu od toho istého miesta; kópia poslednej snímky
//!    ostáva na obrazovke, kým nepríde prvá nová. Posun je jeden ako doteraz – na server nič navyše.
//! 3. **Meranie** ([`Pokracovanie`]) – jeden riadok po každej pauze, len čísla:
//!
//! ```text
//! FILM_POKRACOVANIE pauza_s=<n> spanok=ano|nie obraz_ms=<n|-> zvuk_ms=<n|-> spat_ms=<n> budeni_za_s=<x.x> zdroj=siet|subor
//! ```
//!
//! `obraz_ms` a `zvuk_ms` sú od **stlačenia** (čas z jadra, ide s klávesom) po prvú novú snímku na obrazovke a po prvú
//! vzorku, ktorú zariadenie zahralo (televízor môže zvuk po tichu ešte chvíľu tlmiť – to krabička nevidí); `spat_ms` =
//! o koľko sa film vrátil; `budeni_za_s` = kolá slučky za sekundu pauzy (ticho = 4).

use crate::spanok_dekodera as sd;
use orchidea_media::r5::MeranieZvuku;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant};

/// Po spánku sa film vráti najviac o toľko.
pub const NAJVIAC_SPAT_NS: i64 = 1_000_000_000;
/// Stlačenie staršie ako toto už Pokračovať nevyvolalo (počíta sa od príkazu).
const STLACENIE_PLATI_NS: i64 = 3_000_000_000;
/// Bez obrazu alebo zvuku do tohto času sa riadok vypíše s `-`.
const LEHOTA_NS: i64 = 15_000_000_000;

/// Od akého času sa po prebudení dekodéra zobrazuje a hrá: od kľúčovej snímky `kluc_ns` (keď je známa), najskôr 1 s
/// pred miestom pauzy `ciel_ns`. Neznámy čas kľúča (vlákno siete ešte posúva) sa doplní pri prvom kľúčovom pakete –
/// vedúce snímky pred kľúčom sa nezobrazia.
pub fn prah_po_spanku(ciel_ns: i64, kluc_ns: Option<i64>) -> i64 {
    let najskor = ciel_ns.saturating_sub(NAJVIAC_SPAT_NS);
    kluc_ns.map_or(najskor, |k| k.clamp(najskor, ciel_ns))
}

/// Čas posledného stlačenia ovládača (monotónne ns) z riadku hostiteľa; 0 = žiadne.
static STLACENE_NS: AtomicI64 = AtomicI64::new(0);

/// Riadok príkazu od hostiteľa bez času stlačenia (`KLAVES 28 t=…`) – čas sa zapamätá pre meranie pokračovania.
pub fn riadok_bez_casu(r: &str) -> &str {
    let teraz = Instant::now();
    let (r, stlacene) = crate::ovladanie::oddel_cas(r, crate::ovladanie::teraz_ms(), teraz);
    if r.starts_with("KLAVES ") || r.starts_with("CEC ") {
        let vek = stlacene.map_or(0, |t| teraz.saturating_duration_since(t).as_nanos() as i64);
        STLACENE_NS.store(crate::sys::monotonny_ns() - vek, Ordering::Relaxed);
    }
    r
}

/// Je krabička taká horúca, že dekodér smie zaspať skôr? Číta tepelný rozpočet strážcu (`/run/sklenik/teplo`),
/// najviac raz za 10 s a len v tichu dlhšej pauzy.
#[derive(Debug, Default)]
pub struct Horuco {
    precitane: Option<Instant>,
    horuco: bool,
}

impl Horuco {
    pub fn je(&mut self, od_cinnosti: Duration, siet: bool) -> bool {
        self.je_s(od_cinnosti, siet, || {
            std::fs::read_to_string("/run/sklenik/teplo").is_ok_and(|t| horuci_rozpocet(&t))
        })
    }

    fn je_s(&mut self, od_cinnosti: Duration, siet: bool, citaj: impl FnOnce() -> bool) -> bool {
        if od_cinnosti < sd::spanok_po(siet, true) {
            return false;
        }
        if self.precitane.is_none_or(|t| t.elapsed() >= Duration::from_secs(10)) {
            self.precitane = Some(Instant::now());
            self.horuco = citaj();
        }
        self.horuco
    }
}

/// Teplota v rozpočte strážcu je aspoň tam, kde začína brzdiť film (strop − 4 °C); bez teploty alebo stropu nie.
fn horuci_rozpocet(t: &str) -> bool {
    let pole = |k: &str| crate::klon::z_rozpoctu(t, k);
    matches!((pole("teplota"), pole("strop")), (Some(t), Some(s)) if t >= s - crate::strazca::BRZDENIE_POD_STROPOM)
}

/// Pokračovanie, ktoré ešte nemá obraz alebo zvuk.
#[derive(Debug, Clone, Copy)]
struct Beh {
    od_ns: i64,
    pauza: Duration,
    kol: u32,
    spal: bool,
    spat_ms: i64,
    obraz_ns: Option<i64>,
    zvuk_ns: Option<i64>,
    /// rámce, ktoré zariadenie zahralo pred pokračovaním; `None` = film bez zvuku
    hrane: Option<u64>,
}

/// Meranie pokračovania v slučke prehrávača.
#[derive(Debug, Default)]
pub struct Pokracovanie {
    /// kolá slučky od pauzy
    kol: u32,
    beh: Option<Beh>,
    siet: bool,
    /// miesto pauzy, kým po prebudení neprišiel prvý kľúčový paket
    caka_na_kluc: Option<i64>,
}

/// Rámce, ktoré zariadenie zahralo.
pub fn hrane(m: &MeranieZvuku) -> u64 {
    m.odovzdanych_ramcov.saturating_sub(m.oneskorenie_ramcov)
}

impl Pokracovanie {
    pub fn nove(siet: bool) -> Pokracovanie {
        Pokracovanie { siet, ..Pokracovanie::default() }
    }

    pub fn kolo(&mut self) {
        self.kol = self.kol.saturating_add(1);
    }

    pub fn pauza(&mut self) {
        self.kol = 0;
        self.beh = None;
    }

    /// Pokračovať po pauze dlhej `pauza`; `spal` = dekodér spí; `hrane` = rámce zahrané pred ním (`None` = film bez
    /// zvuku).
    pub fn zacni(&mut self, pauza: Duration, spal: bool, hrane: Option<u64>) {
        let teraz = crate::sys::monotonny_ns();
        let stlacene = STLACENE_NS.load(Ordering::Relaxed);
        let od_ns = if (0..STLACENIE_PLATI_NS).contains(&(teraz - stlacene)) { stlacene } else { teraz };
        self.beh =
            Some(Beh { od_ns, pauza, kol: self.kol, spal, spat_ms: 0, obraz_ns: None, zvuk_ns: None, hrane });
    }

    /// Posun (aj po prebudení) – zariadenie zvuku sa vyprázdni a jeho rámce sa počítajú od nuly.
    pub fn posun(&mut self) {
        if let Some(b) = self.beh.as_mut() {
            b.hrane = b.hrane.map(|_| 0);
        }
    }

    /// Posun po prebudení na miesto pauzy `ciel_ns` (kontajner vrátil `cas_ns`) – prah zobrazenia.
    pub fn prebudeny(&mut self, ciel_ns: i64, cas_ns: i64) -> i64 {
        self.caka_na_kluc = Some(ciel_ns);
        let prah = prah_po_spanku(ciel_ns, (cas_ns < ciel_ns).then_some(cas_ns));
        if let Some(b) = self.beh.as_mut() {
            b.spat_ms = (ciel_ns - prah) / 1_000_000;
        }
        prah
    }

    /// Prvý kľúčový paket obrazu po prebudení má čas `kluc_ns` – nový prah, ak treba (`None` = ostáva).
    pub fn kluc(&mut self, kluc_ns: Option<i64>, prah_ns: Option<i64>) -> Option<i64> {
        let ciel = self.caka_na_kluc.take()?;
        let prah = prah_po_spanku(ciel, Some(kluc_ns?));
        if let Some(b) = self.beh.as_mut() {
            b.spat_ms = (ciel - prah) / 1_000_000;
        }
        (Some(prah) != prah_ns).then_some(prah)
    }

    /// Nová snímka je na obrazovke.
    pub fn snimka(&mut self) {
        if let Some(b) = self.beh.as_mut() {
            b.obraz_ns.get_or_insert_with(crate::sys::monotonny_ns);
            self.vypis();
        }
    }

    /// Meranie zariadenia zvuku s taktom `takt`: prvá zahraná vzorka po pokračovaní.
    pub fn zvuk(&mut self, m: &MeranieZvuku, takt: u32) {
        let Some(b) = self.beh.as_mut().filter(|b| b.zvuk_ns.is_none()) else { return };
        let nove = hrane(m).saturating_sub(b.hrane.unwrap_or(u64::MAX));
        if nove > 0 {
            let trva = (nove as i64).saturating_mul(1_000_000_000) / i64::from(takt.max(1));
            b.zvuk_ns = Some((m.monotonny_ns - trva).max(b.od_ns));
            self.vypis();
        }
    }

    fn vypis(&mut self) {
        if let Some(r) = self.riadok(crate::sys::monotonny_ns()) {
            println!("{r}");
        }
    }

    /// Hotový riadok (obraz aj zvuk sú známe alebo prešla lehota) – raz.
    fn riadok(&mut self, teraz_ns: i64) -> Option<String> {
        let b = self.beh?;
        let hotovo = b.obraz_ns.is_some() && (b.zvuk_ns.is_some() || b.hrane.is_none());
        if !hotovo && teraz_ns - b.od_ns < LEHOTA_NS {
            return None;
        }
        self.beh = None;
        let ms = |t: Option<i64>| t.map_or("-".to_string(), |t| ((t - b.od_ns) / 1_000_000).to_string());
        Some(format!(
            "FILM_POKRACOVANIE pauza_s={} spanok={} obraz_ms={} zvuk_ms={} spat_ms={} budeni_za_s={:.1} zdroj={}",
            b.pauza.as_secs(),
            if b.spal { "ano" } else { "nie" },
            ms(b.obraz_ns),
            ms(b.zvuk_ns),
            b.spat_ms,
            f64::from(b.kol) / b.pauza.as_secs_f64().max(0.001),
            if self.siet { "siet" } else { "subor" },
        ))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const S: i64 = 1_000_000_000;

    /// Kľúč do 1 s pred miestom pauzy – od neho; ďalej (dlhá skupina snímok, segment HLS) – od 1 s pred miestom, nikdy
    /// skôr; neznámy – 1 s; kľúč za miestom pauzy – presne miesto.
    #[test]
    fn h497_najviac_sekundu_spat() {
        let c = 100 * S;
        assert_eq!(prah_po_spanku(c, Some(c - S / 4)), c - S / 4);
        assert_eq!(prah_po_spanku(c, Some(c - 2 * S)), c - S);
        assert_eq!(prah_po_spanku(c, Some(c - 9 * S)), c - S);
        assert_eq!(prah_po_spanku(c, None), c - S);
        assert_eq!(prah_po_spanku(c, Some(c + S)), c);
        assert_eq!(prah_po_spanku(S / 2, None), -S / 2, "začiatok filmu – od prvej snímky");
    }

    /// Kontajner čas kľúča nepoznal (vlákno siete) – prah sa zdvihne pri prvom kľúčovom pakete, najviac raz.
    #[test]
    fn h497_prah_pri_prvom_kluci() {
        let c = 100 * S;
        let mut p = Pokracovanie::nove(true);
        assert_eq!(p.kluc(Some(c), Some(c)), None, "bez prebudenia nič");
        assert_eq!(p.prebudeny(c, c), c - S);
        assert_eq!(p.kluc(Some(c - S / 2), Some(c - S)), Some(c - S / 2));
        assert_eq!(p.kluc(Some(c), Some(c - S)), None);
        assert_eq!(p.prebudeny(c, c - 6 * S), c - S);
        assert_eq!(p.kluc(Some(c - 6 * S), Some(c - S)), None, "ostáva 1 s");
        p.prebudeny(c, c);
        assert_eq!(p.kluc(None, Some(c - S)), None);
    }

    /// Zariadenie zvuku: čas prvej zahranej vzorky sa dopočíta z rámcov; riadok príde raz, keď je obraz aj zvuk.
    #[test]
    fn h497_riadok_pokracovania() {
        let teraz = crate::sys::monotonny_ns();
        let m = |odovzdane: u64, v_zariadeni: u64, t: i64| MeranieZvuku {
            odovzdanych_ramcov: odovzdane,
            oneskorenie_ramcov: v_zariadeni,
            monotonny_ns: t,
        };
        let mut p = Pokracovanie::nove(false);
        for _ in 0..48 {
            p.kolo();
        }
        p.zacni(Duration::from_secs(12), false, Some(24_000));
        let od = teraz - 20_000_000;
        p.beh.as_mut().unwrap().od_ns = od;
        assert_eq!(p.riadok(teraz), None);
        p.zvuk(&m(48_000, 24_000, teraz), 48_000);
        assert!(p.beh.unwrap().zvuk_ns.is_none(), "zariadenie ešte stojí");
        p.beh.as_mut().unwrap().obraz_ns = Some(od + 60_000_000);
        assert_eq!(p.riadok(teraz), None, "zvuk ešte nie");
        // 4800 rámcov = 100 ms pred meraním v čase od + 150 ms
        let mut q = Pokracovanie { beh: p.beh, ..Pokracovanie::nove(false) };
        q.beh.as_mut().unwrap().zvuk_ns = {
            p.zvuk(&m(60_000, 31_200, od + 150_000_000), 48_000);
            assert!(p.beh.is_none(), "riadok vypísaný");
            Some(od + 50_000_000)
        };
        let r = q.riadok(teraz).unwrap();
        assert_eq!(
            r,
            "FILM_POKRACOVANIE pauza_s=12 spanok=nie obraz_ms=60 zvuk_ms=50 spat_ms=0 budeni_za_s=4.0 zdroj=subor"
        );
        assert!(crate::cierna_skrinka::je_dolezity(&r));
        assert_eq!(q.riadok(teraz), None, "raz");
        // po posune sa rámce zariadenia počítajú od nuly – zvuk sa nájde aj po dlhom filme
        let mut p = Pokracovanie::nove(true);
        p.zacni(Duration::from_secs(700), true, Some(90_000_000));
        p.posun();
        p.zvuk(&m(24_000, 19_200, crate::sys::monotonny_ns() + S), 48_000);
        assert!(p.beh.unwrap().zvuk_ns.is_some());
        // film bez zvuku a pokračovanie, ktoré obraz nedostalo
        let mut p = Pokracovanie::nove(true);
        p.zacni(Duration::from_secs(700), true, None);
        assert_eq!(p.riadok(teraz), None);
        let r = p.riadok(teraz + 60 * S).unwrap();
        assert!(r.contains(" spanok=ano obraz_ms=- zvuk_ms=- ") && r.ends_with("zdroj=siet"), "{r}");
    }

    /// Strážca tepla: horúca krabička uspí dekodér po 10 s (súbor) alebo 60 s (sieť), inak až po 10 min; teplota sa
    /// číta najviac raz za 10 s a pred tým vôbec.
    #[test]
    fn h497_horuca_krabicka_uspi_skor() {
        assert!(horuci_rozpocet("teplota=78.2\nciel=65\nstrop=82\n"));
        assert!(!horuci_rozpocet("teplota=77.9\nciel=65\nstrop=82\n"));
        assert!(!horuci_rozpocet("teplota=90\nciel=65\n") && !horuci_rozpocet("strop=82"));
        let s = Duration::from_secs;
        let mut h = Horuco::default();
        assert!(!h.je_s(s(9), false, || panic!("ešte nečíta")));
        assert!(!h.je_s(s(59), true, || panic!("ešte nečíta")));
        assert!(h.je_s(s(10), false, || true));
        assert!(h.je_s(s(11), false, || panic!("raz za 10 s")));
        assert!(!Horuco::default().je_s(s(60), true, || false));
    }
}

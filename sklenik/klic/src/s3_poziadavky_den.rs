//! **H462 – denný súhrn požiadaviek na server S3** (vlastník 26. 12. 2026: objektívne denné štatistiky pre autora
//! servera). Strážca ([`crate::s3_strazca`]) ráta každú požiadavku aj do počtov dňa; raz denne (prvý krok po
//! miestnej polnoci) ide do denníka a čiernej skrinky riadok
//!
//! `S3_POZIADAVKY_DEN od=RRRR-MM-DD_HH:MM do=RRRR-MM-DD_HH:MM zoznam= hladanie= detail= plagat= prehravanie= ine=
//! odlozene= odmietnute_429= robot=`
//!
//! – len čísla (žiadne tituly, adresy ani mená). `od` = začiatok počítania (polnoc alebo prvý štart dňa), `do` =
//! polnoc alebo posledný krok pred vypnutím krabičky. `robot=` = koľko z nich poslal robot Hýfy (klávesy robota).
//!
//! **Prežije reštart:** počty idú do `/run` (reštart procesu TV, najviac raz za minútu a na konci procesu) a na kartu
//! (reštart krabičky, raz za 10 min – ako stav strážcu); po štarte sa načítajú a pripočítajú k tomu, čo sa medzitým
//! narátalo. **H489:** karta, ktorá sa nedala prečítať (zaneprázdnená), sa skúsi znova a dovtedy sa neprepíše.

use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Počet polí dňa: šesť druhov ([`crate::s3_strazca::Druh`]), odložené, odmietnuté 429/503, robot.
pub const POLI: usize = 9;
/// Index poľa „odložené“ (nad strop – neodoslané).
pub const ODLOZENE: usize = 6;
/// Index poľa „odmietnuté 429/503“.
pub const ODMIETNUTE: usize = 7;
/// Index poľa „robot“ (požiadavky počas klávesov robota Hýfy).
pub const ROBOT: usize = 8;
const MENA: [&str; POLI] =
    ["zoznam", "hladanie", "detail", "plagat", "prehravanie", "ine", "odlozene", "odmietnute_429", "robot"];

const ZNACKA: &str = "s3-den-1";
/// Počty dňa v RAM medzi procesmi (prežije reštart procesu TV).
pub const SUBOR_RUN: &str = "/run/sklenik/s3-poziadavky-den.txt";
/// Slot na karte (prežije reštart krabičky).
pub const SLOT_KARTY: &str = "poziadavky-den";
const DO_RUN_KAZDYCH: Duration = Duration::from_secs(60);
const NA_KARTU_KAZDYCH: Duration = Duration::from_secs(600);
const DEN_S: i64 = 86_400;

/// Počty jedného dňa (čistá logika – čas dáva volajúci v miestnych sekundách).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PoctyDna {
    /// začiatok počítania (miestne sekundy); `None` = ešte bez času zo siete
    pub od: Option<i64>,
    /// posledný krok (miestne sekundy)
    pub posledne: Option<i64>,
    pub pocty: [u64; POLI],
    /// **H489:** len v `/run` – počty z karty (spred reštartu krabičky) ešte nie sú pripočítané
    pub bez_karty: bool,
}

/// Dátum a čas z miestnych sekúnd (`RRRR-MM-DD_HH:MM`) – občiansky kalendár (H. Hinnant, „days_from_civil“).
pub fn datum(miestne_s: i64) -> String {
    let dni = miestne_s.div_euclid(DEN_S);
    let s = miestne_s.rem_euclid(DEN_S);
    let z = dni + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let r = yoe + era * 400 + i64::from(m <= 2);
    format!("{r:04}-{m:02}-{d:02}_{:02}:{:02}", s / 3600, s / 60 % 60)
}

impl PoctyDna {
    pub fn pridaj(&mut self, pole: usize) {
        if let Some(p) = self.pocty.get_mut(pole) {
            *p += 1;
        }
    }

    /// Krok s miestnym časom: v novom dni vráti riadok `S3_POZIADAVKY_DEN` za predošlý deň a začne nový (aj keď sa
    /// nič neposlalo – nula je tiež údaj, napr. pohotovosť celý deň).
    pub fn krok(&mut self, miestne_s: i64) -> Option<String> {
        let od = *self.od.get_or_insert(miestne_s);
        let den_od = od.div_euclid(DEN_S);
        let riadok = (miestne_s.div_euclid(DEN_S) > den_od).then(|| {
            let polnoc = (den_od + 1) * DEN_S;
            let do_ = self.posledne.unwrap_or(od).clamp(od, polnoc);
            // krabička bežala cez polnoc (krok najviac pár minút pred ňou) – koniec dňa je polnoc
            let do_ = if polnoc - do_ <= 600 { polnoc } else { do_ };
            let mut r = format!("S3_POZIADAVKY_DEN od={} do={}", datum(od), datum(do_));
            for (m, n) in MENA.iter().zip(self.pocty) {
                r += &format!(" {m}={n}");
            }
            *self = PoctyDna { od: Some(miestne_s.div_euclid(DEN_S) * DEN_S), ..PoctyDna::default() };
            r
        });
        self.posledne = Some(miestne_s);
        riadok
    }

    pub fn na_text(&self) -> String {
        let n = |x: Option<i64>| x.map_or("-".into(), |v| v.to_string());
        let p: Vec<String> = self.pocty.iter().map(u64::to_string).collect();
        format!("{ZNACKA}\nod={}\nposledne={}\npocty={}\n", n(self.od), n(self.posledne), p.join(","))
    }

    pub fn z_textu(t: &str) -> Option<PoctyDna> {
        let mut r = t.lines();
        if r.next()? != ZNACKA {
            return None;
        }
        let mut d = PoctyDna::default();
        for l in r {
            let (k, v) = l.split_once('=')?;
            match k {
                "od" => d.od = v.parse().ok(),
                "posledne" => d.posledne = v.parse().ok(),
                "bez_karty" => d.bez_karty = v == "1",
                "pocty" => {
                    for (i, x) in v.split(',').enumerate().take(POLI) {
                        d.pocty[i] = x.parse().ok()?;
                    }
                }
                _ => {}
            }
        }
        Some(d)
    }

    /// Uložené počty (z `/run` alebo karty) pripočíta k tomu, čo sa narátalo od štartu procesu (pred načítaním).
    pub fn zluc(&mut self, ulozene: PoctyDna) {
        for (a, b) in self.pocty.iter_mut().zip(ulozene.pocty) {
            *a += b;
        }
        self.od = match (ulozene.od, self.od) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        self.posledne = self.posledne.max(ulozene.posledne);
    }
}

/// Stav ukladania v procese TV.
#[derive(Debug, Default)]
pub struct Ukladanie {
    /// počty z `/run` (predošlý proces) sú pripočítané
    z_run: bool,
    /// **H489:** počty z karty sú pripočítané – kým nie sú (zaneprázdnená karta), karta sa neprepíše
    z_karty: bool,
    /// kedy najskôr znova čítať kartu a koľký raz
    znova: Option<(Instant, usize)>,
    run: Option<Instant>,
    karta: Option<Instant>,
}

/// Uloženie počtov do `/run` atomicky (`bez_karty` = počty z karty v nich ešte nie sú).
fn zapis_do_run(run: &Path, text: &str, bez_karty: bool) {
    if let (Some(d), Some(m)) = (run.parent(), run.file_name().and_then(|m| m.to_str())) {
        let t = if bez_karty { format!("{text}bez_karty=1\n") } else { text.to_string() };
        let _ = crate::s3_krajiny::zapis_run(d, m, t.as_bytes());
    }
}

impl Ukladanie {
    /// Vlákno S3 každú chvíľu: pri prvom volaní počty z `/run` (nový Domov) alebo z karty (`citaj_kartu` – reštart
    /// krabičky), potom krok dňa a zápis do `/run` (raz za minútu) a na kartu (`zapis_kartu`, raz za 10 min). Vráti
    /// denný riadok.
    pub fn krok(
        &mut self,
        citaj_kartu: impl FnOnce() -> std::io::Result<Option<String>>,
        zapis_kartu: impl FnOnce(&str),
    ) -> Option<String> {
        let miestne = crate::aktualizacia_pouzivatel::miestny_cas()?;
        let s = crate::s3_strazca::spolocny();
        self.krok_s(miestne, Instant::now(), Path::new(SUBOR_RUN), &s, citaj_kartu, zapis_kartu)
    }

    /// [`Self::krok`] s časom, súborom a strážcom od volajúceho.
    fn krok_s(
        &mut self,
        miestne: i64,
        teraz: Instant,
        run: &Path,
        s: &Mutex<crate::s3_strazca::Strazca>,
        citaj_kartu: impl FnOnce() -> std::io::Result<Option<String>>,
        zapis_kartu: impl FnOnce(&str),
    ) -> Option<String> {
        let s = || s.lock().unwrap_or_else(|e| e.into_inner());
        if !std::mem::replace(&mut self.z_run, true)
            && let Some(u) = std::fs::read_to_string(run).ok().as_deref().and_then(PoctyDna::z_textu)
        {
            self.z_karty = !u.bez_karty;
            s().za_den.zluc(u);
        }
        if !self.z_karty && self.znova.is_none_or(|(t, _)| teraz >= t) {
            match citaj_kartu() {
                Ok(t) => {
                    self.z_karty = true;
                    if let Some(u) = t.as_deref().and_then(PoctyDna::z_textu) {
                        s().za_den.zluc(u);
                    }
                }
                Err(_) => {
                    let n = self.znova.map_or(0, |(_, n)| n);
                    self.znova = Some((teraz + crate::karta_pripojenie::dalsi_pokus(n), n + 1));
                }
            }
        }
        let (riadok, text) = {
            let mut g = s();
            let r = g.za_den.krok(miestne);
            (r, g.za_den.na_text())
        };
        let novy_den = riadok.is_some();
        if novy_den || self.run.is_none_or(|t| teraz.saturating_duration_since(t) >= DO_RUN_KAZDYCH) {
            self.run = Some(teraz);
            zapis_do_run(run, &text, !self.z_karty);
        }
        let na_kartu =
            novy_den || self.karta.is_none_or(|t| teraz.saturating_duration_since(t) >= NA_KARTU_KAZDYCH);
        if self.z_karty && na_kartu {
            self.karta = Some(teraz);
            zapis_kartu(&text);
        }
        riadok
    }
}

static UKLADANIE: Mutex<Ukladanie> =
    Mutex::new(Ukladanie { z_run: false, z_karty: false, znova: None, run: None, karta: None });

/// Krok spoločného ukladania procesu TV ([`Ukladanie::krok`]).
pub fn krok_spolocny(
    citaj_kartu: impl FnOnce() -> std::io::Result<Option<String>>,
    zapis_kartu: impl FnOnce(&str),
) -> Option<String> {
    UKLADANIE.lock().unwrap_or_else(|e| e.into_inner()).krok(citaj_kartu, zapis_kartu)
}

/// **H489:** koniec procesu Domova – počty od posledného zápisu do `/run`. Kým sa `/run` neprečítal, nič (neprepísať
/// počty predošlého procesu).
pub fn uloz_do_run() {
    // vlákno S3 môže zámok držať, kým číta kartu – koniec procesu naň nečaká
    let Ok(u) = UKLADANIE.try_lock() else { return };
    if u.z_run && !cfg!(test) {
        let text = crate::s3_strazca::spolocny().lock().unwrap_or_else(|e| e.into_inner()).za_den.na_text();
        zapis_do_run(Path::new(SUBOR_RUN), &text, !u.z_karty);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// 26. 12. 2026 00:00 miestneho času (sekundy od 1970 bez posunu – miestne sekundy).
    const POLNOC: i64 = 1_798_243_200;

    #[test]
    fn datum_obcianskeho_kalendara() {
        assert_eq!(datum(0), "1970-01-01_00:00");
        assert_eq!(datum(POLNOC), "2026-12-26_00:00");
        assert_eq!(datum(POLNOC + 18 * 3600 + 30 * 60), "2026-12-26_18:30");
        assert_eq!(datum(951_782_400), "2000-02-29_00:00");
    }

    #[test]
    fn denny_riadok_po_polnoci_a_nula_cez_den_bez_poziadaviek() {
        let mut d = PoctyDna::default();
        assert_eq!(d.krok(POLNOC + 7 * 3600), None);
        d.pridaj(0);
        d.pridaj(2);
        d.pridaj(2);
        d.pridaj(ROBOT);
        assert_eq!(d.krok(POLNOC + DEN_S - 60), None);
        let r = d.krok(POLNOC + DEN_S + 30).expect("nový deň");
        assert_eq!(
            r,
            "S3_POZIADAVKY_DEN od=2026-12-26_07:00 do=2026-12-27_00:00 zoznam=1 hladanie=0 detail=2 plagat=0 \
             prehravanie=0 ine=0 odlozene=0 odmietnute_429=0 robot=1"
        );
        // ďalší deň bez požiadaviek – riadok s nulami od polnoci
        assert_eq!(d.krok(POLNOC + 2 * DEN_S - 120), None);
        let r = d.krok(POLNOC + 2 * DEN_S + 5).expect("ďalší deň");
        assert!(r.starts_with("S3_POZIADAVKY_DEN od=2026-12-27_00:00 do=2026-12-28_00:00 zoznam=0"), "{r}");
        assert!(r.ends_with("robot=0"), "{r}");
    }

    #[test]
    fn restart_pocty_z_ulozenia_sa_pripocitaju() {
        let mut d = PoctyDna::default();
        d.krok(POLNOC + 3600);
        for _ in 0..5 {
            d.pridaj(1);
        }
        let t = d.na_text();
        // nový proces: medzitým 2 požiadavky, potom načítanie
        let mut n = PoctyDna::default();
        n.pridaj(1);
        n.pridaj(3);
        n.zluc(PoctyDna::z_textu(&t).expect("text"));
        assert_eq!(n.pocty[1], 6);
        assert_eq!(n.pocty[3], 1);
        assert_eq!(n.od, Some(POLNOC + 3600));
        assert!(PoctyDna::z_textu("iná značka\npocty=1").is_none());
    }

    /// **H489:** po reštarte krabičky je karta zaneprázdnená – uložené počty dňa sa neprepíšu nulami, pripočítajú sa,
    /// keď sa karta uvoľní.
    #[test]
    fn h489_zaneprazdnena_karta_pocty_dna_neprepise() {
        let d = std::env::temp_dir().join(format!("klic-h489-den-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let run = d.join("den.txt");
        let mut stare = PoctyDna::default();
        stare.krok(POLNOC + 3600);
        (0..250).for_each(|_| stare.pridaj(0));
        let na_karte = std::cell::RefCell::new(stare.na_text());
        let s = Mutex::new(crate::s3_strazca::Strazca::default());
        let mut u = Ukladanie::default();
        let t0 = Instant::now();
        s.lock().unwrap().za_den.pridaj(0);
        let zapis = |t: &str| *na_karte.borrow_mut() = t.to_string();
        let busy = || Err(std::io::Error::from_raw_os_error(16));
        for i in 0..3u64 {
            u.krok_s(POLNOC + 7200, t0 + Duration::from_secs(i * 700), &run, &s, busy, zapis);
        }
        let k = PoctyDna::z_textu(&na_karte.borrow()).unwrap();
        assert!(k.pocty[0] >= 250, "počty na karte prepísané: {}", k.pocty[0]);
        let citaj = || Ok(Some(na_karte.borrow().clone()));
        let z = std::cell::RefCell::new(String::new());
        u.krok_s(POLNOC + 9000, t0 + Duration::from_secs(4000), &run, &s, citaj, |t: &str| {
            *z.borrow_mut() = t.to_string()
        });
        assert_eq!(PoctyDna::z_textu(&z.borrow()).unwrap().pocty[0], 251);
        assert_eq!(s.lock().unwrap().za_den.pocty[0], 251);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn krabicka_vypnuta_cez_polnoc_do_je_posledny_krok() {
        let mut d = PoctyDna::default();
        d.krok(POLNOC + 20 * 3600);
        d.krok(POLNOC + 22 * 3600);
        let r = d.krok(POLNOC + DEN_S + 8 * 3600).expect("nový deň");
        assert!(r.contains("od=2026-12-26_20:00 do=2026-12-26_22:00"), "{r}");
    }
}

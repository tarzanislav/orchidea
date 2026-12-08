//! **H60 – spoločné tempo požiadaviek na služby s informáciami** (vlákno A, 7. 12. 2026). Vlastník: „treba
//! dosiahnuť to, aby sme tie služby s informáciami – [služba sledovania], TMDB – nezahlcovali“.
//!
//! - **Jedno tempo na službu pre celý proces** `klic --tv` – všetky vlákna (S3 – Moje zoznamy, sledovanie
//!   pozretého, služba plagátov) idú cez to isté počítadlo: služba sledovania najviac **2 požiadavky za sekundu**
//!   ([`Sluzba::Sledovanie`]), obrázkový server TMDB najviac **8 začatých za sekundu** ([`Sluzba::ObrazkyTmdb`];
//!   súbežne najviac toľko, koľko má vlákien služba plagátov – ≤ 3). **H64:** API TMDB (výber plagátu podľa
//!   jazyka – len pre tituly na obrazovke, raz na titul) najviac **4 za sekundu** ([`Sluzba::ApiTmdb`]).
//! - **Len proces TV** sa pýta týchto služieb (proces 1 – zberač – nastavenie len prenesie na kartu, plagáty
//!   a zoznamy nečíta), preto stačí tempo v procese; keby sa raz pýtal aj iný proces, tempo sa presunie do súboru
//!   v `/run/sklenik` (ako spoločná pamäť prekladov H55).
//! - **429 / 503 → odstup** pre všetkých: podľa `Retry-After` (RFC 9110 10.2.3, sekundy aj dátum), inak 30 s, potom
//!   dvojnásobok až 10 min; úspech odstup nuluje. Kto by mal čakať dlhšie ako chvíľu, nečaká – dostane „odložené“
//!   a skúsi sa až pri ďalšom otvorení obrazovky (**žiadne opakovanie v slučke**).
//! - Čakanie je spánok vlákna, ktoré sa pýta (žiadne vlákno naprázdno, žiadny časovač).

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Služba s informáciami.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sluzba {
    /// služba sledovania pozretého (zoznamy, hlásenia) – najviac 2 požiadavky za sekundu
    Sledovanie,
    /// obrázkový server TMDB (plagáty) – najviac 8 začatých za sekundu
    ObrazkyTmdb,
    /// H64: API TMDB (zoznam plagátov titulu s jazykmi) – najviac 4 za sekundu
    ApiTmdb,
}

impl Sluzba {
    /// Najkratší odstup medzi začiatkami dvoch požiadaviek.
    pub fn interval(self) -> Duration {
        match self {
            Sluzba::Sledovanie => Duration::from_millis(500),
            Sluzba::ObrazkyTmdb => Duration::from_millis(125),
            Sluzba::ApiTmdb => Duration::from_millis(250),
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// Prvý odstup po 429/503 bez `Retry-After`.
pub const PRVY_ODSTUP: Duration = Duration::from_secs(30);
/// Najdlhší odstup (aj keď server žiada dlhší – potom sa skúsi znova pri ďalšom otvorení).
pub const NAJDLHSI_ODSTUP: Duration = Duration::from_secs(600);

#[derive(Debug, Default, Clone, Copy)]
struct Stav {
    /// najskorší začiatok ďalšej požiadavky (rezervované miesto v tempe)
    dalsia: Option<Instant>,
    /// odstup po 429/503 – nič sa nepošle pred týmto časom
    odstup_do: Option<Instant>,
    /// ďalší odstup bez `Retry-After` (zdvojnásobuje sa)
    dalsi_odstup: Option<Duration>,
}

static STAVY: [Mutex<Stav>; 3] = [
    Mutex::new(Stav { dalsia: None, odstup_do: None, dalsi_odstup: None }),
    Mutex::new(Stav { dalsia: None, odstup_do: None, dalsi_odstup: None }),
    Mutex::new(Stav { dalsia: None, odstup_do: None, dalsi_odstup: None }),
];

fn stav(s: Sluzba) -> std::sync::MutexGuard<'static, Stav> {
    STAVY[s.index()].lock().unwrap_or_else(|e| e.into_inner())
}

/// Zostávajúci odstup služby po 429/503 (`None` = žiadny).
#[cfg(test)]
pub fn odstup_zostava(s: Sluzba) -> Option<Duration> {
    let teraz = Instant::now();
    stav(s).odstup_do.filter(|&d| d > teraz).map(|d| d - teraz)
}

/// Počká na miesto v tempe služby (rezervuje ho – súbežné vlákna dostanú po sebe idúce miesta) a vráti, ako dlho
/// čakalo. Odstup po 429/503 dlhší ako `najviac` sa nečaká: `Err(zostávajúci odstup)` – nič sa neposiela.
pub fn cakaj(s: Sluzba, najviac: Duration) -> Result<Duration, Duration> {
    let teraz = Instant::now();
    let zaciatok = {
        let mut st = stav(s);
        if let Some(d) = st.odstup_do.filter(|&d| d > teraz + najviac) {
            return Err(d - teraz);
        }
        let z = [Some(teraz), st.dalsia, st.odstup_do].into_iter().flatten().max().unwrap_or(teraz);
        st.dalsia = Some(z + s.interval());
        z
    };
    let cakanie = zaciatok.saturating_duration_since(teraz);
    if !cakanie.is_zero() {
        std::thread::sleep(cakanie);
    }
    Ok(cakanie)
}

/// Služba odpovedala 429 alebo 503: odstup pre všetkých podľa `Retry-After` (sekundy), inak 30 s, potom
/// dvojnásobok (najviac [`NAJDLHSI_ODSTUP`]). Vráti nastavený odstup.
pub fn odstup(s: Sluzba, retry_after: Option<Duration>) -> Duration {
    let mut st = stav(s);
    let d = match retry_after {
        Some(d) => d.min(NAJDLHSI_ODSTUP),
        None => {
            let d = st.dalsi_odstup.unwrap_or(PRVY_ODSTUP);
            st.dalsi_odstup = Some((d * 2).min(NAJDLHSI_ODSTUP));
            d
        }
    };
    let do_ = Instant::now() + d;
    st.odstup_do = Some(st.odstup_do.map_or(do_, |x| x.max(do_)));
    d
}

/// Úspešná odpoveď: ďalší odstup bez `Retry-After` znova od [`PRVY_ODSTUP`].
pub fn uspech(s: Sluzba) {
    stav(s).dalsi_odstup = None;
}

/// `Retry-After` (sekundy alebo dátum IMF-fixdate) ako čas od teraz; neplatné → `None`.
pub fn retry_after(hodnota: Option<&str>) -> Option<Duration> {
    let teraz = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    hodnota.and_then(|h| lyra_pozrete::rozober_retry_after(h, teraz)).map(Duration::from_secs)
}

/// Prenos služby sledovania s tempom celého procesu: pred každou požiadavkou miesto v tempe (najviac 2/s), po 429
/// a 503 odstup pre všetkých klientov procesu (S3 – Moje zoznamy, vlákno hlásení pozretého). Počas dlhšieho
/// odstupu sa nič nepošle – klient dostane [`lyra_pozrete::Chyba::Odlozene`] a skúsi sa neskôr.
pub struct PrenosSTempom<P>(pub P);

/// Najdlhšie čakanie na odstup služby sledovania vnútri jednej požiadavky (dlhšie → „odložené“).
const NAJDLHSIE_CAKANIE_SLEDOVANIA: Duration = Duration::from_secs(2);

impl<P: lyra_pozrete::Prenos> lyra_pozrete::Prenos for PrenosSTempom<P> {
    fn posli(
        &mut self,
        metoda: orchidea_siet::http::Metoda,
        url: &orchidea_siet::http::Url,
        polia: &[(&str, &str)],
        telo: Option<&[u8]>,
    ) -> Result<lyra_pozrete::Odpoved, lyra_pozrete::Chyba> {
        cakaj(Sluzba::Sledovanie, NAJDLHSIE_CAKANIE_SLEDOVANIA).map_err(lyra_pozrete::Chyba::Odlozene)?;
        let o = self.0.posli(metoda, url, polia, telo)?;
        match o.stav() {
            429 | 503 => {
                odstup(Sluzba::Sledovanie, retry_after(o.hlavicka.pole("retry-after")));
            }
            200..=299 => uspech(Sluzba::Sledovanie),
            _ => {}
        }
        Ok(o)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    // Skúšky menia spoločný stav procesu – len jedna skúška na službu, a každá svoju službu.

    #[test]
    fn tempo_rezervuje_miesta_a_odstup_odlozi() {
        let s = Sluzba::ObrazkyTmdb;
        let od = Instant::now();
        // tri vlákna naraz: začiatky aspoň 125 ms od seba
        let vlakna: Vec<_> = (0..3)
            .map(|_| std::thread::spawn(move || cakaj(s, Duration::from_secs(1)).map(|_| Instant::now())))
            .collect();
        let mut casy: Vec<Instant> = vlakna.into_iter().map(|v| v.join().unwrap().unwrap()).collect();
        casy.sort();
        assert!(casy[2] - od >= 2 * s.interval() - Duration::from_millis(5), "{:?}", casy[2] - od);
        // 429 bez Retry-After: 30 s – kto nemôže čakať, dostane zostávajúci odstup a nič neposiela
        assert_eq!(odstup(s, None), PRVY_ODSTUP);
        let z = cakaj(s, Duration::from_secs(1)).unwrap_err();
        assert!(z > Duration::from_secs(29) && z <= PRVY_ODSTUP, "{z:?}");
        assert!(odstup_zostava(s).is_some());
        // ďalší bez Retry-After dvojnásobok; Retry-After podľa servera, najviac 10 min
        assert_eq!(odstup(s, None), 2 * PRVY_ODSTUP);
        assert_eq!(odstup(s, Some(Duration::from_secs(7200))), NAJDLHSI_ODSTUP);
        uspech(s);
        assert_eq!(stav(s).dalsi_odstup, None);
        // Retry-After: sekundy aj dátum v minulosti (0)
        assert_eq!(retry_after(Some("12")), Some(Duration::from_secs(12)));
        assert_eq!(retry_after(Some("Sun, 06 Nov 1994 08:49:37 GMT")), Some(Duration::ZERO));
        assert_eq!(retry_after(Some("zajtra")), None);
        *stav(s) = Stav::default();
    }

    /// Prenos v pamäti: odpovede po poradí a časy odoslania.
    struct Odpovede(Vec<u16>, std::sync::Arc<Mutex<Vec<Instant>>>);

    impl lyra_pozrete::Prenos for Odpovede {
        fn posli(
            &mut self,
            _: orchidea_siet::http::Metoda,
            _: &orchidea_siet::http::Url,
            _: &[(&str, &str)],
            _: Option<&[u8]>,
        ) -> Result<lyra_pozrete::Odpoved, lyra_pozrete::Chyba> {
            self.1.lock().unwrap().push(Instant::now());
            let hlavicka = orchidea_siet::http::Hlavicka {
                stav: self.0.remove(0),
                dovod: "X".into(),
                polia: vec![("retry-after".into(), "5".into())],
            };
            Ok(lyra_pozrete::Odpoved { hlavicka, telo: Box::new(std::io::empty()) })
        }
    }

    #[test]
    fn sledovanie_dve_za_sekundu_a_retry_after_pre_vsetkych() {
        use lyra_pozrete::Prenos as _;
        let casy = std::sync::Arc::new(Mutex::new(Vec::new()));
        let url = orchidea_siet::http::Url::rozober("https://sluzba.example/api").unwrap();
        let get = orchidea_siet::http::Metoda::Get;
        // dvaja klienti (S3 a hlásenia) – jedno tempo
        let mut a = PrenosSTempom(Odpovede(vec![200, 200], std::sync::Arc::clone(&casy)));
        let mut b = PrenosSTempom(Odpovede(vec![200, 429], std::sync::Arc::clone(&casy)));
        a.posli(get, &url, &[], None).unwrap();
        b.posli(get, &url, &[], None).unwrap();
        a.posli(get, &url, &[], None).unwrap();
        let c = casy.lock().unwrap().clone();
        // tempo plánuje odoslania 500 ms po sebe; čas sa tu zapisuje až vo vnútri prenosu, takže pri vyťaženom stroji
        // (súbežné zostavenia, CI) môže skorší záznam meškať o pár ms – hranica s rezervou (488 ms sa už stalo)
        for w in c.windows(2) {
            assert!(w[1] - w[0] >= Duration::from_millis(450), "{:?}", w[1] - w[0]);
        }
        // 429 s Retry-After 5 s: druhý klient už nič nepošle (odstup dlhší ako 2 s → odložené)
        assert_eq!(b.posli(get, &url, &[], None).unwrap().stav(), 429);
        match a.posli(get, &url, &[], None) {
            Err(lyra_pozrete::Chyba::Odlozene(d)) => assert!(d > Duration::from_secs(4), "{d:?}"),
            r => panic!("{r:?}"),
        }
        assert_eq!(casy.lock().unwrap().len(), 4);
        *stav(Sluzba::Sledovanie) = Stav::default();
    }
}

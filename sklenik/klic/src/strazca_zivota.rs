//! **H343 (A, 21. 12. 2026) – strážca života: tep procesu TV, podmienené kŕmenie strážneho časovača a dôvod
//! predošlého štartu pre zberač.**
//!
//! **Prečo [F]:** hardvérový strážny časovač (R99, 15 s) kŕmila hlavná slučka KLÍČA **bez podmienky** – reštartoval
//! dosku, len keď stála sama hlavná slučka. Zamrznutý proces TV (Domov) si KLÍČ všimol až po tlačidle Domov alebo po
//! konci filmu (poistka H43 – „nič periodické“); kým nikto nič nestlačil, obrazovka stála bez zásahu. Riadky
//! záznamníka pádov (R216, R238) išli len do miestneho denníka (`hlas`), zberač po nečakanom štarte dôvod nevidel.
//!
//! **Čo pribudlo:**
//! - **Tep procesu TV** ([`TepTv`]): KLÍČ raz za [`PERIODA_TEPU`] pošle Domovu riadok [`OTAZKA_TEPU`]; odpovie
//!   **vlákno vstupu** Domova riadkom [`ODPOVED_TEPU`] `caka=<0|1> vek_ms=<n>` – či hlavná slučka Domova práve čaká
//!   na vstup (zdravý pokoj aj film: slučka čaká na správu prehrávača) a pred koľkými ms naposledy prešla bodom
//!   čakania. Bez odpovede [`BEZ_ODPOVEDE_NAJVIAC`]-krát po sebe (proces stojí celý), alebo slučka mimo čakania dlhšie
//!   ako [`SLUCKA_STOJI`] → KLÍČ skupinu procesov Domova ukončí a Domov spustí znova (tá istá cesta ako poistka H43:
//!   SIGTERM, po 2 s SIGKILL, Domov o 2 s). Od zamrznutia po nový Domov najviac ≈ 30 s.
//! - **Stupňovanie** ([`Eskalacia`]): [`OBNOV_DO_RESTARTU`] obnovy tepom (alebo procesy Domova, ktoré neskončili ani
//!   po SIGKILL) v okne [`OKNO_OBNOV`] → riadený reštart krabičky (H196 – dôvod na kartu aj zberaču, strop 3 za
//!   hodinu H198).
//! - **Kŕmenie strážneho časovača** ([`smie_krmit`]): keď riadený reštart (strážca siete, opustený prehrávač,
//!   stupňovanie tepu) bol prijatý a doska do [`KRMENIE_PO_RESTARTE`] stále beží (zaseknuté vypínanie zariadení aj
//!   núdzový reštart cez sysrq), hlavná slučka prestane kŕmiť – hardvér dosku reštartuje do 15 s.
//! - **Dôvod predošlého štartu zberaču** ([`riadok_startu`]): jeden riadok `STRAZCA_ZIVOTA start …` – skutočne
//!   nastavený čas časovača (ovládač smie žiadaný čas zmeniť), či posledný reštart urobil časovač (ak to ovládač
//!   hlási) a výklad záznamníka pádov (R238).
//!
//! Automaty sú čisté (čas zvonka) – skúšky `h343_` bežia na každom systéme.

use std::time::{Duration, Instant};

/// Otázka KLÍČA procesu TV (riadok na jeho vstup).
pub const OTAZKA_TEPU: &str = "TEP";
/// Odpoveď procesu TV (`TEP_ZIJEM caka=<0|1> vek_ms=<n>`) – nejde do záznamu.
pub const ODPOVED_TEPU: &str = "TEP_ZIJEM";
/// Ako často sa KLÍČ pýta (jeden riadok rúrou – chladný systém: 0,1 prebudenia za sekundu).
pub const PERIODA_TEPU: Duration = Duration::from_secs(10);
/// Do kedy má odpoveď prísť (odpovedá vlákno vstupu – nezávisí od práce hlavnej slučky Domova).
pub const LEHOTA_TEPU: Duration = Duration::from_secs(5);
/// Prvá otázka až po rozbehu Domova (načítanie, vlákno vstupu ešte nemusí bežať).
pub const ROZBEH_TEPU: Duration = Duration::from_secs(60);
/// Toľko otázok po sebe bez odpovede = proces TV stojí.
pub const BEZ_ODPOVEDE_NAJVIAC: u8 = 2;
/// Hlavná slučka Domova mimo čakania na vstup dlhšie ako toto = zaseknutá (sieťové volania Domova majú lehoty
/// do 20 s a opakovanie – 90 s je bezpečne nad nimi; tlačidlo Domov ju cez poistku H43 obnoví už po 3 s).
pub const SLUCKA_STOJI: Duration = Duration::from_secs(90);
/// Okno, v ktorom sa počítajú obnovy Domova tepom.
pub const OKNO_OBNOV: Duration = Duration::from_secs(600);
/// Toľko obnov v okne = obnova Domova nepomáha → riadený reštart krabičky.
pub const OBNOV_DO_RESTARTU: usize = 3;
/// Prijatý riadený reštart má do tohto času dosku reštartovať (médiá ≤ 10 s, hlásenie ≤ 4 s, núdzový sysrq po 20 s);
/// potom hlavná slučka prestane kŕmiť strážny časovač.
pub const KRMENIE_PO_RESTARTE: Duration = Duration::from_secs(60);

/// Riadok odpovede procesu TV.
pub fn odpoved_tepu(caka: bool, vek_ms: u64) -> String {
    format!("{ODPOVED_TEPU} caka={} vek_ms={vek_ms}", u8::from(caka))
}

/// Rozbor odpovede: (slučka čaká na vstup, vek posledného bodu čakania v ms). Iný riadok `None`.
pub fn rozbor_odpovede(r: &str) -> Option<(bool, u64)> {
    let z = r.trim().strip_prefix(ODPOVED_TEPU)?.strip_prefix(' ')?;
    let mut caka = None;
    let mut vek = None;
    for p in z.split_whitespace() {
        if let Some(h) = p.strip_prefix("caka=") {
            caka = match h {
                "1" => Some(true),
                "0" => Some(false),
                _ => return None,
            };
        } else if let Some(h) = p.strip_prefix("vek_ms=") {
            vek = Some(h.parse::<u64>().ok()?);
        }
    }
    Some((caka?, vek?))
}

/// Je riadok odpoveďou na tep? (do záznamu nejde)
pub fn je_odpoved_tepu(r: &str) -> bool {
    rozbor_odpovede(r).is_some()
}

/// Prečo tep zlyhal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZlyhanieTepu {
    /// koľko sekúnd proces TV nedal znak života (alebo koľko stojí jeho slučka)
    pub sekund: u64,
    pub dovod: &'static str,
}

/// Čo má KLÍČ urobiť v tomto kroku.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KrokTepu {
    Nic,
    /// poslať procesu TV riadok [`OTAZKA_TEPU`]
    Opytaj,
    /// proces TV stojí – ukončiť jeho skupinu procesov a spustiť Domov znova
    Zlyhanie(ZlyhanieTepu),
}

/// Dôvod zlyhania: proces neodpovedá vôbec.
pub const DOVOD_BEZ_ODPOVEDE: &str = "tep H343: proces TV neodpovedá";
/// Dôvod zlyhania: vlákno vstupu odpovedá, hlavná slučka stojí.
pub const DOVOD_SLUCKA: &str = "tep H343: hlavná slučka Domova stojí";

/// Tep procesu TV – čistý automat (čas zvonka).
#[derive(Debug, Clone)]
pub struct TepTv {
    dalsia: Instant,
    otazka: Option<Instant>,
    bez_odpovede: u8,
    /// posledný znak života (štart alebo posledná odpoveď)
    zivot: Instant,
    /// odpoveď hlási stojacu slučku (ms)
    stoji_ms: Option<u64>,
}

impl TepTv {
    /// `spusteny` = kedy KLÍČ proces TV spustil.
    pub fn novy(spusteny: Instant) -> TepTv {
        TepTv {
            dalsia: spusteny + ROZBEH_TEPU,
            otazka: None,
            bez_odpovede: 0,
            zivot: spusteny,
            stoji_ms: None,
        }
    }

    /// Riadok procesu TV: `true` = bola to odpoveď na tep (do záznamu nejde).
    pub fn odpoved(&mut self, r: &str, teraz: Instant) -> bool {
        let Some((caka, vek_ms)) = rozbor_odpovede(r) else { return false };
        self.otazka = None;
        self.bez_odpovede = 0;
        self.zivot = teraz;
        self.stoji_ms = (!caka && Duration::from_millis(vek_ms) >= SLUCKA_STOJI).then_some(vek_ms);
        true
    }

    /// Krok hlavnej slučky KLÍČA – **po** vybratí čakajúcich riadkov procesu TV (odpoveď, ktorá prišla, kým KLÍČ
    /// spal alebo pracoval, sa neráta ako chýbajúca).
    pub fn krok(&mut self, teraz: Instant) -> KrokTepu {
        if let Some(od) = self.otazka {
            if teraz < od + LEHOTA_TEPU {
                return KrokTepu::Nic;
            }
            self.otazka = None;
            self.bez_odpovede = self.bez_odpovede.saturating_add(1);
            if self.bez_odpovede >= BEZ_ODPOVEDE_NAJVIAC {
                self.bez_odpovede = 0;
                return KrokTepu::Zlyhanie(ZlyhanieTepu {
                    sekund: teraz.saturating_duration_since(self.zivot).as_secs(),
                    dovod: DOVOD_BEZ_ODPOVEDE,
                });
            }
        }
        if let Some(ms) = self.stoji_ms.take() {
            return KrokTepu::Zlyhanie(ZlyhanieTepu { sekund: ms / 1000, dovod: DOVOD_SLUCKA });
        }
        if teraz >= self.dalsia {
            self.otazka = Some(teraz);
            self.dalsia = teraz + PERIODA_TEPU;
            return KrokTepu::Opytaj;
        }
        KrokTepu::Nic
    }

    /// Kedy sa má hlavná slučka KLÍČA najneskôr prebudiť (lehota odpovede alebo ďalšia otázka).
    pub fn termin(&self) -> Instant {
        self.otazka.map_or(self.dalsia, |od| od + LEHOTA_TEPU)
    }
}

/// Stupňovanie: obnovy Domova tepom v okne [`OKNO_OBNOV`] – pri [`OBNOV_DO_RESTARTU`] dôvod riadeného reštartu.
#[derive(Debug, Clone, Default)]
pub struct Eskalacia {
    obnovy: Vec<Instant>,
}

impl Eskalacia {
    /// Ďalšia obnova Domova (alebo jeho procesy opustené po SIGKILL): `Some(dôvod)` = riadený reštart krabičky.
    pub fn obnova(&mut self, teraz: Instant, co: &str) -> Option<String> {
        self.obnovy.retain(|t| teraz.saturating_duration_since(*t) < OKNO_OBNOV);
        self.obnovy.push(teraz);
        if self.obnovy.len() < OBNOV_DO_RESTARTU {
            return None;
        }
        let n = self.obnovy.len();
        self.obnovy.clear();
        Some(format!(
            "strážca života (H343): proces TV obnovený {n}× za {} min a stále stojí (naposledy: {co})",
            OKNO_OBNOV.as_secs() / 60
        ))
    }
}

/// Smie hlavná slučka KLÍČA nakŕmiť strážny časovač? `restart_prijaty_pred` = pred akým časom bol prijatý riadený
/// reštart (`None` – žiadny neprebieha). Zaseknutý reštart dokončí hardvér.
pub fn smie_krmit(restart_prijaty_pred: Option<Duration>) -> bool {
    restart_prijaty_pred.is_none_or(|d| d < KRMENIE_PO_RESTARTE)
}

/// Stav záznamníka pádov po štarte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zaznamnik {
    /// doska nemá `/dev/pmsg0` (bez pamäte ramoops v popise hardvéru)
    Nema,
    /// zapnutý, z predošlého štartu nič (prvý štart, vypnutie napájania)
    Prazdny,
    /// riadkov z predošlého štartu
    Riadky(usize),
}

/// Strážny časovač po otvorení.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Casovac {
    pub ziadany_s: i32,
    /// čas, ktorý ovládač skutočne nastavil (`WDIOC_GETTIMEOUT`); `None` – nedá sa zistiť
    pub nastaveny_s: Option<i32>,
    pub identita: String,
    /// `WDIOC_GETBOOTSTATUS`; bit [`WDIOF_CARDRESET`] = posledný reštart urobil časovač (nie každý ovládač ho hlási)
    pub bootstatus: Option<u32>,
}

/// Bit „posledný reštart urobil strážny časovač“ (linux/watchdog.h).
pub const WDIOF_CARDRESET: u32 = 0x0020;
/// Najdlhší výklad v riadku pre zberač (znaky).
pub const VYKLAD_NAJVIAC: usize = 400;

/// Jeden riadok pre zberač po štarte: `STRAZCA_ZIVOTA start …`. Medzery v hodnotách sú `_` (okrem výkladu na konci).
pub fn riadok_startu(casovac: Option<&Casovac>, zaznamnik: Zaznamnik, vyklad: Option<&str>) -> String {
    let c = match casovac {
        None => "casovac=nie".to_string(),
        Some(c) => format!(
            "casovac=ano ziadany_s={} nastaveny_s={} zhoda={} identita={} reset_casovacom={}",
            c.ziadany_s,
            c.nastaveny_s.map_or_else(|| "?".to_string(), |n| n.to_string()),
            match c.nastaveny_s {
                Some(n) if n == c.ziadany_s => "ano",
                Some(_) => "NIE",
                None => "?",
            },
            if c.identita.trim().is_empty() { "?".to_string() } else { c.identita.trim().replace(' ', "_") },
            match c.bootstatus {
                Some(b) if b & WDIOF_CARDRESET != 0 => "ano",
                Some(_) => "nehlasi",
                None => "?",
            }
        ),
    };
    let z = match zaznamnik {
        Zaznamnik::Nema => "zaznamnik=nema".to_string(),
        Zaznamnik::Prazdny => "zaznamnik=prazdny".to_string(),
        Zaznamnik::Riadky(n) => format!("zaznamnik=riadkov:{n}"),
    };
    let v = match vyklad {
        Some(v) => format!(" vyklad: {}", v.chars().take(VYKLAD_NAJVIAC).collect::<String>()),
        None => String::new(),
    };
    format!("STRAZCA_ZIVOTA start {c} {z} (H343){v}")
}

/// Riadky pre zberač, kým nie je zapnutý (štart: záznamník pádov a časovač sa čítajú skôr ako nastavenie zberača).
#[cfg(target_os = "linux")]
mod beh {
    use std::sync::Mutex;

    static PRE_ZBERACA: Mutex<Vec<String>> = Mutex::new(Vec::new());
    /// Najviac toľko čakajúcich riadkov (štart ich dáva 1–2).
    const NAJVIAC: usize = 8;

    /// Riadok zberaču, keď sa zapne.
    pub fn zapamataj(riadok: String) {
        let mut g = crate::posledna_sanca::zamkni(&PRE_ZBERACA);
        if g.len() < NAJVIAC {
            g.push(riadok);
        }
    }

    /// Čakajúce riadky (raz).
    pub fn vezmi() -> Vec<String> {
        std::mem::take(&mut *crate::posledna_sanca::zamkni(&PRE_ZBERACA))
    }
}

#[cfg(target_os = "linux")]
pub use beh::{vezmi, zapamataj};

#[cfg(test)]
mod skusky {
    use super::*;

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    /// Odpoveď procesu TV sa zloží a rozoberie; cudzie riadky (aj `ZIJEM` poistky H43) nie sú tep.
    #[test]
    fn h343_odpoved_tepu_tam_a_spat() {
        assert_eq!(odpoved_tepu(true, 0), "TEP_ZIJEM caka=1 vek_ms=0");
        assert_eq!(rozbor_odpovede("TEP_ZIJEM caka=1 vek_ms=0"), Some((true, 0)));
        assert_eq!(rozbor_odpovede(" TEP_ZIJEM caka=0 vek_ms=91234 \n"), Some((false, 91234)));
        assert_eq!(rozbor_odpovede(&odpoved_tepu(false, 7)), Some((false, 7)));
        for zly in [
            "ZIJEM",
            "TEP",
            "TEP_ZIJEM",
            "TEP_ZIJEM caka=1",
            "TEP_ZIJEM caka=2 vek_ms=1",
            "TEP_ZIJEMX caka=1 vek_ms=1",
            "TV FILM_TEPLO cast=usek",
            "TEP_ZIJEM caka=1 vek_ms=-1",
        ] {
            assert_eq!(rozbor_odpovede(zly), None, "{zly}");
            assert!(!je_odpoved_tepu(zly));
        }
    }

    /// Zdravý Domov: prvá otázka až po rozbehu, potom raz za periódu; odpoveď (aj počas filmu – slučka čaká)
    /// nikdy nevedie k zlyhaniu.
    #[test]
    fn h343_zdravy_domov_sa_neobnovuje() {
        let t0 = Instant::now();
        let mut tep = TepTv::novy(t0);
        assert_eq!(tep.krok(t0 + s(1)), KrokTepu::Nic);
        assert_eq!(tep.krok(t0 + s(59)), KrokTepu::Nic);
        assert_eq!(tep.termin(), t0 + ROZBEH_TEPU);
        let mut otazok = 0;
        // 10 minút po štvrť sekunde
        for i in 0..2400u64 {
            let teraz = t0 + s(60) + Duration::from_millis(250 * i);
            match tep.krok(teraz) {
                KrokTepu::Opytaj => {
                    otazok += 1;
                    assert_eq!(tep.termin(), teraz + LEHOTA_TEPU);
                    // odpoveď príde hneď; každá tretia hlási prácu slučky kratšiu ako prah
                    let r = if otazok % 3 == 0 { odpoved_tepu(false, 20_000) } else { odpoved_tepu(true, 5) };
                    assert!(tep.odpoved(&r, teraz + Duration::from_millis(3)));
                }
                KrokTepu::Nic => {}
                z => panic!("zdravý Domov: {z:?}"),
            }
        }
        assert_eq!(otazok, 60, "raz za 10 s");
    }

    /// Zastavený proces TV (ako SIGSTOP): dve otázky bez odpovede → zlyhanie najneskôr 25 s po poslednej odpovedi
    /// plus perióda; jedna stratená odpoveď nestačí.
    #[test]
    fn h343_proces_bez_odpovede_sa_obnovi_do_pol_minuty() {
        let t0 = Instant::now();
        let mut tep = TepTv::novy(t0);
        let a = t0 + ROZBEH_TEPU;
        assert_eq!(tep.krok(a), KrokTepu::Opytaj);
        assert!(tep.odpoved(&odpoved_tepu(true, 1), a + Duration::from_millis(10)));
        // proces zamrzne hneď po odpovedi
        let zamrzol = a + Duration::from_millis(10);
        let mut teraz = zamrzol;
        let mut otazok = 0;
        let zlyhanie = loop {
            teraz += Duration::from_millis(250);
            match tep.krok(teraz) {
                KrokTepu::Opytaj => otazok += 1,
                KrokTepu::Zlyhanie(z) => break z,
                KrokTepu::Nic => {}
            }
            assert!(teraz < zamrzol + s(60), "zlyhanie neprišlo");
        };
        assert_eq!(otazok, 2);
        assert_eq!(zlyhanie.dovod, DOVOD_BEZ_ODPOVEDE);
        let trvalo = teraz.saturating_duration_since(zamrzol);
        assert!(trvalo <= s(26), "od zamrznutia po rozhodnutie {trvalo:?}");
        assert!((24..=26).contains(&zlyhanie.sekund), "{}", zlyhanie.sekund);

        // jedna stratená odpoveď: ďalšia odpoveď počítadlo vynuluje
        let mut tep = TepTv::novy(t0);
        assert_eq!(tep.krok(a), KrokTepu::Opytaj);
        assert_eq!(tep.krok(a + s(5)), KrokTepu::Nic, "prvá bez odpovede – ešte nič");
        assert_eq!(tep.krok(a + s(10)), KrokTepu::Opytaj);
        assert!(tep.odpoved(&odpoved_tepu(true, 1), a + s(11)));
        assert_eq!(tep.krok(a + s(20)), KrokTepu::Opytaj);
        assert_eq!(tep.krok(a + s(25)), KrokTepu::Nic, "znova len prvá");
    }

    /// Odpoveď, ktorá prišla, kým KLÍČ spal dlhšie ako lehota, nie je chýbajúca – riadky sa vyberajú pred krokom.
    #[test]
    fn h343_neskory_krok_klica_nie_je_zlyhanie_domova() {
        let t0 = Instant::now();
        let mut tep = TepTv::novy(t0);
        let a = t0 + ROZBEH_TEPU;
        for i in 0..10u64 {
            // hlavná slučka KLÍČA sa prebúdza len raz za 20 s
            let teraz = a + s(20 * i);
            assert_eq!(tep.krok(teraz), KrokTepu::Opytaj, "kolo {i}");
            // odpoveď čaká v rúre – KLÍČ ju vyberie až v ďalšom kole, pred krokom
            assert!(tep.odpoved(&odpoved_tepu(true, 0), teraz + s(20)));
        }
    }

    /// Vlákno vstupu odpovedá, ale hlavná slučka Domova je mimo čakania dlhšie ako prah → zlyhanie; kratšie nie.
    #[test]
    fn h343_stojaca_slucka_domova() {
        let t0 = Instant::now();
        let mut tep = TepTv::novy(t0);
        let a = t0 + ROZBEH_TEPU;
        assert_eq!(tep.krok(a), KrokTepu::Opytaj);
        assert!(tep.odpoved(&odpoved_tepu(false, 89_999), a));
        assert_eq!(tep.krok(a + s(1)), KrokTepu::Nic);
        assert_eq!(tep.krok(a + s(10)), KrokTepu::Opytaj);
        assert!(tep.odpoved(&odpoved_tepu(false, 99_999), a + s(10)));
        assert_eq!(tep.krok(a + s(11)), KrokTepu::Zlyhanie(ZlyhanieTepu { sekund: 99, dovod: DOVOD_SLUCKA }));
        // slučka, ktorá čaká (film, pokoj), nestojí, nech je bod čakania akokoľvek starý
        let mut tep = TepTv::novy(t0);
        assert_eq!(tep.krok(a), KrokTepu::Opytaj);
        assert!(tep.odpoved(&odpoved_tepu(true, 7_200_000), a));
        assert_eq!(tep.krok(a + s(1)), KrokTepu::Nic);
    }

    /// Stupňovanie: tretia obnova v 10 minútach žiada riadený reštart; staršie obnovy sa nerátajú.
    #[test]
    fn h343_stupnovanie_na_restart_krabicky() {
        let t0 = Instant::now();
        let mut e = Eskalacia::default();
        assert_eq!(e.obnova(t0, "a"), None);
        assert_eq!(e.obnova(t0 + s(120), "b"), None);
        let d = e.obnova(t0 + s(240), "proces TV neodpovedá").expect("tretia v okne");
        assert!(d.contains("H343") && d.contains("3×") && d.contains("proces TV neodpovedá"), "{d}");
        // po žiadosti sa počíta odznova
        assert_eq!(e.obnova(t0 + s(250), "c"), None);
        // obnovy rozložené cez hodinu reštart nežiadajú
        let mut e = Eskalacia::default();
        for i in 0..12u64 {
            assert_eq!(e.obnova(t0 + s(i * 301), "x"), None, "obnova {i}");
        }
    }

    /// Kŕmenie: bez reštartu vždy; po prijatom riadenom reštarte ešte minútu, potom dosku reštartuje hardvér.
    #[test]
    fn h343_krmenie_strazneho_casovaca() {
        assert!(smie_krmit(None));
        assert!(smie_krmit(Some(Duration::ZERO)));
        assert!(smie_krmit(Some(s(59))));
        assert!(!smie_krmit(Some(KRMENIE_PO_RESTARTE)));
        assert!(!smie_krmit(Some(s(3600))));
        // riadený reštart má čas: médiá 10 s + hlásenie 4 s + núdzový sysrq 20 s + 2 s
        assert!(KRMENIE_PO_RESTARTE >= s(10 + 4 + 20 + 2 + 15));
    }

    /// Od zamrznutia po nový Domov: tep + ukončenie (SIGTERM 2 s, SIGKILL) + Domov znova o 2 s ≈ 30 s.
    #[test]
    fn h343_cas_obnovy_je_okolo_pol_minuty() {
        let najhorsie = PERIODA_TEPU + LEHOTA_TEPU + PERIODA_TEPU + s(2) + s(2);
        assert!(najhorsie <= s(30), "{najhorsie:?}");
        assert!(SLUCKA_STOJI >= s(60), "prah stojacej slučky nad lehotami siete Domova");
        assert!(ROZBEH_TEPU >= s(30));
    }

    /// Riadok štartu pre zberač: nastavený čas, zhoda, reset časovačom, záznamník a výklad (skrátený).
    #[test]
    fn h343_riadok_startu_pre_zberac() {
        let c = Casovac {
            ziadany_s: 15,
            nastaveny_s: Some(15),
            identita: "Meson GXBB Watchdog".into(),
            bootstatus: Some(0),
        };
        assert_eq!(
            riadok_startu(Some(&c), Zaznamnik::Prazdny, None),
            "STRAZCA_ZIVOTA start casovac=ano ziadany_s=15 nastaveny_s=15 zhoda=ano identita=Meson_GXBB_Watchdog \
             reset_casovacom=nehlasi zaznamnik=prazdny (H343)"
        );
        let c = Casovac { nastaveny_s: Some(8), bootstatus: Some(WDIOF_CARDRESET), ..c };
        let r = riadok_startu(Some(&c), Zaznamnik::Riadky(31), Some("pred reštartom bez paniky jadra"));
        assert!(r.contains("nastaveny_s=8 zhoda=NIE"), "{r}");
        assert!(
            r.contains("reset_casovacom=ano zaznamnik=riadkov:31 (H343) vyklad: pred reštartom bez paniky"),
            "{r}"
        );
        let c = Casovac { nastaveny_s: None, bootstatus: None, identita: " ".into(), ..c };
        let r = riadok_startu(Some(&c), Zaznamnik::Nema, None);
        assert!(r.contains("nastaveny_s=? zhoda=? identita=? reset_casovacom=? zaznamnik=nema"), "{r}");
        assert_eq!(
            riadok_startu(None, Zaznamnik::Nema, None),
            "STRAZCA_ZIVOTA start casovac=nie zaznamnik=nema (H343)"
        );
        let dlhy = "ž".repeat(1000);
        let r = riadok_startu(None, Zaznamnik::Riadky(1), Some(&dlhy));
        assert_eq!(r.chars().filter(|c| *c == 'ž').count(), VYKLAD_NAJVIAC);
    }
}

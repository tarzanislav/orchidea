//! **H497 – ovládanie na strane Domova** (V4 kontroly H496): brána stlačení, odozva a súhrn `OVLADANIE cast=obraz`.
//!
//! **Prečo brána:** stlačenia čakajú v rade, kým Domov kreslí alebo načíta. OK, ktoré človek stlačil na plagáte
//! druhýkrát, lebo prvé nemalo hneď odozvu, sa potom vykonalo už v otvorenom detaile – film sa pustil sám a server
//! dostal žiadosť navyše. Pravidlo: **OK, ▶ a Späť stlačené skôr, než človek videl terajšiu obrazovku, sa na nej
//! nevykonajú.** Stlačenie má čas z jadra ([`super::oddel_cas`]), obrazovka čas prvého prenosu na televízor.
//!
//! **Hranica [`REZERVA`] 150 ms po prenose:** udalosť z ovládača IR vznikne najmenej 85 ms po stlačení (rám NEC
//! 67,5 ms a jeho dokončenie, `ovladanie::ir`), z CEC podobne; obraz ukáže televízor 20 až 100 ms po prenose. Kláves,
//! ktorý prišiel do 150 ms po prenose, teda človek stlačil najneskôr 65 ms po ňom – skôr, než obraz mohol vidieť
//! (reakcia na obraz trvá najmenej ~180 ms). Rýchly človek, ktorý obrazovku pozná a nečaká na ňu, stratí len
//! stlačenie, ktoré padne do jej vzniku – a práve vtedy vidí, že sa obrazovka zmenila. Neskoršie stlačenia, pohyb,
//! Domov, Stop a písanie na tej istej obrazovke sa nezahadzujú nikdy.
//!
//! **Nová obrazovka** je iné meno (Domov, S3, IPTV, Nastavenia, Otázka …), iná stopa ([`obrazovka`] – napr. detail
//! nad knižnicou, otvorené okno, prvé tituly namiesto „Načítavam…“) alebo výslovné [`nova_obrazovka`]. Ďalšie
//! prekreslenie tej istej obrazovky (doplnené údaje, plagáty) novou nie je, ani zmena, ktorú urobila šípka (▶ z ľavého
//! menu do obsahu a hneď OK je zámer). Pri štarte prehrávača je obrazovkou až
//! prvá snímka: OK a ▶ dovtedy prehrávač nedostane (predtým film po prvej snímke hneď pozastavili); pri živej
//! stanici OK znamená zoznam staníc a platí znova po [`NACITANIE_STANICE`].

use super::spravca::KedySuhrn;
use super::{Casy, PREDPONA, alebo_pomlcka};
use crate::ovladac::Tlacidlo;
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Toľko po prenose obrazovky ešte stlačenie patrí predošlej.
pub const REZERVA: Duration = Duration::from_millis(150);
/// Po tomto čase bez obrazu OK pri otvárajúcej sa živej stanici znova platí (zoznam staníc).
pub const NACITANIE_STANICE: Duration = Duration::from_millis(1500);

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Film {
    #[default]
    Nie,
    /// prehrávač sa spustil a ešte neukázal obraz
    Otvara { ziva: bool, od: Instant },
    /// hrá od (prvá snímka)
    Hra(Instant),
}

/// Prečo sa stlačenie nevykonalo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stare {
    Ok,
    Spat,
    Film,
}

/// Počty od posledného súhrnu – len čísla.
#[derive(Debug, Default)]
struct Pocty {
    stlaceni: u32,
    ok: u32,
    spat: u32,
    pohyb: u32,
    zlucene: u32,
    rad_najviac: usize,
    stare_ok: u32,
    stare_spat: u32,
    stare_film: u32,
    prebudili: u32,
    odozva: Casy,
    cakanie: Casy,
    detail: u32,
    detail_vopred: u32,
    plan: u32,
    detail_caka: u32,
    /// najkratší čas od otvorenia detailu po žiadosť o plán (ms) – pod 500 ms zdvojené OK
    plan_po_detaile_ms: Option<u64>,
}

/// Stav brány.
#[derive(Debug, Default)]
pub struct Brana {
    meno: &'static str,
    stopa: u64,
    /// obrazovka sa zmenila a ešte nebola na televízore
    nova: bool,
    /// posledné, čo slučka vykonala, bol pohyb – zmenu obrazovky, ktorú urobil (▶ z menu do obsahu), človek čaká
    pohyb: bool,
    /// kedy bola terajšia obrazovka prvýkrát na televízore
    ukazana: Option<Instant>,
    film: Film,
    detail_od: Option<Instant>,
    kedy: KedySuhrn,
    p: Pocty,
}

static BRANA: Mutex<Option<Brana>> = Mutex::new(None);

fn brana<T>(f: impl FnOnce(&mut Brana) -> T) -> T {
    let mut b: MutexGuard<'_, Option<Brana>> = BRANA.lock().unwrap_or_else(|e| e.into_inner());
    f(b.get_or_insert_default())
}

/// Stopa obrazovky z jej častí (druh, zásobník, titul, okno …).
pub fn stopa(casti: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    casti.hash(&mut h);
    h.finish()
}

/// Čo je na obrazovke relácie po kroku – iná stopa ako naposledy = nová obrazovka (od najbližšieho prenosu).
pub fn obrazovka(stopa: u64) {
    brana(|b| b.obrazovka(stopa));
}

/// Slučka vybrala správu vlákna alebo jej vypršal čas – ďalšiu zmenu obrazovky človek nečaká.
pub fn bez_klavesu() {
    brana(Brana::bez_klavesu);
}

/// Najbližší prenos je nová obrazovka, aj keď má rovnaké meno a stopu (iná otázka, návrat z filmu, prebudenie).
pub fn nova_obrazovka() {
    brana(|b| b.nova = true);
}

/// Obraz obrazovky `meno` je na televízore (koniec prenosu).
pub fn preneseny(meno: &'static str, teraz: Instant) {
    brana(|b| b.preneseny(meno, teraz));
}

/// Rovina sa zapla po zhasnutí alebo šetriči – obrazovku človek uvidí až teraz.
pub fn zapnuta(klaves: bool) {
    brana(|b| {
        b.ukazana = Some(Instant::now());
        b.p.prebudili += u32::from(klaves);
    });
}

/// Prehrávač sa spustil (`ziva` = živá stanica IPTV).
pub fn film_otvara(ziva: bool) {
    brana(|b| b.film = Film::Otvara { ziva, od: Instant::now() });
}

/// Riadok prehrávača: prvá snímka je na obrazovke.
pub fn riadok_filmu(r: &str) {
    if r.starts_with("FILM verzia=") {
        brana(|b| {
            // hudba LÝRY (bez `film_otvara`) obrazovku nemení
            if b.film != Film::Nie {
                b.film = Film::Hra(Instant::now());
            }
        });
    }
}

/// Prehrávač skončil – obrazovka pod ním (aj tá istá ako pred filmom) je nová.
pub fn film_skoncil() {
    brana(|b| {
        if std::mem::take(&mut b.film) != Film::Nie {
            b.nova = true;
        }
    });
}

/// Smie sa stlačenie vykonať? `stlacene` = čas stlačenia (`None` = neznámy – vždy áno). Zároveň ho spočíta.
pub fn pusti(t: Option<Tlacidlo>, stlacene: Option<Instant>, v_rade: usize, teraz: Instant) -> bool {
    brana(|b| b.pusti(t, stlacene, v_rade, teraz))
}

/// Šípka zlúčená do jedného kreslenia.
pub fn zlucena() {
    brana(|b| {
        b.p.zlucene += 1;
        b.p.stlaceni += 1;
        b.p.pohyb += 1;
    });
}

/// Odozva: čakanie v rade a čas od stlačenia po obraz (ms).
pub fn odozva(cakanie_ms: u128, spolu_ms: u128) {
    brana(|b| {
        b.p.cakanie.pridaj(cakanie_ms);
        b.p.odozva.pridaj(spolu_ms);
    });
}

/// Príkaz pre vlákno servera – počítajú sa len detaily a plány (bez id).
pub fn prikaz_s3(p: &crate::s3::PrikazS3) {
    use crate::s3::PrikazS3 as P;
    brana(|b| match p {
        P::Polozka(_) => b.p.detail += 1,
        P::DetailVopred(_) => b.p.detail_vopred += 1,
        P::Plan { .. } | P::PlanSerialu { .. } => {
            b.p.plan += 1;
            if let Some(t) = b.detail_od.take() {
                let ms = t.elapsed().as_millis() as u64;
                b.p.plan_po_detaile_ms = Some(b.p.plan_po_detaile_ms.map_or(ms, |m| m.min(ms)));
            }
        }
        _ => {}
    });
}

/// Otvoril sa detail titulu (meranie zdvojeného OK).
pub fn detail_otvoreny() {
    brana(|b| b.detail_od = Some(Instant::now()));
}

/// OK na titul, ktorého detail sa už načíta – na server nešlo nič.
pub fn detail_caka() {
    brana(|b| b.p.detail_caka += 1);
}

/// Riadok `OVLADANIE cast=obraz`, keď je naň čas (pri prebudení slučky, ktoré aj tak je).
pub fn suhrn(teraz: Instant) -> Option<String> {
    brana(|b| b.suhrn(teraz))
}

impl Brana {
    pub fn bez_klavesu(&mut self) {
        self.pohyb = false;
    }

    pub fn obrazovka(&mut self, stopa: u64) {
        if std::mem::replace(&mut self.stopa, stopa) != stopa && !self.pohyb {
            self.nova = true;
        }
    }

    pub fn preneseny(&mut self, meno: &'static str, teraz: Instant) {
        // „S3, menu“ a „S3, oblasť“ sú časti tej istej obrazovky
        let meno = meno.split(',').next().unwrap_or(meno);
        // kláves nad šetričom ho len ukončí – obrazovka pod ním je na televízore až po `zapnuta`
        if meno == "Šetrič" {
            return;
        }
        // Domov znova kreslí – film skončil, aj keď to prehrávač nestihol povedať (poistka, zaseknutý proces); zoznam
        // staníc pod otvárajúcou sa stanicou sa kresliť smie
        if !matches!(self.film, Film::Nie | Film::Otvara { ziva: true, .. }) {
            self.film = Film::Nie;
            self.nova = true;
        }
        if std::mem::replace(&mut self.meno, meno) != meno || std::mem::take(&mut self.nova) {
            self.nova = false;
            self.ukazana = Some(teraz);
        }
    }

    fn stare(&self, t: Tlacidlo, stlacene: Instant, teraz: Instant) -> Option<Stare> {
        use Tlacidlo as T;
        let skor = |od: Instant| stlacene < od + REZERVA;
        let potvrdenie = matches!(t, T::Ok | T::Prehraj | T::PrehrajPauza);
        match self.film {
            Film::Otvara { ziva, od } if potvrdenie => {
                let vyprsalo = ziva && teraz.saturating_duration_since(od) >= NACITANIE_STANICE;
                (!vyprsalo || skor(od)).then_some(Stare::Film)
            }
            Film::Hra(od) if potvrdenie => skor(od).then_some(Stare::Film),
            // Späť otváranie filmu zruší vždy; počas filmu patrí prehrávaču
            Film::Otvara { od, .. } if t == T::Spat => skor(od).then_some(Stare::Spat),
            Film::Otvara { .. } | Film::Hra(_) => None,
            Film::Nie if potvrdenie || t == T::Spat => self
                .ukazana
                .filter(|od| skor(*od))
                .map(|_| if t == T::Spat { Stare::Spat } else { Stare::Ok }),
            Film::Nie => None,
        }
    }

    pub fn pusti(
        &mut self,
        t: Option<Tlacidlo>,
        stlacene: Option<Instant>,
        v_rade: usize,
        teraz: Instant,
    ) -> bool {
        use Tlacidlo as T;
        self.kedy.stlacenie(teraz);
        self.p.stlaceni += 1;
        self.p.rad_najviac = self.p.rad_najviac.max(v_rade);
        match t {
            Some(T::Ok) => self.p.ok += 1,
            Some(T::Spat) => self.p.spat += 1,
            Some(T::Hore | T::Dole | T::Vlavo | T::Vpravo | T::StranaHore | T::StranaDole) => {
                self.p.pohyb += 1
            }
            _ => {}
        }
        let (Some(t), Some(stlacene)) = (t, stlacene) else {
            self.pohyb = false;
            return true;
        };
        let stare = self.stare(t, stlacene, teraz);
        match stare {
            Some(Stare::Ok) => self.p.stare_ok += 1,
            Some(Stare::Spat) => self.p.stare_spat += 1,
            Some(Stare::Film) => self.p.stare_film += 1,
            None => {}
        }
        if stare.is_none() {
            self.pohyb = !matches!(t, T::Ok | T::Prehraj | T::PrehrajPauza | T::Spat | T::Domov);
        }
        stare.is_none()
    }

    fn suhrn(&mut self, teraz: Instant) -> Option<String> {
        if !self.kedy.cas(teraz) {
            return None;
        }
        let p = std::mem::take(&mut self.p);
        Some(format!(
            "{PREDPONA} cast=obraz stlaceni={} ok={} spat={} pohyb={} zlucene={} rad_najviac={} stare_ok={} \
             stare_spat={} stare_film={} prebudili={} klaves_obraz_ms={} cakanie_v_rade_ms={} detail={} \
             detail_vopred={} detail_caka={} plan={} plan_po_detaile_ms={}",
            p.stlaceni,
            p.ok,
            p.spat,
            p.pohyb,
            p.zlucene,
            p.rad_najviac,
            p.stare_ok,
            p.stare_spat,
            p.stare_film,
            p.prebudili,
            p.odozva.text(),
            p.cakanie.text(),
            p.detail,
            p.detail_vopred,
            p.detail_caka,
            p.plan,
            alebo_pomlcka(p.plan_po_detaile_ms),
        ))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use Tlacidlo as T;

    struct Cas(Instant);
    impl Cas {
        fn ms(&self, ms: u64) -> Instant {
            self.0 + Duration::from_millis(ms)
        }
    }

    fn b_s_plagatmi(t: &Cas) -> Brana {
        let mut b = Brana::default();
        b.obrazovka(1);
        b.preneseny("S3", t.ms(0));
        b
    }

    /// Dvojité OK na plagáte: druhé stlačené, kým detail nebol na televízore (alebo do 150 ms po ňom), sa v ňom
    /// nevykoná; neskoršie áno. Doplnenie údajov detailu (ďalší prenos tej istej obrazovky) hranicu neposúva.
    #[test]
    fn h497_druhe_ok_sa_v_detaile_nevykona() {
        let t = Cas(Instant::now());
        let mut b = b_s_plagatmi(&t);
        assert!(b.pusti(Some(T::Ok), Some(t.ms(1000)), 0, t.ms(1002)));
        b.obrazovka(2);
        b.preneseny("S3", t.ms(1180));
        for (stlacene, ano) in [(1100, false), (1179, false), (1329, false), (1330, true), (1600, true)] {
            assert_eq!(b.pusti(Some(T::Ok), Some(t.ms(stlacene)), 0, t.ms(1700)), ano, "{stlacene}");
            assert_eq!(b.pusti(Some(T::Prehraj), Some(t.ms(stlacene)), 0, t.ms(1700)), ano);
            assert_eq!(b.pusti(Some(T::Spat), Some(t.ms(stlacene)), 0, t.ms(1700)), ano);
        }
        b.preneseny("S3, oblasť", t.ms(2000));
        b.obrazovka(2);
        b.preneseny("S3", t.ms(2100));
        assert!(b.pusti(Some(T::Ok), Some(t.ms(1900)), 0, t.ms(2200)), "tá istá obrazovka");
        assert_eq!((b.p.stare_ok, b.p.stare_spat), (6, 3));
    }

    /// Pohyb, Domov, Stop, číslice a stlačenia bez času idú vždy – aj staré.
    #[test]
    fn h497_pohyb_a_domov_vzdy() {
        let t = Cas(Instant::now());
        let mut b = b_s_plagatmi(&t);
        b.obrazovka(2);
        b.preneseny("S3", t.ms(1000));
        for k in [T::Hore, T::Dole, T::Vlavo, T::Vpravo, T::Domov, T::Stop, T::Pauza, T::Cislo(1), T::Ponuka]
        {
            assert!(b.pusti(Some(k), Some(t.ms(500)), 0, t.ms(1001)), "{k:?}");
        }
        assert!(b.pusti(Some(T::Ok), None, 0, t.ms(1001)), "robot, skúšky");
        assert!(b.pusti(None, Some(t.ms(500)), 0, t.ms(1001)));
    }

    /// Zmena obrazovky šípkou (▶ z menu do obsahu) rýchle OK nezahodí; zmena správou vlákna (prišli tituly) áno.
    #[test]
    fn h497_ok_hned_po_sipke_plati() {
        let t = Cas(Instant::now());
        let mut b = b_s_plagatmi(&t);
        assert!(b.pusti(Some(T::Vpravo), Some(t.ms(1000)), 0, t.ms(1001)));
        b.obrazovka(2);
        b.preneseny("S3", t.ms(1150));
        assert!(b.pusti(Some(T::Ok), Some(t.ms(1120)), 0, t.ms(1151)), "▶ OK");
        b.pohyb = false; // `bez_klavesu`
        b.obrazovka(3);
        b.preneseny("S3", t.ms(2000));
        assert!(!b.pusti(Some(T::Ok), Some(t.ms(1990)), 0, t.ms(2001)));
    }

    /// Iné meno obrazovky (Domov → S3, panel otázky nad Domovom) je nová obrazovka aj bez stopy.
    #[test]
    fn h497_otazka_ktoru_clovek_nevidel() {
        let t = Cas(Instant::now());
        let mut b = Brana::default();
        b.preneseny("Domov", t.ms(0));
        b.preneseny("Domov, z pamäte", t.ms(400));
        assert!(b.pusti(Some(T::Ok), Some(t.ms(300)), 0, t.ms(500)));
        b.preneseny("Otázka", t.ms(1000));
        assert!(!b.pusti(Some(T::Ok), Some(t.ms(950)), 0, t.ms(1010)));
        assert!(b.pusti(Some(T::Ok), Some(t.ms(1400)), 0, t.ms(1410)));
        b.nova = true;
        b.preneseny("Otázka", t.ms(2000));
        assert!(!b.pusti(Some(T::Ok), Some(t.ms(1990)), 0, t.ms(2010)), "iná otázka");
    }

    /// Štart prehrávača: OK a ▶ pred prvou snímkou film nedostane (predtým ho hneď pozastavili), Späť ho zruší;
    /// živá stanica po 1,5 s načítania OK znova prijme.
    #[test]
    fn h497_ok_v_rade_pri_starte_filmu() {
        let t = Cas(Instant::now());
        let mut b = b_s_plagatmi(&t);
        b.film = Film::Otvara { ziva: false, od: t.ms(1000) };
        assert!(!b.pusti(Some(T::Ok), Some(t.ms(900)), 0, t.ms(1100)));
        assert!(!b.pusti(Some(T::PrehrajPauza), Some(t.ms(5000)), 0, t.ms(5001)));
        assert!(b.pusti(Some(T::Spat), Some(t.ms(3000)), 0, t.ms(3001)));
        assert!(b.pusti(Some(T::Vpravo), Some(t.ms(3000)), 0, t.ms(3001)));
        b.film = Film::Hra(t.ms(6000));
        assert!(!b.pusti(Some(T::Ok), Some(t.ms(6100)), 0, t.ms(6101)));
        assert!(b.pusti(Some(T::Ok), Some(t.ms(6200)), 0, t.ms(6201)), "pauza");
        assert_eq!(b.p.stare_film, 3);
        b.film = Film::Otvara { ziva: true, od: t.ms(10_000) };
        assert!(!b.pusti(Some(T::Ok), Some(t.ms(10_500)), 0, t.ms(10_501)));
        assert!(b.pusti(Some(T::Ok), Some(t.ms(11_600)), 0, t.ms(11_601)));
        assert!(!b.pusti(Some(T::Ok), Some(t.ms(10_100)), 0, t.ms(11_700)), "staré ostáva staré");
    }

    /// Prehrávač skončil bez slova (poistka ho ukončila) – prvý obraz Domova stav filmu zruší, OK znova platí.
    #[test]
    fn h497_po_filme_ok_plati_aj_bez_konca() {
        let t = Cas(Instant::now());
        for film in [Film::Otvara { ziva: false, od: t.ms(1000) }, Film::Hra(t.ms(1000))] {
            let mut b = b_s_plagatmi(&t);
            b.film = film;
            b.preneseny("S3", t.ms(5000));
            assert!(!b.pusti(Some(T::Ok), Some(t.ms(4900)), 0, t.ms(5001)), "obrazovka po filme je nová");
            assert!(b.pusti(Some(T::Ok), Some(t.ms(5200)), 0, t.ms(5201)));
        }
    }

    /// Riadok má len čísla; po súhrne sa počíta odznova a najviac raz za 10 min.
    #[test]
    fn h497_riadok_obrazu() {
        let t = Cas(Instant::now());
        let mut b = b_s_plagatmi(&t);
        assert_eq!(b.suhrn(t.ms(3_600_000)), None, "nič sa nestláčalo");
        b.pusti(Some(T::Ok), Some(t.ms(1000)), 3, t.ms(1001));
        b.pusti(Some(T::Dole), Some(t.ms(1100)), 1, t.ms(1101));
        b.p.odozva.pridaj(90);
        assert_eq!(b.suhrn(t.ms(2000)), None);
        let r = b.suhrn(t.ms(62_000)).unwrap();
        assert!(
            r.starts_with("OVLADANIE cast=obraz stlaceni=2 ok=1 spat=0 pohyb=1 zlucene=0 rad_najviac=3 "),
            "{r}"
        );
        assert!(r.contains(" klaves_obraz_ms=90/90/90 "), "{r}");
        assert!(crate::cierna_skrinka::je_dolezity(&r));
        for pole in r.split_whitespace().skip(1) {
            let (_, hodnota) = pole.split_once('=').expect(pole);
            assert!(hodnota == "obraz" || hodnota.chars().all(|c| "0123456789/-".contains(c)), "{pole}");
        }
        assert_eq!(b.suhrn(t.ms(9_000_000)), None);
    }
}

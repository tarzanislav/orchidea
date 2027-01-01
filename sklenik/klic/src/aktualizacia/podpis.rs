//! **H505 – podpis vydavateľa na krabičke so zberačom:** krabička si balík overí sama, skôr než stiahne čo i len jeden
//! súbor a zapíše ho na kartu. Týka sa balíka KLÍČA aj zavádzacích súborov (jadier) – oba idú od zberača.
//!
//! - Overenie a pravidlá sú v [`sklenik_korene::podpis_balika`], kľúče v [`sklenik_korene::kanal::VEREJNY_KLUC`].
//! - **Kedy je podpis povinný:** natrvalo od prvého platného podpisu, ktorý táto krabička sama overila ([`Stav`], dve kópie
//!   v priečinku aktualizácie na karte). Dovtedy berie balíky ako doteraz – nová karta pri starom serveri sa neodreže.
//! - **Balík bez povinného podpisu nie je zlyhanie:** verzia len **čaká na podpis** ([`cakaj`]) – jeden riadok do denníka
//!   a zberaču, ďalší pokus potichu o 30 min (len popis a podpis, asi 15 kB). Nezapíše sa medzi zlyhané ani odmietnuté
//!   verzie, Hýfu nezastaví a po podpise sa normálne nainštaluje.
//! - **Štartér, návrat na potvrdenú verziu a KLÍČ z karty** podpis ani čas neposudzujú – návrat po zlyhaní ide vždy.

use super::*;
use sklenik_korene::podpis_balika::{self, Stav};

/// Stav z karty (`None` = ešte neprečítaný).
static STAV_PODPISOV: Mutex<Option<Stav>> = Mutex::new(None);
/// Podpis je povinný – náznak pre správy zberaču ([`povinny`]).
static POVINNY: AtomicBool = AtomicBool::new(false);
/// Čo čaká na podpis: meno, dôvod, kedy sa naposledy skúsilo.
static CAKA: Mutex<Vec<(String, String, Instant)>> = Mutex::new(Vec::new());
/// Ďalší pokus o verziu, ktorá čaká na podpis.
const ZNOVA_PO_PODPISE: Duration = Duration::from_secs(30 * 60);

/// Vyžaduje krabička podpis? Ide do správ zberaču (`podpis=1`) – zberač potom nepodpísaný balík ani neponúkne.
pub fn povinny() -> bool {
    POVINNY.load(Ordering::Relaxed)
}

/// Stav podpisov z karty (číta sa raz). Chyba = karta sa nedá pripojiť, skúsi sa pri ďalšej ponuke.
pub(super) fn stav() -> Result<Stav, String> {
    if let Some(s) = crate::posledna_sanca::zamkni(&STAV_PODPISOV).as_ref() {
        return Ok(s.clone());
    }
    let s = {
        let _z = KARTA_ZAMOK.lock();
        let koren = pripoj_nosic()?;
        let s = Stav::citaj(&koren);
        odpoj();
        s
    };
    hlas(s.veta());
    POVINNY.store(s.povinny, Ordering::Relaxed);
    *crate::posledna_sanca::zamkni(&STAV_PODPISOV) = Some(s.clone());
    Ok(s)
}

/// Balík `b` s platným podpisom sa prijal: podpis je odteraz povinný a starší balík neplatí. Keď sa zápis nepodarí,
/// platí to do reštartu a zapíše sa pri ďalšom balíku.
fn prijmi(b: &Balik) {
    let Ok(mut s) = stav() else { return };
    let (pred, prvy) = (s.clone(), !s.povinny);
    s.prijmi(b);
    if s == pred {
        return;
    }
    let r = {
        let _z = KARTA_ZAMOK.lock();
        pripoj_nosic().and_then(|koren| {
            let r = fs::create_dir_all(&koren).and_then(|()| s.zapis(&koren)).map_err(|e| e.to_string());
            odpoj();
            r
        })
    };
    if let Err(e) = r {
        hlas(&format!("podpis aktualizácií (H505): stav sa nedá zapísať na kartu ({e})"));
    }
    if prvy {
        hlas(s.veta());
        crate::zber::hlasenie(s.veta());
    }
    POVINNY.store(true, Ordering::Relaxed);
    *crate::posledna_sanca::zamkni(&STAV_PODPISOV) = Some(s);
}

/// Čaká `co` na podpis a ešte sa nemá skúšať znova?
pub(super) fn caka(co: &str) -> bool {
    caka_z(&crate::posledna_sanca::zamkni(&CAKA), co, Instant::now())
}

fn caka_z(caka: &[(String, String, Instant)], co: &str, teraz: Instant) -> bool {
    caka.iter().any(|(c, _, kedy)| c == co && teraz.saturating_duration_since(*kedy) < ZNOVA_PO_PODPISE)
}

/// `co` čaká na podpis z dôvodu `dovod`. Vráti `true`, keď to treba povedať (prvý raz alebo iný dôvod).
pub(super) fn cakaj(co: &str, dovod: &str) -> bool {
    cakaj_z(&mut crate::posledna_sanca::zamkni(&CAKA), co, dovod, Instant::now())
}

fn cakaj_z(caka: &mut Vec<(String, String, Instant)>, co: &str, dovod: &str, teraz: Instant) -> bool {
    if let Some(z) = caka.iter_mut().find(|z| z.0 == co) {
        z.2 = teraz;
        return std::mem::replace(&mut z.1, dovod.to_string()) != dovod;
    }
    if caka.len() >= 8 {
        caka.remove(0);
    }
    caka.push((co.to_string(), dovod.to_string(), teraz));
    true
}

/// Popis a podpis, vek a až potom súbory balíka. `bezi_cas` = čas zostavenia bežiaceho KLÍČA. Druhá hodnota: podpis je
/// platný.
fn stiahni_overeny(
    z: &mut balik::Ziadost<'_>,
    stav: &Stav,
    bezi_cas: u64,
    priebeh: &mut dyn FnMut(u64, u64),
) -> Result<(balik::Stiahnuty, Option<String>), Chyba> {
    let najvyssi = stav.najvyssi(z.druh, z.arch);
    balik::stiahni(z, &mut |b| podpis_balika::over_vek(b, bezi_cas, najvyssi), priebeh).map_err(Chyba::from)
}

impl From<balik::Chyba> for Chyba {
    fn from(e: balik::Chyba) -> Chyba {
        match e {
            balik::Chyba::Ina(e) => Chyba::Ina(e),
            e => Chyba::Podpis(e.to_string()),
        }
    }
}

/// Stiahne verziu `v` KLÍČA od zberača, overí podpis a uloží ju na kartu ako skúšanú. `Ok(false)` – verzia predtým zlyhala.
pub(super) fn stiahni_a_uloz(v: &str) -> Result<bool, Chyba> {
    let stav = stav()?;
    let mut podpisany = None;
    let r = stiahni_a_uloz_z(v, &mut || {
        let mut posledne = 0;
        let (st, bez_podpisu) = stiahni_overeny(
            &mut balik::Ziadost {
                ziadaj: &mut |s| crate::zber::poziadaj(s),
                zaklad: &crate::zber::identita_spravy(),
                druh: "klic",
                arch: arch(),
                nova: v,
                kluce: sklenik_korene::kanal::VEREJNY_KLUC,
                povinny: stav.povinny,
            },
            &stav,
            cas(),
            &mut |h, s| {
                let p = (h * 100).checked_div(s).unwrap_or(100);
                if p >= posledne + 25 {
                    posledne = p - p % 25;
                    hlas(&format!("aktualizácia (R264): {v} – stiahnuté {p} % ({} kB)", h / 1024));
                }
            },
        )?;
        match bez_podpisu {
            None => podpisany = Some(st.balik.clone()),
            Some(e) => hlas(&format!("aktualizácia (H505): {v} – {e}; podpis zatiaľ nie je povinný")),
        }
        Ok(st)
    });
    if let (Ok(true), Some(b)) = (&r, podpisany) {
        prijmi(&b);
    }
    r
}

/// Popis zavádzacích súborov `druh` verzie `v` (tej, ktorá beží) s posúdeným podpisom. `Ok(None)` – zberač balík tejto
/// verzie nemá alebo čaká na podpis: ticho, skúsi sa neskôr.
pub fn popis_zavadzania(druh: &str, v: &str) -> Result<Option<Balik>, String> {
    let stav = stav()?;
    let r = balik::stiahni_popis(&mut balik::Ziadost {
        ziadaj: &mut |s| crate::zber::poziadaj(s),
        zaklad: &crate::zber::identita_spravy(),
        druh,
        arch: arch(),
        nova: v,
        kluce: sklenik_korene::kanal::VEREJNY_KLUC,
        povinny: stav.povinny,
    });
    // balík má čas zostavenia tej istej verzie ako bežiaci KLÍČ – nesmie byť len starší ako už prijatý
    let r = r.and_then(|(p, _)| {
        podpis_balika::over_vek(&p.balik, 0, stav.najvyssi(druh, arch()))
            .map_err(balik::Chyba::Odmietnuty)
            .map(|()| p)
    });
    match r {
        Ok(p) => {
            if p.bez_podpisu.is_none() {
                prijmi(&p.balik);
            }
            Ok(Some(p.balik))
        }
        Err(balik::Chyba::Ina(e)) if e.contains("balík už nie je") || e.contains("ponúkaná je už") => {
            Ok(None)
        }
        Err(balik::Chyba::Ina(e)) => Err(format!("popis balíka {druh}: {e}")),
        Err(e) => {
            let e = e.to_string();
            if cakaj(&format!("{druh} {v}"), &e) {
                hlas(&format!("aktualizácia (H505): {druh} {v} čaká na podpis – {e}; ostáva terajšie"));
            }
            Ok(None)
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_kryptografia::dvojpodpis::{SKUSOBNE_KLUCE, SKUSOBNE_SEMENO, TajneKluce};
    use sklenik_korene::zber::Sprava;
    use std::cell::{Cell, RefCell};

    /// Zberač v pamäti: balík, voliteľný podpis a počet poslaných kusov súborov.
    struct Zberac {
        popis: String,
        init: Vec<u8>,
        podpis: Option<Vec<u8>>,
        kusov: Cell<u32>,
        vypadok: Cell<bool>,
    }

    impl Zberac {
        fn novy(verzia: &str, cas: u64, podpisany: bool) -> Zberac {
            let init = format!("KLIC {verzia}").into_bytes();
            let b = Balik {
                druh: "klic".into(),
                arch: arch().into(),
                verzia: verzia.into(),
                cas,
                subory: vec![balik::Subor {
                    cesta: "init".into(),
                    velkost: init.len() as u64,
                    odtlacok: balik::odtlacok(&init),
                }],
            };
            let popis = b.do_textu();
            let t = TajneKluce::z_nahody(&SKUSOBNE_SEMENO);
            let podpis = podpisany
                .then(|| t.podpis(podpis_balika::KONTEXT, popis.as_bytes(), &[0; 16]).unwrap().into_bytes());
            Zberac { popis, init, podpis, kusov: Cell::new(0), vypadok: Cell::new(false) }
        }

        fn odpovedz(&self, s: &Sprava) -> Result<Vec<u8>, String> {
            match (s.pole("ziadost"), s.pole("subor")) {
                (Some("popis"), _) => Ok(self.popis.clone().into_bytes()),
                // zberač spred H505 aj bez podpisu odpovie rovnako
                (_, Some(podpis_balika::SUBOR)) => {
                    self.podpis.clone().ok_or_else(|| "súbor popis.podpis nie je v balíku".into())
                }
                _ if self.vypadok.get() => Err("spojenie: (os error 104)".into()),
                _ => {
                    self.kusov.set(self.kusov.get() + 1);
                    Ok(self.init.clone())
                }
            }
        }
    }

    /// Celá cesta krabičky nad dočasnou kartou `koren` (bez globálneho stavu): overenie, zápis, stav podpisov.
    fn aktualizuj(koren: &Path, z: &Zberac, v: &str, bezi_cas: u64) -> Result<bool, Chyba> {
        let stav = Stav::citaj(koren);
        let podpisany = RefCell::new(None);
        let r = stiahni_a_uloz_na(
            v,
            &mut || {
                let mut ziadost = balik::Ziadost {
                    ziadaj: &mut |s| z.odpovedz(&s),
                    zaklad: &Sprava::nova(),
                    druh: "klic",
                    arch: arch(),
                    nova: v,
                    kluce: &SKUSOBNE_KLUCE,
                    povinny: stav.povinny,
                };
                let (st, bez) = stiahni_overeny(&mut ziadost, &stav, bezi_cas, &mut |_, _| {})?;
                *podpisany.borrow_mut() = bez.is_none().then(|| st.balik.clone());
                Ok(st)
            },
            &mut || Ok(koren.to_path_buf()),
            &mut || {},
        );
        if let (Ok(true), Some(b)) = (&r, podpisany.take()) {
            let mut s = stav;
            s.prijmi(&b);
            s.zapis(koren).unwrap();
        }
        r
    }

    fn skusana(koren: &Path) -> Option<String> {
        citaj_stav(koren).and_then(|s| s.skusana)
    }

    /// Nová karta pri starom serveri sa aktualizuje ako doteraz; prvý platný podpis ho zapne; potom sa nepodpísaný, zle
    /// podpísaný, starší ani zmenený balík nedostane na kartu a nič z neho sa nestiahne. Verzia, ktorá čakala na podpis,
    /// sa po podpise nainštaluje – medzi zlyhanými nie je.
    #[test]
    fn h505_krabicka_od_starej_cesty_po_povinny_podpis() {
        let koren = std::env::temp_dir().join(format!("orchidea-h505-karta-{}", std::process::id()));
        let _ = fs::remove_dir_all(&koren);
        fs::create_dir_all(&koren).unwrap();
        // server bez podpisov, krabička s novou kartou
        assert_eq!(aktualizuj(&koren, &Zberac::novy("aaa1111", 2000, false), "aaa1111", 1000), Ok(true));
        assert_eq!(skusana(&koren).as_deref(), Some("aaa1111"));
        assert!(!Stav::citaj(&koren).povinny);
        // prvý podpísaný balík
        assert_eq!(aktualizuj(&koren, &Zberac::novy("bbb2222", 3000, true), "bbb2222", 2000), Ok(true));
        let s = Stav::citaj(&koren);
        assert_eq!((s.povinny, s.najvyssi("klic", arch())), (true, 3000));
        let odmietni = |z: &Zberac, v: &str, bezi: u64, cast: &str| {
            let r = aktualizuj(&koren, z, v, bezi);
            assert!(matches!(&r, Err(Chyba::Podpis(e)) if e.contains(cast)), "{cast}: {r:?}");
            assert_eq!(z.kusov.get(), 0, "{cast}: nič sa nesťahuje");
            assert_eq!(skusana(&koren).as_deref(), Some("bbb2222"), "{cast}: karta bez zmeny");
            assert!(!koren.join(v).exists() && citaj_stav(&koren).unwrap().zlyhane.is_empty(), "{cast}");
        };
        let mut c = Zberac::novy("ccc3333", 4000, false);
        odmietni(&c, "ccc3333", 3000, "nemá podpis");
        c.podpis = Zberac::novy("ddd4444", 4000, true).podpis;
        odmietni(&c, "ccc3333", 3000, "neplatí");
        // starší podpísaný balík: aj keď po návrate beží ešte starší program z karty
        odmietni(&Zberac::novy("eee5555", 2500, true), "eee5555", 500, "staršia ako už prijatá");
        odmietni(&Zberac::novy("eee5555", 3500, true), "eee5555", 3500, "nie je novšia");
        // zmenený súbor a výpadok v polovici: karta bez zmeny, nie je to otázka podpisu
        let mut z = Zberac::novy("fff6666", 5000, true);
        z.init[0] ^= 1;
        assert!(
            matches!(aktualizuj(&koren, &z, "fff6666", 3000), Err(Chyba::Ina(e)) if e.contains("BLAKE3"))
        );
        let z = Zberac::novy("fff6666", 5000, true);
        z.vypadok.set(true);
        assert!(matches!(aktualizuj(&koren, &z, "fff6666", 3000), Err(Chyba::Ina(_))));
        assert_eq!(skusana(&koren).as_deref(), Some("bbb2222"));
        // bbb2222 sa medzitým potvrdila; vlastník podpísal verziu, ktorá čakala
        let potvrdena = super::super::Stav { dobra: Some("bbb2222".into()), ..Default::default() };
        zapis_stav(&koren, &potvrdena).unwrap();
        assert_eq!(aktualizuj(&koren, &Zberac::novy("ccc3333", 4000, true), "ccc3333", 3000), Ok(true));
        let pamat = koren.join("pamat");
        for pokus in 1..=NAJVIAC_POKUSOV {
            assert_eq!(starter_v_priecinku(&koren, &pamat), Some(format!("skuska ccc3333 {pokus}")));
        }
        // núdzový návrat: podpis ani čas ho nezastavia – potvrdená verzia, bez nej KLÍČ z karty
        assert_eq!(starter_v_priecinku(&koren, &pamat).as_deref(), Some("dobra bbb2222"));
        fs::remove_dir_all(koren.join("bbb2222")).unwrap();
        assert_eq!(starter_v_priecinku(&koren, &pamat), None, "KLÍČ z karty");
        assert!(Stav::citaj(&koren).povinny);
        let _ = fs::remove_dir_all(&koren);
    }

    /// Čakanie na podpis: povie sa raz (znova len pri inom dôvode) a skúša sa po 30 min.
    #[test]
    fn h505_cakanie_raz_a_s_odstupom() {
        let (mut c, t) = (Vec::new(), Instant::now());
        let min = |m: u64| t + Duration::from_secs(m * 60);
        assert!(!caka_z(&c, "abc1234", t));
        assert!(cakaj_z(&mut c, "abc1234", "bez podpisu", t));
        assert!(caka_z(&c, "abc1234", min(29)) && !caka_z(&c, "def5678", t));
        assert!(!caka_z(&c, "abc1234", min(30)));
        assert!(!cakaj_z(&mut c, "abc1234", "bez podpisu", min(30)), "ten istý dôvod potichu");
        assert!(caka_z(&c, "abc1234", min(59)));
        assert!(cakaj_z(&mut c, "abc1234", "podpis neplatí", min(60)));
    }
}

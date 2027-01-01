// SPDX-License-Identifier: Apache-2.0
//! **Aktualizácie v okne:** spojenie motora `aplikacia/aktualizacia` s programom – verzia zo zostavenia, čo urobiť hneď po
//! spustení, kedy je ticho, potvrdenie, že program naozaj beží, a zavretie pred inštaláciou. Postup je
//! v `docs/windows-aktualizacie.md`.

use crate::system::{self, Zamok};
use crate::{OKNO, Program};
use orchidea_aktualizacia::motor::{
    Casy, Motor, Naco, Nastavenie, Odpoved, Zaciatok, instaluje_sa, potvrd, zaciatok,
};
use orchidea_aktualizacia::siet::Github;
use orchidea_aktualizacia::sklad::Sklad;
use orchidea_aktualizacia::strazca::{self, Ako, Miesta};
use orchidea_aktualizacia::{KLUCE, PARAMETER, SKUSKA, Verzia, ma_zlyhat, priecinok};
use orchidea_media::json::Json;
use orchidea_stahovac::hostitel::Hostitel;
use orchidea_stahovac::riadenie::Prostredie;
use orchidea_stahovac::{nastavenia, system::priecinok_aplikacie};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// Koľko príkazov stránky znamená, že sa načítala a pýta sa motora (rovnako ako samotest).
const STRANKA_ZIJE: u32 = 2;
/// Dlhšie skúška bez okna nečaká; strážca má vlastný, dlhší limit.
const NA_SKUSKU: Duration = Duration::from_secs(120);

const fn cislo(t: Option<&str>) -> u64 {
    let Some(t) = t else { return 0 };
    let (b, mut i, mut n) = (t.as_bytes(), 0, 0u64);
    while i < b.len() {
        assert!(b[i].is_ascii_digit(), "ORCHIDEA_CAS má byť číslo");
        n = n * 10 + (b[i] - b'0') as u64;
        i += 1;
    }
    n
}

/// Táto verzia; čas a commit dáva zostavenie v CI. Bez nich sa program neaktualizuje.
pub const VERZIA: Verzia = Verzia {
    cas: cislo(option_env!("ORCHIDEA_CAS")),
    commit: match option_env!("ORCHIDEA_COMMIT") {
        Some(c) => c,
        None => "",
    },
};

/// Ako program beží.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rezim {
    Bezny,
    /// skúša sa nová verzia: okno sa neukáže a nastavenia používateľa sa neotvoria
    Skuska,
}

const KROK: Duration = Duration::from_millis(250);
/// Predošlý program sa po zavretí okna ešte ukladá a pripravuje aktualizáciu.
const KROKOV: u32 = 180;

#[derive(Debug, PartialEq, Eq)]
enum Pockane {
    Nas,
    /// okno sa ukázalo, alebo program po inštalácii otvorí strážca
    Vybavene,
    Nedockane,
}

/// Program beží, ale okno nemá: počká, čím sa to vyrieši, aby dvojklik neostal bez odpovede.
fn pockaj(skus: impl Fn() -> Zamok, instaluje_sa: impl Fn() -> bool, spi: impl Fn()) -> Pockane {
    for _ in 0..KROKOV {
        match skus() {
            Zamok::Nas => return Pockane::Nas,
            Zamok::Okno => return Pockane::Vybavene,
            Zamok::BezOkna if instaluje_sa() => return Pockane::Vybavene,
            Zamok::BezOkna => spi(),
        }
    }
    Pockane::Nedockane
}

/// Prvé, čo program urobí. `None` = vybavené, skonči.
pub fn po_spusteni(arg: &[String]) -> Option<Rezim> {
    if ma_zlyhat(VERZIA.cas) {
        std::process::exit(1);
    }
    let arg: Vec<&str> = arg.iter().map(String::as_str).collect();
    let (koren, exe) = (priecinok(), std::env::current_exe().ok());
    match arg[..] {
        [PARAMETER, SKUSKA] => return Some(Rezim::Skuska),
        [PARAMETER, co] => {
            let Some(ako) = Ako::zo_slova(co) else {
                // okno, ktoré otvoril strážca
                return system::smie_bezat(crate::NAZOV).then_some(Rezim::Bezny);
            };
            if let (Some(k), Some(e), Some(n)) = (koren, exe, priecinok_aplikacie()) {
                let program = e.parent().unwrap_or(Path::new("")).to_path_buf();
                strazca::hlavny(
                    ako,
                    Miesta { sklad: Sklad::novy(k), program, nastavenia: n },
                    VERZIA.cas,
                    KLUCE,
                );
            }
            return None;
        }
        _ => {}
    }
    if !system::smie_bezat(crate::NAZOV) {
        let sa_instaluje = || koren.as_deref().is_some_and(instaluje_sa);
        match pockaj(|| system::skus_znova(crate::NAZOV), sa_instaluje, || thread::sleep(KROK)) {
            Pockane::Nas => {}
            Pockane::Vybavene => return None,
            Pockane::Nedockane => {
                system::sprava("ORCHIDEA sa ešte zatvára. Skús ju otvoriť o chvíľu.");
                return None;
            }
        }
    }
    // samotest sa aktualizácií netýka
    if let (true, Some(k), Some(e)) = (arg.is_empty(), koren, exe)
        && zaciatok(&k, &e, VERZIA.cas) == Zaciatok::Skonci
    {
        return None;
    }
    Some(Rezim::Bezny)
}

/// Prostredie skúšky bez okna: prázdny profil vedľa aktualizácie, bez účtu a bez siete.
pub fn skusobne(p: &mut Prostredie) -> Result<(), String> {
    let d = Sklad::novy(priecinok().ok_or("chýba LOCALAPPDATA")?).skuska();
    let _ = std::fs::remove_dir_all(&d);
    // predvolený priečinok sťahovania je skutočný, skúška doň nesmie nič zapísať
    let text = format!("priecinok={0}\nna_stiahnutie={0}\n", d.join("videa").display());
    std::fs::create_dir_all(&d)
        .and_then(|()| std::fs::write(d.join(nastavenia::SUBOR), text))
        .map_err(|e| e.to_string())?;
    p.priecinok = d;
    p.ucet = None;
    p.testovaci = false;
    p.verejne = Box::new(|_| Err("v skúške nie".into()));
    Ok(())
}

/// Pustí aktualizácie bežného okna a potvrdí, keď stránka naozaj beží.
pub fn spusti(app: &AppHandle, hostitel: &Hostitel, udalost: impl Fn(String) + Send + Sync + 'static) {
    let (Some(koren), Ok(exe)) = (priecinok(), std::env::current_exe()) else { return };
    let (a, h) = (app.clone(), hostitel.clone());
    // pri sťahovaní sa pýta mnohokrát za sekundu, odpoveď platí chvíľu
    let naposledy: Mutex<Option<(Instant, Naco, bool)>> = Mutex::new(None);
    let ticho = move |naco: Naco| {
        let mut n = naposledy.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match *n {
            Some((kedy, n, ano)) if n == naco && kedy.elapsed() < Duration::from_secs(1) => ano,
            _ => {
                let hra = a.state::<Program>().prehravac.get().is_some_and(|p| p.hra());
                let ano = !hra && !h.stahuje(naco == Naco::Zavriet);
                *n = Some((Instant::now(), naco, ano));
                ano
            }
        }
    };
    let m = Motor::spusti(Nastavenie {
        koren,
        exe,
        verzia: VERZIA,
        kluce: KLUCE,
        zdroj: Box::new(Github),
        ticho: Box::new(ticho),
        udalost: Box::new(udalost),
        casy: if cfg!(feature = "skusobne-aktualizacie") {
            Casy { po_spusteni: Duration::from_secs(1), ..Casy::default() }
        } else {
            Casy::default()
        },
    });
    let _ = app.state::<Program>().aktualizacia.set(m.clone());
    let a = app.clone();
    thread::spawn(move || {
        cakaj_na_stranku(&a, Duration::from_secs(600)).then(|| m.zijem());
        #[cfg(feature = "skusobne-aktualizacie")]
        hned(&a);
    });
}

/// Skúšobná zostava: namiesto človeka klikne na „Nainštalovať teraz“.
#[cfg(feature = "skusobne-aktualizacie")]
fn hned(app: &AppHandle) {
    let cas = std::env::var("ORCHIDEA_SKUSKA_HNED").ok().and_then(|t| t.parse().ok());
    while cas == Some(VERZIA.cas) {
        thread::sleep(Duration::from_millis(500));
        let j = Json::Objekt(vec![("urob".into(), "nainstaluj".into())]);
        if app.state::<Program>().aktualizacia.get().is_some_and(|m| prikaz(app, m, &j).is_ok()) {
            return;
        }
    }
}

fn cakaj_na_stranku(app: &AppHandle, najviac: Duration) -> bool {
    let od = Instant::now();
    while od.elapsed() < najviac {
        if app.state::<Program>().prikazov.load(Ordering::Relaxed) >= STRANKA_ZIJE {
            return true;
        }
        thread::sleep(Duration::from_millis(250));
    }
    false
}

/// Skúška bez okna: stránka sa načítala a pýta sa – povie to strážcovi a skončí.
pub fn vyskusaj(app: AppHandle) {
    thread::spawn(move || {
        let ok = cakaj_na_stranku(&app, NA_SKUSKU);
        if let (true, Some(k)) = (ok, priecinok()) {
            potvrd(&Sklad::novy(k), VERZIA.cas);
        }
        app.exit(i32::from(!ok));
    });
}

/// Príkaz stránky. Keď strážca čaká, program sa zavrie rovnako, ako keby ho zavrel človek.
pub fn prikaz(app: &AppHandle, m: &Motor, j: &Json) -> Result<Json, String> {
    match m.prikaz(j)? {
        Odpoved::Stav(s) => Ok(s),
        Odpoved::Zavri => {
            match app.get_webview_window(OKNO) {
                Some(o) => o.close().map_err(|e| e.to_string())?,
                None => app.exit(0),
            }
            Ok(Json::Null)
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn dvojklik_pocas_zatvarania() {
        use std::cell::Cell;
        let n = Cell::new(0);
        let po = |kolko: u32, potom: Zamok| {
            n.set(0);
            let skus = || if n.get() < kolko { Zamok::BezOkna } else { potom };
            pockaj(skus, || false, || n.set(n.get() + 1))
        };
        assert_eq!(po(0, Zamok::Okno), Pockane::Vybavene);
        assert_eq!(po(5, Zamok::Nas), Pockane::Nas);
        assert_eq!(po(u32::MAX, Zamok::Nas), Pockane::Nedockane);
        // strážca sa rozbehol až po chvíli
        n.set(0);
        let v = pockaj(|| Zamok::BezOkna, || n.get() == 3, || n.set(n.get() + 1));
        assert_eq!((v, n.get()), (Pockane::Vybavene, 3));
    }

    #[test]
    fn cas_zo_zostavenia() {
        assert_eq!((cislo(None), cislo(Some("")), cislo(Some("1798800000"))), (0, 0, 1_798_800_000));
    }
}

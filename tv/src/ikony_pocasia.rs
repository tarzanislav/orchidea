//! **H383:** ikony počasia na obrazovke TV – zo súboru `grafika/pocasie/NN-meno.png`, ak bol pri zostavení
//! (`build.rs`), inak nakreslené kódom (`vzhlad::ikony_pocasia::kresli`). Súbor sa dekóduje a zmenší **raz** pre
//! každý rozmer v bodoch obrazovky (Lanczos v lineárnom svetle – `dlazdica::stvorec`) a drží sa v pamäti; kreslenie
//! snímku už len skladá hotový štvorec (chladný systém). V téme s vysokým kontrastom vždy kód (farby témy).

use orchidea_vzhlad::ikony_pocasia::{self as ik, IkonaPocasia};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::prvky_tv::StavPocasia;
use orchidea_vzhlad::tema::Tema;
use std::sync::{Arc, Mutex};

mod zabudovane {
    include!(concat!(env!("OUT_DIR"), "/ikony_pocasia_png.rs"));
}

/// Najviac zmenšených štvorcov v pamäti (29 ikon × niekoľko rozmerov Domova, nastavení a ukážok).
const NAJVIAC_V_PAMATI: usize = 96;

type Stvorec = Arc<Vec<u32>>;
/// Kľúč pamäte: (poradie ikony, strana v bodoch obrazu).
type KlucStvorca = (usize, usize);

/// Zmenšené štvorce: (ikona, strana v bodoch obrazu) → body 0xTTRRGGBB (TT = priehľadnosť).
static PAMAT: Mutex<Vec<(KlucStvorca, Option<Stvorec>)>> = Mutex::new(Vec::new());

/// Je pre ikonu `i` zabudovaný súbor PNG?
pub fn ma_subor(i: IkonaPocasia) -> bool {
    zabudovane::PNG[i.index()].is_some()
}

/// Meno zabudovaného súboru ikony `i` (bez prípony), ak je.
pub fn meno_suboru(i: IkonaPocasia) -> Option<&'static str> {
    zabudovane::MENA[i.index()]
}

/// Štvorec ikony `i` so stranou `px` bodov obrazu – zo súboru (raz dekódovaný a zmenšený), `None` = súbor nie je
/// alebo sa nedá prečítať (vtedy kreslí kód).
fn stvorec(i: IkonaPocasia, px: usize) -> Option<Stvorec> {
    let data = zabudovane::PNG[i.index()]?;
    let kluc = (i.index(), px);
    let mut p = PAMAT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, s)) = p.iter().find(|(k, _)| *k == kluc) {
        return s.clone();
    }
    let s = crate::dlazdica::nacitaj(data).and_then(|o| crate::dlazdica::stvorec(&o, px)).map(Arc::new);
    if p.len() >= NAJVIAC_V_PAMATI {
        p.remove(0);
    }
    p.push((kluc, s.clone()));
    s
}

/// Ikona pre kód WMO (ak je) alebo hrubý stav; `den` = časť dňa (bez údaja deň).
pub fn ikona(kod: Option<u8>, stav: StavPocasia, den: Option<bool>) -> IkonaPocasia {
    let den = den.unwrap_or(true);
    kod.map_or_else(|| IkonaPocasia::zo_stavu(stav, den), |k| IkonaPocasia::z_wmo(k, den))
}

/// Nakreslí ikonu `i` veľkosti `s` bodov (ľavý horný roh x, y) v téme `t`.
pub fn kresli(k: &mut Kreslic, t: &Tema, i: IkonaPocasia, x: f32, y: f32, s: f32) {
    if !t.vysoky_kontrast {
        let px = (s * k.mierka).round().max(1.0) as usize;
        if let Some(st) = stvorec(i, px) {
            k.obraz_s_priehladnostou(&st, px, px, x, y, s, s, 0.0);
            return;
        }
    }
    ik::kresli(k, i, x, y, s, &ik::farby_ikon(t));
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Zabudované súbory majú presne mená zo zoznamu (iné meno = ikona by sa ukázala pri inom počasí).
    #[test]
    fn h383_mena_zabudovanych_suborov() {
        for i in IkonaPocasia::VSETKY {
            if let Some(m) = meno_suboru(i) {
                assert_eq!(m, i.subor(), "grafika/pocasie: súbor č. {} má zlé meno", i.index() + 1);
                assert!(stvorec(i, 64).is_some(), "{m}.png sa nedá prečítať");
            }
        }
    }

    /// Kód má prednosť pred hrubým stavom; noc len pri `Some(false)`.
    #[test]
    fn h383_ikona_z_kodu_alebo_stavu() {
        assert_eq!(ikona(Some(80), StavPocasia::Dazd, Some(false)), IkonaPocasia::PrehankyNoc);
        assert_eq!(ikona(Some(80), StavPocasia::Dazd, None), IkonaPocasia::PrehankyDen);
        assert_eq!(ikona(None, StavPocasia::Jasno, Some(false)), IkonaPocasia::JasnoNoc);
        assert_eq!(ikona(None, StavPocasia::Burka, None), IkonaPocasia::Burka);
    }
}

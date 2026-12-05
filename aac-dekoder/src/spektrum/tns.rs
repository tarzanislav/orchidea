//! **Tvarovanie šumu v čase** (TNS, temporal noise shaping) – filter dekodéra.
//!
//! # Princíp (Herre a Johnston, AES 101, 1996; Herre, AES 17, 1999; T403 §5.5.1)
//! Kodér nájde po frekvencii (cez spektrálne koeficienty jedného okna) predikčný filter LPC metódou
//! autokorelácie a Levinsonovou–Durbinovou rekurziou a spektrum ním **prefiltruje (FIR)**; posiela rezíduum
//! a koeficienty PARCOR (odrazu) – 4 bity pri dlhom okne, 3 bity pri krátkom (T403). Dekodér pred bankou
//! syntézy použije **inverzný filter (all-pole, IIR)** na tom istom úseku a v tom istom smere (nahor alebo
//! nadol po frekvencii); v okne môže byť viac filtrov na oddelených úsekoch.
//!
//! # Dekodér
//! 1. **Index koeficientu** z bitov toku ([`index_koeficientu`]): pole má `r − c` bitov, kde `r` = 3 alebo
//!    4 (`coef_res`) a `c` = `coef_compress` (0/1); hodnota je v dvojkovom doplnku (znamienko z najvyššieho
//!    bitu) – **\[H\]**.
//! 2. **Koeficient PARCOR** ([`parcor`]): kvantovanie cez arkussínus (bežné pri koeficientoch odrazu
//!    v LPC reči) s krokom podľa rozlíšenia `r` (aj pri `coef_compress = 1`):
//!    **`k = sin(π·i / (2^r − 1))` pre `i ≥ 0` a `k = sin(π·i / (2^r + 1))` pre `i < 0`** – teda
//!    `sin(i / q)` s `q = (2^(r−1) ∓ ½)/(π/2)`. Indexy sú `−2^(r−1) … 2^(r−1) − 1`; najvyšší uhol
//!    `(2^(r−1) − 1)·π/(2^r − 1)` aj najnižší `−2^(r−1)·π/(2^r + 1)` ostanú vnútri `(−π/2, π/2)`, takže
//!    **|k| < 1 vždy** a filter je stabilný – **\[H\]** (presný tvar vzorca overiť podľa N2203).
//! 3. **PARCOR → LPC** ([`parcor_na_lpc`]) – Levinsonov krok „step-up“ pre `A(z) = 1 + Σ a_i z⁻ⁱ`:
//!    `a_m⁽ᵐ⁾ = k_m`, `a_i⁽ᵐ⁾ = a_i⁽ᵐ⁻¹⁾ + k_m·a_{m−i}⁽ᵐ⁻¹⁾`. Je to ten istý filter ako mriežkový (lattice)
//!    filter kodéra T403 `f_m[n] = f_{m−1}[n] + k_m·b_{m−1}[n−1]`, `b_m[n] = b_{m−1}[n−1] + k_m·f_{m−1}[n]`
//!    (overuje skúška). Znamienková konvencia `k` – **\[H\]**.
//! 4. **Filter** ([`filtruj`]): `y[n] = x[n] − Σ_{i=1..rád} a_i·y[n − i]` (nahor; nadol zrkadlovo
//!    `y[n + i]`), na začiatku úseku nulový stav. Smer 0 = nahor, 1 = nadol – **\[H\]**.
//! 5. **Úseky** ([`tns()`]) v okne `w`: filtre idú **zhora**: prvý končí na `num_swb` (počet pásiem okna,
//!    nie `max_sfb`), `vrch = spodok predošlého`, `spodok = max(vrch − length, 0)`, úsek je
//!    `hranice[min(spodok, TNS_MAX_BANDS, max_sfb)] … hranice[min(vrch, TNS_MAX_BANDS, max_sfb)]` – **\[H\]**.
//!
//! **Medze** ([`LimityTns`]): rád najviac 12 (dlhé okno) a 7 (krátke) pre AAC-LC, najviac 3 filtre
//! v dlhom okne a 1 v krátkom – **\[H\]**; `TNS_MAX_BANDS` závisí od vzorkovacej frekvencie (tabuľka →
//! parameter). Väčší rád alebo počet filtrov je chyba toku (nie orezanie) – **\[H\]**.

use super::{ChybaSpektra, Rozlozenie, SkupinyOkien};
use crate::banka::DLZKA_RAMCA;
use orchidea_jadro::matematika;

/// Dĺžka poľa koeficientov jedného filtra (rád z 5-bitového poľa je najviac 31).
pub const MAX_RAD: usize = 32;
/// Najviac filtrov v jednom okne (2-bitové pole `n_filt` dlhého okna) \[H\].
pub const MAX_FILTROV: usize = 3;

/// Jeden filter TNS z `tns_data` (hodnoty tak, ako ich prečíta syntax).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FilterTns {
    /// `length` – počet pásiem úseku (od vrchu predošlého filtra nadol).
    pub dlzka: u8,
    /// `order` – rád filtra (0 = filter bez účinku).
    pub rad: u8,
    /// `direction` = 1 – filtruje sa nadol po frekvencii \[H\].
    pub nadol: bool,
    /// `coef_compress` – koeficienty majú o 1 bit menej.
    pub kompresia: bool,
    /// `coef[0 .. rad]` – surové bity (`r − coef_compress` bitov, dvojkový doplnok).
    pub koeficienty: [u8; MAX_RAD],
}

impl Default for FilterTns {
    fn default() -> FilterTns {
        FilterTns { dlzka: 0, rad: 0, nadol: false, kompresia: false, koeficienty: [0; MAX_RAD] }
    }
}

/// Údaje TNS jedného okna (dlhé okno: 1, EIGHT_SHORT: 8 – po oknách, nie po skupinách).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OknoTns {
    /// Rozlíšenie koeficientov `r` v bitoch: 3 (`coef_res` = 0) alebo 4 (`coef_res` = 1).
    pub rozlisenie: u8,
    /// `n_filt` – počet filtrov.
    pub pocet_filtrov: u8,
    /// Filtre zhora nadol (platí prvých `pocet_filtrov`).
    pub filtre: [FilterTns; MAX_FILTROV],
}

impl Default for OknoTns {
    fn default() -> OknoTns {
        OknoTns { rozlisenie: 4, pocet_filtrov: 0, filtre: [FilterTns::default(); MAX_FILTROV] }
    }
}

impl OknoTns {
    /// Rozlíšenie z bitu `coef_res`: 0 → 3 bity, 1 → 4 bity.
    pub fn rozlisenie_z_bitu(coef_res: u8) -> u8 {
        3 + (coef_res & 1)
    }
}

/// Medze TNS pre profil a dĺžku okna.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LimityTns {
    /// Najväčší rád filtra (TNS_MAX_ORDER) \[H\].
    pub max_rad: u8,
    /// Najviac filtrov v okne \[H\].
    pub max_filtrov: u8,
    /// TNS_MAX_BANDS – najvyššie pásmo, kam TNS siaha (tabuľka podľa vzorkovacej frekvencie).
    pub max_pasiem: u16,
}

impl LimityTns {
    /// TNS_MAX_ORDER dlhého okna AAC-LC \[H\] (N2957, US 7,099,830). Meranie H22 na tokoch ISO/IEC 14496-26: toky majú
    /// filtre rádu 12, strop 11 výstup pokazí, 12 a viac dáva rovnaký výstup – zmerané ≥ 12.
    pub const MAX_RAD_LC_DLHE: u8 = 12;
    /// TNS_MAX_ORDER krátkeho okna AAC-LC **\[F – zmerané H22\]**: toky ISO/IEC 14496-26 pri 64 kHz majú krátke filtre
    /// rádu 7 – strop 6 → K 10, strop 7 → K 23 (pole `order` má 3 bity, vyšší strop nemá význam).
    pub const MAX_RAD_LC_KRATKE: u8 = 7;

    /// AAC-LC, dlhé okno: rád ≤ 12, ≤ 3 filtre \[H\]; `max_pasiem` = TNS_MAX_BANDS z tabuľky.
    pub const fn lc_dlhe(max_pasiem: u16) -> LimityTns {
        LimityTns { max_rad: LimityTns::MAX_RAD_LC_DLHE, max_filtrov: 3, max_pasiem }
    }

    /// AAC-LC, krátke okno: rád ≤ 7, 1 filter \[H\]; `max_pasiem` = TNS_MAX_BANDS z tabuľky.
    pub const fn lc_kratke(max_pasiem: u16) -> LimityTns {
        LimityTns { max_rad: LimityTns::MAX_RAD_LC_KRATKE, max_filtrov: 1, max_pasiem }
    }

    /// AAC-LC podľa druhu okien ([`lc_dlhe`](LimityTns::lc_dlhe) alebo [`lc_kratke`](LimityTns::lc_kratke)).
    pub fn lc(skupiny: SkupinyOkien, max_pasiem: u16) -> LimityTns {
        if skupiny.su_kratke() { LimityTns::lc_kratke(max_pasiem) } else { LimityTns::lc_dlhe(max_pasiem) }
    }
}

/// Index koeficientu so znamienkom z `r − c` bitov toku (dvojkový doplnok) \[H\].
pub fn index_koeficientu(bity: u8, rozlisenie: u8, kompresia: bool) -> Result<i8, ChybaSpektra> {
    if rozlisenie != 3 && rozlisenie != 4 {
        return Err(ChybaSpektra::TnsRozlisenie(rozlisenie));
    }
    let sirka = rozlisenie - kompresia as u8;
    if bity >> sirka != 0 {
        return Err(ChybaSpektra::TnsKoeficient(bity));
    }
    let znamienko = 1u8 << (sirka - 1);
    Ok(if bity & znamienko != 0 { bity as i8 - (2 * znamienko) as i8 } else { bity as i8 })
}

/// Koeficient PARCOR z indexu: `sin(π·i/(2^r − 1))` pre `i ≥ 0`, `sin(π·i/(2^r + 1))` pre `i < 0` \[H\].
/// `rozlisenie` je 3 alebo 4 (iné hodnoty sa orežú do 1…7).
pub fn parcor(index: i8, rozlisenie: u8) -> f64 {
    let uroven = (1u32 << rozlisenie.clamp(1, 7)) as f64;
    let delitel = if index >= 0 { uroven - 1.0 } else { uroven + 1.0 };
    matematika::sin(core::f64::consts::PI * index as f64 / delitel)
}

/// PARCOR → priame koeficienty LPC (Levinson „step-up“): `k[0 .. p]` → `a[0 .. p]`, kde `a[i]` je
/// `a_{i+1}` filtra `A(z) = 1 + Σ a_i z⁻ⁱ`. Rád je `min(k.len(), a.len(), MAX_RAD)`.
pub fn parcor_na_lpc(k: &[f64], a: &mut [f64]) {
    let p = k.len().min(a.len()).min(MAX_RAD);
    let mut stare = [0.0f64; MAX_RAD];
    for (m, &km) in k[..p].iter().enumerate() {
        stare[..m].copy_from_slice(&a[..m]);
        for ((x, &s), &t) in a[..m].iter_mut().zip(&stare[..m]).zip(stare[..m].iter().rev()) {
            *x = s + km * t;
        }
        a[m] = km;
    }
}

/// Filter all-pole `1/A(z)` na úseku: `y[n] = x[n] − Σ a_i·y[n − i]` (nahor) alebo `… y[n + i]` (nadol);
/// `a[i]` je `a_{i+1}`, stav na začiatku úseku je nulový. Filtruje na mieste.
///
/// Sčíta sa od najstaršieho člena (`i = rád … 1`): posledný výstup vstúpi do súčtu až nakoniec, takže
/// spätná väzba čaká len na jedno násobenie a odčítanie (zmerané na x86-64: rád 12 na 1024 čiarach
/// 10,9 → 4,0 µs oproti opačnému poradiu).
pub fn filtruj(pasmo: &mut [f32], a: &[f32], nadol: bool) {
    if a.is_empty() {
        return;
    }
    if nadol {
        for n in (0..pasmo.len()).rev() {
            let (pred, za) = pasmo.split_at_mut(n + 1);
            let r = a.len().min(za.len());
            let mut y = pred[n];
            // dvojice (a_i, y[n + i]) od i = r po 1
            for (&ai, &yi) in a[..r].iter().rev().zip(za[..r].iter().rev()) {
                y -= ai * yi;
            }
            pred[n] = y;
        }
    } else {
        for n in 0..pasmo.len() {
            let (hotove, zvysok) = pasmo.split_at_mut(n);
            let r = a.len().min(n);
            let mut y = zvysok[0];
            // dvojice (a_i, y[n − i]) od i = r po 1
            for (&ai, &yi) in a[..r].iter().rev().zip(&hotove[n - r..]) {
                y -= ai * yi;
            }
            zvysok[0] = y;
        }
    }
}

/// Koeficienty LPC filtra (`a[0 .. rád]` v `f32`) z jeho surových koeficientov; vráti rád.
pub fn lpc_filtra(
    filter: &FilterTns,
    rozlisenie: u8,
    max_rad: u8,
    a: &mut [f32; MAX_RAD],
) -> Result<usize, ChybaSpektra> {
    let rad = filter.rad as usize;
    if filter.rad > max_rad || rad > MAX_RAD {
        return Err(ChybaSpektra::TnsRad { rad: filter.rad, max: max_rad.min(MAX_RAD as u8) });
    }
    let mut k = [0.0f64; MAX_RAD];
    for (kk, &c) in k[..rad].iter_mut().zip(&filter.koeficienty[..rad]) {
        *kk = parcor(index_koeficientu(c, rozlisenie, filter.kompresia)?, rozlisenie);
    }
    let mut lpc = [0.0f64; MAX_RAD];
    parcor_na_lpc(&k[..rad], &mut lpc[..rad]);
    for (x, &v) in a.iter_mut().zip(&lpc[..rad]) {
        *x = v as f32;
    }
    Ok(rad)
}

/// TNS jedného kanála: `okna` má 1 prvok (dlhé okno) alebo 8 (EIGHT_SHORT, po oknách). Úseky filtrov idú
/// nadol od `num_swb` ([`Rozlozenie::pocet_pasiem_okna`]) \[H\], hranice sa berú do `max_sfb`.
pub fn tns(
    spektrum: &mut [f32; DLZKA_RAMCA],
    rozlozenie: &Rozlozenie<'_>,
    limity: LimityTns,
    okna: &[OknoTns],
) -> Result<(), ChybaSpektra> {
    let skupiny = rozlozenie.skupiny();
    let pocet_okien = skupiny.pocet_okien();
    if okna.len() < pocet_okien {
        return Err(ChybaSpektra::KratkePole { ocakavane: pocet_okien, skutocne: okna.len() });
    }
    let hranice = rozlozenie.hranice();
    let horna = (limity.max_pasiem as usize).min(rozlozenie.pocet_pasiem());
    let dlzka_okna = skupiny.dlzka_okna();
    let max_filtrov = (limity.max_filtrov as usize).min(MAX_FILTROV);
    for (w, okno) in okna[..pocet_okien].iter().enumerate() {
        let pocet = okno.pocet_filtrov as usize;
        if pocet > max_filtrov {
            return Err(ChybaSpektra::TnsFiltrov(okno.pocet_filtrov));
        }
        let zaklad = w * dlzka_okna;
        let mut spodok = rozlozenie.pocet_pasiem_okna();
        for filter in &okno.filtre[..pocet] {
            let vrch = spodok;
            spodok = vrch.saturating_sub(filter.dlzka as usize);
            let mut a = [0.0f32; MAX_RAD];
            let rad = lpc_filtra(filter, okno.rozlisenie, limity.max_rad, &mut a)?;
            let od = hranice[spodok.min(horna)] as usize;
            let po = hranice[vrch.min(horna)] as usize;
            if rad > 0 && po > od {
                filtruj(&mut spektrum[zaklad + od..zaklad + po], &a[..rad], filter.nadol);
            }
        }
    }
    Ok(())
}

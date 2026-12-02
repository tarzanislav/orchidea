//! Okná banky filtrov: sínusové a Kaiserovo–Besselovo odvodené (KBD) a ich skladanie do sekvencií okien.
//!
//! - **Sínusové okno** dĺžky N: `w[n] = sin(π/N · (n + ½))`. Podmienku Princena–Bradleyho
//!   `w²[n] + w²[n + N/2] = 1` spĺňa presne (`sin² + cos²`).
//! - **Okno KBD** (US 5,357,594, Fielder): Kaiserovo jadro dĺžky `N/2 + 1`
//!   `k[j] = I0(π·α·√(1 − ((j − N/4)/(N/4))²))` sa kumulatívne sčíta a odmocní:
//!   `W[n] = √(Σ_{j ≤ n} k[j] / Σ_{j ≤ N/2} k[j])` pre `n < N/2`, druhá polovica je zrkadlová. Jadro je súmerné,
//!   preto `W²[n] + W²[N/2 − 1 − n] = 1` (Princen–Bradley) platí z konštrukcie. Rovnaký generátor (Python) je
//!   v `media/nastroje/ac3_tabulky.py` a s α = 5, N = 512 presne sedí s tabuľkou 7.33 normy ATSC A/52 (fakt).
//!   `I0` je modifikovaná Besselova funkcia prvého druhu rádu 0, `I0(x) = Σ_k ((x/2)^k / k!)²`.
//! - **α = 4 pre dlhé okno (2048) a α = 6 pre krátke (256)** – hodnoty z prieskumu A6 (#23 7343598934) (hypotéza):
//!   overí ich N2203 alebo konformančné toky ISO/IEC 14496-26.
//!
//! Okná sa ukladajú len ako stúpajúce polovice; klesajúca polovica tvaru `t` je zrkadlová stúpajúca polovica
//! toho istého tvaru. Všetko sa počíta v `f64` deterministickou matematikou jadra a zaokrúhli raz na `f32`.

use super::{DLZKA_RAMCA, KRATKE_OKNO, POCET_KRATKYCH, POSUN_KRATKYCH, SekvenciaOkien, TvarOkna};
use orchidea_jadro::matematika;

/// α okna KBD pre dlhé okno (N = 2048) (hypotéza – overí N2203).
pub const ALFA_DLHE: f64 = 4.0;
/// α okna KBD pre krátke okno (N = 256) (hypotéza – overí N2203).
pub const ALFA_KRATKE: f64 = 6.0;

/// Modifikovaná Besselova funkcia prvého druhu rádu 0 – mocninový rad `Σ_k ((x/2)^k / k!)²`, kým člen
/// neklesne pod 10⁻²⁰ súčtu.
pub fn bessel_i0(x: f64) -> f64 {
    let polovica = x / 2.0;
    let mut sucet = 1.0;
    let mut clen = 1.0;
    let mut k = 1.0;
    loop {
        let podiel = polovica / k;
        clen *= podiel * podiel;
        sucet += clen;
        if clen <= 1e-20 * sucet {
            return sucet;
        }
        k += 1.0;
    }
}

/// Stúpajúca polovica sínusového okna dĺžky `n` (n/2 hodnôt) v `f64`.
pub fn sinus_f64(n: usize) -> Vec<f64> {
    (0..n / 2).map(|i| matematika::sin(core::f64::consts::PI / n as f64 * (i as f64 + 0.5))).collect()
}

/// Stúpajúca polovica okna KBD dĺžky `n` s parametrom `alfa` (n/2 hodnôt) v `f64`.
pub fn kbd_f64(n: usize, alfa: f64) -> Vec<f64> {
    let polovica = n / 2;
    let stvrtina = (n / 4) as f64;
    // (j − N/4)/(N/4) s celým čitateľom – jadro je presne súmerné (k[j] = k[N/2 − j])
    let jadro: Vec<f64> = (0..=polovica)
        .map(|j| {
            let t = (j as f64 - stvrtina) / stvrtina;
            bessel_i0(core::f64::consts::PI * alfa * matematika::odmocnina(1.0 - t * t))
        })
        .collect();
    let celkom: f64 = jadro.iter().sum();
    let mut sucet = 0.0;
    jadro[..polovica]
        .iter()
        .map(|k| {
            sucet += k;
            matematika::odmocnina(sucet / celkom)
        })
        .collect()
}

/// Stúpajúca polovica okna tvaru `tvar` a dĺžky `n` (2048 alebo 256) v `f32`.
pub fn polovica(tvar: TvarOkna, n: usize) -> Vec<f32> {
    let hodnoty = match tvar {
        TvarOkna::Sinus => sinus_f64(n),
        TvarOkna::Kbd => kbd_f64(n, if n > 2 * KRATKE_OKNO { ALFA_DLHE } else { ALFA_KRATKE }),
    };
    hodnoty.into_iter().map(|w| w as f32).collect()
}

/// Ľavá polovica okna LONG_STOP (1024 hodnôt): 448 núl, stúpajúca polovica krátkeho okna (128), 448 jednotiek.
/// Zrkadlovo obrátená je to pravá polovica okna LONG_START.
pub fn polovica_stop(kratka: &[f32]) -> Vec<f32> {
    let mut w = vec![0.0f32; DLZKA_RAMCA];
    w[POSUN_KRATKYCH..POSUN_KRATKYCH + KRATKE_OKNO].copy_from_slice(kratka);
    w[POSUN_KRATKYCH + KRATKE_OKNO..].fill(1.0);
    w
}

/// Celé okno dlhej sekvencie (2048 hodnôt) – na kodér v skúškach a neskôr na LTP. Ľavá polovica má tvar
/// predošlého rámca, pravá tvar tohto rámca. Pre [`SekvenciaOkien::OsemKratkych`] vráti nuly mimo
/// krátkych okien a jednotlivé krátke okná dáva [`okno_kratke`].
pub fn okno_dlhe(sekvencia: SekvenciaOkien, predosly: TvarOkna, tvar: TvarOkna) -> Vec<f32> {
    let n = 2 * DLZKA_RAMCA;
    let lava = match sekvencia {
        SekvenciaOkien::LenDlhe | SekvenciaOkien::DlheStart => polovica(predosly, n),
        SekvenciaOkien::DlheStop => polovica_stop(&polovica(predosly, 2 * KRATKE_OKNO)),
        SekvenciaOkien::OsemKratkych => vec![0.0; DLZKA_RAMCA],
    };
    let prava = match sekvencia {
        SekvenciaOkien::LenDlhe | SekvenciaOkien::DlheStop => polovica(tvar, n),
        SekvenciaOkien::DlheStart => polovica_stop(&polovica(tvar, 2 * KRATKE_OKNO)),
        SekvenciaOkien::OsemKratkych => vec![0.0; DLZKA_RAMCA],
    };
    let mut w = lava;
    w.extend(prava.iter().rev());
    w
}

/// Krátke okno `blok` (0–7) sekvencie EIGHT_SHORT (256 hodnôt): ľavá polovica prvého okna má tvar
/// predošlého rámca, inak tvar tohto rámca. Okno leží na vzorkách `448 + 128·blok …` bloku 2048.
pub fn okno_kratke(blok: usize, predosly: TvarOkna, tvar: TvarOkna) -> Vec<f32> {
    assert!(blok < POCET_KRATKYCH);
    let mut w = polovica(if blok == 0 { predosly } else { tvar }, 2 * KRATKE_OKNO);
    w.extend(polovica(tvar, 2 * KRATKE_OKNO).iter().rev());
    w
}

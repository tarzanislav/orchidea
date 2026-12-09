//! **Banka filtrov syntézy AAC** (D4b-3): spätná modifikovaná kosínusová transformácia (IMDCT) 2048 a 256,
//! okná sínus a KBD, sekvencie okien a prekrytie so sčítaním (overlap-add). Z 1024 spektrálnych koeficientov
//! kanála vznikne 1024 vzoriek PCM.
//!
//! # Zdroje
//! - **MDCT a časové potlačenie aliasu (TDAC)** – Princen, Johnson, Bradley, ICASSP 1987: oknom vážená MDCT
//!   s prekrytím 50 % a oknom podľa podmienky Princena–Bradleyho `w²[n] + w²[n + N/2] = 1` vráti signál presne.
//! - **3GPP TS 26.403 §5.3** – MDCT kodéra `X[k] = 2·Σ_{n<N} z[n]·cos(2π/N·(n + n0)(k + ½))`, `k < N/2`,
//!   s fázou AAC **`n0 = (N/2 + 1)/2`**; okno 2048 (dlhé) a 256 (krátke). **§5.4.1, tab. 2** – sekvencie okien
//!   ONLY_LONG, LONG_START, EIGHT_SHORT, LONG_STOP a prechody medzi nimi.
//! - **US 5,357,594** (Fielder) – okno KBD (modul [`okna`]).
//!
//! # IMDCT
//! `y[n] = 2/N · Σ_{k<N/2} X[k]·cos(2π/N·(n + n0)(k + ½))`, `n < N`. Činiteľ **2/N** je odvodený: s kodérom
//! z T403 (činiteľ 2) a oknom podľa Princena–Bradleyho dáva súčin `4/N` dokonalú rekonštrukciu – overuje to
//! skúška TDAC (fakt). Zhodu mierky s normou overí N2203 a konformančné toky (hypotéza).
//!
//! **Rýchly výpočet** (vlastné odvodenie): pre `M = N/2` je `y[n] = u[n + M/2]`, kde `u` je DCT-IV
//! `u[m] = Σ_k X[k]·cos(π/M·(m + ½)(k + ½))` rozšírená vzťahmi `u[2M − 1 − m] = −u[m]` a `u[m + 2M] = −u[m]`.
//! DCT-IV dĺžky `M` sa počíta komplexnou FFT dĺžky **N/4** ([`fft`]): `z[j] = (X[2j] + i·X[M − 1 − 2j])·e^(−iπj/M)`,
//! `Y = FFT(z)·e^(−iπ(p + ¼)/M)`, potom `u[2p] = Re Y[p]` a `u[M − 1 − 2p] = −Im Y[p]`. Činiteľ 2/N je v otočení
//! po FFT, vstup sa zapisuje rovno v obrátenom poradí bitov. Cena: FFT 512 (dlhé) alebo 8 × FFT 64 (krátke).
//!
//! # Okná a sekvencie (vzorky bloku 2048 jedného rámca)
//! Ľavá polovica okna má tvar **predošlého** rámca (`window_shape` predošlého rámca), pravá tvar tohto rámca.
//!
//! | Sekvencia | 0–447 | 448–575 | 576–1023 | 1024–1471 | 1472–1599 | 1600–2047 |
//! |---|---|---|---|---|---|---|
//! | ONLY_LONG | dlhá stúpa | dlhá stúpa | dlhá stúpa | dlhá klesá | dlhá klesá | dlhá klesá |
//! | LONG_START | dlhá stúpa | dlhá stúpa | dlhá stúpa | 1 | krátka klesá | 0 |
//! | LONG_STOP | 0 | krátka stúpa | 1 | dlhá klesá | dlhá klesá | dlhá klesá |
//! | EIGHT_SHORT | 0 | krátke | krátke | krátke | krátke | 0 |
//!
//! EIGHT_SHORT: 8 krátkych okien dĺžky 256 začína na vzorke `448 + 128·w` (w = 0…7) a susedné sa prekrývajú
//! o 128; ľavá polovica okna w = 0 má tvar predošlého rámca, ostatné polovice tvar tohto rámca.
//!
//! Poloha 448 = (1024 − 128)/2 (krátke okná súmerne okolo stredu bloku) a tvar okien START/STOP vyplývajú
//! z podmienky TDAC pri prechodoch z T403 tab. 2; presný text normy overí N2203 (hypotéza).
//!
//! Spektrum sekvencie EIGHT_SHORT je **po oknách**: koeficienty okna `w` sú `spektrum[128·w … 128·w + 127]`
//! (syntax ich musí vrátiť z poradia v toku – zoskupenie a prekladanie – do tohto poradia).
//!
//! Neisté (hypotézy): α okien KBD (4 / 6), mierka 2/N a tvar „predošlého“ okna v prvom rámci (tu sínus, ako po
//! [`BankaFiltrov::vynuluj`]). AAC s rámcom 960 (DAB+, DRM) tu nie je.

pub mod fft;
pub mod okna;
#[cfg(test)]
mod skusky;

use fft::{Komplex, PlanFft};
use std::sync::OnceLock;

/// Počet vzoriek výstupu jedného rámca kanála (aj počet koeficientov dlhého okna).
pub const DLZKA_RAMCA: usize = 1024;
/// Počet koeficientov jedného krátkeho okna (polovica jeho dĺžky 256).
pub const KRATKE_OKNO: usize = 128;
/// Počet krátkych okien v sekvencii EIGHT_SHORT.
pub const POCET_KRATKYCH: usize = 8;
/// Začiatok prvého krátkeho okna v bloku 2048 – (1024 − 128)/2.
pub const POSUN_KRATKYCH: usize = 448;

/// Sekvencia okien rámca (`window_sequence`, 2 bity v `ics_info`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SekvenciaOkien {
    /// ONLY_LONG_SEQUENCE (0) – jedno dlhé okno.
    #[default]
    LenDlhe = 0,
    /// LONG_START_SEQUENCE (1) – dlhé okno, ktoré prechádza na krátke.
    DlheStart = 1,
    /// EIGHT_SHORT_SEQUENCE (2) – osem krátkych okien.
    OsemKratkych = 2,
    /// LONG_STOP_SEQUENCE (3) – dlhé okno po krátkych.
    DlheStop = 3,
}

impl SekvenciaOkien {
    /// Z hodnoty poľa `window_sequence` (berú sa 2 najnižšie bity).
    pub fn z_bitov(hodnota: u8) -> SekvenciaOkien {
        match hodnota & 3 {
            0 => SekvenciaOkien::LenDlhe,
            1 => SekvenciaOkien::DlheStart,
            2 => SekvenciaOkien::OsemKratkych,
            _ => SekvenciaOkien::DlheStop,
        }
    }
}

/// Tvar okna (`window_shape`, 1 bit v `ics_info`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TvarOkna {
    /// 0 – sínusové okno.
    #[default]
    Sinus = 0,
    /// 1 – Kaiserovo–Besselovo odvodené okno (KBD).
    Kbd = 1,
}

impl TvarOkna {
    /// Z hodnoty poľa `window_shape` (berie sa najnižší bit).
    pub fn z_bitu(hodnota: u8) -> TvarOkna {
        if hodnota & 1 == 0 { TvarOkna::Sinus } else { TvarOkna::Kbd }
    }
}

/// Rýchla IMDCT dĺžky okna `N` (mocnina dvoch, N ≥ 4) – `N/2` koeficientov na `N` vzoriek bez okna.
#[derive(Clone, Debug)]
pub struct Imdct {
    n: usize,
    fft: PlanFft,
    /// `e^(−iπj/M)`, j < N/4.
    pred: Vec<Komplex>,
    /// `2/N · e^(−iπ(p + ¼)/M)`, p < N/4.
    po: Vec<Komplex>,
}

impl Imdct {
    /// Plán pre dĺžku okna `n` (2048 alebo 256 v AAC; ľubovoľná mocnina dvoch ≥ 4).
    pub fn nova(n: usize) -> Imdct {
        assert!(n.is_power_of_two() && n >= 4, "IMDCT: dĺžka {n} nie je mocnina dvoch ≥ 4");
        let m = (n / 2) as f64;
        let pi = core::f64::consts::PI;
        let mierka = 2.0 / n as f64;
        let pred = (0..n / 4).map(|j| Komplex::jednotkovy(-pi * j as f64 / m)).collect();
        let po = (0..n / 4)
            .map(|p| {
                let uhol = -pi * (p as f64 + 0.25) / m;
                Komplex {
                    re: (mierka * orchidea_jadro::matematika::cos(uhol)) as f32,
                    im: (mierka * orchidea_jadro::matematika::sin(uhol)) as f32,
                }
            })
            .collect();
        Imdct { n, fft: PlanFft::novy(n / 4), pred, po }
    }

    /// Dĺžka okna N.
    pub fn dlzka(&self) -> usize {
        self.n
    }

    /// `u = 2/N · DCT-IV(x)` (M = N/2 hodnôt); `z` je pomocné pole N/4 komplexných čísel.
    fn dct4(&self, x: &[f32], u: &mut [f32], z: &mut [Komplex]) {
        let m = self.n / 2;
        let l = self.n / 4;
        let (x, u, z) = (&x[..m], &mut u[..m], &mut z[..l]);
        // x[2j] = párne prvky, x[M − 1 − 2j] = nepárne prvky odzadu
        let parne = x.iter().step_by(2);
        let neparne = x.iter().rev().step_by(2);
        for (j, ((&re, &im), &o)) in parne.zip(neparne).zip(&self.pred).enumerate() {
            z[self.fft.obrat(j)] = Komplex { re, im }.nasob(o);
        }
        self.fft.fft_z_obrateneho(z);
        for p in 0..l {
            let y = z[p].nasob(self.po[p]);
            u[2 * p] = y.re;
            u[m - 1 - 2 * p] = -y.im;
        }
    }

    /// Celá IMDCT bez okna: `spektrum` (N/2 koeficientov) → `vystup` (N vzoriek).
    pub fn transformuj(&self, spektrum: &[f32], vystup: &mut [f32]) {
        let (m, q) = (self.n / 2, self.n / 4);
        assert!(spektrum.len() >= m && vystup.len() >= self.n, "IMDCT: krátke pole");
        let mut u = vec![0.0f32; m];
        let mut z = vec![Komplex::default(); q];
        self.dct4(spektrum, &mut u, &mut z);
        for (t, y) in vystup[..self.n].iter_mut().enumerate() {
            *y = rozvin(&u, t);
        }
    }
}

/// Hodnota `y[t]` IMDCT (t < 2M) z DCT-IV `u` dĺžky M.
#[inline]
fn rozvin(u: &[f32], t: usize) -> f32 {
    let m = u.len();
    let q = m / 2;
    if t < q {
        u[q + t]
    } else if t < 3 * q {
        -u[3 * q - 1 - t]
    } else {
        -u[t - 3 * q]
    }
}

/// Výstup IMDCT (z DCT-IV `u` dĺžky M) vážený oknom a pripočítaný: `prva[t] += y[t]·lave[t]`,
/// `druha[t] += y[M + t]·prave[M − 1 − t]` (`lave`, `prave` sú stúpajúce polovice; pravá sa číta zrkadlovo).
fn pripocitaj_s_oknom(u: &[f32], lave: &[f32], prave: &[f32], prva: &mut [f32], druha: &mut [f32]) {
    let m = u.len();
    let q = m / 2;
    let (u_lo, u_hi) = u.split_at(q);
    let (l_lo, l_hi) = lave[..m].split_at(q);
    let (r_lo, r_hi) = prave[..m].split_at(q);
    let (p_lo, p_hi) = prva[..m].split_at_mut(q);
    let (d_lo, d_hi) = druha[..m].split_at_mut(q);
    // y[t] = u[q + t] (t < q), y[t] = −u[3q − 1 − t] (q ≤ t < m)
    for ((v, &x), &w) in p_lo.iter_mut().zip(u_hi).zip(l_lo) {
        *v += x * w;
    }
    for ((v, &x), &w) in p_hi.iter_mut().zip(u_hi.iter().rev()).zip(l_hi) {
        *v -= x * w;
    }
    // y[m + t] = −u[q − 1 − t] (t < q), y[m + t] = −u[t − q] (q ≤ t < m); okno prave[m − 1 − t]
    for ((v, &x), &w) in d_lo.iter_mut().zip(u_lo.iter().rev()).zip(r_hi.iter().rev()) {
        *v -= x * w;
    }
    for ((v, &x), &w) in d_hi.iter_mut().zip(u_lo).zip(r_lo.iter().rev()) {
        *v -= x * w;
    }
}

/// Spoločné tabuľky všetkých kanálov (vypočítajú sa raz pri prvom použití).
#[derive(Debug)]
struct Tabulky {
    dlha: Imdct,
    kratka: Imdct,
    /// Stúpajúce polovice dlhých okien `[tvar]` (1024).
    dlhe: [Vec<f32>; 2],
    /// Stúpajúce polovice krátkych okien `[tvar]` (128).
    kratke: [Vec<f32>; 2],
    /// Ľavá polovica okna LONG_STOP `[tvar]` (1024); zrkadlovo pravá polovica okna LONG_START.
    stop: [Vec<f32>; 2],
}

fn tabulky() -> &'static Tabulky {
    static TABULKY: OnceLock<Tabulky> = OnceLock::new();
    TABULKY.get_or_init(|| {
        let tvary = [TvarOkna::Sinus, TvarOkna::Kbd];
        let kratke = tvary.map(|t| okna::polovica(t, 2 * KRATKE_OKNO));
        Tabulky {
            dlha: Imdct::nova(2 * DLZKA_RAMCA),
            kratka: Imdct::nova(2 * KRATKE_OKNO),
            dlhe: tvary.map(|t| okna::polovica(t, 2 * DLZKA_RAMCA)),
            stop: [okna::polovica_stop(&kratke[0]), okna::polovica_stop(&kratke[1])],
            kratke,
        }
    })
}

/// Banka filtrov syntézy jedného kanála: IMDCT, okno a prekrytie s predošlým rámcom.
#[derive(Clone, Debug)]
pub struct BankaFiltrov {
    tabulky: &'static Tabulky,
    /// Druhá polovica okienkovaného bloku predošlého rámca (1024).
    prekrytie: Vec<f32>,
    /// `window_shape` predošlého rámca – tvar ľavej polovice okna tohto rámca.
    predosly_tvar: TvarOkna,
    /// DCT-IV (1024).
    u: Vec<f32>,
    /// Pomocné pole FFT (512).
    z: Vec<Komplex>,
    /// Blok 2048 pre krátke okná.
    blok: Vec<f32>,
}

impl Default for BankaFiltrov {
    fn default() -> BankaFiltrov {
        BankaFiltrov::novy()
    }
}

impl BankaFiltrov {
    /// Nová banka s nulovým prekrytím (začiatok prúdu); predošlý tvar okna je sínus (hypotéza).
    pub fn novy() -> BankaFiltrov {
        BankaFiltrov {
            tabulky: tabulky(),
            prekrytie: vec![0.0; DLZKA_RAMCA],
            predosly_tvar: TvarOkna::Sinus,
            u: vec![0.0; DLZKA_RAMCA],
            z: vec![Komplex::default(); DLZKA_RAMCA / 2],
            blok: vec![0.0; 2 * DLZKA_RAMCA],
        }
    }

    /// Zabudne predošlý rámec (po skoku v prúde alebo po chybe): prekrytie = 0, predošlý tvar = sínus.
    pub fn vynuluj(&mut self) {
        self.prekrytie.fill(0.0);
        self.predosly_tvar = TvarOkna::Sinus;
    }

    /// Tvar okna predošlého rámca (ľavá polovica okna nasledujúceho rámca).
    pub fn predosly_tvar(&self) -> TvarOkna {
        self.predosly_tvar
    }

    /// Jeden rámec kanála: 1024 spektrálnych koeficientov (pri EIGHT_SHORT 8 × 128 po oknách) → 1024 vzoriek.
    /// Výstup je v mierke spektra (pri AAC ±32768 pre 16-bitový zvuk), bez orezania.
    pub fn syntetizuj(
        &mut self,
        spektrum: &[f32; DLZKA_RAMCA],
        sekvencia: SekvenciaOkien,
        tvar: TvarOkna,
        vystup: &mut [f32; DLZKA_RAMCA],
    ) {
        let t = self.tabulky;
        let (p, c) = (self.predosly_tvar as usize, tvar as usize);
        if sekvencia == SekvenciaOkien::OsemKratkych {
            self.blok.fill(0.0);
            for w in 0..POCET_KRATKYCH {
                let koef = &spektrum[KRATKE_OKNO * w..KRATKE_OKNO * (w + 1)];
                t.kratka.dct4(koef, &mut self.u, &mut self.z);
                let lave = if w == 0 { &t.kratke[p] } else { &t.kratke[c] };
                let o = POSUN_KRATKYCH + KRATKE_OKNO * w;
                let (prva, druha) = self.blok[o..o + 2 * KRATKE_OKNO].split_at_mut(KRATKE_OKNO);
                pripocitaj_s_oknom(&self.u[..KRATKE_OKNO], lave, &t.kratke[c], prva, druha);
            }
            for ((v, b), r) in vystup.iter_mut().zip(&self.blok[..DLZKA_RAMCA]).zip(&self.prekrytie) {
                *v = b + r;
            }
            self.prekrytie.copy_from_slice(&self.blok[DLZKA_RAMCA..]);
        } else {
            t.dlha.dct4(spektrum, &mut self.u, &mut self.z);
            let lave = if sekvencia == SekvenciaOkien::DlheStop { &t.stop[p] } else { &t.dlhe[p] };
            let prave = if sekvencia == SekvenciaOkien::DlheStart { &t.stop[c] } else { &t.dlhe[c] };
            vystup.copy_from_slice(&self.prekrytie);
            self.prekrytie.fill(0.0);
            pripocitaj_s_oknom(&self.u, lave, prave, vystup, &mut self.prekrytie);
        }
        self.predosly_tvar = tvar;
    }
}

/// **H146 (A, 9. 12. 2026): okienkovaná IMDCT rámca bez vlastného prekrytia** – pre zmiešanie na stereo pred bankou
/// filtrov ([`crate::dekoder::DekoderAac::zmiesavaj_na_stereo_pred_bankou`]). Výsledok rámca sa **pripočíta** k dvom
/// poliam: `prva` = prvá polovica okienkovaného bloku (patrí výstupu tohto rámca), `druha` = druhá polovica
/// (prekrytie do ďalšieho rámca). Tvar ľavej polovice okna (`window_shape` predošlého rámca) dáva volajúci.
///
/// IMDCT, okno aj prekrytie so sčítaním sú **lineárne** v spektre: pri rovnakej trojici (predošlý tvar, sekvencia,
/// tvar) je `Σ a_c · synteza(X_c) = synteza(Σ a_c · X_c)` (líši sa len zaokrúhlenie `f32`). Výpočet je ten istý
/// ako v [`BankaFiltrov::syntetizuj`] (tie isté tabuľky a okná); tá sa nemení – bitovo presná cesta ostáva.
#[derive(Clone, Debug)]
pub struct SyntezaBezPrekrytia {
    tabulky: &'static Tabulky,
    /// DCT-IV (1024).
    u: Vec<f32>,
    /// Pomocné pole FFT (512).
    z: Vec<Komplex>,
    /// Blok 2048 pre krátke okná.
    blok: Vec<f32>,
}

impl Default for SyntezaBezPrekrytia {
    fn default() -> SyntezaBezPrekrytia {
        SyntezaBezPrekrytia::nova()
    }
}

impl SyntezaBezPrekrytia {
    pub fn nova() -> SyntezaBezPrekrytia {
        SyntezaBezPrekrytia {
            tabulky: tabulky(),
            u: vec![0.0; DLZKA_RAMCA],
            z: vec![Komplex::default(); DLZKA_RAMCA / 2],
            blok: vec![0.0; 2 * DLZKA_RAMCA],
        }
    }

    /// Jeden rámec: 1024 koeficientov (pri EIGHT_SHORT 8 × 128 po oknách) → `prva += ` prvá polovica,
    /// `druha += ` druhá polovica okienkovaného bloku 2048 (mierka ako [`BankaFiltrov::syntetizuj`]).
    pub fn pripocitaj(
        &mut self,
        spektrum: &[f32; DLZKA_RAMCA],
        sekvencia: SekvenciaOkien,
        predosly_tvar: TvarOkna,
        tvar: TvarOkna,
        prva: &mut [f32; DLZKA_RAMCA],
        druha: &mut [f32; DLZKA_RAMCA],
    ) {
        let t = self.tabulky;
        let (p, c) = (predosly_tvar as usize, tvar as usize);
        if sekvencia == SekvenciaOkien::OsemKratkych {
            self.blok.fill(0.0);
            for w in 0..POCET_KRATKYCH {
                let koef = &spektrum[KRATKE_OKNO * w..KRATKE_OKNO * (w + 1)];
                t.kratka.dct4(koef, &mut self.u, &mut self.z);
                let lave = if w == 0 { &t.kratke[p] } else { &t.kratke[c] };
                let o = POSUN_KRATKYCH + KRATKE_OKNO * w;
                let (a, b) = self.blok[o..o + 2 * KRATKE_OKNO].split_at_mut(KRATKE_OKNO);
                pripocitaj_s_oknom(&self.u[..KRATKE_OKNO], lave, &t.kratke[c], a, b);
            }
            let (a, b) = self.blok.split_at(DLZKA_RAMCA);
            for (v, x) in prva.iter_mut().zip(a) {
                *v += x;
            }
            for (v, x) in druha.iter_mut().zip(b) {
                *v += x;
            }
        } else {
            t.dlha.dct4(spektrum, &mut self.u, &mut self.z);
            let lave = if sekvencia == SekvenciaOkien::DlheStop { &t.stop[p] } else { &t.dlhe[p] };
            let prave = if sekvencia == SekvenciaOkien::DlheStart { &t.stop[c] } else { &t.dlhe[c] };
            pripocitaj_s_oknom(&self.u, lave, prave, prva, druha);
        }
    }
}

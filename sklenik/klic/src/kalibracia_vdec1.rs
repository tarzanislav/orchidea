//! **H323 (A, 18. 12. 2026) – kalibrácia taktu dekodéra VDEC_1 samomeraním, zatiaľ len meranie** (posudok H320,
//! opatrenie 3).
//!
//! Takt VDEC_1 pre film sa dnes počíta z **odhadu** 1568 makroblokov/s na MHz s rezervou 3×
//! (`spanok_dekodera::takt_vdec1_mhz`) [F]. Rezervu z 2× na 3× zvýšil H270 po zlyhaní 14. 12. pri 250 MHz – to však
//! bol film 25 snímok/s na obnove 24 Hz, teda falošný poplach (H310, H323) [F]. Skutočný výkon dekodéra pri
//! jednotlivých taktoch nikto nezmeral.
//!
//! Toto meranie dekóduje ten istý tok x264 1920 × 1080 (skúšobné médium `h264/x264_1920x1080.h264`, niekoľkokrát za
//! sebou) **naplno** pri každom takte 250, 333, 400, 500 a 666 MHz a zapíše snímky a makrobloky za sekundu. Rozhodnutie
//! o takte filmu sa **nemení** – čísla sú podklad pre ďalší krok (rezerva 1,5× namiesto 3×). Parameter jadra sa po
//! meraní vždy vráti na 0 (666 MHz); film si ho aj tak pred každým spustením dekodéra nastaví sám.
//!
//! Hranice merania [H]: tok testsrc2 je ľahší ako film (menej bitov na snímku); pri vysokom takte môže výkon brzdiť
//! kopírovanie snímky v programe, nie dekodér – číslo je vtedy dolný odhad.
//!
//! Riadok v zázname (časť „video“), jeden na takt:
//! ```text
//! KALIBRACIA_VDEC1 mhz=<n> takt_hz=<n|?> tok=x264_1920x1080 kol=<n> snimok=<vydaných>/<poslaných> okno_ms=<n> snimok_za_s=<f> mb_za_s=<n> mb_za_s_na_mhz=<n> odhad_mb_na_mhz=1568 teplota=<pred>/<po> stav=ok|malo_snimok|chyba (H323, len meranie)
//! ```

use sklenik_v4l2::{Cakane, Porovnanie};
use std::cell::RefCell;
use std::time::{Duration, Instant};

/// Takty merania (MHz); 666 = parameter jadra 0.
pub const TAKTY_MHZ: [u32; 5] = [250, 333, 400, 500, 666];
/// Koľkokrát za sebou sa tok pošle (24 snímok × 5 = 120 – pri 250 MHz asi 2 až 3 s).
pub const KOL: usize = 5;
/// Prvé snímky sa do okna nerátajú (rozbeh dekodéra, zmena zdroja, alokácia buffrov).
pub const ROZBEH_SNIMOK: usize = 8;
/// Najmenej snímok v okne, aby číslo niečo hovorilo.
const NAJMENEJ_V_OKNE: usize = 24;

/// Čakaný výsledok, ktorý neporovnáva obsah – len zapíše čas každej vydanej snímky.
struct Casy {
    rozmer: (usize, usize),
    pocet: usize,
    start: Instant,
    casy: RefCell<Vec<Duration>>,
}

impl Cakane for Casy {
    fn rozmer(&self) -> (usize, usize) {
        self.rozmer
    }
    fn pocet(&self) -> usize {
        self.pocet
    }
    fn porovnaj(&self, i: usize, _: &[u8], _: &[u8], _: &[u8], _: bool) -> Porovnanie {
        self.casy.borrow_mut().push(self.start.elapsed());
        Porovnanie { presna: true, najblizsi: (i, 0), chyba: None }
    }
}

/// Výkon dekodéra pri jednom takte.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vykon {
    pub snimok_v_okne: usize,
    pub okno: Duration,
    pub snimok_za_s: f64,
    pub mb_za_s: u64,
    pub mb_za_s_na_mhz: u64,
}

/// Výkon z časov vydaných snímok: okno od snímky [`ROZBEH_SNIMOK`] po poslednú. `None` – málo snímok.
pub fn vykon(mhz: u32, mb_na_snimku: u64, casy: &[Duration]) -> Option<Vykon> {
    let okno = casy.get(ROZBEH_SNIMOK..)?;
    let (prva, posledna) = (*okno.first()?, *okno.last()?);
    let snimok = okno.len() - 1;
    let trvanie = posledna.checked_sub(prva)?;
    if snimok < NAJMENEJ_V_OKNE || trvanie.is_zero() || mhz == 0 {
        return None;
    }
    let snimok_za_s = snimok as f64 / trvanie.as_secs_f64();
    let mb_za_s = (snimok_za_s * mb_na_snimku as f64).round() as u64;
    Some(Vykon {
        snimok_v_okne: snimok,
        okno: trvanie,
        snimok_za_s,
        mb_za_s,
        mb_za_s_na_mhz: mb_za_s / u64::from(mhz),
    })
}

/// Riadok `KALIBRACIA_VDEC1`.
#[allow(clippy::too_many_arguments)]
pub fn riadok(
    mhz: u32,
    takt_hz: Option<u64>,
    vydanych: usize,
    poslanych: usize,
    v: Option<Vykon>,
    teplota: (Option<f64>, Option<f64>),
    chyba: Option<&str>,
) -> String {
    let t = |x: Option<f64>| x.map_or("?".into(), |t| format!("{t:.0}"));
    let cisla = match v {
        Some(v) => format!(
            "okno_ms={} snimok_za_s={:.1} mb_za_s={} mb_za_s_na_mhz={}",
            v.okno.as_millis(),
            v.snimok_za_s,
            v.mb_za_s,
            v.mb_za_s_na_mhz
        ),
        None => "okno_ms=? snimok_za_s=? mb_za_s=? mb_za_s_na_mhz=?".into(),
    };
    let stav = match (chyba, v) {
        (Some(e), _) => format!("chyba dovod={}", e.replace(' ', "_")),
        (None, Some(_)) => "ok".into(),
        (None, None) => "malo_snimok".into(),
    };
    format!(
        "KALIBRACIA_VDEC1 mhz={mhz} takt_hz={} tok=x264_1920x1080 kol={KOL} snimok={vydanych}/{poslanych} {cisla} \
         odhad_mb_na_mhz={} teplota={}/{} stav={stav} (H323, len meranie)",
        takt_hz.map_or("?".into(), |h| h.to_string()),
        crate::spanok_dekodera::MAKROBLOKOV_NA_MHZ,
        t(teplota.0),
        t(teplota.1),
    )
}

/// Takt z hlásenia jadra „sklenik H136: takt VDEC_1 <n> Hz“ (posledné v zozname).
pub fn takt_z_jadra(hlasenia: &[String]) -> Option<u64> {
    hlasenia.iter().rev().find_map(|r| {
        let z = r.split_once("takt VDEC_1 ")?.1;
        z.split_whitespace().next()?.parse().ok()
    })
}

/// **Meranie pri jednom takte:** tok `jednotky` (jedno kolo) sa pošle [`KOL`]-krát naplno. Vráti (vydaných snímok,
/// poslaných, výkon, chyba). Parameter jadra nastavuje a vracia volajúci.
pub fn zmeraj(
    dekoder: &str,
    mhz: u32,
    jednotky: &[Vec<u8>],
    rozmer: (usize, usize),
    snimok_v_kole: usize,
) -> (usize, usize, Option<Vykon>, Option<String>) {
    let vsetky: Vec<Vec<u8>> = (0..KOL).flat_map(|_| jednotky.iter().cloned()).collect();
    let poslanych = snimok_v_kole * KOL;
    let c = Casy { rozmer, pocet: poslanych, start: Instant::now(), casy: RefCell::new(Vec::new()) };
    let r = crate::v4l2::skus_s(dekoder, crate::v4l2::H264, &vsetky, &c, Duration::from_secs(30), true);
    let casy = c.casy.into_inner();
    let mb = (rozmer.0.div_ceil(16) * rozmer.1.div_ceil(16)) as u64;
    (casy.len(), poslanych, vykon(mhz, mb, &casy), r.err().map(|e| e.to_string()))
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Výkon z časov: rozbeh sa neráta, 1080p (8160 MB) pri 50 snímkach/s a 250 MHz = 1632 MB/s na MHz.
    #[test]
    fn h323_vykon_z_casov() {
        // rozbeh 300 ms, potom snímka každých 20 ms
        let casy: Vec<Duration> = (0..120u64)
            .map(|i| Duration::from_millis(if i < 8 { i * 40 } else { 300 + (i - 8) * 20 }))
            .collect();
        let v = vykon(250, 8160, &casy).unwrap();
        assert_eq!((v.snimok_v_okne, v.okno), (111, Duration::from_millis(2220)));
        assert!((v.snimok_za_s - 50.0).abs() < 1e-9);
        assert_eq!((v.mb_za_s, v.mb_za_s_na_mhz), (408_000, 1632));
        assert_eq!(vykon(250, 8160, &casy[..20]), None, "málo snímok v okne");
        assert_eq!(vykon(250, 8160, &[]), None);
        assert_eq!(vykon(250, 8160, &vec![Duration::from_millis(5); 60]), None, "nulové okno");
        assert_eq!(
            riadok(250, Some(250_000_000), 120, 120, Some(v), (Some(52.4), Some(55.0)), None),
            "KALIBRACIA_VDEC1 mhz=250 takt_hz=250000000 tok=x264_1920x1080 kol=5 snimok=120/120 okno_ms=2220 \
             snimok_za_s=50.0 mb_za_s=408000 mb_za_s_na_mhz=1632 odhad_mb_na_mhz=1568 teplota=52/55 stav=ok \
             (H323, len meranie)"
        );
        assert!(
            riadok(666, None, 3, 120, None, (None, None), Some("dekodér neodpovedá"))
                .ends_with("snimok=3/120 okno_ms=? snimok_za_s=? mb_za_s=? mb_za_s_na_mhz=? odhad_mb_na_mhz=1568 teplota=?/? stav=chyba dovod=dekodér_neodpovedá (H323, len meranie)")
        );
        assert!(riadok(400, None, 10, 120, None, (None, None), None).contains("stav=malo_snimok"));
    }

    #[test]
    fn h323_takt_z_hlasenia_jadra() {
        let h = vec![
            "meson-vdec ff620000.video-decoder: sklenik H136: takt VDEC_1 666666666 Hz".to_string(),
            "meson-vdec ff620000.video-decoder: iné".to_string(),
            "meson-vdec ff620000.video-decoder: sklenik H136: takt VDEC_1 249999999 Hz".to_string(),
        ];
        assert_eq!(takt_z_jadra(&h), Some(249_999_999));
        assert_eq!(takt_z_jadra(&h[1..2]), None);
        assert_eq!(
            takt_z_jadra(&["sklenik H136: takt VDEC_1 250000000 Hz sa nenastavil".to_string()]),
            Some(250_000_000)
        );
    }
}

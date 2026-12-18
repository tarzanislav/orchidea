//! Hardvérový dekodér videa cez V4L2 mem2mem (R165, A6) – klient je v balíku `sklenik-v4l2` (F8: spoločný
//! s vlastnou náhradou knižnice prehrávača v hybridnom obraze).
//!
//! KLÍČ ním overuje celú cestu – firmvér, prerušenia, pamäť, poradie snímok – na tokoch s presne známym obrazom
//! (`video.rs`) a meria čas; prehrávač filmu (`prehravac.rs`) z neho berie snímky NV12 ako dmabuf priamo na
//! rovinu videa KMS. Tu ostáva len prepojenie skúšky dekodéra so skúšobným videom KLÍČA: čakaný výsledok
//! (`Cakane`) z presne známych obrazov a z odtlačkov snímok od rozhodcu v CI.

pub use sklenik_v4l2::{
    H264, HEVC, NV12, NV12M, PrudDekodera, UdalostDekodera, najdi, nazov, skus_s, snimky_v_poradi_indexov,
};

use crate::video::{Obraz, OdtlackyToku, porovnaj};
use sklenik_v4l2::{Cakane, Porovnanie, Vysledok};
use std::io;
use std::time::Duration;

impl Cakane for OdtlackyToku {
    fn rozmer(&self) -> (usize, usize) {
        (self.sirka, self.vyska)
    }
    fn pocet(&self) -> usize {
        self.snimky.len()
    }
    fn porovnaj(&self, i: usize, y: &[u8], cb: &[u8], cr: &[u8], podrobne: bool) -> Porovnanie {
        let (presna, najblizsi, chyba) = self.porovnaj_snimku(i, y, cb, cr, podrobne);
        Porovnanie { presna, najblizsi, chyba }
    }
}

/// H319 (posudok H314 K1): čakaný obraz skutočného toku HEVC z vlastného softvérového dekodéra – dekóduje priebežne.
impl Cakane for crate::hevc_skutocne::CakaneSw {
    fn rozmer(&self) -> (usize, usize) {
        (self.popis().sirka, self.popis().vyska)
    }
    fn pocet(&self) -> usize {
        self.popis().obrazov
    }
    fn porovnaj(&self, i: usize, y: &[u8], cb: &[u8], cr: &[u8], podrobne: bool) -> Porovnanie {
        let z = self.porovnaj_snimku(i, y, cb, cr, podrobne);
        // „najbližší vzor“ sa tu nehľadá (softvér dekóduje len dopredu) – počet odlišných bodov tej istej snímky
        Porovnanie { presna: z.presna, najblizsi: (i, z.bodov), chyba: z.chyba }
    }
}

/// Presne známe obrazy vlastných tokov ako čakaný výsledok skúšky (obal – `Cakane` je z iného balíka).
struct Vzory<'a>(&'a [Obraz]);

impl Cakane for Vzory<'_> {
    fn rozmer(&self) -> (usize, usize) {
        (self.0[0].sirka, self.0[0].vyska)
    }
    fn pocet(&self) -> usize {
        self.0.len()
    }
    fn porovnaj(&self, i: usize, y: &[u8], cb: &[u8], cr: &[u8], podrobne: bool) -> Porovnanie {
        let cakane = self.0;
        let c = &cakane[i];
        let (chyb, prva) = porovnaj(c, y, cb, cr);
        // R225: najbližší vzor (pri zhode vlastný index)
        let najblizsi = if chyb == 0 {
            (i, 0)
        } else {
            cakane
                .iter()
                .enumerate()
                .filter(|(_, o)| o.sirka == c.sirka && o.vyska == c.vyska)
                .map(|(k, o)| (k, porovnaj(o, y, cb, cr).0))
                .min_by_key(|&(_, n)| n)
                .unwrap_or((i, chyb))
        };
        if chyb == 0 || !podrobne {
            return Porovnanie { presna: chyb == 0, najblizsi, chyba: None };
        }
        // R225: ako vyzerá chybná snímka – nezapísaná (samé 0/255) alebo iný obsah
        let n = y.len().max(1) as f64;
        let priemer = y.iter().map(|&b| b as f64).sum::<f64>() / n;
        let nuly = y.iter().filter(|&&b| b == 0).count() as f64 / n * 100.0;
        let plne = y.iter().filter(|&&b| b == 255).count() as f64 / n * 100.0;
        let riadkov_ok = (0..c.vyska)
            .take_while(|&r| {
                y.get(r * c.sirka..(r + 1) * c.sirka) == Some(&c.y[r * c.sirka..(r + 1) * c.sirka])
            })
            .count();
        // R237: ktoré riadky v rámci makrobloku sú chybné (Y 0–15, Cb 0–7)
        let zle_y = crate::video::chybne_riadky_bloku(&c.y, y, c.sirka, 16);
        let zle_cb = crate::video::chybne_riadky_bloku(&c.cb, cb, c.sirka / 2, 8);
        // H310: odlišné body po riadkoch makrobloku a veľkosť rozdielu (aj slabý vzor skutočného obrazu)
        let po_riadkoch = crate::video::rozdiely_po_riadkoch_bloku(&c.y, y, c.sirka, 16);
        // R237: pôvod prvých chybných riadkov jasu (stará snímka? posunutý riadok? stála hodnota?)
        let povod: Vec<String> = (0..c.vyska.min(y.len() / c.sirka.max(1)))
            .filter(|&r| y[r * c.sirka..(r + 1) * c.sirka] != c.y[r * c.sirka..(r + 1) * c.sirka])
            .take(6)
            .map(|r| {
                let p = crate::video::povod_riadku(cakane, &y[r * c.sirka..(r + 1) * c.sirka]);
                format!("r{r}={p}")
            })
            .collect();
        // R239: ukážka prvého chybného riadka jasu – 8 bodov od prvého rozdielu (čakané → prišlo)
        let ukazka = (0..c.vyska.min(y.len() / c.sirka.max(1)))
            .find_map(|r| {
                let (zr, sr) = (&c.y[r * c.sirka..(r + 1) * c.sirka], &y[r * c.sirka..(r + 1) * c.sirka]);
                let st = (0..c.sirka).find(|&i| zr[i] != sr[i])?;
                let k = (st + 8).min(c.sirka);
                let cisla = |v: &[u8]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
                Some(format!("r{r} s{st}: {} → {}", cisla(&zr[st..k]), cisla(&sr[st..k])))
            })
            .unwrap_or_default();
        let chyba = prva.map(|(rov, r, s, a, b)| {
            format!(
                "snímka {} {rov} riadok {r} stĺpec {s}: {a} → {b} ({chyb} bodov; Y priemer {priemer:.0}, \
                 nuly {nuly:.0} %, 255 {plne:.0} %, presných riadkov zhora {riadkov_ok}; chybné riadky \
                 makroblokov Y {zle_y}, Cb {zle_cb}; Y {po_riadkoch}; pôvod riadkov (táto = s{}) {}; ukážka {ukazka}",
                i + 1,
                i + 1,
                povod.join(" "),
            )
        });
        Porovnanie { presna: false, najblizsi, chyba }
    }
}

/// H319 (posudok H314 K2, D4): dlhý tok – vlastné jednotky `jednotky` dookola až po `ciel_bajtov`, každá vydaná
/// snímka so značkou svojej jednotky, každá `porovnat_kazdu`-tá bod po bode ([`sklenik_v4l2::skus_dlhy`]).
pub fn skus_dlhy(
    cesta: &str,
    jednotky: &[Vec<u8>],
    cakane: &[Obraz],
    ciel_bajtov: u64,
    porovnat_kazdu: u64,
    limit: Duration,
    pokracovat: &dyn Fn() -> bool,
) -> io::Result<sklenik_v4l2::VysledokDlhy> {
    sklenik_v4l2::skus_dlhy(
        cesta,
        HEVC,
        jednotky,
        &Vzory(cakane),
        ciel_bajtov,
        porovnat_kazdu,
        limit,
        pokracovat,
    )
}

/// Skúška dekodéra: pošle prístupové jednotky `jednotky` (formát `fourcc`) a porovná vrátené snímky so
/// vzorom `cakane` bit po bite. Najviac `limit` času; dekodér sa vždy zastaví a uvoľní.
pub fn skus(
    cesta: &str,
    fourcc: u32,
    jednotky: &[Vec<u8>],
    cakane: &[Obraz],
    limit: Duration,
    po_udalosti: bool,
) -> io::Result<Vysledok> {
    skus_s(cesta, fourcc, jednotky, &Vzory(cakane), limit, po_udalosti)
}

//! **Ladenie LÝRY** (H433, vlákno D) – preladenie hudby z 440 Hz na 432 Hz, merač ladenia a hlasitosti.
//! Výskum a návrh: `docs/lyra-ladenie-merac-vizualizer.md` (vetva `a-h433-ladenie`), kroky L1–L11.
//!
//! - [`fft`] – rýchla Fourierova transformácia (Cooley a Tukey 1965, radix 2) a reálna FFT dĺžky N cez komplexnú
//!   dĺžky N/2 (L2);
//! - [`prevzorkovanie`] – prevzorkovač ľubovoľného pomeru: polyfázový filter sinc × okno Kaiser, 128 fáz × 64
//!   odbočiek, lineárna interpolácia medzi fázami (L1). Samotné prevzorkovanie 55 : 54 je **verné preladenie
//!   súborov** (tón × 54/55, skladba o 1,8 % dlhšia);
//! - [`vokoder`] – fázový vokodér so zamknutím fáz, prechodovým režimom a spoločným otočením kanálov (L3);
//! - [`retaz`] – preladenie: verné (len prevzorkovanie) alebo so zachovaním tempa (vokodér + prevzorkovač);
//! - [`hlasitost`] – merač hlasitosti M, S, I (ITU-R BS.1770-5, EBU Tech 3341) a skutočnej špičky (L4);
//! - [`obmedzovac`] – obmedzovač skutočnej špičky so stropom −1 dBTP a plynulé prechody (L4);
//! - [`vyrovnanie`] – vyrovnanie hlasitosti na −18 LUFS, najviac 1 dB/s, nahor len po rezervu špičky (L4);
//! - [`film`] – vyrovnanie hlasitosti filmov a televízie: tiché dialógy nahlas, výbuchy potichu, zosilnenie nad 100 %;
//! - [`vyrovnanie_filmu`] – jeho voľba Vypnuté · Automaticky · Vždy a poistka tepla;
//! - [`vykyv`] – kedy film vyrovnanie potrebuje (veľký výkyv hlasitosti, EBU R 128);
//! - [`merac_ladenia`] – merač ladenia (kruhový priemer a histogram odchýlok vrcholov, spoľahlivosť) (L5);
//! - [`uprava`] – úprava zvuku v prehrávaní: 432 Hz so zachovaním tempa, −18 LUFS, −1 dBTP ako `UpravaZvuku`
//!   prehrávania `orchidea-media` (rovnako dlhý blok, pevný predstih 250 ms);
//! - [`hudba`] – zvuk karty LÝRA v programe pre Windows: jeden zisk na skladbu, 432 Hz, obmedzovač a prechod medzi
//!   skladbami bez medzery;
//! - [`spektrum`] – 48 stĺpcov pre jej vizualizér;
//! - [`vizualizacia`] – údaje pre okno merača a vizualizér: 19 pásiem, krivka, hladiny, počítadlo zábleskov
//!   podľa ITU-R BT.1702 (L6, L7 – kreslí LÝRA).
//!
//! Všetko v plávajúcej čiarke `f32`, sínusy a kosínusy z [`orchidea_jadro::matematika`] – výsledok rovnaký na
//! všetkých strojoch. Žiadne vlákna, žiadna pamäť počas spracovania (tabuľky sa pripravia vopred).

pub mod fft;
pub mod film;
pub mod hlasitost;
pub mod hudba;
pub mod kanaly;
pub mod merac_ladenia;
pub mod obmedzovac;
pub mod prevzorkovanie;
pub mod retaz;
pub mod spektrum;
pub mod uprava;
pub mod vizualizacia;
pub mod vokoder;
pub mod vykyv;
pub mod vyrovnanie;
pub mod vyrovnanie_filmu;

#[cfg(test)]
mod skusky_vokodera;

/// Posun 440 → 432 Hz: pomer frekvencií 54/55 (−31,77 centu).
pub const POMER_432: f64 = 54.0 / 55.0;

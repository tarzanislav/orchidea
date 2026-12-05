//! **SBR – rozšírenie pásma pre HE-AAC** (prúd D, časť D4d). AAC jadro beží na polovičnej frekvencii; SBR z jeho
//! výstupu v doméne banky QMF vyrobí horné pásmo (kopírovanie pásiem nahor, obálka, šum, sínusovky) a syntéza QMF
//! dá dvojnásobnú vzorkovaciu frekvenciu.
//!
//! **Zdroje:** súkromný výťah A (`claude/sbr-vytah.md`) z ETSI ES 201 980 V1.2.2 (DRM-SBR, kap. 5.6 a príloha I),
//! ETSI TS 126 402 / 126 405, verejných ukážok opráv Amd 1/Cor 1 a pracovného textu MPEG (FPDAM 1); tabuľky
//! v [`crate::tabulky::sbr`]. Čo sa v DRM a MPEG líši, je pri kóde označené **[H]**, kým to nepotvrdí text MPEG
//! alebo FFmpeg ako rozhodca v CI.
//!
//! **Moduly:**
//! - [`prvok`] – SBR jedného prvku (SCE alebo CPE): hlavička, tabuľky pri resete, čítanie, dekvantizácia, kanály.
//! - [`qmf`] – banky QMF: analýza 32 pásiem, syntéza 64 pásiem (komplexné, „HQ“).
//! - [`varianty`] – prepínače miest, ktoré zdroj nerozhoduje jednoznačne (rozhodca ich skúša za behu).
//! - [`frekvencie`] – frekvenčné tabuľky (`k0`, `k2`, `fMaster`, vysoké, nízke, šumové), záplaty a obmedzovač.
//! - [`kanal`] – spracovanie jedného kanála v rámci: analýza → generátor → úprava → syntéza, zásobníky medzi rámcami.
//! - [`obalky`] – dekódovanie obálok a šumových prahov (rozdiely v čase a frekvencii) a dekvantizácia.
//! - [`generator`] – generátor HF: predikcia 2. rádu (kovariančná metóda), chirp podľa `invf_mode`, kopírovanie
//!   záplatami nahor.
//! - [`syntax`] – syntax MPEG-SBR (`sbr_extension_data`, hlavička, mriežka, obálky, šum, sínusovky) podľa N5203.
//! - [`uprava`] – úprava HF: mapovanie obálok, odhad súčasnej obálky, zisky, obmedzovač, zosilnenie, vyhladenie,
//!   šum a sínusovky.

pub mod frekvencie;
pub mod generator;
pub mod kanal;
pub mod obalky;
pub mod prvok;
pub mod qmf;
pub mod syntax;
pub mod uprava;
pub mod varianty;

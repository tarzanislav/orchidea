//! **Parametrické stereo (PS) – HE-AAC v2, základná úroveň** (prúd D, D4d). Z mono signálu SBR v doméne QMF urobí
//! stereo podľa parametrov rozdielu úrovní (IID) a koherencie (ICC) po pásmach. Zdroje: súkromný výťah A
//! (`claude/sbr-vytah.md` kap. 12) z 3GPP SP-040428 (návrh TS 26.401, kap. 8, prílohy 8.A a 8.B) s opravami
//! ISO/IEC 14496-3 Amd 2/Cor 1; tabuľky v [`crate::tabulky::ps`].
//!
//! Základná úroveň (príloha 8.A.4): vždy 20 stereo pásiem a hybridná banka 10/20, IPD/OPD sa ignorujú.
//!
//! **Moduly:**
//! - [`syntax`] – `ps_data` (hlavička, obálky, IID a ICC s rozdielmi v čase a frekvencii), stav medzi rámcami.
//! - [`hybrid`] – hybridná banka 10/20: pásma QMF 0–2 na 10 pod-pásiem (13-koeficientové filtre), syntéza súčtom.
//! - [`stereo`] – dekorelátor (všepriepustné filtre, oneskorenia, detekcia prechodov) a miešanie Ra/Rb.

pub mod hybrid;
pub mod stereo;
pub mod syntax;

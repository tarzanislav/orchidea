//! # LÝRA ako `libmpv.so.2` (F8)
//!
//! Vlastná náhrada knižnice libmpv pre aplikácie postavené na media_kit (Flutter): rovnaké klientske rozhranie C
//! (`client.h`, API 2.x) a vykresľovacie rozhranie (`render.h`, `render_gl.h`), pod ním však jadro prehrávania
//! LÝRA (`orchidea-media`, R5d), vlastná sieť (`orchidea-siet` – HTTP/HTTPS), hardvérový dekodér V4L2
//! (`sklenik-v4l2`), vlastné softvérové dekodéry HEVC a H.264 vlákna B (`softver`, H98 – dosky bez hardvérového
//! kodeku) a KRESLENIE (`sklenik-kreslenie` – snímka NV12 do rámca aplikácie cez OpenGL ES 2.0).
//! Žiadny kód mpv ani FFmpeg – len zdokumentované rozhranie (hlavičky a DOCS/man mpv, inventár #23).
//!
//! ```text
//! aplikácia (media_kit)
//!   │ mpv_create / set_option / initialize / observe / command_async / wait_event …   (abi – jediný unsafe)
//!   ▼
//! Klient (klient, prikazy): vlastnosti, udalosti, sledovanie, háčiky, zoznam skladieb
//!   │ žiadosti                                    ▲ stav (time-pos, eof-reached, track-list …)
//!   ▼                                             │
//! vlákno prehrávača (prehravac): kontajner → pakety R5a → DekoderVidea (V4L2 | softvér | skúšobný | bez obrazu)
//!   │ snímky                                      │ zvuk (zvuk): ALSA cez lyra-zvuk (hodiny zo zvuku), inak virtuálny
//!   ▼
//! VystupVidea (video): schránka snímky, video-out-params atomicky
//!   ▼
//! mpv_render_context_render (kreslenie): OpenGL ES 2.0 do FBO aplikácie alebo softvérovo do pamäte
//! ```
//!
//! Zostavenie: súbor `libmpv.so` s menom pre zavádzač `libmpv.so.2` (build.rs); do hybridu ide ako
//! `HYBRID/lyra/libmpv.so.2` (R426) so značkou verzie `ORCHIDEA-LYRA-VERZIA: …`.
//! Titulky ([`titulky`]): stopy kontajnera (text, ASS, PGS) a externé (`sub-add` – SRT, WebVTT, ASS/SSA),
//! `sub-text` pre aplikácie, ktoré kreslia samy (media_kit), a kreslenie do snímky písmom STONKA.
//! Záznam na štandardný chybový výstup: chyby, varovania a neznáme mená vlastností a príkazov vždy,
//! všetko s `LYRA_MPV_ZAZNAM=1`. Dekodér: voľba `lyra-dekoder` alebo premenná `LYRA_MPV_DEKODER` – `auto`
//! (predvolené: V4L2, ak krabička kodek vie – aj pri `hwdec=no` od aplikácie, chladný systém (H102); zlyhané
//! otvorenie V4L2 ešte 3 pokusy s odstupom; inak softvér pre HEVC a H.264, inak len čas), `v4l2` (len hardvér),
//! `sw` (len softvér – HEVC, H.264; H98), `skuska`
//! (skúšobné pruhy) alebo `prazdny` (len čas). Zvuk: výstup ALSA (`lyra-zvuk`, Linux 64-bit), virtuálny pri
//! `ao=null`, `aid=no`, `LYRA_ZVUK=virtualny` alebo keď výstup nejde – riadok záznamu `ao: zvuk: …` (vždy na
//! chybovom výstupe).

#![deny(unsafe_code)]

pub mod aac;
pub mod abi;
pub mod hodnota;
pub mod klient;
pub mod kreslenie;
pub mod prehravac;
pub mod prikazy;
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
pub mod softver;
pub mod titulky;
pub mod video;
pub mod vlastnosti;
pub mod zdroj;
mod zvuk;

pub use hodnota::{Chyba, Format, Hodnota};
pub use klient::{Klient, Udalost};

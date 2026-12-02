//! KRESLENIE – snímka videa NV12 do rámca (FBO) aplikácie cez OpenGL ES 2.0 (F8, 2. 12. 2026).
//!
//! Použije ju naša náhrada `libmpv.so.2` v hybride: súkromná aplikácia kreslí video cez vykresľovacie rozhranie
//! (OpenGL) – dá nám funkcie GL (`get_proc_address`) a rámec (FBO), my doň nakreslíme snímku z nášho dekodéra
//! (V4L2 – A6). Farby podľa ITU-R BT.601/BT.709 ([`farby`]), GL len jadro OpenGL ES 2.0 (vc4 na RPi 3 B+ viac
//! nevie). Žiadne cudzie knižnice – funkcie GL dodá aplikácia.

#![deny(unsafe_code)]

pub mod farby;
pub mod gl;

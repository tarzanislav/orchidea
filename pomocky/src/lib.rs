//! # Spoločné drobné pomôcky ORCHIDEE (H423)
//!
//! Jedna overená implementácia výpočtov, ktoré predtým mal každý balík vlastnú kópiu:
//!
//! | Modul | Obsah | Norma |
//! |---|---|---|
//! | [`crc32`] | kontrolný súčet CRC-32 (PNG, ZIP, GZIP, Ethernet), po ôsmich bajtoch naraz | ISO 3309, IEEE 802.3 |
//! | [`base64`] | kódovanie Base64 a Base64url – presné aj zhovievavé čítanie | RFC 4648 §4 a §5 |
//! | [`datum`] | dni od 1. 1. 1970 ↔ (rok, mesiac, deň) v gregoriánskom kalendári | ISO 8601, H. Hinnant |
//!
//! Balík nezávisí od žiadneho iného (vrstva 1), preto ho smie použiť každý balík pracovného priestoru.
//! Zhodu so staršími kópiami bit po bite overuje `tests/zhoda_so_starymi.rs`.

#![forbid(unsafe_code)]

pub mod base64;
pub mod crc32;
pub mod datum;

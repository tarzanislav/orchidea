//! Téma vzhľadu (Okvetie) a dizajnový systém ORCHIDEE – spoločný pre prehliadač a editor fotografií (Pohľad),
//! prehrávač médií LÝRA a obrazovku TV krabičky.
//!
//! - [`tema`] – témy vzhľadu ako výmenné sady farieb podľa úlohy (tmavá predvolená, svetlé „nie biele“,
//!   polotmavá, vysoký kontrast, čierna pre OLED),
//! - [`kontrast`] – kontrastný pomer podľa WCAG 2.2, meraný kódom pre každý pár text/pozadie každej témy,
//! - [`miery`] – mriežka 4 bodov, rozostupy, zaoblenia, výšky, typografická stupnica písma STONKA, čitateľnosť
//!   obrazovky na diaľku,
//! - [`hlasitost`] – ukazovateľ hlasitosti na TV, keď hlasitosť mení krabička (bez CEC),
//! - [`ikony`] – vlastné vektorové ikony na jednej mriežke s jednou hrúbkou ťahu,
//! - [`ikony_aplikacii`] – veľké ikony aplikácií, zdrojov a systému pre domovskú obrazovku TV krabičky,
//! - [`kreslic`] – kreslenie s vyhladením v mierke 100 % aj 200 % (HiDPI),
//! - [`napoveda`] – riadok nápovedy na TV: tlačidlá diaľkového ovládača nakreslené ako klávesy a krátky popis,
//! - [`prvky`] – ovládacie prvky a ich stavy (bežný, pod myšou, stlačený, zameraný, vypnutý),
//! - [`znak`] – znak ORCHIDEE (logo), tri návrhy kvetu orchidey na výber vlastníkom,
//! - [`ozdoby`] – H174: vianočné ozdoby (snehový rám, vetvička, sneh šetriča) pre vianočné varianty tém.
//!
//! Všetko vlastným kódom bez cudzích knižníc. Nová farba alebo rozmer patrí sem, nie do programu – jedna zmena
//! potom platí rovnako v celej suite.

#![deny(unsafe_code)]

pub mod hlasitost;
pub mod ikony;
pub mod ikony_aplikacii;
pub mod ikony_pocasia;
pub mod kontrast;
pub mod kreslic;
pub mod miery;
pub mod napoveda;
pub mod ozdoby;
pub mod prvky;
pub mod prvky_tv;
pub mod tema;
pub mod znak;

pub use ikony::Ikona;
pub use kreslic::Kreslic;
pub use orchidea_pismo::Farba;
pub use prvky::Stav;
pub use tema::{TEMY, Tema};

//! Kódy klávesov vstupných udalostí jadra Linux (evdev, `EV_KEY`) – číselné hodnoty rozhrania jadra
//! (rovnaké na všetkých architektúrach). Len klávesy, ktoré vrstva prekladu potrebuje.

pub const ESC: u16 = 1;
/// Rad číslic: kláves „1“ … „0“ sú kódy 2 … 11.
pub const K1: u16 = 2;
pub const K2: u16 = 3;
pub const K3: u16 = 4;
pub const K4: u16 = 5;
pub const K5: u16 = 6;
pub const K6: u16 = 7;
pub const K7: u16 = 8;
pub const K8: u16 = 9;
pub const K9: u16 = 10;
pub const K0: u16 = 11;
/// Kláves vpravo od „0“ (na americkej klávesnici „-“).
pub const MINUS: u16 = 12;
/// Druhý kláves vpravo od „0“, vedľa Backspace (na americkej klávesnici „=“).
pub const EQUAL: u16 = 13;
pub const BACKSPACE: u16 = 14;
pub const TAB: u16 = 15;
pub const Q: u16 = 16;
pub const W: u16 = 17;
pub const E: u16 = 18;
pub const R: u16 = 19;
pub const T: u16 = 20;
/// Kláves Y americkej klávesnice (na slovenskej a českej je na ňom Z).
pub const Y: u16 = 21;
pub const U: u16 = 22;
pub const I: u16 = 23;
pub const O: u16 = 24;
pub const P: u16 = 25;
/// Kláves vpravo od P (americká „[“).
pub const LEFTBRACE: u16 = 26;
/// Druhý kláves vpravo od P (americká „]“).
pub const RIGHTBRACE: u16 = 27;
pub const ENTER: u16 = 28;
pub const LEFTCTRL: u16 = 29;
pub const A: u16 = 30;
pub const S: u16 = 31;
pub const D: u16 = 32;
pub const F: u16 = 33;
pub const G: u16 = 34;
pub const H: u16 = 35;
pub const J: u16 = 36;
pub const K: u16 = 37;
pub const L: u16 = 38;
/// Kláves vpravo od L (americká „;“).
pub const SEMICOLON: u16 = 39;
/// Druhý kláves vpravo od L (americká „'“).
pub const APOSTROPHE: u16 = 40;
/// Kláves vľavo od „1“ (americká „`“).
pub const GRAVE: u16 = 41;
pub const LEFTSHIFT: u16 = 42;
/// Kláves nad Enter alebo vľavo od neho (americká „\“).
pub const BACKSLASH: u16 = 43;
/// Kláves Z americkej klávesnice (na slovenskej a českej je na ňom Y).
pub const Z: u16 = 44;
pub const X: u16 = 45;
pub const C: u16 = 46;
pub const V: u16 = 47;
pub const B: u16 = 48;
pub const N: u16 = 49;
pub const M: u16 = 50;
pub const COMMA: u16 = 51;
pub const DOT: u16 = 52;
/// Kláves vľavo od pravého Shiftu (americká „/“).
pub const SLASH: u16 = 53;
pub const RIGHTSHIFT: u16 = 54;
pub const KPASTERISK: u16 = 55;
pub const LEFTALT: u16 = 56;
pub const SPACE: u16 = 57;
pub const CAPSLOCK: u16 = 58;
pub const KP7: u16 = 71;
pub const KP8: u16 = 72;
pub const KP9: u16 = 73;
pub const KPMINUS: u16 = 74;
pub const KP4: u16 = 75;
pub const KP5: u16 = 76;
pub const KP6: u16 = 77;
pub const KPPLUS: u16 = 78;
pub const KP1: u16 = 79;
pub const KP2: u16 = 80;
pub const KP3: u16 = 81;
pub const KP0: u16 = 82;
pub const KPDOT: u16 = 83;
/// Kláves medzi ľavým Shiftom a Y/Z na európskych klávesniciach (ISO, 102. kláves).
pub const K102ND: u16 = 86;
pub const KPENTER: u16 = 96;
pub const RIGHTCTRL: u16 = 97;
pub const KPSLASH: u16 = 98;
/// Pravý Alt – na slovenskej a českej klávesnici AltGr.
pub const RIGHTALT: u16 = 100;
pub const HOME: u16 = 102;
pub const UP: u16 = 103;
pub const PAGEUP: u16 = 104;
pub const LEFT: u16 = 105;
pub const RIGHT: u16 = 106;
pub const END: u16 = 107;
pub const DOWN: u16 = 108;
pub const PAGEDOWN: u16 = 109;
pub const DELETE: u16 = 111;

/// Hodnota udalosti `EV_KEY`: pustený kláves.
pub const PUSTENY: i32 = 0;
/// Hodnota udalosti `EV_KEY`: stlačený kláves.
pub const STLACENY: i32 = 1;
/// Hodnota udalosti `EV_KEY`: opakovanie podržaného klávesu.
pub const OPAKOVANY: i32 = 2;

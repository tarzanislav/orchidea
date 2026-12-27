//! **Klávesnica PC ako diaľkový ovládač** (H469) – kódy virtuálnych klávesov Windows (`VK_*`, WinUser.h) →
//! tlačidlá obrazoviek TV ([`Kluc`]). Prenosné (bez volaní systému), aby sa dalo skúšať na Linuxe.
//!
//! | kláves | tlačidlo |
//! |---|---|
//! | šípky | ▲ ▼ ◀ ▶ |
//! | Enter | OK (pri písaní potvrdí pole) |
//! | Esc, Backspace | Späť (pri písaní Backspace maže znak) |
//! | Home | Domov IPTV (Živá TV); pri písaní a s Ctrl prvá položka |
//! | End | posledná položka |
//! | Page Up / Page Down | o stranu |
//! | Tab, kláves ponuky | ☰ Ponuka (obľúbené, možnosti) |
//! | písmená, číslice | písanie do poľa; inde skok na písmeno |

use orchidea_tv::Kluc;

pub const VK_BACK: u32 = 0x08;
pub const VK_TAB: u32 = 0x09;
pub const VK_RETURN: u32 = 0x0D;
pub const VK_ESCAPE: u32 = 0x1B;
pub const VK_PRIOR: u32 = 0x21;
pub const VK_NEXT: u32 = 0x22;
pub const VK_END: u32 = 0x23;
pub const VK_HOME: u32 = 0x24;
pub const VK_LEFT: u32 = 0x25;
pub const VK_UP: u32 = 0x26;
pub const VK_RIGHT: u32 = 0x27;
pub const VK_DOWN: u32 = 0x28;
pub const VK_DELETE: u32 = 0x2E;
pub const VK_APPS: u32 = 0x5D;
pub const VK_F11: u32 = 0x7A;

/// Tlačidlá pre stlačený kláves (`WM_KEYDOWN`); prázdne = kláves rieši okno (F11) alebo príde ako znak
/// (`WM_CHAR` → [`kluc_zo_znaku`]). `pise` = obrazovka práve píše text.
pub fn z_klavesu(vk: u32, pise: bool, ctrl: bool) -> Vec<Kluc> {
    let k = match vk {
        VK_UP => Kluc::Hore,
        VK_DOWN => Kluc::Dole,
        VK_LEFT => Kluc::Vlavo,
        VK_RIGHT => Kluc::Vpravo,
        // pri písaní Enter potvrdí pole (zameranie na Potvrdiť a OK), nie kláves obrazovkovej klávesnice
        VK_RETURN if pise => return vec![Kluc::Koniec, Kluc::Ok],
        VK_RETURN => Kluc::Ok,
        VK_ESCAPE => Kluc::Spat,
        VK_BACK | VK_DELETE if pise => Kluc::Zmaz,
        VK_BACK => Kluc::Spat,
        VK_HOME if pise || ctrl => Kluc::Zaciatok,
        VK_HOME => Kluc::Domov,
        VK_END => Kluc::Koniec,
        VK_PRIOR => Kluc::StranaHore,
        VK_NEXT => Kluc::StranaDole,
        VK_TAB | VK_APPS => Kluc::Ponuka,
        _ => return Vec::new(),
    };
    vec![k]
}

/// Napísaný znak (`WM_CHAR`) → [`Kluc::Znak`]; riadiace znaky (Enter, Backspace, Tab, Esc) nie – tie prídu ako
/// klávesy.
pub fn kluc_zo_znaku(c: char) -> Option<Kluc> {
    (!c.is_control()).then_some(Kluc::Znak(c))
}

/// Text zo schránky (Ctrl+V) → znaky do poľa (bez riadiacich znakov, najviac 500).
pub fn znaky_zo_schranky(t: &str) -> Vec<Kluc> {
    t.chars().filter(|c| !c.is_control()).take(500).map(Kluc::Znak).collect()
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn ovladac_z_klavesnice() {
        assert_eq!(z_klavesu(VK_UP, false, false), [Kluc::Hore]);
        assert_eq!(z_klavesu(VK_RETURN, false, false), [Kluc::Ok]);
        assert_eq!(z_klavesu(VK_RETURN, true, false), [Kluc::Koniec, Kluc::Ok]);
        assert_eq!(z_klavesu(VK_BACK, false, false), [Kluc::Spat]);
        assert_eq!(z_klavesu(VK_BACK, true, false), [Kluc::Zmaz]);
        assert_eq!(z_klavesu(VK_ESCAPE, true, false), [Kluc::Spat]);
        assert_eq!(z_klavesu(VK_HOME, false, false), [Kluc::Domov]);
        assert_eq!(z_klavesu(VK_HOME, false, true), [Kluc::Zaciatok]);
        assert_eq!(z_klavesu(VK_NEXT, false, false), [Kluc::StranaDole]);
        assert_eq!(z_klavesu(VK_TAB, false, false), [Kluc::Ponuka]);
        assert!(z_klavesu(VK_F11, false, false).is_empty());
        assert_eq!(kluc_zo_znaku('á'), Some(Kluc::Znak('á')));
        assert_eq!(kluc_zo_znaku('\r'), None);
        assert_eq!(znaky_zo_schranky("ab\r\n"), [Kluc::Znak('a'), Kluc::Znak('b')]);
    }
}

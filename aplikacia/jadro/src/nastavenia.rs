//! Nastavenia aplikácie bez tajomstiev (`aplikacia.txt`, riadky `kľúč=hodnota`): jazyk prostredia a voľba ľavého
//! menu (ikony s názvami / len ikony). Neznáme riadky sa pri zápise zachovajú (novšia verzia aplikácie).

use orchidea_lokalizacia::Jazyk;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nastavenia {
    pub jazyk: Jazyk,
    /// ľavé menu s názvami (`true`) alebo len ikony
    pub menu_s_nazvami: bool,
    /// riadky, ktorým táto verzia nerozumie – zapíšu sa späť bez zmeny
    ine: Vec<String>,
}

impl Default for Nastavenia {
    fn default() -> Self {
        // čeština predvolená ako na TV (vlastník 28. 11. 2026); menu s názvami – na počítači je miesta dosť
        Nastavenia { jazyk: Jazyk::default(), menu_s_nazvami: true, ine: Vec::new() }
    }
}

impl Nastavenia {
    /// Z textu súboru; chybný riadok sa preskočí (predvolená hodnota).
    pub fn rozober(t: &str) -> Nastavenia {
        let mut n = Nastavenia::default();
        for r in t.lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#')) {
            match r.split_once('=') {
                Some(("jazyk", h)) => n.jazyk = Jazyk::z_kodu(h).unwrap_or(n.jazyk),
                Some(("menu_nazvy", h)) => n.menu_s_nazvami = h.trim() != "0",
                _ => n.ine.push(r.to_string()),
            }
        }
        n
    }

    /// Text súboru.
    pub fn zapis(&self) -> String {
        let mut t = String::from(
            "# Orchidea – nastavenia aplikácie (heslá a tokeny sú v súboroch *.bin, šifrované)\n",
        );
        t.push_str(&format!("jazyk={}\n", self.jazyk.kod()));
        t.push_str(&format!("menu_nazvy={}\n", u8::from(self.menu_s_nazvami)));
        for r in &self.ine {
            t.push_str(r);
            t.push('\n');
        }
        t
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn zapis_a_rozbor() {
        let n = Nastavenia { jazyk: Jazyk::Sk, menu_s_nazvami: false, ine: Vec::new() };
        assert_eq!(Nastavenia::rozober(&n.zapis()), n);
        let s = Nastavenia::rozober("jazyk=xx\nbuduce=1\n\nmenu_nazvy=1\n");
        assert_eq!(s.jazyk, Jazyk::Cs);
        assert!(s.menu_s_nazvami);
        assert!(s.zapis().contains("buduce=1\n"), "neznámy riadok sa stratil");
        assert_eq!(Nastavenia::rozober(""), Nastavenia::default());
    }
}

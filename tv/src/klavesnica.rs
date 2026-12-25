//! **H420 – spoločné rozloženie klávesnice** pre fyzickú USB klávesnicu aj obrazovkovú klávesnicu (Kinovňa,
//! zadanie textu). Jeden stav: povolené rozloženia (Nastavenia → Jazyk a oblasť → Rozloženie klávesnice) a aktívne
//! rozloženie, ktoré prepne ľavý Alt + ľavý Shift na USB klávesnici aj kláves 🌐 na obrazovke – obe klávesnice tak
//! vždy píšu rovnakým rozložením (SK, CZ, EN).
//!
//! Stav drží vlákno obrazovky (Domov kreslí a vybavuje klávesy v jednom vlákne – `thread_local`); skúšky v iných
//! vláknach majú každá svoj stav. Kým hostiteľ zoznam nenastaví ([`nastav_povolene`]), platí predvolený podľa
//! jazyka rozhrania (`Rozlozenie::predvolene`: cs → CZ, EN; sk → SK, EN; en → EN).
//!
//! Preklad klávesu na znak robí `orchidea_lokalizacia::klavesnica::Klavesnica` (H414); stav modifikátorov
//! (Shift, AltGr, Caps Lock) posiela s každým stlačením správca systému ([`stlac`]).

use crate::texty::Jazyk;
use orchidea_lokalizacia::klavesnica::{Klavesnica, Modifikatory, Rozlozenie, Udalost};
use std::cell::RefCell;

/// **H420:** voľby riadka Nastavení „Rozloženie klávesnice“ – prvé rozloženie je aktívne po štarte, ďalšie sa
/// prepínajú (Alt + Shift, 🌐). Zoznam z karty, ktorý tu nie je, sa ukáže ako ďalšia voľba (nestratí sa).
pub const VOLBY: [&[Rozlozenie]; 7] = [
    &[Rozlozenie::Sk, Rozlozenie::En],
    &[Rozlozenie::Cz, Rozlozenie::En],
    &[Rozlozenie::En],
    &[Rozlozenie::Sk],
    &[Rozlozenie::Cz],
    &[Rozlozenie::Sk, Rozlozenie::Cz, Rozlozenie::En],
    &[Rozlozenie::Cz, Rozlozenie::Sk, Rozlozenie::En],
];

/// **H420:** zoznam povolených rozložení ako hodnota, ktorá sa dá kopírovať (príkaz Nastavení hostiteľovi) – každé
/// rozloženie najviac raz, teda najviac [`Rozlozenie::VSETKY`]`.len()` položiek.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoznamRozlozeni {
    r: [Rozlozenie; 3],
    n: u8,
}

impl ZoznamRozlozeni {
    /// Zo zoznamu – opakovania vynechá; prázdny ostane prázdny (= predvolený podľa jazyka).
    pub fn novy(zoznam: &[Rozlozenie]) -> ZoznamRozlozeni {
        let mut z = ZoznamRozlozeni { r: [Rozlozenie::En; 3], n: 0 };
        for &x in zoznam {
            if !z.ako_zoznam().contains(&x) && usize::from(z.n) < z.r.len() {
                z.r[usize::from(z.n)] = x;
                z.n += 1;
            }
        }
        z
    }

    pub fn ako_zoznam(&self) -> &[Rozlozenie] {
        &self.r[..usize::from(self.n)]
    }
}

thread_local! {
    /// `None` = hostiteľ zoznam nenastavil – platí predvolený podľa jazyka (vytvorí sa pri prvom použití).
    static STAV: RefCell<Option<Klavesnica>> = const { RefCell::new(None) };
}

fn s_klavesnicou<T>(jazyk: Jazyk, f: impl FnOnce(&mut Klavesnica) -> T) -> T {
    STAV.with(|s| {
        let mut s = s.borrow_mut();
        f(s.get_or_insert_with(|| Klavesnica::new(&Rozlozenie::predvolene(jazyk))))
    })
}

/// Nastaví povolené rozloženia (z nastavení). Aktívne ostane, ak je v novom zozname; inak prvé zo zoznamu.
/// Prázdny zoznam = predvolený podľa jazyka.
pub fn nastav_povolene(zoznam: &[Rozlozenie], jazyk: Jazyk) {
    let zoznam = if zoznam.is_empty() { Rozlozenie::predvolene(jazyk) } else { zoznam.to_vec() };
    STAV.with(|s| {
        let mut s = s.borrow_mut();
        let aktivne = s.as_ref().map(Klavesnica::rozlozenie);
        let mut k = Klavesnica::new(&zoznam);
        if let Some(r) = aktivne.filter(|r| k.povolene().contains(r)) {
            k.nastav_rozlozenie(r);
        }
        *s = Some(k);
    });
}

/// Zabudne nastavený zoznam (skúšky; po zmene jazyka bez vlastného zoznamu platí predvolený nového jazyka).
pub fn zabudni() {
    STAV.with(|s| *s.borrow_mut() = None);
}

/// Povolené rozloženia v poradí prepínania.
pub fn povolene(jazyk: Jazyk) -> Vec<Rozlozenie> {
    s_klavesnicou(jazyk, |k| k.povolene().to_vec())
}

/// Aktívne rozloženie (obrazovková klávesnica: EN = QWERTY, SK a CZ = QWERTZ; skratka na medzerníku).
pub fn rozlozenie(jazyk: Jazyk) -> Rozlozenie {
    s_klavesnicou(jazyk, |k| k.rozlozenie())
}

/// Kláves 🌐: ďalšie povolené rozloženie (dookola); vráti nové.
pub fn dalsie_rozlozenie(jazyk: Jazyk) -> Rozlozenie {
    s_klavesnicou(jazyk, Klavesnica::dalsie_rozlozenie)
}

/// Stlačenie klávesu USB klávesnice (kód evdev) so stavom modifikátorov pred ním (od správcu systému) – znak,
/// akcia, čakajúce znamienko, prepnutie rozloženia (ľavý Alt + ľavý Shift) alebo nič.
pub fn stlac(kod: u16, modifikatory: Modifikatory, jazyk: Jazyk) -> Option<Udalost> {
    s_klavesnicou(jazyk, |k| k.stlac(kod, modifikatory))
}

/// Zruší čakajúce znamienko mŕtveho klávesu (pole stratilo zameranie).
pub fn zrus(jazyk: Jazyk) {
    s_klavesnicou(jazyk, Klavesnica::zrus);
}

/// Je to rozloženie QWERTY (anglické)? Inak QWERTZ (slovenské, české).
pub fn qwerty(r: Rozlozenie) -> bool {
    r == Rozlozenie::En
}

/// Text voľby zoznamu rozložení v jazyku rozhrania („Slovenské + anglické“ – ako Kalendár mien).
pub fn text_zoznamu(j: Jazyk, zoznam: &[Rozlozenie]) -> String {
    let t = zoznam
        .iter()
        .map(|r| {
            crate::texty::text(
                j,
                match r {
                    Rozlozenie::Sk => "nastavenia.klavesnica.sk",
                    Rozlozenie::Cz => "nastavenia.klavesnica.cz",
                    Rozlozenie::En => "nastavenia.klavesnica.en",
                },
            )
        })
        .collect::<Vec<_>>()
        .join(" + ");
    let mut z = t.chars();
    z.next().map_or_else(String::new, |p| p.to_uppercase().chain(z).collect())
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn predvolene_podla_jazyka_a_prepinanie() {
        zabudni();
        assert_eq!(rozlozenie(Jazyk::Sk), Rozlozenie::Sk);
        assert_eq!(povolene(Jazyk::Sk), vec![Rozlozenie::Sk, Rozlozenie::En]);
        assert_eq!(dalsie_rozlozenie(Jazyk::Sk), Rozlozenie::En);
        assert_eq!(dalsie_rozlozenie(Jazyk::Sk), Rozlozenie::Sk, "dookola");
        // nastavený zoznam – aktívne ostane, ak je v ňom
        dalsie_rozlozenie(Jazyk::Sk);
        nastav_povolene(&[Rozlozenie::Cz, Rozlozenie::En], Jazyk::Sk);
        assert_eq!(rozlozenie(Jazyk::Sk), Rozlozenie::En, "EN ostalo aktívne");
        nastav_povolene(&[Rozlozenie::Cz], Jazyk::Sk);
        assert_eq!(rozlozenie(Jazyk::Sk), Rozlozenie::Cz);
        assert_eq!(dalsie_rozlozenie(Jazyk::Sk), Rozlozenie::Cz, "jediné rozloženie");
        nastav_povolene(&[], Jazyk::En);
        assert_eq!(povolene(Jazyk::Sk), vec![Rozlozenie::En], "prázdny = podľa jazyka");
        zabudni();
        assert_eq!(rozlozenie(Jazyk::Cs), Rozlozenie::Cz);
        zabudni();
    }

    #[test]
    fn fyzicka_a_obrazovkova_maju_jeden_stav() {
        use orchidea_lokalizacia::klavesnica::kody;
        zabudni();
        let m = Modifikatory::default();
        assert_eq!(stlac(kody::Y, m, Jazyk::Sk), Some(Udalost::Znak('z')), "SK QWERTZ");
        // 🌐 na obrazovke → USB klávesnica píše anglicky
        dalsie_rozlozenie(Jazyk::Sk);
        assert_eq!(stlac(kody::Y, m, Jazyk::Sk), Some(Udalost::Znak('y')));
        // ľavý Alt + ľavý Shift na USB → obrazovka ukáže SK
        assert_eq!(
            stlac(kody::LEFTSHIFT, Modifikatory(Modifikatory::ALT_L), Jazyk::Sk),
            Some(Udalost::PrepniRozlozenie(Rozlozenie::Sk))
        );
        assert_eq!(rozlozenie(Jazyk::Sk), Rozlozenie::Sk);
        assert!(!qwerty(rozlozenie(Jazyk::Sk)));
        zabudni();
    }

    #[test]
    fn volby_a_texty() {
        assert!(VOLBY.iter().all(|v| !v.is_empty()));
        for j in Jazyk::VSETKY {
            for v in VOLBY {
                assert!(!text_zoznamu(j, v).contains("nastavenia."), "{j:?} {v:?}");
            }
        }
        assert_eq!(text_zoznamu(Jazyk::Sk, &[Rozlozenie::Sk, Rozlozenie::En]), "Slovenské + anglické");
        assert_eq!(text_zoznamu(Jazyk::En, &[Rozlozenie::Cz]), "Czech");
        let z = ZoznamRozlozeni::novy(&[Rozlozenie::En, Rozlozenie::Sk, Rozlozenie::En, Rozlozenie::Cz]);
        assert_eq!(z.ako_zoznam(), &[Rozlozenie::En, Rozlozenie::Sk, Rozlozenie::Cz]);
        assert!(ZoznamRozlozeni::novy(&[]).ako_zoznam().is_empty());
    }
}

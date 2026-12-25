//! Skúšky vrstvy prekladu klávesov (H414).

use super::kody::*;
use super::*;
use std::collections::BTreeSet;

/// Stlačí a pustí kláves, vráti udalosť stlačenia.
fn stlac(k: &mut Klavesnica, kod: u16) -> Option<Udalost> {
    let u = k.spracuj(kod, STLACENY);
    assert_eq!(k.spracuj(kod, PUSTENY), None, "pustenie klávesu {kod} nič nevracia");
    u
}

/// Stlačí kláves pri držaných modifikátoroch.
fn s_drzanim(k: &mut Klavesnica, modifikatory: &[u16], kod: u16) -> Option<Udalost> {
    for &m in modifikatory {
        k.spracuj(m, STLACENY);
    }
    let u = stlac(k, kod);
    for &m in modifikatory.iter().rev() {
        k.spracuj(m, PUSTENY);
    }
    u
}

/// Text z postupnosti klávesov pri držaných modifikátoroch.
fn text(k: &mut Klavesnica, modifikatory: &[u16], kody: &[u16]) -> String {
    kody.iter().filter_map(|&kod| s_drzanim(k, modifikatory, kod)).filter_map(|u| u.text()).collect()
}

const RAD_CISLIC: [u16; 10] = [K1, K2, K3, K4, K5, K6, K7, K8, K9, K0];
const RAD_HORE: [u16; 10] = [Q, W, E, R, T, Y, U, I, O, P];
const RAD_STRED: [u16; 9] = [A, S, D, F, G, H, J, K, L];
const RAD_DOLE: [u16; 7] = [Z, X, C, V, B, N, M];
/// Klávesy okrem písmen a číslic, ktoré píšu.
const OSTATNE: [u16; 12] =
    [GRAVE, MINUS, EQUAL, LEFTBRACE, RIGHTBRACE, SEMICOLON, APOSTROPHE, BACKSLASH, K102ND, COMMA, DOT, SLASH];

fn kl(r: Rozlozenie) -> Klavesnica {
    Klavesnica::new(&[r])
}

/// Kód klávesu s daným písmenom v rozložení.
fn kod_pismena(r: Rozlozenie, p: char) -> u16 {
    (0..=255u16).find(|&k| tabulky::pismeno(r, k) == Some(p)).expect("písmeno je v rozložení")
}

#[test]
fn rady_pismen_bez_shiftu_a_so_shiftom() {
    for (r, hore, dole) in [
        (Rozlozenie::Sk, "qwertzuiop", "yxcvbnm"),
        (Rozlozenie::Cz, "qwertzuiop", "yxcvbnm"),
        (Rozlozenie::En, "qwertyuiop", "zxcvbnm"),
    ] {
        let mut k = kl(r);
        assert_eq!(text(&mut k, &[], &RAD_HORE), hore, "{r:?}");
        assert_eq!(text(&mut k, &[], &RAD_STRED), "asdfghjkl", "{r:?}");
        assert_eq!(text(&mut k, &[], &RAD_DOLE), dole, "{r:?}");
        assert_eq!(text(&mut k, &[LEFTSHIFT], &RAD_HORE), hore.to_uppercase(), "{r:?}");
        assert_eq!(text(&mut k, &[RIGHTSHIFT], &RAD_STRED), "ASDFGHJKL", "{r:?}");
        assert_eq!(text(&mut k, &[LEFTSHIFT], &RAD_DOLE), dole.to_uppercase(), "{r:?}");
        assert_eq!(stlac(&mut k, SPACE), Some(Udalost::Znak(' ')));
    }
}

#[test]
fn rad_cislic() {
    for (r, zaklad, shift) in [
        (Rozlozenie::Sk, "+ľščťžýáíé", "1234567890"),
        (Rozlozenie::Cz, "+ěščřžýáíé", "1234567890"),
        (Rozlozenie::En, "1234567890", "!@#$%^&*()"),
    ] {
        let mut k = kl(r);
        assert_eq!(text(&mut k, &[], &RAD_CISLIC), zaklad, "{r:?}");
        assert_eq!(text(&mut k, &[LEFTSHIFT], &RAD_CISLIC), shift, "{r:?}");
    }
}

#[test]
fn ostatne_klavesy() {
    // mŕtve klávesy (EQUAL v SK a CZ, BACKSLASH v CZ) nič nenapíšu, vrátia Udalost::Mrtvy
    for (r, zaklad, shift) in [
        (Rozlozenie::Sk, ";=úäô§ň&,.-", "°%/(\"!)*?:_"),
        (Rozlozenie::Cz, ";=ú)ů§\\,.-", "°%/(\"!'|?:_"),
        (Rozlozenie::En, "`-=[];'\\\\,./", "~_+{}:\"||<>?"),
    ] {
        let mut k = kl(r);
        let mut t = String::new();
        for kod in OSTATNE {
            match stlac(&mut k, kod) {
                Some(Udalost::Znak(c)) => t.push(c),
                Some(Udalost::Mrtvy(_)) => assert_eq!(stlac(&mut k, ESC), None, "Esc zruší znamienko"),
                u => panic!("{r:?} kód {kod}: {u:?}"),
            }
        }
        assert_eq!(t, zaklad, "{r:?}");
        let mut t = String::new();
        for kod in OSTATNE {
            match s_drzanim(&mut k, &[LEFTSHIFT], kod) {
                Some(Udalost::Znak(c)) => t.push(c),
                Some(Udalost::Mrtvy(_)) => assert_eq!(stlac(&mut k, ESC), None),
                u => panic!("{r:?} Shift + kód {kod}: {u:?}"),
            }
        }
        assert_eq!(t, shift, "{r:?}");
    }
    let mut k = kl(Rozlozenie::Sk);
    assert_eq!(stlac(&mut k, EQUAL), Some(Udalost::Mrtvy(Mrtvy::Dlzen)));
    assert_eq!(k.cakajuci_mrtvy(), Some(Mrtvy::Dlzen));
    stlac(&mut k, ESC);
    assert_eq!(s_drzanim(&mut k, &[LEFTSHIFT], EQUAL), Some(Udalost::Mrtvy(Mrtvy::Makcen)));
    let mut k = kl(Rozlozenie::Cz);
    assert_eq!(stlac(&mut k, BACKSLASH), Some(Udalost::Mrtvy(Mrtvy::DveBodky)));
}

#[test]
fn caps_lock() {
    let mut k = kl(Rozlozenie::Sk);
    stlac(&mut k, CAPSLOCK);
    assert!(k.caps_lock());
    assert_eq!(text(&mut k, &[], &RAD_HORE), "QWERTZUIOP");
    assert_eq!(text(&mut k, &[LEFTSHIFT], &RAD_STRED), "asdfghjkl", "Caps Lock + Shift = malé");
    // rad číslic: Caps Lock dá veľké písmená, Shift číslice
    assert_eq!(text(&mut k, &[], &RAD_CISLIC), "+ĽŠČŤŽÝÁÍÉ");
    assert_eq!(text(&mut k, &[LEFTSHIFT], &RAD_CISLIC), "1234567890");
    assert_eq!(text(&mut k, &[], &[LEFTBRACE, RIGHTBRACE, SEMICOLON, BACKSLASH, APOSTROPHE]), "ÚÄÔŇ§");
    assert_eq!(text(&mut k, &[LEFTSHIFT], &[LEFTBRACE, RIGHTBRACE, SEMICOLON, BACKSLASH]), "/(\")");
    // AltGr Caps Lock nemení
    assert_eq!(text(&mut k, &[RIGHTALT], &[V, E]), "@€");
    // opakovanie klávesu Caps Lock (podržanie) neprepína
    k.spracuj(CAPSLOCK, STLACENY);
    k.spracuj(CAPSLOCK, OPAKOVANY);
    k.spracuj(CAPSLOCK, OPAKOVANY);
    k.spracuj(CAPSLOCK, PUSTENY);
    assert!(!k.caps_lock());
    assert_eq!(text(&mut k, &[], &RAD_HORE), "qwertzuiop");

    let mut k = kl(Rozlozenie::Cz);
    stlac(&mut k, CAPSLOCK);
    assert_eq!(text(&mut k, &[], &RAD_CISLIC), "+ĚŠČŘŽÝÁÍÉ");
    assert_eq!(text(&mut k, &[], &[LEFTBRACE, SEMICOLON]), "ÚŮ");

    let mut k = kl(Rozlozenie::En);
    stlac(&mut k, CAPSLOCK);
    assert_eq!(text(&mut k, &[], &RAD_DOLE), "ZXCVBNM");
    assert_eq!(text(&mut k, &[], &RAD_CISLIC), "1234567890", "Caps Lock číslice nemení");
    assert_eq!(text(&mut k, &[LEFTSHIFT], &RAD_CISLIC), "!@#$%^&*()");
}

/// Mŕtvy kláves (stlačený s modifikátormi) + každé spojiteľné písmeno, malé aj veľké.
fn over_mrtvy(r: Rozlozenie, modifikatory: &[u16], kod: u16, m: Mrtvy) {
    let mut k = kl(r);
    for p in m.pismena() {
        let ocakavane = m.zloz(p).expect("písmeno z tabuľky sa spojí");
        assert_eq!(s_drzanim(&mut k, modifikatory, kod), Some(Udalost::Mrtvy(m)), "{r:?} {m:?}");
        assert_eq!(stlac(&mut k, kod_pismena(r, p)), Some(Udalost::Znak(ocakavane)), "{r:?} {m:?} + {p}");
        assert_eq!(s_drzanim(&mut k, modifikatory, kod), Some(Udalost::Mrtvy(m)));
        let velke = s_drzanim(&mut k, &[LEFTSHIFT], kod_pismena(r, p));
        assert_eq!(velke, Some(Udalost::Znak(mrtve::velke(ocakavane))), "{r:?} {m:?} + veľké {p}");
        assert_eq!(k.cakajuci_mrtvy(), None);
    }
    // znamienko + medzera = samotné znamienko
    s_drzanim(&mut k, modifikatory, kod);
    assert_eq!(stlac(&mut k, SPACE), Some(Udalost::Znak(m.znak())), "{r:?} {m:?} + medzera");
    // znamienko + nespojiteľné písmeno = oba znaky
    let nespojitelne = ('a'..='z').find(|&c| m.zloz(c).is_none()).expect("nejaké písmeno sa nespojí");
    s_drzanim(&mut k, modifikatory, kod);
    assert_eq!(
        stlac(&mut k, kod_pismena(r, nespojitelne)),
        Some(Udalost::DvaZnaky(m.znak(), nespojitelne)),
        "{r:?} {m:?} + {nespojitelne}"
    );
}

#[test]
fn makcen_a_dlzen_so_vsetkymi_pismenami() {
    for r in [Rozlozenie::Sk, Rozlozenie::Cz] {
        over_mrtvy(r, &[], EQUAL, Mrtvy::Dlzen);
        over_mrtvy(r, &[LEFTSHIFT], EQUAL, Mrtvy::Makcen);
        over_mrtvy(r, &[RIGHTSHIFT], EQUAL, Mrtvy::Makcen);
    }
    let m = Mrtvy::Makcen;
    let spojene: String =
        ['c', 'd', 'e', 'l', 'n', 'r', 's', 't', 'z'].iter().filter_map(|&c| m.zloz(c)).collect();
    assert_eq!(spojene, "čďěľňřšťž");
    let d = Mrtvy::Dlzen;
    let spojene: String =
        ['a', 'e', 'i', 'o', 'u', 'y', 'l', 'r'].iter().filter_map(|&c| d.zloz(c)).collect();
    assert_eq!(spojene, "áéíóúýĺŕ");
    assert_eq!(m.zloz('L'), Some('Ľ'));
    assert_eq!(m.zloz('D'), Some('Ď'));
    assert_eq!(d.zloz('Y'), Some('Ý'));
    assert_eq!(Mrtvy::Kruzok.zloz('U'), Some('Ů'));
    assert_eq!(Mrtvy::Vokan.zloz('o'), Some('ô'));
    assert_eq!(Mrtvy::DveBodky.zloz('a'), Some('ä'));
    assert_eq!(m.zloz('1'), None);
}

#[test]
fn mrtve_klavesy_s_altgr() {
    let altgr = [
        (K2, Mrtvy::Makcen),
        (K3, Mrtvy::Vokan),
        (K4, Mrtvy::Obluk),
        (K5, Mrtvy::Kruzok),
        (K6, Mrtvy::Chvostik),
        (K8, Mrtvy::Bodka),
        (K9, Mrtvy::Dlzen),
        (K0, Mrtvy::DvojityDlzen),
        (MINUS, Mrtvy::DveBodky),
        (EQUAL, Mrtvy::Cedila),
    ];
    for r in [Rozlozenie::Sk, Rozlozenie::Cz] {
        for (kod, m) in altgr {
            over_mrtvy(r, &[RIGHTALT], kod, m);
            over_mrtvy(r, &[LEFTCTRL, LEFTALT], kod, m);
        }
    }
    // české dve bodky bez AltGr (kláves nad Enter)
    over_mrtvy(Rozlozenie::Cz, &[], BACKSLASH, Mrtvy::DveBodky);
    // všetky znamienka sú v rozložení SK aj CZ
    for m in Mrtvy::VSETKY {
        assert!(m == Mrtvy::Makcen || m == Mrtvy::Dlzen || altgr.iter().any(|&(_, a)| a == m), "{m:?}");
    }
}

#[test]
fn mrtvy_kluc_specialne_pripady() {
    let mut k = kl(Rozlozenie::Sk);
    // rovnaké znamienko dvakrát = samotné znamienko
    stlac(&mut k, EQUAL);
    assert_eq!(stlac(&mut k, EQUAL), Some(Udalost::Znak('´')));
    assert_eq!(k.cakajuci_mrtvy(), None);
    // iné znamienko: prvé sa napíše, druhé čaká
    stlac(&mut k, EQUAL);
    assert_eq!(s_drzanim(&mut k, &[LEFTSHIFT], EQUAL), Some(Udalost::Znak('´')));
    assert_eq!(stlac(&mut k, C), Some(Udalost::Znak('č')));
    // znamienko + číslica (Shift na rade číslic) = oba znaky
    stlac(&mut k, EQUAL);
    assert_eq!(s_drzanim(&mut k, &[LEFTSHIFT], K1), Some(Udalost::DvaZnaky('´', '1')));
    assert_eq!(Udalost::DvaZnaky('´', '1').text().as_deref(), Some("´1"));
    // znamienko + písmeno s mäkčeňom na klávese (ľ) = oba znaky
    stlac(&mut k, EQUAL);
    assert_eq!(stlac(&mut k, K2), Some(Udalost::DvaZnaky('´', 'ľ')));
    // Backspace a Esc len zrušia znamienko
    stlac(&mut k, EQUAL);
    assert_eq!(stlac(&mut k, BACKSPACE), None);
    assert_eq!(stlac(&mut k, A), Some(Udalost::Znak('a')));
    // iná akcia znamienko zruší a vykoná sa
    stlac(&mut k, EQUAL);
    assert_eq!(stlac(&mut k, LEFT), Some(Udalost::Akcia(Akcia::Vlavo)));
    assert_eq!(stlac(&mut k, A), Some(Udalost::Znak('a')));
    // Caps Lock: znamienko + veľké písmeno
    stlac(&mut k, CAPSLOCK);
    stlac(&mut k, EQUAL);
    assert_eq!(stlac(&mut k, A), Some(Udalost::Znak('Á')));
    s_drzanim(&mut k, &[LEFTSHIFT], EQUAL);
    assert_eq!(stlac(&mut k, kod_pismena(Rozlozenie::Sk, 'z')), Some(Udalost::Znak('Ž')));
    // pustenie a opakovanie mŕtveho klávesu nič neprepíše
    stlac(&mut k, CAPSLOCK);
    k.spracuj(EQUAL, STLACENY);
    assert_eq!(k.spracuj(EQUAL, PUSTENY), None);
    assert_eq!(k.cakajuci_mrtvy(), Some(Mrtvy::Dlzen));
    assert_eq!(stlac(&mut k, E), Some(Udalost::Znak('é')));
}

#[test]
fn altgr_symboly() {
    for r in [Rozlozenie::Sk, Rozlozenie::Cz] {
        let mut k = kl(r);
        let t = text(&mut k, &[RIGHTALT], &[Q, W, E, S, D, F, G, K, L, X, C, V, B, N]);
        assert_eq!(t, "\\|€đĐ[]łŁ#&@{}", "{r:?}");
        let t = text(&mut k, &[RIGHTALT], &[K1, K7, COMMA, DOT, SLASH, SEMICOLON, APOSTROPHE, LEFTBRACE]);
        assert_eq!(t, "~`<>*$ß÷", "{r:?}");
        assert_eq!(text(&mut k, &[RIGHTALT], &[RIGHTBRACE, BACKSLASH]), "×¤", "{r:?}");
        // ľavý Ctrl + ľavý Alt = AltGr
        assert_eq!(text(&mut k, &[LEFTCTRL, LEFTALT], &[V, B, N]), "@{}", "{r:?}");
        // AltGr + Shift na písmene dá ten istý symbol
        assert_eq!(s_drzanim(&mut k, &[RIGHTALT, LEFTSHIFT], V), Some(Udalost::Znak('@')));
        // kláves bez symbolu s AltGr nepíše
        assert_eq!(s_drzanim(&mut k, &[RIGHTALT], GRAVE), None);
    }
    let mut k = kl(Rozlozenie::Sk);
    assert_eq!(text(&mut k, &[RIGHTALT], &[P, K102ND]), "'<");
    let mut k = kl(Rozlozenie::Cz);
    assert_eq!(s_drzanim(&mut k, &[RIGHTALT], P), None);
    assert_eq!(s_drzanim(&mut k, &[LEFTSHIFT], BACKSLASH), Some(Udalost::Znak('\'')), "apostrof v CZ");
    // US: pravý Alt je Alt – nepíše
    let mut k = kl(Rozlozenie::En);
    assert_eq!(s_drzanim(&mut k, &[RIGHTALT], V), None);
    assert_eq!(s_drzanim(&mut k, &[RIGHTALT], K2), None);
}

#[test]
fn skratky_s_ctrl_a_alt_nepisu() {
    let mut k = kl(Rozlozenie::Sk);
    assert_eq!(s_drzanim(&mut k, &[LEFTCTRL], C), None);
    assert_eq!(s_drzanim(&mut k, &[RIGHTCTRL], V), None);
    assert_eq!(s_drzanim(&mut k, &[LEFTALT], A), None);
    // akcie fungujú aj s Ctrl
    assert_eq!(s_drzanim(&mut k, &[LEFTCTRL], LEFT), Some(Udalost::Akcia(Akcia::Vlavo)));
    assert_eq!(stlac(&mut k, A), Some(Udalost::Znak('a')));
}

#[test]
fn akcie() {
    let mut k = kl(Rozlozenie::Cz);
    for (kod, a) in [
        (BACKSPACE, Akcia::Backspace),
        (DELETE, Akcia::Delete),
        (ENTER, Akcia::Enter),
        (KPENTER, Akcia::Enter),
        (ESC, Akcia::Esc),
        (TAB, Akcia::Tab),
        (LEFT, Akcia::Vlavo),
        (RIGHT, Akcia::Vpravo),
        (UP, Akcia::Hore),
        (DOWN, Akcia::Dole),
        (HOME, Akcia::Home),
        (END, Akcia::End),
        (PAGEUP, Akcia::StranaHore),
        (PAGEDOWN, Akcia::StranaDole),
    ] {
        assert_eq!(stlac(&mut k, kod), Some(Udalost::Akcia(a)), "kód {kod}");
        assert_eq!(k.spracuj(kod, OPAKOVANY), Some(Udalost::Akcia(a)), "opakovanie {kod}");
        k.spracuj(kod, PUSTENY);
    }
    assert_eq!(s_drzanim(&mut k, &[LEFTSHIFT], TAB), Some(Udalost::Akcia(Akcia::TabSpat)));
    assert_eq!(Udalost::Akcia(Akcia::Enter).text(), None);
}

#[test]
fn opakovanie_znaku_a_modifikatory() {
    let mut k = kl(Rozlozenie::Sk);
    assert_eq!(k.spracuj(A, STLACENY), Some(Udalost::Znak('a')));
    assert_eq!(k.spracuj(A, OPAKOVANY), Some(Udalost::Znak('a')));
    assert_eq!(k.spracuj(A, PUSTENY), None);
    // samotné modifikátory nevracajú nič
    for m in [LEFTSHIFT, RIGHTSHIFT, LEFTCTRL, RIGHTCTRL, LEFTALT, RIGHTALT] {
        assert_eq!(k.spracuj(m, STLACENY), None);
        assert_eq!(k.spracuj(m, OPAKOVANY), None);
        assert_eq!(k.spracuj(m, PUSTENY), None);
    }
    assert_eq!(stlac(&mut k, A), Some(Udalost::Znak('a')), "po pustení modifikátorov malé písmeno");
    // neznámy kláves (F1 = 59) nepíše
    assert_eq!(stlac(&mut k, 59), None);
}

#[test]
fn klavesnica_cisel() {
    let kody =
        [KP0, KP1, KP2, KP3, KP4, KP5, KP6, KP7, KP8, KP9, KPDOT, KPSLASH, KPASTERISK, KPMINUS, KPPLUS];
    for (r, t) in [
        (Rozlozenie::Sk, "0123456789,/*-+"),
        (Rozlozenie::Cz, "0123456789,/*-+"),
        (Rozlozenie::En, "0123456789./*-+"),
    ] {
        let mut k = kl(r);
        assert_eq!(text(&mut k, &[], &kody), t, "{r:?}");
        assert_eq!(text(&mut k, &[LEFTSHIFT], &kody), t, "{r:?} so Shiftom");
    }
}

#[test]
fn prepinanie_alt_shift() {
    let mut k = Klavesnica::new(&[Rozlozenie::Sk, Rozlozenie::En]);
    assert_eq!(k.rozlozenie(), Rozlozenie::Sk);
    assert_eq!(stlac(&mut k, Y), Some(Udalost::Znak('z')));
    // Alt držaný, potom Shift
    k.spracuj(LEFTALT, STLACENY);
    assert_eq!(k.spracuj(LEFTSHIFT, STLACENY), Some(Udalost::PrepniRozlozenie(Rozlozenie::En)));
    assert_eq!(k.spracuj(LEFTSHIFT, OPAKOVANY), None, "opakovanie neprepína znova");
    k.spracuj(LEFTSHIFT, PUSTENY);
    k.spracuj(LEFTALT, PUSTENY);
    assert_eq!(k.rozlozenie(), Rozlozenie::En);
    assert_eq!(stlac(&mut k, Y), Some(Udalost::Znak('y')));
    // Shift držaný, potom Alt – späť na prvé (dookola)
    k.spracuj(LEFTSHIFT, STLACENY);
    assert_eq!(k.spracuj(LEFTALT, STLACENY), Some(Udalost::PrepniRozlozenie(Rozlozenie::Sk)));
    k.spracuj(LEFTALT, PUSTENY);
    k.spracuj(LEFTSHIFT, PUSTENY);
    assert_eq!(k.rozlozenie(), Rozlozenie::Sk);
    // pravý Shift, AltGr ani Ctrl + Alt + Shift neprepínajú
    assert_eq!(s_drzanim(&mut k, &[LEFTALT, RIGHTSHIFT], A), None);
    assert_eq!(s_drzanim(&mut k, &[RIGHTALT, LEFTSHIFT], V), Some(Udalost::Znak('@')));
    k.spracuj(LEFTCTRL, STLACENY);
    k.spracuj(LEFTALT, STLACENY);
    assert_eq!(k.spracuj(LEFTSHIFT, STLACENY), None);
    for m in [LEFTSHIFT, LEFTALT, LEFTCTRL] {
        k.spracuj(m, PUSTENY);
    }
    assert_eq!(k.rozlozenie(), Rozlozenie::Sk);
    // prepnutie zruší čakajúci mŕtvy kláves
    stlac(&mut k, EQUAL);
    assert_eq!(s_drzanim(&mut k, &[LEFTALT], LEFTSHIFT), Some(Udalost::PrepniRozlozenie(Rozlozenie::En)));
    assert_eq!(k.cakajuci_mrtvy(), None);
    assert_eq!(stlac(&mut k, A), Some(Udalost::Znak('a')));

    // tri rozloženia dookola
    let mut k = Klavesnica::new(&[Rozlozenie::Cz, Rozlozenie::Sk, Rozlozenie::En]);
    let mut poradie = Vec::new();
    for _ in 0..3 {
        if let Some(Udalost::PrepniRozlozenie(r)) = s_drzanim(&mut k, &[LEFTALT], LEFTSHIFT) {
            poradie.push(r);
        }
    }
    assert_eq!(poradie, [Rozlozenie::Sk, Rozlozenie::En, Rozlozenie::Cz]);
    // jedno rozloženie: nie je kam prepnúť
    let mut k = kl(Rozlozenie::Cz);
    assert_eq!(s_drzanim(&mut k, &[LEFTALT], LEFTSHIFT), None);
    assert_eq!(k.rozlozenie(), Rozlozenie::Cz);
}

#[test]
fn nastavenie_rozlozenia() {
    let k = Klavesnica::new(&[]);
    assert_eq!(k.povolene(), [Rozlozenie::En], "prázdny zoznam = anglické");
    let mut k = Klavesnica::new(&[Rozlozenie::Sk, Rozlozenie::Sk, Rozlozenie::En]);
    assert_eq!(k.povolene(), [Rozlozenie::Sk, Rozlozenie::En], "bez opakovaní");
    k.nastav_rozlozenie(Rozlozenie::En);
    assert_eq!(k.rozlozenie(), Rozlozenie::En);
    k.nastav_rozlozenie(Rozlozenie::Cz);
    assert_eq!(k.povolene(), [Rozlozenie::Sk, Rozlozenie::En, Rozlozenie::Cz]);
    assert_eq!(k.dalsie_rozlozenie(), Rozlozenie::Sk);
    // zrušenie stavu: Caps Lock a aktívne rozloženie ostanú, modifikátory a znamienko nie
    stlac(&mut k, CAPSLOCK);
    k.spracuj(LEFTSHIFT, STLACENY);
    stlac(&mut k, EQUAL);
    k.zrus();
    assert!(k.caps_lock());
    assert_eq!(k.rozlozenie(), Rozlozenie::Sk);
    assert_eq!(k.cakajuci_mrtvy(), None);
    assert_eq!(stlac(&mut k, A), Some(Udalost::Znak('A')), "Shift zabudnutý, Caps Lock ostal");
}

#[test]
fn kody_a_zoznamy_rozlozeni() {
    for r in Rozlozenie::VSETKY {
        assert_eq!(Rozlozenie::z_kodu(r.kod()), Some(r));
        assert_eq!(Rozlozenie::z_kodu(&r.skratka().to_lowercase()), Some(r));
        for j in Jazyk::VSETKY {
            assert!(!r.nazov(j).is_empty());
        }
    }
    assert_eq!(Rozlozenie::z_kodu(" CS "), Some(Rozlozenie::Cz));
    assert_eq!(Rozlozenie::z_kodu("us"), Some(Rozlozenie::En));
    assert_eq!(Rozlozenie::z_kodu("de"), None);
    assert_eq!(Rozlozenie::zoznam_z_textu("sk, en,sk;xx"), Some(vec![Rozlozenie::Sk, Rozlozenie::En]));
    assert_eq!(Rozlozenie::zoznam_z_textu("xx"), None);
    assert_eq!(Rozlozenie::zoznam_na_text(&[Rozlozenie::Cz, Rozlozenie::En]), "cz,en");
    assert_eq!(Rozlozenie::predvolene(Jazyk::Sk), [Rozlozenie::Sk, Rozlozenie::En]);
    assert_eq!(Rozlozenie::predvolene(Jazyk::Cs), [Rozlozenie::Cz, Rozlozenie::En]);
    assert_eq!(Rozlozenie::predvolene(Jazyk::En), [Rozlozenie::En]);
    assert_eq!(Rozlozenie::Sk.nazov(Jazyk::En), "Slovak (QWERTZ)");
    // úrovne klávesu na popisy obrazovkovej klávesnice
    let k = Rozlozenie::Sk.klaves(K2).expect("kláves 2");
    assert_eq!(
        (k.zakladny, k.shift, k.altgr),
        (Symbol::Znak('ľ'), Symbol::Znak('2'), Some(Symbol::Mrtvy(Mrtvy::Makcen)))
    );
    assert_eq!(Rozlozenie::En.klaves(LEFTSHIFT), None);
}

/// Všetky znaky, ktoré rozloženie napíše najviac dvoma stlačeniami (s modifikátormi Shift a AltGr).
fn napisatelne(r: Rozlozenie) -> BTreeSet<char> {
    let modifikatory: [&[u16]; 4] = [&[], &[LEFTSHIFT], &[RIGHTALT], &[RIGHTALT, LEFTSHIFT]];
    let mut v = BTreeSet::new();
    for kod in 0..128u16 {
        for m in modifikatory {
            let mut k = kl(r);
            match s_drzanim(&mut k, m, kod) {
                Some(Udalost::Znak(c)) => {
                    v.insert(c);
                }
                Some(Udalost::Mrtvy(_)) => {
                    for kod2 in 0..128u16 {
                        for shift in [false, true] {
                            let mut k2 = k.clone();
                            let mods: &[u16] = if shift { &[LEFTSHIFT] } else { &[] };
                            if let Some(Udalost::Znak(c)) = s_drzanim(&mut k2, mods, kod2) {
                                v.insert(c);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    v
}

#[test]
fn abecedy_a_ascii_su_napisatelne() {
    let sk = "aáäbcčdďeéfghiíjklĺľmnňoóôpqrŕsštťuúvwxyýzž";
    let cz = "aábcčdďeéěfghiíjklmnňoópqrřsštťuúůvwxyýzž";
    for (r, abeceda) in
        [(Rozlozenie::Sk, sk), (Rozlozenie::Cz, cz), (Rozlozenie::En, "abcdefghijklmnopqrstuvwxyz")]
    {
        let v = napisatelne(r);
        for c in abeceda.chars() {
            assert!(v.contains(&c), "{r:?}: chýba {c}");
            assert!(v.contains(&mrtve::velke(c)), "{r:?}: chýba veľké {c}");
        }
        // všetky tlačiteľné znaky ASCII (vyhľadávanie, adresy, heslá)
        for c in (0x20u8..0x7f).map(char::from) {
            assert!(v.contains(&c), "{r:?}: chýba ASCII {c:?}");
        }
    }
    let sk = napisatelne(Rozlozenie::Sk);
    for c in "€§°ßÄÖÜäöü".chars() {
        assert!(sk.contains(&c), "SK: chýba {c}");
    }
}

/// **H420:** stav modifikátorov v správe (KLÍČ → obrazovka): [`Modifikatory::udalost`] sleduje stlačenie a pustenie
/// (opakovanie nič nemení, Caps Lock sa prepne pri stlačení); [`Klavesnica::stlac`] so stavom pred stlačením dá to
/// isté ako postupnosť udalostí `spracuj` – Shift, AltGr, Caps Lock, mŕtvy kláves aj prepnutie Alt + Shift.
#[test]
fn h420_modifikatory_v_sprave() {
    let mut m = Modifikatory::default();
    m.udalost(LEFTSHIFT, STLACENY);
    m.udalost(RIGHTALT, STLACENY);
    m.udalost(LEFTSHIFT, 2);
    assert_eq!(m, Modifikatory(Modifikatory::SHIFT_L | Modifikatory::ALTGR));
    m.udalost(LEFTSHIFT, PUSTENY);
    m.udalost(CAPSLOCK, STLACENY);
    m.udalost(CAPSLOCK, PUSTENY);
    m.udalost(A, STLACENY);
    assert_eq!(m, Modifikatory(Modifikatory::ALTGR | Modifikatory::CAPS));
    m.udalost(RIGHTALT, PUSTENY);
    m.udalost(CAPSLOCK, STLACENY);
    assert_eq!(m, Modifikatory::default());
    assert!(Modifikatory::je_modifikator(CAPSLOCK) && Modifikatory::je_modifikator(RIGHTCTRL));
    assert!(!Modifikatory::je_modifikator(A));

    // stlac so stavom = spracuj postupnosti
    let sh = Modifikatory(Modifikatory::SHIFT_L);
    let mut k = Klavesnica::new(&[Rozlozenie::Sk, Rozlozenie::En]);
    assert_eq!(k.stlac(A, sh), Some(Udalost::Znak('A')));
    assert_eq!(
        k.stlac(A, Modifikatory::default()),
        Some(Udalost::Znak('a')),
        "Shift pustený – v stave nie je"
    );
    assert_eq!(k.stlac(K2, Modifikatory::default()), Some(Udalost::Znak('ľ')));
    assert_eq!(k.stlac(K2, Modifikatory(Modifikatory::CAPS)), Some(Udalost::Znak('Ľ')));
    assert_eq!(k.stlac(V, Modifikatory(Modifikatory::ALTGR)), Some(Udalost::Znak('@')));
    assert_eq!(k.stlac(EQUAL, sh), Some(Udalost::Mrtvy(Mrtvy::Makcen)));
    assert_eq!(k.stlac(C, Modifikatory::default()), Some(Udalost::Znak('č')));
    // Caps Lock: stav po stlačení je opak stavu pred ním
    assert_eq!(k.stlac(CAPSLOCK, Modifikatory::default()), None);
    assert!(k.caps_lock());
    // ľavý Alt + ľavý Shift (Shift stlačený pri držanom Alt) – prepnutie; samotný stav s oboma neprepína
    assert_eq!(k.stlac(LEFTALT, Modifikatory::default()), None);
    assert_eq!(
        k.stlac(LEFTSHIFT, Modifikatory(Modifikatory::ALT_L)),
        Some(Udalost::PrepniRozlozenie(Rozlozenie::En))
    );
    assert_eq!(
        k.stlac(A, Modifikatory(Modifikatory::ALT_L | Modifikatory::SHIFT_L)),
        None,
        "Alt + písmeno nepíše"
    );
    assert_eq!(k.rozlozenie(), Rozlozenie::En);
    assert_eq!(
        k.stlac(LEFTALT, Modifikatory(Modifikatory::SHIFT_L)),
        Some(Udalost::PrepniRozlozenie(Rozlozenie::Sk)),
        "aj Alt stlačený pri držanom Shifte"
    );
    // s Ctrl je to AltGr (ľavý Ctrl + ľavý Alt), nie prepnutie
    assert_eq!(k.stlac(LEFTSHIFT, Modifikatory(Modifikatory::ALT_L | Modifikatory::CTRL_L)), None);
    assert_eq!(k.rozlozenie(), Rozlozenie::Sk);
    // modifikatory() vráti nastavený stav
    let m = Modifikatory(Modifikatory::SHIFT_R | Modifikatory::CTRL_R | Modifikatory::CAPS);
    k.nastav_modifikatory(m);
    assert_eq!(k.modifikatory(), m);
}

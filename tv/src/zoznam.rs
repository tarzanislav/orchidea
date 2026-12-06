//! Spoločné správanie zoznamov na TV (postreh vlastníka zo skúšky 6. 12. na 02, A 7455248264): **napísané
//! písmeno skočí na ďalšiu položku, ktorá ním začína** – opakované písmeno na ďalšiu takú, dookola; porovnáva sa
//! bez diakritiky a bez ohľadu na veľkosť (Š = S, Ž = Z, Ch = C – zoznamy sú zoradené podľa slovenskej abecedy,
//! takže skok na „s“ prejde aj položky na „š“). Na ovládači **číslica ako na klávesnici telefónu** (ITU-T E.161:
//! 2 = a b c, …, 9 = w x y z) – ďalšia položka, ktorá začína niektorým z jej písmen.
//!
//! Funkcia dostane mená položiek v poradí zoznamu a index zameranej; obrazovka potom len presunie zameranie (a
//! posun) ako pri šípke. Opakovanie podržanej šípky robí hostiteľ (KLÍČ) – obrazovky dostanú rovnaké `Hore`/`Dole`.
//!
//! H41 (vlastník 6. 12. – zoznam obcí má tisíce položiek): **Page Up / Page Down (CH+ / CH−) o viditeľnú stranu**
//! a **Home / End na prvú / poslednú položku** – [`presun`]; v mriežke je strana rady na obrazovke × stĺpce (stĺpec
//! ostane). Na kraji sa zameranie zarazí (nejde dookola ani von zo zoznamu).

use crate::udalosti::Kluc;

/// Písmená na číslici ovládača ako na klávesnici telefónu (ITU-T E.161), bez diakritiky.
pub fn pismena_cislice(cislica: u8) -> &'static str {
    match cislica {
        2 => "abc",
        3 => "def",
        4 => "ghi",
        5 => "jkl",
        6 => "mno",
        7 => "pqrs",
        8 => "tuv",
        9 => "wxyz",
        _ => "",
    }
}

/// Malé písmeno bez diakritiky (latinka strednej Európy a bežné západné znaky).
pub fn zaklad(c: char) -> char {
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        'á' | 'ä' | 'à' | 'â' | 'ã' | 'å' | 'ą' | 'ă' => 'a',
        'č' | 'ć' | 'ç' => 'c',
        'ď' | 'đ' => 'd',
        'é' | 'ě' | 'ë' | 'è' | 'ê' | 'ę' => 'e',
        'í' | 'ï' | 'ì' | 'î' => 'i',
        'ĺ' | 'ľ' | 'ł' => 'l',
        'ň' | 'ń' | 'ñ' => 'n',
        'ó' | 'ô' | 'ö' | 'ò' | 'õ' | 'ő' | 'ø' => 'o',
        'ŕ' | 'ř' => 'r',
        'š' | 'ś' | 'ş' | 'ș' => 's',
        'ť' | 'ţ' | 'ț' => 't',
        'ú' | 'ů' | 'ü' | 'ù' | 'û' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ž' | 'ź' | 'ż' => 'z',
        c => c,
    }
}

/// Prvé písmeno alebo číslica mena bez diakritiky (úvodné úvodzovky, zátvorky a medzery sa preskočia).
pub fn prve_pismeno(meno: &str) -> Option<char> {
    meno.chars().find(|c| c.is_alphanumeric()).map(zaklad)
}

/// Kláves skoku: napísané písmeno alebo číslica (`Znak`), alebo číslica ovládača (`Cislica` 2–9 – skupina písmen).
/// Iné klávesy (aj medzera, interpunkcia) skokom nie sú.
pub fn je_skok(k: Kluc) -> bool {
    match k {
        Kluc::Znak(c) => c.is_alphanumeric(),
        Kluc::Cislica(d) => !pismena_cislice(d).is_empty(),
        _ => false,
    }
}

/// Index ďalšej položky po `od` (dookola, nakoniec aj samotná `od`), ktorá začína písmenom z klávesu `k`
/// (`je_skok`); `None` = žiadna taká nie je alebo kláves nie je skok.
pub fn skok<'a>(mena: impl IntoIterator<Item = &'a str>, od: usize, k: Kluc) -> Option<usize> {
    let sedi: Box<dyn Fn(char) -> bool> = match k {
        Kluc::Znak(c) if c.is_alphanumeric() => {
            let z = zaklad(c);
            Box::new(move |p| p == z)
        }
        Kluc::Cislica(d) if !pismena_cislice(d).is_empty() => {
            let s = pismena_cislice(d);
            Box::new(move |p| s.contains(p))
        }
        _ => return None,
    };
    let v: Vec<Option<char>> = mena.into_iter().map(prve_pismeno).collect();
    let n = v.len();
    (1..=n).map(|d| (od + d) % n).find(|&i| v[i].is_some_and(&sedi))
}

/// Kláves strany alebo kraja zoznamu: `StranaHore`, `StranaDole` (Page Up / Page Down, CH±), `Zaciatok`, `Koniec`
/// (Home / End).
pub fn je_presun(k: Kluc) -> bool {
    matches!(k, Kluc::StranaHore | Kluc::StranaDole | Kluc::Zaciatok | Kluc::Koniec)
}

/// Index po klávese strany alebo kraja (`je_presun`) v zozname `n` položiek so zameranou `od`; `strana` = koľko
/// položiek je na obrazovke (v mriežke rady × stĺpce, najmenej 1). `Zaciatok` → 0, `Koniec` → n − 1, strana
/// o `strana` položiek nahor / nadol, na kraji sa zarazí. `None` = prázdny zoznam alebo iný kláves; obrazovka
/// porovná výsledok s `od` (rovnaký = nič sa nezmenilo).
pub fn presun(k: Kluc, od: usize, n: usize, strana: usize) -> Option<usize> {
    let posledna = n.checked_sub(1)?;
    let od = od.min(posledna);
    Some(match k {
        Kluc::Zaciatok => 0,
        Kluc::Koniec => posledna,
        Kluc::StranaHore => od.saturating_sub(strana.max(1)),
        Kluc::StranaDole => od.saturating_add(strana.max(1)).min(posledna),
        _ => return None,
    })
}

#[cfg(test)]
mod skusky {
    use super::*;

    const MESTA: [&str; 8] =
        ["Banská Bystrica", "Bratislava", "Čadca", "Senec", "Šaľa", "Trnava", "Veľký Krtíš", "Vráble"];

    #[test]
    fn pismeno_a_opakovanie() {
        // V → prvé mesto na V, opakované V → ďalšie, potom dookola
        assert_eq!(skok(MESTA, 0, Kluc::Znak('V')), Some(6));
        assert_eq!(skok(MESTA, 6, Kluc::Znak('v')), Some(7));
        assert_eq!(skok(MESTA, 7, Kluc::Znak('v')), Some(6));
        // bez diakritiky: c = č, s = š (aj zo Š)
        assert_eq!(skok(MESTA, 0, Kluc::Znak('c')), Some(2));
        assert_eq!(skok(MESTA, 3, Kluc::Znak('Š')), Some(4));
        assert_eq!(skok(MESTA, 4, Kluc::Znak('s')), Some(3));
        // jediná položka na T – ostane na nej; písmeno bez položky – nič
        assert_eq!(skok(MESTA, 5, Kluc::Znak('t')), Some(5));
        assert_eq!(skok(MESTA, 0, Kluc::Znak('x')), None);
        // medzera a interpunkcia nie sú skok
        assert_eq!(skok(MESTA, 0, Kluc::Znak(' ')), None);
        assert!(!je_skok(Kluc::Znak('-')) && je_skok(Kluc::Znak('é')) && je_skok(Kluc::Cislica(7)));
    }

    #[test]
    fn cislica_ako_telefon_a_cisla_v_menach() {
        // 7 = p q r s → Senec, Šaľa (bez diakritiky), dookola
        assert_eq!(skok(MESTA, 0, Kluc::Cislica(7)), Some(3));
        assert_eq!(skok(MESTA, 3, Kluc::Cislica(7)), Some(4));
        assert_eq!(skok(MESTA, 4, Kluc::Cislica(7)), Some(3));
        assert_eq!(skok(MESTA, 0, Kluc::Cislica(1)), None);
        // názvy s číslicou a úvodnými úvodzovkami
        let mena = ["„Alfa“", "1984", "(Beta)", "24 hodín"];
        assert_eq!(skok(mena, 0, Kluc::Znak('b')), Some(2));
        assert_eq!(skok(mena, 0, Kluc::Znak('2')), Some(3));
        assert_eq!(skok(mena, 3, Kluc::Znak('a')), Some(0));
        assert_eq!(skok(Vec::<&str>::new(), 0, Kluc::Znak('a')), None);
    }

    #[test]
    fn strana_a_kraje_h41() {
        // 100 položiek, 8 na obrazovke
        assert_eq!(presun(Kluc::StranaDole, 0, 100, 8), Some(8));
        assert_eq!(presun(Kluc::StranaDole, 95, 100, 8), Some(99), "na konci sa zarazí");
        assert_eq!(presun(Kluc::StranaDole, 99, 100, 8), Some(99));
        assert_eq!(presun(Kluc::StranaHore, 20, 100, 8), Some(12));
        assert_eq!(presun(Kluc::StranaHore, 3, 100, 8), Some(0), "na začiatku sa zarazí");
        assert_eq!(presun(Kluc::Zaciatok, 57, 100, 8), Some(0));
        assert_eq!(presun(Kluc::Koniec, 57, 100, 8), Some(99));
        // mriežka 5 stĺpcov × 3 rady na obrazovke: strana = 15, stĺpec ostane
        assert_eq!(presun(Kluc::StranaDole, 7, 40, 15), Some(22));
        assert_eq!(presun(Kluc::StranaDole, 32, 40, 15), Some(39));
        // strana 0 (ešte nenakreslené) = aspoň o 1; zameranie za koncom sa najprv zarovná
        assert_eq!(presun(Kluc::StranaDole, 0, 10, 0), Some(1));
        assert_eq!(presun(Kluc::StranaHore, 50, 10, 4), Some(5));
        // prázdny zoznam a iné klávesy – nič
        assert_eq!(presun(Kluc::Koniec, 0, 0, 8), None);
        assert_eq!(presun(Kluc::Dole, 0, 10, 8), None);
        assert!(je_presun(Kluc::Zaciatok) && je_presun(Kluc::StranaHore) && !je_presun(Kluc::Hore));
    }
}

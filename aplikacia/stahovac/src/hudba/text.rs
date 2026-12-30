//! **Texty hudobnej knižnice:** porovnávanie bez diakritiky, radenie podľa slovenskej abecedy a oprava názvov zo
//! starých MP3, v ktorých je Windows-1250 vydávané za ISO-8859-1.

use lyra_iptv::bez_diakritiky;

/// Podoba na porovnávanie: malé písmená bez diakritiky, jednoduché medzery a obyčajné úvodzovky.
pub fn rovnako(t: &str) -> String {
    let mut v = String::with_capacity(t.len());
    for c in bez_diakritiky(t).chars() {
        match c {
            '’' | '‘' | '`' | '´' => v.push('\''),
            '“' | '”' | '„' => v.push('"'),
            '‐' | '‑' | '–' | '—' => v.push('-'),
            c if c.is_whitespace() => {
                if !v.is_empty() && !v.ends_with(' ') {
                    v.push(' ');
                }
            }
            c => v.push(c),
        }
    }
    v.truncate(v.trim_end().len());
    v
}

/// Slová hľadania; prázdne = nehľadá sa.
pub fn slova(hladat: &str) -> Vec<String> {
    rovnako(hladat).split(' ').filter(|s| !s.is_empty()).take(8).map(String::from).collect()
}

/// Vlastné miesto v abecede má (STN 97 6030) okrem základných písmen ä, č, ch, ô, š a ž, kvôli českým menám aj ř.
/// Ostatná diakritika rozhoduje až pri zhode, to dorovná pôvodný text.
const PORADIE: &str = "aäbcčdefgh\u{1}ijklmnoôpqrřsštuvwxyzž";
const CH: char = '\u{1}';

fn miesto(c: char) -> Option<u16> {
    PORADIE.chars().position(|p| p == c).map(|i| 100 + i as u16)
}

/// Kľúč radenia: slová za sebou („Dom na kopci“ pred „Domček“), interpunkcia nerozhoduje, čísla podľa hodnoty
/// („2“ pred „10“) a pred písmenami, iné písma za latinkou.
pub fn abeceda(t: &str) -> Vec<u16> {
    let male: Vec<char> = t.chars().flat_map(char::to_lowercase).collect();
    let zakladne: Vec<char> = bez_diakritiky(t).chars().collect();
    let mut v = Vec::with_capacity(male.len());
    let mut i = 0;
    while i < male.len() {
        let (c, z) = (male[i], zakladne.get(i).copied().unwrap_or(male[i]));
        i += 1;
        if c.is_ascii_digit() {
            let od = i - 1;
            while male.get(i).is_some_and(char::is_ascii_digit) {
                i += 1;
            }
            let cislo: Vec<char> = male[od..i].iter().copied().skip_while(|c| *c == '0').collect();
            v.extend([2, cislo.len().min(1000) as u16]);
            v.extend(cislo.iter().map(|c| 10 + *c as u16));
        } else if z == 'c' && c == 'c' && zakladne.get(i) == Some(&'h') {
            i += 1;
            v.extend(miesto(CH));
        } else if let Some(m) = miesto(c).or_else(|| miesto(z)) {
            v.push(m);
        } else if c.is_whitespace() {
            if v.last().is_some_and(|x| *x != 1) {
                v.push(1);
            }
        } else if c.is_alphanumeric() {
            v.push(1000 + (c as u32).min(60_000) as u16);
        }
    }
    if v.last() == Some(&1) {
        v.pop();
    }
    v
}

/// Písmeno na skok v zozname; čo sa nezačína písmenom latinky, je pod `#`.
pub fn pismeno(kluc: &[u16]) -> &'static str {
    const PISMENA: [&str; 33] = [
        "A", "A", "B", "C", "Č", "D", "E", "F", "G", "H", "Ch", "I", "J", "K", "L", "M", "N", "O", "O", "P",
        "Q", "R", "Ř", "S", "Š", "T", "U", "V", "W", "X", "Y", "Z", "Ž",
    ];
    let i = kluc.first().and_then(|x| x.checked_sub(100)).map(usize::from);
    i.and_then(|i| PISMENA.get(i)).copied().unwrap_or("#")
}

/// Windows-1250, horná polovica (0x80 – 0xFF); nepriradené miesta sú U+FFFD.
const WINDOWS_1250: &str = "€\u{FFFD}‚\u{FFFD}„…†‡\u{FFFD}‰Š‹ŚŤŽŹ\u{FFFD}‘’“”•–—\u{FFFD}™š›śťžź\
    \u{A0}ˇ˘Ł¤Ą¦§¨©Ş«¬\u{AD}®Ż°±˛ł´µ¶·¸ąş»Ľ˝ľż\
    ŔÁÂĂÄĹĆÇČÉĘËĚÍÎĎĐŃŇÓÔŐÖ×ŘŮÚŰÜÝŢßŕáâăäĺćçčéęëěíîďđńňóôőö÷řůúűüýţ˙";

/// Text prečítaný ako ISO-8859-1 prevedie z Windows-1250.
pub fn prevod_1250(t: &str) -> String {
    let znak = |c: char| match u32::from(c) {
        x @ 0x80..=0xFF => WINDOWS_1250.chars().nth(x as usize - 0x80).unwrap_or(c),
        _ => c,
    };
    t.chars().map(znak).collect()
}

/// Sú texty jedného súboru v skutočnosti vo Windows-1250? Istotu dajú znaky 0x80 – 0x9F, ktoré v ISO-8859-1 nie sú
/// písmená (š, ť, ž), a zlomky ¾ a ¼ hneď pri písmene (ľ, Ľ). Samotné ò a ì (ň, ě) nestačia, sú aj talianske.
pub fn je_1250(texty: &[&str]) -> bool {
    let vsetky = || texty.iter().flat_map(|t| t.chars());
    if vsetky().any(|c| u32::from(c) > 0xFF) {
        return false;
    }
    vsetky().any(|c| (0x80..=0x9F).contains(&u32::from(c)))
        || texty.iter().any(|t| {
            let z: Vec<char> = t.chars().collect();
            let zlomok = |c: char| matches!(c, '¾' | '¼');
            z.windows(2).any(|d| zlomok(d[1]) && d[0].is_alphabetic() || zlomok(d[0]) && d[1].is_alphabetic())
        })
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn slovenska_abeceda() {
        let zoradene = [
            "2 kone",
            "10 koní",
            "Dom na kopci",
            "Domček",
            "Ďaleko",
            "Hviezda",
            "Cesta",
            "Čaj",
            "Chata",
            "Ihla",
            "Šum",
            "Sýkorka",
            "Žaba",
            "Zima",
            "(Intro) Alfa",
            "Ämter",
            "Ако",
        ];
        let mut v = zoradene.to_vec();
        v.sort_by_key(|t| abeceda(t));
        assert_eq!(
            v,
            [
                "2 kone",
                "10 koní",
                "Ämter",
                "Cesta",
                "Čaj",
                "Ďaleko",
                "Dom na kopci",
                "Domček",
                "Hviezda",
                "Chata",
                "Ihla",
                "(Intro) Alfa",
                "Sýkorka",
                "Šum",
                "Zima",
                "Žaba",
                "Ако",
            ]
        );
        let p = |t: &str| pismeno(&abeceda(t));
        assert_eq!(
            [p("Čaj"), p("chata"), p("Ústie"), p("2 kone"), p("Ако"), p("!"), p("Žaba")],
            ["Č", "Ch", "U", "#", "#", "#", "Ž"]
        );
    }

    #[test]
    fn porovnavanie_bez_diakritiky() {
        assert_eq!(rovnako("  Ďalší   ŠŤASTNÝ\tdeň – „ráno“ "), "dalsi stastny den - \"rano\"");
        assert_eq!(slova(" Maják  TRIO "), ["majak", "trio"]);
        assert!(slova("   ").is_empty());
    }

    #[test]
    fn stare_mp3_z_windows_1250() {
        // „Šťastie“, „Ľúbosť“ a „Žľaby“ prečítané ako ISO-8859-1
        let zle = |b: &[u8]| b.iter().map(|x| char::from(*x)).collect::<String>();
        let t = zle(b"\x8A\x9Dastie");
        assert!(je_1250(&[&t]));
        assert_eq!(prevod_1250(&t), "Šťastie");
        assert_eq!(prevod_1250(&zle(b"\xBC\xFAbos\x9D a \x8E\xBEaby")), "Ľúbosť a Žľaby");
        assert!(je_1250(&[&zle(b"Po\xBEana")]), "ľ uprostred slova");
        assert!(!je_1250(&["Café à la crème", "Così fan tutte", "Björk"]), "západné jazyky ostanú");
        assert!(!je_1250(&["Šťastie"]), "správny text sa nemení");
        assert_eq!(WINDOWS_1250.chars().count(), 128);
    }
}

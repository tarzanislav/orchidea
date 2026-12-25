//! **H411 – prepis písma do latinky** (vlastník 24. 12. 2026: kórejské názvy filmov sa ukazovali ako „????“).
//! Písmo STONKA má latinku (Latin-1, Latin Extended-A), nemá kórejské, japonské, azbuku ani gréčtinu. Text v týchto
//! písmach sa pred kreslením **prepíše do latinky**, aby sa dal prečítať, namiesto radu otáznikov:
//!
//! - **hangul** (kórejčina) – zjednodušená *Revidovaná romanizácia kórejčiny* (Ministerstvo kultúry Kórejskej
//!   republiky, 2000): slabika U+AC00–U+D7A3 sa rozloží výpočtom podľa normy Unicode (kap. 3.12 – počiatočná,
//!   stredná a koncová hláska), koncová spoluhláska pred slabikou bez počiatočnej hlásky (ㅇ) sa prenesie
//!   (한국어 → hangugeo), ㄹㄹ → ll; ostatné hláskové zmeny (nazalizácia) sa nerobia. Slovo začína veľkým písmenom.
//! - **kana** (japončina, hiragana aj katakana) – Hepburnov prepis: slabiky, malé ゃゅょ (きゃ → kya, しゃ → sha),
//!   malé samohlásky (ファ → fa), っ zdvojí spoluhlásku (きって → kitte), ー predĺži samohlásku makrónom (ō).
//!   Slovo začína veľkým písmenom. Znaky kanji (čínske znaky) prepísať nevieme – ostanú (písmo nakreslí „?“).
//! - **azbuka** (ruština, ukrajinčina, bieloruština, bulharčina, srbčina, macedónčina) – vedecký prepis
//!   s písmenami, ktoré čitateľ češtiny a slovenčiny pozná (ж ž, ш š, ч č, х ch, я ja …).
//! - **gréčtina** – prepis podľa výslovnosti (θ th, χ ch, ψ ps; η, ι, υ → i, i, y).
//! - **interpunkcia východnej Ázie** (、。「」・, plnošírkové znaky ASCII, ideografická medzera) → latinská.
//!
//! Ostatné znaky ostávajú, ako sú. Celé je to pôvodný kód projektu (tabuľky podľa uvedených noriem).

/// Počiatočné hlásky hangulu (19) – Revidovaná romanizácia.
const HANGUL_POCIATOCNE: [&str; 19] =
    ["g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t", "p", "h"];
/// Stredné hlásky hangulu (21).
const HANGUL_STREDNE: [&str; 21] = [
    "a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo", "we", "wi",
    "yu", "eu", "ui", "i",
];
/// Koncové hlásky hangulu (28, prvá = žiadna) na konci slabiky pred spoluhláskou či na konci slova.
const HANGUL_KONCOVE: [&str; 28] = [
    "", "k", "k", "k", "n", "n", "n", "t", "l", "k", "m", "l", "l", "l", "p", "l", "m", "p", "p", "t", "t",
    "ng", "t", "t", "k", "t", "p", "t",
];
/// Koncové hlásky pred slabikou bez počiatočnej hlásky (ㅇ) – prenesú sa ako počiatočné (한국어 → hangugeo).
const HANGUL_KONCOVE_PRED_SAMOHLASKOU: [&str; 28] = [
    "", "g", "kk", "ks", "n", "nj", "n", "d", "r", "lg", "lm", "lb", "ls", "lt", "lp", "r", "m", "b", "ps",
    "s", "ss", "ng", "j", "ch", "k", "t", "p", "",
];
const HANGUL_PRVA: u32 = 0xAC00;
const HANGUL_POSLEDNA: u32 = 0xD7A3;
/// Počiatočná hláska ㅇ (bez zvuku) a ㄹ; koncová ㄹ.
const POCIATOCNA_BEZ_ZVUKU: usize = 11;
const POCIATOCNA_R: usize = 5;
const KONCOVA_L: usize = 8;

/// Jamo hangulu (kompatibilné, U+3131–U+3163) samostatne – spoluhlásky a samohlásky.
const HANGUL_JAMO: [&str; 51] = [
    "g", "kk", "gs", "n", "nj", "nh", "d", "tt", "r", "lg", "lm", "lb", "ls", "lt", "lp", "lh", "m", "b",
    "pp", "bs", "s", "ss", "", "j", "jj", "ch", "k", "t", "p", "h", "a", "ae", "ya", "yae", "eo", "e", "yeo",
    "ye", "o", "wa", "wae", "oe", "yo", "u", "wo", "we", "wi", "yu", "eu", "ui", "i",
];

/// Hiragana U+3041–U+3096 (katakana U+30A1–U+30F6 je o 0x60 ďalej). Prázdny = malé っ (rieši sa zvlášť).
const KANA: [&str; 86] = [
    "a", "a", "i", "i", "u", "u", "e", "e", "o", "o", // ぁ–お
    "ka", "ga", "ki", "gi", "ku", "gu", "ke", "ge", "ko", "go", // か–ご
    "sa", "za", "shi", "ji", "su", "zu", "se", "ze", "so", "zo", // さ–ぞ
    "ta", "da", "chi", "ji", "", "tsu", "zu", "te", "de", "to", "do", // た–ど
    "na", "ni", "nu", "ne", "no", // な–の
    "ha", "ba", "pa", "hi", "bi", "pi", "fu", "bu", "pu", "he", "be", "pe", "ho", "bo",
    "po", // は–ぽ
    "ma", "mi", "mu", "me", "mo", // ま–も
    "ya", "ya", "yu", "yu", "yo", "yo", // ゃ–よ
    "ra", "ri", "ru", "re", "ro", // ら–ろ
    "wa", "wa", "i", "e", "o", "n", "vu", "ka", "ke", // ゎ–ゖ
];
const KANA_PRVA: u32 = 0x3041;
const KANA_POSLEDNA: u32 = 0x3096;
const KATAKANA_POSUN: u32 = 0x60;
/// Malé znaky kany: samohlásky ぁぃぅぇぉ, ゃゅょ, ゎ (posun od U+3041).
const KANA_MALE_SAMOHLASKY: [u32; 5] = [0, 2, 4, 6, 8];
const KANA_MALE_Y: [u32; 3] = [0x42, 0x44, 0x46];
const KANA_MALE_TSU: u32 = 0x22;

/// Azbuka – malé písmená (U+0430–U+045F) na latinku; prázdne = vynechať (ъ, ь).
fn azbuka(c: char) -> Option<&'static str> {
    Some(match c {
        'а' => "a",
        'б' => "b",
        'в' => "v",
        'г' => "g",
        'д' => "d",
        'е' => "e",
        'ж' => "ž",
        'з' => "z",
        'и' => "i",
        'й' => "j",
        'к' => "k",
        'л' => "l",
        'м' => "m",
        'н' => "n",
        'о' => "o",
        'п' => "p",
        'р' => "r",
        'с' => "s",
        'т' => "t",
        'у' => "u",
        'ф' => "f",
        'х' => "ch",
        'ц' => "c",
        'ч' => "č",
        'ш' => "š",
        'щ' => "šč",
        'ъ' | 'ь' => "",
        'ы' => "y",
        'э' => "è",
        'ю' => "ju",
        'я' => "ja",
        'ё' => "ë",
        'ђ' => "đ",
        'ѓ' => "gj",
        'є' => "je",
        'ѕ' => "dz",
        'і' => "i",
        'ї' => "ji",
        'ј' => "j",
        'љ' => "lj",
        'њ' => "nj",
        'ћ' => "ć",
        'ќ' => "kj",
        'ў' => "ŭ",
        'џ' => "dž",
        'ґ' => "g",
        _ => return None,
    })
}

/// Gréčtina – malé písmená (aj s prízvukom) na latinku.
fn grecky(c: char) -> Option<&'static str> {
    Some(match c {
        'α' | 'ά' => "a",
        'β' => "v",
        'γ' => "g",
        'δ' => "d",
        'ε' | 'έ' => "e",
        'ζ' => "z",
        'η' | 'ή' => "i",
        'θ' => "th",
        'ι' | 'ί' | 'ϊ' | 'ΐ' => "i",
        'κ' => "k",
        'λ' => "l",
        'μ' => "m",
        'ν' => "n",
        'ξ' => "x",
        'ο' | 'ό' => "o",
        'π' => "p",
        'ρ' => "r",
        'σ' | 'ς' => "s",
        'τ' => "t",
        'υ' | 'ύ' | 'ϋ' | 'ΰ' => "y",
        'φ' => "f",
        'χ' => "ch",
        'ψ' => "ps",
        'ω' | 'ώ' => "o",
        _ => return None,
    })
}

/// Interpunkcia východnej Ázie a plnošírkové znaky.
fn interpunkcia(c: char) -> Option<char> {
    Some(match c {
        '\u{3000}' => ' ',
        '、' | '，' => ',',
        '。' => '.',
        '「' | '『' => '„',
        '」' | '』' => '“',
        '・' => ' ',
        '〜' | '～' => '~',
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFF01 + 0x21)?,
        _ => return None,
    })
}

/// Text (časť `s`) prvým písmenom veľkým.
fn s_velkym(s: &str) -> String {
    let mut z = s.chars();
    match z.next() {
        Some(p) => p.to_uppercase().chain(z).collect(),
        None => String::new(),
    }
}

/// Patrí znak do písma, ktoré tento modul prepisuje (hangul, kana, azbuka, gréčtina, interpunkcia východnej Ázie)?
pub fn vie_prepisat(c: char) -> bool {
    let u = c as u32;
    (HANGUL_PRVA..=HANGUL_POSLEDNA).contains(&u)
        || (0x3131..=0x3163).contains(&u)
        || (KANA_PRVA..=KANA_POSLEDNA).contains(&u)
        || (KANA_PRVA + KATAKANA_POSUN..=KANA_POSLEDNA + KATAKANA_POSUN).contains(&u)
        || u == 0x30FC
        || azbuka(c.to_lowercase().next().unwrap_or(c)).is_some()
        || grecky(c.to_lowercase().next().unwrap_or(c)).is_some()
        || interpunkcia(c).is_some()
}

/// Druh posledného prepísaného kúsku – na veľké písmeno na začiatku slova (hangul a kana nemajú veľké písmená).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Predosly {
    /// medzera, interpunkcia, začiatok textu
    Hranica,
    /// písmeno latinky, číslica či prepis azbuky a gréčtiny
    Pismeno,
    /// slabika hangulu či kany (slovo pokračuje)
    Slabika,
}

/// Rozklad slabiky hangulu na (počiatočná, stredná, koncová) – norma Unicode, kap. 3.12.
fn rozklad_hangulu(c: char) -> Option<(usize, usize, usize)> {
    let u = c as u32;
    if !(HANGUL_PRVA..=HANGUL_POSLEDNA).contains(&u) {
        return None;
    }
    let i = (u - HANGUL_PRVA) as usize;
    Some((i / (21 * 28), i % (21 * 28) / 28, i % 28))
}

/// Index kany od U+3041 (hiragana aj katakana).
fn index_kany(c: char) -> Option<u32> {
    let u = c as u32;
    if (KANA_PRVA..=KANA_POSLEDNA).contains(&u) {
        Some(u - KANA_PRVA)
    } else if (KANA_PRVA + KATAKANA_POSUN..=KANA_POSLEDNA + KATAKANA_POSUN).contains(&u) {
        Some(u - KANA_PRVA - KATAKANA_POSUN)
    } else {
        None
    }
}

/// Predĺženie samohlásky makrónom (ー).
fn s_makronom(c: char) -> Option<char> {
    Some(match c {
        'a' => 'ā',
        'i' => 'ī',
        'u' => 'ū',
        'e' => 'ē',
        'o' => 'ō',
        'A' => 'Ā',
        'I' => 'Ī',
        'U' => 'Ū',
        'E' => 'Ē',
        'O' => 'Ō',
        _ => return None,
    })
}

/// **H411:** prepíše hangul, kanu, azbuku, gréčtinu a interpunkciu východnej Ázie do latinky (opis modulu); ostatné
/// znaky nechá. `ma` – znak, ktorý písmo má (taký sa neprepisuje, napr. latinka).
pub fn prepis(t: &str, ma: impl Fn(char) -> bool) -> String {
    let znaky: Vec<char> = t.chars().collect();
    let mut v = String::with_capacity(t.len() + 8);
    let mut pred = Predosly::Hranica;
    // っ: zdvojiť prvú spoluhlásku ďalšej slabiky
    let mut zdvoj = false;
    // predošlá slabika hangulu mala koncové ㄹ
    let mut koncova_l = false;
    let mut i = 0;
    while i < znaky.len() {
        let c = znaky[i];
        i += 1;
        let bola_koncova_l = std::mem::take(&mut koncova_l);
        if ma(c) {
            pred = if c.is_alphanumeric() { Predosly::Pismeno } else { Predosly::Hranica };
            v.push(c);
            continue;
        }
        // hangul
        if let Some((p, s, k)) = rozklad_hangulu(c) {
            let dalsia = znaky.get(i).and_then(|&d| rozklad_hangulu(d));
            // ㄹ po koncovom ㄹ = „l“ (빨래 → ppallae), inak „r“
            let poc = if p == POCIATOCNA_R && bola_koncova_l { "l" } else { HANGUL_POCIATOCNE[p] };
            let kon = match dalsia {
                Some((POCIATOCNA_BEZ_ZVUKU, _, _)) => HANGUL_KONCOVE_PRED_SAMOHLASKOU[k],
                _ => HANGUL_KONCOVE[k],
            };
            let slabika = format!("{poc}{}{kon}", HANGUL_STREDNE[s]);
            v.push_str(&if pred == Predosly::Slabika { slabika } else { s_velkym(&slabika) });
            koncova_l = k == KONCOVA_L;
            pred = Predosly::Slabika;
            continue;
        }
        // samostatné jamo hangulu
        if (0x3131..=0x3163).contains(&(c as u32)) {
            let j = HANGUL_JAMO[(c as u32 - 0x3131) as usize];
            v.push_str(&if pred == Predosly::Slabika { j.to_string() } else { s_velkym(j) });
            pred = Predosly::Slabika;
            continue;
        }
        // kana
        if c as u32 == 0x30FC {
            // ー: predĺženie poslednej samohlásky
            if let Some(posledny) = v.pop() {
                v.push(s_makronom(posledny).unwrap_or(posledny));
            }
            continue;
        }
        if let Some(k) = index_kany(c) {
            if k == KANA_MALE_TSU {
                zdvoj = true;
                continue;
            }
            let mut slabika = KANA[k as usize].to_string();
            let male_y = KANA_MALE_Y.contains(&k);
            let mala_samohlaska = KANA_MALE_SAMOHLASKY.contains(&k);
            if (male_y || mala_samohlaska)
                && pred == Predosly::Slabika
                && v.ends_with(['a', 'i', 'u', 'e', 'o'])
            {
                // きゃ → kya, しゃ → sha, ファ → fa, ティ → ti
                let posledna = v.pop().unwrap_or('i');
                if male_y {
                    if posledna != 'i' {
                        v.push(posledna);
                    } else if !{
                        let m = v.to_lowercase();
                        m.ends_with("sh") || m.ends_with("ch") || m.ends_with('j')
                    } {
                        v.push('y');
                    }
                    slabika = slabika.trim_start_matches('y').to_string();
                }
                v.push_str(&slabika);
                continue;
            }
            if zdvoj {
                zdvoj = false;
                match slabika.chars().next() {
                    Some('c') => slabika.insert(0, 't'),
                    Some(s) if !"aiueo".contains(s) => slabika.insert(0, s),
                    _ => {}
                }
            }
            v.push_str(&if pred == Predosly::Slabika { slabika } else { s_velkym(&slabika) });
            pred = Predosly::Slabika;
            continue;
        }
        // azbuka a gréčtina (veľké písmeno = prepis s veľkým prvým písmenom)
        let male = c.to_lowercase().next().unwrap_or(c);
        if let Some(p) = azbuka(male).or_else(|| grecky(male)) {
            v.push_str(&if male != c { s_velkym(p) } else { p.to_string() });
            pred = Predosly::Pismeno;
            continue;
        }
        if let Some(z) = interpunkcia(c) {
            v.push(z);
            pred = if z.is_alphanumeric() { Predosly::Pismeno } else { Predosly::Hranica };
            continue;
        }
        // neznámy znak (čínske znaky a iné písma) – ostáva
        pred = Predosly::Hranica;
        v.push(c);
    }
    v
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn p(t: &str) -> String {
        prepis(t, |c| (c as u32) < 0x0370)
    }

    /// Hangul podľa Revidovanej romanizácie: slabiky, prenos koncovej hlásky pred ㅇ, ㄹㄹ, veľké písmeno slova.
    #[test]
    fn hangul() {
        assert_eq!(p("한국어"), "Hangugeo");
        assert_eq!(p("서울"), "Seoul");
        assert_eq!(p("고요한 밤"), "Goyohan Bam");
        assert_eq!(p("별: 바다"), "Byeol: Bada");
        assert_eq!(p("3월"), "3Wol");
        assert_eq!(p("빨래"), "Ppallae");
        assert_eq!(p("라면"), "Ramyeon");
    }

    /// Kana – Hepburn: slabiky, malé ゃゅょ, っ, ー s makrónom, katakana ako hiragana.
    #[test]
    fn kana() {
        assert_eq!(p("さくら"), "Sakura");
        assert_eq!(p("きって"), "Kitte");
        assert_eq!(p("しゃしん"), "Shashin");
        assert_eq!(p("とうきょう"), "Toukyou");
        assert_eq!(p("コーヒー"), "Kōhī");
        assert_eq!(p("ファミリー"), "Famirī");
        assert_eq!(p("マッチ"), "Matchi");
    }

    /// Azbuka a gréčtina so zachovaním veľkých písmen.
    #[test]
    fn azbuka_a_grectina() {
        assert_eq!(p("Москва"), "Moskva");
        assert_eq!(p("Жизнь"), "Žizn");
        assert_eq!(p("Щука и Чайка"), "Ščuka i Čajka");
        assert_eq!(p("Київ"), "Kijiv");
        assert_eq!(p("Αθήνα"), "Athina");
    }

    /// Latinka a neznáme písmo ostávajú; interpunkcia východnej Ázie sa prevedie.
    #[test]
    fn ostatne() {
        assert_eq!(p("Polárna noc, 2024!"), "Polárna noc, 2024!");
        assert_eq!(p("中文"), "中文");
        assert_eq!(p("「さくら」。"), "„Sakura“.");
        assert_eq!(p("ＡＢＣ１"), "ABC1");
    }
}

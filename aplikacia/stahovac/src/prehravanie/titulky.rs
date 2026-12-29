//! Ktoré titulky zapnúť samy. Rovnaké pravidlo ako na krabičkách (H478):
//!
//! - **domáci zvuk** – prvý jazyk z Nastavení; slovenčina a čeština sa rátajú spolu → len vynútené titulky (preklad
//!   cudzích viet) v jazyku zvuku;
//! - **cudzí zvuk** → plné titulky v jazykoch z Nastavení, potom v druhom z dvojice slovenčina a čeština, po anglicky,
//!   v jazyku zvuku a napokon stopa bez jazyka;
//! - jazyk zvuku súbor neuvádza → titulky sa nemenia.
//!
//! Ďalšie jazyky v Nastaveniach (napríklad angličtina) hovoria, čo je lepšie než nič, nie že im človek rozumie bez
//! titulkov.

use lyra_prud::volba_zvuku::zakladny_jazyk;
use lyra_stiahnutie::jazyky::neurceny;
use lyra_stiahnutie::pravidla::{SLOVA_KOMENTAR, SLOVA_PRE_NEPOCUJUCICH, SLOVA_VYNUTENE, obsahuje};
use orchidea_media::Stopa;

/// Kedy sa titulky zapnú samy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum KedyTitulky {
    /// podľa jazyka zvuku
    #[default]
    KedTreba,
    /// plné aj k domácemu zvuku
    Vzdy,
    Nikdy,
}

impl KedyTitulky {
    const SLOVA: [(Self, &str); 3] = [(Self::KedTreba, "auto"), (Self::Vzdy, "vzdy"), (Self::Nikdy, "nikdy")];

    /// Slovo v súbore nastavení a pre stránku.
    pub fn slovo(self) -> &'static str {
        Self::SLOVA.iter().find(|(k, _)| *k == self).map_or("auto", |(_, s)| s)
    }

    pub fn zo_slova(t: &str) -> Option<Self> {
        Self::SLOVA.iter().find(|(_, s)| *s == t).map(|(k, _)| *k)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Druh {
    Plne,
    PreNepocujucich,
    Komentar,
    Vynutene,
}

/// Podľa príznaku, inak podľa slov v mene stopy.
fn druh(s: &Stopa) -> Druh {
    let ma = |slova| obsahuje(s.meno.as_deref(), slova);
    if s.vynutena || ma(SLOVA_VYNUTENE) {
        Druh::Vynutene
    } else if ma(SLOVA_KOMENTAR) {
        Druh::Komentar
    } else if s.pre_nepocujucich || ma(SLOVA_PRE_NEPOCUJUCICH) {
        Druh::PreNepocujucich
    } else {
        Druh::Plne
    }
}

fn zaklad(jazyk: Option<&str>) -> Option<String> {
    let j = jazyk.filter(|j| !neurceny(Some(j)))?;
    Some(zakladny_jazyk(j)).filter(|j| !j.is_empty())
}

/// Druhý z dvojice slovenčina a čeština.
fn blizky(j: &str) -> Option<&'static str> {
    match j {
        "sk" => Some("cs"),
        "cs" => Some("sk"),
        _ => None,
    }
}

/// Titulky k zvuku `zvuk` (index stopy). `Some(Some(i))` = zapnúť stopu `i`, `Some(None)` = vypnúť, `None` = nechať, ako
/// sú. `popis` povie jazyk titulkov (teletext ho má inde ako ostatné); `None` = také prehrávač neukáže.
pub fn titulky_k_zvuku(
    stopy: &[Stopa],
    zvuk: Option<usize>,
    jazyky: &[String],
    kedy: KedyTitulky,
    popis: impl Fn(&Stopa) -> Option<Option<String>>,
) -> Option<Option<usize>> {
    if kedy == KedyTitulky::Nikdy {
        return Some(None);
    }
    let titulky: Vec<(usize, Option<String>, Druh)> = stopy
        .iter()
        .enumerate()
        .filter(|(_, s)| s.su_titulky())
        .filter_map(|(i, s)| Some((i, zaklad(popis(s)?.as_deref()), druh(s))))
        .collect();
    let najdi = |j: Option<&str>, druhy: &[Druh]| {
        let v = |d: &Druh| titulky.iter().find(|t| t.1.as_deref() == j && t.2 == *d).map(|t| t.0);
        druhy.iter().find_map(v)
    };
    let zvuk = zvuk.and_then(|i| stopy.get(i)).and_then(|s| zaklad(s.jazyk.as_deref()));
    if zvuk.is_none() && kedy == KedyTitulky::KedTreba {
        return None;
    }
    let vynutene = zvuk.as_deref().and_then(|z| najdi(Some(z), &[Druh::Vynutene]));
    let jazyky: Vec<String> = jazyky.iter().map(|j| zakladny_jazyk(j)).collect();
    let prvy = jazyky.first().map_or("sk", String::as_str);
    let domaci = zvuk.as_deref().is_some_and(|z| z == prvy || blizky(prvy) == Some(z));
    if domaci && kedy == KedyTitulky::KedTreba {
        return Some(vynutene);
    }
    let poradie = jazyky.iter().map(String::as_str).chain(blizky(prvy)).chain(["en"]).chain(zvuk.as_deref());
    let plne = poradie.map(Some).chain([None]).find_map(|j| najdi(j, &[Druh::Plne, Druh::PreNepocujucich]));
    Some(plne.or(vynutene))
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_jadro::Zlomok;
    use orchidea_media::stopa::Kodek;

    /// `zvuk:slk`, `slk`, `ces forced`, `eng SDH` … – druh, jazyk a meno stopy.
    fn stopy(v: &[&str]) -> Vec<Stopa> {
        v.iter()
            .enumerate()
            .map(|(i, t)| {
                let (kodek, t) = t.strip_prefix("zvuk:").map_or((Kodek::TextUtf8, *t), |t| (Kodek::Ac3, t));
                let (j, meno) = t.split_once(' ').unwrap_or((t, ""));
                let mut s = Stopa::nova(i as u64 + 1, kodek, Zlomok::novy(1, 1000).unwrap());
                s.jazyk = Some(j.to_string()).filter(|j| j != "-");
                s.meno = Some(meno.to_string());
                s
            })
            .collect()
    }

    fn vyber(v: &[&'static str], jazyky: &[&str], kedy: KedyTitulky) -> Option<&'static str> {
        let jazyky: Vec<_> = jazyky.iter().map(|j| j.to_string()).collect();
        let r = titulky_k_zvuku(&stopy(v), Some(0), &jazyky, kedy, |s| Some(s.jazyk.clone()));
        r.map(|i| i.map_or("nič", |i| v[i]))
    }

    const MOJE: [&str; 2] = ["slk", "ces"];

    #[test]
    fn cudzi_zvuk_ma_plne_titulky() {
        let auto = |v: &[&'static str]| vyber(v, &MOJE, KedyTitulky::KedTreba);
        assert_eq!(
            auto(&["zvuk:eng", "eng", "cze", "slo SDH", "slk"]),
            Some("slk"),
            "radšej bez opisu zvukov"
        );
        assert_eq!(auto(&["zvuk:eng", "eng", "ces", "slk Vynútené"]), Some("ces"));
        assert_eq!(auto(&["zvuk:ger", "ces komentár režiséra", "eng", "ger"]), Some("eng"));
        assert_eq!(auto(&["zvuk:fre", "ita", "fra"]), Some("fra"));
        assert_eq!(auto(&["zvuk:fre", "ita", "-"]), Some("-"));
        assert_eq!(auto(&["zvuk:fre", "ita", "fra Forced"]), Some("fra Forced"));
        assert_eq!(auto(&["zvuk:fre", "ita"]), Some("nič"));
    }

    #[test]
    fn domaci_zvuk_ma_len_vynutene() {
        let auto = |v: &[&'static str]| vyber(v, &MOJE, KedyTitulky::KedTreba);
        assert_eq!(auto(&["zvuk:slk", "slk", "ces forced", "slk forced"]), Some("slk forced"));
        assert_eq!(auto(&["zvuk:cze", "slk", "ces", "slk forced"]), Some("nič"), "čeština je domáca");
        assert_eq!(
            vyber(&["zvuk:ces", "slk"], &["slk"], KedyTitulky::KedTreba),
            Some("nič"),
            "aj keď nie je v zozname"
        );
        // angličtina v zozname neznamená, že k nej titulky netreba
        assert_eq!(vyber(&["zvuk:eng", "slk"], &["slk", "ces", "eng"], KedyTitulky::KedTreba), Some("slk"));
        // komu je prvá angličtina, tomu je čeština cudzia
        let v = ["zvuk:ces", "ces", "eng"];
        assert_eq!(vyber(&v, &["eng", "slk"], KedyTitulky::KedTreba), Some("eng"));
    }

    #[test]
    fn neznamy_zvuk_vzdy_a_nikdy() {
        let v = ["zvuk:und", "slk"];
        assert_eq!(vyber(&v, &MOJE, KedyTitulky::KedTreba), None, "nechať, ako sú");
        assert_eq!(vyber(&v, &MOJE, KedyTitulky::Vzdy), Some("slk"));
        let v = ["zvuk:slk", "eng", "ces", "slk forced", "slk SDH"];
        assert_eq!(vyber(&v, &MOJE, KedyTitulky::Vzdy), Some("slk SDH"));
        assert_eq!(vyber(&v, &MOJE, KedyTitulky::Nikdy), Some("nič"));
        assert_eq!(vyber(&v, &[], KedyTitulky::KedTreba), Some("slk forced"), "bez jazykov platí slovenčina");
        // príznaky platia aj bez slov v mene; čo prehrávač nevie, sa nevyberie
        let mut s = stopy(&["zvuk:eng", "slk", "slk", "ces"]);
        s[1].vynutena = true;
        s[2].pre_nepocujucich = true;
        let moje = MOJE.map(String::from);
        let r = |nevie: u64| {
            let popis = |s: &Stopa| (s.cislo != nevie).then(|| s.jazyk.clone());
            titulky_k_zvuku(&s, Some(0), &moje, KedyTitulky::KedTreba, popis)
        };
        assert_eq!((r(0), r(3)), (Some(Some(2)), Some(Some(3))));
    }

    #[test]
    fn slova() {
        for k in [KedyTitulky::KedTreba, KedyTitulky::Vzdy, KedyTitulky::Nikdy] {
            assert_eq!(KedyTitulky::zo_slova(k.slovo()), Some(k));
        }
        assert_eq!(KedyTitulky::zo_slova("občas"), None);
    }
}

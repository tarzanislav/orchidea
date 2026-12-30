//! **Kapitoly** (H471) – automatické kapitoly záznamu a zápis Matroska `Chapters` (RFC 9559 §5.1.7).
//!
//! Pravidlá prevzaté z vlastníkových projektov (pravidlá, nie kód – pozri `docs/stiahnutie-pravidla-stop.md`):
//! - **UNIVERSUM** (kapitoly „každých N minút“): kapitola každých `kazdych_min` minút od začiatku po koniec, mená
//!   „Kapitola 01“, „Kapitola 02“ …; predvolene 5 minút; dostane ich len záznam bez vlastných kapitol (alebo s jedinou
//!   kapitolou cez celý film).
//! - **Kometa** (úprava kapitol pred zápisom): zoradené, bez rovnakých začiatkov a bez tých za koncom; prvá vždy od
//!   nuly – kratší úvod ako 1 s sa pripojí k nej, dlhší dostane vlastnú kapitolu „Úvod“; prázdne meno dostane
//!   poradové číslo; jedno vydanie (`EditionFlagDefault` 1), kapitola od svojho začiatku po začiatok ďalšej (posledná
//!   po koniec záznamu), `ChapterFlagHidden` 0, `ChapterFlagEnabled` 1; `Chapters` až za klastrami.
//! - **H479:** záznam bez kapitol (0 alebo 1) ich dostane na každej ceste (MPEG-TS, MKV, MP4, HLS/fMP4 – archív aj
//!   VOD) kvôli pretáčaniu; diely seriálov len od 20 minút ([`VolbyKapitol::od_dlzky_min`]).
//! - **ORCHIDEA navyše:** začiatok automatickej kapitoly sa zarovná na najbližšiu kľúčovú snímku videa (pretáčanie
//!   na kapitolu nezačne šedým obrazom), posledná kapitola kratšia ako `najkratsia_posledna_s` sa pripojí
//!   k predošlej; pri archíve TV nahranom s predstihom a presahom pevné značky „Začiatok relácie“ a „Presah“.

use crate::ebml;
use crate::id::*;
use crate::jazyky;
use crate::plan::Orezanie;

/// Kapitola: začiatok v ms od začiatku záznamu a meno.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kapitola {
    pub od_ms: i64,
    pub meno: String,
}

impl Kapitola {
    pub fn nova(od_ms: i64, meno: &str) -> Kapitola {
        Kapitola { od_ms, meno: meno.into() }
    }
}

/// Voľby kapitol.
#[derive(Debug, Clone, PartialEq)]
pub struct VolbyKapitol {
    /// Záznam bez vlastných kapitol dostane automatické kapitoly.
    pub automaticke: bool,
    /// Kapitola každých N minút (UNIVERSUM: 1 až 240, predvolene 5).
    pub kazdych_min: u32,
    /// Meno automatickej kapitoly pred poradovým číslom („Kapitola“ → „Kapitola 01“).
    pub meno: String,
    /// Jazyk mien kapitol (jazyk aplikácie, ISO 639 v ľubovoľnom tvare).
    pub jazyk: String,
    /// Posledná automatická kapitola kratšia ako toľko sekúnd sa nevytvorí (pripojí sa k predošlej).
    pub najkratsia_posledna_s: u32,
    /// Kapitoly zo zdroja (MKV) sa ponechajú, ak sú aspoň dve.
    pub ponechat_zdrojove: bool,
    /// Pevné značky (napr. archív TV: začiatok relácie a presah) – majú prednosť pred automatickými.
    pub znacky: Vec<Kapitola>,
    /// H479: automatické kapitoly len pre záznam aspoň takto dlhý (minúty; 0 = vždy). Diely seriálov: 20 min –
    /// UNIVERSUM dielom kapitoly predvolene nedáva, vlastník ich chce kvôli pretáčaniu.
    pub od_dlzky_min: u32,
}

impl Default for VolbyKapitol {
    fn default() -> Self {
        VolbyKapitol {
            automaticke: true,
            kazdych_min: 5,
            meno: "Kapitola".into(),
            jazyk: "sk".into(),
            najkratsia_posledna_s: 60,
            ponechat_zdrojove: true,
            znacky: Vec::new(),
            od_dlzky_min: 0,
        }
    }
}

/// Najbližšia kľúčová snímka k času `cas_ms` (pri zhode vzdialeností skoršia); bez kľúčových snímok `cas_ms`.
pub fn zarovnaj(cas_ms: i64, klucove_ms: &[i64]) -> i64 {
    let i = klucove_ms.partition_point(|&k| k < cas_ms);
    let pred = i.checked_sub(1).and_then(|j| klucove_ms.get(j));
    match (pred, klucove_ms.get(i)) {
        (Some(&a), Some(&b)) => {
            if cas_ms - a <= b - cas_ms {
                a
            } else {
                b
            }
        }
        (Some(&a), None) => a,
        (None, Some(&b)) => b,
        (None, None) => cas_ms,
    }
}

/// Automatické kapitoly záznamu dĺžky `trvanie_ms`: každých `kazdych_min` minút, zarovnané na kľúčové snímky
/// (`klucove_ms` vzostupne), spolu s pevnými značkami. Záznam kratší ako dve kapitoly nedostane žiadne.
pub fn automaticke(trvanie_ms: i64, klucove_ms: &[i64], v: &VolbyKapitol) -> Vec<Kapitola> {
    let krok = i64::from(v.kazdych_min.clamp(1, 240)) * 60_000;
    let najkratsia = i64::from(v.najkratsia_posledna_s) * 1000;
    let mut casy = Vec::new();
    let mut t = 0i64;
    while t < trvanie_ms {
        let z = if t == 0 { 0 } else { zarovnaj(t, klucove_ms) };
        let posledny = casy.last().copied().unwrap_or(-1);
        // zarovnanie nesmie dať rovnaký ani skorší čas a kapitola nesmie začať tesne pred koncom
        if z > posledny && (z == 0 || trvanie_ms - z >= najkratsia) {
            casy.push(z);
        }
        t += krok;
    }
    let mut k: Vec<Kapitola> = Vec::new();
    if casy.len() >= 2 {
        // značky vytlačia automatické kapitoly bližšie ako polovica kroku
        for &c in &casy {
            if !v.znacky.iter().any(|z| (z.od_ms - c).abs() < krok / 2 && c != 0) {
                k.push(Kapitola::nova(c, ""));
            }
        }
    } else if !v.znacky.is_empty() {
        k.push(Kapitola::nova(0, ""));
    }
    k.extend(v.znacky.iter().filter(|z| z.od_ms >= 0 && z.od_ms < trvanie_ms).cloned());
    k.sort_by_key(|x| x.od_ms);
    k.dedup_by(|b, a| {
        if a.od_ms == b.od_ms {
            if a.meno.is_empty() {
                a.meno = std::mem::take(&mut b.meno);
            }
            true
        } else {
            false
        }
    });
    let mut cislo = 0;
    for x in &mut k {
        if x.meno.is_empty() {
            cislo += 1;
            x.meno = format!("{} {cislo:02}", v.meno.trim());
        }
    }
    k
}

/// Kapitoly záznamu: vlastné kapitoly zdroja, ak sú aspoň dve a majú sa ponechať (UNIVERSUM dopĺňa kapitoly len
/// súborom bez kapitol alebo s jedinou), inak automatické (s pevnými značkami), inak len pevné značky.
pub fn pre_zaznam(
    v: &VolbyKapitol,
    zdrojove: Vec<Kapitola>,
    trvanie_ms: i64,
    klucove_ms: &[i64],
) -> Vec<Kapitola> {
    if v.ponechat_zdrojove && zdrojove.len() >= 2 {
        return zdrojove;
    }
    if v.automaticke && trvanie_ms >= i64::from(v.od_dlzky_min) * 60_000 {
        return automaticke(trvanie_ms, klucove_ms, v);
    }
    v.znacky.clone()
}

/// Mená značiek archívu; podľa nich strih predvyplní, kde sa relácia začína a končí.
pub const ZACIATOK_RELACIE: &str = "Začiatok relácie";
pub const PRESAH: &str = "Presah";

/// Pevné značky archívu TV nahraného s predstihom a presahom (orezanie sa nepoužilo): od 0 „Pred reláciou“,
/// „Začiatok relácie“ a „Presah“ (čo je nahraté po konci relácie podľa EPG).
pub fn znacky_archivu(o: Orezanie) -> Vec<Kapitola> {
    let ms = |s: f64| (s.max(0.0) * 1000.0).round() as i64;
    let mut v = Vec::new();
    if ms(o.zaciatok_s) >= 1000 {
        v.push(Kapitola::nova(0, "Pred reláciou"));
    }
    v.push(Kapitola::nova(ms(o.zaciatok_s), ZACIATOK_RELACIE));
    v.push(Kapitola::nova(ms(o.koniec_s), PRESAH));
    v
}

/// Úprava kapitol pred zápisom (pravidlo Komety): zoradené, bez rovnakých začiatkov a bez tých za koncom
/// (`koniec_ms` ≤ 0 = neznámy); prvá od nuly – úvod kratší ako 1 s sa pripojí k nej, dlhší dostane kapitolu „Úvod“;
/// medzery v mene sa zjednotia, prázdne meno = „Kapitola N“.
pub fn uprav(kapitoly: Vec<Kapitola>, koniec_ms: i64) -> Vec<Kapitola> {
    let mut k: Vec<Kapitola> =
        kapitoly.into_iter().filter(|x| x.od_ms >= 0 && (koniec_ms <= 0 || x.od_ms < koniec_ms)).collect();
    k.sort_by_key(|x| x.od_ms);
    k.dedup_by_key(|x| x.od_ms);
    if let Some(prva) = k.first_mut()
        && prva.od_ms > 0
        && prva.od_ms < 1000
    {
        prva.od_ms = 0;
    }
    if k.first().is_some_and(|x| x.od_ms > 0) {
        k.insert(0, Kapitola::nova(0, "Úvod"));
    }
    for (i, x) in k.iter_mut().enumerate() {
        let t = x.meno.split_whitespace().collect::<Vec<_>>().join(" ");
        x.meno = if t.is_empty() { format!("Kapitola {}", i + 1) } else { t };
    }
    k
}

/// SplitMix64 – nenulové UID kapitol a vydania.
fn uid(z: u64) -> u64 {
    let mut z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (z ^ (z >> 31)).max(1)
}

/// Prvok `Chapters`: jedno predvolené vydanie, kapitola od svojho začiatku po začiatok ďalšej (posledná po
/// `koniec_ms`); `ChapString` s jazykom `ChapLanguage` (ISO 639-2/B) a `ChapLanguageBCP47`. Časy v ns.
pub fn ebml(kapitoly: &[Kapitola], koniec_ms: i64, jazyk: &str, zrno: u64) -> Vec<u8> {
    let (jazyk_b, bcp47) = jazyky::kody_matrosky(Some(jazyk));
    let mut vydanie = Vec::new();
    ebml::uint(&mut vydanie, EDITION_UID, uid(zrno ^ 0x4544_4954));
    ebml::uint(&mut vydanie, EDITION_FLAG_HIDDEN, 0);
    ebml::uint(&mut vydanie, EDITION_FLAG_DEFAULT, 1);
    for (i, k) in kapitoly.iter().enumerate() {
        let do_ms = kapitoly.get(i + 1).map_or(koniec_ms, |n| n.od_ms).max(k.od_ms);
        ebml::hlavny(&mut vydanie, CHAPTER_ATOM, |a| {
            ebml::uint(a, CHAPTER_UID, uid(zrno ^ 0x4348_0000 ^ i as u64));
            ebml::uint(a, CHAPTER_TIME_START, k.od_ms.max(0) as u64 * 1_000_000);
            ebml::uint(a, CHAPTER_TIME_END, do_ms.max(0) as u64 * 1_000_000);
            ebml::uint(a, CHAPTER_FLAG_HIDDEN, 0);
            ebml::uint(a, CHAPTER_FLAG_ENABLED, 1);
            ebml::hlavny(a, CHAPTER_DISPLAY, |d| {
                ebml::utf8(d, CHAP_STRING, &k.meno);
                ebml::retazec(d, CHAP_LANGUAGE, &jazyk_b);
                ebml::retazec(d, CHAP_LANGUAGE_BCP47, &bcp47);
            });
        });
    }
    let mut b = Vec::new();
    ebml::hlavny(&mut b, CHAPTERS, |c| ebml::prvok(c, EDITION_ENTRY, &vydanie));
    b
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// H479: diely seriálov dostanú automatické kapitoly od 20 min; jediná zdrojová kapitola = „nie sú“.
    #[test]
    fn automaticke_od_dlzky_a_jedina_zdrojova() {
        let v = VolbyKapitol { od_dlzky_min: 20, ..VolbyKapitol::default() };
        assert!(pre_zaznam(&v, Vec::new(), 15 * 60_000, &[]).is_empty());
        assert!(pre_zaznam(&v, Vec::new(), 25 * 60_000, &[]).len() >= 2);
        let jedina = vec![Kapitola::nova(0, "Celý film")];
        assert!(pre_zaznam(&VolbyKapitol::default(), jedina, 25 * 60_000, &[]).len() >= 2);
    }

    #[test]
    fn zarovnanie_na_klucove() {
        let k = [0, 2000, 4000, 6000];
        assert_eq!(zarovnaj(2900, &k), 2000);
        assert_eq!(zarovnaj(3000, &k), 2000);
        assert_eq!(zarovnaj(3100, &k), 4000);
        assert_eq!(zarovnaj(9000, &k), 6000);
        assert_eq!(zarovnaj(500, &[]), 500);
    }

    #[test]
    fn automaticke_kazdych_5_min() {
        let klucove: Vec<i64> = (0..1000).map(|i| i * 2100).collect();
        let k = automaticke(21 * 60_000, &klucove, &VolbyKapitol::default());
        let casy: Vec<i64> = k.iter().map(|x| x.od_ms).collect();
        // 0, 5, 10, 15, 20 min zarovnané na kľúčové snímky po 2,1 s
        assert_eq!(casy, [0, 300_300, 600_600, 900_900, 1_199_100]);
        assert_eq!(k[0].meno, "Kapitola 01");
        assert_eq!(k[4].meno, "Kapitola 05");
        // posledná kapitola by mala menej ako minútu → nie je
        let k = automaticke(20 * 60_000 + 30_000, &[], &VolbyKapitol::default());
        assert_eq!(k.len(), 4);
        // krátky záznam bez kapitol
        assert!(automaticke(5 * 60_000, &[], &VolbyKapitol::default()).is_empty());
    }

    #[test]
    fn znacky_archivu_maju_prednost() {
        let o = Orezanie { zaciatok_s: 300.0, koniec_s: 300.0 + 1800.0 };
        let v = VolbyKapitol { znacky: znacky_archivu(o), kazdych_min: 10, ..VolbyKapitol::default() };
        let k = automaticke(2_700_000, &[], &v);
        let mena: Vec<(&str, i64)> = k.iter().map(|x| (x.meno.as_str(), x.od_ms / 1000)).collect();
        assert_eq!(
            mena,
            [
                ("Pred reláciou", 0),
                ("Začiatok relácie", 300),
                ("Kapitola 01", 600),
                ("Kapitola 02", 1200),
                ("Kapitola 03", 1800),
                ("Presah", 2100),
                ("Kapitola 04", 2400)
            ]
        );
    }

    #[test]
    fn uprava_podla_komety() {
        let k = vec![
            Kapitola::nova(60_000, "Druhá"),
            Kapitola::nova(5000, "  Prvá  časť "),
            Kapitola::nova(60_000, "x"),
        ];
        let u = uprav(k, 0);
        let v: Vec<(i64, &str)> = u.iter().map(|x| (x.od_ms, x.meno.as_str())).collect();
        assert_eq!(v, [(0, "Úvod"), (5000, "Prvá časť"), (60_000, "Druhá")]);
        let u = uprav(vec![Kapitola::nova(400, ""), Kapitola::nova(9000, "Po konci")], 8000);
        assert_eq!(u, [Kapitola::nova(0, "Kapitola 1")]);
    }
}

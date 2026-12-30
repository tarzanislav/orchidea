//! **Zoskupenie skladieb do albumov.** Rozhodujú značky; kde chýbajú, priečinok.
//!
//! 1. K sebe patria skladby s rovnakým albumom a interpretom albumu v jednom priečinku. „Album (CD 2)“ aj priečinky
//!    `CD1`, `CD2` sú disky toho istého albumu.
//! 2. Bez interpreta albumu rozhodnú interpreti skladieb: jeden (hostia za „feat.“ sa nerátajú) alebo jasná väčšina
//!    je interpret albumu, inak je to výberovka rôznych interpretov.
//! 3. Rovnaký album z rôznych priečinkov sa spojí, len ak sa čísla skladieb neprekrývajú. Dve kópie (FLAC a MP3)
//!    alebo dva rôzne albumy „Greatest Hits“ ostanú dva.
//! 4. Skladby bez albumu tvoria album podľa priečinka („Interpret - Album“, `Interpret/Album`).

use super::index::Zaznam;
use super::text::rovnako;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

pub const NEZNAMY: &str = "Neznámy interpret";
pub const ROZNI: &str = "Rôzni interpreti";

/// Skladba na zoskupenie: poradie koreňa a záznam s prečítanými údajmi.
pub type Vstup = (usize, Arc<Zaznam>);

/// Hotový album.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skupina {
    pub id: u64,
    pub nazov: String,
    /// `None` = výberovka rôznych interpretov
    pub interpret: Option<String>,
    /// poradie vo vstupe, disk a číslo skladby
    pub skladby: Vec<(usize, u16, u16)>,
}

fn odtlacok(casti: &[&str]) -> u64 {
    lyra_stiahnutie::plan::fnv1a(casti.join("\n").as_bytes())
}

/// Oddelí označenie disku na konci: „Album (Disc 2)“ → („Album“, 2), „CD1“ → („“, 1).
fn disk_na_konci(t: &str) -> Option<(&str, u16)> {
    let bez = t.trim_end().trim_end_matches([')', ']']);
    let cislice = bez.bytes().rev().take_while(u8::is_ascii_digit).count();
    if !(1..=2).contains(&cislice) {
        return None;
    }
    let (pred, cislo) = bez.split_at(bez.len() - cislice);
    let pred = pred.trim_end_matches([' ', '.', '#', '-', '_']);
    let slovo = ["cd", "disc", "disk"].iter().find(|s| {
        let od = pred.len().checked_sub(s.len());
        od.and_then(|od| pred.get(od..)).is_some_and(|k| k.eq_ignore_ascii_case(s))
    })?;
    let zvysok = &pred[..pred.len() - slovo.len()];
    if zvysok.ends_with(char::is_alphanumeric) {
        return None;
    }
    let cislo = cislo.parse().ok().filter(|c| *c > 0)?;
    Some((zvysok.trim_end_matches([' ', '(', '[', '-', ',', ':', '_', '–']), cislo))
}

/// Priečinok albumu bez časti s diskom a číslo disku.
fn zaklad(priecinok: &str) -> (&str, u16) {
    let zaciatok = priecinok.rfind('/').map_or(0, |i| i + 1);
    match disk_na_konci(&priecinok[zaciatok..]) {
        Some((zvysok, d)) => (priecinok[..zaciatok + zvysok.len()].trim_end_matches('/'), d),
        None => (priecinok, 0),
    }
}

/// Interpret bez hostí: „Trio Lampáš feat. Hana Brezová“ → „Trio Lampáš“.
pub fn bez_hosti(t: &str) -> &str {
    let male = t.to_ascii_lowercase();
    let koniec = [" feat. ", " feat ", " ft. ", " ft ", " featuring ", " (feat", " (ft", " [feat"]
        .iter()
        .filter_map(|h| male.find(h))
        .min();
    koniec.map_or(t, |k| t[..k].trim_end())
}

fn je_vyberovka(interpret: &str) -> bool {
    let mena = [
        "various artists",
        "various",
        "va",
        "v.a.",
        "v/a",
        "rozni interpreti",
        "rozni",
        "ruzni interpreti",
        "ruzni",
    ];
    mena.contains(&rovnako(interpret).as_str())
}

/// Najčastejšia podoba; pri rovnosti prvá podľa abecedy, aby sa medzi spusteniami nemenila.
fn najcastejsia<'a>(v: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let mut pocty: BTreeMap<&str, usize> = BTreeMap::new();
    v.filter(|t| !t.is_empty()).for_each(|t| *pocty.entry(t).or_default() += 1);
    let najviac = pocty.values().copied().max()?;
    pocty.into_iter().find(|p| p.1 == najviac).map(|p| p.0)
}

/// Interpret albumu podľa skladieb; vonkajšie `None` = skladby interpreta nemajú.
fn podla_skladieb<'a>(interpreti: &[&'a str]) -> Option<Option<&'a str>> {
    let mut pocty: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for i in interpreti.iter().filter(|i| !i.is_empty()) {
        pocty.entry(rovnako(bez_hosti(i))).or_default().push(bez_hosti(i));
    }
    let spolu: usize = pocty.values().map(Vec::len).sum();
    let jediny = pocty.len() == 1;
    let najviac = pocty.into_values().max_by_key(Vec::len)?;
    let vacsina = spolu >= 4 && najviac.len() * 4 >= spolu * 3;
    Some(najcastejsia(najviac.into_iter()).filter(|i| (jediny || vacsina) && !je_vyberovka(i)))
}

struct Rozpracovana {
    nazov: String,
    interpret: Option<String>,
    /// od koreňa: poradie koreňa a priečinok albumu
    miesto: (usize, String),
    /// skladby bez značky albumu; s inými sa nespája
    podla_priecinka: bool,
    skladby: Vec<(usize, u16, u16)>,
}

/// Názov albumu a interpret podľa mien priečinkov.
fn z_priecinkov(koren: &str, priecinok: &str) -> (Option<String>, String) {
    let mut casti = priecinok.rsplit('/').filter(|c| !c.is_empty());
    let Some(posledny) = casti.next() else { return (None, koren.to_string()) };
    let pekne = |t: &str| t.replace('_', " ").trim().to_string();
    if let Some((kto, co)) = posledny.split_once(" - ")
        && !kto.trim().is_empty()
        && !co.trim().is_empty()
    {
        return (Some(pekne(kto)), pekne(co));
    }
    (casti.next().map(pekne), pekne(posledny))
}

fn dokonci(
    vstup: &[Vstup],
    mena: &[String],
    podla: &KlucSkupiny,
    skladby: Vec<(usize, u16, u16)>,
) -> Rozpracovana {
    let udaje = || skladby.iter().filter_map(|s| vstup[s.0].1.udaje.as_ref());
    let miesto = (podla.koren, podla.priecinok.clone());
    let interpreti: Vec<&str> = udaje().map(|u| u.interpret.as_str()).collect();
    let zo_skladieb = podla_skladieb(&interpreti);
    if podla.album.is_empty() {
        let koren = mena.get(podla.koren).map_or("", String::as_str);
        let (kto, mut nazov) = z_priecinkov(koren, &podla.priecinok);
        let interpret = match zo_skladieb {
            Some(i) => i.map(String::from),
            None => Some(kto.unwrap_or_else(|| NEZNAMY.into())),
        };
        if nazov.is_empty() {
            nazov = "Skladby".into();
        }
        return Rozpracovana { nazov, interpret, miesto, podla_priecinka: true, skladby };
    }
    let nazvy = udaje().map(|u| disk_na_konci(&u.album).map_or(u.album.as_str(), |d| d.0));
    let nazov = najcastejsia(nazvy).unwrap_or_default().to_string();
    let interpret = if podla.interpret.is_empty() {
        if udaje().any(|u| u.vyberovka) { None } else { zo_skladieb.unwrap_or(Some(NEZNAMY)) }
    } else {
        najcastejsia(udaje().map(|u| u.interpret_albumu.as_str())).filter(|i| !je_vyberovka(i))
    };
    let interpret = interpret.map(String::from);
    Rozpracovana { nazov, interpret, miesto, podla_priecinka: false, skladby }
}

/// Miesta na disku albumu: číslo skladby, bez neho názov.
fn miesta(vstup: &[Vstup], r: &Rozpracovana) -> HashSet<(u16, u16, u64)> {
    let miesto = |(i, disk, cislo): &(usize, u16, u16)| {
        let nazov = vstup[*i].1.udaje.as_ref().map_or("", |u| u.nazov.as_str());
        (*disk, *cislo, if *cislo == 0 { odtlacok(&[&rovnako(nazov)]) } else { 0 })
    };
    r.skladby.iter().map(miesto).collect()
}

#[derive(PartialEq, Eq, Hash, PartialOrd, Ord)]
struct KlucSkupiny {
    koren: usize,
    priecinok: String,
    album: String,
    interpret: String,
}

/// Zoskupí skladby do albumov. `mena` sú mená vybraných priečinkov, `korene` ich cesty (len do čísla albumu).
pub fn zoskup(vstup: &[Vstup], mena: &[String], korene: &[String]) -> Vec<Skupina> {
    let mut skupiny: BTreeMap<KlucSkupiny, Vec<(usize, u16, u16)>> = BTreeMap::new();
    for (i, (koren, z)) in vstup.iter().enumerate() {
        let Some(u) = &z.udaje else { continue };
        let priecinok = z.cesta.rsplit_once('/').map_or("", |p| p.0);
        let (zaklad, disk_priecinka) = zaklad(priecinok);
        let (album, disk_albumu) =
            disk_na_konci(&u.album).filter(|d| !d.0.is_empty()).unwrap_or((&u.album, 0));
        let disk = [u.disk, disk_albumu, disk_priecinka].into_iter().find(|d| *d > 0).unwrap_or(0);
        let kluc = KlucSkupiny {
            koren: *koren,
            priecinok: zaklad.to_string(),
            album: rovnako(album),
            interpret: if album.is_empty() { String::new() } else { rovnako(&u.interpret_albumu) },
        };
        skupiny.entry(kluc).or_default().push((i, disk, u.cislo));
    }
    // spojenie častí toho istého albumu z rôznych priečinkov
    let mut hotove: Vec<Rozpracovana> = Vec::new();
    let mut podla_mena: HashMap<(String, Option<String>), Vec<usize>> = HashMap::new();
    for (k, skladby) in skupiny {
        let r = dokonci(vstup, mena, &k, skladby);
        if r.podla_priecinka {
            hotove.push(r);
            continue;
        }
        let rovnake = podla_mena.entry((rovnako(&r.nazov), r.interpret.as_deref().map(rovnako))).or_default();
        // výberovky bez interpreta albumu majú často rovnaké mená („Najlepšie hity“), spoja sa len v jednom priečinku
        let moje = if rovnake.is_empty() { HashSet::new() } else { miesta(vstup, &r) };
        let kam = rovnake.iter().copied().find(|j| {
            let druhy = &hotove[*j];
            let spolocne = miesta(vstup, druhy).intersection(&moje).count();
            spolocne * 5 <= druhy.skladby.len().min(r.skladby.len())
                && (r.interpret.is_some() || druhy.miesto == r.miesto)
        });
        match kam {
            Some(j) => {
                // meno podľa väčšej časti
                if r.skladby.len() > hotove[j].skladby.len() {
                    (hotove[j].nazov, hotove[j].interpret) = (r.nazov, r.interpret);
                }
                hotove[j].skladby.extend(r.skladby);
            }
            None => {
                rovnake.push(hotove.len());
                hotove.push(r);
            }
        }
    }
    let mut cisla = HashSet::new();
    hotove
        .into_iter()
        .map(|r| {
            let miesto = [korene.get(r.miesto.0).map_or("", String::as_str), &r.miesto.1];
            let kto = r.interpret.as_deref().map(rovnako).unwrap_or_default();
            let mut id = if r.podla_priecinka {
                odtlacok(&["priecinok", miesto[0], miesto[1]])
            } else {
                odtlacok(&[&rovnako(&r.nazov), &kto])
            };
            if !cisla.insert(id) {
                // ďalší album rovnakého mena a interpreta
                id = odtlacok(&[&rovnako(&r.nazov), &kto, miesto[0], miesto[1]]);
                while !cisla.insert(id) {
                    id = id.wrapping_add(1);
                }
            }
            Skupina { id, nazov: r.nazov, interpret: r.interpret, skladby: r.skladby }
        })
        .collect()
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::hudba::index::Udaje;

    fn s(cesta: &str, album: &str, interpret: &str, interpret_albumu: &str, disk: u16, cislo: u16) -> Vstup {
        let udaje = Some(Udaje {
            nazov: format!("Skladba {cisto}", cisto = cesta.rsplit('/').next().unwrap()),
            interpret: interpret.into(),
            album: album.into(),
            interpret_albumu: interpret_albumu.into(),
            disk,
            cislo,
            ..Udaje::default()
        });
        let z = Zaznam { id: 1, cesta: cesta.into(), velkost: 1, cas: 1, pridane: 1, chyba_od: None, udaje };
        (0, Arc::new(z))
    }

    /// Album, interpret a (disk, číslo) skladieb.
    type Zhrnutie = (String, String, Vec<(u16, u16)>);

    fn zhrnutie(v: &[Vstup]) -> Vec<Zhrnutie> {
        let z = zoskup(v, &["Hudba".into()], &["/h".into()]);
        let cisla: HashSet<u64> = z.iter().map(|a| a.id).collect();
        assert_eq!(cisla.len(), z.len(), "čísla albumov sa neopakujú");
        assert_eq!(z.iter().map(|a| a.skladby.len()).sum::<usize>(), v.len());
        z.into_iter()
            .map(|a| {
                let kde = a.skladby.iter().map(|x| (x.1, x.2)).collect();
                (a.nazov, a.interpret.unwrap_or_else(|| ROZNI.into()), kde)
            })
            .collect()
    }

    fn a(nazov: &str, interpret: &str, kde: &[(u16, u16)]) -> Zhrnutie {
        (nazov.into(), interpret.into(), kde.to_vec())
    }

    #[test]
    fn viac_diskov_je_jeden_album() {
        let v = [
            s("T/Rieka/CD1/1.flac", "Rieka", "Trio", "Trio", 1, 1),
            s("T/Rieka/CD2/1.flac", "Rieka", "Trio", "Trio", 2, 1),
            s("T/Hmla (Disc 1)/1.flac", "Hmla (Disc 1)", "Trio", "", 0, 1),
            s("T/Hmla (Disc 2)/1.flac", "Hmla [CD 2]", "Trio", "", 0, 1),
            s("T/Hmla (Disc 2)/2.flac", "Hmla [CD 2]", "Trio feat. Hana", "", 0, 2),
        ];
        assert_eq!(
            zhrnutie(&v),
            [a("Hmla", "Trio", &[(1, 1), (2, 1), (2, 2)]), a("Rieka", "Trio", &[(1, 1), (2, 1)])]
        );
        // disk len v značke a priečinky s úplne inými menami
        let v = [s("x/1.mp3", "Most", "Trio", "Trio", 1, 1), s("y/1.mp3", "Most", "Trio", "Trio", 2, 1)];
        assert_eq!(zhrnutie(&v), [a("Most", "Trio", &[(1, 1), (2, 1)])]);
    }

    #[test]
    fn oznacenie_disku() {
        assert_eq!(disk_na_konci("Rieka (Disc 2)"), Some(("Rieka", 2)));
        assert_eq!(disk_na_konci("Rieka - CD 1"), Some(("Rieka", 1)));
        assert_eq!(disk_na_konci("cd2"), Some(("", 2)));
        for t in ["ABCD1", "Rieka 2", "Rieka", "1999", "CD", "Disk 0"] {
            assert_eq!(disk_na_konci(t), None, "{t}");
        }
        assert_eq!(
            [zaklad("a/b/CD2"), zaklad("a/b CD2"), zaklad("a/b"), zaklad("CD1")],
            [("a/b", 2), ("a/b", 2), ("a/b", 0), ("", 1)]
        );
    }

    #[test]
    fn vyberovky_a_hostia() {
        let v = [
            s("v/1.mp3", "Leto", "Trio", "", 0, 1),
            s("v/2.mp3", "Leto", "Hana", "", 0, 2),
            s("v/3.mp3", "Leto", "Kapela", "", 0, 3),
            s("w/1.mp3", "Zima", "Trio", "Various Artists", 0, 1),
            // jedna cudzia skladba z piatich nerobí z albumu výberovku
            s("z/1.mp3", "Jeseň", "Trio", "", 0, 1),
            s("z/2.mp3", "Jeseň", "Trio", "", 0, 2),
            s("z/3.mp3", "Jeseň", "Trio ft. Hana", "", 0, 3),
            s("z/4.mp3", "Jeseň", "Hana & Trio", "", 0, 4),
        ];
        let jesen = a("Jeseň", "Trio", &[(0, 1), (0, 2), (0, 3), (0, 4)]);
        let leto = a("Leto", ROZNI, &[(0, 1), (0, 2), (0, 3)]);
        assert_eq!(zhrnutie(&v), [leto, a("Zima", ROZNI, &[(0, 1)]), jesen]);
        assert_eq!(bez_hosti("Trio (feat. Hana)"), "Trio");
        assert_eq!(bez_hosti("Swift Kapela"), "Swift Kapela");
    }

    #[test]
    fn kopie_a_rovnake_mena_ostanu_dva() {
        let v = [
            s("flac/1.flac", "Rieka", "Trio", "Trio", 0, 1),
            s("flac/2.flac", "Rieka", "Trio", "Trio", 0, 2),
            s("mp3/1.mp3", "Rieka", "Trio", "Trio", 0, 1),
            s("mp3/2.mp3", "Rieka", "Trio", "Trio", 0, 2),
            // časť albumu bez interpreta albumu v tom istom priečinku k nemu patrí
            s("flac/3.flac", "rieka", "Trio", "", 0, 3),
        ];
        assert_eq!(
            zhrnutie(&v),
            [a("Rieka", "Trio", &[(0, 3), (0, 1), (0, 2)]), a("Rieka", "Trio", &[(0, 1), (0, 2)])]
        );
    }

    #[test]
    fn bez_znaciek_podla_priecinka() {
        let v = [
            s("Trio Lampáš/Rieka/01.mp3", "", "", "", 0, 1),
            s("Hana Brezová - Zimná_pošta/01.mp3", "", "", "", 0, 1),
            s("rôzne/a.mp3", "", "Trio", "", 0, 0),
            s("rôzne/b.mp3", "", "Hana", "", 0, 0),
            s("sama.mp3", "", "", "", 0, 0),
            s("jeden/x.mp3", "", "", "", 0, 0),
        ];
        assert_eq!(
            zhrnutie(&v),
            [
                a("Hudba", NEZNAMY, &[(0, 0)]),
                a("Zimná pošta", "Hana Brezová", &[(0, 1)]),
                a("Rieka", "Trio Lampáš", &[(0, 1)]),
                a("jeden", NEZNAMY, &[(0, 0)]),
                a("rôzne", ROZNI, &[(0, 0), (0, 0)]),
            ]
        );
    }
}

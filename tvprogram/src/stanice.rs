//! **Trvalé označenie staníc** (H473) – dohoda s Večernicou (27. 12. 2026, `03-data/STANICE.md`): poskytovateľ
//! časom stanice pridáva, odoberá a mení im čísla aj názvy, preto má každá stanica **trvalé označenie** (napr.
//! `sk.javor`) z verejného katalógu Večernice (`katalog-stanic`, verzia 1). Označenie sa nikdy nemení, nemaže ani
//! nepoužije pre inú stanicu – nič sa z neho nečíta, iba sa hľadá v katalógu.
//!
//! **Katalóg nie je v repozitári** (obsahuje mená skutočných staníc): zariadenie si ho načíta za behu z
//! [`ADRESA_KATALOGU`] raz a potom najviac raz za [`OBNOVA_KATALOGU_S`] (7 dní), uloží si ho do pamäte na disku
//! a bez siete použije uložený ([`treba_obnovit`]). Tento modul je len vlastný kód párovania podľa pravidiel:
//!
//! 1. **Názov** – malé písmená bez diakritiky, `+` je slovo plus; odstráni sa kvalita na konci (HD, SD, FHD, UHD,
//!    4K, HEVC), krajina na začiatku („SK: “, „CZ|“) alebo v zátvorke a časový posun („+1“); porovnáva sa bez
//!    medzier. Skrátený názov s aspoň 10 znakmi platí, keď ním začína názov **jedinej** stanice.
//! 2. **Krajina** – z koncovky `tvg-id` (`.sk`, `.cz`), inak z názvu, inak krajina celého zoznamu. S neznámou
//!    krajinou platí názov, iba ak patrí jedinej stanici; `aliasyDoma` platia len so známou domovskou krajinou.
//! 3. **Poradie** `tvg-id` → trojica DVB → názov; `tvg-id` v tvare `Názov.krajina` sa číta ako názov s krajinou,
//!    číselné `tvg-id` sa neberie.
//! 4. **Poistka** – keď `tvg-id` alebo anténa ukazuje na inú stanicu ako názov, platí názov; posun sa berie vždy
//!    z názvu (`sk.javor.plus1` = `sk.javor` o hodinu neskôr).
//! 5. **Neznáma alebo nejasná stanica označenie nedostane** – radšej žiadne než nesprávne.
//!
//! Číslo kanála poskytovateľa je len dočasný odkaz a do porovnania nevstupuje.

use orchidea_media::json::Json;

use crate::json::{ChybaSuboru, otvor, text};
use crate::text::hladkaj;

/// Verejná adresa katalógu staníc Večernice (načíta ho až zariadenie, v repozitári nie je).
pub const ADRESA_KATALOGU: &str =
    "https://raw.githubusercontent.com/tarzanislav/vecernica/main/03-data/stanice.json";
/// Formát a najvyššia známa verzia katalógu.
pub const FORMAT_KATALOGU: &str = "katalog-stanic";
pub const VERZIA_KATALOGU: u64 = 1;
/// Katalóg sa obnoví najviac raz za 7 dní (mení sa zriedka).
pub const OBNOVA_KATALOGU_S: i64 = 7 * 86_400;

/// Treba katalóg stiahnuť znova? `stiahnute` = kedy sa uložená kópia stiahla (`None` = žiadna).
/// Čas z budúcnosti (zle nastavené hodiny) sa berie ako stará kópia.
pub fn treba_obnovit(stiahnute: Option<i64>, teraz: i64) -> bool {
    stiahnute.is_none_or(|t| teraz - t >= OBNOVA_KATALOGU_S || t > teraz + 86_400)
}

/// Stanica v katalógu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StanicaKatalogu {
    /// trvalé označenie (`sk.javor`)
    pub id: String,
    pub nazov: String,
    /// domovská krajina; chýba pri medzinárodných staniciach
    pub krajina: Option<String>,
    pub jazyk: Option<String>,
    /// 1 Slovensko a Česko, 2 Poľsko a Maďarsko, 3 ostatné
    pub poradie: u8,
    /// krajiny, v ktorých názov znamená túto stanicu
    pub plati: Vec<String>,
    pub aliasy: Vec<String>,
    /// názvy, ktoré platia, iba keď je známa domovská krajina
    pub aliasy_doma: Vec<String>,
    /// identifikátory v programe, ktoré sa nedajú odvodiť z názvu
    pub tvg_id: Vec<String>,
    /// anténa `sieť.transport.služba`
    pub dvb: Vec<String>,
    pub zaniknuta: bool,
}

/// Stanica, ako ju uvádza poskytovateľ (zoznam IPTV, program).
#[derive(Debug, Clone, Copy, Default)]
pub struct StanicaPoskytovatela<'a> {
    pub nazov: &'a str,
    pub tvg_id: Option<&'a str>,
    pub dvb: Option<&'a str>,
}

/// Nájdené trvalé označenie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrvaleOznacenie {
    /// označenie vrátane posunu (`sk.javor.plus1`)
    pub id: String,
    /// označenie stanice z katalógu (`sk.javor`)
    pub zakladne: String,
    /// časový posun v hodinách (z názvu)
    pub posun_h: u32,
}

/// Rozobraný názov stanice poskytovateľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RozobranyNazov {
    /// kľúč na porovnanie (malé písmená bez diakritiky a medzier)
    pub kluc: String,
    /// krajina z názvu (`SK`)
    pub krajina: Option<String>,
    /// časový posun v hodinách („+1“)
    pub posun_h: u32,
}

const KVALITA: [&str; 6] = ["hd", "sd", "fhd", "uhd", "4k", "hevc"];
/// Krajiny, ktoré sa na začiatku názvu spoznajú aj bez dvojbodky („SK Šport“) – „TV“ medzi nimi nie je.
const KRAJINY_NA_ZACIATKU: [&str; 22] = [
    "sk", "cz", "pl", "hu", "at", "de", "ch", "uk", "gb", "us", "fr", "it", "es", "nl", "be", "ro", "hr",
    "si", "rs", "bg", "ru", "ua",
];

fn dve_pismena(t: &str) -> Option<String> {
    (t.len() == 2 && t.bytes().all(|b| b.is_ascii_alphabetic())).then(|| t.to_ascii_uppercase())
}

/// Kľúč bez medzier: písmená a číslice, `+` je slovo plus.
fn kluc(t: &str) -> String {
    hladkaj(t).replace('+', "plus").chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Rozoberie názov poskytovateľa podľa pravidla 1 (kvalita, krajina, posun).
pub fn rozober_nazov(nazov: &str) -> RozobranyNazov {
    let mut s = hladkaj(nazov.trim()).trim().to_string();
    let mut krajina = None;
    // krajina na začiatku: „sk: …“, „cz|…“, „[sk] …“, „sk …“
    let t = s.trim_start();
    if let Some(z) = t.strip_prefix('[')
        && let Some(i) = z.find(']')
        && let Some(k) = dve_pismena(z[..i].trim())
    {
        krajina = Some(k);
        s = z[i + 1..].to_string();
    } else if let Some(i) = t.find([':', '|'])
        && let Some(k) = dve_pismena(t[..i].trim())
    {
        krajina = Some(k);
        s = t[i + 1..].to_string();
    } else if let Some((prve, zvysok)) = t.split_once(' ')
        && KRAJINY_NA_ZACIATKU.contains(&prve)
        && !zvysok.trim().is_empty()
    {
        krajina = dve_pismena(prve);
        s = zvysok.to_string();
    }
    // krajina v zátvorke: „… (sk)“
    if let Some(z) = s.find('(')
        && let Some(k) = s[z + 1..].find(')').map(|d| s[z + 1..z + 1 + d].to_string())
        && let Some(kr) = dve_pismena(k.trim())
    {
        krajina.get_or_insert(kr);
        s = format!("{} {}", &s[..z], &s[z + 1 + k.len() + 1..]);
    }
    // na konci kvalita a posun (v ľubovoľnom poradí, aj viackrát: „… +1 hd“, „+2h“)
    let mut posun_h = 0;
    loop {
        let t = s.trim_end().to_string();
        let posledne = t.rsplit(|c: char| c.is_whitespace()).next().unwrap_or("");
        if KVALITA.contains(&posledne) && posledne.len() < t.len() {
            s = t[..t.len() - posledne.len()].to_string();
            continue;
        }
        let bez_h = t.strip_suffix('h').unwrap_or(&t);
        let cislice = bez_h.len() - bez_h.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        if (1..=2).contains(&cislice) {
            let pred = bez_h[..bez_h.len() - cislice].trim_end();
            if let Some(bez) = pred.strip_suffix('+')
                && !bez.trim().is_empty()
            {
                posun_h = bez_h[bez_h.len() - cislice..].parse().unwrap_or(0);
                s = bez.to_string();
                continue;
            }
        }
        s = t;
        break;
    }
    RozobranyNazov { kluc: kluc(&s), krajina, posun_h }
}

/// Názov bez slova „TV“ na začiatku alebo na konci („TV Javor“ → „javor“), ak ho má.
fn bez_tv(nazov: &str) -> Option<String> {
    let s = hladkaj(nazov);
    let slova: Vec<&str> =
        s.split(|c: char| !c.is_alphanumeric() && c != '+').filter(|w| !w.is_empty()).collect();
    if slova.len() < 2 {
        return None;
    }
    let v: &[&str] = match (slova.first(), slova.last()) {
        (Some(&"tv"), _) => &slova[1..],
        (_, Some(&"tv")) => &slova[..slova.len() - 1],
        _ => return None,
    };
    Some(v.join(" "))
}

/// Druh kľúča názvu v katalógu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DruhKluca {
    /// názov alebo alias – platí v krajinách z poľa `plati`
    Bezny,
    /// `aliasyDoma` – platí len so známou domovskou krajinou; bez krajiny robí názov nejasným
    Domaci,
    /// názov bez krajiny na konci („Breza SK“ → „breza“) – len so známou rovnakou krajinou
    SKrajinou,
}

/// Katalóg staníc s kľúčmi názvov.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KatalogStanic {
    stanice: Vec<StanicaKatalogu>,
    /// kľúče názvov každej stanice
    kluce: Vec<Vec<(String, DruhKluca)>>,
}

fn zoznam_textov(j: &Json, k: &str) -> Vec<String> {
    match j.kluc(k) {
        Some(Json::Pole(p)) => p.iter().filter_map(Json::neprazdny_text).collect(),
        Some(Json::Text(t)) if !t.is_empty() => vec![t.clone()],
        _ => Vec::new(),
    }
}

impl KatalogStanic {
    /// Katalóg zo staníc (skúšky, iný zdroj).
    pub fn zo_stanic(stanice: Vec<StanicaKatalogu>) -> KatalogStanic {
        let kluce = stanice
            .iter()
            .map(|s| {
                let mut v: Vec<(String, DruhKluca)> = std::iter::once(&s.nazov)
                    .chain(&s.aliasy)
                    .map(|n| (kluc(n), DruhKluca::Bezny))
                    .chain(s.aliasy_doma.iter().map(|n| (kluc(n), DruhKluca::Domaci)))
                    .collect();
                // „Breza SK“: názov s domovskou krajinou na konci
                if let Some(kr) = &s.krajina {
                    let kr = kr.to_ascii_lowercase();
                    let h = hladkaj(&s.nazov);
                    if let Some(z) = h.trim_end().strip_suffix(kr.as_str())
                        && z.ends_with(char::is_whitespace)
                    {
                        v.push((kluc(z), DruhKluca::SKrajinou));
                    }
                }
                v.retain(|(k, _)| !k.is_empty());
                v.dedup();
                v
            })
            .collect();
        KatalogStanic { stanice, kluce }
    }

    /// Prečíta `stanice.json` (`katalog-stanic`); stanica bez označenia alebo názvu sa vynechá, neznáme polia sa
    /// preskočia, vyššia verzia sa odmietne.
    pub fn citaj(t: &str) -> Result<KatalogStanic, ChybaSuboru> {
        let j = otvor(t, FORMAT_KATALOGU, VERZIA_KATALOGU)?;
        let stanice = j
            .kluc("stanice")
            .map(Json::prvky)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|x| {
                Some(StanicaKatalogu {
                    id: text(x, "id")?,
                    nazov: text(x, "nazov")?,
                    krajina: text(x, "krajina").map(|k| k.to_ascii_uppercase()),
                    jazyk: text(x, "jazyk"),
                    poradie: crate::json::cislo(x, "poradie").map_or(3, |p| p.clamp(1.0, 9.0) as u8),
                    plati: zoznam_textov(x, "plati").iter().map(|k| k.to_ascii_uppercase()).collect(),
                    aliasy: zoznam_textov(x, "aliasy"),
                    aliasy_doma: zoznam_textov(x, "aliasyDoma"),
                    tvg_id: zoznam_textov(x, "tvgId"),
                    dvb: zoznam_textov(x, "dvb"),
                    zaniknuta: matches!(x.kluc("zaniknuta"), Some(Json::Bool(true))),
                })
            })
            .collect();
        Ok(KatalogStanic::zo_stanic(stanice))
    }

    pub fn stanice(&self) -> &[StanicaKatalogu] {
        &self.stanice
    }

    pub fn len(&self) -> usize {
        self.stanice.len()
    }

    pub fn is_empty(&self) -> bool {
        self.stanice.is_empty()
    }

    /// Stanica podľa trvalého označenia (aj s posunom `.plusN`).
    pub fn podla_id(&self, id: &str) -> Option<&StanicaKatalogu> {
        let zaklad = match id.rsplit_once(".plus") {
            Some((z, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => z,
            _ => id,
        };
        self.stanice.iter().find(|s| s.id == zaklad)
    }

    /// Platí názov stanice v krajine `kr`?
    fn plati_v(s: &StanicaKatalogu, kr: &str) -> bool {
        s.plati.iter().any(|p| p == kr)
            || s.krajina.as_deref() == Some(kr)
            || (s.plati.is_empty() && s.krajina.is_none())
    }

    /// Jediná stanica z kandidátov (zaniknutá ustúpi živej); viac = nejasné.
    fn jedina(&self, mut v: Vec<usize>) -> Option<usize> {
        v.sort_unstable();
        v.dedup();
        if v.len() > 1 {
            v.retain(|&i| !self.stanice[i].zaniknuta);
        }
        (v.len() == 1).then(|| v[0])
    }

    /// Kandidáti pre kľúč (`zhoda` = presná alebo začiatok) a krajinu.
    fn kandidati(&self, zhoda: impl Fn(&str) -> bool, krajina: Option<&str>) -> Option<usize> {
        let mut v: Vec<usize> = Vec::new();
        let mut doma_bez_krajiny = false;
        for (i, s) in self.stanice.iter().enumerate() {
            for (x, druh) in &self.kluce[i] {
                if !zhoda(x) {
                    continue;
                }
                let platny = match (krajina, druh) {
                    (Some(kr), DruhKluca::Bezny) => Self::plati_v(s, kr),
                    (Some(kr), _) => s.krajina.as_deref() == Some(kr),
                    (None, DruhKluca::Bezny) => true,
                    (None, DruhKluca::Domaci) => {
                        doma_bez_krajiny = true;
                        false
                    }
                    (None, DruhKluca::SKrajinou) => false,
                };
                if platny {
                    v.push(i);
                }
            }
        }
        match krajina {
            // so známou krajinou má prednosť domáca stanica
            Some(kr) => {
                if v.iter().any(|&i| self.stanice[i].krajina.as_deref() == Some(kr)) {
                    v.retain(|&i| self.stanice[i].krajina.as_deref() == Some(kr));
                }
                self.jedina(v)
            }
            // bez krajiny: názov, ktorý patrí viacerým staniciam (aj domácim aliasom), nejasný
            None => {
                let j = self.jedina(v.clone());
                if doma_bez_krajiny && j.is_some() {
                    return None;
                }
                j
            }
        }
    }

    /// Stanica podľa kľúča názvu a krajiny (pravidlá 1 a 2).
    fn podla_nazvu(&self, k: &str, krajina: Option<&str>) -> Option<usize> {
        if k.is_empty() {
            return None;
        }
        let presne = |x: &str| x == k;
        if self.kluce.iter().flatten().any(|(x, _)| presne(x)) {
            return self.kandidati(presne, krajina);
        }
        // skrátený názov (aspoň 10 znakov) – začína ním názov jedinej stanice
        if k.chars().count() >= 10 {
            return self.kandidati(|x: &str| x.starts_with(k), krajina);
        }
        None
    }

    /// Trvalé označenie stanice poskytovateľa; `krajina_zoznamu` = krajina, ktorú uvádza celý zoznam.
    /// Neznáma alebo nejasná stanica → `None`.
    pub fn najdi(&self, s: &StanicaPoskytovatela, krajina_zoznamu: Option<&str>) -> Option<TrvaleOznacenie> {
        let nazov = rozober_nazov(s.nazov);
        // tvg-id: číselné sa neberie; „Názov.sk“ = názov s krajinou; inak priama zhoda s poľom tvgId
        let tvg = s.tvg_id.map(str::trim).filter(|t| !t.is_empty() && !t.bytes().all(|b| b.is_ascii_digit()));
        let (mut podla_tvg, mut krajina_tvg) = (None, None);
        if let Some(t) = tvg {
            let priama: Vec<usize> = (0..self.stanice.len())
                .filter(|&i| self.stanice[i].tvg_id.iter().any(|x| x.eq_ignore_ascii_case(t)))
                .collect();
            podla_tvg = self.jedina(priama);
            if let Some((n, kr)) = t.rsplit_once('.')
                && let Some(kr) = dve_pismena(kr)
            {
                if podla_tvg.is_none() {
                    podla_tvg = self.podla_nazvu(&rozober_nazov(n).kluc, Some(&kr));
                }
                krajina_tvg = Some(kr);
            }
        }
        let krajina = krajina_tvg
            .or_else(|| nazov.krajina.clone())
            .or_else(|| krajina_zoznamu.map(str::to_ascii_uppercase));
        let podla_dvb = s.dvb.map(str::trim).filter(|d| !d.is_empty()).and_then(|d| {
            self.jedina(
                (0..self.stanice.len()).filter(|&i| self.stanice[i].dvb.iter().any(|x| x == d)).collect(),
            )
        });
        let podla_mena = self.podla_nazvu(&nazov.kluc, krajina.as_deref()).or_else(|| {
            let k = bez_tv(s.nazov).map(|k| rozober_nazov(&k).kluc)?;
            self.podla_nazvu(&k, krajina.as_deref())
        });
        // poistka: názov má prednosť pred tvg-id a anténou; bez názvu tvg-id, potom anténa
        let i = podla_mena.or(podla_tvg).or(podla_dvb)?;
        let zakladne = self.stanice[i].id.clone();
        let id =
            if nazov.posun_h > 0 { format!("{zakladne}.plus{}", nazov.posun_h) } else { zakladne.clone() };
        Some(TrvaleOznacenie { id, zakladne, posun_h: nazov.posun_h })
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn rozbor_nazvu() {
        let r = rozober_nazov("SK: Javor HD");
        assert_eq!((r.kluc.as_str(), r.krajina.as_deref(), r.posun_h), ("javor", Some("SK"), 0));
        let r = rozober_nazov("Javor +1 HD");
        assert_eq!((r.kluc.as_str(), r.posun_h), ("javor", 1));
        let r = rozober_nazov("Kinosál+ (CZ)");
        assert_eq!((r.kluc.as_str(), r.krajina.as_deref()), ("kinosalplus", Some("CZ")));
        assert_eq!(rozober_nazov("CZ|Breza 7 FHD").kluc, "breza7");
        // samotné „HD“ nie je kvalita, ale názov
        assert_eq!(rozober_nazov("HD").kluc, "hd");
        assert!(treba_obnovit(None, 100));
        assert!(!treba_obnovit(Some(100), 100 + OBNOVA_KATALOGU_S - 1));
        assert!(treba_obnovit(Some(100), 100 + OBNOVA_KATALOGU_S));
        assert!(treba_obnovit(Some(10 * 86_400), 0), "čas z budúcnosti");
    }
}

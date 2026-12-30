//! **H80 – voľba jazyka zvuku na živej stanici za behu** (napr. filmové stanice majú viac jazykov).
//!
//! ```text
//! prehrávač (KLÍČ) ── VolbaZvuku::dalsie(±1) ──▶ žiadosť ──▶ kontajner vo vlákne „lyra-prud“
//!                                                              │ 1. FrontaZvuku::vymen_stopy – starý zvuk z fronty
//!                                                              │    preč, poloha prehrávania zvuku T (obraz ostáva)
//!                                                              │ 2a. HLS vydanie (EXT-X-MEDIA): nový zvukový zoznam
//!                                                              │     od segmentu s časom T (hls.rs)
//!                                                              │ 2b. MPEG-TS s viacerými PID: pakety nového PID
//!                                                              │     z rezervy od T, potom živé ([`JedenZvuk`])
//!                                                              ▼ 3. pakety nového zvuku do fronty podľa času
//! ```
//!
//! - **Zoznam vydaní** ([`ZvukoveVydanie`]: jazyk, meno, kanály) a aktuálne vydanie vyplní kontajner pri otvorení;
//!   prehrávač ho číta cez [`VolbaZvuku::vydania`] a [`VolbaZvuku::aktualne`].
//! - **Poradie pri otvorení** ([`poradie_jazyka`]): zapamätaný jazyk stanice ([`VolbaZvuku::nova`]), potom
//!   cs → sk → en (vlastník), potom predvolené, potom prvé. **H83:** poradie z nastavení Domova (H79 – telefón
//!   alebo PC, [`VolbaZvuku::s_poradim`], [`poradie_jazyka_s`]); `povodny` v poradí = predvolené vydanie prúdu.
//! - **Jadro r5 vidí jednu zvukovú stopu** – prepnutie mení len to, odkiaľ jej pakety prichádzajú. Preto musí mať
//!   nové vydanie rovnaký kodek, časovú základňu a parametre zvuku ([`zhodny_zvuk`]); inak sa prepnúť bez
//!   prerušenia nedá a prehrávač otvorí stanicu znova s novým jazykom ([`VolbaZvuku::znova`]).
//! - **Chladne:** žiadosť je jeden atomický príznak (kontajner sa pozrie pri každom pakete bez zámku); rezerva
//!   ostatných PID je ohraničená ([`NAJVIAC_REZERVY`]) a nič sa nedekóduje navyše.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use orchidea_jadro::Vysledok;
use orchidea_media::cas::na_ns;
use orchidea_media::kontajner::{FormatKontajnera, Kontajner, Posun};
use orchidea_media::stopa::DruhStopy;
use orchidea_media::{Paket, Stopa};

use crate::vlakno::FrontaZvuku;

/// H80: poradie jazykov zvuku (vlastník: cs → sk → en → pôvodný).
pub const PORADIE_JAZYKOV: [&str; 3] = ["cs", "sk", "en"];
/// H83: „pôvodný jazyk“ v poradí z nastavení – predvolené vydanie prúdu (`DEFAULT=YES`, predvolená stopa), inak prvé.
pub const POVODNY: &str = "povodny";
/// H83: najviac jazykov v poradí.
const NAJVIAC_V_PORADI: usize = 8;

/// H83: predvolené poradie (vlastník 7. 12. 2026): cs → sk → en → pôvodný.
pub fn predvolene_poradie() -> Vec<String> {
    PORADIE_JAZYKOV.iter().map(|j| j.to_string()).chain([POVODNY.to_string()]).collect()
}

/// H83: poradie z nastavení Domova – základné jazyky ([`zakladny_jazyk`]: `ces` → `cs`), `povodny` ostáva, bez
/// opakovania a prázdnych, najviac 8; prázdne = [`predvolene_poradie`].
pub fn poradie_z_nastaveni(v: &[String]) -> Vec<String> {
    let mut p: Vec<String> = Vec::new();
    for j in v {
        let j = if j.trim() == POVODNY { POVODNY.to_string() } else { zakladny_jazyk(j) };
        if !j.is_empty() && !p.contains(&j) && p.len() < NAJVIAC_V_PORADI {
            p.push(j);
        }
    }
    if p.is_empty() { predvolene_poradie() } else { p }
}
/// Rezerva paketov nevybratých zvukových PID (B) – pri 192 kb/s na PID ≈ 40 s pre dva ďalšie jazyky.
pub const NAJVIAC_REZERVY: usize = 2 << 20;

/// Základný jazyk zo značky BCP 47 alebo ISO 639-2 (`cs-CZ`, `ces`, `cze` → `cs`) – len písmená, najviac 8.
pub fn zakladny_jazyk(j: &str) -> String {
    let z: String = j
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .trim()
        .chars()
        .filter(char::is_ascii_alphabetic)
        .take(8)
        .collect::<String>()
        .to_ascii_lowercase();
    match z.as_str() {
        "ces" | "cze" => "cs".into(),
        "slk" | "slo" => "sk".into(),
        "eng" => "en".into(),
        "deu" | "ger" => "de".into(),
        "hun" => "hu".into(),
        "pol" => "pl".into(),
        // H168: ďalšie jazyky ISO 639-2 (B aj T) → 639-1 – stopa súboru („fre“) a servera („fra“, „fr“) sa zhodujú
        _ => ISO_639_2
            .iter()
            .find(|(_, b, t)| z == *b || z == *t)
            .map_or(z.clone(), |(j, ..)| (*j).to_string()),
    }
}

/// **H168:** ISO 639-1 a ISO 639-2/B, 639-2/T (ISO 639-2:1998, tabuľka kódov) – jazyky, ktoré sa v stopách filmov
/// a staníc vyskytujú najčastejšie (čeština, slovenčina, angličtina … sú vyššie v [`zakladny_jazyk`]).
const ISO_639_2: [(&str, &str, &str); 42] = [
    ("fr", "fre", "fra"),
    ("es", "spa", "spa"),
    ("it", "ita", "ita"),
    ("pt", "por", "por"),
    ("nl", "dut", "nld"),
    ("ru", "rus", "rus"),
    ("uk", "ukr", "ukr"),
    ("be", "bel", "bel"),
    ("hr", "hrv", "hrv"),
    ("sr", "srp", "srp"),
    ("bs", "bos", "bos"),
    ("sl", "slv", "slv"),
    ("mk", "mac", "mkd"),
    ("bg", "bul", "bul"),
    ("ro", "rum", "ron"),
    ("el", "gre", "ell"),
    ("tr", "tur", "tur"),
    ("sv", "swe", "swe"),
    ("da", "dan", "dan"),
    ("no", "nor", "nor"),
    ("nb", "nob", "nob"),
    ("fi", "fin", "fin"),
    ("is", "ice", "isl"),
    ("et", "est", "est"),
    ("lv", "lav", "lav"),
    ("lt", "lit", "lit"),
    ("sq", "alb", "sqi"),
    ("ca", "cat", "cat"),
    ("ga", "gle", "gle"),
    ("ja", "jpn", "jpn"),
    ("zh", "chi", "zho"),
    ("ko", "kor", "kor"),
    ("hi", "hin", "hin"),
    ("ar", "ara", "ara"),
    ("he", "heb", "heb"),
    ("fa", "per", "fas"),
    ("th", "tha", "tha"),
    ("vi", "vie", "vie"),
    ("id", "ind", "ind"),
    ("ms", "may", "msa"),
    ("ta", "tam", "tam"),
    ("la", "lat", "lat"),
];

/// Zvukové vydanie na výber (HLS `EXT-X-MEDIA:TYPE=AUDIO` alebo zvuková stopa MPEG-TS) – nikdy adresa.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZvukoveVydanie {
    /// základný jazyk ([`zakladny_jazyk`]), `None` = neznámy
    pub jazyk: Option<String>,
    /// meno vydania (`NAME`) alebo stopy
    pub meno: Option<String>,
    pub kanalov: Option<u32>,
    /// predvolené (`DEFAULT=YES`, predvolená stopa)
    pub predvolene: bool,
}

/// Index vydania podľa poradia: `preferovany` jazyk, potom cs → sk → en, potom predvolené, potom prvé.
pub fn poradie_jazyka(v: &[ZvukoveVydanie], preferovany: Option<&str>) -> Option<usize> {
    poradie_jazyka_s(v, preferovany, &predvolene_poradie())
}

/// **H83:** ako [`poradie_jazyka`], ale s poradím z nastavení (`poradie` z [`poradie_z_nastaveni`]): `preferovany`
/// (zapamätaný jazyk stanice) má prednosť, potom jazyky poradia; `povodny` = predvolené vydanie, inak prvé.
pub fn poradie_jazyka_s(
    v: &[ZvukoveVydanie],
    preferovany: Option<&str>,
    poradie: &[String],
) -> Option<usize> {
    let povodne = || v.iter().position(|x| x.predvolene).or_else(|| (!v.is_empty()).then_some(0));
    let pref = preferovany.map(zakladny_jazyk).filter(|j| !j.is_empty());
    for j in pref.iter().chain(poradie).map(String::as_str) {
        if j == POVODNY {
            return povodne();
        }
        if let Some(i) = v.iter().position(|x| x.jazyk.as_deref() == Some(j)) {
            return Some(i);
        }
    }
    povodne()
}

/// **H408:** odkiaľ zvuk filmu je – do riadka denníka `FILM_ZVUK vyber=…`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhVyberu {
    /// samostatné zvukové vydanie HLS (`EXT-X-MEDIA:TYPE=AUDIO` s `URI`)
    Vydanie,
    /// zvuk v tom istom prúde ako obraz, zoznam ho uvádza ako vydanie bez `URI`
    VoVariante,
    /// zvuková stopa kontajnera (MPEG-TS, Matroska, MP4 – aj segmenty HLS so zvukom vnútri)
    Stopa,
}

impl DruhVyberu {
    /// Slovo do denníka.
    pub fn slovo(self) -> &'static str {
        match self {
            DruhVyberu::Vydanie => "vydanie",
            DruhVyberu::VoVariante => "vo_variante",
            DruhVyberu::Stopa => "stopa",
        }
    }
}

/// **H408 (X96 24. 12.: film IPTV cez HLS bez zvuku a čierna skrinka o zvuku nič):** čo kontajner pri otvorení
/// vybral – len počty, jazyk a dôvod (bez mien a adries). Prehrávač z toho píše riadok `FILM_ZVUK vyber=…`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VyberZvuku {
    pub druh: DruhVyberu,
    /// koľko vydaní alebo stôp bolo na výber
    pub ponuknutych: usize,
    /// poradie vybratého (od 0) medzi ponúknutými
    pub poradie: Option<usize>,
    /// základný jazyk vybratého ([`zakladny_jazyk`])
    pub jazyk: Option<String>,
    /// prečo práve toto: `jazyk`, `predvolene`, `prve`, `plan` (server S3), `zaloha` (vybraté sa neotvorilo alebo
    /// sa nedá dekódovať), `skupina_zoznamu` (variant skupinu zvuku neuvádza)
    pub dovod: &'static str,
    /// koľko vydaní sa pred vybratým neotvorilo
    pub neotvorenych: usize,
}

#[derive(Default)]
struct StavVolby {
    /// H408: čo kontajner pri otvorení vybral
    vyber: Option<VyberZvuku>,
    /// H408b: typ segmentov zvukového vydania, ktoré sa otváralo naposledy (`ts`, `fmp4`, `aac`, `ec3`, `mp3`, `?`)
    segmenty: Option<&'static str>,
    /// H408b: prvé vydanie, ktoré sa pri otvorení filmu neotvorilo – dôvod (bez adries) a typ jeho segmentov
    neotvorene: Option<(String, &'static str)>,
    vydania: Vec<ZvukoveVydanie>,
    /// **H168:** zvukové stopy kontajnera v poradí vydaní – (index v kontajneri, stopa); len pri [`JedenZvuk`]
    stopy: Vec<(usize, Stopa)>,
    aktualne: Option<usize>,
    ziadost: Option<usize>,
    /// H114 (H112 nález 1): vydanie, na ktoré sa práve prepína (kontajner si žiadosť zobral, nové vydanie sa ešte
    /// otvára) – ďalšie ◀ ▶ počíta od neho, nie od `aktualne`
    prebieha: Option<usize>,
    fronta: Option<Arc<dyn FrontaZvuku>>,
    /// prepnutie bez prerušenia nejde (iný kodek) – prehrávač otvorí stanicu znova s týmto vydaním
    znova: Option<usize>,
    /// H104: prepnutie na toto vydanie sa nepodarilo (zvukový zoznam sa neotvoril) – hrá doterajšie
    neuspech: Option<usize>,
    /// riadky do záznamu prehrávača (len jazyky a počty)
    hlasenia: Vec<String>,
    /// **H451:** kontajner HLS otvoril vydanie s iným kodekom – prehrávač má vymeniť dekodér zvuku pre túto stopu
    /// ([`VolbaZvuku::treba_dekoder`])
    dekoder: Option<(usize, Stopa)>,
    /// H451: odpoveď prehrávača na výmenu dekodéra ([`VolbaZvuku::dekoder_vymeneny`])
    odpoved_dekodera: Option<(usize, Result<(), String>)>,
    /// H451: posledné hlásenie neúspešného prepnutia (`nepodarilo`, `nejde`) – dôvod do riadka `FILM_ZVUK_PREPNUTIE`
    dovod_neuspechu: Option<String>,
    /// **H349:** prehrávač vie vymeniť dekodér zvuku za behu (`Prehravanie::vymen_zvuk`) – [`JedenZvuk`] prepne aj na
    /// stopu s iným kodekom či parametrami (prehrávač ju pred žiadosťou overil a dekodér už vymenil)
    vymena_dekodera: bool,
}

/// H80: voľba zvuku zdieľaná medzi prehrávačom (slučka KLÍČA) a kontajnerom (vlákno sťahovania).
pub struct VolbaZvuku {
    preferovany: Option<String>,
    /// H83: poradie jazykov z nastavení Domova ([`poradie_z_nastaveni`])
    poradie: Vec<String>,
    /// vydanie, ktoré si človek vybral ([`VolbaZvuku::s_vydanim`])
    ziadane: Option<usize>,
    stav: Mutex<StavVolby>,
    /// rýchla otázka kontajnera pri každom pakete (bez zámku)
    ziadost: AtomicBool,
}

impl std::fmt::Debug for VolbaZvuku {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = self.zamkni();
        write!(f, "VolbaZvuku({} vydaní, aktuálne {:?})", s.vydania.len(), s.aktualne)
    }
}

impl VolbaZvuku {
    /// Nová voľba; `preferovany` = zapamätaný jazyk stanice (nastavenia IPTV); poradie predvolené.
    pub fn nova(preferovany: Option<&str>) -> Arc<VolbaZvuku> {
        VolbaZvuku::s_poradim(preferovany, &[])
    }

    /// **H83:** nová voľba s poradím jazykov z nastavení Domova (prázdne = predvolené cs → sk → en → pôvodný).
    pub fn s_poradim(preferovany: Option<&str>, poradie: &[String]) -> Arc<VolbaZvuku> {
        VolbaZvuku::zostav(preferovany, poradie, None)
    }

    /// Voľba pre nové otvorenie s vydaním `ziadane` (poradie v [`VolbaZvuku::vydania`] predošlého otvorenia); `None` =
    /// podľa poradia jazykov. Pre prehrávač, ktorý zvuk mení novým otvorením zdroja.
    pub fn s_vydanim(poradie: &[String], ziadane: Option<usize>) -> Arc<VolbaZvuku> {
        VolbaZvuku::zostav(None, poradie, ziadane)
    }

    fn zostav(preferovany: Option<&str>, poradie: &[String], ziadane: Option<usize>) -> Arc<VolbaZvuku> {
        Arc::new(VolbaZvuku {
            preferovany: preferovany.map(zakladny_jazyk).filter(|j| !j.is_empty()),
            poradie: poradie_z_nastaveni(poradie),
            ziadane,
            stav: Mutex::new(StavVolby::default()),
            ziadost: AtomicBool::new(false),
        })
    }

    fn zamkni(&self) -> MutexGuard<'_, StavVolby> {
        self.stav.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Zapamätaný jazyk stanice (ak bol).
    pub fn preferovany(&self) -> Option<&str> {
        self.preferovany.as_deref()
    }

    pub(crate) fn ziadane(&self) -> Option<usize> {
        self.ziadane
    }

    /// H83: poradie jazykov (z nastavení alebo predvolené).
    pub fn poradie(&self) -> &[String] {
        &self.poradie
    }

    /// Vydania na výber (prázdne = stanica má jeden zvuk alebo sa ešte otvára).
    pub fn vydania(&self) -> Vec<ZvukoveVydanie> {
        self.zamkni().vydania.clone()
    }

    /// Práve hrajúce vydanie.
    pub fn aktualne(&self) -> Option<usize> {
        self.zamkni().aktualne
    }

    /// **H168:** kam sa ide – čakajúca žiadosť, potom vydanie, ktoré sa otvára, potom hrajúce (ako [`VolbaZvuku::dalsie`]).
    pub fn ciel(&self) -> Option<usize> {
        let s = self.zamkni();
        s.ziadost.or(s.prebieha).or(s.aktualne)
    }

    /// **H114:** vydanie, na ktoré sa práve prepína (nové sa otvára), `None` = neprepína sa.
    pub fn prebieha(&self) -> Option<usize> {
        self.zamkni().prebieha
    }

    /// Fronta vlákna, z ktorej sa pri prepnutí zahodí starý zvuk (prehrávač ju nastaví po otvorení).
    pub fn nastav_frontu(&self, f: Arc<dyn FrontaZvuku>) {
        self.zamkni().fronta = Some(f);
    }

    /// Prepne na ďalšie (`krok` 1) alebo predošlé (−1) vydanie; vráti cieľ (`None` = nie je na výber).
    /// **H114:** počíta od toho, kam sa práve ide – čakajúca žiadosť, potom vydanie, ktoré sa otvára
    /// ([`VolbaZvuku::prebieha`]), potom hrajúce; pri rýchlom stláčaní posunie každé stlačenie o jedno vydanie.
    pub fn dalsie(&self, krok: isize) -> Option<usize> {
        let mut s = self.zamkni();
        let n = s.vydania.len();
        if n < 2 {
            return None;
        }
        let od = s.ziadost.or(s.prebieha).or(s.aktualne).unwrap_or(0) as isize;
        let ciel = (od + krok).rem_euclid(n as isize) as usize;
        s.ziadost = Some(ciel);
        self.ziadost.store(true, Ordering::Release);
        zobud(s);
        Some(ciel)
    }

    /// Prepne na vydanie `i`.
    pub fn prepni(&self, i: usize) -> bool {
        let mut s = self.zamkni();
        if i >= s.vydania.len() {
            return false;
        }
        s.ziadost = Some(i);
        self.ziadost.store(true, Ordering::Release);
        zobud(s);
        true
    }

    /// **H349:** prehrávač vymieňa dekodér zvuku sám (film S3, novinka `zvuk_bez_restartu`) – [`JedenZvuk`] prepne
    /// aj na stopu s iným kodekom či parametrami a jadru ju odovzdá ako novú zvukovú stopu. Prehrávač smie žiadať
    /// takú stopu ([`VolbaZvuku::prepni`]) **až po** úspešnej výmene dekodéra a vždy s posunom na tú istú polohu.
    /// Stanice IPTV ju nezapínajú (bez zmeny: iný kodek → stanica sa otvorí znova).
    pub fn povol_vymenu_dekodera(&self) {
        self.zamkni().vymena_dekodera = true;
    }

    /// **H349:** zapnutá výmena dekodéra ([`VolbaZvuku::povol_vymenu_dekodera`]).
    pub fn vymena_dekodera(&self) -> bool {
        self.zamkni().vymena_dekodera
    }

    /// **H451 (vlastník 25. 12.: film so stopami „čeština AAC“ a „čeština E-AC-3“ – na E-AC-3 sa prepnúť nedalo):**
    /// kontajner HLS otvoril vydanie `i` s iným kodekom či parametrami a čaká, kým prehrávač vymení dekodér zvuku
    /// pre stopu `Stopa` (`Prehravanie::vymen_zvuk`) – zoberie žiadosť. Prehrávač odpovie
    /// [`VolbaZvuku::dekoder_vymeneny`]; starý zvuk hrá, kým odpoveď nepríde.
    pub fn treba_dekoder(&self) -> Option<(usize, Stopa)> {
        self.zamkni().dekoder.take()
    }

    /// **H451:** odpoveď prehrávača na [`VolbaZvuku::treba_dekoder`] – `Ok` = jadro už dekóduje novú stopu (pakety
    /// zvuku zahadzuje, kým kontajner nepovie [`VolbaZvuku::aktualne`] = `i`, potom ich má prijímať), `Err` = dekodér
    /// nejde (dôvod bez adries) – kontajner nové vydanie zahodí a hrá doterajšie. Zobudí vlákno kontajnera.
    pub fn dekoder_vymeneny(&self, i: usize, r: Result<(), String>) {
        let mut s = self.zamkni();
        s.odpoved_dekodera = Some((i, r));
        zobud(s);
    }

    /// Prepnutie bez prerušenia nešlo (iný kodek) – vydanie, s ktorým treba stanicu otvoriť znova (raz).
    pub fn znova(&self) -> Option<usize> {
        self.zamkni().znova.take()
    }

    /// **H104:** žiadané vydanie, na ktoré sa prepnúť nepodarilo (od posledného volania) – hrá ďalej
    /// [`VolbaZvuku::aktualne`]; prehrávač vráti OSD na skutočný jazyk.
    pub fn neuspech(&self) -> Option<usize> {
        self.zamkni().neuspech.take()
    }

    /// **H451:** dôvod posledného neúspešného prepnutia (text kontajnera bez adries; zoberie ho).
    pub fn dovod_neuspechu(&self) -> Option<String> {
        self.zamkni().dovod_neuspechu.take()
    }

    /// Riadky do záznamu od posledného volania.
    pub fn hlasenia(&self) -> Vec<String> {
        std::mem::take(&mut self.zamkni().hlasenia)
    }

    /// **H168:** zvukové stopy kontajnera v poradí vydaní – (index stopy v kontajneri, stopa); prázdne = kontajner
    /// nie je obalený [`JedenZvuk`] (jedna zvuková stopa, HLS so samostatnými vydaniami).
    pub fn stopy_kontajnera(&self) -> Vec<(usize, Stopa)> {
        self.zamkni().stopy.clone()
    }

    /// **H408:** čo kontajner pri otvorení vybral (`None` = kontajner výber nerobil – jediná stopa, bez zvuku).
    pub fn vyber(&self) -> Option<VyberZvuku> {
        self.zamkni().vyber.clone()
    }

    // --- strana kontajnera ---

    /// H408: zapíše výber kontajnera pri otvorení ([`VolbaZvuku::vyber`]).
    pub(crate) fn nastav_vyber(&self, v: VyberZvuku) {
        self.zamkni().vyber = Some(v);
    }

    /// **H408b (X96 24. 12.: `FILM_ZVUK … dovod=neotvorene neotvorenych=4` bez dôvodu):** typ segmentov zvukového
    /// vydania, ktoré sa otváralo naposledy – `ts`, `fmp4`, `aac`, `ec3`, `mp3` alebo `?` (zoznam vydania sa načítal);
    /// `None` = žiadne vydanie sa neotváralo alebo sa nenačítal ani jeho zoznam.
    pub fn segmenty(&self) -> Option<&'static str> {
        self.zamkni().segmenty
    }

    /// **H408b:** prvé zvukové vydanie, ktoré sa pri otvorení filmu neotvorilo – dôvod (text chyby bez adries) a typ
    /// jeho segmentov (`?` = nenačítal sa ani zoznam vydania). Do riadka `FILM_ZVUK … chyba=`.
    pub fn neotvorene(&self) -> Option<(String, &'static str)> {
        self.zamkni().neotvorene.clone()
    }

    /// H408b: typ segmentov práve otváraného vydania (kontajner HLS po načítaní jeho zoznamu); `None` pred pokusom.
    pub(crate) fn nastav_segmenty(&self, typ: Option<&'static str>) {
        self.zamkni().segmenty = typ;
    }

    /// H408b: vydanie sa pri otvorení filmu neotvorilo – zapamätá sa prvé (dôvod a typ segmentov z posledného pokusu).
    pub(crate) fn nastav_neotvorene(&self, dovod: String) {
        let mut s = self.zamkni();
        if s.neotvorene.is_none() {
            let typ = s.segmenty.unwrap_or("?");
            s.neotvorene = Some((dovod, typ));
        }
    }

    /// **H408:** kontajner filmu sa otvára znova s tou istou voľbou (poistka cesty zvuku H229 – prehrávač po
    /// odmietnutom priechode či výstupe otvorí film ešte raz): stav predošlého otvorenia preč. Inak by obal
    /// ([`obal_so_stopou`], [`obal_bez_planu`]) podľa starých vydaní nechal kontajner neobalený – jadro by dostalo
    /// všetky zvukové stopy (hrala by prvá, nie vybratá) a voľba v OSD by nič nerobila. Poradie jazykov, zapamätaný
    /// jazyk, fronta, povolená výmena dekodéra a neprečítané hlásenia ostávajú.
    pub(crate) fn nove_otvorenie(&self) {
        let mut s = self.zamkni();
        s.vyber = None;
        s.segmenty = None;
        s.neotvorene = None;
        s.vydania.clear();
        s.stopy.clear();
        s.aktualne = None;
        s.ziadost = None;
        s.prebieha = None;
        s.znova = None;
        s.neuspech = None;
        s.dekoder = None;
        s.odpoved_dekodera = None;
        self.ziadost.store(false, Ordering::Release);
    }

    pub(crate) fn nastav_vydania(&self, v: Vec<ZvukoveVydanie>, aktualne: Option<usize>) {
        let mut s = self.zamkni();
        s.vydania = v;
        s.aktualne = aktualne;
        s.ziadost = None;
        s.prebieha = None;
        self.ziadost.store(false, Ordering::Release);
    }

    /// Čakajúca žiadosť o prepnutie (zoberie ju). **H114:** [`Ziadost::Prepni`] urobí z cieľa prebiehajúce
    /// prepnutie ([`VolbaZvuku::prebieha`]) v tom istom zámku – medzi žiadosťou a otváraním nie je chvíľa, keď by
    /// ◀ ▶ počítalo od hrajúceho vydania. Žiadosť o vydanie, ktoré sa už otvára, sa zahodí (otváranie sa
    /// nereštartuje); žiadosť o hrajúce vydanie počas otvárania iného = [`Ziadost::Zrus`].
    pub(crate) fn ziadost(&self) -> Option<Ziadost> {
        if !self.ziadost.swap(false, Ordering::AcqRel) {
            return None;
        }
        let mut s = self.zamkni();
        let i = s.ziadost.take()?;
        if Some(i) == s.aktualne {
            let p = s.prebieha.take()?;
            let riadok = format!(
                "Zvuk: späť na {} – otváranie {} zrušené",
                popis(&s.vydania, i),
                popis(&s.vydania, p)
            );
            s.hlasenia.push(riadok);
            return Some(Ziadost::Zrus);
        }
        if Some(i) == s.prebieha {
            return None;
        }
        s.prebieha = Some(i);
        Some(Ziadost::Prepni(i))
    }

    /// H451: kontajner čaká na výmenu dekodéra pre vydanie `i` so stopou `s` ([`VolbaZvuku::treba_dekoder`]).
    pub(crate) fn ziadaj_dekoder(&self, i: usize, s: Stopa, riadok: String) {
        let mut st = self.zamkni();
        st.odpoved_dekodera = None;
        st.dekoder = Some((i, s));
        st.hlasenia.push(riadok);
    }

    /// H451: odpoveď prehrávača na výmenu dekodéra (zoberie ju).
    pub(crate) fn odpoved_dekodera(&self) -> Option<(usize, Result<(), String>)> {
        self.zamkni().odpoved_dekodera.take()
    }

    /// H451: výmena dekodéra sa ruší (iná žiadosť, posun) – nevybavená žiadosť aj odpoveď preč.
    pub(crate) fn zrus_dekoder(&self) {
        let mut s = self.zamkni();
        s.dekoder = None;
        s.odpoved_dekodera = None;
    }

    pub(crate) fn fronta(&self) -> Option<Arc<dyn FrontaZvuku>> {
        self.zamkni().fronta.clone()
    }

    pub(crate) fn hotovo(&self, i: usize, riadok: String) {
        let mut s = self.zamkni();
        s.aktualne = Some(i);
        s.dokoncene(i);
        s.hlasenia.push(riadok);
    }

    pub(crate) fn nejde(&self, i: usize, riadok: String) {
        let mut s = self.zamkni();
        s.znova = Some(i);
        s.dokoncene(i);
        s.dovod_neuspechu = Some(riadok.clone());
        s.hlasenia.push(riadok);
    }

    /// H104: prepnutie na `i` sa nepodarilo, hrá doterajšie vydanie.
    pub(crate) fn nepodarilo(&self, i: usize, riadok: String) {
        let mut s = self.zamkni();
        s.neuspech = Some(i);
        s.dokoncene(i);
        s.dovod_neuspechu = Some(riadok.clone());
        s.hlasenia.push(riadok);
    }
}

/// **H114:** žiadosť prehrávača pre kontajner ([`VolbaZvuku::ziadost`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ziadost {
    /// prepnúť na vydanie `i` (kontajner ho ukončí cez `hotovo`, `nejde` alebo `nepodarilo`)
    Prepni(usize),
    /// vlastník sa vrátil na hrajúce vydanie, kým sa iné otváralo – otváranie zrušiť, hrá ďalej doterajšie
    Zrus,
}

impl StavVolby {
    /// H114: prepnutie na `i` skončilo (hotové, nejde, nepodarilo sa) – už neprebieha.
    fn dokoncene(&mut self, i: usize) {
        if self.prebieha == Some(i) {
            self.prebieha = None;
        }
    }
}

/// H104: žiadosť o prepnutie zobudí vlákno kontajnera, ak spí na budík (zámok voľby sa pustí pred zámkom fronty).
fn zobud(s: MutexGuard<'_, StavVolby>) {
    let f = s.fronta.clone();
    drop(s);
    if let Some(f) = f {
        f.zobud();
    }
}

/// H80: riadok hostiteľ → prehrávač: `PRUD_ZVUK dalsi` (`krok` > 0) alebo `PRUD_ZVUK predosly`.
pub fn riadok_ziadosti(krok: isize) -> String {
    format!("PRUD_ZVUK {}", if krok >= 0 { "dalsi" } else { "predosly" })
}

/// H80: krok z riadku `PRUD_ZVUK …` (+1 / −1).
pub fn ziadost_z_riadku(r: &str) -> Option<isize> {
    match r.trim().strip_prefix("PRUD_ZVUK ")?.trim() {
        "dalsi" => Some(1),
        "predosly" => Some(-1),
        _ => None,
    }
}

/// H80: riadok prehrávač → hostiteľ po prepnutí na žiadosť vlastníka: `PRUD_ZVUK_VOLBA jazyk=<jazyk>` –
/// hostiteľ si jazyk zapamätá pre stanicu.
pub fn riadok_volby(jazyk: &str) -> String {
    format!("PRUD_ZVUK_VOLBA jazyk={}", zakladny_jazyk(jazyk))
}

/// H80: jazyk z riadku `PRUD_ZVUK_VOLBA jazyk=…` (len písmená, [`zakladny_jazyk`]).
pub fn volba_z_riadku(r: &str) -> Option<String> {
    let j = zakladny_jazyk(r.trim().strip_prefix("PRUD_ZVUK_VOLBA jazyk=")?);
    (!j.is_empty()).then_some(j)
}

/// Jadro môže nový zvuk dekódovať tým istým dekodérom a výstupom: rovnaký kodek, časová základňa a parametre.
pub fn zhodny_zvuk(a: &Stopa, b: &Stopa) -> bool {
    a.kodek == b.kodek && a.zakladna == b.zakladna && a.zvuk == b.zvuk
}

/// **H168 (kontrola H178 D1):** zhoda pre prepnutie zvukovej stopy **súboru** (Matroska, MP4) bez nového dekodéra –
/// navyše tá istá konfigurácia kodeku (`CodecPrivate`, `esds` = AudioSpecificConfig, `OpusHead`) a oneskorenie
/// kodeku. Jadro dekóduje novú stopu dekodérom nastaveným podľa prvej: AAC LC a HE-AAC majú v kontajneri rovnakú
/// výstupnú frekvenciu (`ParametreZvuku`), ale iný ASC – dekodér LC by HE-AAC dekódoval bez SBR a hodiny zvuku by
/// išli dvakrát rýchlo. MPEG-TS (ADTS – hlavička v každom rámci, H80) stačí [`zhodny_zvuk`]. Nezhoda = nový prehrávač.
pub fn zhodny_zvuk_suboru(a: &Stopa, b: &Stopa) -> bool {
    zhodny_zvuk(a, b)
        && a.konfiguracia == b.konfiguracia
        && a.oneskorenie_kodeku_ns == b.oneskorenie_kodeku_ns
}

/// **H168 (kontrola H178 d5):** zvuk, ktorý prehrávač filmu dekóduje vlastným dekodérom (profil S3: AAC aj HE-AAC,
/// AC-3, FLAC, MP3, MP2, Opus, Vorbis, PCM); DTS a TrueHD nie. **H229:** E-AC-3 áno, keď ho vie dekodér AC-3
/// (H228) – jedno miesto s prehrávačom: `orchidea_media::zvuk::vlastny_dekoder`.
pub fn dekodovatelny_zvuk(k: &orchidea_media::Kodek) -> bool {
    orchidea_media::zvuk::dekoduje_vlastny(k)
}

/// **H408:** zvuková stopa, ktorú prehrávač naozaj zahrá – pozná jej parametre (frekvencia, kanály; MPEG-TS ich číta
/// z prvých rámcov) a má na ňu dekodér ([`dekodovatelny_zvuk`]). Bez parametrov jadro dekodér nevytvorí.
pub fn hratelny_zvuk(s: &Stopa) -> bool {
    s.druh == DruhStopy::Zvuk && s.zvuk.is_some() && dekodovatelny_zvuk(&s.kodek)
}

/// Výber zo stôp `kandidati` (indexy do `stopy`): `preferovany` jazyk a jazyky poradia po `povodny` (v jazyku
/// najprv predvolená stopa), potom predvolená stopa, potom prvá. Vráti index a dôvod.
fn vyber_stopy(
    stopy: &[Stopa],
    kandidati: &[usize],
    preferovany: Option<&str>,
    poradie: &[String],
) -> Option<(usize, &'static str)> {
    let jazyk = |i: usize| stopy[i].jazyk.as_deref().map(zakladny_jazyk).filter(|j| !j.is_empty());
    let pref = preferovany.map(zakladny_jazyk).filter(|j| !j.is_empty());
    for j in pref.iter().chain(poradie).map(String::as_str) {
        if j == POVODNY {
            break;
        }
        let v_jazyku: Vec<usize> =
            kandidati.iter().copied().filter(|&i| jazyk(i).as_deref() == Some(j)).collect();
        if let Some(&prva) = v_jazyku.first() {
            let i = v_jazyku.iter().copied().find(|&i| stopy[i].predvolena).unwrap_or(prva);
            return Some((i, "jazyk"));
        }
    }
    kandidati
        .iter()
        .copied()
        .find(|&i| stopy[i].predvolena)
        .map(|i| (i, "predvolene"))
        .or_else(|| kandidati.first().map(|&i| (i, "prve")))
}

/// **H408 – zvuková stopa kontajnera bez plánu servera** (film a diel IPTV: zvuk v tom istom MPEG-TS, MKV či MP4 ako
/// obraz): poradie jazykov z nastavení krabičky ako pri živej stanici (`poradie` – [`VolbaZvuku::poradie`];
/// `povodny` = predvolená stopa, inak prvá), ale **len zo stôp, ktoré prehrávač zahrá** ([`hratelny_zvuk`]) – prvá
/// česká stopa môže byť DTS (bez zvuku) alebo bez parametrov. Dôvod `zaloha` = stopa, ktorá by vyhrala bez ohľadu
/// na dekodér, sa zahrať nedá. Nič hrateľné → tá stopa aj tak (jadro ohlási, prečo zvuk nejde). Vráti index
/// v `stopy` a dôvod (`jazyk`, `predvolene`, `prve`, `zaloha`); `None` = kontajner zvuk nemá.
pub fn stopa_bez_planu(
    stopy: &[Stopa],
    preferovany: Option<&str>,
    poradie: &[String],
) -> Option<(usize, &'static str)> {
    let zvukove: Vec<usize> = (0..stopy.len()).filter(|&i| stopy[i].druh == DruhStopy::Zvuk).collect();
    let hratelne: Vec<usize> = zvukove.iter().copied().filter(|&i| hratelny_zvuk(&stopy[i])).collect();
    let idealna = vyber_stopy(stopy, &zvukove, preferovany, poradie)?;
    Some(match vyber_stopy(stopy, &hratelne, preferovany, poradie) {
        Some((i, d)) if i == idealna.0 => (i, d),
        Some((i, _)) => (i, "zaloha"),
        None => idealna,
    })
}

/// **H408 (X96 24. 12.: film IPTV cez HLS bez zvuku, v prehrávači žiadna voľba zvuku):** ako [`obal_so_stopou`] pre
/// prehrávanie **bez plánu servera** – zvukovú stopu vyberie [`stopa_bez_planu`] (poradie jazykov voľby, len
/// hrateľné stopy) a výber zapíše do voľby ([`VolbaZvuku::vyber`] – riadok `FILM_ZVUK`). HLS so samostatnými
/// vydaniami (voľbu vyplnil sám) vráti bez zmeny.
pub fn obal_bez_planu(k: Box<dyn Kontajner>, volba: &Arc<VolbaZvuku>) -> Box<dyn Kontajner> {
    let zvukovych = k.stopy().iter().filter(|s| s.druh == DruhStopy::Zvuk).count();
    if zvukovych == 0 || !volba.vydania().is_empty() {
        return k;
    }
    let vybrata = stopa_bez_planu(k.stopy(), volba.preferovany(), volba.poradie());
    // jediná stopa z vydania HLS (výber už zapísal kontajner HLS) ostáva; inak platí výber stopy
    if let Some((i, dovod)) = vybrata.filter(|_| zvukovych >= 2 || volba.vyber().is_none()) {
        let s = &k.stopy()[i];
        volba.nastav_vyber(VyberZvuku {
            druh: DruhVyberu::Stopa,
            ponuknutych: zvukovych,
            poradie: Some(k.stopy()[..i].iter().filter(|x| x.druh == DruhStopy::Zvuk).count()),
            jazyk: s.jazyk.as_deref().map(zakladny_jazyk).filter(|j| !j.is_empty()),
            dovod,
            neotvorenych: 0,
        });
    }
    obal_so_stopou(k, volba, vybrata.map(|x| x.0))
}

/// Text vydania do záznamu: `cs (2/3)`.
pub fn popis(v: &[ZvukoveVydanie], i: usize) -> String {
    let j = v.get(i).and_then(|x| x.jazyk.clone()).unwrap_or_else(|| "?".into());
    format!("{j} ({}/{})", i + 1, v.len())
}

fn vydanie_stopy(s: &Stopa) -> ZvukoveVydanie {
    ZvukoveVydanie {
        jazyk: s.jazyk.as_deref().map(zakladny_jazyk).filter(|j| !j.is_empty()),
        meno: s.meno.clone(),
        kanalov: s.zvuk.map(|z| u32::from(z.kanalov)),
        predvolene: s.predvolena,
    }
}

/// H80: **MPEG-TS s viacerými zvukovými PID** (jeden jazyk na PID) – jadro dostane jednu zvukovú stopu, pakety
/// ostatných PID idú do ohraničenej rezervy. Prepnutie: starý zvuk z fronty vlákna preč (poloha prehrávania T),
/// pakety nového PID s časom za T z rezervy a potom živé – bez nového spojenia a bez prerušenia obrazu.
pub struct JedenZvuk {
    k: Box<dyn Kontajner>,
    /// stopy pre jadro: všetky okrem zvukových + jedna zvuková na mieste prvej
    stopy: Vec<Stopa>,
    /// index vnútornej stopy → index pre jadro (`None` = zvuková stopa, rozhoduje [`JedenZvuk::vybrata`])
    mapa: Vec<Option<usize>>,
    /// vnútorné indexy zvukových stôp (poradie = poradie vydaní)
    zvukove: Vec<usize>,
    vybrata: usize,
    /// index zvukovej stopy pre jadro
    zvuk: usize,
    rezerva: VecDeque<Paket>,
    rezerva_bajtov: usize,
    na_vydanie: VecDeque<Paket>,
    /// čas posledného odovzdaného zvukového paketu (ns) – poloha bez fronty vlákna
    posledny_zvuk: Option<i64>,
    volba: Arc<VolbaZvuku>,
}

impl std::fmt::Debug for JedenZvuk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "JedenZvuk({} zvukových stôp, vybratá {}, {:?})", self.zvukove.len(), self.vybrata, self.k)
    }
}

/// Obalí kontajner, ak má aspoň dve zvukové stopy a voľbu ešte nevyplnil (HLS so samostatnými vydaniami ju
/// vyplní sám); inak ho vráti bez zmeny.
pub fn obal(k: Box<dyn Kontajner>, volba: &Arc<VolbaZvuku>) -> Box<dyn Kontajner> {
    obal_so_stopou(k, volba, None)
}

/// **H168 (vlastník 9. 12., bod 13 – zmena zvuku filmu S3 nič neurobila):** ako [`obal`], ale začne zvukovou
/// stopou kontajnera `stopa` (index v `k.stopy()`), ak je zvuková – priamy prúd S3 začne stopou, ktorú vybral plán
/// servera alebo vlastník v OSD (predtým jadro vzalo predvolenú stopu súboru a voľbu nikto neuplatnil). Bez nej
/// poradie jazykov ako pri staniciach.
pub fn obal_so_stopou(
    k: Box<dyn Kontajner>,
    volba: &Arc<VolbaZvuku>,
    stopa: Option<usize>,
) -> Box<dyn Kontajner> {
    let zvukove: Vec<usize> =
        (0..k.stopy().len()).filter(|&i| k.stopy()[i].druh == DruhStopy::Zvuk).collect();
    if zvukove.len() < 2 || !volba.vydania().is_empty() {
        return k;
    }
    let vydania: Vec<ZvukoveVydanie> = zvukove.iter().map(|&i| vydanie_stopy(&k.stopy()[i])).collect();
    let vybrata = stopa
        .and_then(|s| zvukove.iter().position(|&z| z == s))
        .or_else(|| poradie_jazyka_s(&vydania, volba.preferovany(), volba.poradie()))
        .unwrap_or(0);
    volba.zamkni().stopy = zvukove.iter().map(|&i| (i, k.stopy()[i].clone())).collect();
    let mut stopy = Vec::new();
    let mut mapa = Vec::new();
    let mut zvuk = 0;
    for (i, s) in k.stopy().iter().enumerate() {
        if s.druh == DruhStopy::Zvuk {
            mapa.push(None);
            if i == zvukove[0] {
                zvuk = stopy.len();
                stopy.push(k.stopy()[zvukove[vybrata]].clone());
            }
        } else {
            mapa.push(Some(stopy.len()));
            stopy.push(s.clone());
        }
    }
    volba.nastav_vydania(vydania, Some(vybrata));
    Box::new(JedenZvuk {
        k,
        stopy,
        mapa,
        zvukove,
        vybrata,
        zvuk,
        rezerva: VecDeque::new(),
        rezerva_bajtov: 0,
        na_vydanie: VecDeque::new(),
        posledny_zvuk: None,
        volba: volba.clone(),
    })
}

impl JedenZvuk {
    fn cas(&self, p: &Paket) -> Option<i64> {
        na_ns(p.pts.or(p.dts)?, self.k.stopy().get(p.stopa)?.zakladna)
    }

    fn do_rezervy(&mut self, p: Paket) {
        self.rezerva_bajtov += p.data.len();
        self.rezerva.push_back(p);
        while self.rezerva_bajtov > NAJVIAC_REZERVY {
            match self.rezerva.pop_front() {
                Some(x) => self.rezerva_bajtov -= x.data.len(),
                None => break,
            }
        }
    }

    fn prepni(&mut self, i: usize) {
        let vydania = self.volba.vydania();
        let Some(&nova) = self.zvukove.get(i) else {
            self.volba.nepodarilo(i, format!("TS: zvuk {} nie je – hrá doterajší", popis(&vydania, i)));
            return;
        };
        let vymena = self.volba.vymena_dekodera();
        if !vymena && !zhodny_zvuk(&self.stopy[self.zvuk], &self.k.stopy()[nova]) {
            self.volba.nejde(
                i,
                format!(
                    "TS: zvuk {} má iný kodek alebo parametre – stanica sa otvorí znova",
                    popis(&vydania, i)
                ),
            );
            return;
        }
        let t = self.volba.fronta().and_then(|f| f.vymen_stopy(&[self.zvuk])).or(self.posledny_zvuk);
        // (poradie: zhoda kodeku je overená vyššie – starý zvuk sa z fronty zahodí, až keď nový určite pôjde)
        // nevydané pakety starého zvuku (čakajúce) do rezervy – pri návrate späť sa zídu
        let stara = self.zvukove[self.vybrata];
        for mut p in std::mem::take(&mut self.na_vydanie) {
            p.stopa = stara;
            self.do_rezervy(p);
        }
        let mut nove = VecDeque::new();
        let mut ostatne = VecDeque::new();
        for p in std::mem::take(&mut self.rezerva) {
            if p.stopa == nova {
                if t.is_none_or(|t| self.cas(&p).is_some_and(|c| c > t)) {
                    nove.push_back(p);
                }
            } else {
                ostatne.push_back(p);
            }
        }
        self.rezerva_bajtov = ostatne.iter().map(|p| p.data.len()).sum();
        self.rezerva = ostatne;
        let z_rezervy = nove.len();
        self.na_vydanie = nove
            .into_iter()
            .map(|mut p| {
                p.stopa = self.zvuk;
                p
            })
            .collect();
        self.vybrata = i;
        if vymena {
            // H349: jadro dekóduje novú stopu novým dekodérom – aj čas jej paketov podľa nej
            self.stopy[self.zvuk] = self.k.stopy()[nova].clone();
        }
        self.volba.hotovo(
            i,
            format!(
                "TS: zvuk prepnutý na {}, z rezervy {z_rezervy} paketov, od {} ms",
                popis(&vydania, i),
                t.map_or(-1, |t| t / 1_000_000)
            ),
        );
    }
}

impl Kontajner for JedenZvuk {
    fn format(&self) -> FormatKontajnera {
        self.k.format()
    }

    fn stopy(&self) -> &[Stopa] {
        &self.stopy
    }

    fn trvanie_ns(&self) -> Option<i64> {
        self.k.trvanie_ns()
    }

    fn zaciatok_ns(&self) -> Option<i64> {
        self.k.zaciatok_ns()
    }

    // H168: priamy prúd S3 (Matroska) – kapitoly a značky súboru ostávajú aj s voľbou zvuku (OSD Kapitoly)
    fn znacky(&self) -> Option<&orchidea_media::znacky::Znacky> {
        self.k.znacky()
    }

    fn kapitoly(&self) -> &[orchidea_media::Kapitola] {
        self.k.kapitoly()
    }

    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
        // (prepnutie je hneď hotové – `Ziadost::Zrus` tu nenastane)
        if let Some(Ziadost::Prepni(i)) = self.volba.ziadost() {
            self.prepni(i);
        }
        if let Some(p) = self.na_vydanie.pop_front() {
            let t = na_ns(p.pts.or(p.dts).unwrap_or(0), self.stopy[self.zvuk].zakladna);
            self.posledny_zvuk = t.or(self.posledny_zvuk);
            return Ok(Some(p));
        }
        loop {
            let Some(mut p) = self.k.dalsi_paket()? else { return Ok(None) };
            match self.mapa.get(p.stopa).copied().flatten() {
                Some(j) => {
                    p.stopa = j;
                    return Ok(Some(p));
                }
                None if p.stopa == self.zvukove[self.vybrata] => {
                    self.posledny_zvuk = self.cas(&p).or(self.posledny_zvuk);
                    p.stopa = self.zvuk;
                    return Ok(Some(p));
                }
                None if self.zvukove.contains(&p.stopa) => self.do_rezervy(p),
                None => {}
            }
        }
    }

    fn caka_na_udaje(&self) -> bool {
        self.na_vydanie.is_empty() && self.k.caka_na_udaje()
    }

    fn posun(&mut self, ciel_ns: i64, sposob: Posun) -> Vysledok<i64> {
        self.rezerva.clear();
        self.rezerva_bajtov = 0;
        self.na_vydanie.clear();
        self.posledny_zvuk = None;
        self.k.posun(ciel_ns, sposob)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Voľba s tromi vydaniami (cs, de, en), hrá cs – ako po otvorení stanice kontajnerom.
    fn tri() -> Arc<VolbaZvuku> {
        let v = VolbaZvuku::nova(None);
        let vyd = |j: &str| ZvukoveVydanie { jazyk: Some(j.into()), ..ZvukoveVydanie::default() };
        v.nastav_vydania(vec![vyd("cs"), vyd("de"), vyd("en")], Some(0));
        v
    }

    /// **H349:** súbor s obrazom a dvoma zvukovými stopami – CZ AC-3 5.1 a SK AAC 2.0 (MKV: spoločná časová
    /// základňa 1 ms); pakety po rade obraz, CZ, SK, každý 10 ms.
    #[derive(Debug)]
    struct DvaZvuky {
        stopy: Vec<Stopa>,
        n: i64,
    }

    impl DvaZvuky {
        fn novy() -> DvaZvuky {
            use orchidea_media::Kodek;
            use orchidea_media::stopa::ParametreZvuku;
            use orchidea_media::zvuk::RozlozenieKanalov;
            let ms = orchidea_jadro::Zlomok::novy(1, 1000).unwrap();
            let zvuk = |cislo, kodek, jazyk: &str, kanalov, rozlozenie| {
                let mut s = Stopa::nova(cislo, kodek, ms);
                s.jazyk = Some(jazyk.into());
                s.zvuk = Some(ParametreZvuku { frekvencia: 48_000, kanalov, rozlozenie, bitov: None });
                s
            };
            DvaZvuky {
                stopy: vec![
                    Stopa::nova(1, Kodek::H264, ms),
                    zvuk(2, Kodek::Ac3, "ces", 6, RozlozenieKanalov::S5_1),
                    zvuk(3, Kodek::Aac, "slk", 2, RozlozenieKanalov::STEREO),
                ],
                n: 0,
            }
        }
    }

    impl Kontajner for DvaZvuky {
        fn format(&self) -> FormatKontajnera {
            FormatKontajnera::Matroska
        }
        fn stopy(&self) -> &[Stopa] {
            &self.stopy
        }
        fn trvanie_ns(&self) -> Option<i64> {
            None
        }
        fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
            let stopa = (self.n % 3) as usize;
            let pts = self.n / 3 * 10;
            self.n += 1;
            Ok(Some(Paket { stopa, data: vec![stopa as u8; 4], pts: Some(pts), ..Paket::default() }))
        }
        fn posun(&mut self, ciel_ns: i64, _sposob: Posun) -> Vysledok<i64> {
            self.n = ciel_ns / 10_000_000 * 3;
            Ok(ciel_ns)
        }
    }

    /// Z ktorých stôp súboru prišli zvukové pakety (dáta = index stopy, bez opakovania) a kodek zvukovej stopy pre
    /// jadro po `n` paketoch.
    fn zvuk_po(k: &mut dyn Kontajner, n: usize) -> (Vec<u8>, orchidea_media::Kodek) {
        let z = k.stopy().iter().position(|s| s.druh == DruhStopy::Zvuk).unwrap();
        let mut data: Vec<u8> = (0..n)
            .filter_map(|_| k.dalsi_paket().unwrap())
            .filter(|p| p.stopa == z)
            .map(|p| p.data[0])
            .collect();
        data.dedup();
        (data, k.stopy()[z].kodek.clone())
    }

    /// **H349 – iná zvuková stopa bez nového prehrávača:** CZ AC-3 5.1 → SK AAC 2.0 → späť. Bez výmeny dekodéra
    /// (stanice IPTV) ako doteraz – iný kodek = `nejde`, hrá CZ; s výmenou ([`VolbaZvuku::povol_vymenu_dekodera`])
    /// prepne a jadro dostane stopu SK (kodek AAC, 2 kanály) – čas aj dekodér podľa novej stopy.
    #[test]
    fn h349_iny_kodek_s_vymenou_dekodera() {
        use orchidea_media::Kodek;
        let v = VolbaZvuku::nova(None);
        let mut k = obal_so_stopou(Box::new(DvaZvuky::novy()), &v, Some(1));
        assert_eq!(zvuk_po(&mut *k, 9), (vec![1], Kodek::Ac3));
        // bez výmeny: iný kodek nejde, stanica by sa otvorila znova
        assert!(v.prepni(1));
        assert_eq!(zvuk_po(&mut *k, 9), (vec![1], Kodek::Ac3));
        assert_eq!((v.znova(), v.aktualne()), (Some(1), Some(0)));
        // s výmenou: SK AAC 2.0 – prehrávač po žiadosti posunie
        v.povol_vymenu_dekodera();
        assert!(v.vymena_dekodera());
        assert!(v.prepni(1));
        k.posun(1_000_000_000, Posun::KlucovyPred).unwrap();
        let (data, kodek) = zvuk_po(&mut *k, 9);
        assert_eq!((data, kodek), (vec![2], Kodek::Aac));
        let z = k.stopy().iter().position(|s| s.druh == DruhStopy::Zvuk).unwrap();
        assert_eq!(k.stopy()[z].zvuk.map(|p| p.kanalov), Some(2));
        assert_eq!(v.aktualne(), Some(1));
        assert!(v.hlasenia().iter().any(|r| r.contains("zvuk prepnutý na sk")));
        // späť CZ AC-3 5.1
        assert!(v.prepni(0));
        k.posun(2_000_000_000, Posun::KlucovyPred).unwrap();
        assert_eq!(zvuk_po(&mut *k, 9), (vec![1], Kodek::Ac3));
        assert_eq!(k.stopy()[z].zvuk.map(|p| p.kanalov), Some(6));
        assert_eq!(v.aktualne(), Some(0));
    }

    /// H112 nález 1: cs hrá, ▶ (kontajner žiadosť zobral, de sa otvára), hneď ◀ → späť na cs, nie znova de;
    /// kontajner dostane zrušenie (predtým sa žiadosť rovná hrajúcemu zahodila a de sa otváralo ďalej).
    #[test]
    fn h114_spat_pocas_otvarania_zrusi_prepnutie() {
        let v = tri();
        assert_eq!(v.dalsie(1), Some(1));
        assert_eq!(v.ziadost(), Some(Ziadost::Prepni(1)));
        assert_eq!(v.prebieha(), Some(1));
        assert_eq!(v.dalsie(-1), Some(0), "◀ od de (kam sa ide), nie od cs");
        assert_eq!(v.ziadost(), Some(Ziadost::Zrus));
        assert_eq!((v.aktualne(), v.prebieha()), (Some(0), None));
        assert_eq!(v.hlasenia(), ["Zvuk: späť na cs (1/3) – otváranie de (2/3) zrušené"]);
        // ďalšie ▶ znova od cs
        assert_eq!(v.dalsie(1), Some(1));
    }

    /// ▶▶ počas otvárania → tretí jazyk (predtým znova druhý); ◀ ▶ skôr, ako kontajner žiadosť zoberie → cieľ sa
    /// nemení a otváranie sa nereštartuje; po hotovom prepnutí ide ▶ od nového jazyka.
    #[test]
    fn h114_rychle_stlacanie_posuva_od_ciela() {
        let v = tri();
        v.dalsie(1);
        assert_eq!(v.ziadost(), Some(Ziadost::Prepni(1)));
        assert_eq!(v.dalsie(1), Some(2), "▶▶ = en");
        assert_eq!(v.ziadost(), Some(Ziadost::Prepni(2)));
        assert_eq!(v.prebieha(), Some(2));
        assert_eq!(v.dalsie(-1), Some(1));
        assert_eq!(v.dalsie(1), Some(2));
        assert_eq!(v.ziadost(), None, "en sa už otvára – nereštartuje sa");
        assert_eq!(v.prebieha(), Some(2));
        v.hotovo(2, "hotovo".into());
        assert_eq!((v.aktualne(), v.prebieha()), (Some(2), None));
        assert_eq!(v.dalsie(1), Some(0), "▶ od en dokola na cs");
        assert_eq!(v.ziadost(), Some(Ziadost::Prepni(0)));
    }

    /// Neúspech aj iný kodek ukončia prebiehajúce prepnutie – ◀ ▶ znova od hrajúceho; neúspech iného vydania
    /// prebiehajúce nezmení.
    #[test]
    fn h114_koniec_prepnutia_bez_vymeny() {
        let v = tri();
        v.dalsie(1);
        assert_eq!(v.ziadost(), Some(Ziadost::Prepni(1)));
        v.nepodarilo(2, "iné".into());
        assert_eq!(v.prebieha(), Some(1));
        v.nepodarilo(1, "neotvoril".into());
        assert_eq!((v.aktualne(), v.prebieha(), v.neuspech()), (Some(0), None, Some(1)));
        assert_eq!(v.dalsie(-1), Some(2), "◀ od cs");
        assert_eq!(v.ziadost(), Some(Ziadost::Prepni(2)));
        v.nejde(2, "iný kodek".into());
        assert_eq!((v.prebieha(), v.znova()), (None, Some(2)));
        // poradie vlastníka pri otvorení ostáva cs → sk → en → pôvodný
        assert_eq!(predvolene_poradie(), ["cs", "sk", "en", POVODNY]);
    }

    /// Stopy filmu bez plánu servera: obraz a zvukové stopy `(kodek, jazyk, predvolená, s parametrami)`.
    fn h408_stopy(zvuk: &[(orchidea_media::Kodek, &str, bool, bool)]) -> Vec<Stopa> {
        use orchidea_media::stopa::ParametreZvuku;
        use orchidea_media::zvuk::RozlozenieKanalov;
        let ms = orchidea_jadro::Zlomok::novy(1, 1000).unwrap();
        let mut stopy = vec![Stopa::nova(1, orchidea_media::Kodek::H264, ms)];
        for (n, (kodek, jazyk, predvolena, parametre)) in zvuk.iter().enumerate() {
            let mut s = Stopa::nova(2 + n as u64, kodek.clone(), ms);
            s.jazyk = Some(jazyk.to_string()).filter(|j| !j.is_empty());
            s.predvolena = *predvolena;
            s.zvuk = parametre.then_some(ParametreZvuku {
                frekvencia: 48_000,
                kanalov: 2,
                rozlozenie: RozlozenieKanalov::STEREO,
                bitov: None,
            });
            stopy.push(s);
        }
        stopy
    }

    fn h408_poradie(j: &[&str]) -> Vec<String> {
        j.iter().map(|x| x.to_string()).collect()
    }

    /// **H408:** zvuková stopa filmu bez plánu servera – jazyk podľa poradia (v jazyku predvolená stopa),
    /// `povodny` = predvolená, inak prvá; len zo stôp, ktoré prehrávač zahrá (dekodér aj parametre), inak záloha.
    #[test]
    fn h408_stopa_bez_planu() {
        use orchidea_media::Kodek;
        let v = |stopy: &[Stopa], pref: Option<&str>, poradie: &[&str]| {
            stopa_bez_planu(stopy, pref, &h408_poradie(poradie))
        };
        // en (predvolená), cs, cs predvolená – indexy v stopách súboru (0 = obraz)
        let s = h408_stopy(&[
            (Kodek::Aac, "eng", true, true),
            (Kodek::Aac, "cze", false, true),
            (Kodek::Ac3, "ces", true, true),
        ]);
        assert_eq!(v(&s, None, &["cs", "sk", "en", POVODNY]), Some((3, "jazyk")));
        assert_eq!(v(&s, None, &["sk", "en", POVODNY]), Some((1, "jazyk")));
        assert_eq!(v(&s, Some("cs"), &["en", POVODNY]), Some((3, "jazyk")));
        // jazyk poradia film nemá → predvolená stopa; `povodny` hľadanie jazyka ukončí
        assert_eq!(v(&s, None, &["sk", POVODNY]), Some((1, "predvolene")));
        assert_eq!(v(&s, None, &[POVODNY, "cs"]), Some((1, "predvolene")));
        // bez predvolenej stopy prvá
        let bez = h408_stopy(&[(Kodek::Aac, "hun", false, true), (Kodek::Aac, "", false, true)]);
        assert_eq!(v(&bez, None, &["cs", POVODNY]), Some((1, "prve")));
        // česká stopa je DTS (dekodér nemáme) → záloha: ďalšia podľa poradia, ktorú zahráme
        let dts = h408_stopy(&[
            (Kodek::Dts, "cze", true, true),
            (Kodek::Aac, "eng", false, true),
            (Kodek::Ac3, "slk", false, true),
        ]);
        assert_eq!(v(&dts, None, &["cs", "sk", "en", POVODNY]), Some((3, "zaloha")));
        assert_eq!(v(&dts, None, &["cs", POVODNY]), Some((2, "zaloha")));
        // česká stopa bez parametrov (MPEG-TS bez rámca pri otvorení) → záloha s parametrami
        let bez_parametrov = h408_stopy(&[
            (Kodek::Aac, "cze", true, false),
            (Kodek::MpegAudio { vrstva: 2 }, "eng", false, true),
        ]);
        assert_eq!(v(&bez_parametrov, None, &["cs", POVODNY]), Some((2, "zaloha")));
        // nič hrateľné: stopa podľa poradia aj tak (jadro ohlási, prečo zvuk nejde)
        let nic = h408_stopy(&[(Kodek::Dts, "eng", false, true), (Kodek::TrueHd, "cze", false, true)]);
        assert_eq!(v(&nic, None, &["cs", POVODNY]), Some((2, "jazyk")));
        assert!(!hratelny_zvuk(&nic[1]) && !hratelny_zvuk(&nic[0]) && hratelny_zvuk(&s[1]));
        // film bez zvuku
        assert_eq!(v(&h408_stopy(&[]), None, &["cs", POVODNY]), None);
    }

    /// Kontajner zo stôp – pakety po rade podľa stôp (dáta = index stopy).
    #[derive(Debug)]
    struct ZoStop(Vec<Stopa>, usize);

    impl Kontajner for ZoStop {
        fn format(&self) -> FormatKontajnera {
            FormatKontajnera::Matroska
        }
        fn stopy(&self) -> &[Stopa] {
            &self.0
        }
        fn trvanie_ns(&self) -> Option<i64> {
            None
        }
        fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
            let stopa = self.1 % self.0.len();
            let pts = (self.1 / self.0.len()) as i64 * 10;
            self.1 += 1;
            Ok(Some(Paket { stopa, data: vec![stopa as u8; 4], pts: Some(pts), ..Paket::default() }))
        }
        fn posun(&mut self, ciel_ns: i64, _sposob: Posun) -> Vysledok<i64> {
            Ok(ciel_ns)
        }
    }

    /// **H408:** obal bez plánu servera – jadro dostane stopu podľa poradia jazykov (nie prvú stopu súboru),
    /// voľba má vydania na prepínanie v prehrávači a výber do riadka `FILM_ZVUK`; jediná stopa ostáva bez obalu.
    #[test]
    fn h408_obal_bez_planu() {
        use orchidea_media::Kodek;
        // en AAC, hu MP2, cs AC-3: poradie cs → hrá tretia zvuková stopa súboru
        let stopy = h408_stopy(&[
            (Kodek::Aac, "eng", true, true),
            (Kodek::MpegAudio { vrstva: 2 }, "hun", false, true),
            (Kodek::Ac3, "cze", false, true),
        ]);
        let v = VolbaZvuku::s_poradim(None, &h408_poradie(&["cs", "sk", "en", POVODNY]));
        let mut k = obal_bez_planu(Box::new(ZoStop(stopy.clone(), 0)), &v);
        assert_eq!(zvuk_po(&mut *k, 12), (vec![3], Kodek::Ac3));
        assert_eq!(k.stopy().iter().filter(|s| s.druh == DruhStopy::Zvuk).count(), 1);
        let jazyky: Vec<Option<String>> = v.vydania().into_iter().map(|x| x.jazyk).collect();
        assert_eq!(jazyky, [Some("en".to_string()), Some("hu".to_string()), Some("cs".to_string())]);
        assert_eq!(v.aktualne(), Some(2));
        assert_eq!(
            v.vyber(),
            Some(VyberZvuku {
                druh: DruhVyberu::Stopa,
                ponuknutych: 3,
                poradie: Some(2),
                jazyk: Some("cs".into()),
                dovod: "jazyk",
                neotvorenych: 0,
            })
        );
        // poradie bez jazyka filmu: predvolená stopa (en)
        let v = VolbaZvuku::s_poradim(None, &h408_poradie(&["sk", POVODNY]));
        let mut k = obal_bez_planu(Box::new(ZoStop(stopy.clone(), 0)), &v);
        assert_eq!(zvuk_po(&mut *k, 12), (vec![1], Kodek::Aac));
        assert_eq!(
            v.vyber().map(|x| (x.poradie, x.jazyk, x.dovod)),
            Some((Some(0), Some("en".into()), "predvolene"))
        );
        // jediná zvuková stopa: bez obalu (stopy bez zmeny, žiadne vydania), výber `stopa` 1 z 1
        let v = VolbaZvuku::s_poradim(None, &h408_poradie(&["cs", POVODNY]));
        let jedna = h408_stopy(&[(Kodek::Aac, "hun", false, true)]);
        let k = obal_bez_planu(Box::new(ZoStop(jedna.clone(), 0)), &v);
        assert_eq!(k.stopy(), &jedna[..]);
        assert!(v.vydania().is_empty());
        assert_eq!(
            v.vyber().map(|x| (x.druh, x.ponuknutych, x.poradie, x.jazyk, x.dovod)),
            Some((DruhVyberu::Stopa, 1, Some(0), Some("hu".into()), "prve"))
        );
        // jediná stopa z vydania HLS (výber už zapísal kontajner HLS) ostáva
        let v = VolbaZvuku::s_poradim(None, &h408_poradie(&["cs", POVODNY]));
        let z_hls = VyberZvuku {
            druh: DruhVyberu::Vydanie,
            ponuknutych: 2,
            poradie: Some(1),
            jazyk: Some("cs".into()),
            dovod: "jazyk",
            neotvorenych: 0,
        };
        v.nastav_vyber(z_hls.clone());
        let _k = obal_bez_planu(Box::new(ZoStop(jedna, 0)), &v);
        assert_eq!(v.vyber(), Some(z_hls));
        // film bez zvuku: nič sa nezapíše
        let v = VolbaZvuku::s_poradim(None, &h408_poradie(&["cs", POVODNY]));
        let _k = obal_bez_planu(Box::new(ZoStop(h408_stopy(&[]), 0)), &v);
        assert_eq!(v.vyber(), None);
    }

    /// **H408:** film sa otvára znova s tou istou voľbou (poistka cesty zvuku otvorí kontajner druhý raz) – po
    /// [`VolbaZvuku::nove_otvorenie`] sa kontajner obalí znova a jadro dostane tú istú vybratú stopu. Bez neho by
    /// ostal neobalený (voľba má vydania z prvého otvorenia): jadro by dostalo všetky zvukové stopy.
    #[test]
    fn h408_druhe_otvorenie_s_tou_istou_volbou() {
        use orchidea_media::Kodek;
        let stopy = h408_stopy(&[(Kodek::Aac, "eng", true, true), (Kodek::Ac3, "cze", false, true)]);
        let zvukovych = |k: &dyn Kontajner| k.stopy().iter().filter(|s| s.druh == DruhStopy::Zvuk).count();
        let v = VolbaZvuku::s_poradim(None, &h408_poradie(&["cs", POVODNY]));
        v.povol_vymenu_dekodera();
        let mut prve = obal_bez_planu(Box::new(ZoStop(stopy.clone(), 0)), &v);
        assert_eq!(zvuk_po(&mut *prve, 9), (vec![2], Kodek::Ac3));
        let vyber = v.vyber();
        assert!(v.prepni(0), "žiadosť z OSD, ktorú prvé otvorenie už nevybaví");
        // bez nového otvorenia: voľba má vydania z prvého otvorenia – kontajner ostane neobalený
        let neobaleny = obal_bez_planu(Box::new(ZoStop(stopy.clone(), 0)), &v);
        assert_eq!(zvukovych(&*neobaleny), 2);
        // nové otvorenie: obal znova, tá istá stopa, žiadna stará žiadosť; nastavenie prehrávača ostáva
        v.nove_otvorenie();
        assert_eq!((v.vyber(), v.vydania().len(), v.aktualne(), v.ziadost()), (None, 0, None, None));
        assert!(v.stopy_kontajnera().is_empty() && v.vymena_dekodera());
        assert_eq!(v.poradie(), ["cs", POVODNY]);
        let mut druhe = obal_bez_planu(Box::new(ZoStop(stopy, 0)), &v);
        assert_eq!(zvukovych(&*druhe), 1);
        assert_eq!(zvuk_po(&mut *druhe, 9), (vec![2], Kodek::Ac3));
        assert_eq!((v.vyber(), v.aktualne(), v.vydania().len()), (vyber, Some(1), 2));
    }
}

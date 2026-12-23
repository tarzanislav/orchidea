//! **Tematické zoznamy** servera médií S3 – blok v ľavom menu S3 pod Hľadať (H206, vlastník 10. 12. 19:34–19:44):
//! samostatný orámovaný blok s nadpismi tučne, výber → vpravo tituly (rovnaká mriežka ako zoznamy).
//!
//! **H214 (vlastník 11. 12. 09:03): v ľavom menu len VEREJNÉ tematické zoznamy ORCHIDEA** – „v hlavnom ľavom menu chcem
//! iba verejné tematické zoznamy. V Mojich zoznamoch budú individuálne, tie má každý iné a vytiahnu sa zo servera
//! S3.“ Blok už nehľadá zoznamy v Moje zoznamy podľa mena:
//!
//! - **Verejné zoznamy** ([`VerejnyZoznam`]) – odporúčania ORCHIDEA zabudované v systéme (`lyra/s3/verejne/` v
//!   repozitári, do KLÍČa `include_str!` – prichádzajú s aktualizáciou systému aj mimo domácej siete): súbor
//!   [`SUBOR_ZOZNAMOV`] (`meno | nadpis | obdobie | skryty`) a súbor `<MENO>.TXT` na zoznam v tvare výťahu H212 bez
//!   dátumu (`druh | tmdb:<id> | imdb:<id> | názov | rok`, druh `film` alebo `serial` – len celé seriály). Rozbor
//!   [`verejne_z_textov`]; zoznam označený ako skrytý zmizne.
//! - **Párovanie s knižnicou** robí hostiteľ (KLÍČ – `s3_parovanie`): každá krabička spojí tituly so **svojou**
//!   knižnicou servera S3 (TMDB podľa druhu – film a seriál majú oddelené číslovanie, záloha IMDb, posledná záloha
//!   názov a rok). V menu ([`aktivne`]) sú zapnuté zoznamy, ktorých obdobie práve platí, nie sú skryté a majú
//!   v knižnici **aspoň jeden titul**.
//! - **Pravidlá vlastníka** ([`PravidloZoznamu`], súbor [`SUBOR`] v `_domov\` na PC, inak zabudované [`PREDVOLENE`])
//!   ostávajú len pre **výťah** verejných zoznamov z krabičky vlastníka (H212 – ktoré Moje zoznamy sú tematické).
//! - **Voľby** ([`VolbyTematickych`]): celý blok zapnutý / vypnutý (predvolene zapnutý) a jednotlivé zoznamy vypnuté
//!   (Nastavenia S3 → Tematické zoznamy); kľúč = [`kluc_mena`] mena zoznamu (`VIANOCE-CZ-SK` → „vianoce cz sk“ – ten
//!   istý ako prvé meno zabudovaného pravidla H206, staré voľby na karte platia ďalej).
//! - **Jarné prázdniny** ([`JARNE_PRAZDNINY`]): jeden spoločný rozsah pre Slovensko aj Česko – od začiatku prvého
//!   týždňa prázdnin do konca posledného (kraj ani okres netreba – vlastník 11. 12.).
//!
//! **Súkromie:** názvy titulov nikdy do denníka – `Debug` titulov a zoznamov len počty; chyby súborov len číslo riadka
//! a dôvod. **Chladný systém:** čistý výpočet bez stavu a časovača – hostiteľ sa pýta pri otvorení servera médií,
//! ľavého menu a pri zmene párovania či volieb.

use orchidea_lokalizacia::Jazyk;
use orchidea_lokalizacia::kalendar::{Den, Rozsah};

/// Súbor pravidiel vlastníka v priečinku `_domov` na PC (meno bez ohľadu na veľkosť písmen) – len pre výťah H212.
pub const SUBOR: &str = "TEMATICKE-ZOZNAMY.TXT";
/// **H214:** súbor verejných zoznamov (`lyra/s3/verejne/ZOZNAMY.TXT`).
pub const SUBOR_ZOZNAMOV: &str = "ZOZNAMY.TXT";
/// **H214:** predpona id verejného zoznamu na obrazovke (`verejny:ZIMA`).
pub const PREDPONA_ID: &str = "verejny:";
/// Najviac tematických zoznamov naraz v ľavom menu (ostatné sa neukážu – menu musí ostať čitateľné).
/// **H359:** stále zoznamy ([`ObdobieZoznamu::Stale`]) majú v ňom vyhradené miesto – sezónne vyplnia zvyšok
/// ([`pocty_v_menu`]).
pub const NAJVIAC_V_MENU: usize = 5;
/// Najdlhšie obdobie pravidla v dňoch – dlhšie je takmer isto obrátené (H203 d6).
pub const NAJDLHSIE_OBDOBIE_DNI: i64 = 200;
/// Najdlhší nadpis v znakoch (**H352:** platí pre základný nadpis aj pre každý preklad zvlášť).
pub const NAJDLHSI_NADPIS: usize = 40;
/// Najviac pravidiel zo súboru.
pub const NAJVIAC_PRAVIDIEL: usize = 40;
/// **H214:** najviac verejných zoznamov a titulov v jednom zozname.
pub const NAJVIAC_ZOZNAMOV: usize = 64;
pub const NAJVIAC_TITULOV: usize = 2000;
/// Najdlhšie meno súboru verejného zoznamu (bez prípony).
pub const NAJDLHSIE_MENO: usize = 60;
/// Kľúčové slovo obdobia jarných prázdnin.
pub const JARNE_PRAZDNINY: &str = "jarne_prazdniny";
/// **H352 (vlastník 21. 12. 2026 – ZLATÝ FOND CZ/SK):** kľúčové slovo obdobia „stále“ – zoznam platí celý rok.
pub const STALE: &str = "stale";

/// Obdobie, v ktorom sa tematický zoznam ukáže.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObdobieZoznamu {
    /// pevné pravidlo kalendára (deň, Veľká noc, advent, rovnodennosť či slnovrat s posunom)
    Rozsah(Rozsah),
    /// jarné prázdniny – spoločný rozsah SK a CZ ([`JARNE_PRAZDNINY_TERMINY`])
    JarnePrazdniny,
    /// **H352:** stále – celý rok (`stale`/`stále`)
    Stale,
}

impl ObdobieZoznamu {
    /// Platí obdobie v deň `d`?
    pub fn plati(self, d: Den) -> bool {
        match self {
            ObdobieZoznamu::Rozsah(r) => r.obsahuje(d),
            ObdobieZoznamu::JarnePrazdniny => {
                JARNE_PRAZDNINY_TERMINY.iter().any(|&(od, po)| od <= d && d <= po)
            }
            ObdobieZoznamu::Stale => true,
        }
    }

    /// **H392 (vlastník 23. 12. 19:40 – názvy zoznamov hneď):** platí obdobie v deň `den`? Bez času zo siete (`None`)
    /// platia len stále zoznamy – sezónne pribudnú, keď čas príde.
    pub fn plati_v(self, den: Option<Den>) -> bool {
        match den {
            Some(d) => self.plati(d),
            None => self == ObdobieZoznamu::Stale,
        }
    }

    /// Jarné prázdniny bez termínov pre deň `den` – posledné známe skončili pred viac ako 300 dňami (zo starého
    /// školského roka; nové doplní A po pokynoch ministerstiev – kontrola H210 d5).
    pub fn bez_terminov(self, den: Option<Den>) -> bool {
        self == ObdobieZoznamu::JarnePrazdniny
            && den.is_some_and(|d| JARNE_PRAZDNINY_TERMINY.iter().all(|&(_, po)| d.dni() - po.dni() > 300))
    }

    /// Text obdobia v zápise súboru („advent–8.1.“, „jarne_prazdniny“).
    pub fn text(self) -> String {
        match self {
            ObdobieZoznamu::Rozsah(r) => r.text(),
            ObdobieZoznamu::JarnePrazdniny => JARNE_PRAZDNINY.into(),
            ObdobieZoznamu::Stale => STALE.into(),
        }
    }

    /// Obdobie z textu súboru; chyba = pevný dôvod (do denníka s číslom riadka).
    pub fn z_textu(t: &str) -> Result<ObdobieZoznamu, &'static str> {
        let t = t.trim();
        if kluc_mena(t).replace(' ', "_") == JARNE_PRAZDNINY {
            return Ok(ObdobieZoznamu::JarnePrazdniny);
        }
        if kluc_mena(t) == STALE {
            return Ok(ObdobieZoznamu::Stale);
        }
        let r = rozsah_z_textu(t).ok_or("neplatné obdobie")?;
        // H203 d6: obrátené pravidlo by platilo takmer celý rok – odmietnuť
        let najdlhsie = (2025..=2040)
            .map(|rok| {
                let (od, po) = r.v_roku(rok);
                po.dni() - od.dni() + 1
            })
            .max()
            .unwrap_or(0);
        if najdlhsie > NAJDLHSIE_OBDOBIE_DNI {
            return Err("obdobie je dlhšie ako 200 dní (obrátené poradie?)");
        }
        Ok(ObdobieZoznamu::Rozsah(r))
    }
}

/// Rozsah z textu – ako [`Rozsah::z_textu`] a navyše obyčajný spojovník bez medzier („11.2.-16.2.“, „jar-1“ je
/// posun, preto sa skúša každý spojovník, kým obe strany nie sú platné hranice) – H203 d5.
fn rozsah_z_textu(t: &str) -> Option<Rozsah> {
    use orchidea_lokalizacia::kalendar::Hranica;
    if let Some(r) = Rozsah::z_textu(t) {
        return Some(r);
    }
    t.char_indices().filter(|&(_, c)| c == '-').find_map(|(i, _)| {
        Some(Rozsah { od: Hranica::z_textu(&t[..i])?, po: Hranica::z_textu(&t[i + 1..])? })
    })
}

/// Pravidlo tematického zoznamu: mená zoznamu (kľúče [`kluc_mena`]), nadpis v menu a obdobie. `Debug` bez mien.
#[derive(Clone, PartialEq, Eq)]
pub struct PravidloZoznamu {
    /// kľúče mien zoznamu v Moje zoznamy (prvé = kľúč voľby zapnutia)
    pub mena: Vec<String>,
    /// nadpis v ľavom menu a v Nastaveniach (tučne) – základný (bez prekladu do jazyka rozhrania)
    pub nadpis: String,
    /// **H352:** preklady nadpisu do jazykov rozhrania (`[cs: POHÁDKY]`)
    pub preklady: Vec<(Jazyk, String)>,
    pub obdobie: ObdobieZoznamu,
}

impl std::fmt::Debug for PravidloZoznamu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PravidloZoznamu(mien {}, {})", self.mena.len(), self.obdobie.text())
    }
}

impl PravidloZoznamu {
    /// **H352:** nadpis v jazyku rozhrania `j` (bez prekladu základný).
    pub fn nadpis_v(&self, j: Jazyk) -> &str {
        nadpis_v(&self.nadpis, &self.preklady, j)
    }

    /// Kľúč voľby (zapnutie či vypnutie v Nastaveniach) – prvé meno.
    pub fn kluc(&self) -> &str {
        self.mena.first().map_or("", String::as_str)
    }

    /// Patrí zoznam s menom `meno` (z Moje zoznamy) k pravidlu? Celé meno, alebo **viac mien toho istého pravidla
    /// za sebou** (kontrola H210 d1 – vlastník píše „JAR/SPRING“, „AUTUMN/JESEN“): „jar spring“ = Jar, ale
    /// „vianoce cz sk“ ≠ Vianoce (CZ a SK nie sú mená pravidla Vianoce).
    pub fn zodpoveda(&self, meno: &str) -> bool {
        let k = kluc_mena(meno);
        if k.is_empty() {
            return false;
        }
        if self.mena.contains(&k) {
            return true;
        }
        let slova: Vec<&str> = k.split(' ').collect();
        let mena: Vec<Vec<&str>> = self.mena.iter().map(|m| m.split(' ').collect()).collect();
        // rozdelenie slov na mená pravidla (dynamicky: `da_sa[i]` – slová od `i` sa dajú rozdeliť)
        let mut da_sa = vec![false; slova.len() + 1];
        da_sa[slova.len()] = true;
        for i in (0..slova.len()).rev() {
            da_sa[i] = mena.iter().any(|m| slova[i..].starts_with(m) && da_sa[i + m.len()]);
        }
        da_sa[0]
    }
}

/// **H352:** nadpis v jazyku `j` – preklad, inak základný.
fn nadpis_v<'a>(nadpis: &'a str, preklady: &'a [(Jazyk, String)], j: Jazyk) -> &'a str {
    preklady.iter().find(|(k, _)| *k == j).map_or(nadpis, |(_, t)| t.as_str())
}

/// Základný nadpis a preklady (`(nadpis, preklady)`).
pub type NadpisSPrekladmi = (String, Vec<(Jazyk, String)>);

/// **H352 – nadpis s prekladmi** (vlastník 21. 12. 2026: „ROZPRÁVKY, v češtine POHÁDKY“): `ROZPRÁVKY [cs: POHÁDKY]`,
/// viac prekladov za sebou `ROZPRÁVKY [cs: POHÁDKY] [en: FAIRY TALES]`. Preklad = hranatá zátvorka na konci s kódom
/// jazyka rozhrania (`cs`, `sk`, `en`) a dvojbodkou; iná zátvorka na konci patrí k nadpisu. Základný nadpis aj každý
/// preklad najviac [`NAJDLHSI_NADPIS`] znakov, jazyk najviac raz.
pub fn nadpis_z_textu(t: &str) -> Result<NadpisSPrekladmi, &'static str> {
    let mut zaklad = t.trim();
    let mut preklady: Vec<(Jazyk, String)> = Vec::new();
    while let Some(bez) = zaklad.strip_suffix(']') {
        let Some(i) = bez.rfind('[') else { break };
        let Some((kod, text)) = bez[i + 1..].split_once(':') else { break };
        let Some(j) = Jazyk::z_kodu(kod).filter(|_| kod.trim().len() == 2) else { break };
        let text = text.trim();
        if text.is_empty() {
            return Err("prázdny preklad nadpisu");
        }
        if text.chars().count() > NAJDLHSI_NADPIS {
            return Err("preklad nadpisu je dlhší ako 40 znakov");
        }
        if preklady.iter().any(|(k, _)| *k == j) {
            return Err("preklad nadpisu do jazyka dvakrát");
        }
        preklady.insert(0, (j, text.to_string()));
        zaklad = bez[..i].trim_end();
    }
    if zaklad.is_empty() {
        return Err("chýba nadpis");
    }
    if zaklad.chars().count() > NAJDLHSI_NADPIS {
        return Err("nadpis je dlhší ako 40 znakov");
    }
    Ok((zaklad.to_string(), preklady))
}

/// **Kľúč mena** na porovnanie: malé písmená bez diakritiky (slovenčina, čeština, nemčina, maďarčina), oddeľovače
/// „-“, „–“, „/“, „_“, „.“ a „,“ ako medzera, viac medzier ako jedna.
pub fn kluc_mena(t: &str) -> String {
    let mut s = String::with_capacity(t.len());
    for c in t.trim_start_matches('\u{feff}').chars().flat_map(char::to_lowercase) {
        let z = match c {
            'á' | 'ä' | 'à' | 'â' => 'a',
            'č' | 'ç' => 'c',
            'ď' => 'd',
            'é' | 'ě' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'î' | 'ï' => 'i',
            'ĺ' | 'ľ' => 'l',
            'ň' | 'ñ' => 'n',
            'ó' | 'ô' | 'ö' | 'ő' => 'o',
            'ŕ' | 'ř' => 'r',
            'š' => 's',
            'ť' => 't',
            'ú' | 'ů' | 'ü' | 'ű' => 'u',
            'ý' => 'y',
            'ž' => 'z',
            '-' | '–' | '—' | '/' | '\\' | '_' | '.' | ',' => ' ',
            c if c.is_whitespace() => ' ',
            c => c,
        };
        if z == ' ' && (s.is_empty() || s.ends_with(' ')) {
            continue;
        }
        s.push(z);
    }
    s.trim_end().to_string()
}

/// **Zabudované pravidlá vlastníka** (10. 12. 19:34–19:44) – platia, keď súbor [`SUBOR`] nie je. Poradie = poradie
/// v menu: sviatky pred ročnými obdobiami (v decembri Vianoce CZ/SK, Vianoce, Zima).
pub const PREDVOLENE: [(&str, &str, &str); 13] = [
    ("VIANOCE CZ-SK", "Vianoce CZ/SK", "advent–8.1."),
    ("VIANOCE, VANOCE, CHRISTMAS", "Vianoce", "advent–8.1."),
    ("VALENTINE, VALENTIN", "Valentín", "11.2.–16.2."),
    ("JARNE PRAZDNINY, JARNI PRAZDNINY", "Jarné prázdniny", "jarne_prazdniny"),
    ("MDZ", "MDŽ", "6.3.–9.3."),
    ("EASTER, VELKA NOC, VELIKONOCE", "Veľká noc", "velka_noc-7–velka_noc+1"),
    ("SNP", "SNP", "27.8.–30.8."),
    ("ZIMA, WINTER", "Zima", "1.12.–jar-1"),
    ("JAR, SPRING, JARO", "Jar", "jar–leto-1"),
    ("LETO, SUMMER", "Leto", "leto–jesen-1"),
    ("JESEN, AUTUMN, PODZIM", "Jeseň", "jesen–30.11."),
    // H352: zoznamy vlastníka „ZLATÝ FOND CZ-SK“ a „ROZPRAVKY“ – stále (vlastník 21. 12. 2026); stále zoznamy za
    // sezónnymi
    ("ZLATY FOND CZ-SK, ZLATY FOND CZ SK", "ZLATÝ FOND CZ/SK", "stale"),
    ("ROZPRAVKY, POHADKY", "ROZPRÁVKY [cs: POHÁDKY] [en: FAIRY TALES]", "stale"),
];

/// Zabudované pravidlá ([`PREDVOLENE`]).
pub fn predvolene() -> Vec<PravidloZoznamu> {
    PREDVOLENE.iter().filter_map(|(m, n, o)| riadok(&format!("{m} | {n} | {o}")).ok().flatten()).collect()
}

/// Chyba riadka súboru pravidiel (do denníka: číslo riadka a dôvod – nikdy obsah).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChybaRiadku {
    /// číslo riadka od 1
    pub riadok: usize,
    pub dovod: &'static str,
}

/// Jeden riadok súboru: `Ok(None)` = prázdny alebo poznámka.
fn riadok(t: &str) -> Result<Option<PravidloZoznamu>, &'static str> {
    let t = t.trim().trim_start_matches('\u{feff}').trim();
    if t.is_empty() || t.starts_with('#') {
        return Ok(None);
    }
    let casti: Vec<&str> = if t.contains('|') { t.split('|').collect() } else { t.split(';').collect() };
    let [mena, nadpis, obdobie] = casti[..] else {
        return Err("riadok nemá tri časti „meno | nadpis | obdobie“");
    };
    let mut kluce: Vec<String> = Vec::new();
    for k in mena.split(',').map(kluc_mena).filter(|k| !k.is_empty()) {
        if !kluce.contains(&k) {
            kluce.push(k);
        }
    }
    if kluce.is_empty() {
        return Err("chýba meno zoznamu");
    }
    let (nadpis, preklady) = nadpis_z_textu(nadpis)?;
    let obdobie = ObdobieZoznamu::z_textu(obdobie)?;
    Ok(Some(PravidloZoznamu { mena: kluce, nadpis, preklady, obdobie }))
}

/// Pravidlá zo súboru: platné pravidlá a chyby riadkov (číslo riadka od 1). Najviac [`NAJVIAC_PRAVIDIEL`].
pub fn z_textu(t: &str) -> (Vec<PravidloZoznamu>, Vec<ChybaRiadku>) {
    let (mut v, mut chyby) = (Vec::new(), Vec::new());
    for (i, r) in t.lines().enumerate() {
        match riadok(r) {
            Ok(Some(_)) if v.len() >= NAJVIAC_PRAVIDIEL => {
                chyby.push(ChybaRiadku { riadok: i + 1, dovod: "priveľa pravidiel (najviac 40)" })
            }
            Ok(Some(p)) => v.push(p),
            Ok(None) => {}
            Err(dovod) => chyby.push(ChybaRiadku { riadok: i + 1, dovod }),
        }
    }
    (v, chyby)
}

/// Odkiaľ sú pravidlá.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZdrojPravidiel {
    /// súbor nie je – zabudované
    Zabudovane,
    /// súbor [`SUBOR`] zo zberača
    Subor,
    /// súbor bez platného riadka – zabudované
    SuborBezPravidiel,
}

/// Platné pravidlá, ich zdroj a chyby riadkov súboru.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pravidla {
    pub pravidla: Vec<PravidloZoznamu>,
    pub zdroj: ZdrojPravidiel,
    pub chyby: Vec<ChybaRiadku>,
}

impl Pravidla {
    /// Pravidlá zo súboru `text` (`None` = súbor nie je) – bez platného riadka zabudované.
    pub fn z_suboru(text: Option<&str>) -> Pravidla {
        let Some(t) = text else {
            return Pravidla { pravidla: predvolene(), zdroj: ZdrojPravidiel::Zabudovane, chyby: Vec::new() };
        };
        let (p, chyby) = z_textu(t);
        if p.is_empty() {
            return Pravidla { pravidla: predvolene(), zdroj: ZdrojPravidiel::SuborBezPravidiel, chyby };
        }
        Pravidla { pravidla: p, zdroj: ZdrojPravidiel::Subor, chyby }
    }

    /// Riadok do denníka bez mien: „pravidiel 11 (zabudované)“, „pravidiel 4 zo súboru, chyby: riadok 3 – …“.
    pub fn popis(&self) -> String {
        let zdroj = match self.zdroj {
            ZdrojPravidiel::Zabudovane => "zabudované",
            ZdrojPravidiel::Subor => "zo súboru",
            ZdrojPravidiel::SuborBezPravidiel => "súbor bez platného riadka – zabudované",
        };
        let mut t = format!("pravidiel {} ({zdroj})", self.pravidla.len());
        if !self.chyby.is_empty() {
            let c: Vec<String> =
                self.chyby.iter().take(5).map(|c| format!("riadok {} – {}", c.riadok, c.dovod)).collect();
            t += &format!(", chyby {}: {}", self.chyby.len(), c.join("; "));
        }
        t
    }
}

/// Voľby tematických zoznamov (Nastavenia S3): celý blok a vypnuté zoznamy (kľúče [`kluc_mena`] mena zoznamu).
#[derive(Clone, PartialEq, Eq)]
pub struct VolbyTematickych {
    /// blok v ľavom menu (predvolene zapnutý)
    pub blok: bool,
    pub vypnute: Vec<String>,
}

impl Default for VolbyTematickych {
    fn default() -> Self {
        VolbyTematickych { blok: true, vypnute: Vec::new() }
    }
}

impl std::fmt::Debug for VolbyTematickych {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "VolbyTematickych(blok {}, vypnutých {})", self.blok, self.vypnute.len())
    }
}

impl VolbyTematickych {
    /// Zapnutý zoznam s kľúčom `kluc` ([`VerejnyZoznam::kluc`])?
    pub fn zapnuty(&self, kluc: &str) -> bool {
        !self.vypnute.iter().any(|k| k == kluc)
    }

    /// Zapne či vypne zoznam s kľúčom `kluc`.
    pub fn nastav(&mut self, kluc: &str, zapnut: bool) {
        self.vypnute.retain(|k| k != kluc);
        if !zapnut {
            self.vypnute.push(kluc.to_string());
        }
    }

    /// Text na kartu: `v1`, `blok=1|0`, riadky `vypnute=<kľúč>`.
    pub fn text(&self) -> String {
        let mut t = format!("v1\nblok={}\n", u8::from(self.blok));
        for k in &self.vypnute {
            t += &format!("vypnute={k}\n");
        }
        t
    }

    /// Voľby z textu karty (neznáme riadky sa vynechajú; bez `blok=` zapnutý).
    pub fn z_textu(t: &str) -> VolbyTematickych {
        let mut v = VolbyTematickych::default();
        for r in t.lines() {
            match r.trim().split_once('=') {
                Some(("blok", h)) => v.blok = h.trim() != "0",
                Some(("vypnute", h)) => {
                    let k = kluc_mena(h);
                    if !k.is_empty() && !v.vypnute.contains(&k) {
                        v.vypnute.push(k);
                    }
                }
                _ => {}
            }
        }
        v
    }
}

// ---------------------------------------------------------------------------------------------------------------
// H214: verejné tematické zoznamy ORCHIDEA
// ---------------------------------------------------------------------------------------------------------------

/// Druh titulu verejného zoznamu – TMDB čísluje filmy a seriály oddelene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DruhTitulu {
    Film,
    Serial,
}

impl DruhTitulu {
    pub fn text(self) -> &'static str {
        match self {
            DruhTitulu::Film => "film",
            DruhTitulu::Serial => "serial",
        }
    }
}

/// Titul verejného zoznamu: druh, TMDB, IMDb (`tt…`), názov a rok. `Debug` bez názvu a bez čísel.
#[derive(Clone, PartialEq, Eq)]
pub struct TitulVerejny {
    pub druh: DruhTitulu,
    pub tmdb: Option<u64>,
    pub imdb: Option<String>,
    pub nazov: String,
    pub rok: Option<u32>,
}

impl std::fmt::Debug for TitulVerejny {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let a = |b: bool| if b { "áno" } else { "nie" };
        write!(
            f,
            "TitulVerejny({:?}, tmdb {}, imdb {})",
            self.druh,
            a(self.tmdb.is_some()),
            a(self.imdb.is_some())
        )
    }
}

/// Platné označenie IMDb: `tt` a 1 až 10 číslic.
fn imdb_z(t: &str) -> Option<String> {
    let c = t.strip_prefix("tt")?;
    (!c.is_empty() && c.len() <= 10 && c.bytes().all(|b| b.is_ascii_digit())).then(|| t.to_string())
}

/// Riadok titulu `film | tmdb:771 | imdb:tt0099785 | Sám doma | 1990` (tvar výťahu H212; `tmdb:-`, `imdb:-`, rok
/// `-` = neznáme). `Ok(None)` = prázdny riadok alebo poznámka `#`.
pub fn titul_z_riadku(t: &str) -> Result<Option<TitulVerejny>, &'static str> {
    let t = t.trim().trim_start_matches('\u{feff}').trim();
    if t.is_empty() || t.starts_with('#') {
        return Ok(None);
    }
    let casti: Vec<&str> = t.split('|').map(str::trim).collect();
    let [druh, tmdb, imdb, nazov, rok] = casti[..] else {
        return Err("riadok nemá päť častí „druh | tmdb: | imdb: | názov | rok“");
    };
    let druh = match druh.to_ascii_lowercase().as_str() {
        "film" => DruhTitulu::Film,
        "serial" | "seriál" => DruhTitulu::Serial,
        _ => return Err("druh nie je film ani serial"),
    };
    let tmdb = match tmdb.strip_prefix("tmdb:").map(str::trim) {
        Some("-") => None,
        Some(c) => Some(c.parse::<u64>().ok().filter(|&n| n > 0).ok_or("neplatné tmdb")?),
        None => return Err("chýba „tmdb:“"),
    };
    let imdb = match imdb.strip_prefix("imdb:").map(str::trim) {
        Some("-") => None,
        Some(c) => Some(imdb_z(c).ok_or("neplatné imdb")?),
        None => return Err("chýba „imdb:“"),
    };
    let rok = match rok {
        "-" | "" => None,
        r => Some(r.parse::<u32>().ok().filter(|r| (1870..=2200).contains(r)).ok_or("neplatný rok")?),
    };
    let nazov = if nazov == "-" { String::new() } else { nazov.to_string() };
    if tmdb.is_none() && imdb.is_none() && nazov.is_empty() {
        return Err("titul bez označení aj bez názvu");
    }
    Ok(Some(TitulVerejny { druh, tmdb, imdb, nazov, rok }))
}

/// Tituly zo súboru zoznamu (najviac [`NAJVIAC_TITULOV`]) a chyby riadkov.
pub fn tituly_z_textu(t: &str) -> (Vec<TitulVerejny>, Vec<ChybaRiadku>) {
    let (mut v, mut chyby) = (Vec::new(), Vec::new());
    for (i, r) in t.lines().enumerate() {
        match titul_z_riadku(r) {
            Ok(Some(_)) if v.len() >= NAJVIAC_TITULOV => {
                chyby.push(ChybaRiadku { riadok: i + 1, dovod: "priveľa titulov (najviac 2000)" })
            }
            Ok(Some(x)) => v.push(x),
            Ok(None) => {}
            Err(dovod) => chyby.push(ChybaRiadku { riadok: i + 1, dovod }),
        }
    }
    (v, chyby)
}

/// Platné meno súboru verejného zoznamu bez prípony: 1 až [`NAJDLHSIE_MENO`] znakov `A–Z`, `0–9`, `-`, pomlčka nie
/// na začiatku ani na konci (rovnaké ako mená súborov výťahu H212).
pub fn platne_meno(m: &str) -> bool {
    !m.is_empty()
        && m.len() <= NAJDLHSIE_MENO
        && !m.starts_with('-')
        && !m.ends_with('-')
        && m.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-')
}

/// **Verejný tematický zoznam** ORCHIDEA. `Debug` bez nadpisu a titulov (len meno súboru a počty).
#[derive(Clone, PartialEq, Eq)]
pub struct VerejnyZoznam {
    /// meno súboru bez prípony (`VIANOCE-CZ-SK`)
    pub meno: String,
    /// nadpis v ľavom menu a v Nastaveniach (tučne) – základný (bez prekladu do jazyka rozhrania)
    pub nadpis: String,
    /// **H352:** preklady nadpisu do jazykov rozhrania (`[cs: POHÁDKY]`)
    pub preklady: Vec<(Jazyk, String)>,
    pub obdobie: ObdobieZoznamu,
    /// skrytý zoznam sa nikde neukáže
    pub skryty: bool,
    pub tituly: Vec<TitulVerejny>,
}

impl std::fmt::Debug for VerejnyZoznam {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "VerejnyZoznam({}, titulov {}, {}{})",
            self.meno,
            self.tituly.len(),
            self.obdobie.text(),
            if self.skryty { ", skrytý" } else { "" }
        )
    }
}

impl VerejnyZoznam {
    /// **H352:** nadpis v jazyku rozhrania `j` (bez prekladu základný).
    pub fn nadpis_v(&self, j: Jazyk) -> &str {
        nadpis_v(&self.nadpis, &self.preklady, j)
    }

    /// Kľúč volieb (zapnutie v Nastaveniach) – [`kluc_mena`] mena (`VIANOCE-CZ-SK` → „vianoce cz sk“).
    pub fn kluc(&self) -> String {
        kluc_mena(&self.meno)
    }

    /// Id na obrazovke (`verejny:ZIMA`).
    pub fn id(&self) -> String {
        format!("{PREDPONA_ID}{}", self.meno)
    }
}

/// Verejné zoznamy a chyby súborov (meno súboru, číslo riadka a dôvod – do denníka; obsah nikdy).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VerejneZoznamy {
    pub zoznamy: Vec<VerejnyZoznam>,
    pub chyby: Vec<(String, ChybaRiadku)>,
}

impl VerejneZoznamy {
    /// Zoznamy, ktoré nie sú skryté (v poradí súboru).
    pub fn viditelne(&self) -> Vec<VerejnyZoznam> {
        self.zoznamy.iter().filter(|z| !z.skryty).cloned().collect()
    }

    /// Riadok do denníka: „zoznamov 11 (skrytých 0), titulov 0“ a prvé chyby.
    pub fn popis(&self) -> String {
        let mut t = format!(
            "zoznamov {} (skrytých {}), titulov {}",
            self.zoznamy.len(),
            self.zoznamy.iter().filter(|z| z.skryty).count(),
            self.zoznamy.iter().map(|z| z.tituly.len()).sum::<usize>()
        );
        if !self.chyby.is_empty() {
            let c: Vec<String> = self
                .chyby
                .iter()
                .take(5)
                .map(|(s, c)| format!("{s} riadok {} – {}", c.riadok, c.dovod))
                .collect();
            t += &format!(", chyby {}: {}", self.chyby.len(), c.join("; "));
        }
        t
    }
}

/// Riadok súboru [`SUBOR_ZOZNAMOV`]: `meno | nadpis | obdobie | skryty` (bez štvrtej časti = nie skrytý).
fn riadok_zoznamu(t: &str) -> Result<Option<(String, NadpisSPrekladmi, ObdobieZoznamu, bool)>, &'static str> {
    let t = t.trim().trim_start_matches('\u{feff}').trim();
    if t.is_empty() || t.starts_with('#') {
        return Ok(None);
    }
    let casti: Vec<&str> = t.split('|').map(str::trim).collect();
    let (meno, nadpis, obdobie, skryty) = match casti[..] {
        [m, n, o] => (m, n, o, "nie"),
        [m, n, o, s] => (m, n, o, s),
        _ => return Err("riadok nemá časti „meno | nadpis | obdobie | skryty“"),
    };
    if !platne_meno(meno) {
        return Err("neplatné meno súboru (A–Z, 0–9, „-“)");
    }
    let nadpis = nadpis_z_textu(nadpis)?;
    let obdobie = ObdobieZoznamu::z_textu(obdobie)?;
    let skryty = match kluc_mena(skryty).as_str() {
        "ano" | "a" | "1" => true,
        "nie" | "ne" | "n" | "0" | "" => false,
        _ => return Err("skryty nie je ano ani nie"),
    };
    Ok(Some((meno.to_string(), nadpis, obdobie, skryty)))
}

/// **Verejné zoznamy z textov:** súbor [`SUBOR_ZOZNAMOV`] a texty súborov zoznamov (`subor(meno)` – `None` = súbor
/// nie je: zoznam bez titulov a chyba). Chybný riadok sa vynechá a hlási sa menom súboru a číslom riadka; meno dvakrát
/// = druhý riadok chybný.
pub fn verejne_z_textov<'a>(zoznamy: &str, subor: impl Fn(&str) -> Option<&'a str>) -> VerejneZoznamy {
    let mut v = VerejneZoznamy::default();
    for (i, r) in zoznamy.lines().enumerate() {
        let chyba = |dovod| (SUBOR_ZOZNAMOV.to_string(), ChybaRiadku { riadok: i + 1, dovod });
        let (meno, (nadpis, preklady), obdobie, skryty) = match riadok_zoznamu(r) {
            Ok(Some(z)) => z,
            Ok(None) => continue,
            Err(d) => {
                v.chyby.push(chyba(d));
                continue;
            }
        };
        if v.zoznamy.iter().any(|z| z.meno == meno) {
            v.chyby.push(chyba("meno zoznamu dvakrát"));
            continue;
        }
        if v.zoznamy.len() >= NAJVIAC_ZOZNAMOV {
            v.chyby.push(chyba("priveľa zoznamov (najviac 64)"));
            continue;
        }
        let tituly = match subor(&meno) {
            Some(t) => {
                let (t, chyby) = tituly_z_textu(t);
                v.chyby.extend(chyby.into_iter().map(|c| (format!("{meno}.TXT"), c)));
                t
            }
            None => {
                v.chyby.push(chyba("súbor zoznamu nie je"));
                Vec::new()
            }
        };
        v.zoznamy.push(VerejnyZoznam { meno, nadpis, preklady, obdobie, skryty, tituly });
    }
    v
}

/// Tematický zoznam v ľavom menu: index zoznamu (v zozname, ktorý dostal [`aktivne`]), id na obrazovke a nadpis.
/// `Debug` bez nadpisu.
#[derive(Clone, PartialEq, Eq)]
pub struct AktivnyZoznam {
    pub zoznam: usize,
    pub id: String,
    pub nadpis: String,
    /// **H359:** stály zoznam (obdobie `stále`) – v menu vždy, na konci bloku
    pub stale: bool,
}

impl std::fmt::Debug for AktivnyZoznam {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AktivnyZoznam(zoznam {})", self.zoznam)
    }
}

/// Stav zoznamu v deň `d` (Nastavenia S3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StavPravidla {
    /// obdobie platí a v knižnici je aspoň jeden titul – je v menu
    Teraz,
    /// obdobie neplatí
    MimoObdobia,
    /// obdobie platí, ale v knižnici krabičky nie je žiadny titul zoznamu
    BezZoznamu,
    /// jarné prázdniny bez termínov (nové doplní A)
    BezTerminov,
    /// **H214:** obdobie platí, krabička tituly v knižnici ešte hľadá (párovanie nedobehlo)
    Hlada,
}

/// Zoznam patrí do menu v deň `den` (bez ohľadu na knižnicu): nie je skrytý, má tituly, je zapnutý a obdobie platí.
/// Len takým zoznamom hostiteľ hľadá tituly v knižnici (chladný systém – mimo obdobia nič). **H392:** bez času zo siete
/// (`den` = `None`) len stále zoznamy ([`ObdobieZoznamu::plati_v`]).
pub fn v_obdobi(z: &VerejnyZoznam, den: Option<Den>, volby: &VolbyTematickych) -> bool {
    volby.blok && !z.skryty && !z.tituly.is_empty() && volby.zapnuty(&z.kluc()) && z.obdobie.plati_v(den)
}

/// Stav zoznamu `z` v deň `den`; `v_kniznici` = počet titulov v knižnici (`None` = ešte nevedno).
pub fn stav_zoznamu(z: &VerejnyZoznam, v_kniznici: Option<usize>, den: Option<Den>) -> StavPravidla {
    if z.obdobie.bez_terminov(den) {
        return StavPravidla::BezTerminov;
    }
    if !z.obdobie.plati_v(den) {
        return StavPravidla::MimoObdobia;
    }
    match v_kniznici {
        None if !z.tituly.is_empty() => StavPravidla::Hlada,
        Some(n) if n > 0 => StavPravidla::Teraz,
        _ => StavPravidla::BezZoznamu,
    }
}

/// **H359 (vlastník 22. 12. 2026: stále zoznamy v menu S3 vždy):** koľko sezónnych a koľko stálych zoznamov ide do
/// menu, keď ich platí `sezonnych` a `stalych`. Stále majú vyhradené miesto (najviac [`NAJVIAC_V_MENU`]), sezónne
/// vyplnia zvyšok – celkom najviac [`NAJVIAC_V_MENU`], menu ostáva čitateľné. Dnes platia naraz najviac 3 sezónne
/// (december: Vianoce CZ/SK, Vianoce, Zima; február: Valentín, Jarné prázdniny, Zima) + 2 stále = 5 – nič sa nestratí.
pub fn pocty_v_menu(sezonnych: usize, stalych: usize) -> (usize, usize) {
    let s = stalych.min(NAJVIAC_V_MENU);
    (sezonnych.min(NAJVIAC_V_MENU - s), s)
}

/// **Tematické zoznamy v menu** v deň `den`: zapnuté zoznamy, ktoré nie sú skryté, ich obdobie platí a v knižnici
/// je aspoň jeden ich titul (`v_kniznici(i)` – počet pre zoznam s indexom `i`). Najprv sezónne (v poradí súboru),
/// na konci stále (**H359:** v menu vždy – vyhradené miesto, [`pocty_v_menu`]); spolu najviac [`NAJVIAC_V_MENU`].
/// Vypnutý blok alebo neznámy čas = nič. **H352:** nadpis v jazyku rozhrania `j`.
pub fn aktivne(
    zoznamy: &[VerejnyZoznam],
    v_kniznici: impl Fn(usize) -> Option<usize>,
    den: Option<Den>,
    volby: &VolbyTematickych,
    j: Jazyk,
) -> Vec<AktivnyZoznam> {
    aktivne_v_menu(zoznamy, |i| v_kniznici(i).is_some_and(|n| n > 0), den, volby, j)
}

/// **H392 (vlastník 23. 12. 19:40: „Názvy zoznamov nech ukáže hneď a potom tam priradí jednotlivé položky“):**
/// tematické zoznamy v menu ako [`aktivne`], ale o tom, či zoznam s indexom `i` do menu patrí, rozhodne hostiteľ
/// (`v_menu(i)` – napr. má titul v knižnici **alebo sa ešte hľadá**; prázdny zoznam po úplnom spárovaní nie).
pub fn aktivne_v_menu(
    zoznamy: &[VerejnyZoznam],
    v_menu: impl Fn(usize) -> bool,
    den: Option<Den>,
    volby: &VolbyTematickych,
    j: Jazyk,
) -> Vec<AktivnyZoznam> {
    let (mut sezonne, mut stale): (Vec<AktivnyZoznam>, Vec<AktivnyZoznam>) = (Vec::new(), Vec::new());
    for (i, z) in zoznamy.iter().enumerate() {
        if v_obdobi(z, den, volby) && v_menu(i) {
            let je_stale = z.obdobie == ObdobieZoznamu::Stale;
            let a =
                AktivnyZoznam { zoznam: i, id: z.id(), nadpis: z.nadpis_v(j).to_string(), stale: je_stale };
            if je_stale { stale.push(a) } else { sezonne.push(a) }
        }
    }
    let (ns, nt) = pocty_v_menu(sezonne.len(), stale.len());
    sezonne.truncate(ns);
    stale.truncate(nt);
    sezonne.extend(stale);
    sezonne
}

// ---------------------------------------------------------------------------------------------------------------
// Jarné prázdniny
// ---------------------------------------------------------------------------------------------------------------

/// **Jarné prázdniny – jeden spoločný rozsah pre Slovensko aj Česko** (H214, vlastník 11. 12.: kraj ani okres
/// netreba): od začiatku prvého týždňa prázdnin do konca posledného (prvý a posledný deň vrátane).
///
/// - **2027:** Česko – MŠMT ČR, organizácia školského roka 2026/2027: šesť týždňových turnusov podľa okresov
///   od 1. 2. do 14. 3. 2027; Slovensko – MŠVVaM SR, Pedagogicko-organizačné pokyny na školský rok 2025/2026,
///   príloha 1: 15.–19. 2. (Banskobystrický, Žilinský, Trenčiansky kraj), 22.–26. 2. (Košický, Prešovský),
///   1.–5. 3. 2027 (Bratislavský, Nitriansky, Trnavský) – slovenské týždne sú v českom rozsahu.
///
/// Ďalší školský rok doplní A po vydaní pokynov ministerstiev (zdroje v `zdroje.json`).
pub const JARNE_PRAZDNINY_TERMINY: [(Den, Den); 1] = [(Den::novy(2027, 2, 1), Den::novy(2027, 3, 14))];

#[cfg(test)]
mod skusky {
    use super::*;

    fn den(r: i32, m: u8, d: u8) -> Option<Den> {
        Some(Den::novy(r, m, d))
    }

    fn nadpisy(a: &[AktivnyZoznam]) -> Vec<&str> {
        a.iter().map(|a| a.nadpis.as_str()).collect()
    }

    #[test]
    fn kluc_mena_bez_diakritiky_velkosti_a_oddelovacov() {
        assert_eq!(kluc_mena("VIANOCE CZ-SK"), "vianoce cz sk");
        assert_eq!(kluc_mena("Vianoce CZ/SK"), "vianoce cz sk");
        assert_eq!(kluc_mena("  vianoce   cz _ sk "), "vianoce cz sk");
        assert_eq!(kluc_mena("\u{feff}JARNÉ PRÁZDNINY"), "jarne prazdniny");
        assert_eq!(kluc_mena("Veľká noc"), "velka noc");
        assert_eq!(kluc_mena("Žilinský kraj"), "zilinsky kraj");
        assert_eq!(kluc_mena("MDŽ"), "mdz");
        assert_eq!(kluc_mena("--"), "");
    }

    #[test]
    fn predvolene_pravidla_su_vsetky_platne() {
        let p = predvolene();
        assert_eq!(p.len(), PREDVOLENE.len(), "každý riadok tabuľky vlastníka je platný");
        let nadpisy: Vec<&str> = p.iter().map(|p| p.nadpis.as_str()).collect();
        assert_eq!(
            nadpisy,
            [
                "Vianoce CZ/SK",
                "Vianoce",
                "Valentín",
                "Jarné prázdniny",
                "MDŽ",
                "Veľká noc",
                "SNP",
                "Zima",
                "Jar",
                "Leto",
                "Jeseň",
                "ZLATÝ FOND CZ/SK",
                "ROZPRÁVKY"
            ]
        );
    }

    /// Termíny vlastníka (10. 12. 19:34–19:44) – prvý a posledný deň a deň pred a po.
    #[test]
    fn terminy_vlastnika() {
        let p = predvolene();
        let o = |nadpis: &str| p.iter().find(|p| p.nadpis == nadpis).unwrap().obdobie;
        let plati = |nadpis: &str, r: i32, m: u8, d: u8| o(nadpis).plati(Den::novy(r, m, d));
        // Vianoce od 1. adventnej nedele (2026: 29. 11.) do 8. 1. (2 dni po Troch kráľoch)
        for n in ["Vianoce", "Vianoce CZ/SK"] {
            assert!(!plati(n, 2026, 11, 28) && plati(n, 2026, 11, 29), "{n} začiatok");
            assert!(plati(n, 2027, 1, 8) && !plati(n, 2027, 1, 9), "{n} koniec 8. 1.");
            // 2027: 1. adventná nedeľa 28. 11.
            assert!(!plati(n, 2027, 11, 27) && plati(n, 2027, 11, 28));
        }
        // Zima 1. 12. – deň pred jarnou rovnodennosťou (2027: 20. 3.)
        assert!(!plati("Zima", 2026, 11, 30) && plati("Zima", 2026, 12, 1));
        assert!(plati("Zima", 2027, 3, 19) && !plati("Zima", 2027, 3, 20));
        assert!(plati("Jar", 2027, 3, 20) && !plati("Jar", 2027, 3, 19));
        // Jar do dňa pred letným slnovratom (2027: 21. 6.), leto do dňa pred jesennou rovnodennosťou (2027: 23. 9.)
        assert!(plati("Jar", 2027, 6, 20) && !plati("Jar", 2027, 6, 21) && plati("Leto", 2027, 6, 21));
        assert!(plati("Leto", 2027, 9, 22) && !plati("Leto", 2027, 9, 23) && plati("Jeseň", 2027, 9, 23));
        assert!(plati("Jeseň", 2027, 11, 30) && !plati("Jeseň", 2027, 12, 1));
        // Valentín 11.–16. 2., MDŽ 6.–9. 3., SNP 27.–30. 8.
        assert!(!plati("Valentín", 2027, 2, 10) && plati("Valentín", 2027, 2, 11));
        assert!(plati("Valentín", 2027, 2, 16) && !plati("Valentín", 2027, 2, 17));
        assert!(!plati("MDŽ", 2027, 3, 5) && plati("MDŽ", 2027, 3, 6) && plati("MDŽ", 2027, 3, 9));
        assert!(!plati("MDŽ", 2027, 3, 10));
        assert!(!plati("SNP", 2027, 8, 26) && plati("SNP", 2027, 8, 27) && plati("SNP", 2027, 8, 30));
        assert!(!plati("SNP", 2027, 8, 31));
        // Veľká noc 2027: nedeľa 28. 3. → Kvetná nedeľa 21. 3. – Veľkonočný pondelok 29. 3.
        assert!(!plati("Veľká noc", 2027, 3, 20) && plati("Veľká noc", 2027, 3, 21));
        assert!(plati("Veľká noc", 2027, 3, 29) && !plati("Veľká noc", 2027, 3, 30));
        // H214: jarné prázdniny – spoločný rozsah SK a CZ 1. 2. – 14. 3. 2027 (bez kraja)
        assert!(!plati("Jarné prázdniny", 2027, 1, 31) && plati("Jarné prázdniny", 2027, 2, 1));
        assert!(plati("Jarné prázdniny", 2027, 3, 14) && !plati("Jarné prázdniny", 2027, 3, 15));
    }

    /// H203 d5, d6: chyba s číslom riadka; spojovník bez medzier; obrátené pravidlo odmietnuté.
    #[test]
    fn subor_pravidiel_chyby_s_cislom_riadka() {
        let t = "\u{feff}# tematické zoznamy\r\n\
                 VALENTINE, valentín | Valentín | 11.2.-16.2.\r\n\
                 \r\n\
                 ZLE | bez obdobia\r\n\
                 EASTER | Veľká noc | velka_noc+1–velka_noc-7\r\n\
                 JAR | Jar | 30.2.–1.5.\r\n\
                 | Bez mena | 1.1.–2.1.\r\n\
                 LETO | | leto–jesen-1\r\n\
                 SNP ; SNP ; 27.8. - 30.8.\r\n\
                 JESEN | Jeseň | jesen-30.11.\r\n\
                 JP | Jarné prázdniny | Jarné prázdniny\r\n";
        let (p, chyby) = z_textu(t);
        assert_eq!(p.len(), 4);
        assert_eq!(p[0].mena, ["valentine", "valentin"]);
        assert!(p[0].obdobie.plati(Den::novy(2027, 2, 16)));
        assert_eq!(p[1].nadpis, "SNP");
        assert_eq!(p[2].obdobie.text(), "jesen–30.11.");
        assert_eq!(p[3].obdobie, ObdobieZoznamu::JarnePrazdniny);
        let r: Vec<usize> = chyby.iter().map(|c| c.riadok).collect();
        assert_eq!(r, [4, 5, 6, 7, 8]);
        assert!(chyby[1].dovod.contains("200 dní"), "{:?}", chyby[1]);
        let pr = Pravidla::z_suboru(Some(t));
        assert_eq!(pr.zdroj, ZdrojPravidiel::Subor);
        let popis = pr.popis();
        assert!(popis.contains("riadok 5 – obdobie je dlhšie") && !popis.contains("EASTER"), "{popis}");
        // súbor bez platného riadka → zabudované; bez súboru zabudované
        let zle = Pravidla::z_suboru(Some("# nič\nZLE\n"));
        assert_eq!(
            (zle.zdroj, zle.pravidla.len(), zle.chyby.len()),
            (ZdrojPravidiel::SuborBezPravidiel, 13, 1)
        );
        assert_eq!(Pravidla::z_suboru(None).zdroj, ZdrojPravidiel::Zabudovane);
        // Debug bez mien a nadpisov
        let d = format!("{pr:?}");
        assert!(!d.contains("valentin") && !d.contains("Valent"), "{d}");
    }

    /// Kontrola H210 d1: mená vlastníka s „/“ – viac mien toho istého pravidla za sebou (výťah H212).
    #[test]
    fn h210_mena_s_lomkou() {
        let p = predvolene();
        let pr = |n: &str| p.iter().find(|x| x.nadpis == n).unwrap();
        for (meno, nadpis) in [
            ("JAR/SPRING", "Jar"),
            ("Spring-Jar", "Jar"),
            ("LETO/SUMMER", "Leto"),
            ("AUTUMN/JESEN", "Jeseň"),
            ("Jeseň / Autumn", "Jeseň"),
            ("ZIMA-WINTER", "Zima"),
            ("EASTER / VEĽKÁ NOC", "Veľká noc"),
        ] {
            assert!(pr(nadpis).zodpoveda(meno), "{meno} → {nadpis}");
        }
        assert!(!pr("Vianoce").zodpoveda("VIANOCE CZ-SK"), "CZ, SK nie sú mená pravidla Vianoce");
        assert!(pr("Vianoce CZ/SK").zodpoveda("VIANOCE CZ-SK"));
        assert!(!pr("Jar").zodpoveda("JARNE PRAZDNINY") && !pr("Jar").zodpoveda("jar 2027"));
        assert!(!pr("Leto").zodpoveda(""));
    }

    #[test]
    fn volby_na_kartu_a_spat() {
        let mut v = VolbyTematickych::default();
        assert_eq!(VolbyTematickych::z_textu(&v.text()), v);
        v.blok = false;
        v.nastav("vianoce cz sk", false);
        v.nastav("zima", false);
        let t = v.text();
        assert_eq!(t, "v1\nblok=0\nvypnute=vianoce cz sk\nvypnute=zima\n");
        assert_eq!(VolbyTematickych::z_textu(&t), v);
        assert_eq!(VolbyTematickych::z_textu("nezmysel\r\n"), VolbyTematickych::default());
        assert!(!v.zapnuty("vianoce cz sk") && v.zapnuty("vianoce"));
        v.nastav("zima", true);
        assert_eq!(v.vypnute, ["vianoce cz sk"]);
    }

    /// Verejné zoznamy z vymyslených skúšobných súborov (verejne známe tituly): rozbor, skrytý zoznam, chyby
    /// s menom súboru a číslom riadka, `Debug` bez nadpisov a názvov.
    fn skusobne() -> VerejneZoznamy {
        let zoznamy = "# skúška\n\
                       VIANOCE | Vianoce | advent–8.1. | nie\n\
                       ZIMA | Zima | 1.12.–jar-1\n\
                       SKRYTY | Skrytý | 1.12.–31.12. | ano\n\
                       JARNE-PRAZDNINY | Jarné prázdniny | jarne_prazdniny | nie\n\
                       LETO | Leto | leto–jesen-1 | nie\n\
                       zle meno | X | 1.1.–2.1. | nie\n\
                       ZIMA | Znova | 1.1.–2.1. | nie\n\
                       BEZ-SUBORU | Bez súboru | 1.12.–31.12. | nie\n";
        verejne_z_textov(zoznamy, |m| match m {
            "VIANOCE" => Some(
                "# Vianoce – odporúčania ORCHIDEA\r\n\
                 film | tmdb:771 | imdb:tt0099785 | Sám doma | 1990\r\n\
                 serial | tmdb:- | imdb:tt0944947 | Vymyslený seriál | 2011\r\n\
                 film | tmdb:x | imdb:- | Zlý | 2000\r\n",
            ),
            "ZIMA" => Some("film | tmdb:- | imdb:- | Ľadové kráľovstvo | 2013\n"),
            "SKRYTY" => Some("film | tmdb:1 | imdb:- | A | 2000\n"),
            "JARNE-PRAZDNINY" => Some("film | tmdb:2 | imdb:- | B | 2001\n"),
            "LETO" => Some(""),
            _ => None,
        })
    }

    #[test]
    fn h214_verejne_zoznamy_rozbor() {
        let v = skusobne();
        let mena: Vec<&str> = v.zoznamy.iter().map(|z| z.meno.as_str()).collect();
        assert_eq!(mena, ["VIANOCE", "ZIMA", "SKRYTY", "JARNE-PRAZDNINY", "LETO", "BEZ-SUBORU"]);
        let vi = &v.zoznamy[0];
        assert_eq!((vi.nadpis.as_str(), vi.skryty, vi.tituly.len()), ("Vianoce", false, 2));
        assert_eq!(
            vi.tituly[0],
            TitulVerejny {
                druh: DruhTitulu::Film,
                tmdb: Some(771),
                imdb: Some("tt0099785".into()),
                nazov: "Sám doma".into(),
                rok: Some(1990)
            }
        );
        assert_eq!((vi.tituly[1].druh, vi.tituly[1].tmdb), (DruhTitulu::Serial, None));
        assert_eq!((vi.kluc(), vi.id()), ("vianoce".to_string(), "verejny:VIANOCE".to_string()));
        assert!(v.zoznamy[2].skryty && !v.zoznamy[1].skryty, "bez štvrtej časti nie skrytý");
        let viditelne: Vec<String> = v.viditelne().into_iter().map(|z| z.meno).collect();
        assert!(!viditelne.contains(&"SKRYTY".to_string()) && viditelne.len() == 5);
        let chyby: Vec<(String, usize)> = v.chyby.iter().map(|(s, c)| (s.clone(), c.riadok)).collect();
        assert_eq!(
            chyby,
            [
                ("VIANOCE.TXT".to_string(), 4),
                ("ZOZNAMY.TXT".to_string(), 7),
                ("ZOZNAMY.TXT".to_string(), 8),
                ("ZOZNAMY.TXT".to_string(), 9)
            ]
        );
        let popis = v.popis();
        assert!(popis.starts_with("zoznamov 6 (skrytých 1), titulov 5, chyby 4"), "{popis}");
        let d = format!("{v:?}");
        for zakazane in ["Sám", "Vymyslený", "Ľadové", "Vianoce", "771", "tt0"] {
            assert!(!d.contains(zakazane) && !popis.contains(zakazane), "{zakazane} v {d}");
        }
    }

    #[test]
    fn h214_riadok_titulu() {
        let t = |r: &str| titul_z_riadku(r);
        assert_eq!(t("  # poznámka").unwrap(), None);
        assert_eq!(t("").unwrap(), None);
        let s = t("Serial | tmdb:1399 | imdb:- | A | -").unwrap().unwrap();
        assert_eq!((s.druh, s.tmdb, s.imdb.as_deref(), s.rok), (DruhTitulu::Serial, Some(1399), None, None));
        assert_eq!(t("film | tmdb:- | imdb:- | - | 2000"), Err("titul bez označení aj bez názvu"));
        assert_eq!(t("sezona | tmdb:1 | imdb:- | A | 2000"), Err("druh nie je film ani serial"));
        assert_eq!(t("film | tmdb:0 | imdb:- | A | 2000"), Err("neplatné tmdb"));
        assert_eq!(t("film | tmdb:1 | imdb:tt | A | 2000"), Err("neplatné imdb"));
        assert_eq!(t("film | 1 | imdb:- | A | 2000"), Err("chýba „tmdb:“"));
        assert_eq!(t("film | tmdb:1 | imdb:- | A | 20"), Err("neplatný rok"));
        assert!(t("film | tmdb:1 | A | 2000").is_err());
        assert_eq!(format!("{s:?}"), "TitulVerejny(Serial, tmdb áno, imdb nie)");
    }

    /// V menu len zapnuté, neskryté zoznamy v období s aspoň jedným titulom v knižnici; stav pre Nastavenia.
    #[test]
    fn h214_v_menu_len_v_obdobi_a_s_titulom_v_kniznici() {
        let z = skusobne().viditelne();
        let v = VolbyTematickych::default();
        let vsetky = |_: usize| Some(3);
        // 11. 12. 2026: Vianoce, Zima (BEZ-SUBORU nemá tituly)
        assert_eq!(nadpisy(&aktivne(&z, vsetky, den(2026, 12, 11), &v, Jazyk::Sk)), ["Vianoce", "Zima"]);
        let a = aktivne(&z, vsetky, den(2026, 12, 11), &v, Jazyk::Sk);
        assert_eq!((a[1].zoznam, a[1].id.as_str()), (1, "verejny:ZIMA"));
        // Vianoce v knižnici nič, Zima ešte nevedno → nič; potom len Zima
        assert!(
            aktivne(&z, |i| if i == 0 { Some(0) } else { None }, den(2026, 12, 11), &v, Jazyk::Sk).is_empty()
        );
        assert_eq!(nadpisy(&aktivne(&z, Some, den(2026, 12, 11), &v, Jazyk::Sk)), ["Zima"]);
        // jarné prázdniny 16. 2. 2027 (aj zima); leto bez titulov nikdy
        assert_eq!(
            nadpisy(&aktivne(&z, vsetky, den(2027, 2, 16), &v, Jazyk::Sk)),
            ["Zima", "Jarné prázdniny"]
        );
        assert!(aktivne(&z, vsetky, den(2027, 7, 1), &v, Jazyk::Sk).is_empty());
        // neznámy čas, vypnutý blok, vypnutý zoznam
        assert!(aktivne(&z, vsetky, None, &v, Jazyk::Sk).is_empty());
        let vyp = VolbyTematickych { blok: false, ..Default::default() };
        assert!(aktivne(&z, vsetky, den(2026, 12, 11), &vyp, Jazyk::Sk).is_empty());
        let mut jeden = VolbyTematickych::default();
        jeden.nastav(&z[0].kluc(), false);
        assert_eq!(nadpisy(&aktivne(&z, vsetky, den(2026, 12, 11), &jeden, Jazyk::Sk)), ["Zima"]);
        assert!(!v_obdobi(&z[0], den(2026, 12, 11), &jeden) && v_obdobi(&z[1], den(2026, 12, 11), &jeden));
        // stav
        let d = den(2026, 12, 11);
        assert_eq!(stav_zoznamu(&z[0], Some(2), d), StavPravidla::Teraz);
        assert_eq!(stav_zoznamu(&z[0], Some(0), d), StavPravidla::BezZoznamu);
        assert_eq!(stav_zoznamu(&z[0], None, d), StavPravidla::Hlada);
        assert_eq!(stav_zoznamu(&z[2], None, d), StavPravidla::MimoObdobia);
        assert_eq!(stav_zoznamu(&z[2], None, den(2027, 2, 1)), StavPravidla::Hlada);
        assert_eq!(stav_zoznamu(&z[3], None, den(2027, 1, 1)), StavPravidla::MimoObdobia);
        assert_eq!(stav_zoznamu(&z[3], None, den(2027, 7, 1)), StavPravidla::BezZoznamu, "leto bez titulov");
        assert_eq!(stav_zoznamu(&z[4], None, d), StavPravidla::BezZoznamu, "bez titulov");
        // H210 d5: o rok neskôr – jarné prázdniny bez termínov
        assert_eq!(stav_zoznamu(&z[2], Some(1), den(2028, 2, 16)), StavPravidla::BezTerminov);
        assert!(!ObdobieZoznamu::JarnePrazdniny.bez_terminov(den(2027, 4, 1)));
        // najviac päť
        let mnoho: Vec<VerejnyZoznam> = (0..8)
            .map(|i| VerejnyZoznam { meno: format!("Z{i}"), nadpis: format!("N{i}"), ..z[1].clone() })
            .collect();
        assert_eq!(aktivne(&mnoho, vsetky, den(2026, 12, 11), &v, Jazyk::Sk).len(), NAJVIAC_V_MENU);
    }

    /// Súbory v repozitári (`lyra/s3/verejne/`): ZOZNAMY.TXT bez chyby, každý zoznam má súbor, zabudované nadpisy
    /// a obdobia ako pravidlá vlastníka H206, kľúče volieb rovnaké ako prvé mená pravidiel (staré voľby platia).
    #[test]
    fn h214_subory_v_repozitari() {
        let t = include_str!("../../../lyra/s3/verejne/ZOZNAMY.TXT");
        let v = verejne_z_textov(t, |_| Some(""));
        assert!(v.chyby.is_empty(), "{:?}", v.chyby);
        let p = predvolene();
        assert_eq!(v.zoznamy.len(), p.len());
        for (z, p) in v.zoznamy.iter().zip(&p) {
            assert_eq!((z.nadpis.as_str(), z.obdobie, z.skryty), (p.nadpis.as_str(), p.obdobie, false));
            assert_eq!(z.preklady, p.preklady, "H352: preklady nadpisu {}", z.meno);
            assert_eq!(z.kluc(), p.kluc(), "kľúč volieb {}", z.meno);
        }
    }

    /// **H352:** obdobie „stále“ platí každý deň a ZLATÝ FOND CZ/SK sa spáruje s menom zoznamu vlastníka.
    #[test]
    fn h352_stale_a_zlaty_fond() {
        for t in ["stale", "stále", "STÁLE"] {
            assert_eq!(ObdobieZoznamu::z_textu(t), Ok(ObdobieZoznamu::Stale));
        }
        assert_eq!(ObdobieZoznamu::Stale.text(), "stale");
        for (r, m, d) in [(2026, 1, 1), (2026, 7, 15), (2026, 12, 24), (2028, 2, 29)] {
            assert!(ObdobieZoznamu::Stale.plati(den(r, m, d).unwrap()));
        }
        let p = predvolene();
        let z = p.iter().find(|p| p.nadpis == "ZLATÝ FOND CZ/SK").expect("pravidlo ZLATÝ FOND");
        assert_eq!(z.obdobie, ObdobieZoznamu::Stale);
        assert!(z.zodpoveda("ZLATÝ FOND CZ-SK"));
        assert!(z.zodpoveda("Zlatý fond CZ/SK"));
        assert!(!z.zodpoveda("Zlatý fond"));
        for j in Jazyk::VSETKY {
            assert_eq!(z.nadpis_v(j), "ZLATÝ FOND CZ/SK", "ZLATÝ FOND rovnako vo všetkých jazykoch");
        }
        // ROZPRÁVKY – stále, za ZLATÝM FONDOM, posledné pravidlo (stále zoznamy za sezónnymi)
        let r = p.last().unwrap();
        assert_eq!((r.nadpis.as_str(), r.obdobie), ("ROZPRÁVKY", ObdobieZoznamu::Stale));
        assert_eq!(p[p.len() - 2].nadpis, "ZLATÝ FOND CZ/SK");
        assert!(r.zodpoveda("ROZPRAVKY") && r.zodpoveda("Rozprávky") && r.zodpoveda("Pohádky"));
        assert!(!r.zodpoveda("Rozprávky CZ"));
        let po_rade: Vec<&str> = Jazyk::VSETKY.iter().map(|&j| r.nadpis_v(j)).collect();
        assert_eq!(po_rade, ["POHÁDKY", "ROZPRÁVKY", "FAIRY TALES"], "cs, sk, en");
    }

    /// **H359 (vlastník 22. 12. 2026):** stále zoznamy (ZLATÝ FOND CZ/SK, ROZPRÁVKY) sú v menu **vždy**, keď majú
    /// titul v knižnici – aj keď platí 6+ sezónnych; sezónne vyplnia zvyšok stropu, stále na konci, preklady ostávajú.
    #[test]
    fn h359_stale_vzdy_v_menu() {
        let mut t = String::new();
        // stále zoznamy v súbore pred sezónnymi – poradie v menu aj tak: sezónne, potom stále
        t.push_str("ZLATY-FOND-CZ-SK | ZLATÝ FOND CZ/SK | stále\n");
        for i in 0..7 {
            t.push_str(&format!("S{i} | Sezónny {i} | 1.12.–31.12.\n"));
        }
        t.push_str("ROZPRAVKY | ROZPRÁVKY [cs: POHÁDKY] [en: FAIRY TALES] | stále\n");
        let z = verejne_z_textov(&t, |_| Some("film | tmdb:1 | imdb:- | A | 2000\n")).viditelne();
        assert_eq!(z.len(), 9);
        let v = VolbyTematickych::default();
        let vsetky = |_: usize| Some(3);
        let d = den(2026, 12, 22);
        let a = aktivne(&z, vsetky, d, &v, Jazyk::Sk);
        assert_eq!(a.len(), NAJVIAC_V_MENU, "strop menu ostáva");
        assert_eq!(nadpisy(&a), ["Sezónny 0", "Sezónny 1", "Sezónny 2", "ZLATÝ FOND CZ/SK", "ROZPRÁVKY"]);
        assert_eq!(a.iter().filter(|a| a.stale).count(), 2);
        assert!(a[..3].iter().all(|a| !a.stale) && a[3..].iter().all(|a| a.stale), "stále na konci");
        assert_eq!((a[3].zoznam, a[4].zoznam), (0, 8), "index zoznamu v súbore ostáva");
        let po_rade: Vec<String> =
            Jazyk::VSETKY.iter().map(|&j| aktivne(&z, vsetky, d, &v, j)[4].nadpis.clone()).collect();
        assert_eq!(po_rade, ["POHÁDKY", "ROZPRÁVKY", "FAIRY TALES"], "preklady nadpisu (cs, sk, en)");
        // stály bez titulu v knižnici nie je v menu – jeho miesto dostane sezónny
        let bez_zf = |i: usize| if i == 0 { Some(0) } else { Some(3) };
        assert_eq!(
            nadpisy(&aktivne(&z, bez_zf, d, &v, Jazyk::Sk)),
            ["Sezónny 0", "Sezónny 1", "Sezónny 2", "Sezónny 3", "ROZPRÁVKY"]
        );
        // vypnutý stály zoznam (Nastavenia) v menu nie je
        let mut vyp = VolbyTematickych::default();
        vyp.nastav(&z[8].kluc(), false);
        assert_eq!(nadpisy(&aktivne(&z, vsetky, d, &vyp, Jazyk::Sk)).last(), Some(&"ZLATÝ FOND CZ/SK"));
        // v lete len stále
        assert_eq!(
            nadpisy(&aktivne(&z, vsetky, den(2027, 7, 1), &v, Jazyk::Sk)),
            ["ZLATÝ FOND CZ/SK", "ROZPRÁVKY"]
        );
        // rozdelenie stropu
        assert_eq!(pocty_v_menu(7, 2), (3, 2));
        assert_eq!(pocty_v_menu(2, 2), (2, 2));
        assert_eq!(pocty_v_menu(9, 0), (5, 0));
        assert_eq!(pocty_v_menu(3, 9), (0, 5));
    }

    /// **H392 (vlastník 23. 12. 19:40 – názvy zoznamov hneď):** o mieste v menu rozhodne hostiteľ (aj zoznam, ktorý sa
    /// ešte hľadá); bez času zo siete len stále zoznamy – sezónne pribudnú s časom; stav v Nastaveniach rovnako.
    #[test]
    fn h392_bez_casu_len_stale_a_v_menu_aj_hladane() {
        let z = verejne_z_textov(
            "ZIMA | Zima | 1.12.–jar-1\nZLATY-FOND-CZ-SK | ZLATÝ FOND CZ/SK | stále\nLETO | Leto | leto–jesen-1\n",
            |_| Some("film | tmdb:1 | imdb:- | A | 2000\n"),
        )
        .viditelne();
        let v = VolbyTematickych::default();
        // hostiteľ: všetky v menu (ešte sa hľadajú) – v decembri Zima a stály; bez času len stály
        assert_eq!(
            nadpisy(&aktivne_v_menu(&z, |_| true, den(2026, 12, 23), &v, Jazyk::Sk)),
            ["Zima", "ZLATÝ FOND CZ/SK"]
        );
        assert_eq!(nadpisy(&aktivne_v_menu(&z, |_| true, None, &v, Jazyk::Sk)), ["ZLATÝ FOND CZ/SK"]);
        assert_eq!(nadpisy(&aktivne_v_menu(&z, |i| i == 0, den(2026, 12, 23), &v, Jazyk::Sk)), ["Zima"]);
        assert!(ObdobieZoznamu::Stale.plati_v(None) && !z[0].obdobie.plati_v(None));
        assert!(v_obdobi(&z[1], None, &v) && !v_obdobi(&z[0], None, &v));
        // pôvodné `aktivne` (počty) bez zmeny – bez času aj tu len stály
        assert_eq!(nadpisy(&aktivne(&z, |_| Some(2), None, &v, Jazyk::Sk)), ["ZLATÝ FOND CZ/SK"]);
        assert_eq!(stav_zoznamu(&z[1], None, None), StavPravidla::Hlada);
        assert_eq!(stav_zoznamu(&z[0], None, None), StavPravidla::MimoObdobia);
    }

    /// **H352:** nadpis s prekladmi `ROZPRÁVKY [cs: POHÁDKY]` – zátvorka bez kódu jazyka patrí k nadpisu, limit 40
    /// znakov pre každý preklad zvlášť, chyby; verejný zoznam aj menu v jazyku rozhrania.
    #[test]
    fn h352_preklad_nadpisu() {
        let n = |t: &str| nadpis_z_textu(t);
        assert_eq!(n(" Leto "), Ok(("Leto".into(), vec![])));
        assert_eq!(
            n("ROZPRÁVKY [cs: POHÁDKY]"),
            Ok(("ROZPRÁVKY".into(), vec![(Jazyk::Cs, "POHÁDKY".into())]))
        );
        assert_eq!(
            n("ROZPRÁVKY [CS:POHÁDKY]  [en: FAIRY TALES]"),
            Ok(("ROZPRÁVKY".into(), vec![(Jazyk::Cs, "POHÁDKY".into()), (Jazyk::En, "FAIRY TALES".into())]))
        );
        // zátvorka bez kódu jazyka rozhrania je súčasť nadpisu
        assert_eq!(n("Filmy [1990]"), Ok(("Filmy [1990]".into(), vec![])));
        assert_eq!(n("Filmy [de: Märchen]"), Ok(("Filmy [de: Märchen]".into(), vec![])));
        assert_eq!(n("Filmy [cz-sk: x]"), Ok(("Filmy [cz-sk: x]".into(), vec![])));
        // limit 40 znakov každý zvlášť: 40 + 40 je v poriadku, 41 nie
        let a40 = "a".repeat(40);
        assert!(n(&format!("{a40} [cs: {a40}] [en: {a40}]")).is_ok());
        assert_eq!(n(&format!("{a40}a [cs: x]")), Err("nadpis je dlhší ako 40 znakov"));
        assert_eq!(n(&format!("x [cs: {a40}a]")), Err("preklad nadpisu je dlhší ako 40 znakov"));
        assert_eq!(n("x [cs: ]"), Err("prázdny preklad nadpisu"));
        assert_eq!(n("x [cs: a] [cs: b]"), Err("preklad nadpisu do jazyka dvakrát"));
        assert_eq!(n("[cs: POHÁDKY]"), Err("chýba nadpis"));
        // verejný zoznam a menu v jazyku rozhrania
        let v = verejne_z_textov("ROZPRAVKY | ROZPRÁVKY [cs: POHÁDKY] | stále | nie\n", |_| {
            Some("film | tmdb:1 | imdb:- | A | 2000\n")
        });
        assert!(v.chyby.is_empty(), "{:?}", v.chyby);
        let z = &v.zoznamy;
        assert_eq!(
            (z[0].nadpis_v(Jazyk::Cs), z[0].nadpis_v(Jazyk::Sk), z[0].nadpis_v(Jazyk::En)),
            ("POHÁDKY", "ROZPRÁVKY", "ROZPRÁVKY")
        );
        assert!(!format!("{z:?}").contains("POH"), "Debug bez nadpisu");
        let v0 = VolbyTematickych::default();
        for (j, ocak) in [(Jazyk::Cs, "POHÁDKY"), (Jazyk::Sk, "ROZPRÁVKY")] {
            let a = aktivne(z, |_| Some(1), den(2026, 7, 1), &v0, j);
            assert_eq!(a.iter().map(|a| a.nadpis.as_str()).collect::<Vec<_>>(), [ocak]);
        }
        // bez titulu v knižnici nič (prázdny súbor = nič v menu)
        assert!(aktivne(z, |_| Some(0), den(2026, 7, 1), &v0, Jazyk::Sk).is_empty());
        // chybný preklad v ZOZNAMY.TXT = chybný riadok
        let zle = verejne_z_textov("X | X [cs: ] | stále\n", |_| Some(""));
        assert_eq!((zle.zoznamy.len(), zle.chyby.len()), (0, 1));
    }
}

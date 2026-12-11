//! **H206 – Tematické zoznamy** servera médií S3 (vlastník 10. 12. 19:34–19:44): v ľavom menu S3 pod blokom Hľadať
//! samostatný orámovaný blok so zoznamami z **Moje zoznamy**, ktoré patria k práve platnému ročnému obdobiu alebo
//! sviatku (Vianoce, Zima, Valentín …); nadpisy tučne, výber → vpravo tituly zoznamu (rovnaká mriežka ako zoznamy).
//!
//! - **Pravidlá** ([`PravidloZoznamu`]): meno zoznamu v Moje zoznamy (aj viac mien) → nadpis v menu → obdobie.
//!   Vlastník ich upravuje sám na PC v súbore [`SUBOR`] v priečinku meraní `_domov\` (na krabičku samostatnou
//!   cestou vedľa balíka `_domov` – `sklenik_korene::tematicke`, kontrola H210 D1). Bez súboru platia
//!   **zabudované** pravidlá ([`predvolene`] – tabuľka vlastníka). Súbor bez jediného platného riadka = zabudované
//!   (preklep nezmaže blok).
//! - **Zápis súboru** (UTF-8, aj s BOM a CRLF; `#` = poznámka): jeden zoznam na riadok
//!   `MENO ZOZNAMU[, ĎALŠIE MENO] | Nadpis v menu | obdobie`, obdobie ako v kalendári
//!   ([`orchidea_lokalizacia::kalendar::Rozsah::z_textu`]): `11.2.–16.2.` (aj `11.2.-16.2.`, `11.2. - 16.2.`),
//!   `advent–8.1.`, `1.12.–jar-1`, `velka_noc-7–velka_noc+1`, `jesen–30.11.`, alebo `jarne_prazdniny` (podľa kraja
//!   z počasia krabičky – [`jarne_prazdniny`]). Chybný riadok sa vynechá a hlási sa **číslom riadka** (H203 d5);
//!   obdobie dlhšie ako [`NAJDLHSIE_OBDOBIE_DNI`] dní (napr. obrátené pravidlo „velka_noc+1–velka_noc-7“ cez celý
//!   rok) sa odmietne (H203 d6).
//! - **Zhoda mena** ([`kluc_mena`]): bez ohľadu na veľkosť písmen, diakritiku a oddeľovače „-“, „/“, „_“ –
//!   „VIANOCE CZ-SK“ = „Vianoce CZ/SK“ = „vianoce cz sk“.
//! - **Voľby** ([`VolbyTematickych`]): celý blok zapnutý / vypnutý (predvolene zapnutý) a jednotlivé zoznamy
//!   vypnuté (Nastavenia S3 → Tematické zoznamy); hostiteľ ich uloží na kartu.
//!
//! **Súkromie:** mená zoznamov vlastníka nikdy do denníka – `Debug` pravidiel aj zoznamov len počty; chyby súboru
//! len číslo riadka a dôvod. **Chladný systém:** čistý výpočet bez stavu a časovača – hostiteľ sa pýta pri otvorení
//! servera médií, ľavého menu a pri zmene zoznamov či volieb.

use orchidea_lokalizacia::kalendar::{Den, Rozsah};

/// Súbor pravidiel v priečinku `_domov` na PC (meno bez ohľadu na veľkosť písmen).
pub const SUBOR: &str = "TEMATICKE-ZOZNAMY.TXT";
/// Najviac tematických zoznamov naraz v ľavom menu (ostatné sa neukážu – menu musí ostať čitateľné).
pub const NAJVIAC_V_MENU: usize = 5;
/// Najdlhšie obdobie pravidla v dňoch – dlhšie je takmer isto obrátené (H203 d6).
pub const NAJDLHSIE_OBDOBIE_DNI: i64 = 200;
/// Najdlhší nadpis v znakoch.
pub const NAJDLHSI_NADPIS: usize = 40;
/// Najviac pravidiel zo súboru.
pub const NAJVIAC_PRAVIDIEL: usize = 40;
/// Kľúčové slovo obdobia jarných prázdnin.
pub const JARNE_PRAZDNINY: &str = "jarne_prazdniny";

/// Obdobie, v ktorom sa tematický zoznam ukáže.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObdobieZoznamu {
    /// pevné pravidlo kalendára (deň, Veľká noc, advent, rovnodennosť či slnovrat s posunom)
    Rozsah(Rozsah),
    /// jarné prázdniny podľa kraja z počasia krabičky ([`jarne_prazdniny`])
    JarnePrazdniny,
}

impl ObdobieZoznamu {
    /// Platí obdobie v deň `d`? `kraj` = kraj z počasia krabičky (len jarné prázdniny).
    pub fn plati(self, d: Den, kraj: Option<&str>) -> bool {
        match self {
            ObdobieZoznamu::Rozsah(r) => r.obsahuje(d),
            ObdobieZoznamu::JarnePrazdniny => {
                kraj.is_some_and(|k| jarne_prazdniny(k).iter().any(|&(od, po)| od <= d && d <= po))
            }
        }
    }

    /// Text obdobia v zápise súboru („advent–8.1.“, „jarne_prazdniny“).
    pub fn text(self) -> String {
        match self {
            ObdobieZoznamu::Rozsah(r) => r.text(),
            ObdobieZoznamu::JarnePrazdniny => JARNE_PRAZDNINY.into(),
        }
    }

    /// Obdobie z textu súboru; chyba = pevný dôvod (do denníka s číslom riadka).
    pub fn z_textu(t: &str) -> Result<ObdobieZoznamu, &'static str> {
        let t = t.trim();
        if kluc_mena(t).replace(' ', "_") == JARNE_PRAZDNINY {
            return Ok(ObdobieZoznamu::JarnePrazdniny);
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
    /// nadpis v ľavom menu a v Nastaveniach (tučne)
    pub nadpis: String,
    pub obdobie: ObdobieZoznamu,
}

impl std::fmt::Debug for PravidloZoznamu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PravidloZoznamu(mien {}, {})", self.mena.len(), self.obdobie.text())
    }
}

impl PravidloZoznamu {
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
pub const PREDVOLENE: [(&str, &str, &str); 11] = [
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
    let nadpis = nadpis.trim();
    if nadpis.is_empty() {
        return Err("chýba nadpis");
    }
    if nadpis.chars().count() > NAJDLHSI_NADPIS {
        return Err("nadpis je dlhší ako 40 znakov");
    }
    let obdobie = ObdobieZoznamu::z_textu(obdobie)?;
    Ok(Some(PravidloZoznamu { mena: kluce, nadpis: nadpis.to_string(), obdobie }))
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

/// Voľby tematických zoznamov (Nastavenia S3): celý blok a vypnuté zoznamy (kľúče [`PravidloZoznamu::kluc`]).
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
    /// Zapnutý zoznam pravidla `p`? Vypnutý je, keď sa hocktoré meno pravidla zhoduje s vypnutým kľúčom (kontrola
    /// H210 d4 – zmena poradia mien v súbore vypnutie nezruší).
    pub fn zapnuty(&self, p: &PravidloZoznamu) -> bool {
        !self.vypnute.iter().any(|k| p.mena.contains(k))
    }

    /// Zapne či vypne zoznam pravidla `p` (kľúč = prvé meno; zapnutie zruší vypnutie pod hocktorým menom).
    pub fn nastav(&mut self, p: &PravidloZoznamu, zapnut: bool) {
        self.vypnute.retain(|k| !p.mena.contains(k));
        if !zapnut {
            self.vypnute.push(p.kluc().to_string());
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

/// Zoznam z Moje zoznamy (id na obrazovke a meno). `Debug` bez mena.
#[derive(Clone, PartialEq, Eq)]
pub struct ZoznamNaVyber {
    pub id: String,
    pub meno: String,
}

impl std::fmt::Debug for ZoznamNaVyber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ZoznamNaVyber(meno {} znakov)", self.meno.chars().count())
    }
}

/// Tematický zoznam v ľavom menu: index pravidla, id zoznamu a nadpis. `Debug` bez nadpisu.
#[derive(Clone, PartialEq, Eq)]
pub struct AktivnyZoznam {
    pub pravidlo: usize,
    pub id: String,
    pub nadpis: String,
}

impl std::fmt::Debug for AktivnyZoznam {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AktivnyZoznam(pravidlo {})", self.pravidlo)
    }
}

/// Stav pravidla v deň `d` (Nastavenia S3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StavPravidla {
    /// zoznam je v Moje zoznamy a obdobie práve platí – je v menu
    Teraz,
    /// zoznam je, obdobie neplatí
    MimoObdobia,
    /// v Moje zoznamy taký zoznam nie je
    BezZoznamu,
    /// jarné prázdniny bez termínov pre polohu krabičky (kraj v počasí nie je, alebo termíny nie sú)
    BezTerminov,
}

/// Prvý zoznam z `zoznamy`, ktorý zodpovedá pravidlu `p`.
pub fn zoznam_pravidla<'a>(p: &PravidloZoznamu, zoznamy: &'a [ZoznamNaVyber]) -> Option<&'a ZoznamNaVyber> {
    zoznamy.iter().find(|z| p.zodpoveda(&z.meno))
}

/// Stav pravidla `p` v deň `den` (`None` = čas ešte nie je známy – obdobie neplatí).
pub fn stav_pravidla(
    p: &PravidloZoznamu,
    zoznamy: &[ZoznamNaVyber],
    den: Option<Den>,
    kraj: Option<&str>,
) -> StavPravidla {
    // kontrola H210 d5: termíny kraja, ktoré skončili pred viac ako 300 dňami, sú zo starého školského roka – nové
    // ešte nie sú (A ich doplní po pokynoch ministerstva)
    if p.obdobie == ObdobieZoznamu::JarnePrazdniny
        && kraj.is_none_or(|k| {
            let t = jarne_prazdniny(k);
            t.is_empty() || den.is_some_and(|d| t.iter().all(|&(_, po)| d.dni() - po.dni() > 300))
        })
    {
        return StavPravidla::BezTerminov;
    }
    if zoznam_pravidla(p, zoznamy).is_none() {
        return StavPravidla::BezZoznamu;
    }
    if den.is_some_and(|d| p.obdobie.plati(d, kraj)) {
        StavPravidla::Teraz
    } else {
        StavPravidla::MimoObdobia
    }
}

/// **Tematické zoznamy v menu** v deň `den`: zapnuté pravidlá (v ich poradí), ktorých obdobie platí a ktorých zoznam
/// je v Moje zoznamy; každý zoznam najviac raz, najviac [`NAJVIAC_V_MENU`]. Vypnutý blok alebo neznámy čas = nič.
pub fn aktivne(
    pravidla: &[PravidloZoznamu],
    zoznamy: &[ZoznamNaVyber],
    den: Option<Den>,
    kraj: Option<&str>,
    volby: &VolbyTematickych,
) -> Vec<AktivnyZoznam> {
    let Some(d) = den.filter(|_| volby.blok) else { return Vec::new() };
    let mut v: Vec<AktivnyZoznam> = Vec::new();
    for (i, p) in pravidla.iter().enumerate() {
        if v.len() >= NAJVIAC_V_MENU {
            break;
        }
        if !volby.zapnuty(p) || !p.obdobie.plati(d, kraj) {
            continue;
        }
        if let Some(z) = zoznam_pravidla(p, zoznamy)
            && !v.iter().any(|a| a.id == z.id)
        {
            v.push(AktivnyZoznam { pravidlo: i, id: z.id.clone(), nadpis: p.nadpis.clone() });
        }
    }
    v
}

// ---------------------------------------------------------------------------------------------------------------
// Jarné prázdniny
// ---------------------------------------------------------------------------------------------------------------

/// **Jarné prázdniny na Slovensku podľa krajov** – MŠVVaM SR, Organizačné pokyny na školský rok 2025/2026, príloha 1
/// (termíny jarných prázdnin 2026/2027; minedu.sk, overené 11. 12. 2026): (kraje, prvý a posledný deň prázdnin).
/// Tematický zoznam platí od soboty pred prvým dňom do nedele po poslednom (voľné víkendy okolo prázdnin).
/// Ďalší školský rok doplní A po vydaní pokynov ministerstva.
///
/// **Česko:** jarné prázdniny sú podľa **okresov** (MŠMT ČR, „Organizace školního roku“) – počasie krabičky má len
/// kraj a obec, okres nie, preto pravidlo je pripravené, ale bez termínov (stav [`StavPravidla::BezTerminov`]).
pub const JARNE_PRAZDNINY_SK: [(&[&str], Den, Den); 3] = [
    (
        &["banskobystricky kraj", "zilinsky kraj", "trenciansky kraj"],
        Den::novy(2027, 2, 15),
        Den::novy(2027, 2, 19),
    ),
    (&["kosicky kraj", "presovsky kraj"], Den::novy(2027, 2, 22), Den::novy(2027, 2, 26)),
    (
        &["bratislavsky kraj", "nitriansky kraj", "trnavsky kraj"],
        Den::novy(2027, 3, 1),
        Den::novy(2027, 3, 5),
    ),
];

/// Obdobia tematického zoznamu jarných prázdnin pre kraj `kraj` (meno kraja z počasia, aj bez slova „kraj“):
/// (sobota pred prázdninami, nedeľa po nich); neznámy kraj = žiadne.
pub fn jarne_prazdniny(kraj: &str) -> Vec<(Den, Den)> {
    let mut k = kluc_mena(kraj);
    if !k.ends_with(" kraj") {
        k += " kraj";
    }
    JARNE_PRAZDNINY_SK
        .iter()
        .filter(|(kraje, _, _)| kraje.contains(&k.as_str()))
        .map(|&(_, od, po)| (od.posun(-2), po.posun(2)))
        .collect()
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn den(r: i32, m: u8, d: u8) -> Option<Den> {
        Some(Den::novy(r, m, d))
    }

    fn zoznamy(mena: &[&str]) -> Vec<ZoznamNaVyber> {
        mena.iter()
            .enumerate()
            .map(|(i, m)| ZoznamNaVyber { id: format!("s3-zoznam:{i}"), meno: m.to_string() })
            .collect()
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
                "Jeseň"
            ]
        );
    }

    /// Termíny vlastníka (10. 12. 19:34–19:44) – prvý a posledný deň a deň pred a po.
    #[test]
    fn terminy_vlastnika() {
        let p = predvolene();
        let o = |nadpis: &str| p.iter().find(|p| p.nadpis == nadpis).unwrap().obdobie;
        let plati = |nadpis: &str, r: i32, m: u8, d: u8| o(nadpis).plati(Den::novy(r, m, d), None);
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
        // jarné prázdniny bez kraja nikdy
        assert!(!plati("Jarné prázdniny", 2027, 2, 16));
    }

    #[test]
    fn v_menu_len_zoznamy_ktore_su_a_ktorych_obdobie_plati() {
        let p = predvolene();
        let z = zoznamy(&["Akčné", "VIANOCE CZ-SK", "ZIMA", "VIANOCE", "VALENTINE", "SPRING", "jeseň"]);
        let v = VolbyTematickych::default();
        // 11. 12. 2026: Vianoce CZ/SK, Vianoce, Zima (v poradí pravidiel, nie zoznamov)
        let a = aktivne(&p, &z, den(2026, 12, 11), None, &v);
        assert_eq!(nadpisy(&a), ["Vianoce CZ/SK", "Vianoce", "Zima"]);
        assert_eq!(a[0].id, "s3-zoznam:1");
        // 9. 1. 2027 len Zima; 14. 2. Valentín a Zima; 1. 4. Jar; 1. 10. Jeseň (meno s diakritikou)
        assert_eq!(nadpisy(&aktivne(&p, &z, den(2027, 1, 9), None, &v)), ["Zima"]);
        assert_eq!(nadpisy(&aktivne(&p, &z, den(2027, 2, 14), None, &v)), ["Valentín", "Zima"]);
        assert_eq!(nadpisy(&aktivne(&p, &z, den(2027, 4, 1), None, &v)), ["Jar"]);
        assert_eq!(nadpisy(&aktivne(&p, &z, den(2027, 10, 1), None, &v)), ["Jeseň"]);
        // leto: zoznam LETO nie je → nič
        assert!(aktivne(&p, &z, den(2027, 7, 1), None, &v).is_empty());
        // neznámy čas → nič
        assert!(aktivne(&p, &z, None, None, &v).is_empty());
        // vypnutý blok → nič; vypnutý jeden zoznam → bez neho
        let vyp = VolbyTematickych { blok: false, ..Default::default() };
        assert!(aktivne(&p, &z, den(2026, 12, 11), None, &vyp).is_empty());
        let mut jeden = VolbyTematickych::default();
        jeden.nastav(&p[1], false);
        assert_eq!(nadpisy(&aktivne(&p, &z, den(2026, 12, 11), None, &jeden)), ["Vianoce CZ/SK", "Zima"]);
        jeden.nastav(&p[1], true);
        assert_eq!(jeden, VolbyTematickych::default());
    }

    #[test]
    fn najviac_pat_v_menu_a_zoznam_len_raz() {
        let t = (0..8).map(|i| format!("ZOZNAM {i} | Nadpis {i} | 1.12.–31.12.\n")).collect::<String>()
            + "ZOZNAM 0 | Ten istý zoznam | 1.12.–31.12.\n";
        let (p, chyby) = z_textu(&t);
        assert!(chyby.is_empty());
        let z =
            zoznamy(&["zoznam 0", "zoznam 1", "zoznam 2", "zoznam 3", "zoznam 4", "zoznam 5", "zoznam 6"]);
        let a = aktivne(&p, &z, den(2026, 12, 11), None, &VolbyTematickych::default());
        assert_eq!(a.len(), NAJVIAC_V_MENU);
        let p2 = z_textu("ZOZNAM 0 | A | 1.12.–31.12.\nzoznam-0 | B | 1.12.–31.12.\n").0;
        assert_eq!(nadpisy(&aktivne(&p2, &z, den(2026, 12, 11), None, &VolbyTematickych::default())), ["A"]);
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
        assert!(p[0].obdobie.plati(Den::novy(2027, 2, 16), None));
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
            (ZdrojPravidiel::SuborBezPravidiel, 11, 1)
        );
        assert_eq!(Pravidla::z_suboru(None).zdroj, ZdrojPravidiel::Zabudovane);
        // Debug bez mien a nadpisov
        let d = format!("{:?} {:?}", pr, zoznamy(&["VIANOCE"]));
        assert!(!d.contains("valentin") && !d.contains("VIANOCE") && !d.contains("Valent"), "{d}");
    }

    /// Kontrola H210 d1: mená vlastníka s „/“ – viac mien toho istého pravidla za sebou.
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
        let p = predvolene();
        let mut v = VolbyTematickych::default();
        assert_eq!(VolbyTematickych::z_textu(&v.text()), v);
        v.blok = false;
        v.nastav(&p[0], false);
        v.nastav(&p[7], false);
        let t = v.text();
        assert_eq!(t, "v1\nblok=0\nvypnute=vianoce cz sk\nvypnute=zima\n");
        assert_eq!(VolbyTematickych::z_textu(&t), v);
        assert_eq!(VolbyTematickych::z_textu("nezmysel\r\n"), VolbyTematickych::default());
        assert!(!v.zapnuty(&p[0]) && v.zapnuty(&p[1]));
        // H210 d4: vypnutie platí aj po zmene poradia mien v súbore
        let z = z_textu("SPRING, JAR | Jar | jar–leto-1\n").0.remove(0);
        let mut v = VolbyTematickych::default();
        v.nastav(&p.iter().find(|x| x.nadpis == "Jar").unwrap().clone(), false);
        assert!(!v.zapnuty(&z), "kľúč „jar“ je medzi menami pravidla");
        v.nastav(&z, true);
        assert!(v.vypnute.is_empty());
    }

    /// Jarné prázdniny SK 2026/2027 (MŠVVaM SR) podľa kraja z počasia; Česko bez termínov.
    #[test]
    fn jarne_prazdniny_podla_kraja() {
        let p = predvolene();
        let jp = p.iter().find(|p| p.obdobie == ObdobieZoznamu::JarnePrazdniny).unwrap();
        let z = zoznamy(&["Jarné prázdniny"]);
        let plati = |kraj: &str, m: u8, d: u8| jp.obdobie.plati(Den::novy(2027, m, d), Some(kraj));
        // Žilinský: 15.–19. 2. → so 13. 2. – ne 21. 2.
        assert!(!plati("Žilinský kraj", 2, 12) && plati("Žilinský kraj", 2, 13) && plati("Žilinský", 2, 21));
        assert!(!plati("Žilinský kraj", 2, 22));
        assert!(
            plati("Košický kraj", 2, 22) && !plati("Košický kraj", 2, 19) && plati("Prešovský kraj", 2, 28)
        );
        assert!(
            plati("Bratislavský kraj", 3, 1)
                && plati("Trnavský kraj", 3, 7)
                && !plati("Nitriansky kraj", 3, 8)
        );
        // Česko (kraj bez termínov) a bez polohy: bez termínov
        assert_eq!(
            stav_pravidla(jp, &z, den(2027, 2, 16), Some("Jihomoravský kraj")),
            StavPravidla::BezTerminov
        );
        assert_eq!(stav_pravidla(jp, &z, den(2027, 2, 16), None), StavPravidla::BezTerminov);
        assert_eq!(stav_pravidla(jp, &z, den(2027, 2, 16), Some("Žilinský kraj")), StavPravidla::Teraz);
        // H210 d5: o rok neskôr (termíny 2026/2027 dávno skončili, nové nie sú) – bez termínov
        assert_eq!(stav_pravidla(jp, &z, den(2028, 2, 16), Some("Žilinský kraj")), StavPravidla::BezTerminov);
        assert_eq!(stav_pravidla(jp, &z, den(2027, 4, 16), Some("Žilinský kraj")), StavPravidla::MimoObdobia);
        assert_eq!(stav_pravidla(jp, &[], den(2027, 2, 16), Some("Žilinský kraj")), StavPravidla::BezZoznamu);
        // v menu (Zima je tiež, ale zoznam ZIMA nie je)
        let a = aktivne(&p, &z, den(2027, 2, 16), Some("Žilinský kraj"), &VolbyTematickych::default());
        assert_eq!(nadpisy(&a), ["Jarné prázdniny"]);
    }
}

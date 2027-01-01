//! **H360 (A, 22. 12. 2026) – šifrované hlásenia chýb a podrobné meranie z krabičky u používateľa k vlastníkovi.**
//!
//! Len správca (PID 1) v `rezim=pouzivatel` **a** so súhlasom **urobeným na krabičke** (H364): otázka pri úplne
//! prvom štarte ([`OtazkaSuhlasu`] – ukáže sa len, keď Zapisovač zaškrtol „Pri prvom štarte sa opýtať na hlásenia
//! chýb“, `hlasenia_von=ano` v SKLENIK.TXT) alebo Nastavenia → Hlásenia chýb (`hlasenia_von=` v slote
//! `DOMOV/nastavenia`). `hlasenia_von=ano` zo Zapisovača sám **nič nezapne**. Bez súhlasu sa **nič neodosiela**
//! a fronta sa zahodí; podrobné meranie ostáva len v čiernej skrinke na kľúči.
//!
//! - **Súhrn** ([`texty_suhrnu`]) pokrýva **celé obdobie od predošlého súhrnu** (H398): počítadlá čiernej skrinky
//!   všetkých dní od neho (aspoň posledných 7, najviac 31), zhrnutie podrobného merania a všetky dôležité riadky od
//!   neho (prečistené filtrom súkromia H357). Denný súhrn najviac 3 správy, týždenný a mesačný najviac 8 – každá
//!   ≤ 4 096 B (limit relé). Čo sa nezmestí: prednosť majú chyby, pády, teplo, reštarty a vypnutia, zvyšok sa
//!   zhrnie počtom („vynechaných N riadkov, sú na karte“). Rozvrh podľa vlastníka (23. 12.,
//!   [`sklenik_korene::hlasenia::Pravidla::interval_suhrnu`]): dni 0–13 od prvého štartu denne, potom raz za 7 dní
//!   do 42. dňa, potom raz za 30 dní; po kritickej udalosti 7 dní denne a potom späť podľa veku krabičky. Prvý súhrn
//!   najskôr [`PRVY_SUHRN_PO_S`] po štarte, náhodný posun ±2 h; počas filmu počká (najviac
//!   [`SUHRN_CAKA_NA_FILM_S`]).
//! - **Kritické udalosti hneď** ([`kriticka_z_riadku`], [`kriticka_z_udalosti`]): pád KLÍČA alebo Domova, zamrznutie
//!   (strážny časovač), poistka a brzda Stop, riadené vypnutie horúčavou, návrat a odmietnutá aktualizácia, prepnutie
//!   sieťového popisu X96 (H359), chyby úložiska, opakované zlyhanie prehrávania. Limity: najmenej 10 min medzi
//!   správami (udalosti sa medzitým zbierajú do jednej), najviac 12 za deň – nad limit len počet do súhrnu.
//! - **Bez siete** správy čakajú vo fronte v pamäti ([`FRONTA_NAJVIAC`]); opakovanie najskôr po [`OPAKOVANIE_S`].
//!   Nový súhrn nahradí neodoslaný starší a pokryje aj jeho obdobie (kým krabička beží); každý súhrn nesie aspoň
//!   počítadlá posledných 7 dní.
//! - **Odoslanie** len cez overený TLS (autority Mozilla) – `POST <relé>/<téma>`, vlákno s nízkou prioritou; najviac
//!   4 správy za minútu (8-dielny súhrn ide 2 minúty). Súhrn nezdieľa denný limit kritických správ (12) – súhrn je
//!   najskôr ~22 h po predošlom (≤ 8 správ), spolu najviac ~23 správ za deň (relé ntfy.sh dovolí 250 na IP,
//!   server ukladá najviac 200).
//! - **Podrobné meranie** prvých 14 dní (`meranie_podrobne_dni`): hodinové teploty čipu a DDR (min/max), linka,
//!   každý film (kodek, rozlíšenie, fps, obnova, `vynechanych_promile`, prepnutia zvuku, výsledok, trvanie
//!   zaokrúhlené na 10 min – H364) – riadky `[podrobne]` v čiernej skrinke, do súhrnu zhrnutie dní; filmy v súhrne
//!   **bez dátumu a času začiatku** (H364).
//! - **Nastavenia na diaľku** ([`nastavenia_z_kanala`]): podpísané riadky `nastav …` v stave kanála H350 – len
//!   z overeného podpisu, biely zoznam, medze, len novšie; uložené na 2. oddiele (`ORCHIDEA/HLASENIA/NASTAVENIA.TXT`).
//!
//! - **H499:** každá správa odchádza v tvare OH2 s kľúčom tejto krabičky ([`kluc`]). Vo fronte čaká text; riadok sa
//!   zostaví tesne pred prvým pokusom (číslo správy je vtedy už na karte) a pri opakovaní ide presne ten istý.
//! - **H501:** keď karta určuje vlastné relé, ide správa najprv naň, záložná cesta je `ntfy.sh` ([`cesty`]).
//!
//! **Súkromie:** nikdy tituly, adresy, IP, mená, obec, SSID, server S3 ani IPTV – film len technické čísla
//! (overené tvary), bez dátumu a času začiatku, trvanie po 10 min; riadky denníka cez `cierna_skrinka::cisti`.
//! Autor vie, čia krabička je (pseudonym krabičky) – preto sa hlásenia nikde nenazývajú „anonymné“.

mod cesty;
#[cfg(target_pointer_width = "64")]
mod kluc;
/// 32-bitové dosky nemajú voľbu hlásení na krabičke – nikdy neposielajú a kľúč na nich nevzniká.
#[cfg(not(target_pointer_width = "64"))]
mod kluc {
    #[allow(dead_code)]
    pub enum ChybaSpravy {
        Znova(String),
        Vynechat,
    }

    pub fn pseudonym(_disk: Option<&str>) -> Result<String, String> {
        Err("len 64-bitové dosky".into())
    }

    pub fn zostav(_disk: Option<&str>, _text: &str, _cas_utc: u64) -> Result<String, ChybaSpravy> {
        Err(ChybaSpravy::Znova("len 64-bitové dosky".into()))
    }

    pub fn volanie_rele(_disk: Option<&str>) -> Option<sklenik_korene::hlasenia::rele::KlucVolania> {
        None
    }
}

use crate::cierna_skrinka::{self as cs, Skrinka, Udalost};
use cesty::{Cesty, Dorucenie, Siet, Stav};
use sklenik_korene::hlasenia::rele::{KlucVolania, Rele2};
use sklenik_korene::hlasenia::{self as hl, Druh, Pravidla};
use sklenik_korene::kanal::{self, NastaveniaKanala};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Prvý súhrn najskôr toľko po štarte (sekundy).
pub const PRVY_SUHRN_PO_S: u64 = 30 * 60;
/// Náhodný posun plánovaného súhrnu ± toľko sekúnd.
pub const POSUN_S: i64 = 2 * 3600;
/// Opakovanie po neúspechu najskôr po toľkých sekundách.
pub const OPAKOVANIE_S: u64 = 5 * 60;
/// Najviac správ vo fronte (bez siete).
pub const FRONTA_NAJVIAC: usize = 24;
/// Súhrn počas filmu počká najviac toľko (potom sa pošle – je malý).
pub const SUHRN_CAKA_NA_FILM_S: u64 = 4 * 3600;
/// Opakované zlyhanie prehrávania: toľko `FILM_CHYBA` …
pub const OPAKOVANE_ZLYHANIA: usize = 3;
/// … v tomto okne (sekundy).
pub const OKNO_ZLYHANI_S: u64 = 30 * 60;
/// Najviac čakajúcich kritických udalostí (zvyšok len počet).
const KRITICKYCH_NAJVIAC: usize = 30;
/// **H398:** počítadlá v súhrne – všetky dni od predošlého súhrnu, ale aspoň toľko posledných (strata správy nič
/// nestratí).
const DNI_V_SUHRNE_NAJMENEJ: usize = 7;
/// **H398:** denný súhrn (najviac [`hl::NAJVIAC_CASTI`] správ) pokrýva najviac toľko od predošlého; dlhšie obdobie
/// (krabička bola vypnutá, bez siete) dostane [`hl::NAJVIAC_CASTI_DLHY`] ako týždenný.
const DENNY_SUHRN_NAJVIAC_S: u64 = 36 * 3600;
/// Filmov (jednotlivo) v zhrnutí jedného dňa.
const FILMOV_V_SUHRNE: usize = 20;
/// Priečinok na 2. oddiele (nastavenia na diaľku).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const PRIECINOK: &str = "ORCHIDEA/HLASENIA";
/// Uložené nastavenia na diaľku.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const SUBOR_NASTAVENI: &str = "NASTAVENIA.TXT";
/// **H499:** keď sa kľúč hlásení nedá použiť (poškodený, karta bez 2. oddielu), ďalší pokus najskôr o toľko.
const KLUC_ZNOVA: Duration = Duration::from_secs(3600);
/// **H501:** správu, ktorú relé odmietlo a záložnou cestou nejde, skúsiť znova najskôr o toľko sekúnd.
const ODLOZENA_S: u64 = 3600;
/// Krok vlákna odosielania.
const KROK: Duration = Duration::from_secs(60);
/// Súhlas sa číta z karty najviac raz za toľko.
const SUHLAS_PLATI: Duration = Duration::from_secs(10 * 60);
/// **H364:** trvanie filmu v podrobnom meraní a súhrne – zaokrúhlené na toľko minút.
pub const TRVANIE_PO_MIN: u64 = 10;

// ---------------------------------------------------------------------------------------------------------------
// kritické udalosti
// ---------------------------------------------------------------------------------------------------------------

/// Kritická udalosť z riadku denníka KLÍČA (vlastné riadky H360 nie).
pub fn kriticka_z_riadku(r: &str) -> Option<&'static str> {
    if r.contains("(H360)") {
        return None;
    }
    if r.contains("Domov skončil n=") {
        return Some("pad_domova");
    }
    if r.contains("SIET_POPIS prepnute=") || r.contains("SIET_POPIS vratene=") {
        return Some("siet_popis");
    }
    if r.contains("návrat k predošlej verzii") || r.contains("co=navrat_verzie") {
        return Some("navrat_aktualizacie");
    }
    if r.contains("I/O error")
        || r.contains("set read-only")
        || (r.contains("FAT-fs (") && r.contains("error"))
        || r.contains("EXT4-fs error")
    {
        return Some("chyba_uloziska");
    }
    None
}

/// Kritická udalosť od správcu (čierna skrinka H357).
pub fn kriticka_z_udalosti(u: &Udalost) -> Option<&'static str> {
    match u {
        Udalost::ZasahPoistky => Some("poistka_horucavy"),
        Udalost::StopBrzdy => Some("stop_brzdy"),
        Udalost::VypnutieHorucavou => Some("vypnutie_horucavou"),
        Udalost::PadPredosleho(v) if v.contains("riadený reštart") || v.contains("riadené vypnutie") => {
            None
        }
        Udalost::PadPredosleho(v)
            if v.contains("strážn") || v.contains("zamrz") || v.contains("watchdog") =>
        {
            Some("zamrznutie")
        }
        Udalost::PadPredosleho(_) => Some("pad_klica"),
        Udalost::Aktualizacia("odmietnuta") => Some("aktualizacia_odmietnuta"),
        Udalost::Aktualizacia("zlyhala") => Some("aktualizacia_zlyhala"),
        Udalost::Aktualizacia(_) => None,
    }
}

/// Kritická udalosť čakajúca na odoslanie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kriticka {
    pub druh: &'static str,
    /// prečistený popis (filter súkromia)
    pub popis: String,
    /// čas UTC
    pub cas: String,
}

// ---------------------------------------------------------------------------------------------------------------
// podrobné meranie: filmy a hodiny (čisté – skúšky bez krabičky)
// ---------------------------------------------------------------------------------------------------------------

/// Posledná hodnota `kluc=` v riadku (polia prehrávača sú za menom súboru – posledná je pravá).
fn pole<'a>(r: &'a str, kluc: &str) -> Option<&'a str> {
    r.split_whitespace().rev().find_map(|p| p.strip_prefix(kluc))
}

/// Kodek: len `a-z 0-9`, najviac 10 znakov (malými).
fn kodek(t: &str) -> Option<String> {
    let t = t.to_ascii_lowercase();
    (!t.is_empty() && t.len() <= 10 && t.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(t)
}

/// Rozlíšenie `<š>x<v>` (len číslice).
fn rozmer(t: &str) -> Option<String> {
    let (a, b) = t.split_once('x')?;
    let ok = |c: &str| (1..=5).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_digit());
    (ok(a) && ok(b)).then(|| format!("{a}x{b}"))
}

/// Číslo (fps, obnova, ‰) s najviac 3 desatinami.
fn cislo(t: &str) -> Option<String> {
    let f: f64 = t.trim_end_matches(',').parse().ok()?;
    (f.is_finite() && (0.0..100_000.0).contains(&f))
        .then(|| format!("{f:.3}").trim_end_matches('0').trim_end_matches('.').to_string())
}

/// Rozpracovaný film.
#[derive(Debug, Clone, Default, PartialEq)]
struct Film {
    zaciatok: String,
    zaciatok_mono: u64,
    kodek: String,
    rozlisenie: String,
    fps: String,
    obnova: String,
    promile: String,
    prepnutia_zvuku: u32,
}

/// **Sledovanie filmov z riadkov prehrávača** (`FILM verzia=1`, `FILM_REZIM`, `FILM_ZVUK_VOLBA`, `FILM_PLYNULOST`,
/// `FILM_VYSLEDOK`, `FILM_CHYBA`) – nikdy meno súboru ani titul, len overené technické tvary.
#[derive(Debug, Default)]
pub struct Filmy {
    film: Option<Film>,
    /// časy (monotónne s) posledných `FILM_CHYBA`
    chyby: VecDeque<u64>,
    /// kedy naposledy hlásené opakované zlyhanie (monotónne s)
    hlasene: Option<u64>,
}

impl Filmy {
    /// Riadok denníka v čase `cas` (`RRRR-MM-DD hh:mm`, UTC) a monotónnom `mono` (s). Vráti (hotový riadok
    /// podrobného merania, kritická udalosť). **H364:** začiatok filmu len na hodinu (`RRRR-MM-DD hh` – len na kľúči,
    /// na výber „od posledného súhrnu“; do súhrnu nejde), trvanie zaokrúhlené na [`TRVANIE_PO_MIN`] min.
    pub fn riadok(&mut self, r: &str, cas: &str, mono: u64) -> (Option<String>, Option<&'static str>) {
        if r.contains("FILM verzia=") {
            let rezim = pole(r, "rezim=").unwrap_or("");
            self.film = Some(Film {
                zaciatok: cas.get(..13).unwrap_or(cas).to_string(),
                zaciatok_mono: mono,
                kodek: pole(r, "tok=").and_then(kodek).unwrap_or_else(|| "-".into()),
                rozlisenie: pole(r, "video=").and_then(rozmer).unwrap_or_else(|| "-".into()),
                fps: pole(r, "fps=").and_then(cislo).unwrap_or_else(|| "-".into()),
                obnova: rezim.split_once('@').and_then(|(_, h)| cislo(h)).unwrap_or_else(|| "-".into()),
                promile: "-".into(),
                prepnutia_zvuku: 0,
            });
            return (None, None);
        }
        if r.contains("FILM_REZIM") {
            if let (Some(f), Some(o)) = (self.film.as_mut(), pole(r, "obnova=").and_then(cislo)) {
                f.obnova = o;
            }
            return (None, None);
        }
        if r.contains("FILM_ZVUK_VOLBA") {
            if let Some(f) = self.film.as_mut()
                && pole(r, "udalost=").is_some_and(|u| u.starts_with("prepn"))
            {
                f.prepnutia_zvuku += 1;
            }
            return (None, None);
        }
        if r.contains("FILM_PLYNULOST ") {
            if let (Some(f), Some(p)) = (self.film.as_mut(), pole(r, "vynechanych_promile=").and_then(cislo))
            {
                f.promile = p;
            }
            return (None, None);
        }
        if r.contains("FILM_VYSLEDOK") {
            let stav = if pole(r, "stav=") == Some("ok") { "ok" } else { "chyba" };
            return (self.koniec(stav, mono), None);
        }
        if r.contains("FILM_CHYBA") {
            let riadok = self.koniec("chyba", mono);
            self.chyby.push_back(mono);
            while self.chyby.front().is_some_and(|&t| mono.saturating_sub(t) > OKNO_ZLYHANI_S) {
                self.chyby.pop_front();
            }
            let opakovane = self.chyby.len() >= OPAKOVANE_ZLYHANIA
                && self.hlasene.is_none_or(|h| mono.saturating_sub(h) > OKNO_ZLYHANI_S);
            if opakovane {
                self.hlasene = Some(mono);
            }
            return (riadok, opakovane.then_some("opakovane_zlyhanie_prehravania"));
        }
        (None, None)
    }

    fn koniec(&mut self, vysledok: &str, mono: u64) -> Option<String> {
        let f = self.film.take()?;
        Some(format!(
            "film {} kodek={} rozlisenie={} fps={} obnova={} vynechanych_promile={} prepnutia_zvuku={} trvanie_min={} \
             vysledok={vysledok}",
            f.zaciatok,
            f.kodek,
            f.rozlisenie,
            f.fps,
            f.obnova,
            f.promile,
            f.prepnutia_zvuku,
            trvanie_po_10_min(mono.saturating_sub(f.zaciatok_mono))
        ))
    }
}

/// **H364:** trvanie v sekundách → minúty zaokrúhlené na [`TRVANIE_PO_MIN`] (najbližší násobok; 4:59 → 0, 5:00 → 10).
pub fn trvanie_po_10_min(s: u64) -> u64 {
    let krok = TRVANIE_PO_MIN * 60;
    (s + krok / 2) / krok * TRVANIE_PO_MIN
}

/// **H364:** riadok filmu do súhrnu – len technické polia (overené tvary z [`Filmy`]), **bez dátumu a času
/// začiatku**, trvanie po 10 min (aj zo starého riadku `trvanie_s=` spred H364).
fn film_do_suhrnu(r: &str) -> String {
    let p = |k: &str| pole(r, k).unwrap_or("-");
    let trvanie = match pole(r, "trvanie_min=").and_then(|t| t.parse::<u64>().ok()) {
        Some(m) => trvanie_po_10_min(m * 60),
        None => pole(r, "trvanie_s=").and_then(|t| t.parse::<u64>().ok()).map_or(0, trvanie_po_10_min),
    };
    format!(
        "film kodek={} rozlisenie={} fps={} obnova={} vynechanych_promile={} prepnutia_zvuku={} trvanie_min={trvanie} \
         vysledok={}",
        p("kodek="),
        p("rozlisenie="),
        p("fps="),
        p("obnova="),
        p("vynechanych_promile="),
        p("prepnutia_zvuku="),
        if pole(r, "vysledok=") == Some("ok") { "ok" } else { "chyba" }
    )
}

/// **Hodinové teploty** čipu a DDR (min/max) – riadok `hod RRRR-MM-DD hh cip=a-b ddr=c-d linka=<Mb/s>` po skončení
/// hodiny.
#[derive(Debug, Default)]
pub struct Hodiny {
    kluc: String,
    cip: Option<(f64, f64)>,
    ddr: Option<(f64, f64)>,
}

impl Hodiny {
    /// Teploty v hodine `kluc` (`RRRR-MM-DD hh`); pri novej hodine vráti riadok predošlej (`linka` sa zistí až vtedy).
    pub fn teploty(
        &mut self,
        kluc: &str,
        cip: Option<f64>,
        ddr: Option<f64>,
        linka: impl FnOnce() -> String,
    ) -> Option<String> {
        let mut hotovy = None;
        if self.kluc != kluc {
            if !self.kluc.is_empty() && (self.cip.is_some() || self.ddr.is_some()) {
                let m = |x: Option<(f64, f64)>| x.map_or("-".into(), |(a, b)| format!("{a:.1}-{b:.1}"));
                hotovy = Some(format!(
                    "hod {} cip={} ddr={} linka={}",
                    self.kluc,
                    m(self.cip),
                    m(self.ddr),
                    linka()
                ));
            }
            *self = Hodiny { kluc: kluc.to_string(), ..Hodiny::default() };
        }
        let pridaj = |x: &mut Option<(f64, f64)>, t: Option<f64>| {
            if let Some(t) = t.filter(|t| t.is_finite()) {
                *x = Some(x.map_or((t, t), |(a, b)| (a.min(t), b.max(t))));
            }
        };
        pridaj(&mut self.cip, cip);
        pridaj(&mut self.ddr, ddr);
        hotovy
    }
}

// ---------------------------------------------------------------------------------------------------------------
// plánovač (čistý)
// ---------------------------------------------------------------------------------------------------------------

/// Správa čakajúca na odoslanie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cakajuca {
    pub druh: Druh,
    pub text: String,
    /// zostavený riadok OH2 – od prvého pokusu; opakuje sa presne ten istý
    pub riadok: Option<String>,
    /// vlákno ju už vzalo na odoslanie – nič sa pred ňu nezaradí ani ju nevytlačí (čísla správ idú po poradí)
    zacata: bool,
    /// **H501:** relé ju odmietlo – pôjde už len záložnou cestou
    rele_nie: bool,
    /// **H501:** odložená – skúsi sa najskôr v tomto čase (monotónne sekundy), ostatné zatiaľ pokračujú
    znova_od: u64,
}

impl Cakajuca {
    fn nova(druh: Druh, text: String) -> Cakajuca {
        Cakajuca { druh, text, riadok: None, zacata: false, rele_nie: false, znova_od: 0 }
    }
}

/// Vstup plánovača v jednom kroku.
#[derive(Debug, Clone, Copy)]
pub struct Vstup<'a> {
    /// monotónne sekundy od štartu
    pub mono: u64,
    /// čas zo siete (sekundy od 1970)
    pub unix: u64,
    pub film: bool,
    pub posledny_suhrn: u64,
    pub prvy_start: &'a str,
    pub posledna_kriticka: &'a str,
}

/// Dni medzi dátumami `RRRR-MM-DD` (b − a); zlý dátum = `None`.
pub fn dni_medzi(a: &str, b: &str) -> Option<i64> {
    let d = |t: &str| -> Option<i64> {
        let mut c = t.split('-');
        let (r, m, d) = (c.next()?.parse().ok()?, c.next()?.parse().ok()?, c.next()?.parse().ok()?);
        Some(sklenik_korene::cas::dni_z_datumu(r, m, d))
    };
    Some(d(b)? - d(a)?)
}

/// **Plánovač hlásení:** kedy súhrn, limity kritických, fronta a opakovanie (bez siete a bez hodín – skúšky).
#[derive(Debug)]
pub struct Planovac {
    pub pravidla: Pravidla,
    kriticke: Vec<Kriticka>,
    /// (dátum, odoslaných kritických správ v ten deň)
    kriticke_den: (String, u32),
    /// kritické udalosti nad denný limit (len počet do súhrnu)
    pub nad_limit: u32,
    posledna_kriticka_mono: Option<u64>,
    fronta: VecDeque<Cakajuca>,
    posledny_pokus_mono: Option<u64>,
    posun_s: i64,
    suhrn_caka_od: Option<u64>,
    /// **H398:** začiatok obdobia súhrnu (s od 1970), ktorý ešte nie je celý odoslaný – nový súhrn ho nahradí vo
    /// fronte a pokryje aj jeho obdobie
    suhrn_od: Option<u64>,
}

impl Planovac {
    pub fn novy(pravidla: Pravidla, posun_s: i64) -> Planovac {
        Planovac {
            pravidla,
            kriticke: Vec::new(),
            kriticke_den: (String::new(), 0),
            nad_limit: 0,
            posledna_kriticka_mono: None,
            fronta: VecDeque::new(),
            posledny_pokus_mono: None,
            posun_s: posun_s.clamp(-POSUN_S, POSUN_S),
            suhrn_caka_od: None,
            suhrn_od: None,
        }
    }

    /// **H398:** začiatok obdobia nového súhrnu – posledný zostavený súhrn ([`Skrinka::posledny_suhrn`]), alebo
    /// začiatok obdobia súhrnu, ktorý ešte nie je celý odoslaný (bez siete; nový ho nahradí – nič sa nestratí).
    pub fn od_suhrnu(&self, posledny_suhrn: u64) -> u64 {
        self.suhrn_od.map_or(posledny_suhrn, |o| o.min(posledny_suhrn))
    }

    /// **H398:** zaradí súhrn s obdobím od `od` ([`Planovac::zarad`]); kým nie je celý odoslaný, ďalší súhrn začne
    /// od `od`.
    pub fn zarad_suhrn(&mut self, texty: Vec<String>, od: u64) {
        self.zarad(Druh::Suhrn, texty);
        self.suhrn_od = Some(od);
    }

    /// Kritická udalosť do čakania (najviac [`KRITICKYCH_NAJVIAC`], ďalšie len počet).
    pub fn pridaj_kriticku(&mut self, k: Kriticka) {
        if self.kriticke.len() < KRITICKYCH_NAJVIAC {
            self.kriticke.push(k);
        } else {
            self.nad_limit += 1;
        }
    }

    /// Odoslané kritické správy dňa `datum`.
    pub fn kriticke_dnes(&self, datum: &str) -> u32 {
        if self.kriticke_den.0 == datum { self.kriticke_den.1 } else { 0 }
    }

    /// Kritické udalosti na jednu správu, keď to limity dovolia: najmenej `kriticke_odstup_min` od predošlej, najviac
    /// `kriticke_najviac_den` za deň (UTC). Nad limit sa udalosti len spočítajú ([`Planovac::nad_limit`]).
    pub fn kriticke_na_odoslanie(&mut self, mono: u64, datum: &str) -> Option<Vec<Kriticka>> {
        if self.kriticke.is_empty() {
            return None;
        }
        if self.kriticke_den.0 != datum {
            self.kriticke_den = (datum.to_string(), 0);
        }
        if self.kriticke_den.1 >= self.pravidla.kriticke_najviac_den {
            self.nad_limit += self.kriticke.len() as u32;
            self.kriticke.clear();
            return None;
        }
        let odstup = u64::from(self.pravidla.kriticke_odstup_min) * 60;
        if self.posledna_kriticka_mono.is_some_and(|p| mono.saturating_sub(p) < odstup) {
            return None;
        }
        self.kriticke_den.1 += 1;
        self.posledna_kriticka_mono = Some(mono);
        Some(std::mem::take(&mut self.kriticke))
    }

    /// Interval súhrnu (dni) podľa pravidiel, prvého štartu a poslednej kritickej udalosti.
    pub fn interval(&self, v: &Vstup<'_>) -> u32 {
        let dnes = cs::datum_a_cas(v.unix).0;
        let od_prveho = dni_medzi(v.prvy_start, &dnes).unwrap_or(0).max(0) as u32;
        let od_kritickej = dni_medzi(v.posledna_kriticka, &dnes).map(|d| d.max(0) as u32);
        self.pravidla.interval_suhrnu(od_prveho, od_kritickej)
    }

    /// Nastal čas súhrnu (bez ohľadu na film)? Prvý najskôr [`PRVY_SUHRN_PO_S`] po štarte, ďalší o interval ± posun.
    pub fn splatny_cas(&self, v: &Vstup<'_>) -> bool {
        if v.mono < PRVY_SUHRN_PO_S {
            return false;
        }
        v.posledny_suhrn == 0
            || v.unix as i64 >= v.posledny_suhrn as i64 + i64::from(self.interval(v)) * 86_400 + self.posun_s
    }

    /// Je súhrn na rade? Prvý najskôr [`PRVY_SUHRN_PO_S`] po štarte; ďalší o interval ± posun od posledného; počas
    /// filmu počká najviac [`SUHRN_CAKA_NA_FILM_S`]. Pri `true` si plánovač vezme `novy_posun` na ďalší súhrn.
    pub fn suhrn_splatny(&mut self, v: &Vstup<'_>, novy_posun: i64) -> bool {
        if !self.splatny_cas(v) {
            return false;
        }
        if v.film {
            let od = *self.suhrn_caka_od.get_or_insert(v.mono);
            if v.mono.saturating_sub(od) < SUHRN_CAKA_NA_FILM_S {
                return false;
            }
        }
        self.suhrn_caka_od = None;
        self.posun_s = novy_posun.clamp(-POSUN_S, POSUN_S);
        true
    }

    /// Zaradí texty správ: nový súhrn nahradí neodoslané časti staršieho (nesie tie isté počítadlá novšie); kritické
    /// idú pred súhrn. Fronta najviac [`FRONTA_NAJVIAC`] – odpadnú najstaršie súhrny, potom najstaršie kritické.
    /// Správa, ktorá sa už odosiela, ostáva prvá.
    pub fn zarad(&mut self, druh: Druh, texty: Vec<String>) {
        if druh == Druh::Suhrn {
            self.fronta.retain(|c| c.druh != Druh::Suhrn);
            self.fronta.extend(texty.into_iter().map(|t| Cakajuca::nova(druh, t)));
        } else {
            let i = self
                .fronta
                .iter()
                .position(|c| c.druh == Druh::Suhrn && !c.zacata)
                .unwrap_or(self.fronta.len());
            for (j, t) in texty.into_iter().enumerate() {
                self.fronta.insert(i + j, Cakajuca::nova(druh, t));
            }
        }
        while self.fronta.len() > FRONTA_NAJVIAC {
            // H501: odložené (relé ich odmietlo a záložná cesta nejde) odpadnú prvé
            let i = self
                .fronta
                .iter()
                .position(|c| c.znova_od > 0 && !c.zacata)
                .or_else(|| self.fronta.iter().position(|c| c.druh == Druh::Suhrn && !c.zacata))
                .or_else(|| self.fronta.iter().position(|c| !c.zacata));
            match i {
                Some(i) => self.fronta.remove(i),
                None => break,
            };
        }
    }

    /// Ďalšia správa na odoslanie – po neúspechu najskôr o [`OPAKOVANIE_S`].
    pub fn na_odoslanie(&self, mono: u64) -> Option<&Cakajuca> {
        if self.posledny_pokus_mono.is_some_and(|p| mono.saturating_sub(p) < OPAKOVANIE_S) {
            return None;
        }
        self.fronta.iter().find(|c| c.znova_od <= mono)
    }

    /// Ako [`Planovac::na_odoslanie`], ale správu označí za začatú – od tej chvíle ostáva prvá vo fronte.
    pub fn vezmi(&mut self, mono: u64) -> Option<Cakajuca> {
        self.na_odoslanie(mono)?;
        let i = self.fronta.iter().position(|c| c.znova_od <= mono)?;
        let c = self.fronta.remove(i)?;
        self.fronta.push_front(c);
        let c = self.fronta.front_mut()?;
        c.zacata = true;
        Some(c.clone())
    }

    /// Prvá (začatá) správa má zostavený riadok – pri opakovaní sa pošle presne tento.
    pub fn zostavena(&mut self, riadok: &str) {
        if let Some(c) = self.fronta.front_mut().filter(|c| c.zacata) {
            c.riadok = Some(riadok.to_string());
        }
    }

    /// **H501:** výsledok začatej správy; `rele_volne` – relé práve prijíma. Vráti, či v tomto kole pokračovať ďalšou.
    ///
    /// Správa, ktorú relé odmietlo a záložnou cestou nejde, sa odloží na hodinu na koniec – ostatné, ktoré relé
    /// prijme, nezdrží. Inak sa čaká ako doteraz (celá fronta najskôr o [`OPAKOVANIE_S`]).
    pub fn spracuj(&mut self, d: &Dorucenie, rele_volne: bool, mono: u64) -> bool {
        match d {
            Dorucenie::Hotovo => {
                self.odoslane();
                true
            }
            Dorucenie::Nie { rele_nie, .. } => {
                let odlozit = *rele_nie && rele_volne;
                if let Some(mut c) = self.fronta.pop_front() {
                    c.rele_nie = *rele_nie;
                    if odlozit {
                        c.zacata = false;
                        c.znova_od = mono + ODLOZENA_S;
                        self.fronta.push_back(c);
                    } else {
                        self.fronta.push_front(c);
                    }
                }
                if !odlozit {
                    self.zlyhalo(mono);
                }
                odlozit
            }
        }
    }

    /// Správa odoslaná. Po poslednej časti súhrnu je jeho obdobie u vlastníka (ďalší súhrn začne od posledného).
    pub fn odoslane(&mut self) {
        let bol_suhrn = self.fronta.pop_front().is_some_and(|c| c.druh == Druh::Suhrn);
        if bol_suhrn && !self.fronta.iter().any(|c| c.druh == Druh::Suhrn) {
            self.suhrn_od = None;
        }
        self.posledny_pokus_mono = None;
    }

    /// Odoslanie zlyhalo (bez siete, relé, TLS) – správa ostáva, ďalší pokus najskôr o 5 min.
    pub fn zlyhalo(&mut self, mono: u64) {
        self.posledny_pokus_mono = Some(mono);
    }

    /// Súhlas vypnutý – nič nečaká.
    pub fn zahod(&mut self) {
        self.fronta.clear();
        self.kriticke.clear();
        self.suhrn_od = None;
    }

    /// Počet správ vo fronte.
    pub fn vo_fronte(&self) -> usize {
        self.fronta.len()
    }

    /// Čaká niečo (kritické alebo fronta)?
    pub fn caka(&self) -> bool {
        !self.kriticke.is_empty() || !self.fronta.is_empty()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// texty hlásení (čisté)
// ---------------------------------------------------------------------------------------------------------------

/// Spoločné riadky o krabičke (verzia, model, sieť – nič o človeku).
fn riadky_krabicky(s: &Skrinka) -> Vec<String> {
    vec![
        format!("verzia={}", s.verzia),
        format!("model={}", s.model.replace(' ', "_")),
        format!("phy={} linka_mbs={} kriticky_bod={}", s.phy, s.linka_mbs, s.kriticky_bod),
    ]
}

/// Text kritickej správy (jedna časť): hlavička, krabička, udalosti, dnešné počítadlá.
pub fn text_kritickej(
    s: &Skrinka,
    id: &str,
    cas: &str,
    udalosti: &[Kriticka],
    nad_limit: u32,
) -> Vec<String> {
    let h = hl::hlavicka(Druh::Kriticke, id, &s.pseudonym, cas);
    let mut r = riadky_krabicky(s);
    for u in udalosti.iter().take(20) {
        r.push(format!("udalost={} cas={} popis={}", u.druh, u.cas.replace(' ', "_"), u.popis));
    }
    if udalosti.len() > 20 {
        r.push(format!("udalosti_navyse={}", udalosti.len() - 20));
    }
    r.push(format!("kriticke_nad_limit={nad_limit}"));
    if let Some(d) = s.dni.back() {
        r.push(d.riadok());
    }
    hl::rozdel(&h, &r, hl::NAJVIAC_TEXT_B, 1)
}

/// Zhrnutie podrobného merania z riadkov `[podrobne]` od času `od` (`RRRR-MM-DD hh:mm:ss`, UTC): hodinové teploty
/// a linka po dňoch; **H364:** filmy bez dátumu a času – jeden súčet za celé obdobie a jednotlivo (najviac
/// [`FILMOV_V_SUHRNE`] za deň) len technické polia s trvaním po 10 min ([`film_do_suhrnu`]).
pub fn zhrnutie_podrobneho(podrobne: &VecDeque<String>, od: &str) -> Vec<String> {
    #[derive(Default)]
    struct Den {
        teploty: Vec<String>,
        linka: BTreeMap<String, u32>,
        filmy: Vec<String>,
    }
    #[derive(Default)]
    struct Filmy {
        ok: u32,
        chyba: u32,
        promile_max: f64,
        prepnutia: u32,
    }
    let mut f = Filmy::default();
    let od_hodiny = od.get(..13).unwrap_or("");
    let mut dni: BTreeMap<String, Den> = BTreeMap::new();
    for r in podrobne {
        let mut c = r.split_whitespace();
        let (Some(druh), Some(datum), Some(cas)) = (c.next(), c.next(), c.next()) else { continue };
        let kedy = format!("{datum} {cas}");
        if kedy.get(..13).unwrap_or("") < od_hodiny {
            continue;
        }
        let d = dni.entry(datum.to_string()).or_default();
        match druh {
            "hod" => {
                let kratke = |k: &str| {
                    pole(r, k).map_or("-".to_string(), |v| {
                        v.split('-')
                            .map(|x| x.parse::<f64>().map_or("?".into(), |f| format!("{f:.0}")))
                            .collect::<Vec<_>>()
                            .join("-")
                    })
                };
                d.teploty.push(format!("{cas}={}/{}", kratke("cip="), kratke("ddr=")));
                *d.linka.entry(pole(r, "linka=").unwrap_or("-").to_string()).or_default() += 1;
            }
            "film" => {
                if pole(r, "vysledok=") == Some("ok") {
                    f.ok += 1;
                } else {
                    f.chyba += 1;
                }
                if let Some(p) = pole(r, "vynechanych_promile=").and_then(|p| p.parse::<f64>().ok()) {
                    f.promile_max = f.promile_max.max(p);
                }
                f.prepnutia += pole(r, "prepnutia_zvuku=").and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
                if d.filmy.len() < FILMOV_V_SUHRNE {
                    d.filmy.push(film_do_suhrnu(r));
                }
            }
            _ => {}
        }
    }
    let mut v = Vec::new();
    if f.ok + f.chyba > 0 {
        v.push(format!(
            "filmy n={} ok={} chyba={} vynechanych_promile_max={:.1} prepnutia_zvuku={}",
            f.ok + f.chyba,
            f.ok,
            f.chyba,
            f.promile_max,
            f.prepnutia
        ));
    }
    for (datum, d) in &dni {
        if !d.linka.is_empty() {
            let l: Vec<String> = d.linka.iter().map(|(k, n)| format!("{k}:{n}")).collect();
            v.push(format!("linka_hod {datum} {}", l.join(" ")));
        }
        if !d.teploty.is_empty() {
            v.push(format!("teploty_hod {datum} {}", d.teploty.join(" ")));
        }
    }
    for d in dni.values() {
        v.extend(d.filmy.iter().cloned());
    }
    v
}

/// Údaje plánovača do súhrnu.
#[derive(Debug, Clone, Copy, Default)]
pub struct StavSuhrnu {
    pub interval_dni: u32,
    pub den_od_prveho: i64,
    pub podrobne: bool,
    pub kriticke_dnes: u32,
    pub nad_limit: u32,
    pub nastavenia_cas: u64,
    /// **H398:** začiatok obdobia súhrnu (s od 1970; 0 = od začiatku čiernej skrinky) – [`Planovac::od_suhrnu`]
    pub od: u64,
    /// **H398:** najviac správ ([`casti_suhrnu`]); 0 = [`hl::NAJVIAC_CASTI`]
    pub casti: usize,
}

/// **H398:** najviac správ jedného súhrnu. Denný súhrn (interval 1 deň a obdobie od predošlého najviac
/// [`DENNY_SUHRN_NAJVIAC_S`]) [`hl::NAJVIAC_CASTI`] (3); týždenný, mesačný a každý súhrn za dlhší čas (krabička bola
/// vypnutá alebo bez siete, prvý súhrn po neskoršom súhlase) [`hl::NAJVIAC_CASTI_DLHY`] (8).
pub fn casti_suhrnu(interval_dni: u32, od: u64, teraz: u64, s: &Skrinka) -> usize {
    let dlhe_obdobie = if od > 0 {
        teraz.saturating_sub(od) > DENNY_SUHRN_NAJVIAC_S
    } else {
        // prvý súhrn – obdobie od najstaršieho dňa v čiernej skrinke
        let dnes = cs::datum_a_cas(teraz).0;
        s.dni.front().and_then(|d| dni_medzi(&d.datum, &dnes)).is_some_and(|d| d >= 2)
    };
    if interval_dni <= 1 && !dlhe_obdobie { hl::NAJVIAC_CASTI } else { hl::NAJVIAC_CASTI_DLHY }
}

/// **H398:** druhy dôležitých riadkov v súhrne – (značka malými písmenami, druh, prednosť); platí prvá zhoda.
/// Prednosť (vlastník 23. 12.) majú chyby, pády, teplo, reštarty a vypnutia.
const DRUHY_RIADKOV: [(&str, &str, bool); 25] = [
    ("pad_predosleho", "pad", true),
    ("domov skončil", "pad_domova", true),
    ("panic", "pad", true),
    ("oops", "pad", true),
    ("teplo_", "teplo", true),
    ("horúč", "teplo", true),
    ("vypnut", "vypnutie", true),
    ("reštart", "restart", true),
    ("návrat", "navrat", true),
    ("chyba", "chyba", true),
    ("zlyhal", "chyba", true),
    ("nevykonan", "chyba", true),
    ("odmietnut", "chyba", true),
    ("nepodaril", "chyba", true),
    ("neodpovedá", "chyba", true),
    ("error", "chyba", true),
    ("start_faza", "start_faza", false),
    ("start_prvy", "start_prvy", false),
    ("start_obraz", "start_obraz", false),
    ("pohotovost", "pohotovost", false),
    ("strazca_siete", "strazca_siete", false),
    ("siet_popis", "siet_popis", false),
    ("siet_", "siet", false),
    ("film_zdroj", "film_zdroj", false),
    ("aktualizáci", "aktualizacia", false),
];

/// **H398:** druh riadku do súhrnu a či má prednosť ([`DRUHY_RIADKOV`]; neznámy `ine`, bez prednosti).
fn druh_riadku(r: &str) -> (&'static str, bool) {
    let m = r.to_lowercase();
    DRUHY_RIADKOV.iter().find(|(z, _, _)| m.contains(z)).map_or(("ine", false), |&(_, d, p)| (d, p))
}

/// **H398:** riadok čiernej skrinky do súhrnu ešte raz cez filter súkromia [`cs::cisti`] (obrana do hĺbky – riadky
/// načítané z karty sa pri načítaní nečistia; súhrn ich teraz nesie až 1000): časová pečiatka `RRRR-MM-DD hh:mm:ss`
/// ostane, text za ňou sa prečistí. Na riadku, ktorý filtrom už prešiel, sa nič nezmení.
fn cisti_riadok(r: &str) -> String {
    let b = r.as_bytes();
    let peciatka = b.len() > 20
        && b[..20].iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 | 19 => *c == b' ',
            13 | 16 => *c == b':',
            _ => c.is_ascii_digit(),
        });
    if peciatka { format!("{} {}", &r[..19], cs::cisti(&r[20..])) } else { cs::cisti(r) }
}

/// Poradie výberu z chronologického zoznamu, keď sa nezmestí celý: striedavo od začiatku a od konca (prvý výskyt
/// poruchy aj posledný stav), v texte ostane chronologické poradie.
fn z_oboch_koncov(v: &[usize]) -> Vec<usize> {
    let (mut a, mut b) = (0usize, v.len());
    let mut o = Vec::with_capacity(v.len());
    while a < b {
        o.push(v[a]);
        a += 1;
        if a < b {
            b -= 1;
            o.push(v[b]);
        }
    }
    o
}

/// Kus súhrnu, ktorý sa nemusí zmestiť (poradie prednosti).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kus {
    /// súčet podrobného merania (filmy spolu, linka a teploty po hodinách – teplo)
    Sucet(usize),
    /// riadok denníka (index v zozname riadkov od posledného súhrnu)
    Riadok(usize),
    /// jednotlivý film podrobného merania
    Film(usize),
}

/// **Texty súhrnu** (H398) – najviac `st.casti` správ po ≤ [`hl::NAJVIAC_TEXT_B`] pre **celé obdobie od
/// `st.od`**: hlavička, krabička, plán, počítadlá všetkých dní od posledného súhrnu (aspoň posledných
/// [`DNI_V_SUHRNE_NAJMENEJ`]), zhrnutie podrobného merania a všetky dôležité riadky od neho (už prečistené filtrom
/// súkromia pri ukladaní). Keď sa všetko nezmestí, vyberie sa podľa prednosti: súčty podrobného merania (teplo),
/// riadky s chybami, pádmi, teplom, reštartmi a vypnutiami, jednotlivé filmy, ostatné riadky (v skupine striedavo
/// od začiatku a od konca obdobia); vynechané sa zhrnú počtom (`vynechane=… – vynechaných N riadkov, sú na
/// karte`).
pub fn texty_suhrnu(s: &Skrinka, id: &str, cas: &str, st: StavSuhrnu) -> Vec<String> {
    let h = hl::hlavicka(Druh::Suhrn, id, &s.pseudonym, cas);
    let casti = if st.casti == 0 { hl::NAJVIAC_CASTI } else { st.casti.min(hl::NAJVIAC_CASTI_DLHY) };
    let od = if st.od > 0 { cs::datum_a_cas(st.od).1 } else { String::new() };
    let pole_casu = |t: &str| if t.is_empty() { "-".to_string() } else { t.replace(' ', "_") };
    // povinné: krabička, plán, počítadlá dní
    let mut zaklad = riadky_krabicky(s);
    zaklad.push(format!(
        "prvy_start={} den={} interval_dni={} casti_najviac={casti} podrobne={} posledny_suhrn={} obdobie_od={} \
         posledna_kriticka={}",
        if s.prvy_start.is_empty() { "-" } else { &s.prvy_start },
        st.den_od_prveho,
        st.interval_dni,
        if st.podrobne { "ano" } else { "nie" },
        pole_casu(&if s.posledny_suhrn > 0 { cs::datum_a_cas(s.posledny_suhrn).1 } else { String::new() }),
        pole_casu(&od),
        if s.posledna_kriticka.is_empty() { "-" } else { &s.posledna_kriticka },
    ));
    zaklad.push(format!(
        "kriticke_dnes={} kriticke_nad_limit={} nastavenia_cas={}",
        st.kriticke_dnes, st.nad_limit, st.nastavenia_cas
    ));
    let od_dna = od.get(..10).unwrap_or("");
    let n_dni = s.dni.len();
    let dni: Vec<String> = s
        .dni
        .iter()
        .enumerate()
        .filter(|(i, d)| od.is_empty() || d.datum.as_str() >= od_dna || i + DNI_V_SUHRNE_NAJMENEJ >= n_dni)
        .map(|(_, d)| d.riadok())
        .collect();
    zaklad.push(format!("[dni] {}", dni.len()));
    zaklad.extend(dni);
    // podrobné meranie: súčty (filmy spolu, linka, teploty po hodinách) a jednotlivé filmy
    let (filmy, sucty): (Vec<String>, Vec<String>) = if s.podrobne.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        zhrnutie_podrobneho(&s.podrobne, &od).into_iter().partition(|r| r.starts_with("film "))
    };
    // dôležité riadky od posledného súhrnu (chronologicky), každý ešte raz cez filter súkromia
    let nove: Vec<String> = s
        .riadky
        .iter()
        .filter(|x| od.is_empty() || x.as_str() >= od.as_str())
        .map(|r| cisti_riadok(r))
        .collect();
    let druhy: Vec<(&'static str, bool)> = nove.iter().map(|r| druh_riadku(r)).collect();
    let prednostne: Vec<usize> = (0..nove.len()).filter(|&i| druhy[i].1).collect();
    let ostatne: Vec<usize> = (0..nove.len()).filter(|&i| !druhy[i].1).collect();
    let hlavicka_riadkov = format!("[riadky] {} od posledného súhrnu", nove.len());
    let mut poradie: Vec<Kus> = (0..sucty.len()).map(Kus::Sucet).collect();
    poradie.extend(z_oboch_koncov(&prednostne).into_iter().map(Kus::Riadok));
    poradie.extend((0..filmy.len()).map(Kus::Film));
    poradie.extend(z_oboch_koncov(&ostatne).into_iter().map(Kus::Riadok));
    // riadky súhrnu, keď sa zmestí prvých `k` kusov z poradia prednosti (+ riadok o vynechaných)
    let zostav = |k: usize| -> (Vec<&str>, Option<String>) {
        let (mut sucet, mut riadok, mut film) =
            (vec![false; sucty.len()], vec![false; nove.len()], vec![false; filmy.len()]);
        for kus in &poradie[..k] {
            match *kus {
                Kus::Sucet(i) => sucet[i] = true,
                Kus::Riadok(i) => riadok[i] = true,
                Kus::Film(i) => film[i] = true,
            }
        }
        let mut v: Vec<&str> = zaklad.iter().map(String::as_str).collect();
        if !sucty.is_empty() || !filmy.is_empty() {
            v.push("[podrobne]");
        }
        v.extend(sucty.iter().zip(&sucet).filter(|(_, b)| **b).map(|(x, _)| x.as_str()));
        v.extend(filmy.iter().zip(&film).filter(|(_, b)| **b).map(|(x, _)| x.as_str()));
        if !nove.is_empty() {
            v.push(&hlavicka_riadkov);
        }
        v.extend(nove.iter().zip(&riadok).filter(|(_, b)| **b).map(|(x, _)| x.as_str()));
        if k >= poradie.len() {
            return (v, None);
        }
        // vynechané – len počty (druhy riadkov sú naše slová, nič z denníka)
        let mut podla_druhu: BTreeMap<&str, usize> = BTreeMap::new();
        let (mut vyn_prednostne, mut vyn_ostatne) = (0usize, 0usize);
        for (i, _) in riadok.iter().enumerate().filter(|(_, b)| !**b) {
            *podla_druhu.entry(druhy[i].0).or_default() += 1;
            if druhy[i].1 {
                vyn_prednostne += 1;
            } else {
                vyn_ostatne += 1;
            }
        }
        let vyn_filmy = film.iter().filter(|b| !**b).count();
        let vyn_sucty = sucet.iter().filter(|b| !**b).count();
        let spolu = vyn_prednostne + vyn_ostatne + vyn_filmy + vyn_sucty;
        let druhy_text: Vec<String> = podla_druhu.iter().map(|(d, n)| format!("{d}:{n}")).collect();
        let t = format!(
            "vynechane={spolu} prednostne={vyn_prednostne} ostatne={vyn_ostatne} filmy={vyn_filmy} \
             podrobne_sucty={vyn_sucty} druhy={} – vynechaných {spolu} riadkov, sú na karte (čierna skrinka)",
            if druhy_text.is_empty() { "-".to_string() } else { druhy_text.join(",") }
        );
        (v, Some(t))
    };
    let sedi = |k: usize| {
        let (mut v, vyn) = zostav(k);
        if let Some(t) = &vyn {
            v.push(t);
        }
        hl::potrebne_casti(&h, &v, hl::NAJVIAC_TEXT_B) <= casti
    };
    let vsetko = poradie.len();
    let mut k = vsetko;
    if !sedi(vsetko) {
        // najviac kusov, pri ktorých sa zmestí aj riadok o vynechaných (pribúdajúce riadky časti len pridávajú)
        let (mut lo, mut hi) = (0usize, vsetko - 1);
        while lo < hi {
            let stred = (lo + hi).div_ceil(2);
            if sedi(stred) {
                lo = stred;
            } else {
                hi = stred - 1;
            }
        }
        // poistka: riadok o vynechaných sa skracuje s počtom – overiť a prípadne ubrať
        k = lo;
        while k > 0 && !sedi(k) {
            k -= 1;
        }
    }
    let (mut v, vyn) = zostav(k);
    if let Some(t) = &vyn {
        v.push(t);
    }
    hl::rozdel(&h, &v, hl::NAJVIAC_TEXT_B, casti)
}

// ---------------------------------------------------------------------------------------------------------------
// nastavenia na diaľku (podpísaný stav kanála H350)
// ---------------------------------------------------------------------------------------------------------------

/// Rozhodnutie o nastaveniach zo stavu kanála.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prijatie {
    /// nové – uložiť a použiť
    Nove(NastaveniaKanala),
    /// rovnaký čas – nič
    Rovnake,
    /// starší čas ako uložené – neplatia (prehratie starého podpísaného stavu)
    Starsie,
}

/// Prijme nastavenia len novšie ako uložené.
pub fn prijmi(ulozene: Option<&NastaveniaKanala>, nove: NastaveniaKanala) -> Prijatie {
    match ulozene {
        Some(u) if nove.cas < u.cas => Prijatie::Starsie,
        Some(u) if nove.cas == u.cas => Prijatie::Rovnake,
        _ => Prijatie::Nove(nove),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// zapojenie do správcu
// ---------------------------------------------------------------------------------------------------------------

/// Správca v režime používateľa – detekcia a podrobné meranie bežia (lokálne, do čiernej skrinky).
static AKTIVNE: AtomicBool = AtomicBool::new(false);
/// Podrobné meranie práve platí (prvých N dní).
static PODROBNE: AtomicBool = AtomicBool::new(false);
/// Práve beží film (hlavná slučka cez čiernu skrinku).
static FILM: AtomicBool = AtomicBool::new(false);

struct Globalny {
    planovac: Planovac,
    filmy: Filmy,
    hodiny: Hodiny,
    start: Instant,
    disk: Option<String>,
    /// (súhlas, kedy zistený)
    suhlas: Option<(bool, Instant)>,
    nastavenia: Option<NastaveniaKanala>,
}

static STAV: Mutex<Option<Globalny>> = Mutex::new(None);

fn s_globalnym<R>(f: impl FnOnce(&mut Globalny) -> R) -> Option<R> {
    if !AKTIVNE.load(Ordering::Relaxed) {
        return None;
    }
    let mut g = STAV.lock().unwrap_or_else(|e| e.into_inner());
    g.as_mut().map(f)
}

fn unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn cas_platny(u: u64) -> bool {
    u as i64 >= crate::nocny_pokus::NAJSKORSI_CAS_S
}

fn nahoda<const N: usize>() -> Option<[u8; N]> {
    orchidea_siet::http::nahoda_jadra(N).ok()?.try_into().ok()
}

/// Náhodný posun ±2 h.
fn nahodny_posun() -> i64 {
    let b = nahoda::<8>().unwrap_or([0; 8]);
    (u64::from_le_bytes(b) % (2 * POSUN_S as u64 + 1)) as i64 - POSUN_S
}

/// Zapne hlásenia (len PID 1 v režime používateľa). Súhlas je len voľba na krabičke (H364 – číta sa z karty pred
/// odoslaním). Bez súhlasu vlákno nič neodosiela; podrobné meranie a detekcia idú do čiernej skrinky aj tak (len na
/// kľúči). **H501:** `rele` – vlastné relé zo SKLENIK.TXT (hlavná cesta); bez neho len `ntfy.sh`.
pub fn zapni(pouzivatel: bool, disk: Option<String>, rele: Option<&sklenik_karta::ReleHlaseni>) {
    if !pouzivatel {
        return;
    }
    let ulozene = disk.as_deref().and_then(citaj_nastavenia);
    let pravidla = ulozene.as_ref().map_or_else(Pravidla::default, |n| Pravidla::s_nastaveniami(&n.hodnoty));
    *STAV.lock().unwrap_or_else(|e| e.into_inner()) = Some(Globalny {
        planovac: Planovac::novy(pravidla, nahodny_posun()),
        filmy: Filmy::default(),
        hodiny: Hodiny::default(),
        start: Instant::now(),
        disk,
        suhlas: None,
        nastavenia: ulozene,
    });
    AKTIVNE.store(true, Ordering::Relaxed);
    let rele = rele.and_then(|r| Rele2::nove(r.adresa(), r.tema()));
    if let Err(e) =
        std::thread::Builder::new().name("hlasenia-von".into()).spawn(move || vlakno(Cesty::nove(rele)))
    {
        crate::linux::hlas(&format!("hlásenia (H360): vlákno sa nespustilo ({e})"));
    }
}

/// Riadok denníka (z čiernej skrinky): filmy do podrobného merania, kritické udalosti.
pub fn riadok_dennika(r: &str) {
    if !AKTIVNE.load(Ordering::Relaxed) {
        return;
    }
    let film = r.contains("FILM");
    let kriticka_r = kriticka_z_riadku(r);
    if !film && kriticka_r.is_none() {
        return;
    }
    let u = unix();
    let cas = cs::datum_a_cas(u).1;
    let (podrobny, kriticka_f) = if film {
        s_globalnym(|g| {
            let mono = g.start.elapsed().as_secs();
            g.filmy.riadok(r, cas.get(..16).unwrap_or(&cas), mono)
        })
        .unwrap_or((None, None))
    } else {
        (None, None)
    };
    if let Some(p) = podrobny
        && PODROBNE.load(Ordering::Relaxed)
    {
        cs::pridaj_podrobne(p);
    }
    if let Some(k) = kriticka_r {
        kriticka(k, r);
    }
    if let Some(k) = kriticka_f {
        kriticka(k, "FILM_CHYBA aspoň 3× za 30 min");
    }
}

/// Udalosť čiernej skrinky → kritická?
pub fn udalost_skrinky(u: &Udalost) {
    if let Some(k) = kriticka_z_udalosti(u) {
        let popis = match u {
            Udalost::PadPredosleho(v) => v.clone(),
            _ => format!("{u:?}"),
        };
        kriticka(k, &popis);
    }
}

/// Kritická udalosť: do čiernej skrinky (dátum – frekvencia súhrnu) a do čakania na odoslanie (len so súhlasom
/// sa odošle; bez neho ju vlákno zahodí).
pub fn kriticka(druh: &'static str, popis: &str) {
    if !AKTIVNE.load(Ordering::Relaxed) {
        return;
    }
    let u = unix();
    let (datum, cas) = cs::datum_a_cas(u);
    if cas_platny(u) {
        cs::zaznamenaj_kriticku(&datum);
    }
    let k = Kriticka { druh, popis: cs::cisti(popis), cas };
    s_globalnym(|g| g.planovac.pridaj_kriticku(k));
}

/// Teploty z kroku strážcu (X96 v režime používateľa): hodinové min/max čipu a DDR do podrobného merania.
pub fn teploty(cip: Option<f64>, ddr: Option<f64>) {
    if !AKTIVNE.load(Ordering::Relaxed) || !PODROBNE.load(Ordering::Relaxed) {
        return;
    }
    let u = unix();
    if !cas_platny(u) {
        return;
    }
    let kluc = cs::datum_a_cas(u).1[..13].to_string();
    let hotovy = s_globalnym(|g| g.hodiny.teploty(&kluc, cip, ddr, cs::linka_mbs)).flatten();
    if let Some(h) = hotovy {
        cs::pridaj_podrobne(h);
    }
}

/// Stav filmu z hlavnej slučky (súhrn počas filmu počká).
pub fn film(bezi: bool) {
    FILM.store(bezi, Ordering::Relaxed);
}

/// **Nastavenia na diaľku** zo stiahnutého stavu kanála H350 (volá klient kanála po každej kontrole): len overený
/// podpis, biely zoznam, medze a novší čas ako uložené – potom uloží na 2. oddiel a hneď použije.
pub fn nastavenia_z_kanala(stav: &[u8], podpis: Option<&str>) {
    if !AKTIVNE.load(Ordering::Relaxed) {
        return;
    }
    let n = match kanal::nastavenia_zo_stavu(stav, podpis, kanal::VEREJNY_KLUC) {
        Ok(Some(n)) => n,
        Ok(None) => return,
        Err(e) => {
            crate::linux::hlas(&format!("hlásenia (H360): nastavenia na diaľku neplatia – {e}"));
            return;
        }
    };
    for o in &n.odmietnute {
        crate::linux::hlas(&format!("hlásenia (H360): nastavenie na diaľku odmietnuté – {o}"));
    }
    let (ulozene, disk) = s_globalnym(|g| (g.nastavenia.clone(), g.disk.clone())).unwrap_or((None, None));
    match prijmi(ulozene.as_ref(), n) {
        Prijatie::Rovnake => {}
        Prijatie::Starsie => {
            crate::linux::hlas("hlásenia (H360): nastavenia na diaľku sú staršie ako uložené – neplatia");
        }
        Prijatie::Nove(n) => {
            let zapis = disk.as_deref().map(|d| zapis_nastavenia(d, &n));
            let popis = n.hodnoty.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ");
            s_globalnym(|g| {
                g.planovac.pravidla = Pravidla::s_nastaveniami(&n.hodnoty);
                g.nastavenia = Some(n.clone());
            });
            crate::linux::hlas(&format!(
                "hlásenia (H360): nastavenia na diaľku prijaté (čas {}): {} · uloženie {}",
                n.cas,
                if popis.is_empty() { "predvolené".to_string() } else { popis },
                match zapis {
                    Some(Ok(())) => "✓".to_string(),
                    Some(Err(e)) => format!("zlyhalo ({e})"),
                    None => "bez karty".to_string(),
                }
            ));
        }
    }
}

/// Vlákno odosielania: raz za minútu plán, zostavenie, šifrovanie, odoslanie (nízka priorita).
fn vlakno(mut cesty: Cesty) {
    let _ = crate::sys::nizka_priorita();
    let mut ohlasene: Option<bool> = None;
    let mut bez_kluca: Option<(Instant, String)> = None;
    loop {
        std::thread::sleep(KROK);
        let u = unix();
        let Some(mut skrinka) = cs::snimka() else { continue };
        // podrobné meranie prvých N dní od prvého štartu
        let dnes = cs::datum_a_cas(u).0;
        let den = dni_medzi(&skrinka.prvy_start, &dnes);
        let podrobne_dni = s_globalnym(|g| g.planovac.pravidla.podrobne_dni).unwrap_or(14);
        PODROBNE.store(
            cas_platny(u) && den.is_some_and(|d| d >= 0 && d < i64::from(podrobne_dni)),
            Ordering::Relaxed,
        );
        if !cas_platny(u) {
            continue;
        }
        // súhlas sa číta z karty len keď je čo poslať (kritická udalosť, fronta alebo čas súhrnu)
        let treba = s_globalnym(|g| {
            let v = Vstup {
                mono: g.start.elapsed().as_secs(),
                unix: u,
                film: false,
                posledny_suhrn: skrinka.posledny_suhrn,
                prvy_start: &skrinka.prvy_start,
                posledna_kriticka: &skrinka.posledna_kriticka,
            };
            g.planovac.caka() || g.planovac.splatny_cas(&v)
        });
        if treba != Some(true) {
            continue;
        }
        // súhlas (H364: len voľba na krabičke) a pozastavenie na diaľku
        let suhlas = suhlas();
        let pozastavene = s_globalnym(|g| g.planovac.pravidla.pozastavene).unwrap_or(true);
        if ohlasene != Some(suhlas && !pozastavene) {
            ohlasene = Some(suhlas && !pozastavene);
            crate::linux::hlas(&format!(
                "hlásenia (H360): {}",
                if !suhlas {
                    "vypnuté (na krabičke nezapnuté) – nič sa neodosiela, podrobné meranie len na kľúči"
                } else if pozastavene {
                    "pozastavené na diaľku – nič sa neodosiela"
                } else {
                    "zapnuté – šifrovaný súhrn a kritické chyby k vlastníkovi"
                }
            ));
        }
        if !suhlas || pozastavene {
            s_globalnym(|g| g.planovac.zahod());
            continue;
        }
        // H499: kľúč krabičky (bez neho vznikne – súhlas je daný); chyba sa ohlási raz a skúsi sa znova o hodinu
        if bez_kluca.as_ref().is_some_and(|(kedy, _)| kedy.elapsed() < KLUC_ZNOVA) {
            continue;
        }
        let disk = s_globalnym(|g| g.disk.clone()).flatten();
        skrinka.pseudonym = match kluc::pseudonym(disk.as_deref()) {
            Ok(p) => p,
            Err(e) => {
                if bez_kluca.as_ref().is_none_or(|(_, stara)| *stara != e) {
                    crate::linux::hlas(&format!(
                        "hlásenia (H360): kľúč hlásení sa nedá použiť ({e}) – nič sa neposiela"
                    ));
                }
                bez_kluca = Some((Instant::now(), e));
                continue;
            }
        };
        bez_kluca = None;
        let film = FILM.load(Ordering::Relaxed);
        let nastavenia_cas = s_globalnym(|g| g.nastavenia.as_ref().map_or(0, |n| n.cas)).unwrap_or(0);
        // kritické
        let kriticke = s_globalnym(|g| {
            let mono = g.start.elapsed().as_secs();
            g.planovac.kriticke_na_odoslanie(mono, &dnes).map(|k| (k, g.planovac.nad_limit))
        })
        .flatten();
        if let Some((k, nad)) = kriticke {
            let id = nove_id();
            let texty = text_kritickej(&skrinka, &id, &cs::datum_a_cas(u).1, &k, nad);
            s_globalnym(|g| g.planovac.zarad(Druh::Kriticke, texty));
        }
        // súhrn
        let suhrn = s_globalnym(|g| {
            let v = Vstup {
                mono: g.start.elapsed().as_secs(),
                unix: u,
                film,
                posledny_suhrn: skrinka.posledny_suhrn,
                prvy_start: &skrinka.prvy_start,
                posledna_kriticka: &skrinka.posledna_kriticka,
            };
            let interval = g.planovac.interval(&v);
            g.planovac.suhrn_splatny(&v, nahodny_posun()).then(|| {
                // H398: celé obdobie od predošlého (aj neodoslaného) súhrnu; počet správ podľa intervalu a obdobia
                let od = g.planovac.od_suhrnu(skrinka.posledny_suhrn);
                StavSuhrnu {
                    interval_dni: interval,
                    den_od_prveho: den.unwrap_or(-1),
                    podrobne: PODROBNE.load(Ordering::Relaxed),
                    kriticke_dnes: g.planovac.kriticke_dnes(&dnes),
                    nad_limit: g.planovac.nad_limit,
                    nastavenia_cas,
                    od,
                    casti: casti_suhrnu(interval, od, u, &skrinka),
                }
            })
        })
        .flatten();
        if let Some(st) = suhrn {
            let texty = texty_suhrnu(&skrinka, &nove_id(), &cs::datum_a_cas(u).1, st);
            s_globalnym(|g| {
                g.planovac.nad_limit = 0;
                g.planovac.zarad_suhrn(texty, st.od);
            });
            cs::zaznamenaj_suhrn(u);
        }
        // odoslanie (najviac 4 správy za kolo – 8-dielny súhrn ide 2 kolá; po chybe ďalší pokus o 5 min)
        let (rele, tema) =
            s_globalnym(|g| (g.planovac.pravidla.rele.clone(), g.planovac.pravidla.tema.clone()))
                .unwrap_or_else(|| (hl::RELE.into(), hl::TEMA.into()));
        let mono = || s_globalnym(|g| g.start.elapsed().as_secs()).unwrap_or(0);
        for _ in 0..4 {
            let Some(c) = s_globalnym(|g| g.planovac.vezmi(g.start.elapsed().as_secs())).flatten() else {
                break;
            };
            let riadok = match c.riadok {
                Some(r) => Ok(r),
                None => kluc::zostav(disk.as_deref(), &c.text, unix()).inspect(|r| {
                    s_globalnym(|g| g.planovac.zostavena(r));
                }),
            };
            let vysledok = match riadok {
                Ok(r) => {
                    // kľúč pre relé len keď sa relé ide skúsiť
                    let smie = !c.rele_nie && cesty.rele_volne(mono());
                    let kluc = smie.then(|| kluc::volanie_rele(disk.as_deref())).flatten();
                    let zaloha = hl::adresa_odoslania(&rele, &tema);
                    cesty.doruc(&mut Https, &zaloha, kluc.as_ref(), &r, c.rele_nie, mono())
                }
                Err(kluc::ChybaSpravy::Znova(chyba)) => Dorucenie::Nie { rele_nie: c.rele_nie, chyba },
                // text, ktorý sa poslať nedá – vynechá sa, aby nezdržal ostatné
                Err(kluc::ChybaSpravy::Vynechat) => Dorucenie::Hotovo,
            };
            if let Some(r) = cesty.riadok_dennika() {
                crate::linux::hlas(&r);
            }
            let volne = cesty.rele_volne(mono());
            let pokracovat = s_globalnym(|g| {
                let m = g.start.elapsed().as_secs();
                (g.planovac.spracuj(&vysledok, volne, m), g.planovac.vo_fronte())
            });
            if let (Some((false, n)), Dorucenie::Nie { chyba, .. }) = (pokracovat, &vysledok) {
                // len na konzolu a do kmsg (riadok bez súkromných údajov); nie do čiernej skrinky ako chyba
                println!(
                    "KLÍČ: hlásenia (H360): odoslanie zlyhalo ({chyba}) – vo fronte {n} (znova o 5 min)"
                );
                break;
            }
        }
    }
}

/// **H477 – hlásenie problému cez kanál hlásení:** len zapnuté hlásenia (režim používateľa), súhlas na krabičke
/// (H364) a bez pozastavenia na diaľku. Text hlásenia (najviac 2 časti) a menšia fotka `fotka_rele` po častiach
/// (base64, `sklenik_korene::problem`) sa zaradia pred súhrn; PC fotku zloží. `false` = neodošle sa
/// (hlásenie ostane na kľúči).
pub fn zarad_problem(h: &sklenik_korene::problem::Hlasenie, fotka_rele: Option<Vec<u8>>) -> bool {
    if !AKTIVNE.load(Ordering::Relaxed)
        || !suhlas()
        || s_globalnym(|g| g.planovac.pravidla.pozastavene).unwrap_or(true)
    {
        return false;
    }
    let disk = s_globalnym(|g| g.disk.clone()).flatten();
    let Ok(pseudonym) = kluc::pseudonym(disk.as_deref()) else { return false };
    let (id, cas) = (nove_id(), cs::datum_a_cas(unix()).1);
    let hlavicka = |d: Druh| hl::hlavicka(d, &id, &pseudonym, &cas);
    let mut texty = hl::rozdel(&hlavicka(Druh::Problem), &h.riadky(), hl::NAJVIAC_TEXT_B, 2);
    if let Some(f) = fotka_rele {
        let riadky = sklenik_korene::problem::riadky_fotky(&f);
        texty.extend(hl::rozdel(&hlavicka(Druh::ProblemFotka), &riadky, hl::NAJVIAC_TEXT_B, 40));
    }
    s_globalnym(|g| g.planovac.zarad(Druh::Problem, texty)).is_some()
}

/// Náhodné id hlásenia (8 šestnástkových číslic).
fn nove_id() -> String {
    nahoda::<4>().unwrap_or([0; 4]).iter().map(|b| format!("{b:02x}")).collect()
}

/// Súhlas: len voľba na krabičke (H364 – slot `DOMOV/nastavenia` na karte); číta sa najviac raz za 10 min (bez
/// súhlasu raz za hodinu) – odpoveď na otázku a zmena v Nastaveniach pamäť zrušia hneď ([`zabudni_suhlas`]).
fn suhlas() -> bool {
    let (cache, disk) = s_globalnym(|g| (g.suhlas, g.disk.clone())).unwrap_or((None, None));
    // bez súhlasu sa karta pozrie znova až o hodinu (čas súhrnu je vtedy stále „splatný“)
    if let Some((s, kedy)) = cache
        && kedy.elapsed() < if s { SUHLAS_PLATI } else { SUHLAS_PLATI * 6 }
    {
        return s;
    }
    // ako `nastavenia_tv::hlasenia_von` (H364 – len voľba na krabičke, bez nej nie); ten modul je len 64-bitový
    let s = volba_na_krabicke(disk.as_deref()).unwrap_or(false);
    s_globalnym(|g| g.suhlas = Some((s, Instant::now())));
    s
}

/// **H364:** voľba na krabičke zmenená (odpoveď na otázku pri prvom štarte, Nastavenia → Hlásenia chýb) – pamäť
/// súhlasu preč, vlákno ju pred ďalším odoslaním prečíta z karty znova (prejaví sa hneď, nie až o 10–60 min).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn zabudni_suhlas() {
    s_globalnym(|g| g.suhlas = None);
}

/// **H364:** voľba hlásení urobená na krabičke (`hlasenia_von=` v slote `DOMOV/nastavenia` spúšťacieho disku);
/// `None` = nikto neodpovedal (alebo karta sa nedá čítať).
#[cfg(target_pointer_width = "64")]
pub fn volba_na_krabicke(disk: Option<&str>) -> Option<bool> {
    disk.and_then(|d| crate::s3::OddielKarty::spustacieho_disku(d).ok())
        .and_then(|k| crate::nastavenia_tv::citaj(&crate::pocasie_domova::KartaDomova(k)).ok())
        .and_then(|n| n.hlasenia_von)
}

/// 32-bitové dosky nemajú Domov (otázka ani Nastavenia na TV nie sú) – voľba na krabičke nikdy nie je, nič sa
/// neposiela.
#[cfg(not(target_pointer_width = "64"))]
pub fn volba_na_krabicke(_disk: Option<&str>) -> Option<bool> {
    None
}

// ---------------------------------------------------------------------------------------------------------------
// H364: otázka pri prvom štarte
// ---------------------------------------------------------------------------------------------------------------

/// **H364:** druh otázky pre Domov (`OTAZKA id=… druh=hlasenia_suhlas`) – „Posielať hlásenia o poruchách?“
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const DRUH_OTAZKY: &str = "hlasenia_suhlas";
/// Slovo odpovede „Áno, posielať“.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const VOLBA_ANO: &str = "ano";
/// Slovo odpovede „Nie, ďakujem“ (predvolene zamerané).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const VOLBA_NIE: &str = "nie";
/// Poistka: otázka najneskôr toľko sekúnd po štarte hlavnej slučky, aj keď riadok prvého obrazu Domova
/// ([`prvy_obraz_domova`]) neprišiel (Domov ho nevypísal, riadok sa stratil). Bežne príde skôr – [`OTAZKA_PO_OBRAZE_S`].
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const OTAZKA_PO_S: f64 = 20.0;
/// **H443** (vlastník 25. 12., 02 X96, obraz pre používateľa: otázka prišla až 10–15 s po nabehnutí Domova): otázka
/// toľko sekúnd po prvom obraze Domova – skôr, než človek začne niečo robiť (vlastník: 2–3 s).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const OTAZKA_PO_OBRAZE_S: f64 = 2.0;
/// **H443:** kým otázka čaká a Domov ešte nenakreslil prvý obraz, hlavná slučka sa prebúdza aspoň takto často (inak
/// v pokoji až po 4 s – riadok prvého obrazu by sa prečítal neskoro). Len pri čakajúcej otázke a najviac do
/// [`OTAZKA_PO_S`] – bežný štart bez otázky sa nemení (chladný systém).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const OTAZKA_DOZOR_S: f64 = 0.25;
/// Kým nikto neodpovedal, otázka sa Domovu posiela znova po toľkých sekundách (panel, ktorý Domov stratil – reštart
/// Domova, iný panel – sa vráti; ten istý panel sa nemení).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const OTAZKA_ZNOVA_S: f64 = 60.0;

/// **H443:** riadok Domova o prvom obraze nového procesu Domova – `TV štart Domova: …` (štart) alebo `TV návrat (Domov)
/// …` (po hybride či meraní). Nový proces Domova panel otázky nemá – otázka sa ukáže [`OTAZKA_PO_OBRAZE_S`] po ňom.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn prvy_obraz_domova(riadok: &str) -> bool {
    riadok.contains("TV štart Domova") || riadok.contains("TV návrat (Domov)")
}

/// **H364:** odpoveď na otázku → voľba na uloženie (`Some(true)` áno, `Some(false)` nie); Späť a iný druh `None`
/// (nič sa neukladá – otázka príde pri ďalšom štarte).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn volba_suhlasu(druh: &str, volba: &str) -> Option<bool> {
    match (druh, volba) {
        (DRUH_OTAZKY, VOLBA_ANO) => Some(true),
        (DRUH_OTAZKY, VOLBA_NIE) => Some(false),
        _ => None,
    }
}

/// Stav otázky v tomto behu.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
enum StavOtazky {
    /// nepýta sa (nie režim používateľa, Zapisovač otázku nezapol alebo už je odpovedané)
    Nie,
    /// čaká na chvíľu, keď ju Domov môže ukázať
    Caka,
    /// poslaná Domovu (kedy naposledy, s)
    Ukazana(f64),
    /// v tomto behu hotovo (odpoveď alebo Späť)
    Hotovo,
}

/// Čo má hlavná slučka urobiť po kroku otázky.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub struct AkcieOtazky {
    /// riadok `OTAZKA …` pre Domov – keď ho Domov neprijme (nebeží), volajúci zavolá [`OtazkaSuhlasu::neukazana`]
    pub ukaz: Option<String>,
    /// riadok `OTAZKA_ZAVRI …` pre Domov
    pub zavri: Option<String>,
    /// riadky do denníka
    pub dennik: Vec<String>,
    /// odpoveď áno/nie – Domov ju už uložil na kartu; zrušiť pamäť súhlasu ([`zabudni_suhlas`])
    pub zabudni_suhlas: bool,
}

/// **H364 – otázka „Posielať hlásenia o poruchách?“ pri úplne prvom štarte** (vlastník + nezávislý poradca 22. 12.):
/// hlásenia sú predvolene vypnuté; krabička sa **raz** opýta – odpovedá člen domácnosti, ktorý krabičku inštaluje.
///
/// - len `rezim=pouzivatel`, `hlasenia_von=ano` zo Zapisovača a na krabičke ešte nikto neodpovedal
///   ([`crate::nastavenia_tv::opytat_sa_na_hlasenia`]); inak nič;
/// - ukáže sa len mimo filmu, keď Domov môže, a nie cez iný panel (horúčava, bez siete, klon, oprava karty) – keď ju
///   iný panel prekryje, vráti sa po ňom;
/// - **H443:** ukáže sa [`OTAZKA_PO_OBRAZE_S`] (2 s) po prvom obraze Domova – predtým najskôr 20 s po štarte, t. j.
///   10–15 s po nabehnutí Domova; 20 s po štarte ostáva ako poistka, keď riadok prvého obrazu nepríde. Odpoveď nepotrebuje
///   sieť (Domov ju uloží na kartu, posiela sa až keď sieť je);
/// - **áno/nie** uloží Domov na kartu (slot `DOMOV/nastavenia`, ako Nastavenia) – pri ďalšom štarte sa už nepýta;
///   pamäť súhlasu sa zruší hneď;
/// - **Späť** nič neuloží – otázka príde pri ďalšom štarte; v tomto behu už nie.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub struct OtazkaSuhlasu {
    stav: StavOtazky,
    id: u64,
    /// H443: kedy (s od štartu) Domov naposledy nakreslil prvý obraz nového procesu ([`OtazkaSuhlasu::domov_nakresleny`])
    obraz_s: Option<f64>,
}

#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
impl OtazkaSuhlasu {
    /// `pytat` = [`crate::nastavenia_tv::opytat_sa_na_hlasenia`] v režime používateľa; `id` otázky pre Domov.
    pub fn nova(pytat: bool, id: u64) -> OtazkaSuhlasu {
        OtazkaSuhlasu { stav: if pytat { StavOtazky::Caka } else { StavOtazky::Nie }, id, obraz_s: None }
    }

    /// **H364:** otázka pri štarte KLÍČA – `pouzivatel` = PID 1 s televízorom v režime používateľa, `zapisovac` =
    /// `hlasenia_von` zo SKLENIK.TXT, `disk` = spúšťací disk – voľba na krabičke sa z karty číta len keď treba (Zapisovač
    /// otázku zapol).
    /// Vráti otázku a riadok `HLASENIA_SUHLAS …` do denníka (len v režime používateľa). Rozhodnutie bez zmeny (H443 ho
    /// len presunul z `linux.rs`).
    #[cfg(target_pointer_width = "64")] // nastavenia_tv je len 64-bitový (Domov)
    pub fn pri_starte(
        pouzivatel: bool,
        zapisovac: Option<bool>,
        disk: Option<&str>,
        id: u64,
    ) -> (OtazkaSuhlasu, Option<String>) {
        let na_krabicke = if pouzivatel && zapisovac == Some(true) { volba_na_krabicke(disk) } else { None };
        let pytat = pouzivatel && crate::nastavenia_tv::opytat_sa_na_hlasenia(na_krabicke, zapisovac);
        let an = |b: Option<bool>| b.map_or("-", |b| if b { "ano" } else { "nie" });
        let riadok = pouzivatel.then(|| {
            format!(
                "HLASENIA_SUHLAS zapisovac={} na_krabicke={} otazka={} (H364)",
                an(zapisovac),
                an(na_krabicke),
                if pytat { "ano" } else { "nie" }
            )
        });
        (OtazkaSuhlasu::nova(pytat, id), riadok)
    }

    /// **H443:** Domov (nový proces) nakreslil prvý obraz v čase `teraz_s` – otázka príde o [`OTAZKA_PO_OBRAZE_S`]
    /// (nie až [`OTAZKA_PO_S`] po štarte). Panel, ktorý sme poslali starému procesu Domova, nový proces nemá – ukáže sa
    /// znova o rovnaký čas (predtým až po [`OTAZKA_ZNOVA_S`]). Odpovedaná alebo vypnutá otázka nič.
    pub fn domov_nakresleny(&mut self, teraz_s: f64) {
        if matches!(self.stav, StavOtazky::Nie | StavOtazky::Hotovo) {
            return;
        }
        self.obraz_s = Some(teraz_s);
        if self.ukazana() {
            self.stav = StavOtazky::Caka;
        }
    }

    /// Je čas ukázať čakajúcu otázku? [`OTAZKA_PO_OBRAZE_S`] po (poslednom) prvom obraze Domova; kým riadok prvého
    /// obrazu neprišiel, poistka [`OTAZKA_PO_S`] po štarte.
    fn je_cas(&self, teraz_s: f64) -> bool {
        match self.obraz_s {
            Some(t) => teraz_s - t >= OTAZKA_PO_OBRAZE_S,
            None => teraz_s >= OTAZKA_PO_S,
        }
    }

    /// **H443:** o koľko sekúnd sa má hlavná slučka najneskôr prebudiť kvôli otázke (`None` = nie je dôvod). Len kým
    /// otázka čaká na prvé ukázanie: do času po prvom obraze Domova, a kým obraz nie je, dozor po [`OTAZKA_DOZOR_S`]
    /// najviac do [`OTAZKA_PO_S`]. Termín, ktorý už prešiel (otázka čaká na film, iný panel), nič – slučka sa netočí
    /// naprázdno.
    pub fn cakat_najviac_s(&self, teraz_s: f64) -> Option<f64> {
        if self.stav != StavOtazky::Caka {
            return None;
        }
        let termin = match self.obraz_s {
            Some(t) => t + OTAZKA_PO_OBRAZE_S,
            None => (teraz_s + OTAZKA_DOZOR_S).min(OTAZKA_PO_S),
        };
        (termin > teraz_s).then_some(termin - teraz_s)
    }

    /// Je panel otázky (podľa nás) na obrazovke?
    pub fn ukazana(&self) -> bool {
        matches!(self.stav, StavOtazky::Ukazana(_))
    }

    /// Domov otázku neprijal (nebeží) – skúsi sa znova.
    pub fn neukazana(&mut self) {
        if self.ukazana() {
            self.stav = StavOtazky::Caka;
        }
    }

    fn riadok(&self) -> String {
        crate::otazka::Otazka::nova(self.id, DRUH_OTAZKY).riadok()
    }

    /// Krok hlavnej slučky: `teraz_s` od štartu, `domov_moze` = Domov beží a nehrá film, `iny_panel` = iná otázka
    /// alebo oznam je na obrazovke, `odpovede` = riadky `ODPOVED …` Domova.
    pub fn krok(
        &mut self,
        teraz_s: f64,
        domov_moze: bool,
        iny_panel: bool,
        odpovede: &[String],
    ) -> AkcieOtazky {
        let mut a = AkcieOtazky::default();
        if matches!(self.stav, StavOtazky::Nie | StavOtazky::Hotovo) {
            return a;
        }
        for (id, volba) in odpovede.iter().filter_map(|r| crate::otazka::odpoved_z_riadku(r)) {
            if id != self.id || matches!(self.stav, StavOtazky::Hotovo) {
                continue;
            }
            self.stav = StavOtazky::Hotovo;
            a.zavri = Some(crate::otazka::riadok_zavri(id));
            match volba_suhlasu(DRUH_OTAZKY, &volba) {
                Some(b) => {
                    a.zabudni_suhlas = true;
                    a.dennik.push(format!(
                        "HLASENIA_SUHLAS id={id} odpoved={} – voľba na krabičke uložená (Domov), {} (H364)",
                        if b { VOLBA_ANO } else { VOLBA_NIE },
                        if b { "hlásenia sa posielajú" } else { "nič sa neposiela" }
                    ));
                }
                None => a.dennik.push(format!(
                    "HLASENIA_SUHLAS id={id} odpoved={volba} – nič sa neuložilo, nič sa neposiela; otázka príde pri \
                     ďalšom štarte (H364)"
                )),
            }
        }
        if matches!(self.stav, StavOtazky::Hotovo) {
            return a;
        }
        if iny_panel {
            // iný panel nás prekryl (alebo prekryje) – po ňom sa otázka vráti
            self.stav = StavOtazky::Caka;
            return a;
        }
        if !domov_moze {
            return a;
        }
        match self.stav {
            StavOtazky::Caka if self.je_cas(teraz_s) => {
                let po_obraze = self.obraz_s.map_or("-".to_string(), |t| format!("{:.1}", teraz_s - t));
                a.dennik.push(format!(
                    "HLASENIA_SUHLAS id={} otázka na TV: Posielať hlásenia o poruchách? (predvolene nie) po_s={:.1} \
                     po_obraze_domova_s={po_obraze} (H364, H443)",
                    self.id, teraz_s
                ));
                a.ukaz = Some(self.riadok());
                self.stav = StavOtazky::Ukazana(teraz_s);
            }
            StavOtazky::Ukazana(kedy) if teraz_s - kedy >= OTAZKA_ZNOVA_S => {
                a.ukaz = Some(self.riadok());
                self.stav = StavOtazky::Ukazana(teraz_s);
            }
            _ => {}
        }
        a
    }
}

/// Uložené nastavenia na diaľku z 2. oddielu.
#[cfg(target_pointer_width = "64")]
fn citaj_nastavenia(disk: &str) -> Option<NastaveniaKanala> {
    let k = crate::s3::OddielKarty::spustacieho_disku(disk).ok()?;
    if !k.ma_datovy() {
        return None;
    }
    let o = k.otvor_na_datovom_citanie(PRIECINOK).ok()?;
    let t = std::fs::read_to_string(o.priecinok().join(SUBOR_NASTAVENI)).ok()?;
    NastaveniaKanala::z_textu(&t)
}

#[cfg(not(target_pointer_width = "64"))]
fn citaj_nastavenia(_disk: &str) -> Option<NastaveniaKanala> {
    None
}

/// Uloží nastavenia na diaľku na 2. oddiel (atomicky; nie SKLENIK.TXT – údaje používateľa sa nemenia).
#[cfg(target_pointer_width = "64")]
fn zapis_nastavenia(disk: &str, n: &NastaveniaKanala) -> std::io::Result<()> {
    let k = crate::s3::OddielKarty::spustacieho_disku(disk)?;
    if !k.ma_datovy() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "karta nemá 2. oddiel"));
    }
    let o = k.otvor_na_datovom(PRIECINOK)?;
    let t = format!(
        "# ORCHIDEA – nastavenia hlásení na diaľku (H360) z podpísaného kanála. Zmazanie = predvolené.\n{}",
        n.riadky()
    );
    crate::nastavenia_oddiel::zapis_atomicky(o.priecinok(), SUBOR_NASTAVENI, t.as_bytes())
}

#[cfg(not(target_pointer_width = "64"))]
fn zapis_nastavenia(_disk: &str, _n: &NastaveniaKanala) -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "len 64-bitové dosky"))
}

/// Odoslanie cez overený TLS (autority Mozilla, čas systému).
struct Https;

impl Siet for Https {
    fn posli(&mut self, adresa: &str, kluc: Option<&KlucVolania>, riadok: &str) -> Result<Stav, String> {
        let (mozilla, _) = orchidea_siet::x509::Overenie::mozilla(unix() as i64);
        posli_http(adresa, kluc, riadok, Some(&mozilla))
    }
}

/// `POST` jedného riadku **bez nasledovania presmerovaní**. Pole `Authorization` len s kľúčom (relé), `X-Firebase` len
/// na záložnú cestu.
fn posli_http(
    adresa: &str,
    kluc: Option<&KlucVolania>,
    riadok: &str,
    overenie: Option<&dyn orchidea_siet::tls::Overovac>,
) -> Result<Stav, String> {
    use orchidea_siet::http;
    let url = http::Url::rozober(adresa).map_err(|e| e.to_string())?;
    let n = http::Nastavenie {
        cakanie: Duration::from_secs(15),
        necinnost: Duration::from_secs(30),
        presmerovani: 0,
        overenie,
    };
    let mut preloz = |m: &str| http::preloz_systemom(m).map_err(http::Chyba::Spojenie);
    let spojenie = http::otvor(&url, &mut preloz, &n).map_err(|e| e.to_string())?;
    let navyse = match kluc {
        Some(k) => ("Authorization", k.autorizacia()),
        None => ("X-Firebase", "no"),
    };
    let polia = [("Content-Type", "text/plain"), navyse];
    let mut odp = http::ziadaj_s(spojenie, http::Metoda::Post, &url, &polia, Some(riadok.as_bytes()))
        .map_err(|e| e.to_string())?;
    let _ = odp.telo.cele(16 * 1024);
    Ok((odp.hlavicka.stav, odp.hlavicka.pole("Retry-After").map(str::to_string)))
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Kľúč krabičky pre skúšky (nie zo vzorov OH2).
    fn kluc_skusky() -> hl::KlucKrabicky {
        hl::KlucKrabicky::novy(&std::array::from_fn(|i| (i as u8).wrapping_mul(43) ^ 0x6b)).unwrap()
    }

    fn skrinka() -> Skrinka {
        let mut s = Skrinka {
            pseudonym: "0123456789abcdef".into(),
            verzia: "2026-12-22 09:00".into(),
            model: "Amediatech X96 Max Plus".into(),
            phy: "IP1001".into(),
            linka_mbs: "1000".into(),
            kriticky_bod: "cpu:110".into(),
            prvy_start: "2026-12-24".into(),
            ..Skrinka::default()
        };
        s.teplota(61.0, 2.0, "2026-12-24");
        s.den("2026-12-24").pridaj("starty", 1);
        s
    }

    /// **H360:** kritické udalosti z riadkov a udalostí správcu; riadený reštart a bežné riadky nie.
    #[test]
    fn h360_kriticke_udalosti() {
        assert_eq!(kriticka_z_riadku("TV (A8): Domov skončil n=1 v_okne=1"), Some("pad_domova"));
        assert_eq!(kriticka_z_riadku("SIET_POPIS prepnute=100m – x96.conf (H359)"), Some("siet_popis"));
        assert_eq!(kriticka_z_riadku("SIET_POPIS popis=gbit cip_odpoveda=ano – nič sa nemení (H359)"), None);
        assert_eq!(
            kriticka_z_riadku("aktualizácia abc nie je zdravá: pád – návrat k predošlej verzii (Hýfa)"),
            Some("navrat_aktualizacie")
        );
        assert_eq!(
            kriticka_z_riadku("  jadro: Buffer I/O error on dev sda1, logical block 9"),
            Some("chyba_uloziska")
        );
        assert_eq!(kriticka_z_riadku("FAT-fs (sda2): error, invalid cluster chain"), Some("chyba_uloziska"));
        assert_eq!(kriticka_z_riadku("hlásenia (H360): I/O error pri odoslaní"), None, "vlastné riadky nie");
        assert_eq!(kriticka_z_riadku("TEPLO_RIADI cip=60"), None);
        assert_eq!(kriticka_z_udalosti(&Udalost::StopBrzdy), Some("stop_brzdy"));
        assert_eq!(kriticka_z_udalosti(&Udalost::VypnutieHorucavou), Some("vypnutie_horucavou"));
        assert_eq!(kriticka_z_udalosti(&Udalost::ZasahPoistky), Some("poistka_horucavy"));
        assert_eq!(kriticka_z_udalosti(&Udalost::PadPredosleho("panika jadra".into())), Some("pad_klica"));
        assert_eq!(
            kriticka_z_udalosti(&Udalost::PadPredosleho("reštart strážnym časovačom (zamrznutie)".into())),
            Some("zamrznutie")
        );
        assert_eq!(kriticka_z_udalosti(&Udalost::PadPredosleho("riadený reštart (H196)".into())), None);
        assert_eq!(
            kriticka_z_udalosti(&Udalost::Aktualizacia("odmietnuta")),
            Some("aktualizacia_odmietnuta")
        );
        assert_eq!(kriticka_z_udalosti(&Udalost::Aktualizacia("zlyhala")), Some("aktualizacia_zlyhala"));
        assert_eq!(kriticka_z_udalosti(&Udalost::Aktualizacia("nic")), None);
    }

    /// **H360:** limity kritických správ – najmenej 10 min medzi správami (udalosti sa zbierajú do jednej), najviac
    /// 12 za deň, nad limit len počet; nový deň znova; limity z nastavení na diaľku.
    #[test]
    fn h360_limity_kritickych() {
        let mut p = Planovac::novy(Pravidla::default(), 0);
        let k = |d| Kriticka { druh: d, popis: "x".into(), cas: "c".into() };
        assert_eq!(p.kriticke_na_odoslanie(0, "2026-12-24"), None, "nič nečaká");
        p.pridaj_kriticku(k("pad_klica"));
        assert_eq!(p.kriticke_na_odoslanie(100, "2026-12-24").unwrap().len(), 1);
        p.pridaj_kriticku(k("stop_brzdy"));
        p.pridaj_kriticku(k("poistka_horucavy"));
        assert_eq!(p.kriticke_na_odoslanie(100 + 599, "2026-12-24"), None, "10 min odstup");
        assert_eq!(
            p.kriticke_na_odoslanie(100 + 600, "2026-12-24").unwrap().len(),
            2,
            "zozbierané do jednej"
        );
        let mut t = 700;
        for _ in 2..12 {
            t += 600;
            p.pridaj_kriticku(k("pad_domova"));
            assert!(p.kriticke_na_odoslanie(t, "2026-12-24").is_some());
        }
        assert_eq!(p.kriticke_dnes("2026-12-24"), 12);
        p.pridaj_kriticku(k("pad_domova"));
        p.pridaj_kriticku(k("pad_domova"));
        assert_eq!(p.kriticke_na_odoslanie(t + 600, "2026-12-24"), None, "najviac 12 za deň");
        assert_eq!(p.nad_limit, 2);
        p.pridaj_kriticku(k("pad_domova"));
        assert!(p.kriticke_na_odoslanie(t + 1200, "2026-12-25").is_some(), "nový deň");
        // na diaľku: 1 za deň, odstup 60 min
        let mut h = BTreeMap::new();
        h.insert("hlasenia_kriticke_najviac_den".to_string(), "1".to_string());
        h.insert("hlasenia_kriticke_odstup_min".to_string(), "60".to_string());
        let mut p = Planovac::novy(Pravidla::s_nastaveniami(&h), 0);
        p.pridaj_kriticku(k("a"));
        assert!(p.kriticke_na_odoslanie(0, "d").is_some());
        p.pridaj_kriticku(k("b"));
        assert!(p.kriticke_na_odoslanie(4000, "d").is_none());
        // čakajúcich najviac 30, ďalšie len počet
        let mut p = Planovac::novy(Pravidla::default(), 0);
        for _ in 0..35 {
            p.pridaj_kriticku(k("a"));
        }
        assert_eq!((p.kriticke_na_odoslanie(0, "d").unwrap().len(), p.nad_limit), (30, 5));
    }

    /// **H360, H398:** súhrn – prvý 30 min po štarte, potom podľa intervalu (14 dní denne, potom týždenne) s
    /// posunom; počas filmu počká najviac 4 h; fronta: nový súhrn nahradí starý, kritické pred súhrnom, opakovanie
    /// o 5 min.
    #[test]
    fn h360_suhrn_a_fronta() {
        let mut p = Planovac::novy(Pravidla::default(), 0);
        let d0 = 1_798_070_400u64; // 2026-12-24 00:00 UTC
        let v = |mono, unix, film, posledny| Vstup {
            mono,
            unix,
            film,
            posledny_suhrn: posledny,
            prvy_start: "2026-12-24",
            posledna_kriticka: "",
        };
        assert!(!p.suhrn_splatny(&v(1799, d0, false, 0), 0), "najskôr 30 min po štarte");
        assert!(p.suhrn_splatny(&v(1800, d0, false, 0), 3600));
        // ďalší: 24 h + posun 1 h
        assert!(!p.suhrn_splatny(&v(9999, d0 + 86_400 + 3599, false, d0), 0));
        assert!(p.suhrn_splatny(&v(9999, d0 + 86_400 + 3600, false, d0), 0));
        // H398: po 14 dňoch raz za 7 dní (posledný denný v deň 13 → ďalší v deň 20)
        let d14 = d0 + 14 * 86_400;
        assert_eq!(p.interval(&v(0, d14, false, d14 - 86_400)), 7);
        assert!(!p.suhrn_splatny(&v(9999, d14, false, d14 - 86_400), 0));
        assert!(!p.suhrn_splatny(&v(9999, d14 + 6 * 86_400 - 1, false, d14 - 86_400), 0));
        assert!(p.suhrn_splatny(&v(9999, d14 + 6 * 86_400, false, d14 - 86_400), 0));
        // H398: od 42. dňa raz za 30 dní
        let d42 = d0 + 42 * 86_400;
        assert_eq!(p.interval(&v(0, d42, false, d42 - 86_400)), 30);
        // kritická včera → denne
        let mut w = v(0, d0 + 30 * 86_400, false, 0);
        w.posledna_kriticka = "2027-01-22";
        assert_eq!(p.interval(&w), 1);
        // počas filmu počká, najviac 4 h
        let mut p = Planovac::novy(Pravidla::default(), 0);
        assert!(!p.suhrn_splatny(&v(2000, d0, true, 0), 0));
        assert!(!p.suhrn_splatny(&v(2000 + SUHRN_CAKA_NA_FILM_S - 1, d0, true, 0), 0));
        assert!(p.suhrn_splatny(&v(2000 + SUHRN_CAKA_NA_FILM_S, d0, true, 0), 0));
        // fronta
        let mut p = Planovac::novy(Pravidla::default(), 0);
        p.zarad(Druh::Suhrn, vec!["s1a".into(), "s1b".into()]);
        p.zarad(Druh::Kriticke, vec!["k1".into()]);
        assert_eq!(p.na_odoslanie(0).unwrap().text, "k1", "kritické pred súhrnom");
        p.zarad(Druh::Suhrn, vec!["s2".into()]);
        assert_eq!(p.vo_fronte(), 2, "nový súhrn nahradil starý");
        p.zlyhalo(100);
        assert!(p.na_odoslanie(100 + OPAKOVANIE_S - 1).is_none(), "opakovanie najskôr o 5 min");
        assert_eq!(p.na_odoslanie(100 + OPAKOVANIE_S).unwrap().text, "k1");
        p.odoslane();
        assert_eq!(p.na_odoslanie(100 + OPAKOVANIE_S).unwrap().text, "s2", "po úspechu hneď ďalšia");
        for i in 0..40 {
            p.zarad(Druh::Kriticke, vec![format!("k{i}")]);
        }
        assert_eq!(p.vo_fronte(), FRONTA_NAJVIAC);
        p.zahod();
        assert!(!p.caka());
    }

    /// **H499 – celá cesta v jednom behu:** krabička (texty, fronta, kľúč a číslo na karte) → riadok OH2 → odpoveď relé
    /// → server (uloží šifrované) → PC (kľúč prevzatý z karty) → čitateľný text. Relé jednu správu doručí dvakrát
    /// (krabička nedostala odpoveď a poslala presne ten istý riadok) – na PC je raz.
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn h499_krabicka_server_pocitac() {
        use sklenik_korene::hlasenia::{kluce_pc, pc};
        let d = std::env::temp_dir().join(format!("orchidea-h499-cesta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (karta, server) = (d.join("karta"), d.join("MERANIA"));
        let merania = d.join("RPI").join("ZBER_MERANI");
        std::fs::create_dir_all(&karta).unwrap();
        // krabička: súhrn a kritická udalosť; kľúč vznikne na karte, pseudonym v texte je z neho
        let (mut o, novy) = kluc::Odosielac::z_priecinka(&karta).unwrap();
        assert!(novy);
        let mut s = skrinka();
        s.pseudonym = o.pseudonym().to_string();
        let suhrn = texty_suhrnu(
            &s,
            "aaaa0001",
            "2026-12-24 08:00:00",
            StavSuhrnu { interval_dni: 1, ..StavSuhrnu::default() },
        );
        let udalost = Kriticka {
            druh: "pad_domova",
            popis: "Domov skončil n=1".into(),
            cas: "2026-12-24 08:01:00".into(),
        };
        let kriticka = text_kritickej(&s, "aaaa0002", "2026-12-24 08:01:00", &[udalost], 0);
        let mut p = Planovac::novy(Pravidla::default(), 0);
        p.zarad_suhrn(suhrn.clone(), 0);
        p.zarad(Druh::Kriticke, kriticka.clone());
        // odosielanie: prvý pokus relé prijme, krabička to nevie a pošle znova
        let cas = 1_798_099_200u64; // 2026-12-24 08:00 UTC
        let (mut mono, mut prijate) = (0, Vec::new());
        while let Some(c) = p.vezmi(mono) {
            let r = c.riadok.clone().unwrap_or_else(|| o.zostav(&karta, &c.text, cas).unwrap());
            p.zostavena(&r);
            prijate.push(r);
            if prijate.len() == 1 {
                p.zlyhalo(mono);
                mono += OPAKOVANIE_S;
            } else {
                p.odoslane();
            }
        }
        assert_eq!(prijate.len(), suhrn.len() + kriticka.len() + 1);
        assert_eq!(prijate[0], prijate[1], "opakovanie je presne ten istý riadok");
        assert!(prijate.iter().all(|r| r.starts_with(&format!("OH2 {} ", s.pseudonym))));
        // relé → server
        let telo: String = prijate
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let t = hl::TEMA;
                let c = cas + i as u64;
                format!(
                    "{{\"id\":\"m{i}\",\"time\":{c},\"event\":\"message\",\"topic\":\"{t}\",\"message\":\"{r}\"}}\n"
                )
            })
            .collect();
        let u = hl::uloz_na_serveri(&server, &hl::rozober_poll(&telo, hl::TEMA)).unwrap();
        assert_eq!((u.nove, u.smeti), (prijate.len(), 0));
        // server → PC (synchronizujú sa len surové súbory)
        let rel = hl::cesta_surovych(cas, &s.pseudonym);
        assert!(!hl::nesynchronizovat(&rel));
        let surovy = std::fs::read_to_string(server.join(&rel)).unwrap();
        assert!(!surovy.contains("teplota") && !surovy.contains("pad_domova"), "na serveri je len šifra");
        std::fs::create_dir_all(merania.join(&rel).parent().unwrap()).unwrap();
        std::fs::write(merania.join(&rel), &surovy).unwrap();
        // PC: najprv bez kľúča (čaká), potom kľúč z karty
        let kluce = kluce_pc::priecinok(&merania).unwrap();
        let citaj = || {
            let krabicky = |p: &str| kluce_pc::nacitaj(&kluce, p);
            pc::citaj_priecinok(&merania, &pc::Kluce { stary: None, krabicky: &krabicky }).unwrap()
        };
        let v = citaj();
        assert!(v.nove == 0 && v.bez_kluca.contains(&s.pseudonym));
        let z_karty = hl::KlucKrabicky::zo_suboru(&karta.join(hl::kluc::SUBOR_KLUCA)).unwrap().unwrap();
        assert_eq!(kluce_pc::uloz(&kluce, &z_karty), Ok(kluce_pc::Ulozenie::Novy));
        let v = citaj();
        assert_eq!((v.nove, v.kriticke, v.opakovane, v.smeti), (prijate.len() - 1, 1, 1, 0), "{v:?}");
        assert!(v.nizsie.is_empty() && v.bez_kluca.is_empty(), "{v:?}");
        let den = merania.join(&rel).with_file_name("HLASENIA_2026-12-24.txt");
        let citatelne = std::fs::read_to_string(den).unwrap();
        for t in suhrn.iter().chain(&kriticka) {
            assert_eq!(citatelne.matches(t.trim_end()).count(), 1, "{t}");
        }
        assert_eq!(citaj(), pc::VysledokPc::default());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H499:** správa, ktorá sa už odosiela, ostáva prvá (ani kritická, ani plná fronta ju nepredbehne) a pri
    /// opakovaní má presne ten istý riadok – čísla správ tak odchádzajú po poradí.
    #[test]
    fn h499_zacata_sprava_ostava_prva() {
        let mut p = Planovac::novy(Pravidla::default(), 0);
        p.zarad(Druh::Suhrn, vec!["s1".into(), "s2".into()]);
        let c = p.vezmi(0).unwrap();
        assert_eq!((c.text.as_str(), &c.riadok), ("s1", &None));
        p.zarad(Druh::Kriticke, vec!["k1".into()]);
        p.zostavena("riadok s1");
        p.zlyhalo(0);
        assert!(p.vezmi(OPAKOVANIE_S - 1).is_none());
        for i in 0..40 {
            p.zarad(Druh::Problem, vec![format!("p{i}")]);
        }
        assert_eq!(p.vo_fronte(), FRONTA_NAJVIAC);
        let c = p.vezmi(OPAKOVANIE_S).unwrap();
        assert_eq!((c.text.as_str(), c.riadok.as_deref()), ("s1", Some("riadok s1")));
        p.odoslane();
        let c = p.vezmi(OPAKOVANIE_S).unwrap();
        assert!(c.text.starts_with('p') && c.riadok.is_none(), "{c:?}");
        // riadok sa priradí len správe, ktorá sa odosiela
        let mut p = Planovac::novy(Pravidla::default(), 0);
        p.zarad(Druh::Kriticke, vec!["k".into()]);
        p.zostavena("cudzí");
        assert_eq!(p.na_odoslanie(0).unwrap().riadok, None);
    }

    /// **H360, H364:** filmy z riadkov prehrávača – len technické hodnoty (meno súboru nikdy), prepnutia zvuku, ‰,
    /// výsledok; začiatok len na hodinu (len na kľúči), trvanie po 10 min; opakované zlyhanie (3× za 30 min) raz.
    #[test]
    fn h360_filmy_a_sukromie() {
        let mut f = Filmy::default();
        let start = "TV FILM verzia=1 subor=Tajny.film.2019.mkv kontajner=mkv tok=HEVC video=3840x2160 fps=23.976 \
                     dekoder=meson-vdec rezim=3840x2160@60 ciel=0,0,3840x2160 monotonne=nie zvuk=eac3";
        assert_eq!(f.riadok(start, "2026-12-24 20:00", 0), (None, None));
        f.riadok("FILM_REZIM obnova=23.976 rezim=3840x2160 fps=23.976 volba=podla_filmu (H351)", "x", 1);
        f.riadok("FILM_ZVUK_VOLBA udalost=prepni stopa=2/3 jazyk=cze kodek=ac3 kanaly=6", "x", 2);
        f.riadok("FILM_ZVUK_VOLBA udalost=start stopa=1/3", "x", 2);
        f.riadok(
            "FILM_PLYNULOST obnova=23.976 dovod=podla_filmu zobrazenych=998 vynechanych=2 odlozenych=5 \
                  vynechanych_promile=2.0 (H351)",
            "x",
            3,
        );
        let (r, k) = f.riadok("FILM_VYSLEDOK cas_s=5400.0 stav=ok", "x", 5400 + 290);
        let r = r.unwrap();
        assert_eq!(
            r,
            "film 2026-12-24 20 kodek=hevc rozlisenie=3840x2160 fps=23.976 obnova=23.976 vynechanych_promile=2 \
             prepnutia_zvuku=1 trvanie_min=90 vysledok=ok"
        );
        assert!(k.is_none() && !r.contains("Tajny") && !r.contains("mkv"));
        assert!(!r.contains("20:00"), "H364: bez minúty začiatku");
        // podvrhnuté pole v mene súboru neprejde (posledné pole je pravé, tvar sa overí)
        f.riadok(
            "FILM verzia=1 subor=x tok=<script> video=1920x1080 tok=H264 fps=25",
            "2026-12-24 21:07",
            6000,
        );
        let (r, _) = f.riadok("FILM_CHYBA dekodér neodpovedá", "x", 6100);
        assert_eq!(
            r.unwrap(),
            "film 2026-12-24 21 kodek=h264 rozlisenie=1920x1080 fps=25 obnova=- vynechanych_promile=- \
             prepnutia_zvuku=0 trvanie_min=0 vysledok=chyba"
        );
        // H364: trvanie po 10 min (najbližší násobok)
        assert_eq!([0, 299, 300, 599, 899, 900, 5400].map(trvanie_po_10_min), [0, 0, 10, 10, 10, 20, 90]);
        // opakované zlyhanie – tretia chyba za 30 min, raz
        assert_eq!(f.riadok("FILM_CHYBA x", "x", 6200).1, None);
        assert_eq!(f.riadok("FILM_CHYBA x", "x", 6300).1, Some("opakovane_zlyhanie_prehravania"));
        assert_eq!(f.riadok("FILM_CHYBA x", "x", 6400).1, None, "raz za okno");
        // hodiny
        let mut h = Hodiny::default();
        assert_eq!(h.teploty("2026-12-24 20", Some(60.0), Some(64.0), || "1000".into()), None);
        assert_eq!(h.teploty("2026-12-24 20", Some(70.5), None, || "1000".into()), None);
        assert_eq!(
            h.teploty("2026-12-24 21", Some(50.0), Some(55.0), || "100".into()).unwrap(),
            "hod 2026-12-24 20 cip=60.0-70.5 ddr=64.0-64.0 linka=100"
        );
    }

    /// **H360:** súhrn ≤ 3 × 4 KiB, len technické údaje, zhrnutie podrobného merania a riadky od posledného
    /// súhrnu; kritická správa jedna časť; šifrovanie každej časti ≤ 4 096 B.
    #[test]
    fn h360_texty_hlaseni() {
        let mut s = skrinka();
        for h in 0..24 {
            s.pridaj_podrobne(format!("hod 2026-12-24 {h:02} cip=55.0-71.2 ddr=60.1-74.9 linka=1000"));
        }
        for i in 0..30 {
            s.pridaj_podrobne(format!(
                "film 2026-12-24 {:02}:{:02} kodek=hevc rozlisenie=3840x2160 fps=23.976 obnova=60 \
                 vynechanych_promile={i}.0 prepnutia_zvuku=1 trvanie_s=600 vysledok={}",
                i / 2,
                i % 60,
                if i == 3 { "chyba" } else { "ok" }
            ));
        }
        for i in 0..20 {
            s.pridaj_riadok(cs::cisti(&format!(
                "2026-12-24 10:{:02}:00 CHYBA {i} titul=Tajny „Film“ 192.168.1.5",
                i % 60
            )));
        }
        let st = StavSuhrnu { interval_dni: 1, den_od_prveho: 0, podrobne: true, ..StavSuhrnu::default() };
        let t = texty_suhrnu(&s, "a1b2c3d4", "2026-12-24 23:00:00", st);
        assert!(!t.is_empty() && t.len() <= hl::NAJVIAC_CASTI, "{}", t.len());
        let vsetko = t.join("\n");
        assert!(
            !vsetko.contains("vynechane=") && !vsetko.contains("skratene="),
            "všetko sa zmestí: {vsetko}"
        );
        assert_eq!(vsetko.matches(" CHYBA ").count(), 20);
        for z in ["Tajny", "Film", "192.168"] {
            assert!(!vsetko.contains(z), "{z}");
        }
        assert!(vsetko.contains("druh=suhrn") && vsetko.contains("pseudonym=0123456789abcdef"));
        assert!(vsetko.contains("filmy n=30 ok=29 chyba=1 vynechanych_promile_max=29.0 prepnutia_zvuku=30"));
        // H364: filmy bez dátumu a času začiatku, trvanie po 10 min (aj zo starého riadku `trvanie_s=`), najviac 20
        assert!(!vsetko.contains("filmy 2026") && !vsetko.contains("film 2026"), "{vsetko}");
        assert!(!vsetko.contains("trvanie_s=") && !vsetko.contains(" 07:07"));
        assert!(vsetko.contains(
            "film kodek=hevc rozlisenie=3840x2160 fps=23.976 obnova=60 vynechanych_promile=0.0 prepnutia_zvuku=1 \
             trvanie_min=10 vysledok=ok"
        ));
        assert_eq!(vsetko.matches("\nfilm kodek=").count(), FILMOV_V_SUHRNE);
        assert!(vsetko.contains("teploty_hod 2026-12-24 00=55-71/60-75"), "{vsetko}");
        assert!(vsetko.contains("linka_hod 2026-12-24 1000:24"));
        assert!(vsetko.contains("den=2026-12-24"));
        for c in &t {
            assert!(c.len() <= hl::NAJVIAC_TEXT_B);
            let z = kluc_skusky().zasifruj(&[7; 16], 1, c).unwrap();
            assert!(z.len() <= hl::NAJVIAC_SPRAVA_B);
        }
        // veľa chýb v dennom súhrne: ≤ 3 správy, prednosť chyby, filmy a zvyšok len počtom; súkromie aj tak
        for i in 20..200 {
            s.pridaj_riadok(cs::cisti(&format!(
                "2026-12-24 10:{:02}:00 CHYBA {i} titul=Tajny „Film“ 192.168.1.5",
                i % 60
            )));
        }
        let t = texty_suhrnu(&s, "a1b2c3d4", "2026-12-24 23:00:00", st);
        assert!(t.len() <= hl::NAJVIAC_CASTI, "{}", t.len());
        let vsetko = t.join("\n");
        for z in ["Tajny", "Film", "192.168", "skratene="] {
            assert!(!vsetko.contains(z), "{z}");
        }
        assert!(
            vsetko.contains("CHYBA 0 ") && vsetko.contains("CHYBA 199 "),
            "prvá aj posledná chyba: {vsetko}"
        );
        assert!(vsetko.contains("filmy n=30 ") && vsetko.contains("riadkov, sú na karte"), "{vsetko}");
        // po súhrne – len novšie riadky a podrobné od posledného súhrnu
        s.posledny_suhrn = 1_798_070_400 + 12 * 3600; // 2026-12-24 12:00
        let st = StavSuhrnu { od: s.posledny_suhrn, ..st };
        let t = texty_suhrnu(&s, "b", "c", st).join("\n");
        assert!(t.contains("teploty_hod 2026-12-24 12=") && !t.contains(" 11=55"), "{t}");
        assert!(!t.contains("[riadky]"), "riadky sú z 10:xx – pred súhrnom");
        // kritická
        let k = vec![Kriticka {
            druh: "pad_klica",
            popis: cs::cisti("pád „Film“ /media/x.mkv"),
            cas: "2026-12-24 20:00:00".into(),
        }];
        let t = text_kritickej(&s, "c1", "2026-12-24 20:01:00", &k, 2);
        assert_eq!(t.len(), 1);
        assert!(t[0].contains("druh=kriticke") && t[0].contains("udalost=pad_klica cas=2026-12-24_20:00:00"));
        assert!(
            t[0].contains("kriticke_nad_limit=2") && !t[0].contains("Film") && !t[0].contains("/media"),
            "{}",
            t[0]
        );
    }

    /// **H398:** rozvrh v čase (krok 1 h, bez posunu) – súhrny v dni 0–13, potom 20, 27, 34, 41 (týždenne do 42.
    /// dňa), potom 71, 101 (raz za 30 dní); po kritickej v deň 50 denne dni 50–56 a potom späť mesačne (86, 116).
    #[test]
    fn h398_rozvrh_suhrnov_v_case() {
        let d0 = 1_798_070_400u64; // 2026-12-24 00:00 UTC – prvý štart
        let simuluj = |kriticka_den: Option<u64>| -> Vec<u64> {
            let mut p = Planovac::novy(Pravidla::default(), 0);
            let (mut posledny, mut dni) = (0u64, Vec::new());
            for hod in 0..130 * 24u64 {
                let unix = d0 + hod * 3600;
                let den = hod / 24;
                let kriticka = kriticka_den
                    .filter(|&k| den >= k)
                    .map(|k| cs::datum_a_cas(d0 + k * 86_400).0)
                    .unwrap_or_default();
                let v = Vstup {
                    mono: PRVY_SUHRN_PO_S + hod * 3600,
                    unix,
                    film: false,
                    posledny_suhrn: posledny,
                    prvy_start: "2026-12-24",
                    posledna_kriticka: &kriticka,
                };
                if p.suhrn_splatny(&v, 0) {
                    posledny = unix;
                    dni.push(den);
                }
            }
            dni
        };
        let mut cakane: Vec<u64> = (0..14).collect();
        cakane.extend([20, 27, 34, 41, 71, 101]);
        assert_eq!(simuluj(None), cakane);
        let mut cakane: Vec<u64> = (0..14).collect();
        cakane.extend([20, 27, 34, 41]);
        cakane.extend(50..57);
        cakane.extend([86, 116]);
        assert_eq!(simuluj(Some(50)), cakane);
    }

    /// Čierna skrinka za `dni` dní pred `teraz` (počítadlá každého dňa) a `n` dôležitých riadkov rovnomerne od `od`
    /// do `teraz` – každý `kazdy`-ty s prednosťou (chyby, pády, teplo, reštarty, vypnutia), ostatné bežné značky;
    /// všetky so súkromnými údajmi, ktoré filter musí zmazať.
    fn skrinka_obdobia(teraz: u64, dni: u64, od: u64, n: u64, kazdy: u64) -> Skrinka {
        let mut s = skrinka();
        s.dni.clear();
        for d in (0..=dni).rev() {
            let datum = cs::datum_a_cas(teraz - d * 86_400).0;
            s.teplota(55.0 + (d % 9) as f64, 60.0, &datum);
            s.teplota(70.0 + (d % 5) as f64, 60.0, &datum);
            let den = s.den(&datum);
            den.pridaj("starty", 1 + d % 3);
            den.pridaj("aktualizacia.nic", 1);
            den.pridaj("chyba_prehravaca.hevc.3840_2160", d % 2);
        }
        let prednostne = [
            "CHYBA dekodér neodpovedá kodek=hevc titul=Tajny",
            "PAD_PREDOSLEHO_STARTU panika jadra „Film“",
            "TEPLO_POISTKA teplota=91.0 pozastavené (H353) ssid=MojaSiet",
            "riadený reštart krabičky (H196): aktualizácia 192.168.1.5",
            "VYPNUTIE tlačidlo napájania (H376) /media/Tajny.mkv",
        ];
        let ostatne = [
            "START_FAZA faza=domov_pripraveny od_jadra_ms=12345 slucka_ms=67 (H373) titul=Tajny 192.168.1.5",
            "SIET_LINKA hore rychlost=1000 duplex=plny (H359) ssid=MojaSiet brana=192.168.1.1",
            "START_OBRAZ prevzatie rezim=3840x2160@60 ciernych=2 (H378) server=http://s3.example.org/x",
        ];
        for i in 0..n {
            let t = od + 3600 + i * (teraz - od - 7200) / n.max(1);
            let r = if i % kazdy == 0 {
                format!("{} #{i}", prednostne[(i / kazdy) as usize % prednostne.len()])
            } else {
                format!("{} #{i}", ostatne[i as usize % ostatne.len()])
            };
            s.pridaj_riadok(format!("{} {}", cs::datum_a_cas(t).1, cs::cisti(&r)));
        }
        s.posledny_suhrn = od;
        s
    }

    /// Spoločné kontroly súhrnu: počet a veľkosť správ (aj zašifrovaných), súkromie, riadky `cast=i/n`.
    fn over_spravy(t: &[String], najviac: usize, pseudonym: &str) -> String {
        assert!(!t.is_empty() && t.len() <= najviac, "{} správ", t.len());
        for (i, c) in t.iter().enumerate() {
            assert!(c.len() <= hl::NAJVIAC_TEXT_B, "{}", c.len());
            assert!(c.contains(&format!("cast={}/{}\n", i + 1, t.len())));
            assert!(c.contains(&format!("\npseudonym={pseudonym}\n")));
            let z = kluc_skusky().zasifruj(&[i as u8; 16], 1, c).unwrap();
            assert!(z.len() <= hl::NAJVIAC_SPRAVA_B, "zašifrovaná {} B", z.len());
        }
        let vsetko = t.join("\n");
        for z in ["Tajny", "Film", "192.168", "MojaSiet", "example.org", "/media", ".mkv", "skratene="] {
            assert!(!vsetko.contains(z), "{z}: {vsetko}");
        }
        vsetko
    }

    /// **H398:** mesačný súhrn po 30 dňoch s 1000 dôležitými riadkami – ≤ 8 správ po ≤ 4 KiB (aj zašifrované),
    /// počítadlá všetkých 31 dní, všetky riadky s prednosťou (chyby, pády, teplo, reštarty, vypnutia), z ostatných
    /// prvý aj posledný a zvyšok len počtom („vynechaných N riadkov, sú na karte“) – spolu presne 1000.
    #[test]
    fn h398_mesacny_suhrn_1000_riadkov() {
        let teraz = 1_798_070_400 + 71 * 86_400 + 10 * 3600; // deň 71
        let od = teraz - 30 * 86_400; // mesačný súhrn v deň 41
        let s = skrinka_obdobia(teraz, 40, od, 1000, 25);
        assert_eq!((s.riadky.len(), s.dni.len()), (cs::RIADKOV, cs::DNI));
        let casti = casti_suhrnu(30, od, teraz, &s);
        assert_eq!(casti, hl::NAJVIAC_CASTI_DLHY);
        let st = StavSuhrnu { interval_dni: 30, den_od_prveho: 71, od, casti, ..StavSuhrnu::default() };
        let t = texty_suhrnu(&s, "a1b2c3d4", &cs::datum_a_cas(teraz).1, st);
        let vsetko = over_spravy(&t, hl::NAJVIAC_CASTI_DLHY, &s.pseudonym);
        assert!(t.len() >= 6, "mesiac využije viac správ: {}", t.len());
        // počítadlá všetkých dní od posledného súhrnu (31 kalendárnych dní – deň súhrnu aj dnešok)
        assert!(vsetko.contains("[dni] 31\n"), "{vsetko}");
        for d in 0..=30u64 {
            assert!(vsetko.contains(&format!("den={} ", cs::datum_a_cas(teraz - d * 86_400).0)), "deň −{d}");
        }
        assert!(vsetko.contains("[riadky] 1000 od posledného súhrnu"));
        // všetkých 40 riadkov s prednosťou
        for i in (0..1000).step_by(25) {
            assert!(vsetko.contains(&format!(" #{i}\n")), "prednostný #{i}");
        }
        // z ostatných prvý aj posledný (začiatok a koniec obdobia)
        assert!(vsetko.contains(" #1\n") && vsetko.contains(" #999\n"));
        // vynechané len počtom; zahrnuté + vynechané = 1000
        let zahrnute = (0..1000).filter(|i| vsetko.contains(&format!(" #{i}\n"))).count();
        let vyn = 1000 - zahrnute;
        assert!(
            vyn > 0 && vsetko.contains(&format!("vynechaných {vyn} riadkov, sú na karte")),
            "{vyn}: {vsetko}"
        );
        assert!(vsetko.contains(&format!("vynechane={vyn} prednostne=0 ostatne={vyn} filmy=0")), "{vsetko}");
        assert!(vsetko.contains("druhy=") && vsetko.contains("start_faza:"));
        // poradie v texte chronologické
        let cisla: Vec<usize> =
            vsetko.lines().filter_map(|r| r.rsplit_once(" #").and_then(|(_, c)| c.parse().ok())).collect();
        assert!(cisla.windows(2).all(|w| w[0] < w[1]), "{cisla:?}");
        // samé chyby (1000 s prednosťou) – zmestí sa začiatok aj koniec, zvyšok počtom
        let s = skrinka_obdobia(teraz, 40, od, 1000, 1);
        let t = texty_suhrnu(&s, "a", &cs::datum_a_cas(teraz).1, st);
        let vsetko = over_spravy(&t, hl::NAJVIAC_CASTI_DLHY, &s.pseudonym);
        assert!(vsetko.contains(" #0\n") && vsetko.contains(" #999\n") && vsetko.contains("prednostne="));
        assert!(vsetko.contains("[dni] 31\n"));
    }

    /// **H398:** denný súhrn ostane ≤ 3 správy aj pri 1000 riadkoch za deň (prednosť chyby, počítadlá aspoň 7 dní);
    /// týždenný, mesačný a denný po dlhšom čase bez súhrnu najviac 8; prvý súhrn podľa dní v čiernej skrinke.
    #[test]
    fn h398_denny_suhrn_najviac_3() {
        let teraz = 1_798_070_400 + 5 * 86_400 + 20 * 3600;
        let od = teraz - 86_400 - 3600; // včera (+ posun)
        let s = skrinka_obdobia(teraz, 40, od, 1000, 40);
        assert_eq!(casti_suhrnu(1, od, teraz, &s), hl::NAJVIAC_CASTI);
        assert_eq!(
            casti_suhrnu(1, teraz - 26 * 3600 - 4 * 3600, teraz, &s),
            hl::NAJVIAC_CASTI,
            "posun + film"
        );
        assert_eq!(
            casti_suhrnu(1, teraz - 3 * 86_400, teraz, &s),
            hl::NAJVIAC_CASTI_DLHY,
            "3 dni bez súhrnu"
        );
        assert_eq!(casti_suhrnu(7, teraz - 7 * 86_400, teraz, &s), hl::NAJVIAC_CASTI_DLHY);
        assert_eq!(casti_suhrnu(30, teraz - 30 * 86_400, teraz, &s), hl::NAJVIAC_CASTI_DLHY);
        assert_eq!(casti_suhrnu(1, 0, teraz, &s), hl::NAJVIAC_CASTI_DLHY, "prvý súhrn po 40 dňoch v skrinke");
        assert_eq!(casti_suhrnu(1, 0, teraz, &skrinka_obdobia(teraz, 1, od, 0, 1)), hl::NAJVIAC_CASTI);
        let st = StavSuhrnu {
            interval_dni: 1,
            den_od_prveho: 5,
            od,
            casti: casti_suhrnu(1, od, teraz, &s),
            ..StavSuhrnu::default()
        };
        let t = texty_suhrnu(&s, "a1b2c3d4", &cs::datum_a_cas(teraz).1, st);
        let vsetko = over_spravy(&t, hl::NAJVIAC_CASTI, &s.pseudonym);
        assert!(vsetko.contains("[dni] 7\n"), "aspoň 7 dní počítadiel: {vsetko}");
        for i in (0..1000).step_by(40) {
            assert!(vsetko.contains(&format!(" #{i}\n")), "prednostný #{i}");
        }
        assert!(vsetko.contains("riadkov, sú na karte"));
        // bez nastavenia počtu správ (0) tiež najviac 3
        let t = texty_suhrnu(&s, "b", "c", StavSuhrnu { casti: 0, ..st });
        assert!(t.len() <= hl::NAJVIAC_CASTI);
    }

    /// **H398:** filter súkromia na každý riadok súhrnu – aj na riadok načítaný z karty bez filtra (obrana do
    /// hĺbky); na riadku, ktorý filtrom už prešiel, sa nič nezmení (ani dĺžka – najviac 240 znakov za pečiatkou).
    #[test]
    fn h398_cisti_kazdy_riadok() {
        let spinave = [
            "CHYBA prehrávania titul=Tajny „Film“ http://iptv.example.org/x 192.168.1.5 ssid=MojaSiet",
            "VYPNUTIE /media/Tajny.film.mkv fe80::1%eth0 aa:bb:cc:dd:ee:ff 'Stanica' obec=Mesto",
            &format!("START_FAZA {}", "dlhé slovo ".repeat(40)),
        ];
        for r in spinave {
            let raz = format!("2026-12-24 10:00:00 {}", cs::cisti(r));
            assert_eq!(cisti_riadok(&raz), raz, "nič sa nezmení: {raz}");
            assert_eq!(cisti_riadok(&format!("2026-12-24 10:00:00 {r}")), raz, "z karty bez filtra");
        }
        assert_eq!(cisti_riadok("bez pečiatky 10.0.0.1"), "bez pečiatky ‹ip›");
        // riadok podvrhnutý do súboru na karte (bez filtra) do súhrnu nejde so súkromnými údajmi
        let mut s = skrinka();
        s.riadky.push_back(format!("2026-12-24 10:00:00 {}", spinave[0]));
        s.riadky.push_back(format!("2026-12-24 11:00:00 {}", spinave[1]));
        let t = texty_suhrnu(&s, "a", "2026-12-24 12:00:00", StavSuhrnu::default());
        let vsetko = over_spravy(&t, hl::NAJVIAC_CASTI, &s.pseudonym);
        for z in ["iptv", "fe80", "aa:bb", "Stanica", "Mesto"] {
            assert!(!vsetko.contains(z), "{z}: {vsetko}");
        }
        assert!(vsetko.contains("2026-12-24 10:00:00 CHYBA prehrávania titul=‹skryté›"), "{vsetko}");
    }

    /// **H398:** neodoslaný súhrn (bez siete) – ďalší súhrn ho nahradí a pokryje aj jeho obdobie; po odoslaní
    /// poslednej časti a po vypnutí súhlasu sa obdobie ráta od posledného súhrnu.
    #[test]
    fn h398_obdobie_neodoslaneho_suhrnu() {
        let mut p = Planovac::novy(Pravidla::default(), 0);
        assert_eq!(p.od_suhrnu(500), 500);
        p.zarad_suhrn(vec!["s1a".into(), "s1b".into()], 500);
        assert_eq!(p.od_suhrnu(600), 500, "bez siete – ďalší začne od neodoslaného");
        let od = p.od_suhrnu(600);
        p.zarad_suhrn(vec!["s2a".into(), "s2b".into()], od);
        assert_eq!(p.vo_fronte(), 2, "nahradil starý");
        p.odoslane();
        assert_eq!(p.od_suhrnu(700), 500, "ešte nie celý");
        p.odoslane();
        assert_eq!(p.od_suhrnu(700), 700, "celý odoslaný – od posledného");
        p.zarad_suhrn(vec!["s3".into()], 700);
        p.zarad(Druh::Kriticke, vec!["k".into()]);
        p.odoslane();
        assert_eq!(p.od_suhrnu(800), 700, "odoslaná len kritická");
        p.odoslane();
        assert_eq!(p.od_suhrnu(800), 800);
        p.zarad_suhrn(vec!["s4".into()], 800);
        p.zahod();
        assert_eq!(p.od_suhrnu(900), 900);
    }

    /// **H398:** bez súhlasu nič – bez voľby na krabičke súhlas nie je a vlákno frontu zahodí (ani 8-dielny súhrn,
    /// ani kritické nečakajú).
    #[test]
    fn h398_bez_suhlasu_nic() {
        assert_eq!(volba_na_krabicke(None), None);
        assert!(!suhlas(), "bez voľby na krabičke nie");
        let mut p = Planovac::novy(Pravidla::default(), 0);
        p.zarad_suhrn((0..hl::NAJVIAC_CASTI_DLHY).map(|i| format!("s{i}")).collect(), 0);
        p.pridaj_kriticku(Kriticka { druh: "pad_klica", popis: "x".into(), cas: "c".into() });
        assert!(p.caka());
        p.zahod();
        assert!(!p.caka() && p.na_odoslanie(0).is_none() && p.vo_fronte() == 0);
    }

    /// **H360:** nastavenia na diaľku – len novšie ako uložené (staršie podpísané sa nedajú prehrať znova).
    #[test]
    fn h360_prijatie_nastaveni() {
        let n = |cas| NastaveniaKanala { cas, ..NastaveniaKanala::default() };
        assert_eq!(prijmi(None, n(5)), Prijatie::Nove(n(5)));
        assert_eq!(prijmi(Some(&n(5)), n(6)), Prijatie::Nove(n(6)));
        assert_eq!(prijmi(Some(&n(5)), n(5)), Prijatie::Rovnake);
        assert_eq!(prijmi(Some(&n(5)), n(4)), Prijatie::Starsie);
        assert_eq!(dni_medzi("2026-12-24", "2027-01-07"), Some(14));
        assert_eq!(dni_medzi("", "2027-01-07"), None);
    }

    /// **H360:** bez zapnutia (iný režim než používateľ, alebo pred rozhodnutím) nič – žiadna fronta, žiadne riadky.
    #[test]
    fn h360_nic_bez_rezimu_pouzivatela() {
        // globálny stav v skúške nie je zapnutý (zapni(false, …) nič nezapne)
        zapni(false, None, None);
        assert!(!AKTIVNE.load(Ordering::Relaxed));
        riadok_dennika("TV (A8): Domov skončil n=1");
        kriticka("pad_klica", "x");
        teploty(Some(90.0), Some(95.0));
        assert!(STAV.lock().unwrap().is_none(), "nič sa nezbiera");
        assert!(s_globalnym(|g| g.planovac.caka()).is_none());
    }

    /// **H364:** nový riadok filmu (len hodina, `trvanie_min=`) v súhrne – bez dátumu a hodiny, trvanie po 10 min;
    /// výber „od posledného súhrnu“ ide po hodinách.
    #[test]
    fn h364_filmy_bez_casu_v_suhrne() {
        let mut p = VecDeque::new();
        p.push_back(
            "film 2026-12-24 20 kodek=hevc rozlisenie=3840x2160 fps=25 obnova=50 vynechanych_promile=1 \
                     prepnutia_zvuku=0 trvanie_min=90 vysledok=ok"
                .to_string(),
        );
        p.push_back(
            "film 2026-12-24 22 kodek=h264 rozlisenie=1920x1080 fps=25 obnova=50 vynechanych_promile=- \
                     prepnutia_zvuku=2 trvanie_min=40 vysledok=chyba"
                .to_string(),
        );
        let z = zhrnutie_podrobneho(&p, "").join("\n");
        assert_eq!(
            z,
            "filmy n=2 ok=1 chyba=1 vynechanych_promile_max=1.0 prepnutia_zvuku=2\n\
             film kodek=hevc rozlisenie=3840x2160 fps=25 obnova=50 vynechanych_promile=1 prepnutia_zvuku=0 \
             trvanie_min=90 vysledok=ok\n\
             film kodek=h264 rozlisenie=1920x1080 fps=25 obnova=50 vynechanych_promile=- prepnutia_zvuku=2 \
             trvanie_min=40 vysledok=chyba"
        );
        let z = zhrnutie_podrobneho(&p, "2026-12-24 21:30:00").join("\n");
        assert!(z.starts_with("filmy n=1 ") && z.contains("kodek=h264") && !z.contains("kodek=hevc"), "{z}");
    }

    fn odpoved(id: u64, volba: &str) -> Vec<String> {
        vec![crate::otazka::riadok_odpovede(id, volba)]
    }

    /// **H364:** otázka pri prvom štarte – raz (najskôr 20 s po štarte, mimo filmu), odpoveď nie: panel sa zavrie,
    /// pamäť súhlasu preč, nič neodchádza; v tomto behu už nikdy; pri ďalšom štarte už nie (odpovedané).
    #[test]
    #[cfg(target_pointer_width = "64")] // nastavenia_tv je len 64-bitový (Domov)
    fn h364_otazka_raz_a_nie() {
        let id = 2_200_000_001;
        let mut o = OtazkaSuhlasu::nova(crate::nastavenia_tv::opytat_sa_na_hlasenia(None, Some(true)), id);
        assert_eq!(o.krok(5.0, true, false, &[]), AkcieOtazky::default(), "najskôr 20 s po štarte");
        assert_eq!(o.krok(30.0, false, false, &[]), AkcieOtazky::default(), "počas filmu nie");
        let a = o.krok(31.0, true, false, &[]);
        assert_eq!(a.ukaz.as_deref(), Some(format!("OTAZKA id={id} druh={DRUH_OTAZKY}").as_str()));
        assert!(o.ukazana() && a.dennik.len() == 1);
        assert_eq!(o.krok(40.0, true, false, &[]), AkcieOtazky::default(), "už ukázaná – nič nové");
        assert!(o.krok(91.0, true, false, &[]).ukaz.is_some(), "po 60 s znova (Domov ju mohol stratiť)");
        // odpoveď iného panelu nič
        assert_eq!(o.krok(92.0, true, false, &odpoved(7, VOLBA_NIE)), AkcieOtazky::default());
        let a = o.krok(93.0, true, false, &odpoved(id, VOLBA_NIE));
        assert_eq!(a.zavri, Some(crate::otazka::riadok_zavri(id)));
        assert!(a.zabudni_suhlas && a.ukaz.is_none());
        assert!(a.dennik[0].contains("odpoved=nie"), "{:?}", a.dennik);
        for t in [200.0, 10_000.0] {
            assert_eq!(o.krok(t, true, false, &[]), AkcieOtazky::default(), "otázka len raz");
        }
        // Nie → uložené `hlasenia_von=nie` → nič neodchádza a pri ďalšom štarte sa už nepýta
        let ulozene = volba_suhlasu(DRUH_OTAZKY, VOLBA_NIE);
        assert!(!crate::nastavenia_tv::hlasenia_von(ulozene));
        assert!(!crate::nastavenia_tv::opytat_sa_na_hlasenia(ulozene, Some(true)));
    }

    /// **H364:** áno – súhlas platí hneď (pamäť súhlasu preč, voľba na karte áno); pri ďalšom štarte sa nepýta.
    #[test]
    #[cfg(target_pointer_width = "64")] // nastavenia_tv je len 64-bitový (Domov)
    fn h364_ano_plati_hned() {
        let id = 2_200_000_001;
        let mut o = OtazkaSuhlasu::nova(true, id);
        assert!(o.krok(20.0, true, false, &[]).ukaz.is_some());
        let a = o.krok(25.0, true, false, &odpoved(id, VOLBA_ANO));
        assert!(a.zabudni_suhlas && a.zavri.is_some() && a.dennik[0].contains("odpoved=ano"));
        let ulozene = volba_suhlasu(DRUH_OTAZKY, VOLBA_ANO);
        assert_eq!(ulozene, Some(true));
        assert!(crate::nastavenia_tv::hlasenia_von(ulozene), "súhlas platí");
        assert!(!crate::nastavenia_tv::opytat_sa_na_hlasenia(ulozene, Some(true)), "ďalší štart bez otázky");
    }

    /// **H364:** Späť nič neuloží – panel sa zavrie, v tomto behu už nie, pri ďalšom štarte znova.
    #[test]
    #[cfg(target_pointer_width = "64")] // nastavenia_tv je len 64-bitový (Domov)
    fn h364_spat_znova_pri_dalsom_starte() {
        let id = 2_200_000_001;
        let mut o = OtazkaSuhlasu::nova(true, id);
        assert!(o.krok(20.0, true, false, &[]).ukaz.is_some());
        let a = o.krok(21.0, true, false, &odpoved(id, crate::otazka::SPAT));
        assert!(a.zavri.is_some() && !a.zabudni_suhlas, "{a:?}");
        assert!(a.dennik[0].contains("ďalšom štarte"));
        assert_eq!(o.krok(500.0, true, false, &[]), AkcieOtazky::default(), "v tomto behu už nie");
        assert_eq!(volba_suhlasu(DRUH_OTAZKY, crate::otazka::SPAT), None, "nič sa neuloží");
        // ďalší štart: na krabičke stále nič → otázka znova
        assert!(crate::nastavenia_tv::opytat_sa_na_hlasenia(None, Some(true)));
        let mut o = OtazkaSuhlasu::nova(true, id);
        assert!(o.krok(20.0, true, false, &[]).ukaz.is_some());
    }

    /// **H364:** `hlasenia_von=nie` alebo bez riadku zo Zapisovača – žiadna otázka a nič sa neposiela.
    #[test]
    #[cfg(target_pointer_width = "64")] // nastavenia_tv je len 64-bitový (Domov)
    fn h364_bez_zapisovaca_ziadna_otazka() {
        for zapisovac in [Some(false), None] {
            let mut o = OtazkaSuhlasu::nova(crate::nastavenia_tv::opytat_sa_na_hlasenia(None, zapisovac), 1);
            for t in [0.0, 20.0, 100.0, 1000.0] {
                assert_eq!(o.krok(t, true, false, &odpoved(1, VOLBA_ANO)), AkcieOtazky::default());
            }
            assert!(!crate::nastavenia_tv::hlasenia_von(None), "nič sa neposiela");
        }
    }

    /// **H443:** poradie pri prvom štarte – KLÍČ štartuje (0 s), Domov nakreslí prvý obraz (napr. 7,4 s), otázka príde
    /// 2 s po ňom (9,4 s), nie až 20 s po štarte; počas čakania sa slučka budí načas a bez otázky vôbec nie.
    #[test]
    fn h443_otazka_2_s_po_prvom_obraze_domova() {
        let id = 2_200_000_001;
        let mut o = OtazkaSuhlasu::nova(true, id);
        // Domov sa ešte spúšťa: nič, dozor po 0,25 s (riadok prvého obrazu sa prečíta načas)
        assert_eq!(o.krok(3.0, false, false, &[]), AkcieOtazky::default());
        assert_eq!(o.cakat_najviac_s(3.0), Some(OTAZKA_DOZOR_S));
        assert_eq!(
            o.cakat_najviac_s(19.9).map(|s| (s * 10.0).round()),
            Some(1.0),
            "dozor najviac do poistky"
        );
        // Domov beží, ale prvý obraz ešte nie – nič (bez riadku prvého obrazu by to bolo až po 20 s)
        assert_eq!(o.krok(6.0, true, false, &[]), AkcieOtazky::default());
        o.domov_nakresleny(7.4);
        assert_eq!(o.cakat_najviac_s(7.4).map(|s| (s * 10.0).round()), Some(20.0), "prebudiť sa o 2 s");
        assert_eq!(
            o.krok(8.0, true, false, &[]),
            AkcieOtazky::default(),
            "1. a 2. sekunda po obraze – ešte nie"
        );
        assert_eq!(o.krok(9.3, true, false, &[]), AkcieOtazky::default());
        let a = o.krok(9.4, true, false, &[]);
        assert_eq!(a.ukaz.as_deref(), Some(format!("OTAZKA id={id} druh={DRUH_OTAZKY}").as_str()));
        assert!(a.dennik[0].contains("po_s=9.4 po_obraze_domova_s=2.0"), "{:?}", a.dennik);
        assert_eq!(o.cakat_najviac_s(9.4), None, "ukázaná – slučka sa kvôli nej nebudí");
        // význam súhlasu bez zmeny: predvolené nie, odpoveď nie zavrie panel a uloží sa (Domov)
        let a = o.krok(12.0, true, false, &odpoved(id, VOLBA_NIE));
        assert!(a.zavri.is_some() && a.zabudni_suhlas && a.dennik[0].contains("odpoved=nie"));
        o.domov_nakresleny(50.0);
        assert_eq!(o.krok(60.0, true, false, &[]), AkcieOtazky::default(), "odpovedaná – nový Domov nič");
        assert_eq!(o.cakat_najviac_s(60.0), None);
    }

    /// **H443:** rozhodnutie pri štarte (presunuté z `linux.rs`) bez zmeny: len režim používateľa so zapnutou otázkou
    /// zo Zapisovača; riadok `HLASENIA_SUHLAS` len v režime používateľa.
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn h443_pri_starte_rovnako_ako_h364() {
        let (o, r) = OtazkaSuhlasu::pri_starte(true, Some(true), None, 1);
        assert_eq!(o, OtazkaSuhlasu::nova(true, 1));
        assert_eq!(r.as_deref(), Some("HLASENIA_SUHLAS zapisovac=ano na_krabicke=- otazka=ano (H364)"));
        let (o, r) = OtazkaSuhlasu::pri_starte(true, Some(false), None, 1);
        assert_eq!(o, OtazkaSuhlasu::nova(false, 1));
        assert_eq!(r.as_deref(), Some("HLASENIA_SUHLAS zapisovac=nie na_krabicke=- otazka=nie (H364)"));
        let (o, r) = OtazkaSuhlasu::pri_starte(false, Some(true), None, 1);
        assert_eq!((o, r), (OtazkaSuhlasu::nova(false, 1), None), "vývojová krabička – nič");
    }

    /// **H443:** bez otázky (Zapisovač ju nezapol, už odpovedané) sa nič nemení – žiadne prebúdzanie, žiadny panel.
    #[test]
    fn h443_bez_otazky_ziadne_prebudzanie() {
        let mut o = OtazkaSuhlasu::nova(false, 1);
        o.domov_nakresleny(5.0);
        for t in [0.0, 5.0, 7.0, 20.0, 100.0] {
            assert_eq!(o.cakat_najviac_s(t), None);
            assert_eq!(o.krok(t, true, false, &[]), AkcieOtazky::default());
        }
    }

    /// **H443:** prvý obraz Domova počas filmu alebo pod iným panelom – otázka čaká; termín, ktorý prešiel, slučku
    /// neprebúdza naprázdno; po filme či inom paneli príde hneď.
    #[test]
    fn h443_cez_film_a_iny_panel_caka() {
        let mut o = OtazkaSuhlasu::nova(true, 5);
        o.domov_nakresleny(6.0);
        assert_eq!(o.krok(8.5, false, false, &[]), AkcieOtazky::default(), "film – nie");
        assert_eq!(o.cakat_najviac_s(8.5), None, "termín prešiel – slučka sa netočí naprázdno");
        assert_eq!(o.krok(9.0, true, true, &[]), AkcieOtazky::default(), "iný panel – nie");
        assert!(o.krok(9.5, true, false, &[]).ukaz.is_some(), "po ňom hneď");
    }

    /// **H443:** nový proces Domova (návrat po hybride, reštart) panel nemá – otázka znova 2 s po jeho prvom obraze,
    /// nie až po 60 s; riadky prvého obrazu Domova.
    #[test]
    fn h443_novy_domov_otazka_znova_o_2_s() {
        let mut o = OtazkaSuhlasu::nova(true, 5);
        o.domov_nakresleny(6.0);
        assert!(o.krok(8.0, true, false, &[]).ukaz.is_some());
        o.domov_nakresleny(40.0);
        assert!(!o.ukazana());
        assert_eq!(o.krok(41.0, true, false, &[]), AkcieOtazky::default());
        assert!(o.krok(42.0, true, false, &[]).ukaz.is_some(), "2 s po novom obraze, nie až v 68. s");
        assert!(prvy_obraz_domova("TV štart Domova: obrazovka 410 ms, prvý obraz 1630 ms · KMS"));
        assert!(prvy_obraz_domova(
            "TV návrat (Domov): obraz z pamäte 12 ms, dokreslenie 80 ms · po hybride (štart → obrazovka 300 ms) · KMS"
        ));
        assert!(!prvy_obraz_domova("TV obrazovka: HDMI – ten istý televízor (EDID bez zmeny)"));
    }

    /// **H364:** nie cez iný panel – kým je iný panel (horúčava, bez siete, klon, oprava karty), otázka čaká;
    /// keď ju iný panel prekryje, po ňom sa vráti; Domov ju neprijal → znova.
    #[test]
    fn h364_nie_cez_iny_panel() {
        let mut o = OtazkaSuhlasu::nova(true, 9);
        assert_eq!(o.krok(30.0, true, true, &[]), AkcieOtazky::default(), "iný panel – čaká");
        assert!(o.krok(31.0, true, false, &[]).ukaz.is_some());
        assert_eq!(o.krok(32.0, true, true, &[]), AkcieOtazky::default(), "prekrytá iným panelom");
        assert!(!o.ukazana());
        assert!(o.krok(33.0, true, false, &[]).ukaz.is_some(), "po inom paneli znova");
        o.neukazana();
        assert!(o.krok(34.0, true, false, &[]).ukaz.is_some(), "Domov nebežal – znova");
        assert_eq!(
            o.krok(35.0, true, false, &odpoved(1, VOLBA_ANO)),
            AkcieOtazky::default(),
            "odpoveď inému panelu"
        );
        assert!(o.ukazana());
    }
}

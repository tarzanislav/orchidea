//! **H360 (A, 22. 12. 2026) – šifrované hlásenia chýb a podrobné meranie z krabičky u používateľa k vlastníkovi.**
//!
//! Len správca (PID 1) v `rezim=pouzivatel` **a** so súhlasom `hlasenia_von=ano` (Zapisovač do SKLENIK.TXT, voľba
//! v Nastaveniach TV má prednosť – H357). Bez súhlasu sa **nič neodosiela** a fronta sa zahodí; podrobné meranie
//! ostáva len v čiernej skrinke na kľúči. Na obrazovke sa nič neukazuje.
//!
//! - **Súhrn** ([`texty_suhrnu`]): počítadlá čiernej skrinky za 7 dní, zhrnutie podrobného merania a posledné
//!   dôležité riadky (prečistené filtrom súkromia H357) – najviac 3 správy po ≤ 4 KiB. Frekvencia podľa vlastníka
//!   ([`sklenik_korene::hlasenia::Pravidla::interval_suhrnu`]): prvých 14 dní denne, potom raz za 3 dni a po ďalšom
//!   pokojnom týždni raz za 7 dní; po kritickej udalosti 7 dní denne. Prvý súhrn najskôr [`PRVY_SUHRN_PO_S`] po
//!   štarte, náhodný posun ±2 h; počas filmu počká (najviac [`SUHRN_CAKA_NA_FILM_S`]).
//! - **Kritické udalosti hneď** ([`kriticka_z_riadku`], [`kriticka_z_udalosti`]): pád KLÍČA alebo Domova, zamrznutie
//!   (strážny časovač), poistka a brzda Stop, riadené vypnutie horúčavou, návrat a odmietnutá aktualizácia, prepnutie
//!   sieťového popisu X96 (H359), chyby úložiska, opakované zlyhanie prehrávania. Limity: najmenej 10 min medzi
//!   správami (udalosti sa medzitým zbierajú do jednej), najviac 12 za deň – nad limit len počet do súhrnu.
//! - **Bez siete** správy čakajú vo fronte v pamäti ([`FRONTA_NAJVIAC`]); opakovanie najskôr po [`OPAKOVANIE_S`].
//!   Strata správy nič nestratí – každý súhrn nesie počítadlá 7 dní.
//! - **Odoslanie** len cez overený TLS (autority Mozilla) – `POST <relé>/<téma>`, vlákno s nízkou prioritou.
//! - **Podrobné meranie** prvých 14 dní (`meranie_podrobne_dni`): hodinové teploty čipu a DDR (min/max), linka,
//!   každý film (kodek, rozlíšenie, fps, obnova, `vynechanych_promile`, prepnutia zvuku, výsledok, trvanie) – riadky
//!   `[podrobne]` v čiernej skrinke, do súhrnu len zhrnutie dní.
//! - **Nastavenia na diaľku** ([`nastavenia_z_kanala`]): podpísané riadky `nastav …` v stave kanála H350 – len
//!   z overeného podpisu, biely zoznam, medze, len novšie; uložené na 2. oddiele (`ORCHIDEA/HLASENIA/NASTAVENIA.TXT`).
//!
//! **Súkromie:** nikdy tituly, adresy, IP, mená, obec, SSID, server S3 ani IPTV – film len technické čísla
//! (overené tvary), riadky denníka cez `cierna_skrinka::cisti`.

use crate::cierna_skrinka::{self as cs, Skrinka, Udalost};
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
/// Riadkov denníka v súhrne (posledné od predošlého súhrnu).
const RIADKOV_V_SUHRNE: usize = 30;
/// Filmov (jednotlivo) v zhrnutí jedného dňa.
const FILMOV_V_SUHRNE: usize = 20;
/// Priečinok na 2. oddiele (nastavenia na diaľku).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const PRIECINOK: &str = "ORCHIDEA/HLASENIA";
/// Uložené nastavenia na diaľku.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const SUBOR_NASTAVENI: &str = "NASTAVENIA.TXT";
/// Krok vlákna odosielania.
const KROK: Duration = Duration::from_secs(60);
/// Súhlas sa číta z karty najviac raz za toľko.
const SUHLAS_PLATI: Duration = Duration::from_secs(10 * 60);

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
    /// podrobného merania, kritická udalosť).
    pub fn riadok(&mut self, r: &str, cas: &str, mono: u64) -> (Option<String>, Option<&'static str>) {
        if r.contains("FILM verzia=") {
            let rezim = pole(r, "rezim=").unwrap_or("");
            self.film = Some(Film {
                zaciatok: cas.to_string(),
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
            "film {} kodek={} rozlisenie={} fps={} obnova={} vynechanych_promile={} prepnutia_zvuku={} trvanie_s={} \
             vysledok={vysledok}",
            f.zaciatok,
            f.kodek,
            f.rozlisenie,
            f.fps,
            f.obnova,
            f.promile,
            f.prepnutia_zvuku,
            mono.saturating_sub(f.zaciatok_mono)
        ))
    }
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

/// Správa čakajúca na odoslanie (už zašifrovaná).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cakajuca {
    pub druh: Druh,
    pub sprava: String,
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
    /// **H363:** príkaz vzdialenej správy `odosli_hlasenie_teraz` – súhrn hneď (bez intervalu a prvých 30 min)
    pub vynutit: bool,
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
            vynutit: false,
        }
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
        if self.vynutit {
            return true;
        }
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
        self.vynutit = false;
        true
    }

    /// Zaradí správy: nový súhrn nahradí neodoslané časti staršieho (nesie tie isté počítadlá novšie); kritické idú
    /// pred súhrn. Fronta najviac [`FRONTA_NAJVIAC`] – odpadnú najstaršie súhrny, potom najstaršie kritické.
    pub fn zarad(&mut self, druh: Druh, spravy: Vec<String>) {
        if druh == Druh::Suhrn {
            self.fronta.retain(|c| c.druh != Druh::Suhrn);
            self.fronta.extend(spravy.into_iter().map(|sprava| Cakajuca { druh, sprava }));
        } else {
            let i = self.fronta.iter().position(|c| c.druh == Druh::Suhrn).unwrap_or(self.fronta.len());
            for (j, sprava) in spravy.into_iter().enumerate() {
                self.fronta.insert(i + j, Cakajuca { druh, sprava });
            }
        }
        while self.fronta.len() > FRONTA_NAJVIAC {
            match self.fronta.iter().position(|c| c.druh == Druh::Suhrn) {
                Some(i) => {
                    self.fronta.remove(i);
                }
                None => {
                    self.fronta.pop_front();
                }
            }
        }
    }

    /// Ďalšia správa na odoslanie – po neúspechu najskôr o [`OPAKOVANIE_S`].
    pub fn na_odoslanie(&self, mono: u64) -> Option<&Cakajuca> {
        if self.posledny_pokus_mono.is_some_and(|p| mono.saturating_sub(p) < OPAKOVANIE_S) {
            return None;
        }
        self.fronta.front()
    }

    /// Správa odoslaná.
    pub fn odoslane(&mut self) {
        self.fronta.pop_front();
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
        self.vynutit = false;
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

/// Zhrnutie podrobného merania z riadkov `[podrobne]` od času `od` (`RRRR-MM-DD hh:mm:ss`, UTC) po dňoch: hodinové
/// teploty, linka, filmy (súčty a jednotlivo najviac [`FILMOV_V_SUHRNE`] za deň).
pub fn zhrnutie_podrobneho(podrobne: &VecDeque<String>, od: &str) -> Vec<String> {
    #[derive(Default)]
    struct Den {
        teploty: Vec<String>,
        linka: BTreeMap<String, u32>,
        filmy: Vec<String>,
        ok: u32,
        chyba: u32,
        promile_max: f64,
        prepnutia: u32,
    }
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
                    d.ok += 1;
                } else {
                    d.chyba += 1;
                }
                if let Some(p) = pole(r, "vynechanych_promile=").and_then(|p| p.parse::<f64>().ok()) {
                    d.promile_max = d.promile_max.max(p);
                }
                d.prepnutia += pole(r, "prepnutia_zvuku=").and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
                d.filmy.push(r.clone());
            }
            _ => {}
        }
    }
    let mut v = Vec::new();
    for (datum, d) in &dni {
        if d.ok + d.chyba > 0 {
            v.push(format!(
                "filmy {datum} n={} ok={} chyba={} vynechanych_promile_max={:.1} prepnutia_zvuku={}",
                d.ok + d.chyba,
                d.ok,
                d.chyba,
                d.promile_max,
                d.prepnutia
            ));
        }
        if !d.linka.is_empty() {
            let l: Vec<String> = d.linka.iter().map(|(k, n)| format!("{k}:{n}")).collect();
            v.push(format!("linka_hod {datum} {}", l.join(" ")));
        }
        if !d.teploty.is_empty() {
            v.push(format!("teploty_hod {datum} {}", d.teploty.join(" ")));
        }
    }
    for d in dni.values() {
        v.extend(d.filmy.iter().take(FILMOV_V_SUHRNE).cloned());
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
}

/// **Texty súhrnu** (najviac 3 časti po ≤ [`hl::NAJVIAC_TEXT_B`]): hlavička, krabička, plán, **H363:** výsledky
/// príkazov vzdialenej správy (`prikaz id=… meno=… vysledok=…`), počítadlá 7 dní, zhrnutie podrobného merania od
/// posledného súhrnu, posledné dôležité riadky (prečistené). Čo sa nezmestí, odpadne od konca (riadky denníka prvé).
pub fn texty_suhrnu(s: &Skrinka, id: &str, cas: &str, st: StavSuhrnu, prikazy: &[String]) -> Vec<String> {
    let h = hl::hlavicka(Druh::Suhrn, id, &s.pseudonym, cas);
    let mut r = riadky_krabicky(s);
    let od = if s.posledny_suhrn > 0 { cs::datum_a_cas(s.posledny_suhrn).1 } else { String::new() };
    r.push(format!(
        "prvy_start={} den={} interval_dni={} podrobne={} posledny_suhrn={} posledna_kriticka={}",
        if s.prvy_start.is_empty() { "-" } else { &s.prvy_start },
        st.den_od_prveho,
        st.interval_dni,
        if st.podrobne { "ano" } else { "nie" },
        if od.is_empty() { "-".into() } else { od.replace(' ', "_") },
        if s.posledna_kriticka.is_empty() { "-" } else { &s.posledna_kriticka },
    ));
    r.push(format!(
        "kriticke_dnes={} kriticke_nad_limit={} nastavenia_cas={}",
        st.kriticke_dnes, st.nad_limit, st.nastavenia_cas
    ));
    // H363: výsledky príkazov (len overené tvary – slová a čísla z vybavených príkazov)
    if !prikazy.is_empty() {
        r.push("[prikazy]".into());
        r.extend(prikazy.iter().cloned());
    }
    r.push("[dni]".into());
    r.extend(s.dni.iter().map(|d| d.riadok()));
    if !s.podrobne.is_empty() {
        r.push("[podrobne]".into());
        r.extend(zhrnutie_podrobneho(&s.podrobne, &od));
    }
    let nove: Vec<&String> = s.riadky.iter().filter(|x| od.is_empty() || x.as_str() >= od.as_str()).collect();
    if !nove.is_empty() {
        r.push(format!("[riadky] {} od posledného súhrnu", nove.len()));
        r.extend(nove.iter().rev().take(RIADKOV_V_SUHRNE).rev().map(|x| (*x).clone()));
    }
    hl::rozdel(&h, &r, hl::NAJVIAC_TEXT_B, hl::NAJVIAC_CASTI)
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
    suhlas_sklenik: Option<bool>,
    /// (súhlas, kedy zistený)
    suhlas: Option<(bool, Instant)>,
    nastavenia: Option<NastaveniaKanala>,
    /// **H363:** kľúče hlásení z prekryvu vzdialenej správy (prednosť pred spoločnými nastaveniami kanála)
    sprava: BTreeMap<String, String>,
}

/// Pravidlá hlásení: predvolené ← nastavenia kanála H360 ← prekryv vzdialenej správy H363 (jednej krabičky).
fn pravidla(n: Option<&NastaveniaKanala>, sprava: &BTreeMap<String, String>) -> Pravidla {
    let mut h = n.map(|n| n.hodnoty.clone()).unwrap_or_default();
    h.extend(sprava.iter().map(|(k, v)| (k.clone(), v.clone())));
    Pravidla::s_nastaveniami(&h)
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

/// Zapne hlásenia (len PID 1 v režime používateľa): `suhlas_sklenik` = `hlasenia_von=` zo SKLENIK.TXT (voľba na TV
/// má prednosť, číta sa z karty pred odoslaním). Bez súhlasu vlákno nič neodosiela; podrobné meranie a detekcia idú
/// do čiernej skrinky aj tak (len na kľúči).
pub fn zapni(pouzivatel: bool, disk: Option<String>, suhlas_sklenik: Option<bool>) {
    if !pouzivatel {
        return;
    }
    let ulozene = disk.as_deref().and_then(citaj_nastavenia);
    let pravidla = pravidla(ulozene.as_ref(), &BTreeMap::new());
    *STAV.lock().unwrap_or_else(|e| e.into_inner()) = Some(Globalny {
        planovac: Planovac::novy(pravidla, nahodny_posun()),
        filmy: Filmy::default(),
        hodiny: Hodiny::default(),
        start: Instant::now(),
        disk,
        suhlas_sklenik,
        suhlas: None,
        nastavenia: ulozene,
        sprava: BTreeMap::new(),
    });
    AKTIVNE.store(true, Ordering::Relaxed);
    if let Err(e) = std::thread::Builder::new().name("hlasenia-von".into()).spawn(vlakno) {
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

/// **H363:** beží film? (vzdialená správa – reštart nie počas filmu)
pub fn film_bezi() -> bool {
    FILM.load(Ordering::Relaxed)
}

/// **H363:** kľúče hlásení z prekryvu vzdialenej správy (len kľúče hlásení H360; ostatné sa tu ignorujú) – platia
/// hneď a majú prednosť pred spoločnými nastaveniami kanála.
pub fn prekryv_hlaseni(p: &BTreeMap<String, String>) {
    let sprava: BTreeMap<String, String> = p
        .iter()
        .filter(|(k, _)| kanal::POVOLENE.iter().any(|(x, _)| x == k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    s_globalnym(|g| {
        g.planovac.pravidla = pravidla(g.nastavenia.as_ref(), &sprava);
        g.sprava = sprava;
    });
}

/// **H363:** príkaz `odosli_hlasenie_teraz` – súhrn hneď (len so súhlasom; počas filmu počká ako vždy).
pub fn vynut_suhrn() {
    s_globalnym(|g| g.planovac.vynutit = true);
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
                g.planovac.pravidla = pravidla(Some(&n), &g.sprava);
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
fn vlakno() {
    let _ = crate::sys::nizka_priorita();
    let mut ohlasene: Option<bool> = None;
    loop {
        std::thread::sleep(KROK);
        // H363: čakajúce príkazy vzdialenej správy (film, okno nečinnosti) – len keď nejaké sú
        crate::vzdialena_sprava::krok();
        let u = unix();
        let Some(skrinka) = cs::snimka() else { continue };
        // podrobné meranie prvých N dní od prvého štartu
        let dnes = cs::datum_a_cas(u).0;
        let den = dni_medzi(&skrinka.prvy_start, &dnes);
        let podrobne_dni = s_globalnym(|g| g.planovac.pravidla.podrobne_dni).unwrap_or(14);
        PODROBNE.store(
            cas_platny(u) && den.is_some_and(|d| d >= 0 && d < i64::from(podrobne_dni)),
            Ordering::Relaxed,
        );
        if !cas_platny(u) || !hl::je_pseudonym(&skrinka.pseudonym) {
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
        // súhlas (voľba na TV má prednosť pred SKLENIK.TXT) a pozastavenie na diaľku
        let suhlas = suhlas();
        let pozastavene = s_globalnym(|g| g.planovac.pravidla.pozastavene).unwrap_or(true);
        if ohlasene != Some(suhlas && !pozastavene) {
            ohlasene = Some(suhlas && !pozastavene);
            crate::linux::hlas(&format!(
                "hlásenia (H360): {}",
                if !suhlas {
                    "vypnuté (hlasenia_von) – nič sa neodosiela, podrobné meranie len na kľúči"
                } else if pozastavene {
                    "pozastavené na diaľku – nič sa neodosiela"
                } else {
                    "zapnuté – šifrovaný súhrn a kritické chyby k vlastníkovi (relé ntfy.sh)"
                }
            ));
        }
        if !suhlas || pozastavene {
            s_globalnym(|g| g.planovac.zahod());
            continue;
        }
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
            let spravy = zasifruj_vsetky(&skrinka.pseudonym, &texty);
            s_globalnym(|g| g.planovac.zarad(Druh::Kriticke, spravy));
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
            g.planovac.suhrn_splatny(&v, nahodny_posun()).then(|| StavSuhrnu {
                interval_dni: interval,
                den_od_prveho: den.unwrap_or(-1),
                podrobne: PODROBNE.load(Ordering::Relaxed),
                kriticke_dnes: g.planovac.kriticke_dnes(&dnes),
                nad_limit: g.planovac.nad_limit,
                nastavenia_cas,
            })
        })
        .flatten();
        if let Some(st) = suhrn {
            let prikazy = crate::vzdialena_sprava::na_hlasenie(skrinka.posledny_suhrn);
            let texty = texty_suhrnu(&skrinka, &nove_id(), &cs::datum_a_cas(u).1, st, &prikazy);
            let spravy = zasifruj_vsetky(&skrinka.pseudonym, &texty);
            s_globalnym(|g| {
                g.planovac.nad_limit = 0;
                g.planovac.zarad(Druh::Suhrn, spravy);
            });
            cs::zaznamenaj_suhrn(u);
        }
        // odoslanie (najviac 4 správy za kolo; po chybe ďalší pokus o 5 min)
        let (rele, tema) =
            s_globalnym(|g| (g.planovac.pravidla.rele.clone(), g.planovac.pravidla.tema.clone()))
                .unwrap_or_else(|| (hl::RELE.into(), hl::TEMA.into()));
        for _ in 0..4 {
            let Some(c) =
                s_globalnym(|g| g.planovac.na_odoslanie(g.start.elapsed().as_secs()).cloned()).flatten()
            else {
                break;
            };
            match posli_https(&rele, &tema, &c.sprava) {
                Ok(()) => {
                    s_globalnym(|g| g.planovac.odoslane());
                }
                Err(e) => {
                    let n = s_globalnym(|g| {
                        g.planovac.zlyhalo(g.start.elapsed().as_secs());
                        g.planovac.vo_fronte()
                    });
                    // len na konzolu a do kmsg (riadok bez súkromných údajov); nie do čiernej skrinky ako chyba
                    println!(
                        "KLÍČ: hlásenia (H360): odoslanie zlyhalo ({e}) – vo fronte {} (znova o 5 min)",
                        n.unwrap_or(0)
                    );
                    break;
                }
            }
        }
    }
}

/// Náhodné id hlásenia (8 šestnástkových číslic).
fn nove_id() -> String {
    nahoda::<4>().unwrap_or([0; 4]).iter().map(|b| format!("{b:02x}")).collect()
}

/// Zašifruje časti hlásenia (každá s vlastným jednorazovým kľúčom); bez náhody sa nič nezašifruje.
fn zasifruj_vsetky(pseudonym: &str, texty: &[String]) -> Vec<String> {
    texty
        .iter()
        .filter_map(|t| hl::zasifruj(hl::VEREJNY_KLUC, pseudonym, t.as_bytes(), &nahoda::<40>()?).ok())
        .collect()
}

/// Súhlas: voľba na TV (karta) má prednosť pred SKLENIK.TXT; číta sa najviac raz za 10 min.
fn suhlas() -> bool {
    let (cache, disk, sklenik) =
        s_globalnym(|g| (g.suhlas, g.disk.clone(), g.suhlas_sklenik)).unwrap_or((None, None, None));
    // bez súhlasu sa karta pozrie znova až o hodinu (čas súhrnu je vtedy stále „splatný“)
    if let Some((s, kedy)) = cache
        && kedy.elapsed() < if s { SUHLAS_PLATI } else { SUHLAS_PLATI * 6 }
    {
        return s;
    }
    let s = suhlas_karty(disk.as_deref(), sklenik);
    s_globalnym(|g| g.suhlas = Some((s, Instant::now())));
    s
}

#[cfg(target_pointer_width = "64")]
fn suhlas_karty(disk: Option<&str>, sklenik: Option<bool>) -> bool {
    let tv = disk
        .and_then(|d| crate::s3::OddielKarty::spustacieho_disku(d).ok())
        .and_then(|k| crate::nastavenia_tv::citaj(&crate::pocasie_domova::KartaDomova(k)).ok())
        .and_then(|n| n.hlasenia_von);
    crate::nastavenia_tv::hlasenia_von(tv, sklenik)
}

#[cfg(not(target_pointer_width = "64"))]
fn suhlas_karty(_disk: Option<&str>, sklenik: Option<bool>) -> bool {
    sklenik.unwrap_or(false)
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

/// Odoslanie jednej správy: `POST <relé>/<téma>` cez overený TLS (autority Mozilla, čas systému); bez presmerovania.
fn posli_https(rele: &str, tema: &str, sprava: &str) -> Result<(), String> {
    use orchidea_siet::http;
    if !hl::platne_rele(rele) || !hl::platna_tema(tema) {
        return Err("neplatné relé alebo téma".into());
    }
    let url = http::Url::rozober(&hl::adresa_odoslania(rele, tema)).map_err(|e| e.to_string())?;
    let (mozilla, _) = orchidea_siet::x509::Overenie::mozilla(unix() as i64);
    let n = http::Nastavenie {
        cakanie: Duration::from_secs(15),
        necinnost: Duration::from_secs(30),
        presmerovani: 0,
        overenie: Some(&mozilla),
    };
    let mut preloz = |m: &str| http::preloz_systemom(m).map_err(http::Chyba::Spojenie);
    let spojenie = http::otvor(&url, &mut preloz, &n).map_err(|e| e.to_string())?;
    let mut odp = http::ziadaj_s(
        spojenie,
        http::Metoda::Post,
        &url,
        &[("Content-Type", "text/plain"), ("X-Firebase", "no")],
        Some(sprava.as_bytes()),
    )
    .map_err(|e| e.to_string())?;
    let _ = odp.telo.cele(16 * 1024);
    match odp.hlavicka.stav {
        200 => Ok(()),
        s => Err(format!("relé odpovedalo {s}")),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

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

    /// **H360:** súhrn – prvý 30 min po štarte, potom podľa intervalu (14 dní denne, potom 3 dni) s posunom; počas
    /// filmu počká najviac 4 h; fronta: nový súhrn nahradí starý, kritické pred súhrnom, opakovanie o 5 min.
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
        // po 14 dňoch raz za 3 dni
        let d14 = d0 + 14 * 86_400;
        assert_eq!(p.interval(&v(0, d14, false, d14 - 86_400)), 3);
        assert!(!p.suhrn_splatny(&v(9999, d14, false, d14 - 86_400), 0));
        assert!(p.suhrn_splatny(&v(9999, d14 + 2 * 86_400, false, d14 - 86_400), 0));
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
        assert_eq!(p.na_odoslanie(0).unwrap().sprava, "k1", "kritické pred súhrnom");
        p.zarad(Druh::Suhrn, vec!["s2".into()]);
        assert_eq!(p.vo_fronte(), 2, "nový súhrn nahradil starý");
        p.zlyhalo(100);
        assert!(p.na_odoslanie(100 + OPAKOVANIE_S - 1).is_none(), "opakovanie najskôr o 5 min");
        assert_eq!(p.na_odoslanie(100 + OPAKOVANIE_S).unwrap().sprava, "k1");
        p.odoslane();
        assert_eq!(p.na_odoslanie(100 + OPAKOVANIE_S).unwrap().sprava, "s2", "po úspechu hneď ďalšia");
        for i in 0..40 {
            p.zarad(Druh::Kriticke, vec![format!("k{i}")]);
        }
        assert_eq!(p.vo_fronte(), FRONTA_NAJVIAC);
        p.zahod();
        assert!(!p.caka());
    }

    /// **H360:** filmy z riadkov prehrávača – len technické hodnoty (meno súboru nikdy), prepnutia zvuku, ‰,
    /// výsledok; opakované zlyhanie (3× za 30 min) raz.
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
        let (r, k) = f.riadok("FILM_VYSLEDOK cas_s=5400.0 stav=ok", "x", 5400);
        let r = r.unwrap();
        assert_eq!(
            r,
            "film 2026-12-24 20:00 kodek=hevc rozlisenie=3840x2160 fps=23.976 obnova=23.976 vynechanych_promile=2 \
             prepnutia_zvuku=1 trvanie_s=5400 vysledok=ok"
        );
        assert!(k.is_none() && !r.contains("Tajny") && !r.contains("mkv"));
        // podvrhnuté pole v mene súboru neprejde (posledné pole je pravé, tvar sa overí)
        f.riadok(
            "FILM verzia=1 subor=x tok=<script> video=1920x1080 tok=H264 fps=25",
            "2026-12-24 21:00",
            6000,
        );
        let (r, _) = f.riadok("FILM_CHYBA dekodér neodpovedá", "x", 6100);
        assert!(r.unwrap().contains(
            "kodek=h264 rozlisenie=1920x1080 fps=25 obnova=- vynechanych_promile=- \
                                     prepnutia_zvuku=0 trvanie_s=100 vysledok=chyba"
        ));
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
        for i in 0..200 {
            s.pridaj_riadok(cs::cisti(&format!(
                "2026-12-24 10:{:02}:00 CHYBA {i} titul=Tajny „Film“ 192.168.1.5",
                i % 60
            )));
        }
        let st = StavSuhrnu { interval_dni: 1, den_od_prveho: 0, podrobne: true, ..StavSuhrnu::default() };
        let t = texty_suhrnu(&s, "a1b2c3d4", "2026-12-24 23:00:00", st, &[]);
        assert!(!t.is_empty() && t.len() <= hl::NAJVIAC_CASTI, "{}", t.len());
        let vsetko = t.join("\n");
        for z in ["Tajny", "Film", "192.168"] {
            assert!(!vsetko.contains(z), "{z}");
        }
        assert!(vsetko.contains("druh=suhrn") && vsetko.contains("pseudonym=0123456789abcdef"));
        assert!(
            vsetko.contains(
                "filmy 2026-12-24 n=30 ok=29 chyba=1 vynechanych_promile_max=29.0 prepnutia_zvuku=30"
            )
        );
        assert!(vsetko.contains("teploty_hod 2026-12-24 00=55-71/60-75"), "{vsetko}");
        assert!(vsetko.contains("linka_hod 2026-12-24 1000:24"));
        assert!(vsetko.contains("den=2026-12-24"));
        for c in &t {
            assert!(c.len() <= hl::NAJVIAC_TEXT_B);
            let z = hl::zasifruj(hl::VEREJNY_KLUC, &s.pseudonym, c.as_bytes(), &[7; 40]).unwrap();
            assert!(z.len() <= hl::NAJVIAC_SPRAVA_B);
        }
        // po súhrne – len novšie riadky a podrobné od posledného súhrnu
        s.posledny_suhrn = 1_798_070_400 + 12 * 3600; // 2026-12-24 12:00
        let t = texty_suhrnu(&s, "b", "c", st, &[]).join("\n");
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
        zapni(false, None, Some(true));
        assert!(!AKTIVNE.load(Ordering::Relaxed));
        riadok_dennika("TV (A8): Domov skončil n=1");
        kriticka("pad_klica", "x");
        teploty(Some(90.0), Some(95.0));
        assert!(STAV.lock().unwrap().is_none(), "nič sa nezbiera");
        assert!(s_globalnym(|g| g.planovac.caka()).is_none());
    }
    /// **H363:** `odosli_hlasenie_teraz` – súhrn hneď (aj pred 30 min a mimo intervalu), počas filmu počká ako vždy,
    /// raz; výsledky príkazov v súhrne; prekryv správy má prednosť pred nastaveniami kanála H360.
    #[test]
    fn h363_hlasenie_teraz_a_vysledky() {
        let d0 = 1_798_070_400u64;
        let v = |mono, film| Vstup {
            mono,
            unix: d0,
            film,
            posledny_suhrn: d0 - 3600,
            prvy_start: "2026-12-24",
            posledna_kriticka: "",
        };
        let mut p = Planovac::novy(Pravidla::default(), 0);
        assert!(!p.suhrn_splatny(&v(60, false), 0));
        p.vynutit = true;
        assert!(p.splatny_cas(&v(60, false)));
        assert!(!p.suhrn_splatny(&v(60, true), 0), "počas filmu počká");
        assert!(p.suhrn_splatny(&v(61, false), 0));
        assert!(!p.vynutit && !p.suhrn_splatny(&v(62, false), 0), "raz");
        p.vynutit = true;
        p.zahod();
        assert!(!p.vynutit, "bez súhlasu sa zahodí");
        // výsledky príkazov v súhrne
        let st = StavSuhrnu::default();
        let r = ["prikaz id=1797900000 meno=restart_domova vysledok=ok".to_string()];
        let t = texty_suhrnu(&skrinka(), "a", "2026-12-24 23:00:00", st, &r).join("\n");
        assert!(t.contains("[prikazy]\nprikaz id=1797900000 meno=restart_domova vysledok=ok"), "{t}");
        assert!(!texty_suhrnu(&skrinka(), "a", "b", st, &[]).join("\n").contains("[prikazy]"));
        // pravidlá: predvolené ← kanál ← správa
        let mut n = NastaveniaKanala { cas: 1, ..NastaveniaKanala::default() };
        n.hodnoty.insert("hlasenia_suhrn_dni".into(), "3".into());
        n.hodnoty.insert("hlasenia_dlhy_dni".into(), "5".into());
        let mut sp = BTreeMap::new();
        sp.insert("hlasenia_suhrn_dni".to_string(), "1".to_string());
        let p = pravidla(Some(&n), &sp);
        assert_eq!((p.suhrn_dni, p.dlhy_dni), (1, 5));
        assert_eq!(pravidla(None, &BTreeMap::new()), Pravidla::default());
    }
}

//! **Program XMLTV** – relácie staníc z programu vo formáte XMLTV (opis formátu: XMLTV DTD – koreň `<tv>`,
//! prvky `<channel id>` s `<display-name>` a `<icon src>`, `<programme start stop channel>` s `<title>`,
//! `<sub-title>`, `<desc>`, `<category>`, `<episode-num system>`, `<icon>`; čas `RRRRMMDDhhmmss ±hhmm`).
//! Zdroj: `url-tvg` / `x-tvg-url` z hlavičky zoznamu M3U, adresa pri zdroji, alebo `xmltv.php` služby Xtream.
//!
//! Súbor má 50–200 MB, preto sa číta **prúdom** vlastným čítačom XML ([`crate::xml`]) a ukladá sa len to, čo
//! obrazovky potrebujú: **časové okno** (predvolene teraz −2 h … +24 h, [`FiltrProgramu::okolo`]), **len žiadané
//! stanice** (identifikátory `tvg-id` / `epg_channel_id` zo zoznamu) a texty skrátené na rozumnú dĺžku. Pamäť je
//! ohraničená počtom relácií a odhadom bajtov ([`LimityProgramu`]); čo sa nezmestí, sa vynechá a
//! [`Program::skrateny`] to povie. Program zbalený **gzip** (`.xml.gz`, RFC 1952 – HTTP klient ORCHIDEE kompresiu
//! prenosu nežiada, súbor príde zbalený tak, ako leží na serveri) sa rozbalí po kúskoch vlastným dekodérom
//! (`orchidea_formaty::deflate::gzip_rozbal_prudom`) – v pamäti je zbalený súbor a okno 32 KiB.
//!
//! Čas bez pásma je UTC (opis formátu). Pásmo len číselne (`+0100`, `-0530`) alebo `UTC`/`GMT`/`Z`; mená
//! pásiem ako `BST` nie – takú reláciu čítač vynechá a započíta do [`Program::chybnych`] **\[H\]**.

use std::collections::{HashMap, HashSet};
use std::io::{self, Read};

use crate::chyba::Chyba;
use crate::xml::{CitacXml, Udalost};
use crate::xtream::dni_od_1970;

/// Najdlhší názov a podnázov (bajty, skráti sa na hranici znaku).
pub const NAJDLHSI_NAZOV: usize = 300;
/// Najdlhší popis relácie.
pub const NAJDLHSI_POPIS: usize = 2000;
/// Najdlhší kratší údaj (kategória, epizóda, adresa ikony).
const NAJDLHSI_UDAJ: usize = 1024;
/// Najviac kategórií jednej relácie.
const NAJVIAC_KATEGORII: usize = 4;
/// Najviac staníc v programe.
pub const NAJVIAC_KANALOV: usize = 50_000;
/// Relácia bez konca (`stop` chýba) sa berie, ak začala najviac toľko pred začiatkom okna.
const BEZ_KONCA_DOZADU: i64 = 24 * 3600;

/// Jedna relácia programu.
#[derive(Debug, Clone, PartialEq)]
pub struct Relacia {
    /// identifikátor stanice v programe (`channel`, Xtream `channel_id`)
    pub kanal: String,
    /// začiatok (sekundy od 1970, UTC)
    pub zaciatok: i64,
    /// koniec; bez `stop` sa doplní začiatkom ďalšej relácie stanice, posledná ho môže nemať
    pub koniec: Option<i64>,
    pub nazov: String,
    pub podnazov: Option<String>,
    pub popis: Option<String>,
    pub kategorie: Vec<String>,
    /// epizóda na zobrazenie: `onscreen`, inak `xmltv_ns` ako `S01E05`
    pub epizoda: Option<String>,
    /// adresa obrázka relácie
    pub ikona: Option<String>,
    /// služba má reláciu v archíve (Xtream `has_archive`) – len údaj
    pub archiv: bool,
}

impl Relacia {
    /// Beží v čase `t`?
    pub fn bezi(&self, t: i64) -> bool {
        self.zaciatok <= t && self.koniec.is_some_and(|k| t < k)
    }

    fn pamat(&self) -> usize {
        std::mem::size_of::<Relacia>()
            + self.kanal.len()
            + self.nazov.len()
            + self.podnazov.as_ref().map_or(0, String::len)
            + self.popis.as_ref().map_or(0, String::len)
            + self.kategorie.iter().map(|k| k.len() + std::mem::size_of::<String>()).sum::<usize>()
            + self.epizoda.as_ref().map_or(0, String::len)
            + self.ikona.as_ref().map_or(0, String::len)
    }
}

/// Stanica v programe (`<channel>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KanalProgramu {
    pub id: String,
    /// `display-name` v najvhodnejšom jazyku
    pub meno: Option<String>,
    /// `icon src`
    pub ikona: Option<String>,
}

/// Čo z programu uložiť.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiltrProgramu {
    /// len tieto stanice (identifikátory v programe); `None` = všetky
    pub kanaly: Option<HashSet<String>>,
    /// okno – relácie, ktoré sa s ním prekrývajú (sekundy od 1970, UTC)
    pub od: i64,
    pub po: i64,
    /// poradie jazykov názvu, podnázvu a popisu (`lang`); prvý zhodný vyhrá, inak prvý v súbore
    pub jazyky: Vec<String>,
    /// ukladať popisy relácií (`desc`) – bez nich je program asi o polovicu menší
    pub popisy: bool,
}

impl FiltrProgramu {
    /// Okno teraz −2 h … +24 h, všetky stanice, s popismi, jazyky slovenčina, čeština, angličtina.
    pub fn okolo(teraz: i64) -> FiltrProgramu {
        FiltrProgramu {
            kanaly: None,
            od: teraz - 2 * 3600,
            po: teraz + 24 * 3600,
            jazyky: vec!["sk".into(), "cs".into(), "en".into()],
            popisy: true,
        }
    }

    /// Len tieto stanice.
    pub fn len_kanaly(mut self, kanaly: impl IntoIterator<Item = String>) -> FiltrProgramu {
        self.kanaly = Some(kanaly.into_iter().collect());
        self
    }

    fn chce_kanal(&self, id: &str) -> bool {
        self.kanaly.as_ref().is_none_or(|k| k.contains(id))
    }

    /// Poradie jazyka (menšie = lepšie); bez jazyka alebo neznámy = za všetkými.
    fn poradie_jazyka(&self, lang: Option<&str>) -> usize {
        let Some(l) = lang else { return self.jazyky.len() };
        let l = l.split(['-', '_']).next().unwrap_or(l);
        self.jazyky.iter().position(|j| j.eq_ignore_ascii_case(l)).unwrap_or(self.jazyky.len())
    }
}

/// Pamäťové limity programu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimityProgramu {
    /// najviac bajtov XML (rozbaleného) – ochrana pred nekonečným prúdom
    pub bajtov_xml: u64,
    /// najväčší zbalený súbor `.xml.gz` (je celý v pamäti, rozbaľuje sa po kúskoch)
    pub bajtov_gzip: usize,
    /// najviac uložených relácií
    pub relacii: usize,
    /// najviac bajtov uložených relácií (odhad)
    pub bajtov_relacii: usize,
}

impl Default for LimityProgramu {
    fn default() -> Self {
        LimityProgramu {
            bajtov_xml: 1 << 30,
            bajtov_gzip: 64 << 20,
            relacii: 300_000,
            bajtov_relacii: 64 << 20,
        }
    }
}

/// Program staníc v časovom okne.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Program {
    /// stanice (`<channel>`) – len žiadané, v poradí súboru
    pub kanaly: Vec<KanalProgramu>,
    relacie: HashMap<String, Vec<Relacia>>,
    /// niečo sa pre limit neuložilo (viac relácií alebo staníc, ako dovoľuje [`LimityProgramu`])
    pub skrateny: bool,
    /// relácie so zlým alebo chýbajúcim časom (vynechané)
    pub chybnych: u64,
    /// znaky nahradené U+FFFD (neplatné UTF-8 v súbore)
    pub nahradenych: u64,
    /// adresy programu, ktoré sa nepodarilo načítať ([`crate::Klient::program_zdroja`])
    pub nenacitanych: usize,
}

impl Program {
    /// Program z hotových relácií (napr. krátky program Xtream).
    pub fn z_relacii(relacie: Vec<Relacia>) -> Program {
        let mut p = Program::default();
        for r in relacie {
            p.relacie.entry(r.kanal.clone()).or_default().push(r);
        }
        p.uprac(i64::MIN);
        p
    }

    /// Relácie stanice zoradené podľa začiatku.
    pub fn relacie(&self, kanal: &str) -> &[Relacia] {
        self.relacie.get(kanal).map_or(&[], Vec::as_slice)
    }

    /// Relácie stanice, ktoré sa prekrývajú s oknom `od` … `po` (mriežka programu).
    pub fn v_okne(&self, kanal: &str, od: i64, po: i64) -> &[Relacia] {
        let r = self.relacie(kanal);
        let a = r.partition_point(|x| x.koniec.unwrap_or(x.zaciatok + 1) <= od);
        let b = r.partition_point(|x| x.zaciatok < po);
        if a < b { &r[a..b] } else { &[] }
    }

    /// Teraz a ďalej: relácia, ktorá beží v čase `teraz`, a nasledujúca.
    pub fn teraz_a_dalej(&self, kanal: &str, teraz: i64) -> (Option<&Relacia>, Option<&Relacia>) {
        let r = self.relacie(kanal);
        let i = r.partition_point(|x| x.zaciatok <= teraz);
        let teraz_bezi = i.checked_sub(1).map(|k| &r[k]).filter(|x| x.bezi(teraz));
        (teraz_bezi, r.get(i))
    }

    /// Identifikátory staníc s aspoň jednou reláciou.
    pub fn kanaly_s_relaciami(&self) -> impl Iterator<Item = &str> {
        self.relacie.keys().map(String::as_str)
    }

    /// Počet uložených relácií.
    pub fn pocet_relacii(&self) -> usize {
        self.relacie.values().map(Vec::len).sum()
    }

    /// Pridá iný program (viac adries `url-tvg`); rovnaký začiatok na stanici sa neopakuje.
    pub fn zluc(&mut self, iny: Program) {
        for k in iny.kanaly {
            if !self.kanaly.iter().any(|x| x.id == k.id) {
                self.kanaly.push(k);
            }
        }
        for (k, v) in iny.relacie {
            self.relacie.entry(k).or_default().extend(v);
        }
        self.skrateny |= iny.skrateny;
        self.chybnych += iny.chybnych;
        self.nahradenych += iny.nahradenych;
        self.nenacitanych += iny.nenacitanych;
        self.uprac(i64::MIN);
    }

    /// Zoradí relácie, vyhodí opakované začiatky, doplní chýbajúci koniec začiatkom ďalšej relácie a vyhodí
    /// relácie, ktoré skončili pred `od`.
    fn uprac(&mut self, od: i64) {
        for v in self.relacie.values_mut() {
            v.sort_by_key(|r| r.zaciatok);
            v.dedup_by_key(|r| r.zaciatok);
            for i in 0..v.len() {
                if v[i].koniec.is_none()
                    && let Some(d) = v.get(i + 1).map(|d| d.zaciatok)
                {
                    v[i].koniec = Some(d);
                }
            }
            v.retain(|r| r.koniec.is_none_or(|k| k > od));
        }
        self.relacie.retain(|_, v| !v.is_empty());
    }
}

/// Čas XMLTV `RRRRMMDDhhmmss ±hhmm` → sekundy od 1970 (UTC). Smie chýbať koniec (`RRRRMMDDhhmm`, `RRRRMMDD`,
/// opis formátu: „alebo začiatočná časť“) – chýbajúce časti sú nula; pásmo číselne, `UTC`, `GMT`, `UT`, `Z`,
/// alebo chýba (= UTC). Iné → `None`.
pub fn cas_xmltv(t: &str) -> Option<i64> {
    let t = t.trim();
    let k = t.bytes().position(|c| !c.is_ascii_digit()).unwrap_or(t.len());
    let (cisla, pasmo) = (&t[..k], t[k..].trim());
    if !matches!(cisla.len(), 4 | 6 | 8 | 10 | 12 | 14) {
        return None;
    }
    let cast = |od: usize, nahrada: i64| -> i64 {
        cisla.get(od..od + 2).map_or(nahrada, |c| c.parse().unwrap_or(-1))
    };
    let rok: i64 = cisla[..4].parse().ok()?;
    let (mesiac, den, h, m, s) = (cast(4, 1), cast(6, 1), cast(8, 0), cast(10, 0), cast(12, 0));
    let dni_v_mesiaci = match mesiac {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if (rok % 4 == 0 && rok % 100 != 0) || rok % 400 == 0 => 29,
        2 => 28,
        _ => return None,
    };
    if !(1..=dni_v_mesiaci).contains(&den)
        || !(0..24).contains(&h)
        || !(0..60).contains(&m)
        || !(0..=60).contains(&s)
    {
        return None;
    }
    let posun = match pasmo {
        "" | "UTC" | "GMT" | "UT" | "Z" => 0,
        p => {
            let (znamienko, z) = match p.as_bytes().first()? {
                b'+' => (1, &p[1..]),
                b'-' => (-1, &p[1..]),
                _ => return None,
            };
            let z = z.replace(':', "");
            if z.len() != 4 || !z.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let (ph, pm): (i64, i64) = (z[..2].parse().ok()?, z[2..].parse().ok()?);
            if ph > 14 || pm > 59 {
                return None;
            }
            znamienko * (ph * 3600 + pm * 60)
        }
    };
    Some(dni_od_1970(rok, mesiac, den) * 86_400 + h * 3600 + m * 60 + s - posun)
}

/// Skráti text na najviac `najviac` bajtov na hranici znaku.
fn orez(s: &mut String, najviac: usize) {
    if s.len() > najviac {
        let mut k = najviac;
        while !s.is_char_boundary(k) {
            k -= 1;
        }
        s.truncate(k);
    }
}

/// Epizóda `xmltv_ns` (`sezóna.diel.časť`, od nuly, `/celkom` voliteľne) → `S01E05`.
fn epizoda_xmltv_ns(t: &str) -> Option<String> {
    let mut c = t.split('.').map(|x| x.split('/').next().unwrap_or("").trim());
    let s = c.next()?.parse::<u32>().ok();
    let e = c.next()?.parse::<u32>().ok();
    match (s, e) {
        (Some(s), Some(e)) => Some(format!("S{:02}E{:02}", s + 1, e + 1)),
        (None, Some(e)) => Some(format!("E{:02}", e + 1)),
        (Some(s), None) => Some(format!("S{:02}", s + 1)),
        (None, None) => None,
    }
}

/// Pole, ktorého text sa práve zbiera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pole {
    MenoKanala(usize),
    Nazov(usize),
    Podnazov(usize),
    Popis(usize),
    Kategoria,
    Epizoda { onscreen: bool },
}

/// Kde v strome XMLTV čítač je (prvky pod `<tv>`).
#[derive(Debug)]
enum Kde {
    Mimo,
    Kanal { k: KanalProgramu, poradie_mena: usize },
    Relacia { r: Relacia, poradie: [usize; 3], onscreen: bool },
    Preskoc,
}

/// Zber relácií z udalostí XML.
#[derive(Debug)]
struct Zber {
    filter: FiltrProgramu,
    limity: LimityProgramu,
    hlbka: usize,
    kde: Kde,
    pole: Option<Pole>,
    text: String,
    program: Program,
    pamat: usize,
    /// uložených relácií
    pocet: usize,
}

impl Zber {
    fn udalost(&mut self, u: Udalost<'_>) -> Result<(), Chyba> {
        match u {
            Udalost::Zaciatok { meno, .. } => {
                let d = self.hlbka;
                self.hlbka += 1;
                match d {
                    0 if meno != "tv" => {
                        return Err(Chyba::Odpoved(format!("nie je program XMLTV (koreň <{meno}>)")));
                    }
                    0 => {}
                    1 => self.kde = self.zaciatok_prvku(meno, &u),
                    2 => self.zaciatok_pola(meno, &u),
                    _ => {}
                }
            }
            Udalost::Koniec { .. } => {
                self.hlbka = self.hlbka.saturating_sub(1);
                match self.hlbka {
                    2 => self.koniec_pola(),
                    1 => self.koniec_prvku(),
                    _ => {}
                }
            }
            Udalost::Text(t) => {
                if self.hlbka == 3 && self.pole.is_some() && self.text.len() <= NAJDLHSI_POPIS {
                    self.text.push_str(&t);
                }
            }
        }
        Ok(())
    }

    fn zaciatok_prvku(&mut self, meno: &str, u: &Udalost<'_>) -> Kde {
        match meno {
            "channel" => match u.atribut("id") {
                Some(id) if self.filter.chce_kanal(id) && !self.program.kanaly.iter().any(|k| k.id == id) => {
                    let k = KanalProgramu { id: id.to_string(), meno: None, ikona: None };
                    Kde::Kanal { k, poradie_mena: usize::MAX }
                }
                _ => Kde::Preskoc,
            },
            "programme" => {
                let Some(kanal) = u.atribut("channel").filter(|k| self.filter.chce_kanal(k)) else {
                    return Kde::Preskoc;
                };
                let Some(zaciatok) = u.atribut("start").and_then(cas_xmltv) else {
                    self.program.chybnych += 1;
                    return Kde::Preskoc;
                };
                let koniec = u.atribut("stop").and_then(cas_xmltv).filter(|&k| k > zaciatok);
                let f = &self.filter;
                let dnu = zaciatok < f.po
                    && match koniec {
                        Some(k) => k > f.od,
                        None => zaciatok >= f.od - BEZ_KONCA_DOZADU,
                    };
                if !dnu {
                    return Kde::Preskoc;
                }
                if self.pocet >= self.limity.relacii {
                    self.program.skrateny = true;
                    return Kde::Preskoc;
                }
                let r = Relacia {
                    kanal: kanal.to_string(),
                    zaciatok,
                    koniec,
                    nazov: String::new(),
                    podnazov: None,
                    popis: None,
                    kategorie: Vec::new(),
                    epizoda: None,
                    ikona: None,
                    archiv: false,
                };
                Kde::Relacia { r, poradie: [usize::MAX; 3], onscreen: false }
            }
            _ => Kde::Preskoc,
        }
    }

    fn zaciatok_pola(&mut self, meno: &str, u: &Udalost<'_>) {
        let jazyk = self.filter.poradie_jazyka(u.atribut("lang"));
        self.pole = match (&mut self.kde, meno) {
            (Kde::Kanal { .. }, "display-name") => Some(Pole::MenoKanala(jazyk)),
            (Kde::Kanal { k, .. }, "icon") => {
                if k.ikona.is_none() {
                    k.ikona = u.atribut("src").map(|s| {
                        let mut s = s.to_string();
                        orez(&mut s, NAJDLHSI_UDAJ);
                        s
                    });
                }
                None
            }
            (Kde::Relacia { .. }, "title") => Some(Pole::Nazov(jazyk)),
            (Kde::Relacia { .. }, "sub-title") => Some(Pole::Podnazov(jazyk)),
            (Kde::Relacia { .. }, "desc") if self.filter.popisy => Some(Pole::Popis(jazyk)),
            (Kde::Relacia { .. }, "category") => Some(Pole::Kategoria),
            (Kde::Relacia { .. }, "episode-num") => match u.atribut("system") {
                Some("onscreen") => Some(Pole::Epizoda { onscreen: true }),
                Some("xmltv_ns") | None => Some(Pole::Epizoda { onscreen: false }),
                Some(_) => None,
            },
            (Kde::Relacia { r, .. }, "icon") => {
                if r.ikona.is_none() {
                    r.ikona = u.atribut("src").map(|s| {
                        let mut s = s.to_string();
                        orez(&mut s, NAJDLHSI_UDAJ);
                        s
                    });
                }
                None
            }
            _ => None,
        };
        self.text.clear();
    }

    fn koniec_pola(&mut self) {
        let Some(pole) = self.pole.take() else { return };
        let t = self.text.trim().to_string();
        self.text.clear();
        if t.is_empty() {
            return;
        }
        let nastav =
            |ciel: &mut Option<String>, poradie: &mut usize, nove: usize, mut t: String, najviac: usize| {
                if nove < *poradie {
                    orez(&mut t, najviac);
                    *ciel = Some(t);
                    *poradie = nove;
                }
            };
        match (&mut self.kde, pole) {
            (Kde::Kanal { k, poradie_mena }, Pole::MenoKanala(j)) => {
                nastav(&mut k.meno, poradie_mena, j, t, NAJDLHSI_NAZOV)
            }
            (Kde::Relacia { r, poradie, .. }, Pole::Nazov(j)) => {
                if j < poradie[0] {
                    let mut t = t;
                    orez(&mut t, NAJDLHSI_NAZOV);
                    r.nazov = t;
                    poradie[0] = j;
                }
            }
            (Kde::Relacia { r, poradie, .. }, Pole::Podnazov(j)) => {
                nastav(&mut r.podnazov, &mut poradie[1], j, t, NAJDLHSI_NAZOV)
            }
            (Kde::Relacia { r, poradie, .. }, Pole::Popis(j)) => {
                nastav(&mut r.popis, &mut poradie[2], j, t, NAJDLHSI_POPIS)
            }
            (Kde::Relacia { r, .. }, Pole::Kategoria) => {
                if r.kategorie.len() < NAJVIAC_KATEGORII && !r.kategorie.contains(&t) {
                    let mut t = t;
                    orez(&mut t, NAJDLHSI_UDAJ);
                    r.kategorie.push(t);
                }
            }
            (Kde::Relacia { r, onscreen, .. }, Pole::Epizoda { onscreen: je_onscreen }) => {
                let e = if je_onscreen { Some(t) } else { epizoda_xmltv_ns(&t) };
                if let Some(mut e) = e
                    && (r.epizoda.is_none() || (je_onscreen && !*onscreen))
                {
                    orez(&mut e, NAJDLHSI_UDAJ);
                    r.epizoda = Some(e);
                    *onscreen = je_onscreen;
                }
            }
            _ => {}
        }
    }

    fn koniec_prvku(&mut self) {
        self.pole = None;
        match std::mem::replace(&mut self.kde, Kde::Mimo) {
            Kde::Kanal { k, .. } => {
                if self.program.kanaly.len() >= NAJVIAC_KANALOV {
                    self.program.skrateny = true;
                } else {
                    self.pamat += std::mem::size_of::<KanalProgramu>()
                        + k.id.len()
                        + k.meno.as_ref().map_or(0, String::len)
                        + k.ikona.as_ref().map_or(0, String::len);
                    self.program.kanaly.push(k);
                }
            }
            Kde::Relacia { r, .. } => {
                let p = r.pamat();
                if self.pamat + p > self.limity.bajtov_relacii {
                    self.program.skrateny = true;
                } else {
                    self.pamat += p;
                    self.pocet += 1;
                    self.program.relacie.entry(r.kanal.clone()).or_default().push(r);
                }
            }
            Kde::Mimo | Kde::Preskoc => {}
        }
    }
}

/// Prúdový čítač programu XMLTV – bajty po kúskoch ([`CitacProgramu::pridaj`]), na konci [`CitacProgramu::dokonci`].
#[derive(Debug)]
pub struct CitacProgramu {
    xml: CitacXml,
    zber: Zber,
}

impl CitacProgramu {
    pub fn novy(filter: FiltrProgramu, limity: LimityProgramu) -> CitacProgramu {
        let mut xml = CitacXml::novy();
        xml.najviac_bajtov = limity.bajtov_xml;
        CitacProgramu {
            xml,
            zber: Zber {
                filter,
                limity,
                hlbka: 0,
                kde: Kde::Mimo,
                pole: None,
                text: String::new(),
                program: Program::default(),
                pamat: 0,
                pocet: 0,
            },
        }
    }

    /// Ďalšie bajty programu (XML, nie gzip).
    pub fn pridaj(&mut self, kus: &[u8]) -> Result<(), Chyba> {
        let zber = &mut self.zber;
        self.xml.pridaj(kus, &mut |u| zber.udalost(u))
    }

    /// Koniec súboru: XML musí byť úplné; vráti program zoradený a s doplnenými koncami relácií.
    pub fn dokonci(mut self) -> Result<Program, Chyba> {
        self.xml.dokonci()?;
        let mut p = self.zber.program;
        p.nahradenych = self.xml.nahradenych();
        p.uprac(self.zber.filter.od);
        Ok(p)
    }

    /// Odhad pamäte uložených relácií a staníc (bajty).
    pub fn pamat(&self) -> usize {
        self.zber.pamat
    }

    /// Bajty XML, ktoré čakajú na koniec značky alebo textu.
    pub fn cakajucich(&self) -> usize {
        self.xml.cakajucich()
    }
}

/// Prečíta aspoň `n` bajtov (alebo do konca) do `b`; vráti počet.
fn citaj_aspon(r: &mut dyn Read, b: &mut [u8], n: usize) -> Result<usize, Chyba> {
    let mut mam = 0;
    while mam < n {
        match r.read(&mut b[mam..]) {
            Ok(0) => break,
            Ok(k) => mam += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(chyba_citania(e)),
        }
    }
    Ok(mam)
}

fn chyba_citania(e: io::Error) -> Chyba {
    Chyba::Siet(format!("čítanie programu: {e}"))
}

/// Prečíta program XMLTV z prúdu (telo odpovede, súbor): zbalený gzip (`1F 8B` na začiatku) sa rozbalí po
/// kúskoch, inak sa XML číta priamo po 64 KiB.
pub fn rozober_program(
    r: &mut dyn Read,
    filter: FiltrProgramu,
    limity: LimityProgramu,
) -> Result<Program, Chyba> {
    let mut c = CitacProgramu::novy(filter, limity);
    let mut b = vec![0u8; 64 * 1024];
    let n = citaj_aspon(r, &mut b, 2)?;
    if b[..n].starts_with(&[0x1F, 0x8B]) {
        let mut zbalene = b[..n].to_vec();
        drop(b);
        let zvysok = (limity.bajtov_gzip as u64).saturating_sub(n as u64) + 1;
        r.take(zvysok).read_to_end(&mut zbalene).map_err(chyba_citania)?;
        if zbalene.len() > limity.bajtov_gzip {
            return Err(Chyba::Limit(format!("zbalený program má viac ako {} B", limity.bajtov_gzip)));
        }
        let mut chyba_citaca = None;
        let najviac = usize::try_from(limity.bajtov_xml).unwrap_or(usize::MAX);
        let v = orchidea_formaty::deflate::gzip_rozbal_prudom(&zbalene, najviac, &mut |kus| {
            c.pridaj(kus).map_err(|e| {
                chyba_citaca = Some(e);
                orchidea_jadro::Chyba::Vypocet("čítanie programu zastavené".into())
            })
        });
        if let Some(e) = chyba_citaca {
            return Err(e);
        }
        v.map_err(|e| match e {
            orchidea_jadro::Chyba::Limit(t) => Chyba::Limit(format!("program gzip: {t}")),
            e => Chyba::Odpoved(format!("program gzip: {e}")),
        })?;
    } else {
        c.pridaj(&b[..n])?;
        loop {
            match r.read(&mut b) {
                Ok(0) => break,
                Ok(k) => c.pridaj(&b[..k])?,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(chyba_citania(e)),
            }
        }
    }
    c.dokonci()
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn casy_xmltv() {
        // 4. 12. 2026 19:00 UTC = 1 796 410 800
        assert_eq!(cas_xmltv("20261204200000 +0100"), Some(1_796_410_800));
        assert_eq!(cas_xmltv("20261204190000"), Some(1_796_410_800), "bez pásma = UTC");
        assert_eq!(cas_xmltv("20261204190000 UTC"), Some(1_796_410_800));
        assert_eq!(cas_xmltv("20261204133000 -0530"), Some(1_796_410_800));
        assert_eq!(cas_xmltv("20261204200000 +01:00"), Some(1_796_410_800));
        assert_eq!(cas_xmltv("202612041900"), Some(1_796_410_800));
        assert_eq!(cas_xmltv("20261204"), Some(1_796_342_400));
        assert_eq!(cas_xmltv("20240229000000 +0000"), Some(1_709_164_800), "priestupný rok");
        assert_eq!(cas_xmltv("2026"), Some(1_767_225_600), "len rok – začiatočná časť");
        for zly in [
            "",
            "20230229000000",
            "20261304190000",
            "20261204250000",
            "20261204190000 BST",
            "2026120419000",
            "20261204190000 +2500",
            "x",
        ] {
            assert_eq!(cas_xmltv(zly), None, "{zly:?}");
        }
        assert_eq!(epizoda_xmltv_ns("0.4/10.0/1"), Some("S01E05".into()));
        assert_eq!(epizoda_xmltv_ns(".2."), Some("E03".into()));
        assert_eq!(epizoda_xmltv_ns("x"), None);
    }

    #[test]
    fn teraz_a_dalej_a_okno() {
        let r = |z: i64, k: Option<i64>, n: &str| Relacia {
            kanal: "a".into(),
            zaciatok: z,
            koniec: k,
            nazov: n.into(),
            podnazov: None,
            popis: None,
            kategorie: vec![],
            epizoda: None,
            ikona: None,
            archiv: false,
        };
        let p = Program::z_relacii(vec![
            r(200, None, "B"),
            r(100, Some(150), "A"),
            r(300, None, "C"),
            r(200, None, "B2"),
        ]);
        assert_eq!(p.relacie("a").iter().map(|x| x.nazov.as_str()).collect::<Vec<_>>(), ["A", "B", "C"]);
        assert_eq!(p.relacie("a")[1].koniec, Some(300), "koniec = začiatok ďalšej");
        let (t, d) = p.teraz_a_dalej("a", 120);
        assert_eq!((t.map(|x| x.nazov.as_str()), d.map(|x| x.nazov.as_str())), (Some("A"), Some("B")));
        let (t, d) = p.teraz_a_dalej("a", 170);
        assert_eq!((t.is_none(), d.map(|x| x.nazov.as_str())), (true, Some("B")), "medzera v programe");
        let (t, d) = p.teraz_a_dalej("a", 999);
        assert_eq!((t, d), (None, None), "posledná bez konca nebeží");
        assert_eq!(p.v_okne("a", 140, 250).len(), 2);
        assert!(p.v_okne("b", 0, 1).is_empty());
        assert_eq!(p.pocet_relacii(), 3);
    }
}

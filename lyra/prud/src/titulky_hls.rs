//! **H450 – titulky vo filmoch IPTV cez HLS** (skúška vlastníka 25. 12., 02 X96: v 7 filmoch zo 4 zdrojov sa
//! titulky nezobrazili nikde, hoci server ich ponúka – napr. čeština).
//!
//! Hlavný zoznam HLS ponúka titulky ako alternatívne vydania `EXT-X-MEDIA:TYPE=SUBTITLES` (RFC 8216 §4.3.4.1)
//! v skupine, na ktorú odkazuje variant (`SUBTITLES="…"`, §4.3.4.2). Vydanie má vlastný mediálny zoznam
//! s **segmentmi WebVTT** (§3.5); niektoré servery dávajú namiesto zoznamu rovno **jeden súbor WebVTT**.
//!
//! - **Ponuka:** [`vydania_variantu`] – vydania skupiny vybraného variantu (variant bez skupiny alebo so skupinou,
//!   ktorú zoznam nemá → prvá skupina titulkov zoznamu, ako zvuk H408), s jazykom, menom, `DEFAULT`, `FORCED`
//!   a príznakom pre nepočujúcich (`CHARACTERISTICS` s `public.accessibility.describes-music-and-sound`).
//!   [`VolbaTitulkovHls`] ich drží pre prehrávač (OSD).
//! - **Sťahovanie je oddelené od obrazu a zvuku:** vlastné vlákno „lyra-tit-hls“ sa spustí až pri prvej voľbe
//!   titulkov a prvú požiadavku pošle najskôr [`ODKLAD_STARTU`] po otvorení filmu (štart filmu a zvuk majú
//!   prednosť). Sťahuje **po jednom segmente** s pokojom [`POKOJ`] medzi nimi, len okno od polohy prehrávania
//!   ([`SPAT`] dozadu, [`DOPREDU`] dopredu); potom spí, kým sa poloha nepohne (chladná krabička). Sťahovač je ten
//!   istý ako pre film (`PoJednom` – účet IPTV má jedno spojenie, H446 A Fable zvuk); segment titulkov má jednotky
//!   kB. Klient neopakuje (jeden pokus – opakovanie by zdržalo segmenty obrazu v tom istom spojení).
//!   **H456 (posudok Fable N3):** `PoJednom` drží zámok poradia cez dočítanie, požiadavku a obal – požiadavka na
//!   titulky a na segment filmu nikdy nebežia naraz. Aby titulky nezdržali vlákno filmu, požiadavka ide len keď
//!   fronta filmu má zásobu aspoň [`ZASOBA_NS`] (alebo je plná, prečítaná do konca) – [`SmieSietovat`]; inak sa
//!   čaká [`CAKANIE_NA_ZASOBU`].
//! - **Chyba titulkov je len riadok** (`HLS: titulky – …`, bez adries) a počítadlo `chyby` riadku
//!   `FILM_TITULKY_HLS`; film hrá ďalej. Zoznam sa skúsi najviac [`POKUSOV_ZOZNAMU`]-krát, po
//!   [`NAJVIAC_CHYB_ZA_SEBOU`] zlyhaných segmentoch za sebou sa sťahovanie titulkov zastaví.
//! - **Časovanie (RFC 8216 §3.5):** hlavička segmentu `X-TIMESTAMP-MAP=MPEGTS:<90 kHz>,LOCAL:<čas>` hovorí, ktorému
//!   času MPEG-2 PES ostatných vydaní zodpovedá čas značky `LOCAL`; čas značky na osi kontajnera = čas MPEG-2
//!   (ns) plus (čas značky − `LOCAL`). 33-bitový čas MPEG-2 sa rozbalí k očakávanej polohe segmentu (začiatok osi
//!   kontajnera + začiatok segmentu v zozname) – „klient má počítať s pretečením PES“. Bez mapy: čas značky 0 =
//!   čas MPEG-2 0 (norma). Jeden súbor WebVTT bez zoznamu (mimo normy) bez mapy: čas značky 0 = začiatok osi
//!   kontajnera \[H\].
//! - Značky, ktoré sa opakujú vo viacerých segmentoch (norma to dovoľuje), sa pridajú raz.
//!
//! Udalosti sú v **ns osi kontajnera** (ako pakety obrazu); prehrávač ich prevedie na čas filmu ako ostatné titulky.

use std::collections::HashSet;
use std::io::Read;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::hls::{self, DruhVydania, Hls, MedialnyZoznam, Vydanie};
use orchidea_media::titulky::vtt::{self, MapaCasuVtt};
use orchidea_media::titulky::{NAJVIAC_UDALOSTI, Titulok};

use crate::hls::{Hlasenie, Stahovac};

/// Prvá požiadavka na titulky najskôr toľko po otvorení filmu (štart obrazu a zvuku má prednosť).
pub const ODKLAD_STARTU: Duration = Duration::from_secs(3);
/// Dopredu od polohy prehrávania sa sťahujú segmenty najviac na toľko.
pub const DOPREDU: Duration = Duration::from_secs(90);
/// Dozadu od polohy (titulok, ktorý začal skôr, môže byť práve na obrazovke).
pub const SPAT: Duration = Duration::from_secs(10);
/// Pokoj medzi dvoma segmentmi.
pub const POKOJ: Duration = Duration::from_millis(250);
/// Koľkokrát skúsiť stiahnuť zoznam (alebo súbor) titulkov.
pub const POKUSOV_ZOZNAMU: u32 = 3;
/// Po toľkých zlyhaných segmentoch za sebou sa sťahovanie titulkov zastaví.
pub const NAJVIAC_CHYB_ZA_SEBOU: u32 = 5;
/// **H456:** požiadavka na titulky len so zásobou fronty filmu aspoň toľko (ns) – ako zoznamy zvuku vopred.
pub const ZASOBA_NS: i64 = 30_000_000_000;
/// H456: fronta filmu ešte nemá zásobu – ďalší pohľad o toľko.
pub const CAKANIE_NA_ZASOBU: Duration = Duration::from_secs(1);
/// **H456:** smie vlákno titulkov teraz poslať požiadavku (fronta filmu má zásobu)? `None` = vždy (bez fronty).
pub type SmieSietovat = Arc<dyn Fn() -> bool + Send + Sync>;
/// Odstup medzi pokusmi o zoznam.
const ODSTUP_ZOZNAMU: Duration = Duration::from_secs(10);
/// Najviac riadkov o chybe segmentu za film (ďalšie len počítadlo).
const NAJVIAC_RIADKOV_CHYB: u32 = 5;
/// Najväčší segment WebVTT (B).
const NAJVIAC_SEGMENT: usize = 2 << 20;
/// Poloha sa pohla aspoň o toľko → vlákno sa zobudí (inak spí).
const ZOBUDENIE_NS: i64 = 5_000_000_000;
/// Charakteristika vydania pre nepočujúcich (RFC 8216 §4.3.4.1, UTI Apple).
const PRE_NEPOCUJUCICH: &str = "public.accessibility.describes-music-and-sound";

/// Vydanie titulkov HLS na výber (adresa je skrytá – nikdy do výpisu).
#[derive(Clone, PartialEq, Eq)]
pub struct TitulkoveVydanie {
    pub meno: String,
    pub jazyk: Option<String>,
    /// `DEFAULT=YES`
    pub predvolene: bool,
    /// `AUTOSELECT=YES`
    pub automaticky: bool,
    /// `FORCED=YES` – vynútené titulky (preklad cudzej reči a nápisov)
    pub vynutene: bool,
    /// `CHARACTERISTICS` s `public.accessibility.describes-music-and-sound`
    pub pre_nepocujucich: bool,
    adresa: String,
}

impl std::fmt::Debug for TitulkoveVydanie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TitulkoveVydanie")
            .field("meno", &self.meno)
            .field("jazyk", &self.jazyk)
            .field("predvolene", &self.predvolene)
            .field("vynutene", &self.vynutene)
            .field("pre_nepocujucich", &self.pre_nepocujucich)
            .finish_non_exhaustive()
    }
}

impl TitulkoveVydanie {
    /// Vydanie titulkov so zoznamom (`TYPE=SUBTITLES` s `URI`); iné `None`.
    pub fn z_vydania(v: &Vydanie) -> Option<TitulkoveVydanie> {
        if v.druh != DruhVydania::Titulky {
            return None;
        }
        Some(TitulkoveVydanie {
            meno: v.meno.clone(),
            jazyk: v.jazyk.clone().filter(|j| !j.trim().is_empty()),
            predvolene: v.predvolene,
            automaticky: v.automaticky,
            vynutene: v.vynutene,
            pre_nepocujucich: v
                .charakteristiky
                .as_deref()
                .is_some_and(|c| c.split(',').any(|x| x.trim() == PRE_NEPOCUJUCICH)),
            adresa: v.adresa.clone()?,
        })
    }

    /// Vydanie na skúšky prehrávača (adresa `adresa`).
    pub fn nove(meno: &str, jazyk: Option<&str>, vynutene: bool, adresa: &str) -> TitulkoveVydanie {
        TitulkoveVydanie {
            meno: meno.to_string(),
            jazyk: jazyk.map(str::to_string),
            predvolene: false,
            automaticky: false,
            vynutene,
            pre_nepocujucich: false,
            adresa: adresa.to_string(),
        }
    }
}

/// Vydania titulkov pre variant so skupinou `skupina` (`SUBTITLES="…"`); variant bez skupiny alebo so skupinou,
/// ktorú zoznam nemá → prvá skupina titulkov zoznamu.
pub fn vydania_variantu(vydania: &[Vydanie], skupina: Option<&str>) -> Vec<TitulkoveVydanie> {
    let je_titulkova = |g: &str| vydania.iter().any(|v| v.druh == DruhVydania::Titulky && v.skupina == g);
    let g = skupina.filter(|g| je_titulkova(g)).or_else(|| {
        vydania
            .iter()
            .find(|v| v.druh == DruhVydania::Titulky && v.adresa.is_some())
            .map(|v| v.skupina.as_str())
    });
    let Some(g) = g else { return Vec::new() };
    vydania.iter().filter(|v| v.skupina == g).filter_map(TitulkoveVydanie::z_vydania).collect()
}

/// Posun (ns), ktorý treba pridať k času značky WebVTT, aby bol na osi kontajnera: čas MPEG-2 mapy rozbalený
/// k `ref_ns` (očakávaná poloha segmentu na osi kontajnera) mínus `LOCAL` (RFC 8216 §3.5).
pub fn posun_mapy(m: MapaCasuVtt, ref_ns: i64) -> i64 {
    const MODUL: i128 = 1 << 33;
    let ref_t = i128::from(ref_ns) * 9 / 100_000;
    let t = i128::from(m.mpegts) % MODUL;
    let k = (ref_t - t + MODUL / 2).div_euclid(MODUL);
    let ns = (t + k * MODUL) * 100_000 / 9;
    i64::try_from(ns - i128::from(m.lokalny_ns)).unwrap_or(0)
}

/// Rozloží WebVTT a prevedie časy značiek na os kontajnera: s mapou ([`posun_mapy`] k `ref_ns`), bez nej
/// `bez_mapy_ns`. Vráti udalosti a či mal súbor mapu.
pub fn udalosti_na_osi(bajty: &[u8], ref_ns: i64, bez_mapy_ns: i64) -> Vysledok<(Vec<Titulok>, bool)> {
    let mapa = vtt::mapa_casu(bajty);
    let posun = mapa.map_or(bez_mapy_ns, |m| posun_mapy(m, ref_ns));
    let mut t = vtt::rozober(bajty)?.udalosti;
    for u in &mut t {
        u.od_ns = u.od_ns.saturating_add(posun);
        u.do_ns = u.do_ns.saturating_add(posun);
    }
    Ok((t, mapa.is_some()))
}

/// Dôvod chyby do riadku – bez adries (text sa utne pred adresou).
fn dovod(e: &Chyba) -> String {
    let d = e.to_string();
    let rez = ["„", "://", "http", "?"].iter().filter_map(|z| d.find(z)).min();
    let d = match rez {
        Some(i) => format!("{}…", d[..i].trim_end()),
        None => d,
    };
    d.chars().take(160).collect()
}

/// Budík vlákna: zmena (voľba, poloha) alebo koniec.
#[derive(Default)]
struct Budik {
    m: Mutex<(bool, bool)>,
    c: Condvar,
}

impl Budik {
    fn zobud(&self) {
        self.m.lock().unwrap_or_else(|e| e.into_inner()).0 = true;
        self.c.notify_all();
    }

    fn skonci(&self) {
        self.m.lock().unwrap_or_else(|e| e.into_inner()).1 = true;
        self.c.notify_all();
    }

    /// Spí do zmeny (alebo najviac `najdlhsie`); `false` = koniec.
    fn cakaj(&self, najdlhsie: Option<Duration>) -> bool {
        let mut g = self.m.lock().unwrap_or_else(|e| e.into_inner());
        let od = Instant::now();
        while !g.0 && !g.1 {
            match najdlhsie {
                Some(d) => {
                    let Some(zvysok) = d.checked_sub(od.elapsed()).filter(|z| !z.is_zero()) else { break };
                    g = self.c.wait_timeout(g, zvysok).unwrap_or_else(|e| e.into_inner()).0;
                }
                None => g = self.c.wait(g).unwrap_or_else(|e| e.into_inner()),
            }
        }
        g.0 = false;
        !g.1
    }
}

#[derive(Default)]
struct Stav {
    vydania: Vec<TitulkoveVydanie>,
    st: Option<Arc<dyn Stahovac>>,
    /// H456: zásoba fronty filmu ([`SmieSietovat`])
    smie: Option<SmieSietovat>,
    hlasenie: Option<Hlasenie>,
    /// začiatok osi kontajnera (ns) – čas kontajnera začiatku zoznamu
    zaciatok_ns: i64,
    otvorene: Option<Instant>,
    vybrate: Option<usize>,
    /// posledné vybraté vydanie (aj po vypnutí – opätovné zapnutie bez nového sťahovania)
    naposledy: Option<usize>,
    /// mení sa s vydaním, ktorého udalosti sa zbierajú (vlákno začne odznova)
    generacia: u64,
    udalosti: Vec<Titulok>,
    kluce: HashSet<(i64, i64, String)>,
    odovzdane: usize,
    druh: Option<&'static str>,
    segmentov: u32,
    chyb: u32,
    riadkov_chyb: u32,
    vlakno: bool,
}

impl Stav {
    fn hlas(&self, r: &str) {
        if let Some(h) = &self.hlasenie {
            h(r);
        }
    }
}

/// Čo zobrazí riadok `FILM_TITULKY_HLS` (raz za film).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StatistikaTitulkovHls {
    pub ponuknutych: usize,
    /// naposledy vybraté vydanie (poradie od 0)
    pub vybrate: Option<usize>,
    pub jazyk: Option<String>,
    pub vynutene: bool,
    /// `segmenty` (zoznam WebVTT) alebo `subor` (jeden súbor WebVTT)
    pub druh: Option<&'static str>,
    /// stiahnuté segmenty (súbor = 1)
    pub segmenty: u32,
    pub chyby: u32,
    pub udalosti: usize,
}

impl StatistikaTitulkovHls {
    /// `FILM_TITULKY_HLS ponuknutych=n vybrate=<i od 1|-> jazyk=<kód|-> segmenty=n chyby=n vynutene=ano|nie
    /// druh=segmenty|subor|- udalosti=n` – bez adries a mien.
    pub fn riadok(&self) -> String {
        format!(
            "FILM_TITULKY_HLS ponuknutych={} vybrate={} jazyk={} segmenty={} chyby={} vynutene={} druh={} udalosti={}",
            self.ponuknutych,
            self.vybrate.map_or("-".to_string(), |i| (i + 1).to_string()),
            self.jazyk
                .as_deref()
                .map(crate::volba_zvuku::zakladny_jazyk)
                .filter(|j| !j.is_empty())
                .map_or_else(
                    || "-".to_string(),
                    |j| j.chars().filter(char::is_ascii_alphanumeric).take(8).collect()
                ),
            self.segmenty,
            self.chyby,
            if self.vynutene { "ano" } else { "nie" },
            self.druh.unwrap_or("-"),
            self.udalosti
        )
    }
}

/// **Titulky HLS pre prehrávač** (popis modulu): vydania na výber, voľba, sťahovanie vo vlákne a nové udalosti.
/// Zdieľa ju kontajner HLS ([`crate::VolbyHls::titulky`]) a prehrávač.
pub struct VolbaTitulkovHls {
    stav: Mutex<Stav>,
    /// poloha prehrávania (ns osi kontajnera); `i64::MIN` = ešte nie je
    poloha_ns: AtomicI64,
    /// poloha pri poslednom zobudení vlákna
    zobudene_ns: AtomicI64,
    budik: Arc<Budik>,
    /// prvá požiadavka najskôr toľko po otvorení ([`ODKLAD_STARTU`])
    odklad: Duration,
}

impl std::fmt::Debug for VolbaTitulkovHls {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = self.stav.lock().unwrap_or_else(|e| e.into_inner());
        write!(
            f,
            "VolbaTitulkovHls(vydaní {}, vybraté {:?}, udalostí {})",
            s.vydania.len(),
            s.vybrate,
            s.udalosti.len()
        )
    }
}

impl Drop for VolbaTitulkovHls {
    fn drop(&mut self) {
        self.budik.skonci();
    }
}

impl VolbaTitulkovHls {
    pub fn nova() -> Arc<VolbaTitulkovHls> {
        Self::s_odkladom(ODKLAD_STARTU)
    }

    /// Ako [`VolbaTitulkovHls::nova`] s iným odkladom prvej požiadavky po otvorení (skúšky).
    pub fn s_odkladom(odklad: Duration) -> Arc<VolbaTitulkovHls> {
        Arc::new(VolbaTitulkovHls {
            stav: Mutex::default(),
            poloha_ns: AtomicI64::new(i64::MIN),
            zobudene_ns: AtomicI64::new(i64::MIN),
            budik: Arc::default(),
            odklad,
        })
    }

    fn s(&self) -> std::sync::MutexGuard<'_, Stav> {
        self.stav.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Kontajner HLS po otvorení: vydania variantu, sťahovač filmu, začiatok osi kontajnera a hlásenie riadkov.
    /// Tie isté vydania (nové otvorenie toho istého filmu) voľbu a stiahnuté udalosti ponechajú.
    pub fn nastav(
        &self,
        vydania: Vec<TitulkoveVydanie>,
        st: Arc<dyn Stahovac>,
        zaciatok_ns: i64,
        hlasenie: Option<Hlasenie>,
    ) {
        let mut s = self.s();
        if s.vydania != vydania || s.zaciatok_ns != zaciatok_ns {
            s.vydania = vydania;
            s.vybrate = None;
            s.naposledy = None;
            s.generacia += 1;
            s.udalosti.clear();
            s.kluce.clear();
            s.odovzdane = 0;
            s.druh = None;
        }
        s.st = Some(st);
        s.zaciatok_ns = zaciatok_ns;
        s.hlasenie = hlasenie;
        s.otvorene = Some(Instant::now());
        drop(s);
        self.budik.zobud();
    }

    /// **H456:** požiadavky na titulky len keď `smie()` (fronta filmu má zásobu); `None` = vždy.
    pub fn nastav_zasobu(&self, smie: Option<SmieSietovat>) {
        self.s().smie = smie;
    }

    /// Vydania titulkov na výber (prázdne = film titulky HLS nemá alebo sa ešte neotvoril).
    pub fn vydania(&self) -> Vec<TitulkoveVydanie> {
        self.s().vydania.clone()
    }

    /// Vybraté vydanie (`None` = vypnuté).
    pub fn vybrate(&self) -> Option<usize> {
        self.s().vybrate
    }

    /// Zvolí vydanie `i` (`None` = vypnúť). Prehrávač po každej voľbe dostane od [`VolbaTitulkovHls::nove_udalosti`]
    /// všetky udalosti vydania znova (má prázdny zoznam). Prvá voľba spustí vlákno sťahovania.
    pub fn vyber(self: &Arc<Self>, i: Option<usize>) {
        let mut s = self.s();
        let i = i.filter(|&i| i < s.vydania.len());
        if i.is_some() && i != s.naposledy {
            s.generacia += 1;
            s.udalosti.clear();
            s.kluce.clear();
            s.druh = None;
            s.naposledy = i;
        }
        s.vybrate = i;
        s.odovzdane = 0;
        if i.is_some() && !s.vlakno {
            let (w, b) = (Arc::downgrade(self), self.budik.clone());
            match std::thread::Builder::new().name("lyra-tit-hls".into()).spawn(move || vlakno(w, b)) {
                Ok(_) => s.vlakno = true,
                Err(e) => {
                    s.chyb += 1;
                    s.hlas(&format!("HLS: titulky – vlákno sa nespustilo ({e})"));
                }
            }
        }
        drop(s);
        self.budik.zobud();
    }

    /// Poloha prehrávania (ns osi kontajnera) – prehrávač ju dáva v kole, kým sú titulky HLS zapnuté.
    pub fn poloha(&self, cas_ns: i64) {
        self.poloha_ns.store(cas_ns, Ordering::Relaxed);
        let z = self.zobudene_ns.load(Ordering::Relaxed);
        if z == i64::MIN || cas_ns.abs_diff(z) >= ZOBUDENIE_NS as u64 {
            self.zobudene_ns.store(cas_ns, Ordering::Relaxed);
            self.budik.zobud();
        }
    }

    /// Udalosti vybratého vydania, ktoré prehrávač ešte nedostal (ns osi kontajnera); vypnuté = nič.
    pub fn nove_udalosti(&self) -> Vec<Titulok> {
        let mut s = self.s();
        if s.vybrate.is_none() || s.odovzdane >= s.udalosti.len() {
            return Vec::new();
        }
        let v = s.udalosti[s.odovzdane..].to_vec();
        s.odovzdane = s.udalosti.len();
        v
    }

    /// Súhrn pre riadok `FILM_TITULKY_HLS`.
    pub fn statistika(&self) -> StatistikaTitulkovHls {
        let s = self.s();
        let v = s.naposledy.and_then(|i| s.vydania.get(i));
        StatistikaTitulkovHls {
            ponuknutych: s.vydania.len(),
            vybrate: s.naposledy,
            jazyk: v.and_then(|v| v.jazyk.clone()),
            vynutene: v.is_some_and(|v| v.vynutene),
            druh: s.druh,
            segmenty: s.segmentov,
            chyby: s.chyb,
            udalosti: s.udalosti.len(),
        }
    }

    /// Pridá udalosti vydania generácie `generacia` (iná = voľba sa medzitým zmenila → zahodiť); vráti počet nových.
    fn pridaj(&self, generacia: u64, udalosti: Vec<Titulok>) -> usize {
        let mut s = self.s();
        if s.generacia != generacia {
            return 0;
        }
        let mut n = 0;
        for u in udalosti {
            if u.do_ns <= u.od_ns || s.udalosti.len() >= NAJVIAC_UDALOSTI {
                continue;
            }
            if s.kluce.insert((u.od_ns, u.do_ns, u.text())) {
                s.udalosti.push(u);
                n += 1;
            }
        }
        n
    }

    /// Jeden krok vlákna (sieť bez zámku stavu).
    fn krok(&self, plan: &mut Option<Plan>) -> Option<Duration> {
        let (generacia, adresa, st, zaciatok, otvorene, smie) = {
            let s = self.s();
            let i = s.vybrate?;
            (
                s.generacia,
                s.vydania.get(i)?.adresa.clone(),
                s.st.clone()?,
                s.zaciatok_ns,
                s.otvorene,
                s.smie.clone(),
            )
        };
        // H456: požiadavka len so zásobou fronty filmu (spojenie je spoločné – film má prednosť)
        let smie = || smie.as_ref().is_none_or(|f| f());
        if plan.as_ref().is_none_or(|p| p.generacia != generacia) {
            *plan = Some(Plan { generacia, druh: DruhPlanu::Nenacitany(None), pokusov: 0, za_sebou: 0 });
        }
        let p = plan.as_mut()?;
        if let Some(zvysok) =
            otvorene.and_then(|o| self.odklad.checked_sub(o.elapsed())).filter(|z| !z.is_zero())
        {
            return Some(zvysok);
        }
        match &mut p.druh {
            DruhPlanu::Hotovy => None,
            DruhPlanu::Nenacitany(Some(kedy)) if *kedy > Instant::now() => Some(*kedy - Instant::now()),
            DruhPlanu::Nenacitany(_) if !smie() => Some(CAKANIE_NA_ZASOBU),
            DruhPlanu::Nenacitany(_) => {
                p.pokusov += 1;
                match self.nacitaj(&*st, &adresa, generacia, zaciatok) {
                    Ok(druh) => p.druh = druh,
                    Err(e) => {
                        let mut s = self.s();
                        s.chyb += 1;
                        s.hlas(&format!(
                            "HLS: titulky – zoznam sa nestiahol (pokus {}/{POKUSOV_ZOZNAMU}): {}",
                            p.pokusov,
                            dovod(&e)
                        ));
                        p.druh = if p.pokusov >= POKUSOV_ZOZNAMU {
                            DruhPlanu::Hotovy
                        } else {
                            DruhPlanu::Nenacitany(Some(Instant::now() + ODSTUP_ZOZNAMU))
                        };
                    }
                }
                Some(Duration::ZERO)
            }
            DruhPlanu::Segmenty(seg) => {
                let poloha = self.poloha_ns.load(Ordering::Relaxed);
                let t = if poloha == i64::MIN { 0 } else { poloha.saturating_sub(zaciatok) };
                let Some(i) = seg.dalsi(t) else {
                    if seg.zoznam.koniec {
                        return None;
                    }
                    // rastúci (živý) zoznam – znova po cieľovom trvaní (RFC 8216 §6.3.4)
                    let ciel = Duration::from_secs(seg.zoznam.cielove_trvanie_s.max(1));
                    if seg.nacitany.elapsed() < ciel {
                        return Some(ciel - seg.nacitany.elapsed());
                    }
                    if !smie() {
                        return Some(CAKANIE_NA_ZASOBU);
                    }
                    seg.nacitany = Instant::now();
                    if let Ok((Hls::Medialny(z), _)) = nacitaj_zoznam(&*st, &seg.adresa) {
                        seg.nastav(z);
                    }
                    return Some(Duration::ZERO);
                };
                if !smie() {
                    return Some(CAKANIE_NA_ZASOBU);
                }
                let s = seg.zoznam.segmenty[i].clone();
                seg.hotove.insert(s.cislo);
                let r = if s.sifrovanie.is_some() {
                    Err(Chyba::Chybajuce("titulky: šifrovaný segment (dešifrovanie titulkov nie je)".into()))
                } else {
                    stiahni(&*st, &s.adresa, s.rozsah, NAJVIAC_SEGMENT)
                        .and_then(|b| udalosti_na_osi(&b, zaciatok.saturating_add(seg.zaciatky[i]), 0))
                };
                match r {
                    Ok((u, _)) => {
                        p.za_sebou = 0;
                        self.pridaj(generacia, u);
                        self.s().segmentov += 1;
                    }
                    Err(e) => {
                        p.za_sebou += 1;
                        let mut g = self.s();
                        g.chyb += 1;
                        if g.riadkov_chyb < NAJVIAC_RIADKOV_CHYB {
                            g.riadkov_chyb += 1;
                            g.hlas(&format!("HLS: titulky – segment sa nestiahol: {}", dovod(&e)));
                        }
                        if p.za_sebou >= NAJVIAC_CHYB_ZA_SEBOU {
                            g.hlas(&format!(
                                "HLS: titulky – {NAJVIAC_CHYB_ZA_SEBOU} chýb za sebou, sťahovanie titulkov zastavené \
                                 (film hrá ďalej)"
                            ));
                            p.druh = DruhPlanu::Hotovy;
                        }
                    }
                }
                Some(POKOJ)
            }
        }
    }

    /// Stiahne adresu vydania: jeden súbor WebVTT (udalosti hneď) alebo mediálny zoznam segmentov.
    fn nacitaj(&self, st: &dyn Stahovac, adresa: &str, generacia: u64, zaciatok: i64) -> Vysledok<DruhPlanu> {
        let (b, kde) = stiahni_s_adresou(st, adresa, None, orchidea_media::titulky::NAJVIAC_BAJTOV)?;
        let zaciatok_tela = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&b);
        let prve = zaciatok_tela.iter().position(|c| !c.is_ascii_whitespace()).unwrap_or(0);
        if vtt::podpis(&String::from_utf8_lossy(&zaciatok_tela[prve..zaciatok_tela.len().min(prve + 16)])) {
            let (u, mapa) = udalosti_na_osi(&b, zaciatok, zaciatok)?;
            let n = u.len();
            self.pridaj(generacia, u);
            let mut s = self.s();
            s.segmentov += 1;
            s.druh = Some("subor");
            s.hlas(&format!(
                "HLS: titulky – jeden súbor WebVTT, udalostí {n}, mapa času {}",
                if mapa { "ano" } else { "nie" }
            ));
            return Ok(DruhPlanu::Hotovy);
        }
        let zaklad = kde.unwrap_or_else(|| adresa.to_string());
        let text = orchidea_media::m3u::dekoduj(&b)?.text;
        match hls::rozober_zhovievavo(&text, &zaklad)? {
            Hls::Medialny(z) => {
                let mut s = self.s();
                s.druh = Some("segmenty");
                s.hlas(&format!(
                    "HLS: titulky – zoznam segmentov WebVTT {} ({})",
                    z.segmenty.len(),
                    if z.koniec { "VOD" } else { "rastie" }
                ));
                drop(s);
                let mut seg = Segmenty {
                    zoznam: z,
                    zaciatky: Vec::new(),
                    hotove: HashSet::new(),
                    nacitany: Instant::now(),
                    adresa: adresa.to_string(),
                };
                let z = std::mem::replace(&mut seg.zoznam, prazdny_zoznam());
                seg.nastav(z);
                Ok(DruhPlanu::Segmenty(Box::new(seg)))
            }
            Hls::Hlavny(_) => Err(Chyba::PoskodeneData("titulky: vydanie odkazuje na hlavný zoznam".into())),
        }
    }
}

fn prazdny_zoznam() -> MedialnyZoznam {
    MedialnyZoznam {
        verzia: 1,
        cielove_trvanie_s: 0,
        prve_cislo: 0,
        prve_cislo_nespojitosti: 0,
        koniec: true,
        typ: None,
        len_kluce: false,
        nezavisle_segmenty: false,
        zaciatok: None,
        segmenty: Vec::new(),
    }
}

struct Plan {
    generacia: u64,
    druh: DruhPlanu,
    pokusov: u32,
    za_sebou: u32,
}

enum DruhPlanu {
    /// zoznam (alebo súbor) ešte nie je – `Some` = ďalší pokus nie skôr
    Nenacitany(Option<Instant>),
    /// súbor celý, alebo sa sťahovanie vzdalo
    Hotovy,
    Segmenty(Box<Segmenty>),
}

struct Segmenty {
    zoznam: MedialnyZoznam,
    /// začiatok segmentu v čase zoznamu (ns)
    zaciatky: Vec<i64>,
    /// stiahnuté (alebo zlyhané) segmenty podľa čísla (Media Sequence Number)
    hotove: HashSet<u64>,
    nacitany: Instant,
    adresa: String,
}

impl Segmenty {
    fn nastav(&mut self, z: MedialnyZoznam) {
        let mut t = 0i64;
        self.zaciatky = z
            .segmenty
            .iter()
            .map(|s| {
                let a = t;
                t = t.saturating_add(s.trvanie_ns as i64);
                a
            })
            .collect();
        self.zoznam = z;
    }

    /// Ďalší segment na stiahnutie pre polohu `t` (ns od začiatku zoznamu): VOD – najprv ten, v ktorom je `t`, a ďalšie
    /// do [`DOPREDU`], potom [`SPAT`] dozadu; rastúci zoznam – posledné tri cieľové trvania.
    fn dalsi(&self, t: i64) -> Option<usize> {
        let n = self.zoznam.segmenty.len();
        let koniec = |i: usize| self.zaciatky[i].saturating_add(self.zoznam.segmenty[i].trvanie_ns as i64);
        let volny = |i: &usize| !self.hotove.contains(&self.zoznam.segmenty[*i].cislo);
        if !self.zoznam.koniec {
            let okraj = self.zaciatky.last().map_or(0, |_| koniec(n - 1));
            let od = okraj.saturating_sub(3 * self.zoznam.cielove_trvanie_s.max(1) as i64 * 1_000_000_000);
            return (0..n).filter(|&i| koniec(i) > od).find(volny);
        }
        let dopredu = t.saturating_add(DOPREDU.as_nanos() as i64);
        let spat = t.saturating_sub(SPAT.as_nanos() as i64);
        (0..n)
            .filter(|&i| koniec(i) > t && self.zaciatky[i] < dopredu)
            .find(volny)
            .or_else(|| (0..n).rev().filter(|&i| koniec(i) > spat && self.zaciatky[i] <= t).find(volny))
    }
}

/// Vlákno „lyra-tit-hls“: kroky, medzi nimi spánok na budík; koniec, keď voľbu nikto nedrží.
fn vlakno(w: Weak<VolbaTitulkovHls>, budik: Arc<Budik>) {
    let mut plan = None;
    loop {
        let cakanie = {
            let Some(v) = w.upgrade() else { return };
            v.krok(&mut plan)
        };
        if cakanie == Some(Duration::ZERO) {
            continue;
        }
        if !budik.cakaj(cakanie) {
            return;
        }
    }
}

/// Stiahne celé telo (jeden pokus klienta – [`Stahovac::stiahni_s_adresou`] s `raz`) najviac `najviac` B a adresu
/// po presmerovaniach.
fn stiahni_s_adresou(
    st: &dyn Stahovac,
    adresa: &str,
    rozsah: Option<(u64, u64)>,
    najviac: usize,
) -> Vysledok<(Vec<u8>, Option<String>)> {
    let (telo, kde) = st.stiahni_s_adresou(adresa, rozsah, true)?;
    let mut v = Vec::new();
    telo.take(najviac as u64 + 1)
        .read_to_end(&mut v)
        .map_err(|e| Chyba::VstupVystup(format!("sieť: {e}")))?;
    if v.len() > najviac {
        return Err(Chyba::Limit(format!("titulky: zdroj má viac ako {najviac} B")));
    }
    Ok((v, kde))
}

fn stiahni(st: &dyn Stahovac, adresa: &str, rozsah: Option<(u64, u64)>, najviac: usize) -> Vysledok<Vec<u8>> {
    stiahni_s_adresou(st, adresa, rozsah, najviac).map(|(v, _)| v)
}

fn nacitaj_zoznam(st: &dyn Stahovac, adresa: &str) -> Vysledok<(Hls, String)> {
    let (b, kde) = stiahni_s_adresou(st, adresa, None, 4 << 20)?;
    let zaklad = kde.unwrap_or_else(|| adresa.to_string());
    let text = orchidea_media::m3u::dekoduj(&b)?.text;
    Ok((hls::rozober_zhovievavo(&text, &zaklad)?, zaklad))
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn mapa_a_pretecenie() {
        // LOCAL 0 ↔ 10 s MPEG-2: značka 1 s = 11 s osi
        let m = MapaCasuVtt { mpegts: 900_000, lokalny_ns: 0 };
        assert_eq!(posun_mapy(m, 10_000_000_000), 10_000_000_000);
        // LOCAL 5 s ↔ 15 s: posun 10 s
        let m = MapaCasuVtt { mpegts: 1_350_000, lokalny_ns: 5_000_000_000 };
        assert_eq!(posun_mapy(m, 12_000_000_000), 10_000_000_000);
        // obraz pretiekol (os kontajnera za 2^33), mapa ešte nie → rozbalí sa k osi
        let modul_ns = (1i128 << 33) * 100_000 / 9;
        let ref_ns = (modul_ns + 3_000_000_000) as i64;
        let m = MapaCasuVtt { mpegts: 90_000, lokalny_ns: 0 };
        assert_eq!(posun_mapy(m, ref_ns), (modul_ns + 1_000_000_000) as i64);
        // mapa tesne pred pretečením, os po ňom
        let m = MapaCasuVtt { mpegts: (1 << 33) - 90_000, lokalny_ns: 0 };
        assert_eq!(posun_mapy(m, ref_ns), (modul_ns - 1_000_000_000) as i64);
    }

    #[test]
    fn udalosti_s_mapou_a_bez() {
        let s = b"WEBVTT\nX-TIMESTAMP-MAP=MPEGTS:900000,LOCAL:00:00:00.000\n\n00:00:01.000 --> 00:00:02.500\nAhoj\n";
        let (u, mapa) = udalosti_na_osi(s, 10_000_000_000, 0).unwrap();
        assert!(mapa);
        assert_eq!((u[0].od_ns, u[0].do_ns), (11_000_000_000, 12_500_000_000));
        let (u, mapa) = udalosti_na_osi(b"WEBVTT\n\n00:01.000 --> 00:02.000\nA\n", 0, 7).unwrap();
        assert!(!mapa);
        assert_eq!(u[0].od_ns, 1_000_000_007);
    }

    #[test]
    fn dovod_bez_adresy() {
        let d = dovod(&Chyba::VstupVystup("sieť: server odpovedal 404 (http://x/y?t=tajne)".into()));
        assert!(!d.contains("tajne") && !d.contains("http"), "{d}");
    }

    #[test]
    fn statistika_riadok() {
        let s = StatistikaTitulkovHls {
            ponuknutych: 3,
            vybrate: Some(1),
            jazyk: Some("ces".into()),
            vynutene: true,
            druh: Some("segmenty"),
            segmenty: 12,
            chyby: 1,
            udalosti: 40,
        };
        assert_eq!(
            s.riadok(),
            "FILM_TITULKY_HLS ponuknutych=3 vybrate=2 jazyk=cs segmenty=12 chyby=1 vynutene=ano druh=segmenty \
             udalosti=40"
        );
        assert_eq!(
            StatistikaTitulkovHls::default().riadok(),
            "FILM_TITULKY_HLS ponuknutych=0 vybrate=- jazyk=- segmenty=0 chyby=0 vynutene=nie druh=- udalosti=0"
        );
    }

    fn seg(koniec: bool, n: usize) -> Segmenty {
        let mut t = String::from("#EXTM3U\n#EXT-X-TARGETDURATION:4\n");
        for k in 0..n {
            t += &format!("#EXTINF:4,\ns{k}.vtt\n");
        }
        if koniec {
            t += "#EXT-X-ENDLIST\n";
        }
        let Hls::Medialny(z) = hls::rozober(&t, "http://x/t.m3u8").unwrap() else { panic!() };
        let mut s = Segmenty {
            zoznam: prazdny_zoznam(),
            zaciatky: Vec::new(),
            hotove: HashSet::new(),
            nacitany: Instant::now(),
            adresa: String::new(),
        };
        s.nastav(z);
        s
    }

    #[test]
    fn okno_segmentov() {
        let mut s = seg(true, 100);
        // poloha 41 s: segment 10 (40–44 s), potom ďalšie do 131 s, potom späť do 31 s
        assert_eq!(s.dalsi(41_000_000_000), Some(10));
        for k in 10..33 {
            s.hotove.insert(k);
        }
        assert_eq!(s.dalsi(41_000_000_000), Some(9), "dopredu hotové → späť");
        s.hotove.extend([9, 8, 7]);
        assert_eq!(s.dalsi(41_000_000_000), None, "okno hotové");
        // živý zoznam: len okraj (3 × 4 s)
        let s = seg(false, 10);
        assert_eq!(s.dalsi(0), Some(7));
    }
}

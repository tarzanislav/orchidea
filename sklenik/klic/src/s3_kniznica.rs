//! **H460 – uložená knižnica titulov servera S3** (autor servera 26. 12. 2026: krabička sťahovala zoznam titulov
//! po desiatkach strán stále znova; vlastník: „celý zoznam raz, potom len zmeny – požiadavka akurát vtedy, keď si
//! chcem pozrieť film“).
//!
//! **Jedna spoločná pamäť** všetkých filmov a seriálov knižnice pre celý proces TV – párovanie verejných zoznamov
//! (H214, H224), index Moje zoznamy, súhrny seriálov Domova (H273), Novo pridané (H394) a Náhodný výber ju čítajú
//! **bez siete**; nikto iný už zoznam titulov po stranách nesťahuje.
//!
//! - **Prvé načítanie** (karta knižnicu ešte nemá, alebo je z iného servera): celá knižnica po stranách po
//!   [`STRANA`] zoradená podľa pridania (najnovšie prvé), účel [`crate::s3_strazca::Ucel::Prve`] (1 strana / 3 s,
//!   denný strop) – raz; potom na **2. oddiel karty** (slot [`SLOT`], adresy obrázkov bez podpisu).
//! - **Novinky** najviac raz za [`NOVINKY_KAZDYCH`]: [`filter_noviniek`] – 1 strana podľa pridania (dnešné verejné
//!   rozhranie servera vie `sort=added&order=desc`, nič ako „zmeny od“ ani `ETag` na zozname – \[F kód servera\]);
//!   končí pri prvej známej položke (zvyčajne **1 požiadavka za deň**); nové a posunuté (seriál s novým dielom) idú
//!   na začiatok. Viac ako [`NAJVIAC_STRAN_NOVINIEK`] strán bez známej → úplná kontrola najbližšiu noc.
//! - **Úplná kontrola** (zmazané a premenované tituly – rozhranie ich inak neukáže) najviac raz za
//!   [`CELA_KAZDYCH`], **len v noci** ([`NOC_OD`]–[`NOC_DO`] h) a rozložene (strana najviac raz za
//!   [`ODSTUP_KONTROLY`]); kým beží, platí stará pamäť.
//! - **Chyba** → odstup od [`PRVY_ODKLAD`] dvojnásobne až [`NAJDLHSI_ODKLAD`]; „odložené“ strážcom = len počkať
//!   (nie chyba). Nikdy okamžité opakovanie.
//! - **Pohotovosť, film, bez siete pozadia = nič** (rozhodne vlákno pred krokom).
//!
//! Táto časť je čistá (bez siete, karty a hodín) – vlákno S3 ju volá z `s3/kniznica_vlakna.rs`.

use std::time::{Duration, Instant};

use crate::s3_strazca::Ucel;

/// Slot uloženej knižnice v `ORCHIDEA/PAMAT/S3/`.
pub const SLOT: &str = "kniznica-titulov";
/// Najviac bajtov slotu (40 000 súhrnov s popisom deja).
pub const NAJVIAC_BAJTOV: usize = 24 << 20;
/// Najviac titulov v pamäti.
pub const NAJVIAC_POLOZIEK: usize = 40_000;
/// Strana prvého načítania a úplnej kontroly.
pub const STRANA: u32 = 200;
/// Strana noviniek (zvyčajne stačí jedna).
pub const STRANA_NOVINIEK: u32 = 50;
/// Novinky najviac raz za toľko.
pub const NOVINKY_KAZDYCH: Duration = Duration::from_secs(24 * 3600);
/// Najviac strán noviniek za jednu kontrolu (viac → úplná kontrola v noci).
pub const NAJVIAC_STRAN_NOVINIEK: usize = 3;
/// Úplná kontrola najviac raz za toľko.
pub const CELA_KAZDYCH: Duration = Duration::from_secs(7 * 24 * 3600);
/// Úplná kontrola len v noci (miestny čas, hodiny od–do).
pub const NOC_OD: u8 = 1;
pub const NOC_DO: u8 = 5;
/// Úplná kontrola: strana najviac raz za toľko (rozložene).
pub const ODSTUP_KONTROLY: Duration = Duration::from_secs(30);
/// Prvý odklad po chybe servera.
pub const PRVY_ODKLAD: Duration = Duration::from_secs(60);
/// Najdlhší odklad po chybách.
pub const NAJDLHSI_ODKLAD: Duration = Duration::from_secs(6 * 3600);
/// Značka zápisu na karte.
const ZNACKA: &str = "s3-kniznica-titulov-1";
/// **Posudok B1:** rozpracované prvé načítanie sa na kartu zapíše po toľkých stranách (reštart pokračuje).
pub const ZAPIS_PRECHODU_PO: usize = 10;
/// **Posudok D4:** popis deja na karte najviac toľko znakov (celý je v detaile zo servera).
pub const POPIS_NA_KARTE: usize = 200;
/// Úplná kontrola aj cez deň (v pokoji), keď posledná je staršia ako toto.
pub const CELA_CEZ_DEN_PO: Duration = Duration::from_secs(14 * 24 * 3600);
/// Kľúč strany v zápise ([`crate::s3_pamat::na_ulozenie`]).
const KLUC: &str = "#kniznica-titulov";

/// **Jediné miesto žiadosti noviniek.** Dnes 1 strana zoradená podľa pridania (najnovšie prvé). Keď autor servera
/// pridá filter zmien („od času“), zapojí sa sem (parameter do [`lyra_s3::FilterPoloziek`]) a [`Kniznica::krok`]
/// ostane rovnaký.
pub fn filter_noviniek(kurzor: Option<String>) -> lyra_s3::FilterPoloziek {
    lyra_s3::FilterPoloziek {
        triedenie: Some("added".into()),
        poradie: Some("desc".into()),
        limit: Some(STRANA_NOVINIEK),
        kurzor,
        ..Default::default()
    }
}

/// Strana prvého načítania a úplnej kontroly (filmy aj seriály spolu, podľa pridania).
fn filter_celej(kurzor: Option<String>) -> lyra_s3::FilterPoloziek {
    lyra_s3::FilterPoloziek { limit: Some(STRANA), ..filter_noviniek(kurzor) }
}

/// Prechod celou knižnicou (prvé načítanie alebo týždenná kontrola).
#[derive(Debug, Clone)]
struct Prechod {
    kurzor: Option<String>,
    nove: Vec<lyra_s3::SuhrnPolozky>,
    prve: bool,
    stran: usize,
}

/// Kontrola noviniek, ktorá potrebuje ďalšiu stranu.
#[derive(Debug, Clone)]
struct Novinky {
    kurzor: Option<String>,
    nove: Vec<lyra_s3::SuhrnPolozky>,
    stran: usize,
}

/// Uložená knižnica a plán jej obnovy. `Debug` len počty.
#[derive(Default)]
pub struct Kniznica {
    /// filmy a seriály, najnovšie pridané prvé
    polozky: Vec<lyra_s3::SuhrnPolozky>,
    /// odtlačok servera (adresa – [`sklenik_korene::oznacenia_s3::kluc_servera`]), ktorému pamäť patrí
    pub server: Option<String>,
    /// posledná dokončená úplná knižnica (sekundy UNIX, 0 = nikdy)
    cela_s: u64,
    /// posledná kontrola noviniek (sekundy UNIX)
    novinky_s: u64,
    prechod: Option<Prechod>,
    novinky: Option<Novinky>,
    /// karta už prečítaná (raz za proces)
    pub nacitane: bool,
    /// zvyšuje sa pri každej zmene obsahu (index Moje zoznamy, párovanie)
    verzia: u64,
    /// treba zapísať na kartu
    pub na_kartu: bool,
    /// najskôr vtedy ďalší krok (odklad po chybe, odstup strážcu, rozloženie kontroly)
    dalsi: Option<Instant>,
    chyb: u32,
    /// prvé načítanie skončilo bez času zo siete – čas sa doplní, keď bude (nie úplná kontrola navyše)
    cela_bez_casu: bool,
    /// priveľa noviniek naraz – úplná kontrola najbližšiu noc
    kontrola_nutna: bool,
    /// vlákno: rozpracované čítanie či zápis karty mimo vlákna S3 (posudok D4) a odklad zápisu po chybe
    pub citanie: Option<std::sync::Arc<std::sync::Mutex<Option<Kniznica>>>>,
    pub zapis: Option<std::sync::Arc<std::sync::Mutex<Option<bool>>>>,
    pub zapis_po: Option<Instant>,
    /// **H460 2. fáza:** priečinok výmeny s procesom 1 pre zberač (`None` = bez zberača), od kedy sa čaká na odpoveď,
    /// kedy sa smie pýtať znova a knižnicu zo servera treba nahrať zberaču
    pub zberac_run: Option<std::path::PathBuf>,
    pub zberac_od: Option<Instant>,
    pub zberac_az: Option<Instant>,
    pub poslat_zberacu: bool,
}

/// Obsah na zápis (kópia – zapisuje sa mimo vlákna S3).
pub struct Snimka {
    polozky: Vec<lyra_s3::SuhrnPolozky>,
    hlavicka: String,
    novinky_s: u64,
}

impl Snimka {
    /// Čas knižnice (posledná kontrola noviniek) – pre zberač.
    pub fn cas(&self) -> u64 {
        self.novinky_s
    }

    /// Zápis na kartu: hlavička (značka, server, časy, rozpracovaný prechod) a strana v tvare servera bez podpisov
    /// adries; popis deja skrátený ([`POPIS_NA_KARTE`]).
    pub fn na_text(mut self) -> String {
        for p in &mut self.polozky {
            if let Some(t) = p.popis.as_mut()
                && let Some((i, _)) = t.char_indices().nth(POPIS_NA_KARTE)
            {
                t.truncate(i);
            }
        }
        let s = lyra_s3::StranaPoloziek { polozky: self.polozky, dalsi_kurzor: None };
        let (r, _) = crate::s3_pamat::na_ulozenie(KLUC, &s, self.novinky_s);
        format!("{}\n{r}\n", self.hlavicka)
    }
}

impl std::fmt::Debug for Kniznica {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Kniznica(titulov {}, verzia {})", self.polozky.len(), self.verzia)
    }
}

/// Výsledok kroku.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PoKroku {
    /// poslala sa požiadavka na server
    pub poziadavka: bool,
    /// riadok do denníka (len počty)
    pub riadok: Option<String>,
}

impl Kniznica {
    /// V prevádzke so zberačom v domácej sieti (priečinok výmeny s procesom 1); v skúškach bez neho.
    pub fn s_zberacom() -> Kniznica {
        let zberac_run =
            (!cfg!(test)).then(|| std::path::PathBuf::from(crate::kniznica_zberaca::PRIECINOK_RUN));
        Kniznica { zberac_run, ..Default::default() }
    }

    /// Knižnica je celá (aspoň raz načítaná) – čitatelia ju smú použiť.
    pub fn pripravena(&self) -> bool {
        self.cela_s > 0 && !self.polozky.is_empty()
    }

    /// Čas poslednej kontroly noviniek (sekundy UNIX) – čerstvosť knižnice zo zberača.
    pub fn novinky_s(&self) -> u64 {
        self.novinky_s
    }

    /// Nič rozpracované zo servera (zberač sa smie spýtať – nie uprostred prechodu či noviniek).
    pub fn zacina(&self) -> bool {
        self.novinky.is_none() && self.prechod.as_ref().is_none_or(|p| p.stran == 0)
    }

    /// Verzia obsahu (zmena = nové tituly).
    pub fn verzia(&self) -> u64 {
        self.verzia
    }

    /// Všetky tituly (najnovšie pridané prvé).
    pub fn polozky(&self) -> &[lyra_s3::SuhrnPolozky] {
        &self.polozky
    }

    /// Tituly druhu (`seriály?`) v poradí knižnice.
    pub fn druhu(&self, serial: bool) -> impl Iterator<Item = &lyra_s3::SuhrnPolozky> {
        let d = if serial { lyra_s3::DruhPolozky::Serial } else { lyra_s3::DruhPolozky::Film };
        self.polozky.iter().filter(move |p| p.druh == d)
    }

    /// Strana z pamäte ako zo servera (párovanie – `kurzor` = posun v tituloch druhu).
    pub fn strana(&self, serial: bool, kurzor: Option<&str>, limit: usize) -> lyra_s3::StranaPoloziek {
        let od: usize = kurzor.and_then(|k| k.parse().ok()).unwrap_or(0);
        let polozky: Vec<_> = self.druhu(serial).skip(od).take(limit.max(1)).cloned().collect();
        let dalsi = (polozky.len() == limit.max(1)).then(|| (od + polozky.len()).to_string());
        lyra_s3::StranaPoloziek { polozky, dalsi_kurzor: dalsi }
    }

    /// **Posudok D2:** hľadanie v názvoch uloženej knižnice (názov, pôvodný a anglický; bez diakritiky a veľkosti
    /// písmen) – najprv tituly, ktorých názov hľadaným textom začína; strana od posunu `kurzor` (0 požiadaviek).
    pub fn hladaj(
        &self,
        q: &str,
        druh: Option<&str>,
        kurzor: Option<&str>,
        limit: usize,
    ) -> lyra_s3::StranaPoloziek {
        let q = crate::s3::kluc_nazvu(q);
        let od: usize = kurzor.and_then(|k| k.parse().ok()).unwrap_or(0);
        let mut zhody: Vec<(bool, &lyra_s3::SuhrnPolozky)> = Vec::new();
        for p in self.polozky.iter().filter(|p| druh.is_none_or(|d| p.druh.text() == d)) {
            let mena = [Some(&p.nazov), p.povodny_nazov.as_ref(), p.anglicky_nazov.as_ref()];
            let kluce: Vec<String> = mena.into_iter().flatten().map(|m| crate::s3::kluc_nazvu(m)).collect();
            if !q.is_empty() && kluce.iter().any(|k| k.contains(&q)) {
                zhody.push((kluce.iter().any(|k| k.starts_with(&q)), p));
            }
        }
        zhody.sort_by_key(|(zacina, _)| !*zacina);
        let polozky: Vec<_> = zhody.into_iter().skip(od).take(limit.max(1)).map(|(_, p)| p.clone()).collect();
        let dalsi = (polozky.len() == limit.max(1)).then(|| (od + polozky.len()).to_string());
        lyra_s3::StranaPoloziek { polozky, dalsi_kurzor: dalsi }
    }

    /// **H460 (minimum):** strana mriežky Filmy či Seriály z pamäte, keď ju pamäť vie – druh, zoradenie (názov, rok,
    /// pridané, hodnotenie; bez roku či hodnotenia na konci ako na serveri), krajina a jazyk originálu (filtruje aj tak
    /// krabička); iný filter (žáner, osoba, rok, rozlíšenie, zvuk …) → `None` (server).
    pub fn mriezka(&self, f: &lyra_s3::FilterPoloziek) -> Option<lyra_s3::StranaPoloziek> {
        let druh = f.druh.as_deref().filter(|d| matches!(*d, "movie" | "series"))?;
        let zakladny = lyra_s3::FilterPoloziek {
            druh: None,
            triedenie: None,
            poradie: None,
            limit: None,
            kurzor: None,
            krajina: None,
            jazyk_originalu: None,
            ..f.clone()
        };
        if !self.pripravena() || zakladny != lyra_s3::FilterPoloziek::default() {
            return None;
        }
        let mut v: Vec<&lyra_s3::SuhrnPolozky> = self
            .polozky
            .iter()
            .filter(|p| p.druh.text() == druh)
            .filter(|p| f.krajina.as_deref().is_none_or(|k| lyra_s3::ziadosti::ma_krajinu(p, k)))
            .filter(|p| {
                f.jazyk_originalu.as_deref().is_none_or(|j| lyra_s3::ziadosti::ma_jazyk_originalu(p, j))
            })
            .collect();
        let zostupne = |predvolene: bool| match f.poradie.as_deref() {
            Some("asc") => false,
            Some("desc") => true,
            _ => predvolene,
        };
        let cislo = |x: Option<f64>, z: bool| x.map(|x| if z { -x } else { x });
        match f.triedenie.as_deref() {
            None | Some("title") => {
                v.sort_by_cached_key(|p| crate::s3::kluc_nazvu(&p.nazov));
                if zostupne(false) {
                    v.reverse();
                }
            }
            Some("added") => {
                if !zostupne(true) {
                    v.reverse();
                }
            }
            Some("year") => {
                let z = zostupne(true);
                v.sort_by(|a, b| {
                    let (x, y) = (cislo(a.rok.map(f64::from), z), cislo(b.rok.map(f64::from), z));
                    x.is_none().cmp(&y.is_none()).then(x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal))
                });
            }
            Some("rating") => {
                let z = zostupne(true);
                v.sort_by(|a, b| {
                    let (x, y) = (cislo(a.hodnotenie, z), cislo(b.hodnotenie, z));
                    x.is_none().cmp(&y.is_none()).then(x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal))
                });
            }
            Some(_) => return None,
        }
        let od: usize = f.kurzor.as_deref().and_then(|k| k.parse().ok()).unwrap_or(0);
        let limit = f.limit.unwrap_or(50).max(1) as usize;
        let polozky: Vec<_> = v.into_iter().skip(od).take(limit).cloned().collect();
        let dalsi = (polozky.len() == limit).then(|| (od + limit).to_string());
        Some(lyra_s3::StranaPoloziek { polozky, dalsi_kurzor: dalsi })
    }

    /// Iný server, iný účet alebo odhlásenie – pamäť preč; kľúč sa nastaví pri ďalšom načítaní (posudok D5), verzia
    /// rastie ďalej (index sa postaví nanovo); priečinok zberača ostáva.
    pub fn zabudni(&mut self) {
        let verzia = self.verzia + 1;
        let zberac_run = self.zberac_run.take();
        *self = Kniznica { verzia, zberac_run, ..Default::default() };
    }

    /// Prevezme knižnicu načítanú z karty mimo vlákna (stav vlákna – odklady, zápis – ostáva).
    pub fn prevezmi(&mut self, z: Kniznica) {
        self.polozky = z.polozky;
        self.server = z.server;
        self.cela_s = z.cela_s;
        self.novinky_s = z.novinky_s;
        self.prechod = z.prechod;
        self.cela_bez_casu = z.cela_bez_casu;
        self.kontrola_nutna = z.kontrola_nutna;
        self.nacitane = true;
        self.verzia += 1;
    }

    /// Je úplná kontrola na rade (`noc`, alebo po [`CELA_CEZ_DEN_PO`] aj cez deň v `pokoj`)?
    fn kontrola_na_rade(&self, teraz_s: u64, noc: bool, pokoj: bool) -> bool {
        let vek = teraz_s.saturating_sub(self.cela_s);
        teraz_s > 0
            && !self.cela_bez_casu
            && ((noc && (self.kontrola_nutna || vek >= CELA_KAZDYCH.as_secs()))
                || (pokoj && vek >= CELA_CEZ_DEN_PO.as_secs()))
    }

    /// Treba teraz krok ([`Kniznica::krok`])? Prvé načítanie či prechod beží, novinky sú na rade, alebo noc
    /// a týždenná kontrola – a uplynul odklad.
    pub fn treba_krok(&self, teraz: Instant, teraz_s: u64, noc: bool, pokoj: bool) -> bool {
        if self.dalsi.is_some_and(|t| t > teraz) {
            return false;
        }
        self.prechod.is_some()
            || self.novinky.is_some()
            || !self.pripravena()
            || (teraz_s > 0 && teraz_s.saturating_sub(self.novinky_s) >= NOVINKY_KAZDYCH.as_secs())
            || (self.cela_bez_casu && teraz_s > 0)
            || self.kontrola_na_rade(teraz_s, noc, pokoj)
    }

    /// O koľko zobudiť vlákno na ďalší krok (najmenej minúta, keď nič nebeží; týždenná kontrola na rade → pozrie sa
    /// každých 30 min, či je noc).
    pub fn budenie(&self, teraz: Instant, teraz_s: u64) -> Duration {
        if let Some(t) = self.dalsi.filter(|&t| t > teraz) {
            return t - teraz;
        }
        if self.prechod.is_some() || self.novinky.is_some() || !self.pripravena() {
            return Duration::ZERO;
        }
        let mut s = (self.novinky_s + NOVINKY_KAZDYCH.as_secs()).saturating_sub(teraz_s);
        if self.kontrola_nutna || teraz_s.saturating_sub(self.cela_s) >= CELA_KAZDYCH.as_secs() {
            s = s.min(1800);
        }
        Duration::from_secs(s.max(60))
    }

    /// Skúšky vlákna: odklad preč (odstup strážcu by v skúške čakal sekundy).
    #[cfg(test)]
    pub fn bez_odkladu(&mut self) {
        self.dalsi = None;
    }

    /// Ďalší krok najskôr o `d` (vlákno: bez spárovania, siete či klienta – bez požiadavky).
    pub fn odloz(&mut self, teraz: Instant, d: Duration) {
        self.dalsi = Some(teraz + d);
    }

    /// **Jeden krok** (najviac jedna požiadavka). `teraz_s` = sekundy UNIX (0 = čas zo siete ešte nie je – len
    /// prvé načítanie), `noc` = miestna noc ([`NOC_OD`]–[`NOC_DO`]), `nacitaj` = strana zo servera s účelom pre
    /// strážcu.
    pub fn krok(
        &mut self,
        teraz: Instant,
        teraz_s: u64,
        noc: bool,
        pokoj: bool,
        nacitaj: &mut dyn FnMut(
            &lyra_s3::FilterPoloziek,
            Ucel,
        ) -> Result<lyra_s3::StranaPoloziek, lyra_s3::Chyba>,
    ) -> PoKroku {
        let mut po = PoKroku::default();
        if self.dalsi.is_some_and(|t| t > teraz) {
            return po;
        }
        // prvé načítanie bez času zo siete – čas sa doplní teraz (žiadna úplná kontrola navyše)
        if self.cela_bez_casu && teraz_s > 0 {
            self.cela_bez_casu = false;
            self.cela_s = teraz_s;
            self.novinky_s = teraz_s;
            self.na_kartu = true;
        }
        if self.prechod.is_none() && self.novinky.is_none() {
            if !self.pripravena() {
                self.prechod = Some(Prechod { kurzor: None, nove: Vec::new(), prve: true, stran: 0 });
            } else if self.kontrola_na_rade(teraz_s, noc, pokoj) {
                self.prechod = Some(Prechod { kurzor: None, nove: Vec::new(), prve: false, stran: 0 });
            } else if teraz_s > 0 && teraz_s.saturating_sub(self.novinky_s) >= NOVINKY_KAZDYCH.as_secs() {
                self.novinky = Some(Novinky { kurzor: None, nove: Vec::new(), stran: 0 });
            } else {
                return po;
            }
        }
        let (f, ucel) = match (&self.prechod, &self.novinky) {
            (Some(p), _) => (filter_celej(p.kurzor.clone()), Ucel::Prve),
            (None, Some(n)) => (filter_noviniek(n.kurzor.clone()), Ucel::Pozadie),
            (None, None) => return po,
        };
        let r = nacitaj(&f, ucel);
        if let Err(lyra_s3::Chyba::Odlozene(d)) = &r {
            // strážca nepustil – len počkať (nič sa neposlalo)
            self.dalsi = Some(teraz + (*d).max(Duration::from_secs(1)));
            return po;
        }
        po.poziadavka = true;
        let s = match r {
            Ok(s) => {
                self.chyb = 0;
                s
            }
            Err(e) => {
                self.chyb = self.chyb.saturating_add(1);
                let d = PRVY_ODKLAD
                    .saturating_mul(1 << (self.chyb - 1).min(16))
                    .max(e.opakovat_po().unwrap_or_default())
                    .min(NAJDLHSI_ODKLAD);
                self.dalsi = Some(teraz + d);
                po.riadok = Some(format!(
                    "S3: knižnica titulov – chyba servera, chýb za sebou {}, ďalší pokus o {} s",
                    self.chyb,
                    d.as_secs()
                ));
                return po;
            }
        };
        let titulov = |v: Vec<lyra_s3::SuhrnPolozky>| {
            v.into_iter()
                .filter(|p| matches!(p.druh, lyra_s3::DruhPolozky::Film | lyra_s3::DruhPolozky::Serial))
        };
        if let Some(mut p) = self.prechod.take() {
            p.nove.extend(titulov(s.polozky));
            p.stran += 1;
            match s.dalsi_kurzor.filter(|k| !k.is_empty() && p.nove.len() < NAJVIAC_POLOZIEK) {
                Some(k) => {
                    p.kurzor = Some(k);
                    let odstup = if p.prve { crate::s3_strazca::ODSTUP_PRVEHO } else { ODSTUP_KONTROLY };
                    self.dalsi = Some(teraz + odstup);
                    // posudok B1: rozpracované prvé načítanie na kartu – reštart pokračuje, nezačína od nuly
                    if p.prve && p.stran.is_multiple_of(ZAPIS_PRECHODU_PO) {
                        self.na_kartu = true;
                    }
                    self.prechod = Some(p);
                }
                None => {
                    let mut videne = std::collections::HashSet::new();
                    p.nove.retain(|x| videne.insert(x.id.clone()));
                    po.riadok = Some(format!(
                        "S3: knižnica titulov – {}: titulov {} (predtým {})",
                        if p.prve { "prvé načítanie hotové" } else { "týždenná kontrola hotová" },
                        p.nove.len(),
                        self.polozky.len()
                    ));
                    self.polozky = p.nove;
                    self.cela_s = teraz_s.max(1);
                    self.cela_bez_casu = teraz_s == 0;
                    self.kontrola_nutna = false;
                    self.novinky_s = teraz_s;
                    self.poslat_zberacu = true;
                    self.zmena();
                }
            }
            return po;
        }
        if let Some(mut n) = self.novinky.take() {
            let polozky: Vec<_> = titulov(s.polozky).collect();
            let znama = polozky.iter().any(|x| self.polozky.iter().any(|y| y.id == x.id));
            n.nove.extend(polozky);
            n.stran += 1;
            let dalsi = s.dalsi_kurzor.filter(|k| !k.is_empty());
            if !znama && dalsi.is_some() && n.stran < NAJVIAC_STRAN_NOVINIEK {
                n.kurzor = dalsi;
                self.novinky = Some(n);
                self.dalsi = Some(teraz + crate::s3_strazca::ODSTUP_POZADIA);
                return po;
            }
            let novych = n.nove.iter().filter(|x| !self.polozky.iter().any(|y| y.id == x.id)).count();
            if !znama && dalsi.is_some() {
                // priveľa noviniek naraz – úplná kontrola najbližšiu noc (dovtedy aspoň tieto)
                self.kontrola_nutna = true;
            }
            // posudok D4: bez nového titulu a bez zmeny poradia sa karta neprepisuje
            let rovnake = novych == 0 && self.polozky.iter().zip(&n.nove).all(|(a, b)| a.id == b.id);
            let ids: std::collections::HashSet<String> = n.nove.iter().map(|x| x.id.clone()).collect();
            let mut v = n.nove;
            v.extend(self.polozky.drain(..).filter(|x| !ids.contains(&x.id)));
            v.truncate(NAJVIAC_POLOZIEK);
            self.polozky = v;
            self.novinky_s = teraz_s;
            self.poslat_zberacu = true;
            if novych > 0 {
                self.zmena();
            } else if !rovnake {
                // poradie sa mohlo zmeniť (nový diel seriálu) – na kartu, verzia (index) netreba
                self.na_kartu = true;
            }
            po.riadok = Some(format!("S3: knižnica titulov – novinky: nových {novych}, strán {}", n.stran));
        }
        po
    }

    fn zmena(&mut self) {
        self.verzia += 1;
        self.na_kartu = true;
    }

    /// Kópia na zápis mimo vlákna: celá knižnica, pri rozpracovanom prvom načítaní doterajšie strany a kurzor.
    pub fn snimka(&self) -> Snimka {
        let (polozky, prechod) = match &self.prechod {
            Some(p) if p.prve && self.polozky.is_empty() => (p.nove.clone(), p.kurzor.clone()),
            _ => (self.polozky.clone(), None),
        };
        let hlavicka = format!(
            "{ZNACKA}\tserver={}\tcela={}\tnovinky={}\tbez_casu={}\tkontrola={}\tprechod={}",
            self.server.as_deref().unwrap_or(""),
            self.cela_s,
            self.novinky_s,
            u8::from(self.cela_bez_casu),
            u8::from(self.kontrola_nutna),
            prechod.unwrap_or_default()
        );
        Snimka { polozky, hlavicka, novinky_s: self.novinky_s }
    }

    /// Zápis na kartu ([`Snimka::na_text`]) – skúšky.
    #[cfg(test)]
    pub fn na_text(&self) -> String {
        self.snimka().na_text()
    }

    /// Pamäť z karty pre server `server` (iný server alebo poškodený zápis → prázdna, načíta sa znova). Vráti počet
    /// titulov z karty.
    pub fn nacitaj(&mut self, b: Option<&[u8]>, server: Option<&str>) -> usize {
        self.nacitane = true;
        let Some(b) = b else { return 0 };
        let mut riadky = b.splitn(2, |&c| c == b'\n');
        let hlavicka = String::from_utf8_lossy(riadky.next().unwrap_or_default()).into_owned();
        let pole = |k: &str| {
            hlavicka
                .split('\t')
                .find_map(|x| x.strip_prefix(k).and_then(|x| x.strip_prefix('=')))
                .map(String::from)
        };
        if !hlavicka.starts_with(ZNACKA) || pole("server").as_deref() != server.or(Some("")) {
            return 0;
        }
        let telo = riadky.next().unwrap_or_default();
        let Some((kluc, s, _, _)) =
            telo.split(|&c| c == b'\n').find(|r| !r.is_empty()).and_then(crate::s3_pamat::z_ulozenia)
        else {
            return 0;
        };
        if kluc != KLUC || s.polozky.is_empty() {
            return 0;
        }
        self.server = server.map(String::from);
        self.cela_s = pole("cela").and_then(|x| x.parse().ok()).unwrap_or(0);
        self.novinky_s = pole("novinky").and_then(|x| x.parse().ok()).unwrap_or(0);
        self.cela_bez_casu = pole("bez_casu").as_deref() == Some("1");
        self.kontrola_nutna = pole("kontrola").as_deref() == Some("1");
        let n = s.polozky.len();
        match pole("prechod").filter(|k| !k.is_empty() && self.cela_s == 0) {
            // posudok B1: rozpracované prvé načítanie – pokračuje od kurzora
            Some(k) => {
                self.prechod = Some(Prechod { kurzor: Some(k), nove: s.polozky, prve: true, stran: 0 })
            }
            None => self.polozky = s.polozky,
        }
        self.verzia += 1;
        n
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::cell::RefCell;

    fn titul(i: usize) -> lyra_s3::SuhrnPolozky {
        let druh = if i.is_multiple_of(3) { "series" } else { "movie" };
        let j = format!(r#"{{"items":[{{"id":"t{i}","kind":"{druh}","title":"T{i}","year":2000}}]}}"#);
        lyra_s3::typy::rozober_stranu(j.as_bytes()).unwrap().polozky.remove(0)
    }

    /// Simulovaný server: knižnica (najnovšie prvé), stránkovanie posunom, počítadlo požiadaviek.
    struct Server {
        tituly: Vec<lyra_s3::SuhrnPolozky>,
        poziadavky: RefCell<usize>,
    }

    impl Server {
        fn novy(n: usize) -> Server {
            Server { tituly: (0..n).rev().map(titul).collect(), poziadavky: RefCell::new(0) }
        }
        fn strana(&self, f: &lyra_s3::FilterPoloziek) -> Result<lyra_s3::StranaPoloziek, lyra_s3::Chyba> {
            *self.poziadavky.borrow_mut() += 1;
            assert_eq!((f.triedenie.as_deref(), f.poradie.as_deref()), (Some("added"), Some("desc")));
            let od: usize = f.kurzor.as_deref().map_or(0, |k| k.parse().unwrap());
            let l = f.limit.unwrap() as usize;
            let polozky: Vec<_> = self.tituly.iter().skip(od).take(l).cloned().collect();
            let dalsi = (polozky.len() == l).then(|| (od + l).to_string());
            Ok(lyra_s3::StranaPoloziek { polozky, dalsi_kurzor: dalsi })
        }
        fn n(&self) -> usize {
            *self.poziadavky.borrow()
        }
    }

    fn dobehni(k: &mut Kniznica, s: &Server, t: &mut Instant, teraz_s: u64, noc: bool) {
        for _ in 0..1000 {
            let po = k.krok(*t, teraz_s, noc, false, &mut |f, _| s.strana(f));
            *t += Duration::from_secs(31);
            if !po.poziadavka && k.prechod.is_none() && k.novinky.is_none() {
                break;
            }
        }
    }

    const DEN0: u64 = 1_798_000_000;

    #[test]
    fn prve_nacitanie_raz_potom_len_novinky() {
        let s = Server::novy(10_200);
        let mut k = Kniznica::default();
        let mut t = Instant::now();
        dobehni(&mut k, &s, &mut t, DEN0, false);
        assert!(k.pripravena());
        assert_eq!(k.polozky().len(), 10_200);
        assert_eq!(s.n(), 52, "10 200 titulov = 52 strán po 200, raz");
        // ďalšie kroky v ten istý deň – nič
        for _ in 0..100 {
            assert!(!k.krok(t, DEN0 + 3600, false, false, &mut |f, _| s.strana(f)).poziadavka);
        }
        assert_eq!(s.n(), 52);
        // reštart procesu: z karty, bez servera
        let text = k.na_text();
        let mut k2 = Kniznica::default();
        assert_eq!(k2.nacitaj(Some(text.as_bytes()), None), 10_200);
        assert!(k2.pripravena());
        assert!(!k2.krok(t, DEN0 + 7200, false, false, &mut |f, _| s.strana(f)).poziadavka);
        assert_eq!(s.n(), 52, "reštart nestiahne nič");
        // iný server – pamäť sa nepoužije
        assert_eq!(Kniznica::default().nacitaj(Some(text.as_bytes()), Some("iny")), 0);
        // o deň novinky: 1 požiadavka, zmeny doplnené na začiatok
        let mut s2 = Server::novy(10_203);
        *s2.poziadavky.borrow_mut() = 0;
        s2.tituly[3] = k2.polozky()[500].clone(); // „seriál s novým dielom“ sa posunul hore
        dobehni(&mut k2, &s2, &mut t, DEN0 + 86_400, false);
        assert_eq!(s2.n(), 1, "novinky = 1 strana");
        assert_eq!(k2.polozky()[0].id, "t10202");
        assert_eq!(k2.polozky()[3].id, s2.tituly[3].id, "posunutý titul hore");
        assert_eq!(k2.polozky().len(), 10_203);
    }

    #[test]
    fn tyzdenna_kontrola_len_v_noci_rozlozene() {
        let s = Server::novy(1000);
        let mut k = Kniznica::default();
        let mut t = Instant::now();
        dobehni(&mut k, &s, &mut t, DEN0, false);
        assert_eq!(s.n(), 6, "1000 titulov = 5 plných strán a prázdna");
        // o 8 dní cez deň: len novinky
        dobehni(&mut k, &s, &mut t, DEN0 + 8 * 86_400, false);
        assert_eq!(s.n(), 7);
        // v noci: úplná kontrola, strany s odstupom
        let mut casy = Vec::new();
        let t0 = t;
        for i in 0..200u64 {
            let ti = t0 + Duration::from_secs(i);
            if k.krok(ti, DEN0 + 8 * 86_400 + 3600, true, false, &mut |f, _| s.strana(f)).poziadavka {
                casy.push(i);
            }
        }
        assert_eq!(casy.len(), 6);
        assert!(casy.windows(2).all(|w| w[1] - w[0] >= ODSTUP_KONTROLY.as_secs()), "{casy:?}");
    }

    #[test]
    fn chyba_zdvojuje_odstup_odlozene_len_pocka() {
        let mut k = Kniznica::default();
        let t0 = Instant::now();
        let mut pokusov = 0;
        for i in 0..(24 * 3600u64) {
            let po = k.krok(t0 + Duration::from_secs(i), DEN0, false, false, &mut |_, _| {
                pokusov += 1;
                Err(lyra_s3::Chyba::Odpoved("x".into()))
            });
            let _ = po;
        }
        // 60, 120, 240 … 6 h: za deň len hŕstka pokusov
        assert!(pokusov <= 12, "{pokusov}");
        let mut k = Kniznica::default();
        let mut n = 0;
        for i in 0..60u64 {
            k.krok(t0 + Duration::from_secs(i), DEN0, false, false, &mut |_, _| {
                n += 1;
                Err(lyra_s3::Chyba::Odlozene(Duration::from_secs(30)))
            });
        }
        assert_eq!(n, 2, "odložené strážcom – ďalší pokus až po odstupe");
        assert_eq!(k.chyb, 0);
    }

    #[test]
    fn hladanie_v_pamati_a_restart_uprostred_prveho_nacitania() {
        let s = Server::novy(2500);
        let mut k = Kniznica::default();
        let mut t = Instant::now();
        // prvé načítanie preruší „reštart“ po 10 stranách – zápis na kartu, nové vlákno pokračuje od kurzora
        for _ in 0..10 {
            k.krok(t, DEN0, false, false, &mut |f, _| s.strana(f));
            t += Duration::from_secs(31);
        }
        assert!(k.na_kartu && !k.pripravena());
        let text = k.na_text();
        let mut k2 = Kniznica::default();
        assert_eq!(k2.nacitaj(Some(text.as_bytes()), None), 2000);
        dobehni(&mut k2, &s, &mut t, DEN0, false);
        assert!(k2.pripravena());
        assert_eq!(k2.polozky().len(), 2500);
        assert_eq!(s.n(), 13, "10 strán pred reštartom + 3 po ňom, nič dvakrát");
        // hľadanie z pamäte: bez diakritiky, najprv začínajúce
        let r = k2.hladaj("t24", None, None, 50);
        assert_eq!(r.polozky.len(), 50);
        assert!(r.polozky.iter().all(|p| p.nazov.to_lowercase().starts_with("t24")));
        let r2 = k2.hladaj("T24", None, r.dalsi_kurzor.as_deref(), 100);
        assert_eq!(r2.polozky.len(), 111 - 50, "T24, T240–249, T2400–2499");
        assert_eq!(
            k2.hladaj("t24", Some("series"), None, 50)
                .polozky
                .iter()
                .filter(|p| p.druh != lyra_s3::DruhPolozky::Serial)
                .count(),
            0
        );
        assert_eq!(s.n(), 13, "hľadanie bez servera");
        // popis deja na karte skrátený
        let mut p = titul(1);
        p.popis = Some("x".repeat(1000));
        let k3 = Kniznica { polozky: vec![p], cela_s: DEN0, ..Default::default() };
        let mut k4 = Kniznica::default();
        k4.nacitaj(Some(k3.na_text().as_bytes()), None);
        assert_eq!(k4.polozky()[0].popis.as_ref().map(|x| x.chars().count()), Some(POPIS_NA_KARTE));
    }

    #[test]
    fn mriezka_z_pamate() {
        let s = Server::novy(300);
        let mut k = Kniznica::default();
        let mut t = Instant::now();
        dobehni(&mut k, &s, &mut t, DEN0, false);
        let n = s.n();
        let f = |tr: Option<&str>, po: Option<&str>| lyra_s3::FilterPoloziek {
            druh: Some("movie".into()),
            triedenie: tr.map(String::from),
            poradie: po.map(String::from),
            limit: Some(60),
            ..Default::default()
        };
        let a = k.mriezka(&f(None, None)).unwrap();
        assert_eq!(a.polozky.len(), 60);
        assert!(a.polozky.iter().all(|p| p.druh == lyra_s3::DruhPolozky::Film));
        let kl: Vec<String> = a.polozky.iter().map(|p| crate::s3::kluc_nazvu(&p.nazov)).collect();
        assert!(kl.windows(2).all(|w| w[0] <= w[1]), "podľa názvu");
        let b = k.mriezka(&f(Some("added"), None)).unwrap();
        assert_eq!(b.polozky[0].id, "t299", "najnovší prvý");
        let mut vsetky = 0;
        let mut kurzor = None;
        loop {
            let st = k
                .mriezka(&lyra_s3::FilterPoloziek { kurzor: kurzor.clone(), ..f(Some("year"), Some("asc")) })
                .unwrap();
            vsetky += st.polozky.len();
            match st.dalsi_kurzor {
                Some(c) => kurzor = Some(c),
                None => break,
            }
        }
        assert_eq!(vsetky, k.druhu(false).count());
        assert!(
            k.mriezka(&lyra_s3::FilterPoloziek { zaner: Some("Drama".into()), ..f(None, None) }).is_none()
        );
        assert_eq!(s.n(), n, "mriežka bez servera");
    }

    #[test]
    fn strana_z_pamate_pre_parovanie() {
        let s = Server::novy(500);
        let mut k = Kniznica::default();
        let mut t = Instant::now();
        dobehni(&mut k, &s, &mut t, DEN0, false);
        let filmov = k.druhu(false).count();
        let mut n = 0;
        let mut kurzor = None;
        loop {
            let st = k.strana(false, kurzor.as_deref(), 200);
            n += st.polozky.len();
            match st.dalsi_kurzor {
                Some(c) => kurzor = Some(c),
                None => break,
            }
        }
        assert_eq!(n, filmov);
        assert_eq!(s.n(), 3, "strany párovania bez servera");
    }
}

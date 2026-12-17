//! SPRÁVCA CHLADU pre TV krabičky (R158–R161) – čistá logika bez hardvéru, skúša sa na každom systéme.
//!
//! Meranie X96 Max Plus ukázalo, že v pokoji hreje obraz a periférie, nie procesor. Správca rozhoduje:
//! - **obraz** (R158): chladný režim (najnižšia obnova Full HD, 16 bitov, polovičné rozlíšenie so zväčšením
//!   v obvode obrazu) a **zhasínanie v pokoji** – najprv čierny obraz (nič sa nečíta z pamäte, signál ostáva),
//!   neskôr vypnutý (stojí aj vysielač HDMI); prebudí ho diaľkový ovládač, klávesnica alebo myš,
//! - **USB úložisko spí** medzi zápismi (R159) – kľúč sa zobudí len na zápis merania,
//! - **sieť podľa potreby** (R159): 100 Mb/s, gigabit len pri veľkom prenose – podľa výskumu
//!   *Adaptive Link Rate* (Gunaratne, Christensen, Nordman, Suen; IEEE Trans. Computers 2008): dva prahy
//!   s hysteréziou, aby spojenie nekmitalo,
//! - **tepelný pokus** (R160): po fázach 20 minút porovná pôvodný stav, úsporné periférie, chladný, čierny
//!   a vypnutý obraz a na konci znova pôvodný stav (návrh A–B–…–A: posun teploty miestnosti sa odčíta).
//!   Ustálenú teplotu každej fázy odhadne z krivky modelom ohrevu T(t) = T∞ + (T₀ − T∞)·e^(−t/τ)
//!   (najmenšie štvorce, τ hľadané po mriežke) – netreba čakať hodiny, kým sa teplota ustáli.

use std::fs;
use std::path::{Path, PathBuf};

/// Čo sa od obrazu chce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ciel {
    /// Pôvodné správanie SKLENÍKA: Full HD @ 60 Hz (na porovnanie v tepelnom pokuse).
    Povodny,
    /// Najnižšia bežná obnova Full HD, ktorú televízor ponúka (24/25/30 Hz), inak 720p.
    Chladny,
}

/// Stav obrazu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StavObrazu {
    Zapnuty,
    /// Rovina vypnutá – z pamäte sa nečíta nič, signál HDMI beží (prebudenie okamžité).
    Cierny,
    /// CRTC vypnuté – stojí kódovač obrazu aj vysielač HDMI (televízor ukáže „bez signálu“).
    Vypnuty,
}

/// **H89, H94:** šetrič Domova (rodinný album aj Nočná orchidea – C `kreslenie::setric`: „po 30 min TV do
/// pohotovosti“) beží aspoň toľko sekúnd, kým sa obraz vypne (predvolené `vypni=` 10 min by ho inak nepustilo vôbec –
/// „Zapnúť po“ je 5 – 60 min). [H] návrh A – rozhodne vlastník.
/// Šetrič je len v Domove na 64-bitových doskách – na 32-bitových sa nepoužije.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const SETRIC_NAJMENEJ_S: u64 = 30 * 60;

/// **H173 (Q2 z kontroly H164, odporúčanie A):** pri `vypni=0` (obraz sa nikdy nevypína) šetrič beží najviac toľko
/// sekúnd – potom čierny obraz (rovina zhasne, HDMI beží, prebudenie okamžité); predtým kreslil bez konca.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const SETRIC_STROP_S: u64 = 2 * 3600;

/// Zhasínanie obrazu v pokoji (bez stlačenia na vstupe).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zhasinanie {
    /// Po koľkých sekundách pokoja sa obraz začierni (`None` = nikdy).
    pub cierny_po_s: Option<u64>,
    /// Po koľkých sekundách pokoja sa obraz vypne (`None` = nikdy).
    pub vypnuty_po_s: Option<u64>,
    /// **H173 (Q2):** do koľkých sekúnd pokoja smie byť „čierny“ obraz šetričom (`None` = bez stropu) – pri
    /// `vypni=0` [`SETRIC_STROP_S`] po začiatku šetriča (aj „Čierna obrazovka“ – D1 kontroly H180), potom len čierny
    /// ([`cierny_je_setric`]) a meranie pri nečinnosti smie obrazovku prevziať.
    pub setric_do_s: Option<u64>,
}

impl Zhasinanie {
    /// Predvolené pre TV krabičky: čierny po 3 min, vypnutý po 10 min. Nastavenie `zhasni=` a `vypni=`
    /// (minúty, 0 = nikdy) v SKLENIK.TXT.
    pub fn pre_tv(zhasni_min: Option<u32>, vypni_min: Option<u32>) -> Zhasinanie {
        let s = |m: Option<u32>, predvolene: u64| match m {
            Some(0) => None,
            Some(m) => Some(m as u64 * 60),
            None => Some(predvolene),
        };
        Zhasinanie { cierny_po_s: s(zhasni_min, 180), vypnuty_po_s: s(vypni_min, 600), setric_do_s: None }
    }

    /// **H89 (šetrič – rodinný album, vlastník 7. 12.), H94 (aj Nočná orchidea – jedno pravidlo pre oba druhy):**
    /// Domov ukazuje šetrič namiesto čierneho obrazu – „čierny“ (`OBRAZ setric` – H101, Domov ho premení na šetrič) po
    /// `setric_po_min` minútach nečinnosti (`tv_obrazovka::setric_po_min` – „Zapnúť po“, `zhasni=` alebo predvolené);
    /// vypnutý (a televízor do pohotovosti cez CEC) najskôr [`SETRIC_NAJMENEJ_S`] po začiatku šetriča. `vypni=0`
    /// (nikdy) ostáva nikdy. Bez šetriča (`None`, 0) bez zmeny. Len Domov na 64-bitových doskách.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn so_setricom(self, setric_po_min: Option<u16>) -> Zhasinanie {
        let Some(p) = setric_po_min.filter(|p| *p > 0) else { return self };
        let zaciatok = u64::from(p) * 60;
        Zhasinanie {
            cierny_po_s: Some(zaciatok),
            vypnuty_po_s: self.vypnuty_po_s.map(|v| v.max(zaciatok + SETRIC_NAJMENEJ_S)),
            // H173 (Q2): pri `vypni=0` šetrič najviac 2 h, potom čierny obraz
            setric_do_s: self.vypnuty_po_s.is_none().then_some(zaciatok + SETRIC_STROP_S),
        }
    }

    /// **H173 – šetrič „Čierna obrazovka“** (vlastník 9. 12., bod 44): obraz čierny po „Zapnúť po“ (`po_min`), vypnutý
    /// podľa `vypni=`, najskôr však s čiernym – bez [`SETRIC_NAJMENEJ_S`] (nič sa nekreslí, televízor nemá prečo
    /// svietiť dlhšie); `vypni=0` ostáva nikdy. Bez šetriča (`None`, 0) bez zmeny. **D1 kontroly H180:** pri `vypni=0`
    /// rovnaký strop [`SETRIC_STROP_S`] ako šetrič s obrazom – obraz ostáva čierny, ale po strope to už nie je šetrič
    /// a meranie pri nečinnosti (skúška A6, tepelný pokus) smie obrazovku prevziať (predtým čakalo navždy).
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn len_cierny(self, po_min: Option<u16>) -> Zhasinanie {
        let Some(p) = po_min.filter(|p| *p > 0) else { return self };
        let zaciatok = u64::from(p) * 60;
        Zhasinanie {
            cierny_po_s: Some(zaciatok),
            vypnuty_po_s: self.vypnuty_po_s.map(|v| v.max(zaciatok)),
            setric_do_s: self.vypnuty_po_s.is_none().then_some(zaciatok + SETRIC_STROP_S),
        }
    }

    /// **H173 (Q2):** šetrič už dosiahol strop pri `vypni=0` ([`SETRIC_STROP_S`]) – obraz je ďalej len čierny.
    #[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
    pub fn po_strope_setrica(&self, necinnost_s: u64) -> bool {
        self.setric_do_s.is_some_and(|d| necinnost_s >= d)
    }

    pub fn stav(&self, necinnost_s: u64) -> StavObrazu {
        if self.vypnuty_po_s.is_some_and(|v| necinnost_s >= v) {
            StavObrazu::Vypnuty
        } else if self.cierny_po_s.is_some_and(|c| necinnost_s >= c) {
            StavObrazu::Cierny
        } else {
            StavObrazu::Zapnuty
        }
    }
}

/// Sieť podľa potreby (R159, R170 – Adaptive Link Rate v troch stupňoch).
///
/// 10BASE-T v pokoji posiela len krátke impulzy (každých 16 ms), 100BASE-TX vysiela nepretržite – preto
/// v hlbokom pokoji 10 Mb/s, pri bežnej práci 100 Mb/s a gigabit len pri veľkom prenose. Každý stupeň má dva
/// prahy (hore rýchlo, dole pomaly), aby spojenie nekmitalo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SietPodlaPotreby {
    /// Najvyššia ponúkaná rýchlosť (Mb/s): 10, 100 alebo 1000.
    pub mbs: u32,
    nad_s: f64,
    pod_s: f64,
    /// H300: najvyššia povolená rýchlosť (1000, na čipe siete bez EEE 100).
    strop: u32,
}

/// Prenos (Mb/s), pri ktorom 100 Mb/s začína brzdiť – prejde sa na gigabit (po 3 s).
pub const ALR_HORE_MBS: f64 = 60.0;
/// Prenos, pod ktorým gigabit netreba (po 2 min) – späť na 100 Mb/s.
pub const ALR_DOLE_MBS: f64 = 15.0;
/// Prenos, pri ktorom 10 Mb/s nestačí – hneď na 100 Mb/s (po 2 s).
pub const ALR_Z_POKOJA_MBS: f64 = 2.0;
/// Hlboký pokoj: pod týmto prenosom 5 minút → 10 Mb/s.
pub const ALR_POKOJ_MBS: f64 = 0.2;

impl SietPodlaPotreby {
    pub fn nova() -> SietPodlaPotreby {
        SietPodlaPotreby { mbs: 100, nad_s: 0.0, pod_s: 0.0, strop: 1000 }
    }

    /// **H300:** strop rýchlosti – čip siete bez úsporného režimu EEE ostáva natrvalo na 100 Mb/s, prechod hore
    /// na gigabit sa nestane ani pri filme ([`crate::siet_teplo::dovod_bez_gigabitu`]).
    pub fn so_stropom(mut self, strop: u32) -> SietPodlaPotreby {
        self.strop = strop.max(10);
        self.mbs = self.mbs.min(self.strop);
        self
    }

    pub fn strop(&self) -> u32 {
        self.strop
    }

    /// **H303:** rýchlosť nastavená mimo automatu – gigabit pre film 4K (aj nad stropom H300, len na čas filmu) a po
    /// filme späť. Počítadlá prechodov odznova.
    pub fn vynut(&mut self, mbs: u32) {
        *self = SietPodlaPotreby { mbs, nad_s: 0.0, pod_s: 0.0, strop: self.strop };
    }

    /// Krok: čas od posledného kroku (s) a prenos (Mb/s – väčší z príjmu a odosielania). Vráti novú najvyššiu
    /// rýchlosť, keď sa má ponuka zmeniť.
    pub fn krok(&mut self, dt_s: f64, mbit_s: f64) -> Option<u32> {
        let (hore_prah, hore_s, dole_prah, dole_s, vyssia, nizsia) = match self.mbs {
            10 => (ALR_Z_POKOJA_MBS, 2.0, f64::MIN, f64::MAX, 100, 10),
            100 => (ALR_HORE_MBS, 3.0, ALR_POKOJ_MBS, 300.0, 1000, 10),
            _ => (f64::MAX, f64::MAX, ALR_DOLE_MBS, 120.0, 1000, 100),
        };
        self.nad_s = if mbit_s >= hore_prah { self.nad_s + dt_s } else { 0.0 };
        self.pod_s = if mbit_s < dole_prah { self.pod_s + dt_s } else { 0.0 };
        let novy = if self.nad_s >= hore_s && vyssia <= self.strop {
            vyssia
        } else if self.nad_s >= hore_s {
            self.nad_s = 0.0;
            return None;
        } else if self.pod_s >= dole_s {
            nizsia
        } else {
            return None;
        };
        *self = SietPodlaPotreby { mbs: novy, nad_s: 0.0, pod_s: 0.0, strop: self.strop };
        Some(novy)
    }

    /// **H281 (A, 16. 12. 2026) – sieť počas filmu nekmitá na gigabit.** Prehrávač si na začiatku filmu (a po
    /// posune) naplní zásobník tak rýchlo, ako linka dovolí: pri 100 Mb/s je to ~94 Mb/s, teda nad prahom
    /// [`ALR_HORE_MBS`] – po 3 s by sa linka prepla na gigabit (výpadok spojenia 1–3 s práve pri štarte filmu)
    /// a o 2 min späť (ďalší výpadok uprostred filmu). Film pritom potrebuje 5–40 Mb/s; gigabitová linka hreje
    /// čip siete aj dosku celý film ([H] – čip siete je v tej istej plastovej krabičke).
    ///
    /// Počas filmu preto ide 100 → 1000 Mb/s len pri **trvalej** potrebe: prenos aspoň [`ALR_FILM_HORE_MBS`]
    /// [`ALR_FILM_HORE_S`] sekúnd za sebou (napr. 4K remux nad 80 Mb/s) – krátke naplnenie zásobníka nie. Ostatné
    /// prechody (10 → 100 hneď, 1000 → 100 po 2 min malého prenosu, 100 → 10 po 5 min ticha v pauze) ostávajú
    /// ako mimo filmu. Mimo filmu sa nemení nič ([`SietPodlaPotreby::krok`]).
    pub fn krok_pri_filme(&mut self, dt_s: f64, mbit_s: f64, film: bool) -> Option<u32> {
        if !film || self.mbs != 100 {
            return self.krok(dt_s, mbit_s);
        }
        if self.strop <= 100 {
            // H300: na gigabit sa nejde – zostáva len prechod do pokoja (10 Mb/s po 5 min ticha)
            return self.krok(dt_s, mbit_s);
        }
        self.nad_s = if mbit_s >= ALR_FILM_HORE_MBS { self.nad_s + dt_s } else { 0.0 };
        self.pod_s = if mbit_s < ALR_POKOJ_MBS { self.pod_s + dt_s } else { 0.0 };
        let novy = if self.nad_s >= ALR_FILM_HORE_S {
            1000
        } else if self.pod_s >= 300.0 {
            10
        } else {
            return None;
        };
        *self = SietPodlaPotreby { mbs: novy, nad_s: 0.0, pod_s: 0.0, strop: self.strop };
        Some(novy)
    }
}

/// H281: prenos (Mb/s), pri ktorom film naozaj potrebuje gigabit (100 Mb/s linka prenesie ~94 Mb/s).
pub const ALR_FILM_HORE_MBS: f64 = 85.0;
/// H281: ako dlho (s) musí film potrebovať viac ako 85 Mb/s, kým sa linka prepne na gigabit – naplnenie zásobníka
/// prehrávača (desiatky MB) trvá pri 100 Mb/s len niekoľko sekúnd.
pub const ALR_FILM_HORE_S: f64 = 20.0;

/// H281: rýchlosť drôtovej linky z `/sys/class/net/<rozhranie>/{carrier,speed}` (Mb/s) – pre riadok `FILM_CHLAD
/// siet_mbs=`. Rozhranie bez spojenia, bezdrôtové (`wireless/`) a `lo` sa vynechajú; neznáma rýchlosť (-1) = `None`.
pub fn rychlost_linky(koren_net: &Path) -> Option<u32> {
    let mut mena: Vec<_> = std::fs::read_dir(koren_net).ok()?.flatten().map(|z| z.path()).collect();
    mena.sort();
    mena.into_iter().find_map(|r| {
        let meno = r.file_name()?.to_string_lossy().to_string();
        if meno == "lo" || r.join("wireless").exists() {
            return None;
        }
        let citaj = |f: &str| std::fs::read_to_string(r.join(f)).ok().map(|s| s.trim().to_string());
        if citaj("carrier").as_deref() != Some("1") {
            return None;
        }
        citaj("speed")?.parse::<i64>().ok().filter(|&s| s > 0).map(|s| s as u32)
    })
}

/// R170: čip siete bez kábla spí. Rozhranie bez spojenia sa po minúte vypne (PHY do úsporného stavu, takty
/// radiča preč) a raz za 30 s sa na pár sekúnd zapne – ak sa medzitým zasunul kábel, spojenie sa dohodne.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kabel {
    /// Rozhranie zapnuté; ako dlho je bez spojenia.
    Zapnute { bez_kabla_s: f64 },
    /// Rozhranie vypnuté (čip spí).
    Spi { s: f64 },
    /// Rozhranie na chvíľu zapnuté – hľadá sa kábel.
    Hlada { s: f64 },
}

/// Čo urobiť s rozhraním po kroku.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PrechodKabla {
    /// Prvýkrát bez kábla – vypnúť (oznámiť).
    Uspi,
    /// Krátko zapnúť a hľadať kábel.
    Hladaj,
    /// Kábel sa nenašiel – znova vypnúť.
    Spat,
    /// Kábel sa našiel – rozhranie ostáva zapnuté (oznámiť).
    Najdeny,
    /// R191: kábel je zapojený, ale sieť nič nepotrebuje – čip siete znova spí.
    Overeny,
}

/// Bez spojenia takto dlho → čip siete spí.
pub const BEZ_KABLA_S: f64 = 60.0;
/// Ako dlho čip spí medzi hľadaniami kábla.
pub const SPANOK_PHY_S: f64 = 30.0;
/// Ako dlho sa čaká na spojenie pri hľadaní (dohodnutie 10/100 Mb/s trvá 2–3 s).
pub const HLADANIE_S: f64 = 6.0;
/// R191: ako dlho spí čip siete, keď sieť nič nepotrebuje (kábel sa len občas overí).
pub const SPANOK_NEPOTREBNEJ_S: f64 = 300.0;

impl Kabel {
    pub fn novy() -> Kabel {
        Kabel::Zapnute { bez_kabla_s: 0.0 }
    }

    /// R247: niečo potrebuje sieť hneď (zberač meraní) – spiaci čip sa zapne v najbližšom kroku.
    pub fn zobud(&mut self) {
        if let Kabel::Spi { s } = self {
            *s = SPANOK_NEPOTREBNEJ_S.max(SPANOK_PHY_S);
        }
    }

    /// Riadi ho správca (spí alebo hľadá) – stav „bez spojenia“ je zámer, nie zmena.
    pub fn riadeny(&self) -> bool {
        !matches!(self, Kabel::Zapnute { .. })
    }

    /// Krok: čas od posledného kroku (s) a či je spojenie (kábel s dohodnutou rýchlosťou).
    #[cfg(test)]
    pub fn krok(&mut self, dt_s: f64, spojenie: bool) -> Option<PrechodKabla> {
        self.krok_s_potrebou(dt_s, spojenie, true)
    }

    /// R191: krok s ohľadom na to, či sieť niečo potrebuje. SKLENÍK zatiaľ nemá sieťové služby (spojenie s PC
    /// KORENE príde neskôr) – keď sieť nič nepotrebuje, čip siete spí aj so zapojeným káblom a kábel sa overí
    /// raz za 5 minút (gigabitový čip LAN7515 na RPi 3 B+ je najväčší zdroj tepla v pokoji).
    pub fn krok_s_potrebou(&mut self, dt_s: f64, spojenie: bool, potrebna: bool) -> Option<PrechodKabla> {
        if !potrebna {
            let (novy, prechod) = match *self {
                Kabel::Zapnute { bez_kabla_s } if bez_kabla_s + dt_s >= BEZ_KABLA_S => {
                    (Kabel::Spi { s: 0.0 }, Some(PrechodKabla::Uspi))
                }
                Kabel::Zapnute { bez_kabla_s } => (Kabel::Zapnute { bez_kabla_s: bez_kabla_s + dt_s }, None),
                Kabel::Spi { s } if s + dt_s >= SPANOK_NEPOTREBNEJ_S => {
                    (Kabel::Hlada { s: 0.0 }, Some(PrechodKabla::Hladaj))
                }
                Kabel::Spi { s } => (Kabel::Spi { s: s + dt_s }, None),
                Kabel::Hlada { .. } if spojenie => (Kabel::Spi { s: 0.0 }, Some(PrechodKabla::Overeny)),
                Kabel::Hlada { s } if s + dt_s >= HLADANIE_S => {
                    (Kabel::Spi { s: 0.0 }, Some(PrechodKabla::Spat))
                }
                Kabel::Hlada { s } => (Kabel::Hlada { s: s + dt_s }, None),
            };
            *self = novy;
            return prechod;
        }
        let (novy, prechod) = match *self {
            Kabel::Zapnute { .. } if spojenie => (Kabel::novy(), None),
            Kabel::Zapnute { bez_kabla_s } if bez_kabla_s + dt_s >= BEZ_KABLA_S => {
                (Kabel::Spi { s: 0.0 }, Some(PrechodKabla::Uspi))
            }
            Kabel::Zapnute { bez_kabla_s } => (Kabel::Zapnute { bez_kabla_s: bez_kabla_s + dt_s }, None),
            Kabel::Spi { s } if s + dt_s >= SPANOK_PHY_S => {
                (Kabel::Hlada { s: 0.0 }, Some(PrechodKabla::Hladaj))
            }
            Kabel::Spi { s } => (Kabel::Spi { s: s + dt_s }, None),
            Kabel::Hlada { .. } if spojenie => (Kabel::novy(), Some(PrechodKabla::Najdeny)),
            Kabel::Hlada { s } if s + dt_s >= HLADANIE_S => (Kabel::Spi { s: 0.0 }, Some(PrechodKabla::Spat)),
            Kabel::Hlada { s } => (Kabel::Hlada { s: s + dt_s }, None),
        };
        *self = novy;
        prechod
    }
}

/// Fáza tepelného pokusu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Faza {
    pub nazov: &'static str,
    pub obraz: Ciel,
    pub stav: StavObrazu,
    /// Úsporné periférie: USB kľúč spí, jadrá v pokoji zaparkované, sieť podľa potreby.
    pub periferie: bool,
    /// Takt obvodu obrazu VPU v MHz (R166; 666 = ako hlavné jadro, 333 = Full HD, 51 = zaparkovaný).
    pub vpu_mhz: u32,
    /// R178: nepoužité radiče kariet odpojené (eMMC Androidu, slot Wi-Fi bez ovládača).
    pub radice: bool,
    /// R184: záťaž počas fázy dlhého testu hardvéru.
    pub zataz: Zataz,
    /// R184: hlboký spánok jadier (R167) smie byť zapnutý.
    pub spanok: bool,
    /// R192: čip siete spí aj s káblom (R191) – na RPi zvlášť fáza, lebo LAN7515 hreje najviac.
    pub siet_spi: bool,
}

/// R184: čo počas fázy dlhého testu pracuje.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zataz {
    Ziadna,
    /// Všetky jadrá počítajú úlohu so známym výsledkom (test_jadier).
    Jadra,
    /// Zápis a kontrola veľkých blokov RAM (test_pamate).
    Pamat,
}

/// Dĺžka fázy (s) – asi 2 časové konštanty krabičky (X96: τ ≈ 5–9 min); zvyšok dopočíta model.
pub const FAZA_S: u64 = 15 * 60;

/// Takt VPU: ako hlavné jadro (aj 4K), dosť pre Full HD, zaparkovaný pri vypnutom obraze (R166).
///
/// R175 (meranie 23. 11. 2026, X96 Max Plus, 1080p @ 60 Hz): 333 MHz stačí na obraz Full HD bez
/// zväčšovania, ale **nie na zväčšovaný chladný obraz** (960×540 → 1920×1080) – rovina OSD nestíha čítať,
/// chýba modrá zložka, obraz sa posunie a vľavo je pás. Pokus 23. 11. popoludní: **500 MHz zväčšovaný obraz
/// zvládne** (fáza 4 bez chýb, −0,7 °C oproti 666 MHz) – zväčšovaný obraz ide na stredný takt.
pub const VPU_PLNY: u32 = 666;
/// Stredný takt (zdroj fclk_div4) – stačí na zväčšovaný obraz 1080p60 (R175, pokus 23. 11. 2026).
pub const VPU_STREDNY: u32 = 500;
pub const VPU_PARKOVANY: u32 = 51;

const fn f(nazov: &'static str, obraz: Ciel, stav: StavObrazu, periferie: bool, vpu_mhz: u32) -> Faza {
    Faza {
        nazov,
        obraz,
        stav,
        periferie,
        vpu_mhz,
        radice: false,
        zataz: Zataz::Ziadna,
        spanok: false,
        siet_spi: periferie,
    }
}

/// R192: fáza RPi – takt VPU sa nemení (RPi nemá uzol VPU SKLENÍKA), sieť spí len kde sa povie.
const fn f_rpi(nazov: &'static str, obraz: Ciel, stav: StavObrazu, periferie: bool, siet_spi: bool) -> Faza {
    let mut z = f(nazov, obraz, stav, periferie, VPU_PLNY);
    z.siet_spi = siet_spi;
    z
}

/// R184: fáza dlhého testu – vypnutý obraz, úsporné periférie, odpojené radiče, zaparkované VPU.
const fn test_hw(nazov: &'static str, zataz: Zataz, spanok: bool) -> Faza {
    Faza {
        nazov,
        obraz: Ciel::Chladny,
        stav: StavObrazu::Vypnuty,
        periferie: true,
        vpu_mhz: VPU_PARKOVANY,
        radice: true,
        zataz,
        spanok,
        siet_spi: true,
    }
}

const fn s_radicmi(mut z: Faza, nazov: &'static str) -> Faza {
    z.nazov = nazov;
    z.radice = true;
    z
}

/// Index kontrolnej fázy „pôvodne – kontrola“ (základ porovnania); po nej nasledujú fázy dlhého testu.
pub const ZAKLAD: usize = 8;
/// Počet fáz bežného tepelného pokusu.
pub const ZAKLADNE_FAZY: usize = ZAKLAD + 1;

/// Počet fáz: bežný pokus 9 (2 h 15 min), dlhý test hardvéru 12 (3 h, R184).
pub fn pocet_faz(dlhy: bool) -> usize {
    if dlhy { FAZY.len() } else { ZAKLADNE_FAZY }
}

pub const FAZY: [Faza; 12] = [
    f("pôvodne (ako doteraz)", Ciel::Povodny, StavObrazu::Zapnuty, false, VPU_PLNY),
    f("úsporné periférie", Ciel::Povodny, StavObrazu::Zapnuty, true, VPU_PLNY),
    f("chladný obraz", Ciel::Chladny, StavObrazu::Zapnuty, true, VPU_PLNY),
    f("chladný + takt VPU 500", Ciel::Chladny, StavObrazu::Zapnuty, true, VPU_STREDNY),
    f("čierny obraz", Ciel::Chladny, StavObrazu::Cierny, true, VPU_PLNY),
    f("obraz vypnutý", Ciel::Chladny, StavObrazu::Vypnuty, true, VPU_PLNY),
    f("vypnutý + VPU zaparkovaný", Ciel::Chladny, StavObrazu::Vypnuty, true, VPU_PARKOVANY),
    s_radicmi(f("", Ciel::Chladny, StavObrazu::Vypnuty, true, VPU_PARKOVANY), "+ odpojené eMMC a Wi-Fi"),
    f("pôvodne – kontrola", Ciel::Povodny, StavObrazu::Zapnuty, false, VPU_PLNY),
    // R184 – dlhý test hardvéru
    test_hw("záťaž – všetky jadrá", Zataz::Jadra, false),
    test_hw("záťaž – pamäť RAM", Zataz::Pamat, false),
    test_hw("chladnutie + spánok jadier", Zataz::Ziadna, true),
];

/// R192: fázy pokusu na Raspberry Pi – čo hreje najviac, každé opatrenie zvlášť:
/// čip USB a siete (LAN7515 na RPi 3 B+, LAN9514 na RPi 3 B) je najväčší ovplyvniteľný spotrebič, preto má
/// spánok siete vlastnú fázu; takt VPU na RPi neriadi SKLENÍK (firmvér), namiesto fáz VPU sú fázy s vypnutým
/// obrazom a pôvodnými perifériami a opakovanie vypnutého obrazu – rozdiel dvoch rovnakých fáz ukáže presnosť
/// merania (Wi-Fi a Bluetooth sú na RPi vypnuté už prekrytím v `config.txt`, R112).
pub const FAZY_RPI: [Faza; 12] = [
    f_rpi("pôvodne (ako doteraz)", Ciel::Povodny, StavObrazu::Zapnuty, false, false),
    f_rpi("úsporné periférie", Ciel::Povodny, StavObrazu::Zapnuty, true, false),
    f_rpi("+ sieť spí aj s káblom", Ciel::Povodny, StavObrazu::Zapnuty, true, true),
    f_rpi("chladný obraz", Ciel::Chladny, StavObrazu::Zapnuty, true, true),
    f_rpi("čierny obraz", Ciel::Chladny, StavObrazu::Cierny, true, true),
    f_rpi("obraz vypnutý", Ciel::Chladny, StavObrazu::Vypnuty, true, true),
    f_rpi("vypnutý, periférie pôvodné", Ciel::Chladny, StavObrazu::Vypnuty, false, false),
    s_radicmi(f_rpi("", Ciel::Chladny, StavObrazu::Vypnuty, true, true), "obraz vypnutý – opakovanie"),
    f_rpi("pôvodne – kontrola", Ciel::Povodny, StavObrazu::Zapnuty, false, false),
    test_hw("záťaž – všetky jadrá", Zataz::Jadra, false),
    test_hw("záťaž – pamäť RAM", Zataz::Pamat, false),
    test_hw("chladnutie + spánok jadier", Zataz::Ziadna, true),
];

/// Fázy pokusu pre zariadenie: RPi alebo TV krabička / Odroid (s taktom VPU).
pub fn fazy(rpi: bool) -> &'static [Faza; 12] {
    if rpi { &FAZY_RPI } else { &FAZY }
}

/// R192: rozbor „čo hreje“ – (opatrenie, fáza bez neho, fáza s ním); úspora = rozdiel ustálených teplôt.
fn rozbor(rpi: bool) -> &'static [(&'static str, usize, usize)] {
    if rpi {
        &[
            ("USB strom spí, jadrá zaparkované, sieť 100 Mb/s", ZAKLAD, 1),
            ("čip siete spí aj s káblom", 1, 2),
            ("chladný obraz (24 Hz, 16 b, 960×540)", 2, 3),
            ("čierny obraz", 3, 4),
            ("obraz vypnutý (HDMI bez signálu)", 4, 5),
            ("úsporné periférie pri vypnutom obraze", 6, 7),
            ("všetko spolu", ZAKLAD, 7),
        ]
    } else {
        &[
            ("úsporné periférie", ZAKLAD, 1),
            ("chladný obraz", 1, 2),
            ("takt VPU 500 MHz pri obraze", 2, 3),
            ("čierny obraz", 2, 4),
            ("obraz vypnutý", 4, 5),
            ("VPU zaparkovaný", 5, 6),
            ("eMMC a Wi-Fi odpojené", 6, 7),
            ("všetko spolu", ZAKLAD, 7),
        ]
    }
}

/// Takt VPU mimo pokusu (R182): **len vypnutý obraz → zaparkovaný**, inak vždy plný takt. Televízor (HDMI
/// s YCbCr) je na takt obvodu obrazu citlivejší ako monitor cez redukciu do VGA – kým sa nižší takt pri
/// zapnutom obraze neoverí na oboch, mení sa len tam, kde obraz aj tak nie je (−1,4 °C z pokusu 23. 11.).
/// Pred zapnutím obrazu sa takt vráti na plný (KLÍČ zvyšuje pred zmenou obrazu, znižuje až po nej).
pub fn takt_vpu(stav: StavObrazu) -> u32 {
    match stav {
        StavObrazu::Vypnuty => VPU_PARKOVANY,
        _ => VPU_PLNY,
    }
}

/// Fáza v danom čase od začiatku pokusu; `None` po skončení.
pub fn faza(s: u64, pocet: usize) -> Option<usize> {
    let i = (s / FAZA_S) as usize;
    (i < pocet.min(FAZY.len())).then_some(i)
}

/// Minúty záznamov samomerania pri pokuse: začiatok a koniec každej fázy.
pub fn milniky_pokusu(pocet: usize) -> Vec<u32> {
    (0..=pocet.min(FAZY.len()) as u32).map(|i| i * (FAZA_S / 60) as u32).collect()
}

/// Čo má byť teraz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rozhodnutie {
    pub obraz: Ciel,
    pub stav: StavObrazu,
    pub periferie: bool,
    pub faza: Option<usize>,
    /// Človek práve používa ovládač, hoci fáza chce obraz zhasnutý – fáza je rušená.
    pub rusi: bool,
    /// Takt VPU, ktorý chce fáza pokusu (mimo pokusu `None` – podľa režimu, `takt_vpu`).
    pub vpu_mhz: Option<u32>,
    /// R178: odpojiť nepoužité radiče kariet.
    pub radice: bool,
    /// R167: hlboký spánok jadier smie byť zapnutý (v pokuse nie – fázy sa porovnávajú s predošlými pokusmi).
    pub jadra_spia: bool,
    /// R184: záťaž dlhého testu hardvéru.
    pub zataz: Zataz,
    /// R192: čip siete smie spať aj s káblom (mimo pokusu vždy – podľa prepínača `siet_spi`).
    pub siet_spi: bool,
}

/// Ako dlho po stlačení ostane obraz zapnutý aj vo fáze pokusu, ktorá ho zhasína.
pub const PREBUDENIE_S: u64 = 60;

/// Rozhodnutie podľa pokusu (čas od jeho začiatku) alebo bežnej politiky.
pub fn rozhodni(
    pokus_s: Option<u64>,
    pocet: usize,
    fazy: &[Faza; 12],
    necinnost_s: u64,
    obraz: Ciel,
    z: &Zhasinanie,
) -> Rozhodnutie {
    if let Some(i) = pokus_s.and_then(|s| faza(s, pocet)) {
        let f = fazy[i];
        let rusi = f.stav != StavObrazu::Zapnuty && necinnost_s < PREBUDENIE_S;
        return Rozhodnutie {
            obraz: f.obraz,
            stav: if rusi { StavObrazu::Zapnuty } else { f.stav },
            periferie: f.periferie,
            faza: Some(i),
            rusi,
            // prebudený obraz vo fáze s vypnutým obrazom potrebuje takt na zobrazenie
            // rušená fáza: zapnutý chladný obraz je zväčšovaný – stredný takt stačí (R175)
            vpu_mhz: Some(if rusi { f.vpu_mhz.max(VPU_STREDNY) } else { f.vpu_mhz }),
            radice: f.radice,
            jadra_spia: f.spanok,
            zataz: f.zataz,
            siet_spi: f.siet_spi,
        };
    }
    Rozhodnutie {
        obraz,
        stav: z.stav(necinnost_s),
        periferie: true,
        faza: None,
        rusi: false,
        vpu_mhz: None,
        radice: true,
        jadra_spia: true,
        zataz: Zataz::Ziadna,
        siet_spi: true,
    }
}

/// **H101 (nález kontroly 1):** „čierny“ obraz TV smie Domov ukázať ako šetrič (`OBRAZ setric`) len vtedy, keď
/// prišiel zo zhasínania pri nečinnosti (`z` – so šetričom, [`Zhasinanie::so_setricom`]) a obraz nezhasína nič iné:
/// ochrana pamäte DDR (R164 – pamäť sa nemá čítať, šetrič by ju čítal ďalej), spiaci televízor (`tv_spi` – R181,
/// nález 5: nikto ho nevidí), skúška zvuku pri nečinnosti (H67) ani fáza tepelného pokusu. Inak `OBRAZ cierny` –
/// rovina zhasne. Volá sa aj na 32-bitových doskách (Domov tam nie je – `BezFilmu::obraz` ho zahodí).
pub fn cierny_je_setric(
    r: &Rozhodnutie,
    z: &Zhasinanie,
    necinnost_s: u64,
    ochrana_pamate: bool,
    tv_spi: bool,
) -> bool {
    r.faza.is_none()
        && r.stav == StavObrazu::Cierny
        && z.stav(necinnost_s) == StavObrazu::Cierny
        && !z.po_strope_setrica(necinnost_s)
        && !ochrana_pamate
        && !tv_spi
}

/// **R181, H101 (nález kontroly 5):** televízor zaspal (CEC) – obraz hneď vypnutý, ak ho vypínať smie (`vypni=`);
/// pri `vypni=0` (nikdy nevypnúť) aspoň čierny: rovina zhasne, signál HDMI beží (prebudenie okamžité) – šetrič do
/// spiaceho televízora nekreslí (predtým pri `vypni=0` kreslil navždy). Strop šetriča nie je (rozhodne vlastník).
pub fn obraz_pri_spiacom_tv(z: &Zhasinanie) -> StavObrazu {
    if z.vypnuty_po_s.is_some() { StavObrazu::Vypnuty } else { StavObrazu::Cierny }
}

/// Odhad ustálenej teploty fázy z jej krivky.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Odhad {
    pub zaciatok: f64,
    pub koniec: f64,
    /// Kam by sa teplota ustálila (T∞).
    pub ustalena: f64,
    /// Časová konštanta (s).
    pub tau_s: f64,
    /// Stredná odchýlka bodov od modelu (°C).
    pub odchylka: f64,
    /// τ je dosť krátka voči dĺžke fázy, aby odhad T∞ platil.
    pub spolahlivy: bool,
}

/// Odhad T∞ z bodov (čas od začiatku fázy v s, teplota °C): pre každé τ z mriežky (30 s – 2 h, logaritmicky)
/// lineárne najmenšie štvorce pre T = a + b·e^(−t/τ); vyhrá τ s najmenšou odchýlkou.
pub fn odhad_ustalenej(body: &[(f64, f64)]) -> Option<Odhad> {
    if body.len() < 4 {
        return None;
    }
    let (zaciatok, koniec) = (body[0].1, body[body.len() - 1].1);
    let dlzka = body[body.len() - 1].0 - body[0].0;
    let rozsah =
        body.iter().map(|b| b.1).fold(f64::MIN, f64::max) - body.iter().map(|b| b.1).fold(f64::MAX, f64::min);
    let n = body.len() as f64;
    let priemer = body.iter().map(|b| b.1).sum::<f64>() / n;
    if rozsah < 0.3 {
        // teplota sa nemenila – je ustálená
        return Some(Odhad {
            zaciatok,
            koniec,
            ustalena: priemer,
            tau_s: 0.0,
            odchylka: 0.0,
            spolahlivy: true,
        });
    }
    let t0 = body[0].0;
    // pre dané τ: lineárne najmenšie štvorce pre T = a + b·e^(−t/τ) → (súčet štvorcov, a)
    let prisposob = |tau: f64| -> Option<(f64, f64)> {
        let (mut se, mut see, mut st, mut set) = (0.0, 0.0, 0.0, 0.0);
        for &(t, v) in body {
            let e = (-(t - t0) / tau).exp();
            se += e;
            see += e * e;
            st += v;
            set += e * v;
        }
        let det = n * see - se * se;
        if det.abs() < 1e-9 {
            return None;
        }
        let b = (n * set - se * st) / det;
        let a = (st - b * se) / n;
        let ss: f64 = body.iter().map(|&(t, v)| (v - a - b * (-(t - t0) / tau).exp()).powi(2)).sum();
        Some((ss, a))
    };
    let mriezka = |k: f64| 30.0 * (7200.0f64 / 30.0).powf(k / 120.0);
    let mut najlepsi: Option<(f64, f64, f64, f64)> = None; // (súčet štvorcov, a, τ, k)
    for k in 0..=120 {
        let tau = mriezka(k as f64);
        if let Some((ss, a)) = prisposob(tau)
            && najlepsi.is_none_or(|x| ss < x.0)
        {
            najlepsi = Some((ss, a, tau, k as f64));
        }
    }
    // spresnenie medzi susedmi mriežky (zlatý rez)
    let (_, _, _, k) = najlepsi?;
    let (mut lo, mut hi) = ((k - 1.0).max(0.0), (k + 1.0).min(120.0));
    let g = (5f64.sqrt() - 1.0) / 2.0;
    for _ in 0..40 {
        let (k1, k2) = (hi - g * (hi - lo), lo + g * (hi - lo));
        let s1 = prisposob(mriezka(k1)).map_or(f64::MAX, |x| x.0);
        let s2 = prisposob(mriezka(k2)).map_or(f64::MAX, |x| x.0);
        if s1 < s2 {
            hi = k2;
        } else {
            lo = k1;
        }
    }
    let tau = mriezka((lo + hi) / 2.0);
    if let Some((ss, a)) = prisposob(tau)
        && najlepsi.is_some_and(|x| ss <= x.0)
    {
        najlepsi = Some((ss, a, tau, k));
    }
    let (ss, a, tau, _) = najlepsi?;
    let spolahlivy = tau <= 1.5 * dlzka.max(1.0);
    // R224 (RPi 3 B+ 25. 11.): pri τ oveľa dlhšej ako fáza a malej zmene (šum snímača 0,5 °C) vyšla
    // extrapolácia 20,9 °C – pod izbou. Neistý odhad sa preto drží blízko nameraného konca fázy.
    let ustalena = if spolahlivy { a } else { koniec + (a - koniec).clamp(-0.5 * rozsah, 0.5 * rozsah) };
    Some(Odhad { zaciatok, koniec, ustalena, tau_s: tau, odchylka: (ss / n).sqrt(), spolahlivy })
}

fn c(x: f64) -> String {
    format!("{x:.1}").replace('.', ",")
}

/// Výsledok pokusu do správy: krivka (s od začiatku pokusu, teplota) a rušené fázy.
///
/// Prvé meranie X96 (23. 11. 2026) ukázalo, že fáza 1 začína so studenou skrinkou: popri rýchlom ohreve
/// čipu (τ ≈ 8 min) sa skrinka a podložka zohrievajú oveľa pomalšie, takže ustálená teplota fázy 1 vyjde
/// nižšia ako v rovnakej fáze 6 (+4,4 °C pri izbe stálej 24,5–24,9 °C). Lineárna oprava „posunu okolia“ by
/// preto skresľovala. Základom je **fáza 6** (rovnaký stav ako fáza 1, ale so zohriatou krabičkou ako
/// ostatné fázy) a vedľa je **zmena oproti predošlej fáze** – tá je najspoľahlivejšia.
pub fn vysledok_pokusu(krivka: &[(u64, f64)], rusene: &[bool], pocet: usize, rpi: bool, nl: &str) -> String {
    let fazy = fazy(rpi);
    let n = pocet.min(fazy.len());
    let zakl = ZAKLAD.min(n - 1);
    let odhady: Vec<Option<Odhad>> = (0..n)
        .map(|i| {
            let (od, po) = (i as u64 * FAZA_S, (i as u64 + 1) * FAZA_S);
            let body: Vec<(f64, f64)> =
                krivka.iter().filter(|b| b.0 >= od && b.0 <= po).map(|b| (b.0 as f64, b.1)).collect();
            odhad_ustalenej(&body)
        })
        .collect();
    let zaklad = odhady[zakl].or(odhady[0]).map(|o| o.ustalena);
    let znamienko = |r: f64| format!("{}{} °C", if r > 0.0 { "+" } else { "" }, c(r));
    let mut t = format!(
        "  {n} fáz po {} min – rovnaké miesto, žiadna práca; ustálená teplota odhadnutá modelom ohrevu{nl}",
        FAZA_S / 60
    );
    t += &format!(
        "  {:<33} {:>8} {:>8} {:>12} {:>7} {:>10} {:>12}{nl}",
        "fáza", "začiatok", "koniec", "ustálila by", "τ", "krok", "oproti pôv.*"
    );
    for (i, f) in fazy.iter().enumerate().take(n) {
        let Some(o) = odhady[i] else {
            t += &format!("  {:<33} {:>8}{nl}", format!("{} {}", i + 1, f.nazov), "nemerané");
            continue;
        };
        let krok = match (i, i.checked_sub(1).and_then(|p| odhady[p])) {
            (0, _) => "–".to_string(),
            (_, _) if i == zakl => "–".to_string(),
            (_, Some(p)) => znamienko(o.ustalena - p.ustalena),
            _ => "–".into(),
        };
        let oproti = match zaklad {
            _ if i == zakl => "základ".to_string(),
            _ if i == 0 => "studený štart".to_string(),
            Some(z) => znamienko(o.ustalena - z),
            None => "–".into(),
        };
        t += &format!(
            "  {:<33} {:>8} {:>8} {:>12} {:>7} {:>10} {:>12}{}{}{nl}",
            format!("{} {}", i + 1, f.nazov),
            format!("{} °C", c(o.zaciatok)),
            format!("{} °C", c(o.koniec)),
            format!("{}{} °C", if o.spolahlivy { "" } else { "≈" }, c(o.ustalena)),
            if o.tau_s > 0.0 { format!("{:.0} min", o.tau_s / 60.0) } else { "–".into() },
            krok,
            oproti,
            if rusene.get(i).copied().unwrap_or(false) { " · rušené (ovládač)" } else { "" },
            if o.odchylka > 0.5 { format!(" · odchýlka {} °C", c(o.odchylka)) } else { String::new() },
        );
    }
    if let (Some(a), Some(z)) = (odhady[0], odhady[zakl]) {
        t += &format!(
            "  * základ = fáza {} (pôvodný stav so zohriatou krabičkou); fáza 1 vyšla o {} – pomalé zohrievanie skrinky{nl}",
            zakl + 1,
            znamienko(a.ustalena - z.ustalena)
        );
    } else {
        t += &format!(
            "  * bez kontrolnej fázy {} – základom je fáza 1 (studený štart, krok je spoľahlivejší){nl}",
            zakl + 1
        );
    }
    t += &format!("  krok = zmena oproti predošlej fáze · ≈ = fáza krátka na spoľahlivý odhad{nl}");
    // R192: čo hreje – úspora každého opatrenia, od najväčšej
    let mut uspory: Vec<(&str, f64, bool)> = rozbor(rpi)
        .iter()
        .filter(|(_, bez, s)| *bez < n && *s < n)
        .filter_map(|&(popis, bez, s)| {
            let (a, b) = (odhady[bez]?, odhady[s]?);
            let rus = rusene.get(bez).copied().unwrap_or(false) || rusene.get(s).copied().unwrap_or(false);
            Some((popis, a.ustalena - b.ustalena, rus || !a.spolahlivy || !b.spolahlivy))
        })
        .collect();
    if !uspory.is_empty() {
        let spolu = uspory.iter().position(|u| u.0 == "všetko spolu").map(|i| uspory.remove(i));
        uspory.sort_by(|a, b| b.1.total_cmp(&a.1));
        t += &format!("  čo hreje – úspora opatrení (fáza bez − fáza s ním), od najväčšej:{nl}");
        for (popis, d, neiste) in uspory.iter().chain(spolu.iter()) {
            t += &format!(
                "    {:<48} {:>9}{}{nl}",
                popis,
                znamienko(-d),
                if *neiste { " (neisté)" } else { "" }
            );
        }
    }
    // R192: RPi – fázy 6 a 8 sú rovnaké; ich rozdiel je presnosť merania
    if rpi
        && n > 7
        && let (Some(a), Some(b)) = (odhady[5], odhady[7])
    {
        t += &format!(
            "  presnosť: rovnaký stav (fázy 6 a 8) sa líši o {} °C – menšie úspory sú v rámci chyby merania{nl}",
            c((a.ustalena - b.ustalena).abs())
        );
    }
    if n > ZAKLADNE_FAZY {
        t += &format!(
            "  fázy {}–{n}: dlhý test hardvéru (R184) – záťaž jadier a pamäte pri vypnutom obraze, potom chladnutie{nl}",
            ZAKLADNE_FAZY + 1
        );
    }
    t
}

/// Zariadenia USB s rozhraním úložiska (trieda 08) – adresáre v `/sys/bus/usb/devices`.
pub fn usb_ulozisko(koren: &Path) -> Vec<PathBuf> {
    let zar = koren.join("sys/bus/usb/devices");
    let mut v: Vec<PathBuf> = fs::read_dir(&zar)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|z| {
            let meno = z.file_name().into_string().ok()?;
            let (zariadenie, _) = meno.split_once(':')?;
            let trieda = fs::read_to_string(z.path().join("bInterfaceClass")).ok()?;
            (trieda.trim() == "08").then(|| zar.join(zariadenie))
        })
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Adresáre zariadení SCSI (disk „0:0:0:0“) pod zariadením USB.
fn scsi_pod(adresar: &Path, hlbka: u32, v: &mut Vec<PathBuf>) {
    if hlbka == 0 {
        return;
    }
    for z in fs::read_dir(adresar).into_iter().flatten().flatten() {
        let p = z.path();
        let meno = z.file_name().to_string_lossy().into_owned();
        let casti: Vec<&str> = meno.split(':').collect();
        if casti.len() == 4 && casti.iter().all(|c| !c.is_empty() && c.bytes().all(|b| b.is_ascii_digit())) {
            v.push(p);
        } else if (meno.contains(':') || meno.starts_with("host") || meno.starts_with("target"))
            && z.file_type().is_ok_and(|t| t.is_dir())
        {
            scsi_pod(&p, hlbka - 1, v);
        }
    }
}

/// R159: USB úložisko spí medzi zápismi (uspanie jadra po `oneskorenie_ms` bez práce) alebo bdie (`spat` =
/// false – pôvodne). Nastaví zariadenie USB aj disk SCSI na ňom. Vráti mená nastavených zariadení USB.
pub fn nastav_spanok_usb(koren: &Path, spat: bool, oneskorenie_ms: u32) -> Vec<String> {
    nastav_spanok_usb_okrem(koren, spat, oneskorenie_ms, None, None).0
}

/// O2 (H187): disky (`sda` …) na zariadení USB – adresáre `block/<disk>` pod jeho diskami SCSI.
fn disky_usb(scsi: &[PathBuf]) -> Vec<String> {
    scsi.iter()
        .flat_map(|s| fs::read_dir(s.join("block")).into_iter().flatten().flatten())
        .map(|z| z.file_name().to_string_lossy().into_owned())
        .collect()
}

/// O2 (H187): meno zariadenia USB (napr. `1-2`), na ktorom je disk `disk` (napr. `sda`) – spúšťací USB kľúč pre
/// hlásenia jadra (O1).
pub fn usb_zariadenie_disku(koren: &Path, disk: &str) -> Option<String> {
    usb_ulozisko(koren).into_iter().find_map(|z| {
        let mut scsi = Vec::new();
        scsi_pod(&z, 4, &mut scsi);
        if disky_usb(&scsi).iter().any(|d| d == disk) {
            z.file_name().map(|m| m.to_string_lossy().into_owned())
        } else {
            None
        }
    })
}

/// R159 + **O2 (H187):** ako [`nastav_spanok_usb`], ale zariadenie USB s diskom `bdie_disk` (spúšťací USB kľúč)
/// bdie aj pri `spat` – 9. 12. 2026 sa spúšťací kľúč 02 X96 po uspaní pri prvom prístupe merania nespamätal (H184);
/// ostatné USB úložiská spia ďalej. **D3 (kontrola H189):** spúšťací kľúč sa pozná aj podľa zariadenia USB
/// `bdie_zariadenie` (cesta v /sys, napr. `1-2`) – po resete sa kľúč znova ohlási s novým diskom (`sdb`), kým stará
/// `sda` drží pripojenie. Vráti (mená nastavených zariadení USB, meno zariadenia, ktoré pri `spat` bdie ako spúšťací
/// kľúč).
pub fn nastav_spanok_usb_okrem(
    koren: &Path,
    spat: bool,
    oneskorenie_ms: u32,
    bdie_disk: Option<&str>,
    bdie_zariadenie: Option<&str>,
) -> (Vec<String>, Option<String>) {
    let mut mena = Vec::new();
    let mut bdie = None;
    for z in usb_ulozisko(koren) {
        let mut ciele = vec![z.clone()];
        scsi_pod(&z, 4, &mut ciele);
        let spustaci = spat
            && (bdie_zariadenie.is_some_and(|b| z.file_name().is_some_and(|m| m == b))
                || bdie_disk.is_some_and(|d| disky_usb(&ciele[1..]).iter().any(|x| x == d)));
        let mut ok = true;
        for c in &ciele {
            let _ = fs::write(c.join("power/autosuspend_delay_ms"), oneskorenie_ms.to_string());
            ok &= fs::write(c.join("power/control"), if spat && !spustaci { "auto" } else { "on" }).is_ok();
        }
        if ok && let Some(m) = z.file_name() {
            let m = m.to_string_lossy().into_owned();
            if spustaci {
                bdie = Some(m.clone());
            }
            mena.push(m);
        }
    }
    (mena, bdie)
}

/// Súčet času v spánku a v činnosti (ms) všetkých USB úložísk – podiel spánku sa počíta z rozdielov. O2 (H187): bez
/// zariadenia `okrem` (spúšťací kľúč, ktorý bdie – podiel spánku ostatných by len riedil).
pub fn cas_spanku_usb(koren: &Path, okrem: Option<&str>) -> Option<(u64, u64)> {
    let mut spi = 0u64;
    let mut bdie = 0u64;
    let mut nasiel = false;
    for z in usb_ulozisko(koren) {
        if okrem.is_some_and(|o| z.file_name().is_some_and(|m| m == o)) {
            continue;
        }
        let cislo = |s: &str| fs::read_to_string(z.join("power").join(s)).ok()?.trim().parse::<u64>().ok();
        if let (Some(s), Some(a)) = (cislo("runtime_suspended_time"), cislo("runtime_active_time")) {
            spi += s;
            bdie += a;
            nasiel = true;
        }
    }
    nasiel.then_some((spi, bdie))
}

/// R191: všetky zariadenia USB okrem úložísk (tie riadi R159) – (cesta, je HID, je rozbočovač, je koreňový).
fn usb_ostatne(koren: &Path) -> Vec<(PathBuf, bool, bool, bool)> {
    let zar = koren.join("sys/bus/usb/devices");
    let ulozisko = usb_ulozisko(koren);
    let mut v: Vec<(PathBuf, bool, bool, bool)> = fs::read_dir(&zar)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|z| {
            let meno = z.file_name().into_string().ok()?;
            if meno.contains(':') || !z.path().join("power/control").exists() {
                return None;
            }
            let p = zar.join(&meno);
            if ulozisko.contains(&p) {
                return None;
            }
            let predpona = format!("{meno}:");
            let hid = fs::read_dir(&zar).into_iter().flatten().flatten().any(|i| {
                i.file_name().to_string_lossy().starts_with(&predpona)
                    && fs::read_to_string(i.path().join("bInterfaceClass")).is_ok_and(|t| t.trim() == "03")
            });
            let rozbocovac = fs::read_to_string(p.join("bDeviceClass")).is_ok_and(|t| t.trim() == "09");
            Some((p, hid, rozbocovac, meno.starts_with("usb")))
        })
        .collect();
    v.sort();
    v
}

/// Oneskorenie uspania HID (klávesnica, myš, ovládač): dlhšie ako pauza pri písaní; stlačenie ho zobudí.
pub const USB_HID_SPANOK_MS: u32 = 4000;
/// Oneskorenie uspania ostatných zariadení USB (čip siete, rozbočovače).
pub const USB_STROM_SPANOK_MS: u32 = 2000;

/// R191: **celý strom USB spí**, keď sa nič nedeje – klávesnica a myš (zobudí ich stlačenie), čip siete
/// (LAN7515 na RPi 3 B+ – rozbočovač a gigabitový Ethernet v jednom), rozbočovače až po koreň. Keď spia
/// všetky periodické zariadenia, radič USB prestane plánovať mikrorámce – na RPi 1–3 zmizne 8000 budení
/// procesora za sekundu (FIQ radiča dwc_otg). `spat` = false vráti pôvodný stav jadra (rozbočovače auto,
/// ostatné on). Vráti počet nastavených zariadení.
pub fn nastav_spanok_usb_stromu(koren: &Path, spat: bool) -> usize {
    let mut n = 0;
    for (p, hid, rozbocovac, _) in usb_ostatne(koren) {
        let oneskorenie = if hid { USB_HID_SPANOK_MS } else { USB_STROM_SPANOK_MS };
        let _ = fs::write(p.join("power/autosuspend_delay_ms"), oneskorenie.to_string());
        let stav = if spat || rozbocovac { "auto" } else { "on" };
        if fs::write(p.join("power/control"), stav).is_ok() {
            n += 1;
        }
    }
    n
}

/// R191: súčet času v spánku a v činnosti (ms) zariadení stromu USB bez koreňových rozbočovačov a úložísk.
pub fn cas_spanku_usb_stromu(koren: &Path) -> Option<(u64, u64)> {
    cas_spanku_stromu(koren, false)
}

/// R192: čas v spánku a v činnosti (ms) zariadení **priamo na koreňovom porte** (1-1, 2-1 …) – keď spia,
/// port je uspaný a radič neposiela mikrorámce: na RPi 1–3 zmizne 8000 prerušení FIQ za sekundu a čip USB
/// a siete (LAN7515/LAN9514 – je to ten rozbočovač na porte 1-1) je v najúspornejšom stave.
pub fn cas_spanku_zbernice_usb(koren: &Path) -> Option<(u64, u64)> {
    cas_spanku_stromu(koren, true)
}

/// Zariadenie USB `1-1` je priamo na koreňovom porte (nie `usb1`, nie `1-1.3`).
fn na_koreni(p: &Path) -> bool {
    p.file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.split_once('-'))
        .is_some_and(|(zb, port)| !zb.starts_with("usb") && !port.contains('.'))
}

/// R201: všetky zariadenia USB (aj úložiská, bez rozhraní) – (cesta, je koreňový rozbočovač).
fn usb_vsetky(koren: &Path) -> Vec<(PathBuf, bool)> {
    let zar = koren.join("sys/bus/usb/devices");
    let mut v: Vec<(PathBuf, bool)> = fs::read_dir(&zar)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|z| {
            let meno = z.file_name().into_string().ok()?;
            (!meno.contains(':') && zar.join(&meno).join("power").exists())
                .then(|| (zar.join(&meno), meno.starts_with("usb")))
        })
        .collect();
    v.sort();
    v
}

/// R192: zariadenia USB, ktoré práve bdejú (meno a výrobok) – čo drží zbernicu hore (R201: aj úložiská).
pub fn usb_bdiace(koren: &Path) -> Vec<String> {
    usb_vsetky(koren)
        .into_iter()
        .filter(|(p, koren_hub)| {
            !koren_hub
                && fs::read_to_string(p.join("power/runtime_status")).is_ok_and(|s| s.trim() == "active")
        })
        .map(|(p, _)| {
            let meno = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            match fs::read_to_string(p.join("product")) {
                Ok(v) if !v.trim().is_empty() => format!("{meno} {}", v.trim()),
                _ => meno,
            }
        })
        .collect()
}

/// R201: čas v spánku a v činnosti (ms) **koreňových rozbočovačov** – na radiči xHCI (X96, Odroid, RPi 4/5)
/// spí koreň, keď spí všetko pod ním: vtedy stojí celá zbernica. Na RPi 1–3 (dwc_otg) koreň nespí nikdy –
/// tam rozhoduje port (`cas_spanku_zbernice_usb`).
pub fn cas_spanku_korenov_usb(koren: &Path) -> Option<(u64, u64)> {
    sucet_spanku(usb_vsetky(koren).into_iter().filter(|(_, k)| *k).map(|(p, _)| p))
}

fn cas_spanku_stromu(koren: &Path, len_koren: bool) -> Option<(u64, u64)> {
    if len_koren {
        // R201: port na koreni drží hore aj úložisko – počíta sa každé zariadenie priamo na koreni
        return sucet_spanku(
            usb_vsetky(koren).into_iter().filter(|(p, k)| !k && na_koreni(p)).map(|(p, _)| p),
        );
    }
    sucet_spanku(usb_ostatne(koren).into_iter().filter(|(_, _, _, k)| !k).map(|(p, _, _, _)| p))
}

fn sucet_spanku(zariadenia: impl Iterator<Item = PathBuf>) -> Option<(u64, u64)> {
    let (mut spi, mut bdie, mut nasiel) = (0u64, 0u64, false);
    for p in zariadenia {
        let cislo = |s: &str| fs::read_to_string(p.join("power").join(s)).ok()?.trim().parse::<u64>().ok();
        if let (Some(s), Some(a)) = (cislo("runtime_suspended_time"), cislo("runtime_active_time")) {
            spi += s;
            bdie += a;
            nasiel = true;
        }
    }
    nasiel.then_some((spi, bdie))
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn zhasinanie_po_krokoch() {
        let z = Zhasinanie::pre_tv(None, None);
        assert_eq!(z.stav(0), StavObrazu::Zapnuty);
        assert_eq!(z.stav(179), StavObrazu::Zapnuty);
        assert_eq!(z.stav(180), StavObrazu::Cierny);
        assert_eq!(z.stav(600), StavObrazu::Vypnuty);
        let nikdy = Zhasinanie::pre_tv(Some(0), Some(0));
        assert_eq!(nikdy.stav(1_000_000), StavObrazu::Zapnuty);
        let len_vypni = Zhasinanie::pre_tv(Some(0), Some(5));
        assert_eq!(len_vypni.stav(299), StavObrazu::Zapnuty);
        assert_eq!(len_vypni.stav(300), StavObrazu::Vypnuty);
        // H89, H94: šetrič (album aj Nočná orchidea) po 10 min – „čierny“ (šetrič) po 10 min, vypnutý najskôr 30 min
        // po začiatku šetriča
        let a = z.so_setricom(Some(10));
        assert_eq!(
            (a.stav(599), a.stav(600), a.stav(2399)),
            (StavObrazu::Zapnuty, StavObrazu::Cierny, StavObrazu::Cierny)
        );
        assert_eq!(a.stav(2400), StavObrazu::Vypnuty);
        assert_eq!(z.so_setricom(None), z);
        assert_eq!(z.so_setricom(Some(0)), z);
        assert_eq!(nikdy.so_setricom(Some(5)).stav(1_000_000), StavObrazu::Cierny, "vypni=0 ostáva nikdy");
        let dlhy = Zhasinanie::pre_tv(Some(3), Some(120)).so_setricom(Some(5));
        assert_eq!(
            (dlhy.stav(299), dlhy.stav(300), dlhy.stav(7200)),
            (StavObrazu::Zapnuty, StavObrazu::Cierny, StavObrazu::Vypnuty)
        );
    }

    /// H101 (nález kontroly 1): „čierny“ z ochrany pamäte DDR (R164 – minúta pokoja pri horúcej pamäti) nie je šetrič
    /// – Domov dostane `OBRAZ cierny` a zhasne rovinu (predtým `OBRAZ cierny` nad Domovom = šetrič, ktorý pamäť číta
    /// ďalej); šetrič len pri „čiernom“ z nečinnosti a bez ochrany; pokus a skúška zvuku (H67) šetrič nie.
    #[test]
    fn h101_cierny_z_ochrany_pamate_nie_je_setric() {
        let z = Zhasinanie::pre_tv(None, None).so_setricom(Some(10));
        let r = |necinnost| rozhodni(None, ZAKLADNE_FAZY, &FAZY, necinnost, Ciel::Chladny, &z);
        // R164 ako v `linux.rs`: horúca pamäť, minúta bez stlačenia → čierny obraz
        let mut horuca = r(120);
        assert_eq!(horuca.stav, StavObrazu::Zapnuty);
        horuca.stav = StavObrazu::Cierny;
        assert!(!cierny_je_setric(&horuca, &z, 120, true, false), "R164 pred časom šetriča – rovina zhasne");
        // čas šetriča: bez ochrany šetrič, s ochranou čierny
        let necinny = r(600);
        assert_eq!(necinny.stav, StavObrazu::Cierny);
        assert!(cierny_je_setric(&necinny, &z, 600, false, false));
        assert!(!cierny_je_setric(&necinny, &z, 600, true, false), "horúca pamäť – šetrič nie");
        // zapnutý a vypnutý obraz nie je šetrič
        assert!(!cierny_je_setric(&r(30), &z, 30, false, false));
        assert!(!cierny_je_setric(&r(2400), &z, 2400, false, false));
        // H67: skúška zvuku – vypnutý obraz len čierny (linka HDMI beží) – nie šetrič
        let mut skuska = r(2400);
        skuska.stav = StavObrazu::Cierny;
        assert!(!cierny_je_setric(&skuska, &z, 2400, false, false));
        // fáza tepelného pokusu so zhasnutým obrazom – nie šetrič
        let mut pokus = rozhodni(Some(FAZA_S * 4 + 10), ZAKLADNE_FAZY, &FAZY, 10_000, Ciel::Chladny, &z);
        pokus.stav = StavObrazu::Cierny;
        assert!(!cierny_je_setric(&pokus, &z, 600, false, false));
    }

    /// H101 (nález kontroly 5): televízor zaspal (CEC) pri `vypni=0` – šetrič končí, obraz čierny (rovina zhasne);
    /// predtým sa obraz menil len pri `vypni=` > 0 a šetrič kreslil do spiaceho televízora navždy. S `vypni=` vypnutý
    /// ako doteraz (R181).
    #[test]
    fn h101_spiaci_televizor_ukonci_setric() {
        let nikdy = Zhasinanie::pre_tv(None, Some(0)).so_setricom(Some(10));
        // ako `linux.rs`: televízor zaspal – obraz podľa `obraz_pri_spiacom_tv`, šetrič len ak nespí
        let spi = |z: &Zhasinanie, necinnost: u64| {
            let mut r = rozhodni(None, ZAKLADNE_FAZY, &FAZY, necinnost, Ciel::Chladny, z);
            r.stav = obraz_pri_spiacom_tv(z);
            (r.stav, cierny_je_setric(&r, z, necinnost, false, true))
        };
        assert_eq!(spi(&nikdy, 5000), (StavObrazu::Cierny, false), "šetrič končí, rovina zhasne");
        assert_eq!(spi(&nikdy, 30), (StavObrazu::Cierny, false), "zhasne hneď, ako R181");
        // bdelý televízor pri vypni=0: šetrič navždy (strop rozhodne vlastník)
        let r = rozhodni(None, ZAKLADNE_FAZY, &FAZY, 5000, Ciel::Chladny, &nikdy);
        assert!(cierny_je_setric(&r, &nikdy, 5000, false, false));
        // vypni= > 0: vypnutý ako doteraz
        let z = Zhasinanie::pre_tv(None, None).so_setricom(Some(10));
        assert_eq!(spi(&z, 30), (StavObrazu::Vypnuty, false));
    }

    /// **H173 (Q2):** pri `vypni=0` šetrič najviac 2 h od začiatku, potom len čierny obraz (rovina zhasne); s `vypni=`
    /// > 0 strop netreba (obraz sa vypne skôr).
    #[test]
    fn h173_strop_setrica_pri_vypni_0() {
        let nikdy = Zhasinanie::pre_tv(None, Some(0)).so_setricom(Some(10));
        let r = |necinnost| rozhodni(None, ZAKLADNE_FAZY, &FAZY, necinnost, Ciel::Chladny, &nikdy);
        let zaciatok = 600;
        assert!(cierny_je_setric(&r(zaciatok), &nikdy, zaciatok, false, false));
        let tesne = zaciatok + SETRIC_STROP_S - 1;
        assert!(cierny_je_setric(&r(tesne), &nikdy, tesne, false, false), "ešte šetrič");
        let po = zaciatok + SETRIC_STROP_S;
        assert_eq!(r(po).stav, StavObrazu::Cierny, "obraz ostáva čierny (vypni=0 – nikdy vypnutý)");
        assert!(!cierny_je_setric(&r(po), &nikdy, po, false, false), "po 2 h len čierny – šetrič končí");
        assert!(nikdy.po_strope_setrica(po) && !nikdy.po_strope_setrica(tesne));
        // s vypni= > 0 strop nie je (vypnutý najskôr 30 min po začiatku šetriča ako doteraz)
        let z = Zhasinanie::pre_tv(None, None).so_setricom(Some(10));
        assert_eq!(z.setric_do_s, None);
        assert!(!z.po_strope_setrica(1_000_000));
    }

    /// **H173 – šetrič „Čierna obrazovka“:** čierny po „Zapnúť po“ (aj keď `zhasni=` je kratšie – zhasínanie nesmie
    /// predbehnúť zvolený šetrič), vypnutý podľa `vypni=`, najskôr s čiernym – bez 30 min navyše; `vypni=0` nikdy.
    #[test]
    fn h173_cierna_obrazovka_bez_30_min() {
        let z = Zhasinanie::pre_tv(Some(2), None).len_cierny(Some(5));
        assert_eq!((z.cierny_po_s, z.vypnuty_po_s, z.setric_do_s), (Some(300), Some(600), None));
        assert_eq!(
            (z.stav(299), z.stav(300), z.stav(600)),
            (StavObrazu::Zapnuty, StavObrazu::Cierny, StavObrazu::Vypnuty)
        );
        // vypni= kratšie ako „Zapnúť po“ – vypnutý až s čiernym
        let kratke = Zhasinanie::pre_tv(None, Some(3)).len_cierny(Some(10));
        assert_eq!((kratke.stav(599), kratke.stav(600)), (StavObrazu::Zapnuty, StavObrazu::Vypnuty));
        let nikdy = Zhasinanie::pre_tv(None, Some(0)).len_cierny(Some(1));
        assert_eq!((nikdy.stav(60), nikdy.stav(1_000_000)), (StavObrazu::Cierny, StavObrazu::Cierny));
        // D1 kontroly H180: pri `vypni=0` strop 2 h ako pri šetriči s obrazom (obraz ostáva čierny)
        assert_eq!(nikdy.setric_do_s, Some(60 + SETRIC_STROP_S));
        let po = 60 + SETRIC_STROP_S;
        assert!(!nikdy.po_strope_setrica(po - 1) && nikdy.po_strope_setrica(po));
        assert_eq!(nikdy.stav(po), StavObrazu::Cierny);
        // bez šetriča bez zmeny
        let bez = Zhasinanie::pre_tv(None, None);
        assert_eq!((bez.len_cierny(None), bez.len_cierny(Some(0))), (bez, bez));
        // so šetričom (obraz) vypnutý najskôr 30 min po začiatku – pri čiernej nie
        assert_eq!(
            Zhasinanie::pre_tv(None, None).so_setricom(Some(5)).vypnuty_po_s,
            Some(300 + SETRIC_NAJMENEJ_S)
        );
    }

    #[test]
    fn siet_podla_potreby_v_troch_stupnoch() {
        let mut s = SietPodlaPotreby::nova();
        assert_eq!(s.mbs, 100);
        assert_eq!(s.krok(1.0, 90.0), None);
        assert_eq!(s.krok(1.0, 10.0), None);
        assert_eq!(s.krok(1.0, 80.0), None);
        assert_eq!(s.krok(1.0, 80.0), None);
        assert_eq!(s.krok(1.0, 80.0), Some(1000));
        assert_eq!(s.mbs, 1000);
        for _ in 0..300 {
            assert_eq!(s.krok(1.0, 30.0), None);
        }
        for _ in 0..119 {
            assert_eq!(s.krok(1.0, 1.0), None);
        }
        assert_eq!(s.krok(1.0, 1.0), Some(100));
        // 1 Mb/s nie je hlboký pokoj – 100 ostáva
        for _ in 0..600 {
            assert_eq!(s.krok(1.0, 1.0), None);
        }
        // hlboký pokoj 5 minút → 10 Mb/s
        for _ in 0..299 {
            assert_eq!(s.krok(1.0, 0.01), None);
        }
        assert_eq!(s.krok(1.0, 0.01), Some(10));
        // prenos 2 s nad 2 Mb/s → hneď 100
        assert_eq!(s.krok(1.0, 5.0), None);
        assert_eq!(s.krok(1.0, 5.0), Some(100));
    }

    #[test]
    fn h300_strop_100_nikdy_gigabit() {
        let mut a = SietPodlaPotreby::nova().so_stropom(100);
        assert_eq!(a.strop(), 100);
        // trvalý veľký prenos mimo filmu aj pri filme (4K remux) – na gigabit nie
        for _ in 0..600 {
            assert_eq!(a.krok(1.0, 94.0), None);
            assert_eq!(a.krok_pri_filme(1.0, 94.0, true), None);
        }
        assert_eq!(a.mbs, 100);
        // pokoj (10 Mb/s) a späť na 100 ostáva ako doteraz
        assert_eq!((0..301).find_map(|_| a.krok(1.0, 0.0)), Some(10));
        assert_eq!((0..3).find_map(|_| a.krok(1.0, 50.0)), Some(100));
        assert_eq!(a.strop(), 100, "strop prežije prechody");
        // bez stropu pôvodné správanie
        let mut b = SietPodlaPotreby::nova();
        assert_eq!((0..4).find_map(|_| b.krok(1.0, 94.0)), Some(1000));
    }

    #[test]
    fn h281_siet_pri_filme_bez_gigabitu_pri_plneni_zasobnika() {
        // naplnenie zásobníka pri štarte filmu: 15 s plnou rýchlosťou 100 Mb/s linky → ostáva 100 Mb/s
        let mut s = SietPodlaPotreby::nova();
        for _ in 0..15 {
            assert_eq!(s.krok_pri_filme(1.0, 94.0, true), None);
        }
        for _ in 0..600 {
            assert_eq!(s.krok_pri_filme(1.0, 12.0, true), None);
        }
        assert_eq!(s.mbs, 100);
        // ten istý priebeh mimo filmu by prepol na gigabit po 3 s (pôvodné správanie)
        let mut m = SietPodlaPotreby::nova();
        assert_eq!((0..3).filter_map(|_| m.krok_pri_filme(1.0, 94.0, false)).next(), Some(1000));
        // trvalá potreba (4K remux): 20 s nad 85 Mb/s → gigabit
        for _ in 0..19 {
            assert_eq!(s.krok_pri_filme(1.0, 90.0, true), None);
        }
        assert_eq!(s.krok_pri_filme(1.0, 90.0, true), Some(1000));
        // na gigabite pravidlá ako doteraz: 2 min pod 15 Mb/s → 100
        for _ in 0..119 {
            assert_eq!(s.krok_pri_filme(1.0, 8.0, true), None);
        }
        assert_eq!(s.krok_pri_filme(1.0, 8.0, true), Some(100));
        // prerušená potreba sa počíta odznova
        for _ in 0..10 {
            assert_eq!(s.krok_pri_filme(1.0, 90.0, true), None);
        }
        assert_eq!(s.krok_pri_filme(1.0, 40.0, true), None);
        for _ in 0..19 {
            assert_eq!(s.krok_pri_filme(1.0, 90.0, true), None);
        }
        assert_eq!(s.mbs, 100);
        // dlhá pauza bez prenosu → 10 Mb/s ako doteraz, pokračovanie → hneď 100
        for _ in 0..299 {
            assert_eq!(s.krok_pri_filme(1.0, 0.0, true), None);
        }
        assert_eq!(s.krok_pri_filme(1.0, 0.0, true), Some(10));
        assert_eq!(s.krok_pri_filme(1.0, 5.0, true), None);
        assert_eq!(s.krok_pri_filme(1.0, 5.0, true), Some(100));
    }

    /// **H303:** gigabit pre film 4K aj nad stropom H300 (len na čas filmu); strop ostáva pre automat.
    #[test]
    fn h303_vynut_gigabit_nad_stropom() {
        let mut s = SietPodlaPotreby::nova().so_stropom(100);
        s.vynut(1000);
        assert_eq!((s.mbs, s.strop()), (1000, 100));
        s.vynut(100);
        assert_eq!(s.mbs, 100);
        // automat ďalej na gigabit nejde
        for _ in 0..60 {
            assert_eq!(s.krok_pri_filme(1.0, 94.0, true), None);
        }
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h281_rychlost_linky_z_sys() {
        let k = std::env::temp_dir().join(format!("h281-net-{}", std::process::id()));
        let _ = fs::remove_dir_all(&k);
        let rozhranie = |meno: &str, carrier: &str, speed: &str, wifi: bool| {
            let d = k.join(meno);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("carrier"), carrier).unwrap();
            fs::write(d.join("speed"), speed).unwrap();
            if wifi {
                fs::create_dir_all(d.join("wireless")).unwrap();
            }
        };
        rozhranie("lo", "1\n", "-1\n", false);
        rozhranie("wlan0", "1\n", "72\n", true);
        assert_eq!(rychlost_linky(&k), None);
        rozhranie("eth0", "0\n", "-1\n", false);
        assert_eq!(rychlost_linky(&k), None);
        rozhranie("eth0", "1\n", "100\n", false);
        assert_eq!(rychlost_linky(&k), Some(100));
        rozhranie("eth0", "1\n", "1000\n", false);
        assert_eq!(rychlost_linky(&k), Some(1000));
        let _ = fs::remove_dir_all(&k);
    }

    #[test]
    fn cip_siete_bez_kabla_spi_a_hlada() {
        let mut k = Kabel::novy();
        // so spojením sa nič nedeje
        for _ in 0..100 {
            assert_eq!(k.krok(1.0, true), None);
        }
        // kábel vytiahnutý: po minúte spí
        for _ in 0..59 {
            assert_eq!(k.krok(1.0, false), None);
        }
        assert_eq!(k.krok(1.0, false), Some(PrechodKabla::Uspi));
        assert!(k.riadeny());
        // po 30 s krátko hľadá, bez kábla znova spí
        for _ in 0..29 {
            assert_eq!(k.krok(1.0, false), None);
        }
        assert_eq!(k.krok(1.0, false), Some(PrechodKabla::Hladaj));
        for _ in 0..5 {
            assert_eq!(k.krok(1.0, false), None);
        }
        assert_eq!(k.krok(1.0, false), Some(PrechodKabla::Spat));
        // zapína sa najviac 6 s z 36 s – čip spí 5/6 času
        for _ in 0..29 {
            assert_eq!(k.krok(1.0, false), None);
        }
        assert_eq!(k.krok(1.0, false), Some(PrechodKabla::Hladaj));
        assert_eq!(k.krok(1.0, false), None);
        // kábel zasunutý počas hľadania
        assert_eq!(k.krok(1.0, true), Some(PrechodKabla::Najdeny));
        assert!(!k.riadeny());
        // krátky výpadok spojenia (prepnutie rýchlosti) čip neuspí
        for _ in 0..10 {
            assert_eq!(k.krok(1.0, false), None);
        }
        assert_eq!(k.krok(1.0, true), None);
        assert_eq!(k, Kabel::novy());
    }

    #[test]
    fn pokus_po_fazach_a_rusenie() {
        let z = Zhasinanie::pre_tv(None, None);
        assert_eq!(faza(0, ZAKLADNE_FAZY), Some(0));
        assert_eq!(faza(FAZA_S * 3 + 5, ZAKLADNE_FAZY), Some(3));
        assert_eq!(faza(FAZA_S * 8, ZAKLADNE_FAZY), Some(8));
        assert_eq!(faza(FAZA_S * 9, ZAKLADNE_FAZY), None);
        assert_eq!(faza(FAZA_S * 9, pocet_faz(true)), Some(9), "dlhý test pokračuje záťažou");
        assert_eq!(faza(FAZA_S * 12, pocet_faz(true)), None);
        assert_eq!((FAZY[9].zataz, FAZY[10].zataz, FAZY[11].spanok), (Zataz::Jadra, Zataz::Pamat, true));
        assert!(FAZY[7].radice && !FAZY[6].radice && !FAZY[8].radice, "R178 len vo fáze 8");
        assert_eq!(milniky_pokusu(ZAKLADNE_FAZY), vec![0, 15, 30, 45, 60, 75, 90, 105, 120, 135]);
        assert_eq!(milniky_pokusu(pocet_faz(true)).last(), Some(&180));
        assert_eq!(
            rozhodni(Some(FAZA_S * 6 + 1), ZAKLADNE_FAZY, &FAZY, 10_000, Ciel::Chladny, &z).vpu_mhz,
            Some(VPU_PARKOVANY)
        );
        assert_eq!(
            rozhodni(Some(FAZA_S * 6 + 1), ZAKLADNE_FAZY, &FAZY, 5, Ciel::Chladny, &z).vpu_mhz,
            Some(VPU_STREDNY)
        );
        assert_eq!(
            rozhodni(Some(FAZA_S * 3 + 1), ZAKLADNE_FAZY, &FAZY, 10_000, Ciel::Chladny, &z).vpu_mhz,
            Some(VPU_STREDNY)
        );
        assert_eq!(takt_vpu(StavObrazu::Zapnuty), VPU_PLNY, "pri obraze plný – R182");
        assert_eq!(takt_vpu(StavObrazu::Cierny), VPU_PLNY);
        assert_eq!(takt_vpu(StavObrazu::Vypnuty), VPU_PARKOVANY);
        let r = rozhodni(Some(FAZA_S * 4 + 10), ZAKLADNE_FAZY, &FAZY, 10_000, Ciel::Chladny, &z);
        assert_eq!((r.stav, r.faza, r.rusi), (StavObrazu::Cierny, Some(4), false));
        // ovládač stlačený pred 20 s – obraz sa zapne, fáza je rušená
        let r = rozhodni(Some(FAZA_S * 4 + 10), ZAKLADNE_FAZY, &FAZY, 20, Ciel::Chladny, &z);
        assert_eq!((r.stav, r.rusi), (StavObrazu::Zapnuty, true));
        let r = rozhodni(Some(10), ZAKLADNE_FAZY, &FAZY, 0, Ciel::Chladny, &z);
        assert_eq!((r.obraz, r.periferie, r.rusi), (Ciel::Povodny, false, false));
        // po pokuse bežná politika
        let r = rozhodni(Some(FAZA_S * 9), ZAKLADNE_FAZY, &FAZY, 700, Ciel::Chladny, &z);
        assert_eq!((r.obraz, r.stav, r.faza), (Ciel::Chladny, StavObrazu::Vypnuty, None));
        let r = rozhodni(None, ZAKLADNE_FAZY, &FAZY, 0, Ciel::Chladny, &z);
        assert!(r.periferie);
    }

    #[test]
    fn fazy_rpi_kazde_opatrenie_zvlast() {
        let z = Zhasinanie::pre_tv(None, None);
        let f = fazy(true);
        // fáza 2 = úsporné periférie bez spánku siete, fáza 3 = len navyše spánok siete
        assert!(f[1].periferie && !f[1].siet_spi && f[2].periferie && f[2].siet_spi);
        assert_eq!((f[1].obraz, f[1].stav), (f[2].obraz, f[2].stav));
        assert!(f.iter().take(ZAKLADNE_FAZY).all(|x| x.vpu_mhz == VPU_PLNY), "RPi takt VPU nemení");
        assert!(f[7].radice && f.iter().take(ZAKLADNE_FAZY).filter(|x| x.radice).count() == 1);
        assert!(!f[6].periferie && f[6].stav == StavObrazu::Vypnuty);
        assert_eq!(f[ZAKLAD].nazov, FAZY[ZAKLAD].nazov);
        let r = rozhodni(Some(FAZA_S + 5), ZAKLADNE_FAZY, f, 10_000, Ciel::Chladny, &z);
        assert!(r.periferie && !r.siet_spi);
        let r = rozhodni(Some(FAZA_S * 2 + 5), ZAKLADNE_FAZY, f, 10_000, Ciel::Chladny, &z);
        assert!(r.periferie && r.siet_spi);
        assert!(rozhodni(None, ZAKLADNE_FAZY, f, 0, Ciel::Chladny, &z).siet_spi);
        // TV krabička: sieť spí vždy s úspornými perifériami (ako doteraz)
        assert!(FAZY.iter().all(|x| x.siet_spi == x.periferie || x.zataz != Zataz::Ziadna || x.spanok));
        // rozbor zoradí úspory od najväčšej
        let ciele = [52.0, 50.0, 46.0, 45.0, 44.5, 43.5, 46.5, 43.3, 52.0];
        let mut krivka = Vec::new();
        for (i, &c) in ciele.iter().enumerate() {
            // ustálené fázy (bez bodov na hraniciach – tie patria obom)
            for k in 1..(FAZA_S / 30) {
                krivka.push((i as u64 * FAZA_S + k * 30, c));
            }
        }
        let v = vysledok_pokusu(&krivka, &[false; 12], ZAKLADNE_FAZY, true, "\n");
        let riadky: Vec<&str> = v.lines().skip_while(|l| !l.contains("čo hreje")).skip(1).collect();
        assert!(riadky[0].contains("čip siete") && riadky[0].contains("-4,0 °C"), "{v}");
        assert!(riadky.iter().any(|l| l.contains("všetko spolu") && l.contains("-8,7 °C")), "{v}");
        assert!(riadky.iter().any(|l| l.contains("pri vypnutom obraze") && l.contains("-3,2 °C")), "{v}");
        assert!(v.contains("líši o 0,2 °C"), "{v}");
    }

    #[test]
    fn neisty_odhad_sa_drzi_pri_namerane() {
        // RPi 3 B+ 25. 11., fáza 4: pomalý pokles 34,9 → 33,2 °C so šumom snímača (kroky ~0,5 °C)
        let body: Vec<(f64, f64)> = (0..30)
            .map(|i| {
                let t = i as f64 * 30.0;
                let v = 34.9 - 1.7 * t / 870.0;
                (t, (v / 0.54).round() * 0.54)
            })
            .collect();
        let o = odhad_ustalenej(&body).unwrap();
        let koniec = body[body.len() - 1].1;
        assert!(o.ustalena > 31.0 && o.ustalena <= koniec + 0.1, "{o:?}");
        // neistý odhad najviac pol rozsahu fázy od konca (nie 20,9 °C ako v meraní)
        let rozsah = body.iter().map(|b| b.1).fold(f64::MIN, f64::max)
            - body.iter().map(|b| b.1).fold(f64::MAX, f64::min);
        if !o.spolahlivy {
            assert!((o.ustalena - koniec).abs() <= 0.5 * rozsah + 1e-9, "{o:?}");
        }
    }

    #[test]
    fn odhad_ustalenej_teploty_z_casti_krivky() {
        // ohrev 36 → 61 °C s τ = 8 min, meraný 20 min po 30 s (ako X96 vo Full HD) s kvantovaním 0,1 °C
        let body: Vec<(f64, f64)> = (0..=40)
            .map(|k| {
                let t = k as f64 * 30.0;
                (t, ((61.0 - 25.0 * (-t / 480.0).exp()) * 10.0).round() / 10.0)
            })
            .collect();
        let o = odhad_ustalenej(&body).expect("odhad");
        assert!((o.ustalena - 61.0).abs() < 0.3, "{o:?}");
        assert!((o.tau_s - 480.0).abs() < 60.0, "{o:?}");
        assert!(o.spolahlivy);
        // chladnutie 61 → 52 °C
        let body: Vec<(f64, f64)> =
            (0..=40).map(|k| (k as f64 * 30.0, 52.0 + 9.0 * (-(k as f64 * 30.0) / 400.0).exp())).collect();
        let o = odhad_ustalenej(&body).expect("odhad");
        assert!((o.ustalena - 52.0).abs() < 0.2, "{o:?}");
        // ustálená teplota
        let body: Vec<(f64, f64)> = (0..10).map(|k| (k as f64 * 30.0, 50.0 + 0.1 * (k % 2) as f64)).collect();
        assert!((odhad_ustalenej(&body).expect("odhad").ustalena - 50.05).abs() < 0.01);
        assert_eq!(odhad_ustalenej(&body[..3]), None);
    }

    #[test]
    fn vysledok_pokusu_zaklad_je_kontrolna_faza() {
        // ustálené teploty fáz; každá fáza sa blíži k cieľu s τ = 6 min (fáza 15 min)
        let ciele = [60.0, 58.0, 54.0, 52.0, 50.0, 48.0, 46.0, 45.5, 62.0];
        let mut krivka = Vec::new();
        let mut t0 = 35.0;
        let n = FAZA_S / 30;
        for (i, &ciel) in ciele.iter().enumerate() {
            for k in 0..=n {
                if k == n && i + 1 < ciele.len() {
                    continue;
                }
                krivka.push((
                    i as u64 * FAZA_S + k * 30,
                    ciel + (t0 - ciel) * (-(k as f64 * 30.0) / 360.0).exp(),
                ));
            }
            t0 = ciel + (t0 - ciel) * (-(FAZA_S as f64) / 360.0).exp();
        }
        let r = vysledok_pokusu(
            &krivka,
            &[false, false, false, false, true, false, false, false, false],
            ZAKLADNE_FAZY,
            false,
            "\n",
        );
        let riadok = |z: &str| r.lines().find(|l| l.contains(z)).unwrap_or_default().to_string();
        // fáza 3: 54 − 62 = −8 °C oproti základu, krok 54 − 58 = −4 °C
        let f3 = riadok("3 chladný obraz");
        assert!(f3.contains("-4,0 °C") && f3.contains("-8,0 °C"), "{r}");
        assert!(riadok("5 čierny").contains("rušené"), "{r}");
        assert!(riadok("8 + odpojené").contains("-0,5 °C"), "{r}");
        assert!(riadok("9 pôvodne").contains("základ"), "{r}");
        assert!(r.contains("fáza 1 vyšla o"), "{r}");
    }

    #[test]
    fn siet_spi_ked_ju_nic_nepotrebuje() {
        let mut k = Kabel::novy();
        // kábel zapojený, sieť nepotrebná: po minúte spí
        assert_eq!(k.krok_s_potrebou(30.0, true, false), None);
        assert_eq!(k.krok_s_potrebou(30.0, true, false), Some(PrechodKabla::Uspi));
        // overenie kábla raz za 5 min, potom znova spí
        assert_eq!(k.krok_s_potrebou(299.0, false, false), None);
        assert_eq!(k.krok_s_potrebou(1.0, false, false), Some(PrechodKabla::Hladaj));
        assert_eq!(k.krok_s_potrebou(3.0, true, false), Some(PrechodKabla::Overeny));
        assert!(k.riadeny());
        // bez kábla: hľadanie skončí po 6 s
        assert_eq!(k.krok_s_potrebou(300.0, false, false), Some(PrechodKabla::Hladaj));
        assert_eq!(k.krok_s_potrebou(6.0, false, false), Some(PrechodKabla::Spat));
        // keď sieť zas niečo potrebuje, nájdený kábel ostane zapnutý
        assert_eq!(k.krok_s_potrebou(30.0, false, true), Some(PrechodKabla::Hladaj));
        assert_eq!(k.krok_s_potrebou(2.0, true, true), Some(PrechodKabla::Najdeny));
        assert!(!k.riadeny());
    }

    // mená v /sys obsahujú dvojbodky (1-2:1.0) – vo Windows nemožné, skúška len na unixových systémoch
    #[cfg(unix)]
    #[test]
    fn usb_strom_spi() {
        let k = std::env::temp_dir().join(format!("sklenik-usbstrom-{}", std::process::id()));
        let _ = fs::remove_dir_all(&k);
        let z = k.join("sys/bus/usb/devices");
        let zar = |meno: &str, trieda: &str| {
            fs::create_dir_all(z.join(meno).join("power")).unwrap();
            fs::write(z.join(meno).join("power/control"), "on").unwrap();
            fs::write(z.join(meno).join("bDeviceClass"), trieda).unwrap();
            fs::write(z.join(meno).join("power/runtime_suspended_time"), "3000").unwrap();
            fs::write(z.join(meno).join("power/runtime_active_time"), "1000").unwrap();
        };
        let rozhranie = |meno: &str, trieda: &str| {
            fs::create_dir_all(z.join(meno)).unwrap();
            fs::write(z.join(meno).join("bInterfaceClass"), trieda).unwrap();
        };
        zar("usb1", "09");
        zar("1-1", "09");
        zar("1-1.2", "00");
        rozhranie("1-1.2:1.0", "03");
        zar("1-1.3", "00");
        rozhranie("1-1.3:1.0", "08");
        assert_eq!(nastav_spanok_usb_stromu(&k, true), 3);
        assert_eq!(fs::read_to_string(z.join("1-1.2/power/autosuspend_delay_ms")).unwrap(), "4000");
        assert_eq!(fs::read_to_string(z.join("1-1/power/autosuspend_delay_ms")).unwrap(), "2000");
        assert_eq!(fs::read_to_string(z.join("1-1.2/power/control")).unwrap(), "auto");
        // úložisko riadi R159
        assert_eq!(fs::read_to_string(z.join("1-1.3/power/control")).unwrap(), "on");
        // bez koreňového rozbočovača a úložiska: 1-1 a 1-1.2
        assert_eq!(cas_spanku_usb_stromu(&k), Some((6000, 2000)));
        // R192: zbernica = len 1-1 (priamo na koreňovom porte); R201: koreňový rozbočovač zvlášť
        assert_eq!(cas_spanku_zbernice_usb(&k), Some((3000, 1000)));
        assert_eq!(cas_spanku_korenov_usb(&k), Some((3000, 1000)));
        // R201: X96 – na koreni len úložisko (1-2): zbernicu meria aj tak
        zar("1-2", "00");
        rozhranie("1-2:1.0", "08");
        fs::write(z.join("1-2/power/runtime_suspended_time"), "500").unwrap();
        fs::write(z.join("1-2/power/runtime_active_time"), "500").unwrap();
        assert_eq!(cas_spanku_zbernice_usb(&k), Some((3500, 1500)));
        assert_eq!(cas_spanku_usb_stromu(&k), Some((6000, 2000)), "úložisko v strome nie");
        fs::write(z.join("1-2/power/runtime_status"), "active").unwrap();
        fs::write(z.join("1-2/product"), "Ultra USB 3.0\n").unwrap();
        assert_eq!(usb_bdiace(&k), vec!["1-2 Ultra USB 3.0".to_string()], "aj úložisko drží zbernicu");
        fs::remove_dir_all(z.join("1-2")).unwrap();
        fs::remove_dir_all(z.join("1-2:1.0")).unwrap();
        fs::write(z.join("1-1/power/runtime_status"), "suspended").unwrap();
        fs::write(z.join("1-1.2/power/runtime_status"), "active").unwrap();
        fs::write(z.join("1-1.2/product"), "USB Keyboard\n").unwrap();
        assert_eq!(usb_bdiace(&k), vec!["1-1.2 USB Keyboard".to_string()]);
        nastav_spanok_usb_stromu(&k, false);
        assert_eq!(fs::read_to_string(z.join("1-1.2/power/control")).unwrap(), "on");
        assert_eq!(fs::read_to_string(z.join("1-1/power/control")).unwrap(), "auto");
        let _ = fs::remove_dir_all(&k);
    }

    // mená v /sys obsahujú dvojbodky (1-2:1.0) – vo Windows nemožné, skúška len na unixových systémoch
    #[cfg(unix)]
    #[test]
    fn usb_ulozisko_spi_a_meria_sa_spanok() {
        let k = std::env::temp_dir().join(format!("sklenik-usb-{}", std::process::id()));
        let _ = fs::remove_dir_all(&k);
        let d = k.join("sys/bus/usb/devices");
        let disk = d.join("1-2/1-2:1.0/host0/target0:0:0/0:0:0:0");
        fs::create_dir_all(disk.join("power")).unwrap();
        fs::create_dir_all(d.join("1-2/power")).unwrap();
        // rozhranie úložiska (v skutočnom /sys odkaz na adresár rozhrania)
        fs::create_dir_all(d.join("1-2:1.0")).ok();
        fs::write(d.join("1-2:1.0/bInterfaceClass"), "08\n").unwrap();
        fs::create_dir_all(d.join("1-3:1.0")).unwrap();
        fs::write(d.join("1-3:1.0/bInterfaceClass"), "03\n").unwrap();
        fs::write(d.join("1-2/power/runtime_suspended_time"), "900\n").unwrap();
        fs::write(d.join("1-2/power/runtime_active_time"), "100\n").unwrap();
        assert_eq!(usb_ulozisko(&k), vec![d.join("1-2")]);
        assert_eq!(nastav_spanok_usb(&k, true, 2000), vec!["1-2".to_string()]);
        assert_eq!(fs::read_to_string(d.join("1-2/power/control")).unwrap(), "auto");
        assert_eq!(fs::read_to_string(disk.join("power/control")).unwrap(), "auto");
        assert_eq!(fs::read_to_string(disk.join("power/autosuspend_delay_ms")).unwrap(), "2000");
        nastav_spanok_usb(&k, false, 2000);
        assert_eq!(fs::read_to_string(d.join("1-2/power/control")).unwrap(), "on");
        assert_eq!(cas_spanku_usb(&k, None), Some((900, 100)));
        let _ = fs::remove_dir_all(&k);
    }

    /// O2 (H187): spúšťací USB kľúč (disk `sda` na 1-2) pri úspore bdie, iné USB úložisko (1-3, disk `sdb`) spí ďalej;
    /// bez spúšťacieho disku (štart z karty, `usb_kluc_spi=ano`) spia všetky ako doteraz; podiel spánku bez kľúča.
    #[cfg(unix)]
    #[test]
    fn o2_spustaci_kluc_bdie() {
        let k = std::env::temp_dir().join(format!("sklenik-usbkluc-o2-{}", std::process::id()));
        let _ = fs::remove_dir_all(&k);
        let d = k.join("sys/bus/usb/devices");
        let kluc = |zar: &str, disk: &str, h: u32| {
            let scsi = d.join(format!("{zar}/{zar}:1.0/host{h}/target{h}:0:0/{h}:0:0:0"));
            fs::create_dir_all(scsi.join("power")).unwrap();
            fs::create_dir_all(scsi.join("block").join(disk)).unwrap();
            fs::create_dir_all(d.join(zar).join("power")).unwrap();
            // rozhranie úložiska (v skutočnom /sys odkaz na adresár rozhrania)
            fs::create_dir_all(d.join(format!("{zar}:1.0"))).unwrap();
            fs::write(d.join(format!("{zar}:1.0/bInterfaceClass")), "08\n").unwrap();
            fs::write(d.join(zar).join("power/runtime_suspended_time"), "900\n").unwrap();
            fs::write(d.join(zar).join("power/runtime_active_time"), "100\n").unwrap();
            scsi
        };
        let disk_a = kluc("1-2", "sda", 0);
        let disk_b = kluc("1-3", "sdb", 1);
        let control = |p: &Path| fs::read_to_string(p.join("power/control")).unwrap();
        assert_eq!(usb_zariadenie_disku(&k, "sda").as_deref(), Some("1-2"));
        assert_eq!(usb_zariadenie_disku(&k, "sdb").as_deref(), Some("1-3"));
        assert_eq!(usb_zariadenie_disku(&k, "mmcblk0"), None);
        let (mena, bdie) = nastav_spanok_usb_okrem(&k, true, 2000, Some("sda"), None);
        assert_eq!((mena, bdie.as_deref()), (vec!["1-2".to_string(), "1-3".to_string()], Some("1-2")));
        assert_eq!(
            (control(&d.join("1-2")), control(&disk_a)),
            ("on".into(), "on".into()),
            "spúšťací kľúč bdie"
        );
        assert_eq!(
            (control(&d.join("1-3")), control(&disk_b)),
            ("auto".into(), "auto".into()),
            "iný kľúč spí"
        );
        assert_eq!(cas_spanku_usb(&k, Some("1-2")), Some((900, 100)), "len kľúč, ktorý spí");
        assert_eq!(cas_spanku_usb(&k, None), Some((1800, 200)));
        // štart z karty SD (alebo usb_kluc_spi=ano): spia všetky ako pred H187
        let (_, bdie) = nastav_spanok_usb_okrem(&k, true, 2000, None, None);
        assert_eq!((bdie, control(&d.join("1-2")), control(&disk_a)), (None, "auto".into(), "auto".into()));
        let (_, bdie) = nastav_spanok_usb_okrem(&k, true, 2000, Some("mmcblk0"), None);
        assert_eq!((bdie, control(&d.join("1-2"))), (None, "auto".into()));
        // D3 (H189): kľúč 1-2 sa po resete znova ohlásil s diskom sdb (stará sda drží pripojenie) – bdie podľa
        // zariadenia USB, nie podľa mena disku
        fs::rename(disk_a.join("block/sda"), disk_a.join("block/sdb")).unwrap();
        let (_, bdie) = nastav_spanok_usb_okrem(&k, true, 2000, Some("sda"), None);
        assert_eq!((bdie, control(&d.join("1-2"))), (None, "auto".into()), "len podľa disku by kľúč zaspal");
        let (_, bdie) = nastav_spanok_usb_okrem(&k, true, 2000, Some("sda"), Some("1-2"));
        assert_eq!(
            (bdie.as_deref(), control(&d.join("1-2")), control(&disk_a), control(&d.join("1-3"))),
            (Some("1-2"), "on".into(), "on".into(), "auto".into())
        );
        assert_eq!(usb_zariadenie_disku(&k, "sda"), None, "stará sda už nie je na kľúči");
        fs::rename(disk_a.join("block/sdb"), disk_a.join("block/sda")).unwrap();
        // pôvodné periférie: bdie všetko, spúšťací kľúč sa nehlási zvlášť
        let (mena, bdie) = nastav_spanok_usb_okrem(&k, false, 2000, Some("sda"), Some("1-2"));
        assert_eq!((mena.len(), bdie), (2, None));
        assert_eq!((control(&d.join("1-3")), control(&disk_b)), ("on".into(), "on".into()));
        let _ = fs::remove_dir_all(&k);
    }
}

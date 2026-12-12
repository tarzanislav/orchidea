//! **H137 (A, 9. 12. 2026) – Domov v pokoji: meranie príkonu na krabičke** (riadok `DOMOV_POKOJ`).
//!
//! Model H133 (02 X96 8. 12.): Domov sám, bez filmu, sa ustáli okolo 57,5 °C a každý jeho stupeň sa prenesie do filmu
//! (film pridá ~15 °C). Čo v Domove v pokoji (nikto nestláča ovládač) hreje, sa doteraz nedalo zmerať – denník servera
//! nemal z Domova ani teplotu, ani takt, ani počet jadier. Správca systému (KLÍČ) preto v pokoji Domova raz za 60 s
//! zapíše do denníka jeden krátky riadok (prvú hodinu pokoja, potom raz za 10 min); **H141 (nález H140 D4):** zberaču
//! ide len prvý riadok pokoja a potom raz za 10 min – správa zberaču zobudí čip siete (R191):
//!
//! `DOMOV_POKOJ obraz=domov teplota=57.4 (57.2-57.6) takt=1000/1000 jadra=1/4 park=ano cpu_pct=0.6 klic_ms=90
//! domov_ms=10 prebudeni_s=3.2 slucka_s=0.27 siet=zap gpu=suspended vpu=666 rovina=1920x1080:XR24@50=415MBs
//! okno_s=60`
//!
//! - `obraz` – čo je na obrazovke: `domov`, `setric` (Nočná orchidea, album), `cierny`, `vypnuty`;
//! - `teplota` – teraz (najnižšia–najvyššia v okne) z krokov strážcu (nič sa nemeria navyše);
//! - `takt` – priemerný takt jadier v okne (MHz, zo štatistiky `cpufreq` `time_in_state`, inak okamžitý) / strop
//!   (`scaling_max_freq`); `jadra` – zapnuté / všetky; `park` – strážca jadrá zaparkoval (R161);
//! - `cpu_pct` – vyťaženie všetkých zapnutých jadier v okne (`/proc/stat`); `klic_ms`, `domov_ms` – čas procesora
//!   správcu systému a procesu Domova (všetky ich vlákna: kreslenie, plagáty, S3, IPTV, sledovanie, počasie) v okne;
//! - `prebudeni_s` – prerušenia za sekundu (`/proc/stat intr`; v nečinnosti každé prerušenie prebudí jadro);
//!   `slucka_s` – prebudenia hlavnej slučky KLÍČA za sekundu;
//! - `siet` – čip siete `spi` (R191) alebo `zap`; `gpu` – grafický čip Mali (Panfrost) `suspended`/`active`;
//! - `vpu` – takt obvodu obrazu (MHz, R166); `rovina` – roviny obrazu z ladiaceho súboru DRM (`debugfs`, len čítanie):
//!   rozmer, formát, obnova a tok čítania z pamäte DDR (MB/s).
//!
//! Riadok sa skladá v kroku strážcu, ktorý beží aj tak – **žiadne nové prebúdzanie**. Adresy ani mená nejdú do riadku.

use std::time::{Duration, Instant};

/// Pokoj Domova začína toľko po poslednom stlačení (aj okno merania má túto dĺžku).
pub const POKOJ_PO: Duration = Duration::from_secs(60);
/// Prvá hodina pokoja – riadok raz za minútu.
pub const RIADOK_KAZDYCH: Duration = Duration::from_secs(60);
/// Po prvej hodine pokoja riadok raz za 10 min (televízor väčšinou spí – zberač netreba budiť každú minútu).
pub const RIADOK_NESKOR: Duration = Duration::from_secs(600);
/// Koľko riadkov po minúte, potom po 10 min.
pub const RIADKOV_PO_MINUTE: u32 = 60;
/// **H141 (nález H140 D4):** v prvej hodine pokoja ide zberaču len každý takýto riadok (raz za 10 min), ostatné len
/// do denníka na karte ([`DomovPokoj::zberacu`]).
pub const ZBERACU_KAZDY: u32 = 10;
/// H137: po koľkých sekundách bez stlačenia sa strážca v Domove na dne budí len raz za 4 s (`linux.rs`).
pub const DNO_PO: Duration = Duration::from_secs(10);
/// H137: čip siete nespí počas filmu a takto dlho po poslednom stlačení v Domove (S3, IPTV, plagáty, hlásenie
/// priebehu po filme idú z procesu Domova – správca chladu o nich nevie); v hlbokom pokoji spí (R191).
pub const SIET_PO_CINNOSTI: Duration = Duration::from_secs(180);

/// **H137:** potrebuje Domov sieť? Počas filmu (`film`) áno; pri bežiacom Domove [`SIET_PO_CINNOSTI`] po poslednej
/// činnosti človeka (`od_cinnosti`) – S3, IPTV, plagáty a hlásenie priebehu idú z procesu Domova a správca chladu
/// (R191) by inak čip siete uspal uprostred práce. V hlbokom pokoji Domova nie (čip siete spí).
pub fn siet_treba_domovu(film: bool, domov_bezi: bool, od_cinnosti: Duration) -> bool {
    film || (domov_bezi && od_cinnosti < SIET_PO_CINNOSTI)
}

/// **H252/H254 N1 – sieť pre prácu Domova na pozadí** (denník 02 X96 Max Plus 12. 12. 18:36–18:40 a 01:22–01:54 „sieť
/// nedostupná“: čip siete zaspal [`SIET_PO_CINNOSTI`] po klávese uprostred výťahu a párovania S3 – R191): proces
/// Domova (vlákno S3) zapíše súbor v pamäti RAM, kým jeho práca na pozadí beží; KLÍČ drží sieť hore, kým je súbor
/// čerstvejší ako [`SIET_DOMOVA_PLATI`] ([`siet_ziadana_domovom`]). Chlad: sieť bdie len kým práca naozaj beží.
pub const SUBOR_SIETE_DOMOVA: &str = "/run/sklenik/siet-domova";
/// Súbor platí (sieť bdie) toľko od posledného zápisu.
pub const SIET_DOMOVA_PLATI: Duration = Duration::from_secs(120);
/// Žiadosť čerstvejšia ako toto = sieť je už hore (KLÍČ ju zobudil); staršia = sieť mohla spať – práca počká.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const SIET_DOMOVA_CERSTVA: Duration = Duration::from_secs(60);
/// Po novej žiadosti práca počká toľko (čip siete sa zobudí a má cestu za 3–7 s – H117).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub const SIET_DOMOVA_POCKAT: Duration = Duration::from_secs(10);

/// Vek súboru žiadosti (`None` = nie je).
fn vek_suboru(cesta: &std::path::Path) -> Option<Duration> {
    let m = std::fs::metadata(cesta).ok()?.modified().ok()?;
    Some(std::time::SystemTime::now().duration_since(m).unwrap_or_default())
}

/// **Domov:** žiada sieť pre prácu na pozadí (obnoví súbor `cesta`). `true` = sieť už bola žiadaná pred menej ako
/// [`SIET_DOMOVA_CERSTVA`] (KLÍČ ju drží hore) – práca môže ísť; `false` = práca počká [`SIET_DOMOVA_POCKAT`].
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn ziadaj_siet_v(cesta: &std::path::Path) -> bool {
    let cerstva = vek_suboru(cesta).is_some_and(|v| v < SIET_DOMOVA_CERSTVA);
    if let Some(d) = cesta.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    // obsah = čas (zmena obsahu obnoví čas súboru aj na tmpfs)
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let zapisane = std::fs::write(cesta, t.to_string()).is_ok();
    cerstva || !zapisane
}

/// Prevádzka ([`SUBOR_SIETE_DOMOVA`]).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn ziadaj_siet() -> bool {
    ziadaj_siet_v(std::path::Path::new(SUBOR_SIETE_DOMOVA))
}

/// **KLÍČ:** žiada Domov sieť (súbor mladší ako [`SIET_DOMOVA_PLATI`])? Jeden `stat`.
pub fn siet_ziadana_domovom_v(cesta: &std::path::Path) -> bool {
    vek_suboru(cesta).is_some_and(|v| v < SIET_DOMOVA_PLATI)
}

/// Prevádzka ([`SUBOR_SIETE_DOMOVA`]).
pub fn siet_ziadana_domovom() -> bool {
    siet_ziadana_domovom_v(std::path::Path::new(SUBOR_SIETE_DOMOVA))
}

/// **H137:** strážca v Domove na dne – Domov beží bez filmu (`domov_bezi`), najnižšia úroveň (`index` 0 – 1 jadro,
/// najnižší takt), mimo núdze pod stropom, procesor nečinný (`vytazenie` pod [`crate::strazca::NECINNOST`]) a
/// [`DNO_PO`] bez stlačenia: regulátor už nemá kam znížiť – krok po 4 s namiesto 1 s (menej prebudení). Pri neznámom
/// vyťažení nie.
pub fn strazca_na_dne(
    domov_bezi: bool,
    index: usize,
    nudza: bool,
    vytazenie: Option<f64>,
    od_cinnosti: Duration,
) -> bool {
    domov_bezi
        && index == 0
        && !nudza
        && vytazenie.is_some_and(|v| v < crate::strazca::NECINNOST)
        && od_cinnosti >= DNO_PO
}

/// Stav počítadiel jadra na začiatku okna (všetko sa číta raz za okno).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pocitadla {
    /// `/proc/stat` riadok `cpu`: (spolu, nečinné) v tikoch.
    pub cpu: Option<(u64, u64)>,
    /// `/proc/stat` riadok `intr`: súčet prerušení od štartu.
    pub prerusenia: Option<u64>,
    /// Tiky procesu KLÍČA (`/proc/self/stat` utime + stime).
    pub klic_tiky: Option<u64>,
    /// Tiky procesu Domova a jeho PID (nový proces Domova = nové počítadlo).
    pub domov: Option<(i32, u64)>,
    /// `time_in_state` politiky 0: (kHz, čas v 10 ms).
    pub takty: Vec<(u32, u64)>,
}

/// Jedno okno pokoja Domova.
#[derive(Debug, Clone)]
pub struct Okno {
    od: Instant,
    pocitadla: Pocitadla,
    teplota: Option<(f64, f64)>,
    slucka: u64,
}

/// Riadenie riadku `DOMOV_POKOJ` – kedy začať okno, kedy poslať riadok.
#[derive(Debug, Clone, Default)]
pub struct DomovPokoj {
    okno: Option<Okno>,
    /// Koľko riadkov v tomto pokoji už išlo.
    riadkov: u32,
}

impl DomovPokoj {
    pub fn nove() -> DomovPokoj {
        DomovPokoj::default()
    }

    /// Krok strážcu: `pokoj` = Domov beží, nehrá film a od posledného stlačenia uplynulo aspoň [`POKOJ_PO`].
    /// Mimo pokoja sa okno zahodí (stlačenie, film). Vráti `true`, keď treba začať nové okno (zavolať
    /// [`DomovPokoj::zacni`] s čerstvými počítadlami) – prvé okno pokoja alebo ďalšie po poslanom riadku.
    pub fn treba_zacat(&mut self, pokoj: bool) -> bool {
        if !pokoj {
            self.okno = None;
            self.riadkov = 0;
            return false;
        }
        self.okno.is_none()
    }

    pub fn zacni(&mut self, teraz: Instant, p: Pocitadla) {
        self.okno = Some(Okno { od: teraz, pocitadla: p, teplota: None, slucka: 0 });
    }

    /// Teplota z kroku strážcu (do rozpätia okna).
    pub fn teplota(&mut self, t: Option<f64>) {
        if let (Some(o), Some(t)) = (self.okno.as_mut(), t) {
            o.teplota = Some(o.teplota.map_or((t, t), |(a, b)| (a.min(t), b.max(t))));
        }
    }

    /// Jedno prebudenie hlavnej slučky KLÍČA.
    pub fn prebudenie(&mut self) {
        if let Some(o) = self.okno.as_mut() {
            o.slucka += 1;
        }
    }

    /// Je čas na riadok? (prvá hodina pokoja po minúte, potom po 10 min)
    pub fn cas_riadku(&self, teraz: Instant) -> bool {
        let dlzka = if self.riadkov < RIADKOV_PO_MINUTE { RIADOK_KAZDYCH } else { RIADOK_NESKOR };
        self.okno.as_ref().is_some_and(|o| teraz.saturating_duration_since(o.od) >= dlzka)
    }

    /// Uzavrie okno: počítadlá na konci okna a okamžité hodnoty → riadok; ďalšie okno začne hneď (z tých istých
    /// počítadiel – nič sa nečíta dvakrát).
    pub fn uzavri(&mut self, teraz: Instant, p: Pocitadla, s: &Okamih) -> Option<String> {
        let o = self.okno.take()?;
        let dt = teraz.saturating_duration_since(o.od).as_secs_f64().max(0.001);
        let r = riadok(&o, &p, s, dt);
        self.riadkov = self.riadkov.saturating_add(1);
        self.okno = Some(Okno { od: teraz, pocitadla: p, teplota: None, slucka: 0 });
        Some(r)
    }

    /// **H141 (nález H140 D4):** má posledný riadok ([`DomovPokoj::uzavri`]) ísť aj zberaču? Správa zberaču zobudí
    /// čip siete (`zber::hlasenie` → `TREBA_SIET`, R191) – v hlbokom pokoji Domova by ho riadok budil každú minútu
    /// a meral by sám seba (`siet=`, `prebudeni_s`). Prvý riadok pokoja áno (sieť ešte beží – [`SIET_PO_CINNOSTI`]),
    /// potom každý [`ZBERACU_KAZDY`]-tý (raz za 10 min) a po prvej hodine každý (aj tak raz za 10 min).
    pub fn zberacu(&self) -> bool {
        self.riadkov == 1 || self.riadkov.is_multiple_of(ZBERACU_KAZDY) || self.riadkov > RIADKOV_PO_MINUTE
    }
}

/// Okamžité hodnoty pri riadku (čo vie KLÍČ teraz).
#[derive(Debug, Clone, Default)]
pub struct Okamih {
    pub obraz: &'static str,
    pub teplota: Option<f64>,
    /// Okamžitý takt (MHz) – keď štatistika taktov nie je.
    pub takt_mhz: Option<u32>,
    pub strop_mhz: Option<u32>,
    pub jadra: Option<usize>,
    pub jadier: u32,
    pub park: bool,
    pub vpu_mhz: Option<u32>,
    pub rovina: String,
    /// Čip siete spí (alebo len hľadá kábel); `None` = sieť podľa potreby nebeží.
    pub siet_spi: Option<bool>,
    /// Stav grafického čipu (Panfrost, `runtime_status`: `suspended`, `active`); `None` = ovládač nie je.
    pub gpu: Option<String>,
}

fn riadok(o: &Okno, p: &Pocitadla, s: &Okamih, dt: f64) -> String {
    let rozdiel = |a: Option<u64>, b: Option<u64>| a.zip(b).map(|(a, b)| b.saturating_sub(a));
    let mut t = format!("DOMOV_POKOJ obraz={}", s.obraz);
    t += &match (s.teplota, o.teplota) {
        (Some(x), Some((a, b))) => format!(" teplota={x:.1} ({a:.1}-{b:.1})"),
        (Some(x), None) => format!(" teplota={x:.1}"),
        _ => " teplota=-".into(),
    };
    let takt = priemer_taktu(&o.pocitadla.takty, &p.takty).or(s.takt_mhz);
    t += &format!(" takt={}/{}", cislo(takt), cislo(s.strop_mhz));
    t += &format!(" jadra={}/{}", s.jadra.map_or("-".into(), |j| j.to_string()), s.jadier);
    t += if s.park { " park=ano" } else { " park=nie" };
    let cpu = o.pocitadla.cpu.zip(p.cpu).and_then(|((s0, n0), (s1, n1))| {
        let spolu = s1.saturating_sub(s0);
        (spolu > 0).then(|| 100.0 * (1.0 - n1.saturating_sub(n0) as f64 / spolu as f64))
    });
    t += &format!(" cpu_pct={}", cpu.map_or("-".into(), |c| format!("{c:.1}")));
    // USER_HZ na Linuxe ARM aj ARM64 = 100 tikov za sekundu (10 ms)
    t += &format!(" klic_ms={}", cislo(rozdiel(o.pocitadla.klic_tiky, p.klic_tiky).map(|x| x * 10)));
    let domov = match (o.pocitadla.domov, p.domov) {
        (Some((pid0, a)), Some((pid1, b))) if pid0 == pid1 => Some(b.saturating_sub(a) * 10),
        _ => None,
    };
    t += &format!(" domov_ms={}", cislo(domov));
    let prerusenia = rozdiel(o.pocitadla.prerusenia, p.prerusenia).map(|n| n as f64 / dt);
    t += &format!(" prebudeni_s={}", prerusenia.map_or("-".into(), |x| format!("{x:.1}")));
    t += &format!(" slucka_s={:.2}", o.slucka as f64 / dt);
    t += match s.siet_spi {
        Some(true) => " siet=spi",
        Some(false) => " siet=zap",
        None => " siet=-",
    };
    t += &format!(" gpu={}", s.gpu.as_deref().unwrap_or("-"));
    t += &format!(" vpu={}", cislo(s.vpu_mhz));
    t += &format!(" rovina={}", if s.rovina.is_empty() { "-" } else { &s.rovina });
    t += &format!(" okno_s={dt:.0}");
    t
}

fn cislo<T: std::fmt::Display>(x: Option<T>) -> String {
    x.map_or("-".into(), |x| x.to_string())
}

/// `/proc/stat` → (riadok `cpu`: spolu, nečinné vrátane čakania na disk; súčet prerušení z riadku `intr`).
pub fn z_proc_stat(text: &str) -> (Option<(u64, u64)>, Option<u64>) {
    let mut cpu = None;
    let mut intr = None;
    for r in text.lines() {
        let mut casti = r.split_whitespace();
        match casti.next() {
            Some("cpu") => {
                let c: Vec<u64> = casti.take(8).filter_map(|x| x.parse().ok()).collect();
                if c.len() >= 5 {
                    cpu = Some((c.iter().sum(), c[3] + c[4]));
                }
            }
            Some("intr") => intr = casti.next().and_then(|x| x.parse().ok()),
            _ => {}
        }
        if cpu.is_some() && intr.is_some() {
            break;
        }
    }
    (cpu, intr)
}

/// `/proc/<pid>/stat` → utime + stime (tiky). Meno procesu v zátvorkách môže obsahovať medzery – počíta sa od
/// poslednej `)`: pole 14 (utime) a 15 (stime) celého riadku = 12. a 13. pole za zátvorkou.
pub fn tiky_procesu(text: &str) -> Option<u64> {
    let za = &text[text.rfind(')')? + 1..];
    let p: Vec<&str> = za.split_whitespace().collect();
    Some(p.get(11)?.parse::<u64>().ok()? + p.get(12)?.parse::<u64>().ok()?)
}

/// `time_in_state` (`<kHz> <čas v 10 ms>` po riadkoch).
pub fn takty_v_case(text: &str) -> Vec<(u32, u64)> {
    text.lines()
        .filter_map(|r| {
            let mut c = r.split_whitespace();
            Some((c.next()?.parse().ok()?, c.next()?.parse().ok()?))
        })
        .collect()
}

/// Priemerný takt (MHz) medzi dvoma stavmi `time_in_state`; `None`, keď štatistika nie je alebo sa nezmenila.
pub fn priemer_taktu(pred: &[(u32, u64)], po: &[(u32, u64)]) -> Option<u32> {
    let mut cas = 0u64;
    let mut vazene = 0f64;
    for &(khz, t1) in po {
        let t0 = pred.iter().find(|(k, _)| *k == khz).map_or(0, |x| x.1);
        let d = t1.saturating_sub(t0);
        cas += d;
        vazene += d as f64 * khz as f64;
    }
    (cas > 0).then(|| (vazene / cas as f64 / 1000.0).round() as u32)
}

/// Zoznam jadier jadra Linux (`0-3`, `0`, `0,2-3`) → počet.
pub fn pocet_jadier(text: &str) -> Option<usize> {
    let mut n = 0;
    for cast in text.trim().split(',').filter(|c| !c.is_empty()) {
        match cast.split_once('-') {
            Some((a, b)) => {
                let (a, b) = (a.trim().parse::<usize>().ok()?, b.trim().parse::<usize>().ok()?);
                n += b.checked_sub(a)? + 1;
            }
            None => {
                cast.trim().parse::<usize>().ok()?;
                n += 1;
            }
        }
    }
    (n > 0).then_some(n)
}

/// Rovina obrazu zo stavu DRM (`debugfs` `dri/N/state`).
#[derive(Debug, Clone, PartialEq)]
pub struct Rovina {
    pub sirka: u32,
    pub vyska: u32,
    /// Formát bodov (fourcc, napr. `XR24`, `RG16`, `NV12`).
    pub format: String,
}

impl Rovina {
    /// Bajty na bod (NV12/NV21 – 1,5; neznámy formát 4 – radšej viac ako menej).
    pub fn bajtov_na_bod(&self) -> f64 {
        match self.format.as_str() {
            "RG16" | "BG16" | "XR15" | "AR15" => 2.0,
            "NV12" | "NV21" => 1.5,
            "RG24" | "BG24" => 3.0,
            _ => 4.0,
        }
    }
}

/// Stav DRM z `debugfs`: zapnuté roviny (s CRTC a obrazovým buffrom) a obnova aktívneho režimu (Hz).
///
/// Tvar súboru (jadro Linux, `drm_atomic_print_new_state`): blok `plane[N]: …` s riadkami `crtc=crtc-0` (vypnutá
/// rovina `crtc=(null)`), `fb=N` (bez buffra `fb=0`), `format=XR24 little-endian (0x…)`, `size=1920x1080`; blok
/// `crtc[N]: …` s `active=1` a `mode: "1920x1080": 50 148500 …` (prvé číslo za dvojbodkou je obnova).
pub fn z_drm_stavu(text: &str) -> (Vec<Rovina>, Option<u32>) {
    let mut roviny = Vec::new();
    let mut obnova = None;
    let mut blok = "";
    let (mut crtc, mut fb) = (false, false);
    let mut format: Option<String> = None;
    let mut rozmer: Option<(u32, u32)> = None;
    let mut aktivne = false;
    let mut uzavri =
        |blok: &str, crtc: bool, fb: bool, format: &mut Option<String>, rozmer: &mut Option<(u32, u32)>| {
            if blok == "plane"
                && crtc
                && fb
                && let (Some(f), Some((w, h))) = (format.take(), rozmer.take())
            {
                roviny.push(Rovina { sirka: w, vyska: h, format: f });
            }
            *format = None;
            *rozmer = None;
        };
    for r in text.lines() {
        if !r.starts_with(char::is_whitespace) {
            uzavri(blok, crtc, fb, &mut format, &mut rozmer);
            blok = if r.starts_with("plane[") {
                "plane"
            } else if r.starts_with("crtc[") {
                "crtc"
            } else {
                ""
            };
            (crtc, fb, aktivne) = (false, false, false);
            continue;
        }
        let r = r.trim();
        match blok {
            "plane" => {
                if let Some(c) = r.strip_prefix("crtc=") {
                    crtc = c != "(null)";
                } else if let Some(f) = r.strip_prefix("fb=") {
                    fb = f.trim().parse::<u32>().is_ok_and(|f| f > 0);
                } else if let Some(f) = r.strip_prefix("format=") {
                    // prvý formát v bloku buffra (riadky vrstiev `size[0]=` sa nepletú – majú index)
                    if format.is_none() {
                        format = f.split_whitespace().next().map(str::to_string);
                    }
                } else if let Some(s) = r.strip_prefix("size=")
                    && rozmer.is_none()
                    && let Some((w, h)) = s.split_once('x')
                    && let (Ok(w), Ok(h)) = (w.trim().parse(), h.trim().parse())
                {
                    rozmer = Some((w, h));
                }
            }
            "crtc" => {
                if r == "active=1" {
                    aktivne = true;
                } else if aktivne
                    && obnova.is_none()
                    && let Some(m) = r.strip_prefix("mode:")
                    && let Some((_, cisla)) = m.rsplit_once("\":")
                {
                    obnova = cisla.split_whitespace().next().and_then(|x| x.parse().ok());
                }
            }
            _ => {}
        }
    }
    uzavri(blok, crtc, fb, &mut format, &mut rozmer);
    (roviny, obnova)
}

/// Krátky popis rovín pre riadok: `1920x1080:XR24@50=415MBs` (viac rovín spojených `+`); tok čítania z pamäte
/// = šírka × výška × bajty na bod × obnova.
pub fn popis_rovin(roviny: &[Rovina], obnova: Option<u32>) -> String {
    let hz = obnova.unwrap_or(0);
    let casti: Vec<String> = roviny
        .iter()
        .map(|r| {
            let mbs = r.sirka as f64 * r.vyska as f64 * r.bajtov_na_bod() * hz as f64 / 1e6;
            format!("{}x{}:{}@{hz}={mbs:.0}MBs", r.sirka, r.vyska, r.format)
        })
        .collect();
    if casti.is_empty() { "ziadna".into() } else { casti.join("+") }
}

/// Čítanie počítadiel jadra (Linux) – raz za okno.
#[cfg(target_os = "linux")]
pub fn citaj_pocitadla(domov_pid: Option<i32>) -> Pocitadla {
    let citaj = |c: &str| std::fs::read_to_string(c).ok();
    let (cpu, prerusenia) = citaj("/proc/stat").map_or((None, None), |t| z_proc_stat(&t));
    Pocitadla {
        cpu,
        prerusenia,
        klic_tiky: citaj("/proc/self/stat").and_then(|t| tiky_procesu(&t)),
        domov: domov_pid.and_then(|p| Some((p, tiky_procesu(&citaj(&format!("/proc/{p}/stat"))?)?))),
        takty: citaj("/sys/devices/system/cpu/cpufreq/policy0/stats/time_in_state")
            .map(|t| takty_v_case(&t))
            .unwrap_or_default(),
    }
}

/// Stav grafického čipu Mali (ovládač Panfrost – hybrid): `runtime_status` zariadenia (`suspended` = bez taktu).
#[cfg(target_os = "linux")]
pub fn citaj_gpu() -> Option<String> {
    std::fs::read_dir("/sys/bus/platform/drivers/panfrost").ok()?.flatten().find_map(|z| {
        let t = std::fs::read_to_string(z.path().join("power/runtime_status")).ok()?;
        Some(t.trim().to_string())
    })
}

/// Roviny obrazu z `debugfs` (prvá karta s aktívnym CRTC); prázdne, keď `debugfs` nie je.
#[cfg(target_os = "linux")]
pub fn citaj_roviny() -> String {
    let Ok(d) = std::fs::read_dir("/sys/kernel/debug/dri") else { return String::new() };
    let mut mena: Vec<std::path::PathBuf> = d.flatten().map(|z| z.path().join("state")).collect();
    mena.sort();
    for cesta in mena {
        if let Ok(t) = std::fs::read_to_string(&cesta) {
            let (roviny, obnova) = z_drm_stavu(&t);
            if obnova.is_some() {
                return popis_rovin(&roviny, obnova);
            }
        }
    }
    String::new()
}

#[cfg(test)]
mod skusky {
    use super::*;

    const DRM: &str = "plane[31]: plane-0
\tcrtc=crtc-0
\tfb=48
\t\tallocated by = klic
\t\trefcount=2
\t\tformat=XR24 little-endian (0x34325258)
\t\tmodifier=0x0
\t\tsize=1920x1080
\t\tlayers:
\t\t\tsize[0]=1920x1080
\t\t\tpitch[0]=7680
\tcrtc-pos=1920x1080+0+0
\tsrc-pos=1920.000000x1080.000000+0.000000+0.000000
plane[33]: plane-1
\tcrtc=(null)
\tfb=0
\tcrtc-pos=0x0+0+0
crtc[35]: crtc-0
\tenable=1
\tactive=1
\tself_refresh_active=0
\tplanes_changed=1
\tmode: \"1920x1080\": 50 148500 1920 2448 2492 2640 1080 1084 1089 1125 0x40 0x5
connector[37]: HDMI-A-1
\tcrtc=crtc-0
";

    #[test]
    fn siet_a_dno_strazcu() {
        let s = Duration::from_secs;
        // film vždy; Domov 3 min po stlačení áno, potom nie; Domov nebeží – nie
        assert!(siet_treba_domovu(true, false, s(3600)));
        assert!(siet_treba_domovu(false, true, s(179)));
        assert!(!siet_treba_domovu(false, true, s(180)));
        assert!(!siet_treba_domovu(false, false, s(0)));
        // na dne: všetko splnené
        assert!(strazca_na_dne(true, 0, false, Some(0.02), s(10)));
        // inak nie: Domov nebeží (film), vyššia úroveň, núdza, práca, neznáme vyťaženie, krátko po stlačení
        assert!(!strazca_na_dne(false, 0, false, Some(0.02), s(60)));
        assert!(!strazca_na_dne(true, 1, false, Some(0.02), s(60)));
        assert!(!strazca_na_dne(true, 0, true, Some(0.02), s(60)));
        assert!(!strazca_na_dne(true, 0, false, Some(0.15), s(60)));
        assert!(!strazca_na_dne(true, 0, false, None, s(60)));
        assert!(!strazca_na_dne(true, 0, false, Some(0.02), s(9)));
    }

    #[test]
    fn roviny_z_drm_debugfs() {
        let (r, hz) = z_drm_stavu(DRM);
        assert_eq!(hz, Some(50));
        assert_eq!(r, vec![Rovina { sirka: 1920, vyska: 1080, format: "XR24".into() }]);
        // 1920 × 1080 × 4 B × 50 Hz = 414,7 MB/s
        assert_eq!(popis_rovin(&r, hz), "1920x1080:XR24@50=415MBs");
        // film: video NV12 na VD1 + OSD RGB565 polovičné
        let film = DRM.replace("plane[33]: plane-1\n\tcrtc=(null)\n\tfb=0", "plane[33]: plane-1\n\tcrtc=crtc-0\n\tfb=52\n\t\tformat=NV12 little-endian (0x3231564e)\n\t\tsize=1920x800");
        let (r, hz) = z_drm_stavu(&film);
        assert_eq!(popis_rovin(&r, hz), "1920x1080:XR24@50=415MBs+1920x800:NV12@50=115MBs");
        // H145: šetrič na menšej rovine – buffer 960 × 540 RGB565 zväčšený na celý režim (rozmer a formát z buffra)
        let setric = DRM
            .replace("format=XR24 little-endian (0x34325258)", "format=RG16 little-endian (0x36314752)")
            .replace("size=1920x1080", "size=960x540")
            .replace("size[0]=1920x1080", "size[0]=960x540")
            .replace("src-pos=1920.000000x1080.000000", "src-pos=960.000000x540.000000");
        let (r, hz) = z_drm_stavu(&setric);
        assert_eq!(popis_rovin(&r, hz), "960x540:RG16@50=52MBs");
        // bez aktívneho CRTC – obnova nie je
        assert_eq!(z_drm_stavu(&DRM.replace("active=1", "active=0")).1, None);
        assert_eq!(popis_rovin(&[], Some(50)), "ziadna");
    }

    #[test]
    fn pocitadla_z_proc() {
        let stat = "cpu  100 0 50 800 50 0 0 0 0 0\ncpu0 10 0 5 80 5 0 0 0 0 0\nintr 12345 0 0 7\nctxt 99\n";
        assert_eq!(z_proc_stat(stat), (Some((1000, 850)), Some(12345)));
        // meno procesu s medzerou a zátvorkou
        let p = "42 (klic (tv)) S 1 42 42 0 -1 4194560 100 0 0 0 731 269 0 0 20 0 3 0 100 1000 50";
        assert_eq!(tiky_procesu(p), Some(1000));
        assert_eq!(tiky_procesu("nič"), None);
        assert_eq!(pocet_jadier("0-3\n"), Some(4));
        assert_eq!(pocet_jadier("0"), Some(1));
        assert_eq!(pocet_jadier("0,2-3"), Some(3));
        assert_eq!(pocet_jadier(""), None);
        let pred = takty_v_case("1000000 100\n1200000 0\n1908000 10\n");
        let po = takty_v_case("1000000 5900\n1200000 0\n1908000 10\n");
        assert_eq!(priemer_taktu(&pred, &po), Some(1000));
        let po2 = takty_v_case("1000000 150\n1200000 0\n1908000 60\n");
        // 50 × 1000 + 50 × 1908 → 1454 MHz
        assert_eq!(priemer_taktu(&pred, &po2), Some(1454));
        assert_eq!(priemer_taktu(&pred, &pred), None);
    }

    #[test]
    fn riadok_raz_za_minutu_potom_za_10_min() {
        let t0 = Instant::now();
        let mut d = DomovPokoj::nove();
        assert!(!d.treba_zacat(false));
        assert!(d.treba_zacat(true));
        let p0 = Pocitadla {
            cpu: Some((10_000, 9_900)),
            prerusenia: Some(1_000),
            klic_tiky: Some(50),
            domov: Some((7, 20)),
            takty: takty_v_case("1000000 100\n1908000 0\n"),
        };
        d.zacni(t0, p0);
        assert!(!d.treba_zacat(true), "okno beží");
        d.teplota(Some(57.2));
        d.teplota(Some(57.6));
        for _ in 0..15 {
            d.prebudenie();
        }
        assert!(!d.cas_riadku(t0 + Duration::from_secs(59)));
        assert!(d.cas_riadku(t0 + Duration::from_secs(60)));
        let p1 = Pocitadla {
            cpu: Some((34_000, 33_660)),
            prerusenia: Some(1_180),
            klic_tiky: Some(59),
            domov: Some((7, 21)),
            takty: takty_v_case("1000000 6100\n1908000 0\n"),
        };
        let s = Okamih {
            obraz: "domov",
            teplota: Some(57.4),
            takt_mhz: Some(1000),
            strop_mhz: Some(1000),
            jadra: Some(1),
            jadier: 4,
            park: true,
            vpu_mhz: Some(666),
            rovina: "1920x1080:XR24@50=415MBs".into(),
            siet_spi: Some(false),
            gpu: Some("suspended".into()),
        };
        let r = d.uzavri(t0 + Duration::from_secs(60), p1.clone(), &s).unwrap();
        assert_eq!(
            r,
            "DOMOV_POKOJ obraz=domov teplota=57.4 (57.2-57.6) takt=1000/1000 jadra=1/4 park=ano cpu_pct=1.0 \
             klic_ms=90 domov_ms=10 prebudeni_s=3.0 slucka_s=0.25 siet=zap gpu=suspended vpu=666 \
             rovina=1920x1080:XR24@50=415MBs okno_s=60"
        );
        // ďalšie okno začalo hneď (z tých istých počítadiel)
        assert!(!d.treba_zacat(true));
        assert!(d.cas_riadku(t0 + Duration::from_secs(120)));
        // nový proces Domova (iný PID) – čas Domova sa nepočíta
        let p2 = Pocitadla { domov: Some((8, 3)), ..p1.clone() };
        let r =
            d.uzavri(t0 + Duration::from_secs(120), p2, &Okamih { obraz: "vypnuty", ..s.clone() }).unwrap();
        assert!(
            r.contains(" domov_ms=- ") && r.contains("obraz=vypnuty") && r.contains(" teplota=57.4 takt=")
        );
        // stlačenie – okno sa zahodí, počet riadkov od nuly
        assert!(!d.treba_zacat(false));
        assert!(d.treba_zacat(true));
        // po 60 riadkoch už len raz za 10 min
        d.zacni(t0, p1.clone());
        d.riadkov = RIADKOV_PO_MINUTE;
        assert!(!d.cas_riadku(t0 + Duration::from_secs(60)));
        assert!(d.cas_riadku(t0 + Duration::from_secs(600)));
    }

    /// H141 (nález H140 D4): zberaču (a teda zobudenie čipu siete) prvý riadok pokoja, potom raz za 10 min.
    #[test]
    fn h141_zberacu_raz_za_10_min() {
        let mut d = DomovPokoj::nove();
        let zberacu: Vec<u32> = (1..=63)
            .filter(|&n| {
                d.riadkov = n;
                d.zberacu()
            })
            .collect();
        assert_eq!(zberacu, [1, 10, 20, 30, 40, 50, 60, 61, 62, 63]);
        // skutočný beh: prvý riadok po uzavretí okna
        let mut d = DomovPokoj::nove();
        let t0 = Instant::now();
        assert!(d.treba_zacat(true));
        d.zacni(t0, Pocitadla::default());
        assert!(d.uzavri(t0 + POKOJ_PO, Pocitadla::default(), &Okamih::default()).is_some());
        assert!(d.zberacu(), "prvý riadok – sieť ešte beží");
        assert!(d.uzavri(t0 + 2 * POKOJ_PO, Pocitadla::default(), &Okamih::default()).is_some());
        assert!(!d.zberacu(), "druhý len do denníka");
    }

    /// **H252/H254 N1:** žiadosť o sieť – prvá žiada a čaká, ďalšia do 60 s ide; KLÍČ drží sieť 120 s od zápisu.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h254_siet_pre_pracu_na_pozadi() {
        let d = std::env::temp_dir().join(format!("h254-siet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let c = d.join("siet-domova");
        assert!(!siet_ziadana_domovom_v(&c), "bez súboru sieť nežiada");
        assert!(!ziadaj_siet_v(&c), "prvá žiadosť – sieť mohla spať, práca počká");
        assert!(siet_ziadana_domovom_v(&c));
        assert!(ziadaj_siet_v(&c), "hneď potom sieť je žiadaná – práca ide");
        let _ = std::fs::remove_dir_all(&d);
    }
}

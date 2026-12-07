//! **Odolnosť siete (H52)** – spoločná pamäť prekladov mien v procese, opakovanie po dočasnej chybe a počítadlá.
//!
//! Príčina (záznam zberača 6. 12. 2026): krabica 05 (RPi 400) – živá stanica HLS skončila hneď na začiatku chybou
//! „failed to lookup address information: Try again“ (`EAI_AGAIN` knižnice C musl: server DNS do 5 s neodpovedal,
//! film `cas_s=5.2`, 0 paketov) a klient S3 na 02 a 05 ohlásil „DNS – meno servera sa nepreložilo“, hoci ten istý
//! preklad o pár sekúnd neskôr prešiel. Pred H52 sa meno prekladalo znova pri **každej** požiadavke (každý segment
//! HLS, každé hlásenie priebehu S3) a jedna neodpovedaná otázka DNS ukončila prehrávanie.
//!
//! - **Pamäť prekladov** ([`PamatPrekladov`], jedna na proces, najviac [`NAJVIAC_MIEN`] mien): úspešný preklad
//!   platí podľa TTL (RFC 1035 3.2.1, RFC 2181 8), najmenej [`NAJKRATSIE_TTL`] a najviac [`NAJDLHSIE_TTL`];
//!   knižnica C TTL nevráti – vtedy najkratšie.
//! - **Posledná známa adresa** (RFC 8767 „serve-stale“): keď nový preklad zlyhá **dočasne** (`EAI_AGAIN`, čas
//!   vypršal, sieť nedostupná, mDNS bez odpovede), vráti sa posledná úspešná adresa – najviac [`NAJSTARSIA_ADRESA`]
//!   po poslednom úspechu. Ďalší pokus o preklad až po [`ZNOVA_PO`] (RFC 8767 4, „failure recheck timer“) – výpadok
//!   DNS tak nezdrží každý segment o čakanie prekladača (musl 5 s).
//! - **Opakovanie**: bez známej adresy ešte [`ODSTUPY`]`.len()` pokusy s odstupom 0,3 s a 1 s (chladne – nikdy nie
//!   slučka bez čakania). **Trvalá** chyba (meno neexistuje – NXDOMAIN, RFC 2308 2.1; zlé meno) sa vráti hneď
//!   a meno sa z pamäte zabudne – neexistujúce meno sa nikdy nenahradí starou adresou. Negatívna odpoveď sa
//!   nedrží: knižnica C nedá TTL zo záznamu SOA (RFC 2308 5 – bez SOA sa negatívna odpoveď držať nemá).
//! - **Počítadlá** ([`pocitadla`]): opakovania (DNS aj vyššie vrstvy – HTTP, segmenty HLS – cez
//!   [`zapocitaj_opakovanie`]), odpovede z pamäte, zastarané odpovede a zlyhania; H54 aj spojenia spoločného
//!   bazéna ([`crate::bazen`] – nové, znovu použité, zahodené). Len čísla – **nikdy mená serverov ani adresy** (do
//!   záznamu ide riadok `FILM_SIET`).

use std::io;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::dns::ChybaPrekladu;
use crate::http;

/// Najkratšie podržanie úspešného prekladu (aj keď TTL nevedno alebo je menšie).
pub const NAJKRATSIE_TTL: Duration = Duration::from_secs(60);
/// Najdlhšie podržanie úspešného prekladu (aj pri dlhšom TTL – zmena adresy servera sa prejaví do 10 min).
pub const NAJDLHSIE_TTL: Duration = Duration::from_secs(600);
/// Najdlhšie použitie poslednej známej adresy po poslednom úspešnom preklade (RFC 8767 5: 1 až 3 dni).
pub const NAJSTARSIA_ADRESA: Duration = Duration::from_secs(24 * 3600);
/// Po dočasnom zlyhaní sa ďalší preklad skúsi najskôr o toľko (RFC 8767 4 – odporúča 30 s).
pub const ZNOVA_PO: Duration = Duration::from_secs(30);
/// Odstupy pred opakovaním prekladu bez známej adresy (spolu 3 pokusy).
pub const ODSTUPY: [Duration; 2] = [Duration::from_millis(300), Duration::from_millis(1000)];
/// Najviac mien v pamäti – krabička sa pýta na pár serverov; potom sa vyhodí najdlhšie neúspešné.
pub const NAJVIAC_MIEN: usize = 32;

#[derive(Debug, Clone)]
struct Zaznam {
    meno: String,
    adresy: Vec<IpAddr>,
    /// do kedy platí podľa TTL
    platne_do: Instant,
    /// posledný úspešný preklad
    uspech: Instant,
    /// po dočasnom zlyhaní: nový preklad až od tohto času (dovtedy posledná známa adresa bez čakania)
    znova_od: Option<Instant>,
}

/// Čo pamäť vie o mene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Najdene {
    /// platný preklad (TTL ešte neuplynul)
    Platne(Vec<IpAddr>),
    /// TTL uplynul, ale adresa je mladšia ako [`NAJSTARSIA_ADRESA`]; `skusit` = má sa skúsiť nový preklad
    /// (inak sa po nedávnom zlyhaní čaká [`ZNOVA_PO`])
    Zastarane {
        adresy: Vec<IpAddr>,
        skusit: bool,
    },
    Nic,
}

/// Pamäť prekladov – čistá logika s časom od volajúceho (skúšky bez čakania).
#[derive(Debug, Default)]
pub struct PamatPrekladov {
    zaznamy: Vec<Zaznam>,
}

/// Kľúč mena: malé písmená, bez bodky na konci (RFC 4343 – mená DNS nerozlišujú veľkosť písmen).
fn kluc(meno: &str) -> String {
    meno.trim().trim_end_matches('.').to_ascii_lowercase()
}

impl PamatPrekladov {
    pub const fn nova() -> PamatPrekladov {
        PamatPrekladov { zaznamy: Vec::new() }
    }

    pub fn dlzka(&self) -> usize {
        self.zaznamy.len()
    }

    /// Stav mena v čase `teraz`; adresy staršie ako [`NAJSTARSIA_ADRESA`] sa zabudnú.
    pub fn najdi(&mut self, meno: &str, teraz: Instant) -> Najdene {
        let k = kluc(meno);
        self.zaznamy.retain(|z| teraz.saturating_duration_since(z.uspech) <= NAJSTARSIA_ADRESA);
        let Some(z) = self.zaznamy.iter().find(|z| z.meno == k) else { return Najdene::Nic };
        if teraz < z.platne_do {
            return Najdene::Platne(z.adresy.clone());
        }
        Najdene::Zastarane { adresy: z.adresy.clone(), skusit: z.znova_od.is_none_or(|t| teraz >= t) }
    }

    /// Úspešný preklad: platí `ttl` orezané na [`NAJKRATSIE_TTL`] až [`NAJDLHSIE_TTL`] (`None` = TTL nevedno).
    pub fn uloz(&mut self, meno: &str, adresy: Vec<IpAddr>, ttl: Option<Duration>, teraz: Instant) {
        if adresy.is_empty() {
            return;
        }
        let k = kluc(meno);
        let ttl = ttl.unwrap_or(NAJKRATSIE_TTL).clamp(NAJKRATSIE_TTL, NAJDLHSIE_TTL);
        self.zaznamy.retain(|z| z.meno != k);
        if self.zaznamy.len() >= NAJVIAC_MIEN
            && let Some(i) = self.zaznamy.iter().enumerate().min_by_key(|(_, z)| z.uspech).map(|(i, _)| i)
        {
            self.zaznamy.swap_remove(i);
        }
        self.zaznamy.push(Zaznam { meno: k, adresy, platne_do: teraz + ttl, uspech: teraz, znova_od: None });
    }

    /// Dočasné zlyhanie nového prekladu: posledná známa adresa ostáva, nový pokus až o [`ZNOVA_PO`].
    pub fn zlyhanie(&mut self, meno: &str, teraz: Instant) {
        let k = kluc(meno);
        if let Some(z) = self.zaznamy.iter_mut().find(|z| z.meno == k) {
            z.znova_od = Some(teraz + ZNOVA_PO);
        }
    }

    /// Trvalá chyba (meno neexistuje): meno sa zabudne.
    pub fn zabudni(&mut self, meno: &str) {
        let k = kluc(meno);
        self.zaznamy.retain(|z| z.meno != k);
    }
}

/// Počítadlá siete procesu (len čísla).
#[derive(Debug, Default)]
struct Pocitadla {
    opakovani: AtomicU64,
    z_pamate: AtomicU64,
    zastarane: AtomicU64,
    chyb: AtomicU64,
}

impl Pocitadla {
    const fn nove() -> Pocitadla {
        Pocitadla {
            opakovani: AtomicU64::new(0),
            z_pamate: AtomicU64::new(0),
            zastarane: AtomicU64::new(0),
            chyb: AtomicU64::new(0),
        }
    }

    fn stav(&self) -> StavSiete {
        StavSiete {
            opakovani: self.opakovani.load(Ordering::Relaxed),
            dns_z_pamate: self.z_pamate.load(Ordering::Relaxed),
            dns_zastarane: self.zastarane.load(Ordering::Relaxed),
            dns_chyb: self.chyb.load(Ordering::Relaxed),
            spojenia: crate::bazen::StavBazena::default(),
        }
    }
}

/// Stav počítadiel siete (súčet od štartu procesu; rozdiel za film – [`StavSiete::od`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StavSiete {
    /// opakovania po dočasnej chybe (preklad, požiadavka HTTP, segment HLS, nové spojenie)
    pub opakovani: u64,
    /// preklady z pamäte bez otázky na server DNS
    pub dns_z_pamate: u64,
    /// preklady poslednou známou adresou po dočasnom zlyhaní (RFC 8767)
    pub dns_zastarane: u64,
    /// preklady, ktoré zlyhali aj po opakovaní (bez známej adresy) alebo trvalo
    pub dns_chyb: u64,
    /// H54: spojenia spoločného bazéna procesu ([`crate::bazen::spolocny`]) – nové, znovu použité, zahodené
    pub spojenia: crate::bazen::StavBazena,
}

impl StavSiete {
    /// Rozdiel od skoršieho stavu `zaciatok` (napr. za jeden film).
    pub fn od(&self, zaciatok: &StavSiete) -> StavSiete {
        StavSiete {
            opakovani: self.opakovani.saturating_sub(zaciatok.opakovani),
            dns_z_pamate: self.dns_z_pamate.saturating_sub(zaciatok.dns_z_pamate),
            dns_zastarane: self.dns_zastarane.saturating_sub(zaciatok.dns_zastarane),
            dns_chyb: self.dns_chyb.saturating_sub(zaciatok.dns_chyb),
            spojenia: self.spojenia.od(&zaciatok.spojenia),
        }
    }
}

static PAMAT: Mutex<PamatPrekladov> = Mutex::new(PamatPrekladov::nova());
static POCITADLA: Pocitadla = Pocitadla::nove();

/// Počítadlá siete tohto procesu (H54: aj spojenia spoločného bazéna).
pub fn pocitadla() -> StavSiete {
    StavSiete { spojenia: crate::bazen::spolocny().stav(), ..POCITADLA.stav() }
}

/// Vyššia vrstva (HTTP, HLS, živý prúd) opakuje po dočasnej chybe – do počítadla `opakovani`.
pub fn zapocitaj_opakovanie() {
    POCITADLA.opakovani.fetch_add(1, Ordering::Relaxed);
}

fn zamkni(p: &Mutex<PamatPrekladov>) -> MutexGuard<'_, PamatPrekladov> {
    p.lock().unwrap_or_else(|e| e.into_inner())
}

/// **Preklad cez spoločnú pamäť procesu** s opakovaním a poslednou známou adresou (pravidlá v hlavičke modulu).
/// `preloz` = jeden pokus (knižnica C, vlastné DNS), `docasna` = či je chyba dočasná (inak trvalá – hneď von).
/// Číselná adresa sa vráti bez pamäte.
pub fn preloz_odolne<E>(
    meno: &str,
    preloz: &mut dyn FnMut(&str) -> Result<Vec<IpAddr>, E>,
    docasna: &dyn Fn(&E) -> bool,
) -> Result<Vec<IpAddr>, E> {
    if let Ok(a) = meno.trim().parse::<IpAddr>() {
        return Ok(vec![a]);
    }
    preloz_v(&PAMAT, &POCITADLA, meno, preloz, docasna, &Instant::now, &std::thread::sleep)
}

fn preloz_v<E>(
    pamat: &Mutex<PamatPrekladov>,
    poc: &Pocitadla,
    meno: &str,
    preloz: &mut dyn FnMut(&str) -> Result<Vec<IpAddr>, E>,
    docasna: &dyn Fn(&E) -> bool,
    hodiny: &dyn Fn() -> Instant,
    spi: &dyn Fn(Duration),
) -> Result<Vec<IpAddr>, E> {
    // zámok sa nedrží počas prekladu (môže trvať sekundy) – iné vlákna medzitým berú z pamäte
    let zalozne = match zamkni(pamat).najdi(meno, hodiny()) {
        Najdene::Platne(a) => {
            poc.z_pamate.fetch_add(1, Ordering::Relaxed);
            return Ok(a);
        }
        Najdene::Zastarane { adresy, skusit: false } => {
            poc.zastarane.fetch_add(1, Ordering::Relaxed);
            return Ok(adresy);
        }
        Najdene::Zastarane { adresy, skusit: true } => Some(adresy),
        Najdene::Nic => None,
    };
    let mut odstupy = ODSTUPY.iter();
    loop {
        match preloz(meno) {
            Ok(a) => {
                zamkni(pamat).uloz(meno, a.clone(), None, hodiny());
                return Ok(a);
            }
            Err(e) if !docasna(&e) => {
                zamkni(pamat).zabudni(meno);
                poc.chyb.fetch_add(1, Ordering::Relaxed);
                return Err(e);
            }
            Err(e) => {
                // so známou adresou sa nečaká na ďalšie pokusy – prehrávanie pokračuje hneď
                if let Some(a) = &zalozne {
                    zamkni(pamat).zlyhanie(meno, hodiny());
                    poc.zastarane.fetch_add(1, Ordering::Relaxed);
                    return Ok(a.clone());
                }
                let Some(&odstup) = odstupy.next() else {
                    poc.chyb.fetch_add(1, Ordering::Relaxed);
                    return Err(e);
                };
                poc.opakovani.fetch_add(1, Ordering::Relaxed);
                spi(odstup);
                // medzitým ho mohlo preložiť iné vlákno
                if let Najdene::Platne(a) = zamkni(pamat).najdi(meno, hodiny()) {
                    poc.z_pamate.fetch_add(1, Ordering::Relaxed);
                    return Ok(a);
                }
            }
        }
    }
}

/// Texty, podľa ktorých je chyba prekladu **trvalá** – meno neexistuje alebo nemá adresu. Knižnica C dáva len
/// text (`gai_strerror`): musl `EAI_NONAME` „Name does not resolve“, glibc „Name or service not known“
/// a `EAI_NODATA` „No address associated with hostname“, `EAI_FAIL` „Non-recoverable …“ (musl aj glibc), macOS
/// „nodename nor servname provided“; vlastné DNS (`dns::ChybaPrekladu`) „neexistuje alebo nemá adresu“
/// a „neplatné meno“. Dočasné `EAI_AGAIN` („Try again“, „Temporary failure in name resolution“) medzi nimi nie je.
const TRVALE_TEXTY: [&str; 7] = [
    "Name does not resolve",
    "Name or service not known",
    "No address associated",
    "Non-recoverable",
    "nodename nor servname",
    "neexistuje alebo nemá adresu",
    "neplatné meno",
];

/// Je text chyby prekladu trvalý (meno neexistuje)? Všetko ostatné sa berie ako dočasné.
pub fn trvaly_text(t: &str) -> bool {
    TRVALE_TEXTY.iter().any(|x| t.contains(x))
}

/// Trvalá chyba prekladu knižnicou C (`ToSocketAddrs`): meno neexistuje alebo nemá adresu; vo Windows
/// `WSAHOST_NOT_FOUND` (11001), `WSANO_RECOVERY` (11003), `WSANO_DATA` (11004). Dočasné sú `EAI_AGAIN`
/// (vo Windows `WSATRY_AGAIN` 11002), čas vypršal, sieť nedostupná a mDNS bez odpovede.
pub fn trvala_chyba_systemu(e: &io::Error) -> bool {
    if cfg!(windows) && matches!(e.raw_os_error(), Some(11001 | 11003 | 11004)) {
        return true;
    }
    e.kind() == io::ErrorKind::InvalidInput || trvaly_text(&e.to_string())
}

/// Text, ktorým sa končí hlavička odpovede, keď spojenie skončilo uprostred nej ([`http::Chyba::Poskodena`]).
pub const KONIEC_V_HLAVICKE: &str = "spojenie skončilo uprostred hlavičky";

/// Chyba vstupu a výstupu siete, po ktorej sa oplatí opakovať: všetko okrem trvalej chyby prekladu, zlých údajov,
/// nepodporovaného a zakázaného (napr. reset, čas vypršal, odmietnuté – server sa reštartuje, sieť nedostupná).
pub fn docasna_io(e: &io::Error) -> bool {
    use io::ErrorKind as K;
    !trvala_chyba_systemu(e) && !matches!(e.kind(), K::InvalidData | K::Unsupported | K::PermissionDenied)
}

/// **Oplatí sa požiadavku HTTP zopakovať?** Dočasné: preklad mena (okrem neexistujúceho), spojenie (odmietnuté,
/// čas vypršal, prerušené, sieť nedostupná), TLS prerušené spojením, spojenie skončilo uprostred hlavičky.
/// Trvalé: zlá adresa, zníženie HTTPS, overenie servera (certifikát), nezhoda TLS, nepodporované kódovanie,
/// poškodená odpoveď, slučka presmerovaní – zopakovanie by dopadlo rovnako.
pub fn docasna_chyba_http(e: &http::Chyba) -> bool {
    use http::Chyba as H;
    match e {
        H::Preklad(ChybaPrekladu::Neexistuje(_) | ChybaPrekladu::ZleMeno(_)) => false,
        H::Preklad(ChybaPrekladu::Zlyhanie(t)) => !trvaly_text(t),
        H::Preklad(ChybaPrekladu::BezServera) => true,
        H::Spojenie(e) | H::Tls(crate::tls::Chyba::Spojenie(e)) => docasna_io(e),
        H::Poskodena(c) => *c == KONIEC_V_HLAVICKE,
        _ => false,
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::net::Ipv4Addr;

    fn ip(d: u8) -> Vec<IpAddr> {
        vec![IpAddr::V4(Ipv4Addr::new(192, 0, 2, d))]
    }

    /// Falošné hodiny a spánok: spánok len posunie čas.
    struct Cas {
        t0: Instant,
        posun: Cell<Duration>,
        spanky: RefCell<Vec<Duration>>,
    }

    impl Cas {
        fn novy() -> Cas {
            Cas { t0: Instant::now(), posun: Cell::new(Duration::ZERO), spanky: RefCell::new(Vec::new()) }
        }
        fn teraz(&self) -> Instant {
            self.t0 + self.posun.get()
        }
        fn pockaj(&self, d: Duration) {
            self.posun.set(self.posun.get() + d);
        }
        fn spi(&self, d: Duration) {
            self.spanky.borrow_mut().push(d);
            self.pockaj(d);
        }
    }

    /// Chyba prekladača knižnice C ako ju vráti `ToSocketAddrs` (musl).
    fn eai(t: &str) -> io::Error {
        io::Error::other(format!("failed to lookup address information: {t}"))
    }

    fn preloz(
        pamat: &Mutex<PamatPrekladov>,
        poc: &Pocitadla,
        cas: &Cas,
        meno: &str,
        f: &mut dyn FnMut(&str) -> io::Result<Vec<IpAddr>>,
    ) -> io::Result<Vec<IpAddr>> {
        preloz_v(pamat, poc, meno, f, &|e: &io::Error| !trvala_chyba_systemu(e), &|| cas.teraz(), &|d| {
            cas.spi(d)
        })
    }

    #[test]
    fn prvy_pokus_zlyha_druhy_odpovie() {
        let (pamat, poc, cas) = (Mutex::new(PamatPrekladov::nova()), Pocitadla::nove(), Cas::novy());
        let mut pokusov = 0;
        let mut f = |_: &str| {
            pokusov += 1;
            if pokusov == 1 { Err(eai("Try again")) } else { Ok(ip(7)) }
        };
        assert_eq!(preloz(&pamat, &poc, &cas, "tv.test", &mut f).unwrap(), ip(7));
        assert_eq!(pokusov, 2);
        assert_eq!(*cas.spanky.borrow(), [ODSTUPY[0]], "odstup 0,3 s pred druhým pokusom");
        // ďalšie preklady z pamäte bez otázky (aj iná veľkosť písmen a bodka na konci)
        let mut nikdy = |_: &str| -> io::Result<Vec<IpAddr>> { panic!("pamäť nepoužitá") };
        assert_eq!(preloz(&pamat, &poc, &cas, "TV.test.", &mut nikdy).unwrap(), ip(7));
        let s = poc.stav();
        assert_eq!((s.opakovani, s.dns_z_pamate, s.dns_zastarane, s.dns_chyb), (1, 1, 0, 0));
    }

    #[test]
    fn tri_docasne_zlyhania_bez_adresy_su_chyba() {
        let (pamat, poc, cas) = (Mutex::new(PamatPrekladov::nova()), Pocitadla::nove(), Cas::novy());
        let mut pokusov = 0;
        let mut f = |_: &str| -> io::Result<Vec<IpAddr>> {
            pokusov += 1;
            Err(eai("Try again"))
        };
        let e = preloz(&pamat, &poc, &cas, "tv.test", &mut f).unwrap_err();
        assert!(e.to_string().contains("Try again"));
        assert_eq!(pokusov, 3, "prvý pokus a 2 opakovania");
        assert_eq!(*cas.spanky.borrow(), ODSTUPY);
        assert_eq!((poc.stav().opakovani, poc.stav().dns_chyb), (2, 1));
    }

    #[test]
    fn neexistujuce_meno_hned_a_bez_starej_adresy() {
        let (pamat, poc, cas) = (Mutex::new(PamatPrekladov::nova()), Pocitadla::nove(), Cas::novy());
        assert_eq!(preloz(&pamat, &poc, &cas, "tv.test", &mut |_| Ok(ip(1))).unwrap(), ip(1));
        cas.pockaj(NAJKRATSIE_TTL);
        let mut pokusov = 0;
        let mut f = |_: &str| -> io::Result<Vec<IpAddr>> {
            pokusov += 1;
            Err(eai("Name does not resolve"))
        };
        assert!(preloz(&pamat, &poc, &cas, "tv.test", &mut f).is_err(), "NXDOMAIN nenahradí stará adresa");
        assert_eq!(pokusov, 1, "trvalá chyba bez opakovania");
        assert!(cas.spanky.borrow().is_empty());
        assert_eq!(zamkni(&pamat).najdi("tv.test", cas.teraz()), Najdene::Nic, "meno zabudnuté");
    }

    #[test]
    fn posledna_znama_adresa_po_vyprsani_ttl() {
        let (pamat, poc, cas) = (Mutex::new(PamatPrekladov::nova()), Pocitadla::nove(), Cas::novy());
        preloz(&pamat, &poc, &cas, "tv.test", &mut |_| Ok(ip(1))).unwrap();
        // TTL (60 s) uplynul, server DNS neodpovedá: hneď posledná známa adresa, bez opakovania a čakania
        cas.pockaj(NAJKRATSIE_TTL + Duration::from_secs(1));
        let pokusov = Cell::new(0);
        let mut f = |_: &str| -> io::Result<Vec<IpAddr>> {
            pokusov.set(pokusov.get() + 1);
            Err(eai("Try again"))
        };
        assert_eq!(preloz(&pamat, &poc, &cas, "tv.test", &mut f).unwrap(), ip(1));
        assert_eq!(pokusov.get(), 1);
        assert!(cas.spanky.borrow().is_empty());
        // do 30 s sa preklad neskúša vôbec (RFC 8767 4)
        cas.pockaj(ZNOVA_PO - Duration::from_secs(1));
        assert_eq!(preloz(&pamat, &poc, &cas, "tv.test", &mut f).unwrap(), ip(1));
        assert_eq!(pokusov.get(), 1, "v čase „znova po“ bez otázky");
        // po 30 s nový pokus – server už odpovedá novou adresou
        cas.pockaj(Duration::from_secs(2));
        assert_eq!(preloz(&pamat, &poc, &cas, "tv.test", &mut |_| Ok(ip(2))).unwrap(), ip(2));
        let s = poc.stav();
        assert_eq!((s.dns_zastarane, s.dns_chyb, s.opakovani), (2, 0, 0));
        // po 24 h od posledného úspechu sa stará adresa už nepoužije
        cas.pockaj(NAJSTARSIA_ADRESA + Duration::from_secs(1));
        let mut zle = |_: &str| -> io::Result<Vec<IpAddr>> { Err(eai("Try again")) };
        assert!(preloz(&pamat, &poc, &cas, "tv.test", &mut zle).is_err());
    }

    #[test]
    fn ttl_orezane_a_mala_pamat() {
        let cas = Cas::novy();
        let mut p = PamatPrekladov::nova();
        p.uloz("a.test", ip(1), Some(Duration::from_secs(5)), cas.teraz());
        p.uloz("b.test", ip(2), Some(Duration::from_secs(86_400)), cas.teraz());
        p.uloz("prazdne.test", Vec::new(), None, cas.teraz());
        assert_eq!(p.dlzka(), 2, "prázdny preklad sa neuloží");
        cas.pockaj(Duration::from_secs(59));
        assert_eq!(p.najdi("a.test", cas.teraz()), Najdene::Platne(ip(1)), "TTL 5 s → najmenej 60 s");
        cas.pockaj(Duration::from_secs(2));
        assert!(matches!(p.najdi("a.test", cas.teraz()), Najdene::Zastarane { skusit: true, .. }));
        cas.pockaj(NAJDLHSIE_TTL);
        assert!(
            matches!(p.najdi("b.test", cas.teraz()), Najdene::Zastarane { .. }),
            "TTL 1 deň → najviac 10 min"
        );
        for i in 0..NAJVIAC_MIEN + 5 {
            p.uloz(&format!("m{i}.test"), ip(3), None, cas.teraz());
        }
        assert_eq!(p.dlzka(), NAJVIAC_MIEN);
    }

    #[test]
    fn druhy_chyb() {
        for t in ["Try again", "Temporary failure in name resolution"] {
            assert!(!trvala_chyba_systemu(&eai(t)), "{t}");
        }
        for t in ["Name does not resolve", "Name or service not known", "No address associated with hostname"]
        {
            assert!(trvala_chyba_systemu(&eai(t)), "{t}");
        }
        assert!(!trvala_chyba_systemu(&io::Error::from(io::ErrorKind::TimedOut)));
        let mdns = io::Error::new(io::ErrorKind::NotFound, "meno .local nepreložené (mDNS bez odpovede)");
        assert!(!trvala_chyba_systemu(&mdns), "mDNS bez odpovede je dočasné (stratený paket)");
        use http::Chyba as H;
        assert!(docasna_chyba_http(&H::Spojenie(eai("Try again"))));
        assert!(!docasna_chyba_http(&H::Spojenie(eai("Name does not resolve"))));
        assert!(docasna_chyba_http(&H::Spojenie(io::Error::from(io::ErrorKind::ConnectionReset))));
        assert!(docasna_chyba_http(&H::Spojenie(io::Error::from(io::ErrorKind::ConnectionRefused))));
        assert!(!docasna_chyba_http(&H::Spojenie(io::Error::from(io::ErrorKind::InvalidData))));
        assert!(docasna_chyba_http(&H::Preklad(ChybaPrekladu::Zlyhanie("192.0.2.1: timed out".into()))));
        assert!(!docasna_chyba_http(&H::Preklad(ChybaPrekladu::Neexistuje("x".into()))));
        assert!(docasna_chyba_http(&H::Poskodena(KONIEC_V_HLAVICKE)));
        assert!(!docasna_chyba_http(&H::Poskodena("stavový kód")));
        assert!(!docasna_chyba_http(&H::Tls(crate::tls::Chyba::Overenie("x".into()))));
        assert!(docasna_chyba_http(&H::Tls(crate::tls::Chyba::Spojenie(io::Error::from(
            io::ErrorKind::UnexpectedEof
        )))));
        assert!(!docasna_chyba_http(&H::ZlaAdresa("x".into())));
    }

    #[test]
    fn spolocna_pamat_procesu_a_cislena_adresa() {
        // spoločná pamäť: jedinečné meno (skúšky bežia súbežne v jednom procese)
        let pred = pocitadla();
        let mut pokusov = 0;
        let mut f = |_: &str| -> Result<Vec<IpAddr>, &'static str> {
            pokusov += 1;
            Ok(ip(9))
        };
        let docasna = |_: &&str| true;
        assert_eq!(preloz_odolne("h52-spolocna.test", &mut f, &docasna).unwrap(), ip(9));
        assert_eq!(preloz_odolne("H52-SPOLOCNA.test", &mut f, &docasna).unwrap(), ip(9));
        assert_eq!(pokusov, 1);
        assert!(pocitadla().od(&pred).dns_z_pamate >= 1);
        let mut nikdy = |_: &str| -> Result<Vec<IpAddr>, &'static str> { Err("nepýtať sa") };
        assert_eq!(preloz_odolne("192.0.2.5", &mut nikdy, &docasna).unwrap(), ip(5));
        assert_eq!(
            preloz_odolne("::1", &mut nikdy, &docasna).unwrap(),
            vec![IpAddr::from([0u16, 0, 0, 0, 0, 0, 0, 1])]
        );
    }
}

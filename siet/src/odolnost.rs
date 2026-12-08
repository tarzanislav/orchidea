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
//!
//! **H55** (7. 12. 2026):
//! - Pokus o preklad vracia aj **TTL** ([`preloz_odolne_ttl`]) – vlastný prekladač ([`crate::preklad`]) ho pozná
//!   zo záznamu A (RFC 1035 3.2.1), knižnica C nie (vtedy ako doteraz [`NAJKRATSIE_TTL`]). Pokus sa dozvie, či je
//!   známa posledná adresa – vtedy čaká na server DNS kratšie (RFC 8767 5, „client response timer“ 1,8 s).
//! - **Spoločná pamäť procesov** (súbor v tmpfs, napr. `/run/sklenik/dns`, ak ju proces zapol –
//!   [`crate::preklad::zapni`]): úspešný preklad sa zapíše (meno → adresy, kedy preložené, dokedy platí) atomicky
//!   (dočasný súbor a premenovanie), práva 0600. Keď proces nemá platný preklad (po štarte, po uplynutí TTL),
//!   najprv sa pozrie do súboru – prehrávač (samostatný proces) tak dostane adresu servera IPTV a S3, ktorú
//!   preložil proces Domova, bez otázky na server DNS; ak už neplatí, je aspoň poslednou známou adresou (RFC 8767).
//!   Neexistujúce meno sa zo súboru vymaže. Poškodený súbor sa ignoruje (prepíše ho ďalší úspešný preklad).
//!   Časy sú v ms hodín od štartu jadra (`/proc/uptime` – nastavenie času zo siete ich nemení; tmpfs sa pri štarte
//!   vyprázdni), inde v čase UNIX. Súbor obsahuje mená a adresy – **nikdy nejde do záznamu**.
//! - Počítadlá rozlišujú **vlastný prekladač** a **knižnicu C** (`dns_vlastny`, `dns_c`) a preklady prevzaté zo
//!   spoločnej pamäte (`dns_spolocne`).
//!
//! **H56** (7. 12. 2026): počítadlá **zvolenej šifrovacej sady** nových spojení TLS (`tls_chacha`, `tls_aes`) –
//! klient ponúka sady v poradí podľa hardvéru (H123: s inštrukciami AES najprv AES-GCM, bez nich ChaCha20-Poly1305,
//! `tls::ponuka`), ale server volí podľa seba; zo záznamu krabičky (riadok `FILM_SIET` a riadok dávky plagátov) je
//! tak vidno, koľko spojení ide cez AES-GCM. Len počty, bez mien serverov.

use std::io;
use std::io::{Read as _, Write as _};
use std::net::IpAddr;
use std::path::Path;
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

/// TTL úspešného prekladu orezané na [`NAJKRATSIE_TTL`] až [`NAJDLHSIE_TTL`] (`None` = nevedno – najkratšie).
fn orez_ttl(ttl: Option<Duration>) -> Duration {
    ttl.unwrap_or(NAJKRATSIE_TTL).clamp(NAJKRATSIE_TTL, NAJDLHSIE_TTL)
}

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
        let ttl = orez_ttl(ttl);
        self.vloz(Zaznam { meno: kluc(meno), adresy, platne_do: teraz + ttl, uspech: teraz, znova_od: None });
    }

    /// H55: preklad z iného procesu (spoločná pamäť) – prevezme sa, len ak je aspoň o 1 s novší ako vlastný
    /// (vlastný zápis prečítaný späť nič nezmení). `uspech` = kedy bol preložený, `platne_do` = koniec TTL.
    pub fn prevezmi(&mut self, meno: &str, adresy: Vec<IpAddr>, uspech: Instant, platne_do: Instant) -> bool {
        let k = kluc(meno);
        if adresy.is_empty()
            || self.zaznamy.iter().any(|z| z.meno == k && uspech <= z.uspech + Duration::from_secs(1))
        {
            return false;
        }
        self.vloz(Zaznam { meno: k, adresy, platne_do, uspech, znova_od: None });
        true
    }

    /// Nový záznam mena (starý sa nahradí); v plnej pamäti sa vyhodí najdlhšie neúspešné meno.
    fn vloz(&mut self, z: Zaznam) {
        self.zaznamy.retain(|x| x.meno != z.meno);
        if self.zaznamy.len() >= NAJVIAC_MIEN
            && let Some(i) = self.zaznamy.iter().enumerate().min_by_key(|(_, z)| z.uspech).map(|(i, _)| i)
        {
            self.zaznamy.swap_remove(i);
        }
        self.zaznamy.push(z);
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
    // H55
    vlastny: AtomicU64,
    c: AtomicU64,
    spolocne: AtomicU64,
    // H56
    tls_chacha: AtomicU64,
    tls_aes: AtomicU64,
}

impl Pocitadla {
    const fn nove() -> Pocitadla {
        Pocitadla {
            opakovani: AtomicU64::new(0),
            z_pamate: AtomicU64::new(0),
            zastarane: AtomicU64::new(0),
            chyb: AtomicU64::new(0),
            vlastny: AtomicU64::new(0),
            c: AtomicU64::new(0),
            spolocne: AtomicU64::new(0),
            tls_chacha: AtomicU64::new(0),
            tls_aes: AtomicU64::new(0),
        }
    }

    fn stav(&self) -> StavSiete {
        StavSiete {
            opakovani: self.opakovani.load(Ordering::Relaxed),
            dns_z_pamate: self.z_pamate.load(Ordering::Relaxed),
            dns_zastarane: self.zastarane.load(Ordering::Relaxed),
            dns_chyb: self.chyb.load(Ordering::Relaxed),
            dns_vlastny: self.vlastny.load(Ordering::Relaxed),
            dns_c: self.c.load(Ordering::Relaxed),
            dns_spolocne: self.spolocne.load(Ordering::Relaxed),
            tls_chacha: self.tls_chacha.load(Ordering::Relaxed),
            tls_aes: self.tls_aes.load(Ordering::Relaxed),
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
    /// H55: preklady (odpovede servera DNS) vlastným prekladačom ([`crate::preklad`])
    pub dns_vlastny: u64,
    /// H55: preklady knižnicou C (mimo správcu systému vždy; v KLÍČI až po neúspechu vlastného) a mDNS
    pub dns_c: u64,
    /// H55: platné preklady prevzaté zo spoločnej pamäte procesov (napr. prehrávač od procesu Domova)
    pub dns_spolocne: u64,
    /// H56: nové spojenia TLS, pre ktoré server zvolil ChaCha20-Poly1305
    pub tls_chacha: u64,
    /// H56: nové spojenia TLS, pre ktoré server zvolil AES-GCM (128 alebo 256)
    pub tls_aes: u64,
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
            dns_vlastny: self.dns_vlastny.saturating_sub(zaciatok.dns_vlastny),
            dns_c: self.dns_c.saturating_sub(zaciatok.dns_c),
            dns_spolocne: self.dns_spolocne.saturating_sub(zaciatok.dns_spolocne),
            tls_chacha: self.tls_chacha.saturating_sub(zaciatok.tls_chacha),
            tls_aes: self.tls_aes.saturating_sub(zaciatok.tls_aes),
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

/// H55: meno preložil vlastný prekladač ([`crate::preklad`]).
pub(crate) fn zapocitaj_vlastny() {
    POCITADLA.vlastny.fetch_add(1, Ordering::Relaxed);
}

/// H55: meno preložila knižnica C (alebo mDNS).
pub(crate) fn zapocitaj_c() {
    POCITADLA.c.fetch_add(1, Ordering::Relaxed);
}

/// H56: nové spojenie TLS s dohodnutou sadou (raz za spojenie).
pub(crate) fn zapocitaj_sadu(sada: crate::tls::Sada) {
    let p = if sada.je_chacha() { &POCITADLA.tls_chacha } else { &POCITADLA.tls_aes };
    p.fetch_add(1, Ordering::Relaxed);
}

fn zamkni(p: &Mutex<PamatPrekladov>) -> MutexGuard<'_, PamatPrekladov> {
    p.lock().unwrap_or_else(|e| e.into_inner())
}

/// H55: výsledok jedného pokusu prekladu – adresy a TTL (`None` = nevedno, napr. knižnica C).
pub type Preklad = (Vec<IpAddr>, Option<Duration>);

/// **Preklad cez spoločnú pamäť procesu** s opakovaním a poslednou známou adresou (pravidlá v hlavičke modulu).
/// `preloz` = jeden pokus (knižnica C, vlastné DNS), `docasna` = či je chyba dočasná (inak trvalá – hneď von).
/// Číselná adresa sa vráti bez pamäte. Úspech platí [`NAJKRATSIE_TTL`] (pokus TTL nevracia – [`preloz_odolne_ttl`]).
pub fn preloz_odolne<E>(
    meno: &str,
    preloz: &mut dyn FnMut(&str) -> Result<Vec<IpAddr>, E>,
    docasna: &dyn Fn(&E) -> bool,
) -> Result<Vec<IpAddr>, E> {
    preloz_odolne_ttl(meno, &mut |m: &str, _| preloz(m).map(|a| (a, None)), docasna)
}

/// H55: ako [`preloz_odolne`], ale pokus `preloz(meno, zalozne)` vracia aj TTL a `zalozne` mu povie, že je
/// známa posledná adresa (má čakať na server kratšie – RFC 8767 5). Ak proces zapol spoločnú pamäť
/// ([`crate::preklad::zapni`]), preklady sa delia s ostatnými procesmi (hlavička modulu).
pub fn preloz_odolne_ttl<E>(
    meno: &str,
    preloz: &mut dyn FnMut(&str, bool) -> Result<Preklad, E>,
    docasna: &dyn Fn(&E) -> bool,
) -> Result<Vec<IpAddr>, E> {
    if let Ok(a) = meno.trim().parse::<IpAddr>() {
        return Ok(vec![a]);
    }
    let spolocna = crate::preklad::spolocna_pamat();
    preloz_v(
        &PAMAT,
        &POCITADLA,
        spolocna.as_deref(),
        meno,
        preloz,
        docasna,
        &Instant::now,
        &std::thread::sleep,
    )
}

/// H55: preklad zo spoločnej pamäte (platný alebo posledná známa adresa) prevezme do pamäte procesu, ak je novší;
/// vráti, či niečo prevzal.
fn zo_spolocnej(pamat: &Mutex<PamatPrekladov>, cesta: &Path, meno: &str, teraz: Instant) -> bool {
    // súbor sa číta bez zámku pamäte procesu
    let Some((adresy, uspech, platne_do)) = spolocny_zaznam(cesta, meno, teraz) else { return false };
    zamkni(pamat).prevezmi(meno, adresy, uspech, platne_do)
}

#[allow(clippy::too_many_arguments)]
fn preloz_v<E>(
    pamat: &Mutex<PamatPrekladov>,
    poc: &Pocitadla,
    spolocna: Option<&Path>,
    meno: &str,
    preloz: &mut dyn FnMut(&str, bool) -> Result<Preklad, E>,
    docasna: &dyn Fn(&E) -> bool,
    hodiny: &dyn Fn() -> Instant,
    spi: &dyn Fn(Duration),
) -> Result<Vec<IpAddr>, E> {
    // zámok sa nedrží počas prekladu (môže trvať sekundy) – iné vlákna medzitým berú z pamäte
    let mut najdene = zamkni(pamat).najdi(meno, hodiny());
    // H55: bez platného prekladu v procese (po štarte procesu, po uplynutí TTL) najprv spoločná pamäť procesov;
    // počas čakania po nedávnom zlyhaní (skusit = false) nie – vtedy posledná známa adresa bez ďalšej práce
    let mut zo_suboru = false;
    if let Some(cesta) = spolocna
        && matches!(najdene, Najdene::Nic | Najdene::Zastarane { skusit: true, .. })
        && zo_spolocnej(pamat, cesta, meno, hodiny())
    {
        najdene = zamkni(pamat).najdi(meno, hodiny());
        zo_suboru = true;
    }
    let zalozne = match najdene {
        Najdene::Platne(a) => {
            if zo_suboru {
                poc.spolocne.fetch_add(1, Ordering::Relaxed);
            } else {
                poc.z_pamate.fetch_add(1, Ordering::Relaxed);
            }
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
        match preloz(meno, zalozne.is_some()) {
            Ok((a, ttl)) => {
                let ttl = orez_ttl(ttl);
                zamkni(pamat).uloz(meno, a.clone(), Some(ttl), hodiny());
                if let Some(cesta) = spolocna {
                    uloz_spolocne(cesta, meno, &a, ttl);
                }
                return Ok(a);
            }
            Err(e) if !docasna(&e) => {
                zamkni(pamat).zabudni(meno);
                if let Some(cesta) = spolocna {
                    zabudni_spolocne(cesta, meno);
                }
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
                // medzitým ho mohlo preložiť iné vlákno (H55: alebo iný proces – spoločná pamäť)
                if let Najdene::Platne(a) = zamkni(pamat).najdi(meno, hodiny()) {
                    poc.z_pamate.fetch_add(1, Ordering::Relaxed);
                    return Ok(a);
                }
                if let Some(cesta) = spolocna
                    && zo_spolocnej(pamat, cesta, meno, hodiny())
                    && let Najdene::Platne(a) = zamkni(pamat).najdi(meno, hodiny())
                {
                    poc.spolocne.fetch_add(1, Ordering::Relaxed);
                    return Ok(a);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// H55: spoločná pamäť prekladov procesov (súbor v tmpfs)
// ---------------------------------------------------------------------------------------------------------------

/// Prvý riadok súboru spoločnej pamäte (tvar a verzia). Ďalšie riadky:
/// `<meno> <preložené_ms> <platí_do_ms> <adresa>[,<adresa>…]` – meno malými písmenami (RFC 4343), časy v ms
/// hodín systému ([`hodiny_systemu`]).
const HLAVICKA_SPOLOCNEJ: &str = "orchidea-dns 1";
/// Najväčší súbor spoločnej pamäte – väčší je poškodený.
const NAJVIAC_BAJTOV_SPOLOCNEJ: u64 = 16 * 1024;
/// Najviac adries jedného mena v spoločnej pamäti.
const NAJVIAC_ADRIES: usize = 16;
/// Záznam „z budúcnosti“ o viac (iné hodiny, poškodenie) sa nepoužije.
const TOLERANCIA_HODIN_MS: u64 = 1000;

/// Záznam spoločnej pamäte (časy v ms hodín systému).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Spolocny {
    meno: String,
    uspech_ms: u64,
    platne_do_ms: u64,
    adresy: Vec<IpAddr>,
}

/// Hodiny spoločné pre všetky procesy, v ms: Linux – čas od štartu jadra (`/proc/uptime`; nastavenie času zo
/// siete ich nemení a súbor v tmpfs po reštarte nezostane), inde čas UNIX. `None` = hodiny nedostupné (bez
/// spoločnej pamäte).
fn hodiny_systemu() -> Option<u64> {
    if cfg!(any(target_os = "linux", target_os = "android")) {
        ms_z_uptime(&std::fs::read_to_string("/proc/uptime").ok()?)
    } else {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_millis() as u64)
    }
}

/// Prvé číslo `/proc/uptime` („12345.67 …“, sekundy) v ms.
fn ms_z_uptime(t: &str) -> Option<u64> {
    let s = t.split_whitespace().next()?;
    let (cele, zlomok) = s.split_once('.').unwrap_or((s, ""));
    let mut ms = cele.parse::<u64>().ok()?.checked_mul(1000)?;
    for (i, c) in zlomok.bytes().take(3).enumerate() {
        if !c.is_ascii_digit() {
            return None;
        }
        ms += u64::from(c - b'0') * [100, 10, 1][i];
    }
    Some(ms)
}

/// Rozoberie súbor spoločnej pamäte; `None` = poškodený (zlá hlavička, meno, adresa, čas, priveľa záznamov).
fn rozober_spolocnu(t: &str) -> Option<Vec<Spolocny>> {
    let mut riadky = t.lines();
    if riadky.next()? != HLAVICKA_SPOLOCNEJ {
        return None;
    }
    let mut v = Vec::new();
    for r in riadky {
        let c: Vec<&str> = r.split(' ').collect();
        let [meno, uspech, platne_do, adresy] = c[..] else { return None };
        if crate::dns::normalizuj(meno).ok()? != meno {
            return None;
        }
        let (uspech_ms, platne_do_ms) = (uspech.parse::<u64>().ok()?, platne_do.parse::<u64>().ok()?);
        if platne_do_ms < uspech_ms || platne_do_ms - uspech_ms > NAJDLHSIE_TTL.as_millis() as u64 {
            return None;
        }
        let adresy: Vec<IpAddr> = adresy.split(',').map(|a| a.parse().ok()).collect::<Option<_>>()?;
        if adresy.is_empty() || adresy.len() > NAJVIAC_ADRIES || v.len() >= NAJVIAC_MIEN {
            return None;
        }
        v.push(Spolocny { meno: meno.to_string(), uspech_ms, platne_do_ms, adresy });
    }
    Some(v)
}

fn zostav_spolocnu(zaznamy: &[Spolocny]) -> String {
    let mut t = format!("{HLAVICKA_SPOLOCNEJ}\n");
    for z in zaznamy {
        let adresy: Vec<String> = z.adresy.iter().map(IpAddr::to_string).collect();
        t.push_str(&format!("{} {} {} {}\n", z.meno, z.uspech_ms, z.platne_do_ms, adresy.join(",")));
    }
    t
}

/// Záznamy spoločnej pamäte; chýbajúci, poškodený, priveľký alebo cudzím zapisovateľný súbor = prázdna pamäť.
fn precitaj_spolocnu(cesta: &Path) -> Vec<Spolocny> {
    let Ok(f) = std::fs::File::open(cesta) else { return Vec::new() };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        // zapisovať doň smie len vlastník (0600) – iný súbor sa nepoužije
        if f.metadata().map_or(true, |m| !m.is_file() || m.permissions().mode() & 0o022 != 0) {
            return Vec::new();
        }
    }
    let mut t = String::new();
    if f.take(NAJVIAC_BAJTOV_SPOLOCNEJ + 1).read_to_string(&mut t).is_err()
        || t.len() as u64 > NAJVIAC_BAJTOV_SPOLOCNEJ
    {
        return Vec::new();
    }
    rozober_spolocnu(&t).unwrap_or_default()
}

/// Zapíše spoločnú pamäť **atomicky**: nový dočasný súbor (0600) v tom istom priečinku a premenovanie – iný
/// proces vždy prečíta celý starý alebo celý nový súbor. Chýbajúci priečinok sa vytvorí s bežnými právami (ako
/// ho vytvára správca systému – v `/run/sklenik` sú aj súbory pre iné programy); chráni súbor sám (0600).
fn zapis_spolocnu(cesta: &Path, zaznamy: &[Spolocny]) -> io::Result<()> {
    static POCET: AtomicU64 = AtomicU64::new(0);
    let priecinok = cesta.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(priecinok)?;
    let meno = cesta.file_name().ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let docasny = priecinok.join(format!(
        ".{}.{}.{}",
        meno.to_string_lossy(),
        std::process::id(),
        POCET.fetch_add(1, Ordering::Relaxed)
    ));
    let mut o = std::fs::OpenOptions::new();
    // create_new: nikdy cez existujúci súbor ani odkaz
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let r = o
        .open(&docasny)
        .and_then(|mut f| f.write_all(zostav_spolocnu(zaznamy).as_bytes()))
        .and_then(|_| std::fs::rename(&docasny, cesta));
    if r.is_err() {
        let _ = std::fs::remove_file(&docasny);
    }
    r
}

/// Úspešný preklad do spoločnej pamäte (prečíta, nahradí meno, zapíše). Chyba sa ticho ignoruje – je to len
/// pamäť; do záznamu nikdy nič (mená a adresy).
fn uloz_spolocne(cesta: &Path, meno: &str, adresy: &[IpAddr], ttl: Duration) {
    let (Some(teraz), Ok(k)) = (hodiny_systemu(), crate::dns::normalizuj(&kluc(meno))) else { return };
    let mut v = precitaj_spolocnu(cesta);
    let najstarsie = NAJSTARSIA_ADRESA.as_millis() as u64;
    v.retain(|z| {
        z.meno != k
            && z.uspech_ms <= teraz + TOLERANCIA_HODIN_MS
            && teraz.saturating_sub(z.uspech_ms) <= najstarsie
    });
    if v.len() >= NAJVIAC_MIEN
        && let Some(i) = v.iter().enumerate().min_by_key(|(_, z)| z.uspech_ms).map(|(i, _)| i)
    {
        v.swap_remove(i);
    }
    let adresy: Vec<IpAddr> = adresy.iter().take(NAJVIAC_ADRIES).copied().collect();
    v.push(Spolocny { meno: k, uspech_ms: teraz, platne_do_ms: teraz + ttl.as_millis() as u64, adresy });
    let _ = zapis_spolocnu(cesta, &v);
}

/// Neexistujúce meno zo spoločnej pamäte vymaže (iný proces ho nepoužije ako poslednú známu adresu).
fn zabudni_spolocne(cesta: &Path, meno: &str) {
    let k = kluc(meno);
    let mut v = precitaj_spolocnu(cesta);
    let pred = v.len();
    v.retain(|z| z.meno != k);
    if v.len() != pred {
        let _ = zapis_spolocnu(cesta, &v);
    }
}

/// Záznam mena zo spoločnej pamäte prevedený na hodiny procesu (`teraz`): (adresy, kedy preložené, dokedy platí).
/// Záznam z budúcnosti alebo starší ako [`NAJSTARSIA_ADRESA`] sa nepoužije.
fn spolocny_zaznam(cesta: &Path, meno: &str, teraz: Instant) -> Option<(Vec<IpAddr>, Instant, Instant)> {
    let k = kluc(meno);
    let z = precitaj_spolocnu(cesta).into_iter().find(|z| z.meno == k)?;
    let sys = hodiny_systemu()?;
    if z.uspech_ms > sys + TOLERANCIA_HODIN_MS {
        return None;
    }
    let vek = Duration::from_millis(sys.saturating_sub(z.uspech_ms));
    if vek > NAJSTARSIA_ADRESA {
        return None;
    }
    let uspech = teraz.checked_sub(vek)?;
    Some((z.adresy, uspech, uspech + Duration::from_millis(z.platne_do_ms - z.uspech_ms)))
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
        let mut s_ttl = |m: &str, _| f(m).map(|a| (a, None));
        preloz_ttl(pamat, poc, cas, None, meno, &mut s_ttl)
    }

    /// H55: pokus s TTL a voliteľnou spoločnou pamäťou.
    fn preloz_ttl(
        pamat: &Mutex<PamatPrekladov>,
        poc: &Pocitadla,
        cas: &Cas,
        spolocna: Option<&Path>,
        meno: &str,
        f: &mut dyn FnMut(&str, bool) -> io::Result<Preklad>,
    ) -> io::Result<Vec<IpAddr>> {
        preloz_v(
            pamat,
            poc,
            spolocna,
            meno,
            f,
            &|e: &io::Error| !trvala_chyba_systemu(e),
            &|| cas.teraz(),
            &|d| cas.spi(d),
        )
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

    #[test]
    fn pocitadla_zvolenych_sad_tls() {
        use crate::tls::Sada;
        // skúšky bežia súbežne v jednom procese – len „aspoň“
        let pred = pocitadla();
        for s in [Sada::Chacha20Poly1305, Sada::EcdsaChacha20Poly1305, Sada::RsaChacha20Poly1305] {
            assert!(s.je_chacha(), "{s:?}");
            zapocitaj_sadu(s);
        }
        for s in [Sada::Aes128Gcm, Sada::Aes256Gcm, Sada::EcdsaAes128Gcm, Sada::RsaAes256Gcm] {
            assert!(!s.je_chacha(), "{s:?}");
            zapocitaj_sadu(s);
        }
        let d = pocitadla().od(&pred);
        assert!(d.tls_chacha >= 3 && d.tls_aes >= 4, "{d:?}");
    }

    // --- H55 ---

    #[test]
    fn ttl_vlastneho_prekladaca_sa_dodrzi() {
        let (pamat, poc, cas) = (Mutex::new(PamatPrekladov::nova()), Pocitadla::nove(), Cas::novy());
        let pokusy = RefCell::new(Vec::new());
        let mut f = |_: &str, zalozne: bool| -> io::Result<Preklad> {
            pokusy.borrow_mut().push(zalozne);
            Ok((ip(4), Some(Duration::from_secs(120))))
        };
        preloz_ttl(&pamat, &poc, &cas, None, "iptv.test", &mut f).unwrap();
        cas.pockaj(Duration::from_secs(119));
        preloz_ttl(&pamat, &poc, &cas, None, "iptv.test", &mut f).unwrap();
        assert_eq!(*pokusy.borrow(), [false], "TTL 120 s – do 119 s z pamäte");
        cas.pockaj(Duration::from_secs(2));
        preloz_ttl(&pamat, &poc, &cas, None, "iptv.test", &mut f).unwrap();
        assert_eq!(
            *pokusy.borrow(),
            [false, true],
            "po TTL nový preklad; známa posledná adresa → kratšie čakanie"
        );
        // TTL 5 s sa predĺži na 60 s, 1 deň sa skráti na 10 min
        let mut kratke = |_: &str, _| -> io::Result<Preklad> { Ok((ip(5), Some(Duration::from_secs(5)))) };
        preloz_ttl(&pamat, &poc, &cas, None, "kratke.test", &mut kratke).unwrap();
        let mut dlhe = |_: &str, _| -> io::Result<Preklad> { Ok((ip(6), Some(Duration::from_secs(86_400)))) };
        preloz_ttl(&pamat, &poc, &cas, None, "dlhe.test", &mut dlhe).unwrap();
        cas.pockaj(Duration::from_secs(59));
        assert!(matches!(zamkni(&pamat).najdi("kratke.test", cas.teraz()), Najdene::Platne(_)));
        cas.pockaj(NAJDLHSIE_TTL);
        assert!(matches!(zamkni(&pamat).najdi("dlhe.test", cas.teraz()), Najdene::Zastarane { .. }));
    }

    /// Dočasný priečinok skúšky (jedinečný v procese aj medzi súbežnými behmi).
    fn priecinok(meno: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("orchidea-h55-{}-{meno}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI bez priečinka pre súbory skúšky")]
    fn spolocna_pamat_proces_a_zapise_proces_b_precita() {
        let pr = priecinok("zapis");
        let cesta = pr.join("sklenik").join("dns");
        // proces A (Domov): preklad zo siete sa zapíše
        let (pamat_a, poc_a, cas) = (Mutex::new(PamatPrekladov::nova()), Pocitadla::nove(), Cas::novy());
        let mut siet = |_: &str, _| -> io::Result<Preklad> { Ok((ip(8), Some(Duration::from_secs(300)))) };
        preloz_ttl(&pamat_a, &poc_a, &cas, Some(&cesta), "IPTV.h55.test.", &mut siet).unwrap();
        let text = std::fs::read_to_string(&cesta).unwrap();
        assert!(text.starts_with("orchidea-dns 1\niptv.h55.test "), "{text}");
        let zaznamy = rozober_spolocnu(&text).unwrap();
        assert_eq!(zaznamy.len(), 1);
        assert_eq!(zaznamy[0].platne_do_ms - zaznamy[0].uspech_ms, 300_000, "TTL zo servera");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(
                std::fs::metadata(&cesta).unwrap().permissions().mode() & 0o777,
                0o600,
                "len pre root"
            );
        }
        let subory: Vec<_> = std::fs::read_dir(cesta.parent().unwrap()).unwrap().collect();
        assert_eq!(subory.len(), 1, "bez dočasných súborov – zápis premenovaním");
        // proces B (prehrávač, prázdna pamäť): adresa zo spoločnej pamäte bez otázky
        let (pamat_b, poc_b) = (Mutex::new(PamatPrekladov::nova()), Pocitadla::nove());
        let mut nikdy = |_: &str, _| -> io::Result<Preklad> { panic!("spoločná pamäť nepoužitá") };
        assert_eq!(
            preloz_ttl(&pamat_b, &poc_b, &cas, Some(&cesta), "iptv.h55.test", &mut nikdy).unwrap(),
            ip(8)
        );
        assert_eq!(
            preloz_ttl(&pamat_b, &poc_b, &cas, Some(&cesta), "iptv.h55.test", &mut nikdy).unwrap(),
            ip(8)
        );
        let s = poc_b.stav();
        assert_eq!((s.dns_spolocne, s.dns_z_pamate), (1, 1), "raz zo súboru, potom z pamäte procesu");
        // druhé meno sa pridá, prvé ostane
        let mut iny = |_: &str, _| -> io::Result<Preklad> { Ok((ip(9), None)) };
        preloz_ttl(&pamat_b, &poc_b, &cas, Some(&cesta), "s3.h55.test", &mut iny).unwrap();
        let mena: Vec<String> =
            precitaj_spolocnu(&cesta).into_iter().map(|z| format!("{} {}", z.meno, z.adresy[0])).collect();
        assert_eq!(mena, ["iptv.h55.test 192.0.2.8", "s3.h55.test 192.0.2.9"]);
        let _ = std::fs::remove_dir_all(&pr);
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI bez priečinka pre súbory skúšky")]
    fn posledna_znama_adresa_zo_spolocnej_pamate() {
        let pr = priecinok("stara");
        let cesta = pr.join("dns");
        // iný proces preložil meno pred 61 s s TTL 60 s – už neplatí, ale je poslednou známou adresou
        let Some(sys) = hodiny_systemu().and_then(|t| t.checked_sub(61_000)) else { return };
        let z = Spolocny {
            meno: "iptv.h55.test".into(),
            uspech_ms: sys,
            platne_do_ms: sys + 60_000,
            adresy: ip(3),
        };
        zapis_spolocnu(&cesta, &[z]).unwrap();
        let (pamat, poc, cas) = (Mutex::new(PamatPrekladov::nova()), Pocitadla::nove(), Cas::novy());
        let pokusy = RefCell::new(Vec::new());
        let mut vypadok = |_: &str, zalozne: bool| -> io::Result<Preklad> {
            pokusy.borrow_mut().push(zalozne);
            Err(eai("Try again"))
        };
        assert_eq!(
            preloz_ttl(&pamat, &poc, &cas, Some(&cesta), "iptv.h55.test", &mut vypadok).unwrap(),
            ip(3)
        );
        assert_eq!(*pokusy.borrow(), [true], "jeden pokus s krátkym čakaním, potom stará adresa");
        assert!(cas.spanky.borrow().is_empty());
        let s = poc.stav();
        assert_eq!((s.dns_zastarane, s.dns_spolocne, s.dns_chyb), (1, 0, 0));
        // neexistujúce meno sa zo spoločnej pamäte vymaže
        cas.pockaj(ZNOVA_PO);
        let mut nxdomain = |_: &str, _| -> io::Result<Preklad> { Err(eai("Name does not resolve")) };
        assert!(preloz_ttl(&pamat, &poc, &cas, Some(&cesta), "iptv.h55.test", &mut nxdomain).is_err());
        assert!(precitaj_spolocnu(&cesta).is_empty());
        let _ = std::fs::remove_dir_all(&pr);
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI bez priečinka pre súbory skúšky")]
    fn poskodena_spolocna_pamat_sa_ignoruje() {
        let pr = priecinok("poskodena");
        let cesta = pr.join("dns");
        std::fs::create_dir_all(&pr).unwrap();
        std::fs::write(&cesta, "orchidea-dns 1\niptv.h55.test 1 2 nie-je-adresa\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&cesta, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let (pamat, poc, cas) = (Mutex::new(PamatPrekladov::nova()), Pocitadla::nove(), Cas::novy());
        let mut pokusov = 0;
        let mut siet = |_: &str, _| -> io::Result<Preklad> {
            pokusov += 1;
            Ok((ip(1), Some(Duration::from_secs(60))))
        };
        assert_eq!(preloz_ttl(&pamat, &poc, &cas, Some(&cesta), "iptv.h55.test", &mut siet).unwrap(), ip(1));
        assert_eq!(pokusov, 1, "poškodený súbor sa nepoužil");
        assert_eq!(precitaj_spolocnu(&cesta).len(), 1, "prepísaný platným");
        #[cfg(unix)]
        {
            // súbor, do ktorého smú písať iní, sa nepoužije
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&cesta, std::fs::Permissions::from_mode(0o666)).unwrap();
            assert!(precitaj_spolocnu(&cesta).is_empty());
        }
        let _ = std::fs::remove_dir_all(&pr);
    }

    #[test]
    fn tvar_spolocnej_pamate() {
        let z = Spolocny {
            meno: "a.h55.test".into(),
            uspech_ms: 1000,
            platne_do_ms: 61_000,
            adresy: vec!["192.0.2.1".parse().unwrap(), "192.0.2.2".parse().unwrap()],
        };
        let t = zostav_spolocnu(std::slice::from_ref(&z));
        assert_eq!(t, "orchidea-dns 1\na.h55.test 1000 61000 192.0.2.1,192.0.2.2\n");
        assert_eq!(rozober_spolocnu(&t), Some(vec![z]));
        assert_eq!(rozober_spolocnu("orchidea-dns 1\n"), Some(Vec::new()));
        for zle in [
            "",
            "orchidea-dns 2\n",
            "orchidea-dns 1\nA.h55.test 1 2 192.0.2.1\n",
            "orchidea-dns 1\nzle meno 1 2 192.0.2.1\n",
            "orchidea-dns 1\na.h55.test 1 2 192.0.2.1 navyse\n",
            "orchidea-dns 1\na.h55.test 5 2 192.0.2.1\n",
            "orchidea-dns 1\na.h55.test 0 600001 192.0.2.1\n",
            "orchidea-dns 1\na.h55.test x 2 192.0.2.1\n",
            "orchidea-dns 1\na.h55.test 1 2 \n",
            "orchidea-dns 1\na.h55.test 1 2 192.0.2.1,\n",
            "orchidea-dns 1\n\n",
        ] {
            assert_eq!(rozober_spolocnu(zle), None, "{zle:?}");
        }
        let privela: String = (0..=NAJVIAC_MIEN).map(|i| format!("m{i}.test 1 2 192.0.2.1\n")).collect();
        assert_eq!(rozober_spolocnu(&format!("orchidea-dns 1\n{privela}")), None);
        assert_eq!(ms_z_uptime("12345.67 54321.00\n"), Some(12_345_670));
        assert_eq!(ms_z_uptime("7 1"), Some(7000));
        assert_eq!(ms_z_uptime("x"), None);
    }
}

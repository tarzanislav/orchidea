//! R264 (F4a): aktualizácia systému v pamäti po sieti – bez napaľovania karty.
//!
//! Vlastník 27. 11. 2026: „chcem túto fázu urýchliť, aby som nemusel stále napaľovať SD karty, je to náročné
//! na čas a môžem sa pomýliť“.
//!
//! **Ako to ide:**
//! 1. Zberač meraní v odpovedi „ok“ ponúkne novšiu verziu (`ok nova=<verzia>`). Krabička ju stiahne po kusoch
//!    (šifrované kľúčom domácnosti), overí veľkosť a odtlačok BLAKE3 každého súboru, zapíše ju na kartu do
//!    `aktualizacia/<verzia>/` a odtlačky overí ešte raz čítaním z karty.
//! 2. Keď meranie dobehne (HOTOVÉ odišlo zberaču), krabička sa reštartuje.
//! 3. **Štartér** – začiatok KLÍČA z karty (systém v pamäti zapísaný Zapisovačom) – pred všetkým ostatným
//!    prečíta `aktualizacia/stav.txt`, overí odtlačky súborov verzie, skopíruje ich do pamäte a spustí nový
//!    KLÍČ (exec, ostáva procesom 1). Strážny časovač mu odovzdá otvorený.
//! 4. Nová verzia je **na skúške**: potvrdí ju až overená odpoveď zberača (nová verzia vie prijať ďalšie
//!    opravy) **a od H328 posudok zdravia** ([`crate::zdravie_verzie`] – hlavná slučka beží, Domov beží a má
//!    obraz; nezdravá verzia sa hneď vráti). Bez potvrdenia do 15 minút sa reštartuje; pád, zamrznutie (strážny
//!    časovač) aj vypnutie počas skúšky sú pokus. Po 2 nepotvrdených pokusoch štartér spustí poslednú potvrdenú
//!    verziu, alebo KLÍČ z karty. Zlyhaná verzia sa už nikdy znova nenainštaluje.
//!
//! **H350 – obraz u používateľa** (`rezim=pouzivatel`, bez zberača): verziu neponúka zberač, ale podpísaný kanál
//! GitHubu ([`crate::aktualizacia_pouzivatel`], [`priprav_z_kanala`]); zápis na kartu, štartér, skúška a návrat sú
//! tie isté. Potvrdenie namiesto odpovede zberača: posudok zdravia ([`potvrdenie_smie`]); reštart do pripravenej
//! verzie len keď sa nepozerá ([`smie_restart_bez_zberaca`]).
//!
//! **H487 (vlastník 28. 12. 11:08: „krabička má byť praktická a hneď používania vhodná, nie aby sme ju strážili ako
//! v bavlnke“):** overenie novej verzie človek nevidí a na nič nečaká:
//! - bez zberača sa verzia potvrdí **hneď po posudku zdravia** (5 min), nie až po 15 min;
//! - **reštart alebo Nainštalovať teraz človekom** počas overenia ho dokončí ([`pred_restartom_cloveka`]): keď Domov
//!   beží bez pádu aspoň 2 min, verzia sa potvrdí, inak sa taký reštart neráta ako pokus;
//! - reštart nepotvrdenej verzie po 15 min **nikdy nepríde uprostred pozerania** ([`restart_skusky_pocka`]);
//! - Domov je iný proces než tento – o potvrdení sa dozvie zo súboru [`SUBOR_OVERENIA`] (dovtedy Stav krabičky písal
//!   „na skúške“ až do reštartu, hoci potvrdenie prebehlo – 02, 27. a 28. 12.).
//!
//! **H356:** verzia z kanála používateľa má [`NAJVIAC_POKUSOV_BEZ_ZBERACA`] (4) pokusy (`najviac=` v `stav.txt`)
//! a štart po vypnutí prúdu sa jej neráta ([`odpust_studeny`] – záznamník pádov); krabičky so zberačom bez zmeny.
//!
//! **H505:** popis balíka od zberača musí mať platný podpis vydavateľa – odkedy ho táto krabička raz sama overila; verzia
//! bez podpisu len čaká ([`podpis`]).
//!
//! KLÍČ z karty sa nikdy neprepíše – je to vždy poistka. Jadro, popis hardvéru a firmvér táto fáza nemení – tie
//! (okrem firmvéru) mení po sieti H33 so skúšobným štartom firmvéru, predvolene vypnuté ([`crate::zavadzanie`]),
//! a na Amlogic (X96, C4) H262 cez náš U-Boot – sada A/B na 2. oddiele ([`crate::jadro_amlogic`]).

pub mod podpis; // H505: podpis vydavateľa na krabičke so zberačom

use crate::linux::hlas;
use crate::{sys, zaznam};
use sklenik_korene::aktualizacia::{self as balik, Balik, POPIS};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Priečinok na karte (koreň oddielu FAT).
pub const PRIECINOK: &str = "aktualizacia";
const STAV: &str = "stav.txt";
/// Premenná prostredia novej verzie: `skuska <verzia> <pokus>` alebo `dobra <verzia>`.
const REZIM: &str = "ORCHIDEA_KLIC";
/// Číslo deskriptora odovzdaného strážneho časovača.
const STRAZCA: &str = "ORCHIDEA_STRAZCA_FD";
/// Verzia KLÍČA z karty (štartéra) – do záznamu.
const KARTA: &str = "ORCHIDEA_KARTA";
const BOD: &str = "/run/karta-aktualizacia";
/// Kam štartér skopíruje nový KLÍČ (`/run` je tmpfs v pamäti).
const KLIC_V_PAMATI: &str = "/run/orchidea-klic";
/// Najviac nepotvrdených štartov jednej verzie (krabičky vlastníka so zberačom).
pub const NAJVIAC_POKUSOV: u32 = 2;
/// **H356 – obraz u používateľa (bez zberača):** najviac nepotvrdených štartov verzie z kanála. U rodiny nikto nič
/// neopraví a prúd sa vypína aj uprostred skúšky – 4 pokusy namiesto 2 (zapíše sa do `stav.txt` pri príprave
/// verzie, takže štartér ho pozná ešte pred prečítaním SKLENIK.TXT).
pub const NAJVIAC_POKUSOV_BEZ_ZBERACA: u32 = 4;
/// **H356:** najviac štartov skúšanej verzie po vypnutí prúdu, ktoré sa nerátajú ako pokus ([`odpust_studeny`]) –
/// poistka, keby záznamník pádov po resete strážnym časovačom vyzeral ako po vypnutí prúdu (aj tak sa verzia
/// spustí najviac `NAJVIAC_POKUSOV_BEZ_ZBERACA + NAJVIAC_STUDENYCH` ráz).
pub const NAJVIAC_STUDENYCH: u32 = 6;
/// Do kedy musí nová verzia dostať overenú odpoveď zberača.
const LEHOTA_POTVRDENIA: Duration = Duration::from_secs(15 * 60);
/// **H487:** ako často sa nepotvrdená verzia po lehote pozrie, či sa už nepozerá (obraz u používateľa).
const ODKLAD_RESTARTU_SKUSKY: Duration = Duration::from_secs(60);
/// **H487:** najdlhší odklad reštartu nepotvrdenej verzie, kým sa pozerá (potom rozhodne štartér).
const NAJDLHSI_ODKLAD_SKUSKY: Duration = Duration::from_secs(24 * 3600);
/// **H487:** verzia potvrdená v tomto behu – píše ju proces 1, číta Domov (iný proces; `/run` je v pamäti).
pub const SUBOR_OVERENIA: &str = "/run/sklenik/aktualizacia-overena";
/// **H350:** obraz u používateľa – krabička bez zberača (aktualizácie z podpísaného kanála GitHubu). Krabičky
/// vlastníka ho nikdy nemajú: všetko, čo od neho závisí, sa pre ne nemení.
static BEZ_ZBERACA: AtomicBool = AtomicBool::new(false);
/// **H350:** obraz u používateľa – práve sa nepozerá (TV v pohotovosti alebo noc 3–5 h, bez filmu a klávesu);
/// len vtedy smie prísť reštart do pripravenej verzie.
static SMIE_RESTART_BEZ_ZBERACA: AtomicBool = AtomicBool::new(false);
/// **H350:** kedy začala skúška tejto verzie (potvrdenie bez zberača až po [`LEHOTA_POTVRDENIA`] behu).
static SKUSKA_OD: Mutex<Option<Instant>> = Mutex::new(None);
/// Do kedy musí hlavná slučka novej verzie prevziať strážny časovač (dovtedy ho kŕmi pomocné vlákno).
const PREVZATIE_STRAZCU: Duration = Duration::from_secs(180);
/// **H302:** ako často sa nečinná krabička opýta zberača na novú verziu – vývojový režim (predvolený, krabičky
/// vlastníka): raz za 10 min (predtým každú minútu, R264); bežný režim (`aktualizacie=bezne`): pri štarte a raz
/// za 12 h.
pub const KONTROLA_VYVOJ: Duration = Duration::from_secs(10 * 60);
pub const KONTROLA_BEZNE: Duration = Duration::from_secs(12 * 3600);
/// **H302:** bežný režim berie ponuku zberača len do 5 min po vlastnej otázke (zberač ponúka pri každom spojení).
const PONUKA_PO_OTAZKE: Duration = Duration::from_secs(5 * 60);
/// H302: bežný režim kontroly (nastavenie `aktualizacie=bezne`).
static BEZNE: AtomicBool = AtomicBool::new(false);
/// H302: kedy sa krabička naposledy sama opýtala na novú verziu.
static POSLEDNA_OTAZKA: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);

/// H302: režim kontroly z nastavenia (raz pri štarte, keď je známe SKLENIK.TXT).
pub fn nastav_kontrolu(bezne: bool) {
    BEZNE.store(bezne, Ordering::Relaxed);
    // H505: stav podpisov z karty ešte pred prvou správou zberaču (chyba karty = skúsi sa pri ponuke)
    let _ = podpis::stav();
}

/// H302: perióda otázky na novú verziu podľa režimu.
pub fn kontrola_ponuky() -> Duration {
    if BEZNE.load(Ordering::Relaxed) { KONTROLA_BEZNE } else { KONTROLA_VYVOJ }
}

/// H302: popis režimu kontroly do denníka.
pub fn popis_kontroly() -> &'static str {
    if BEZNE.load(Ordering::Relaxed) {
        "aktualizácie (H302): bežný režim – kontrola pri štarte a raz za 12 h"
    } else {
        "aktualizácie (H302): vývojový režim – kontrola raz za 10 min"
    }
}

/// H302: krabička sa práve sama opýtala zberača na novú verziu (vlákno zberača).
pub fn otazka_odoslana() {
    *crate::posledna_sanca::zamkni(&POSLEDNA_OTAZKA) = Some(Instant::now());
}

/// H302: smie sa prijať ponuka zberača? Vývojový režim vždy; bežný len krátko po vlastnej otázke.
fn ponuka_vitana(bezne: bool, od_otazky: Option<Duration>) -> bool {
    !bezne || od_otazky.is_some_and(|d| d < PONUKA_PO_OTAZKE)
}
/// **H350:** obraz u používateľa (`rezim=pouzivatel`) – krabička bez zberača. Aktualizácia sa ukladá na spúšťací
/// disk `disk`, meranie sa nerobí (krabička je hneď „nečinná“ pre reštart – ten však stráži
/// [`smie_restart_bez_zberaca`]) a skúšaná verzia sa potvrdí bez odpovede zberača ([`potvrdenie_smie`]).
pub fn rezim_bez_zberaca(disk: Option<String>) {
    BEZ_ZBERACA.store(true, Ordering::SeqCst);
    NECINNA.store(true, Ordering::Relaxed);
    nastav_spustaci(disk);
}

/// **H350:** krabička je v obraze u používateľa (bez zberača).
pub fn bez_zberaca() -> bool {
    BEZ_ZBERACA.load(Ordering::SeqCst)
}

/// **H350:** hlavná slučka hlási, či sa práve nepozerá (obraz u používateľa). Pri prechode na „smie“ sa odložený
/// reštart do pripravenej verzie dokončí.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn smie_restart_bez_zberaca(smie: bool) {
    if !SMIE_RESTART_BEZ_ZBERACA.swap(smie, Ordering::SeqCst) && smie {
        restartuj_ak_mozno();
    }
}

/// **H350:** brána reštartu do pripravenej verzie podľa režimu: so zberačom vždy (rozhodujú ostatné podmienky R264),
/// bez zberača len keď sa nepozerá.
fn restart_brana(bez_zberaca: bool, smie_bez_zberaca: bool) -> bool {
    !bez_zberaca || smie_bez_zberaca
}

/// **H350:** smie sa skúšaná verzia potvrdiť (okrem posudkov zdravia a Hýfy)? So zberačom až po jeho overenej
/// odpovedi (R264); bez zberača hneď, ako ju posudok zdravia uzná (`zdrava`, **H487** – 5 min behu s bežiacim
/// Domovom); kde sa zdravie neposudzuje (32-bitový systém), po [`LEHOTA_POTVRDENIA`] behu skúšky (`beh`).
fn potvrdenie_smie(odpoved_zberaca: bool, bez_zberaca: bool, zdrava: bool, beh: Option<Duration>) -> bool {
    odpoved_zberaca || (bez_zberaca && (zdrava || beh.is_some_and(|b| b >= LEHOTA_POTVRDENIA)))
}

/// **H487:** má reštart nepotvrdenej verzie po lehote ešte počkať? Len v obraze u používateľa, kým sa pozerá alebo
/// krabičku niekto používa (`smie` – [`smie_restart_bez_zberaca`]), najviac [`NAJDLHSI_ODKLAD_SKUSKY`]. Zamrznutú
/// krabičku reštartuje strážny časovač, nezdravú verziu [`vrat_verziu`] – tie nečakajú.
fn restart_skusky_pocka(bez_zberaca: bool, smie: bool, od_zaciatku: Duration) -> bool {
    bez_zberaca && !smie && od_zaciatku < NAJDLHSI_ODKLAD_SKUSKY
}

/// **H487:** čo s overením, keď krabičku reštartuje človek.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PriRestarte {
    /// Domov beží bez pádu dosť dlho a nikto verziu neodmietol – potvrdiť hneď
    Potvrdit,
    /// ešte sa nevie – reštart človekom nie je zlyhanie verzie, pokus sa neráta
    Odpustit,
    /// verziu niekto odmietol alebo Domov padal – bez zmeny (rozhodne štartér)
    Nic,
}

/// [`PriRestarte`] zo stavu: `stabilny` – Domov beží súvisle aspoň 2 min; `pady` – pády Domova od štartu.
fn pri_restarte(stabilny: bool, pady: u32, hyfa: u8, zdravie: u8) -> PriRestarte {
    if hyfa == HYFA_NEZDRAVA || zdravie == ZDRAVIE_NEZDRAVA || pady > 0 {
        PriRestarte::Nic
    } else if stabilny && hyfa != HYFA_POSUDZUJE {
        PriRestarte::Potvrdit
    } else {
        PriRestarte::Odpustit
    }
}

/// Koľko zlyhaných verzií si stav pamätá.
const PAMATAJ_ZLYHANE: usize = 16;

/// Krátka verzia tohto KLÍČA (odtlačok commitu).
pub fn verzia() -> &'static str {
    crate::VERZIA.rsplit(' ').next().unwrap_or(crate::VERZIA)
}

/// Čas zostavenia (čas commitu z CI, 0 = neznámy) – nikdy sa neprejde na starší balík.
pub fn cas() -> u64 {
    option_env!("ORCHIDEA_CAS").and_then(|c| c.trim().parse().ok()).unwrap_or(0)
}

/// Procesor balíka (`aarch64`, `arm`).
pub fn arch() -> &'static str {
    std::env::consts::ARCH
}

/// Odkiaľ beží tento KLÍČ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rezim {
    /// KLÍČ zo systému v pamäti na karte.
    ZKarty,
    /// Potvrdená aktualizácia.
    Potvrdena(String),
    /// Aktualizácia na skúške (pokus 1 alebo 2).
    NaSkuske { verzia: String, pokus: u32 },
}

/// Beží tento KLÍČ ako nová verzia spustená štartérom? (systémové priečinky sú už pripojené)
pub fn spusteny_starterom() -> bool {
    std::env::var_os(REZIM).is_some()
}

pub fn rezim() -> Rezim {
    let t = std::env::var(REZIM).unwrap_or_default();
    let p: Vec<&str> = t.split_whitespace().collect();
    match p[..] {
        ["skuska", v, n] => Rezim::NaSkuske { verzia: v.into(), pokus: n.parse().unwrap_or(1) },
        ["dobra", v] => Rezim::Potvrdena(v.into()),
        _ => Rezim::ZKarty,
    }
}

/// Popis pre záznam a obrazovku.
pub fn popis_rezimu() -> String {
    let karta = std::env::var(KARTA).unwrap_or_else(|_| crate::VERZIA.to_string());
    match rezim() {
        Rezim::ZKarty => format!("KLÍČ z karty ({karta})"),
        Rezim::Potvrdena(v) => format!("aktualizácia {v} (potvrdená) · karta {karta}"),
        Rezim::NaSkuske { verzia, pokus } => {
            let potvrdena = if POTVRDENE.load(Ordering::Relaxed) { ", potvrdená" } else { "" };
            format!("aktualizácia {verzia} na skúške (pokus {pokus}{potvrdena}) · karta {karta}")
        }
    }
}

/// `aktualizacia/stav.txt` na karte.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stav {
    /// Posledná potvrdená verzia.
    pub dobra: Option<String>,
    /// Verzia na skúške.
    pub skusana: Option<String>,
    /// Koľkokrát už štartér skúšanú verziu spustil.
    pub pokusov: u32,
    /// Verzie, ktoré zlyhali (nikdy znova).
    pub zlyhane: Vec<String>,
    /// **H356:** najviac pokusov skúšanej verzie (0 = [`NAJVIAC_POKUSOV`]; verzia z kanála používateľa
    /// [`NAJVIAC_POKUSOV_BEZ_ZBERACA`]). V súbore len keď nie je 0 – stav krabičiek vlastníka sa nemení.
    pub najviac: u32,
    /// **H356:** koľko štartov skúšanej verzie po vypnutí prúdu sa neratalo ako pokus ([`odpust_studeny`]).
    pub studenych: u32,
}

impl Stav {
    pub fn z_textu(t: &str) -> Stav {
        let mut s = Stav::default();
        let verzia = |h: &str| Some(h.trim().to_string()).filter(|v| balik::platna_verzia(v));
        for r in t.lines() {
            match r.split_once('=') {
                Some(("dobra", h)) => s.dobra = verzia(h),
                Some(("skusana", h)) => s.skusana = verzia(h),
                Some(("pokusov", h)) => s.pokusov = h.trim().parse().unwrap_or(NAJVIAC_POKUSOV),
                // H356: poškodená hodnota = predvolené 2 pokusy, odpustené štarty vyčerpané
                Some(("najviac", h)) => s.najviac = h.trim().parse().unwrap_or(0),
                Some(("studenych", h)) => s.studenych = h.trim().parse().unwrap_or(NAJVIAC_STUDENYCH),
                Some(("zlyhane", h)) => {
                    s.zlyhane =
                        h.split_whitespace().filter(|v| balik::platna_verzia(v)).map(String::from).collect()
                }
                _ => {}
            }
        }
        s
    }

    pub fn do_textu(&self) -> String {
        format!(
            "# ORCHIDEA OS – stav aktualizácie (R264). Nemeniť ručne; zmazanie celého priečinka = KLÍČ z karty.\n\
             dobra={}\nskusana={}\npokusov={}\nzlyhane={}\n",
            self.dobra.as_deref().unwrap_or(""),
            self.skusana.as_deref().unwrap_or(""),
            self.pokusov,
            self.zlyhane.join(" ")
        ) + &if self.najviac != 0 || self.studenych != 0 {
            format!("najviac={}\nstudenych={}\n", self.najviac, self.studenych)
        } else {
            String::new()
        }
    }

    /// **H356:** najviac pokusov skúšanej verzie (0 alebo nezmysel → [`NAJVIAC_POKUSOV`]).
    pub fn limit_pokusov(&self) -> u32 {
        match self.najviac {
            0 => NAJVIAC_POKUSOV,
            n => n.min(NAJVIAC_POKUSOV_BEZ_ZBERACA),
        }
    }

    /// **H487:** krabičku uprostred overenia reštartuje človek – pokus sa vráti ako po vypnutí prúdu (rovnaká poistka
    /// [`NAJVIAC_STUDENYCH`], len obraz u používateľa). Vráti `true`, keď sa stav zmenil.
    fn odpust_cloveku(&mut self, v: &str) -> bool {
        let smie = self.skusana.as_deref() == Some(v)
            && self.pokusov > 0
            && self.najviac > NAJVIAC_POKUSOV
            && self.studenych < NAJVIAC_STUDENYCH;
        if smie {
            self.pokusov -= 1;
            self.studenych += 1;
        }
        smie
    }

    /// **H356:** skúška skončila (potvrdená alebo zlyhala) – počty skúšky na nulu.
    fn koniec_skusky(&mut self) {
        self.skusana = None;
        self.pokusov = 0;
        self.najviac = 0;
        self.studenych = 0;
    }

    /// Verzia zlyhala: už sa nespustí ani nenainštaluje.
    pub fn zlyhala(&mut self, v: &str) {
        if self.skusana.as_deref() == Some(v) {
            self.koniec_skusky();
        }
        if self.dobra.as_deref() == Some(v) {
            self.dobra = None;
        }
        if !self.zlyhane.iter().any(|z| z == v) {
            self.zlyhane.push(v.to_string());
        }
        let n = self.zlyhane.len();
        if n > PAMATAJ_ZLYHANE {
            self.zlyhane.drain(..n - PAMATAJ_ZLYHANE);
        }
    }
}

/// Čo spustí štartér.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Volba {
    ZKarty,
    NaSkuske(String, u32),
    Potvrdena(String),
}

/// Rozhodnutie štartéra (zmení stav: pokus sa zapíše pred spustením, vyčerpaná verzia zlyhala).
pub fn rozhodni(s: &mut Stav) -> Volba {
    if let Some(v) = s.skusana.clone() {
        if s.pokusov < s.limit_pokusov() {
            s.pokusov += 1;
            return Volba::NaSkuske(v, s.pokusov);
        }
        s.zlyhala(&v);
    }
    match &s.dobra {
        Some(v) => Volba::Potvrdena(v.clone()),
        None => Volba::ZKarty,
    }
}

/// **H356:** ako skončil predošlý štart – podľa záznamníka pádov (pstore/ramoops, R216). Pamäť záznamníka prežije
/// teplý reštart (strážny časovač, pád jadra, `reboot` – aj reštart skúšky bez potvrdenia), ale nie vypnutie prúdu.
/// X96 a C4 ho majú v popise hardvéru (CI, `ramoops@20000000`); konzola jadra sa doň píše stále, takže po každom
/// teplom reštarte je v ňom aspoň jeden záznam.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PredoslyKoniec {
    /// v záznamníku je niečo z predošlého štartu – teplý reštart (pád, strážny časovač, reštart)
    Teply,
    /// záznamník je zapnutý a prázdny – vypnutie prúdu (alebo prvý štart)
    Studeny,
    /// doska záznamník nemá – nedá sa rozlíšiť (každý štart je pokus)
    Nezname,
}

/// **H356:** záznamník pádov pri štarte (štartér – pred KLÍČOM z karty aj pred novou verziou; nič nemaže).
fn predosly_koniec() -> PredoslyKoniec {
    const KOREN: &str = "/sys/fs/pstore";
    let _ = fs::create_dir_all(KOREN);
    let _ = sys::pripoj("pstore", KOREN, "pstore", sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC);
    let zaznamov = fs::read_dir(KOREN).map(|d| d.flatten().count()).unwrap_or(0);
    predosly_koniec_z(zaznamov, Path::new("/dev/pmsg0").exists())
}

/// [`predosly_koniec`] z počtu záznamov v pstore a z toho, či doska má záznamník (`/dev/pmsg0`).
fn predosly_koniec_z(zaznamov: usize, ma_zaznamnik: bool) -> PredoslyKoniec {
    match (zaznamov, ma_zaznamnik) {
        (1.., _) => PredoslyKoniec::Teply,
        (0, true) => PredoslyKoniec::Studeny,
        (0, false) => PredoslyKoniec::Nezname,
    }
}

/// **H356 – vypnutie prúdu nie je zlyhanie:** v obraze u používateľa (verzia z kanála, [`Stav::najviac`] >
/// [`NAJVIAC_POKUSOV`]) sa pokus skúšanej verzie ráta len pri páde, strážnom časovači, reštarte bez potvrdenia
/// (všetko teplý reštart) alebo zlom posudku zdravia (ten verziu označí za zlyhanú hneď). Keď predošlý štart
/// skúšanej verzie skončil **vypnutím prúdu** (záznamník prázdny), pokus sa vráti – najviac
/// [`NAJVIAC_STUDENYCH`] ráz. Krabičky vlastníka (so zberačom) bez zmeny. Vráti `true`, keď sa pokus vrátil.
pub fn odpust_studeny(s: &mut Stav, koniec: PredoslyKoniec) -> bool {
    if koniec == PredoslyKoniec::Studeny
        && s.skusana.is_some()
        && s.pokusov > 0
        && s.najviac > NAJVIAC_POKUSOV
        && s.studenych < NAJVIAC_STUDENYCH
    {
        s.pokusov -= 1;
        s.studenych += 1;
        return true;
    }
    false
}

/// Kam sa súbor balíka dostane v systéme v pamäti (`None` – nepovolené).
/// Relatívne k `/` – skúšky dajú iný koreň.
fn ciel_v_pamati(cesta: &str) -> Option<PathBuf> {
    if cesta == "init" {
        Some(PathBuf::from(KLIC_V_PAMATI.trim_start_matches('/')))
    } else if balik::bezpecna_cesta(cesta) && cesta.starts_with("usr/") {
        Some(PathBuf::from(cesta))
    } else {
        None
    }
}

/// Je balík pre túto krabičku a smie ísť do pamäte?
fn over_balik(b: &Balik, v: &str) -> Result<(), String> {
    if b.druh != "klic" || b.arch != arch() || b.verzia != v {
        return Err(format!(
            "balík {}-{} {} nie je pre túto krabičku ({} {v})",
            b.druh,
            b.arch,
            b.verzia,
            arch()
        ));
    }
    if b.subor("init").is_none() {
        return Err("balík bez programu KLÍČ (init)".into());
    }
    if let Some(s) = b.subory.iter().find(|s| ciel_v_pamati(&s.cesta).is_none()) {
        return Err(format!("nepovolený súbor v balíku: {}", s.cesta));
    }
    Ok(())
}

fn na_karte(d: &Path, cesta: &str) -> PathBuf {
    cesta.split('/').fold(d.to_path_buf(), |p, k| p.join(k))
}

// ---------------------------------------------------------------- karta

/// Naraz len jedna práca s kartou v tomto module (štartér, sťahovanie, potvrdenie).
static KARTA_ZAMOK: Mutex<()> = Mutex::new(());
/// Disk, z ktorého krabička štartovala (nastavenie SKLENIK.TXT) – sem sa ukladá aktualizácia.
static SPUSTACI: Mutex<Option<String>> = Mutex::new(None);

pub fn nastav_spustaci(disk: Option<String>) {
    {
        let mut s = crate::posledna_sanca::zamkni(&SPUSTACI);
        *s = disk;
    }
    // H328: skúšaná verzia si z karty prečíta, či Domov bežal pred aktualizáciou (základ posudku zdravia)
    nacitaj_stav_pred();
}

/// A18: disk, z ktorého krabička štartovala – skúšobné médiá sú na jeho 2. oddiele.
pub fn spustaci_disk() -> Option<String> {
    crate::posledna_sanca::zamkni(&SPUSTACI).clone()
}

fn pripoj_s(n: &zaznam::Nosic, priznaky: std::ffi::c_ulong) -> Result<(), String> {
    let _ = fs::create_dir_all(BOD);
    crate::kontrola_karty::pripoj_fat(
        &format!("/dev/{}", n.oddiel),
        BOD,
        priznaky | sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | sys::MS_NOATIME,
    )
    .map_err(|e| format!("pripojenie {}: {e}", n.oddiel))
}

fn pripoj(n: &zaznam::Nosic) -> Result<(), String> {
    pripoj_s(n, 0)
}

/// **H510:** odstupy ďalších pokusov o odpojenie [`BOD`] (ms).
const ODPOJENIE_ZNOVA_MS: [u64; 4] = [20, 50, 100, 200];

/// **H510:** odpojí bod cez `bezne`; keď je na chvíľu obsadený (proces, ktorý sa práve spúšťa, drží kópiu otvoreného
/// súboru), skúsi to znova a nakoniec `lenivo` – bod sa uvoľní hneď. Inak by oddiel ostal na bode pripojený a každé
/// ďalšie pripojenie by do reštartu zlyhalo (`EBUSY`). Vráti chybu, pre ktorú sa odpájalo lenivo.
fn odpoj_z(
    bezne: &mut dyn FnMut() -> std::io::Result<()>,
    lenivo: &mut dyn FnMut() -> std::io::Result<()>,
    cakaj: &mut dyn FnMut(Duration),
) -> Option<std::io::Error> {
    for ms in ODPOJENIE_ZNOVA_MS {
        match bezne() {
            Err(e) if e.kind() == std::io::ErrorKind::ResourceBusy => cakaj(Duration::from_millis(ms)),
            // odpojené, alebo nebolo čo odpojiť
            _ => return None,
        }
    }
    let e = bezne().err().filter(|e| e.kind() == std::io::ErrorKind::ResourceBusy)?;
    let _ = lenivo();
    Some(e)
}

/// Má nosič priečinok aktualizácie? Pozrie sa len na čítanie – na cudzí oddiel (napr. vnútorná pamäť TV
/// krabičky) sa nič nezapíše.
fn ma_aktualizaciu(n: &zaznam::Nosic) -> bool {
    ma_subor(n, &Path::new(PRIECINOK).join(STAV))
}

/// Je na nosiči (v koreni oddielu FAT) súbor `cesta`? Len na čítanie.
fn ma_subor(n: &zaznam::Nosic, cesta: &Path) -> bool {
    if pripoj_s(n, sys::MS_RDONLY).is_err() {
        return false;
    }
    let je = Path::new(BOD).join(cesta).exists();
    let _ = sys::odpoj(BOD);
    je
}

fn odpoj() {
    let obsadeny =
        odpoj_z(&mut || sys::odpoj(BOD), &mut || sys::odpoj_s(BOD, true), &mut |d| std::thread::sleep(d));
    if let Some(e) = obsadeny {
        hlas(&format!("aktualizácia (H510): bod karty ostal obsadený ({e}) – odpojený lenivo"));
    }
    sys::zapis_vyrovnavacie();
}

fn citaj_stav(koren: &Path) -> Option<Stav> {
    fs::read_to_string(koren.join(STAV)).ok().map(|t| Stav::z_textu(&t))
}

fn zapis_stav(koren: &Path, s: &Stav) -> std::io::Result<()> {
    fs::create_dir_all(koren)?;
    let novy = koren.join("stav.novy");
    let mut f = fs::File::create(&novy)?;
    f.write_all(s.do_textu().as_bytes())?;
    f.sync_all()?;
    drop(f);
    fs::rename(&novy, koren.join(STAV))?;
    sys::zapis_vyrovnavacie();
    Ok(())
}

/// Súbor nastavenia v koreni 1. oddielu – má ho len disk zapísaný Zapisovačom (FAT nerozlišuje veľkosť písmen).
const NASTAVENIE_NA_KARTE: &str = "sklenik.txt";

/// **H328 (mapa rizík H326, body 1 a 4), H330:** jediný nosič, na ktorý tento modul smie zapisovať – 1. oddiel
/// **disku, z ktorého krabička štartovala**. Predtým sa pri chýbajúcom spúšťacom disku (USB kľúč 02 sa na chvíľu
/// odmlčal – R221) vzal „prvý nosič“ alebo ktorýkoľvek disk s priečinkom `aktualizacia`: aktualizácia, značky
/// reštartu aj súbory Hýfy tak mohli skončiť na USB kľúči s filmami alebo na inom oddiele FAT.
///
/// **Jedna pravda o spúšťacom disku (H330):** rozhoduje spoločná funkcia [`zaznam::nosic_spustaciho`] (H327) –
/// tá istá ako pre záznamy meraní a značky. Navyše oproti pôvodnej vlastnej kontrole H328 stráži **totožnosť
/// zväzku**: keď meno spúšťacieho disku po resete zbernice dostane cudzí USB kľúč, aktualizácia sa naň nezapíše;
/// spúšťací kľúč pod iným menom (`sda` → `sdb`, H189) sa nájde podľa tej istej totožnosti, len keď je jediný.
/// Inak chyba – nič sa nezapíše a volajúci to skúsi neskôr (aktualizácia o 5 min).
fn nosic_spustacieho() -> Result<zaznam::Nosic, String> {
    let spustaci = crate::posledna_sanca::zamkni(&SPUSTACI).clone();
    let Some(disk) = spustaci.as_deref().filter(|d| !d.is_empty()) else {
        return Err("spúšťací disk nie je známy – na iný disk sa nezapisuje (H328)".into());
    };
    zaznam::nosic_spustaciho(Some(disk)).ok_or_else(|| {
        format!("spúšťací disk {disk} práve nie je v systéme – na iný disk sa nezapisuje (H328)")
    })
}

/// Nosič spúšťacieho disku (**H328:** len ten – nikdy „prvý nosič“ ani iný disk s priečinkom aktualizácie),
/// pripojený na [`BOD`]; vráti cestu priečinka aktualizácie. Volajúci drží [`KARTA_ZAMOK`] a nakoniec zavolá
/// [`odpoj`].
fn pripoj_nosic() -> Result<PathBuf, String> {
    let n = nosic_spustacieho()?;
    pripoj(&n)?;
    Ok(Path::new(BOD).join(PRIECINOK))
}

// ---------------------------------------------------------------- štartér

/// Skopíruje overenú verziu `v` z karty (`koren` = priečinok aktualizácie) do pamäte pod koreň `pamat`.
fn do_pamate(koren: &Path, v: &str, pamat: &Path) -> Result<(), String> {
    if !balik::platna_verzia(v) {
        return Err(format!("neplatná verzia {v}"));
    }
    let d = koren.join(v);
    let text = fs::read_to_string(d.join(POPIS)).map_err(|e| format!("{POPIS}: {e}"))?;
    let b = Balik::z_textu(&text)?;
    over_balik(&b, v)?;
    let mut subory = Vec::new();
    for s in &b.subory {
        let data = fs::read(na_karte(&d, &s.cesta)).map_err(|e| format!("{}: {e}", s.cesta))?;
        if data.len() as u64 != s.velkost || balik::odtlacok(&data) != s.odtlacok {
            return Err(format!("{}: na karte nesedí s popisom (poškodená karta?)", s.cesta));
        }
        subory.push((s.cesta.clone(), data));
    }
    for (cesta, data) in subory {
        let ciel = pamat.join(ciel_v_pamati(&cesta).ok_or_else(|| format!("nepovolený súbor {cesta}"))?);
        if let Some(p) = ciel.parent() {
            fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
        let docasny = PathBuf::from(format!("{}.novy", ciel.display()));
        fs::write(&docasny, &data).map_err(|e| format!("{}: {e}", docasny.display()))?;
        let vykonatelny = cesta == "init" || cesta.starts_with("usr/bin/");
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(
            &docasny,
            fs::Permissions::from_mode(if vykonatelny { 0o755 } else { 0o644 }),
        );
        fs::rename(&docasny, &ciel).map_err(|e| format!("{}: {e}", ciel.display()))?;
    }
    Ok(())
}

/// Otvorí strážny časovač (15 s), nakŕmi ho a nechá ho prežiť exec. Vráti číslo deskriptora.
fn odovzdaj_strazcu() -> Option<i32> {
    use std::os::fd::IntoRawFd;
    let mut f = sys::otvor_strazny_casovac(15).ok()?;
    let _ = f.write_all(b"\0");
    let fd = f.into_raw_fd();
    if sys::dedi_pri_exec(fd, true).is_err() {
        prevezmi_fd(fd);
        return None;
    }
    Some(fd)
}

/// Spustí nový KLÍČ z pamäte (exec – ostáva procesom 1). Vráti sa len pri chybe.
fn spusti(rezim: &str) -> std::io::Error {
    use std::os::unix::process::CommandExt;
    let strazca = odovzdaj_strazcu();
    let mut c = std::process::Command::new(KLIC_V_PAMATI);
    c.args(std::env::args_os().skip(1)).env(REZIM, rezim).env(KARTA, crate::VERZIA);
    if let Some(fd) = strazca {
        c.env(STRAZCA, fd.to_string());
    }
    let e = c.exec();
    // exec zlyhal – strážny časovač prevezme tento KLÍČ (inak by ho nik nekŕmil)
    if let Some(fd) = strazca {
        prevezmi_fd(fd);
    }
    e
}

/// **Štartér** (KLÍČ z karty, proces 1, hneď po pripojení /proc, /sys, /dev a /run): ak je na karte overená
/// aktualizácia, spustí ju. Pri akejkoľvek chybe beží ďalej KLÍČ z karty – štart sa nikdy nezastaví.
pub fn startuj() {
    if std::env::var_os(REZIM).is_some() {
        return;
    }
    // poistka: ani nečakaná chyba v štartéri nesmie zastaviť štart (proces 1 by skončil a jadro by stálo)
    if std::panic::catch_unwind(startuj_vnutri).is_err() {
        hlas("aktualizácia (R264): štartér zlyhal – beží KLÍČ z karty");
    }
}

fn startuj_vnutri() {
    let _z = KARTA_ZAMOK.lock();
    // čaká na nosič, z ktorého krabička štartovala (má nastavenie sklenik.txt; FAT nerozlišuje veľkosť písmen):
    // karta sa ohlási do sekundy, USB kľúč X96 o pár sekúnd – najviac 20 s
    let od = Instant::now();
    let nosice = loop {
        let n = zaznam::najdi_nosice(None);
        if n.iter().any(|x| ma_subor(x, Path::new(NASTAVENIE_NA_KARTE)))
            || od.elapsed() >= Duration::from_secs(20)
        {
            break n;
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    // H356: ako skončil predošlý štart (vypnutie prúdu sa v obraze u používateľa nepočíta ako pokus)
    let koniec = predosly_koniec();
    for n in &nosice {
        // H328: aktualizácia sa spúšťa len z disku zapísaného Zapisovačom (má nastavenie) – priečinok
        // `aktualizacia` na cudzom disku (USB kľúč s filmami) štartér nespustí
        if !ma_subor(n, Path::new(NASTAVENIE_NA_KARTE)) || !ma_aktualizaciu(n) || pripoj(n).is_err() {
            continue;
        }
        let koren = Path::new(BOD).join(PRIECINOK);
        let Some((volba, zapis, zlyhanie)) = vyber_verziu(&koren, Path::new("/"), koniec, &mut |t| hlas(&t))
        else {
            odpoj();
            continue;
        };
        odpoj();
        match (volba, zapis) {
            (Some((rezim, _)), Err(e)) if rezim.starts_with("skuska") => {
                // pokus sa nedá zaznamenať – skúšaná verzia by sa po páde spúšťala dookola
                hlas(&format!("aktualizácia (R264): stav sa nedá zapísať ({e}) – beží KLÍČ z karty"));
            }
            (Some((rezim, popis)), _) => {
                hlas(&format!("aktualizácia (R264): spúšťam {popis} ({})", n.oddiel));
                let e = spusti(&rezim);
                hlas(&format!("aktualizácia (R264): nový KLÍČ sa nespustil ({e}) – beží KLÍČ z karty"));
            }
            (None, Err(e)) => hlas(&format!("aktualizácia (R264): stav sa nedá zapísať ({e})")),
            (None, Ok(())) => {
                if zlyhanie {
                    hlas("aktualizácia (R264): beží KLÍČ z karty (aktualizácia zlyhala)");
                }
            }
        }
        return;
    }
}

/// Jadro štartéra bez pripájania (skúšky ho volajú s dočasnými priečinkami): prečíta stav v `koren`,
/// rozhodne, overí a skopíruje verziu do pamäte pod `pamat` a zapíše stav (pokus pred spustením).
/// Vráti (režim a popis na spustenie, výsledok zápisu stavu, niečo zlyhalo) alebo `None` bez stavu.
#[allow(clippy::type_complexity)]
fn vyber_verziu(
    koren: &Path,
    pamat: &Path,
    koniec: PredoslyKoniec,
    hlas: &mut dyn FnMut(String),
) -> Option<(Option<(String, String)>, std::io::Result<()>, bool)> {
    let mut stav = citaj_stav(koren)?;
    let povodny = stav.clone();
    if odpust_studeny(&mut stav, koniec) {
        hlas(format!(
            "aktualizácia (H356): predošlý štart verzie {} skončil vypnutím prúdu – pokus sa neráta ({} z {}, \
             odpustené {} z {NAJVIAC_STUDENYCH})",
            stav.skusana.as_deref().unwrap_or("?"),
            stav.pokusov,
            stav.limit_pokusov(),
            stav.studenych
        ));
    }
    let mut zlyhanie = false;
    let volba = loop {
        match rozhodni(&mut stav) {
            Volba::ZKarty => break None,
            Volba::NaSkuske(v, p) => match do_pamate(koren, &v, pamat) {
                Ok(()) => {
                    break Some((
                        format!("skuska {v} {p}"),
                        // H356: počet pokusov pozná len štartér (stav.txt) – 2 so zberačom, 4 bez neho
                        format!("aktualizácia {v} na skúške, pokus {p} z {}", stav.limit_pokusov()),
                    ));
                }
                Err(e) => {
                    hlas(format!("aktualizácia (R264): verzia {v} sa nedá spustiť – {e}"));
                    stav.zlyhala(&v);
                    zlyhanie = true;
                }
            },
            Volba::Potvrdena(v) => match do_pamate(koren, &v, pamat) {
                Ok(()) => break Some((format!("dobra {v}"), format!("aktualizácia {v} (potvrdená)"))),
                Err(e) => {
                    hlas(format!("aktualizácia (R264): potvrdená verzia {v} sa nedá spustiť – {e}"));
                    stav.dobra = None;
                    zlyhanie = true;
                }
            },
        }
    };
    if stav.zlyhane.len() > povodny.zlyhane.len() {
        zlyhanie = true;
    }
    let zapis = if stav != povodny { zapis_stav(koren, &stav) } else { Ok(()) };
    Some((volba, zapis, zlyhanie))
}

// ---------------------------------------------------------------- strážny časovač

static PREVZATY: Mutex<Option<fs::File>> = Mutex::new(None);

/// Nová verzia hneď po štarte: prevezme strážny časovač od štartéra a kŕmi ho pomocným vláknom, kým ho
/// neprevezme hlavná slučka (najviac [`PREVZATIE_STRAZCU`] – zamrznutá nová verzia dosku reštartuje).
pub fn prevezmi_strazcu() {
    if let Some(fd) = std::env::var(STRAZCA).ok().and_then(|t| t.trim().parse().ok()) {
        prevezmi_fd(fd);
    }
}

fn prevezmi_fd(fd: i32) {
    let Some(f) = sys::zdedeny_subor(fd) else { return };
    // programy, ktoré KLÍČ spúšťa (meranie HEVC), ho nezdedia
    let _ = sys::dedi_pri_exec(fd, false);
    {
        let mut g = crate::posledna_sanca::zamkni(&PREVZATY);
        *g = Some(f);
    }
    let _ = std::thread::Builder::new().name("strazca-start".into()).spawn(|| {
        let od = Instant::now();
        loop {
            std::thread::sleep(Duration::from_secs(4));
            let mut g = crate::posledna_sanca::zamkni(&PREVZATY);
            let Some(f) = g.as_mut() else { return };
            if od.elapsed() >= PREVZATIE_STRAZCU {
                hlas("aktualizácia (R264): hlavná slučka KLÍČA nezačala do 3 minút – strážny časovač dosku reštartuje");
                return;
            }
            let _ = f.write_all(b"\0");
        }
    });
}

/// Strážny časovač pre hlavnú slučku: prevzatý od štartéra, inak nový (R99).
pub fn strazny_casovac(sekund: i32) -> std::io::Result<fs::File> {
    if let Some(f) = crate::posledna_sanca::zamkni(&PREVZATY).take() {
        let _ = sys::nastav_strazny_casovac(&f, sekund);
        return Ok(f);
    }
    sys::otvor_strazny_casovac(sekund)
}

// ---------------------------------------------------------------- skúška a potvrdenie

static POTVRDENE: AtomicBool = AtomicBool::new(false);
/// A18: potvrdenie skúšanej verzie je zapísané na karte (až potom smie krabička sťahovať médiá).
static POTVRDENE_NA_KARTE: AtomicBool = AtomicBool::new(false);

/// Skúšaná verzia je potvrdená na karte: príznak pre tento proces a [`SUBOR_OVERENIA`] pre Domov.
fn oznam_potvrdenie(verzia: &str) {
    POTVRDENE_NA_KARTE.store(true, Ordering::Relaxed);
    let _ = fs::create_dir_all("/run/sklenik");
    if let Err(e) = fs::write(SUBOR_OVERENIA, format!("{verzia}\n")) {
        hlas(&format!("aktualizácia (H487): potvrdenie sa Domovu neoznámilo – {e}"));
    }
}

/// **H487:** patrí text [`SUBOR_OVERENIA`] verzii `verzia`?
fn overena_z_textu(t: &str, verzia: &str) -> bool {
    !verzia.is_empty() && t.trim() == verzia
}

/// **H487:** režim pre obrazovku (Domov – iný proces): `rezim()` je zo štartu, potvrdenie z tohto behu pridá
/// [`SUBOR_OVERENIA`]. Čítať pri každej obnove údajov, nie raz pri otvorení obrazovky.
pub fn rezim_pre_obrazovku() -> Rezim {
    match rezim() {
        Rezim::NaSkuske { verzia, .. }
            if fs::read_to_string(SUBOR_OVERENIA).is_ok_and(|t| overena_z_textu(&t, &verzia)) =>
        {
            Rezim::Potvrdena(verzia)
        }
        r => r,
    }
}

/// Nová verzia na skúške: lehota na potvrdenie (overená odpoveď zberača).
pub fn zacni_skusku() {
    let Rezim::NaSkuske { verzia, pokus } = rezim() else { return };
    // H350: začiatok skúšky (bez posudku zdravia ju obraz u používateľa potvrdí po 15 min behu)
    *crate::posledna_sanca::zamkni(&SKUSKA_OD) = Some(Instant::now());
    // H328: potvrdenie počká na posudok zdravia (hlavná slučka ho dá do 10 min; len 64-bitový Linux má Domov)
    if cfg!(target_pointer_width = "64") && crate::zdravie_verzie::ZAPNUTY {
        ZDRAVIE.store(ZDRAVIE_POSUDZUJE, Ordering::SeqCst);
    }
    hlas(&format!(
        "aktualizácia (R264): verzia {verzia} na skúške (pokus {pokus}) – potvrdí ju odpoveď \
         zberača a posudok zdravia (H328) do 15 min"
    ));
    let _ = std::thread::Builder::new().name("skuska-verzie".into()).spawn(move || {
        let od = Instant::now();
        std::thread::sleep(LEHOTA_POTVRDENIA);
        let mut ohlasene = false;
        loop {
            // H350: bez zberača potvrdí verziu posudok zdravia (hotový do 10 min), inak 15 min behu – teraz
            let bez_zberaca = BEZ_ZBERACA.load(Ordering::SeqCst);
            if bez_zberaca {
                skus_potvrdit();
            }
            // H487: kým sa pozerá, reštart nepotvrdenej verzie počká
            let smie = SMIE_RESTART_BEZ_ZBERACA.load(Ordering::SeqCst);
            if POTVRDENE.load(Ordering::Relaxed) || !restart_skusky_pocka(bez_zberaca, smie, od.elapsed()) {
                break;
            }
            if !std::mem::replace(&mut ohlasene, true) {
                hlas("aktualizácia (H487): verzia ešte nie je potvrdená, krabička sa používa – reštart počká");
            }
            std::thread::sleep(ODKLAD_RESTARTU_SKUSKY);
        }
        if !POTVRDENE.load(Ordering::Relaxed) {
            hlas(&format!(
                "aktualizácia (R264): verzia {verzia} sa do 15 min nepotvrdila (zberač neodpovedal alebo chýba \
                 posudok zdravia) – reštart (štartér ju skúsi znova alebo vráti predošlú)"
            ));
            // H405 (24. 12.): čierna skrinka pred reštartom (ako riadený reštart H196) – chyby od posledného zápisu sa nestratia
            crate::cierna_skrinka::zapis_hned();
            std::thread::sleep(Duration::from_secs(2));
            // H396: s poistkou (strážny časovač 3 s, sysrq) – nie 15 s čakania na hardvér
            let _ = crate::strazca_zivota::restartuj("skuska_verzie");
        }
    });
}

// ---------------------------------------------------------------- H317: servis aktualizácií Hýfou

/// **H317:** Hýfa odkladá reštart do pripravenej verzie (nie je chladný čas – `crate::hyfa_aktualizacia`).
static HYFA_ODKLAD: AtomicBool = AtomicBool::new(false);
/// **H317:** posudok zdravia skúšanej verzie Hýfou: 0 = neposudzuje (Hýfa vypnutá – správanie R264 bez zmeny),
/// 1 = posudzuje, 2 = zdravá (potvrdí ju odpoveď zberača ako doteraz), 3 = nezdravá.
static HYFA_SKUSKA: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// Posudok Hýfy: posudzuje (potvrdenie počká).
pub const HYFA_POSUDZUJE: u8 = 1;
/// Posudok Hýfy: nezdravá (návrat k predošlej verzii).
pub const HYFA_NEZDRAVA: u8 = 3;

/// **H317:** Hýfa odkladá (`true`) alebo už neodkladá reštart do novej verzie; pri uvoľnení sa reštart skúsi hneď.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn hyfa_odklad(odlozit: bool) {
    if HYFA_ODKLAD.swap(odlozit, Ordering::SeqCst) && !odlozit {
        restartuj_ak_mozno();
    }
}

/// **H317:** posudok zdravia skúšanej verzie od Hýfy. Nezdravá a ešte nepotvrdená verzia sa hneď označí ako
/// zlyhaná (už sa nespustí) a krabička sa reštartuje – štartér spustí poslednú potvrdenú verziu, inak KLÍČ z karty.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn hyfa_posudok(stav: u8, dovod: &str) {
    let predtym = HYFA_SKUSKA.swap(stav, Ordering::SeqCst);
    let Rezim::NaSkuske { verzia, .. } = rezim() else { return };
    if stav != HYFA_NEZDRAVA {
        // H328: Hýfa uznala verziu zdravou (alebo prestala posudzovať) – potvrdenie nečaká na ďalšiu odpoveď zberača
        skus_potvrdit();
        return;
    }
    if predtym == HYFA_NEZDRAVA || POTVRDENE.load(Ordering::Relaxed) {
        return;
    }
    crate::zber::hlasenie(&format!(
        "HYFA rozhodnutie co=navrat_verzie preco={dovod} udaje=verzia:{verzia} vysledok=vykonane"
    ));
    vrat_verziu(verzia, dovod.to_string(), "H317");
}

/// Skúšaná verzia `verzia` nie je zdravá: označí sa ako zlyhaná (už sa nespustí ani nenainštaluje) a krabička sa
/// reštartuje – štartér spustí poslednú potvrdenú verziu, inak KLÍČ z karty. `kto` = kto rozhodol (H317 Hýfa,
/// H328 posudok zdravia). Riadok zberaču obsahuje „nie je zdravá“ – postupné nasadenie podľa neho verziu zastaví.
fn vrat_verziu(verzia: String, dovod: String, kto: &'static str) {
    let t = format!("aktualizácia {verzia} nie je zdravá: {dovod} – návrat k predošlej verzii ({kto})");
    hlas(&format!("aktualizácia (R264, {kto}): {t}"));
    crate::zber::hlasenie(&t);
    let _ = std::thread::Builder::new().name("navrat-verzie".into()).spawn(move || {
        if let Err(e) = oznac_zlyhanu(&verzia) {
            hlas(&format!(
                "aktualizácia ({kto}): verzia {verzia} sa nedá označiť ako zlyhaná – {e} ({dovod})"
            ));
        }
        // H405 (24. 12.): čierna skrinka pred reštartom (ako riadený reštart H196) – chyby od posledného zápisu sa nestratia
        crate::cierna_skrinka::zapis_hned();
        // hlásenie odíde pred reštartom (najviac 3 s)
        let od = Instant::now();
        while !crate::zber::rad_prazdny() && od.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = crate::strazca_zivota::restartuj("navrat_verzie");
    });
}

// ---------------------------------------------------------------- H328: posudok zdravia skúšanej verzie

/// **H328:** posudok zdravia skúšanej verzie ([`crate::zdravie_verzie`]): 0 = neposudzuje sa (potvrdí odpoveď
/// zberača ako pred H328 – 32-bitový systém, vypnutý posudok), 1 = posudzuje sa (potvrdenie počká), 2 = zdravá,
/// 3 = nezdravá.
static ZDRAVIE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
const ZDRAVIE_POSUDZUJE: u8 = 1;
const ZDRAVIE_ZDRAVA: u8 = 2;
const ZDRAVIE_NEZDRAVA: u8 = 3;
/// **H328:** dôkazy zdravia do riadku potvrdenia.
static ZDRAVIE_UDAJE: Mutex<String> = Mutex::new(String::new());
/// **H328:** zberač tejto skúšanej verzii už overene odpovedal (potvrdenie smie prísť aj mimo jeho odpovede).
static ODPOVED_ZBERACA: AtomicBool = AtomicBool::new(false);

/// **H328:** súbor v priečinku aktualizácie so stavom krabičky tesne pred reštartom do novej verzie – posudok
/// zdravia porovnáva „po“ s „pred“ (Domov, ktorý nebežal už pred aktualizáciou, nie je chybou novej verzie:
/// televízor odpojený, krabička bez obrazovky). Štartér aj staršie verzie súbor ignorujú.
const SUBOR_PRED: &str = "pred.txt";
/// **H328:** Domov práve beží súvisle aspoň [`crate::zdravie_verzie::DOMOV_STABILNE_S`] (hlási hlavná slučka).
static DOMOV_STABILNY: AtomicBool = AtomicBool::new(false);
/// **H328:** bežal Domov pred aktualizáciou na túto verziu? 0 = nevie sa (súbor chýba, patrí inej verzii, karta sa
/// nedala prečítať), 1 = bežal, 2 = nebežal.
static DOMOV_PRED: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// **H487:** pády Domova od štartu (hlási hlavná slučka) – reštart človekom počas overenia.
static DOMOV_PADY: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// **H328:** hlavná slučka hlási, či Domov práve beží súvisle (stav „pred“ pre najbližšiu aktualizáciu) a koľkokrát
/// od štartu spadol (H487).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn domov_stabilny(bezi: bool, pady: u32) {
    DOMOV_STABILNY.store(bezi, Ordering::Relaxed);
    DOMOV_PADY.store(pady, Ordering::Relaxed);
}

/// **H328:** Domov pred aktualizáciou na skúšanú verziu preukázateľne bežal – len vtedy ho posudok zdravia vyžaduje.
/// **H482 (audit Fable):** aj pri tichom štarte – proces Domova beží aj v pohotovosti (H470 ho tu vynechával, takže
/// sa každá verzia po tichom reštarte potvrdila a návrat na predošlú verziu nemohol prísť); pri tichom štarte sa
/// namiesto HDMI vyžaduje len beh procesu (`zdravie_verzie::Vstup::tichy`).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn domov_bezal_pred() -> bool {
    DOMOV_PRED.load(Ordering::Relaxed) == 1
}

fn text_pred(verzia: &str, domov: bool) -> String {
    format!(
        "# ORCHIDEA OS – stav pred reštartom do novej verzie (H328, posudok zdravia).\nverzia={verzia}\ndomov={}\n",
        u8::from(domov)
    )
}

/// Stav „pred“ zo súboru, ak patrí verzii `verzia`: `Some(true)` – Domov bežal.
fn z_textu_pred(t: &str, verzia: &str) -> Option<bool> {
    let pole = |k: &str| t.lines().find_map(|r| r.trim().strip_prefix(k)?.strip_prefix('='));
    (pole("verzia") == Some(verzia)).then_some(())?;
    match pole("domov") {
        Some("1") => Some(true),
        Some("0") => Some(false),
        _ => None,
    }
}

/// **H328:** pred reštartom do verzie `v` zapíše stav „pred“ na spúšťací disk (keď sa nepodarí, posudok Domov
/// nevyžaduje – nič sa nevracia naslepo). **H470:** pri vypnutom obraze aj značku tichého štartu
/// ([`crate::tichy_start`] – nová verzia nabehne v pohotovosti bez zapnutia televízora); vráti ju.
fn zapis_stav_pred(v: &str) -> Option<crate::tichy_start::Znacka> {
    let tichy = crate::tichy_start::pred_restartom();
    let _z = KARTA_ZAMOK.lock();
    let Ok(koren) = pripoj_nosic() else { return None };
    let text =
        text_pred(v, DOMOV_STABILNY.load(Ordering::Relaxed)) + &crate::tichy_start::riadky_znacky(tichy);
    let r = fs::File::create(koren.join(SUBOR_PRED)).and_then(|mut f| {
        f.write_all(text.as_bytes())?;
        f.sync_all()
    });
    odpoj();
    r.ok().and(tichy)
}

/// Pole `verzia=` súboru „pred“ (pre ktorú verziu bol zapísaný).
fn verzia_pred(t: &str) -> Option<&str> {
    t.lines().find_map(|r| r.trim().strip_prefix("verzia")?.strip_prefix('=')).filter(|v| !v.is_empty())
}

/// **H482:** súbor „pred“ bez značky tichého štartu (len keď v ňom je – inak sa nič nepíše).
fn zmaz_znacku(koren: &Path, t: &str) {
    if crate::tichy_start::znacka_z_textu(t).is_none() {
        return;
    }
    let _ = fs::File::create(koren.join(SUBOR_PRED)).and_then(|mut f| {
        f.write_all(crate::tichy_start::bez_znacky(t).as_bytes())?;
        f.sync_all()
    });
}

/// **H328:** skúšaná verzia prečíta stav „pred“ zo spúšťacieho disku (vo vlastnom vlákne – karta nezdrží štart).
/// **H470:** v tom istom čítaní značka tichého štartu – odovzdá ju [`crate::tichy_start::rozhodnute`] (aj keď súbor
/// nie je – televízor potom nečaká). **H482 (audit Fable):** skúšaná verzia značku nemaže (každý jej štart do
/// potvrdenia je tichý – zmaže ju [`potvrd`]); štart potvrdenej verzie alebo KLÍČA z karty značku prečíta tiež – keď
/// súbor patrí inej verzii (návrat na predošlú verziu po neúspešnej skúške), štart je tichý – a zmaže ju
/// ([`crate::tichy_start::po_starte`]).
fn nacitaj_stav_pred() {
    let (skusana, bezi) = match rezim() {
        Rezim::NaSkuske { verzia, .. } => (Some(verzia), None),
        Rezim::Potvrdena(v) => (None, Some(v)),
        Rezim::ZKarty => (None, None),
    };
    if spustaci_disk().is_none() {
        let _ = crate::tichy_start::rozhodnute(None);
        return;
    }
    let vlakno = std::thread::Builder::new().name("zdravie-pred".into()).spawn(move || {
        let _z = KARTA_ZAMOK.lock();
        let Ok(koren) = pripoj_nosic() else {
            let _ = crate::tichy_start::rozhodnute(None);
            return;
        };
        let t = fs::read_to_string(koren.join(SUBOR_PRED)).ok();
        let (tichy, zmazat) = crate::tichy_start::po_starte(
            skusana.as_deref(),
            bezi.as_deref(),
            t.as_deref().and_then(verzia_pred),
            t.as_deref().and_then(crate::tichy_start::znacka_z_textu),
        );
        if let (true, Some(t)) = (zmazat, &t) {
            zmaz_znacku(&koren, t);
        }
        odpoj();
        if let Some(r) = crate::tichy_start::rozhodnute(tichy) {
            hlas(&r);
            if skusana.is_none() {
                hlas("aktualizácia (H482): štart po návrate na predošlú verziu je tichý – televízor sa nezapína");
            }
        }
        let Some(verzia) = skusana else { return };
        let stav = t.and_then(|t| z_textu_pred(&t, &verzia));
        DOMOV_PRED.store(stav.map_or(0, |d| if d { 1 } else { 2 }), Ordering::Relaxed);
        hlas(&format!(
            "aktualizácia (H328): pred aktualizáciou na {verzia} Domov {} – posudok zdravia ho {}",
            match stav {
                Some(true) => "bežal",
                Some(false) => "nebežal",
                None => "(nevie sa)",
            },
            if stav == Some(true) { "vyžaduje" } else { "nevyžaduje" }
        ));
    });
    if vlakno.is_err() {
        let _ = crate::tichy_start::rozhodnute(None);
    }
}

/// **H328:** hlavná slučka má posudzovať zdravie skúšanej verzie (na skúške, ešte nerozhodnuté).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn zdravie_sa_posudzuje() -> bool {
    ZDRAVIE.load(Ordering::SeqCst) == ZDRAVIE_POSUDZUJE && na_skuske_nepotvrdena()
}

/// **H328:** výsledok posudku zdravia skúšanej verzie z hlavnej slučky. Zdravá: potvrdí sa hneď, ak zberač už
/// odpovedal (inak pri jeho najbližšej odpovedi). Nezdravá: návrat k predošlej verzii ([`vrat_verziu`]).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn zdravie_posudok(p: crate::zdravie_verzie::Posudok) {
    let Rezim::NaSkuske { verzia, .. } = rezim() else { return };
    if ZDRAVIE.load(Ordering::SeqCst) != ZDRAVIE_POSUDZUJE || POTVRDENE.load(Ordering::Relaxed) {
        return;
    }
    match p {
        crate::zdravie_verzie::Posudok::Zdrava(udaje) => {
            hlas(&format!("aktualizácia (R264, H328): verzia {verzia} je zdravá ({udaje})"));
            *crate::posledna_sanca::zamkni(&ZDRAVIE_UDAJE) = udaje;
            ZDRAVIE.store(ZDRAVIE_ZDRAVA, Ordering::SeqCst);
            skus_potvrdit();
        }
        crate::zdravie_verzie::Posudok::Nezdrava(dovod) => {
            ZDRAVIE.store(ZDRAVIE_NEZDRAVA, Ordering::SeqCst);
            vrat_verziu(verzia, dovod, "H328");
        }
    }
}

/// **H328:** potvrdí skúšanú verziu, keď sú splnené všetky podmienky: zberač overene odpovedal, posudok zdravia
/// (H328) aj Hýfa (H317) verziu neposudzujú ani neodmietli. Volá sa po odpovedi zberača a po každom posudku.
fn skus_potvrdit() {
    let Rezim::NaSkuske { verzia, .. } = rezim() else { return };
    let (hyfa, zdravie) = (HYFA_SKUSKA.load(Ordering::SeqCst), ZDRAVIE.load(Ordering::SeqCst));
    let bez_zberaca = BEZ_ZBERACA.load(Ordering::SeqCst);
    let beh = crate::posledna_sanca::zamkni(&SKUSKA_OD).map(|t| t.elapsed());
    let zdrava = zdravie == ZDRAVIE_ZDRAVA;
    if !potvrdenie_smie(ODPOVED_ZBERACA.load(Ordering::SeqCst), bez_zberaca, zdrava, beh)
        || !smie_sa_potvrdit(hyfa, zdravie)
        || POTVRDENE.swap(true, Ordering::Relaxed)
    {
        return;
    }
    let _ =
        std::thread::Builder::new().name("potvrdenie".into()).spawn(move || match potvrd_vytrvalo(&verzia) {
            Ok(()) => {
                oznam_potvrdenie(&verzia);
                let udaje = crate::posledna_sanca::zamkni(&ZDRAVIE_UDAJE).clone();
                let zdravie = if udaje.is_empty() { String::new() } else { format!("; zdravá: {udaje}") };
                let preco = if bez_zberaca { "bez zberača (H350, H487)" } else { "zberač odpovedá" };
                hlas(&format!("aktualizácia (R264): verzia {verzia} potvrdená – {preco}{zdravie}"));
                crate::zber::hlasenie(&format!(
                    "aktualizácia {verzia} potvrdená (beží, zberač odpovedá{zdravie})"
                ));
            }
            Err(e) => {
                hlas(&format!("aktualizácia (R264): potvrdenie verzie {verzia} sa nedá zapísať – {e}"));
                crate::zber::hlasenie(&format!(
                    "aktualizácia {verzia}: potvrdenie sa nedá zapísať na kartu – {e} (H510)"
                ));
            }
        });
}

/// **H510:** odstupy ďalších pokusov o zápis potvrdenia (s); posledný sa opakuje.
const POTVRDENIE_ZNOVA_S: [u64; 5] = [2, 10, 30, 60, 300];
/// **H510:** najviac pokusov o zápis potvrdenia (≈ 1 h).
const POTVRDENIE_POKUSOV: usize = 16;

/// **H510 (05 RPi 400, 1. 1. 2027):** [`potvrd`] s opakovaním. Jediný neúspešný zápis doteraz znamenal, že sa verzia
/// do reštartu nepotvrdí a nikto sa to nedozvie – prvý neúspech ide zberaču.
fn potvrd_vytrvalo(verzia: &str) -> Result<(), String> {
    opakuj_potvrdenie(&mut || potvrd(verzia), &mut |n, e| {
        if n == 0 {
            crate::zber::hlasenie(&format!(
                "aktualizácia {verzia}: zápis potvrdenia na kartu sa nepodaril ({e}) – skúša sa znova (H510)"
            ));
        }
        hlas(&format!("aktualizácia (H510): zápis potvrdenia, pokus {} – {e}", n + 1));
        std::thread::sleep(Duration::from_secs(POTVRDENIE_ZNOVA_S[n.min(POTVRDENIE_ZNOVA_S.len() - 1)]));
    })
}

/// Jadro [`potvrd_vytrvalo`]: `po_chybe` dostane poradie neúspešného pokusu a dôvod a počká.
fn opakuj_potvrdenie(
    potvrd: &mut dyn FnMut() -> Result<(), String>,
    po_chybe: &mut dyn FnMut(usize, &str),
) -> Result<(), String> {
    for n in 0..POTVRDENIE_POKUSOV - 1 {
        match potvrd() {
            Ok(()) => return Ok(()),
            Err(e) => po_chybe(n, &e),
        }
    }
    potvrd()
}

/// **H487:** krabičku reštartuje človek (Reštartovať alebo Nainštalovať teraz) a verzia sa ešte overuje – overenie sa
/// dokončí teraz, aby človek nemusel čakať ani krabičku strážiť ([`pri_restarte`]). Volať pred zápisom novej verzie
/// a pred zámkami karty. Krabičky so zberačom bez zmeny.
fn pred_restartom_cloveka() {
    let Rezim::NaSkuske { verzia, .. } = rezim() else { return };
    if !BEZ_ZBERACA.load(Ordering::SeqCst) || POTVRDENE.load(Ordering::Relaxed) {
        return;
    }
    let co = pri_restarte(
        DOMOV_STABILNY.load(Ordering::Relaxed),
        DOMOV_PADY.load(Ordering::Relaxed),
        HYFA_SKUSKA.load(Ordering::SeqCst),
        ZDRAVIE.load(Ordering::SeqCst),
    );
    let vysledok = match co {
        PriRestarte::Nic => return,
        PriRestarte::Potvrdit => {
            if POTVRDENE.swap(true, Ordering::Relaxed) {
                return;
            }
            potvrd(&verzia).map(|()| {
                oznam_potvrdenie(&verzia);
                "potvrdená – Domov beží, krabičku reštartuje človek"
            })
        }
        PriRestarte::Odpustit => {
            odpust_restart(&verzia).map(|()| "sa ešte overuje – reštart človekom sa neráta ako pokus")
        }
    };
    match vysledok {
        Ok(t) => hlas(&format!("aktualizácia (H487): verzia {verzia} {t}")),
        Err(e) => hlas(&format!("aktualizácia (H487): stav verzie {verzia} sa nedá zapísať – {e}")),
    }
}

/// **H487:** [`Stav::odpust_cloveku`] na karte.
fn odpust_restart(v: &str) -> Result<(), String> {
    let _z = KARTA_ZAMOK.lock();
    let koren = pripoj_nosic()?;
    let r = citaj_stav(&koren).ok_or_else(|| "stav aktualizácie chýba".to_string()).and_then(|mut s| {
        if s.odpust_cloveku(v) { zapis_stav(&koren, &s).map_err(|e| e.to_string()) } else { Ok(()) }
    });
    odpoj();
    r
}

/// **H328:** smie sa verzia potvrdiť pri posudku Hýfy `hyfa` a posudku zdravia `zdravie`? Kým niektorý posudzuje
/// alebo verziu odmietol, nie.
fn smie_sa_potvrdit(hyfa: u8, zdravie: u8) -> bool {
    hyfa != HYFA_POSUDZUJE
        && hyfa != HYFA_NEZDRAVA
        && zdravie != ZDRAVIE_POSUDZUJE
        && zdravie != ZDRAVIE_NEZDRAVA
}

/// **H317:** pri štarte (nastavenie známe, pred prvou odpoveďou zberača): Hýfa je zapnutá a verzia je na skúške –
/// potvrdenie počká na jej posudok. **Poistka:** keď Hýfa do 12 min neposúdi, rozhoduje zberač ako doteraz.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn hyfa_zacni_posudok() {
    if !matches!(rezim(), Rezim::NaSkuske { .. }) {
        return;
    }
    HYFA_SKUSKA.store(HYFA_POSUDZUJE, Ordering::SeqCst);
    let _ = std::thread::Builder::new().name("posudok-hyfy".into()).spawn(|| {
        std::thread::sleep(Duration::from_secs(12 * 60));
        if HYFA_SKUSKA.compare_exchange(HYFA_POSUDZUJE, 0, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
            hlas("aktualizácia (H317): Hýfa verziu do 12 min neposúdila – potvrdí ju zberač ako doteraz (R264)");
            skus_potvrdit();
        }
    });
}

/// **H317:** skúšaná verzia (R264) ešte nie je potvrdená.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn na_skuske_nepotvrdena() -> bool {
    matches!(rezim(), Rezim::NaSkuske { .. }) && !POTVRDENE.load(Ordering::Relaxed)
}

/// **H317:** skúšaná verzia zlyhala – zapíše sa do stavu (štartér ju už nespustí).
fn oznac_zlyhanu(v: &str) -> Result<(), String> {
    let _z = KARTA_ZAMOK.lock();
    let koren = pripoj_nosic()?;
    let r = (|| {
        let mut s = citaj_stav(&koren).ok_or("stav aktualizácie chýba")?;
        if s.skusana.as_deref() != Some(v) {
            return Ok(());
        }
        s.zlyhala(v);
        zapis_stav(&koren, &s).map_err(|e| e.to_string())
    })();
    odpoj();
    r
}

/// Overená odpoveď zberača: potvrdí skúšanú verziu (H328: ak je už posúdená ako zdravá – [`skus_potvrdit`])
/// a spracuje ponuku `nova=<verzia>`.
pub fn po_odpovedi(odpoved: &str) {
    // H317, H328: kým Hýfa alebo posudok zdravia verziu posudzujú (alebo ju uznali nezdravou), potvrdenie počká
    if matches!(rezim(), Rezim::NaSkuske { .. }) {
        ODPOVED_ZBERACA.store(true, Ordering::SeqCst);
        skus_potvrdit();
    }
    if let Some(v) = odpoved.split_whitespace().find_map(|w| w.strip_prefix("nova=")) {
        ponuka(v);
    }
    // A18: skúšobné médiá – až po ponuke (aktualizácia má vždy prednosť; smu_media() ich pustí, len keď sa nič
    // nesťahuje ani nečaká)
    crate::media::po_odpovedi_zberaca();
    // H33: zavádzacie súbory RPi po sieti (tryboot) – potvrdenie skúšanej sady, kontrola balíka, reštart do sady
    crate::zavadzanie::po_odpovedi();
    // H262: jadro Amlogic po sieti (X96, C4) – potvrdenie nového jadra, kontrola balíka, reštart do skúšky
    crate::jadro_amlogic::po_odpovedi();
}

/// A18: smie krabička práve teraz sťahovať skúšobné médiá? Len nečinná (meranie dobehlo), s potvrdenou verziou
/// (potvrdenie zapísané na karte), keď sa nesťahuje ani nečaká aktualizácia, nebeží hybrid a nechystá sa reštart.
/// Sťahovanie médií sa pýta pred každým kusom – médiá nikdy nezdržia aktualizáciu, potvrdenie ani meranie.
pub fn smu_media() -> bool {
    NECINNA.load(Ordering::Relaxed)
        && !zaneprazdnena()
        && !STAHUJE.load(Ordering::Relaxed)
        && !RESTART.load(Ordering::SeqCst)
        && crate::posledna_sanca::zamkni(&PRIPRAVENA).is_none()
        && match rezim() {
            Rezim::NaSkuske { .. } => POTVRDENE_NA_KARTE.load(Ordering::Relaxed),
            Rezim::Potvrdena(_) | Rezim::ZKarty => true,
        }
}

/// H33: vyhradí reštart pre skúšobný štart zavádzacích súborov (tryboot) – len za rovnakých podmienok ako sťahovanie
/// médií ([`smu_media`]), keď zberač má všetky záznamy a človek nepoužíva Domov (H44: rovnaký odklad ako reštart
/// R264 – [`pouzivatel_aktivny`]). `true` = vyhradený: hybrid ani film sa už nespustia ([`hybrid_bezi`]), reštart do
/// novej verzie R264 nepríde.
pub fn vyhrad_restart() -> bool {
    smu_media()
        && !POUZIVATEL.load(Ordering::SeqCst)
        && crate::zber::rad_prazdny()
        && !RESTART.swap(true, Ordering::SeqCst)
}

/// H44: používa sa krabička práve teraz – hybrid alebo film (R410, A18) alebo človek pri Domove? Vtedy sa
/// nereštartuje: ani do skúšobného štartu (tryboot), ani návratom zo skúšanej sady (H33).
pub fn pouziva_sa() -> bool {
    zaneprazdnena() || POUZIVATEL.load(Ordering::SeqCst)
}

/// H33: vyhradený reštart sa nekoná (skúšobný štart sa nedal pripraviť).
pub fn zrus_vyhradeny_restart() {
    RESTART.store(false, Ordering::SeqCst);
}

fn potvrd(v: &str) -> Result<(), String> {
    let _z = KARTA_ZAMOK.lock();
    let koren = pripoj_nosic()?;
    let r = (|| {
        let mut s = citaj_stav(&koren).ok_or("stav aktualizácie chýba")?;
        if s.skusana.as_deref() != Some(v) {
            return Ok(());
        }
        if let Some(stara) = s.dobra.replace(v.to_string())
            && stara != v
        {
            let _ = fs::remove_dir_all(koren.join(&stara));
        }
        s.koniec_skusky();
        zapis_stav(&koren, &s).map_err(|e| e.to_string())?;
        // H482: značka tichého štartu platí do potvrdenia – ďalší štart potvrdenej verzie je bežný
        if let Ok(t) = fs::read_to_string(koren.join(SUBOR_PRED)) {
            zmaz_znacku(&koren, &t);
        }
        Ok(())
    })();
    odpoj();
    r
}

// ---------------------------------------------------------------- sťahovanie a reštart

static STAHUJE: AtomicBool = AtomicBool::new(false);
static PRIPRAVENA: Mutex<Option<String>> = Mutex::new(None);
static ODMIETNUTE: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Meranie dobehlo (HOTOVÉ) – krabička smie reštartovať do novej verzie a pýta sa na ponuky.
static NECINNA: AtomicBool = AtomicBool::new(false);
static RESTART: AtomicBool = AtomicBool::new(false);
/// Vlákno F (R410): beží hybridný obraz – krabička sa na ponuky nepýta, nesťahuje ani nereštartuje.
static HYBRID: AtomicBool = AtomicBool::new(false);
/// **H318:** beží klon karty (otázka na TV, overenie alebo kopírovanie disku) – krabička sa na ponuky nepýta,
/// nesťahuje ani nereštartuje (ako pri hybride, R410), aby sa počas kopírovania nemenil 1. oddiel.
static KLON: AtomicBool = AtomicBool::new(false);

/// Hybrid (R410) alebo klon karty (H318) – aktualizácia čaká.
fn zaneprazdnena() -> bool {
    HYBRID.load(Ordering::SeqCst) || KLON.load(Ordering::SeqCst)
}

/// **H318:** začiatok (`true`) a koniec klonu karty. Po konci sa odložený reštart dokončí.
pub fn klon_bezi(bezi: bool) {
    let predtym = KLON.swap(bezi, Ordering::SeqCst);
    if predtym && !bezi {
        restartuj_ak_mozno();
    }
}

/// **H318:** sťahuje sa alebo je vyhradený reštart – klon sa teraz neponúkne (zapisuje sa 1. oddiel karty).
pub fn zapisuje_alebo_restartuje() -> bool {
    STAHUJE.load(Ordering::Relaxed) || RESTART.load(Ordering::SeqCst)
}

/// A (6. 12. 2026, skúška na 02 X96): človek práve používa Domov (film v Domove alebo kláves za posledných 10 min) –
/// reštart do pripravenej verzie počká, kým krabička nebude nečinná (aktualizácia sa stiahne a pripraví ako doteraz).
static POUZIVATEL: AtomicBool = AtomicBool::new(false);

/// A (6. 12. 2026): človek používa Domov (`true`) alebo už nie (`false`). Pri prechode na nečinnosť sa odložený
/// reštart do pripravenej verzie dokončí.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // Domov je len na 64-bitovom Linuxe
pub fn pouzivatel_aktivny(aktivny: bool) {
    let predtym = POUZIVATEL.swap(aktivny, Ordering::SeqCst);
    if predtym && !aktivny {
        restartuj_ak_mozno();
    }
}

/// A (6. 12. 2026): je človek pri Domove aktívny? Film v Domove vždy, inak kláves za posledných 10 minút.
/// H51: `domov` = Domov je obrazovkou krabičky (`domov=ano` na TV) – nie „proces Domova práve beží“: medzi
/// koncom a novým spustením Domova (obnova poistkou H43, pád, odovzdanie hybridu) sa nesmie reštartovať, keď
/// človek pred chvíľou stlačil kláves (05 RPi 400, 6. 12. 16:39:50).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // Domov je len na 64-bitovom Linuxe
pub fn je_pouzivatel_aktivny(domov: bool, prehrava: bool, necinnost: Duration) -> bool {
    prehrava || (domov && necinnost < NECINNOST_PRED_RESTARTOM)
}

/// Po koľkých minútach bez klávesu je človek pri Domove nečinný (reštart do pripravenej verzie smie prísť).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // Domov je len na 64-bitovom Linuxe
const NECINNOST_PRED_RESTARTOM: Duration = Duration::from_secs(600);

/// Vlákno F (R410): začiatok (`true`) a koniec (`false`) hybridného obrazu. Pri začiatku `false` = hybrid sa nesmie
/// spustiť – reštart do novej verzie už beží. Po konci sa odložený reštart dokončí.
pub fn hybrid_bezi(bezi: bool) -> bool {
    HYBRID.store(bezi, Ordering::SeqCst);
    if bezi && RESTART.load(Ordering::SeqCst) {
        HYBRID.store(false, Ordering::SeqCst);
        return false;
    }
    if !bezi {
        restartuj_ak_mozno();
    }
    true
}

/// A (3. 12. 2026, 03 RPi 3 B+ kovový chladič): verzie, ktoré sa nezmestili na kartu – do reštartu sa už neskúšajú
/// (karta sa nezaťažuje každých 5 minút; po reštarte, napr. po uvoľnení miesta, jeden nový pokus).
static NEZMESTI_SA: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Miesto na karte, ktoré musí po zápise aktualizácie ostať voľné (záznamy merania na tom istom oddiele).
const REZERVA_KARTY: u64 = 4 << 20;

/// Prečo sa aktualizácia nestiahla alebo nezapísala.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Chyba {
    /// Na karte nie je miesto: treba / voľných (bajty; voľných `None` = nezistené).
    Miesto {
        treba: u64,
        volne: Option<u64>,
    },
    /// H505: balík nemá povinný podpis, podpis neplatí alebo je balík starší ako už prijatý.
    Podpis(String),
    Ina(String),
}

impl From<String> for Chyba {
    fn from(e: String) -> Chyba {
        Chyba::Ina(e)
    }
}

impl std::fmt::Display for Chyba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mb = |b: u64| b as f64 / 1_048_576.0;
        match self {
            Chyba::Miesto { treba, volne: Some(v) } => {
                write!(f, "treba {:.1} MB, voľných {:.1} MB", mb(*treba), mb(*v))
            }
            Chyba::Miesto { treba, volne: None } => {
                write!(f, "treba {:.1} MB, karta je plná", mb(*treba))
            }
            Chyba::Podpis(e) | Chyba::Ina(e) => f.write_str(e),
        }
    }
}

/// Posledná chyba sťahovania alebo zápisu (verzia, kedy, o koľko znova) – tú istú verziu skúsi znova až po
/// [`ZNOVA_PO_CHYBE`], po prechodnej chybe spojenia po [`ZNOVA_PO_SIETI`].
static ZLYHANIE: std::sync::Mutex<Option<(String, Instant, Duration)>> = std::sync::Mutex::new(None);
const ZNOVA_PO_CHYBE: std::time::Duration = std::time::Duration::from_secs(5 * 60);
/// A (4. 12. 2026): server zberača sa práve reštartoval do novej verzie (3. 12. 22:28, 4. 12. 00:00 – „os error 11“
/// u krabičiek, ktoré práve sťahovali) – stačí skúsiť o minútu.
const ZNOVA_PO_SIETI: std::time::Duration = std::time::Duration::from_secs(60);

/// Prechodná chyba spojenia so zberačom (server sa reštartuje, sieť sa práve budí) – nie chyba balíka ani karty.
fn prechodna_chyba(e: &str) -> bool {
    ["os error 11)", "os error 104)", "os error 110)", "os error 111)", "os error 113)"]
        .iter()
        .any(|k| e.contains(k))
}

/// Má sa krabička sama pýtať zberača na novú verziu? (po meraní, a nová verzia hneď po štarte)
pub fn pytat_sa() -> bool {
    pytat_sa_z(
        zaneprazdnena(),
        NECINNA.load(Ordering::Relaxed),
        matches!(rezim(), Rezim::NaSkuske { .. }),
        POTVRDENE.load(Ordering::Relaxed),
    )
}

/// [`pytat_sa`] zo stavu: `hybrid` beží, `meranie_hotove` (HOTOVÉ), verzia `na_skuske`, už `potvrdena`. H67: nová
/// verzia na skúške sa ozve zberaču hneď – potvrdenie nečaká na meranie (na krabičke s Domovom až pri nečinnosti).
fn pytat_sa_z(hybrid: bool, meranie_hotove: bool, na_skuske: bool, potvrdena: bool) -> bool {
    !hybrid && (meranie_hotove || (na_skuske && !potvrdena))
}

/// Zberač ponúka verziu `v` – stiahne ju vo vlastnom vlákne (raz naraz), až keď meranie dobehlo (sťahovanie
/// a zápis na kartu nesmú ovplyvniť meranie; po HOTOVÉ sa krabička na ponuku opýta sama).
pub fn ponuka(v: &str) {
    // R410: počas hybridného obrazu nič – zberač ponúkne znova po jeho konci
    if zaneprazdnena() {
        return;
    }
    let bezi = match rezim() {
        Rezim::NaSkuske { verzia, .. } | Rezim::Potvrdena(verzia) => verzia,
        Rezim::ZKarty => String::new(),
    };
    if !balik::platna_verzia(v) || v == verzia() || v == bezi {
        return;
    }
    // H302: bežný režim – len odpoveď na vlastnú otázku (pri štarte a raz za 12 h), nie ponuka pri každom spojení
    let od_otazky = crate::posledna_sanca::zamkni(&POSLEDNA_OTAZKA).map(|t| t.elapsed());
    if !ponuka_vitana(BEZNE.load(Ordering::Relaxed), od_otazky) {
        return;
    }
    // H505: verzia čaká na podpis – ticho, Hýfa ani meranie na ňu nečakajú
    if podpis::caka(v) {
        return;
    }
    // H334: ponuku si zapamätať ešte pred meraním – Hýfa podľa nej uvoľní krabičku (nečinnosť pre meranie aj reštart)
    *crate::posledna_sanca::zamkni(&PONUKNUTA) = Some((v.to_string(), Instant::now()));
    if !NECINNA.load(Ordering::Relaxed) {
        return;
    }
    // po chybe tú istú verziu skúsi znova až o 5 min (zberač ju ponúka pri každom spojení – X96 29. 11. 20:34:
    // hlásenie „skúsi sa znova o 5 min“ chodilo každú minútu)
    if crate::posledna_sanca::zamkni(&ZLYHANIE)
        .as_ref()
        .is_some_and(|(x, kedy, po)| x == v && kedy.elapsed() < *po)
    {
        return;
    }
    if crate::posledna_sanca::zamkni(&PRIPRAVENA).as_deref() == Some(v)
        || crate::posledna_sanca::zamkni(&ODMIETNUTE).iter().any(|x| x == v)
        || crate::posledna_sanca::zamkni(&NEZMESTI_SA).iter().any(|x| x == v)
        || STAHUJE.swap(true, Ordering::Relaxed)
    {
        return;
    }
    let v = v.to_string();
    // R267: sieť ostane zobudená hneď od ponuky (nie až od začiatku sťahovania) – inak medzitým zaspí
    crate::zber::prenos_aktualizacie(true);
    let vlakno = std::thread::Builder::new().name("aktualizacia".into()).spawn(move || {
        let _ = sys::nizka_priorita();
        let t = Instant::now();
        let r = podpis::stiahni_a_uloz(&v);
        crate::zber::prenos_aktualizacie(false);
        STAHUJE.store(false, Ordering::Relaxed);
        match r {
            Ok(true) => {
                {
                    let mut p = crate::posledna_sanca::zamkni(&PRIPRAVENA);
                    *p = Some(v.clone());
                }
                let kedy = if NECINNA.load(Ordering::Relaxed) { "hneď" } else { "po skončení merania" };
                hlas(&format!(
                    "aktualizácia (R264): verzia {v} stiahnutá a overená na karte ({:.0} s) – reštart {kedy}",
                    t.elapsed().as_secs_f64()
                ));
                crate::zber::hlasenie(&format!("aktualizácia {v} pripravená na karte – reštart {kedy}"));
                restartuj_ak_mozno();
            }
            Ok(false) => {
                {
                    let mut o = crate::posledna_sanca::zamkni(&ODMIETNUTE);
                    o.push(v.clone());
                }
                hlas(&format!("aktualizácia (R264): verzia {v} predtým zlyhala – nenainštaluje sa"));
                crate::zber::hlasenie(&format!(
                    "aktualizácia {v} odmietnutá – na tejto krabičke predtým zlyhala"
                ));
            }
            Err(e @ Chyba::Miesto { .. }) => {
                {
                    let mut n = crate::posledna_sanca::zamkni(&NEZMESTI_SA);
                    n.push(v.clone());
                }
                hlas(&format!("aktualizácia (R264): verzia {v} sa nezmestí na kartu ({e}) – znova až po reštarte"));
                crate::zber::hlasenie(&format!(
                    "aktualizácia {v} sa nezmestí na kartu: {e} – napoly zapísané súbory zmazané, znova až po reštarte"
                ));
            }
            // H505: nie je to zlyhanie – verzia počká na podpis vlastníka (riadok raz, ďalší pokus o 30 min)
            Err(Chyba::Podpis(e)) => {
                *crate::posledna_sanca::zamkni(&PONUKNUTA) = None;
                if podpis::cakaj(&v, &e) {
                    hlas(&format!("aktualizácia (H505): verzia {v} čaká na podpis – {e}; ostáva terajšia"));
                    crate::zber::hlasenie(&format!("verzia {v} čaká na podpis – {e}; ostáva terajšia (H505)"));
                }
            }
            Err(e) => {
                let e = e.to_string();
                let (po, kedy) =
                    if prechodna_chyba(&e) { (ZNOVA_PO_SIETI, "o 1 min") } else { (ZNOVA_PO_CHYBE, "o 5 min") };
                {
                    let mut z = crate::posledna_sanca::zamkni(&ZLYHANIE);
                    *z = Some((v.clone(), Instant::now(), po));
                }
                hlas(&format!("aktualizácia (R264): verzia {v} – {e} (skúsi sa znova {kedy})"));
                crate::zber::hlasenie(&format!("aktualizácia {v} zlyhala: {e} (skúsi sa znova {kedy})"));
            }
        }
    });
    if vlakno.is_err() {
        crate::zber::prenos_aktualizacie(false);
        STAHUJE.store(false, Ordering::Relaxed);
    }
}

/// Verziu `v` stiahne `stiahni` (zberač R264 alebo kanál H350) a uloží ju na kartu ako skúšanú. `Ok(false)` – verzia
/// predtým zlyhala (nič sa nesťahuje).
fn stiahni_a_uloz_z(
    v: &str,
    stiahni: &mut dyn FnMut() -> Result<balik::Stiahnuty, Chyba>,
) -> Result<bool, Chyba> {
    stiahni_a_uloz_na(v, stiahni, &mut pripoj_nosic, &mut odpoj)
}

/// [`stiahni_a_uloz_z`] s nosičom od volajúceho: `pripoj` pripojí nosič a vráti priečinok aktualizácie, `odpoj` ho
/// odpojí. V KLÍČI je to vždy spúšťací disk ([`pripoj_nosic`], [`odpoj`]); skúšky celej cesty kanála
/// (`priprav_z_kanala_do`) dajú dočasný priečinok – sťahovanie, overenie balíka aj zápis sú tie isté.
fn stiahni_a_uloz_na(
    v: &str,
    stiahni: &mut dyn FnMut() -> Result<balik::Stiahnuty, Chyba>,
    pripoj: &mut dyn FnMut() -> Result<PathBuf, String>,
    odpoj: &mut dyn FnMut(),
) -> Result<bool, Chyba> {
    match stiahni_overene_na(v, stiahni, pripoj, odpoj)? {
        Stiahnute::Zlyhala => Ok(false),
        Stiahnute::UzNaKarte => Ok(true),
        Stiahnute::Nove(st) => uloz_na(&st, pripoj, odpoj).map(|()| true),
    }
}

/// **H470:** výsledok sťahovania bez zápisu ([`stiahni_overene_na`]).
enum Stiahnute {
    /// verzia tu predtým zlyhala – nič sa nesťahovalo
    Zlyhala,
    /// verzia už je na karte ako skúšaná – nič sa nesťahovalo
    UzNaKarte,
    /// stiahnutá a overená (BLAKE3 súborov, obsah balíka), zatiaľ len v pamäti
    Nove(balik::Stiahnuty),
}

/// **H470:** prvá polovica [`stiahni_a_uloz_na`] – stav karty sa len prečíta (zlyhaná verzia sa nesťahuje, skúšaná
/// už je), verzia sa stiahne a overí; na kartu sa nič nepíše.
fn stiahni_overene_na(
    v: &str,
    stiahni: &mut dyn FnMut() -> Result<balik::Stiahnuty, Chyba>,
    pripoj: &mut dyn FnMut() -> Result<PathBuf, String>,
    odpoj: &mut dyn FnMut(),
) -> Result<Stiahnute, Chyba> {
    {
        let _z = KARTA_ZAMOK.lock();
        let koren = pripoj()?;
        let stav = citaj_stav(&koren).unwrap_or_default();
        odpoj();
        if stav.zlyhane.iter().any(|z| z == v) {
            return Ok(Stiahnute::Zlyhala);
        }
        if stav.skusana.as_deref() == Some(v) {
            return Ok(Stiahnute::UzNaKarte);
        }
    }
    let st = stiahni()?;
    over_balik(&st.balik, v)?;
    Ok(Stiahnute::Nove(st))
}

/// **H470:** druhá polovica [`stiahni_a_uloz_na`] – zápis overenej verzie na kartu ako skúšanej ([`uloz`]).
fn uloz_na(
    st: &balik::Stiahnuty,
    pripoj: &mut dyn FnMut() -> Result<PathBuf, String>,
    odpoj: &mut dyn FnMut(),
) -> Result<(), Chyba> {
    let _z = KARTA_ZAMOK.lock();
    let koren = pripoj()?;
    let r = uloz(&koren, st);
    odpoj();
    r
}

/// **H350:** verzia `v` z podpísaného kanála obrazu u používateľa ([`crate::aktualizacia_pouzivatel`]): `stiahni`
/// ju stiahne a overí (podpis stavu a BLAKE3 súborov) – volá sa len vtedy, keď verzia na tejto krabičke predtým
/// nezlyhala. Zápis na kartu ako skúšaná verzia je ten istý ako pri zberači (R264, H328: len spúšťací disk);
/// reštart príde, keď sa nepozerá. `Ok(true)` – pripravená, `Ok(false)` – predtým zlyhala (nikdy znova). Volá sa
/// vo vlákne kanála (synchrónne).
pub fn priprav_z_kanala(
    v: &str,
    stiahni: &mut dyn FnMut() -> Result<balik::Stiahnuty, String>,
) -> Result<bool, String> {
    if !BEZ_ZBERACA.load(Ordering::SeqCst) {
        return Err("kanál používateľa len v obraze u používateľa (bez zberača)".into());
    }
    if zaneprazdnena() {
        return Err("beží hybrid alebo klon karty – skúsi sa neskôr".into());
    }
    if crate::posledna_sanca::zamkni(&PRIPRAVENA).as_deref() == Some(v) {
        return Ok(true);
    }
    if STAHUJE.swap(true, Ordering::Relaxed) {
        return Err("práve sa sťahuje iná verzia".into());
    }
    let t = Instant::now();
    let r = stiahni_a_uloz_z(v, &mut || stiahni().map_err(Chyba::Ina));
    STAHUJE.store(false, Ordering::Relaxed);
    match r {
        Ok(true) => {
            *crate::posledna_sanca::zamkni(&PRIPRAVENA) = Some(v.to_string());
            hlas(&format!(
                "aktualizácia (H350): verzia {v} z kanála overená a na karte ({:.0} s) – reštart, keď sa nepozerá",
                t.elapsed().as_secs_f64()
            ));
            restartuj_ak_mozno();
            Ok(true)
        }
        Ok(false) => {
            crate::posledna_sanca::zamkni(&ODMIETNUTE).push(v.to_string());
            Ok(false)
        }
        Err(e @ Chyba::Miesto { .. }) => {
            crate::posledna_sanca::zamkni(&NEZMESTI_SA).push(v.to_string());
            Err(text_chyby_kanala(v, &e))
        }
        Err(e) => Err(text_chyby_kanala(v, &e)),
    }
}

/// Text chyby prípravy verzie z kanála pre [`crate::aktualizacia_pouzivatel::kolo`] – podľa neho kolo rozlíši
/// odmietnutie (súbor alebo balík nesedí) od chyby siete alebo karty (skúsi sa o hodinu).
fn text_chyby_kanala(v: &str, e: &Chyba) -> String {
    match e {
        Chyba::Miesto { .. } => format!("verzia {v} sa nezmestí na kartu ({e})"),
        e => e.to_string(),
    }
}

/// **H470 (vlastník 27. 12.: „ak je update, nech to skontroluje hneď pri štartovaní a hneď nech to sťahuje
/// v pozadí“):** verzia z kanála stiahnutá a overená, ktorá ešte nie je na kľúči – drží sa **v pamäti RAM** (balík
/// má desiatky MB, X96 má 2–4 GB) do najbližšej bezpečnej chvíle zápisu na 1. oddiel kľúča
/// ([`crate::aktualizacia_pouzivatel::hned`]). Po vypnutí prúdu sa stratí a po štarte sa stiahne znova (kontrola je
/// hneď po štarte); zapísaná verzia prežije každý reštart (stav karty – štartér ju spustí na skúšku).
static V_PAMATI: Mutex<Option<balik::Stiahnuty>> = Mutex::new(None);

/// **H470:** verzia v pamäti, ktorá čaká na zápis (`None` – žiadna).
pub fn v_pamati() -> Option<String> {
    crate::posledna_sanca::zamkni(&V_PAMATI).as_ref().map(|s| s.balik.verzia.clone())
}

/// **H470:** verzia pripravená na kľúči, ktorá čaká na reštart (`None` – žiadna).
pub fn pripravena() -> Option<String> {
    crate::posledna_sanca::zamkni(&PRIPRAVENA).clone()
}

/// **H470:** ako [`priprav_z_kanala`], ale verzia sa po stiahnutí a overení **nezapisuje** – ostane v pamäti
/// ([`V_PAMATI`]), kým [`zapis_z_pamate`]. `Ok(true)` – v pamäti (alebo už na kľúči), `Ok(false)` – predtým zlyhala.
/// Tá istá verzia sa druhý raz nesťahuje.
pub fn stiahni_do_pamate(
    v: &str,
    stiahni: &mut dyn FnMut() -> Result<balik::Stiahnuty, String>,
) -> Result<bool, String> {
    if !BEZ_ZBERACA.load(Ordering::SeqCst) {
        return Err("kanál používateľa len v obraze u používateľa (bez zberača)".into());
    }
    if zaneprazdnena() {
        return Err("beží hybrid alebo klon karty – skúsi sa neskôr".into());
    }
    if crate::posledna_sanca::zamkni(&PRIPRAVENA).as_deref() == Some(v) || v_pamati().as_deref() == Some(v) {
        return Ok(true);
    }
    if crate::posledna_sanca::zamkni(&NEZMESTI_SA).iter().any(|x| x == v) {
        return Err(format!("verzia {v} sa nezmestí na kartu – znova až po reštarte"));
    }
    if STAHUJE.swap(true, Ordering::Relaxed) {
        return Err("práve sa sťahuje iná verzia".into());
    }
    let r = stiahni_overene_na(v, &mut || stiahni().map_err(Chyba::Ina), &mut pripoj_nosic, &mut odpoj);
    STAHUJE.store(false, Ordering::Relaxed);
    match r {
        Ok(Stiahnute::Nove(st)) => {
            *crate::posledna_sanca::zamkni(&V_PAMATI) = Some(st);
            Ok(true)
        }
        Ok(Stiahnute::UzNaKarte) => {
            *crate::posledna_sanca::zamkni(&PRIPRAVENA) = Some(v.to_string());
            restartuj_ak_mozno();
            Ok(true)
        }
        Ok(Stiahnute::Zlyhala) => {
            crate::posledna_sanca::zamkni(&ODMIETNUTE).push(v.to_string());
            Ok(false)
        }
        Err(e) => Err(text_chyby_kanala(v, &e)),
    }
}

/// **H482:** prečo sa verzia z pamäte nezapísala na kľúč ([`zapis_z_pamate`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChybaZapisu {
    /// beží hybrid alebo klon karty – verzia ostala v pamäti, nič sa neskúšalo (nie je to chyba zápisu)
    Zaneprazdnena,
    /// verzia sa nezmestí na kľúč – zahodená (znova až po reštarte)
    Nezmesti(String),
    /// chyba karty pri zápise – verzia ostala v pamäti
    Karta(String),
}

impl std::fmt::Display for ChybaZapisu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChybaZapisu::Zaneprazdnena => f.write_str("beží hybrid alebo klon karty – skúsi sa neskôr"),
            ChybaZapisu::Nezmesti(e) | ChybaZapisu::Karta(e) => f.write_str(e),
        }
    }
}

/// **H470:** zapíše verziu z pamäte na kľúč ako skúšanú (ten istý zápis ako [`priprav_z_kanala`]) a reštart príde,
/// keď sa nepozerá. `Ok(None)` – v pamäti nič nie je; `Ok(Some(v))` – zapísaná. Pri chybe karty verzia ostane
/// v pamäti (o ďalšom pokuse rozhoduje odstup `hned::OdstupZapisu` – H482), keď sa nezmestí, zahodí sa (ako pri
/// zberači – až po reštarte). **H482 (audit Fable):** počas hybridu alebo klonu karty sa nezapisuje (ako
/// [`priprav_z_kanala`] a [`stiahni_do_pamate`]) – verzia ostane v pamäti.
pub fn zapis_z_pamate() -> Result<Option<String>, ChybaZapisu> {
    if zaneprazdnena() {
        return Err(ChybaZapisu::Zaneprazdnena);
    }
    let Some(st) = crate::posledna_sanca::zamkni(&V_PAMATI).take() else { return Ok(None) };
    let v = st.balik.verzia.clone();
    let t = Instant::now();
    match uloz_na(&st, &mut pripoj_nosic, &mut odpoj) {
        Ok(()) => {
            *crate::posledna_sanca::zamkni(&PRIPRAVENA) = Some(v.clone());
            hlas(&format!(
                "aktualizácia (H470): verzia {v} z pamäte zapísaná na kľúč ({:.0} s) – reštart, keď sa nepozerá",
                t.elapsed().as_secs_f64()
            ));
            restartuj_ak_mozno();
            Ok(Some(v))
        }
        Err(e @ Chyba::Miesto { .. }) => {
            crate::posledna_sanca::zamkni(&NEZMESTI_SA).push(v.clone());
            Err(ChybaZapisu::Nezmesti(text_chyby_kanala(&v, &e)))
        }
        Err(e) => {
            let mut p = crate::posledna_sanca::zamkni(&V_PAMATI);
            if p.is_none() {
                *p = Some(st);
            }
            Err(ChybaZapisu::Karta(text_chyby_kanala(&v, &e)))
        }
    }
}

/// **H482:** smie sa práve zapisovať z pamäte (nebeží hybrid ani klon karty)? – `hned::krok` sa bez toho ani nepokúsi
/// (žiadny riadok každú minútu počas klonu).
pub fn zapis_z_pamate_smie() -> bool {
    !zaneprazdnena()
}

/// **H482:** zahodí verziu `v` z pamäte (po opakovaných chybách zápisu) – kanál ju neskôr stiahne znova bežnou cestou.
pub fn zahod_z_pamate(v: &str) -> bool {
    let mut p = crate::posledna_sanca::zamkni(&V_PAMATI);
    if p.as_ref().is_some_and(|s| s.balik.verzia == v) {
        *p = None;
        return true;
    }
    false
}

/// **Skúšky celej cesty kanála (H470):** stiahnutie do pamäte ([`stiahni_overene_na`] nad priečinkom `koren`) –
/// `Ok(Some)` verzia v pamäti, `Ok(None)` predtým zlyhala alebo už je na karte.
#[cfg(test)]
pub(crate) fn stiahni_do_pamate_z(
    koren: &Path,
    v: &str,
    stiahni: &mut dyn FnMut() -> Result<balik::Stiahnuty, String>,
) -> Result<Option<balik::Stiahnuty>, String> {
    match stiahni_overene_na(
        v,
        &mut || stiahni().map_err(Chyba::Ina),
        &mut || Ok(koren.to_path_buf()),
        &mut || {},
    ) {
        Ok(Stiahnute::Nove(st)) => Ok(Some(st)),
        Ok(_) => Ok(None),
        Err(e) => Err(text_chyby_kanala(v, &e)),
    }
}

/// **Skúšky celej cesty kanála (H470):** neskorší zápis verzie z pamäte do priečinka `koren` ([`uloz_na`]).
#[cfg(test)]
pub(crate) fn zapis_do(koren: &Path, st: &balik::Stiahnuty) -> Result<(), String> {
    uloz_na(st, &mut || Ok(koren.to_path_buf()), &mut || {})
        .map_err(|e| text_chyby_kanala(&st.balik.verzia, &e))
}

/// **Skúšky celej cesty kanála (kontrola 25. 12. 2026):** príprava verzie `v` ako [`priprav_z_kanala`], ale do
/// priečinka aktualizácie `koren` (dočasný priečinok namiesto pripojeného spúšťacieho disku) a bez globálneho stavu
/// klienta (režim bez zberača, „práve sa sťahuje“, pripravená verzia). Sťahovanie, overenie balíka aj zápis sú tá istá
/// cesta ([`stiahni_a_uloz_na`]) a chyby majú ten istý text ([`text_chyby_kanala`]).
#[cfg(test)]
pub(crate) fn priprav_z_kanala_do(
    koren: &Path,
    v: &str,
    stiahni: &mut dyn FnMut() -> Result<balik::Stiahnuty, String>,
) -> Result<bool, String> {
    stiahni_a_uloz_na(v, &mut || stiahni().map_err(Chyba::Ina), &mut || Ok(koren.to_path_buf()), &mut || {})
        .map_err(|e| text_chyby_kanala(v, &e))
}

/// **Skúšky celej cesty kanála:** štartér nad priečinkom aktualizácie `koren` – vyberie verziu, overí jej súbory
/// a skopíruje ich do „pamäte“ `pamat` ([`vyber_verziu`]). Vráti režim na spustenie (`skuska <verzia> <pokus>` alebo
/// `dobra <verzia>`); `None` – nič na spustenie (beží systém z karty).
#[cfg(test)]
pub(crate) fn starter_v_priecinku(koren: &Path, pamat: &Path) -> Option<String> {
    vyber_verziu(koren, pamat, PredoslyKoniec::Nezname, &mut |_| {})
        .and_then(|(volba, _, _)| volba.map(|(rezim, _)| rezim))
}

/// **H356:** malý súbor klienta kanála používateľa (počítadlá dní – odklad teplom, čakanie na okno zápisu, zlyhané
/// overenie certifikátu) v priečinku aktualizácie na spúšťacom disku: prežije reštart aj vypnutie prúdu. Zapisuje sa
/// len keď sa počet zmení (najviac raz za deň za každé počítadlo), niekoľko desiatok bajtov.
const SUBOR_KANALA: &str = "kanal.txt";

/// **H356:** prečíta [`SUBOR_KANALA`] (`None` – nie je alebo disk nie je).
pub fn citaj_subor_kanala() -> Option<String> {
    let _z = KARTA_ZAMOK.lock();
    let koren = pripoj_nosic().ok()?;
    let t = fs::read_to_string(koren.join(SUBOR_KANALA)).ok();
    odpoj();
    t
}

/// **H356:** zapíše [`SUBOR_KANALA`] (len spúšťací disk – [`pripoj_nosic`]).
pub fn zapis_subor_kanala(text: &str) -> Result<(), String> {
    let _z = KARTA_ZAMOK.lock();
    let koren = pripoj_nosic()?;
    let r = (|| {
        fs::create_dir_all(&koren)?;
        let mut f = fs::File::create(koren.join(SUBOR_KANALA))?;
        f.write_all(text.as_bytes())?;
        f.sync_all()
    })();
    odpoj();
    r.map_err(|e| format!("{SUBOR_KANALA}: {e}"))
}

/// Uloží stiahnutú verziu na kartu ako skúšanú. Pred zápisom zmaže nepoužívané verzie (aj napoly zapísané po
/// starších chybách) a overí, že sa verzia zmestí aj s rezervou pre záznamy merania; pri akejkoľvek chybe zápisu
/// napoly zapísanú verziu zmaže (A 3. 12. 2026: plná karta na 03 – meranie sa nedalo zapísať).
fn uloz(koren: &Path, st: &balik::Stiahnuty) -> Result<(), Chyba> {
    let v = &st.balik.verzia;
    let d = koren.join(v);
    let _ = fs::remove_dir_all(&d);
    uprac_nepouzite(koren, v);
    let treba =
        st.balik.subory.iter().map(|s| s.velkost).sum::<u64>() + st.popis.len() as u64 + REZERVA_KARTY;
    let volne = || sys::volne_bajty(&koren.parent().unwrap_or(koren).to_string_lossy()).ok();
    if let Some(m) = volne()
        && m < treba
    {
        return Err(Chyba::Miesto { treba, volne: Some(m) });
    }
    let r = zapis_verziu(koren, &d, st, treba);
    if r.is_err() {
        let _ = fs::remove_dir_all(&d);
        sys::zapis_vyrovnavacie();
    }
    match r {
        Err(Chyba::Miesto { treba, .. }) => Err(Chyba::Miesto { treba, volne: volne() }),
        r => r,
    }
}

/// Zmaže priečinky verzií, ktoré nie sú potvrdená, skúšaná ani práve ukladaná (`v`) – len mená platných verzií.
/// Bez čitateľného stavu nezmaže nič.
fn uprac_nepouzite(koren: &Path, v: &str) {
    let Some(stav) = citaj_stav(koren) else { return };
    for z in fs::read_dir(koren).into_iter().flatten().flatten() {
        let meno = z.file_name().to_string_lossy().to_string();
        if z.path().is_dir()
            && balik::platna_verzia(&meno)
            && meno != v
            && Some(meno.as_str()) != stav.dobra.as_deref()
            && Some(meno.as_str()) != stav.skusana.as_deref()
        {
            let _ = fs::remove_dir_all(z.path());
        }
    }
}

fn zapis_verziu(koren: &Path, d: &Path, st: &balik::Stiahnuty, treba: u64) -> Result<(), Chyba> {
    let v = &st.balik.verzia;
    let chyba = |c: &dyn std::fmt::Display, e: std::io::Error| {
        if e.raw_os_error() == Some(28) {
            Chyba::Miesto { treba, volne: None }
        } else {
            Chyba::Ina(format!("zápis na kartu ({c}): {e}"))
        }
    };
    fs::create_dir_all(d).map_err(|e| chyba(&d.display(), e))?;
    for (s, data) in st.balik.subory.iter().zip(&st.subory) {
        let c = na_karte(d, &s.cesta);
        if let Some(p) = c.parent() {
            fs::create_dir_all(p).map_err(|e| chyba(&s.cesta, e))?;
        }
        let mut f = fs::File::create(&c).map_err(|e| chyba(&s.cesta, e))?;
        f.write_all(data).map_err(|e| chyba(&s.cesta, e))?;
        f.sync_all().map_err(|e| chyba(&s.cesta, e))?;
        sys::zabudni_v_pamati(&f);
        drop(f);
        // overenie čítaním z karty (stránky zahodené z vyrovnávacej pamäte)
        let precitane = fs::read(&c).map_err(|e| chyba(&s.cesta, e))?;
        if precitane.len() as u64 != s.velkost || balik::odtlacok(&precitane) != s.odtlacok {
            return Err(Chyba::Ina(format!("{}: po zápise na kartu nesedí odtlačok (karta?)", s.cesta)));
        }
    }
    let mut f = fs::File::create(d.join(POPIS)).map_err(|e| chyba(&POPIS, e))?;
    f.write_all(&st.popis).map_err(|e| chyba(&POPIS, e))?;
    f.sync_all().map_err(|e| chyba(&POPIS, e))?;
    drop(f);
    let mut stav = citaj_stav(koren).unwrap_or_default();
    stav.skusana = Some(v.clone());
    stav.pokusov = 0;
    // H356: verzia z kanála používateľa (bez zberača) má 4 pokusy a vypnutie prúdu sa jej neráta
    stav.najviac = if BEZ_ZBERACA.load(Ordering::SeqCst) { NAJVIAC_POKUSOV_BEZ_ZBERACA } else { 0 };
    stav.studenych = 0;
    stav.zlyhane.retain(|z| z != v);
    zapis_stav(koren, &stav).map_err(|e| chyba(&STAV, e))?;
    // staré verzie preč (ostane potvrdená a táto)
    for z in fs::read_dir(koren).into_iter().flatten().flatten() {
        let meno = z.file_name().to_string_lossy().to_string();
        if z.path().is_dir() && Some(meno.as_str()) != stav.dobra.as_deref() && &meno != v {
            let _ = fs::remove_dir_all(z.path());
        }
    }
    Ok(())
}

/// Meranie dobehlo (HOTOVÉ): od teraz sa krabička pýta na nové verzie a smie reštartovať do pripravenej.
pub fn meranie_hotove() {
    NECINNA.store(true, Ordering::Relaxed);
    restartuj_ak_mozno();
}

/// **H301:** nová verzia je pripravená a čaká na nečinnosť – robot používateľ vtedy nič nezačne (reštart smie prísť).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // Domov je len na 64-bitovom Linuxe
pub fn pripravena_caka() -> bool {
    PRIPRAVENA.lock().is_ok_and(|p| p.is_some())
}

/// **H334:** posledná verzia, ktorú zberač tejto krabičke ponúkol a ktorú krabička chce (nie je to bežiaca verzia,
/// nezlyhala tu, zmestí sa) – a kedy naposledy.
static PONUKNUTA: Mutex<Option<(String, Instant)>> = Mutex::new(None);
/// **H334:** ponuka platí toľko od poslednej odpovede zberača s ňou (zberač ponúka pri každej odpovedi „ok“ – keď
/// prestane, napr. postupné nasadenie H328 alebo výpadok servera, Hýfa po tomto čase pokračuje).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
const PONUKA_PLATI: Duration = Duration::from_secs(15 * 60);

/// **H334 (19. 12. 2026: 02 X96 sa neaktualizovala – Hýfa púšťala skúšobné filmy jeden za druhým, krabička nebola
/// nikdy nečinná, takže nedobehlo meranie ani neprišiel reštart):** čaká na krabičku nová verzia – pripravená na
/// karte, alebo ju zberač práve ponúka. Hýfa vtedy nezačne nový film a svoj film ukončí (brána `aktualizacia`),
/// krabička tak bude nečinná: dobehne meranie, verzia sa stiahne a reštart príde ako pri človeku (človek má
/// prednosť ďalej – jeho film ani kláves sa nemenia).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // Hýfa je len na 64-bitovom Linuxe
pub fn nova_verzia_caka() -> bool {
    let ponuknuta = crate::posledna_sanca::zamkni(&PONUKNUTA).clone();
    let zahodene: Vec<String> = crate::posledna_sanca::zamkni(&ODMIETNUTE)
        .iter()
        .chain(crate::posledna_sanca::zamkni(&NEZMESTI_SA).iter())
        .cloned()
        .collect();
    nova_verzia_caka_z(
        pripravena_caka(),
        ponuknuta.as_ref().map(|(v, t)| (v.as_str(), t.elapsed())),
        verzia(),
        &zahodene,
    )
}

/// [`nova_verzia_caka`] zo stavu (čistá logika): `ponuknuta` = (verzia, čas od poslednej ponuky), `bezi` = verzia
/// tohto KLÍČA, `zahodene` = verzie, ktoré sa tu nenainštalujú (predtým zlyhali, nezmestia sa).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
fn nova_verzia_caka_z(
    pripravena: bool,
    ponuknuta: Option<(&str, Duration)>,
    bezi: &str,
    zahodene: &[String],
) -> bool {
    pripravena
        || ponuknuta
            .is_some_and(|(v, vek)| vek < PONUKA_PLATI && v != bezi && !zahodene.iter().any(|z| z == v))
}

/// Reštart do pripravenej verzie, keď meranie dobehlo a zberač má všetky záznamy (rad je prázdny).
pub fn restartuj_ak_mozno() {
    let Some(v) = crate::posledna_sanca::zamkni(&PRIPRAVENA).clone() else { return };
    if !NECINNA.load(Ordering::Relaxed)
        || zaneprazdnena()
        || POUZIVATEL.load(Ordering::SeqCst)
        || HYFA_ODKLAD.load(Ordering::SeqCst)
        || !restart_brana(BEZ_ZBERACA.load(Ordering::SeqCst), SMIE_RESTART_BEZ_ZBERACA.load(Ordering::SeqCst))
        || !crate::zber::rad_prazdny()
        || RESTART.swap(true, Ordering::SeqCst)
    {
        return;
    }
    let _ = std::thread::Builder::new().name("restart".into()).spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        // R410: medzitým sa spustil hybridný obraz – reštart počká na jeho koniec (hybrid_bezi(false)); rovnako
        // keď medzitým človek začal používať Domov (pouzivatel_aktivny(false))
        if zaneprazdnena()
            || POUZIVATEL.load(Ordering::SeqCst)
            || !restart_brana(
                BEZ_ZBERACA.load(Ordering::SeqCst),
                SMIE_RESTART_BEZ_ZBERACA.load(Ordering::SeqCst),
            )
        {
            RESTART.store(false, Ordering::SeqCst);
            return;
        }
        hlas(&format!("aktualizácia (R264): reštart do verzie {v}"));
        // H51: aj zberaču – v denníku servera bolo vidieť len „pripravená … – reštart hneď“, ktoré môže byť o desiatky
        // minút skôr (05 RPi 400, 6. 12.: 16:18:13, reštart až 16:39:5x). Zberač text „reštart do verzie“ berie ako
        // ohlásený reštart (A3b).
        crate::zber::hlasenie(&format!("reštart do verzie {v} – {DOVOD_RESTARTU}"));
        // H401 N4 (Fable 24. 12.): čierna skrinka pred reštartom do novej verzie (ako riadený reštart H196) – inak sa
        // reštart mohol trafiť do jej zápisu na 2. oddiel (najviac otázka na opravu karty po štarte)
        crate::cierna_skrinka::zapis_hned();
        // A18: médium, ktoré sa práve zapisuje na 2. oddiel, sa dopíše a oddiel odpojí (najviac 10 s)
        crate::media::pred_restartom();
        // H328: stav „pred“ (bežal Domov?) na kartu – nová verzia podľa neho posúdi svoje zdravie; H470: pri vypnutom
        // obraze aj značka tichého štartu (nová verzia nabehne v pohotovosti bez zapnutia televízora)
        if let Some(z) = zapis_stav_pred(&v) {
            hlas(&format!(
                "aktualizácia (H470): reštart je tichý – {v} nabehne bez zapnutia televízora (tv={} druh={})",
                u8::from(z.tv),
                z.druh.slovo()
            ));
        }
        // H51: hlásenie odíde pred reštartom (najviac 3 s – bez zberača sa nečaká dlhšie)
        let od = Instant::now();
        while !crate::zber::rad_prazdny() && od.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(100));
        }
        std::thread::sleep(Duration::from_secs(1));
        // H396: s poistkou – na X96 doteraz 24 s od volania po nové jadro (strážny časovač 15 s)
        let _ = crate::strazca_zivota::restartuj("aktualizacia");
    });
}

/// **H196 D3:** súbor dôvodov riadeného reštartu v priečinku `MERANIA` na 1. oddiele spúšťacieho disku (prečíta sa
/// aj po vytiahnutí napájania) – riadok `<sekundy od 1. 1. 1970> <dôvod>`.
const SUBOR_RESTARTOV: &str = "RESTARTY.TXT";
/// **H198 (rozhodnutie A):** časy riadených reštartov, ktorých dôvod už po štarte išiel zberaču (raz).
const SUBOR_ODOSLANYCH: &str = "RESTARTY_ODOSLANE.TXT";
/// **H196 D3:** najdlhšie čakanie riadeného reštartu na koniec sťahovania a zápisu aktualizácie.
const CAKANIE_NA_AKTUALIZACIU: Duration = Duration::from_secs(600);
/// **H198 (rozhodnutie A, d4):** najviac toľko riadených reštartov za hodinu – potom len hlásenie zberaču.
const NAJVIAC_RESTARTOV_ZA_HODINU: usize = 3;
/// **H198 (rozhodnutie A):** bežné **vypnutie** (H357), ktoré sa do tohto času nevykoná (zaseknutý ovládač pri
/// vypínaní zariadení), nahradí núdzové cez `/proc/sysrq-trigger` (`s` – zápis, `o` – vypnutie). **H396:** reštarty
/// majú spoločnú poistku `strazca_zivota::restartuj` (sysrq `b` po 2 s, strážny časovač 3 s).
const NUDZOVY_RESTART_PO: Duration = Duration::from_secs(20);
/// Hodiny pred týmto časom (sekundy od 1. 1. 1970 – 1. 12. 2025) nie sú platné (bez SNTP) – počet sa neráta.
const PLATNE_HODINY_OD: u64 = 1_764_547_200;

/// **H196 D3, H198 d1:** práve sa sťahuje alebo zapisuje aktualizácia (práca s kartou v tomto module) – reštart
/// počká; otrávený zámok (panika pod ním) nie je „beží“.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
fn zapis_aktualizacie_bezi() -> bool {
    STAHUJE.load(Ordering::Relaxed)
        || matches!(KARTA_ZAMOK.try_lock(), Err(std::sync::TryLockError::WouldBlock))
}

/// Čas riadku súboru reštartov (prvé slovo – sekundy od 1. 1. 1970).
fn cas_riadku(r: &str) -> Option<u64> {
    r.split_whitespace().next()?.parse().ok()
}

/// **H198 d4:** koľko riadených reštartov zo súboru `RESTARTY.TXT` bolo za poslednú hodinu (`teraz_s`); bez platných
/// hodín 0 (nedá sa zistiť – reštart smie).
fn restartov_za_hodinu(obsah: &str, teraz_s: u64) -> usize {
    if teraz_s < PLATNE_HODINY_OD {
        return 0;
    }
    obsah.lines().filter_map(cas_riadku).filter(|&t| t <= teraz_s && teraz_s - t < 3600).count()
}

/// **H198 (rozhodnutie A):** riadky reštartov, ktorých dôvod ešte nešiel zberaču (novšie ako posledný odoslaný čas),
/// najviac 3 najnovšie.
fn neodoslane_restarty<'a>(restarty: &'a str, odoslane: &str) -> Vec<&'a str> {
    let posledny = odoslane.lines().filter_map(cas_riadku).max();
    let mut v: Vec<&str> = restarty
        .lines()
        .map(str::trim)
        .filter(|r| cas_riadku(r).is_some_and(|t| posledny.is_none_or(|p| t > p)))
        .collect();
    let od = v.len().saturating_sub(3);
    v.drain(..od);
    v
}

fn teraz_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// **H343:** kedy bol riadený reštart prijatý (prešiel stropom H198 a čakaním na aktualizáciu).
static RESTART_PRIJATY: Mutex<Option<Instant>> = Mutex::new(None);

/// **H343:** pred akým časom bol prijatý riadený reštart (`None` – žiadny); hlavná slučka podľa toho kŕmi strážny
/// časovač (`strazca_zivota::smie_krmit`).
pub fn restart_prijaty_pred() -> Option<Duration> {
    crate::posledna_sanca::zamkni(&RESTART_PRIJATY).map(|t| t.elapsed())
}

/// **H196 D3 (rozhodnutie A 10. 12. 2026):** riadený reštart krabičky – opustený prehrávač ostal po SIGKILL v stave D
/// (zaseknuté volanie jadra) a drží kartu obrazu, dekodér aj zvuk, takže Domov obrazovku nedostane (10. 12. 17:39 na
/// 02: vlastník musel vytiahnuť napájanie). Rozhoduje správca (H198 N1).
/// - Nie počas sťahovania a zápisu aktualizácie (počká najviac [`CAKANIE_NA_AKTUALIZACIU`]); **H198 N2:** zámok
///   aktualizácie aj zámok zápisu na kartu (`kontrola_karty::ZAPIS`) drží až do reštartu – nič nezačne zapisovať.
/// - **H198 d4:** najviac [`NAJVIAC_RESTARTOV_ZA_HODINU`] za hodinu (podľa `MERANIA/RESTARTY.TXT`), potom len hlásenie.
/// - Dôvod do denníka, zberaču aj na kartu; médiá sa dopíšu, zápis pamätí, reštart; **H198, H396:** s poistkou
///   `strazca_zivota::restartuj` (sysrq `b` po 2 s, strážny časovač 3 s).
/// - Druhá žiadosť počas prebiehajúceho reštartu – len riadok.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn riadeny_restart(dovod: &str) {
    if RESTART.swap(true, Ordering::SeqCst) {
        hlas(&format!(
            "riadený reštart (H196): už prebieha iný reštart – žiadosť ({dovod}) sa nevykoná teraz"
        ));
        return;
    }
    let dovod = dovod.to_string();
    let _ = std::thread::Builder::new().name("riadeny-restart".into()).spawn(move || {
        let od = Instant::now();
        if zapis_aktualizacie_bezi() {
            hlas("riadený reštart (H196): čaká na koniec sťahovania a zápisu aktualizácie");
            while zapis_aktualizacie_bezi() && od.elapsed() < CAKANIE_NA_AKTUALIZACIU {
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        // H357: čierna skrinka pred zámkami karty (sama si ich vezme) – dôvod reštartu ostane na kľúči
        crate::cierna_skrinka::riadok(&format!("riadený reštart krabičky (H196): {dovod}"));
        crate::cierna_skrinka::zapis_hned();
        // H198 N2: od teraz po reštart žiadny zápis aktualizácie ani práca s kartou v správcovi
        let zamok_aktualizacie = KARTA_ZAMOK.lock().unwrap_or_else(|e| e.into_inner());
        let zamok_karty = crate::kontrola_karty::zamkni_zapis();
        let t = format!("riadený reštart krabičky (H196): {dovod}");
        // H328: dôvod reštartu len na spúšťací disk (inak sa nezapíše nikam)
        let nosic = nosic_spustacieho().ok();
        let teraz = teraz_s();
        let doteraz = nosic.as_ref().and_then(|n| zaznam::subor_merani(n, SUBOR_RESTARTOV, None).ok().flatten());
        let za_hodinu = restartov_za_hodinu(doteraz.as_deref().unwrap_or(""), teraz);
        if za_hodinu >= NAJVIAC_RESTARTOV_ZA_HODINU {
            let r = format!(
                "riadený reštart (H198): NEVYKONANÝ – za poslednú hodinu už {za_hodinu} (najviac                  {NAJVIAC_RESTARTOV_ZA_HODINU}); dôvod: {dovod}"
            );
            hlas(&r);
            crate::zber::hlasenie(&r);
            drop(zamok_karty);
            drop(zamok_aktualizacie);
            RESTART.store(false, Ordering::SeqCst);
            return;
        }
        // H343: reštart je prijatý – keby uviazol (vypínanie zariadení aj núdzový sysrq), hlavná slučka po
        // `strazca_zivota::KRMENIE_PO_RESTARTE` prestane kŕmiť strážny časovač a dosku reštartuje hardvér
        *crate::posledna_sanca::zamkni(&RESTART_PRIJATY) = Some(Instant::now());
        hlas(&t);
        crate::zber::hlasenie(&t);
        if let Some(n) = &nosic
            && let Err(e) = zaznam::subor_merani(n, SUBOR_RESTARTOV, Some(&format!("{teraz} {t}")))
        {
            hlas(&format!("riadený reštart (H196): dôvod sa na kartu nezapísal ({e})"));
        }
        // A18: médium, ktoré sa práve zapisuje na 2. oddiel, sa dopíše a oddiel odpojí (najviac 10 s; iný zámok)
        crate::media::pred_restartom();
        // hlásenie odíde pred reštartom (najviac 3 s – bez zberača sa nečaká dlhšie)
        let od = Instant::now();
        while !crate::zber::rad_prazdny() && od.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(100));
        }
        std::thread::sleep(Duration::from_secs(1));
        // H198: núdzový reštart, ak bežný (vypnutie zariadení) uviazne v zaseknutom ovládači. H396: spoločná
        // poistka všetkých reštartov správcu – sysrq b po 2 s a strážny časovač na 3 s (predtým sysrq až po 20 s,
        // ktoré nikdy neprišlo – strážny časovač s 15 s bol rýchlejší)
        let e = crate::strazca_zivota::restartuj("riadeny");
        hlas(&format!("riadený reštart (H196): reštart sa nepodaril ({e}) ani poistkou (H396)"));
        // zámky sa pustia (H343: hlavná slučka po minúte od prijatia reštartu prestane kŕmiť časovač)
        std::thread::sleep(Duration::from_secs(10));
        drop(zamok_karty);
        drop(zamok_aktualizacie);
        RESTART.store(false, Ordering::SeqCst);
    });
}

/// **H357:** riadené **vypnutie** krabičky (tvrdá brzda ≥ 105 °C – `strazca::VYPNUTIE_HORUCAVOU_C`). Ako
/// [`riadeny_restart`]: dôvod do denníka a na kartu (`MERANIA/RESTARTY.TXT`), médiá sa dopíšu, zápis pamätí – ale
/// bez limitu reštartov za hodinu (bezpečnosť) a bez čakania na aktualizáciu dlhšie ako 30 s. Keď vypnutie zlyhá,
/// núdzové cez `/proc/sysrq-trigger` (s, o).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn riadene_vypnutie(dovod: &str) {
    if RESTART.swap(true, Ordering::SeqCst) {
        hlas(&format!("riadené vypnutie (H357): už prebieha reštart – žiadosť ({dovod}) sa nevykoná teraz"));
        return;
    }
    let dovod = dovod.to_string();
    let _ = std::thread::Builder::new().name("riadene-vypnutie".into()).spawn(move || {
        // H357: čierna skrinka pred zámkami karty (sama si ich vezme)
        crate::cierna_skrinka::zapis_hned();
        let od = Instant::now();
        while zapis_aktualizacie_bezi() && od.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_secs(1));
        }
        let zamok_aktualizacie = KARTA_ZAMOK.lock().unwrap_or_else(|e| e.into_inner());
        let zamok_karty = crate::kontrola_karty::zamkni_zapis();
        let t = format!("riadené vypnutie krabičky (H357): {dovod}");
        hlas(&t);
        crate::zber::hlasenie(&t);
        if let Ok(n) = nosic_spustacieho()
            && let Err(e) = zaznam::subor_merani(&n, SUBOR_RESTARTOV, Some(&format!("{} {t}", teraz_s())))
        {
            hlas(&format!("riadené vypnutie (H357): dôvod sa na kartu nezapísal ({e})"));
        }
        crate::media::pred_restartom();
        std::thread::sleep(Duration::from_secs(1));
        let _ = std::thread::Builder::new().name("nudzove-vypnutie".into()).spawn(|| {
            std::thread::sleep(NUDZOVY_RESTART_PO);
            hlas("riadené vypnutie (H357): bežné vypnutie sa nevykonalo – núdzové cez sysrq (s, o)");
            let _ = fs::write("/proc/sysrq-trigger", b"s");
            std::thread::sleep(Duration::from_secs(2));
            let _ = fs::write("/proc/sysrq-trigger", b"o");
        });
        let e = sys::vypni(false);
        hlas(&format!("riadené vypnutie (H357): vypnutie sa nepodarilo ({e})"));
        std::thread::sleep(NUDZOVY_RESTART_PO + Duration::from_secs(10));
        drop(zamok_karty);
        drop(zamok_aktualizacie);
        RESTART.store(false, Ordering::SeqCst);
    });
}

/// **H376:** zámok bez čakania, ak je voľný; inak fáza „Dokončujem aktualizáciu…“ a čakanie, kým ho držiteľ pustí
/// (rozpísaný zápis aktualizácie alebo karty sa dokončí – nikdy sa nereštartuje uprostred prepisu súboru).
fn zamkni_pred_restartom<'a>(m: &'a Mutex<()>, co: &str) -> std::sync::MutexGuard<'a, ()> {
    match m.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => {
            crate::vypnutie::nastav_fazu(crate::vypnutie::Faza::CakaNaAktualizaciu);
            hlas(&format!(
                "VYPNUTIE (H382): reštart čaká na koniec zápisu ({co}) – na TV „Dokončujem aktualizáciu…“"
            ));
            m.lock().unwrap_or_else(|e| e.into_inner())
        }
    }
}

/// **H382 (predtým H376 – vypnutie cez PSCI):** bezpečný reštart krabičky človekom (ponuka tlačidla napájania alebo
/// Nastavení – automat `vypnutie::Vypnutie`). Rodina krabičku nevypína cez PSCI (po SYSTEM_OFF ju zapne len zdroj) –
/// „Vypnúť“ je pohotovosť; tu je len reštart. Vo vlastnom vlákne; fázy pre panel na TV v `vypnutie::faza`:
/// 1. riadok [`crate::vypnutie::RIADOK_SKRINKY`] do denníka a čiernej skrinky, jej zápis na kľúč (pred zámkami – sama
///    si ich vezme);
/// 2. zámok aktualizácie a zápisu na kartu (H198 N2) – **rozpísaný zápis aktualizácie (H350/H356) sa dokončí**, nový
///    nezačne (sťahovanie zo siete sa len preruší reštartom – na kartu ešte nič nepíše); kým sa čaká, fáza
///    `CakaNaAktualizaciu`;
/// 3. médium na 2. oddiele sa dopíše (najviac 10 s); fáza `Restartuje` („Reštartujem…“
///    [`crate::vypnutie::UKAZ_RESTARTUJEM`]);
/// 4. `sync`, odpojenie oddielov ([`crate::vypnutie::oddiely_na_odpojenie`]), **H396:** reštart s poistkou
///    (`strazca_zivota::restartuj` – strážny časovač 3 s, sysrq `b` po 2 s); keď doska nereštartuje ani poistkou,
///    fáza `Zlyhalo`.
///
/// Televízor sa neuspáva (krabička je o chvíľu späť a zapne ho). Bez limitu reštartov za hodinu (človek) a bez zápisu
/// do `RESTARTY.TXT` (ten počíta riadené reštarty). `false` = už prebieha iný reštart alebo vypnutie – nič sa nezačalo.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn restart_pouzivatelom() -> bool {
    use crate::vypnutie::{self as vy, Faza};
    if RESTART.swap(true, Ordering::SeqCst) {
        hlas("VYPNUTIE (H382): už prebieha reštart alebo vypnutie – reštart človekom sa teraz nevykoná");
        return false;
    }
    vy::nastav_fazu(Faza::Nic);
    let vlakno = std::thread::Builder::new().name("restart-cloveka".into()).spawn(|| {
        hlas(&format!("{} – bezpečný reštart krabičky (H382)", vy::RIADOK_SKRINKY));
        crate::cierna_skrinka::zapis_hned();
        // H487: overenie bežiacej verzie sa dokončí skôr, než sa zapíše ďalšia
        pred_restartom_cloveka();
        // H470: stiahnutá verzia z pamäte na kľúč – po reštarte nabehne rovno v nej (na TV „Dokončujem aktualizáciu…“)
        crate::aktualizacia_pouzivatel::hned::zapis_pred_restartom();
        let zamok_aktualizacie = zamkni_pred_restartom(&KARTA_ZAMOK, "aktualizácia");
        let zamok_karty = zamkni_pred_restartom(&crate::kontrola_karty::ZAPIS, "karta");
        vy::nastav_fazu(Faza::Restartuje);
        hlas(
            "VYPNUTIE (H382): zápis aktualizácie a karty zastavený – médium sa dopíše, na TV „Reštartujem…“",
        );
        crate::media::pred_restartom();
        std::thread::sleep(vy::UKAZ_RESTARTUJEM);
        sys::zapis_vyrovnavacie();
        let oddiely = vy::oddiely_na_odpojenie(&fs::read_to_string("/proc/mounts").unwrap_or_default());
        let odpojene = oddiely.iter().filter(|c| sys::odpoj(c).is_ok()).count();
        // H396: 0/0 nie je chyba – KLÍČ pripája oddiely kľúča len na chvíľu zápisu (pod zámkami, ktoré tu drží)
        hlas(&format!(
            "VYPNUTIE (H382): sync hotový, odpojené oddiely {odpojene}/{}{} – reštartujem",
            oddiely.len(),
            if oddiely.is_empty() { " (žiadny nebol pripojený)" } else { "" }
        ));
        // H396: s poistkou – na X96 23. 12. od volania po nové jadro 24 s (strážny časovač 15 s; núdzový sysrq
        // po 20 s neprišiel nikdy): teraz strážny časovač 3 s a sysrq b po 2 s
        let e = crate::strazca_zivota::restartuj("pouzivatel");
        hlas(&format!("VYPNUTIE (H382): reštart sa nepodaril ({e}) – na TV oznam: vytiahnuť napájanie"));
        vy::nastav_fazu(Faza::Zlyhalo);
        std::thread::sleep(Duration::from_secs(10));
        drop(zamok_karty);
        drop(zamok_aktualizacie);
        RESTART.store(false, Ordering::SeqCst);
    });
    if vlakno.is_err() {
        hlas("VYPNUTIE (H382): vlákno reštartu sa nespustilo – nič sa nereštartuje");
        RESTART.store(false, Ordering::SeqCst);
        return false;
    }
    true
}

/// **H198 (rozhodnutie A):** po štarte dôvod riadeného reštartu z karty (`MERANIA/RESTARTY.TXT`) zberaču – raz (časy
/// odoslaných v `RESTARTY_ODOSLANE.TXT`); keď 17:39 cesta k zberaču stála, zberač sa dôvod dozvie po štarte. Vo
/// vlastnom vlákne, so zámkami karty.
pub fn dovod_restartu_po_starte() {
    let _ = std::thread::Builder::new().name("dovod-restartu".into()).spawn(|| {
        let _za = KARTA_ZAMOK.lock().unwrap_or_else(|e| e.into_inner());
        let _zk = crate::kontrola_karty::zamkni_zapis();
        let Ok(n) = nosic_spustacieho() else { return };
        let Ok(Some(restarty)) = zaznam::subor_merani(&n, SUBOR_RESTARTOV, None) else { return };
        let odoslane = zaznam::subor_merani(&n, SUBOR_ODOSLANYCH, None).ok().flatten().unwrap_or_default();
        let nove = neodoslane_restarty(&restarty, &odoslane);
        let Some(posledny) = nove.iter().filter_map(|r| cas_riadku(r)).max() else { return };
        for r in &nove {
            crate::zber::hlasenie(&format!("pred štartom (z karty, H198): {r}"));
        }
        let _ = zaznam::subor_merani(&n, SUBOR_ODOSLANYCH, Some(&posledny.to_string()));
    });
}

/// **H275:** obsah `MERANIA/RESTARTY.TXT` spúšťacieho disku – strážca siete z neho zistí svoj posledný reštart
/// (najviac raz za 6 h). So zámkami karty ako [`dovod_restartu_po_starte`]; `None` – karta alebo súbor nie je.
pub fn restarty_na_karte() -> Option<String> {
    let _za = KARTA_ZAMOK.lock().unwrap_or_else(|e| e.into_inner());
    let _zk = crate::kontrola_karty::zamkni_zapis();
    let n = nosic_spustacieho().ok()?;
    zaznam::subor_merani(&n, SUBOR_RESTARTOV, None).ok().flatten()
}

/// **H308:** súbor v `MERANIA` spúšťacieho disku so zámkami karty (ako [`restarty_na_karte`]): prečíta ho
/// (`pripis` = None) alebo k nemu pripíše text (odklad Hýfy pred reštartom). Nič sa nemaže.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn subor_merani_na_karte(meno: &str, pripis: Option<&str>) -> Result<Option<String>, String> {
    let _za = KARTA_ZAMOK.lock().unwrap_or_else(|e| e.into_inner());
    let _zk = crate::kontrola_karty::zamkni_zapis();
    let n = nosic_spustacieho()?;
    zaznam::subor_merani(&n, meno, pripis)
}

/// **H308:** krátka značka v `MERANIA` spúšťacieho disku so zámkami karty – prečíta ju alebo prepíše celú.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn znacka_na_karte(meno: &str, novy: Option<&str>) -> Result<Option<String>, String> {
    let _za = KARTA_ZAMOK.lock().unwrap_or_else(|e| e.into_inner());
    let _zk = crate::kontrola_karty::zamkni_zapis();
    let n = nosic_spustacieho()?;
    zaznam::znacka_merani(&n, meno, novy)
}

/// **H359:** 1. oddiel spúšťacieho disku (kľúč alebo karta – **nikdy vstavaná eMMC**) pripojený na zápis so zámkami
/// karty; `f` dostane jeho koreň. Po `f` sa oddiel odpojí a vyrovnávacie pamäte zapíšu.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn na_prvom_oddiele<T>(f: impl FnOnce(&Path) -> Result<T, String>) -> Result<T, String> {
    let _za = KARTA_ZAMOK.lock().unwrap_or_else(|e| e.into_inner());
    let _zk = crate::kontrola_karty::zamkni_zapis();
    let disk = spustaci_disk().unwrap_or_default();
    let n = nosic_spustacieho()?;
    if n.skratka == "eMMC" || n.popis.contains("eMMC") || zaznam::druh_disku(&disk).1 == "eMMC" {
        return Err("spúšťací disk je vstavaná pamäť (eMMC) – nezapisuje sa naň".into());
    }
    zaznam::na_oddiele(&n, f)
}

/// H51: prečo reštart do pripravenej verzie prišiel práve teraz (riadok zberaču).
const DOVOD_RESTARTU: &str = "krabička nečinná (meranie dobehlo, nebeží hybrid, film ani človek pri Domove)";

#[cfg(test)]
mod skusky {
    /// **H334:** nová verzia čaká – pripravená, alebo práve ponúknutá (nie bežiaca, nie zahodená, nie stará ponuka).
    #[test]
    fn h334_nova_verzia_caka() {
        use std::time::Duration;
        let min = |m: u64| Duration::from_secs(m * 60);
        let z = vec!["bad0001".to_string()];
        assert!(super::nova_verzia_caka_z(true, None, "abc1234", &z), "pripravená na karte");
        assert!(super::nova_verzia_caka_z(false, Some(("def5678", min(1))), "abc1234", &z), "zberač ponúka");
        assert!(
            !super::nova_verzia_caka_z(false, Some(("def5678", min(15))), "abc1234", &z),
            "ponuka prestala"
        );
        assert!(!super::nova_verzia_caka_z(false, Some(("abc1234", min(1))), "abc1234", &z), "už beží");
        assert!(!super::nova_verzia_caka_z(false, Some(("bad0001", min(1))), "abc1234", &z), "tu zlyhala");
        assert!(!super::nova_verzia_caka_z(false, None, "abc1234", &z));
    }

    /// **H198 (rozhodnutie A):** najviac 3 riadené reštarty za hodinu (bez platných hodín sa neráta); po štarte ide
    /// zberaču dôvod raz – len novšie ako posledný odoslaný, najviac 3.
    #[test]
    fn h198_strop_restartov_a_dovod_po_starte() {
        let t = 1_765_400_000u64;
        let obsah = format!("{} a\r\n{} b\r\n{} c\r\nzlý riadok\r\n", t - 4000, t - 3000, t - 10);
        assert_eq!(super::restartov_za_hodinu(&obsah, t), 2);
        let tri = format!("{obsah}{} d\r\n", t - 1);
        assert_eq!(super::restartov_za_hodinu(&tri, t), 3);
        assert_eq!(super::restartov_za_hodinu(&tri, 1000), 0, "hodiny bez SNTP – neráta sa");
        assert_eq!(super::restartov_za_hodinu("", t), 0);
        let r = format!("{} a\r\n{} b\r\n{} c\r\n", t - 30, t - 20, t - 10);
        assert_eq!(super::neodoslane_restarty(&r, "").len(), 3);
        let ods = format!("{}\r\n", t - 20);
        assert_eq!(super::neodoslane_restarty(&r, &ods), vec![format!("{} c", t - 10)]);
        let ods = format!("{}\r\n", t - 10);
        assert!(super::neodoslane_restarty(&r, &ods).is_empty(), "raz");
        let mnoho: String = (0..6).map(|k| format!("{} r{k}\r\n", t - 60 + k)).collect();
        assert_eq!(super::neodoslane_restarty(&mnoho, "").first().map(|s| s.ends_with("r3")), Some(true));
    }

    /// A (6. 12. 2026): reštart do novej verzie počká, kým človek používa Domov.
    #[test]
    fn pouzivatel_pri_domove_odklada_restart() {
        use std::time::Duration;
        let m = |s| Duration::from_secs(s);
        assert!(je_pouzivatel_aktivny(true, true, m(3600)), "film v Domove");
        assert!(je_pouzivatel_aktivny(true, false, m(30)), "kláves pred chvíľou");
        assert!(!je_pouzivatel_aktivny(true, false, m(600)), "10 min bez klávesu");
        assert!(!je_pouzivatel_aktivny(false, false, m(5)), "krabička bez Domova (domov=nie)");
        assert!(je_pouzivatel_aktivny(false, true, m(5)), "prehráva");
        // H51 (05 RPi 400, 6. 12. 16:39:50): poistka KLÍČA ukončila Domov (film = nie) a nový sa spúšťa o 2 s –
        // proces Domova nebeží, posledný kláves pred 88 s → človek je pri TV, reštart počká
        assert!(je_pouzivatel_aktivny(true, false, m(88)), "obnova Domova po poistke");
        assert!(!je_pouzivatel_aktivny(true, false, NECINNOST_PRED_RESTARTOM), "po 10 min nečinnosti áno");
    }

    /// H67: po reštarte do novej verzie sa potvrdenie nezdrží – krabička s Domovom meria až pri nečinnosti (HOTOVÉ
    /// ešte nie je), nová verzia na skúške sa zberaču ozve hneď; na ďalšie verzie sa pýta až po meraní.
    #[test]
    fn h67_potvrdenie_necaka_na_meranie() {
        assert!(pytat_sa_z(false, false, true, false), "na skúške, meranie odložené – pýta sa hneď");
        assert!(!pytat_sa_z(false, false, true, true), "potvrdená, meranie ešte nie – zatiaľ nie");
        assert!(!pytat_sa_z(false, false, false, false), "z karty, meranie ešte nie – zatiaľ nie");
        assert!(pytat_sa_z(false, true, false, false), "po meraní (HOTOVÉ) áno");
        assert!(!pytat_sa_z(true, true, true, false), "počas hybridu nie");
    }

    use super::*;

    #[test]
    fn r264_stav_tam_a_spat() {
        let s = Stav {
            dobra: Some("abc1234".into()),
            skusana: Some("def5678".into()),
            pokusov: 1,
            zlyhane: vec!["0000001".into()],
            ..Default::default()
        };
        assert_eq!(Stav::z_textu(&s.do_textu()), s);
        // H356: krabička vlastníka – súbor bez nových riadkov (ako pred H356)
        assert!(!s.do_textu().contains("najviac") && !s.do_textu().contains("studenych"));
        let u = Stav { najviac: NAJVIAC_POKUSOV_BEZ_ZBERACA, studenych: 2, ..s.clone() };
        assert_eq!(Stav::z_textu(&u.do_textu()), u);
        assert_eq!(Stav::z_textu(""), Stav::default());
        // poškodené hodnoty: neplatná verzia sa zahodí, neplatný počet = vyčerpané pokusy
        let z = Stav::z_textu("skusana=../x\npokusov=?\ndobra=abc1234\n");
        assert_eq!(z.skusana, None);
        assert_eq!(z.pokusov, NAJVIAC_POKUSOV);
        assert_eq!(z.dobra.as_deref(), Some("abc1234"));
    }

    /// Celý život verzie: dva nepotvrdené pokusy → zlyhala → potvrdená predošlá → KLÍČ z karty.
    #[test]
    fn r264_rozhodnutie_startera() {
        let mut s =
            Stav { dobra: Some("dobra01".into()), skusana: Some("nova002".into()), ..Default::default() };
        assert_eq!(rozhodni(&mut s), Volba::NaSkuske("nova002".into(), 1));
        assert_eq!(s.pokusov, 1, "pokus sa zapíše pred spustením");
        assert_eq!(rozhodni(&mut s), Volba::NaSkuske("nova002".into(), 2));
        assert_eq!(rozhodni(&mut s), Volba::Potvrdena("dobra01".into()), "po 2 pokusoch predošlá potvrdená");
        assert_eq!(s.skusana, None);
        assert_eq!(s.zlyhane, ["nova002"]);
        assert_eq!(rozhodni(&mut s), Volba::Potvrdena("dobra01".into()));
        s.zlyhala("dobra01");
        assert_eq!(rozhodni(&mut s), Volba::ZKarty);
        assert_eq!(s.zlyhane, ["nova002", "dobra01"]);
        // pamätá si najviac 16 zlyhaných
        for i in 0..40 {
            s.zlyhala(&format!("v{i:06}"));
        }
        assert_eq!(s.zlyhane.len(), PAMATAJ_ZLYHANE);
        assert_eq!(s.zlyhane.last().map(String::as_str), Some("v000039"));
    }

    /// **H356:** obraz u používateľa – 4 pokusy; štart po vypnutí prúdu (záznamník prázdny) sa neráta, teplý reštart
    /// (pád, strážny časovač, reštart bez potvrdenia) áno; poistka najviac [`NAJVIAC_STUDENYCH`]; so zberačom bez zmeny.
    #[test]
    fn h356_styri_pokusy_a_vypnutie_pruadu() {
        assert_eq!(predosly_koniec_z(2, true), PredoslyKoniec::Teply);
        assert_eq!(predosly_koniec_z(1, false), PredoslyKoniec::Teply);
        assert_eq!(predosly_koniec_z(0, true), PredoslyKoniec::Studeny);
        assert_eq!(predosly_koniec_z(0, false), PredoslyKoniec::Nezname);
        let skusana = || Stav {
            dobra: Some("dobra01".into()),
            skusana: Some("nova002".into()),
            najviac: NAJVIAC_POKUSOV_BEZ_ZBERACA,
            ..Default::default()
        };
        // 4 teplé (alebo nerozlíšiteľné) štarty → zlyhala
        let mut s = skusana();
        for p in 1..=4 {
            assert!(!odpust_studeny(&mut s, PredoslyKoniec::Teply));
            assert_eq!(rozhodni(&mut s), Volba::NaSkuske("nova002".into(), p));
        }
        assert!(!odpust_studeny(&mut s, PredoslyKoniec::Nezname));
        assert_eq!(rozhodni(&mut s), Volba::Potvrdena("dobra01".into()), "po 4 pokusoch predošlá");
        assert_eq!(s.zlyhane, ["nova002"]);
        assert_eq!((s.najviac, s.studenych), (0, 0), "skúška skončila – počty na nulu");
        // vypnutie prúdu počas skúšky sa neráta – ani 10-krát po sebe nespôsobí návrat … do poistky
        let mut s = skusana();
        assert_eq!(rozhodni(&mut s), Volba::NaSkuske("nova002".into(), 1));
        for _ in 0..NAJVIAC_STUDENYCH {
            assert!(odpust_studeny(&mut s, PredoslyKoniec::Studeny));
            assert_eq!(rozhodni(&mut s), Volba::NaSkuske("nova002".into(), 1));
        }
        assert_eq!(s.studenych, NAJVIAC_STUDENYCH);
        // … potom sa už ráta (poistka proti nekonečnému skúšaniu)
        assert!(!odpust_studeny(&mut s, PredoslyKoniec::Studeny));
        for p in 2..=4 {
            assert_eq!(rozhodni(&mut s), Volba::NaSkuske("nova002".into(), p));
        }
        assert_eq!(rozhodni(&mut s), Volba::Potvrdena("dobra01".into()));
        // bez spusteného pokusu (pokusov 0) nie je čo odpustiť
        let mut s = skusana();
        assert!(!odpust_studeny(&mut s, PredoslyKoniec::Studeny));
        // so zberačom (najviac 0) bez zmeny: 2 pokusy a vypnutie prúdu je pokus
        let mut s = Stav { najviac: 0, ..skusana() };
        assert_eq!(rozhodni(&mut s), Volba::NaSkuske("nova002".into(), 1));
        assert!(!odpust_studeny(&mut s, PredoslyKoniec::Studeny));
        assert_eq!(rozhodni(&mut s), Volba::NaSkuske("nova002".into(), 2));
        assert_eq!(rozhodni(&mut s), Volba::Potvrdena("dobra01".into()));
        // poškodený počet pokusov v súbore nikdy nedá viac ako 4
        assert_eq!(Stav { najviac: 99, ..skusana() }.limit_pokusov(), NAJVIAC_POKUSOV_BEZ_ZBERACA);
        assert_eq!(Stav::z_textu("skusana=nova002\nnajviac=x\n").limit_pokusov(), NAJVIAC_POKUSOV);
        assert_eq!(Stav::z_textu("skusana=nova002\nstudenych=?\n").studenych, NAJVIAC_STUDENYCH);
    }

    /// **H356:** štartér na dočasnej karte – po vypnutí prúdu sa pokus vráti a zapíše; uloženie verzie bez zberača
    /// zapíše 4 pokusy, so zberačom nič navyše.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h356_starter_po_vypnuti_pruadu() {
        let karta = docasny("karta-h356");
        let pamat = docasny("pamat-h356");
        verzia_na_karte(&karta, "dobra01", b"KLIC-DOBRY");
        verzia_na_karte(&karta, "nova002", b"KLIC-NOVY");
        let stav = Stav {
            dobra: Some("dobra01".into()),
            skusana: Some("nova002".into()),
            pokusov: 1,
            najviac: NAJVIAC_POKUSOV_BEZ_ZBERACA,
            ..Default::default()
        };
        zapis_stav(&karta, &stav).unwrap();
        let mut hlasenia = Vec::new();
        let (volba, zapis, _) =
            vyber_verziu(&karta, &pamat, PredoslyKoniec::Studeny, &mut |t| hlasenia.push(t)).unwrap();
        assert_eq!(volba.unwrap().0, "skuska nova002 1", "pokus po vypnutí prúdu sa neráta");
        assert!(zapis.is_ok());
        let s = citaj_stav(&karta).unwrap();
        assert_eq!((s.pokusov, s.studenych, s.najviac), (1, 1, NAJVIAC_POKUSOV_BEZ_ZBERACA));
        assert!(hlasenia.iter().any(|h| h.contains("vypnutím prúdu")), "{hlasenia:?}");
        // teplý reštart (pád, strážny časovač) – pokus sa ráta
        let (volba, _, _) = vyber_verziu(&karta, &pamat, PredoslyKoniec::Teply, &mut |_| {}).unwrap();
        assert_eq!(volba.unwrap().0, "skuska nova002 2");
        let _ = fs::remove_dir_all(&karta);
        let _ = fs::remove_dir_all(&pamat);
    }

    #[test]
    fn r264_povolene_ciele_v_pamati() {
        assert_eq!(Path::new("/").join(ciel_v_pamati("init").unwrap()), PathBuf::from(KLIC_V_PAMATI));
        assert_eq!(ciel_v_pamati("usr/bin/hevc_meranie"), Some(PathBuf::from("usr/bin/hevc_meranie")));
        assert_eq!(ciel_v_pamati("etc/passwd"), None);
        // A18: zoznam médií v balíku prejde aj štartérom z karty (starý kód kopíruje len init a usr/…)
        assert!(ciel_v_pamati(sklenik_korene::media::ZOZNAM).is_some());
        assert_eq!(ciel_v_pamati("usr/../etc/x"), None);
        let o = [0u8; 32];
        let b = |subory: &[&str]| Balik {
            druh: "klic".into(),
            arch: arch().into(),
            verzia: "abc1234".into(),
            cas: 1,
            subory: subory
                .iter()
                .map(|c| balik::Subor { cesta: c.to_string(), velkost: 0, odtlacok: o })
                .collect(),
        };
        assert!(over_balik(&b(&["init", "usr/bin/hevc_meranie"]), "abc1234").is_ok());
        assert!(over_balik(&b(&["usr/bin/hevc_meranie"]), "abc1234").is_err(), "bez KLÍČA");
        assert!(over_balik(&b(&["init", "lib/x"]), "abc1234").is_err(), "mimo usr/");
        assert!(over_balik(&b(&["init"]), "inna123").is_err(), "iná verzia");
    }

    fn docasny(meno: &str) -> PathBuf {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("orchidea-{meno}-{n}"))
    }

    /// Verzia na karte presne tak, ako ju uloží sťahovanie (popis + súbory).
    fn verzia_na_karte(koren: &Path, v: &str, klic: &[u8]) {
        let d = koren.join(v);
        fs::create_dir_all(d.join("usr").join("bin")).unwrap();
        fs::write(d.join("init"), klic).unwrap();
        fs::write(d.join("usr").join("bin").join("hevc_meranie"), b"HEVC").unwrap();
        let b = balik::zbal_priecinok(&d, "klic", arch(), v, 1).unwrap();
        assert_eq!(b.subory.len(), 2);
    }

    /// Štartér bez pripájania: skúšaná verzia sa skopíruje do pamäte a pokus sa zapíše; pokazený súbor na
    /// karte → verzia zlyhala a spustí sa potvrdená; bez potvrdenej KLÍČ z karty.
    #[test]
    fn r264_starter_na_docasnej_karte() {
        let karta = docasny("karta");
        let pamat = docasny("pamat");
        verzia_na_karte(&karta, "dobra01", b"KLIC-DOBRY");
        verzia_na_karte(&karta, "nova002", b"KLIC-NOVY");
        let stav =
            Stav { dobra: Some("dobra01".into()), skusana: Some("nova002".into()), ..Default::default() };
        zapis_stav(&karta, &stav).unwrap();
        let mut hlasenia = Vec::new();
        let (volba, zapis, zlyhanie) =
            vyber_verziu(&karta, &pamat, PredoslyKoniec::Nezname, &mut |t| hlasenia.push(t)).unwrap();
        assert_eq!(volba.unwrap().0, "skuska nova002 1");
        assert!(zapis.is_ok() && !zlyhanie);
        assert_eq!(fs::read(pamat.join("run").join("orchidea-klic")).unwrap(), b"KLIC-NOVY");
        assert_eq!(fs::read(pamat.join("usr").join("bin").join("hevc_meranie")).unwrap(), b"HEVC");
        assert_eq!(citaj_stav(&karta).unwrap().pokusov, 1, "pokus zapísaný na kartu pred spustením");
        // karta pokazila súbor novej verzie → zlyhala, spustí sa potvrdená
        fs::write(karta.join("nova002").join("init"), b"KLIC-NOVX").unwrap();
        let (volba, _, zlyhanie) =
            vyber_verziu(&karta, &pamat, PredoslyKoniec::Nezname, &mut |t| hlasenia.push(t)).unwrap();
        assert_eq!(volba.unwrap().0, "dobra dobra01");
        assert!(zlyhanie);
        assert_eq!(fs::read(pamat.join("run").join("orchidea-klic")).unwrap(), b"KLIC-DOBRY");
        let s = citaj_stav(&karta).unwrap();
        assert_eq!((s.skusana, s.zlyhane), (None, vec!["nova002".to_string()]));
        assert!(hlasenia.iter().any(|h| h.contains("nova002") && h.contains("nesedí")), "{hlasenia:?}");
        // aj potvrdená poškodená → KLÍČ z karty, nič sa nespustí
        fs::write(karta.join("dobra01").join(POPIS), b"druh=klic\n").unwrap();
        let (volba, _, zlyhanie) =
            vyber_verziu(&karta, &pamat, PredoslyKoniec::Nezname, &mut |_| {}).unwrap();
        assert!(volba.is_none() && zlyhanie);
        assert_eq!(citaj_stav(&karta).unwrap().dobra, None);
        // bez stavu štartér nerobí nič
        assert!(vyber_verziu(&pamat, &pamat, PredoslyKoniec::Nezname, &mut |_| {}).is_none());
        let _ = fs::remove_dir_all(&karta);
        let _ = fs::remove_dir_all(&pamat);
    }

    /// Stiahnutý balík sa uloží na kartu, štartér ho spustí na skúšku; staré verzie (okrem potvrdenej) zmiznú.
    #[test]
    fn r264_ulozenie_stiahnuteho_balika() {
        let karta = docasny("karta-uloz");
        let pamat = docasny("pamat-uloz");
        verzia_na_karte(&karta, "dobra01", b"KLIC-DOBRY");
        verzia_na_karte(&karta, "stara00", b"KLIC-STARY");
        zapis_stav(&karta, &Stav { dobra: Some("dobra01".into()), ..Default::default() }).unwrap();
        let data = vec![b"KLIC-STIAHNUTY".to_vec(), b"HEVC2".to_vec()];
        let mut b = Balik {
            druh: "klic".into(),
            arch: arch().into(),
            verzia: "nova003".into(),
            cas: 5,
            subory: vec![],
        };
        for (c, d) in ["init", "usr/bin/hevc_meranie"].iter().zip(&data) {
            b.subory.push(balik::Subor {
                cesta: c.to_string(),
                velkost: d.len() as u64,
                odtlacok: balik::odtlacok(d),
            });
        }
        let st = balik::Stiahnuty { popis: b.do_textu().into_bytes(), balik: b, subory: data };
        uloz(&karta, &st).unwrap();
        let s = citaj_stav(&karta).unwrap();
        assert_eq!(
            (s.dobra.as_deref(), s.skusana.as_deref(), s.pokusov),
            (Some("dobra01"), Some("nova003"), 0)
        );
        assert!(!karta.join("stara00").exists(), "stará verzia zmazaná");
        assert!(karta.join("dobra01").exists(), "potvrdená ostáva ako poistka");
        let (volba, _, _) = vyber_verziu(&karta, &pamat, PredoslyKoniec::Nezname, &mut |_| {}).unwrap();
        assert_eq!(volba.unwrap().0, "skuska nova003 1");
        assert_eq!(fs::read(pamat.join("run").join("orchidea-klic")).unwrap(), b"KLIC-STIAHNUTY");
        let _ = fs::remove_dir_all(&karta);
        let _ = fs::remove_dir_all(&pamat);
    }

    /// A 3. 12. 2026 (03 – plná karta): zlyhaný zápis ani nedostatok miesta nenechajú na karte napoly zapísanú
    /// verziu; nepoužívané verzie (aj zvyšky starších chýb) sa zmažú ešte pred zápisom.
    #[test]
    fn prechodne_chyby_spojenia() {
        assert!(prechodna_chyba("odpoveď: Resource temporarily unavailable (os error 11)"));
        assert!(prechodna_chyba("spojenie: Connection refused (os error 111)"));
        assert!(!prechodna_chyba("zápis na kartu (x): Input/output error (os error 5)"));
        assert!(!prechodna_chyba("balík klic-arm 1 nie je pre túto krabičku"));
        assert!(!prechodna_chyba("chyba (os error 1100)"));
    }

    #[test]
    fn plna_karta_ostane_upratana() {
        let karta = docasny("karta-plna");
        verzia_na_karte(&karta, "dobra01", b"KLIC-DOBRY");
        verzia_na_karte(&karta, "polo002", b"NAPOLY");
        zapis_stav(&karta, &Stav { dobra: Some("dobra01".into()), ..Default::default() }).unwrap();
        let balik_s = |subory: &[(&str, &[u8])]| {
            let mut b = Balik {
                druh: "klic".into(),
                arch: arch().into(),
                verzia: "nova004".into(),
                cas: 6,
                subory: vec![],
            };
            for (c, d) in subory {
                b.subory.push(balik::Subor {
                    cesta: c.to_string(),
                    velkost: d.len() as u64,
                    odtlacok: balik::odtlacok(d),
                });
            }
            let data = subory.iter().map(|(_, d)| d.to_vec()).collect();
            balik::Stiahnuty { popis: b.do_textu().into_bytes(), balik: b, subory: data }
        };
        // zápis zlyhá pri treťom súbore (cesta pod súborom) → nič z novej verzie neostane
        let st = balik_s(&[("init", b"KLIC"), ("usr/bin/x", b"A"), ("usr/bin/x/y", b"B")]);
        assert!(matches!(uloz(&karta, &st), Err(Chyba::Ina(_))));
        assert!(!karta.join("nova004").exists(), "napoly zapísaná verzia zmazaná");
        assert!(!karta.join("polo002").exists(), "zvyšok staršej chyby zmazaný pred zápisom");
        assert!(karta.join("dobra01").exists(), "potvrdená ostáva");
        assert_eq!(citaj_stav(&karta).unwrap().skusana, None);
        // verzia väčšia ako voľné miesto → nič sa nezapíše (voľné miesto vie zistiť len 64-bitový systém)
        let mut st = balik_s(&[("init", b"KLIC")]);
        st.balik.subory[0].velkost = 1 << 60;
        if cfg!(target_pointer_width = "64") {
            assert!(matches!(uloz(&karta, &st), Err(Chyba::Miesto { volne: Some(_), .. })));
            assert!(!karta.join("nova004").exists());
        }
        let e = Chyba::Miesto { treba: 40 << 20, volne: Some(37 << 20) };
        assert_eq!(e.to_string(), "treba 40.0 MB, voľných 37.0 MB");
        let _ = fs::remove_dir_all(&karta);
    }

    /// H302: kontrola novej verzie – vývoj 10 min, bežný 12 h; bežný berie ponuku len do 5 min po vlastnej otázke.
    #[test]
    fn h302_rezim_kontroly() {
        let m = |s| Duration::from_secs(s);
        assert_eq!((KONTROLA_VYVOJ, KONTROLA_BEZNE), (m(600), m(43_200)));
        assert!(ponuka_vitana(false, None), "vývoj – ponuka pri každom spojení");
        assert!(ponuka_vitana(true, Some(m(10))), "bežný – odpoveď na vlastnú otázku");
        assert!(!ponuka_vitana(true, Some(m(301))), "bežný – ponuka mimo otázky nie");
        assert!(!ponuka_vitana(true, None));
    }

    /// **H328, H330:** bez známeho spúšťacieho disku sa nezapisuje nikam (výber nosiča skúša `zaznam::testy_h327`
    /// nad vymysleným stromom `/sys` – jedna spoločná funkcia pre záznamy aj aktualizáciu).
    #[test]
    fn h328_bez_spustacieho_disku_nic() {
        // v skúškach nastavenie nie je – SPUSTACI je prázdne
        let e = nosic_spustacieho().unwrap_err();
        assert!(e.contains("nie je známy") && e.contains("nezapisuje"), "{e}");
        assert!(pripoj_nosic().is_err());
        assert!(subor_merani_na_karte("X.TXT", Some("x")).is_err(), "nič sa nezapíše");
        assert!(znacka_na_karte("X.TXT", Some("x")).is_err());
        assert_eq!(restarty_na_karte(), None);
    }

    /// **H328:** verzia sa nepotvrdí, kým ju posudok zdravia alebo Hýfa posudzujú, ani keď ju odmietli.
    #[test]
    fn h328_potvrdenie_caka_na_posudky() {
        assert!(smie_sa_potvrdit(0, 0), "bez posudkov (32-bit, vypnuté) – ako pred H328");
        assert!(smie_sa_potvrdit(0, ZDRAVIE_ZDRAVA));
        assert!(smie_sa_potvrdit(2, ZDRAVIE_ZDRAVA), "Hýfa zdravá, posudok zdravá");
        assert!(!smie_sa_potvrdit(0, ZDRAVIE_POSUDZUJE), "zberač odpovedá, zdravie ešte nie je známe");
        assert!(!smie_sa_potvrdit(0, ZDRAVIE_NEZDRAVA));
        assert!(!smie_sa_potvrdit(HYFA_POSUDZUJE, ZDRAVIE_ZDRAVA));
        assert!(!smie_sa_potvrdit(HYFA_NEZDRAVA, ZDRAVIE_ZDRAVA));
        // mimo skúšky (v skúškach beží „KLÍČ z karty“) sa nič neposudzuje ani nepotvrdzuje
        assert!(!zdravie_sa_posudzuje());
        zdravie_posudok(crate::zdravie_verzie::Posudok::Nezdrava("skúška".into()));
        assert_eq!(ZDRAVIE.load(Ordering::SeqCst), 0);
    }

    /// **H328:** stav „pred“ platí len pre verziu, pre ktorú bol zapísaný; čokoľvek iné = nevie sa.
    #[test]
    fn h328_stav_pred_aktualizaciou() {
        assert_eq!(z_textu_pred(&text_pred("abc1234", true), "abc1234"), Some(true));
        assert_eq!(z_textu_pred(&text_pred("abc1234", false), "abc1234"), Some(false));
        assert_eq!(z_textu_pred(&text_pred("abc1234", true), "def5678"), None, "súbor inej verzie");
        assert_eq!(z_textu_pred("", "abc1234"), None);
        assert_eq!(z_textu_pred("verzia=abc1234\ndomov=ano\n", "abc1234"), None);
        assert_eq!(z_textu_pred("verzia=abc12345\ndomov=1\n", "abc1234"), None);
        // v skúškach (KLÍČ z karty) sa nič nečíta a Domov sa nevyžaduje
        nacitaj_stav_pred();
        assert!(!domov_bezal_pred());
    }

    /// **H510:** obsadený bod karty sa vždy uvoľní a neúspešný zápis potvrdenia sa zopakuje.
    #[test]
    fn h510_bod_karty_a_potvrdenie_znova() {
        let busy = || std::io::Error::from(std::io::ErrorKind::ResourceBusy);
        let skus = |zlych: usize| {
            let (mut n, mut lenivo, mut cakani) = (0, 0, 0);
            let e = odpoj_z(
                &mut || {
                    n += 1;
                    if n <= zlych { Err(busy()) } else { Ok(()) }
                },
                &mut || {
                    lenivo += 1;
                    Ok(())
                },
                &mut |_| cakani += 1,
            );
            (e.is_some(), n, lenivo, cakani)
        };
        assert_eq!(skus(0), (false, 1, 0, 0));
        assert_eq!(skus(2), (false, 3, 0, 2));
        assert_eq!(skus(99), (true, 5, 1, 4));
        let mut lenivo = 0;
        let e = odpoj_z(
            &mut || Err(std::io::ErrorKind::InvalidInput.into()),
            &mut || {
                lenivo += 1;
                Ok(())
            },
            &mut |_| panic!("nepripojený bod nečaká"),
        );
        assert!(e.is_none() && lenivo == 0);

        let (mut pokusov, mut chyb) = (0, Vec::new());
        let r = opakuj_potvrdenie(
            &mut || {
                pokusov += 1;
                if pokusov < 3 { Err("Resource busy".into()) } else { Ok(()) }
            },
            &mut |n, _| chyb.push(n),
        );
        assert_eq!((r, pokusov, chyb), (Ok(()), 3, vec![0, 1]));
        let mut pokusov = 0;
        let r = opakuj_potvrdenie(
            &mut || {
                pokusov += 1;
                Err("karta".into())
            },
            &mut |_, _| {},
        );
        assert!(r.is_err() && pokusov == POTVRDENIE_POKUSOV);
    }

    /// **H350, H487:** potvrdenie bez zberača – hneď po posudku „zdravá“; bez posudku po 15 min behu skúšky; so
    /// zberačom (krabičky vlastníka) sa nič nemení: bez jeho odpovede sa nepotvrdí nikdy.
    #[test]
    fn h350_potvrdenie_bez_zberaca() {
        let min = |m: u64| Some(Duration::from_secs(m * 60));
        assert!(potvrdenie_smie(false, true, true, min(5)), "zdravá – hneď");
        assert!(potvrdenie_smie(false, true, false, min(15)));
        assert!(potvrdenie_smie(false, true, false, min(40)));
        assert!(!potvrdenie_smie(false, true, false, min(14)), "bez posudku pred 15 min behu nie");
        assert!(!potvrdenie_smie(false, true, false, None), "skúška nezačala");
        // krabička vlastníka (so zberačom): len odpoveď zberača, beh ani zdravie nestačí
        assert!(!potvrdenie_smie(false, false, true, min(60)));
        assert!(potvrdenie_smie(true, false, false, min(0)));
        // posudok zdravia platí aj bez zberača: nezdravá alebo neposúdená verzia sa nepotvrdí
        assert!(!smie_sa_potvrdit(0, ZDRAVIE_POSUDZUJE) && !smie_sa_potvrdit(0, ZDRAVIE_NEZDRAVA));
        // brána reštartu: so zberačom vždy (rozhodujú podmienky R264), bez zberača len keď sa nepozerá
        assert!(restart_brana(false, false) && restart_brana(true, true));
        assert!(!restart_brana(true, false));
        // v skúškach (krabička vlastníka) režim bez zberača nie je a kanál nič nepripraví
        assert!(!bez_zberaca());
        assert!(priprav_z_kanala("abc1234", &mut || panic!("nesťahuje sa")).is_err());
    }

    /// **H487:** reštart nepotvrdenej verzie nepríde, kým sa pozerá; krabičky so zberačom bez zmeny.
    #[test]
    fn h487_restart_skusky_pocka_kym_sa_pozera() {
        let h = |h: u64| Duration::from_secs(h * 3600);
        assert!(restart_skusky_pocka(true, false, h(1)), "pozerá sa – počká");
        assert!(!restart_skusky_pocka(true, true, h(1)), "nepozerá sa – reštart");
        assert!(!restart_skusky_pocka(true, false, h(24)), "najdlhšie deň");
        assert!(!restart_skusky_pocka(false, false, h(1)), "so zberačom ako doteraz");
    }

    /// **H487:** reštart človekom počas overenia: bežiaci Domov verziu potvrdí, skorý reštart sa neráta ako pokus,
    /// odmietnutá alebo padajúca verzia sa nepotvrdí ani neodpustí.
    #[test]
    fn h487_restart_clovekom_pocas_overenia() {
        use PriRestarte::*;
        assert_eq!(pri_restarte(true, 0, 0, ZDRAVIE_POSUDZUJE), Potvrdit);
        assert_eq!(pri_restarte(true, 0, 2, ZDRAVIE_ZDRAVA), Potvrdit);
        assert_eq!(pri_restarte(false, 0, 0, ZDRAVIE_POSUDZUJE), Odpustit, "prvé 2 min");
        assert_eq!(pri_restarte(true, 0, HYFA_POSUDZUJE, ZDRAVIE_POSUDZUJE), Odpustit);
        assert_eq!(pri_restarte(true, 1, 0, ZDRAVIE_POSUDZUJE), Nic, "Domov padol");
        assert_eq!(pri_restarte(true, 0, HYFA_NEZDRAVA, ZDRAVIE_POSUDZUJE), Nic);
        assert_eq!(pri_restarte(true, 0, 0, ZDRAVIE_NEZDRAVA), Nic);

        // netrpezlivý človek: 6 skorých reštartov po sebe dobrú verziu nevyradí a poistka má koniec
        let mut s = Stav {
            dobra: Some("stara01".into()),
            skusana: Some("nova002".into()),
            najviac: NAJVIAC_POKUSOV_BEZ_ZBERACA,
            ..Stav::default()
        };
        for _ in 0..NAJVIAC_STUDENYCH {
            assert_eq!(rozhodni(&mut s), Volba::NaSkuske("nova002".into(), 1));
            assert!(s.odpust_cloveku("nova002"));
        }
        for p in 1..=NAJVIAC_POKUSOV_BEZ_ZBERACA {
            assert_eq!(rozhodni(&mut s), Volba::NaSkuske("nova002".into(), p));
            assert!(!s.odpust_cloveku("nova002"), "poistka je vyčerpaná");
        }
        assert_eq!(rozhodni(&mut s), Volba::Potvrdena("stara01".into()));
        // iná verzia a krabička so zberačom (najviac = 0): bez zmeny
        let mut s = Stav { skusana: Some("nova002".into()), pokusov: 1, ..Stav::default() };
        assert!(!s.odpust_cloveku("nova002"));
        s.najviac = NAJVIAC_POKUSOV_BEZ_ZBERACA;
        assert!(!s.odpust_cloveku("ina0003"));
        assert_eq!((s.pokusov, s.studenych), (1, 0));
    }

    /// **H487:** Domov spozná potvrdenie len pre svoju verziu; bez súboru ostáva režim zo štartu.
    #[test]
    fn h487_potvrdenie_pre_domov() {
        assert!(overena_z_textu("abc1234\n", "abc1234"));
        assert!(!overena_z_textu("abc1234\n", "def5678"));
        assert!(!overena_z_textu("", "") && !overena_z_textu("\n", ""));
        assert_eq!(rezim_pre_obrazovku(), Rezim::ZKarty, "v skúškach beží systém z karty");
    }

    /// **H350:** zápis verzie z kanála je ten istý ako od zberača – verzia, ktorá tu zlyhala, sa nestiahne.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h350_zlyhana_verzia_z_kanala_nikdy() {
        let koren = docasny("h350-zlyhana");
        let mut s = Stav::default();
        s.zlyhala("bbb2222");
        zapis_stav(&koren, &s).unwrap();
        let stav = citaj_stav(&koren).unwrap();
        assert!(stav.zlyhane.iter().any(|z| z == "bbb2222"));
        // posudok kanála s verziami zo stavu karty: zlyhaná sa ani nesťahuje
        use sklenik_korene::kanal::{Krabicka, TajneKluce, VerejneKluce};
        let t = TajneKluce::z_nahody(&[9; orchidea_kryptografia::dvojpodpis::NAHODA_KLUCOV_B]);
        let (p384, slhdsa) = t.verejne();
        let b = Balik {
            druh: "klic".into(),
            arch: arch().into(),
            verzia: "bbb2222".into(),
            cas: 2000,
            subory: vec![balik::Subor { cesta: "init".into(), velkost: 1, odtlacok: balik::odtlacok(b"K") }],
        };
        let text = sklenik_korene::kanal::stav_z_popisu(&b);
        let p = sklenik_korene::kanal::podpis(&t, text.as_bytes(), &[0; 16]).unwrap();
        let r = sklenik_korene::kanal::posud(
            text.as_bytes(),
            Some(&p),
            &VerejneKluce { p384: &p384, slhdsa: &slhdsa },
            &Krabicka { arch: arch(), verzia: "aaa1111", cas: 1000, najvyssi_cas: 0, zlyhane: &stav.zlyhane },
        );
        assert!(matches!(r, sklenik_korene::kanal::Posudok::Nic(_)), "{r:?}");
        let _ = fs::remove_dir_all(&koren);
    }

    #[test]
    fn r264_rezim_z_prostredia_bez_premennej() {
        // v skúškach premenná nie je → KLÍČ z karty
        assert_eq!(rezim(), Rezim::ZKarty);
        assert!(popis_rezimu().starts_with("KLÍČ z karty"));
    }
}

//! **H350 – aktualizácie obrazu u používateľa z podpísaného kanála GitHubu** (`rezim=pouzivatel`, H340).
//!
//! Vlastník 21. 12. 2026 (kľúč pre rodinu kamaráta – X96 Max Plus): „to je podstatné, aby sa vedela updatnúť“.
//! Človek, ktorý krabičku dostane, nič nenastaví ani neprepíše; obraz u používateľa nemá zberač, takže ponuku R264
//! nikdy nedostane. Preto:
//!
//! 1. **Kedy sa pýta:** prvý raz [`PRVA_KONTROLA_PO`] (10 min) po zapnutí klienta, potom raz za [`KAZDYCH`] (24 h);
//!    po chybe siete o [`PO_CHYBE_SIETE`] (1 h). Len **mimo filmu** a **pod prahom tepla** ([`smie_stahovat`]);
//!    sťahovanie sa preruší, keď medzitým začne film.
//! 2. **Čo pošle:** len požiadavky HTTPS GET na verejné vydanie `pouzivatel-stabilne` (vlastné HTTPS, autority
//!    Mozilla) – **žiadne údaje, žiadne identifikátory, žiadna telemetria**.
//! 3. **Čo overí** ([`sklenik_korene::kanal`]): podpis ECDSA P-256 stavu `stav-pouzivatel.txt` verejným kľúčom
//!    zostaveným v programe, kanál, druh `klic`, procesor, novšiu verziu (aj čas zostavenia), veľkosť a BLAKE3 každého
//!    súboru. Podpis chýba alebo nesedí, BLAKE3 nesedí → **nič sa neinštaluje**, riadok do denníka. Vydanie zatiaľ
//!    nie je (404 – celé Vianoce) → nič, tichý riadok raz za deň.
//! 4. **Inštalácia** je cesta R264 ([`crate::aktualizacia::priprav_z_kanala`]): zápis na spúšťací disk, reštart
//!    **len keď sa nepozerá** ([`smie_restart`]: televízor v pohotovosti alebo vypnutý obraz, prípadne noc 3–5 h; vždy
//!    bez filmu a bez klávesu 10 min), verzia na skúške, potvrdenie posudkom zdravia + 15 min behu, inak návrat
//!    na poslednú potvrdenú verziu alebo KLÍČ z karty. Zlyhaná verzia sa už nikdy znova nenainštaluje. U-Boot sa
//!    touto cestou nikdy nemení; **H361:** jadro a popis hardvéru Amlogic (X96, C4) z toho istého podpísaného stavu
//!    cestou H262 ([`crate::jadro_amlogic::z_kanala`]) – len keď KLÍČ nič nové nemá ([`jadro_smie`]).
//!
//! Vypnutie: `aktualizacie_pouzivatel=nie` v SKLENIK.TXT (predvolené zapnuté; Zapisovač ho nemení).
//!
//! **H356 – spevnenie (posudok poradcu, kľúč ide 24. 12. do rodiny – X96 bez chladenia):**
//!
//! - **brána tepla** = začiatok brzdenia strážcu ([`prah_stahovania`]: strop − 4 °C, S905X3 v režime používateľa
//!   78 °C) – nie cieľ 65 °C, okolo ktorého krabička bežne je; po [`TEPLO_DNI`] dňoch odkladov teplom sa sťahuje pri
//!   vypnutom obraze vždy, len pod stropom (82 °C);
//! - **zápis na kľúč len v okne** ([`okno_zapisu`]; `aktualizacia/` je na 1., zavádzacom oddiele – výpadok prúdu pri
//!   zápise): 10 min po vypnutí obrazu, v noci 3–5 h, alebo po [`OKNO_DNI`] dňoch čakania kedykoľvek mimo filmu;
//! - **skúšobný kanál** `kanal_pouzivatel=skuska` → vydanie `pouzivatel-skuska` (všetko ostatné rovnaké);
//! - **núdzová cesta**: keď overenie certifikátu GitHubu zlyhá [`TLS_DNI`] dni po sebe (zlé hodiny, staré koreňové
//!   autority), sťahuje sa bez overenia certifikátu ([`BezAutority`]) – obsah chráni podpis ECDSA a BLAKE3, staršiu
//!   verziu nepustí čas zostavenia (tá istá cesta [`kolo`]); riadok `AKTUALIZACIA_NUDZA tls=…`;
//! - počítadlá dní ([`Dni`]) prežijú reštart – súbor `aktualizacia/kanal.txt` (zapisuje sa len pri zmene).

use crate::linux::hlas;
use crate::strazca::{BRZDENIE_POD_STROPOM, Profil};
use sklenik_korene::aktualizacia::Stiahnuty;
use sklenik_korene::kanal::{self, Posudok};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Prvá kontrola po zapnutí klienta (štart krabičky – sieť a čas zo siete sú už hore).
pub const PRVA_KONTROLA_PO: Duration = Duration::from_secs(10 * 60);
/// Ďalšie kontroly.
pub const KAZDYCH: Duration = Duration::from_secs(24 * 3600);
/// Po chybe siete (bez internetu, zlý čas, GitHub nedostupný) a chybe zápisu na kartu.
pub const PO_CHYBE_SIETE: Duration = Duration::from_secs(3600);
/// Po prerušení filmom alebo teplom.
const PO_PRERUSENI: Duration = Duration::from_secs(10 * 60);
/// **H356:** brána tepla pre sťahovanie a zápis – začiatok brzdenia strážcu (S905X3 v režime používateľa 82 − 4 =
/// 78 °C; H353 dal používateľovi cieľ 65 °C, takže predošlá pevná hranica 65 °C by aktualizáciu mohla odkladať
/// navždy). Berie sa z profilu strážcu, nie konštantou.
pub fn prah_stahovania(p: Profil) -> f64 {
    p.strop - BRZDENIE_POD_STROPOM
}
/// **H356:** po toľkých dňoch odkladov teplom ([`Dni`]: 1 = prvý odklad, 2 = o 24 h behu alebo v ďalší deň/štart) sa
/// sťahuje pri vypnutom obraze vždy, len pod stropom profilu.
pub const TEPLO_DNI: u32 = 2;
/// **H356:** zápis na kľúč kedykoľvek mimo filmu po toľkých dňoch čakania na okno (1. deň = 1 → po 3 dňoch 4).
pub const OKNO_DNI: u32 = 4;
/// **H356:** núdzová cesta bez overenia certifikátu po toľkých dňoch zlyhaného overenia po sebe.
pub const TLS_DNI: u32 = 3;
/// **H356:** zápis na kľúč najskôr toľko po vypnutí obrazu (človek už odišiel, krabička sa nevypína spolu s TV).
pub const OBRAZ_VYPNUTY_PRED_ZAPISOM: Duration = Duration::from_secs(10 * 60);
/// **H356:** jeden „deň“ počítadla [`Dni`] pri nepretržitom behu.
const DEN: Duration = Duration::from_secs(24 * 3600);
/// Po čakaní na okno zápisu (nová verzia je, ale nie je čas zapisovať) – stav kanála sa znova pozrie o toľko.
const PO_CAKANI_NA_OKNO: Duration = Duration::from_secs(10 * 60);
/// Bez klávesu aspoň toľko pred reštartom do novej verzie.
const NECINNOST_PRED_RESTARTOM: Duration = Duration::from_secs(10 * 60);
/// Noc, keď smie prísť reštart aj pri zapnutom obraze (miestny čas, hodiny od – do).
const NOC: std::ops::Range<i64> = 3 * 3600..5 * 3600;
/// Najväčší súbor balíka (ochrana pamäte – celý balík má strop `NAJVIAC_BALIK_B`).
const NAJVIAC_SUBOR_B: usize = 96 << 20;

/// Stav krabičky z hlavnej slučky (posledný krok).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))] // hlási ho hlavná slučka s Domovom (64-bit)
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stav {
    /// film v Domove, film skúšky alebo hybrid
    pub film: bool,
    /// televízor v pohotovosti (CEC) alebo obraz vypnutý pre nečinnosť
    pub obraz_vypnuty: bool,
    /// od posledného klávesu
    pub necinnost: Duration,
    /// miestny čas v sekundách (len s časom zo siete)
    pub miestne_s: Option<i64>,
    /// teplota procesora °C
    pub teplota: Option<f64>,
}

static STAV: Mutex<Option<Stav>> = Mutex::new(None);
/// **H356:** od kedy je obraz vypnutý (pre okno zápisu – [`OBRAZ_VYPNUTY_PRED_ZAPISOM`]).
static OBRAZ_VYPNUTY_OD: Mutex<Option<Instant>> = Mutex::new(None);

/// Hlavná slučka hlási stav krabičky (každý krok). V obraze u používateľa podľa neho stráži reštart do pripravenej
/// verzie; krabičky vlastníka (so zberačom) sa to netýka.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn stav(s: Stav) {
    if !crate::aktualizacia::bez_zberaca() {
        return;
    }
    *crate::posledna_sanca::zamkni(&STAV) = Some(s);
    {
        let mut od = crate::posledna_sanca::zamkni(&OBRAZ_VYPNUTY_OD);
        *od = if s.obraz_vypnuty { Some(od.unwrap_or_else(Instant::now)) } else { None };
    }
    crate::aktualizacia::smie_restart_bez_zberaca(smie_restart(&s));
    // H361: pripravené jadro Amlogic čaká na reštart do skúšky – keď sa nepozerá
    crate::jadro_amlogic::krok_bez_zberaca();
}

fn posledny_stav() -> Option<Stav> {
    *crate::posledna_sanca::zamkni(&STAV)
}

/// Ako dlho je obraz vypnutý (0 – zapnutý alebo nehlásený).
fn obraz_vypnuty_dlho() -> Duration {
    crate::posledna_sanca::zamkni(&OBRAZ_VYPNUTY_OD).map_or(Duration::ZERO, |t| t.elapsed())
}

/// Nepozerá sa – smie prísť reštart do pripravenej verzie: nikdy počas filmu, nikdy do 10 min od klávesu; televízor
/// v pohotovosti (vypnutý obraz) alebo noc 3–5 h.
pub fn smie_restart(s: &Stav) -> bool {
    !s.film
        && s.necinnost >= NECINNOST_PRED_RESTARTOM
        && (s.obraz_vypnuty || s.miestne_s.is_some_and(|m| NOC.contains(&m.rem_euclid(86_400))))
}

/// Smie sa práve sťahovať? Hlavná slučka už stav hlásila, nebeží film a teplota je pod [`prah_stahovania`]
/// profilu `p`. **H356:** po [`TEPLO_DNI`] dňoch odkladov teplom (`teplo_dni`) aj nad prahom, keď je obraz vypnutý
/// a teplota je pod stropom profilu (sťahovanie je ľahká práca – sieť a BLAKE3).
pub fn smie_stahovat(s: Option<Stav>, p: Profil, teplo_dni: u32) -> bool {
    s.is_some_and(|s| {
        !s.film
            && s.teplota.is_none_or(|t| {
                t < prah_stahovania(p) || (teplo_dni >= TEPLO_DNI && s.obraz_vypnuty && t < p.strop)
            })
    })
}

/// **H356:** je krabička nad prahom tepla (a inak by sťahovala)? – deň odkladu teplom.
pub fn odklad_teplom(s: Option<Stav>, p: Profil) -> bool {
    s.is_some_and(|s| !s.film && s.teplota.is_some_and(|t| t >= prah_stahovania(p)))
}

/// **H356 – okno zápisu na kľúč:** priečinok `aktualizacia/` je na 1., zavádzacom oddiele kľúča; výpadok prúdu pri
/// zápise je riziko. Zapisuje sa len mimo filmu a len: [`OBRAZ_VYPNUTY_PRED_ZAPISOM`] (10 min) po vypnutí obrazu,
/// v noci 3–5 h (čas zo siete), alebo po [`OKNO_DNI`] dňoch čakania (`okno_dni`) kedykoľvek.
pub fn okno_zapisu(s: &Stav, obraz_vypnuty: Duration, okno_dni: u32) -> bool {
    !s.film
        && ((s.obraz_vypnuty && obraz_vypnuty >= OBRAZ_VYPNUTY_PRED_ZAPISOM)
            || s.miestne_s.is_some_and(|m| NOC.contains(&m.rem_euclid(86_400)))
            || okno_dni >= OKNO_DNI)
}

/// **H356:** počítadlo dní, počas ktorých jav trvá (odklad teplom, čakanie na okno, zlyhané overenie certifikátu).
/// Deň pribudne pri prvom výskyte po štarte a potom každých 24 h nepretržitého výskytu – krabička rodiny býva
/// vypínaná, preto sa počet ukladá na kľúč ([`Pamat`]) a nový štart je nový deň.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Dni {
    pub pocet: u32,
    naposledy: Option<Instant>,
}

impl Dni {
    pub fn z(pocet: u32) -> Dni {
        Dni { pocet, naposledy: None }
    }

    /// Jav trvá v čase `teraz`. Vráti `true`, keď pribudol deň (treba uložiť).
    pub fn zaznamenaj(&mut self, teraz: Instant) -> bool {
        if self.naposledy.is_some_and(|t| teraz.saturating_duration_since(t) < DEN) {
            return false;
        }
        self.naposledy = Some(teraz);
        self.pocet = self.pocet.saturating_add(1);
        true
    }

    /// Jav skončil. Vráti `true`, keď sa počet zmenil (treba uložiť).
    pub fn zrus(&mut self) -> bool {
        self.naposledy = None;
        std::mem::take(&mut self.pocet) != 0
    }
}

/// **H356:** počty dní klienta – súbor `aktualizacia/kanal.txt` na spúšťacom kľúči (prežije vypnutie).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pamat {
    pub teplo: u32,
    pub okno: u32,
    pub tls: u32,
}

impl Pamat {
    pub fn z_textu(t: &str) -> Pamat {
        let mut p = Pamat::default();
        for r in t.lines() {
            let cislo = |h: &str| h.trim().parse::<u32>().unwrap_or(0).min(1000);
            match r.split_once('=') {
                Some(("teplo", h)) => p.teplo = cislo(h),
                Some(("okno", h)) => p.okno = cislo(h),
                Some(("tls", h)) => p.tls = cislo(h),
                _ => {}
            }
        }
        p
    }

    pub fn do_textu(&self) -> String {
        format!(
            "# ORCHIDEA – kanál aktualizácií obrazu u používateľa (H356): dni odkladu. Zmazanie = od nuly.\n\
             teplo={}\nokno={}\ntls={}\n",
            self.teplo, self.okno, self.tls
        )
    }
}

/// Odkiaľ sa berú súbory vydania – GitHub ([`GitHub`]) alebo skúšobný zdroj v testoch (bez siete).
pub trait Zdroj {
    /// Súbor vydania (meno súboru, najviac bajtov): `Ok(None)` = nie je (404).
    fn ziskaj(&mut self, subor: &str, najviac: usize) -> Result<Option<Vec<u8>>, String>;
}

/// **H360:** zdroj, ktorý si zapamätá stiahnutý stav kanála a jeho podpis – po kole sa z nich vezmú podpísané
/// nastavenia na diaľku ([`crate::hlasenia_von::nastavenia_z_kanala`]), aj keď stav nenesie novú verziu.
pub struct Zachytavac<'a> {
    vnutorny: &'a mut dyn Zdroj,
    pub stav: Option<Vec<u8>>,
    pub podpis: Option<String>,
}

impl<'a> Zachytavac<'a> {
    pub fn novy(vnutorny: &'a mut dyn Zdroj) -> Zachytavac<'a> {
        Zachytavac { vnutorny, stav: None, podpis: None }
    }
}

impl Zdroj for Zachytavac<'_> {
    fn ziskaj(&mut self, subor: &str, najviac: usize) -> Result<Option<Vec<u8>>, String> {
        let r = self.vnutorny.ziskaj(subor, najviac);
        if let Ok(Some(d)) = &r {
            if subor == kanal::STAV {
                self.stav = Some(d.clone());
            } else if subor == kanal::PODPIS {
                self.podpis = Some(String::from_utf8_lossy(d).into_owned());
            }
        }
        r
    }
}

/// Výsledok jednej kontroly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vysledok {
    /// Vydanie zatiaľ nie je (404) – nič.
    NieJe,
    /// Nič nové (rovnaká alebo staršia verzia…).
    Nic(String),
    /// Podpis chýba alebo nesedí, stav alebo súbor nesedí – nič sa neinštaluje.
    Odmietnute(String),
    /// Verzia stiahnutá, overená a na karte – reštart, keď sa nepozerá.
    Pripravena(String),
    /// Verzia tu predtým zlyhala – nikdy znova.
    Zlyhala(String),
    /// Chyba siete alebo karty – skúsi sa o hodinu.
    Chyba(String),
    /// Prerušené (film, teplo) – skúsi sa o chvíľu.
    Prerusene,
    /// **H356:** novšia verzia je, ale nie je okno zápisu na kľúč ([`okno_zapisu`]) – nič sa nestiahlo.
    CakaNaOkno(String),
}

/// Sťahovanie overenej verzie (volá ho cesta R264 až po kontrole, že verzia tu nezlyhala).
pub type Stiahni<'a> = dyn FnMut() -> Result<Stiahnuty, String> + 'a;
/// Príprava verzie na karte: (verzia, sťahovanie) → `Ok(true)` pripravená, `Ok(false)` predtým zlyhala.
pub type Priprav<'a> = dyn FnMut(&str, &mut Stiahni<'_>) -> Result<bool, String> + 'a;

/// Jedna kontrola kanála (čistá logika): stav a podpis zo `zdroj`, posudok, súbory a ich BLAKE3, potom `priprav`
/// (verzia, sťahovanie) – v KLÍČI [`crate::aktualizacia::priprav_z_kanala`]. `odmietnute` – verzie, ktoré tu už
/// zlyhali; `pokracuj` sa pýta pred každým súborom; **H356:** `okno` – smie sa teraz zapisovať na kľúč (pýta sa až
/// keď je novšia verzia; inak [`Vysledok::CakaNaOkno`] a nič sa nesťahuje).
#[allow(clippy::too_many_arguments)]
pub fn kolo(
    zdroj: &mut dyn Zdroj,
    kluc: &str,
    arch: &str,
    verzia: &str,
    cas: u64,
    odmietnute: &[String],
    pokracuj: &mut dyn FnMut() -> bool,
    okno: &mut dyn FnMut() -> bool,
    priprav: &mut Priprav<'_>,
) -> Vysledok {
    let stav = match zdroj.ziskaj(kanal::STAV, kanal::NAJVIAC_STAV_B) {
        Ok(Some(s)) => s,
        Ok(None) => return Vysledok::NieJe,
        Err(e) => return Vysledok::Chyba(format!("{}: {e}", kanal::STAV)),
    };
    let podpis = match zdroj.ziskaj(kanal::PODPIS, kanal::NAJVIAC_STAV_B) {
        Ok(p) => p.map(|p| String::from_utf8_lossy(&p).into_owned()),
        Err(e) => return Vysledok::Chyba(format!("{}: {e}", kanal::PODPIS)),
    };
    let b = match kanal::posud(&stav, podpis.as_deref(), kluc, arch, verzia, cas, odmietnute) {
        Posudok::Novsia(b) => b,
        Posudok::Nic(r) => return Vysledok::Nic(r),
        Posudok::Odmietnuty(r) => return Vysledok::Odmietnute(r),
    };
    if !pokracuj() {
        return Vysledok::Prerusene;
    }
    if !okno() {
        return Vysledok::CakaNaOkno(b.verzia);
    }
    let mut chyba_suboru: Option<Vysledok> = None;
    let r = priprav(&b.verzia, &mut || {
        let mut ziskaj = |m: &str, n: usize| match zdroj.ziskaj(m, n.min(NAJVIAC_SUBOR_B)) {
            Ok(Some(d)) => Ok(d),
            Ok(None) => Err(format!("{m}: vo vydaní chýba (404)")),
            Err(e) => {
                chyba_suboru = Some(Vysledok::Chyba(format!("{m}: {e}")));
                Err(format!("{m}: {e}"))
            }
        };
        kanal::stiahni_subory(&b, &mut ziskaj, &mut *pokracuj)
    });
    match r {
        Ok(true) => Vysledok::Pripravena(b.verzia),
        Ok(false) => Vysledok::Zlyhala(b.verzia),
        Err(_) if chyba_suboru.is_some() => chyba_suboru.unwrap_or(Vysledok::Prerusene),
        Err(e) if e.starts_with("prerušené") => Vysledok::Prerusene,
        // chýbajúci súbor, nesediaci BLAKE3 alebo veľkosť, nepovolený obsah balíka – nič sa nenainštalovalo
        Err(e)
            if e.contains("BLAKE3") || e.contains("404") || e.contains("veľkosť") || e.contains("balík") =>
        {
            Vysledok::Odmietnute(format!("verzia {}: {e}; nič sa neinštaluje", b.verzia))
        }
        Err(e) => Vysledok::Chyba(format!("verzia {}: {e}", b.verzia)),
    }
}

/// **H356 – núdzové „overenie“ servera bez autorít a bez času:** certifikát servera sa len rozoberie a jeho kľúčom
/// sa overia podpisy výmeny TLS (spojenie je šifrované), ale reťaz k autorite, platnosť ani meno sa neoverujú.
/// Použije sa len v núdzi ([`TLS_DNI`] dni zlyhaného overenia po sebe – zlé hodiny, staré koreňové autority);
/// obsah chráni podpis ECDSA stavu kanála a BLAKE3 každého súboru, staršiu verziu nepustí čas zostavenia.
pub struct BezAutority {
    podpisy: orchidea_siet::x509::Overenie,
}

impl BezAutority {
    pub fn nove() -> BezAutority {
        BezAutority { podpisy: orchidea_siet::x509::Overenie::nove(&[], 0).0 }
    }
}

impl orchidea_siet::tls::Overovac for BezAutority {
    fn over_retaz(&self, retaz: &[Vec<u8>], _meno: &str) -> Result<orchidea_siet::tls::VerejnyKluc, String> {
        let list = retaz.first().ok_or("prázdna reťaz")?;
        orchidea_siet::x509::Certifikat::precitaj(list)
            .map(|c| c.kluc)
            .map_err(|e| format!("certifikát servera: {e}"))
    }

    fn over_podpis(
        &self,
        kluc: &orchidea_siet::tls::VerejnyKluc,
        schema: u16,
        sprava: &[u8],
        podpis: &[u8],
    ) -> Result<(), String> {
        self.podpisy.over_podpis(kluc, schema, sprava, podpis)
    }

    fn over_podpis_tls12(
        &self,
        kluc: &orchidea_siet::tls::VerejnyKluc,
        schema: u16,
        sprava: &[u8],
        podpis: &[u8],
    ) -> Result<(), String> {
        self.podpisy.over_podpis_tls12(kluc, schema, sprava, podpis)
    }
}

/// GitHub cez vlastné HTTPS KLÍČa (overenie autorít Mozilla s časom systému); len GET, bez polí navyše.
/// **H356:** `znacka` – kanál ([`kanal::znacka`]); `nudza` – bez overenia certifikátu ([`BezAutority`]);
/// po požiadavke `tls_chyba` (overenie certifikátu zlyhalo) a `odpoved` (server odpovedal – overenie prešlo).
pub struct GitHub {
    pub znacka: &'static str,
    pub nudza: bool,
    pub tls_chyba: Option<String>,
    pub odpoved: bool,
}

impl GitHub {
    pub fn novy(znacka: &'static str, nudza: bool) -> GitHub {
        GitHub { znacka, nudza, tls_chyba: None, odpoved: false }
    }
}

/// **H356:** je chyba HTTP zlyhaným overením certifikátu servera (nie výpadkom siete)?
pub fn je_chyba_certifikatu(e: &orchidea_siet::http::Chyba) -> bool {
    matches!(e, orchidea_siet::http::Chyba::Tls(orchidea_siet::tls::Chyba::Overenie(_)))
}

impl Zdroj for GitHub {
    fn ziskaj(&mut self, subor: &str, najviac: usize) -> Result<Option<Vec<u8>>, String> {
        use orchidea_siet::http;
        let teraz = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let (mozilla, _) = orchidea_siet::x509::Overenie::mozilla(teraz);
        let nudzove = BezAutority::nove();
        let overenie: &dyn orchidea_siet::tls::Overovac = if self.nudza { &nudzove } else { &mozilla };
        let nastavenie = http::Nastavenie {
            cakanie: Duration::from_secs(15),
            necinnost: Duration::from_secs(30),
            presmerovani: 3,
            overenie: Some(overenie),
        };
        let mut preloz = |meno: &str| http::preloz_systemom(meno).map_err(http::Chyba::Spojenie);
        let mut odp = http::stiahni_s(&kanal::adresa_v(self.znacka, subor), &[], &mut preloz, nastavenie)
            .map_err(|e| {
                if je_chyba_certifikatu(&e) {
                    self.tls_chyba = Some(e.to_string());
                }
                e.to_string()
            })?;
        self.odpoved = true;
        match odp.hlavicka.stav {
            200 => odp.telo.cele(najviac).map(Some).map_err(|e| format!("telo: {e}")),
            404 => Ok(None),
            s => Err(format!("GitHub odpovedal {s}")),
        }
    }
}

/// Spustí klienta kanála (vlákno s nízkou prioritou) – KLÍČ v obraze u používateľa s `aktualizacie_pouzivatel` ≠ nie.
/// **H356:** `skuska` – `kanal_pouzivatel=skuska` (vydanie [`kanal::ZNACKA_SKUSKA`]).
pub fn spusti(skuska: bool) {
    let r = std::thread::Builder::new().name("kanal-pouzivatel".into()).spawn(move || {
        let _ = crate::sys::nizka_priorita();
        let model = std::fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
        let profil = Profil::pre_model_v_rezime(model.trim_end_matches('\0'), true);
        let znacka = kanal::znacka(skuska);
        hlas(&format!(
            "aktualizácie (H350, H356): obraz u používateľa – podpísaný kanál {znacka} (GitHub, len GET), prvá \
             kontrola o 10 min, potom raz za 24 h; sťahovanie pod {:.0} °C (strop {:.0} °C), zápis na kľúč 10 min \
             po vypnutí obrazu, v noci 3–5 h alebo po 3 dňoch čakania; reštart len keď sa nepozerá",
            prah_stahovania(profil),
            profil.strop
        ));
        std::thread::sleep(PRVA_KONTROLA_PO);
        let p = crate::aktualizacia::citaj_subor_kanala().map(|t| Pamat::z_textu(&t)).unwrap_or_default();
        let (mut teplo, mut okno, mut tls) = (Dni::z(p.teplo), Dni::z(p.okno), Dni::z(p.tls));
        let uloz = |teplo: &Dni, okno: &Dni, tls: &Dni| {
            let p = Pamat { teplo: teplo.pocet, okno: okno.pocet, tls: tls.pocet };
            if let Err(e) = crate::aktualizacia::zapis_subor_kanala(&p.do_textu()) {
                hlas(&format!("aktualizácie (H356): dni odkladu sa nedajú uložiť ({e})"));
            }
        };
        let mut dalsia = Instant::now();
        let mut odmietnute: Vec<String> = Vec::new();
        let mut caka_na_okno = false;
        loop {
            // čas kontroly, bez filmu, pod prahom tepla a – keď novšia verzia čaká – okno zápisu na kľúč
            loop {
                let teraz = Instant::now();
                let s = posledny_stav();
                if teraz >= dalsia {
                    let mut zmena = odklad_teplom(s, profil) && teplo.zaznamenaj(teraz);
                    if caka_na_okno {
                        zmena |= okno.zaznamenaj(teraz);
                    }
                    if zmena {
                        uloz(&teplo, &okno, &tls);
                    }
                    let v_okne = !caka_na_okno || s.is_some_and(|s| okno_zapisu(&s, obraz_vypnuty_dlho(), okno.pocet));
                    if smie_stahovat(s, profil, teplo.pocet) && v_okne {
                        if !odklad_teplom(s, profil) && teplo.zrus() {
                            uloz(&teplo, &okno, &tls);
                        }
                        break;
                    }
                }
                std::thread::sleep(Duration::from_secs(60));
            }
            let (teplo_dni, okno_dni) = (teplo.pocet, okno.pocet);
            let pokracuj = || smie_stahovat(posledny_stav(), profil, teplo_dni);
            let v_okne = || posledny_stav().is_some_and(|s| okno_zapisu(&s, obraz_vypnuty_dlho(), okno_dni));
            // H361: jadro Amlogic z toho istého podpísaného stavu (len keď KLÍČ nič nové nemá)
            let mut jadro: Option<crate::jadro_amlogic::VysledokKanala> = None;
            let (v, zmena) = kontrola_s_nudzou(&mut tls, Instant::now(), &mut |nudza| {
                let mut gh = GitHub::novy(znacka, nudza);
                // H360: stav a podpis si zapamätá – nastavenia na diaľku platia aj bez novej verzie
                let mut z = Zachytavac::novy(&mut gh);
                let v = kolo(
                    &mut z,
                    kanal::VEREJNY_KLUC,
                    crate::aktualizacia::arch(),
                    crate::aktualizacia::verzia(),
                    crate::aktualizacia::cas(),
                    &odmietnute,
                    &mut || pokracuj(),
                    &mut || v_okne(),
                    &mut |v, stiahni| crate::aktualizacia::priprav_z_kanala(v, stiahni),
                );
                let (stav, podpis) = (z.stav.take(), z.podpis.take());
                if let Some(stav) = &stav {
                    crate::hlasenia_von::nastavenia_z_kanala(stav, podpis.as_deref());
                }
                jadro = None;
                if jadro_smie(&v)
                    && let Some(stav) = &stav
                {
                    jadro = crate::jadro_amlogic::z_kanala(&mut gh, stav, podpis.as_deref(), &pokracuj, &v_okne);
                }
                (v, gh.tls_chyba, gh.odpoved)
            });
            if zmena {
                uloz(&teplo, &okno, &tls);
            }
            let jadro_caka = matches!(jadro, Some(crate::jadro_amlogic::VysledokKanala::CakaNaOkno(_)));
            if !matches!(v, Vysledok::CakaNaOkno(_) | Vysledok::Chyba(_) | Vysledok::Prerusene) && !jadro_caka {
                caka_na_okno = false;
                if okno.zrus() {
                    uloz(&teplo, &okno, &tls);
                }
            }
            let dalsia_jadro = jadro.as_ref().map(|j| {
                if jadro_caka {
                    caka_na_okno = true;
                    if okno.zaznamenaj(Instant::now()) {
                        uloz(&teplo, &okno, &tls);
                    }
                }
                let (riadok, po) = riadok_jadra(j, okno.pocet);
                hlas(&format!("aktualizácie (H361): jadro Amlogic – {riadok}"));
                po
            });
            let (riadok, po) = match &v {
                Vysledok::NieJe => {
                    (format!("vydanie {znacka} zatiaľ nie je (404) – nič sa nemení"), KAZDYCH)
                }
                Vysledok::Nic(r) => (format!("nič nové – {r}"), KAZDYCH),
                Vysledok::Odmietnute(r) => (format!("ODMIETNUTÉ – {r}"), KAZDYCH),
                Vysledok::Pripravena(v) => {
                    (format!("verzia {v} pripravená – reštart, keď sa nepozerá (skúška, návrat R264)"), KAZDYCH)
                }
                Vysledok::Zlyhala(v) => {
                    odmietnute.push(v.clone());
                    (format!("verzia {v} tu predtým zlyhala – nenainštaluje sa"), KAZDYCH)
                }
                Vysledok::Chyba(e) => (format!("{e} – znova o 1 h"), PO_CHYBE_SIETE),
                Vysledok::Prerusene => ("prerušené (film alebo teplo) – znova o 10 min".into(), PO_PRERUSENI),
                Vysledok::CakaNaOkno(v) => {
                    caka_na_okno = true;
                    if okno.zaznamenaj(Instant::now()) {
                        uloz(&teplo, &okno, &tls);
                    }
                    (
                        format!(
                            "verzia {v} čaká na okno zápisu na kľúč (10 min po vypnutí obrazu, noc 3–5 h; deň \
                             čakania {} z {OKNO_DNI})",
                            okno.pocet
                        ),
                        PO_CAKANI_NA_OKNO,
                    )
                }
            };
            hlas(&format!("aktualizácie (H350): {riadok}"));
            // H357: výsledok do počítadiel čiernej skrinky (len slovo – nič o obsahu)
            crate::cierna_skrinka::udalost(crate::cierna_skrinka::Udalost::Aktualizacia(match &v {
                Vysledok::NieJe => "nie_je",
                Vysledok::Nic(_) => "nic",
                Vysledok::Odmietnute(_) => "odmietnuta",
                Vysledok::Pripravena(_) => "pripravena",
                Vysledok::Zlyhala(_) => "zlyhala",
                Vysledok::Chyba(_) => "chyba_siete",
                Vysledok::Prerusene => "prerusena",
                Vysledok::CakaNaOkno(_) => "caka_na_okno",
            }));
            // H361: skôr, keď to chce jadro (okno zápisu, prerušenie, chyba siete)
            dalsia = Instant::now() + dalsia_jadro.map_or(po, |j| j.min(po));
        }
    });
    if let Err(e) = r {
        hlas(&format!("aktualizácie (H350): vlákno kanála sa nespustilo ({e})"));
    }
}

/// **H361:** smie sa v tomto kole skúsiť jadro Amlogic? Len keď KLÍČ nič nové nemá (žiadna nová verzia, alebo tu
/// zlyhala) – nikdy popri sťahovaní, čakaní ani príprave novej verzie KLÍČA, ani pri zlom podpise.
pub fn jadro_smie(v: &Vysledok) -> bool {
    matches!(v, Vysledok::Nic(_) | Vysledok::Zlyhala(_))
}

/// **H361:** riadok denníka a čas ďalšej kontroly podľa výsledku jadra (`okno_dni` – deň čakania na okno zápisu).
pub fn riadok_jadra(j: &crate::jadro_amlogic::VysledokKanala, okno_dni: u32) -> (String, Duration) {
    use crate::jadro_amlogic::VysledokKanala as J;
    match j {
        J::Nic(r) => (format!("nič – {r}"), KAZDYCH),
        J::Odmietnute(r) => (format!("ODMIETNUTÉ – {r}"), KAZDYCH),
        J::CakaNaOkno(v) => (
            format!(
                "jadro {v} čaká na okno zápisu (10 min po vypnutí obrazu, noc 3–5 h; deň čakania {okno_dni} \
                 z {OKNO_DNI})"
            ),
            PO_CAKANI_NA_OKNO,
        ),
        J::Pripravena(s, v) => (
            format!(
                "jadro {v} zapísané a overené do sady {} na 2. oddiele – reštart do skúšky, keď sa nepozerá (U-Boot: \
                 počítadlo štartov, strážny časovač; potvrdí posudok zdravia + 15 min + sieť)",
                s.meno()
            ),
            KAZDYCH,
        ),
        J::Chyba(e) => (format!("{e} – znova o 1 h"), PO_CHYBE_SIETE),
        J::Prerusene => ("prerušené (film alebo teplo) – znova o 10 min".into(), PO_PRERUSENI),
    }
}

/// Jedna kontrola: (výsledok, chyba overenia certifikátu, server odpovedal) – podľa toho, či v núdzi.
pub type KoloSNudzou<'a> = dyn FnMut(bool) -> (Vysledok, Option<String>, bool) + 'a;

/// **H356 – núdzová cesta:** kontrola s overením certifikátu (`kolo_s(false)`); keď overenie zlyhá, pribudne deň
/// v `tls` a od [`TLS_DNI`] dní po sebe sa tá istá kontrola hneď zopakuje bez overenia certifikátu
/// (`kolo_s(true)`, riadok [`riadok_nudze`] do denníka). Úspešné overenie (server odpovedal) počítadlo vynuluje –
/// každá ďalšia kontrola skúša najprv bežné overenie. Vráti (výsledok, treba uložiť počítadlo).
pub fn kontrola_s_nudzou(tls: &mut Dni, teraz: Instant, kolo_s: &mut KoloSNudzou<'_>) -> (Vysledok, bool) {
    let (v, chyba, odpoved) = kolo_s(false);
    match chyba {
        Some(e) => {
            let zmena = tls.zaznamenaj(teraz);
            if !pouzi_nudzu(tls.pocet) {
                return (v, zmena);
            }
            hlas(&riadok_nudze(&e, tls.pocet));
            (kolo_s(true).0, zmena)
        }
        None => (v, odpoved && tls.zrus()),
    }
}

/// **H356:** použiť núdzovú cestu bez overenia certifikátu? – po [`TLS_DNI`] dňoch zlyhaného overenia po sebe.
pub fn pouzi_nudzu(tls_dni: u32) -> bool {
    tls_dni >= TLS_DNI
}

/// **H356:** riadok denníka núdzovej cesty: `AKTUALIZACIA_NUDZA tls=<chyba bez medzier> dni=<n> …`.
pub fn riadok_nudze(chyba: &str, dni: u32) -> String {
    let tls: String = chyba.split_whitespace().collect::<Vec<_>>().join("_").chars().take(160).collect();
    format!(
        "AKTUALIZACIA_NUDZA tls={tls} dni={dni} – sťahujem bez overenia certifikátu (obsah chráni podpis ECDSA \
         a BLAKE3, staršiu verziu nepustí čas zostavenia)"
    )
}

#[cfg(test)]
mod skusky {
    use super::*;
    use sklenik_korene::aktualizacia::{self as balik, Balik, Subor};
    use std::collections::HashMap;

    /// Skúšobné vydanie v pamäti; počíta požiadavky.
    #[derive(Default)]
    struct Vydanie {
        subory: HashMap<String, Vec<u8>>,
        ziadosti: Vec<String>,
        chyba_siete: bool,
    }

    impl Zdroj for Vydanie {
        fn ziskaj(&mut self, subor: &str, najviac: usize) -> Result<Option<Vec<u8>>, String> {
            self.ziadosti.push(subor.to_string());
            if self.chyba_siete {
                return Err("spojenie".into());
            }
            Ok(self.subory.get(subor).cloned().filter(|d| d.len() <= najviac))
        }
    }

    /// Profil X96 v režime používateľa (H353: cieľ 65 °C, strop 82 °C).
    fn x96() -> Profil {
        Profil::pre_model_v_rezime("Amediatech X96 Max Plus", true)
    }

    fn par() -> ([u8; 32], String) {
        kanal::par_klucov(&[7; 40])
    }

    /// Podpísané vydanie verzie `verzia` s jedným súborom `init`.
    fn vydanie(verzia: &str, cas: u64, init: &[u8], podpisat: bool) -> Vydanie {
        let (t, _) = par();
        let b = Balik {
            druh: "klic".into(),
            arch: "aarch64".into(),
            verzia: verzia.into(),
            cas,
            subory: vec![Subor {
                cesta: "init".into(),
                velkost: init.len() as u64,
                odtlacok: balik::odtlacok(init),
            }],
        };
        let stav = kanal::stav_z_popisu(&b);
        let mut v = Vydanie::default();
        if podpisat {
            v.subory.insert(kanal::PODPIS.into(), kanal::podpis(&t, stav.as_bytes()).unwrap().into_bytes());
        }
        v.subory.insert(kanal::STAV.into(), stav.into_bytes());
        v.subory.insert("klic-aarch64--init".into(), init.to_vec());
        v
    }

    /// Jedno kolo s bežiacou verziou aaa1111 (čas 1000); `pripravene` zachytí, čo by išlo na kartu.
    fn kolo_s(z: &mut Vydanie, pripravene: &mut Vec<(String, Vec<u8>)>, film: bool) -> Vysledok {
        let (_, kluc) = par();
        kolo(z, &kluc, "aarch64", "aaa1111", 1000, &[], &mut || !film, &mut || true, &mut |v, stiahni| {
            let st = stiahni()?;
            pripravene.push((v.to_string(), st.subory[0].clone()));
            Ok(true)
        })
    }

    #[test]
    fn h350_podpis_dobry_zly_chyba() {
        let mut p = Vec::new();
        // dobrý podpis, novšia verzia → stiahne a odovzdá ceste R264
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        assert_eq!(kolo_s(&mut z, &mut p, false), Vysledok::Pripravena("bbb2222".into()));
        assert_eq!(p, [("bbb2222".to_string(), b"NOVY KLIC".to_vec())]);
        // podpis chýba → nič, súbory sa ani nesťahujú
        p.clear();
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", false);
        assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Odmietnute(e) if e.contains("podpis")));
        assert!(p.is_empty() && !z.ziadosti.iter().any(|s| s.starts_with("klic-")));
        // zlý podpis (stav zmenený po podpise) → nič
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        let stav = String::from_utf8(z.subory[kanal::STAV].clone()).unwrap().replace("cas=2000", "cas=2001");
        z.subory.insert(kanal::STAV.into(), stav.into_bytes());
        assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Odmietnute(e) if e.contains("✗")));
        assert!(p.is_empty() && !z.ziadosti.iter().any(|s| s.starts_with("klic-")));
        // podpis cudzím kľúčom (verejný kľúč kanála v programe) → nič
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        let r = kolo(
            &mut z,
            kanal::VEREJNY_KLUC,
            "aarch64",
            "aaa1111",
            1000,
            &[],
            &mut || true,
            &mut || true,
            &mut |_, _| panic!("nič sa nepripravuje"),
        );
        assert!(matches!(r, Vysledok::Odmietnute(_)));
    }

    /// **H360:** stav len s nastaveniami (bez balíka) – kolo nič nestiahne ani nenainštaluje, zachytávač má stav
    /// a podpis a nastavenia z nich platia; s balíkom a nastaveniami – verzia aj nastavenia.
    #[test]
    fn h360_nastavenia_bez_verzie() {
        let (t, kluc) = par();
        let mut n = kanal::NastaveniaKanala { cas: 1_797_900_000, ..kanal::NastaveniaKanala::default() };
        n.hodnoty.insert("hlasenia_suhrn_dni".into(), "2".into());
        let stav = kanal::stav_s_nastaveniami(None, &n);
        let mut v = Vydanie::default();
        v.subory.insert(kanal::PODPIS.into(), kanal::podpis(&t, stav.as_bytes()).unwrap().into_bytes());
        v.subory.insert(kanal::STAV.into(), stav.clone().into_bytes());
        let mut p = Vec::new();
        let mut z = Zachytavac::novy(&mut v);
        let r =
            kolo(&mut z, &kluc, "aarch64", "aaa1111", 1000, &[], &mut || true, &mut || true, &mut |_, _| {
                p.push(());
                Ok(true)
            });
        assert!(matches!(&r, Vysledok::Nic(d) if d.contains("len nastavenia")), "{r:?}");
        assert!(p.is_empty(), "nič sa nepripravuje");
        let (st, po) = (z.stav.take().unwrap(), z.podpis.take());
        let nn = kanal::nastavenia_zo_stavu(&st, po.as_deref(), &kluc).unwrap().unwrap();
        assert_eq!(nn.hodnoty, n.hodnoty);
        assert_eq!(v.ziadosti, [kanal::STAV, kanal::PODPIS], "len stav a podpis");
        // s balíkom: verzia sa pripraví a nastavenia platia tiež
        let mut v = vydanie("bbb2222", 2000, b"KLIC", false);
        let s2 = kanal::stav_s_nastaveniami(Some(std::str::from_utf8(&v.subory[kanal::STAV]).unwrap()), &n);
        v.subory.insert(kanal::PODPIS.into(), kanal::podpis(&t, s2.as_bytes()).unwrap().into_bytes());
        v.subory.insert(kanal::STAV.into(), s2.into_bytes());
        let mut z = Zachytavac::novy(&mut v);
        let mut pr = Vec::new();
        let r =
            kolo(&mut z, &kluc, "aarch64", "aaa1111", 1000, &[], &mut || true, &mut || true, &mut |v, st| {
                let s = st()?;
                pr.push((v.to_string(), s.subory[0].clone()));
                Ok(true)
            });
        assert_eq!(r, Vysledok::Pripravena("bbb2222".into()));
        let nn = kanal::nastavenia_zo_stavu(&z.stav.take().unwrap(), z.podpis.as_deref(), &kluc).unwrap();
        assert_eq!(nn.unwrap().hodnoty, n.hodnoty);
    }

    #[test]
    fn h350_404_nic() {
        let mut p = Vec::new();
        let mut z = Vydanie::default();
        assert_eq!(kolo_s(&mut z, &mut p, false), Vysledok::NieJe);
        assert_eq!(z.ziadosti, [kanal::STAV], "len jedna malá požiadavka");
        assert!(p.is_empty());
        // chyba siete → skúsi sa o hodinu, nič sa nemení
        let mut z = vydanie("bbb2222", 2000, b"K", true);
        z.chyba_siete = true;
        assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Chyba(_)));
        assert!(p.is_empty());
    }

    #[test]
    fn h350_starsia_alebo_rovnaka_verzia_nic() {
        let mut p = Vec::new();
        for (v, cas) in [("aaa1111", 2000), ("ccc3333", 1000), ("ccc3333", 999)] {
            let mut z = vydanie(v, cas, b"K", true);
            assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Nic(_)), "{v} {cas}");
            assert!(!z.ziadosti.iter().any(|s| s.starts_with("klic-")), "súbory sa nesťahujú");
        }
        assert!(p.is_empty());
        // verzia, ktorá tu zlyhala
        let mut z = vydanie("bbb2222", 2000, b"K", true);
        let (_, kluc) = par();
        let r = kolo(
            &mut z,
            &kluc,
            "aarch64",
            "aaa1111",
            1000,
            &["bbb2222".into()],
            &mut || true,
            &mut || true,
            &mut |_, _| panic!("zlyhaná verzia sa nesťahuje"),
        );
        assert!(matches!(r, Vysledok::Nic(_)));
        // cesta R264 povie „predtým zlyhala“ (stav na karte) → Zlyhala
        let mut z = vydanie("bbb2222", 2000, b"K", true);
        let r =
            kolo(&mut z, &kluc, "aarch64", "aaa1111", 1000, &[], &mut || true, &mut || true, &mut |_, _| {
                Ok(false)
            });
        assert_eq!(r, Vysledok::Zlyhala("bbb2222".into()));
    }

    #[test]
    fn h350_zly_blake3_nic() {
        let mut p = Vec::new();
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        z.subory.insert("klic-aarch64--init".into(), b"NOVY KLIc".to_vec());
        assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Odmietnute(e) if e.contains("BLAKE3")));
        assert!(p.is_empty(), "nič sa nezapísalo");
        // súbor vydania chýba
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        z.subory.remove("klic-aarch64--init");
        assert!(matches!(kolo_s(&mut z, &mut p, false), Vysledok::Odmietnute(e) if e.contains("404")));
        assert!(p.is_empty());
    }

    /// Nikdy počas filmu: nesťahuje sa, sťahovanie sa preruší a reštart nepríde (ani v noci, ani pri vypnutom obraze).
    #[test]
    fn h350_nikdy_pocas_filmu() {
        let mut p = Vec::new();
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        assert_eq!(kolo_s(&mut z, &mut p, true), Vysledok::Prerusene);
        assert!(p.is_empty() && !z.ziadosti.iter().any(|s| s.starts_with("klic-")));
        let pokoj = Stav {
            film: false,
            obraz_vypnuty: true,
            necinnost: Duration::from_secs(3600),
            miestne_s: Some(4 * 3600),
            teplota: Some(50.0),
        };
        assert!(smie_restart(&pokoj) && smie_stahovat(Some(pokoj), x96(), 0));
        let film = Stav { film: true, ..pokoj };
        assert!(!smie_restart(&film), "film – nikdy reštart");
        assert!(!smie_stahovat(Some(film), x96(), 0), "film – nesťahuje sa");
        // kláves pred chvíľou
        assert!(!smie_restart(&Stav { necinnost: Duration::from_secs(60), ..pokoj }));
        // zapnutý obraz cez deň – nie; v noci 3–5 h – áno; o 5:00 už nie
        let den = Stav { obraz_vypnuty: false, miestne_s: Some(20 * 3600), ..pokoj };
        assert!(!smie_restart(&den));
        assert!(smie_restart(&Stav { miestne_s: Some(3 * 3600 + 1), ..den }));
        assert!(!smie_restart(&Stav { miestne_s: Some(5 * 3600), ..den }));
        assert!(!smie_restart(&Stav { miestne_s: None, ..den }), "bez času zo siete len pri vypnutom obraze");
        // horúci procesor (nad začiatkom brzdenia 78 °C) – nesťahuje sa; bez hlásenia hlavnej slučky tiež nie
        assert!(!smie_stahovat(Some(Stav { teplota: Some(79.0), ..pokoj }), x96(), 0));
        assert!(!smie_stahovat(None, x96(), 0));
        // krabička vlastníka (so zberačom): hlásenie stavu nič nemení
        stav(film);
        assert_eq!(posledny_stav(), None);
    }
    /// **H356 U1:** brána tepla zo strážcu – S905X3 v režime používateľa 78 °C (strop 82 − 4); 64 a 70 °C sťahuje,
    /// 79 °C nie; po 24 h odkladov (2 dni) pri vypnutom obraze áno, ale nikdy nad stropom a nikdy počas filmu.
    #[test]
    fn h356_brana_tepla() {
        use crate::strazca::STROP_S905X3_POUZIVATEL;
        assert_eq!(prah_stahovania(x96()), STROP_S905X3_POUZIVATEL - BRZDENIE_POD_STROPOM);
        assert_eq!(prah_stahovania(x96()), 78.0);
        let s = |t: f64, vypnuty: bool| Stav {
            film: false,
            obraz_vypnuty: vypnuty,
            necinnost: Duration::from_secs(3600),
            miestne_s: Some(20 * 3600),
            teplota: Some(t),
        };
        for t in [64.0, 70.0, 77.9] {
            assert!(smie_stahovat(Some(s(t, false)), x96(), 0), "{t} °C");
            assert!(!odklad_teplom(Some(s(t, false)), x96()));
        }
        assert!(!smie_stahovat(Some(s(79.0, false)), x96(), 0), "79 °C – odklad");
        assert!(odklad_teplom(Some(s(79.0, false)), x96()));
        assert!(!smie_stahovat(Some(s(79.0, true)), x96(), 1), "1. deň odkladu – ešte nie");
        assert!(
            smie_stahovat(Some(s(79.0, true)), x96(), TEPLO_DNI),
            "po 24 h odkladov pri vypnutom obraze áno"
        );
        assert!(!smie_stahovat(Some(s(79.0, false)), x96(), TEPLO_DNI), "pri zapnutom obraze nie");
        assert!(!smie_stahovat(Some(s(82.0, true)), x96(), 9), "nad stropom nikdy");
        assert!(!smie_stahovat(Some(Stav { film: true, ..s(64.0, true) }), x96(), 9), "film nikdy");
        assert!(
            !odklad_teplom(Some(Stav { film: true, ..s(79.0, true) }), x96()),
            "film nie je odklad teplom"
        );
        // bez snímača sa sťahuje (ako H350); vývojová krabička (60/72 °C) má prah 68 °C
        assert!(smie_stahovat(Some(Stav { teplota: None, ..s(0.0, false) }), x96(), 0));
        let vyvoj = Profil::pre_model_v_rezime("Amediatech X96 Max Plus", false);
        assert!(!smie_stahovat(Some(s(70.0, false)), vyvoj, 0));
    }

    /// **H356:** počítadlo dní – prvý výskyt po štarte = deň, ďalší až o 24 h; nový štart (zo súboru) = nový deň;
    /// koniec javu vynuluje. Súbor dní tam a späť, poškodený = nuly.
    #[test]
    fn h356_dni_a_pamat() {
        let t0 = Instant::now();
        let mut d = Dni::default();
        assert!(d.zaznamenaj(t0));
        assert!(!d.zaznamenaj(t0 + Duration::from_secs(23 * 3600)));
        assert!(d.zaznamenaj(t0 + DEN));
        assert_eq!(d.pocet, 2);
        let mut po_starte = Dni::z(1);
        assert!(po_starte.zaznamenaj(t0), "nový štart – nový deň");
        assert_eq!(po_starte.pocet, TEPLO_DNI);
        assert!(d.zrus() && d.pocet == 0);
        assert!(!d.zrus(), "nič sa nezmenilo – nič sa nezapisuje");
        let p = Pamat { teplo: 1, okno: 3, tls: 2 };
        assert_eq!(Pamat::z_textu(&p.do_textu()), p);
        assert_eq!(Pamat::z_textu("teplo=x\nokno=-1\ntls=99999\n"), Pamat { teplo: 0, okno: 0, tls: 1000 });
    }

    /// **H356:** okno zápisu na kľúč – 10 min po vypnutí obrazu, noc 3–5 h, po 3 dňoch čakania kedykoľvek; nikdy
    /// počas filmu.
    #[test]
    fn h356_okno_zapisu() {
        let den = Stav {
            film: false,
            obraz_vypnuty: false,
            necinnost: Duration::ZERO,
            miestne_s: Some(20 * 3600),
            teplota: Some(60.0),
        };
        let min = |m: u64| Duration::from_secs(m * 60);
        assert!(!okno_zapisu(&den, min(0), 0), "cez deň pri zapnutom obraze nie");
        let vypnuty = Stav { obraz_vypnuty: true, ..den };
        assert!(!okno_zapisu(&vypnuty, min(9), 0), "9 min po vypnutí obrazu ešte nie");
        assert!(okno_zapisu(&vypnuty, min(10), 0), "10 min po vypnutí obrazu áno");
        assert!(okno_zapisu(&Stav { miestne_s: Some(3 * 3600 + 1800), ..den }, min(0), 0), "noc 3:30");
        assert!(!okno_zapisu(&Stav { miestne_s: Some(5 * 3600), ..den }, min(0), 0), "5:00 už nie");
        assert!(!okno_zapisu(&Stav { miestne_s: None, ..den }, min(0), 0), "bez času zo siete nie je noc");
        assert!(!okno_zapisu(&den, min(0), OKNO_DNI - 1), "3. deň čakania ešte nie");
        assert!(okno_zapisu(&den, min(0), OKNO_DNI), "po 3 dňoch čakania kedykoľvek");
        let film = Stav { film: true, ..vypnuty };
        assert!(!okno_zapisu(&film, min(60), 99), "film nikdy");
        assert!(!okno_zapisu(&Stav { miestne_s: Some(4 * 3600), ..film }, min(60), 99), "ani v noci");
    }

    /// **H356:** mimo okna zápisu sa novšia verzia ani nestiahne (len malý stav a podpis); bez novej verzie sa na okno
    /// nečaká (okno sa ani nepýta).
    #[test]
    fn h356_kolo_caka_na_okno() {
        let (_, kluc) = par();
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        let r =
            kolo(&mut z, &kluc, "aarch64", "aaa1111", 1000, &[], &mut || true, &mut || false, &mut |_, _| {
                panic!("mimo okna sa nič nezapisuje")
            });
        assert_eq!(r, Vysledok::CakaNaOkno("bbb2222".into()));
        assert!(!z.ziadosti.iter().any(|s| s.starts_with("klic-")), "súbory sa nesťahujú");
        for mut z in [Vydanie::default(), vydanie("aaa1111", 2000, b"K", true)] {
            let r = kolo(
                &mut z,
                &kluc,
                "aarch64",
                "aaa1111",
                1000,
                &[],
                &mut || true,
                &mut || panic!("okno"),
                &mut |_, _| panic!("nič"),
            );
            assert!(matches!(r, Vysledok::NieJe | Vysledok::Nic(_)), "{r:?}");
        }
    }

    /// **H356 U3:** simulovaná chyba certifikátu (posunuté hodiny) – 2 dni nič, 3. deň po sebe núdzová cesta bez
    /// overenia certifikátu; podpis, BLAKE3 aj ochrana proti staršej verzii platia aj v núdzi; úspešné overenie
    /// počítadlo vynuluje.
    #[test]
    fn h356_nudzova_cesta_tls() {
        let (_, kluc) = par();
        let chyba = "server sa neoveril: certifikát ešte neplatí (čas zariadenia 0)".to_string();
        let t0 = Instant::now();
        // zdroj: s overením certifikátu vždy chyba (zlé hodiny), v núdzi vydanie `z`
        let kontrola = |tls: &mut Dni, den: u32, z: &mut Vydanie, nudzi: &mut u32| {
            kontrola_s_nudzou(tls, t0 + DEN * den, &mut |nudza| {
                if !nudza {
                    return (Vysledok::Chyba(chyba.clone()), Some(chyba.clone()), false);
                }
                *nudzi += 1;
                let mut p = Vec::new();
                let v = kolo(
                    z,
                    &kluc,
                    "aarch64",
                    "aaa1111",
                    1000,
                    &[],
                    &mut || true,
                    &mut || true,
                    &mut |v, st| {
                        p.push((v.to_string(), st()?.subory[0].clone()));
                        Ok(true)
                    },
                );
                (v, None, true)
            })
        };
        let mut tls = Dni::default();
        let mut nudzi = 0;
        let mut z = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        assert!(matches!(kontrola(&mut tls, 0, &mut z, &mut nudzi), (Vysledok::Chyba(_), true)));
        assert!(
            matches!(kontrola(&mut tls, 0, &mut z, &mut nudzi), (Vysledok::Chyba(_), false)),
            "ten istý deň"
        );
        assert!(matches!(kontrola(&mut tls, 1, &mut z, &mut nudzi), (Vysledok::Chyba(_), true)));
        assert_eq!((tls.pocet, nudzi), (2, 0), "2 dni – ešte bez núdze");
        let (v, zmena) = kontrola(&mut tls, 2, &mut z, &mut nudzi);
        assert_eq!((v, zmena, nudzi), (Vysledok::Pripravena("bbb2222".into()), true, 1), "3. deň – núdza");
        // v núdzi platí podpis, BLAKE3 aj čas zostavenia
        let mut zly_blake3 = vydanie("bbb2222", 2000, b"NOVY KLIC", true);
        zly_blake3.subory.insert("klic-aarch64--init".into(), b"NOVY KLIc".to_vec());
        assert!(
            matches!(kontrola(&mut tls, 3, &mut zly_blake3, &mut nudzi).0, Vysledok::Odmietnute(e) if e.contains("BLAKE3"))
        );
        let mut bez_podpisu = vydanie("bbb2222", 2000, b"NOVY KLIC", false);
        assert!(matches!(kontrola(&mut tls, 4, &mut bez_podpisu, &mut nudzi).0, Vysledok::Odmietnute(_)));
        let mut starsia = vydanie("ccc3333", 999, b"STARY", true);
        assert!(matches!(kontrola(&mut tls, 5, &mut starsia, &mut nudzi).0, Vysledok::Nic(_)), "staršia nie");
        // overenie znova prechádza → počítadlo na nulu, núdza sa nepoužije
        let mut dobre = |nudza: bool| {
            assert!(!nudza, "pri dobrom overení bez núdze");
            (Vysledok::NieJe, None, true)
        };
        assert_eq!(kontrola_s_nudzou(&mut tls, t0, &mut dobre), (Vysledok::NieJe, true));
        assert_eq!(tls.pocet, 0);
        // chyba siete (bez odpovede, bez chyby certifikátu) počítadlo nemení
        let mut tls = Dni::z(2);
        let mut siet = |_: bool| (Vysledok::Chyba("spojenie".into()), None, false);
        assert!(!kontrola_s_nudzou(&mut tls, t0, &mut siet).1);
        assert_eq!(tls.pocet, 2);
        assert!(!pouzi_nudzu(TLS_DNI - 1) && pouzi_nudzu(TLS_DNI));
        let r = riadok_nudze(&chyba, 3);
        assert!(r.starts_with("AKTUALIZACIA_NUDZA tls=server_sa_neoveril:_certifikát"), "{r}");
        assert!(r.contains(" dni=3 "));
    }

    /// **H356 U3:** núdzové overenie servera – certifikát s posunutým časom (zariadenie v roku 1970) bežné overenie
    /// odmietne, núdzové z neho len vezme kľúč (podpisy výmeny TLS ním overí); pokazený certifikát nie.
    #[test]
    fn h356_bez_autority() {
        use orchidea_siet::tls::Overovac;
        let koren = include_bytes!("../../../siet/skusky/koren.der").to_vec();
        let medzi = include_bytes!("../../../siet/skusky/medzi.der").to_vec();
        let list = include_bytes!("../../../siet/skusky/list.der").to_vec();
        let (bezne, _) = orchidea_siet::x509::Overenie::nove(std::slice::from_ref(&koren), 0);
        let e = bezne.over_retaz(&[list.clone(), medzi.clone()], "skuska.orchidea").unwrap_err();
        assert!(e.contains("neplatí"), "{e}");
        let k = BezAutority::nove().over_retaz(&[list.clone(), medzi], "github.com").unwrap();
        assert_eq!(k.kluc, orchidea_siet::x509::Certifikat::precitaj(&list).unwrap().kluc.kluc);
        let stary = include_bytes!("../../../siet/skusky/stary.der").to_vec();
        assert!(BezAutority::nove().over_retaz(&[stary], "x").is_ok(), "aj prepadnutý (staré autority)");
        assert!(BezAutority::nove().over_retaz(&[b"nie je certifikat".to_vec()], "x").is_err());
        assert!(BezAutority::nove().over_retaz(&[], "x").is_err());
        use orchidea_siet::{http, tls};
        assert!(je_chyba_certifikatu(&http::Chyba::Tls(tls::Chyba::Overenie("x".into()))));
        assert!(!je_chyba_certifikatu(&http::Chyba::Tls(tls::Chyba::ZlaVymena)));
        assert!(!je_chyba_certifikatu(&http::Chyba::Spojenie(std::io::Error::other("x"))));
        assert_eq!(GitHub::novy(kanal::znacka(true), false).znacka, "pouzivatel-skuska");
        assert_eq!(GitHub::novy(kanal::znacka(false), true).znacka, kanal::ZNACKA);
    }

    /// **H361:** jadro Amlogic sa v kole skúša len keď KLÍČ nič nové nemá (nikdy popri novej verzii KLÍČA, čakaní na
    /// okno, chybe ani zlom podpise); riadok denníka a čas ďalšej kontroly podľa výsledku jadra.
    #[test]
    fn h361_jadro_len_ked_klic_nic() {
        use crate::jadro_amlogic::{Sada, VysledokKanala as J};
        assert!(jadro_smie(&Vysledok::Nic("x".into())) && jadro_smie(&Vysledok::Zlyhala("v".into())));
        for v in [
            Vysledok::NieJe,
            Vysledok::Odmietnute("podpis".into()),
            Vysledok::Pripravena("v".into()),
            Vysledok::Chyba("siet".into()),
            Vysledok::Prerusene,
            Vysledok::CakaNaOkno("v".into()),
        ] {
            assert!(!jadro_smie(&v), "{v:?}");
        }
        assert_eq!(riadok_jadra(&J::Nic("zhodná".into()), 0).1, KAZDYCH);
        assert_eq!(riadok_jadra(&J::CakaNaOkno("v".into()), 2).1, PO_CAKANI_NA_OKNO);
        assert!(riadok_jadra(&J::CakaNaOkno("v".into()), 2).0.contains("deň čakania 2 z 4"));
        assert_eq!(riadok_jadra(&J::Prerusene, 0).1, PO_PRERUSENI);
        assert_eq!(riadok_jadra(&J::Chyba("x".into()), 0).1, PO_CHYBE_SIETE);
        let (r, po) = riadok_jadra(&J::Pripravena(Sada::B, "v".into()), 0);
        assert!(r.contains("sady B") && po == KAZDYCH);
        assert!(riadok_jadra(&J::Odmietnute("podpis ✗".into()), 0).0.starts_with("ODMIETNUTÉ"));
    }
}

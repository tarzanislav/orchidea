//! **Zdroje pre prehrávač:** z odkazu na film, diel alebo stiahnutý súbor urobí [`Dielo`], ktoré prehrávač otvorí.
//! Adresa ani heslo motor neopustia. Odkazy vybavuje [`crate::riadenie`], volá sa [`crate::hostitel::Hostitel::otvor`].
//!
//! - **Jedno spojenie na účet:** kým dielo zo siete trvá, rad sťahovaní jeho účet nepoužíva ([`crate::rad::Rad::vyhrad`]).
//!   Aj nové otvorenie toho istého diela počká, kým vlákno predošlého spojenie naozaj zavrie.
//! - Čítanie zo siete beží vo vlastnom vlákne ([`lyra_prud::Otvaranie`]) a číta dopredu; prehrávač naň nečaká. Čaká
//!   len pri otvorení, a to sa dá prerušiť ([`Pozeranie::prerus`]).

use crate::rad::{Spojenie, Vyhradenie};
use lyra_iptv::TajnaAdresa;
use lyra_prud::hls::VolbyHls;
use lyra_prud::s3::{NEZNAMY_KONTAJNER, VyberBezServera, poistka_vod};
use lyra_prud::{PopisUlohy, UlohaS3, VolbyVlakna, otvor_ulohu};
use orchidea_media::hls::{HranicaObrazu, HraniceFilmu};
use orchidea_media::kontajner::Kontajner;
use orchidea_media::stopa::Kodek;
use orchidea_siet::tls::Overovac;
use orchidea_siet::x509::Overenie;
use orchidea_tvprogram::Relacia;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Ako dlho sa čaká, kým sťahovanie uvoľní účet.
const UVOLNENIE: Duration = Duration::from_secs(25);
/// Najdlhšie otváranie filmu zo servera.
const OTVORENIE: Duration = Duration::from_secs(60);
const KROK: Duration = Duration::from_millis(20);

/// Otvorí dielo od začiatku. Volá sa aj opakovane (zmena stopy alebo zvukového výstupu), vždy až po zániku
/// predošlého kontajnera. Čaká na server, preto len z vlákna prehrávača.
pub type Otvor = Box<dyn Fn() -> Result<Box<dyn Kontajner>, String> + Send>;

pub enum Zdroj {
    /// súbor na disku, prehrávač si ho otvorí sám
    Subor(PathBuf),
    /// film, diel alebo relácia z archívu; vždy len jedno spojenie
    Siet(Otvor),
    /// živá stanica: jedno spojenie, bez posunu a bez konca
    Zive(Otvor),
}

impl std::fmt::Debug for Zdroj {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Zdroj::Subor(_) => "Subor",
            Zdroj::Siet(_) => "Siet",
            Zdroj::Zive(_) => "Zive",
        })
    }
}

/// Čo prehrať.
#[derive(Debug)]
pub struct Dielo {
    pub nazov: String,
    pub podnazov: Option<String>,
    /// kde človek naposledy skončil (od začiatku diela)
    pub od_ms: u64,
    pub zdroj: Zdroj,
    pub pozeranie: Pozeranie,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chvila {
    /// hrá sa; stačí raz za minútu
    Hra,
    /// pozastavené, zastavené alebo dohrané
    Stoji,
}

/// Kde sa v diele práve je.
#[derive(Debug, Clone)]
pub struct KdeSom {
    /// kľúč položky pre [`crate::miesta`]
    pub kluc: String,
    /// film alebo časť seriálu, keď sa dá rozpoznať
    pub titul: Option<Relacia>,
    pub poloha_ms: u64,
    pub trvanie_ms: Option<u64>,
    pub chvila: Chvila,
}

pub(crate) type Hlas = Arc<dyn Fn(KdeSom) + Send + Sync>;

/// Drží ho ten, kto dielo prehráva. Keď zanikne, sťahovanie z toho istého účtu môže pokračovať.
pub struct Pozeranie {
    pub(crate) kluc: String,
    pub(crate) titul: Option<Relacia>,
    pub(crate) hlas: Hlas,
    pub(crate) zrus: Arc<AtomicBool>,
}

impl std::fmt::Debug for Pozeranie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pozeranie")
    }
}

impl Pozeranie {
    /// Ohlási miesto; program si ho zapamätá, po 90 % je titul pozretý. Nečaká.
    pub fn miesto(&self, poloha_ms: u64, trvanie_ms: Option<u64>, chvila: Chvila) {
        let (kluc, titul) = (self.kluc.clone(), self.titul.clone());
        (self.hlas)(KdeSom { kluc, titul, poloha_ms, trvanie_ms, chvila });
    }

    /// Preruší otváranie, ktoré práve čaká na server. Treba pred zastavením prehrávača, inak by naň čakal aj ten.
    pub fn prerus(&self) {
        self.zrus.store(true, Ordering::SeqCst);
    }
}

impl Drop for Pozeranie {
    fn drop(&mut self) {
        self.prerus();
    }
}

/// Overenie servera pre `https://`.
fn overenie(adresa: &str) -> Option<Arc<dyn Overovac + Send + Sync>> {
    let https = adresa.get(..6).is_some_and(|a| a.eq_ignore_ascii_case("https:"));
    https.then(|| Arc::new(Overenie::mozilla(crate::system::teraz()).0) as _)
}

/// Čo prehrávač na počítači vie; podľa toho sa vyberá kvalita, keď ich server ponúka viac.
fn hranice() -> HraniceFilmu {
    let obraz = |kodek, bitov| HranicaObrazu { kodek, sirka: 3840, vyska: 2160, bitov };
    HraniceFilmu {
        obraz: vec![obraz(Kodek::H264, 8), obraz(Kodek::Hevc, 10)],
        zvuk: vec![
            Kodek::Aac,
            Kodek::Ac3,
            Kodek::Eac3,
            Kodek::MpegAudio { vrstva: 2 },
            Kodek::MpegAudio { vrstva: 3 },
            Kodek::Flac,
            Kodek::Opus,
        ],
        strop: (3840, 2160),
    }
}

fn uloha(adresa: &str) -> UlohaS3 {
    UlohaS3 {
        adresa: adresa.into(),
        hls: lyra_prud::s3::je_adresa_hls(adresa),
        dlzka_ms: None,
        pokracovat_ms: None,
        posun_prudu_ms: None,
        useky: Vec::new(),
        dalsi_diel: false,
        popis: PopisUlohy::default(),
        velkost_titulkov: 1,
        inteligentne_titulky: false,
        dalsi_automaticky: false,
        pozeras_este: false,
        predosly_diel: false,
        adresa_suboru: None,
        bez_servera: true,
        vyber: VyberBezServera { kvalita_4k: true, ..VyberBezServera::default() },
    }
}

/// Text chyby je bez adresy; človeku povie, čo sa stalo a čo môže urobiť.
fn veta(chyba: &str) -> String {
    let ma = |t: &str| chyba.contains(t);
    if ma(ZRUSENE) {
        ZRUSENE.into()
    } else if ma("odpovedal 404") || ma("odpovedal 410") {
        "Server tento titul už nemá.".into()
    } else if ma("odmietol") || ma("odpovedal 4") {
        "Server prehrávanie odmietol. Možno sa z tohto účtu práve pozerá na inom zariadení.".into()
    } else if ma("odpovedal 5") || ma(NEZNAMY_KONTAJNER) {
        "Server teraz film neposlal. Skús to o chvíľu znova.".into()
    } else if ma("index na konci súboru") {
        "Server nedovolí tento film prehrávať priamo. Dá sa stiahnuť a potom prehrať.".into()
    } else if ma("sieť") || ma("dlhšie ako") {
        "Spojenie so serverom sa nepodarilo. Skontroluj internet a skús to znova.".into()
    } else {
        "Tento film sa nepodarilo otvoriť.".into()
    }
}

const ZRUSENE: &str = "Prehrávanie je zrušené.";

fn otvor_raz(u: &UlohaS3, spojenie: &Arc<Spojenie>, zrus: &AtomicBool) -> Result<Box<dyn Kontajner>, String> {
    // budič si drží vlákno čítania, spojenie preto zanikne až s ním
    let s = spojenie.clone();
    let volby = VolbyVlakna { budic: Some(Arc::new(move || _ = &s)), ..VolbyVlakna::default() };
    let hls = VolbyHls { film: u.hls.then(hranice), ..VolbyHls::default() };
    let mut o = otvor_ulohu(u, overenie(&u.adresa), volby, hls).map_err(|e| e.to_string())?;
    let od = Instant::now();
    loop {
        if let Some(r) = o.otvaranie.hotove() {
            return r.map(|k| Box::new(k) as Box<dyn Kontajner>).map_err(|e| e.to_string());
        }
        if zrus.load(Ordering::SeqCst) {
            return Err(ZRUSENE.into());
        }
        if od.elapsed() >= OTVORENIE {
            return Err(format!("otvorenie trvá dlhšie ako {} s", OTVORENIE.as_secs()));
        }
        std::thread::sleep(KROK);
    }
}

/// Film alebo diel z IPTV.
pub(crate) fn film(adresa: TajnaAdresa, ucet: Arc<Vyhradenie>, zrus: Arc<AtomicBool>) -> Otvor {
    Box::new(move || {
        let Some(spojenie) = ucet.spojenie(UVOLNENIE, &zrus) else {
            return Err(if zrus.load(Ordering::SeqCst) {
                ZRUSENE.into()
            } else {
                "Účet je práve obsadený sťahovaním. Skús to o chvíľu znova.".into()
            });
        };
        let spojenie = Arc::new(spojenie);
        let priama = uloha(adresa.odkaz());
        otvor_raz(&priama, &spojenie, &zrus)
            .or_else(|e| match poistka_vod(&priama, &e) {
                // niektoré služby dávajú filmy len ako zoznam HLS
                Some((nahradna, _)) => otvor_raz(&nahradna, &spojenie, &zrus),
                None => Err(e),
            })
            .map_err(|e| veta(&e))
    })
}

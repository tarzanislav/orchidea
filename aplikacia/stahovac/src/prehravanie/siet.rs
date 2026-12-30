//! Otvorenie filmu, relácie z archívu a živej stanice zo servera IPTV.

use super::zvuky::{uprednostni, vsetky_vydania};
use super::{ChybaZdroja, Otvor};
use crate::cas_servera;
use crate::rad::{Spojenie, Vyhradenie};
use lyra_iptv::xtream::{adresy_archivu, cas_archivu};
use lyra_iptv::{PrihlasenieXtream, TajnaAdresa};
use lyra_prud::hls::{self, Hlasenie, VolbyHls};
use lyra_prud::s3::{NEZNAMY_KONTAJNER, VyberBezServera, je_adresa_hls, poistka_vod};
use lyra_prud::volba_zvuku::VolbaZvuku;
use lyra_prud::{
    KlientHttp, Otvaranie, PopisUlohy, UlohaS3, VolbyVlakna, VolbyZiveho, ZivyPrud, otvor_ulohu,
};
use lyra_stiahnutie::cas_programu_ms;
use orchidea_media::hls::{HranicaObrazu, HraniceFilmu};
use orchidea_media::kontajner::Kontajner;
use orchidea_media::stopa::Kodek;
use orchidea_siet::http;
use orchidea_siet::tls::Overovac;
use orchidea_siet::x509::Overenie;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// Ako dlho sa čaká, kým sťahovanie uvoľní účet.
const UVOLNENIE: Duration = Duration::from_secs(25);
/// Najdlhšie otváranie filmu zo servera.
const OTVORENIE: Duration = Duration::from_secs(60);
/// Dokedy musí stanica začať posielať obraz.
const PRVY_OBRAZ: Duration = Duration::from_secs(10);
const KROK: Duration = Duration::from_millis(20);

pub(crate) const ZRUSENE: &str = "Prehrávanie je zrušené.";
const OBSADENY: &str = "Účet je práve obsadený sťahovaním. Skús to o chvíľu znova.";

type Kontajnerik = Box<dyn Kontajner>;

/// Overenie servera pre `https://`.
pub(crate) fn overenie(adresa: &str) -> Option<Arc<dyn Overovac + Send + Sync>> {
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
        hls: je_adresa_hls(adresa),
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

/// Server účet odmietol alebo človek skončil: skúšať inú adresu by len škodilo.
fn konecna(chyba: &str) -> bool {
    chyba == ZRUSENE || chyba.contains("odmietol")
}

#[derive(Debug, Clone, Copy)]
enum Co {
    Film,
    Stanica,
    Relacia,
}

/// Človeku povie, čo sa stalo a čo môže urobiť.
fn veta(chyba: &str, co: Co) -> ChybaZdroja {
    let ma = |t: &str| chyba.contains(t);
    if chyba == ZRUSENE || chyba == OBSADENY {
        return ChybaZdroja { text: chyba.into(), znova: chyba == OBSADENY };
    }
    let mut znova = false;
    let t = if ma("odpovedal 404") || ma("odpovedal 410") {
        match co {
            Co::Film => "Server tento titul už nemá.",
            Co::Stanica => "Stanica teraz nevysiela.",
            Co::Relacia => "Server túto reláciu v archíve nemá.",
        }
    } else if konecna(chyba) || ma("odpovedal 4") {
        "Server prehrávanie odmietol. Možno sa z tohto účtu práve pozerá na inom zariadení."
    } else if ma("odpovedal 5") || ma(NEZNAMY_KONTAJNER) || ma("neposlal nič") {
        znova = true;
        match co {
            Co::Film => "Server teraz film neposlal. Skús to o chvíľu znova.",
            Co::Stanica => "Stanica teraz nevysiela.",
            Co::Relacia => "Server teraz reláciu neposlal. Skús to o chvíľu znova.",
        }
    } else if ma("index na konci súboru") {
        "Server nedovolí tento film prehrávať priamo. Dá sa stiahnuť a potom prehrať."
    } else if ma("sieť") || ma("dlhšie ako") {
        znova = true;
        "Spojenie so serverom sa nepodarilo. Skontroluj internet a skús to znova."
    } else {
        znova = true;
        match co {
            Co::Film => "Tento film sa nepodarilo otvoriť.",
            Co::Stanica => "Stanicu sa nepodarilo otvoriť.",
            Co::Relacia => "Reláciu sa nepodarilo otvoriť.",
        }
    };
    ChybaZdroja { text: t.into(), znova }
}

/// Počká, kým sa zdroj otvorí alebo človek skončí.
pub(crate) fn pockaj(o: &mut Otvaranie, zrus: &AtomicBool) -> Result<Kontajnerik, String> {
    let od = Instant::now();
    loop {
        if let Some(r) = o.hotove() {
            return r.map(|k| Box::new(k) as Kontajnerik).map_err(|e| e.to_string());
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

/// Spoločné pre každé otvorenie jedného diela.
pub(crate) struct Otvarac {
    ucet: Arc<Vyhradenie>,
    zrus: Arc<AtomicBool>,
    jazyky: Vec<String>,
    /// index prvej z ponúkaných stôp, ktoré majú vlastný prúd (`usize::MAX` = také nie sú)
    vydania_od: AtomicUsize,
}

impl Otvarac {
    pub fn novy(ucet: Arc<Vyhradenie>, zrus: Arc<AtomicBool>, jazyky: Vec<String>) -> Otvarac {
        Otvarac { ucet, zrus, jazyky, vydania_od: AtomicUsize::new(usize::MAX) }
    }

    fn zrusene(&self) -> bool {
        self.zrus.load(Ordering::SeqCst)
    }

    /// Jediné spojenie účtu; počká, kým sa zavrie sťahovanie aj predošlé otvorenie.
    fn spojenie(&self) -> Result<Arc<Spojenie>, String> {
        let s = self.ucet.spojenie(UVOLNENIE, &self.zrus);
        s.map(Arc::new).ok_or_else(|| if self.zrusene() { ZRUSENE } else { OBSADENY }.into())
    }

    fn pockaj(&self, mut o: Otvaranie) -> Result<Kontajnerik, String> {
        pockaj(&mut o, &self.zrus)
    }

    /// Ktoré vydanie HLS si človek vybral.
    fn vydanie(&self, zvuk: Option<usize>) -> Option<usize> {
        zvuk?.checked_sub(self.vydania_od.load(Ordering::SeqCst))
    }

    fn so_zvukmi(&self, k: Kontajnerik, volba: &VolbaZvuku, vydanie: Option<usize>) -> Kontajnerik {
        let (k, od) = vsetky_vydania(k, volba, vydanie);
        self.vydania_od.store(od.unwrap_or(usize::MAX), Ordering::SeqCst);
        // vydanie podľa jazyka už vybralo čítanie
        if od.is_some() { k } else { uprednostni(k, &self.jazyky) }
    }

    /// Film, diel alebo archív z jednej adresy, súbor aj zoznam HLS. `cas` dostane čas začiatku, ak ho server uvádza.
    fn dielo(
        &self,
        adresa: &str,
        zvuk: Option<usize>,
        spojenie: &Arc<Spojenie>,
        cas: Option<Hlasenie>,
    ) -> Result<Kontajnerik, String> {
        let raz = |u: &UlohaS3| {
            // budič si drží vlákno čítania, spojenie preto zanikne až s ním
            let s = spojenie.clone();
            let volby = VolbyVlakna { budic: Some(Arc::new(move || _ = &s)), ..VolbyVlakna::default() };
            let vydanie = self.vydanie(zvuk);
            let volba = VolbaZvuku::s_vydanim(&self.jazyky, vydanie);
            let hls = VolbyHls {
                film: Some(hranice()),
                volba_zvuku: Some(volba.clone()),
                cas_programu: cas.clone(),
                ..VolbyHls::default()
            };
            let o = otvor_ulohu(u, overenie(&u.adresa), volby, hls).map_err(|e| e.to_string())?;
            self.pockaj(o.otvaranie).map(|k| self.so_zvukmi(k, &volba, vydanie))
        };
        let priama = uloha(adresa);
        raz(&priama).or_else(|e| match poistka_vod(&priama, &e) {
            // niektoré služby dávajú aj na adresu súboru zoznam HLS, alebo majú len ten
            Some((nahradna, _)) => raz(&nahradna),
            None => Err(e),
        })
    }

    fn vysielanie(
        &self,
        adresa: &str,
        zvuk: Option<usize>,
        spojenie: &Arc<Spojenie>,
    ) -> Result<Kontajnerik, String> {
        // spojenie si drží klient, a toho každé vlákno, ktoré zo servera číta
        let s = spojenie.clone();
        let preloz = move |m: &str| {
            let _ = &s;
            http::preloz_systemom(m).map_err(http::Chyba::Spojenie)
        };
        let klient = Arc::new(KlientHttp::novy(overenie(adresa)).s_prekladom(Box::new(preloz)));
        let vydanie = self.vydanie(zvuk);
        let volba = VolbaZvuku::s_vydanim(&self.jazyky, vydanie);
        let (mut prud, a) = (None, adresa.to_string());
        let o = if je_adresa_hls(adresa) {
            let v = VolbyHls { volba_zvuku: Some(volba.clone()), ..VolbyHls::default() };
            Otvaranie::spusti(move || Ok(Box::new(hls::otvor(klient, &a, v)?) as _), VolbyVlakna::default())
        } else {
            // neúspešné prvé spojenie skúša znova prehrávač
            let v = VolbyZiveho { pokusov: 0, cakanie_na_otvorenie: PRVY_OBRAZ, ..VolbyZiveho::default() };
            let p = ZivyPrud::spusti(klient, &a, &v).map_err(|e| e.to_string())?;
            prud = Some(p.clone());
            Otvaranie::spusti(move || p.otvor_kontajner(&v), VolbyVlakna::default())
        };
        let r = o.map_err(|e| e.to_string()).and_then(|o| self.pockaj(o));
        if let (Err(_), Some(p)) = (&r, prud) {
            p.zastav();
        }
        r.map(|k| self.so_zvukmi(k, &volba, vydanie))
    }
}

/// Skúša adresy od tej, ktorá naposledy fungovala.
fn prva_dobra<T>(
    pocet: usize,
    dobra: &AtomicUsize,
    skus: impl Fn(usize) -> Result<T, String>,
) -> Result<T, String> {
    let od = dobra.load(Ordering::SeqCst);
    let mut chyba = None;
    for i in (0..pocet).map(|i| (od + i) % pocet) {
        match skus(i) {
            Ok(x) => {
                dobra.store(i, Ordering::SeqCst);
                return Ok(x);
            }
            Err(e) if konecna(&e) => return Err(e),
            // o príčine povie najviac adresa, ktorú služba sama odporúča
            Err(e) => drop(chyba.get_or_insert(e)),
        }
    }
    Err(chyba.unwrap_or_default())
}

/// Film alebo diel.
pub(crate) fn film(o: Otvarac, adresa: TajnaAdresa) -> Otvor {
    Box::new(move |zvuk| {
        let s = o.spojenie().map_err(|e| veta(&e, Co::Film))?;
        o.dielo(adresa.odkaz(), zvuk, &s, None).map_err(|e| veta(&e, Co::Film))
    })
}

/// Živá stanica. `dobra` je spoločná pre všetky stanice účtu, aby sa pri každej neskúšalo to isté.
pub(crate) fn stanica(o: Otvarac, adresy: [TajnaAdresa; 2], dobra: Arc<AtomicUsize>) -> Otvor {
    Box::new(move |zvuk| {
        let s = o.spojenie().map_err(|e| veta(&e, Co::Stanica))?;
        prva_dobra(adresy.len(), &dobra, |i| o.vysielanie(adresy[i].odkaz(), zvuk, &s))
            .map_err(|e| veta(&e, Co::Stanica))
    })
}

/// Čo žiadať z archívu stanice.
pub(crate) struct Archiv {
    pub prihlasenie: PrihlasenieXtream,
    pub stanica: u64,
    /// celá minúta, UTC
    pub zaciatok: i64,
    pub dlzka_min: i64,
    /// posun času servera voči UTC
    pub posun_min: i32,
    /// služba dáva len HLS
    pub len_hls: bool,
    /// zapamätá opravený posun
    pub uloz_posun: Box<dyn Fn(i32) + Send>,
}

/// Relácia z archívu. Keď server začne o celé pásmo inde, posun času sa opraví a otvorí sa znova.
pub(crate) fn relacia(o: Otvarac, a: Archiv) -> Otvor {
    let posun = AtomicI32::new(a.posun_min);
    let dobra = AtomicUsize::new(if a.len_hls { 2 } else { 0 });
    // kontajner a posun, s ktorým by začal správne
    let otvor = move |zvuk: Option<usize>| {
        let s = o.spojenie()?;
        let minut = posun.load(Ordering::SeqCst);
        let start = cas_archivu(a.zaciatok + i64::from(minut) * 60);
        let adresy = adresy_archivu(&a.prihlasenie, a.stanica, &start, a.dlzka_min);
        let cas: Arc<OnceLock<i64>> = Arc::default();
        let k = prva_dobra(adresy.len(), &dobra, |i| {
            let c = cas.clone();
            let zapis: Hlasenie = Arc::new(move |t| {
                if let Some(ms) = cas_programu_ms(t) {
                    let _ = c.set(ms);
                }
            });
            o.dielo(adresy[i].1.odkaz(), zvuk, &s, Some(zapis))
        })?;
        let rozdiel_s = cas.get().map_or(0, |ms| a.zaciatok - ms.div_euclid(1000));
        let oprava = cas_servera::opraveny(minut, rozdiel_s);
        if let Some(m) = oprava {
            posun.store(m, Ordering::SeqCst);
            (a.uloz_posun)(m);
        }
        Ok::<_, String>((k, oprava.is_some()))
    };
    Box::new(move |zvuk| {
        let (k, zly_cas) = otvor(zvuk).map_err(|e| veta(&e, Co::Relacia))?;
        if !zly_cas {
            return Ok(k);
        }
        // zlé spojenie najprv zavrieť
        drop(k);
        otvor(zvuk).map(|x| x.0).map_err(|e| veta(&e, Co::Relacia))
    })
}

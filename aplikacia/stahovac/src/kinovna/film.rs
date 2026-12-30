//! **Film z Kinovny pre prehrávač.** Plán prehrávania dá server pre každé pustenie nanovo: podpísanú adresu, miesto,
//! kde divák skončil (aj na inom zariadení), stopy, úvod, záver a ďalší diel. Adresa motor neopustí.
//!
//! - Najradšej ide súbor bez zmeny; keď ho prehrávač celý nevie (zvuk DTS), server zvuk prevedie a pošle HLS.
//! - Keď adresa počas filmu vyprší alebo sa v HLS preskočí inam, nový plán sa vypýta sám ([`prud`]).
//! - Titulky mimo súboru sa stiahnu, až keď sa majú ukázať ([`titulky`]).
//! - Kde sa vo filme je, sa serveru hlási pri začiatku, pauze, posune a konci a počas hrania raz za
//!   [`PRIEBEH_KAZDYCH_S`] ([`Relacia`]); film sa tak dá dopozerať na krabičke a naopak.

mod prud;
mod titulky;

use super::Kluc;
use super::plany::{self, Pride, Vysledok};
use super::strazca::Strazca;
use super::vlakno::{Povel, Prehratelne};
use crate::prehravanie::{
    Chvila, ChybaZdroja, Dielo, Hlas, KdeSom, KedyTitulky, Otvor, Polozka, Pozeranie, Priprava, Sused, Usek,
    ZRUSENE, Zdroj, overenie, pockaj, titulky_k_zvuku,
};
use lyra_prud::VolbyVlakna;
use lyra_prud::hls::VolbyHls;
use lyra_prud::s3::{UlohaS3, index_zvuku_ulohy, otvor_ulohu};
use lyra_prud::volba_zvuku::zakladny_jazyk;
use lyra_s3::{
    DruhPrudu, DruhUseku, Hratelnost, MoznostZvuku, PlanZiadost, Priebeh, PrudSuboru, Schopnosti,
    UdalostPriebehu,
};
use orchidea_media::json::Json;
use orchidea_media::kontajner::Kontajner;
use prud::Prud;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use titulky::Vonkajsie;

/// Počas hrania sa miesto serveru hlási najviac tak často; pauza, posun a koniec hneď.
pub const PRIEBEH_KAZDYCH_S: i64 = 110;
/// Pauza alebo posun hneď po inom hlásení (človek hľadá miesto) sa nehlási; povie to až najbližšie.
const HLADA_MIESTO_S: i64 = 10;
/// Najdlhšie čakanie na plán.
const PLAN: Duration = Duration::from_secs(40);
/// Ako dlho sa po pustení aj po skoku čaká, kým server pripraví prvý úsek HLS (prevod zvuku alebo obrazu sa rozbieha
/// aj desiatky sekúnd). Skok za pripravenú časť nečaká vôbec, hneď sa vypýta nový plán.
const CAKANIE_NA_USEK: Duration = Duration::from_secs(45);

/// Zvuk, ktorý prehrávač na počítači dekóduje (mená ako server) a najviac kanálov.
const ZVUK: [(&str, u32); 7] =
    [("aac", 8), ("ac3", 6), ("eac3", 8), ("mp3", 2), ("mp2", 2), ("flac", 8), ("opus", 8)];

fn zamok<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Dá sa zvuk hrať bez prevodu na serveri?
pub fn vie_zvuk(kodek: Option<&str>) -> bool {
    kodek.is_some_and(|k| ZVUK.iter().any(|z| k.eq_ignore_ascii_case(z.0)))
}

/// Čo prehrávač na počítači vie; server podľa toho zvolí verziu a spôsob.
pub fn schopnosti() -> Schopnosti {
    let mut s = Schopnosti::nove()
        .video("h264", 3840, 2160, 8)
        .video("hevc", 3840, 2160, 10)
        .hdr("hevc", &["hdr10", "hdr10plus", "hlg"])
        .video("mpeg2video", 1920, 1088, 8)
        .video("mpeg1video", 1920, 1088, 8)
        .titulky_obraz(&["pgs", "vobsub", "dvb"]);
    // titulky v súbore číta prehrávač sám, server ich nemusí vyťahovať
    s.titulky.vlozene = true;
    ZVUK.iter().fold(s, |s, (k, n)| s.zvuk(k, *n))
}

/// Zvuk v najžiadanejšom jazyku: najprv taký, ktorý netreba prevádzať, potom s viac kanálmi. `None` = žiadny z jazykov.
fn podla_jazyka<T>(
    stopy: &[T],
    jazyky: &[String],
    udaje: impl Fn(&T) -> Option<(u32, &str, bool, u32)>,
) -> Option<u32> {
    let stopy: Vec<_> = stopy.iter().filter_map(&udaje).collect();
    jazyky.iter().map(|j| zakladny_jazyk(j)).find_map(|j| {
        let v = stopy.iter().filter(|s| zakladny_jazyk(s.1) == j);
        // pri rovnosti prvá v súbore
        v.rev().max_by_key(|s| (s.2, s.3)).map(|s| s.0)
    })
}

/// Stopa zvuku súboru, ktorú netreba od servera zisťovať; prvý plán je potom rovno správny.
pub fn zvuk_suboru(prudy: &[PrudSuboru], jazyky: &[String]) -> Option<u32> {
    podla_jazyka(prudy, jazyky, |p| {
        let zvuk = p.druh == DruhPrudu::Zvuk && !p.komentar;
        let vie = vie_zvuk(p.kodek.as_deref());
        Some((p.index.filter(|_| zvuk)?, p.jazyk.as_deref()?, vie, p.kanaly.unwrap_or(2)))
    })
}

fn zvuk_planu(v: &[MoznostZvuku], jazyky: &[String]) -> Option<u32> {
    podla_jazyka(v, jazyky, |m| {
        let ide = m.hratelnost != Hratelnost::Nie && !m.komentar;
        let priamo = m.hratelnost == Hratelnost::Priamo;
        Some((m.prud.filter(|_| ide)?, m.jazyk.as_deref()?, priamo, m.kanaly.unwrap_or(2)))
    })
}

/// Spojenie prehrávača s vláknom Kinovny.
#[derive(Clone)]
pub(crate) struct Spojka {
    posli: Sender<Povel>,
    strazca: Arc<Strazca>,
}

impl Spojka {
    pub(super) fn nova(posli: Sender<Povel>, strazca: Arc<Strazca>) -> Spojka {
        Spojka { posli, strazca }
    }

    /// Plán príde do prijímača; prehrávač naň pri obnove adresy nečaká.
    fn vypytaj(&self, z: &Zadanie, zvuk: Option<u32>, od_ms: Option<u64>) -> Pride {
        let (kto, pride) = plany::novy();
        let z = PlanZiadost {
            polozka: z.id.clone(),
            subor: z.verzia.clone(),
            zaciatok_ms: od_ms,
            zvukovy_prud: zvuk,
            schopnosti: Some(schopnosti()),
            ..PlanZiadost::default()
        };
        let _ = self.posli.send(Povel::Plan(Box::new(z), kto));
        pride
    }

    fn plan(&self, z: &Zadanie, zvuk: Option<u32>, od_ms: Option<u64>, plati: &dyn Fn() -> bool) -> Vysledok {
        let pride = self.vypytaj(z, zvuk, od_ms);
        let od = Instant::now();
        loop {
            match pride.plan.recv_timeout(Duration::from_millis(50)) {
                Ok(r) if plati() => return r,
                // človek si medzitým pustil niečo iné
                Ok(r) => {
                    self.koniec_prudu(r.ok().and_then(|p| p.plan.relacia));
                    return Err(ChybaZdroja { text: ZRUSENE.into(), znova: false });
                }
                Err(RecvTimeoutError::Timeout) if plati() && od.elapsed() < PLAN => {}
                Err(_) => {
                    let text = "Server Kinovny teraz neodpovedá. Skús to o chvíľu znova.".into();
                    return Err(ChybaZdroja { text, znova: true });
                }
            }
        }
    }

    fn priebeh(&self, p: Priebeh) {
        let _ = self.posli.send(Povel::Priebeh(Box::new(p)));
    }

    fn koniec_prudu(&self, relacia: Option<String>) {
        if let Some(r) = relacia {
            let _ = self.posli.send(Povel::KoniecPrudu(r));
        }
    }
}

/// Čo si človek pustil; čo nevybral, zvolí program a server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Zadanie {
    pub id: String,
    pub verzia: Option<String>,
    /// stopa zvuku súboru
    pub zvuk: Option<u32>,
    /// jazyky zvuku od najžiadanejšieho
    pub jazyky: Vec<String>,
}

/// Ako sa dielo volá a čo je vedľa neho.
#[derive(Debug, Default)]
pub(crate) struct Popis {
    pub nazov: String,
    pub podnazov: Option<String>,
    pub predosly: Option<(String, String)>,
    /// číslo a názov
    pub dalsi: Option<(String, String)>,
    pub titulky: KedyTitulky,
    /// jazyky titulkov, ak si ich človek vybral iné než zvuk
    pub jazyky_titulkov: Vec<String>,
    pub na_hdr: bool,
    /// seriál, ktorého diel to je
    pub serial: Option<String>,
}

/// Odkaz na diel pre prehrávač.
fn odkaz(serial: &str, id: &str) -> String {
    let kluc = Kluc::Diel(serial.into(), id.into()).zapis();
    Json::Objekt(vec![("druh".into(), "kn_diel".into()), ("kluc".into(), kluc.into())]).zapis()
}

/// Dielo pre prehrávač. Na server sa čaká až v [`Dielo::priprav`].
pub(crate) fn dielo(spojka: Spojka, z: Zadanie, p: Popis, hodiny: fn() -> i64) -> Dielo {
    let zrus: Arc<AtomicBool> = Arc::default();
    let relacia = Arc::new(Relacia {
        spojka: spojka.clone(),
        id: z.id.clone(),
        subor: z.verzia.clone(),
        hodiny,
        stav: Mutex::default(),
    });
    let serial = p.serial.unwrap_or_default();
    let sused = |(id, nazov): (String, String)| Sused { nazov, co: odkaz(&serial, &id) };
    let (predosly, dalsi) = (p.predosly.map(sused), p.dalsi.map(sused));
    let o = Arc::new(Otvarac {
        spojka,
        z,
        zrus: zrus.clone(),
        relacia: relacia.clone(),
        serial,
        kedy: p.titulky,
        jazyky_titulkov: p.jazyky_titulkov.clone(),
        stav: Mutex::default(),
    });
    let (priprav, vybrane) = (o.clone(), o.clone());
    let zdroj: Otvor = Box::new(move |zvuk| o.otvor(zvuk));
    let hlas: Hlas = Arc::new(move |k: KdeSom| relacia.miesto(&k));
    let co = Polozka { kluc: String::new(), titul: None, cast_ms: None, historia: None, zive_od: None };
    Dielo {
        nazov: p.nazov,
        podnazov: p.podnazov,
        od_ms: 0,
        zdroj: Zdroj::Siet(zdroj),
        jazyky: p.jazyky_titulkov,
        titulky: p.titulky,
        na_hdr: p.na_hdr,
        predosly,
        dalsi,
        uvod: None,
        zaver: None,
        pozeranie: Pozeranie { co, hlas, zrus, titulky: Some(Arc::new(move |stopa| vybrane.titulky(stopa))) },
        priprav: Some(Priprava::nova(move |d, plati| priprav.priprav(d, plati))),
    }
}

/// Posledné, čo sa o mieste vo filme hlásilo.
#[derive(Default)]
struct StavRelacie {
    zacate: bool,
    poloha_ms: u64,
    dlzka_ms: Option<u64>,
    /// posledné hlásenie: kedy a či film stál
    hlasene: i64,
    stoji: bool,
    /// posledná pauza alebo posun sa nehlásili
    dlh: bool,
    jazyk: Option<String>,
    /// relácia HLS, ktorá práve hrá
    prud: Option<String>,
}

/// Jedno pozeranie. Keď zanikne posledný, kto ho drží, server sa dozvie, že divák skončil.
struct Relacia {
    spojka: Spojka,
    id: String,
    subor: Option<String>,
    hodiny: fn() -> i64,
    stav: Mutex<StavRelacie>,
}

impl Relacia {
    fn hlasenie(&self, s: &StavRelacie, udalost: UdalostPriebehu) -> Priebeh {
        Priebeh {
            subor: self.subor.clone(),
            dlzka_ms: s.dlzka_ms,
            jazyk_zvuku: s.jazyk.clone(),
            relacia: s.prud.clone(),
            ..Priebeh::nove(&self.id, s.poloha_ms, udalost)
        }
    }

    fn zacni(&self, p: &Prehratelne) {
        let mut s = zamok(&self.stav);
        s.jazyk = p.plan.zvuk.as_ref().and_then(|z| z.jazyk.clone());
        s.dlzka_ms = p.plan.dlzka_ms;
        s.prud = p.plan.relacia.clone();
        if !std::mem::replace(&mut s.zacate, true) {
            s.poloha_ms = p.plan.pokracovat_ms.unwrap_or(0);
            s.hlasene = (self.hodiny)();
            self.spojka.priebeh(self.hlasenie(&s, UdalostPriebehu::Start));
        }
    }

    fn miesto(&self, k: &KdeSom) {
        let mut s = zamok(&self.stav);
        if !s.zacate {
            return;
        }
        let teraz = (self.hodiny)();
        let stoji = k.chvila == Chvila::Stoji;
        let to_iste = s.stoji && k.poloha_ms.abs_diff(s.poloha_ms) < 1000;
        s.poloha_ms = k.poloha_ms;
        s.dlzka_ms = k.trvanie_ms.or(s.dlzka_ms);
        if stoji && to_iste {
            return;
        }
        let odstup = if stoji || s.dlh { HLADA_MIESTO_S } else { PRIEBEH_KAZDYCH_S };
        if (0..odstup).contains(&(teraz - s.hlasene)) {
            s.dlh |= stoji;
            return;
        }
        (s.hlasene, s.stoji, s.dlh) = (teraz, stoji, false);
        let udalost = if stoji { UdalostPriebehu::Pauza } else { UdalostPriebehu::Priebeh };
        self.spojka.priebeh(self.hlasenie(&s, udalost));
    }
}

impl Drop for Relacia {
    fn drop(&mut self) {
        let s = self.stav.get_mut().unwrap_or_else(PoisonError::into_inner);
        if s.zacate {
            let s = std::mem::take(s);
            self.spojka.priebeh(self.hlasenie(&s, UdalostPriebehu::Stop));
        }
    }
}

#[derive(Default)]
struct Otvorene {
    p: Option<Prehratelne>,
    /// zvolená stopa zvuku súboru
    zvuk: Option<u32>,
    /// stopa súboru za každou stopou, ktorú prehrávač videl
    ponuka: Vec<Option<u32>>,
    titulky: Vec<(usize, Arc<Vonkajsie>)>,
    /// už sa raz otvorilo
    hralo: bool,
    /// prúd podľa plánu `p` už má kto ukončiť
    pouzity: bool,
}

impl Otvorene {
    /// Plán už netreba; prúd, ktorý preň server pripravuje a nikto ho neotvoril, sa ukončí.
    fn zahod(&mut self, spojka: &Spojka) {
        let stary = self.p.take().and_then(|p| p.plan.relacia);
        if !std::mem::take(&mut self.pouzity) {
            spojka.koniec_prudu(stary);
        }
    }
}

impl Drop for Otvarac {
    fn drop(&mut self) {
        self.stav.get_mut().unwrap_or_else(PoisonError::into_inner).zahod(&self.spojka);
    }
}

struct Otvarac {
    spojka: Spojka,
    z: Zadanie,
    zrus: Arc<AtomicBool>,
    relacia: Arc<Relacia>,
    serial: String,
    kedy: KedyTitulky,
    jazyky_titulkov: Vec<String>,
    stav: Mutex<Otvorene>,
}

impl Otvarac {
    /// Vypýta plán a doplní dielo o to, čo vie len server.
    fn priprav(&self, d: &mut Dielo, plati: &dyn Fn() -> bool) -> Result<(), ChybaZdroja> {
        let mut p = self.spojka.plan(&self.z, self.z.zvuk, None, plati)?;
        let mut zvuk = self.z.zvuk;
        if zvuk.is_none()
            && let Some(lepsi) = zvuk_planu(&p.plan.moznosti_zvuku, &self.z.jazyky)
        {
            zvuk = Some(lepsi);
            // v súbore sú všetky stopy; nový plán treba, len keď ju má server previesť alebo už iný prevádza
            let teraz = p.plan.zvuk.as_ref().and_then(|z| z.zdrojovy_prud);
            if teraz != zvuk && (p.plan.je_hls() || !priamo(&p, lepsi)) {
                self.spojka.koniec_prudu(p.plan.relacia.take());
                let nazvy = p.nazvy.take();
                p = self.spojka.plan(&self.z, zvuk, None, plati)?;
                p.nazvy = nazvy;
            }
        }
        if let Some(n) = p.nazvy.take() {
            (d.nazov, d.podnazov) = n;
        }
        d.od_ms = p.plan.pokracovat_ms.unwrap_or(0);
        let usek = |druh: DruhUseku| -> Option<Usek> {
            let u = p.plan.useky.iter().find(|u| u.druh == druh)?;
            let koniec = u.do_ms.or(p.plan.dlzka_ms)?;
            (koniec > u.od_ms).then_some((u.od_ms, koniec))
        };
        (d.uvod, d.zaver) = (usek(DruhUseku::Uvod), usek(DruhUseku::Zaver));
        if let Some(id) = &p.plan.dalsia_polozka {
            let co = odkaz(&self.serial, id);
            if d.dalsi.as_ref().is_none_or(|s| s.co != co) {
                d.dalsi = Some(Sused { nazov: "Ďalší diel".into(), co });
            }
        }
        let mut s = zamok(&self.stav);
        (s.p, s.zvuk) = (Some(p), zvuk);
        Ok(())
    }

    fn plati(&self) -> bool {
        !self.zrus.load(Ordering::SeqCst)
    }

    /// Otvorí titul; `zvuk` = stopa predošlého otvorenia, ktorú si človek vybral.
    fn otvor(&self, zvuk: Option<usize>) -> Result<Box<dyn Kontajner>, ChybaZdroja> {
        let mut s = zamok(&self.stav);
        let chce = zvuk.and_then(|i| s.ponuka.get(i).copied().flatten()).or(s.zvuk);
        let hralo = std::mem::replace(&mut s.hralo, true);
        // HLS server pripravuje od jedného miesta a s jedným zvukom, preto má každé otvorenie vlastný plán
        let staci = |p: &Prehratelne| match (chce, p.plan.je_hls()) {
            (_, true) => !hralo && chce == s.zvuk,
            (Some(z), false) => priamo(p, z),
            (None, false) => true,
        };
        if !s.p.as_ref().is_some_and(staci) {
            self.novy_plan(&mut s, chce)?;
        }
        s.zvuk = chce;
        for pokus in 0.. {
            let Some(p) = &s.p else { break };
            match self.zdroj(p, chce) {
                Ok((k, ponuka, titulky)) => {
                    self.relacia.zacni(p);
                    (s.ponuka, s.titulky, s.pouzity) = (ponuka, titulky, true);
                    return Ok(k);
                }
                // adresa medzitým vypršala
                Err(e) if pokus == 0 && e.contains("adresu odmietol") => self.novy_plan(&mut s, chce)?,
                Err(e) => return Err(veta(&e)),
            }
        }
        Err(veta(""))
    }

    fn novy_plan(&self, s: &mut Otvorene, zvuk: Option<u32>) -> Result<(), ChybaZdroja> {
        s.zahod(&self.spojka);
        let (zacate, poloha) = {
            let r = zamok(&self.relacia.stav);
            (r.zacate, r.poloha_ms)
        };
        let od = zacate.then_some(poloha);
        s.p = Some(self.spojka.plan(&self.z, zvuk, od, &|| self.plati())?);
        Ok(())
    }

    /// Prúd podľa plánu, stopa súboru za každou stopou zvuku a titulky mimo súboru.
    #[allow(clippy::type_complexity)]
    fn zdroj(
        &self,
        p: &Prehratelne,
        zvuk: Option<u32>,
    ) -> Result<(Box<dyn Kontajner>, Vec<Option<u32>>, Vec<(usize, Arc<Vonkajsie>)>), String> {
        let mut o = otvor_prud(p)?;
        let k = pockaj(&mut o.otvaranie, &self.zrus)?;
        let ovladanie = o.ovladanie().cloned();
        let hls = p.plan.je_hls();
        let mut prud = Prud::novy(k, p, self.spojka.clone(), self.z.clone(), zvuk, self.relacia.clone());
        prud.nastav_ovladanie(ovladanie);
        let ponuka = if hls {
            prud.pridaj_zvuky(&p.plan.moznosti_zvuku, p.plan.zvuk.as_ref().and_then(|z| z.zdrojovy_prud))
        } else {
            let jazyk = |z: u32| {
                p.plan.moznosti_zvuku.iter().find(|m| m.prud == Some(z)).and_then(|m| m.jazyk.as_deref())
            };
            let i = zvuk.and_then(|z| index_zvuku_ulohy(prud.stopy(), z, jazyk(z)));
            prud.predvol_zvuk(i);
            // číslo stopy na serveri je jej poradie v súbore
            (0..prud.stopy().len()).map(|i| u32::try_from(i).ok()).collect()
        };
        let titulky = titulky::z_planu(p, hls, &self.spojka.strazca);
        let titulky: Vec<_> = titulky.into_iter().map(|t| (prud.pridaj_titulky(t.clone()), t)).collect();
        let zvuk = prud.stopy().iter().position(|s| s.predvolena && s.zvuk.is_some());
        let zvuk = zvuk.or_else(|| prud.stopy().iter().position(|s| s.zvuk.is_some()));
        let same =
            titulky_k_zvuku(prud.stopy(), zvuk, &self.jazyky_titulkov, self.kedy, |s| Some(s.jazyk.clone()));
        for (i, t) in &titulky {
            if same == Some(Some(*i)) {
                t.stiahni();
            }
        }
        Ok((Box::new(prud), ponuka, titulky))
    }

    /// Človek si vybral titulky; tie mimo súboru treba najprv stiahnuť.
    fn titulky(&self, stopa: usize) {
        if let Some((_, t)) = zamok(&self.stav).titulky.iter().find(|(i, _)| *i == stopa) {
            t.stiahni();
        }
    }
}

/// Dá server stopu bez prevodu?
fn priamo(p: &Prehratelne, zvuk: u32) -> bool {
    let m = p.plan.moznosti_zvuku.iter().find(|m| m.prud == Some(zvuk));
    m.is_none_or(|m| m.hratelnost == Hratelnost::Priamo)
}

fn otvor_prud(p: &Prehratelne) -> Result<lyra_prud::s3::OtvorenyPlan, String> {
    let u = UlohaS3::z_planu(&p.plan, &p.adresa).map_err(|e| e.to_string())?;
    let hls = VolbyHls {
        cakanie_na_segment: CAKANIE_NA_USEK,
        // miesto, ktoré server ešte nepripravil: na nový plán od neho sa čaká kratšie než na dorastenie zoznamu
        posun_mimo: Some(Arc::new(|_| {
            Err(orchidea_jadro::Chyba::VstupVystup("HLS: mimo pripravenej časti".into()))
        })),
        od_prveho: true,
        prazdny_redsie: true,
        ..VolbyHls::default()
    };
    otvor_ulohu(&u, overenie(&u.adresa), VolbyVlakna::default(), hls).map_err(|e| e.to_string())
}

/// Človeku povie, čo sa stalo a čo môže urobiť.
fn veta(chyba: &str) -> ChybaZdroja {
    let ma = |t: &str| chyba.contains(t);
    let (text, znova) = if ma(ZRUSENE) {
        (ZRUSENE, false)
    } else if ma("stále prázdny") {
        ("Server Kinovny film nestihol pripraviť. Skús to o chvíľu znova alebo vyber inú verziu.", true)
    } else if ma("odpovedal 404") || ma("odpovedal 410") {
        ("Server Kinovny tento súbor už nemá.", false)
    } else if ma("odmietol") || ma("odpovedal 4") {
        ("Server Kinovny prehrávanie odmietol.", false)
    } else if ma("neprehrá") || ma("známom kontajneri") || ma("nepodporovan") {
        ("Tento počítač taký súbor neprehrá. Skús inú verziu titulu.", false)
    } else if ma("sieť") || ma("dlhšie ako") || ma("odpovedal 5") {
        ("Spojenie so serverom Kinovny sa nepodarilo. Skontroluj internet a skús to znova.", true)
    } else {
        ("Titul sa nepodarilo otvoriť. Skús to znova alebo vyber inú verziu.", true)
    };
    ChybaZdroja { text: text.into(), znova }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use lyra_s3::typy::rozober_plan;

    fn jazyky(v: &[&str]) -> Vec<String> {
        v.iter().map(|j| j.to_string()).collect()
    }

    #[test]
    fn zvuk_podla_jazyka_a_kodeku() {
        let plan = rozober_plan(
            br#"{"method":"direct","url":"/x","audio_options":[
                {"stream":1,"playable":"transcode","codec":"dts","channels":8,"language":"cze"},
                {"stream":2,"playable":"direct","codec":"ac3","channels":6,"language":"ces"},
                {"stream":3,"playable":"direct","codec":"aac","channels":2,"language":"ces"},
                {"stream":4,"playable":"direct","codec":"aac","channels":2,"language":"slk","is_commentary":true},
                {"stream":5,"playable":"transcode","codec":"truehd","channels":8,"language":"eng"},
                {"stream":6,"playable":"no","codec":"ac4","channels":6,"language":"deu"}]}"#,
        )
        .unwrap();
        let v = &plan.moznosti_zvuku;
        assert_eq!(zvuk_planu(v, &jazyky(&["slk", "ces"])), Some(2), "komentár nie, z češtiny bez prevodu");
        assert_eq!(zvuk_planu(v, &jazyky(&["en"])), Some(5), "s prevodom, keď iný v jazyku nie je");
        assert_eq!(zvuk_planu(v, &jazyky(&["deu", "fra"])), None);
    }

    #[test]
    fn schopnosti_pocitaca() {
        let t = schopnosti().json().zapis();
        for x in ["hevc", "hdr10", "eac3", "pgs", "mpeg2video"] {
            assert!(t.contains(x), "{x}: {t}");
        }
        assert!(!t.contains("dts") && vie_zvuk(Some("AC3")) && !vie_zvuk(Some("dts")) && !vie_zvuk(None));
    }
}

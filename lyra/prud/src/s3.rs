//! **Prehrávanie podľa plánu S3** (S3-2e): otvorenie zdroja podľa metódy plánu a hlásenie priebehu.
//!
//! - [`otvor_plan`] – `direct` → [`ZdrojRozsahu`] a kontajner vo vlákne; `remux` a `audio_transcode` → HLS
//!   ([`crate::hls`]) vo vlákne; `unsupported` → chyba s dôvodmi servera.
//! - [`HlasenieS3`] – stavový automat bez siete: z času a pauzy jadra určí, **kedy čo hlásiť** (`start`, každých
//!   10 s `progress`, `pause`, `seek`, `stop` – časť 2.6 opisu S3), ponúkne **preskočenie úvodu** (úseky plánu)
//!   a **ďalší diel**. Hlásenie samo posiela hostiteľ (`lyra_s3::Klient::priebeh` vo vlastnom vlákne) – slučka
//!   KLÍČA nikdy nečaká na server.
//! - Vypršaná podpísaná adresa priameho prúdu: [`crate::rozsah::Ovladanie::treba_novu_adresu`] → hostiteľ vypýta
//!   nový plán od aktuálnej polohy a zavolá [`crate::rozsah::Ovladanie::vymen`] s novým [`OtvaracHttp`].
//!
//! Časy: jadro hlási čas média v kontajneri; pri HLS začatom uprostred (`stream_offset_ms`) je poloha pre server
//! `posun_prudu_ms + čas kontajnera`. **\[H\]** – či časy fMP4 zo S3 začínajú od nuly (a posun treba pripočítať),
//! overí skúšobné pripojenie vlastníka; je to na jednom mieste ([`HlasenieS3::poloha_ms`]).

use std::sync::Arc;
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant};

use lyra_s3::{DruhUseku, INTERVAL_PRIEBEHU, MetodaPrehravania, Plan, Priebeh, UdalostPriebehu, Usek};
use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::Limity;
use orchidea_media::kontajner::{self, Kontajner};
use orchidea_siet::tls::Overovac;

use crate::hls::{self, VolbyHls};
use crate::http::{KlientHttp, OtvaracHttp};
use crate::rozsah::{Otvorenie, Ovladanie, VolbyRozsahu, ZdrojRozsahu};
use crate::vlakno::{Otvaranie, VolbyVlakna};

/// Ako dlho pred koncom ponúknuť ďalší diel, ak plán nemá úsek záverečných titulkov.
pub const DALSI_DIEL_PRED_KONCOM: Duration = Duration::from_secs(30);

/// Otvorený plán: kontajner sa otvára vo vlákne; pri priamom prúde aj ovládanie adresy.
#[derive(Debug)]
pub struct OtvorenyPlan {
    pub otvaranie: Otvaranie,
    pub hls: bool,
    ovladanie: Option<Ovladanie>,
    prijimac: Option<Receiver<Ovladanie>>,
}

impl OtvorenyPlan {
    /// Ovládanie priameho prúdu (výmena vypršanej adresy, počty) – po prvej odpovedi servera; HLS: `None`.
    pub fn ovladanie(&mut self) -> Option<&Ovladanie> {
        if self.ovladanie.is_none()
            && let Some(o) = self.prijimac.as_ref().and_then(|r| r.try_recv().ok())
        {
            self.ovladanie = Some(o);
            self.prijimac = None;
        }
        self.ovladanie.as_ref()
    }
}

/// Otvorí zdroj podľa plánu. `adresa` = úplná podpísaná adresa (`lyra_s3::Klient::adresa_planu`), `overenie` –
/// overenie servera pre `https://`. Otvorenie (prvá požiadavka, hlavička kontajnera) beží vo vlákne – výsledok
/// dá [`Otvaranie::hotove`].
pub fn otvor_plan(
    plan: &Plan,
    adresa: &str,
    overenie: Option<Arc<dyn Overovac + Send + Sync>>,
    volby: VolbyVlakna,
    volby_hls: VolbyHls,
) -> Vysledok<OtvorenyPlan> {
    match &plan.metoda {
        MetodaPrehravania::Nepodporovane => {
            let dovody =
                if plan.dovody.is_empty() { "bez dôvodu".to_string() } else { plan.dovody.join(", ") };
            return Err(Chyba::Chybajuce(format!("S3: toto zariadenie súbor neprehrá ({dovody})")));
        }
        MetodaPrehravania::Iny(m) if !plan.je_hls() => {
            return Err(Chyba::Chybajuce(format!("S3: neznáma metóda prehrávania „{m:.32}“")));
        }
        _ => {}
    }
    if plan.je_hls() {
        let st: Arc<dyn hls::Stahovac> = Arc::new(KlientHttp::novy(overenie));
        let volby_hls = VolbyHls {
            trvanie_ns: volby_hls.trvanie_ns.or_else(|| {
                let posun = plan.posun_prudu_ms.unwrap_or(0);
                plan.dlzka_ms
                    .map(|d| d.saturating_sub(posun).min(i64::MAX as u64 / 1_000_000) as i64 * 1_000_000)
            }),
            ..volby_hls
        };
        let a = adresa.to_string();
        let otvaranie = Otvaranie::spusti(
            move || Ok(Box::new(hls::otvor(st, &a, volby_hls)?) as Box<dyn Kontajner>),
            volby,
        )?;
        return Ok(OtvorenyPlan { otvaranie, hls: true, ovladanie: None, prijimac: None });
    }
    let otvarac = Arc::new(OtvaracHttp::novy(adresa, overenie)?);
    // prvá požiadavka (dĺžka, značka verzie) – vo vlákne, ovládanie sa odovzdá cez kanál hneď po nej
    let (tx, rx) = sync_channel::<Ovladanie>(1);
    let volby_rozsahu =
        VolbyRozsahu { cakanie_na_adresu: Duration::from_secs(60), ..VolbyRozsahu::default() };
    let otvaranie = Otvaranie::spusti(
        move || match ZdrojRozsahu::otvor(otvarac, volby_rozsahu)? {
            Otvorenie::Rozsah(z) => {
                let _ = tx.send(z.ovladanie());
                kontajner::otvor(z, Limity::default())
            }
            Otvorenie::BezRozsahu(o) => {
                Err(Chyba::Chybajuce(format!("S3: priamy prúd bez čítania od pozície (stav {})", o.stav)))
            }
        },
        volby,
    )?;
    Ok(OtvorenyPlan { otvaranie, hls: false, ovladanie: None, prijimac: Some(rx) })
}

/// Fáza prehrávania pre hlásenie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Faza {
    Nezacate,
    Hra,
    Pauza,
    Koniec,
}

/// Kedy a čo hlásiť serveru, preskočenie úsekov a ďalší diel – bez siete.
#[derive(Debug, Clone)]
pub struct HlasenieS3 {
    polozka: String,
    subor: Option<String>,
    relacia: Option<String>,
    dlzka_ms: Option<u64>,
    posun_ms: u64,
    useky: Vec<Usek>,
    dalsia: Option<String>,
    faza: Faza,
    posledne: Option<Instant>,
    interval: Duration,
}

impl HlasenieS3 {
    /// Hlásenie pre položku a jej plán (`subor` = `media_file_id`, ak ho žiadosť o plán mala).
    pub fn nove(polozka: &str, subor: Option<&str>, plan: &Plan) -> HlasenieS3 {
        HlasenieS3 {
            polozka: polozka.to_string(),
            subor: subor.map(str::to_string),
            relacia: plan.relacia.clone(),
            dlzka_ms: plan.dlzka_ms,
            posun_ms: if plan.je_hls() { plan.posun_prudu_ms.unwrap_or(0) } else { 0 },
            useky: plan.useky.clone(),
            dalsia: plan.dalsia_polozka.clone(),
            faza: Faza::Nezacate,
            posledne: None,
            interval: INTERVAL_PRIEBEHU,
        }
    }

    /// Poloha pre server (ms médií) z času kontajnera (ns).
    pub fn poloha_ms(&self, cas_ns: i64) -> u64 {
        self.posun_ms.saturating_add((cas_ns.max(0) / 1_000_000) as u64)
    }

    /// Čas kontajnera (ns) z polohy médií (ms) – na posun.
    pub fn cas_ns(&self, poloha_ms: u64) -> i64 {
        (poloha_ms.saturating_sub(self.posun_ms).min(i64::MAX as u64 / 1_000_000) as i64) * 1_000_000
    }

    /// Kam sa posunúť po otvorení (`resume_ms`), ak to prúd už nezačína tam (HLS od `stream_offset_ms`).
    pub fn pokracovanie_ns(&self, plan: &Plan) -> Option<i64> {
        let p = plan.pokracovat_ms?;
        let t = self.cas_ns(p);
        (t >= 1_000_000_000).then_some(t)
    }

    fn priebeh(&mut self, cas_ns: i64, udalost: UdalostPriebehu, teraz: Instant) -> Priebeh {
        self.posledne = Some(teraz);
        Priebeh {
            subor: self.subor.clone(),
            dlzka_ms: self.dlzka_ms,
            relacia: self.relacia.clone(),
            ..Priebeh::nove(&self.polozka, self.poloha_ms(cas_ns), udalost)
        }
    }

    /// Volať pri každej udalosti slučky (alebo aspoň raz za sekundu): čas jadra (`None` = ešte nič nehrá)
    /// a pauza. Vráti hlásenie, ak ho treba poslať: `start`, pri pauze `pause`, po pauze a každých 10 s
    /// `progress`.
    pub fn tik(&mut self, cas_ns: Option<i64>, pauza: bool, teraz: Instant) -> Option<Priebeh> {
        let t = cas_ns?;
        match self.faza {
            Faza::Koniec => None,
            Faza::Nezacate => {
                self.faza = if pauza { Faza::Pauza } else { Faza::Hra };
                Some(self.priebeh(t, UdalostPriebehu::Start, teraz))
            }
            Faza::Hra if pauza => {
                self.faza = Faza::Pauza;
                Some(self.priebeh(t, UdalostPriebehu::Pauza, teraz))
            }
            Faza::Pauza if !pauza => {
                self.faza = Faza::Hra;
                Some(self.priebeh(t, UdalostPriebehu::Priebeh, teraz))
            }
            Faza::Hra if self.posledne.is_none_or(|p| teraz.duration_since(p) >= self.interval) => {
                Some(self.priebeh(t, UdalostPriebehu::Priebeh, teraz))
            }
            _ => None,
        }
    }

    /// Posun na `ciel_ns` (čas kontajnera) – hlásenie `seek`.
    pub fn posun(&mut self, ciel_ns: i64, teraz: Instant) -> Option<Priebeh> {
        (self.faza != Faza::Koniec).then(|| self.priebeh(ciel_ns, UdalostPriebehu::Posun, teraz))
    }

    /// Koniec prehrávania (aj zastavenie používateľom) – hlásenie `stop`; potom už nič.
    pub fn koniec(&mut self, cas_ns: i64, teraz: Instant) -> Option<Priebeh> {
        if matches!(self.faza, Faza::Koniec | Faza::Nezacate) {
            self.faza = Faza::Koniec;
            return None;
        }
        self.faza = Faza::Koniec;
        Some(self.priebeh(cas_ns, UdalostPriebehu::Stop, teraz))
    }

    /// Úsek na preskočenie, v ktorom je čas (úvod, zhrnutie, ukážka, reklama – nie záverečné titulky): druh a čas
    /// kontajnera (ns), kam skočiť.
    pub fn preskocenie(&self, cas_ns: i64) -> Option<(&DruhUseku, i64)> {
        let p = self.poloha_ms(cas_ns);
        self.useky.iter().find_map(|u| {
            let koniec = u.do_ms?;
            (u.druh != DruhUseku::Zaver && u.od_ms <= p && p < koniec).then(|| (&u.druh, self.cas_ns(koniec)))
        })
    }

    /// Ďalší diel na ponuku: v záverečných titulkoch, inak posledných 30 s.
    pub fn dalsi_diel(&self, cas_ns: i64) -> Option<&str> {
        let dalsia = self.dalsia.as_deref()?;
        let p = self.poloha_ms(cas_ns);
        let v_zavere = self.useky.iter().any(|u| u.druh == DruhUseku::Zaver && u.od_ms <= p);
        let pred_koncom =
            self.dlzka_ms.is_some_and(|d| p.saturating_add(DALSI_DIEL_PRED_KONCOM.as_millis() as u64) >= d);
        (v_zavere || pred_koncom).then_some(dalsia)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn plan(hls: bool) -> Plan {
        Plan {
            metoda: if hls { MetodaPrehravania::Remux } else { MetodaPrehravania::Priamo },
            url: Some(if hls { "/api/v1/hls/r1/master.m3u8?sig=x" } else { "/api/v1/stream/7?sig=x" }.into()),
            kontajner: None,
            dlzka_ms: Some(3_000_000),
            pokracovat_ms: Some(600_000),
            posun_prudu_ms: hls.then_some(590_000),
            relacia: hls.then(|| "r1".into()),
            video: None,
            zvuk: None,
            moznosti_zvuku: Vec::new(),
            titulky: Vec::new(),
            useky: vec![
                Usek { druh: DruhUseku::Uvod, od_ms: 30_000, do_ms: Some(90_000) },
                Usek { druh: DruhUseku::Zaver, od_ms: 2_900_000, do_ms: None },
            ],
            dalsia_polozka: Some("e2".into()),
            dovody: Vec::new(),
            url_stiahnutia: None,
            zdroj_pokracovania: None,
        }
    }

    #[test]
    fn hlasenia_v_case() {
        let p = plan(false);
        let mut h = HlasenieS3::nove("film", Some("subor1"), &p);
        let t0 = Instant::now();
        let s = |x: u64| t0 + Duration::from_secs(x);
        assert!(h.tik(None, false, s(0)).is_none(), "nič nehrá");
        let a = h.tik(Some(0), false, s(0)).unwrap();
        assert_eq!(
            (a.udalost, a.pozicia_ms, a.subor.as_deref()),
            (UdalostPriebehu::Start, 0, Some("subor1"))
        );
        assert!(h.tik(Some(5_000_000_000), false, s(5)).is_none());
        let b = h.tik(Some(10_000_000_000), false, s(10)).unwrap();
        assert_eq!((b.udalost, b.pozicia_ms), (UdalostPriebehu::Priebeh, 10_000));
        assert_eq!(h.tik(Some(12_000_000_000), true, s(12)).unwrap().udalost, UdalostPriebehu::Pauza);
        assert!(h.tik(Some(12_000_000_000), true, s(60)).is_none(), "počas pauzy nič");
        assert_eq!(h.tik(Some(12_000_000_000), false, s(61)).unwrap().udalost, UdalostPriebehu::Priebeh);
        let c = h.posun(100_000_000_000, s(62)).unwrap();
        assert_eq!((c.udalost, c.pozicia_ms), (UdalostPriebehu::Posun, 100_000));
        assert!(h.tik(Some(101_000_000_000), false, s(63)).is_none(), "časovač od posunu");
        let d = h.koniec(200_000_000_000, s(70)).unwrap();
        assert_eq!((d.udalost, d.dlzka_ms), (UdalostPriebehu::Stop, Some(3_000_000)));
        assert!(h.tik(Some(1), false, s(90)).is_none() && h.koniec(1, s(91)).is_none(), "po konci nič");
    }

    #[test]
    fn hls_od_posunu_prudu() {
        let p = plan(true);
        let mut h = HlasenieS3::nove("film", None, &p);
        // prúd začína na 590 s: čas kontajnera 10 s = poloha 600 s
        assert_eq!(h.poloha_ms(10_000_000_000), 600_000);
        assert_eq!(h.cas_ns(600_000), 10_000_000_000);
        assert_eq!(h.pokracovanie_ns(&p), Some(10_000_000_000));
        let a = h.tik(Some(10_000_000_000), false, Instant::now()).unwrap();
        assert_eq!((a.pozicia_ms, a.relacia.as_deref()), (600_000, Some("r1")));
        // priamy prúd: pokračovanie od 600 s v súbore
        assert_eq!(
            HlasenieS3::nove("f", None, &plan(false)).pokracovanie_ns(&plan(false)),
            Some(600_000_000_000)
        );
    }

    #[test]
    fn uvod_a_dalsi_diel() {
        let h = HlasenieS3::nove("diel", None, &plan(false));
        assert!(h.preskocenie(10_000_000_000).is_none());
        assert_eq!(h.preskocenie(45_000_000_000), Some((&DruhUseku::Uvod, 90_000_000_000)));
        assert!(h.preskocenie(2_950_000_000_000).is_none(), "záverečné titulky sa nepreskakujú – ďalší diel");
        assert_eq!(h.dalsi_diel(2_000_000_000_000), None);
        assert_eq!(h.dalsi_diel(2_900_000_000_000), Some("e2"));
        let mut p = plan(false);
        p.useky.clear();
        let h = HlasenieS3::nove("diel", None, &p);
        assert_eq!(h.dalsi_diel(2_960_000_000_000), None);
        assert_eq!(h.dalsi_diel(2_970_000_000_000), Some("e2"), "30 s pred koncom");
    }

    #[test]
    fn nepodporovany_plan() {
        let mut p = plan(false);
        p.metoda = MetodaPrehravania::Nepodporovane;
        p.dovody = vec!["video_codec".into()];
        let e = otvor_plan(&p, "http://127.0.0.1:1/x", None, VolbyVlakna::default(), VolbyHls::default())
            .unwrap_err();
        assert!(e.to_string().contains("video_codec"), "{e}");
    }
}

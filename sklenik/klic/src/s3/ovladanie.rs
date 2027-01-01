//! **H497 – relácia S3 a ovládanie:** stopa obrazovky pre bránu stlačení ([`crate::ovladanie::brana`]) a detail titulu,
//! ktorý sa zo servera vypýta **raz** – ďalšie OK na ten istý titul počas načítania nič neposielajú a obrazovka hneď
//! povie „Načítavam…“ (nález V4 kontroly H496: 5× OK = 5 žiadostí a obraz sa nezmenil).

use super::*;
use crate::ovladanie::brana;
use orchidea_tv::s3::{AkciaS3, OknoDetailu};

/// Tak dlho je detail „na ceste“; potom sa smie vypýtať znova (odpoveď sa stratila).
const ZIADOST_PLATI: Duration = Duration::from_secs(15);

/// Text hlásenia počas načítania detailu.
const NACITAVAM: &str = "s3.detail.nacitavam";

/// Detail na ceste zo servera: (id, kedy sa vypýtal).
#[derive(Default)]
pub struct ZiadanyDetail(Option<(String, Instant)>);

impl ZiadanyDetail {
    /// Vypýtať `id`? `false` = už je na ceste.
    fn novy(&mut self, id: &str, teraz: Instant) -> bool {
        if self
            .0
            .as_ref()
            .is_some_and(|(x, t)| x == id && teraz.saturating_duration_since(*t) < ZIADOST_PLATI)
        {
            return false;
        }
        self.0 = Some((id.to_string(), teraz));
        true
    }

    /// **H498:** čaká sa na iný titul ako `id`? (Stará odpoveď sa neotvorí namiesto toho, na ktorý človek dal OK.)
    pub(super) fn iny(&self, id: &str) -> bool {
        self.0.as_ref().is_some_and(|(x, _)| x != id)
    }

    /// Detail `id` prišiel (aj vopred) – ďalšie otvorenie sa rozhodne znova podľa jeho veku.
    pub(super) fn prisiel(&mut self, id: &str) {
        self.0.take_if(|(x, _)| x == id);
    }
}

/// Otvára sa obrazovka `o` – od otvorenia detailu sa meria čas po žiadosť o plán (zdvojené OK).
pub(super) fn otvara(o: &ObrazovkaS3) {
    if matches!(o, ObrazovkaS3::Detail(_)) {
        brana::detail_otvoreny();
    }
}

impl RelaciaS3 {
    /// Stopa obrazovky relácie; `None` = zamerané je ľavé menu (náhľad časti pod ním nie je nová obrazovka).
    pub(crate) fn stopa(&self) -> Option<u64> {
        if self.s_menu() && self.menu.v_menu() {
            return None;
        }
        let (titul, okno, prazdna) = match &self.obrazovka {
            ObrazovkaS3::Detail(d) => {
                let okno = match d.okno() {
                    OknoDetailu::Ziadne => 0,
                    OknoDetailu::Verzia(_) => 1,
                    OknoDetailu::Stopy { .. } => 2,
                    OknoDetailu::Zoznamy(_) => 3,
                    OknoDetailu::Nehratelne(_) => 4,
                    OknoDetailu::Pripravuje => 5,
                };
                (d.id().to_string(), okno, false)
            }
            // prvé tituly namiesto „Načítavam…“ sú nová obrazovka – OK stlačené pred nimi ich neotvorí
            ObrazovkaS3::Kniznica(k) => (
                format!("{:?} {:?}", k.zalozka(), k.zoznam()),
                u8::from(k.panel_otvoreny()) + 2 * u8::from(k.okno_mazania().is_some()),
                k.pocet() == 0 && k.zalozka() != orchidea_tv::s3::Zalozka::Hladat,
            ),
            ObrazovkaS3::Zoznamy(z) => (String::new(), 0, z.zoznamy().is_none()),
            _ => (String::new(), 0, false),
        };
        Some(brana::stopa((
            "s3",
            std::mem::discriminant(&self.obrazovka),
            self.spat.len(),
            titul,
            okno,
            prazdna,
        )))
    }

    /// Detail titulu `id` zo servera – len keď už nie je na ceste.
    pub(super) fn vypytaj_detail(&mut self, id: String, v: &mut VysledokS3) {
        if self.detail_hned.ziadany.novy(&id, Instant::now()) {
            v.prikazy.push(PrikazS3::Polozka(id));
        } else {
            brana::detail_caka();
            v.zaznam.push("S3: detail sa už načíta – OK bez ďalšej žiadosti (H497)".into());
        }
    }

    /// Detail nie je v pamäti, čaká sa na server: na karte domova alebo knižnice hneď hlásenie „Načítavam…“.
    pub(super) fn ukaz_nacitanie(&mut self, v: &mut VysledokS3) {
        match &mut self.obrazovka {
            ObrazovkaS3::Domov(d) if d.hlasenie() != Some(NACITAVAM) => {
                if let AkciaS3::Prekresli(o) = d.ukaz_hlasenie(NACITAVAM) {
                    v.krok = KrokS3::KresliOblast { casti: vec![o] };
                }
            }
            ObrazovkaS3::Kniznica(k) if k.hlasenie() != Some(NACITAVAM) => {
                let a = k.udalost(orchidea_tv::s3::UdalostKniznice::Hlasenie(NACITAVAM));
                self.vyrezy_kniznice(a, v);
            }
            _ => {}
        }
    }

    /// Detail prišiel alebo sa nenačítal – už sa naň nečaká; hlásenie „Načítavam…“ preč. Vráti, či na obrazovke bolo.
    pub(super) fn koniec_nacitania(&mut self) -> bool {
        self.novy_detail = false;
        self.detail_hned.ziadany = ZiadanyDetail::default();
        match &mut self.obrazovka {
            ObrazovkaS3::Domov(d) if d.hlasenie() == Some(NACITAVAM) => d.zrus_hlasenie(),
            ObrazovkaS3::Kniznica(k) if k.hlasenie() == Some(NACITAVAM) => k.zrus_hlasenie(),
            _ => return false,
        }
        true
    }
}

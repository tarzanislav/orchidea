//! **Plány prehrávania v rade.** Každý plán znamená pre server prácu (podpis, často aj prevod zvuku), preto sa pošle len
//! taký, na ktorý ešte niekto čaká, a netrpezlivé klikanie sa rozloží v čase. Prvé pustenie nečaká nikdy.

use super::vlakno::Prehratelne;
use crate::prehravanie::ChybaZdroja;
use lyra_s3::PlanZiadost;
use std::sync::mpsc::{Receiver, SendError, Sender, channel};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

/// Ten istý plán znova najskôr po tomto čase a tak často môžu dlhodobo odchádzať aj rôzne.
const ROZOSTUP: Duration = Duration::from_millis(1_500);
/// Toľko rôznych plánov môže odísť hneď za sebou. Pustenie filmu z HLS potrebuje dva (druhý s vybraným zvukom), skok
/// vo filme jeden. Kto skáče ešte rýchlejšie, počká na každý ďalší najviac [`ROZOSTUP`].
const NARAZ: u32 = 4;

pub type Vysledok = Result<Prehratelne, ChybaZdroja>;

/// Komu plán patrí.
pub struct Kto {
    posli: Sender<Vysledok>,
    caka: Weak<()>,
}

/// Plán, na ktorý sa čaká; keď zanikne a plán ešte neodišiel, server sa nepýta.
pub struct Pride {
    pub plan: Receiver<Vysledok>,
    _caka: Arc<()>,
}

pub fn novy() -> (Kto, Pride) {
    let (posli, plan) = channel();
    let caka = Arc::new(());
    (Kto { posli, caka: Arc::downgrade(&caka) }, Pride { plan, _caka: caka })
}

impl Kto {
    pub fn este_caka(&self) -> bool {
        self.caka.strong_count() > 0
    }

    /// Plán, ktorý už nikto nechce, sa vráti.
    pub fn daj(self, v: Vysledok) -> Option<Vysledok> {
        self.posli.send(v).err().map(|SendError(v)| v)
    }
}

/// Kedy plány odišli.
#[derive(Default)]
pub struct Rozostup {
    posledny: Option<(PlanZiadost, Instant)>,
    /// kedy bude zasa voľných všetkých [`NARAZ`] plánov
    volne_vsetky: Option<Instant>,
    najskor: Option<Instant>,
}

impl Rozostup {
    /// O koľko smie plán odísť.
    pub fn za(&self, z: &PlanZiadost, teraz: Instant) -> Duration {
        let zostava = |k: Instant| k.saturating_duration_since(teraz);
        let ten_isty = self.posledny.as_ref().filter(|x| x.0 == *z).map(|x| zostava(x.1 + ROZOSTUP));
        let naraz = self.volne_vsetky.map(|k| zostava(k).saturating_sub(ROZOSTUP * (NARAZ - 1)));
        [ten_isty, naraz, self.najskor.map(zostava)].into_iter().flatten().max().unwrap_or_default()
    }

    pub fn odisiel(&mut self, z: PlanZiadost, teraz: Instant) {
        self.volne_vsetky = Some(self.volne_vsetky.map_or(teraz, |k| k.max(teraz)) + ROZOSTUP);
        self.posledny = Some((z, teraz));
    }

    /// Server si vypýtal chvíľu pokoja.
    pub fn odloz(&mut self, kedy: Instant) {
        self.najskor = Some(kedy);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn netrpezlive_klikanie() {
        let (mut r, t) = (Rozostup::default(), Instant::now());
        let s = |x: f64| Duration::from_secs_f64(x);
        let film = PlanZiadost::pre("a");
        let so_zvukom = PlanZiadost { zvukovy_prud: Some(2), ..film.clone() };
        assert_eq!(r.za(&film, t), Duration::ZERO);
        r.odisiel(film.clone(), t);
        assert_eq!((r.za(&film, t + s(0.5)), r.za(&so_zvukom, t)), (s(1.0), Duration::ZERO));
        assert_eq!(r.za(&film, t + s(1.5)), Duration::ZERO);
        // tri ďalšie hneď, potom jeden za 1,5 sekundy
        for id in ["b", "c", "d"] {
            assert_eq!(r.za(&PlanZiadost::pre(id), t), Duration::ZERO, "{id}");
            r.odisiel(PlanZiadost::pre(id), t);
        }
        let mut najdlhsie = Duration::ZERO;
        let mut teraz = t;
        for i in 0..30 {
            let z = PlanZiadost::pre(&i.to_string());
            najdlhsie = najdlhsie.max(r.za(&z, teraz));
            teraz += r.za(&z, teraz);
            r.odisiel(z, teraz);
            teraz += s(0.4);
        }
        assert_eq!(najdlhsie, s(1.5), "ani netrpezlivý človek nečaká dlhšie");
        assert!((s(40.0)..s(50.0)).contains(&(teraz - t)), "{:?}", teraz - t);
        let t = teraz + s(60.0);
        assert_eq!(r.za(&film, t), Duration::ZERO);
        r.odloz(t + s(20.0));
        assert_eq!(r.za(&film, t + s(9.0)), s(11.0));
    }

    #[test]
    fn plan_ktory_uz_nikto_nechce() {
        let (kto, pride) = novy();
        assert!(kto.este_caka());
        drop(pride);
        assert!(!kto.este_caka());
        let e = ChybaZdroja { text: "nejde".into(), znova: true };
        assert!(kto.daj(Err(e)).is_some());
    }
}

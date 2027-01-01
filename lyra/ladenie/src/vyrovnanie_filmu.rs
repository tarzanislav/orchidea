//! **Vyrovnanie hlasitosti filmu podľa voľby v Nastaveniach** – Vypnuté · Automaticky · Vždy.
//!
//! - **Vypnuté:** [`VyrovnanieFilmu::treba`] je `false`, prehrávanie úpravu vôbec nevolá a zvuk ide ďalej bez zmeny.
//! - **Automaticky:** kým film hrá pokojne, zvuk sa len meria. Pri prvom veľkom výkyve ([`crate::vykyv`]) sa
//!   vyrovnanie plynule zapne a ostane do konca filmu. Film, pri ktorom sa to stalo predtým, začne zapnutý.
//! - **Vždy:** od začiatku filmu.
//!
//! Samotnú úpravu robí [`crate::film`]. Poistka tepla ([`VyrovnanieFilmu::teplo`]) ju potichu vypne aj s meraním
//! a po vychladnutí zase plynule zapne.

use crate::film::{Ovladanie, UpravaFilmu, vahy};
use crate::hlasitost::MeracHlasitosti;
use crate::kanaly::striedavo;
use crate::vykyv::{KROKOV_ZA_S, Vykyv};
use orchidea_media::zvuk::{BlokZvuku, RozlozenieKanalov, UpravaZvuku, VzorkyZvuku};
use std::sync::Arc;

/// Voľba v Nastaveniach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Rezim {
    #[default]
    Vypnute,
    Automaticky,
    Vzdy,
}

impl Rezim {
    /// V poradí, v akom sa ponúkajú.
    pub const VSETKY: [Rezim; 3] = [Rezim::Vypnute, Rezim::Automaticky, Rezim::Vzdy];

    /// Kód na kartu a do denníka.
    pub fn kod(self) -> &'static str {
        match self {
            Rezim::Vypnute => "vypnute",
            Rezim::Automaticky => "automaticky",
            Rezim::Vzdy => "vzdy",
        }
    }

    pub fn z_kodu(t: &str) -> Option<Rezim> {
        Self::VSETKY.into_iter().find(|r| r.kod() == t.trim())
    }

    /// Nasledujúca voľba dokola (OSD prehrávača).
    pub fn dalsi(self) -> Rezim {
        Self::VSETKY[(self as usize + 1) % Self::VSETKY.len()]
    }
}

/// Čo sa s filmom dialo – do záznamu na konci.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Priebeh {
    /// miesto filmu (ns), na ktorom sa vyrovnanie prvý raz zaplo
    pub zaplo_ns: Option<i64>,
    /// najmenší a najväčší zisk pri zapnutom vyrovnaní (dB)
    pub zisk: Option<(f64, f64)>,
    /// koľkokrát zasiahla poistka tepla
    pub tepla: u32,
}

/// Meranie pred prvým výkyvom (Automaticky).
#[derive(Debug)]
struct Posudzovanie {
    rozlozenie: RozlozenieKanalov,
    fs: u32,
    merac: MeracHlasitosti,
    /// rámcov do najbližšieho posúdenia
    zostava: usize,
}

#[derive(Debug)]
pub struct VyrovnanieFilmu {
    rezim: Rezim,
    ovladanie: Arc<Ovladanie>,
    uprava: UpravaFilmu,
    vykyv: Vykyv,
    posudzovanie: Option<Posudzovanie>,
    /// film vyrovnanie potrebuje – zistené teraz alebo pri predošlom prehrávaní
    potrebuje: bool,
    novy_vykyv: bool,
    teplo: bool,
    /// už prešiel nejaký zvuk: ďalšie zapnutie je uprostred filmu
    hra: bool,
    priebeh: Priebeh,
    striedave: Vec<f32>,
}

impl VyrovnanieFilmu {
    /// Nový film; `potrebuje` = minule sa pri ňom vyrovnanie zaplo samo.
    pub fn nove(rezim: Rezim, potrebuje: bool) -> Self {
        let ovladanie = Arc::new(Ovladanie::default());
        let mut v = Self {
            rezim,
            uprava: UpravaFilmu::nova(ovladanie.clone()),
            ovladanie,
            vykyv: Vykyv::default(),
            posudzovanie: None,
            potrebuje,
            novy_vykyv: false,
            teplo: false,
            hra: false,
            priebeh: Priebeh::default(),
            striedave: Vec::new(),
        };
        v.prepni(false);
        v
    }

    pub fn rezim(&self) -> Rezim {
        self.rezim
    }

    /// Zmena voľby počas filmu; platí od ďalšieho bloku zvuku.
    pub fn nastav(&mut self, rezim: Rezim) {
        if self.rezim != rezim {
            self.rezim = rezim;
            self.prepni(false);
        }
    }

    /// Poistka tepla: `true` = vyrovnanie aj meranie preč, kým krabička nevychladne.
    pub fn teplo(&mut self, horuco: bool) {
        if self.teplo != horuco {
            self.priebeh.tepla += u32::from(horuco && self.rezim != Rezim::Vypnute);
            self.teplo = horuco;
            self.prepni(true);
        }
    }

    /// Má prehrávanie úpravu volať? Po vypnutí ešte chvíľu áno, kým sa zisk vráti na nulu.
    pub fn treba(&self) -> bool {
        self.ovladanie.treba() || self.uprava.bezi() || self.posudzuje()
    }

    /// Raz po prvom veľkom výkyve – film si treba zapamätať.
    pub fn vezmi_vykyv(&mut self) -> bool {
        std::mem::take(&mut self.novy_vykyv)
    }

    pub fn priebeh(&self) -> Priebeh {
        self.priebeh
    }

    pub fn zisk_db(&self) -> f64 {
        self.uprava.zisk_db()
    }

    fn posudzuje(&self) -> bool {
        self.rezim == Rezim::Automaticky && !self.potrebuje && !self.teplo
    }

    fn prepni(&mut self, samo: bool) {
        let zapnut = !self.teplo
            && match self.rezim {
                Rezim::Vypnute => false,
                Rezim::Automaticky => self.potrebuje,
                Rezim::Vzdy => true,
            };
        if zapnut && !self.ovladanie.treba() && self.hra {
            self.uprava.nabehni_plynule();
        }
        self.uprava.vypinaj_potichu(samo);
        self.ovladanie.nastav(zapnut, 0.0);
        if !self.posudzuje() {
            self.posudzovanie = None;
        }
    }

    /// Automaticky pred prvým výkyvom: blok sa len zmeria.
    fn posud(&mut self, blok: &BlokZvuku) {
        let (rozlozenie, fs) = (blok.rozlozenie, blok.frekvencia);
        let VzorkyZvuku::F32(v) = &blok.vzorky else { return };
        if rozlozenie.0 == 0 || fs < 1000 {
            return;
        }
        let krok = (fs / KROKOV_ZA_S) as usize;
        let p = match &mut self.posudzovanie {
            Some(p) if p.rozlozenie == rozlozenie && p.fs == fs => p,
            p => {
                let merac = MeracHlasitosti::s_vahami(vahy(rozlozenie), f64::from(fs));
                p.insert(Posudzovanie { rozlozenie, fs, merac, zostava: krok })
            }
        };
        let k = rozlozenie.kanalov() as usize;
        striedavo(v, k, &mut self.striedave);
        let mut zvysok = &self.striedave[..];
        let mut nasiel = false;
        while !zvysok.is_empty() && !nasiel {
            let n = p.zostava.min(zvysok.len() / k);
            let (kus, dalej) = zvysok.split_at(n * k);
            zvysok = dalej;
            p.merac.pridaj(kus);
            p.zostava -= n;
            if p.zostava == 0 {
                p.zostava = krok;
                nasiel = self.vykyv.posud(&p.merac);
            }
        }
        if !nasiel {
            return;
        }
        (self.potrebuje, self.novy_vykyv) = (true, true);
        if let Some(p) = self.posudzovanie.take() {
            self.uprava.prevezmi(p.rozlozenie, p.fs, p.merac);
        }
        self.prepni(false);
    }
}

impl UpravaZvuku for VyrovnanieFilmu {
    fn treba(&mut self) -> bool {
        VyrovnanieFilmu::treba(self)
    }

    fn uprav(&mut self, blok: &mut BlokZvuku) {
        if self.posudzuje() {
            self.posud(blok);
        }
        self.hra = true;
        self.uprava.uprav(blok);
        if self.ovladanie.treba() {
            self.priebeh.zaplo_ns = self.priebeh.zaplo_ns.or(Some(blok.pts_ns.unwrap_or(0)));
            let z = self.uprava.zisk_db();
            let (min, max) = self.priebeh.zisk.unwrap_or((z, z));
            self.priebeh.zisk = Some((min.min(z), max.max(z)));
        }
    }

    fn prerusenie(&mut self) {
        self.uprava.prerusenie();
        self.vykyv.prerusenie();
        if let Some(p) = &mut self.posudzovanie {
            p.merac.zabudni_okno();
            p.zostava = (p.fs / KROKOV_ZA_S) as usize;
        }
    }

    fn oneskorenie_ns(&self) -> i64 {
        self.uprava.oneskorenie_ns()
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::kanaly::po_kanaloch;
    use crate::vykyv::skusky::{FS, zvuk};

    const BLOK: usize = 1536;

    /// Prehrá úsek od `od_s` ako prehrávanie: úpravu volá, len keď ju treba.
    fn prehraj(u: &mut VyrovnanieFilmu, striedave: &[f32], od_s: f64) -> Vec<f32> {
        let mut von = Vec::new();
        for (i, kus) in striedave.chunks(BLOK * 2).enumerate() {
            if !u.treba() {
                von.extend_from_slice(kus);
                continue;
            }
            let mut data = vec![0.0; kus.len()];
            po_kanaloch(kus, 2, &mut data);
            let mut b = BlokZvuku::f32(FS, RozlozenieKanalov::STEREO);
            let pts = ((od_s + (i * BLOK) as f64 / f64::from(FS)) * 1e9) as i64;
            (b.ramcov, b.vzorky, b.pts_ns) = (kus.len() / 2, VzorkyZvuku::F32(data), Some(pts));
            u.uprav(&mut b);
            let VzorkyZvuku::F32(d) = &b.vzorky else { unreachable!() };
            let mut s = Vec::new();
            striedavo(d, 2, &mut s);
            von.extend(s);
        }
        assert_eq!(von.len(), striedave.len());
        von
    }

    /// Hlasitosť po 100 ms (LUFS).
    fn priebeh_hlasitosti(v: &[f32]) -> Vec<f64> {
        let mut m = MeracHlasitosti::novy(2, f64::from(FS));
        v.chunks_exact(FS as usize / 10 * 2)
            .map(|k| {
                m.pridaj(k);
                m.najnovsia().unwrap_or(-99.0)
            })
            .collect()
    }

    fn film() -> Vec<f32> {
        let rec = zvuk(&[(-29.0, 20.0)], true);
        [&rec[..], &zvuk(&[(-8.0, 5.0)], false), &rec, &zvuk(&[(-8.0, 4.0)], false), &rec].concat()
    }

    fn hlasitost(v: &[f32], od: f64, po: f64) -> f64 {
        let mut m = MeracHlasitosti::novy(2, f64::from(FS));
        m.pridaj(&v[(od * f64::from(FS)) as usize * 2..(po * f64::from(FS)) as usize * 2]);
        m.integrovana().unwrap_or(-99.0)
    }

    #[test]
    fn vypnute_nerobi_nic() {
        let mut u = VyrovnanieFilmu::nove(Rezim::Vypnute, true);
        assert!(!u.treba());
        u.teplo(true);
        u.teplo(false);
        assert!(!u.treba() && u.priebeh() == Priebeh::default());
    }

    #[test]
    fn automaticky_sa_zapne_pri_prvom_vybuchu() {
        let film = film();
        let mut u = VyrovnanieFilmu::nove(Rezim::Automaticky, false);
        let von = prehraj(&mut u, &film, 0.0);
        assert!(u.vezmi_vykyv() && !u.vezmi_vykyv());
        let zaplo = u.priebeh().zaplo_ns.unwrap() as f64 / 1e9;
        let l = |od, po| hlasitost(&von, od, po);
        println!(
            "zaplo {zaplo:.2} s; 1. výbuch {:.1} → {:.1}, reč {:.1} → {:.1}, 2. výbuch {:.1}",
            l(20.0, 20.5),
            l(22.0, 25.0),
            l(5.0, 20.0),
            l(30.0, 45.0),
            l(46.0, 49.0)
        );
        assert!((20.4..21.0).contains(&zaplo), "{zaplo}");
        assert_eq!(von[..20 * FS as usize * 2], film[..20 * FS as usize * 2], "pred výbuchom bez zmeny");
        assert!((l(30.0, 45.0) + 18.0).abs() < 2.0, "reč po výbuchu je zrozumiteľná");
        assert!(l(46.0, 49.0) < -16.0, "druhý výbuch už nie je hlasný");
        // hlasitosť výbuchu klesá plynule, nie skokom
        let h = priebeh_hlasitosti(&von);
        for i in 203..248 {
            assert!((h[i] - h[i - 1]).abs() < 2.0, "{i}: {:.1} → {:.1}", h[i - 1], h[i]);
        }
    }

    #[test]
    fn zapamatany_film_a_vzdy_su_zapnute_od_zaciatku() {
        for (rezim, potrebuje) in [(Rezim::Automaticky, true), (Rezim::Vzdy, false)] {
            let mut u = VyrovnanieFilmu::nove(rezim, potrebuje);
            let von = prehraj(&mut u, &film(), 0.0);
            assert_eq!(u.priebeh().zaplo_ns, Some(0));
            assert!(!u.vezmi_vykyv(), "známy film sa nehlási znova");
            assert!((hlasitost(&von, 8.0, 20.0) + 18.0).abs() < 2.0);
        }
    }

    #[test]
    fn pokojny_film_ostane_bez_zmeny() {
        let film = zvuk(&[(-25.0, 40.0), (-21.0, 20.0), (-27.0, 20.0)], true);
        let mut u = VyrovnanieFilmu::nove(Rezim::Automaticky, false);
        assert_eq!(prehraj(&mut u, &film, 0.0), film);
        assert!(u.treba() && !u.vezmi_vykyv() && u.priebeh() == Priebeh::default());
    }

    /// Prepínanie a poistka tepla na čistom tóne: nikde skok ani lupnutie, hlasitosť sa mení plynule.
    #[test]
    fn prepinanie_a_teplo_bez_skoku() {
        let ton: Vec<f32> = (0..FS as usize * 40)
            .flat_map(|i| {
                let s = 0.05 * (2.0 * std::f64::consts::PI * 300.0 * i as f64 / f64::from(FS)).sin() as f32;
                [s, s]
            })
            .collect();
        let mut u = VyrovnanieFilmu::nove(Rezim::Vypnute, false);
        let mut von = Vec::new();
        let usek = BLOK * 2 * 156; // presne 156 blokov, asi 5 s
        for (i, kus) in ton.chunks(usek).enumerate() {
            match i {
                1 => u.nastav(Rezim::Vzdy),
                2 => u.teplo(true),
                4 => u.teplo(false),
                5 => u.nastav(Rezim::Vypnute),
                _ => {}
            }
            von.extend(prehraj(&mut u, kus, i as f64 * 4.992));
        }
        assert!(!u.treba(), "po vypnutí zase nula práce");
        assert_eq!(u.priebeh().tepla, 1);
        let skok = |v: &[f32]| v.iter().zip(&v[2..]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(skok(&von) < 4.1 * skok(&ton), "{} {}", skok(&von), skok(&ton));
        let h = priebeh_hlasitosti(&von);
        let (najviac, kde) = (1..h.len())
            .map(|i| ((h[i] - h[i - 1]).abs(), i))
            .fold((0.0, 0), |a, b| if b.0 > a.0 { b } else { a });
        println!("najväčšia zmena hlasitosti za 100 ms: {najviac:.2} dB v {:.1} s", kde as f64 / 10.0);
        // najviac 2 dB robí zmena zisku, zvyšok prelínanie s oneskoreným tónom v opačnej fáze (jeden blok)
        assert!(najviac < 3.0);
        assert!(h[95] > h[40] + 2.0, "zapnuté");
        assert!((h[190] - h[40]).abs() < 0.1, "horúco = bez vyrovnania");
        assert!(h[245] > h[40] + 2.0, "po vychladnutí zase");
        assert!((h[390] - h[40]).abs() < 0.1);
    }

    #[test]
    fn oneskorenie_len_ked_bezi() {
        let mut u = VyrovnanieFilmu::nove(Rezim::Vypnute, false);
        assert_eq!(u.oneskorenie_ns(), 0);
        u.nastav(Rezim::Vzdy);
        prehraj(&mut u, &zvuk(&[(-25.0, 1.0)], false), 0.0);
        assert!((4_900_000..5_300_000).contains(&u.oneskorenie_ns()), "{}", u.oneskorenie_ns());
    }

    #[test]
    fn kody() {
        for r in Rezim::VSETKY {
            assert_eq!(Rezim::z_kodu(r.kod()), Some(r));
        }
        assert_eq!(Rezim::z_kodu("ano"), None);
        assert_eq!(Rezim::Vzdy.dalsi(), Rezim::Vypnute);
    }
}

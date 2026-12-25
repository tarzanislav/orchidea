//! **Režimy hry bez obrazovky** (kap. 8 návrhu): prehrávač skladby, **nota čaká**, **v rytme** s hodnotením
//! Perfektne / Dobre / Vedľa a **Počúvaj a opakuj**. Obrazovky, profily a odmeny kreslí spoločný herný rámec (H436);
//! tu je len logika – čisté modely bez času a vlákien (čas dáva hostiteľ v milisekundách).
//!
//! - **Pochvala bez trestu** (kap. 8.3): chybný kláves v režime „nota čaká“ nič neposunie, nota ostane čakať;
//!   hostiteľ ho zahrá tichšie. Žiadny „buzzer“.
//! - **Okná presnosti** (kap. 8.2): ZŠ ±60 / ±120 ms, SŠ ±40 / ±90 ms, po odčítaní kalibrácie; s ovládačom IR
//!   o 50 % širšie. Hodnoty sú návrh [H – doladiť meraním s deťmi].

use crate::abc::{Nota, TIKOV_NA_STVRTOVU};

/// Udalosť prehrávača.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Udalost {
    Stlac(u8),
    Pusti(u8),
}

/// Prehrávač nôt v čase (ukážka „Pozeraj ako video“, motív v „Počúvaj a opakuj“, sprievod).
#[derive(Clone, Debug)]
pub struct Prehravac {
    /// (čas v ms, pustenie pred stlačením v tom istom čase, nota)
    udalosti: Vec<(f64, bool, u8)>,
    dalsia: usize,
    cas: f64,
}

/// Milisekundy na tik pri tempe `tempo` (štvrťové noty za minútu) a rýchlosti `rychlost` (1 = 100 %).
pub fn ms_na_tik(tempo: f64, rychlost: f64) -> f64 {
    60_000.0 / (tempo * rychlost.max(0.05) * TIKOV_NA_STVRTOVU as f64)
}

impl Prehravac {
    /// Prehrávač nôt pri `ms_na_tik`; tón sa pustí o chvíľu skôr (legato bez zliatia opakovaného tónu).
    pub fn novy(noty: &[Nota], ms_na_tik: f64) -> Prehravac {
        let mut udalosti = Vec::with_capacity(2 * noty.len());
        for n in noty {
            let medzera = (n.dlzka / 16).min(30);
            udalosti.push((n.zaciatok as f64 * ms_na_tik, false, n.nota));
            udalosti.push(((n.zaciatok + n.dlzka - medzera) as f64 * ms_na_tik, true, n.nota));
        }
        udalosti.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
        Prehravac { udalosti, dalsia: 0, cas: 0.0 }
    }

    /// Posunie čas o `ms`; vráti udalosti, ktoré nastali (v poradí).
    pub fn posun(&mut self, ms: f64) -> Vec<Udalost> {
        self.cas += ms.max(0.0);
        let mut v = Vec::new();
        while let Some(&(t, pusti, n)) = self.udalosti.get(self.dalsia) {
            if t > self.cas + 1e-9 {
                break;
            }
            v.push(if pusti { Udalost::Pusti(n) } else { Udalost::Stlac(n) });
            self.dalsia += 1;
        }
        v
    }

    pub fn hotovo(&self) -> bool {
        self.dalsia >= self.udalosti.len()
    }

    /// Čas od začiatku (ms).
    pub fn cas(&self) -> f64 {
        self.cas
    }
}

/// Melódia na hranie: najvyšší tón každého súzvuku (sprievod a druhé hlasy hrá krabička).
pub fn melodia(noty: &[Nota]) -> Vec<Nota> {
    let mut v: Vec<Nota> = Vec::new();
    for n in noty {
        match v.last_mut() {
            Some(p) if p.zaciatok == n.zaciatok => {
                if n.nota > p.nota {
                    *p = n.clone();
                }
            }
            _ => v.push(n.clone()),
        }
    }
    v
}

/// Výsledok stlačenia v režime „nota čaká“.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Odpoved {
    /// správny tón – ďalšia nota
    Spravne,
    /// iný tón – nota čaká ďalej (zahrať tichšie, nič nehlásiť)
    Inak,
    /// posledná nota zahraná
    Koniec,
}

/// Režim **nota čaká** (bez časového tlaku) a **jedno tlačidlo** (každé stlačenie zahrá ďalší tón).
#[derive(Clone, Debug)]
pub struct NotaCaka {
    tony: Vec<u8>,
    poradie: usize,
    /// prijať tón v ktorejkoľvek oktáve (zúžená klaviatúra v profile Špeciálna škola)
    oktava_volna: bool,
    spravne: usize,
    inak: usize,
}

impl NotaCaka {
    pub fn nova(melodia: &[Nota], oktava_volna: bool) -> NotaCaka {
        NotaCaka {
            tony: melodia.iter().map(|n| n.nota).collect(),
            poradie: 0,
            oktava_volna,
            spravne: 0,
            inak: 0,
        }
    }

    /// Tón, ktorý čaká.
    pub fn ocakavany(&self) -> Option<u8> {
        self.tony.get(self.poradie).copied()
    }

    /// Poradie čakajúcej noty a počet nôt.
    pub fn pozicia(&self) -> (usize, usize) {
        (self.poradie, self.tony.len())
    }

    pub fn stlac(&mut self, nota: u8) -> Odpoved {
        let Some(c) = self.ocakavany() else { return Odpoved::Koniec };
        let zhoda = if self.oktava_volna { nota % 12 == c % 12 } else { nota == c };
        if !zhoda {
            self.inak += 1;
            return Odpoved::Inak;
        }
        self.spravne += 1;
        self.poradie += 1;
        if self.poradie >= self.tony.len() { Odpoved::Koniec } else { Odpoved::Spravne }
    }

    /// Jedno tlačidlo: vráti tón, ktorý sa má zahrať, a posunie sa ďalej (hráč určuje rytmus).
    pub fn jedno_tlacidlo(&mut self) -> Option<u8> {
        let c = self.ocakavany()?;
        self.poradie += 1;
        self.spravne += 1;
        Some(c)
    }

    /// (správne, iné tóny) – pre pozitívne zhrnutie na konci.
    pub fn pocty(&self) -> (usize, usize) {
        (self.spravne, self.inak)
    }
}

/// Okná presnosti v ms (± okolo správneho času).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OknaPresnosti {
    pub perfektne_ms: f64,
    pub dobre_ms: f64,
}

impl OknaPresnosti {
    /// Profil ZŠ 2. stupeň.
    pub const ZS: OknaPresnosti = OknaPresnosti { perfektne_ms: 60.0, dobre_ms: 120.0 };
    /// Profil SŠ.
    pub const SS: OknaPresnosti = OknaPresnosti { perfektne_ms: 40.0, dobre_ms: 90.0 };

    /// S ovládačom IR (oneskorenie a rozptyl prijímača) o 50 % širšie.
    pub fn s_ovladacom_ir(self) -> OknaPresnosti {
        OknaPresnosti { perfektne_ms: self.perfektne_ms * 1.5, dobre_ms: self.dobre_ms * 1.5 }
    }
}

/// Hodnotenie zásahu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zasah {
    Perfektne,
    Dobre,
    Vedla,
}

/// Zhrnutie hry v rytme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Zhrnutie {
    pub perfektne: usize,
    pub dobre: usize,
    pub vedla: usize,
    pub najdlhsia_seria: usize,
    pub body: u64,
    /// 0–3
    pub hviezdicky: u8,
}

/// Režim **v rytme**: každá nota melódie má čas; stlačenie sa priradí k najbližšej nezahranej note s rovnakým tónom
/// v okne „Dobre“. Nezahrané noty, ktorých okno prešlo, sú „Vedľa“ ([`HraVRytme::cas`]).
#[derive(Clone, Debug)]
pub struct HraVRytme {
    /// (čas ms, tón, hodnotenie)
    noty: Vec<(f64, u8, Option<Zasah>)>,
    okna: OknaPresnosti,
    kalibracia_ms: f64,
    seria: usize,
    z: Zhrnutie,
}

impl HraVRytme {
    /// `kalibracia_ms` = o koľko hráč (televízor, klávesnica) bežne mešká – odčíta sa.
    pub fn nova(melodia: &[Nota], ms_na_tik: f64, okna: OknaPresnosti, kalibracia_ms: f64) -> HraVRytme {
        let noty = melodia.iter().map(|n| (n.zaciatok as f64 * ms_na_tik, n.nota, None)).collect();
        HraVRytme { noty, okna, kalibracia_ms, seria: 0, z: Zhrnutie::default() }
    }

    fn zapis(&mut self, z: Zasah) {
        match z {
            Zasah::Perfektne | Zasah::Dobre => {
                self.seria += 1;
                self.z.najdlhsia_seria = self.z.najdlhsia_seria.max(self.seria);
                let zaklad = if z == Zasah::Perfektne { 100 } else { 50 };
                // séria násobí body: každých 10 zásahov za sebou +10 %, najviac 2×
                let nasobok = 10 + (self.seria / 10).min(10) as u64;
                self.z.body += zaklad * nasobok / 10;
                if z == Zasah::Perfektne {
                    self.z.perfektne += 1;
                } else {
                    self.z.dobre += 1;
                }
            }
            Zasah::Vedla => {
                self.seria = 0;
                self.z.vedla += 1;
            }
        }
    }

    /// Stlačenie tónu `nota` v čase `cas_ms` (od začiatku skladby).
    pub fn stlac(&mut self, cas_ms: f64, nota: u8) -> Zasah {
        let t = cas_ms - self.kalibracia_ms;
        let dobre = self.okna.dobre_ms;
        let najblizsia = self
            .noty
            .iter()
            .enumerate()
            .filter(|(_, (c, n, h))| h.is_none() && *n == nota && (c - t).abs() <= dobre)
            .min_by(|a, b| (a.1.0 - t).abs().total_cmp(&(b.1.0 - t).abs()))
            .map(|(i, _)| i);
        let z = match najblizsia {
            Some(i) => {
                let z = if (self.noty[i].0 - t).abs() <= self.okna.perfektne_ms {
                    Zasah::Perfektne
                } else {
                    Zasah::Dobre
                };
                self.noty[i].2 = Some(z);
                z
            }
            None => Zasah::Vedla,
        };
        self.zapis(z);
        z
    }

    /// Posun času: noty, ktorých okno prešlo bez zásahu, sú „Vedľa“; vráti ich počet.
    pub fn cas(&mut self, cas_ms: f64) -> usize {
        let t = cas_ms - self.kalibracia_ms;
        let mut zmeskane = 0;
        for i in 0..self.noty.len() {
            if self.noty[i].2.is_none() && self.noty[i].0 + self.okna.dobre_ms < t {
                self.noty[i].2 = Some(Zasah::Vedla);
                zmeskane += 1;
            }
        }
        for _ in 0..zmeskane {
            self.zapis(Zasah::Vedla);
        }
        zmeskane
    }

    pub fn hotovo(&self) -> bool {
        self.noty.iter().all(|n| n.2.is_some())
    }

    /// Zhrnutie: hviezdičky podľa podielu nôt (Perfektne 1, Dobre ½): 3 od 90 %, 2 od 70 %, 1 od 40 %.
    pub fn zhrnutie(&self) -> Zhrnutie {
        let mut z = self.z;
        let n = self.noty.len().max(1) as f64;
        let podiel = (z.perfektne as f64 + 0.5 * z.dobre as f64) / n;
        z.hviezdicky = if podiel >= 0.9 {
            3
        } else if podiel >= 0.7 {
            2
        } else if podiel >= 0.4 {
            1
        } else {
            0
        };
        z
    }
}

/// Durová stupnica (poltóny od základného tónu) – motívy pre „Počúvaj a opakuj“.
pub const DUROVA: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];

/// Motív na zopakovanie: `dlzka` tónov stupnice od `zaklad` (MIDI), kroky najviac o tercu, deterministický
/// podľa `semienko` (vlastný generátor xorshift64*, Marsaglia 2003 / Vigna 2016).
pub fn motiv(semienko: u64, dlzka: usize, zaklad: u8, stupnica: &[u8]) -> Vec<u8> {
    let mut x = semienko.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut dalsie = || {
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    };
    let n = stupnica.len().max(1) as i32;
    // poloha v stupnici (stupne), začína na základnom tóne, drží sa v rozsahu oktávy a pol
    let mut stupen: i32 = 0;
    let mut v = Vec::with_capacity(dlzka);
    for i in 0..dlzka {
        if i > 0 {
            let krok = match (dalsie() % 5) as i32 - 2 {
                0 => 1,
                k => k,
            }; // −2, −1, +1, +1, +2 stupne
            let najviac = n + n / 2;
            let novy = stupen + krok;
            // na okraji rozsahu sa krok obráti (tón sa nikdy neopakuje)
            stupen = if (0..=najviac).contains(&novy) { novy } else { stupen - krok };
        }
        let okt = stupen.div_euclid(n);
        let pc = stupnica.get(stupen.rem_euclid(n) as usize).copied().unwrap_or(0);
        v.push(zaklad.saturating_add((12 * okt) as u8 + pc));
    }
    v
}

/// Koľko tónov motívu hráč zopakoval správne (po prvú chybu).
pub fn zopakovane(motiv: &[u8], zahrane: &[u8]) -> usize {
    motiv.iter().zip(zahrane).take_while(|(a, b)| a == b).count()
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::abc::citaj;

    fn stupnica() -> Vec<Nota> {
        citaj("L:1/4\nQ:1/4=120\nK:C\nC D E F | [CEG]2 G2 |\n").unwrap().noty
    }

    #[test]
    fn prehravac_v_case() {
        let noty = stupnica();
        let mut p = Prehravac::novy(&noty, ms_na_tik(120.0, 1.0));
        assert_eq!(p.posun(0.0), [Udalost::Stlac(60)]);
        assert!(p.posun(400.0).is_empty(), "štvrťová pri 120 = 500 ms");
        assert_eq!(p.posun(100.0), [Udalost::Pusti(60), Udalost::Stlac(62)]);
        let mut zvysok = Vec::new();
        while !p.hotovo() {
            zvysok.extend(p.posun(50.0));
        }
        let stlacene: Vec<u8> =
            zvysok.iter().filter_map(|u| if let Udalost::Stlac(n) = u { Some(*n) } else { None }).collect();
        assert_eq!(stlacene, [64, 65, 60, 64, 67, 67]);
        assert!((p.cas() - 4000.0).abs() <= 50.0, "{}", p.cas());
        // polovičná rýchlosť = dvojnásobný čas
        assert!((ms_na_tik(120.0, 0.5) - 2.0 * ms_na_tik(120.0, 1.0)).abs() < 1e-9);
    }

    #[test]
    fn nota_caka_a_jedno_tlacidlo() {
        let m = melodia(&stupnica());
        assert_eq!(
            m.iter().map(|n| n.nota).collect::<Vec<_>>(),
            [60, 62, 64, 65, 67, 67],
            "súzvuk → najvyšší tón"
        );
        let mut h = NotaCaka::nova(&m, false);
        assert_eq!(h.stlac(61), Odpoved::Inak);
        assert_eq!(h.ocakavany(), Some(60), "nota čaká");
        assert_eq!(h.stlac(60), Odpoved::Spravne);
        assert_eq!(h.stlac(74), Odpoved::Inak, "iná oktáva bez voľnej oktávy");
        let mut volna = NotaCaka::nova(&m, true);
        volna.stlac(72);
        assert_eq!(volna.pozicia(), (1, 6), "voľná oktáva prijme c²");
        for n in [62, 64, 65, 67] {
            assert_eq!(h.stlac(n), Odpoved::Spravne);
        }
        assert_eq!(h.stlac(67), Odpoved::Koniec);
        assert_eq!(h.pocty(), (6, 2));
        let mut j = NotaCaka::nova(&m, false);
        let tony: Vec<u8> = std::iter::from_fn(|| j.jedno_tlacidlo()).collect();
        assert_eq!(tony, [60, 62, 64, 65, 67, 67]);
    }

    #[test]
    fn hodnotenie_v_rytme() {
        let m = melodia(&stupnica());
        let mt = ms_na_tik(120.0, 1.0);
        let mut h = HraVRytme::nova(&m, mt, OknaPresnosti::ZS, 20.0);
        assert_eq!(h.stlac(20.0 + 30.0, 60), Zasah::Perfektne, "30 ms po kalibrácii");
        assert_eq!(h.stlac(500.0 + 20.0 + 100.0, 62), Zasah::Dobre);
        assert_eq!(h.stlac(1000.0, 61), Zasah::Vedla, "zlý tón");
        assert_eq!(h.cas(1000.0 + 20.0 + 121.0), 1, "e¹ zmeškané");
        assert_eq!(h.stlac(1500.0 + 20.0, 65), Zasah::Perfektne);
        assert_eq!(h.stlac(2000.0 + 20.0, 67), Zasah::Perfektne);
        assert_eq!(h.stlac(3000.0 + 20.0 - 50.0, 67), Zasah::Perfektne);
        assert!(h.hotovo());
        let z = h.zhrnutie();
        assert_eq!((z.perfektne, z.dobre, z.vedla, z.najdlhsia_seria), (4, 1, 2, 3));
        assert_eq!(z.body, 450);
        assert_eq!(z.hviezdicky, 2, "4,5 zo 6 = 75 %");
        // SŠ je prísnejšia, IR širšie
        const { assert!(OknaPresnosti::SS.dobre_ms < OknaPresnosti::ZS.dobre_ms) };
        assert_eq!(OknaPresnosti::ZS.s_ovladacom_ir().perfektne_ms, 90.0);
    }

    #[test]
    fn seria_nasobi_body() {
        let noty: Vec<Nota> = (0..30).map(|i| Nota { zaciatok: i * 480, dlzka: 480, nota: 60 }).collect();
        let mt = ms_na_tik(60.0, 1.0);
        let mut h = HraVRytme::nova(&noty, mt, OknaPresnosti::SS, 0.0);
        for i in 0..30 {
            assert_eq!(h.stlac(i as f64 * 1000.0, 60), Zasah::Perfektne);
        }
        let z = h.zhrnutie();
        // 9 × 100 + 10 × 110 + 10 × 120 + 1 × 130
        assert_eq!((z.body, z.najdlhsia_seria, z.hviezdicky), (3330, 30, 3));
    }

    #[test]
    fn motivy_su_spevne_a_rovnake_pre_semienko() {
        let a = motiv(7, 8, 60, &DUROVA);
        assert_eq!(a, motiv(7, 8, 60, &DUROVA));
        assert_ne!(a, motiv(8, 8, 60, &DUROVA));
        assert_eq!(a[0], 60);
        for w in a.windows(2) {
            assert!(w[0].abs_diff(w[1]) <= 4 && w[0] != w[1], "krok najviac o veľkú tercu: {a:?}");
        }
        for s in 0..200 {
            let m = motiv(s, 8, 60, &DUROVA);
            assert!(m.iter().all(|&n| (60..=79).contains(&n) && DUROVA.contains(&((n - 60) % 12))), "{m:?}");
        }
        assert_eq!(zopakovane(&a, &a), 8);
        assert_eq!(zopakovane(&[60, 62, 64], &[60, 62, 65]), 2);
    }
}

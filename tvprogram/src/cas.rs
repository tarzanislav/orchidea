//! **Čas na hodinách** – miestny čas, televízne dni a časová os (šošovka).
//!
//! Program má časy v UTC, človek žije podľa hodín na stene. Pravidlá podľa vzorov Večernice (tie zodpovedajú
//! správaniu `Date` v ECMAScript, ECMA-262 kap. 21.4 – LocalTime a UTC s rozlíšením „compatible“):
//! - čas na hodinách, ktorý pri prechode na letný čas **neexistuje** (2:30 v marci), sa berie s posunom spred
//!   prechodu – 2:30 je teda 3:30 letného času,
//! - čas, ktorý pri návrate na zimný čas nastane **dvakrát** (2:30 v októbri), je ten skorší,
//! - minúty dňa nad 1440 pokračujú do ďalšieho dňa (29:00 = 5:00 nasledujúceho dňa).
//!
//! Predvolené pásmo je SEČ/SELČ podľa smernice 2000/84/ES (`orchidea_lokalizacia::kalendar`), Windows aj krabička
//! počítajú rovnako; iné pásmo dá [`Pasmo::Pevne`].

use orchidea_lokalizacia::kalendar::posun_miestneho_casu;
use orchidea_pomocky::datum::datum_z_dni;

const DEN: i64 = 86_400;

/// Časové pásmo hodín diváka.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pasmo {
    /// SEČ (+1 h), v lete SELČ (+2 h) – Slovensko a Česko
    #[default]
    StredoEuropske,
    /// pevný posun voči UTC v sekundách (bez letného času)
    Pevne(i64),
}

impl Pasmo {
    /// Posun voči UTC v sekundách v okamihu `t`.
    pub fn posun(self, t: i64) -> i64 {
        match self {
            Pasmo::StredoEuropske => posun_miestneho_casu(t),
            Pasmo::Pevne(p) => p,
        }
    }

    /// Čas na hodinách ako „sekundy od 1970“ bez pásma.
    pub fn miestny(self, t: i64) -> i64 {
        t + self.posun(t)
    }

    /// Opak [`Pasmo::miestny`]: čas na hodinách → UTC (pravidlá pre neexistujúci a dvojitý čas v úvode modulu).
    pub fn utc(self, miestny: i64) -> i64 {
        let pred = self.posun(miestny - DEN);
        let po = self.posun(miestny + DEN);
        let mut platne = [pred, po].into_iter().map(|o| miestny - o).filter(|&t| self.miestny(t) == miestny);
        match (platne.next(), platne.next()) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            _ => miestny - pred,
        }
    }

    /// Polnoc dňa, v ktorom je `t` (podľa hodín).
    pub fn polnoc(self, t: i64) -> i64 {
        self.utc(self.miestny(t).div_euclid(DEN) * DEN)
    }

    /// Posun o celé dni so zreteľom na letný čas (čas na hodinách ostane).
    pub fn posun_dni(self, t: i64, dni: i64) -> i64 {
        self.utc(self.miestny(t) + dni * DEN)
    }

    /// Čas na hodinách `minuty` od polnoci dňa `polnoc` (aj v deň zmeny letného času; nad 1440 = ďalší deň).
    pub fn cas_dna(self, polnoc: i64, minuty: i64) -> i64 {
        self.utc(self.miestny(polnoc).div_euclid(DEN) * DEN + minuty * 60)
    }

    /// Deň v týždni: 0 = nedeľa … 6 = sobota.
    pub fn den_v_tyzdni(self, t: i64) -> u32 {
        (self.miestny(t).div_euclid(DEN) + 4).rem_euclid(7) as u32
    }

    /// Hodina na hodinách 0–23.
    pub fn hodina(self, t: i64) -> u32 {
        (self.miestny(t).rem_euclid(DEN) / 3600) as u32
    }

    /// Minúty od polnoci na hodinách 0–1439.
    pub fn minuta_dna(self, t: i64) -> i64 {
        self.miestny(t).rem_euclid(DEN) / 60
    }

    /// Dátum na hodinách (rok, mesiac, deň).
    pub fn datum(self, t: i64) -> (i64, u32, u32) {
        datum_z_dni(self.miestny(t).div_euclid(DEN))
    }
}

/// Televízny deň sa začína o piatej ráno.
pub const RANO_S: i64 = 5 * 3600;

/// Kľúč televízneho dňa (5:00 – 5:00) – miestny dátum `RRRR-MM-DD`.
pub fn kluc_dna(t: i64, pasmo: Pasmo) -> String {
    let (r, m, d) = pasmo.datum(t - RANO_S);
    format!("{r:04}-{m:02}-{d:02}")
}

/// `hh:mm` na hodinách.
pub fn hhmm(t: i64, pasmo: Pasmo) -> String {
    let m = pasmo.minuta_dna(t);
    format!("{}:{:02}", m / 60, m % 60)
}

// ------------------------------------------------------------------------------------------------ šošovka

/// Časová šošovka: prevod času na vodorovnú polohu 0–1. Okolo stredu plynie čas takmer rovnomerne a s veľkou
/// mierkou, ku krajom sa plynulo zhusťuje – celý deň sa zmestí na obrazovku a najbližšie hodiny ostanú čitateľné.
/// Krivka `asinh((t − stred) / k)` je pri strede lineárna, ďaleko logaritmická, vždy rastúca a má presnú inverziu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sosovka {
    pub od: i64,
    pub do_: i64,
    pub stred: i64,
    /// 0 = rovnomerná mriežka, 1 = najsilnejšie priblíženie
    pub sila: f64,
}

impl Sosovka {
    /// Mierka v sekundách: 20 min · 2^((1 − sila) · 6).
    fn mierka(&self) -> f64 {
        20.0 * 60.0 * 2f64.powf((1.0 - self.sila) * 6.0)
    }

    fn krivka(&self, t: f64) -> f64 {
        let d = t - self.stred as f64;
        if self.sila <= 0.0 { d } else { (d / self.mierka()).asinh() }
    }

    /// Poloha 0–1; časy mimo okna sa oseknú na okraj.
    pub fn na_polohu(&self, t: i64) -> f64 {
        let a = self.krivka(self.od as f64);
        let b = self.krivka(self.do_ as f64);
        ((self.krivka(t as f64) - a) / (b - a)).clamp(0.0, 1.0)
    }

    /// Presný opak [`Sosovka::na_polohu`] (sekundy, desatinne).
    pub fn na_cas(&self, poloha: f64) -> f64 {
        let a = self.krivka(self.od as f64);
        let b = self.krivka(self.do_ as f64);
        let u = a + poloha.clamp(0.0, 1.0) * (b - a);
        if self.sila <= 0.0 { self.stred as f64 + u } else { self.stred as f64 + u.sinh() * self.mierka() }
    }

    /// Celé hodiny, ktorých popisky sa pri šírke `sirka` (body) zmestia vedľa seba s rozostupom `min_rozostup`;
    /// prednosť majú násobky 6, potom 3, potom párne hodiny.
    pub fn hodiny(&self, sirka: f64, min_rozostup: f64, pasmo: Pasmo) -> Vec<i64> {
        let mut vsetky: Vec<(i64, f64, u8)> = Vec::new();
        let mut t = pasmo.utc(pasmo.miestny(self.od).div_euclid(3600) * 3600);
        while t <= self.do_ {
            if t >= self.od {
                let h = pasmo.hodina(t);
                let vaha = if h.is_multiple_of(6) {
                    0
                } else if h.is_multiple_of(3) {
                    1
                } else if h.is_multiple_of(2) {
                    2
                } else {
                    3
                };
                vsetky.push((t, self.na_polohu(t) * sirka, vaha));
            }
            t += 3600;
        }
        vsetky.sort_by(|a, b| a.2.cmp(&b.2).then(a.0.cmp(&b.0)));
        let mut vysledok: Vec<(i64, f64)> = Vec::new();
        for (t, x, _) in vsetky {
            if vysledok.iter().all(|w| (w.1 - x).abs() >= min_rozostup) {
                vysledok.push((t, x));
            }
        }
        let mut v: Vec<i64> = vysledok.into_iter().map(|x| x.0).collect();
        v.sort_unstable();
        v
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_pomocky::datum::dni_z_datumu;

    fn utc(r: i64, m: u32, d: u32, h: i64, min: i64) -> i64 {
        dni_z_datumu(r, m, d) * DEN + h * 3600 + min * 60
    }

    #[test]
    fn letny_cas() {
        let p = Pasmo::default();
        // 28. 3. 2027: 2:00 SEČ → 3:00 SELČ (1:00 UTC)
        let polnoc = p.polnoc(utc(2027, 3, 28, 12, 0));
        assert_eq!(polnoc, utc(2027, 3, 27, 23, 0));
        assert_eq!(p.cas_dna(polnoc, 150), utc(2027, 3, 28, 1, 30)); // 2:30 neexistuje → 3:30 SELČ
        assert_eq!(p.cas_dna(polnoc, 180), utc(2027, 3, 28, 1, 0));
        assert_eq!(p.posun_dni(polnoc, 1), utc(2027, 3, 28, 22, 0));
        // 31. 10. 2027: 3:00 SELČ → 2:00 SEČ; 2:30 dvakrát → skorší
        let polnoc = p.polnoc(utc(2027, 10, 31, 12, 0));
        assert_eq!(p.cas_dna(polnoc, 150), utc(2027, 10, 31, 0, 30));
        assert_eq!(p.den_v_tyzdni(polnoc), 0);
        assert_eq!(kluc_dna(utc(2027, 3, 28, 2, 59), p), "2027-03-27");
        // v deň zmeny sa televízny deň začína o 6:00 SELČ (5 h pred ňou je ešte 27. 3.)
        assert_eq!(kluc_dna(utc(2027, 3, 28, 3, 0), p), "2027-03-27");
        assert_eq!(kluc_dna(utc(2027, 3, 28, 4, 0), p), "2027-03-28");
        assert_eq!(hhmm(utc(2027, 3, 28, 18, 15), p), "20:15");
    }
}

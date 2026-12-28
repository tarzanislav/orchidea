//! **Súvislá časová os záznamu** – archív IPTV býva poskladaný z kusov a časové značky (PTS, DTS) medzi nimi môžu
//! skočiť hocikam dopredu aj dozadu (reštart nahrávania, reklamný blok z iného zdroja), často bez akéhokoľvek
//! ohlásenia (`EXT-X-DISCONTINUITY`, indikátor nespojitosti). Kto by takým značkám veril, zahodil by celý zvyšok
//! záznamu ako „pred začiatkom“ alebo „za koncom“.
//!
//! Os rozdelí značky na **úseky**: v úseku je posun stály, na skoku vznikne nový úsek, ktorý nadviaže na koniec
//! stopy, čo skočila prvá. Ostatné stopy sa k úseku pridajú, keď ich značky ležia pri ňom – vzájomná poloha obrazu
//! a zvuku ostane presne podľa zdroja. Skutočná medzera do [`Prahy::vpred`] ostane medzerou.

/// Čo je ešte bežný priebeh (v jednotkách osi).
#[derive(Debug, Clone, Copy)]
pub struct Prahy {
    /// najväčší krok dopredu medzi susednými paketmi stopy
    pub vpred: i64,
    /// najväčší krok dozadu (čas dekódovania stopy má rásť)
    pub vzad: i64,
}

impl Prahy {
    /// Prahy pre os s toľkými jednotkami za sekundu: 10 s dopredu, pol sekundy dozadu.
    pub fn za_sekundu(jednotiek: i64) -> Prahy {
        Prahy { vpred: 10 * jednotiek, vzad: jednotiek / 2 }
    }
}

#[derive(Debug, Clone, Copy)]
struct Usek {
    posun: i64,
    /// najvyššia značka úseku, akú zatiaľ mal obraz alebo zvuk
    naj: i64,
}

#[derive(Debug, Clone, Copy)]
struct StavStopy {
    usek: usize,
    posledna: i64,
    /// koniec posledného paketu na súvislej osi
    koniec: i64,
}

/// Súvislá os všetkých stôp jedného záznamu.
#[derive(Debug)]
pub struct OsCasu {
    prahy: Prahy,
    useky: Vec<Usek>,
    stopy: Vec<Option<StavStopy>>,
}

impl OsCasu {
    pub fn nova(prahy: Prahy) -> OsCasu {
        OsCasu { prahy, useky: Vec::new(), stopy: Vec::new() }
    }

    /// Koľko skokov os zatiaľ preklenula.
    pub fn skokov(&self) -> usize {
        self.useky.len().saturating_sub(1)
    }

    fn pri_useku(&self, u: usize, t: i64, okraj: i64) -> bool {
        (t - self.useky[u].naj).abs() <= okraj
    }

    /// Posun, ktorý treba pripočítať k značkám paketu stopy `stopa` s časom dekódovania `t` a dĺžkou `trvanie`.
    /// `riedka` = titulky: medzi paketmi môže byť hocijaká medzera, nový úsek nikdy nezačnú.
    pub fn posun(&mut self, stopa: usize, t: i64, trvanie: i64, riedka: bool) -> i64 {
        if self.stopy.len() <= stopa {
            self.stopy.resize(stopa + 1, None);
        }
        if self.useky.is_empty() {
            self.useky.push(Usek { posun: 0, naj: t });
        }
        let posledny = self.useky.len() - 1;
        let stav = self.stopy[stopa];
        let usek = match stav {
            _ if riedka => {
                let odkial = stav.map_or(0, |s| s.usek);
                (odkial..=posledny)
                    .rev()
                    .find(|&u| self.pri_useku(u, t, 3 * self.prahy.vpred))
                    .unwrap_or(posledny)
            }
            Some(s) if (-self.prahy.vzad..=self.prahy.vpred).contains(&(t - s.posledna)) => s.usek,
            // skok: k novšiemu úseku, pri ktorom značka leží, inak začne nový
            Some(s) => {
                match (s.usek + 1..=posledny).rev().find(|&u| self.pri_useku(u, t, self.prahy.vpred)) {
                    Some(u) => u,
                    None => {
                        self.useky.push(Usek { posun: s.koniec - t, naj: t });
                        self.useky.len() - 1
                    }
                }
            }
            // prvý paket stopy; ďaleko od všetkých úsekov (staré pakety inej stopy na začiatku) začne nový
            None => match (0..=posledny).rev().find(|&u| self.pri_useku(u, t, self.prahy.vpred)) {
                Some(u) => u,
                None => {
                    let koniec = self.stopy.iter().flatten().map(|s| s.koniec).max().unwrap_or(t);
                    self.useky.push(Usek { posun: koniec - t, naj: t });
                    self.useky.len() - 1
                }
            },
        };
        let u = &mut self.useky[usek];
        if !riedka {
            u.naj = u.naj.max(t);
        }
        let posun = u.posun;
        let koniec = t + posun + trvanie.max(0);
        self.stopy[stopa] = Some(StavStopy {
            usek,
            posledna: t,
            koniec: stav.map_or(koniec, |s| if s.usek == usek { s.koniec.max(koniec) } else { koniec }),
        });
        posun
    }

    /// Čas na súvislej osi pre značku, o ktorej sa vie, že patrí približne k času `odhad` (titulky podľa polohy
    /// v zozname): úsek, s ktorým vyjde najbližšie; `None`, keď žiadny nevyjde do `okraj`.
    pub fn blizko(&self, t: i64, odhad: i64, okraj: i64) -> Option<i64> {
        self.useky
            .iter()
            .map(|u| t + u.posun)
            .min_by_key(|x| (x - odhad).abs())
            .filter(|x| (x - odhad).abs() <= okraj)
    }
}

/// Trvanie snímky alebo rámca (ns) zmerané z časov dekódovania (ns, v poradí): priemer krokov, keď sú rovnomerné
/// (odchýlka od mediánu do 20 % aspoň pri deviatich z desiatich). Prehrávače ho potrebujú: VLC bez neho pri snímkach
/// B nevie, ako ďaleko je, a načíta dopredu celú skupinu snímok – prepnutie zvuku potom trvá aj 10 sekúnd.
pub fn zmeraj_trvanie(casy: &[i64]) -> Option<u64> {
    let mut kroky: Vec<i64> = casy.windows(2).map(|w| w[1] - w[0]).filter(|k| *k > 0).collect();
    if kroky.len() < 8 {
        return None;
    }
    kroky.sort_unstable();
    let median = kroky[kroky.len() / 2];
    let bezne: Vec<i64> = kroky.iter().copied().filter(|k| (k - median).abs() * 5 <= median).collect();
    if bezne.len() * 10 < kroky.len() * 9 {
        return None;
    }
    u64::try_from(bezne.iter().sum::<i64>() / bezne.len() as i64).ok()
}

#[cfg(test)]
mod skusky {
    use super::*;

    const S: i64 = 90_000;

    /// Obraz (stopa 0, 25 sn/s) a zvuk (stopa 1, o 0,3 s pozadu v multiplexe) po kusoch so začiatkom `z` a dĺžkou `d` s.
    fn kusy(v: &[(i64, i64)]) -> (Vec<Vec<i64>>, OsCasu) {
        let mut os = OsCasu::nova(Prahy::za_sekundu(S));
        let mut von = vec![Vec::new(), Vec::new()];
        for &(z, d) in v {
            for i in 0..d * 25 {
                let t = z * S + i * 3600;
                von[0].push(t + os.posun(0, t, 3600, false));
                if i >= 7 {
                    let a = t - 7 * 3600;
                    von[1].push(a + os.posun(1, a, 3600, false));
                }
            }
            for i in 0..7 {
                let a = (z + d) * S - 7 * 3600 + i * 3600;
                von[1].push(a + os.posun(1, a, 3600, false));
            }
        }
        (von, os)
    }

    #[test]
    fn skoky_dopredu_dozadu_a_prekryv() {
        for druhy in [50_000, 3, 1_055, 1_075, 95_000] {
            let (v, os) = kusy(&[(1000, 60), (druhy, 40), (20, 30)]);
            assert_eq!(os.skokov(), 2, "druhý kus od {druhy} s");
            for s in &v {
                assert_eq!(s.len(), 130 * 25);
                assert!(s.windows(2).all(|w| w[1] - w[0] == 3600), "os je súvislá, druhý kus od {druhy} s");
            }
            assert_eq!(v[0][0], v[1][0], "obraz a zvuk spolu");
        }
    }

    #[test]
    fn stare_pakety_na_zaciatku() {
        // zvyšok zvuku z iného času pred začiatkom záznamu nesmie posunúť celý záznam ani rozísť obraz so zvukom
        let mut os = OsCasu::nova(Prahy::za_sekundu(S));
        for i in 0..20 {
            os.posun(1, 5 * S + i * 1920, 1920, false);
        }
        let (o, z) =
            (1000 * S + os.posun(0, 1000 * S, 3600, false), 1000 * S + os.posun(1, 1000 * S, 1920, false));
        assert_eq!(o, z);
        assert_eq!(o, 5 * S + 20 * 1920);
    }

    #[test]
    fn medzera_a_titulky() {
        // chýbajúcich 8 s ostane medzerou
        let (v, os) = kusy(&[(1000, 60), (1068, 10)]);
        assert_eq!(os.skokov(), 0);
        assert_eq!(v[0][1500] - v[0][1499], 8 * S + 3600);
        // titulky po minúte patria k úseku, pri ktorom ležia
        let mut os = OsCasu::nova(Prahy::za_sekundu(S));
        assert_eq!(os.posun(0, 100 * S, 3600, false), 0);
        for t in 0..90 {
            os.posun(0, (101 + t) * S, S, false);
        }
        assert_eq!(os.posun(2, 189 * S, 0, true), 0);
        let p = os.posun(0, 5 * S, S, false);
        assert_eq!(p, 186 * S);
        assert_eq!(os.posun(2, 6 * S, 0, true), p);
        assert_eq!(os.blizko(7 * S, 192 * S, 60 * S), Some(193 * S));
        assert_eq!(os.blizko(7 * S, 500 * S, 60 * S), None);
    }

    #[test]
    fn trvanie_snimky() {
        let c: Vec<i64> = (0..60).map(|i| i * 1_001_000_000 / 30).collect();
        assert!((33_366_000..=33_367_000).contains(&zmeraj_trvanie(&c).unwrap()));
        assert_eq!(zmeraj_trvanie(&[0, 40, 80]), None, "málo snímok");
        assert_eq!(zmeraj_trvanie(&(0..40).map(|i| i * i * 1000).collect::<Vec<_>>()), None, "premenlivé");
    }
}

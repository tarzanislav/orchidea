//! H74 (A, 7. 12. 2026): **pretáčanie klávesmi** v prehrávači filmu – posun dopredu aj dozadu, opakované stlačenie
//! zrýchľuje krok, posun sa vykoná až po krátkom pokoji (nie pri každom stlačení).
//!
//! Postreh vlastníka (02 X96, 7. 12. 21:10): „Pretáčanie videa dopredu nefunguje.“ Rozbor kódu ([F]): každé
//! stlačenie (`Prikaz::Posun`) robilo hneď celý posun – kontajner, vyprázdnenie dekodéra, pri S3 nová požiadavka
//! na server – a ďalší posun rátal od času hodín, ktoré po posune nebežia, kým nepríde prvá snímka a zvuk
//! (`st.cas_ns` = `None`): ďalšie stlačenia sa **zahodili**. Teraz sa stlačenia zbierajú do cieľa od poslednej
//! známej polohy (alebo od cieľa predošlého posunu) a posun ide raz, po [`POKOJ`] bez stlačenia.
//!
//! Krok: prvé tri stlačenia v sérii po 10 s, potom 30 s, 1 min, 2 min, 5 min; krok rastie najviac o jeden stupeň
//! za sekundu série (podržaný kláves pri ~15 opakovaniach za sekundu nepreskočí hneď celý film). Zmena smeru
//! začne od kroku 10 s z doterajšieho cieľa (návrat po prestrelení). Väčší základný krok klávesu (Hore/Dole =
//! 1 min) sa nezmenší.
//!
//! Bez vlastného časovača (chladný systém): slučka prehrávača sa budí aj tak najviac po 100 ms a v každom kole sa
//! opýta [`Pretacanie::hotovy`].

use std::time::{Duration, Instant};

/// Pokoj bez stlačenia, po ktorom sa zozbieraný posun vykoná.
pub const POKOJ: Duration = Duration::from_millis(800);
/// Kroky série (ms): stupeň = min(stlačení / 3, sekúnd série).
pub const KROKY_MS: [i64; 5] = [10_000, 30_000, 60_000, 120_000, 300_000];

#[derive(Debug, Clone, Copy)]
struct Seria {
    zaciatok: Instant,
    posledne: Instant,
    dopredu: bool,
    /// stlačení v tomto smere (od začiatku série alebo od zmeny smeru)
    stlaceni: u32,
    /// stlačení spolu (do riadku `FILM_POSUN`)
    spolu: u32,
    ciel: i64,
}

/// Zberač stlačení pretáčania (jeden na prehrávanie).
#[derive(Debug, Default)]
pub struct Pretacanie {
    seria: Option<Seria>,
    /// posledná známa poloha (ns) – hodiny po posune chvíľu nebežia
    poloha: Option<i64>,
}

/// Krok `stlacenie`-tého stlačenia (od 0) v sérii trvajúcej `trvanie`, najmenej `zaklad` (ns, kladný).
pub fn krok_ns(zaklad: i64, stlacenie: u32, trvanie: Duration) -> i64 {
    let podla_poctu = (stlacenie / 3) as usize;
    let podla_casu = trvanie.as_secs() as usize;
    let stupen = podla_poctu.min(podla_casu).min(KROKY_MS.len() - 1);
    (KROKY_MS[stupen] * 1_000_000).max(zaklad)
}

impl Pretacanie {
    /// Poloha prehrávania z hodín (ak bežia) – volať v každom kole.
    pub fn poloha(&mut self, cas_ns: Option<i64>) {
        if cas_ns.is_some() {
            self.poloha = cas_ns;
        }
    }

    /// Posun sa vykonal (aj z OSD alebo pokračovanie po pauze) – kým hodiny nebežia, poloha je cieľ.
    pub fn posunute(&mut self, ciel_ns: i64) {
        self.poloha = Some(ciel_ns);
        self.seria = None;
    }

    /// Zruší zozbieraný posun (iný posun z OSD má prednosť).
    pub fn zrus(&mut self) {
        self.seria = None;
    }

    /// Cieľ zozbieraného posunu (ns), kým čaká na pokoj.
    #[cfg(test)]
    pub fn ciel(&self) -> Option<i64> {
        self.seria.map(|s| s.ciel)
    }

    /// Stlačenie pretáčania o `krok` (ns, záporný = dozadu); `dlzka` = trvanie filmu (cieľ najviac 1 s pred
    /// koncom). Vráti nový cieľ, alebo `None`, keď poloha ešte nie je známa (nič nehrá).
    pub fn stlacenie(&mut self, krok: i64, teraz: Instant, dlzka: Option<i64>) -> Option<i64> {
        let dopredu = krok >= 0;
        let zaklad = krok.unsigned_abs().min(i64::MAX as u64) as i64;
        let s = match self.seria {
            // pokračovanie série (aj po zmene smeru – od doterajšieho cieľa, krok znova od najmenšieho)
            Some(s) if teraz.saturating_duration_since(s.posledne) < POKOJ => {
                if s.dopredu == dopredu {
                    s
                } else {
                    Seria { zaciatok: teraz, dopredu, stlaceni: 0, ..s }
                }
            }
            _ => {
                Seria { zaciatok: teraz, posledne: teraz, dopredu, stlaceni: 0, spolu: 0, ciel: self.poloha? }
            }
        };
        let k = krok_ns(zaklad, s.stlaceni, teraz.saturating_duration_since(s.zaciatok));
        let mut ciel = if dopredu { s.ciel.saturating_add(k) } else { s.ciel.saturating_sub(k) };
        if let Some(d) = dlzka.filter(|&d| d > 0) {
            ciel = ciel.min((d - 1_000_000_000).max(0));
        }
        let ciel = ciel.max(0);
        self.seria = Some(Seria { posledne: teraz, stlaceni: s.stlaceni + 1, spolu: s.spolu + 1, ciel, ..s });
        Some(ciel)
    }

    /// Po [`POKOJ`] od posledného stlačenia: (cieľ v ns, počet stlačení) – posun treba vykonať teraz.
    pub fn hotovy(&mut self, teraz: Instant) -> Option<(i64, u32)> {
        let s = self.seria.filter(|s| teraz.saturating_duration_since(s.posledne) >= POKOJ)?;
        self.seria = None;
        Some((s.ciel, s.spolu))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const S: i64 = 1_000_000_000;

    #[test]
    fn kroky_rastu_s_poctom_aj_casom() {
        let z = 10 * S;
        assert_eq!(krok_ns(z, 0, Duration::ZERO), 10 * S);
        assert_eq!(krok_ns(z, 3, Duration::ZERO), 10 * S, "rýchle stlačenia – krok rastie až s časom");
        assert_eq!(krok_ns(z, 3, Duration::from_millis(1500)), 30 * S);
        assert_eq!(krok_ns(z, 6, Duration::from_secs(2)), 60 * S);
        assert_eq!(krok_ns(z, 9, Duration::from_secs(3)), 120 * S);
        assert_eq!(krok_ns(z, 40, Duration::from_secs(60)), 300 * S, "najviac 5 min");
        assert_eq!(krok_ns(z, 2, Duration::from_secs(60)), 10 * S, "pomalé stlačenia – krok podľa počtu");
        assert_eq!(krok_ns(60 * S, 0, Duration::ZERO), 60 * S, "Hore/Dole: 1 min");
    }

    #[test]
    fn stlacenia_sa_zbieraju_a_posun_ide_po_pokoji() {
        let t0 = Instant::now();
        let t = |ms: u64| t0 + Duration::from_millis(ms);
        let mut p = Pretacanie::default();
        assert_eq!(p.stlacenie(10 * S, t(0), None), None, "bez polohy nič");
        p.poloha(Some(100 * S));
        p.poloha(None);
        // 5 stlačení dopredu po 300 ms: štyri po 10 s (4. stlačenie ešte v prvej sekunde série), piate 30 s
        let mut ciele = Vec::new();
        for i in 0..5 {
            ciele.push(p.stlacenie(10 * S, t(i * 300), None).unwrap() / S);
            assert_eq!(p.hotovy(t(i * 300 + 100)), None, "počas série sa neposúva");
        }
        assert_eq!(ciele, [110, 120, 130, 140, 170]);
        assert_eq!(p.ciel(), Some(170 * S));
        assert_eq!(p.hotovy(t(1200 + 799)), None);
        assert_eq!(p.hotovy(t(1200 + 800)), Some((170 * S, 5)));
        assert_eq!(p.hotovy(t(5000)), None, "posun len raz");
        assert_eq!(p.ciel(), None);
    }

    #[test]
    fn dozadu_zmena_smeru_a_hranice() {
        let t0 = Instant::now();
        let t = |ms: u64| t0 + Duration::from_millis(ms);
        let mut p = Pretacanie::default();
        p.poloha(Some(25 * S));
        assert_eq!(p.stlacenie(-10 * S, t(0), None), Some(15 * S));
        assert_eq!(p.stlacenie(-10 * S, t(200), None), Some(5 * S));
        assert_eq!(p.stlacenie(-10 * S, t(400), None), Some(0), "nie pred začiatok");
        // zmena smeru: od cieľa, krok znova 10 s
        assert_eq!(p.stlacenie(10 * S, t(600), None), Some(10 * S));
        assert_eq!(p.hotovy(t(1400)), Some((10 * S, 4)));
        // koniec filmu: najviac 1 s pred ním
        p.posunute(10 * S);
        assert_eq!(p.stlacenie(60 * S, t(3000), Some(40 * S)), Some(39 * S));
        // po pokoji nová séria od polohy (nie od starého cieľa)
        assert_eq!(p.hotovy(t(3800)), Some((39 * S, 1)));
        p.poloha(Some(39 * S + 500_000_000));
        assert_eq!(p.stlacenie(-10 * S, t(9000), None), Some(29 * S + 500_000_000));
        p.zrus();
        assert_eq!(p.hotovy(t(20_000)), None);
    }

    #[test]
    fn podrzany_klaves_nepreskoci_cely_film() {
        // opakovanie klávesu ~15× za sekundu (H35: najviac jedno za 60 ms) počas 3 s
        let t0 = Instant::now();
        let mut p = Pretacanie::default();
        p.poloha(Some(0));
        let mut ciel = 0;
        for i in 0..45u64 {
            ciel = p.stlacenie(10 * S, t0 + Duration::from_millis(i * 66), None).unwrap();
        }
        // 1. s: 15 × 10 s, 2. s: 15 × 30 s, 3. s: 15 × 60 s = 25 min
        assert!(ciel <= 25 * 60 * S, "{} s", ciel / S);
        assert!(ciel >= 20 * 60 * S, "{} s", ciel / S);
    }
}

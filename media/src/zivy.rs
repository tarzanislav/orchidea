//! **Živý zdroj** – prúd zo siete bez konca a bez posunu (IPTV: MPEG-TS cez HTTP, segmenty HLS za sebou; D5).
//!
//! ORCHIDEA OS (KLÍČ, jedno vlákno s `poll`) číta spojenie bez čakania a bajty **pridáva** ([`ZivyZdroj::pridaj`]);
//! čítačka kontajnera z neho číta ako zo súboru, ktorý rastie ([`ZdrojBajtov::rastie`]). Keď údaje dočasne
//! nie sú, čítačka vráti „zatiaľ nič“ a jadro prehrávania **nečaká** – pokračuje pri ďalšej udalosti
//! ([`crate::Kontajner::caka_na_udaje`]).
//!
//! **Chladne a s obmedzenou pamäťou:** okno má najväčšiu veľkosť; čo čítačka prečítala, sa uvoľní
//! ([`ZdrojBajtov::uvolni_pred`]). Plné okno = **spätný tlak**: [`ZivyZdroj::volne`] je 0, KLÍČ prestane čítať
//! zo spojenia a TCP spomalí odosielateľa – nič sa nestratí a nič nebeží naprázdno.
//!
//! **Nespojitosť** ([`ZivyZdroj::nespojitost`]): pred segmentom HLS s `EXT-X-DISCONTINUITY` (RFC 8216 §4.3.2.3)
//! alebo po stratených segmentoch KLÍČ ohlási hranicu; čítačka za ňou nadviaže časovú os.

use crate::zdroj::ZdrojBajtov;
use orchidea_jadro::{Chyba, Vysledok};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

/// Predvolené najväčšie okno – pri 8 Mb/s ≈ 16 s prúdu.
pub const PREDVOLENE_OKNO: usize = 16 << 20;

#[derive(Default)]
struct Vnutro {
    /// Poloha prvého bajtu v `data` od začiatku prúdu.
    zaciatok: u64,
    data: VecDeque<u8>,
    koniec_toku: bool,
    najviac: usize,
    /// Polohy nespojitostí (hranice segmentov HLS s `EXT-X-DISCONTINUITY`).
    nespojitosti: VecDeque<u64>,
}

/// Živý zdroj bajtov (zdieľaný: `Arc` – jednu kópiu dopĺňa systém, druhú číta kontajner).
pub struct ZivyZdroj {
    v: Mutex<Vnutro>,
}

impl std::fmt::Debug for ZivyZdroj {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let v = self.zamkni();
        write!(f, "ZivyZdroj({}..{}, koniec {})", v.zaciatok, v.zaciatok + v.data.len() as u64, v.koniec_toku)
    }
}

impl ZivyZdroj {
    /// Nový zdroj s oknom najviac `najviac_bajtov` (aspoň 64 KiB).
    pub fn novy(najviac_bajtov: usize) -> Arc<ZivyZdroj> {
        Arc::new(ZivyZdroj {
            v: Mutex::new(Vnutro { najviac: najviac_bajtov.max(64 << 10), ..Vnutro::default() }),
        })
    }

    fn zamkni(&self) -> MutexGuard<'_, Vnutro> {
        // jedno vlákno; otrávený zámok (pád inde) nemá brániť dočítaniu
        self.v.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Koľko bajtov sa ešte zmestí do okna (0 = prestať čítať spojenie – spätný tlak).
    pub fn volne(&self) -> usize {
        let v = self.zamkni();
        if v.koniec_toku { 0 } else { v.najviac.saturating_sub(v.data.len()) }
    }

    /// Pridá prijaté bajty; vráti, koľko sa prijalo (najviac [`ZivyZdroj::volne`] – zvyšok nech systém pošle
    /// neskôr). Po [`ZivyZdroj::ukonci`] sa neprijme nič.
    pub fn pridaj(&self, bajty: &[u8]) -> usize {
        let mut v = self.zamkni();
        if v.koniec_toku {
            return 0;
        }
        let n = bajty.len().min(v.najviac.saturating_sub(v.data.len()));
        v.data.extend(&bajty[..n]);
        n
    }

    /// Ďalšie pridané bajty začínajú **nespojitosťou** – segment HLS s `EXT-X-DISCONTINUITY` (RFC 8216 §4.3.2.3)
    /// alebo medzera po stratených segmentoch (`Aktualizacia::preskocenych`). Čítačka pred ňou dokončí rozpracované
    /// pakety, nadviaže časovú os (prvý čas za hranicou = koniec času pred ňou) a označí `prerusenie`.
    pub fn nespojitost(&self) {
        let mut v = self.zamkni();
        let p = v.zaciatok + v.data.len() as u64;
        if v.nespojitosti.back() != Some(&p) {
            v.nespojitosti.push_back(p);
        }
    }

    /// Prúd skončil (spojenie zatvorené, posledný segment) – čítačka dočíta zvyšok a ohlási koniec.
    pub fn ukonci(&self) {
        self.zamkni().koniec_toku = true;
    }

    pub fn skonceny(&self) -> bool {
        self.zamkni().koniec_toku
    }

    /// Bajty v okne (prijaté a ešte neuvoľnené) – napr. na rozhodnutie, kedy otvoriť čítačku.
    pub fn v_okne(&self) -> usize {
        self.zamkni().data.len()
    }

    /// Všetky doteraz prijaté bajty.
    pub fn prijatych(&self) -> u64 {
        let v = self.zamkni();
        v.zaciatok + v.data.len() as u64
    }
}

impl ZdrojBajtov for ZivyZdroj {
    fn dlzka(&self) -> u64 {
        self.prijatych()
    }

    fn citaj_na(&self, pozicia: u64, ciel: &mut [u8]) -> Vysledok<usize> {
        let v = self.zamkni();
        if pozicia < v.zaciatok {
            return Err(Chyba::PoskodeneData(format!(
                "živý prúd: poloha {pozicia} už bola uvoľnená (okno od {})",
                v.zaciatok
            )));
        }
        let od = usize::try_from(pozicia - v.zaciatok).unwrap_or(usize::MAX);
        if od >= v.data.len() {
            return Ok(0);
        }
        let n = ciel.len().min(v.data.len() - od);
        let (a, b) = v.data.as_slices();
        // kopírovanie po súvislých častiach kruhovej vyrovnávacej pamäte
        let mut hotovo = 0;
        if od < a.len() {
            let k = n.min(a.len() - od);
            ciel[..k].copy_from_slice(&a[od..od + k]);
            hotovo = k;
        }
        if hotovo < n {
            let z = od + hotovo - a.len();
            ciel[hotovo..n].copy_from_slice(&b[z..z + (n - hotovo)]);
        }
        Ok(n)
    }

    fn rastie(&self) -> bool {
        !self.zamkni().koniec_toku
    }

    fn uvolni_pred(&self, pozicia: u64) {
        let mut v = self.zamkni();
        if pozicia > v.zaciatok {
            let n = usize::try_from(pozicia - v.zaciatok).unwrap_or(usize::MAX).min(v.data.len());
            v.data.drain(..n);
            v.zaciatok += n as u64;
            let z = v.zaciatok;
            while v.nespojitosti.front().is_some_and(|&m| m < z) {
                v.nespojitosti.pop_front();
            }
        }
    }

    fn dalsia_nespojitost(&self, od: u64) -> Option<u64> {
        self.zamkni().nespojitosti.iter().copied().find(|&m| m >= od)
    }

    fn najviac_v_okne(&self) -> Option<u64> {
        Some(self.zamkni().najviac as u64)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn okno_spatny_tlak_a_uvolnenie() {
        let z = ZivyZdroj::novy(100_000);
        assert!(z.rastie());
        assert_eq!(z.volne(), 100_000);
        let data: Vec<u8> = (0..150_000u32).map(|i| (i % 251) as u8).collect();
        assert_eq!(z.pridaj(&data), 100_000, "plné okno");
        assert_eq!(z.volne(), 0);
        let mut b = [0u8; 10];
        assert_eq!(z.citaj_na(99_995, &mut b).unwrap(), 5);
        assert_eq!(&b[..5], &data[99_995..100_000]);
        assert_eq!(z.citaj_na(100_000, &mut b).unwrap(), 0, "zatiaľ nič");
        z.uvolni_pred(60_000);
        assert_eq!(z.volne(), 60_000);
        assert!(z.citaj_na(59_999, &mut b).is_err());
        assert_eq!(z.pridaj(&data[100_000..]), 50_000);
        // čítanie cez hranicu kruhovej pamäte
        let mut v = vec![0u8; 90_000];
        assert_eq!(z.citaj_na(60_000, &mut v).unwrap(), 90_000);
        assert_eq!(&v[..], &data[60_000..150_000]);
        assert_eq!(z.dlzka(), 150_000);
        z.ukonci();
        assert!(!z.rastie());
        assert_eq!((z.pridaj(b"x"), z.volne()), (0, 0));
    }
}

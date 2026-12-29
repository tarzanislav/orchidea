// SPDX-License-Identifier: Apache-2.0
//! **Čítanie súboru dopredu na vlastnom vlákne.**
//!
//! Kontajner číta súbor po veľkých kusoch (4 MB) a robí to na vlákne, ktoré ukazuje snímky. Keď disk zaváha – roztáča
//! sa, súbor je na inom počítači, kontroluje ho antivírus – obraz by zastal s ním. Preto pokračovanie súboru vždy vopred
//! prečíta vlákno na pozadí a kontajner ho dostane z pamäte. Medzi kusmi disk aj vlákno spia.
//!
//! Zdroj číta naraz vždy len jeden: zdroj zo siete si vystačí s jedným spojením.

use orchidea_jadro::Vysledok;
use orchidea_media::zdroj::ZdrojBajtov;
use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

/// Najviac toľko sa drží v pamäti: jeden kus pre kontajner a presah medzi kusmi.
const ZASOBA: usize = 6 << 20;
/// Keď je v pamäti menej, doplní sa celá zásoba naraz.
const DOPLNIT_POD: usize = 4 << 20;
/// Po akých častiach sa číta; medzi nimi sa čítanie dá zrušiť (posun na iné miesto).
const CAST: usize = 512 << 10;
/// Od takejto žiadosti ide o prehrávanie; menšie môžu byť hľadanie v súbore.
const VELKA_ZIADOST: usize = 1 << 20;

#[derive(Default)]
struct Zasoba {
    /// miesto prvého bajtu z `data` v súbore
    od: u64,
    data: VecDeque<u8>,
    /// súbor sa číta súvisle a vlákno má byť vpredu
    suvisle: bool,
    /// vlákno práve číta zo zdroja
    cita: bool,
    /// ďalej sa čítať nedá (koniec súboru alebo chyba)
    dalej_nie: bool,
    /// kde skončila predošlá žiadosť
    ziadost_po: u64,
    koniec: bool,
}

impl Zasoba {
    fn koniec_dat(&self) -> u64 {
        self.od + self.data.len() as u64
    }

    /// Zahodí, čo je pred pozíciou; vráti, či ju zásoba má alebo čoskoro bude mať.
    fn prejdi_na(&mut self, p: u64) -> bool {
        if !self.suvisle || p < self.od || p > self.koniec_dat() + CAST as u64 {
            return false;
        }
        let n = usize::try_from(p - self.od).unwrap_or(usize::MAX).min(self.data.len());
        self.data.drain(..n);
        self.od += n as u64;
        p < self.koniec_dat() || !self.dalej_nie
    }

    fn vezmi(&mut self, ciel: &mut [u8]) -> usize {
        let n = ciel.len().min(self.data.len());
        let (a, b) = self.data.as_slices();
        let z_a = n.min(a.len());
        ciel[..z_a].copy_from_slice(&a[..z_a]);
        ciel[z_a..n].copy_from_slice(&b[..n - z_a]);
        self.data.drain(..n);
        self.od += n as u64;
        n
    }

    fn zacni(&mut self, od: u64) {
        self.data.clear();
        (self.od, self.suvisle, self.dalej_nie) = (od, true, false);
    }
}

struct Spolocne<Z> {
    zdroj: Z,
    zasoba: Mutex<Zasoba>,
    zmena: Condvar,
}

impl<Z> Spolocne<Z> {
    fn zasoba(&self) -> MutexGuard<'_, Zasoba> {
        self.zasoba.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn cakaj<'a>(&self, z: MutexGuard<'a, Zasoba>) -> MutexGuard<'a, Zasoba> {
        self.zmena.wait(z).unwrap_or_else(PoisonError::into_inner)
    }
}

/// Zdroj bajtov, ktorý si pokračovanie pripravuje vopred.
pub struct Dopredu<Z> {
    s: Arc<Spolocne<Z>>,
    vlakno: Option<JoinHandle<()>>,
}

impl<Z> fmt::Debug for Dopredu<Z> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Dopredu")
    }
}

impl<Z: ZdrojBajtov + Send + Sync + 'static> Dopredu<Z> {
    pub fn novy(zdroj: Z) -> Self {
        let s = Arc::new(Spolocne { zdroj, zasoba: Mutex::default(), zmena: Condvar::new() });
        let v = s.clone();
        // bez vlákna sa číta priamo
        let vlakno = thread::Builder::new().name("citanie".into()).spawn(move || citaj(&v)).ok();
        Self { s, vlakno }
    }
}

fn citaj<Z: ZdrojBajtov>(s: &Spolocne<Z>) {
    let mut cast = vec![0; CAST];
    let mut z = s.zasoba();
    let mut dopln = false;
    loop {
        if z.koniec {
            return;
        }
        dopln = (dopln || z.data.len() < DOPLNIT_POD) && z.data.len() + CAST <= ZASOBA;
        if !dopln || !z.suvisle || z.dalej_nie {
            z = s.cakaj(z);
            continue;
        }
        let p = z.koniec_dat();
        z.cita = true;
        drop(z);
        let n = s.zdroj.citaj_na(p, &mut cast);
        z = s.zasoba();
        z.cita = false;
        // medzitým sa mohlo skočiť inam
        if z.suvisle && z.koniec_dat() == p {
            match n {
                Ok(n) if n > 0 => z.data.extend(&cast[..n]),
                // chybu dostane kontajner, keď si toto miesto vypýta sám
                _ => z.dalej_nie = true,
            }
        }
        s.zmena.notify_all();
    }
}

impl<Z: ZdrojBajtov> ZdrojBajtov for Dopredu<Z> {
    fn dlzka(&self) -> u64 {
        self.s.zdroj.dlzka()
    }

    fn citaj_na(&self, pozicia: u64, ciel: &mut [u8]) -> Vysledok<usize> {
        if self.vlakno.is_none() || ciel.is_empty() || pozicia >= self.dlzka() {
            return self.s.zdroj.citaj_na(pozicia, ciel);
        }
        let mut z = self.s.zasoba();
        while z.prejdi_na(pozicia) {
            if pozicia < z.koniec_dat() {
                let n = z.vezmi(ciel);
                z.ziadost_po = pozicia + n as u64;
                self.s.zmena.notify_all();
                return Ok(n);
            }
            self.s.zmena.notify_all();
            z = self.s.cakaj(z);
        }
        // iné miesto: zdroj smie čítať len jeden, preto sa počká na rozčítanú časť
        z.suvisle = false;
        while z.cita {
            z = self.s.cakaj(z);
        }
        let n = self.s.zdroj.citaj_na(pozicia, ciel)?;
        let po = pozicia + n as u64;
        if n > 0 && (ciel.len() >= VELKA_ZIADOST || z.ziadost_po == pozicia) {
            z.zacni(po);
            self.s.zmena.notify_all();
        }
        z.ziadost_po = po;
        Ok(n)
    }

    fn rastie(&self) -> bool {
        self.s.zdroj.rastie()
    }

    fn uvolni_pred(&self, pozicia: u64) {
        self.s.zdroj.uvolni_pred(pozicia);
    }

    fn dalsia_nespojitost(&self, od: u64) -> Option<u64> {
        self.s.zdroj.dalsia_nespojitost(od)
    }

    fn najviac_v_okne(&self) -> Option<u64> {
        self.s.zdroj.najviac_v_okne()
    }
}

impl<Z> Drop for Dopredu<Z> {
    fn drop(&mut self) {
        self.s.zasoba().koniec = true;
        self.s.zmena.notify_all();
        if let Some(v) = self.vlakno.take() {
            let _ = v.join();
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod skusky {
    use super::*;
    use orchidea_jadro::Chyba;
    use orchidea_media::zdroj::Citac;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::{Duration, Instant};

    /// Pomalý disk: každé čítanie trvá; zapisuje, koľko ich je naraz.
    #[derive(Debug, Default)]
    struct Disk {
        dlzka: u64,
        trva: Duration,
        naraz: AtomicU32,
        najviac: AtomicU32,
        chyba_od: Option<u64>,
    }

    fn bajt(p: u64) -> u8 {
        (p ^ (p >> 9) ^ (p >> 21)) as u8
    }

    impl ZdrojBajtov for Disk {
        fn dlzka(&self) -> u64 {
            self.dlzka
        }
        fn citaj_na(&self, p: u64, ciel: &mut [u8]) -> Vysledok<usize> {
            let n = self.naraz.fetch_add(1, Ordering::SeqCst) + 1;
            self.najviac.fetch_max(n, Ordering::SeqCst);
            thread::sleep(self.trva);
            self.naraz.fetch_sub(1, Ordering::SeqCst);
            if self.chyba_od.is_some_and(|o| p >= o) {
                return Err(Chyba::VstupVystup("vadný disk".into()));
            }
            let n = ciel.len().min(self.dlzka.saturating_sub(p) as usize);
            ciel[..n].iter_mut().enumerate().for_each(|(i, b)| *b = bajt(p + i as u64));
            Ok(n)
        }
    }

    fn sedi(p: u64, d: &[u8]) -> bool {
        d.iter().enumerate().all(|(i, &b)| b == bajt(p + i as u64))
    }

    /// Kontajner si pýta kusy po 4 MB, ktoré sa trochu prekrývajú; ani jeden nesmie čakať na disk.
    #[test]
    fn dalsi_kus_je_pripraveny() {
        let disk = Arc::new(Disk { dlzka: 19 << 20, trva: Duration::from_millis(60), ..Disk::default() });
        let mut c = Citac::novy(Dopredu::novy(disk.clone()), 4 << 20);
        let mut p = 0;
        while p < disk.dlzka {
            let od = Instant::now();
            assert!(sedi(p, c.bajty(p, 70_000).unwrap()));
            assert!(p == 0 || od.elapsed() < Duration::from_millis(55), "od {p}: {:?}", od.elapsed());
            // tento kus sa hrá niekoľko sekúnd
            if (2 << 20..(2 << 20) + 60_000).contains(&(p % (4 << 20))) {
                thread::sleep(Duration::from_millis(700));
            }
            p += 60_000;
        }
        assert_eq!(disk.najviac.load(Ordering::SeqCst), 1, "zdroj číta naraz len jeden");
        assert!(c.statistika().0 <= 14, "{:?}", c.statistika());
    }

    #[test]
    fn skoky_v_subore_daju_spravne_bajty() {
        let disk = Arc::new(Disk { dlzka: 30 << 20, ..Disk::default() });
        let z = Dopredu::novy(disk.clone());
        let (mut b, mut x) = (vec![0; 5 << 20], 12_345_u64);
        for i in 0..300 {
            x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            // dva skoky, potom súvislé čítanie
            let p = if i % 3 == 0 { (x >> 20) % (31 << 20) } else { x % (6 << 20) + (i << 16) };
            let n = 1 + (x >> 40) as usize % if i % 7 == 0 { b.len() } else { 9_000 };
            let m = z.citaj_na(p, &mut b[..n]).unwrap();
            assert!(sedi(p, &b[..m]), "od {p}, {n} B");
            assert_eq!(m == 0, p >= disk.dlzka, "od {p}, {n} B");
        }
        assert_eq!(disk.najviac.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn chyba_disku_sa_nestrati() {
        let z = Dopredu::novy(Disk { dlzka: 20 << 20, chyba_od: Some(5 << 20), ..Disk::default() });
        let mut b = vec![0; 4 << 20];
        z.citaj_presne(0, &mut b).unwrap();
        assert!(z.citaj_presne(4 << 20, &mut b).is_err());
        z.citaj_presne(0, &mut b).unwrap();
        assert!(sedi(0, &b));
    }
}

//! Režim **`klic --prehraj --prud`** – živá stanica IPTV v prehrávači filmu (A6), prúd D (I2, `lyra-prud`).
//!
//! - **Úloha len štandardným vstupom** (`lyra_prud::UlohaPrudu`): adresa (aj s menom a heslom Xtream) a hlavičky
//!   stanice nie sú v argumentoch ani v zázname. **Ďalšia úloha na tom istom vstupe = prepnutie stanice** v tom
//!   istom procese (A, #23 7409702710): staré spojenie sa zavrie pred novým (Xtream s jedným spojením).
//! - Zdroj zo siete vo vlákne: MPEG-TS cez HTTP (`ZivyPrud` – nové pripojenie po výpadku) alebo HLS (aj AES-128);
//!   slučka prehrávača nečaká na sieť.
//! - **Výstup:** riadok `FILM` so `subor=prud` (adresa nikdy); pri zmene názvu skladby (ICY)
//!   `PRUD_SKLADBA nazov=<text>` (zakódovaný ako v odkaze).
//! - Zatiaľ sa pri prepnutí stanice znova otvorí obrazovka a dekodér (fáza 1); ponechať ich medzi stanicami je
//!   fáza 2 (zmena slučky A6).

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use lyra_prud::{OtvorenyPrud, UlohaPrudu, VolbyVlakna, VolbyZiveho, otvor_prud, predvoleny_rozpocet};
use orchidea_media::kontajner::Kontajner;
use orchidea_media::prehravanie::Prehravanie;

/// Najdlhšie čakanie na otvorenie stanice (prvé bajty, formát).
const OTVORENIE: Duration = Duration::from_secs(30);
/// Ako často sa pozrieť na názov skladby.
const KOLO: Duration = Duration::from_millis(500);

/// Stanica v prehrávači: otvorenie zdroja a názov skladby (ICY).
pub struct StanicaPrudu {
    uloha: UlohaPrudu,
    otvoreny: RefCell<Option<OtvorenyPrud>>,
    kolo: Cell<Option<Instant>>,
}

impl StanicaPrudu {
    pub fn nova(uloha: UlohaPrudu) -> Result<StanicaPrudu, String> {
        // bez platného času sa HTTPS neoveruje – chyba hneď, nie až pri otvorení
        crate::prehravac_s3::overenie(&uloha.adresa)?;
        Ok(StanicaPrudu { uloha, otvoreny: RefCell::new(None), kolo: Cell::new(None) })
    }

    /// Otvorí kontajner (vo vlákne `lyra-prud`; tu sa čaká na prvé bajty). Druhé volanie (výstup zvuku sa nedal
    /// otvoriť) zavrie predošlé spojenie.
    pub fn otvor(&self) -> Result<Box<dyn Kontajner>, String> {
        self.zastav();
        let overenie = crate::prehravac_s3::overenie(&self.uloha.adresa)?;
        let vlakno = VolbyVlakna { najviac_bajtov: predvoleny_rozpocet(), ..VolbyVlakna::default() };
        let mut o = otvor_prud(&self.uloha, overenie, vlakno, VolbyZiveho::default())
            .map_err(|e| format!("prúd: {e}"))?;
        let zaciatok = Instant::now();
        let k = loop {
            if let Some(r) = o.otvaranie.hotove() {
                break r.map_err(|e| format!("prúd: {e}"))?;
            }
            if zaciatok.elapsed() >= OTVORENIE {
                o.zastav();
                return Err(format!("prúd: otvorenie trvá dlhšie ako {} s", OTVORENIE.as_secs()));
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        *self.otvoreny.borrow_mut() = Some(o);
        Ok(Box::new(k))
    }

    /// Volá slučka prehrávača v každom kole – názov skladby (ICY) najviac 2× za sekundu.
    pub fn kolo(&self, _p: &Prehravanie, _posunov: u64) {
        let teraz = Instant::now();
        if self.kolo.get().is_some_and(|k| teraz.duration_since(k) < KOLO) {
            return;
        }
        self.kolo.set(Some(teraz));
        if let Some(z) = self.otvoreny.borrow().as_ref().and_then(|o| o.zivy.as_ref())
            && z.zmena_nazvu()
            && let Some(n) = z.nazov_skladby()
        {
            println!("PRUD_SKLADBA nazov={}", orchidea_media::odkaz::zakoduj(&n));
        }
    }

    /// Zavrie spojenie (koniec alebo prepnutie stanice).
    pub fn zastav(&self) {
        if let Some(o) = self.otvoreny.borrow_mut().take() {
            o.zastav();
        }
    }
}

impl Drop for StanicaPrudu {
    fn drop(&mut self) {
        self.zastav();
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::sync::{Arc, Mutex};

    /// Rámce ADTS (AAC LC 44,1 kHz) – kontajner ich rozpozná, dekódovať netreba.
    fn adts(ramcov: usize) -> Vec<u8> {
        (0..ramcov)
            .flat_map(|k| {
                let n = 150 + k % 100;
                let mut v = vec![k as u8; n];
                v[..7].copy_from_slice(&[
                    0xFF,
                    0xF1,
                    (1 << 6) | (4 << 2),
                    (2 << 6) | ((n >> 11) as u8 & 3),
                    (n >> 3) as u8,
                    ((n as u8 & 7) << 5) | 0x1F,
                    0xFC,
                ]);
                v
            })
            .collect()
    }

    /// Živý server: odpoveď bez dĺžky, údaje a potom spojenie drží otvorené, kým ho klient nezavrie. Vráti port
    /// a hlavičky žiadostí.
    fn server(data: Vec<u8>) -> (u16, Arc<Mutex<Vec<String>>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let ziadosti = Arc::new(Mutex::new(Vec::new()));
        let z = ziadosti.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let (d, z) = (data.clone(), z.clone());
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut h = String::new();
                    let mut riadok = String::new();
                    while r.read_line(&mut riadok).is_ok_and(|n| n > 2) {
                        h.push_str(&riadok);
                        riadok.clear();
                    }
                    z.lock().unwrap().push(h);
                    let mut s = s;
                    let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: audio/aac\r\n\r\n");
                    let _ = s.write_all(&d);
                    // živý prúd: čaká, kým klient nezavrie (čítanie vráti 0)
                    let _ = std::io::Read::read(&mut s, &mut [0u8; 1]);
                });
            }
        });
        (port, ziadosti)
    }

    #[test]
    fn stanica_zo_siete_s_hlavickami() {
        let (port, ziadosti) = server(adts(2000));
        let u = UlohaPrudu::nova(
            &format!("http://127.0.0.1:{port}/live/meno/heslo/7.ts"),
            vec![("User-Agent".into(), "Stanica/2".into())],
        );
        let st = StanicaPrudu::nova(u).unwrap();
        let mut k = st.otvor().unwrap();
        assert_eq!(k.stopy()[0].kodek, orchidea_media::stopa::Kodek::Aac);
        let zaciatok = Instant::now();
        let mut paketov = 0;
        while paketov < 100 {
            match k.dalsi_paket().unwrap() {
                Some(_) => paketov += 1,
                None => std::thread::sleep(Duration::from_millis(5)),
            }
            assert!(zaciatok.elapsed() < Duration::from_secs(20));
        }
        // druhé otvorenie (napr. bez zvuku) zavrie prvé spojenie
        let _k2 = st.otvor().unwrap();
        st.zastav();
        let z = ziadosti.lock().unwrap();
        assert_eq!(z.len(), 2);
        assert!(
            z.iter().all(|h| h.contains("User-Agent: Stanica/2\r\n") && h.contains("Icy-MetaData: 1\r\n"))
        );
    }

    #[test]
    fn nedostupna_stanica_je_chyba() {
        // zlá adresa: chyba pri otvorení, nie pád
        let st = StanicaPrudu::nova(UlohaPrudu::nova("http://127.0.0.1:1/x.ts", Vec::new())).unwrap();
        assert!(st.otvor().is_err());
    }
}

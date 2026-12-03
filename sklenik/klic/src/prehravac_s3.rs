//! Režim **`klic --prehraj --s3`** – film zo servera médií S3 v prehrávači filmu (A6), prúd D (S3-2, `lyra-prud`).
//!
//! - **Úloha len štandardným vstupom** (žiadosť A #23 7381612980): proces Domova (`klic --tv`, F) zapíše
//!   [`UlohaS3`] na vstup prehrávača – podpísaná adresa nie je v argumentoch (`/proc/<pid>/cmdline`) ani v zázname.
//!   Za úlohou ide na ten istý vstup bežné ovládanie a pri obnove adresy riadok `S3_ADRESA`.
//! - **Zdroj zo siete vo vlákne** (`lyra_prud::otvor_ulohu`): priamy prúd `Range` alebo HLS; slučka prehrávača
//!   nečaká na sieť (prázdna fronta = jadro čaká na údaje). Vyrovnávacia pamäť podľa pamäte dosky.
//! - **HTTPS:** overenie servera koreňmi Mozilly s časom systému (KLÍČ ho nastaví zo SNTP); bez platného času sa
//!   `https://` neotvorí (A, #27 7385010692) – radšej chyba ako overenie bez času.
//! - **Výstup len čísla:** `S3_PRIEBEH udalost=… poloha_ms=…` (Domov z neho urobí hlásenie serveru) a pri vypršaní
//!   adresy `S3_NOVA_ADRESA poloha_ms=…`.

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use lyra_prud::s3::{HlasenieS3, UlohaS3, riadok_novej_adresy, riadok_priebehu};
use lyra_prud::{OtvaracHttp, Ovladanie, VolbyHls, VolbyVlakna, otvor_ulohu, predvoleny_rozpocet};
use orchidea_media::kontajner::{Kontajner, Posun};
use orchidea_media::prehravanie::Prehravanie;
use orchidea_siet::tls::Overovac;

/// Najneskôr takto dlho po štarte musí byť kontajner otvorený (prvá požiadavka, hlavička).
const OTVORENIE: Duration = Duration::from_secs(60);
/// Ako často sa pozrieť na stav prehrávania (hlásenie, adresa) – stačí 4× za sekundu.
const KOLO: Duration = Duration::from_millis(250);
/// Najskorší čas, ktorý sa považuje za nastavený zo SNTP (1. 1. 2026 0:00 UTC).
const NAJSKORSI_CAS: i64 = 1_767_225_600;

/// Overenie servera pre `https://` (korene Mozilly, čas systému); `http://` overenie nepotrebuje.
fn overenie(adresa: &str) -> Result<Option<Arc<dyn Overovac + Send + Sync>>, String> {
    if !adresa.starts_with("https://") {
        return Ok(None);
    }
    let teraz = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    if teraz < NAJSKORSI_CAS {
        return Err("čas systému nie je nastavený (SNTP) – server HTTPS sa bez času neoveruje".into());
    }
    let (o, _) = orchidea_siet::x509::Overenie::mozilla(teraz);
    Ok(Some(Arc::new(o)))
}

/// Stav filmu S3 v prehrávači: otvorenie zdroja, hlásenie priebehu, obnova adresy.
pub struct FilmS3 {
    uloha: UlohaS3,
    overenie: Option<Arc<dyn Overovac + Send + Sync>>,
    hlasenie: RefCell<HlasenieS3>,
    ovladanie: RefCell<Option<Ovladanie>>,
    adresy: Receiver<String>,
    posunov: Cell<u64>,
    cas: Cell<Option<i64>>,
    kolo: Cell<Option<Instant>>,
    ohlasena_adresa: Cell<bool>,
}

impl FilmS3 {
    /// `adresy` = nové podpísané adresy zo štandardného vstupu (riadky `S3_ADRESA`).
    pub fn novy(uloha: UlohaS3, adresy: Receiver<String>) -> Result<FilmS3, String> {
        Ok(FilmS3 {
            overenie: overenie(&uloha.adresa)?,
            hlasenie: RefCell::new(HlasenieS3::z_ulohy(&uloha)),
            uloha,
            ovladanie: RefCell::new(None),
            adresy,
            posunov: Cell::new(0),
            cas: Cell::new(None),
            kolo: Cell::new(None),
            ohlasena_adresa: Cell::new(false),
        })
    }

    /// Otvorí kontajner (vo vlákne `lyra-prud`; tu sa čaká na hlavičku) a posunie ho na pokračovanie (`resume_ms`).
    pub fn otvor(&self) -> Result<Box<dyn Kontajner>, String> {
        let volby = VolbyVlakna { najviac_bajtov: predvoleny_rozpocet(), ..VolbyVlakna::default() };
        let mut o = otvor_ulohu(&self.uloha, self.overenie.clone(), volby, VolbyHls::default())
            .map_err(|e| format!("S3: {e}"))?;
        let zaciatok = Instant::now();
        let mut k = loop {
            if let Some(r) = o.otvaranie.hotove() {
                break r.map_err(|e| format!("S3: {e}"))?;
            }
            if zaciatok.elapsed() >= OTVORENIE {
                return Err(format!("S3: otvorenie trvá dlhšie ako {} s", OTVORENIE.as_secs()));
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        *self.ovladanie.borrow_mut() = o.ovladanie().cloned();
        if let Some(ciel) = self.hlasenie.borrow().pokracovanie_ns() {
            k.posun(ciel, Posun::KlucovyPred).map_err(|e| format!("S3: pokračovanie: {e}"))?;
        }
        Ok(Box::new(k))
    }

    /// Volá slučka prehrávača v každom kole (s počtom posunov) – najviac 4× za sekundu niečo urobí.
    pub fn kolo(&self, p: &Prehravanie, posunov: u64) {
        let teraz = Instant::now();
        if self.kolo.get().is_some_and(|k| teraz.duration_since(k) < KOLO) && posunov == self.posunov.get() {
            return;
        }
        self.kolo.set(Some(teraz));
        let st = p.stav(crate::sys::monotonny_ns());
        if st.cas_ns.is_some() {
            self.cas.set(st.cas_ns);
        }
        let mut h = self.hlasenie.borrow_mut();
        let hlasenie = if posunov != self.posunov.get() {
            self.posunov.set(posunov);
            st.cas_ns.and_then(|c| h.posun(c, teraz))
        } else {
            h.tik(st.cas_ns, st.pauza, teraz)
        };
        if let Some(pr) = hlasenie {
            println!("{}", riadok_priebehu(&pr));
        }
        // vypršaná adresa priameho prúdu: Domov vypýta nový plán od tejto polohy a pošle S3_ADRESA
        if let Some(ovl) = self.ovladanie.borrow().as_ref() {
            if ovl.treba_novu_adresu() && !self.ohlasena_adresa.get() {
                self.ohlasena_adresa.set(true);
                println!("{}", riadok_novej_adresy(h.poloha_ms(self.cas.get().unwrap_or(0))));
            }
            while let Ok(a) = self.adresy.try_recv() {
                match OtvaracHttp::novy(&a, self.overenie.clone()) {
                    Ok(o) => {
                        ovl.vymen(Arc::new(o));
                        self.ohlasena_adresa.set(false);
                    }
                    Err(e) => println!("FILM_CHYBA S3: nová adresa: {e}"),
                }
            }
        }
    }

    /// Koniec prehrávania (aj zastavenie) – hlásenie `stop` s poslednou polohou.
    pub fn koniec(&self) {
        let c = self.cas.get().unwrap_or(0);
        if let Some(pr) = self.hlasenie.borrow_mut().koniec(c, Instant::now()) {
            println!("{}", riadok_priebehu(&pr));
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    /// Surový AAC (ADTS, 44,1 kHz) – rámce s náhodným obsahom; kontajner ich rozpozná, dekódovať netreba.
    fn adts(ramcov: usize) -> Vec<u8> {
        let mut x = 7u32;
        let mut d = Vec::new();
        for _ in 0..ramcov {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let n = 150 + (x >> 20) as usize % 300;
            let mut v = vec![(x >> 8) as u8; n];
            v[..7].copy_from_slice(&[
                0xFF,
                0xF1,
                (1 << 6) | (4 << 2),
                (2 << 6) | ((n >> 11) as u8 & 3),
                (n >> 3) as u8,
                ((n as u8 & 7) << 5) | 0x1F,
                0xFC,
            ]);
            d.extend_from_slice(&v);
        }
        d
    }

    /// Malý server HTTP/1.1 s `Range` (len na skúšku) – vráti port.
    fn server(data: Vec<u8>) -> u16 {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let data = Arc::new(data);
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let d = data.clone();
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut od = 0usize;
                    loop {
                        let mut riadok = String::new();
                        if r.read_line(&mut riadok).unwrap_or(0) == 0 || riadok.trim().is_empty() {
                            break;
                        }
                        if let Some(v) = riadok.to_ascii_lowercase().strip_prefix("range: bytes=") {
                            od = v.trim().trim_end_matches('-').parse().unwrap_or(0);
                        }
                    }
                    let mut s = s;
                    let _ = write!(
                        s,
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {od}-{}/{}\r\nContent-Length: {}\r\n\
                         Connection: close\r\n\r\n",
                        d.len() - 1,
                        d.len(),
                        d.len() - od
                    );
                    let _ = s.write_all(&d[od..]);
                });
            }
        });
        port
    }

    #[test]
    fn film_zo_siete_od_pokracovania() {
        let port = server(adts(500));
        let uloha = format!(
            "S3_ULOHA verzia=1 hls=0 dlzka_ms=11600 pokracovat_ms=5000 posun_prudu_ms=- dalsi=0\n\
             S3_ADRESA http://127.0.0.1:{port}/api/v1/stream/1?uid=1&exp=9&sig=podpis\nS3_KONIEC\n"
        );
        let u = UlohaS3::citaj(&mut std::io::Cursor::new(uloha.into_bytes())).unwrap();
        let (_tx, rx) = std::sync::mpsc::channel();
        let film = FilmS3::novy(u, rx).unwrap();
        assert!(film.overenie.is_none(), "http:// bez overenia");
        let mut k = film.otvor().unwrap();
        assert!(film.ovladanie.borrow().is_some(), "priamy prúd má ovládanie adresy");
        let zaciatok = Instant::now();
        let p = loop {
            if let Some(p) = k.dalsi_paket().unwrap() {
                break p;
            }
            assert!(zaciatok.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(1));
        };
        let t = orchidea_media::cas::na_ns(p.pts.unwrap(), k.stopy()[0].zakladna).unwrap();
        assert!((2_000_000_000..=5_100_000_000).contains(&t), "pokračovanie od ~5 s, prvý paket {t} ns");
    }

    #[test]
    fn https_len_s_casom() {
        assert!(overenie("http://a/b").unwrap().is_none());
        // čas systému v CI je nastavený – overenie sa vytvorí
        assert!(overenie("https://a/b").unwrap().is_some());
    }
}

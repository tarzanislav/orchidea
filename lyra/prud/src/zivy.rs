//! **Živý prúd HTTP bez dĺžky** (I2) – IPTV MPEG-TS cez HTTP a internetové rádio (MP3, AAC ADTS, Ogg).
//!
//! Vlákno sťahovania pridáva bajty do [`ZivyZdroj`] (okno so spätným tlakom – pri plnom okne sa zo spojenia
//! nečíta, TCP spomalí odosielateľa; nič nebeží naprázdno). Čítačka kontajnera ([`kontajner::otvor_zivy`]) z neho
//! číta ako zo súboru, ktorý rastie.
//!
//! - **Hlavičky stanice** (`User-Agent`, `Referer` z M3U, doplnky) idú s každou požiadavkou ([`KlientHttp`]);
//!   presmerovania (Xtream 302) nasleduje klient.
//! - **ICY** (rádiá): žiadosť nesie `Icy-MetaData: 1`; ak server odpovie `icy-metaint`, metaúdaje sa oddelia
//!   ([`OddelovacIcy`]) a názov skladby je v [`ZivyPrud::nazov_skladby`]. Stavový riadok `ICY 200 OK` číta
//!   `orchidea-siet`.
//! - **Výpadok spojenia:** nové pripojenie najviac [`VolbyZiveho::pokusov`]-krát za sebou (prestávka rastie), pred
//!   novými bajtmi [`ZivyZdroj::nespojitost`] – čítačka nadviaže časovú os. Úspešné čítanie počítadlo vynuluje.
//! - **Koniec:** [`ZivyPrud::zastav`], alebo keď čítačka (posledný iný držiteľ zdroja) zanikne.
//!
//! Adresa ani hodnoty hlavičiek sa nikde nevypíšu.

use std::io::{ErrorKind, Read};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::Limity;
use orchidea_media::icy::OddelovacIcy;
use orchidea_media::kontajner::{self, Kontajner};
use orchidea_media::zivy::ZivyZdroj;

use crate::http::KlientHttp;

/// Nastavenie živého prúdu.
#[derive(Debug, Clone)]
pub struct VolbyZiveho {
    /// okno živého zdroja (B)
    pub okno: usize,
    /// koľko bajtov počkať pred otvorením čítačky (formát, prvé pakety)
    pub na_otvorenie: usize,
    /// najdlhšie čakanie na tieto bajty
    pub cakanie_na_otvorenie: Duration,
    /// nových pripojení za sebou po výpadku (potom koniec prúdu)
    pub pokusov: u32,
    /// prvá prestávka pred novým pripojením (ďalšie dvojnásobné, najviac 8 s)
    pub prestavka: Duration,
}

impl Default for VolbyZiveho {
    fn default() -> Self {
        VolbyZiveho {
            okno: 16 << 20,
            na_otvorenie: 512 << 10,
            cakanie_na_otvorenie: Duration::from_secs(10),
            pokusov: 5,
            prestavka: Duration::from_millis(500),
        }
    }
}

#[derive(Debug, Default)]
struct Stav {
    zastav: AtomicBool,
    nazov: Mutex<Option<String>>,
    zmena_nazvu: AtomicBool,
    pripojeni: AtomicU32,
    chyba: Mutex<Option<String>>,
}

/// Ovládanie živého prúdu (vlákno sťahovania beží, kým čítačka žije alebo do [`ZivyPrud::zastav`]).
#[derive(Debug, Clone)]
pub struct ZivyPrud {
    zdroj: Arc<ZivyZdroj>,
    stav: Arc<Stav>,
}

const KUS: usize = 64 << 10;
const NAJDLHSIA_PRESTAVKA: Duration = Duration::from_secs(8);

impl ZivyPrud {
    /// Spustí vlákno sťahovania (prvé pripojenie už vo vlákne).
    pub fn spusti(klient: Arc<KlientHttp>, adresa: &str, volby: &VolbyZiveho) -> Vysledok<ZivyPrud> {
        let zdroj = ZivyZdroj::novy(volby.okno);
        let stav = Arc::new(Stav::default());
        let (z, s, a, v) = (zdroj.clone(), stav.clone(), adresa.trim().to_string(), volby.clone());
        std::thread::Builder::new()
            .name("lyra-zivy".into())
            .spawn(move || stahuj(&klient, &a, &v, &z, &s))
            .map_err(|e| Chyba::VstupVystup(format!("vlákno živého prúdu: {e}")))?;
        Ok(ZivyPrud { zdroj, stav })
    }

    pub fn zdroj(&self) -> Arc<ZivyZdroj> {
        self.zdroj.clone()
    }

    /// Ukončí sťahovanie (prepnutie stanice – pri Xtream s jedným spojením treba staré zavrieť pred novým).
    pub fn zastav(&self) {
        self.stav.zastav.store(true, Ordering::Release);
    }

    /// Názov skladby z metaúdajov ICY.
    pub fn nazov_skladby(&self) -> Option<String> {
        self.stav.nazov.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Zmenil sa názov skladby od posledného volania?
    pub fn zmena_nazvu(&self) -> bool {
        self.stav.zmena_nazvu.swap(false, Ordering::AcqRel)
    }

    /// Počet úspešných pripojení (1 = bez výpadku).
    pub fn pripojeni(&self) -> u32 {
        self.stav.pripojeni.load(Ordering::Acquire)
    }

    /// Prečo prúd skončil (bez adresy).
    pub fn chyba(&self) -> Option<String> {
        self.stav.chyba.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Počká na začiatok prúdu a otvorí čítačku kontajnera.
    pub fn otvor_kontajner(&self, volby: &VolbyZiveho) -> Vysledok<Box<dyn Kontajner>> {
        let do_kedy = Instant::now() + volby.cakanie_na_otvorenie;
        while self.zdroj.v_okne() < volby.na_otvorenie && !self.zdroj.skonceny() && Instant::now() < do_kedy {
            std::thread::sleep(Duration::from_millis(20));
        }
        if self.zdroj.v_okne() == 0 {
            let dovod = self.chyba().unwrap_or_else(|| "prúd neposlal nič".into());
            return Err(Chyba::VstupVystup(format!("živý prúd: {dovod}")));
        }
        kontajner::otvor_zivy(self.zdroj.clone(), Limity::default())
    }
}

/// Bajt po bajte do zdroja so spätným tlakom; `false` = koniec (zastavené alebo čítačka zanikla).
fn pridaj_vsetko(d: &[u8], icy: &mut Option<OddelovacIcy>, z: &ZivyZdroj, s: &Stav) -> bool {
    let mut hotovo = 0;
    while hotovo < d.len() {
        if s.zastav.load(Ordering::Acquire) || z.skonceny() {
            return false;
        }
        let n = match icy.as_mut() {
            Some(o) => {
                let n = o.pridaj(&d[hotovo..], z);
                if o.zmena() {
                    *s.nazov.lock().unwrap_or_else(|e| e.into_inner()) = o.nazov().map(str::to_string);
                    s.zmena_nazvu.store(true, Ordering::Release);
                }
                n
            }
            None => z.pridaj(&d[hotovo..]),
        };
        hotovo += n;
        if n == 0 {
            // plné okno: chladne počkať, kým čítačka uvoľní
            std::thread::sleep(Duration::from_millis(40));
        }
    }
    true
}

fn zivy_drzitel(z: &Arc<ZivyZdroj>) -> bool {
    // vlákno a ZivyPrud (ak ho niekto drží) + čítačka; samotné vlákno = nikto nečíta
    Arc::strong_count(z) > 1
}

fn stahuj(klient: &KlientHttp, adresa: &str, v: &VolbyZiveho, z: &Arc<ZivyZdroj>, s: &Stav) {
    let mut zlyhani = 0u32;
    let mut prestavka = v.prestavka;
    let mut b = vec![0u8; KUS];
    let koniec = |dovod: String| {
        *s.chyba.lock().unwrap_or_else(|e| e.into_inner()) = Some(dovod);
        z.ukonci();
    };
    loop {
        if s.zastav.load(Ordering::Acquire) || !zivy_drzitel(z) {
            z.ukonci();
            return;
        }
        let odpoved = klient.otvor_prud(adresa, &[("Icy-MetaData", "1")]);
        let (hlavicka, mut telo) = match odpoved {
            Ok(o) => o,
            Err(e) => {
                zlyhani += 1;
                if zlyhani > v.pokusov {
                    return koniec(e.to_string());
                }
                orchidea_siet::odolnost::zapocitaj_opakovanie(); // H52: do riadku FILM_SIET
                std::thread::sleep(prestavka);
                prestavka = (prestavka * 2).min(NAJDLHSIA_PRESTAVKA);
                continue;
            }
        };
        let mut icy = match hlavicka.pole("icy-metaint").map(|i| i.trim().parse::<usize>()) {
            Some(Ok(i)) => match OddelovacIcy::novy(i) {
                Ok(o) => Some(o),
                Err(e) => return koniec(e.to_string()),
            },
            _ => None,
        };
        if s.pripojeni.fetch_add(1, Ordering::AcqRel) > 0 {
            // nové pripojenie po výpadku: čítačka nadviaže časovú os
            z.nespojitost();
        }
        loop {
            let n = match telo.read(&mut b) {
                Ok(n) => n,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(_) => 0,
            };
            if n == 0 {
                break; // spojenie skončilo alebo zlyhalo → nové pripojenie
            }
            zlyhani = 0;
            prestavka = v.prestavka;
            if !pridaj_vsetko(&b[..n], &mut icy, z, s) {
                z.ukonci();
                return;
            }
            if !zivy_drzitel(z) {
                z.ukonci();
                return;
            }
        }
        zlyhani += 1;
        if zlyhani > v.pokusov {
            return koniec("spojenie sa opakovane prerušilo".into());
        }
        orchidea_siet::odolnost::zapocitaj_opakovanie(); // H52: do riadku FILM_SIET
        std::thread::sleep(prestavka);
        prestavka = (prestavka * 2).min(NAJDLHSIA_PRESTAVKA);
    }
}

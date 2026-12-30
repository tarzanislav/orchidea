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
//! - **Výpadok spojenia:** nové pripojenie s prestávkou 0,5 s, 1 s, 2 s, 4 s a potom stále 4 s (8-násobok
//!   [`VolbyZiveho::prestavka`]), pred novými bajtmi [`ZivyZdroj::nespojitost`] – čítačka nadviaže časovú os.
//!   Úspešné čítanie počítadlo vynuluje. Kým sa prúd ani raz nepripojil, najviac [`VolbyZiveho::pokusov`]-krát
//!   (neexistujúca stanica = chyba); **H75:** po prvom pripojení donekonečna ([`VolbyZiveho::bez_konca`]) – živá
//!   stanica neskončí sama. Každý pokus sa ohlási ([`VolbyZiveho::hlasenie_obnovy`], riadok `FILM_OBNOVA`).
//! - **Koniec:** [`ZivyPrud::zastav`], alebo keď čítačka (posledný iný držiteľ zdroja) zanikne.
//!   Medzi pokusmi vlákno spí po najviac 250 ms a medzitým pozerá na zastavenie.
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

use crate::hls::{HlasenieObnovy, Obnova};
use crate::http::KlientHttp;

/// Rádio (surový zvuk MP3, AAC, AC-3): najmenej bajtov v okne pred otvorením, keď je začiatok overený
/// (≈ 1 s pri 256 kb/s, 2 s pri 128 kb/s).
pub const RADIO_NA_OTVORENIE: usize = 32 << 10;

/// H492: nový názov skladby z metaúdajov ICY (volá sa z vlákna sťahovania a nesmie čakať).
pub type HlasenieNazvu = Arc<dyn Fn(Option<&str>) + Send + Sync>;

/// Nastavenie živého prúdu.
#[derive(Clone)]
pub struct VolbyZiveho {
    /// okno živého zdroja (B)
    pub okno: usize,
    /// koľko bajtov počkať pred otvorením čítačky (formát, prvé pakety)
    pub na_otvorenie: usize,
    /// najdlhšie čakanie na tieto bajty
    pub cakanie_na_otvorenie: Duration,
    /// nových pripojení za sebou, kým sa prúd ani raz nepripojil (potom koniec prúdu); po výpadku pripojeného
    /// prúdu len pri `bez_konca == false`
    pub pokusov: u32,
    /// prvá prestávka pred novým pripojením (ďalšie dvojnásobné, najviac 8-násobok – 0,5 s → 4 s)
    pub prestavka: Duration,
    /// H75: po prvom pripojení skúšať znova donekonečna (koniec len zvonka)
    pub bez_konca: bool,
    /// H75: hlásenie každého nového pripojenia po výpadku (`FILM_OBNOVA`)
    pub hlasenie_obnovy: Option<HlasenieObnovy>,
    /// H492: hlásenie nového názvu skladby, aby sa naň nikto nemusel pýtať dookola
    pub hlasenie_nazvu: Option<HlasenieNazvu>,
}

impl std::fmt::Debug for VolbyZiveho {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "VolbyZiveho(okno {} B, na otvorenie {} B, čakanie {:?}, pokusov {}, prestávka {:?}, bez konca {})",
            self.okno,
            self.na_otvorenie,
            self.cakanie_na_otvorenie,
            self.pokusov,
            self.prestavka,
            self.bez_konca
        )
    }
}

impl Default for VolbyZiveho {
    fn default() -> Self {
        VolbyZiveho {
            okno: 16 << 20,
            na_otvorenie: 512 << 10,
            cakanie_na_otvorenie: Duration::from_secs(10),
            pokusov: 5,
            prestavka: Duration::from_millis(500),
            bez_konca: true,
            hlasenie_obnovy: None,
            hlasenie_nazvu: None,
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
/// H75: najdlhšie súvislé spanie medzi pokusmi (potom pohľad na zastavenie).
const NAJDLHSIE_SPANIE: Duration = Duration::from_millis(250);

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
        let mut kolo = 0u32;
        while self.zdroj.v_okne() < volby.na_otvorenie && !self.zdroj.skonceny() && Instant::now() < do_kedy {
            // oprava 26. 12. (rádio AAC začínalo až po ~10 s): surový zvuk (rádio) sa otvorí, keď je v okne
            // overený začiatok a aspoň RADIO_NA_OTVORENIE bajtov – plný predstih je pre MPEG-TS (IPTV)
            kolo += 1;
            if kolo.is_multiple_of(5)
                && self.zdroj.v_okne() >= RADIO_NA_OTVORENIE
                && kontajner::zivy_zvuk_pripraveny(&self.zdroj)
            {
                break;
            }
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

/// H75: prestávka pred novým pripojením po kúskoch; `false` = medzitým zastavené alebo čítačka zanikla.
fn pockaj(d: Duration, z: &Arc<ZivyZdroj>, s: &Stav) -> bool {
    let do_kedy = Instant::now() + d;
    loop {
        if s.zastav.load(Ordering::Acquire) || !zivy_drzitel(z) {
            return false;
        }
        let teraz = Instant::now();
        if teraz >= do_kedy {
            return true;
        }
        std::thread::sleep((do_kedy - teraz).min(NAJDLHSIE_SPANIE));
    }
}

fn stahuj(klient: &KlientHttp, adresa: &str, v: &VolbyZiveho, z: &Arc<ZivyZdroj>, s: &Stav) {
    let mut zlyhani = 0u32;
    let mut prestavka = v.prestavka;
    let mut b = vec![0u8; KUS];
    let mut nazov: Option<String> = None;
    let koniec = |dovod: String| {
        *s.chyba.lock().unwrap_or_else(|e| e.into_inner()) = Some(dovod);
        z.ukonci();
    };
    // H75: po výpadku – vzdať sa len pred prvým pripojením (alebo bez `bez_konca`); inak chladne počkať a ohlásiť
    let znova = |zlyhani: u32, prestavka: &mut Duration| -> bool {
        let pripojeny = s.pripojeni.load(Ordering::Acquire) > 0;
        if zlyhani > v.pokusov && !(v.bez_konca && pripojeny) {
            return false;
        }
        orchidea_siet::odolnost::zapocitaj_opakovanie(); // H52: do riadku FILM_SIET
        let d = *prestavka;
        *prestavka = (d * 2).min(v.prestavka * 8);
        if !pockaj(d, z, s) {
            return true; // zastavené – vonkajšia slučka skončí bez chyby
        }
        if let Some(h) = &v.hlasenie_obnovy {
            let cakanie_ms = d.as_millis().min(u128::from(u64::MAX)) as u64;
            h(&Obnova { pokus: zlyhani, cakanie_ms, skok_na_okraj: false, zvuk: false });
        }
        true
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
                zlyhani = zlyhani.saturating_add(1);
                if !znova(zlyhani, &mut prestavka) {
                    return koniec(e.to_string());
                }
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
            if let (Some(h), Some(o)) = (&v.hlasenie_nazvu, &icy)
                && o.nazov() != nazov.as_deref()
            {
                nazov = o.nazov().map(str::to_string);
                h(nazov.as_deref());
            }
            if !zivy_drzitel(z) {
                z.ukonci();
                return;
            }
        }
        zlyhani = zlyhani.saturating_add(1);
        if !znova(zlyhani, &mut prestavka) {
            return koniec("spojenie sa opakovane prerušilo".into());
        }
    }
}

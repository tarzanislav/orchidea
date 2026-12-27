//! **H464 (A, 26. 12. 2026) – jednorazová sonda archívu IPTV.** Vlastník chce sťahovať z archívu živej TV
//! (Xtream Codes, 7 dní, niektoré stanice ≈ 30 dní) a z VOD so **všetkými zvukovými stopami a titulkami**, orezané
//! podľa EPG, do MKV. Downloader poskytovateľa (odkazy `…/play/<token>?utc=&duration=`, rezerva ±30 min, jedna
//! stopa bez jazyka) už nefunguje. Sonda zistí skôr, ako sa začne programovať sťahovač:
//! - **účet** (`player_api.php`): pásmo servera, najviac a aktívne spojenia, formáty,
//! - **stanice** (`get_live_streams`): koľko má archív a rozloženie `tv_archive_duration` (dni); stanice A a B =
//!   prvé dve rôzne stanice zo súboru vzoriek vlastníka (H475 – mená nie sú v kóde; bez nich A = stanica
//!   s najdlhším archívom) – do denníka len písmeno, `stream_id` a dni,
//! - **EPG** oboch (`get_simple_data_table`): položky, `has_archive`, rozsah dní, časy v UTC či v pásme servera,
//! - **štandardné adresy archívu** pre reláciu spred ≈ 1 dňa (`timeshift/…/.ts`, `streaming/timeshift.php`,
//!   `timeshift/…/.m3u8`) – prvých 256 KB: stav HTTP, presmerovanie (len druh cesty), typ, TS (stopy s jazykmi
//!   ISO 639, PCR, prvý kľúčový snímok), HLS (vydania `EXT-X-MEDIA`, varianty), a presnosť začiatku (o 5 min
//!   neskôr – rozdiel PTS),
//! - **vzorky vlastníka** (`IPTV_VZORKY.TXT` vedľa `SKLENIK.TXT`, záložne v koreni 2. oddielu): to isté, a navyše
//!   s `utc` + 30 min a `duration` − 60 min – dá sa orezávať na serveri, alebo je odkaz podpísaný?
//!
//! **Kedy:** raz, keď je v SKLENIK.TXT `iptv_sonda=ano` alebo leží na kľúči `IPTV_VZORKY.TXT`; len TV krabička,
//! až po 2 min pokoja, nie počas pozerania (účet dovolí 1 spojenie – začne sa pozerať alebo človek stlačí kláves
//! → sonda skončí, `IPTV_SONDA prerusena`, a skúsi to znova pri ďalšom pokoji, najviac 3× za beh), pod 70 °C.
//! Po dokončení značka `ORCHIDEA/PAMAT/IPTV/SONDA_ARCHIVU.TXT` (odtlačok voľby a súboru vzoriek) – znova až po
//! zmene súboru vzoriek alebo po zmazaní značky.
//!
//! **Súkromie:** do denníka a čiernej skrinky (riadky `IPTV_SONDA …`) len čísla a štruktúra – nikdy meno, heslo,
//! hostiteľ, adresa, token, názov relácie ani stanice. Vnútorná pamäť X96 sa nedotkne (karta a `/run`).

mod rozbor;
#[cfg(test)]
mod skusky;
mod sonda;

use crate::s3::MiestoS3;
use lyra_iptv::{Prenos, PrihlasenieXtream, StavIptv, ZoznamZdrojov};
use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub use sonda::{Koniec, OdpovedSondy, SietSondy};

/// Súbor vzoriek vlastníka (súkromný, len na kľúči): bloky stanica – relácia – opis – čas – odkaz downloadera.
pub const SUBOR_VZORIEK: &str = "IPTV_VZORKY.TXT";
/// Značka dokončenej sondy v pamäti IPTV na 2. oddiele.
pub const SUBOR_ZNACKY: &str = "SONDA_ARCHIVU.TXT";
/// Pokoj pred sondou (bez klávesu, filmu a pozerania).
pub const POKOJ: Duration = Duration::from_secs(120);
/// Najvyššia teplota čipu na začiatok sondy (°C).
pub const NAJVIAC_C: f64 = 70.0;
/// Najviac pokusov za beh procesu (prerušená sonda sa zopakuje pri ďalšom pokoji).
pub const NAJVIAC_POKUSOV: u8 = 3;

/// Karta pre sondu – v KLÍČI oddiely spúšťacieho disku, v skúškach pamäť.
pub trait KartaSondy {
    /// Prihlásenie Xtream – posledný použitý zdroj, ak je Xtream, inak prvý zdroj Xtream.
    fn prihlasenie(&mut self) -> Option<PrihlasenieXtream>;
    fn vzorky(&mut self) -> Option<String>;
    fn znacka(&mut self) -> Option<String>;
    fn zapis_znacku(&mut self, t: &str) -> Result<(), String>;
}

/// Odtlačok voľby a súboru vzoriek (FNV-1a 64) – značka dokončenej sondy.
pub fn odtlacok(zapnuta: bool, vzorky: Option<&str>) -> String {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in vzorky.unwrap_or("").bytes() {
        h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    format!("H464 v1 volba={} vzorky={h:016x}", zapnuta as u8)
}

/// Celý beh sondy (vlákno): karta → sieť → značka. `vypis` dostane riadky `IPTV_SONDA`; nič nevypíše, keď sonda
/// nemá čo robiť (voľba vypnutá a bez vzoriek). Vráti `true`, keď je sonda pre tento beh vybavená.
pub fn beh<K: KartaSondy, S: SietSondy>(
    karta: &mut K,
    siet: &mut S,
    zapnuta: bool,
    teraz: i64,
    zrusit: &dyn Fn() -> bool,
    vypis: &mut dyn FnMut(String),
) -> bool {
    let text = karta.vzorky();
    if !zapnuta && text.is_none() {
        return true;
    }
    let znacka = odtlacok(zapnuta, text.as_deref());
    if karta.znacka().is_some_and(|z| z.trim() == znacka) {
        vypis("IPTV_SONDA preskocena dovod=uz_hotova (H464)".into());
        return true;
    }
    let vzorky = text.as_deref().map(rozbor::vzorky_suboru).unwrap_or_default();
    let p = karta.prihlasenie();
    if p.is_none() && vzorky.is_empty() {
        vypis("IPTV_SONDA preskocena dovod=bez_zdroja_xtream_a_vzoriek (H464)".into());
        return true;
    }
    match sonda::spusti(siet, p.as_ref(), &vzorky, teraz, zrusit, vypis) {
        Koniec::Hotovo => {
            if let Err(e) = karta.zapis_znacku(&znacka) {
                vypis(format!("IPTV_SONDA chyba krok=znacka druh={}", sonda::slovo(&e, 24)));
            }
            true
        }
        Koniec::Prerusena => false,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// KLÍČ: karta, sieť, riadenie z hlavnej slučky
// ---------------------------------------------------------------------------------------------------------------

/// Oddiely spúšťacieho disku.
struct KartaKluca(crate::s3::OddielKarty);

impl KartaSondy for KartaKluca {
    fn prihlasenie(&mut self) -> Option<PrihlasenieXtream> {
        let mut u = crate::iptv::UlozenieIptv(crate::iptv::MiestoIptv(self.0.clone()));
        let zdroje = ZoznamZdrojov::nacitaj(&mut u).ok()?;
        let posledny = StavIptv::nacitaj(&mut u).ok().and_then(|s| s.posledna).map(|k| k.zdroj);
        let xtream = |z: &&lyra_iptv::ZdrojIptv| z.zdroj.prihlasenie().is_some();
        let z = zdroje
            .zdroje
            .iter()
            .filter(xtream)
            .find(|z| Some(&z.id) == posledny.as_ref())
            .or_else(|| zdroje.zdroje.iter().find(xtream))?;
        z.zdroj.prihlasenie()
    }

    fn vzorky(&mut self) -> Option<String> {
        let citaj = |o: std::io::Result<crate::s3::Otvorene>| {
            o.ok().and_then(|o| {
                crate::s3::citaj_subor_karty(o.priecinok(), SUBOR_VZORIEK, 64 << 10).ok().flatten()
            })
        };
        citaj(self.0.otvor_koren())
            .or_else(|| if self.0.ma_datovy() { citaj(self.0.otvor_na_datovom_citanie(".")) } else { None })
    }

    fn znacka(&mut self) -> Option<String> {
        let o = crate::iptv::MiestoIptv(self.0.clone()).otvor_pamat().ok()?;
        crate::s3::citaj_subor_karty(o.priecinok(), SUBOR_ZNACKY, 4096).ok().flatten()
    }

    fn zapis_znacku(&mut self, t: &str) -> Result<(), String> {
        let o = crate::iptv::MiestoIptv(self.0.clone()).otvor_pamat().map_err(|_| "karta")?;
        crate::nastavenia_oddiel::zapis_atomicky(o.priecinok(), SUBOR_ZNACKY, format!("{t}\r\n").as_bytes())
            .map_err(|_| "zapis".into())
    }
}

/// Sieť KLÍČA: vlastné HTTP/1.1 a TLS 1.3 (`https://` len s časom zo siete), bez nasledovania presmerovaní.
struct SietKluca(lyra_iptv::PrenosSiete);

impl SietKluca {
    fn nova() -> SietKluca {
        let overenie = crate::s3::cakaj_na_cas().map(|t| {
            let (o, _) = orchidea_siet::x509::Overenie::mozilla(t);
            Box::new(o) as Box<dyn orchidea_siet::tls::Overovac + Send + Sync>
        });
        SietKluca(lyra_iptv::PrenosSiete::novy(overenie))
    }
}

impl SietSondy for SietKluca {
    fn ziskaj(
        &mut self,
        adresa: &str,
        najviac: usize,
        zrusit: &dyn Fn() -> bool,
    ) -> Result<OdpovedSondy, String> {
        let url = orchidea_siet::http::Url::rozober(adresa).map_err(|_| "adresa")?;
        let mut o = self.0.posli(&url, &[]).map_err(|e| crate::iptv::druh_chyby(&e).replace(' ', "_"))?;
        let mut v = OdpovedSondy {
            stav: o.stav(),
            presmerovanie: o.hlavicka.pole("location").map(str::to_string),
            typ: o.hlavicka.pole("content-type").map(str::to_string),
            telo: Vec::new(),
        };
        let mut buf = vec![0u8; 16 << 10];
        while v.telo.len() < najviac && !zrusit() {
            let n = (najviac - v.telo.len()).min(buf.len());
            match o.telo.read(&mut buf[..n]) {
                Ok(0) => break,
                Ok(n) => v.telo.extend_from_slice(&buf[..n]),
                Err(_) if !v.telo.is_empty() => break,
                Err(_) => return Err("citanie".into()),
            }
        }
        // nedočítané telo sa zahodí so spojením (bazén ho nevráti) – server uvoľní jediné spojenie účtu
        Ok(v)
    }

    fn pauza(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Faza {
    #[default]
    Caka,
    Bezi,
    Hotovo,
}

/// Riadenie sondy z hlavnej slučky KLÍČA (proces 1): `film` = Domov prehráva alebo beží film.
#[derive(Debug, Default)]
pub struct Riadenie {
    pub film: bool,
    faza: Faza,
    pokusov: u8,
    od: Option<Instant>,
    zrusit: Arc<AtomicBool>,
    rx: Option<mpsc::Receiver<(String, bool)>>,
    vybavene: bool,
}

impl Riadenie {
    /// Krok hlavnej slučky: `n` = SKLENIK.TXT, `aktivita` = posledná činnosť (kláves, film, hybrid), `hlas` =
    /// riadok do denníka (a zberaču). Vlákno sondy sa spustí raz pri pokoji; počas behu sa len preberajú riadky.
    pub fn krok(
        &mut self,
        n: &Option<(String, sklenik_karta::NastavenieZariadenia)>,
        aktivita: Instant,
        hlas: fn(&str),
    ) {
        match self.faza {
            Faza::Hotovo => {}
            Faza::Bezi => self.preber(aktivita, hlas),
            Faza::Caka => {
                let tv = crate::hyfa::KRABICKA_TV.load(Ordering::Relaxed);
                let chladne = crate::hevc_meranie::teplota().is_none_or(|t| t < NAJVIAC_C);
                if !tv || n.is_none() || self.film || aktivita.elapsed() < POKOJ || !chladne {
                    return;
                }
                let zapnuta = n.as_ref().is_some_and(|(_, n)| n.iptv_sonda);
                self.spusti(zapnuta, hlas);
            }
        }
    }

    fn spusti(&mut self, zapnuta: bool, hlas: fn(&str)) {
        self.pokusov += 1;
        self.zrusit = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let zrusit = self.zrusit.clone();
        let v = std::thread::Builder::new().name("iptv-sonda".into()).spawn(move || {
            let Some(disk) = crate::s3::disk_karty() else { return };
            let Ok(o) = crate::s3::OddielKarty::spustacieho_disku(&disk) else { return };
            let teraz =
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let mut karta = KartaKluca(o);
            // sieť (a čakanie na čas pre TLS) až keď je čo robiť
            let mut siet = LenivaSiet(None);
            let t = tx.clone();
            let vybavene = beh(
                &mut karta,
                &mut siet,
                zapnuta,
                teraz as i64,
                &|| zrusit.load(Ordering::Relaxed),
                &mut |r| {
                    let _ = t.send((r, false));
                },
            );
            let _ = tx.send((String::new(), vybavene));
        });
        if v.is_err() {
            hlas("IPTV_SONDA chyba krok=vlakno (H464)");
            self.faza = Faza::Hotovo;
            return;
        }
        self.rx = Some(rx);
        self.od = Some(Instant::now());
        self.vybavene = false;
        self.faza = Faza::Bezi;
    }

    fn preber(&mut self, aktivita: Instant, hlas: fn(&str)) {
        if self.film || self.od.is_some_and(|od| aktivita > od) {
            self.zrusit.store(true, Ordering::Relaxed);
        }
        let Some(rx) = self.rx.as_ref() else { return };
        loop {
            match rx.try_recv() {
                Ok((r, vybavene)) => {
                    if !r.is_empty() {
                        hlas(&r);
                    }
                    self.vybavene |= vybavene;
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.rx = None;
                    self.faza = if self.vybavene || self.pokusov >= NAJVIAC_POKUSOV {
                        Faza::Hotovo
                    } else {
                        Faza::Caka
                    };
                    return;
                }
            }
        }
    }
}

/// Sieť KLÍČA vytvorená až pri prvej požiadavke (čakanie na čas zo siete len vtedy, keď sonda naozaj beží).
struct LenivaSiet(Option<SietKluca>);

impl SietSondy for LenivaSiet {
    fn ziskaj(
        &mut self,
        adresa: &str,
        najviac: usize,
        zrusit: &dyn Fn() -> bool,
    ) -> Result<OdpovedSondy, String> {
        self.0.get_or_insert_with(SietKluca::nova).ziskaj(adresa, najviac, zrusit)
    }

    fn pauza(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

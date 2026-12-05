//! **I4 – IPTV v procese `klic --tv`** (vlákno F, pokyn A #27 7433232613, 5. 12. 2026).
//!
//! Hostiteľ obrazoviek IPTV od C (`orchidea_tv::iptv`: pridanie zdroja, zoznam staníc) nad klientom `lyra-iptv`
//! od A (I1) a prehrávačom živého prúdu od D (I2, `klic --prehraj --prud`, úloha `UlohaPrudu` na vstupe).
//!
//! ```text
//! obrazovky C ──▶ RelaciaIptv (fáza 2) ──▶ vlákno IPTV ──▶ lyra_iptv::Klient ──▶ M3U / Xtream
//!                                             │
//!                                             ├─▶ karta IPTV/ (R429: dva sloty, CRC-32): zdroje, stav
//!                                             └─▶ UlohaPrudu ──▶ klic --prehraj --prud (D)
//! ```
//!
//! - **Uloženie (R429):** priečinok `IPTV/` na oddiele karty, záznamy `zdroje` a `stav` po dvoch slotoch
//!   s poradovým číslom a CRC-32 (`s3::zapis_slot`) – po výpadku ostane starý alebo nový obsah.
//! - **Stav (obľúbené, posledná stanica) sa zapíše až pri odchode z IPTV** (návrh A) – menej zápisov na kartu.
//! - **Heslá a adresy nikdy do záznamu:** do záznamu ide len druh chyby a počty; `ZadanyZdroj`, `Zdroj`,
//!   `TajnaAdresa` aj `UlohaPrudu` ich v `Debug` skryjú.
//! - **Chladne:** žiadne dopytovanie na pozadí – vlákno pracuje len na príkaz; jedna požiadavka = jedno spojenie.
//! - Mená prekladá systémový prekladač (`/etc/resolv.conf`, ktorý pripraví KLÍČ) – ako klient S3.
// fáza 1: vlákno a uloženie so skúškami; vstup z Domova (dlaždica IPTV) a relácia obrazoviek – fáza 2
#![allow(dead_code)]

use std::collections::HashMap;
use std::io;
use std::sync::mpsc::{Receiver, Sender};

use lyra_iptv::{Chyba, StavIptv, UlozenieZdrojov, Zaznam, Zdroj, ZoznamIptv, ZoznamZdrojov};
use orchidea_tv::iptv::{ChybaZdroja, SkupinaZoznamu, StanicaZoznamu, UdajeStanic, ZadanyZdroj};

use crate::s3::{MiestoS3, OddielKarty, Otvorene, citaj_slot, zapis_slot, zmaz_slot};

/// Priečinok IPTV na oddiele karty (vedľa `S3/` a `DOMOV/`).
pub const PRIECINOK_IPTV: &str = "IPTV";
/// Najdlhšia menovka zdroja odvodená z adresy (keď ju vlastník nezadal).
const NAJDLHSIA_MENOVKA: usize = 40;

/// Miesto nastavení IPTV na karte.
#[derive(Debug, Clone)]
pub struct MiestoIptv(pub OddielKarty);

impl MiestoS3 for MiestoIptv {
    fn otvor(&self) -> io::Result<Otvorene> {
        self.0.otvor_priecinok(PRIECINOK_IPTV)
    }
}

/// `UlozenieZdrojov` (A, I1) nad dvoma slotmi R429 – karta sa pripojí len na čas jedného čítania alebo zápisu.
#[derive(Debug, Clone)]
pub struct UlozenieIptv<M>(pub M);

impl<M: MiestoS3> UlozenieZdrojov for UlozenieIptv<M> {
    fn citaj(&mut self, z: Zaznam) -> io::Result<Option<Vec<u8>>> {
        let o = self.0.otvor()?;
        citaj_slot(o.priecinok(), z.meno())
    }

    fn zapis(&mut self, z: Zaznam, udaje: &[u8]) -> io::Result<()> {
        let o = self.0.otvor()?;
        zapis_slot(o.priecinok(), z.meno(), udaje).map(|_| ())
    }

    fn zmaz(&mut self, z: Zaznam) -> io::Result<()> {
        let o = self.0.otvor()?;
        zmaz_slot(o.priecinok(), z.meno())
    }
}

/// Zadanie z obrazovky C → menovka a zdroj. Adresa M3U tvaru Xtream (`get.php?username=…`) sa uloží ako Xtream
/// (kategórie a program navyše). Prázdna menovka = server z adresy (bez prihlasovacích údajov).
pub fn zdroj_zo_zadania(z: &ZadanyZdroj) -> Result<(String, Zdroj), ChybaZdroja> {
    let (zdroj, nazov) = match z {
        ZadanyZdroj::M3u { adresa, nazov } => {
            let zdroj = match Zdroj::xtream_z_adresy(adresa) {
                Some(x) => x,
                None => Zdroj::m3u(adresa, None).map_err(|_| ChybaZdroja::Adresa)?,
            };
            (zdroj, nazov)
        }
        ZadanyZdroj::Xtream { server, meno, heslo, nazov } => {
            let zdroj = Zdroj::xtream(server, meno, heslo).map_err(|e| match e {
                // meno alebo heslo prázdne či pridlhé → krok mena
                Chyba::Nastavenia(t) if t.contains("meno") || t.contains("heslo") => ChybaZdroja::Prihlasenie,
                _ => ChybaZdroja::Adresa,
            })?;
            (zdroj, nazov)
        }
    };
    let menovka = match nazov.trim() {
        "" => menovka_z_adresy(&zdroj),
        n => n.to_string(),
    };
    Ok((menovka, zdroj))
}

/// Server z adresy zdroja (bez schémy, prihlasovacích údajov a cesty), najviac [`NAJDLHSIA_MENOVKA`] znakov.
fn menovka_z_adresy(z: &Zdroj) -> String {
    let t = z.na_zobrazenie();
    let adresa = t.split_once(' ').map_or(t.as_str(), |(_, a)| a);
    let bez_schemy = adresa.split_once("://").map_or(adresa, |(_, a)| a);
    let server = bez_schemy.split(['/', '?', '#']).next().unwrap_or_default();
    let server = server.rsplit_once('@').map_or(server, |(_, s)| s);
    let m: String = server.chars().take(NAJDLHSIA_MENOVKA).collect();
    if m.is_empty() { "IPTV".into() } else { m }
}

/// Chyba klienta → krok obrazovky pridania zdroja, na ktorý sa vráti.
pub fn chyba_zdroja(e: &Chyba) -> ChybaZdroja {
    match e {
        Chyba::Prihlasenie(_) | Chyba::Stav(401 | 403) => ChybaZdroja::Prihlasenie,
        Chyba::Odpoved(_) | Chyba::Limit(_) | Chyba::Xml { .. } | Chyba::Ulozenie(_) => ChybaZdroja::Zoznam,
        _ => ChybaZdroja::Adresa,
    }
}

/// Druh chyby do záznamu – nikdy text (môže niesť adresu).
pub fn druh_chyby(e: &Chyba) -> &'static str {
    match e {
        Chyba::Adresa(_) => "adresa",
        Chyba::Siet(_) => "sieť",
        Chyba::Stav(_) => "stav HTTP",
        Chyba::Prihlasenie(_) => "prihlásenie",
        Chyba::Odpoved(_) => "odpoveď",
        Chyba::Limit(_) => "limit",
        Chyba::Xml { .. } => "XML",
        Chyba::Nastavenia(_) => "nastavenia",
        Chyba::Ulozenie(_) => "karta",
    }
}

/// Údaje obrazovky staníc (C) zo zoznamu A a stavu – adresy obrazovka nedostane.
pub fn udaje_stanic(menovka: &str, z: &ZoznamIptv, stav: &StavIptv) -> UdajeStanic {
    let index: HashMap<_, usize> = z.stanice.iter().enumerate().map(|(i, s)| (&s.kluc, i)).collect();
    UdajeStanic {
        zdroj: menovka.to_string(),
        skupiny: z.skupiny.iter().map(|g| SkupinaZoznamu { meno: g.meno.clone(), pocet: g.pocet }).collect(),
        stanice: z
            .stanice
            .iter()
            .map(|s| StanicaZoznamu {
                cislo: s.cislo,
                meno: s.meno.clone(),
                skupina: s.skupina.clone(),
                logo: s.logo.is_some(),
            })
            .collect(),
        oblubene: stav.oblubene.iter().filter_map(|k| index.get(k).copied()).collect(),
        posledna: stav.posledna.as_ref().and_then(|k| index.get(k).copied()),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Vlákno IPTV
// ---------------------------------------------------------------------------------------------------------------

/// Príkaz pre vlákno IPTV.
#[derive(Debug, Clone, PartialEq)]
pub enum PrikazIptv {
    /// načítať zdroje a stav z karty a stanice zdroja poslednej stanice (inak prvého)
    Otvor,
    /// overiť zdroj (stiahnuť stanice) a až potom uložiť
    Pridaj(ZadanyZdroj),
    /// hľadať v menách staníc (bez ohľadu na diakritiku)
    Hladaj(String),
    /// pridať (`true`) alebo odobrať obľúbenú stanicu (index v zozname)
    Oblubena(usize, bool),
    /// úloha prehrávača pre stanicu; stanica sa stane poslednou
    Prehraj(usize),
    /// odchod z IPTV – zapísať stav, ak sa zmenil
    Odchod,
}

/// Správa z vlákna IPTV pre hostiteľa.
#[derive(Debug)]
pub enum SpravaIptv {
    /// žiadny zdroj – obrazovka pridania zdroja
    BezZdroja,
    /// stanice zdroja
    Stanice(Box<UdajeStanic>),
    /// stanice uloženého zdroja sa nenačítali (druh chyby)
    ChybaStanic(&'static str),
    /// pridanie zdroja zlyhalo – krok obrazovky
    ChybaZdroja(ChybaZdroja),
    /// výsledky hľadania (indexy staníc)
    Vysledky(Vec<usize>),
    /// úloha prehrávača (adresa skrytá v `Debug`)
    Uloha(Box<lyra_prud::UlohaPrudu>),
    /// riadok do záznamu (bez adries a hesiel)
    Zaznam(String),
}

/// Klient pre jednu prácu (nový pri každom načítaní – overenie `https://` s aktuálnym časom).
pub type VytvorKlientaIptv = Box<dyn Fn() -> lyra_iptv::Klient + Send>;

/// Klient cez sieť: `https://` len s časom zo siete a zoznamom autorít (R435), inak len `http://`.
pub fn klient_siete() -> lyra_iptv::Klient {
    let overenie = crate::s3::cakaj_na_cas().map(|t| {
        let (o, _) = orchidea_siet::x509::Overenie::mozilla(t);
        Box::new(o) as Box<dyn orchidea_siet::tls::Overovac + Send + Sync>
    });
    lyra_iptv::Klient::cez_siet(overenie)
}

/// Spustí vlákno IPTV; správy idú cez `posli` (hostiteľ ich vloží do svojho jediného kanála).
pub fn spusti_vlakno(
    u: Box<dyn UlozenieZdrojov + Send>,
    vytvor: VytvorKlientaIptv,
    posli: Box<dyn Fn(SpravaIptv) + Send>,
) -> io::Result<Sender<PrikazIptv>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new().name("iptv".into()).spawn(move || {
        let mut v = VlaknoIptv::nove(u, vytvor, posli);
        v.slucka(&rx);
    })?;
    Ok(tx)
}

struct VlaknoIptv {
    u: Box<dyn UlozenieZdrojov + Send>,
    vytvor: VytvorKlientaIptv,
    posli: Box<dyn Fn(SpravaIptv) + Send>,
    zdroje: ZoznamZdrojov,
    stav: StavIptv,
    /// stav zmenený od posledného zápisu
    zmeneny: bool,
    /// stanice otvoreného zdroja
    zoznam: Option<ZoznamIptv>,
}

impl VlaknoIptv {
    fn nove(
        u: Box<dyn UlozenieZdrojov + Send>,
        vytvor: VytvorKlientaIptv,
        posli: Box<dyn Fn(SpravaIptv) + Send>,
    ) -> VlaknoIptv {
        VlaknoIptv {
            u,
            vytvor,
            posli,
            zdroje: ZoznamZdrojov::default(),
            stav: StavIptv::default(),
            zmeneny: false,
            zoznam: None,
        }
    }

    fn slucka(&mut self, rx: &Receiver<PrikazIptv>) {
        while let Ok(p) = rx.recv() {
            self.prikaz(p);
        }
        // hostiteľ skončil bez odchodu – stav aj tak zapísať
        self.uloz_stav();
    }

    fn zaznam(&self, t: String) {
        (self.posli)(SpravaIptv::Zaznam(t));
    }

    fn prikaz(&mut self, p: PrikazIptv) {
        match p {
            PrikazIptv::Otvor => self.otvor(),
            PrikazIptv::Pridaj(z) => self.pridaj(&z),
            PrikazIptv::Hladaj(t) => {
                let v = self.zoznam.as_ref().map_or_else(Vec::new, |z| {
                    let najdene: std::collections::HashSet<_> =
                        z.hladaj(&t).into_iter().map(|s| &s.kluc).collect();
                    z.stanice
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| najdene.contains(&s.kluc))
                        .map(|(i, _)| i)
                        .collect()
                });
                (self.posli)(SpravaIptv::Vysledky(v));
            }
            PrikazIptv::Oblubena(i, ano) => {
                let Some(k) = self.zoznam.as_ref().and_then(|z| z.stanice.get(i)).map(|s| s.kluc.clone())
                else {
                    return;
                };
                if self.stav.je_oblubena(&k) != ano {
                    match self.stav.prepni_oblubenu(&k) {
                        Ok(_) => self.zmeneny = true,
                        Err(e) => self.zaznam(format!("IPTV: obľúbené – chyba ({})", druh_chyby(&e))),
                    }
                }
            }
            PrikazIptv::Prehraj(i) => {
                let Some(s) = self.zoznam.as_ref().and_then(|z| z.stanice.get(i)) else { return };
                let mut u = lyra_prud::UlohaPrudu::nova(s.adresa.odkaz(), Vec::new());
                u.nazov = Some(s.meno.clone());
                let k = s.kluc.clone();
                if self.stav.posledna.as_ref() != Some(&k) {
                    match self.stav.nastav_poslednu(&k) {
                        Ok(()) => self.zmeneny = true,
                        Err(e) => self.zaznam(format!("IPTV: posledná stanica – chyba ({})", druh_chyby(&e))),
                    }
                }
                self.zaznam(format!("IPTV: stanica {} ({})", s.cislo, if u.hls { "HLS" } else { "prúd" }));
                (self.posli)(SpravaIptv::Uloha(Box::new(u)));
            }
            PrikazIptv::Odchod => self.uloz_stav(),
        }
    }

    /// Zdroje a stav z karty; stanice zdroja poslednej stanice, inak prvého.
    fn otvor(&mut self) {
        match ZoznamZdrojov::nacitaj(self.u.as_mut()) {
            Ok(z) => self.zdroje = z,
            Err(e) => self.zaznam(format!("IPTV: zdroje z karty – chyba ({})", druh_chyby(&e))),
        }
        match StavIptv::nacitaj(self.u.as_mut()) {
            Ok(s) => self.stav = s,
            Err(e) => self.zaznam(format!("IPTV: stav z karty – chyba ({})", druh_chyby(&e))),
        }
        self.zmeneny = false;
        let posledny = self.stav.posledna.as_ref().map(|k| k.zdroj.clone());
        let zdroj = posledny
            .and_then(|id| self.zdroje.zdroj(&id).cloned())
            .or_else(|| self.zdroje.zdroje.first().cloned());
        let Some(zdroj) = zdroj else {
            self.zaznam("IPTV: žiadny zdroj".into());
            return (self.posli)(SpravaIptv::BezZdroja);
        };
        match (self.vytvor)().stanice(&zdroj) {
            Ok(z) => self.nove_stanice(&zdroj.menovka, z),
            Err(e) => {
                let d = druh_chyby(&e);
                self.zaznam(format!("IPTV: stanice zdroja {} – chyba ({d})", zdroj.id));
                (self.posli)(SpravaIptv::ChybaStanic(d));
            }
        }
    }

    /// Overí zdroj stiahnutím staníc; až potom ho uloží na kartu.
    fn pridaj(&mut self, z: &ZadanyZdroj) {
        let (menovka, zdroj) = match zdroj_zo_zadania(z) {
            Ok(x) => x,
            Err(c) => return (self.posli)(SpravaIptv::ChybaZdroja(c)),
        };
        let mut zdroje = self.zdroje.clone();
        let novy = match zdroje.pridaj(&menovka, zdroj) {
            Ok(n) => n.clone(),
            Err(e) => {
                self.zaznam(format!("IPTV: pridanie zdroja – chyba ({})", druh_chyby(&e)));
                return (self.posli)(SpravaIptv::ChybaZdroja(chyba_zdroja(&e)));
            }
        };
        let stanice = match (self.vytvor)().stanice(&novy) {
            Ok(s) => s,
            Err(e) => {
                self.zaznam(format!("IPTV: overenie zdroja – chyba ({})", druh_chyby(&e)));
                return (self.posli)(SpravaIptv::ChybaZdroja(chyba_zdroja(&e)));
            }
        };
        if let Err(e) = zdroje.uloz(self.u.as_mut()) {
            self.zaznam(format!("IPTV: uloženie zdroja – chyba ({})", druh_chyby(&e)));
            return (self.posli)(SpravaIptv::ChybaZdroja(ChybaZdroja::Zoznam));
        }
        self.zdroje = zdroje;
        self.zaznam(format!("IPTV: zdroj {} pridaný", novy.id));
        self.nove_stanice(&novy.menovka, stanice);
    }

    fn nove_stanice(&mut self, menovka: &str, z: ZoznamIptv) {
        let skupin = z.skupiny.len();
        self.zaznam(format!(
            "IPTV: {} staníc, {skupin} skupín, odchýlok {}",
            z.stanice.len(),
            z.odchylky.len()
        ));
        let u = udaje_stanic(menovka, &z, &self.stav);
        self.zoznam = Some(z);
        (self.posli)(SpravaIptv::Stanice(Box::new(u)));
    }

    /// Stav na kartu len pri zmene (odchod z IPTV, koniec hostiteľa).
    fn uloz_stav(&mut self) {
        if !self.zmeneny {
            return;
        }
        match self.stav.uloz(self.u.as_mut()) {
            Ok(()) => {
                self.zmeneny = false;
                self.zaznam("IPTV: stav uložený".into());
            }
            Err(e) => self.zaznam(format!("IPTV: stav – chyba ({})", druh_chyby(&e))),
        }
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    /// Skúšobný prenos: M3U na `http://iptv.test/zoznam.m3u`, ostatné 404; zapisuje žiadané cesty.
    struct Prenos(Arc<Mutex<Vec<String>>>);

    impl lyra_iptv::Prenos for Prenos {
        fn posli(
            &mut self,
            url: &orchidea_siet::http::Url,
            _polia: &[(&str, &str)],
        ) -> Result<lyra_iptv::Odpoved, Chyba> {
            self.0.lock().unwrap().push(url.cesta.clone());
            let (stav, telo): (u16, &[u8]) = match url.cesta.as_str() {
                "/zoznam.m3u" => (
                    200,
                    b"#EXTM3U\n#EXTINF:-1 tvg-id=\"j1\" tvg-logo=\"http://iptv.test/j.png\" group-title=\"Spravy\",Jednotka\nhttp://iptv.test/p/1.ts\n#EXTINF:-1 group-title=\"Sport\",\xc5\xa0port HD\nhttp://iptv.test/p/2.m3u8\n",
                ),
                _ => (404, b""),
            };
            Ok(lyra_iptv::Odpoved {
                hlavicka: orchidea_siet::http::Hlavicka { stav, dovod: String::new(), polia: Vec::new() },
                telo: Box::new(io::Cursor::new(telo.to_vec())),
            })
        }
    }

    fn priecinok(meno: &str) -> crate::s3::Priecinok {
        let d = std::env::temp_dir().join(format!("iptv-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        crate::s3::Priecinok(d)
    }

    #[test]
    fn ulozenie_na_karte_dva_sloty() {
        let p = priecinok("ulozenie");
        let mut u = UlozenieIptv(p.clone());
        assert_eq!(u.citaj(Zaznam::Zdroje).unwrap(), None);
        let mut z = ZoznamZdrojov::default();
        z.pridaj("Doma", Zdroj::m3u("http://iptv.test/zoznam.m3u", None).unwrap()).unwrap();
        z.uloz(&mut u).unwrap();
        z.uloz(&mut u).unwrap();
        assert_eq!(ZoznamZdrojov::nacitaj(&mut u).unwrap(), z);
        u.zmaz(Zaznam::Zdroje).unwrap();
        assert_eq!(ZoznamZdrojov::nacitaj(&mut u).unwrap(), ZoznamZdrojov::default());
        let _ = std::fs::remove_dir_all(&p.0);
    }

    #[test]
    fn zdroj_zo_zadania_a_chyby() {
        let m3u = |a: &str, n: &str| ZadanyZdroj::M3u { adresa: a.into(), nazov: n.into() };
        let (m, z) = zdroj_zo_zadania(&m3u("http://iptv.test/zoznam.m3u", "")).unwrap();
        assert_eq!(m, "iptv.test");
        assert!(matches!(z, Zdroj::M3u { .. }));
        // adresa Xtream (get.php) → zdroj Xtream; menovka bez mena a hesla
        let (m, z) =
            zdroj_zo_zadania(&m3u("http://tv.test:8080/get.php?username=ja&password=tajne", "")).unwrap();
        assert!(matches!(z, Zdroj::Xtream { .. }) && m == "tv.test:8080", "{m}");
        assert_eq!(zdroj_zo_zadania(&m3u("http://iptv.test/z.m3u", " Doma ")).unwrap().0, "Doma");
        assert_eq!(zdroj_zo_zadania(&m3u("", "")).unwrap_err(), ChybaZdroja::Adresa);
        let xt = |m: &str| ZadanyZdroj::Xtream {
            server: "http://tv.test".into(),
            meno: m.into(),
            heslo: "h".into(),
            nazov: String::new(),
        };
        assert_eq!(zdroj_zo_zadania(&xt("")).unwrap_err(), ChybaZdroja::Prihlasenie);
        assert_eq!(chyba_zdroja(&Chyba::Prihlasenie(None)), ChybaZdroja::Prihlasenie);
        assert_eq!(chyba_zdroja(&Chyba::Odpoved("x".into())), ChybaZdroja::Zoznam);
        assert_eq!(chyba_zdroja(&Chyba::Siet("x".into())), ChybaZdroja::Adresa);
    }

    #[test]
    fn vlakno_iptv_pridanie_hladanie_prehratie_stav() {
        let p = priecinok("vlakno");
        let cesty = Arc::new(Mutex::new(Vec::new()));
        let c = cesty.clone();
        let vytvor: VytvorKlientaIptv =
            Box::new(move || lyra_iptv::Klient::novy(Box::new(Prenos(c.clone()))));
        let (stx, srx) = std::sync::mpsc::channel();
        let tx = spusti_vlakno(
            Box::new(UlozenieIptv(p.clone())),
            vytvor,
            Box::new(move |s| {
                let _ = stx.send(s);
            }),
        )
        .unwrap();
        let dalsia = || srx.recv_timeout(Duration::from_secs(10)).expect("správa z vlákna IPTV");
        let preskoc_zaznam = || loop {
            match dalsia() {
                SpravaIptv::Zaznam(z) => assert!(!z.contains("tajne") && !z.contains("/p/"), "{z}"),
                s => break s,
            }
        };
        // prázdna karta → pridanie zdroja
        tx.send(PrikazIptv::Otvor).unwrap();
        assert!(matches!(preskoc_zaznam(), SpravaIptv::BezZdroja));
        // zlý zoznam (404) → krok adresy, nič sa neuloží
        tx.send(PrikazIptv::Pridaj(ZadanyZdroj::M3u {
            adresa: "http://iptv.test/nie.m3u".into(),
            nazov: String::new(),
        }))
        .unwrap();
        assert!(matches!(preskoc_zaznam(), SpravaIptv::ChybaZdroja(ChybaZdroja::Adresa)));
        assert_eq!(ZoznamZdrojov::nacitaj(&mut UlozenieIptv(p.clone())).unwrap().zdroje.len(), 0);
        // dobrý zoznam → stanice a zdroj na karte
        tx.send(PrikazIptv::Pridaj(ZadanyZdroj::M3u {
            adresa: "http://iptv.test/zoznam.m3u".into(),
            nazov: "Doma".into(),
        }))
        .unwrap();
        match preskoc_zaznam() {
            SpravaIptv::Stanice(u) => {
                assert_eq!(u.zdroj, "Doma");
                assert_eq!(u.stanice.len(), 2);
                assert!(u.stanice[0].logo && !u.stanice[1].logo);
                assert!(u.oblubene.is_empty() && u.posledna.is_none());
            }
            x => panic!("{x:?}"),
        }
        assert_eq!(ZoznamZdrojov::nacitaj(&mut UlozenieIptv(p.clone())).unwrap().zdroje.len(), 1);
        // hľadanie bez diakritiky
        tx.send(PrikazIptv::Hladaj("sport".into())).unwrap();
        assert!(matches!(preskoc_zaznam(), SpravaIptv::Vysledky(v) if v == vec![1]));
        // obľúbená a prehratie – úloha s adresou (skrytou v Debug), stav na kartu až pri odchode
        tx.send(PrikazIptv::Oblubena(1, true)).unwrap();
        tx.send(PrikazIptv::Prehraj(1)).unwrap();
        match preskoc_zaznam() {
            SpravaIptv::Uloha(u) => {
                assert_eq!(u.adresa, "http://iptv.test/p/2.m3u8");
                assert!(u.hls && u.nazov.as_deref() == Some("Šport HD"));
                assert!(!format!("{u:?}").contains("/p/2"), "{u:?}");
            }
            x => panic!("{x:?}"),
        }
        assert_eq!(StavIptv::nacitaj(&mut UlozenieIptv(p.clone())).unwrap(), StavIptv::default());
        tx.send(PrikazIptv::Odchod).unwrap();
        assert!(matches!(dalsia(), SpravaIptv::Zaznam(z) if z == "IPTV: stav uložený"));
        // znova otvoriť: posledná stanica a obľúbená zo stavu
        tx.send(PrikazIptv::Otvor).unwrap();
        match preskoc_zaznam() {
            SpravaIptv::Stanice(u) => assert_eq!((u.oblubene.clone(), u.posledna), (vec![1], Some(1))),
            x => panic!("{x:?}"),
        }
        drop(tx);
        let _ = std::fs::remove_dir_all(&p.0);
    }
}

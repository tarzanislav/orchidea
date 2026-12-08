//! Režim **`klic --prehraj --prud`** – živá stanica IPTV v prehrávači filmu (A6), prúd D (I2, `lyra-prud`).
//!
//! - **Úloha len štandardným vstupom** (`lyra_prud::UlohaPrudu`): adresa (aj s menom a heslom Xtream) a hlavičky
//!   stanice nie sú v argumentoch ani v zázname. **Ďalšia úloha na tom istom vstupe = prepnutie stanice** v tom
//!   istom procese (A, #23 7409702710): staré spojenie sa zavrie pred novým (Xtream s jedným spojením).
//! - Zdroj zo siete vo vlákne: MPEG-TS cez HTTP (`ZivyPrud` – nové pripojenie po výpadku) alebo HLS (aj AES-128);
//!   slučka prehrávača nečaká na sieť.
//! - **Výstup:** riadok `FILM` so `subor=prud` (adresa nikdy); pri zmene názvu skladby (ICY)
//!   `PRUD_SKLADBA nazov=<text>` (zakódovaný ako v odkaze).
//! - **H75 – živá stanica neskončí sama:** po výpadku siete HLS aj MPEG-TS cez HTTP skúšajú znova donekonečna
//!   (0,5 s → 1 s → 2 s → 4 s, potom stále 4 s); každý pokus ide do záznamu ako
//!   `FILM_OBNOVA pokus=<n> cakanie_ms=<n> skok_na_okraj=ano|nie` (`lyra_prud::Obnova::riadok` – len počty, bez adresy). Koniec len Stop alebo
//!   prepnutie stanice. Ďalšie riadky z HLS (`HLS: zvukových vydaní …`) idú do záznamu tak, ako ich pošle
//!   `lyra_prud::VolbyHls::hlasenie` (len počty a jazyky, nikdy adresa).
//! - Obrazovka (KMS) ostáva medzi stanicami (fáza 2, 237666b).
//! - **H51:** stanica skončila sama (chyba, koniec prúdu) a ďalšia úloha nečaká → proces skončí (nespí na kanáli
//!   úloh); `STOP` aj ďalšia úloha prerušia aj otváranie stanice ([`PRERUSENE`]).
//! - **H51b:** pred každou stanicou riadok `FILM_OTVARA najviac_s=30` ([`riadok_otvarania`]) – poistka KLÍČA po
//!   prepnutí počká na otvorenie; nefatálne chyby (OSD) ako `FILM_UPOZORNENIE` – stanica hrá ďalej.
//! - **H80 – jazyk zvuku za behu:** riadok `PRUD_ZVUK dalsi|predosly` od hostiteľa ([`StanicaPrudu::zvuk`]) prepne
//!   zvukové vydanie HLS alebo zvukový PID MPEG-TS bez prerušenia obrazu (`lyra_prud::VolbaZvuku`). Do záznamu
//!   `IPTV: zvukov N, hrá <jazyk> (i/N)` po otvorení a `IPTV: zvuk <jazyk> (i/N)` po prepnutí; hostiteľovi
//!   `PRUD_ZVUK_VOLBA jazyk=<jazyk>` (zapamätá si ho pre stanicu). Zapamätaný jazyk prichádza v úlohe
//!   (`PRUD_JAZYK_ZVUKU`). Nový zvuk s iným kodekom sa bez prerušenia prepnúť nedá – stanica sa otvorí znova
//!   s novým jazykom ([`StanicaPrudu::znova_s_jazykom`]).
//! - **Rozpísané číslo stanice nad obrazom** (I4, návrh F): riadky `PRUD_CISLO` od hostiteľa ([`lyra_prud::cislo_z_riadku`])
//!   → panel C `tv::iptv::CisloStanice` v rovine OSD ([`OsdCisla`]); prekreslí sa len pri zmene, skrytie rovinu
//!   vypne. Bez obrazovky (rádio) kreslí zoznam staníc hostiteľ.

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lyra_prud::{
    CisloPrudu, HlasenieObnovy, Obnova, OtvorenyPrud, UlohaPrudu, VolbaZvuku, VolbyHls, VolbyVlakna,
    VolbyZiveho, otvor_prud, predvoleny_rozpocet, volba_zvuku,
};
use orchidea_media::kontajner::Kontajner;
use orchidea_media::prehravanie::Prehravanie;
use orchidea_tv::iptv::{CisloStanice, RozpisaneCislo};
use orchidea_tv::kreslenie::Vzhlad;

use crate::kms::Kms;

/// Rozmery roviny OSD (ako pri S3).
const OSD_W: u32 = 1920;
const OSD_H: u32 = 1080;

/// Najdlhšie čakanie na otvorenie stanice (prvé bajty, formát). H51b: verejné – poistka KLÍČA po `FILM_OTVARA`
/// počká najviac toľko a rezervu.
pub const OTVORENIE: Duration = Duration::from_secs(30);

/// H51b: riadok pred otvorením stanice – hostiteľ (Domov) ho prepošle KLÍČU, ktorého poistka po konci prehrávania
/// (`FILM_VYSLEDOK … stav=ok` pri prepnutí) počká na otvorenie ďalšej stanice, nie len 20 s.
pub fn riadok_otvarania() -> String {
    format!("FILM_OTVARA najviac_s={}", OTVORENIE.as_secs())
}
/// Ako často sa pozrieť na názov skladby.
const KOLO: Duration = Duration::from_millis(500);
/// H51: otváranie stanice prerušil hostiteľ (Stop alebo ďalšia stanica) – nie chyba stanice, `FILM_CHYBA` sa nepíše.
pub const PRERUSENE: &str = "prúd: otváranie prerušené (Stop alebo ďalšia stanica)";

/// Stanica v prehrávači: otvorenie zdroja a názov skladby (ICY).
pub struct StanicaPrudu {
    uloha: UlohaPrudu,
    otvoreny: RefCell<Option<OtvorenyPrud>>,
    kolo: Cell<Option<Instant>>,
    /// H80: voľba zvuku otvoreného prúdu a vydanie, ktoré už je v zázname
    volba: RefCell<Option<Arc<VolbaZvuku>>>,
    ohlasene: Cell<Option<usize>>,
    /// H80: prepnutie si vyžiadal vlastník (po ňom `PRUD_ZVUK_VOLBA` hostiteľovi)
    ziadane: Cell<bool>,
}

impl StanicaPrudu {
    pub fn nova(uloha: UlohaPrudu) -> Result<StanicaPrudu, String> {
        // bez platného času sa HTTPS neoveruje – chyba hneď, nie až pri otvorení
        crate::prehravac_s3::overenie(&uloha.adresa)?;
        Ok(StanicaPrudu {
            uloha,
            otvoreny: RefCell::new(None),
            kolo: Cell::new(None),
            volba: RefCell::new(None),
            ohlasene: Cell::new(None),
            ziadane: Cell::new(false),
        })
    }

    /// Otvorí kontajner (vo vlákne `lyra-prud`; tu sa čaká na prvé bajty). Druhé volanie (výstup zvuku sa nedal
    /// otvoriť) zavrie predošlé spojenie. H51: `prerusit` sa pýta v každom kole čakania (20 ms) – `true` (Stop alebo
    /// ďalšia stanica od hostiteľa) skončí čakanie hneď chybou [`PRERUSENE`]; vlákno siete (DNS, spojenie) skončí
    /// samo, nikto naň nečaká.
    pub fn otvor(&self, prerusit: &dyn Fn() -> bool) -> Result<Box<dyn Kontajner>, String> {
        self.zastav();
        let overenie = crate::prehravac_s3::overenie(&self.uloha.adresa)?;
        let vlakno = VolbyVlakna { najviac_bajtov: predvoleny_rozpocet(), ..VolbyVlakna::default() };
        // H75: obnova po výpadku do záznamu (z vlákna siete – riadok je celý, println! zamyká výstup)
        let hlasenie: HlasenieObnovy = Arc::new(|o: &Obnova| println!("{}", o.riadok()));
        let zivy = VolbyZiveho { hlasenie_obnovy: Some(hlasenie.clone()), ..VolbyZiveho::default() };
        // H80: voľba zvuku – zapamätaný jazyk stanice z úlohy, inak cs → sk → en
        let volba = VolbaZvuku::nova(self.uloha.jazyk_zvuku.as_deref());
        let volby_hls = VolbyHls {
            hlasenie_obnovy: Some(hlasenie),
            hlasenie: Some(Arc::new(|r: &str| println!("{r}"))),
            volba_zvuku: Some(volba.clone()),
            ..VolbyHls::default()
        };
        let mut o =
            otvor_prud(&self.uloha, overenie, vlakno, zivy, volby_hls).map_err(|e| format!("prúd: {e}"))?;
        let zaciatok = Instant::now();
        let k = loop {
            if let Some(r) = o.otvaranie.hotove() {
                break r.map_err(|e| format!("prúd: {e}"))?;
            }
            if prerusit() {
                o.zastav();
                return Err(PRERUSENE.into());
            }
            if zaciatok.elapsed() >= OTVORENIE {
                o.zastav();
                return Err(format!("prúd: otvorenie trvá dlhšie ako {} s", OTVORENIE.as_secs()));
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        *self.otvoreny.borrow_mut() = Some(o);
        volba.nastav_frontu(Arc::new(k.zasah_fronty()));
        let v = volba.vydania();
        if v.len() >= 2
            && let Some(i) = volba.aktualne()
        {
            println!("IPTV: zvukov {}, hrá {}", v.len(), volba_zvuku::popis(&v, i));
        }
        self.ohlasene.set(volba.aktualne());
        self.ziadane.set(false);
        *self.volba.borrow_mut() = Some(volba);
        Ok(Box::new(k))
    }

    /// H80: vlastník chce ďalší (`krok` 1) alebo predošlý (−1) jazyk zvuku – prepne vlákno prúdu pri najbližšom
    /// pakete (bez prerušenia obrazu). Stanica s jedným zvukom: len riadok do záznamu.
    pub fn zvuk(&self, krok: isize) {
        let Some(v) = self.volba.borrow().clone() else { return };
        let vydania = v.vydania();
        match v.dalsie(krok) {
            Some(i) => {
                self.ziadane.set(true);
                println!("IPTV: zvuk – prepínam na {}", volba_zvuku::popis(&vydania, i));
            }
            None => println!("IPTV: zvuk – stanica má jeden zvuk (nie je na výber)"),
        }
    }

    /// H80: úloha tej istej stanice s novým jazykom, keď sa zvuk bez prerušenia prepnúť nedal (iný kodek) –
    /// prehrávač ju otvorí znova (ako prepnutie stanice).
    pub fn znova_s_jazykom(&self) -> Option<UlohaPrudu> {
        let v = self.volba.borrow().clone()?;
        let i = v.znova()?;
        let jazyk = v.vydania().get(i)?.jazyk.clone()?;
        println!("{}", volba_zvuku::riadok_volby(&jazyk));
        Some(UlohaPrudu { jazyk_zvuku: Some(jazyk), ..self.uloha.clone() })
    }

    /// H80: hlásenia voľby zvuku a hotové prepnutie (v každom kole – jeden zámok, nič nečaká).
    fn kolo_zvuku(&self) {
        let Some(v) = self.volba.borrow().clone() else { return };
        for r in v.hlasenia() {
            println!("{r}");
        }
        let a = v.aktualne();
        if a == self.ohlasene.get() {
            return;
        }
        self.ohlasene.set(a);
        let vydania = v.vydania();
        let Some(i) = a else { return };
        println!("IPTV: zvuk {}", volba_zvuku::popis(&vydania, i));
        if self.ziadane.get()
            && let Some(j) = vydania.get(i).and_then(|x| x.jazyk.as_deref())
        {
            println!("{}", volba_zvuku::riadok_volby(j));
        }
    }

    /// Volá slučka prehrávača v každom kole – názov skladby (ICY) najviac 2× za sekundu.
    pub fn kolo(&self, _p: &Prehravanie, _posunov: u64) {
        self.kolo_zvuku();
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
        *self.volba.borrow_mut() = None;
    }
}

impl Drop for StanicaPrudu {
    fn drop(&mut self) {
        self.zastav();
    }
}

/// Rozpísané číslo stanice nad obrazom (I4): drží panel C a kreslí ho do roviny OSD len pri zmene.
pub struct OsdCisla {
    cislo: CisloStanice,
    vzhlad: Vzhlad<'static>,
    zapnute: bool,
    bez_osd: bool,
}

impl Default for OsdCisla {
    fn default() -> Self {
        Self::nove()
    }
}

impl OsdCisla {
    pub fn nove() -> OsdCisla {
        OsdCisla {
            cislo: CisloStanice::nove(orchidea_vzhlad::miery::StupnicaTv::REFERENCNA),
            vzhlad: Vzhlad {
                tema: orchidea_vzhlad::tema::TEMY[0],
                pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
                jazyk: crate::tv_obrazovka::jazyk_karty(),
            },
            zapnute: false,
            bez_osd: false,
        }
    }

    /// Kolo slučky: `nove` = posledný riadok `PRUD_CISLO` z kola (`None` = bez zmeny, `Some(None)` = skryť).
    pub fn kolo(&mut self, nove: Option<Option<CisloPrudu>>, kms: Option<&mut Kms>) {
        let Some(kms) = kms else {
            // bez obrazovky (rádio): zapamätať, kresliť bude hostiteľ
            if let Some(c) = nove {
                self.cislo.nastav(c.map(rozpisane));
            }
            self.zapnute = false;
            return;
        };
        let Some(c) = nove else { return };
        let oblast = self.cislo.nastav(c.map(rozpisane));
        if self.bez_osd || !kms.osd_mozne() {
            return;
        }
        if self.cislo.cislo().is_none() {
            if self.zapnute {
                if let Err(e) = kms.skry_osd() {
                    println!("FILM_UPOZORNENIE OSD: {e}"); // H51b: stanica hrá ďalej bez čísla nad obrazom
                }
                self.zapnute = false;
            }
            return;
        }
        let zmena = match (self.zapnute, oblast) {
            (true, Some(o)) => obdlznik_roviny(o.x, o.y, o.w, o.h),
            (true, None) => return,
            (false, _) => (0, 0, OSD_W, OSD_H),
        };
        let body = orchidea_tv::s3::argb_roviny(1.0, |k| self.cislo.kresli_do(k, &self.vzhlad));
        let bajty: Vec<u8> = body.iter().flat_map(|b| b.to_le_bytes()).collect();
        match kms.zobraz_osd(&bajty, OSD_W, OSD_H, zmena) {
            Ok(()) => self.zapnute = true,
            Err(e) => {
                println!("FILM_UPOZORNENIE OSD: {e}"); // H51b: stanica hrá ďalej bez čísla nad obrazom
                self.bez_osd = true;
            }
        }
    }
}

fn rozpisane(c: CisloPrudu) -> RozpisaneCislo {
    RozpisaneCislo { cislo: c.cislo, cislic: c.cislic, meno: c.meno }
}

/// Obdĺžnik v bodoch roviny (zaokrúhlený navonok, orezaný na rovinu): (x, y, šírka, výška).
fn obdlznik_roviny(x: f32, y: f32, w: f32, h: f32) -> (u32, u32, u32, u32) {
    let x0 = x.floor().clamp(0.0, OSD_W as f32) as u32;
    let y0 = y.floor().clamp(0.0, OSD_H as f32) as u32;
    let x1 = (x + w).ceil().clamp(0.0, OSD_W as f32) as u32;
    let y1 = (y + h).ceil().clamp(0.0, OSD_H as f32) as u32;
    (x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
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
        let mut k = st.otvor(&|| false).unwrap();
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
        let _k2 = st.otvor(&|| false).unwrap();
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
        assert!(st.otvor(&|| false).is_err());
    }

    #[test]
    fn obdlznik_roviny_navonok_a_orezany() {
        assert_eq!(obdlznik_roviny(10.4, 20.6, 100.2, 50.1), (10, 20, 101, 51));
        assert_eq!(obdlznik_roviny(-5.0, 1070.0, 30.0, 40.0), (0, 1070, 25, 10));
        assert_eq!(obdlznik_roviny(1900.0, 0.0, 50.0, 10.0), (1900, 0, 20, 10));
    }
}

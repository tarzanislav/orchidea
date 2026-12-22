//! Práca mimo vlákna okna: **úlohy** ([`Uloha`]) od jadra aplikácie, **výsledky** ([`Vysledok`]) späť. Jadro samo
//! nič nečaká ani nevolá sieť – hostiteľ úlohy pošle [`Pracovnik`]ovi (dve vlákna: server médií S3 a IPTV, každé
//! s vlastným [`Vykonavac`]om) a po zobudení okna (`zobud`, vo Windows `PostMessageW`) vráti výsledky jadru.
//! Skúšky volajú [`Vykonavac::vykonaj`] priamo (bez vlákien, falošný server).
//!
//! **Chladne:** vlákna spia na kanáli, kým nepríde úloha; čakanie na schválenie párovania je jeden spánok
//! intervalu servera a jedna otázka (ďalšiu pošle jadro, len kým je obrazovka párovania otvorená).

use crate::ulozisko::{SUBOR_ZDROJOV_IPTV, Tajomstva, TokenyVTrezore};

use lyra_iptv::{Zdroj, ZdrojIptv, ZoznamZdrojov};
use lyra_s3::typy::{Parovanie, StavParovania, StranaPoloziek};
use lyra_s3::ziadosti::FilterPoloziek;
use lyra_s3::{Chyba, Klient, UlozenieTokenov};
use orchidea_tv::iptv::{ChybaZdroja, ZadanyZdroj};
use orchidea_tv::s3::{Plagat, ZiadostObrazka, plagat_z_bajtov};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

/// Najväčší obrázok zo servera (plagát) v bajtoch.
const NAJVIAC_BAJTOV_OBRAZKA: usize = 16 << 20;

/// Úloha pre pracovníka.
#[derive(Clone)]
pub enum Uloha {
    /// klient servera médií pre adresu (nič sa neodosiela – len či má zariadenie uložené tokeny)
    S3Pripoj { adresa: String },
    /// nový kód párovania (`POST /auth/pair/start`); `poradie` – poradie obrazovky párovania (starý výsledok sa zahodí)
    S3ZacniParovanie { poradie: u64 },
    /// počkať interval servera a raz sa opýtať na stav párovania
    S3CakajParovanie { kod: String, interval_s: u64, poradie: u64 },
    /// strana knižnice
    S3Strana { filter: Box<FilterPoloziek> },
    /// plagát karty v šírke `sirka × mierka` obrazových bodov
    S3Obrazok { ziadost: ZiadostObrazka, mierka: f32 },
    /// odhlásiť zariadenie a zabudnúť tokeny (aj keď server neodpovie)
    S3Odhlas,
    /// overiť zdroj IPTV (načítať stanice) a pri úspechu uložiť do trezora
    IptvOver { zdroj: ZadanyZdroj },
    /// načítať stanice uloženého zdroja (počet na obrazovku)
    IptvStanice,
}

impl std::fmt::Debug for Uloha {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // adresa servera, kód ani zdroj IPTV nepatria do záznamu
        match self {
            Uloha::S3Pripoj { .. } => write!(f, "S3Pripoj(…)"),
            Uloha::S3ZacniParovanie { poradie } => write!(f, "S3ZacniParovanie({poradie})"),
            Uloha::S3CakajParovanie { interval_s, poradie, .. } => {
                write!(f, "S3CakajParovanie({interval_s} s, {poradie})")
            }
            Uloha::S3Strana { .. } => write!(f, "S3Strana"),
            Uloha::S3Obrazok { ziadost, .. } => write!(f, "S3Obrazok({})", ziadost.sirka),
            Uloha::S3Odhlas => write!(f, "S3Odhlas"),
            Uloha::IptvOver { zdroj } => write!(f, "IptvOver({zdroj:?})"),
            Uloha::IptvStanice => write!(f, "IptvStanice"),
        }
    }
}

impl Uloha {
    /// Úloha IPTV (vlákno IPTV) – inak vlákno S3.
    pub fn je_iptv(&self) -> bool {
        matches!(self, Uloha::IptvOver { .. } | Uloha::IptvStanice)
    }
}

/// Výsledok úlohy.
#[derive(Debug, Clone)]
pub enum Vysledok {
    /// klient pripravený; `sparovane` = má uložené tokeny
    S3Pripojene {
        sparovane: bool,
    },
    /// adresa servera je neplatná
    S3ZlaAdresa,
    /// trezor alebo súbor tokenov sa nedá prečítať (iný účet Windows, poškodený súbor)
    S3ChybaTokenov,
    S3Kod {
        parovanie: Parovanie,
        poradie: u64,
    },
    S3StavParovania {
        stav: StavParovania,
        poradie: u64,
    },
    /// server nedostupný alebo chyba odpovede (text sa nezobrazuje – môže obsahovať adresu)
    S3ChybaParovania {
        poradie: u64,
    },
    S3Strana {
        filter: Box<FilterPoloziek>,
        strana: Box<StranaPoloziek>,
    },
    S3ChybaStrany {
        filter: Box<FilterPoloziek>,
        odhlasene: bool,
    },
    S3Obrazok {
        id: String,
        plagat: Plagat,
    },
    /// obrázok sa nepodarilo stiahnuť ani dekódovať (karta ostane bez plagátu)
    S3BezObrazka {
        id: String,
    },
    S3Odhlasene,
    /// zdroj je v poriadku; `zapis` – zoznam zdrojov na uloženie do trezora (jadro ho uloží, len kým je pridanie
    /// otvorené – po Späť počas overovania sa zahodí)
    IptvOverene {
        menovka: String,
        stanic: usize,
        zapis: TajnyText,
    },
    IptvChyba(ChybaZdroja),
    IptvStanice {
        menovka: String,
        stanic: usize,
    },
    IptvChybaStanic,
}

/// Text s heslom – `Debug` ho nevypíše.
#[derive(Clone, PartialEq, Eq)]
pub struct TajnyText(pub String);

impl std::fmt::Debug for TajnyText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TajnyText(…)")
    }
}

/// Tvorca klienta S3 pre adresu a úložisko tokenov (sieť alebo skúšobný prenos).
pub type TvorcaS3 = Box<dyn FnMut(&str, Box<dyn UlozenieTokenov + Send>) -> Result<Klient, Chyba> + Send>;
/// Tvorca klienta IPTV.
pub type TvorcaIptv = Box<dyn FnMut() -> lyra_iptv::Klient + Send>;

/// Platforma pri párovaní, ktorú hlási aplikácia vo Windows – **\[H\]** server ju nemusí poznať; pri odmietnutí
/// (400, 422) sa párovanie raz zopakuje s platformou LÝRY ([`lyra_s3::PLATFORMA`]).
pub const PLATFORMA_WINDOWS: &str = "windows";

/// Vykoná úlohy jedného vlákna.
pub struct Vykonavac {
    tajomstva: Tajomstva,
    tvorca_s3: TvorcaS3,
    tvorca_iptv: TvorcaIptv,
    spanok: Box<dyn FnMut(Duration) + Send>,
    /// meno zariadenia pri párovaní (na serveri v zozname zariadení)
    pub meno_zariadenia: String,
    /// platforma pri párovaní
    pub platforma: String,
    s3: Option<Klient>,
}

impl std::fmt::Debug for Vykonavac {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Vykonavac(klient S3 {})", self.s3.is_some())
    }
}

/// Teraz v sekundách od 1. 1. 1970 (overenie certifikátu servera).
fn teraz_s() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Klient S3 cez sieť: `http://` (domáca sieť) alebo `https://` s overením servera autoritami Mozilla (ako KLÍČ).
pub fn klient_s3_cez_siet(adresa: &str, ulozenie: Box<dyn UlozenieTokenov + Send>) -> Result<Klient, Chyba> {
    let (overenie, _) = orchidea_siet::x509::Overenie::mozilla(teraz_s());
    Klient::cez_siet(adresa, Some(Box::new(overenie)), ulozenie)
}

/// Klient IPTV cez sieť (`https://` s autoritami Mozilla).
pub fn klient_iptv_cez_siet() -> lyra_iptv::Klient {
    let (overenie, _) = orchidea_siet::x509::Overenie::mozilla(teraz_s());
    lyra_iptv::Klient::cez_siet(Some(Box::new(overenie)))
}

impl Vykonavac {
    pub fn novy(tajomstva: Tajomstva, tvorca_s3: TvorcaS3, tvorca_iptv: TvorcaIptv) -> Vykonavac {
        Vykonavac {
            tajomstva,
            tvorca_s3,
            tvorca_iptv,
            spanok: Box::new(std::thread::sleep),
            meno_zariadenia: "Orchidea".into(),
            platforma: PLATFORMA_WINDOWS.into(),
            s3: None,
        }
    }

    /// Vykonávač cez sieť.
    pub fn cez_siet(tajomstva: Tajomstva) -> Vykonavac {
        Vykonavac::novy(tajomstva, Box::new(klient_s3_cez_siet), Box::new(klient_iptv_cez_siet))
    }

    /// Iný spánok pri čakaní na párovanie (skúšky: bez čakania).
    pub fn so_spankom(mut self, spanok: Box<dyn FnMut(Duration) + Send>) -> Vykonavac {
        self.spanok = spanok;
        self
    }

    /// Vykoná úlohu – na každú úlohu práve jeden výsledok (jadro podľa toho vie, či ešte niečo beží).
    pub fn vykonaj(&mut self, u: Uloha) -> Vysledok {
        match u {
            Uloha::S3Pripoj { adresa } => {
                let ulozenie = Box::new(TokenyVTrezore::nove(self.tajomstva.clone()));
                let Ok(mut k) = (self.tvorca_s3)(&adresa, ulozenie) else {
                    self.s3 = None;
                    return Vysledok::S3ZlaAdresa;
                };
                k.platforma = self.platforma.clone();
                let sparovane = k.sparovane();
                self.s3 = Some(k);
                match sparovane {
                    Ok(s) => Vysledok::S3Pripojene { sparovane: s },
                    Err(_) => Vysledok::S3ChybaTokenov,
                }
            }
            Uloha::S3ZacniParovanie { poradie } => {
                let meno = self.meno_zariadenia.clone();
                let Some(k) = self.s3.as_mut() else { return Vysledok::S3ChybaParovania { poradie } };
                let mut r = k.parovanie_zacni(&meno);
                // [H] neznáma platforma – raz s platformou LÝRY
                if let Err(Chyba::Server(p)) = &r
                    && matches!(p.stav, 400 | 422)
                    && k.platforma != lyra_s3::PLATFORMA
                {
                    k.platforma = lyra_s3::PLATFORMA.to_string();
                    r = k.parovanie_zacni(&meno);
                }
                match r {
                    Ok(parovanie) => Vysledok::S3Kod { parovanie, poradie },
                    Err(_) => Vysledok::S3ChybaParovania { poradie },
                }
            }
            Uloha::S3CakajParovanie { kod, interval_s, poradie } => {
                (self.spanok)(Duration::from_secs(interval_s.max(1)));
                let Some(k) = self.s3.as_mut() else { return Vysledok::S3ChybaParovania { poradie } };
                match k.parovanie_over(&kod) {
                    Ok(stav) => Vysledok::S3StavParovania { stav, poradie },
                    // výpadok siete otázku len odloží – jadro sa opýta znova
                    Err(Chyba::Siet { .. }) => {
                        Vysledok::S3StavParovania { stav: StavParovania::Caka, poradie }
                    }
                    Err(_) => Vysledok::S3ChybaParovania { poradie },
                }
            }
            Uloha::S3Strana { filter } => {
                let Some(k) = self.s3.as_mut() else {
                    return Vysledok::S3ChybaStrany { filter, odhlasene: false };
                };
                match k.polozky(&filter) {
                    Ok(s) => Vysledok::S3Strana { filter, strana: Box::new(s) },
                    Err(e) => Vysledok::S3ChybaStrany {
                        filter,
                        odhlasene: matches!(e, Chyba::Nesparovane | Chyba::Odhlasene(_)),
                    },
                }
            }
            Uloha::S3Obrazok { ziadost, mierka } => {
                let px = ((ziadost.sirka as f32 * mierka).round() as u32).max(1);
                if let Some(k) = self.s3.as_mut() {
                    for odkaz in std::iter::once(&ziadost.odkaz).chain(&ziadost.zalohy) {
                        if let Ok(o) = k.obrazok(odkaz, Some(px), &[], NAJVIAC_BAJTOV_OBRAZKA)
                            && let Some(p) = plagat_z_bajtov(&o.bajty, px as usize)
                        {
                            return Vysledok::S3Obrazok { id: ziadost.id, plagat: p };
                        }
                    }
                }
                Vysledok::S3BezObrazka { id: ziadost.id }
            }
            Uloha::S3Odhlas => {
                match self.s3.take() {
                    // odhlásenie na serveri (204) a zabudnutie tokenov – aj keď server neodpovie
                    Some(mut k) => {
                        let _ = k.odhlas();
                    }
                    // klient nie je (neplatná adresa) – tokeny len zmazať
                    None => {
                        let _ = TokenyVTrezore::nove(self.tajomstva.clone()).zmaz();
                    }
                }
                Vysledok::S3Odhlasene
            }
            Uloha::IptvOver { zdroj } => self.over_iptv(zdroj),
            Uloha::IptvStanice => self.stanice_iptv(),
        }
    }

    fn over_iptv(&mut self, z: ZadanyZdroj) -> Vysledok {
        let (zdroj, nazov) = match &z {
            ZadanyZdroj::M3u { adresa, nazov } => (Zdroj::m3u(adresa, None), nazov.clone()),
            ZadanyZdroj::Xtream { server, meno, heslo, nazov } => {
                (Zdroj::xtream(server, meno, heslo), nazov.clone())
            }
        };
        let Ok(zdroj) = zdroj else { return Vysledok::IptvChyba(ChybaZdroja::Adresa) };
        let menovka =
            if nazov.trim().is_empty() { predvolena_menovka(&zdroj) } else { nazov.trim().to_string() };
        let mut zoznam = ZoznamZdrojov::default();
        // prvá verzia: jeden zdroj (ďalšie zdroje – správa zdrojov ako na TV, ďalší krok)
        if zoznam.pridaj(&menovka, zdroj).is_err() {
            return Vysledok::IptvChyba(ChybaZdroja::Adresa);
        }
        let zi = zoznam.zdroje[0].clone();
        match (self.tvorca_iptv)().stanice(&zi) {
            Ok(s) => {
                Vysledok::IptvOverene { menovka, stanic: s.stanice.len(), zapis: TajnyText(zoznam.zapis()) }
            }
            Err(lyra_iptv::Chyba::Prihlasenie(_)) => Vysledok::IptvChyba(ChybaZdroja::Prihlasenie),
            Err(lyra_iptv::Chyba::Adresa(_) | lyra_iptv::Chyba::Siet(_) | lyra_iptv::Chyba::Stav(_)) => {
                Vysledok::IptvChyba(ChybaZdroja::Adresa)
            }
            Err(_) => Vysledok::IptvChyba(ChybaZdroja::Zoznam),
        }
    }

    fn stanice_iptv(&mut self) -> Vysledok {
        let Some(z) = nacitaj_zdroj_iptv(&self.tajomstva) else { return Vysledok::IptvChybaStanic };
        match (self.tvorca_iptv)().stanice(&z) {
            Ok(s) => Vysledok::IptvStanice { menovka: z.menovka, stanic: s.stanice.len() },
            Err(_) => Vysledok::IptvChybaStanic,
        }
    }
}

/// Menovka zdroja bez zadaného názvu – meno servera bez prihlasovacích údajov.
fn predvolena_menovka(z: &Zdroj) -> String {
    let t = z.na_zobrazenie();
    let t = t.split_once("://").map_or(t.as_str(), |(_, z)| z);
    let hostitel = t.split(['/', ':', '?']).next().unwrap_or_default();
    if hostitel.is_empty() { "IPTV".into() } else { hostitel.to_string() }
}

/// Prvý uložený zdroj IPTV z trezora.
pub fn nacitaj_zdroj_iptv(t: &Tajomstva) -> Option<ZdrojIptv> {
    let b = t.citaj(SUBOR_ZDROJOV_IPTV).ok()??;
    ZoznamZdrojov::rozober(&b).ok()?.zdroje.into_iter().next()
}

/// Dve pracovné vlákna (S3 a IPTV). Zánikom sa kanály zavrú a vlákna skončia po rozbehnutej úlohe.
pub struct Pracovnik {
    s3: Sender<Uloha>,
    iptv: Sender<Uloha>,
    vysledky: Receiver<Vysledok>,
}

impl std::fmt::Debug for Pracovnik {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pracovnik")
    }
}

impl Pracovnik {
    /// Spustí vlákna; `tvor` vytvorí vykonávač každého vlákna, `zobud` zobudí okno po každom výsledku.
    pub fn spusti(tvor: impl Fn() -> Vykonavac, zobud: Arc<dyn Fn() + Send + Sync>) -> Pracovnik {
        let (tx, vysledky) = mpsc::channel();
        let vlakno = |meno: &str| {
            let (s, r) = mpsc::channel::<Uloha>();
            let mut v = tvor();
            let (tx, zobud) = (tx.clone(), zobud.clone());
            let _ = std::thread::Builder::new().name(meno.into()).spawn(move || {
                while let Ok(u) = r.recv() {
                    if tx.send(v.vykonaj(u)).is_err() {
                        break;
                    }
                    zobud();
                }
            });
            s
        };
        let s3 = vlakno("orchidea-s3");
        let iptv = vlakno("orchidea-iptv");
        Pracovnik { s3, iptv, vysledky }
    }

    pub fn posli(&self, u: Uloha) {
        let _ = if u.je_iptv() { self.iptv.send(u) } else { self.s3.send(u) };
    }

    /// Hotové výsledky (nečaká).
    pub fn vysledky(&self) -> Vec<Vysledok> {
        self.vysledky.try_iter().collect()
    }
}

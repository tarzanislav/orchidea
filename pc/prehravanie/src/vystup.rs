// SPDX-License-Identifier: Apache-2.0
//! Čo potrebuje slučka prehrávača od systému: kam ide zvuk, kam obraz a kto dekóduje. Vo Windows je za tým WASAPI
//! a Direct3D, v skúškach náhrady s vlastným časom.

use orchidea_formaty::pgs::ObrazokPgs;
use orchidea_media::r5::{MeranieZvuku, NastavenieHdmi, PaketVidea, SchopnostiHdmi, ZvukHdmi};
use std::fmt;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChybaZvuku {
    /// Výstup zmizol alebo sa zmenil (odpojené slúchadlá): otvoriť znova z rovnakého miesta.
    ZmenaVystupu,
    /// Výstup drží iný program vo výhradnom režime alebo výhradný režim zakázal používateľ.
    Obsadeny,
    /// Zariadenie tento formát neprijme.
    Format,
    ZiadnyVystup,
    Ina(String),
}

impl fmt::Display for ChybaZvuku {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZmenaVystupu => f.write_str("zmenil sa zvukový výstup"),
            Self::Obsadeny => f.write_str("zvukový výstup používa iný program"),
            Self::Format => f.write_str("zvukový výstup tento formát neprijme"),
            Self::ZiadnyVystup => f.write_str("počítač nemá zapnutý zvukový výstup"),
            Self::Ina(t) => write!(f, "zvukový výstup zlyhal: {t}"),
        }
    }
}

impl std::error::Error for ChybaZvuku {}

/// Otvorený prúd zvuku.
pub trait Prud {
    /// Zapíše čo najviac rámcov od `od_ramca`; vráti ich počet (0 = zásobník je plný).
    fn zapis_hdmi(&mut self, z: &ZvukHdmi, od_ramca: usize) -> Result<usize, ChybaZvuku>;
    /// Začne hrať, čo je v zásobníku. Zápis sám hranie nespustí, aby sa zvuk nerozbehol s príliš malou zásobou.
    fn rozbehni(&mut self) -> Result<(), ChybaZvuku>;
    /// Ako dlho môže vlákno spať, kým treba zvuk doplniť.
    fn cakanie(&self) -> Result<Duration, ChybaZvuku>;
    fn meranie(&self) -> Result<MeranieZvuku, ChybaZvuku>;
    fn pauza(&mut self, zapni: bool) -> Result<(), ChybaZvuku>;
    /// Posun: zahodí nezahraný zvuk, rámce sa rátajú od nuly.
    fn zahod(&mut self) -> Result<(), ChybaZvuku>;
    /// Koľkokrát zariadenie dohralo skôr, ako prišiel ďalší zvuk.
    fn podteceni(&self) -> u32;
    /// 0,0 – 1,0
    fn hlasitost(&mut self, h: f32) -> Result<(), ChybaZvuku>;
}

/// Zvukový výstup systému.
pub trait Zvukovka {
    /// Nájde vybraný alebo predvolený výstup; vráti, čo prijme.
    fn najdi(&mut self) -> Result<SchopnostiHdmi, ChybaZvuku>;
    /// Otvorí naposledy nájdený výstup.
    fn otvor(&mut self, n: &NastavenieHdmi) -> Result<Box<dyn Prud>, ChybaZvuku>;
    /// Používateľ medzitým zvolil iný výstup alebo prvý pripojil.
    fn zmenila_sa(&self) -> bool;
    /// Vybraný výstup (`None` = predvolený). Keď treba prejsť na iný, povie to [`Zvukovka::zmenila_sa`].
    fn vyber(&mut self, _id: Option<String>) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ukazane {
    /// obrazovka ešte neprevzala predošlú snímku, skúsiť pri ďalšej obnove
    Nie,
    Cela,
    /// prekladaný obraz: o polovicu trvania snímky treba ukázať druhé pole
    PrvePole,
}

/// Ako plátno titulkov sedí na obraze filmu.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Ulozenie {
    /// Blu-ray: sedí šírka, film býva orezaný o čierne pásy, plátno titulkov nie.
    #[default]
    Sirka,
    /// Vysielanie: plátno pokrýva presne celý obraz.
    CelyObraz,
    /// DVD: ako Blu-ray, kým má film pôvodnú šírku. Prekódovaný film má iný tvar bodov než plátno.
    Dvd,
}

/// Obrázkové titulky, ktoré majú byť práve v obraze; bez obrázkov sa titulky zmažú.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObrazoveTitulky {
    pub obrazky: Vec<ObrazokPgs>,
    /// rozmer plátna, v ktorom platia súradnice obrázkov
    pub platno: (u32, u32),
    pub ulozenie: Ulozenie,
}

/// Farby ukazovaného obrazu.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Farby {
    #[default]
    Bezne,
    /// prevádza sa na bežnú obrazovku; `jas` = najväčší jas, s akým bol film pripravený, v cd/m²
    Hdr10 { jas: u32 },
    /// HDR z vysielania; tiež sa prevádza na bežnú obrazovku
    Hlg,
}

/// Aký obraz sa práve ukazuje, pre okno Údaje.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ukazovany {
    pub rozmer: (u32, u32),
    pub bitov: u8,
    pub farby: Farby,
    /// ide na obrazovku so zapnutým HDR s týmto najväčším jasom (cd/m²); inak sa HDR prevádza na bežný obraz
    pub na_hdr: Option<u32>,
    /// rozmer bez čiernych pruhov, keď sa orezávajú
    pub orezany: Option<(u32, u32)>,
}

impl fmt::Display for Ukazovany {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} × {}, {} bitov", self.rozmer.0, self.rozmer.1, self.bitov)?;
        match self.farby {
            Farby::Bezne => {}
            Farby::Hdr10 { jas } => write!(f, ", HDR10 ({jas} cd/m²)")?,
            Farby::Hlg => f.write_str(", HLG")?,
        }
        if let Some(jas) = self.na_hdr {
            write!(f, " na HDR obrazovku ({jas} cd/m²)")?;
        }
        self.orezany.map_or(Ok(()), |(s, v)| write!(f, ", bez pruhov {s} × {v}"))
    }
}

/// Kam sa kreslí obraz.
pub trait Platno<S> {
    /// Nakreslí snímku a odovzdá ju obrazovke.
    fn ukaz(&mut self, s: &S) -> Result<Ukazane, String>;
    /// Druhé pole naposledy ukázanej snímky; `Ok(false)` = skúsiť pri ďalšej obnove.
    fn ukaz_druhe_pole(&mut self) -> Result<bool, String> {
        Ok(true)
    }
    /// Naposledy ukázaný obraz.
    fn obraz(&self) -> Option<Ukazovany> {
        None
    }
    /// Obrázky titulkov, ktoré od ďalšej snímky patria do obrazu (prázdne = žiadne).
    fn obrazove_titulky(&mut self, _t: ObrazoveTitulky) {}
    /// Prišlo sa o grafickú kartu a treba [`Platno::obnov`]? Volá sa pri každom kroku, `t` je jeho čas.
    fn zmizla(&mut self, _t: i64) -> bool {
        false
    }
    /// Vytvorí všetko na kreslenie znova; chyba = skúsiť o chvíľu.
    fn obnov(&mut self) -> Result<(), String> {
        Ok(())
    }
}

/// Dekodér videa na vlastnom vlákne; nikdy nezdržiava.
pub trait Dekoder {
    type Snimka;
    /// Prijme ďalší paket?
    fn volno(&self) -> bool;
    /// `len_prechod` = snímka sa nezobrazí, treba ju len ako predlohu pre ďalšie (presný posun).
    fn posli(&mut self, p: PaketVidea, len_prechod: bool);
    fn vezmi(&mut self) -> Option<(u64, Self::Snimka)>;
    /// Čísla paketov, ktorých obraz sa dekódoval, ale ukázať sa nemá, od posledného zavolania. Majú ich súbory po
    /// strihu bez prekódovania; nie sú to vynechané snímky.
    fn skryte(&mut self) -> Vec<u64> {
        Vec::new()
    }
    /// Ďalší paket už nepríde.
    fn koniec(&mut self);
    /// Všetko po [`Dekoder::koniec`] je dekódované a vybrané.
    fn dokoncil(&self) -> bool;
    /// Zahodí rozpracované a začne odznova.
    fn posun(&mut self);
    /// Slučka čaká na prvú snímku: nech ju dekodér zobudí po každom pakete, nie až pri ďalšej obnove obrazovky.
    fn ponahla(&mut self, ano: bool);
    /// Koľko nanosekúnd trvalo dekódovanie a koľko paketov.
    fn praca(&self) -> (u64, u64);
    /// Dekóduje grafická karta?
    fn kartou(&self) -> bool {
        false
    }
    /// Prečo film z grafickej karty prevzal procesor, ak sa to stalo.
    fn karta_zlyhala(&self) -> Option<String> {
        None
    }
    /// Prečo dekódovanie skončilo, ak sa už nedá pokračovať.
    fn zlyhal(&self) -> Option<String>;
}

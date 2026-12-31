//! **Zvuk hudby a rádií v programe:** vyrovnanie hlasitosti, ladenie 432 Hz, zosilnenie nad 100 %, nameraný tón A
//! a údaje pre vizualizér. Jedna úprava hrá celý rad skladieb: pri prechode na ďalšiu sa odovzdá aj s tým, čo ešte drží,
//! preto na spoji nie je medzera ani cvaknutie.
//!
//! - **Vyrovnanie** na −18 LUFS. Skladba má jeden zisk od začiatku do konca: zo značky ReplayGain (celý album rovnaký,
//!   keď hrá za sebou), inak z odhadu, ktorý program urobí pred hraním ([`OvladanieHudby::odhad`]). Len keď nie je ani
//!   ten (rádio), meria sa za behu podľa integrovanej hlasitosti ITU-R BS.1770 a zisk sa posúva tak pomaly, že to
//!   nepočuť; rýchlo stíši len to, čo by bolo naozaj prihlasné.
//! - **432 Hz** robí [`UpravaLyry`] (vokodér, tempo ostáva). Zvuk oneskorí asi o štvrť sekundy; pri zapnutí preto kúsok
//!   hudby zaznie dvakrát, pri vypnutí sa preskočí. Oba zvuky sa prelínajú, nič nepukne.
//! - **Špičky** nad −1 dBTP stlmí vždy posledný [`Obmedzovac`].
//! - Čo je vypnuté, nič nepočíta; keď je vypnuté všetko, vzorky idú ďalej bez zmeny.

use crate::film::{NAJVIAC_ZOSILNIT_DB, nasobok, vahy};
use crate::hlasitost::{MeracHlasitosti, db};
use crate::kanaly::{po_kanaloch, striedavo};
use crate::merac_ladenia::{Istota, MeracLadenia};
use crate::obmedzovac::Obmedzovac;
use crate::spektrum::{Spektrum, Stlpce};
use crate::uprava::{UpravaLyry, VolbyUpravy};
use orchidea_jadro::matematika;
use orchidea_media::znacky::ReplayGain;
use orchidea_media::zvuk::{BlokZvuku, RozlozenieKanalov, UpravaZvuku, VzorkyZvuku};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub const CIEL_LUFS: f64 = -18.0;
pub const STROP_DBTP: f64 = -1.0;
const NAJVIAC_NAHOR_DB: f64 = 12.0;
const NAJVIAC_NADOL_DB: f64 = 24.0;
/// Zisk, kým o skladbe ani rádiu nie je nič známe; dnešná hudba býva o toľko hlasnejšia než cieľ.
const ZACIATOK_DB: f64 = -6.0;
/// Zisk sa mení po takýchto krátkych úsekoch, vnútri rovnomerne.
const USEK_MS: usize = 10;
/// Zapnutie a vypnutie počas hrania; a odhad, ktorý z pomalého disku prišiel až po začiatku skladby.
const PREPNUTIE_DB_S: f64 = 20.0;
const NESKORY_ODHAD_DB_S: f64 = 4.0;

/// Meranie za behu: do [`USADENIE_S`] sa zisk hľadá, potom sa mení, len keď je vedľa aspoň o [`NECITLIVOST_DB`].
const USADENIE_S: f64 = 10.0;
const NECITLIVOST_DB: f64 = 1.0;
const NAHOR_DB_S: [f64; 2] = [0.5, 0.2];
const NADOL_DB_S: [f64; 2] = [2.0, 0.5];
const NAHOR_MERANE_DB: f64 = 6.0;
/// Zosilňuje sa až po toľkých sekundách, tichý úvod ešte nič neznamená.
const NAHOR_PO_S: f64 = 3.0;
/// V tichu medzi skladbami sa zisk nemení.
const TICHO_LUFS: f64 = -50.0;
/// Toto by bolo prihlasné aj v najhlasnejšom mieste skladby.
const NAD_CIEL_LU: f64 = 10.0;
const POISTKA_DB_S: f64 = 12.0;

/// Tón A sa prvý raz ukáže po toľkých sekundách a najneskôr po druhom čase sa meranie skončí.
const TON_S: [f64; 2] = [8.0, 40.0];
/// S istým výsledkom sa skončí skôr.
const TON_ISTY_S: f64 = 20.0;
/// Koľko posledných odhadov sa pamätá; po návrate k hrajúcej skladbe platí jej pôvodný.
const ODHADOV: usize = 8;
const PRELINANIE_MS: usize = 40;
/// Snímok spektra v pamäti: pol sekundy zásobníka, oneskorenie ladenia a rezerva.
const NAJVIAC_SPEKTIER: usize = 64;

/// Čo si človek o zvuku hudby zvolil.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ZvukHudby {
    pub vyrovnat: bool,
    pub ladenie: bool,
}

/// Hlasitosť skladby odhadnutá pred hraním.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Odhad {
    pub lufs: f64,
    /// najvyššia nájdená vzorka, 1,0 = plný rozsah
    pub spicka: f32,
}

/// Zmeria hlasitosť skladby z niekoľkých krátkych miest.
#[derive(Debug, Default)]
pub struct Odhadovac {
    merac: Option<(RozlozenieKanalov, u32, MeracHlasitosti)>,
    spicka: f32,
    striedave: Vec<f32>,
}

impl Odhadovac {
    /// Zvuk z iného miesta: s predošlým nesúvisí.
    pub fn ine_miesto(&mut self) {
        if let Some((.., m)) = &mut self.merac {
            m.zabudni_okno();
        }
    }

    pub fn pridaj(&mut self, blok: &mut BlokZvuku) {
        orchidea_media::zvuk::na_plavajuce(blok);
        let (r, fs) = (blok.rozlozenie, blok.frekvencia);
        let VzorkyZvuku::F32(v) = &blok.vzorky else { return };
        if r.0 == 0 || fs < 1000 {
            return;
        }
        if self.merac.as_ref().is_none_or(|m| (m.0, m.1) != (r, fs)) {
            self.merac = Some((r, fs, MeracHlasitosti::s_vahami(vahy(r), f64::from(fs))));
        }
        striedavo(v, blok.kanalov(), &mut self.striedave);
        self.spicka = self.striedave.iter().fold(self.spicka, |a, x| a.max(x.abs()));
        if let Some((.., m)) = &mut self.merac {
            m.pridaj(&self.striedave);
        }
    }

    /// `None` = na zmeraných miestach je ticho.
    pub fn odhad(&self) -> Option<Odhad> {
        let lufs = self.merac.as_ref()?.2.integrovana()?;
        Some(Odhad { lufs, spicka: self.spicka })
    }
}

#[derive(Debug, Default)]
struct Spolocne {
    /// číslo skladby, ktorú úprava práve dostáva, a či hrá v rámci albumu
    skladba: u64,
    album: bool,
    odhady: Vec<(u64, Odhad)>,
    ton_a: Option<(u64, f32)>,
    spektra: VecDeque<(u64, i64, Stlpce)>,
}

/// Ovládanie bežiacej úpravy z iného vlákna a to, čo úprava o hudbe zistila.
#[derive(Debug)]
pub struct OvladanieHudby {
    vyrovnat: AtomicBool,
    ladenie: AtomicBool,
    vizualizer: AtomicBool,
    zosilnit: AtomicU32,
    /// posledný zisk vyrovnania; od neho začne aj ďalšie rádio
    zisk: AtomicU32,
    spolocne: Mutex<Spolocne>,
}

impl Default for OvladanieHudby {
    fn default() -> Self {
        Self {
            vyrovnat: AtomicBool::new(false),
            ladenie: AtomicBool::new(false),
            vizualizer: AtomicBool::new(false),
            zosilnit: AtomicU32::new(0),
            zisk: AtomicU32::new((ZACIATOK_DB as f32).to_bits()),
            spolocne: Mutex::default(),
        }
    }
}

impl OvladanieHudby {
    fn zamok(&self) -> MutexGuard<'_, Spolocne> {
        self.spolocne.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn nastav(&self, z: ZvukHudby) {
        self.vyrovnat.store(z.vyrovnat, Ordering::Relaxed);
        self.ladenie.store(z.ladenie, Ordering::Relaxed);
    }

    pub fn zosilni(&self, o_db: f32) {
        let z = if o_db.is_finite() { o_db.clamp(0.0, NAJVIAC_ZOSILNIT_DB) } else { 0.0 };
        self.zosilnit.store(z.to_bits(), Ordering::Relaxed);
    }

    /// Kým je zapnutý, počíta sa spektrum.
    pub fn vizualizer(&self, ano: bool) {
        if !ano {
            self.zamok().spektra.clear();
        }
        self.vizualizer.store(ano, Ordering::Relaxed);
    }

    /// Ďalší zvuk už patrí skladbe s týmto číslom. `album` = hrá spolu so susednou skladbou toho istého albumu.
    pub fn zacina(&self, cislo: u64, album: bool) {
        let mut s = self.zamok();
        (s.skladba, s.album) = (cislo, album);
        let stare = s.odhady.len().saturating_sub(ODHADOV);
        s.odhady.drain(..stare);
    }

    pub fn vyrovnava(&self) -> bool {
        self.vyrovnat.load(Ordering::Relaxed)
    }

    pub fn odhad(&self, cislo: u64, o: Odhad) {
        let mut s = self.zamok();
        s.odhady.retain(|x| x.0 != cislo);
        s.odhady.push((cislo, o));
    }

    pub fn ma_odhad(&self, cislo: u64) -> bool {
        self.zamok().odhady.iter().any(|o| o.0 == cislo)
    }

    /// Tón A nameraný v skladbe (Hz); `None`, kým sa meria alebo sa určiť nedá.
    pub fn ton_a(&self, cislo: u64) -> Option<f32> {
        self.zamok().ton_a.filter(|t| t.0 == cislo).map(|t| t.1)
    }

    /// O koľko dB vyrovnanie práve zosilňuje (kladné) alebo stišuje.
    pub fn zisk_db(&self) -> f32 {
        f32::from_bits(self.zisk.load(Ordering::Relaxed))
    }

    /// Stĺpce, ktoré patria k tomu, čo v skladbe práve znie; staršie sa zahodia. `None` = nič nové.
    pub fn stlpce(&self, cislo: u64, poloha_ns: i64) -> Option<Stlpce> {
        let mut s = self.zamok();
        let mut najnovsie = None;
        while let Some(x) = s.spektra.front() {
            if x.0 > cislo || x.0 == cislo && x.1 > poloha_ns {
                break;
            }
            najnovsie = s.spektra.pop_front().map(|x| x.2);
        }
        najnovsie
    }
}

fn ohranic(db: f64, rezerva_db: f64, nahor: f64) -> f64 {
    db.clamp(-NAJVIAC_NADOL_DB, nahor.min(rezerva_db.max(0.0)))
}

/// Zisk vyrovnania jednej skladby alebo rádia.
#[derive(Debug)]
struct Zisk {
    teraz_db: f64,
    zosilnit_db: f64,
    /// zisk na celú skladbu
    pevny_db: Option<f64>,
    /// ako rýchlo sa zisk posúva k pevnému
    rychlost_db_s: f64,
    /// skladba sa začína: jej pevný zisk platí od prvej stotiny sekundy
    prvy: bool,
    merac: Option<MeracHlasitosti>,
    spicka: f32,
    merane_s: f64,
    dorovnava: bool,
    ciel: Option<(f64, f64)>,
}

impl Zisk {
    fn novy(teraz_db: f64) -> Self {
        Self {
            teraz_db,
            zosilnit_db: 0.0,
            pevny_db: None,
            rychlost_db_s: PREPNUTIE_DB_S,
            prvy: true,
            merac: None,
            spicka: 0.0,
            merane_s: 0.0,
            dorovnava: true,
            ciel: None,
        }
    }

    fn skladba(&mut self, pevny_db: Option<f64>) {
        *self = Self { zosilnit_db: self.zosilnit_db, pevny_db, ..Self::novy(self.teraz_db) };
    }

    /// Kam zisk smeruje a o koľko dB za sekundu.
    fn ciel(&self, vyrovnat: bool) -> (f64, f64) {
        match (vyrovnat, self.pevny_db) {
            (false, _) => (0.0, PREPNUTIE_DB_S),
            (true, Some(z)) => (z, if self.prvy { f64::INFINITY } else { self.rychlost_db_s }),
            (true, None) => self.ciel.unwrap_or((self.teraz_db, 0.0)),
        }
    }

    fn zmeraj(&mut self, vzorky: &[f32], vahy: &[f64], fs: u32) {
        let merac = self.merac.get_or_insert_with(|| MeracHlasitosti::s_vahami(vahy.to_vec(), f64::from(fs)));
        merac.pridaj(vzorky);
        self.spicka = vzorky.iter().fold(self.spicka, |a, x| a.max(x.abs()));
        self.merane_s += (vzorky.len() / vahy.len()) as f64 / f64::from(fs);
        let (Some(cela), Some(okamzita)) = (merac.integrovana(), merac.okamzita()) else { return };
        let ciel = ohranic(CIEL_LUFS - cela, STROP_DBTP - db(self.spicka), NAHOR_MERANE_DB);
        let najviac = CIEL_LUFS + NAD_CIEL_LU - okamzita;
        let rozdiel = ciel - self.teraz_db;
        let usadene = usize::from(self.merane_s > USADENIE_S);
        self.dorovnava = usadene == 0 || rozdiel.abs() > if self.dorovnava { 0.2 } else { NECITLIVOST_DB };
        self.ciel = if self.teraz_db > najviac {
            Some((najviac, POISTKA_DB_S))
        } else if !self.dorovnava || okamzita < TICHO_LUFS || rozdiel > 0.0 && self.merane_s < NAHOR_PO_S {
            None
        } else if rozdiel > 0.0 {
            Some((ciel, NAHOR_DB_S[usadene]))
        } else {
            Some((ciel, NADOL_DB_S[usadene]))
        };
    }

    fn uprav(&mut self, vzorky: &mut [f32], kanaly: usize, fs: u32, vyrovnat: bool, zosilnit_db: f64) {
        for kus in vzorky.chunks_mut((fs as usize * USEK_MS / 1000).max(1) * kanaly) {
            let n = kus.len() / kanaly;
            let (ciel, rychlost) = self.ciel(vyrovnat);
            let krok = rychlost * n as f64 / f64::from(fs);
            let g0 = nasobok(self.teraz_db + self.zosilnit_db);
            self.teraz_db += (ciel - self.teraz_db).clamp(-krok, krok);
            (self.prvy, self.zosilnit_db) = (false, zosilnit_db);
            let g1 = nasobok(self.teraz_db + zosilnit_db);
            if (g0, g1) == (1.0, 1.0) {
                continue;
            }
            for (i, ramec) in kus.chunks_exact_mut(kanaly).enumerate() {
                let g = g0 + (g1 - g0) * (i + 1) as f32 / n as f32;
                ramec.iter_mut().for_each(|x| *x *= g);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Druh {
    /// bez zmeny a bez oneskorenia
    Priamo,
    Obmedzene,
    Ladene,
}

/// Posledná časť cesty zvuku; výstup je rovnako dlhý ako vstup a o [`Cesta::oneskorenie`] rámcov neskôr.
#[derive(Debug)]
enum Cesta {
    Priamo,
    Obmedzene(Box<Obmedzovac>),
    Ladene(Box<UpravaLyry>),
}

impl Cesta {
    fn nova(druh: Druh, kanaly: usize, fs: u32) -> Self {
        match druh {
            Druh::Priamo => Self::Priamo,
            Druh::Obmedzene => Self::Obmedzene(Box::new(Obmedzovac::novy(kanaly, f64::from(fs), STROP_DBTP))),
            Druh::Ladene => {
                Self::Ladene(Box::new(UpravaLyry::nova(VolbyUpravy { preladit_432: true, vyrovnat: false })))
            }
        }
    }

    fn druh(&self) -> Druh {
        match self {
            Self::Priamo => Druh::Priamo,
            Self::Obmedzene(_) => Druh::Obmedzene,
            Self::Ladene(_) => Druh::Ladene,
        }
    }

    fn oneskorenie(&self, fs: u32) -> usize {
        match self {
            Self::Priamo => 0,
            Self::Obmedzene(o) => o.oneskorenie(),
            Self::Ladene(_) => UpravaLyry::oneskorenie(fs),
        }
    }

    /// Striedavé vzorky `v` → striedavé `von`.
    fn spracuj(&mut self, v: &[f32], rozlozenie: RozlozenieKanalov, fs: u32, von: &mut Vec<f32>) {
        von.clear();
        match self {
            Self::Priamo => von.extend_from_slice(v),
            Self::Obmedzene(o) => o.spracuj(v, von),
            Self::Ladene(u) => {
                // úprava berie blok ako z dekodéra: celý ľavý kanál, potom celý pravý
                let mut b = BlokZvuku::f32(fs, rozlozenie);
                let k = b.kanalov();
                let mut data = vec![0.0; v.len()];
                po_kanaloch(v, k, &mut data);
                (b.ramcov, b.vzorky) = (v.len() / k, VzorkyZvuku::F32(data));
                u.uprav(&mut b);
                if let VzorkyZvuku::F32(d) = &b.vzorky {
                    striedavo(d, k, von);
                }
            }
        }
    }
}

/// Prechod na inú cestu: najprv sa naplní, potom sa zvuky prelínajú.
#[derive(Debug)]
struct Prechod {
    kam: Cesta,
    /// rámcov, kým nová cesta začne dávať zvuk
    plni_sa: usize,
    prelinane: usize,
}

/// Zvuk, pre ktorý je všetko pripravené.
#[derive(Debug)]
struct Format {
    rozlozenie: RozlozenieKanalov,
    fs: u32,
    kanaly: usize,
    vahy: Vec<f64>,
    cesta: Cesta,
    prechod: Option<Prechod>,
    spektrum: Option<Spektrum>,
    ton: Option<MeracLadenia>,
    ton_ramcov: u64,
}

impl Format {
    fn oneskorenie(&self) -> usize {
        let prelina = self.prechod.as_ref().filter(|p| p.prelinane * 2 > prelinanie(self.fs));
        prelina.map_or(&self.cesta, |p| &p.kam).oneskorenie(self.fs)
    }
}

fn prelinanie(fs: u32) -> usize {
    (fs as usize * PRELINANIE_MS / 1000).max(1)
}

#[derive(Debug)]
pub struct UpravaHudby {
    o: Arc<OvladanieHudby>,
    format: Option<Format>,
    zisk: Zisk,
    skladba: u64,
    vstup: Vec<f32>,
    von: Vec<f32>,
    von2: Vec<f32>,
}

impl UpravaHudby {
    pub fn nova(o: Arc<OvladanieHudby>) -> Self {
        let zacina = if o.vyrovnat.load(Ordering::Relaxed) { f64::from(o.zisk_db()) } else { 0.0 };
        Self {
            o,
            format: None,
            zisk: Zisk::novy(zacina),
            skladba: 0,
            vstup: Vec::new(),
            von: Vec::new(),
            von2: Vec::new(),
        }
    }

    fn chcena(&self) -> Druh {
        let vypnute = !self.o.vyrovnat.load(Ordering::Relaxed)
            && self.zisk.teraz_db == 0.0
            && self.zisk.zosilnit_db == 0.0
            && f32::from_bits(self.o.zosilnit.load(Ordering::Relaxed)) == 0.0;
        match (self.o.ladenie.load(Ordering::Relaxed), vypnute) {
            (true, _) => Druh::Ladene,
            (false, false) => Druh::Obmedzene,
            (false, true) => Druh::Priamo,
        }
    }

    fn zmeraj_ton(&mut self) {
        let Some(f) = self.format.as_mut() else { return };
        let Some(m) = f.ton.as_mut() else { return };
        let sekunda = |ramcov: u64| ramcov / u64::from(f.fs);
        let predtym = sekunda(f.ton_ramcov);
        m.pridaj(&self.vstup);
        f.ton_ramcov += (self.vstup.len() / f.kanaly) as u64;
        let teraz = sekunda(f.ton_ramcov);
        if teraz == predtym || (teraz as f64) < TON_S[0] {
            return;
        }
        let l = m.ladenie().filter(|l| l.istota != Istota::Neurcene);
        self.o.zamok().ton_a = l.map(|l| (self.skladba, (l.a_hz * 10.0).round() as f32 / 10.0));
        let isty = l.is_some_and(|l| l.istota == Istota::Presne);
        if teraz as f64 >= if isty { TON_ISTY_S } else { TON_S[1] } {
            f.ton = None;
        }
    }

    /// Prejde vybranou cestou; pri zmene voľby sa obe cesty prelínajú.
    fn prejdi_cestou(&mut self) {
        let chcena = self.chcena();
        let Some(f) = self.format.as_mut() else { return };
        if f.prechod.is_none() && f.cesta.druh() != chcena {
            let kam = Cesta::nova(chcena, f.kanaly, f.fs);
            let plni_sa = kam.oneskorenie(f.fs);
            f.prechod = Some(Prechod { kam, plni_sa, prelinane: 0 });
        }
        f.cesta.spracuj(&self.vstup, f.rozlozenie, f.fs, &mut self.von);
        let Some(p) = f.prechod.as_mut() else { return };
        p.kam.spracuj(&self.vstup, f.rozlozenie, f.fs, &mut self.von2);
        // medzi 432 Hz a pôvodným zvukom nie je súvislosť, ich výkony sa sčítajú; inak ide o ten istý zvuk
        let nesuvisia = f.cesta.druh() == Druh::Ladene || p.kam.druh() == Druh::Ladene;
        let dlzka = prelinanie(f.fs);
        for (a, b) in self.von.chunks_exact_mut(f.kanaly).zip(self.von2.chunks_exact(f.kanaly)) {
            if p.plni_sa > 0 {
                p.plni_sa -= 1;
                continue;
            }
            p.prelinane = (p.prelinane + 1).min(dlzka);
            let x = p.prelinane as f64 / dlzka as f64;
            let (stara, nova) = if nesuvisia {
                let uhol = x * std::f64::consts::FRAC_PI_2;
                (matematika::cos(uhol) as f32, matematika::sin(uhol) as f32)
            } else {
                (1.0 - x as f32, x as f32)
            };
            a.iter_mut().zip(b).for_each(|(a, b)| *a = *a * stara + b * nova);
        }
        if p.prelinane == dlzka
            && let Some(p) = f.prechod.take()
        {
            f.cesta = p.kam;
        }
    }
}

impl UpravaZvuku for UpravaHudby {
    fn uprav(&mut self, blok: &mut BlokZvuku) {
        let (rozlozenie, fs, pts) = (blok.rozlozenie, blok.frekvencia, blok.pts_ns);
        let VzorkyZvuku::F32(v) = &mut blok.vzorky else { return };
        if rozlozenie.0 == 0 || fs < 1000 || v.is_empty() {
            return;
        }
        let vyrovnat = self.o.vyrovnat.load(Ordering::Relaxed);
        let zosilnit = f64::from(f32::from_bits(self.o.zosilnit.load(Ordering::Relaxed)));
        if self.format.as_ref().is_none_or(|f| f.rozlozenie != rozlozenie || f.fs != fs) {
            let vahy = vahy(rozlozenie);
            let kanaly = vahy.len();
            let cesta = Cesta::nova(self.chcena(), kanaly, fs);
            let ton = self.format.take().map_or(Some(MeracLadenia::novy(kanaly, f64::from(fs))), |f| {
                f.ton.map(|_| MeracLadenia::novy(kanaly, f64::from(fs)))
            });
            self.zisk.merac = None;
            self.format = Some(Format {
                rozlozenie,
                fs,
                kanaly,
                vahy,
                cesta,
                prechod: None,
                spektrum: None,
                ton,
                ton_ramcov: 0,
            });
        }
        let (chcena, vizualizer) = (self.chcena(), self.o.vizualizer.load(Ordering::Relaxed));
        let Some(f) = self.format.as_mut() else { return };
        let k = f.kanaly;
        if !vizualizer {
            f.spektrum = None;
        }
        if chcena == Druh::Priamo
            && f.cesta.druh() == chcena
            && f.prechod.is_none()
            && f.ton.is_none()
            && !vizualizer
        {
            return;
        }
        striedavo(v, k, &mut self.vstup);
        self.zmeraj_ton();
        let Some(f) = self.format.as_mut() else { return };
        if vyrovnat {
            if self.zisk.pevny_db.is_none() {
                let s = self.o.zamok();
                let odhad = s.odhady.iter().find(|o| o.0 == self.skladba).map(|o| o.1);
                drop(s);
                match odhad {
                    Some(o) => {
                        let rezerva = STROP_DBTP - db(o.spicka);
                        self.zisk.pevny_db = Some(ohranic(CIEL_LUFS - o.lufs, rezerva, NAJVIAC_NAHOR_DB));
                        self.zisk.merac = None;
                        if !self.zisk.prvy {
                            self.zisk.rychlost_db_s = NESKORY_ODHAD_DB_S;
                        }
                    }
                    None => self.zisk.zmeraj(&self.vstup, &f.vahy, fs),
                }
            }
            self.o.zisk.store((self.zisk.teraz_db as f32).to_bits(), Ordering::Relaxed);
        }
        self.zisk.uprav(&mut self.vstup, k, fs, vyrovnat, zosilnit);
        if vizualizer {
            let (o, skladba) = (&self.o, self.skladba);
            let s = f.spektrum.get_or_insert_with(|| Spektrum::nove(k, fs));
            s.pridaj(&self.vstup, pts.unwrap_or(0), |cas, h| {
                let mut s = o.zamok();
                if s.spektra.len() >= NAJVIAC_SPEKTIER {
                    s.spektra.pop_front();
                }
                s.spektra.push_back((skladba, cas, h));
            });
        }
        if chcena == Druh::Priamo && f.cesta.druh() == chcena && f.prechod.is_none() {
            return;
        }
        self.prejdi_cestou();
        po_kanaloch(&self.von, k, v);
    }

    /// Posun: zisk aj meranie skladby ostávajú, zo starého miesta nič nezaznie.
    fn prerusenie(&mut self) {
        if let Some(m) = &mut self.zisk.merac {
            m.zabudni_okno();
        }
        let chcena = self.chcena();
        if let Some(f) = &mut self.format {
            (f.cesta, f.prechod, f.spektrum) = (Cesta::nova(chcena, f.kanaly, f.fs), None, None);
        }
        self.o.zamok().spektra.clear();
    }

    /// Volá sa, keď úprava dostane ďalšiu skladbu; jej číslo a album hovorí [`OvladanieHudby::zacina`].
    fn replaygain(&mut self, rg: Option<&ReplayGain>) {
        let (skladba, album) = {
            let s = self.o.zamok();
            (s.skladba, s.album)
        };
        self.skladba = skladba;
        let vyber = |album: bool| {
            let r = rg?;
            let (z, vrchol) = if album { (r.album_db, r.album_vrchol) } else { (r.stopa_db, r.stopa_vrchol) };
            Some((f64::from(z.filter(|z| z.is_finite())?), vrchol))
        };
        self.zisk.skladba(vyber(album).or_else(|| vyber(!album)).map(|(z, vrchol)| {
            let rezerva = vrchol.filter(|v| *v > 0.0).map_or(NAJVIAC_NAHOR_DB, |v| STROP_DBTP - db(v));
            ohranic(z, rezerva, NAJVIAC_NAHOR_DB)
        }));
        if let Some(f) = &mut self.format {
            (f.ton, f.ton_ramcov) = (Some(MeracLadenia::novy(f.kanaly, f64::from(f.fs))), 0);
        }
    }

    fn oneskorenie_ramcov(&self) -> usize {
        self.format.as_ref().map_or(0, Format::oneskorenie)
    }
}

#[cfg(test)]
#[path = "skusky_hudby.rs"]
mod skusky;

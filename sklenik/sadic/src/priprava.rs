//! **H371 – príprava kľúča pred zápisom a obnova spojenia počas zápisu** (čistá logika bez Windows).
//!
//! Zapisovač pripraví kľúč sám, bez Správy diskov a diskpart – nech bolo na ňom čokoľvek (inštalačka Windows 11
//! s GPT alebo MBR, viac oddielov aj bez písmen, isohybrid Linux, Ventoy, ext4 a swap, predchádzajúca ORCHIDEA,
//! nikdy neinicializovaný disk, zväzok alebo disk v stave offline, atribút iba na čítanie). Poradie krokov je
//! vždy rovnaké ([`priprav`]):
//!
//! 1. atribúty disku offline a iba na čítanie sa zrušia (ak to nie je ochrana v samotnom kľúči – tá dá
//!    zrozumiteľnú hlášku [`ChybaKluca::Chraneny`]);
//! 2. všetky zväzky disku – aj bez písmena a aj v stave offline – sa uzamknú a odpoja;
//! 3. rozloženie sa zmaže (tabuľka oddielov MBR aj GPT) a vynuluje sa prvý a posledný 1 MiB (záložná GPT);
//! 4. Windows znovu prečíta disk a rukoväť sa zavrie a otvorí znova (ten istý kľúč podľa [`Identita`]);
//! 5. až potom zápis – pri výpadku spojenia [`zapis_s_obnovou`] počká na návrat toho istého kľúča a pokračuje
//!    od miesta, kde zápis prestal.
//!
//! Windows časti (IOCTL) sú v `windows.rs` za rozhraniami [`Priprava`] a [`Zapis`]; skúšky tu overia poradie,
//! výber zväzkov, zhodu kľúča a opakovanie na napodobeninách.

use crate::disk::Zbernica;
use std::collections::BTreeSet;
use std::fmt;
use std::io;

/// Veľkosť vynulovanej oblasti na začiatku a na konci disku (MBR, GPT a jej záloha na konci).
pub const VYNULUJ: u64 = 1 << 20;

/// Jeden zápis na kľúč – menší kus = presnejšie pokračovanie po výpadku a menšia požiadavka na kľúč naraz.
pub const BLOK: usize = 1 << 20;

/// Najviac obnov spojenia počas jednej práce s kľúčom.
pub const NAJVIAC_OBNOV: u32 = 4;

/// Ako dlho sa čaká na návrat toho istého kľúča po výpadku (ms).
pub const CAKANIE_NA_NAVRAT_MS: u64 = 20_000;

/// Druh chyby Windows pri práci s kľúčom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    /// Kľúč neodpovedá alebo zmizol (zariadenie nie je pripravené, odpojené, zmenené médium …).
    Vypadok,
    /// Kľúč je chránený proti zápisu.
    Chraneny,
    /// Iná chyba.
    Ina,
}

/// Druh chyby podľa kódu Windows (`GetLastError`).
pub fn druh(kod: Option<i32>) -> Druh {
    match kod {
        // ERROR_NOT_READY, ERROR_IO_DEVICE, ERROR_DEVICE_NOT_CONNECTED, ERROR_FILE_NOT_FOUND (rukoväť na zmiznutý
        // disk), ERROR_NO_SUCH_DEVICE, ERROR_DEV_NOT_EXIST, ERROR_MEDIA_CHANGED, ERROR_GEN_FAILURE,
        // ERROR_DEVICE_HARDWARE_ERROR, ERROR_NO_MEDIA_IN_DRIVE, ERROR_DEVICE_REMOVED, ERROR_SEM_TIMEOUT
        Some(21 | 1117 | 1167 | 2 | 433 | 55 | 1110 | 31 | 483 | 1112 | 1617 | 121) => Druh::Vypadok,
        // ERROR_WRITE_PROTECT
        Some(19) => Druh::Chraneny,
        _ => Druh::Ina,
    }
}

/// Totožnosť kľúča – po výpadku alebo opätovnom otvorení musí ísť o ten istý kľúč (číslo disku sa môže zmeniť).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identita {
    pub model: String,
    /// Sériové číslo z popisu zariadenia (môže byť prázdne – napr. niektoré čítačky a virtuálne disky).
    pub seriove: String,
    pub velkost: u64,
    pub zbernica: Zbernica,
}

/// Kandidát pri hľadaní kľúča: číslo disku, totožnosť, je na ňom systém počítača.
pub struct Kandidat {
    pub cislo: u32,
    pub identita: Identita,
    pub systemovy: bool,
}

/// Číslo disku, ktorý je ten istý kľúč: rovnaký model, veľkosť a zbernica; so sériovým číslom aj to musí sedieť,
/// bez neho musí byť zhoda jediná. Systémový disk nikdy.
pub fn najdi(kandidati: &[Kandidat], hladany: &Identita) -> Option<u32> {
    let zhody: Vec<u32> = kandidati
        .iter()
        .filter(|k| !k.systemovy)
        .filter(|k| {
            let i = &k.identita;
            i.model == hladany.model
                && i.velkost == hladany.velkost
                && i.zbernica == hladany.zbernica
                && i.seriove == hladany.seriove
        })
        .map(|k| k.cislo)
        .collect();
    match zhody.as_slice() {
        [c] => Some(*c),
        [c, ..] if !hladany.seriove.is_empty() => Some(*c),
        _ => None,
    }
}

/// Zväzok počítača, ako ho vidí Windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zvazok {
    /// Meno `\\?\Volume{…}` (bez koncovej lomky).
    pub meno: String,
    /// Disky zväzku z rozsahov (`IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS`) alebo z čísla zariadenia
    /// (`IOCTL_STORAGE_GET_DEVICE_NUMBER`); `None` = nedá sa zistiť (napr. zväzok v stave offline).
    pub disky: Option<BTreeSet<u32>>,
    /// Zväzok je v stave offline (`IOCTL_VOLUME_IS_OFFLINE`).
    pub offline: bool,
}

/// Výber zväzkov: (zväzky disku `cislo`, zväzky v stave offline s neznámym diskom – tie treba na chvíľu dať online,
/// zistiť ich disk a cudzie vrátiť do stavu offline).
pub fn vyber_zvazky(zvazky: &[Zvazok], cislo: u32) -> (Vec<String>, Vec<String>) {
    let mut nase = Vec::new();
    let mut nezname = Vec::new();
    for z in zvazky {
        match &z.disky {
            Some(d) if d.contains(&cislo) => nase.push(z.meno.clone()),
            Some(_) => {}
            None if z.offline => nezname.push(z.meno.clone()),
            None => {}
        }
    }
    (nase, nezname)
}

/// Zrozumiteľná chyba pri príprave alebo zápise kľúča – hore ľudský text, technické údaje len v podrobnostiach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChybaKluca {
    /// Kľúč sa odpojil alebo prestal odpovedať a nevrátil sa.
    Odpojil(String),
    /// Kľúč je chránený proti zápisu (prepínač alebo ochrana v kľúči).
    Chraneny(String),
    /// Windows kľúč drží (napr. zamknutý BitLocker alebo program, ktorý z neho číta) a nedá sa pripraviť.
    Drzany(String),
}

// texty na jednom riadku – katalóg prekladov (`texty.rs`, `jadro.kluc.*`) ich hľadá v zdrojoch doslovne
#[rustfmt::skip]
const ODPOJIL: &str = "Kľúč sa počas zápisu odpojil od počítača alebo prestal odpovedať – zasuňte ho priamo do PC (zadný port, bez rozbočovača) alebo použite iný kľúč a zapíšte ho znova (podrobnosti: ";
#[rustfmt::skip]
const CHRANENY: &str = "Kľúč je chránený proti zápisu – posuňte prepínač ochrany na karte alebo kľúči, alebo použite iný kľúč; nič sa nezapísalo (podrobnosti: ";
#[rustfmt::skip]
const DRZANY: &str = "Kľúč sa nedá pripraviť – Windows ho drží (napr. zamknutý BitLocker alebo otvorené okno či program s kľúčom); zatvorte ich, vytiahnite a znova zasuňte kľúč a zapíšte ho znova (podrobnosti: ";

impl fmt::Display for ChybaKluca {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (zaciatok, p) = match self {
            ChybaKluca::Odpojil(p) => (ODPOJIL, p),
            ChybaKluca::Chraneny(p) => (CHRANENY, p),
            ChybaKluca::Drzany(p) => (DRZANY, p),
        };
        write!(f, "{zaciatok}{p})")
    }
}

impl std::error::Error for ChybaKluca {}

impl ChybaKluca {
    pub fn do_io(self) -> io::Error {
        io::Error::other(self)
    }
}

/// Je to [`ChybaKluca`] (zrozumiteľná hláška – bez dodatku „spustite ako správca“)?
pub fn je_chyba_kluca(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|x| x.is::<ChybaKluca>())
}

/// Podrobnosti chyby Windows pre hlášku: text systému, kód a miesto.
pub fn podrobnosti(e: &io::Error, krok: &str) -> String {
    match e.raw_os_error() {
        Some(k) => format!("{krok}: chyba Windows {k} – {e}"),
        None => format!("{krok}: {e}"),
    }
}

/// Operácie prípravy kľúča (Windows: `Disk`; skúška: napodobenina).
pub trait Priprava {
    /// Zruší atribúty disku offline a iba na čítanie (ak sú nastavené).
    fn zrus_atributy(&mut self) -> io::Result<()>;
    /// Dá sa na disk zapisovať? (`IOCTL_DISK_IS_WRITABLE`)
    fn zapisovatelny(&mut self) -> io::Result<()>;
    /// Uzamkne a odpojí všetky zväzky disku (aj bez písmena a aj v stave offline).
    fn odpoj_zvazky(&mut self) -> io::Result<()>;
    /// Zmaže rozloženie (tabuľku oddielov) – chyby sa len zaznamenajú, rozhoduje vynulovanie.
    fn zmaz_rozlozenie(&mut self);
    /// Zapíše nuly od posunu.
    fn vynuluj(&mut self, posun: u64, dlzka: u64) -> io::Result<()>;
    /// Povie Windows, aby disk znovu vyhodnotil, a počká, kým zmiznú jeho zväzky.
    fn ohlas_a_pockaj(&mut self);
    /// Zavrie rukoväť aj zámky a otvorí ten istý kľúč znova.
    fn otvor_znova(&mut self) -> io::Result<()>;
    fn velkost(&self) -> u64;
    fn sektor(&self) -> u32;
}

/// Pripraví kľúč na zápis obrazu – vždy rovnaké poradie (pozri popis modulu).
pub fn priprav(k: &mut impl Priprava) -> io::Result<()> {
    // atribúty a kontrola zápisu: rozhoduje len ochrana proti zápisu (iné chyby – napr. čítačka, ktorá dotaz
    // nepozná – nezastavia prípravu; zápis nulami nižšie by ochranu aj tak zistil)
    for (r, krok) in [(k.zrus_atributy(), "atribúty disku"), (k.zapisovatelny(), "kontrola zápisu")] {
        if let Err(e) = r
            && (je_chyba_kluca(&e) || druh(e.raw_os_error()) == Druh::Chraneny)
        {
            return Err(preloz_chybu(e, krok));
        }
    }
    k.odpoj_zvazky()?;
    k.zmaz_rozlozenie();
    let (zac, kon) = oblasti_vynulovania(k.velkost(), k.sektor());
    for (posun, dlzka) in [zac, kon] {
        if dlzka > 0 {
            k.vynuluj(posun, dlzka).map_err(|e| preloz_chybu(e, "vynulovanie rozloženia"))?;
        }
    }
    k.ohlas_a_pockaj();
    k.otvor_znova()
}

/// Chyba ochrany proti zápisu → [`ChybaKluca::Chraneny`]; ostatné ostanú (výpadok rieši zápis s obnovou).
fn preloz_chybu(e: io::Error, krok: &str) -> io::Error {
    if je_chyba_kluca(&e) {
        return e;
    }
    match druh(e.raw_os_error()) {
        Druh::Chraneny => ChybaKluca::Chraneny(podrobnosti(&e, krok)).do_io(),
        _ => io::Error::new(e.kind(), format!("{krok}: {e}")),
    }
}

/// Oblasti na vynulovanie: prvý a posledný [`VYNULUJ`] (zarovnané na sektor; malý disk celý raz).
pub fn oblasti_vynulovania(velkost: u64, sektor: u32) -> ((u64, u64), (u64, u64)) {
    let s = u64::from(sektor.max(512));
    let velkost = velkost / s * s;
    if velkost <= 2 * VYNULUJ {
        return ((0, velkost), (0, 0));
    }
    ((0, VYNULUJ), (velkost - VYNULUJ, VYNULUJ))
}

/// Zápis jedného bloku a obnova spojenia (Windows: `Disk`; skúška: napodobenina).
pub trait Zapis {
    /// Zapíše `n` bajtov z vnútorného buffera (od `od`) na posun `posun` na kľúči.
    fn zapis_raz(&mut self, posun: u64, od: usize, n: usize) -> io::Result<()>;
    /// Po výpadku: zavrie všetko, počká na návrat toho istého kľúča, znova ho otvorí a uzamkne.
    fn obnov(&mut self) -> io::Result<()>;
    /// Počítadlo obnov (spoločné pre celú prácu s kľúčom).
    fn obnovy(&mut self) -> &mut u32;
}

/// Zapíše `n` bajtov buffera na `posun` po blokoch [`BLOK`]; pri výpadku obnoví spojenie a pokračuje od bloku,
/// ktorý zlyhal (najviac [`NAJVIAC_OBNOV`] obnov spolu). Chránený kľúč → [`ChybaKluca::Chraneny`].
pub fn zapis_s_obnovou(z: &mut impl Zapis, posun: u64, n: usize) -> io::Result<()> {
    let mut od = 0;
    while od < n {
        let kus = BLOK.min(n - od);
        match z.zapis_raz(posun + od as u64, od, kus) {
            Ok(()) => od += kus,
            Err(e) => {
                let kde = format!("zápis na {} MiB od začiatku disku", (posun + od as u64) >> 20);
                match druh(e.raw_os_error()) {
                    Druh::Vypadok => obnov_alebo_chyba(z, &e, &kde)?,
                    Druh::Chraneny => return Err(ChybaKluca::Chraneny(podrobnosti(&e, &kde)).do_io()),
                    Druh::Ina => return Err(e),
                }
            }
        }
    }
    Ok(())
}

/// Po výpadku jedna obnova spojenia; priveľa obnov alebo kľúč sa nevrátil → [`ChybaKluca::Odpojil`].
pub fn obnov_alebo_chyba(z: &mut impl Zapis, e: &io::Error, kde: &str) -> io::Result<()> {
    let pocet = z.obnovy();
    *pocet += 1;
    if *pocet > NAJVIAC_OBNOV {
        return Err(
            ChybaKluca::Odpojil(format!("{}; obnov spojenia: {NAJVIAC_OBNOV}", podrobnosti(e, kde))).do_io()
        );
    }
    z.obnov().map_err(|e2| {
        if je_chyba_kluca(&e2) {
            e2
        } else {
            ChybaKluca::Odpojil(format!("{}; kľúč sa nevrátil: {e2}", podrobnosti(e, kde))).do_io()
        }
    })
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn id(model: &str, seriove: &str, velkost: u64) -> Identita {
        Identita { model: model.into(), seriove: seriove.into(), velkost, zbernica: Zbernica::Usb }
    }

    fn kand(cislo: u32, identita: Identita, systemovy: bool) -> Kandidat {
        Kandidat { cislo, identita, systemovy }
    }

    #[test]
    fn druh_chyby() {
        assert_eq!(druh(Some(21)), Druh::Vypadok, "ERROR_NOT_READY – chyba vlastníka 22. 12.");
        assert_eq!(druh(Some(1167)), Druh::Vypadok);
        assert_eq!(druh(Some(2)), Druh::Vypadok);
        assert_eq!(druh(Some(19)), Druh::Chraneny);
        assert_eq!(druh(Some(5)), Druh::Ina, "prístup odmietnutý nie je výpadok");
        assert_eq!(druh(None), Druh::Ina);
    }

    #[test]
    fn ten_isty_kluc() {
        let sandisk = id("SanDisk 3.2Gen1", "0401abc", 61_530_000_000);
        // číslo disku sa po návrate zmenilo (2 → 3); systémový disk s rovnakým popisom nikdy
        let k = vec![
            kand(0, id("NVMe disk", "x", 512_000_000_000), true),
            kand(3, sandisk.clone(), false),
            kand(4, id("SanDisk 3.2Gen1", "0401xyz", 61_530_000_000), false),
        ];
        assert_eq!(najdi(&k, &sandisk), Some(3));
        let ina_velkost = id("SanDisk 3.2Gen1", "0401abc", 31_000_000_000);
        assert_eq!(najdi(&k, &ina_velkost), None);
        let sys = vec![kand(0, sandisk.clone(), true)];
        assert_eq!(najdi(&sys, &sandisk), None, "systémový disk nikdy");
        // bez sériového čísla: len jediná zhoda
        let bez = id("Msft Virtual Disk", "", 600 << 20);
        assert_eq!(najdi(&[kand(5, bez.clone(), false)], &bez), Some(5));
        assert_eq!(najdi(&[kand(5, bez.clone(), false), kand(6, bez.clone(), false)], &bez), None);
    }

    #[test]
    fn vyber_zvazkov_aj_bez_pismena_a_offline() {
        let z = |meno: &str, disky: Option<&[u32]>, offline: bool| Zvazok {
            meno: meno.into(),
            disky: disky.map(|d| d.iter().copied().collect()),
            offline,
        };
        let zvazky = vec![
            z(r"\\?\Volume{c}", Some(&[0]), false),   // systémový C:
            z(r"\\?\Volume{efi}", Some(&[2]), false), // EFI bez písmena na kľúči
            z(r"\\?\Volume{ntfs}", Some(&[2]), false),
            z(r"\\?\Volume{off}", None, true), // offline – disk sa nedá zistiť
            z(r"\\?\Volume{cd}", None, false), // mechanika bez média
            z(r"\\?\Volume{span}", Some(&[1, 2]), false), // zväzok cez dva disky
        ];
        let (nase, nezname) = vyber_zvazky(&zvazky, 2);
        assert_eq!(nase, vec![r"\\?\Volume{efi}", r"\\?\Volume{ntfs}", r"\\?\Volume{span}"]);
        assert_eq!(nezname, vec![r"\\?\Volume{off}"]);
    }

    #[test]
    fn oblasti() {
        let gb = 61_530_000_000u64;
        let ((z0, z1), (k0, k1)) = oblasti_vynulovania(gb, 512);
        assert_eq!((z0, z1), (0, VYNULUJ));
        assert_eq!(k1, VYNULUJ);
        assert_eq!((k0 + k1) % 512, 0);
        assert!(k0 + k1 <= gb);
        assert_eq!(oblasti_vynulovania(1 << 20, 512), ((0, 1 << 20), (0, 0)), "malý disk celý raz");
        let ((_, _), (k0, _)) = oblasti_vynulovania(gb, 4096);
        assert_eq!(k0 % 4096, 0);
    }

    /// Napodobenina kľúča: záznam krokov, chyby na želanie.
    #[derive(Default)]
    struct Napodobenina {
        kroky: Vec<String>,
        chraneny: bool,
        vypadky: Vec<u64>,
        vrati_sa: bool,
        obnov: u32,
        zapisane: Vec<(u64, usize)>,
    }

    impl Priprava for Napodobenina {
        fn zrus_atributy(&mut self) -> io::Result<()> {
            self.kroky.push("atribúty".into());
            Ok(())
        }
        fn zapisovatelny(&mut self) -> io::Result<()> {
            self.kroky.push("zapisovateľný".into());
            if self.chraneny { Err(io::Error::from_raw_os_error(19)) } else { Ok(()) }
        }
        fn odpoj_zvazky(&mut self) -> io::Result<()> {
            self.kroky.push("zväzky".into());
            Ok(())
        }
        fn zmaz_rozlozenie(&mut self) {
            self.kroky.push("rozloženie".into());
        }
        fn vynuluj(&mut self, posun: u64, dlzka: u64) -> io::Result<()> {
            self.kroky.push(format!("nuly {posun}+{dlzka}"));
            Ok(())
        }
        fn ohlas_a_pockaj(&mut self) {
            self.kroky.push("ohlás".into());
        }
        fn otvor_znova(&mut self) -> io::Result<()> {
            self.kroky.push("znova".into());
            Ok(())
        }
        fn velkost(&self) -> u64 {
            8 << 20
        }
        fn sektor(&self) -> u32 {
            512
        }
    }

    impl Zapis for Napodobenina {
        fn zapis_raz(&mut self, posun: u64, _od: usize, n: usize) -> io::Result<()> {
            if let Some(i) = self.vypadky.iter().position(|&p| p == posun) {
                self.vypadky.remove(i);
                return Err(io::Error::from_raw_os_error(21));
            }
            self.zapisane.push((posun, n));
            Ok(())
        }
        fn obnov(&mut self) -> io::Result<()> {
            self.kroky.push("obnova".into());
            if self.vrati_sa { Ok(()) } else { Err(io::Error::from_raw_os_error(2)) }
        }
        fn obnovy(&mut self) -> &mut u32 {
            &mut self.obnov
        }
    }

    #[test]
    fn poradie_pripravy() {
        let mut k = Napodobenina::default();
        priprav(&mut k).unwrap();
        let mb = 1u64 << 20;
        assert_eq!(
            k.kroky,
            vec![
                "atribúty".to_string(),
                "zapisovateľný".into(),
                "zväzky".into(),
                "rozloženie".into(),
                "nuly 0+1048576".into(),
                format!("nuly {}+1048576", 8 * mb - mb),
                "ohlás".into(),
                "znova".into(),
            ]
        );
    }

    #[test]
    fn chraneny_kluc_jasna_hlaska_a_nic_sa_nezmaze() {
        let mut k = Napodobenina { chraneny: true, ..Default::default() };
        let e = priprav(&mut k).unwrap_err();
        assert!(je_chyba_kluca(&e));
        let t = e.to_string();
        assert!(t.starts_with("Kľúč je chránený proti zápisu"), "{t}");
        assert!(t.contains("chyba Windows 19"), "kód len v podrobnostiach: {t}");
        assert!(!k.kroky.iter().any(|s| s == "rozloženie"), "chránený kľúč – nič sa nemení");
    }

    #[test]
    fn vypadok_pokracuje_od_bloku_ktory_zlyhal() {
        let mb = BLOK as u64;
        let mut k = Napodobenina { vypadky: vec![0, 2 * mb], vrati_sa: true, ..Default::default() };
        zapis_s_obnovou(&mut k, 0, 4 * BLOK).unwrap();
        assert_eq!(k.zapisane, vec![(0, BLOK), (mb, BLOK), (2 * mb, BLOK), (3 * mb, BLOK)]);
        assert_eq!(k.obnov, 2);
        // posledný kus kratší ako blok
        let mut k = Napodobenina::default();
        zapis_s_obnovou(&mut k, 4096, BLOK + 512).unwrap();
        assert_eq!(k.zapisane, vec![(4096, BLOK), (4096 + mb, 512)]);
    }

    #[test]
    fn kluc_sa_nevratil_jasna_hlaska() {
        let mut k = Napodobenina { vypadky: vec![0], vrati_sa: false, ..Default::default() };
        let e = zapis_s_obnovou(&mut k, 0, BLOK).unwrap_err();
        let t = e.to_string();
        assert!(t.starts_with("Kľúč sa počas zápisu odpojil od počítača"), "{t}");
        assert!(t.contains("chyba Windows 21") && t.contains("na 0 MiB"), "{t}");
    }

    #[test]
    fn najviac_obnov() {
        let mut k = Napodobenina { vypadky: vec![0; 10], vrati_sa: true, ..Default::default() };
        let e = zapis_s_obnovou(&mut k, 0, BLOK).unwrap_err();
        assert!(je_chyba_kluca(&e));
        assert_eq!(k.obnov, NAJVIAC_OBNOV + 1);
        assert_eq!(k.kroky.iter().filter(|s| *s == "obnova").count(), NAJVIAC_OBNOV as usize);
    }

    #[test]
    fn ina_chyba_sa_neopakuje() {
        struct Zle(u32);
        impl Zapis for Zle {
            fn zapis_raz(&mut self, _: u64, _: usize, _: usize) -> io::Result<()> {
                Err(io::Error::from_raw_os_error(87))
            }
            fn obnov(&mut self) -> io::Result<()> {
                unreachable!()
            }
            fn obnovy(&mut self) -> &mut u32 {
                &mut self.0
            }
        }
        let e = zapis_s_obnovou(&mut Zle(0), 0, BLOK).unwrap_err();
        assert_eq!(e.raw_os_error(), Some(87));
    }
}

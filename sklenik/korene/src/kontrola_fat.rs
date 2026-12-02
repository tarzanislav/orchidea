//! Kontrola súborového systému FAT len čítaním (Microsoft fatgen103, „FAT: General Overview of On-Disk Format“,
//! verzia 1.03): typ FAT podľa počtu klastrov, značky čistého odpojenia a chýb (záznam 1 tabuľky FAT, bajt stavu
//! v zavádzacom sektore – Linux ho nastavuje pri pripojení na zápis), zhoda kópií tabuľky FAT, odkazy mimo
//! rozsahu klastrov a klastre označené ako chybné.
//!
//! Dôvod (1. 12. 2026, vlastník 22:31): Windows po vypnutí krabičky počas hybridu ponúkol „Skenovať a opraviť“
//! kartu – vlastník chce kontrolu všetkých kariet na diaľku. KLÍČ ju robí pri každom štarte, výsledok ide zberaču.
//! [`skontroluj`] nič nezapisuje; [`oprav_znacky`] zmaže len značku nečistého odpojenia, a to iba vtedy, keď je
//! tabuľka FAT overená ako bez chýb (vlastník 1. 12. 23:53: „aby sa karty, ak sú tam chyby, opravili na samotných
//! krabičkách“ – krok 1). Krok 2 – úplná kontrola podľa stromu priečinkov a oprava reťazí, stratených klastrov
//! a kópií FAT – je [`crate::oprava_fat`]; KLÍČ od 2. 12. 2026 opravuje len cez [`crate::oprava_fat::oprav`]
//! (značku zmaže tiež, keď je súborový systém bez chýb).

use std::io::{self, Read, Seek, SeekFrom, Write};

/// Najväčšia tabuľka FAT, ktorá sa ešte celá prečíta (väčšie – len zavádzací sektor a značky).
pub const NAJVIAC_FAT_B: u64 = 64 << 20;

/// Výsledok kontroly jedného oddielu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vysledok {
    /// „FAT12“, „FAT16“ alebo „FAT32“ (podľa počtu klastrov, fatgen103 s. 14).
    pub typ: &'static str,
    /// Bajt stavu v zavádzacom sektore má bit 0 (nečisto odpojený – Linux `FAT_STATE_DIRTY`, Windows NT).
    pub stav_necisty: bool,
    /// Záznam 1 tabuľky FAT: bit „čisté odpojenie“ je 0 (FAT16 0x8000, FAT32 0x0800_0000; FAT12 ho nemá).
    pub fat_necisty: bool,
    /// Záznam 1 tabuľky FAT: bit „bez chýb disku“ je 0 (FAT16 0x4000, FAT32 0x0400_0000).
    pub fat_chyby_disku: bool,
    /// Kópie tabuľky FAT (od záznamu 2): `Some(0)` zhodné, `Some(n)` líšia sa v n bajtoch, `None` nekontrolované
    /// (jedna kópia, zrkadlenie vypnuté alebo tabuľka nad [`NAJVIAC_FAT_B`]).
    pub kopie_rozdiel: Option<u64>,
    /// Záznamy, ktoré ukazujú mimo klastrov oddielu (ani voľný, ani koniec reťazca, ani chybný klaster).
    pub chybnych_odkazov: u64,
    /// Klastre označené ako chybné (0xFF7 / 0xFFF7 / 0x0FFF_FFF7).
    pub chybnych_klastrov: u64,
    /// Voľné klastre podľa tabuľky FAT (ak sa čítala).
    pub volnych: Option<u64>,
    /// Bajtov na klaster.
    pub klaster_b: u64,
    /// Voľné klastre podľa FSInfo (FAT32; len údaj – smie byť neaktuálny, fatgen103 s. 22).
    pub fsinfo_volnych: Option<u32>,
}

impl Vysledok {
    /// Skutočná chyba súborového systému (nie len značka odpojenia).
    pub fn chyba(&self) -> bool {
        self.kopie_rozdiel.is_some_and(|n| n > 0) || self.chybnych_odkazov > 0
    }
    /// Značka nečistého odpojenia (v bajte stavu alebo v tabuľke FAT).
    pub fn necisty(&self) -> bool {
        self.stav_necisty || self.fat_necisty
    }
}

pub(crate) fn u16_le(b: &[u8], i: usize) -> u64 {
    u64::from(u16::from_le_bytes([b[i], b[i + 1]]))
}
pub(crate) fn u32_le(b: &[u8], i: usize) -> u64 {
    u64::from(u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]))
}

/// Rozloženie oddielu FAT podľa bloku parametrov v zavádzacom sektore (BPB, fatgen103 s. 7–14). Posuny sú
/// v bajtoch od začiatku oddielu. Spoločné pre kontrolu len čítaním a úplnú kontrolu s opravou
/// ([`crate::oprava_fat`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Geometria {
    /// „FAT12“, „FAT16“ alebo „FAT32“ (podľa počtu klastrov).
    pub typ: &'static str,
    /// Bitov na záznam tabuľky FAT: 12, 16 alebo 32 (z nich platných 28).
    pub sirka: u32,
    /// Bajtov na sektor.
    pub bajtov: u64,
    pub na_klaster: u64,
    pub vyhradene: u64,
    /// Počet kópií tabuľky FAT.
    pub kopii: u64,
    pub fat_sektorov: u64,
    /// Záznamov pevného koreňového priečinka (FAT12/16; FAT32 0).
    pub koren_zaznamov: u64,
    /// Klastrov dátovej oblasti (platné čísla klastrov 2 až `klastrov + 1`).
    pub klastrov: u64,
    /// Prvý sektor dátovej oblasti.
    pub data_od: u64,
    /// FAT32: ExtFlags bit 7 = 0 – všetky kópie FAT sa zrkadlia (FAT12/16 vždy).
    pub zrkadlenie: bool,
    /// FAT32: prvý klaster koreňového priečinka (BPB_RootClus).
    pub koren_klaster: u64,
    /// FAT32: sektor FSInfo (BPB_FSInfo), 0 = nie je.
    pub fsinfo: u64,
    /// Blok parametrov má tvar FAT32 (BPB_FATSz16 = 0 a BPB_RootEntCnt = 0) – podľa toho rozhoduje jadro Linux.
    pub bpb_fat32: bool,
}

impl Geometria {
    /// Prečíta blok parametrov zo zavádzacieho sektora; chyba = nie je to platný oddiel FAT.
    pub fn zo_sektora(bs: &[u8; 512]) -> io::Result<Geometria> {
        let zle = |t: &str| io::Error::new(io::ErrorKind::InvalidData, t.to_string());
        if bs[510..512] != [0x55, 0xAA] {
            return Err(zle("zavádzací sektor bez podpisu 0x55AA"));
        }
        let bajtov = u16_le(bs, 11);
        let na_klaster = u64::from(bs[13]);
        let vyhradene = u16_le(bs, 14);
        let kopii = u64::from(bs[16]);
        let koren_zaznamov = u16_le(bs, 17);
        let spolu16 = u16_le(bs, 19);
        let fat16_sektorov = u16_le(bs, 22);
        let spolu32 = u32_le(bs, 32);
        if !matches!(bajtov, 512 | 1024 | 2048 | 4096) || na_klaster == 0 || !na_klaster.is_power_of_two() {
            return Err(zle("neplatný blok parametrov (BPB)"));
        }
        if kopii == 0 || vyhradene == 0 {
            return Err(zle("neplatný blok parametrov (počet FAT alebo vyhradených sektorov)"));
        }
        let fat_sektorov = if fat16_sektorov != 0 { fat16_sektorov } else { u32_le(bs, 36) };
        let sektorov = if spolu16 != 0 { spolu16 } else { spolu32 };
        let koren_sektorov = (koren_zaznamov * 32).div_ceil(bajtov);
        let data_od = vyhradene + kopii * fat_sektorov + koren_sektorov;
        if fat_sektorov == 0 || sektorov <= data_od {
            return Err(zle("neplatný blok parametrov (veľkosť FAT alebo oddielu)"));
        }
        let klastrov = (sektorov - data_od) / na_klaster;
        // fatgen103 s. 14: typ určuje len počet klastrov
        let (typ, sirka) = match klastrov {
            0..4085 => ("FAT12", 12u32),
            4085..65525 => ("FAT16", 16),
            _ => ("FAT32", 32),
        };
        Ok(Geometria {
            typ,
            sirka,
            bajtov,
            na_klaster,
            vyhradene,
            kopii,
            fat_sektorov,
            koren_zaznamov,
            klastrov,
            data_od,
            zrkadlenie: sirka != 32 || u16_le(bs, 40) & 0x80 == 0,
            koren_klaster: if sirka == 32 { u32_le(bs, 44) & 0x0FFF_FFFF } else { 0 },
            fsinfo: if sirka == 32 { u16_le(bs, 48) } else { 0 },
            bpb_fat32: fat16_sektorov == 0 && koren_zaznamov == 0,
        })
    }
    /// Bajtov na klaster.
    pub fn klaster_b(&self) -> u64 {
        self.na_klaster * self.bajtov
    }
    /// Bajtov jednej tabuľky FAT.
    pub fn fat_b(&self) -> u64 {
        self.fat_sektorov * self.bajtov
    }
    /// Začiatok `k`-tej kópie tabuľky FAT (od 0).
    pub fn fat_od(&self, k: u64) -> u64 {
        (self.vyhradene + k * self.fat_sektorov) * self.bajtov
    }
    /// Začiatok pevného koreňového priečinka (FAT12/16).
    pub fn koren_od(&self) -> u64 {
        self.fat_od(self.kopii)
    }
    /// Začiatok klastra `k` (k ≥ 2).
    pub fn klaster_od(&self, k: u64) -> u64 {
        self.data_od * self.bajtov + (k - 2) * self.klaster_b()
    }
    /// Je `k` číslo klastra dátovej oblasti?
    pub fn platny(&self, k: u64) -> bool {
        (2..self.klastrov + 2).contains(&k)
    }
    /// Hodnota „chybný klaster“ (fatgen103 s. 16).
    pub fn chybny(&self) -> u64 {
        match self.sirka {
            12 => 0xFF7,
            16 => 0xFFF7,
            _ => 0x0FFF_FFF7,
        }
    }
    /// Najmenšia hodnota „koniec reťaze“ (EOC).
    pub fn koniec_od(&self) -> u64 {
        self.chybny() + 1
    }
    /// Hodnota konca reťaze, ktorá sa zapisuje.
    pub fn koniec(&self) -> u64 {
        self.chybny() + 8
    }
    /// Posun bajtu stavu (BS_Reserved1) v zavádzacom sektore: FAT32 0x41, FAT12/16 0x25.
    pub fn stav_bajt(&self) -> usize {
        if self.sirka == 32 { 0x41 } else { 0x25 }
    }
    /// Bajtov na začiatku tabuľky FAT pred záznamom 2 (záznamy 0 a 1 – médium a značky).
    pub fn od_zaznamu_2(&self) -> usize {
        match self.sirka {
            12 => 3,
            16 => 4,
            _ => 8,
        }
    }
    /// Záznamov, ktoré tabuľka FAT naozaj má (najviac `klastrov + 2`).
    pub fn zaznamov(&self) -> u64 {
        (self.fat_b() * 8 / u64::from(self.sirka)).min(self.klastrov + 2)
    }
}

/// Záznam `i` tabuľky FAT `fat` so šírkou `sirka` (FAT32: len dolných 28 bitov, fatgen103 s. 16).
pub(crate) fn zaznam_fat(sirka: u32, fat: &[u8], i: u64) -> u64 {
    match sirka {
        12 => {
            let o = (i + i / 2) as usize;
            let v = u16_le(fat, o);
            if i.is_multiple_of(2) { v & 0xFFF } else { v >> 4 }
        }
        16 => u16_le(fat, (i * 2) as usize),
        _ => u32_le(fat, (i * 4) as usize) & 0x0FFF_FFFF,
    }
}

/// Zapíše záznam `i` tabuľky FAT; FAT12 zachová susedný polbajt, FAT32 horné 4 bity (fatgen103 s. 16: „pri
/// zápise sa musia zachovať“).
pub(crate) fn nastav_fat(sirka: u32, fat: &mut [u8], i: u64, v: u64) {
    match sirka {
        12 => {
            let o = (i + i / 2) as usize;
            let v = (v & 0xFFF) as u16;
            if i.is_multiple_of(2) {
                fat[o] = v as u8;
                fat[o + 1] = (fat[o + 1] & 0xF0) | (v >> 8) as u8;
            } else {
                fat[o] = (fat[o] & 0x0F) | ((v & 0x0F) << 4) as u8;
                fat[o + 1] = (v >> 4) as u8;
            }
        }
        16 => fat[(i * 2) as usize..(i * 2) as usize + 2].copy_from_slice(&(v as u16).to_le_bytes()),
        _ => {
            let o = (i * 4) as usize;
            let stare = u32_le(fat, o) as u32;
            let nove = (stare & 0xF000_0000) | (v as u32 & 0x0FFF_FFFF);
            fat[o..o + 4].copy_from_slice(&nove.to_le_bytes());
        }
    }
}

/// Skontroluje oddiel FAT na začiatku `d` (zavádzací sektor na pozícii 0) len čítaním.
pub fn skontroluj<D: Read + Seek>(d: &mut D) -> io::Result<Vysledok> {
    let mut bs = [0u8; 512];
    d.seek(SeekFrom::Start(0))?;
    d.read_exact(&mut bs)?;
    let g = Geometria::zo_sektora(&bs)?;
    let (bajtov, vyhradene, sirka) = (g.bajtov, g.vyhradene, g.sirka);
    let stav_necisty = bs[g.stav_bajt()] & 1 != 0;
    let fat_b = g.fat_b();
    let fsinfo_volnych = if sirka == 32 {
        let s = g.fsinfo;
        let mut fi = [0u8; 512];
        if s != 0
            && s < vyhradene
            && d.seek(SeekFrom::Start(s * bajtov)).is_ok()
            && d.read_exact(&mut fi).is_ok()
        {
            let znak = u32_le(&fi, 0) == 0x4161_5252 && u32_le(&fi, 484) == 0x6141_7272;
            let n = u32::from_le_bytes([fi[488], fi[489], fi[490], fi[491]]);
            (znak && n != u32::MAX).then_some(n)
        } else {
            None
        }
    } else {
        None
    };
    let (chybny, koniec_od) = (g.chybny(), g.koniec_od());

    let mut v = Vysledok {
        typ: g.typ,
        stav_necisty,
        fat_necisty: false,
        fat_chyby_disku: false,
        kopie_rozdiel: None,
        chybnych_odkazov: 0,
        chybnych_klastrov: 0,
        volnych: None,
        klaster_b: g.klaster_b(),
        fsinfo_volnych,
    };
    // záznam 1 (fatgen103 s. 18) – stačí začiatok prvej tabuľky
    let mut zac = [0u8; 8];
    d.seek(SeekFrom::Start(vyhradene * bajtov))?;
    d.read_exact(&mut zac)?;
    match sirka {
        16 => {
            let z1 = u16_le(&zac, 2);
            v.fat_necisty = z1 & 0x8000 == 0;
            v.fat_chyby_disku = z1 & 0x4000 == 0;
        }
        32 => {
            let z1 = u32_le(&zac, 4);
            v.fat_necisty = z1 & 0x0800_0000 == 0;
            v.fat_chyby_disku = z1 & 0x0400_0000 == 0;
        }
        _ => {}
    }
    if fat_b > NAJVIAC_FAT_B {
        return Ok(v);
    }
    let mut fat = vec![0u8; fat_b as usize];
    d.seek(SeekFrom::Start(vyhradene * bajtov))?;
    d.read_exact(&mut fat)?;
    // záznamy 2 až klastrov + 1 (koľko ich tabuľka naozaj má)
    let mut volnych = 0u64;
    for i in 2..g.zaznamov() {
        let z = zaznam_fat(sirka, &fat, i);
        if z == 0 {
            volnych += 1;
        } else if z == chybny {
            v.chybnych_klastrov += 1;
        } else if z < koniec_od && !g.platny(z) {
            v.chybnych_odkazov += 1;
        }
    }
    v.volnych = Some(volnych);
    if g.kopii >= 2 && g.zrkadlenie {
        // od záznamu 2 – záznam 1 (značky) smie byť v kópiách rôzny
        let od = g.od_zaznamu_2();
        let mut druha = vec![0u8; fat_b as usize];
        d.seek(SeekFrom::Start(g.fat_od(1)))?;
        d.read_exact(&mut druha)?;
        v.kopie_rozdiel = Some(fat[od..].iter().zip(&druha[od..]).filter(|(a, b)| a != b).count() as u64);
    }
    Ok(v)
}

/// Zmaže značku nečistého odpojenia (bit 0 bajtu stavu v zavádzacom sektore a bit „čisté odpojenie“ v zázname 1
/// oboch kópií FAT), ale **len** keď je tabuľka FAT prečítaná celá, kópie sa zhodujú a nie sú v nej chybné
/// odkazy. Značka chýb disku (Windows) ostáva. Oddiel nesmie byť pripojený (to stráži volajúci). `Ok(true)` =
/// zapísané a overené novým čítaním, `Ok(false)` = nebolo čo zmazať alebo sa nesmie (výsledok kontroly je pri
/// nej).
pub fn oprav_znacky<D: Read + Write + Seek>(d: &mut D) -> io::Result<(bool, Vysledok)> {
    let v = skontroluj(d)?;
    if !v.necisty() || v.chyba() || v.kopie_rozdiel.is_none() {
        return Ok((false, v));
    }
    let mut bs = [0u8; 512];
    d.seek(SeekFrom::Start(0))?;
    d.read_exact(&mut bs)?;
    let bajtov = u16_le(&bs, 11);
    let vyhradene = u16_le(&bs, 14);
    let kopii = u64::from(bs[16]);
    let fat_sektorov = if u16_le(&bs, 22) != 0 { u16_le(&bs, 22) } else { u32_le(&bs, 36) };
    let fat32 = v.typ == "FAT32";
    if v.stav_necisty {
        let o = if fat32 { 0x41 } else { 0x25 };
        bs[o] &= !1;
        d.seek(SeekFrom::Start(0))?;
        d.write_all(&bs)?;
    }
    if v.fat_necisty {
        for k in 0..kopii {
            let zac = (vyhradene + k * fat_sektorov) * bajtov;
            let mut z = [0u8; 8];
            d.seek(SeekFrom::Start(zac))?;
            d.read_exact(&mut z)?;
            if fat32 {
                z[7] |= 0x08; // 0x0800_0000 ClnShutBitMask
            } else {
                z[3] |= 0x80; // 0x8000
            }
            d.seek(SeekFrom::Start(zac))?;
            d.write_all(&z)?;
        }
    }
    d.flush()?;
    let po = skontroluj(d)?;
    Ok((!po.necisty(), po))
}

/// Krátky popis pre záznam: „FAT32 ✓“, „FAT32 · nečisto odpojený (tabuľka FAT bez chýb)“,
/// „FAT32 · POZOR: kópie FAT sa líšia (12 B)“ …; `necisty_pri_pripojeni` – jadro hlásilo pri pripojení nečisté
/// odpojenie (pripojený oddiel má značku stavu nastavenú vždy, tá sa potom nehodnotí).
pub fn popis(v: &Vysledok, pripojeny_na_zapis: bool, necisty_pri_pripojeni: bool) -> String {
    let mut c: Vec<String> = Vec::new();
    if v.chybnych_odkazov > 0 {
        c.push(format!("POZOR: {} chybných odkazov v tabuľke FAT", v.chybnych_odkazov));
    }
    if let Some(n) = v.kopie_rozdiel.filter(|&n| n > 0) {
        c.push(format!("POZOR: kópie tabuľky FAT sa líšia ({n} B)"));
    }
    let necisty = if pripojeny_na_zapis { necisty_pri_pripojeni || v.fat_necisty } else { v.necisty() };
    if necisty {
        c.push(if v.chyba() {
            "nečisto odpojený".to_string()
        } else {
            "nečisto odpojený (tabuľka FAT bez chýb)".to_string()
        });
    }
    if v.fat_chyby_disku {
        c.push("značka chýb disku".into());
    }
    if v.chybnych_klastrov > 0 {
        c.push(format!("{} klastrov označených ako chybné", v.chybnych_klastrov));
    }
    let volne =
        v.volnych.map(|n| format!(" · voľných {} MB", n * v.klaster_b / 1_000_000)).unwrap_or_default();
    if c.is_empty() {
        format!("{} ✓{volne}", v.typ)
    } else {
        format!("{} · {}{volne}", v.typ, c.join(" · "))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::oddiel::{SEKTOR, naformatuj, rozvrh};
    use std::io::Cursor;

    fn obraz() -> (Vec<u8>, crate::oddiel::Fat32) {
        let f = rozvrh(600_000, 0).unwrap();
        // len vyhradená oblasť, tabuľky FAT a koreňový priečinok (~0,6 MB) – nie celý oddiel (skúšky aj na
        // ARMv6 s 512 MB a vo WebAssembly)
        let mut disk = Cursor::new(Vec::new());
        naformatuj(&mut disk, 0, &f, 0x1234_5678, b"ORCHIDEA   ").unwrap();
        (disk.into_inner(), f)
    }

    #[test]
    fn cerstvy_oddiel_je_v_poriadku() {
        let (b, f) = obraz();
        let v = skontroluj(&mut Cursor::new(b)).unwrap();
        assert_eq!(v.typ, "FAT32");
        assert!(!v.necisty() && !v.chyba() && !v.fat_chyby_disku, "{v:?}");
        assert_eq!(v.kopie_rozdiel, Some(0));
        assert_eq!(v.volnych, Some(u64::from(f.klastrov()) - 1)); // klaster 2 = koreňový priečinok
        assert_eq!(v.fsinfo_volnych, Some(f.klastrov() - 1));
        assert!(popis(&v, false, false).starts_with("FAT32 ✓ · voľných "), "{}", popis(&v, false, false));
    }

    #[test]
    fn znacky_a_chyby() {
        let (mut b, f) = obraz();
        let fat1 = 32 * 512;
        let fat2 = fat1 + (u64::from(f.fat_sektorov) * SEKTOR) as usize;
        // Linux: bajt stavu 0x41 bit 0 (pripojený na zápis / nečisto odpojený)
        b[0x41] |= 1;
        let v = skontroluj(&mut Cursor::new(b.clone())).unwrap();
        assert!(v.stav_necisty && !v.chyba());
        assert_eq!(
            popis(&v, false, false).split(" · voľných").next(),
            Some("FAT32 · nečisto odpojený (tabuľka FAT bez chýb)")
        );
        // pripojený na zápis: značka stavu sa nehodnotí, rozhoduje hlásenie jadra pri pripojení
        assert!(popis(&v, true, false).starts_with("FAT32 ✓"));
        assert!(popis(&v, true, true).contains("nečisto odpojený"));
        // Windows: záznam 1 bez bitu čistého odpojenia
        b[0x41] &= !1;
        b[fat1 + 7] &= !0x08;
        assert!(skontroluj(&mut Cursor::new(b.clone())).unwrap().fat_necisty);
        b[fat1 + 7] |= 0x08;
        // odkaz mimo klastrov v prvej kópii → aj rozdiel kópií
        b[fat1 + 12..fat1 + 16].copy_from_slice(&0x0FFF_FF00u32.to_le_bytes());
        let v = skontroluj(&mut Cursor::new(b.clone())).unwrap();
        assert_eq!(v.chybnych_odkazov, 1);
        assert_eq!(v.kopie_rozdiel, Some(3));
        assert!(popis(&v, false, false).contains("POZOR: 1 chybných odkazov"));
        // chybný klaster v oboch kópiách – nie chyba súborového systému
        for o in [fat1, fat2] {
            b[o + 12..o + 16].copy_from_slice(&0x0FFF_FFF7u32.to_le_bytes());
        }
        let v = skontroluj(&mut Cursor::new(b)).unwrap();
        assert!(!v.chyba() && v.chybnych_klastrov == 1, "{v:?}");
    }

    #[test]
    fn oprava_len_znacky_a_len_bez_chyb() {
        let (mut b, f) = obraz();
        let fat1 = 32 * 512;
        let fat2 = fat1 + (u64::from(f.fat_sektorov) * SEKTOR) as usize;
        b[0x41] |= 1;
        b[fat1 + 7] &= !0x08;
        b[fat2 + 7] &= !0x08;
        let povodne = b.clone();
        let mut d = Cursor::new(b);
        let (ok, v) = oprav_znacky(&mut d).unwrap();
        assert!(ok && !v.necisty() && !v.chyba(), "{v:?}");
        let b = d.into_inner();
        // zmenili sa presne tri bajty
        assert_eq!(b.iter().zip(&povodne).filter(|(x, y)| x != y).count(), 3);
        assert!(!oprav_znacky(&mut Cursor::new(b.clone())).unwrap().0); // nič na opravu
        // s chybným odkazom sa nezapisuje nič
        let mut zle = povodne.clone();
        zle[fat1 + 12..fat1 + 16].copy_from_slice(&0x0FFF_FF00u32.to_le_bytes());
        let mut d = Cursor::new(zle.clone());
        assert!(!oprav_znacky(&mut d).unwrap().0);
        assert_eq!(d.into_inner(), zle);
    }

    #[test]
    fn neplatny_zavadzaci_sektor() {
        assert!(skontroluj(&mut Cursor::new(vec![0u8; 4096])).is_err());
    }
}

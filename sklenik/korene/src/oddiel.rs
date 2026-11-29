//! R271/R274: **druhý oddiel karty ORCHIDEA** cez zvyšok karty (vlastník 29. 11. 2026, 12:12: „karta má 64 GB,
//! treba, aby sa údaje ukladali do druhej časti karty … Sadič treba pripraviť, aby na karte urobil ďalší oddiel“).
//!
//! Obraz karty má jeden oddiel FAT32 (256 MiB, od 4 MiB). Na serveri zberača nestačí na merania a balíky
//! aktualizácie (29. 11. od 08:01 „No space left on device“), na krabičkách na hybridný obraz (~1,4 GB). Druhý
//! oddiel FAT32 za prvým vytvorí **Zapisovač pri zápise karty** (menovka `ORCHIDEA`, R274) a server zberača, ak ho
//! ešte nemá, aj **sám** (menovka `MERANIA`, R271). Rovnaký postup (spoločný kód – KORENE):
//!
//! 1. tabuľka oddielov MBR sa len prečíta – prvý oddiel FAT32 a tri prázdne záznamy, inak sa nič nerobí;
//! 2. do **nepridelenej** oblasti za prvým oddielom (zarovnané na 4 MiB) sa zapíše prázdny súborový systém FAT32
//!    podľa špecifikácie Microsoft „FAT: General Overview of On-Disk Format“ 1.03 (fatgen103) – nič existujúce sa
//!    tým nemení;
//! 3. až potom sa do sektora 0 doplní **jediný 16-bajtový záznam** druhého oddielu (zvyšok sektora – zavádzač
//!    Odroidu a prvý oddiel – ostáva bajt po bajte rovnaký) a overí sa čítaním;
//! 4. jadru sa oddiel ohlási (BLKPG, bez reštartu); ak to nejde, uvidí ho po najbližšom štarte.
//!
//! Oddiel sa dá prečítať aj vo Windows (FAT32). Tu je len čistá logika nad diskom `Read + Write + Seek`; ohlásenie
//! jadru (BLKPG) robí správca systému, Windows Zapisovač.

use std::io::{self, Read, Seek, SeekFrom, Write};

/// Veľkosť sektora (bajty) – karty SD a tabuľka MBR.
pub const SEKTOR: u64 = 512;
/// Zarovnanie začiatku a konca oddielu: 4 MiB (8192 sektorov) – ako prvý oddiel, podľa mazacích blokov karty.
const ZAROVNANIE: u64 = 8192;
/// Najmenší druhý oddiel, ktorý má zmysel (2 GiB) – na menšej karte sa nič nerobí.
pub const NAJMENEJ_SEKTOROV: u64 = 4 * 1024 * 1024;
/// Menovka zväzku, ktorý si vytvorí server zberača (11 znakov, doplnené medzerami).
pub const MENOVKA: &[u8; 11] = b"MERANIA    ";
/// Menovka zväzku od Zapisovača (R274).
pub const MENOVKA_KARTY: &[u8; 11] = b"ORCHIDEA   ";

/// Je zavádzací sektor zväzok FAT32 s niektorou z našich meniek?
pub fn je_nas_zvazok(s: &[u8; 512]) -> bool {
    &s[82..90] == b"FAT32   " && (&s[71..82] == MENOVKA || &s[71..82] == MENOVKA_KARTY)
}
/// Typ oddielu MBR: FAT32 s adresovaním LBA.
const TYP_FAT32_LBA: u8 = 0x0C;
/// Vyhradené sektory pred tabuľkami FAT (fatgen103: pre FAT32 typicky 32).
const VYHRADENE: u16 = 32;

/// Jeden záznam tabuľky oddielov MBR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Zaznam {
    pub typ: u8,
    pub zaciatok: u32,
    pub dlzka: u32,
}

impl Zaznam {
    fn prazdny(&self) -> bool {
        *self == Zaznam::default()
    }
}

/// Štyri záznamy tabuľky oddielov zo sektora 0 (`None`, ak chýba podpis 0x55AA).
pub fn zaznamy(mbr: &[u8; 512]) -> Option<[Zaznam; 4]> {
    if mbr[510..512] != [0x55, 0xAA] {
        return None;
    }
    let mut v = [Zaznam::default(); 4];
    for (i, z) in v.iter_mut().enumerate() {
        let e = &mbr[446 + 16 * i..462 + 16 * i];
        *z = Zaznam {
            typ: e[4],
            zaciatok: u32::from_le_bytes([e[8], e[9], e[10], e[11]]),
            dlzka: u32::from_le_bytes([e[12], e[13], e[14], e[15]]),
        };
    }
    Some(v)
}

/// Druhý oddiel pre disk so `sektorov` sektormi: za prvým oddielom (zarovnané na 4 MiB) až po koniec karty.
/// Chyba = nič nerobiť (iná tabuľka, druhý oddiel už je, malá karta).
pub fn novy_oddiel(mbr: &[u8; 512], sektorov: u64) -> Result<Zaznam, String> {
    let z = zaznamy(mbr).ok_or("sektor 0 nemá tabuľku oddielov MBR")?;
    if !matches!(z[0].typ, 0x0B | 0x0C) || z[0].dlzka == 0 {
        return Err(format!("prvý oddiel nie je FAT32 (typ 0x{:02X})", z[0].typ));
    }
    if !z[1..].iter().all(Zaznam::prazdny) {
        return Err("na karte už je ďalší oddiel – nič sa nemení".into());
    }
    let koniec1 = u64::from(z[0].zaciatok) + u64::from(z[0].dlzka);
    let zaciatok = koniec1.div_ceil(ZAROVNANIE) * ZAROVNANIE;
    // MBR adresuje najviac 2^32 sektorov (2 TiB)
    let koniec = (sektorov.min(1 << 32) / ZAROVNANIE) * ZAROVNANIE;
    if koniec <= zaciatok || koniec - zaciatok < NAJMENEJ_SEKTOROV {
        return Err(format!(
            "za prvým oddielom je len {} MiB – druhý oddiel sa nevytvorí",
            (koniec.saturating_sub(zaciatok) * SEKTOR) >> 20
        ));
    }
    Ok(Zaznam { typ: TYP_FAT32_LBA, zaciatok: zaciatok as u32, dlzka: (koniec - zaciatok) as u32 })
}

/// Sektor 0 s doplneným záznamom č. 2; všetky ostatné bajty ostávajú.
pub fn s_oddielom(mbr: &[u8; 512], z: Zaznam) -> [u8; 512] {
    let mut s = *mbr;
    let e = &mut s[462..478];
    e[0] = 0x00; // nie je zavádzací
    e[1..4].copy_from_slice(&[0xFE, 0xFF, 0xFF]); // CHS mimo rozsah – platí LBA
    e[4] = z.typ;
    e[5..8].copy_from_slice(&[0xFE, 0xFF, 0xFF]);
    e[8..12].copy_from_slice(&z.zaciatok.to_le_bytes());
    e[12..16].copy_from_slice(&z.dlzka.to_le_bytes());
    s
}

/// Rozvrh súborového systému FAT32 (fatgen103).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fat32 {
    /// Sektorov oddielu.
    pub sektorov: u32,
    /// Sektorov na klaster.
    pub na_klaster: u8,
    /// Sektorov jednej tabuľky FAT.
    pub fat_sektorov: u32,
    /// Sektorov pred oddielom (začiatok oddielu na disku).
    pub skryte: u32,
}

impl Fat32 {
    /// Prvý sektor dátovej oblasti (klaster 2 = koreňový priečinok).
    pub fn data(&self) -> u32 {
        u32::from(VYHRADENE) + 2 * self.fat_sektorov
    }
    /// Počet klastrov dátovej oblasti.
    pub fn klastrov(&self) -> u32 {
        (self.sektorov - self.data()) / u32::from(self.na_klaster)
    }
}

/// Rozvrh FAT32 pre oddiel s `sektorov` sektormi od sektora `skryte`. Veľkosť klastra podľa tabuľky fatgen103
/// (do 8 GB 4 KiB, do 16 GB 8 KiB, do 32 GB 16 KiB, nad 32 KiB), veľkosť FAT podľa jej vzorca.
pub fn rozvrh(sektorov: u64, skryte: u32) -> Result<Fat32, String> {
    let sektorov = u32::try_from(sektorov).map_err(|_| "oddiel je väčší ako 2 TiB".to_string())?;
    let na_klaster: u8 = match sektorov {
        0..=532_480 => return Err("oddiel je pre FAT32 príliš malý".into()),
        532_481..=16_777_216 => 8,
        16_777_217..=33_554_432 => 16,
        33_554_433..=67_108_864 => 32,
        _ => 64,
    };
    // fatgen103: TmpVal1 = DskSize – RsvdSecCnt; TmpVal2 = (256 × SecPerClus + NumFATs) / 2 (FAT32)
    let t1 = u64::from(sektorov) - u64::from(VYHRADENE);
    let t2 = (256 * u64::from(na_klaster) + 2) / 2;
    let fat_sektorov = t1.div_ceil(t2) as u32;
    let f = Fat32 { sektorov, na_klaster, fat_sektorov, skryte };
    // FAT32 musí mať aspoň 65 525 klastrov a tabuľka musí pokryť všetky (2 vyhradené záznamy + klastre)
    if f.klastrov() < 65_525 {
        return Err("oddiel je pre FAT32 príliš malý".into());
    }
    debug_assert!((u64::from(f.klastrov()) + 2) * 4 <= u64::from(fat_sektorov) * SEKTOR);
    Ok(f)
}

/// Zavádzací sektor FAT32 (BPB) – bez zavádzacieho kódu (oddiel sa nespúšťa).
pub fn zavadzaci_sektor(f: &Fat32, cislo_zvazku: u32, menovka: &[u8; 11]) -> [u8; 512] {
    let mut s = [0u8; 512];
    s[0..3].copy_from_slice(&[0xEB, 0x58, 0x90]);
    s[3..11].copy_from_slice(b"ORCHIDEA");
    s[11..13].copy_from_slice(&(SEKTOR as u16).to_le_bytes()); // BPB_BytsPerSec
    s[13] = f.na_klaster; // BPB_SecPerClus
    s[14..16].copy_from_slice(&VYHRADENE.to_le_bytes()); // BPB_RsvdSecCnt
    s[16] = 2; // BPB_NumFATs
    // BPB_RootEntCnt = 0, BPB_TotSec16 = 0 (FAT32)
    s[21] = 0xF8; // BPB_Media – pevný disk
    // BPB_FATSz16 = 0
    s[24..26].copy_from_slice(&63u16.to_le_bytes()); // BPB_SecPerTrk (len informačné)
    s[26..28].copy_from_slice(&255u16.to_le_bytes()); // BPB_NumHeads
    s[28..32].copy_from_slice(&f.skryte.to_le_bytes()); // BPB_HiddSec
    s[32..36].copy_from_slice(&f.sektorov.to_le_bytes()); // BPB_TotSec32
    s[36..40].copy_from_slice(&f.fat_sektorov.to_le_bytes()); // BPB_FATSz32
    // BPB_ExtFlags = 0 (zrkadlené FAT), BPB_FSVer = 0
    s[44..48].copy_from_slice(&2u32.to_le_bytes()); // BPB_RootClus
    s[48..50].copy_from_slice(&1u16.to_le_bytes()); // BPB_FSInfo
    s[50..52].copy_from_slice(&6u16.to_le_bytes()); // BPB_BkBootSec
    s[64] = 0x80; // BS_DrvNum
    s[66] = 0x29; // BS_BootSig
    s[67..71].copy_from_slice(&cislo_zvazku.to_le_bytes()); // BS_VolID
    s[71..82].copy_from_slice(menovka); // BS_VolLab
    s[82..90].copy_from_slice(b"FAT32   "); // BS_FilSysType
    s[510] = 0x55;
    s[511] = 0xAA;
    s
}

/// Sektor FSInfo (fatgen103): voľných klastrov = všetky okrem koreňového priečinka, ďalší voľný = 3.
pub fn fsinfo(f: &Fat32) -> [u8; 512] {
    let mut s = [0u8; 512];
    s[0..4].copy_from_slice(&0x4161_5252u32.to_le_bytes());
    s[484..488].copy_from_slice(&0x6141_7272u32.to_le_bytes());
    s[488..492].copy_from_slice(&(f.klastrov() - 1).to_le_bytes());
    s[492..496].copy_from_slice(&3u32.to_le_bytes());
    s[508..512].copy_from_slice(&0xAA55_0000u32.to_le_bytes());
    s
}

/// Zapíše prázdny FAT32 na `disk` od bajtu `posun` (začiatok oddielu): vyhradenú oblasť, obe tabuľky FAT
/// a koreňový priečinok s menovkou. Zapisuje len metadáta (desiatky MB), dátová oblasť ostáva.
pub fn naformatuj<D: Write + Seek>(
    disk: &mut D,
    posun: u64,
    f: &Fat32,
    cislo_zvazku: u32,
    menovka: &[u8; 11],
) -> io::Result<()> {
    let sek = SEKTOR as usize;
    // vyhradená oblasť: 0 zavádzací, 1 FSInfo, 6 záloha zavádzacieho, 7 záloha FSInfo
    let mut vyhradene = vec![0u8; usize::from(VYHRADENE) * sek];
    let (zs, fi) = (zavadzaci_sektor(f, cislo_zvazku, menovka), fsinfo(f));
    for (sektor, obsah) in [(0, &zs), (1, &fi), (6, &zs), (7, &fi)] {
        vyhradene[sektor * sek..(sektor + 1) * sek].copy_from_slice(obsah);
    }
    disk.seek(SeekFrom::Start(posun))?;
    disk.write_all(&vyhradene)?;
    // dve tabuľky FAT: záznam 0 = médium, 1 = koniec reťazca, 2 = koreňový priečinok (koniec reťazca)
    let nuly = vec![0u8; 1 << 20];
    for _ in 0..2 {
        let mut zvysok = u64::from(f.fat_sektorov) * SEKTOR;
        let mut prvy = [0u8; 512];
        prvy[0..12]
            .copy_from_slice(&[0xF8, 0xFF, 0xFF, 0x0F, 0xFF, 0xFF, 0xFF, 0x0F, 0xFF, 0xFF, 0xFF, 0x0F]);
        disk.write_all(&prvy)?;
        zvysok -= SEKTOR;
        while zvysok > 0 {
            let n = zvysok.min(nuly.len() as u64) as usize;
            disk.write_all(&nuly[..n])?;
            zvysok -= n as u64;
        }
    }
    // koreňový priečinok (klaster 2): prvý záznam = menovka zväzku, zvyšok prázdny
    let mut koren = vec![0u8; usize::from(f.na_klaster) * sek];
    koren[0..11].copy_from_slice(menovka);
    koren[11] = 0x08; // ATTR_VOLUME_ID
    disk.write_all(&koren)?;
    disk.flush()
}

/// Prečíta sektor `n` disku.
pub fn citaj_sektor<D: Read + Seek>(disk: &mut D, n: u64) -> io::Result<[u8; 512]> {
    let mut s = [0u8; 512];
    disk.seek(SeekFrom::Start(n * SEKTOR))?;
    disk.read_exact(&mut s)?;
    Ok(s)
}

/// Celý postup na otvorenom disku (bez ohlásenia jadru): rozvrh, FAT32 do nepridelenej oblasti, potom záznam
/// v MBR a overenie čítaním. Vráti nový záznam. `sektorov` = veľkosť disku v sektoroch.
pub fn vytvor<D: Read + Write + Seek>(
    disk: &mut D,
    sektorov: u64,
    cislo_zvazku: u32,
    menovka: &[u8; 11],
    synchronizuj: &mut dyn FnMut(&mut D) -> io::Result<()>,
) -> Result<Zaznam, String> {
    let mbr = citaj_sektor(disk, 0).map_err(|e| format!("čítanie sektora 0: {e}"))?;
    let z = novy_oddiel(&mbr, sektorov)?;
    let f = rozvrh(u64::from(z.dlzka), z.zaciatok)?;
    naformatuj(disk, u64::from(z.zaciatok) * SEKTOR, &f, cislo_zvazku, menovka)
        .and_then(|()| synchronizuj(disk))
        .map_err(|e| format!("zápis FAT32: {e}"))?;
    // sektor 0 sa znova prečíta tesne pred zápisom – zapíše sa len doplnený záznam
    let mbr2 = citaj_sektor(disk, 0).map_err(|e| format!("čítanie sektora 0: {e}"))?;
    if mbr2 != mbr {
        return Err("sektor 0 sa medzitým zmenil – nič sa nezapísalo".into());
    }
    let novy = s_oddielom(&mbr, z);
    disk.seek(SeekFrom::Start(0))
        .and_then(|_| disk.write_all(&novy))
        .and_then(|()| disk.flush())
        .and_then(|()| synchronizuj(disk))
        .map_err(|e| format!("zápis tabuľky oddielov: {e}"))?;
    let precitane = citaj_sektor(disk, 0).map_err(|e| format!("overenie tabuľky: {e}"))?;
    if precitane != novy {
        return Err("tabuľka oddielov sa po zápise nezhoduje".into());
    }
    Ok(z)
}

/// Meno druhého oddielu disku (`mmcblk0` → `mmcblk0p2`, `sda` → `sda2`).
pub fn meno_oddielu(disk: &str, cislo: u32) -> String {
    if disk.ends_with(|c: char| c.is_ascii_digit()) {
        format!("{disk}p{cislo}")
    } else {
        format!("{disk}{cislo}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sektor 0 ako na karte ORCHIDEA: zavádzací kód Odroidu (nenulové bajty) a prvý oddiel FAT32 od 4 MiB, 256 MiB.
    fn mbr_karty() -> [u8; 512] {
        let mut s = [0u8; 512];
        for (i, b) in s[..440].iter_mut().enumerate() {
            *b = (i * 7 + 3) as u8;
        }
        s[446] = 0x80;
        s[450] = 0x0C;
        s[454..458].copy_from_slice(&8192u32.to_le_bytes());
        s[458..462].copy_from_slice(&524_288u32.to_le_bytes());
        s[510] = 0x55;
        s[511] = 0xAA;
        s
    }

    #[test]
    fn druhy_oddiel_na_64_gb_karte() {
        // Kingston 64 GB ≈ 124 735 488 sektorov (59,5 GiB)
        let z = novy_oddiel(&mbr_karty(), 124_735_488).unwrap();
        assert_eq!(z.zaciatok, 532_480, "hneď za prvým oddielom (4 MiB + 256 MiB), zarovnané na 4 MiB");
        assert_eq!((u64::from(z.zaciatok) + u64::from(z.dlzka)) % 8192, 0);
        assert!(u64::from(z.zaciatok) + u64::from(z.dlzka) <= 124_735_488);
        let f = rozvrh(u64::from(z.dlzka), z.zaciatok).unwrap();
        assert_eq!(f.na_klaster, 64, "nad 32 GB klastre 32 KiB");
        assert!((u64::from(f.klastrov()) + 2) * 4 <= u64::from(f.fat_sektorov) * 512);
        // tabuľka nie je zbytočne veľká (fatgen103 nadhodnocuje najviac o pár sektorov)
        assert!(u64::from(f.fat_sektorov) * 512 - (u64::from(f.klastrov()) + 2) * 4 < 64 * 1024);
    }

    #[test]
    fn nic_sa_nerobi_pri_inej_tabulke() {
        let mut m = mbr_karty();
        assert!(novy_oddiel(&m, 1 << 20).is_err(), "malá karta");
        let z = novy_oddiel(&m, 124_735_488).unwrap();
        m = s_oddielom(&m, z);
        assert!(novy_oddiel(&m, 124_735_488).unwrap_err().contains("už je"));
        let mut bez = mbr_karty();
        bez[511] = 0;
        assert!(novy_oddiel(&bez, 124_735_488).is_err(), "bez podpisu");
        let mut ext4 = mbr_karty();
        ext4[450] = 0x83;
        assert!(novy_oddiel(&ext4, 124_735_488).is_err(), "prvý oddiel nie je FAT");
    }

    #[test]
    fn zapis_meni_len_zaznam_druheho_oddielu() {
        let m = mbr_karty();
        let z = novy_oddiel(&m, 124_735_488).unwrap();
        let n = s_oddielom(&m, z);
        for i in (0..512).filter(|i| !(462..478).contains(i)) {
            assert_eq!(m[i], n[i], "bajt {i}");
        }
        assert_eq!(zaznamy(&n).unwrap()[1], z);
        assert_eq!(zaznamy(&n).unwrap()[0], zaznamy(&m).unwrap()[0]);
    }

    #[test]
    fn zavadzaci_sektor_a_fsinfo_podla_fatgen103() {
        let f = rozvrh(7_000_000, 532_480).unwrap();
        let s = zavadzaci_sektor(&f, 0x1234_5678, MENOVKA);
        assert_eq!(u16::from_le_bytes([s[11], s[12]]), 512);
        assert_eq!(s[13], 8);
        assert_eq!(u16::from_le_bytes([s[14], s[15]]), 32);
        assert_eq!(u32::from_le_bytes([s[32], s[33], s[34], s[35]]), 7_000_000);
        assert_eq!(u32::from_le_bytes([s[36], s[37], s[38], s[39]]), f.fat_sektorov);
        assert_eq!(&s[71..82], MENOVKA);
        assert_eq!(&s[82..90], b"FAT32   ");
        assert!(je_nas_zvazok(&s) && je_nas_zvazok(&zavadzaci_sektor(&f, 1, MENOVKA_KARTY)));
        assert!(!je_nas_zvazok(&zavadzaci_sektor(&f, 1, b"INY        ")));
        assert_eq!(s[510..512], [0x55, 0xAA]);
        let i = fsinfo(&f);
        assert_eq!(&i[0..4], b"RRaA");
        assert_eq!(&i[484..488], b"rrAa");
        assert_eq!(i[510..512], [0x55, 0xAA]);
    }

    #[test]
    fn cely_postup_na_obraze_v_pamati() {
        // obraz 3 GiB by bol veľký – „disk“ v pamäti s malou kartou 2,3 GiB a riedkym zápisom
        let sektorov: u64 = 4_194_304 + 532_480 + 8192;
        let mut disk = Riedky::default();
        disk.zapis(0, &mbr_karty());
        let mut sync = 0;
        let z = vytvor(&mut disk, sektorov, 7, MENOVKA_KARTY, &mut |_| {
            sync += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(sync, 2, "synchronizácia po FAT32 a po tabuľke");
        let posun = u64::from(z.zaciatok) * 512;
        let f = rozvrh(u64::from(z.dlzka), z.zaciatok).unwrap();
        assert_eq!(disk.citaj(posun, 512), zavadzaci_sektor(&f, 7, MENOVKA_KARTY));
        assert_eq!(disk.citaj(posun + 6 * 512, 512), zavadzaci_sektor(&f, 7, MENOVKA_KARTY));
        let fat1 = posun + 32 * 512;
        let fat2 = fat1 + u64::from(f.fat_sektorov) * 512;
        assert_eq!(disk.citaj(fat1, 12), disk.citaj(fat2, 12));
        assert_eq!(disk.citaj(fat1 + 8, 4), [0xFF, 0xFF, 0xFF, 0x0F]);
        let koren = posun + u64::from(f.data()) * 512;
        assert_eq!(&disk.citaj(koren, 12)[..11], MENOVKA_KARTY);
        // nič mimo nového oddielu a záznamu v sektore 0 sa nezmenilo
        assert!(disk.zmenene_mimo(posun, posun + u64::from(z.dlzka) * 512).is_empty());
        assert_eq!(zaznamy(&disk.citaj(0, 512).try_into().unwrap()).unwrap()[1], z);
    }

    /// Ignorovaná skúška pre CI: obraz karty v súbore `SKLENIK_ODDIEL_OBRAZ` (riedky súbor, 4 GiB) – CI ho potom
    /// nezávisle skontroluje (`sfdisk`, `fsck.fat`) a pripojí.
    #[test]
    #[ignore]
    fn oddiel_merani_obraz() {
        let cesta = std::env::var("SKLENIK_ODDIEL_OBRAZ").expect("SKLENIK_ODDIEL_OBRAZ");
        // predvolene 4 GiB; SKLENIK_ODDIEL_SEKTOROV napr. 124735488 = karta 64 GB
        let sektorov: u64 =
            std::env::var("SKLENIK_ODDIEL_SEKTOROV").ok().and_then(|t| t.parse().ok()).unwrap_or(4 << 21);
        let mut f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&cesta)
            .unwrap();
        f.set_len(sektorov * 512).unwrap();
        f.write_all(&mbr_karty()).unwrap();
        let z = vytvor(&mut f, sektorov, 0x5EED_0001, MENOVKA_KARTY, &mut |d| d.sync_all()).unwrap();
        println!("ODDIEL zaciatok={} dlzka={}", z.zaciatok, z.dlzka);
    }

    /// Riedky disk v pamäti po sektoroch (sledovanie, čo sa zapísalo).
    #[derive(Default)]
    struct Riedky {
        sektory: std::collections::BTreeMap<u64, [u8; 512]>,
        poz: u64,
    }

    impl Riedky {
        fn zapis(&mut self, poz: u64, d: &[u8]) {
            self.poz = poz;
            self.write_all(d).unwrap();
        }
        fn citaj(&self, poz: u64, n: usize) -> Vec<u8> {
            (0..n as u64)
                .map(|i| self.sektory.get(&((poz + i) / 512)).map_or(0, |s| s[((poz + i) % 512) as usize]))
                .collect()
        }
        fn zmenene_mimo(&self, od: u64, po: u64) -> Vec<u64> {
            self.sektory.keys().copied().filter(|s| *s != 0 && !(od / 512..po / 512).contains(s)).collect()
        }
    }

    impl Write for Riedky {
        fn write(&mut self, d: &[u8]) -> io::Result<usize> {
            for (i, b) in d.iter().enumerate() {
                let p = self.poz + i as u64;
                if *b != 0 || self.sektory.contains_key(&(p / 512)) {
                    self.sektory.entry(p / 512).or_insert([0; 512])[(p % 512) as usize] = *b;
                }
            }
            self.poz += d.len() as u64;
            Ok(d.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Read for Riedky {
        fn read(&mut self, d: &mut [u8]) -> io::Result<usize> {
            let v = self.citaj(self.poz, d.len());
            d.copy_from_slice(&v);
            self.poz += d.len() as u64;
            Ok(d.len())
        }
    }

    impl Seek for Riedky {
        fn seek(&mut self, p: SeekFrom) -> io::Result<u64> {
            if let SeekFrom::Start(n) = p {
                self.poz = n;
            }
            Ok(self.poz)
        }
    }

    #[test]
    fn mena_oddielov() {
        assert_eq!(meno_oddielu("mmcblk0", 2), "mmcblk0p2");
        assert_eq!(meno_oddielu("sda", 2), "sda2");
    }
}
